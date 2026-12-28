//! `cargo xtask android ci-emulator`: what CI's `android-emulator` job checks (.github/workflows/ci.yml), on an
//! emulator through adb, so that a run here and CI's are the same steps. The emulator is the caller's (CI's runner
//! action starts one; here `emulator -avd … -port 5556 -gpu swiftshader_indirect -feature
//! ForceLavapipeForSoftwareRendering`): the host's software renderer, as CI's (Vulkan on the emulator's lavapipe: on
//! SwiftShader's, once an app process has died, later ones' presents time out — see ci.yml).
//!
//! Each check runs even when one before it failed (CI shows them all), its logcat kept beside its shots:
//!
//! - `shots`: the app run by a script (KOMPOZ_SCRIPT, the device's density, Turkish; without the system's insets,
//!   palettes and input devices, which the headless platform hasn't), its shots against the showcase's headless
//!   run on the device at the same size (the same GPU, the same fonts): pixel for pixel;
//! - `a11y`: the probe's dump and `uiautomator dump`'s tree (`cargo xtask android a11y`);
//! - `ime`: a field clicked and focused (the probe), the IME ready (`dumpsys input_method`: the keyboard shown, served
//!   to the app's view; `dumpsys window`: the app's window focused), `adb shell input text` typed
//!   into it through the IME a key at a time (each once the field shows the one before), and the text there (the
//!   probe's `await`); run again once, saying so, where the system said an app wasn't responding meanwhile;
//! - `deep-link`: `kompoz://places` opening its screen, cold and in the running app (onNewIntent);
//! - `process-death`: a tab chosen, HOME, `am kill` (the process gone), the app relaunched: the tab still chosen
//!   (its saved state restored);
//! - `rotation`: the display turned (user_rotation 1), the landscape layout's shots against the headless run's at
//!   that size, the display turned back.

use super::{
    ACTIVITY, Options, PACKAGE, UiNode, a11y, adb, adb_output, build, compare, dump_ui, pngs, probe_command,
    probe_report, shots, start_scripted, ui_nodes,
};
use kompoz_api_index::png;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// The places screen's deep link and a text only that screen shows (examples/showcase/src/places/places.kt).
const PLACES_LINK: &str = "kompoz://places";
const PLACES_TEXT: &str = "Yakındaki yerler";

/// The navigation's tab the process-death check chooses (main.kt's destinations), and the field the IME check
/// types into on that tab: the docked search bar's (sections.kt's CitySearchBar, in place: shown at the start of
/// the page, its label and placeholder its hint).
const TAB: &str = "Material";
const FIELD: &str = "Arama Ara Şehir ara (yerinde)";

/// What the IME check types (`input text`: ASCII, no spaces).
const TYPED: &str = "kompozr42";

/// The shots' script: the app as it starts, then the Material tab (a click on its item: the navigation bar's in
/// portrait, the rail's in landscape) with its first sections. Times in frames (virtual while a script runs).
fn script(tab: (f32, f32)) -> String {
    format!("wait 60; shot start.png; click {} {}; wait 90; shot material.png; quit", tab.0, tab.1)
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    let out = o.out.clone().unwrap_or_else(|| workspace.join("target/android-ci"));
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    boot(o)?;
    prepare(o)?;
    let apk = match &o.apk {
        Some(apk) => apk.clone(),
        None => build(workspace, &Options { abis: vec!["x86_64".into()], ..o.clone() })?,
    };
    // (A cached emulator's data can hold the app from an earlier run, signed with that run's debug key: an update
    // signed otherwise is refused, INSTALL_FAILED_UPDATE_INCOMPATIBLE. Every run starts from a fresh install.)
    let _ = adb(o, &["uninstall", PACKAGE]);
    adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
    let device = Device::read(o)?;
    println!("device: {device:?}");

    type Check<'a> = Box<dyn Fn() -> Result<(), String> + 'a>;
    let checks: Vec<(&str, Check)> = vec![
        ("shots", Box::new(|| shots_compared(workspace, o, &device, &out.join("shots")))),
        ("a11y", Box::new(|| a11y(&Options { out: Some(out.join("a11y")), ..o.clone() }))),
        ("ime", Box::new(|| ime(o, &out))),
        ("deep-link", Box::new(|| deep_link(o))),
        ("process-death", Box::new(|| process_death(o))),
        ("rotation", Box::new(|| rotation(workspace, o, &device, &out.join("rotation")))),
    ];
    let mut failed = Vec::new();
    for (name, check) in &checks {
        println!("== {name}");
        let started = Instant::now();
        let result = check();
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let _ = fs::write(out.join(format!("logcat-{name}.txt")), log);
        let _ = adb(o, &["logcat", "-c"]);
        match result {
            Ok(()) => println!("== {name}: ok ({:.0?})", started.elapsed()),
            Err(e) => {
                eprintln!("== {name}: FAILED: {e}");
                failed.push(*name);
            }
        }
    }
    let _ = adb(o, &["shell", "settings", "put", "system", "user_rotation", "0"]);
    let _ = shell(o, "cmd window fixed-to-user-rotation default");
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    println!("kept in {}", out.display());
    if failed.is_empty() { Ok(()) } else { Err(format!("these checks failed: {failed:?}")) }
}

/// The device's shell running `command`, its output.
fn shell(o: &Options, command: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&adb_output(o, &["shell", command], None)?).into_owned())
}

/// Until the device has booted (`sys.boot_completed`), at most five minutes.
pub(super) fn boot(o: &Options) -> Result<(), String> {
    adb(o, &["wait-for-device"])?;
    let started = Instant::now();
    while shell(o, "getprop sys.boot_completed").unwrap_or_default().trim() != "1" {
        if started.elapsed() > Duration::from_secs(300) {
            return Err("the device didn't finish booting in 5 minutes".into());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Ok(())
}

/// The device as the checks need it: awake and unlocked, its display upright and not turned by its sensor, its
/// animations at their normal speed (the app follows the animator's scale; the headless run has none).
///
/// The rotation is set and read back from the window manager, not assumed from the settings: on CI's freshly booted
/// emulator the window manager's DisplayRotation said `USER_ROTATION_FREE` (the sensor turning the display) while
/// `accelerometer_rotation` was written 0 — a setting written with the value it already has notifies nobody, so
/// the window manager never read it again (CI's run 51749051221, attempt 3: the filekit app started in landscape,
/// the display at ROTATION_90; run 51775831967: this wait saw `USER_ROTATION_FREE` after the writes). Each rotation
/// setting is therefore written its other value first and then the one wanted (two changes: the window manager reads
/// it again, the last value is the one it keeps), and its state is waited for (`dumpsys window displays`: the user's
/// rotation locked at 0, the display not fixed to it). Where it still says otherwise after 10 s (a service of the
/// system writing them while it starts), the settings are written again, saying so; after three rounds it fails,
/// with the window manager's state and the settings.
pub(super) fn prepare(o: &Options) -> Result<(), String> {
    for command in [
        "svc power stayon true",
        "input keyevent KEYCODE_WAKEUP",
        "wm dismiss-keyguard",
        "settings put global window_animation_scale 1",
        "settings put global transition_animation_scale 1",
        "settings put global animator_duration_scale 1",
    ] {
        shell(o, command)?;
    }
    let rotation_state = |displays: &str| -> String {
        let lines: Vec<&str> = displays
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("mUserRotationMode=") || l.starts_with("mFixedToUserRotation="))
            .collect();
        lines.join("; ")
    };
    let mut round = 1;
    loop {
        for command in [
            "cmd window fixed-to-user-rotation default",
            "settings put system accelerometer_rotation 1",
            "settings put system accelerometer_rotation 0",
            "settings put system user_rotation 1",
            "settings put system user_rotation 0",
        ] {
            shell(o, command)?;
        }
        let started = Instant::now();
        loop {
            let displays = shell(o, "dumpsys window displays")?;
            if upright(&displays) {
                return Ok(());
            }
            if started.elapsed() > Duration::from_secs(10) {
                let settings = shell(
                    o,
                    "echo accelerometer_rotation=$(settings get system accelerometer_rotation) \
                     user_rotation=$(settings get system user_rotation)",
                )?;
                let said =
                    format!("the window manager says {}, the settings {}", rotation_state(&displays), settings.trim());
                if round == 3 {
                    return Err(format!("the display's rotation isn't locked upright: {said}"));
                }
                println!("(the display's rotation isn't locked upright yet: {said}; the settings written again)");
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        round += 1;
    }
}

/// Whether `dumpsys window displays` says the default display's rotation is the user's, locked upright (its
/// DisplayRotation's "mUserRotationMode=USER_ROTATION_LOCKED mUserRotation=ROTATION_0 …" and
/// "mFixedToUserRotation=false": an app that asks for no orientation is shown upright, the sensor not asked).
fn upright(displays: &str) -> bool {
    let first = |prefix: &str| displays.lines().map(str::trim).find(|l| l.starts_with(prefix));
    first("mUserRotationMode=").is_some_and(|l| {
        l.split_whitespace().any(|w| w == "mUserRotationMode=USER_ROTATION_LOCKED")
            && l.split_whitespace().any(|w| w == "mUserRotation=ROTATION_0")
    }) && first("mFixedToUserRotation=").is_some_and(|l| l == "mFixedToUserRotation=false")
}

/// What the checks read of the device: its ABI (the headless program's) and its density (the shots' scale).
#[derive(Debug)]
struct Device {
    abi: String,
    scale: f32,
}

impl Device {
    fn read(o: &Options) -> Result<Device, String> {
        let abi = shell(o, "getprop ro.product.cpu.abi")?.trim().to_string();
        let density = density(&shell(o, "wm density")?).ok_or("wm density: no density")?;
        Ok(Device { abi, scale: density as f32 / 160.0 })
    }
}

/// `wm density`'s density (its override's, if it has one): "Physical density: 420", "Override density: 480".
fn density(text: &str) -> Option<u32> {
    let value = |label: &str| {
        text.lines().find_map(|l| l.trim().strip_prefix(label)).and_then(|v| v.trim().parse::<u32>().ok())
    };
    value("Override density:").or_else(|| value("Physical density:"))
}

/// A PNG's size.
fn size(path: &Path) -> Result<(usize, usize), String> {
    let picture = png::decode(&fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)?;
    Ok((picture.width, picture.height))
}

/// Where the Material tab's item is, in dp (the script's positions): the app shown with the shots' `options` (a
/// script that only waits), its tree dumped.
fn tab_position(o: &Options, device: &Device, options: &[(String, String)]) -> Result<(f32, f32), String> {
    start_scripted(&Options { options: options.to_vec(), ..o.clone() }, "wait 100000; quit")?;
    let node = wait_for(o, Duration::from_secs(30), |nodes| nodes.iter().find(|n| n.says(TAB)).cloned())?;
    let (x, y) = node.center();
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    Ok((x as f32 / device.scale, y as f32 / device.scale))
}

/// The app's shots by [`script`] and the headless run's at their size, in `out`/app and `out`/headless, compared.
fn shots_compared(workspace: &Path, o: &Options, device: &Device, out: &Path) -> Result<(), String> {
    let options: Vec<(String, String)> = [
        ("KOMPOZ_SCALE", device.scale.to_string()),
        ("KOMPOZ_LANGUAGE", "tr".into()),
        ("KOMPOZ_SYSTEM_INSETS", "0".into()),
        ("KOMPOZ_SYSTEM_PALETTE", "0".into()),
        ("KOMPOZ_SYSTEM_DEVICES", "0".into()),
    ]
    .map(|(name, value)| (name.to_string(), value))
    .to_vec();
    let tab = tab_position(o, device, &options)?;
    let script = script(tab);
    let app = out.join("app");
    shots(
        workspace,
        &Options { out: Some(app.clone()), script: Some(script.clone()), options: options.clone(), ..o.clone() },
    )?;
    let first = pngs(&app).into_iter().next().ok_or("the app made no shots")?;
    let (width, height) = size(&app.join(&first))?;
    drawn(&app.join(&first))?;
    let headless = out.join("headless");
    shots(
        workspace,
        &Options {
            out: Some(headless.clone()),
            script: Some(format!("resize {width} {height}; {script}")),
            options,
            headless: true,
            abis: vec![device.abi.clone()],
            ..o.clone()
        },
    )?;
    compare(&app, &headless)
}

/// The shot has pictures in it: more than one colour (a surface that is never drawn is black, or the window's).
fn drawn(path: &Path) -> Result<(), String> {
    let picture = png::decode(&fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)?;
    let mut colours = std::collections::BTreeSet::new();
    for pixel in picture.rgba.as_chunks::<4>().0.iter().step_by(97) {
        colours.insert([pixel[0], pixel[1], pixel[2]]);
    }
    if colours.len() > 8 {
        Ok(())
    } else {
        Err(format!("{}: nothing drawn ({} colours)", path.display(), colours.len()))
    }
}

/// Until the screen's tree (UI Automator's) has what `found` looks for, at most `timeout`.
fn wait_for<T>(o: &Options, timeout: Duration, found: impl Fn(&[UiNode]) -> Option<T>) -> Result<T, String> {
    let started = Instant::now();
    loop {
        // (A dump can fail while the app animates: tried again.)
        let nodes = dump_ui(o).and_then(|xml| ui_nodes(&xml)).unwrap_or_default();
        if let Some(t) = found(&nodes) {
            return Ok(t);
        }
        if started.elapsed() > timeout {
            let texts: Vec<&str> = nodes.iter().map(|n| n.text.as_str()).filter(|t| !t.is_empty()).collect();
            return Err(format!("not on the screen in {timeout:?}; its texts: {texts:?}"));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The app's node saying `text`, once it is on the screen.
fn wait_for_text(o: &Options, text: &str, timeout: Duration) -> Result<UiNode, String> {
    wait_for(o, timeout, |nodes| nodes.iter().find(|n| n.package == PACKAGE && n.says(text)).cloned())
        .map_err(|e| format!("\"{text}\" {e}"))
}

/// The probe clicks the Material tab, then the field, and waits for a field to have the focus (the docked search
/// bar's, opened in place: its frames come seconds later on an emulator's software GPU); once it says so (its log),
/// the IME is waited for — the keyboard shown, its connection the app's view's, the app's window the focused one (a
/// system dialog over it would take the keys) — and the text typed; the probe waits for the field to say it. A
/// failure says how the IME and the windows were, their dumps kept, with the screen when the keys didn't show
/// (`ime-screen.png`) and the probe's tree then (in `ime-probe.txt`).
///
/// An emulator's system can say an app isn't responding while the check runs (the launcher, as the emulator's runner
/// pressed a key into it before it had a window; or the app, its first frame on the software GPU longer than the
/// five seconds the system waits for its window's focus to be taken): its dialog takes the keyboard's focus, the
/// keys typed then go to it, and once answered "Wait" (the probe answers it, `anrwait`) the focus can be left
/// without a window for a while — another dialog five seconds later, and so on. When the check failed with such a
/// dialog shown during it, it is answered and the check run again, once, saying so; its first try's logcat kept
/// (`logcat-ime-first.txt`). A failure without one is the check's failure.
fn ime(o: &Options, out: &Path) -> Result<(), String> {
    let first = ime_once(o, out);
    let Err(first) = first else { return Ok(()) };
    let logcat =
        String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default())
            .into_owned();
    let not_responding = anr_dialogs(&logcat);
    if not_responding.is_empty() {
        return Err(first);
    }
    let _ = fs::write(out.join("logcat-ime-first.txt"), &logcat);
    println!(
        "ime: the system said these weren't responding during the check: {not_responding:?}; its dialog answered \
         \"Wait\" and the check run again. The first try:\n{first}"
    );
    let _ = dump_ui(o); // (a dialog still shown answered)
    ime_once(o, out).map_err(|again| format!("{again}\n(the second try; the first, with {not_responding:?}:\n{first})"))
}

/// The apps the system said weren't responding in `logcat`: its dialogs' windows (`Application Not Responding:
/// <package>`), ActivityManager's `ANR in <package>` and the probe's answers (`kompoz-probe: anr: <title>: Wait`),
/// each once.
pub(super) fn anr_dialogs(logcat: &str) -> Vec<String> {
    let mut apps: Vec<String> = Vec::new();
    for line in logcat.lines() {
        let app = if let Some((_, rest)) = line.split_once("Application Not Responding: ") {
            rest.split(|c: char| c.is_whitespace() || c == '}').next()
        } else if let Some((_, rest)) = line.split_once("ANR in ") {
            rest.split_whitespace().next()
        } else if let Some((_, rest)) = line.split_once("kompoz-probe: anr: ") {
            rest.rsplit_once(": Wait").map(|(title, _)| title.trim_start_matches("Application Not Responding: "))
        } else {
            None
        };
        if let Some(app) = app.filter(|a| !a.is_empty())
            && !apps.iter().any(|a| a == app)
        {
            apps.push(app.to_string());
        }
    }
    apps
}

/// One try of the IME check ([`ime`]).
fn ime_once(o: &Options, out: &Path) -> Result<(), String> {
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    adb(o, &["logcat", "-c"])?;
    let steps =
        format!("click:{TAB};wait:3000;click:~{FIELD};awaitfocus:30000;wait:1000;log:focused;await:{TYPED}=120000");
    let mut command = super::adb_command(o);
    let probe = command
        .args(["shell", &probe_command(o, &steps)])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("adb: {e}"))?;
    let started = Instant::now();
    let focused = loop {
        let log = adb_output(o, &["logcat", "-d", "-s", "kompoz-probe:*"], None).unwrap_or_default();
        if String::from_utf8_lossy(&log).contains("focused") {
            break true;
        }
        if started.elapsed() > Duration::from_secs(120) {
            break false;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let mut ime = Ime::default();
    let mut typed = Ok(());
    if focused {
        // (Each new state logged as it was read, with when: a failure's last read can be after the probe gave up
        // and the app went.)
        let started = Instant::now();
        let mut said = String::new();
        loop {
            ime = Ime::read(o);
            let now = ime.summary();
            if now != said {
                println!("ime: at {:.1} s: {now}", started.elapsed().as_secs_f32());
                said = now;
            }
            if ime.ready() || started.elapsed() > Duration::from_secs(60) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if ime.ready() {
            typed = type_key_by_key(o);
            // (The screen as the keys left it, while the probe still waits: what the field shows there and what the
            // probe's tree — its failure's dump — has may differ.)
            if typed.is_err()
                && let Ok(png) = adb_output(o, &["exec-out", "screencap", "-p"], None)
            {
                let _ = fs::write(out.join("ime-screen.png"), png);
            }
        }
    }
    let output = probe.wait_with_output().map_err(|e| format!("adb: {e}"))?;
    let output = String::from_utf8_lossy(&output.stdout).into_owned();
    fs::write(out.join("ime-probe.txt"), &output).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut problems = Vec::new();
    match probe_report(&output) {
        Ok(report) => println!("{report}"),
        Err(e) => problems.push(e),
    }
    if !focused {
        problems.push("the probe never said the field was focused".to_string());
    } else if !ime.ready() {
        problems.push("the IME wasn't ready to type into the field within 60 s".to_string());
    } else if let Err(e) = typed {
        problems.push(e);
    }
    if problems.is_empty() {
        return Ok(());
    }
    // (How it was: the IME's and the window manager's dumps beside the logcat, and the system's ANRs meanwhile.)
    let _ = fs::write(out.join("ime-input-method.txt"), &ime.input_method);
    let _ = fs::write(out.join("ime-windows.txt"), &ime.windows);
    let logcat = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
    let anrs = anr_dialogs(&String::from_utf8_lossy(&logcat));
    problems.push(format!("when typed: {}; not responding: {anrs:?}", ime.summary()));
    Err(problems.join("\n"))
}

/// [`TYPED`] typed a key at a time (`input text` of one character), each once the field shows the one before (the
/// probe logs `field: <text>` as the focused field's text changes), so a key lost says which and what the field
/// had. Not all at once: the keyboards compose the word before the caret after each key (LatinIME's and Gboard's
/// resumed suggestions: `setComposingRegion`), the next key ends that composition and starts the input method over
/// (Compose's `restartIme`), and `input text` injects its keys back to back — on CI's software GPU (seconds a
/// frame) they arrive while the keyboard restarts. A person types a key per frame or slower; so does this.
fn type_key_by_key(o: &Options) -> Result<(), String> {
    let mut shown = String::new();
    for (i, c) in TYPED.char_indices() {
        adb(o, &["shell", "input", "text", &c.to_string()])?;
        let want = &TYPED[..i + c.len_utf8()];
        let started = Instant::now();
        loop {
            let log = adb_output(o, &["logcat", "-d", "-s", "kompoz-probe:*"], None).unwrap_or_default();
            if let Some(last) = last_field_text(&String::from_utf8_lossy(&log)) {
                shown = last.to_string();
            }
            if shown == want {
                break;
            }
            if started.elapsed() > Duration::from_secs(20) {
                return Err(format!("typed \"{want}\" a key at a time, the field showed \"{shown}\" after 20 s"));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    Ok(())
}

/// The focused field's text the probe logged last (`… kompoz-probe: field: <text>`).
fn last_field_text(log: &str) -> Option<&str> {
    log.lines().filter_map(|l| l.split_once("kompoz-probe: field: ").map(|(_, t)| t.trim_end())).next_back()
}

/// What the IME and the window manager say (`dumpsys input_method`, `dumpsys window`).
#[derive(Default)]
struct Ime {
    input_method: String,
    windows: String,
}

impl Ime {
    fn read(o: &Options) -> Ime {
        Ime {
            input_method: shell(o, "dumpsys input_method").unwrap_or_default(),
            windows: shell(o, "dumpsys window").unwrap_or_default(),
        }
    }

    /// The keyboard shown, its connection served to the app's view, the app's window (`<package>/<activity>`) the
    /// focused one.
    fn ready(&self) -> bool {
        keyboard_shown(&self.input_method)
            && served_view(&self.input_method).is_some_and(|v| v.contains("KompozView"))
            && focused_window(&self.windows).is_some_and(|w| w.contains(&format!("{PACKAGE}/")))
    }

    fn summary(&self) -> String {
        format!(
            "keyboard shown {}, served view {:?}, focused window {:?}",
            keyboard_shown(&self.input_method),
            served_view(&self.input_method),
            focused_window(&self.windows)
        )
    }
}

/// `dumpsys input_method` says the keyboard is shown.
fn keyboard_shown(dump: &str) -> bool {
    dump.split_whitespace().any(|w| w == "mInputShown=true")
}

/// The view the IME's connection is served to: the input method manager's own `mServedView=` line (not one inside
/// a connection's description).
fn served_view(dump: &str) -> Option<&str> {
    dump.lines().map(str::trim).find_map(|l| l.strip_prefix("mServedView=")).filter(|v| *v != "null")
}

/// The window with the focus: `mCurrentFocus=Window{… <package>/<activity>}`.
pub(super) fn focused_window(dump: &str) -> Option<&str> {
    dump.lines().map(str::trim).find_map(|l| l.strip_prefix("mCurrentFocus=")).filter(|w| *w != "null")
}

/// The deep link opens the places screen: the app started by it (cold), then sent it while it runs.
fn deep_link(o: &Options) -> Result<(), String> {
    let view = ["shell", "am", "start", "-W", "-a", "android.intent.action.VIEW", "-d", PLACES_LINK, PACKAGE];
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    adb(o, &view)?;
    wait_for_text(o, PLACES_TEXT, Duration::from_secs(30)).map_err(|e| format!("cold: {e}"))?;
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
    wait_for_text(o, TAB, Duration::from_secs(30))?;
    adb(o, &view)?;
    wait_for_text(o, PLACES_TEXT, Duration::from_secs(30)).map_err(|e| format!("running: {e}"))?;
    Ok(())
}

/// The process killed in the background and the app relaunched: the tab chosen before is chosen again.
fn process_death(o: &Options) -> Result<(), String> {
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
    let tab = wait_for_text(o, TAB, Duration::from_secs(30))?;
    if tab.selected {
        return Err(format!("{TAB} is chosen at the start: the check would prove nothing"));
    }
    let (x, y) = tab.center();
    adb(o, &["shell", "input", "tap", &x.to_string(), &y.to_string()])?;
    let chosen = |nodes: &[UiNode]| nodes.iter().find(|n| n.package == PACKAGE && n.says(TAB) && n.selected).cloned();
    wait_for(o, Duration::from_secs(20), chosen).map_err(|e| format!("{TAB} not chosen by a tap: {e}"))?;
    // (Its state saved as it stops.)
    adb(o, &["shell", "input", "keyevent", "KEYCODE_HOME"])?;
    std::thread::sleep(Duration::from_secs(3));
    adb(o, &["shell", "am", "kill", PACKAGE])?;
    let started = Instant::now();
    while !shell(o, &format!("pidof {PACKAGE}")).unwrap_or_default().trim().is_empty() {
        if started.elapsed() > Duration::from_secs(15) {
            return Err("am kill: the process is still there".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
    wait_for(o, Duration::from_secs(30), chosen)
        .map_err(|e| format!("after the process died: {TAB} not chosen: {e}"))?;
    Ok(())
}

/// The display turned to landscape: the app's shots against the headless run's at that size (wider than high).
/// Every window follows the user's rotation for the check (`cmd window fixed-to-user-rotation`): the launcher, shown
/// between the app's runs, would turn the display upright again, and a run would start there. (A dialog of the
/// system's left on the screen is answered first: [`dump_ui`].)
fn rotation(workspace: &Path, o: &Options, device: &Device, out: &Path) -> Result<(), String> {
    dump_ui(o)?;
    shell(o, "cmd window fixed-to-user-rotation enabled")?;
    adb(o, &["shell", "settings", "put", "system", "user_rotation", "1"])?;
    let result = (|| {
        let started = Instant::now();
        while !shell(o, "dumpsys window displays")?.contains("mCurrentRotation=ROTATION_90") {
            if started.elapsed() > Duration::from_secs(15) {
                return Err("the display didn't turn".to_string());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        shots_compared(workspace, o, device, out)?;
        let first: PathBuf = out.join("app").join(pngs(&out.join("app")).into_iter().next().ok_or("no shots")?);
        let (width, height) = size(&first)?;
        if width <= height {
            return Err(format!("the landscape shot is {width}x{height}"));
        }
        Ok(())
    })();
    adb(o, &["shell", "settings", "put", "system", "user_rotation", "0"])?;
    shell(o, "cmd window fixed-to-user-rotation default")?;
    result
}

#[cfg(test)]
mod tests {
    use super::{
        Ime, anr_dialogs, density, focused_window, keyboard_shown, last_field_text, script, served_view, upright,
    };

    /// As AOSP 14's DisplayRotation writes its state into `dumpsys window displays` (cut).
    #[test]
    fn the_display_is_upright_when_the_users_rotation_is_locked_at_0_and_not_fixed() {
        let displays = "  DisplayRotation\n    mCurrentAppOrientation=SCREEN_ORIENTATION_UNSPECIFIED\n    \
            mUserRotationMode=USER_ROTATION_LOCKED mUserRotation=ROTATION_0 mCameraRotationMode=0 \
            mAllowAllRotations=unknown\n    mLidOpenRotation=-1\n    mFixedToUserRotation=false\n";
        assert!(upright(displays));
        assert!(!upright(&displays.replace("mUserRotation=ROTATION_0", "mUserRotation=ROTATION_90")));
        assert!(!upright(&displays.replace("USER_ROTATION_LOCKED", "USER_ROTATION_FREE")));
        assert!(!upright(&displays.replace("mFixedToUserRotation=false", "mFixedToUserRotation=true")));
        assert!(!upright("  mCurrentRotation=ROTATION_0\n"));
    }

    /// As CI's API 34 emulator logged them (cut): the dialog's window, ActivityManager's line, the probe's answer.
    #[test]
    fn the_apps_not_responding_are_read_from_the_log() {
        let log = "12-03 14:14:51.240   516   536 D CoreBackPreview: Window{b4d07b0 u0 Application Not Responding: \
            dev.kompozr.showcase}: Setting back callback OnBackInvokedCallbackInfo{mCallback=…}\n\
            12-03 05:59:05.657   522   546 W InputManager-JNI: Input channel object '21284a6 Application Not \
            Responding: com.google.android.apps.nexuslauncher (client)' was disposed\n\
            12-03 14:14:57.389   516   536 D CoreBackPreview: Window{b4d07b0 u0 Application Not Responding: \
            dev.kompozr.showcase}: Setting back callback null\n\
            12-03 14:15:02.100   516   540 E ActivityManager: ANR in com.android.systemui\n\
            12-03 14:15:03.000  5296  5321 I kompoz-probe: anr: Showcase isn't responding: Wait\n\
            12-03 14:15:04.000  5296  5321 I kompoz-probe: field: k\n";
        assert_eq!(
            anr_dialogs(log),
            [
                "dev.kompozr.showcase",
                "com.google.android.apps.nexuslauncher",
                "com.android.systemui",
                "Showcase isn't responding"
            ]
        );
        assert!(anr_dialogs("12-03 14:15:04.000  5296  5321 I kompoz-probe: field: k\n").is_empty());
    }

    #[test]
    fn densities_and_the_keyboard_are_read_from_their_dumps() {
        assert_eq!(density("Physical density: 420\n"), Some(420));
        assert_eq!(density("Physical density: 420\nOverride density: 480\n"), Some(480));
        assert_eq!(density("cmd: Can't find service: window\n"), None);
        let shown = "  mServedInputConnection=…\n  mInputShown=true mShowRequested=true\n";
        assert!(keyboard_shown(shown));
        assert!(!keyboard_shown("  mInputShown=false\n"));
        assert_eq!(
            script((330.0, 690.5)),
            "wait 60; shot start.png; click 330 690.5; wait 90; shot material.png; quit"
        );
    }

    /// As an API 34 emulator's `dumpsys input_method` and `dumpsys window` say them (cut).
    #[test]
    fn the_field_s_text_is_read_from_the_probe_s_log() {
        let log = "11-29 13:34:14.735  4030  4045 I kompoz-probe: focused\n\
            11-29 13:34:15.001  4030  4045 I kompoz-probe: field: k\n\
            11-29 13:34:15.402  4030  4045 I kompoz-probe: field: ko\r\n";
        assert_eq!(last_field_text(log), Some("ko"));
        assert_eq!(last_field_text("11-29 13:34:14.735  4030  4045 I kompoz-probe: focused\n"), None);
    }

    #[test]
    fn the_ime_is_ready_when_shown_served_to_the_app_and_its_window_focused() {
        let input_method = "    fallbackInputConnection=RemoteInputConnectionImpl{… mServedView=null}\n  \
            mInputShown=true\n  mServedView=dev.kompozr.KompozView{bc3fecc VFE...... .F...... 0,0-320,640}\n";
        let windows = "  mCurrentFocus=Window{7c3c69d u0 dev.kompozr.showcase/dev.kompozr.showcase.MainActivity}\n  \
            mFocusedApp=ActivityRecord{7411b05 u0 dev.kompozr.showcase/.MainActivity t10}\n";
        assert_eq!(served_view(input_method), Some("dev.kompozr.KompozView{bc3fecc VFE...... .F...... 0,0-320,640}"));
        assert!(focused_window(windows).is_some_and(|w| w.contains("dev.kompozr.showcase/")));
        let ime =
            |input_method: &str, windows: &str| Ime { input_method: input_method.into(), windows: windows.into() };
        assert!(ime(input_method, windows).ready());
        // A dialog over the app (its own "isn't responding" too) takes the keys; no view served, or the keyboard
        // hidden: not ready.
        let dialog = "  mCurrentFocus=Window{1a2b u0 Application Not Responding: dev.kompozr.showcase}\n";
        assert!(!ime(input_method, dialog).ready());
        assert!(!ime("  mInputShown=true\n  mServedView=null\n", windows).ready());
        assert!(!ime(&input_method.replace("mInputShown=true", "mInputShown=false"), windows).ready());
    }
}
