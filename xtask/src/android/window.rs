//! `cargo xtask android window-check`: a video's window on Android checked on a device or an emulator —
//! examples/videowindow's app (the showcase's Gradle project with `-Pkompozr.crate=videowindow`:
//! dev.kompozr.showcase.videowindow) started with its check asked for (a file `kompoz-window-check` in its files),
//! its log followed: at each step it says ("kompoz: window check: step <name> <details>") this tool looks from outside
//! and then says it did (a file `kompoz-window-step-<name>`), until the app says "passed" or "FAILED":
//!
//! - `surface`: the screen's pixels where the app says its parts are — an external surface's picture behind the app's
//!   content (magenta, through the hole the app left: KompozView translucent), the app's controls over it (green),
//!   an embedded surface's picture drawn as content (cyan), the app's background —, and the window's brightness
//!   (0.25, `dumpsys window`'s `sbrt`);
//! - `opaque`: the surfaces gone, the app's background where the picture was (no hole left);
//! - (the app's own: landscape and the system bars hidden while it asks, portrait and the bars back after)
//! - `leave`: HOME pressed: the app enters picture-in-picture by itself (its parameters' auto-enter);
//! - `action`: picture-in-picture's window tapped, its menu's action pressed ("Play video": the app's `on_click`);
//! - `back`, `back2`: the activity started again (out of picture-in-picture); between them the app enters it itself.

use super::{Options, adb, adb_output, quoted, sdk};
use kompoz_api_index::png;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase.videowindow";
const ACTIVITY: &str = "dev.kompozr.showcase.videowindow/dev.kompozr.showcase.MainActivity";

// The colours the app shows (examples/videowindow's PICTURE, CONTROLS, EMBEDDED, BACKGROUND).
const PICTURE: [u8; 3] = [255, 0, 255];
const CONTROLS: [u8; 3] = [0, 0xC0, 0];
const EMBEDDED: [u8; 3] = [0, 255, 255];
const BACKGROUND: [u8; 3] = [0x20, 0x30, 0x40];

/// The videowindow app's debug APK for the device's ABI (or `--abi`'s).
fn build(workspace: &Path, o: &Options, abi: &str) -> Result<PathBuf, String> {
    let project = super::project(workspace);
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let abis = if o.abis.is_empty() { abi.to_string() } else { o.abis.join(",") };
    let status = Command::new(&gradlew)
        .current_dir(&project)
        .args(["--offline", "--no-daemon", "assembleDebug", "-Pkompozr.crate=videowindow"])
        .arg(format!("-Pkompozr.abis={abis}"))
        .env("ANDROID_HOME", sdk())
        .status()
        .map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    Ok(project.join("app/build/outputs/apk/debug/app-debug.apk"))
}

/// `command` run by `sh` as the app, its output.
fn run_as(o: &Options, command: &str) -> Result<Vec<u8>, String> {
    adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None)
}

fn shell(o: &Options, command: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&adb_output(o, &["shell", command], None)?).into_owned())
}

/// The check's result in the app's log, if it has one.
fn verdict(log: &str) -> Option<Result<(), String>> {
    if log.contains("kompoz: window check: passed") {
        Some(Ok(()))
    } else if let Some(at) = log.find("kompoz: window check: FAILED") {
        let line = log[at..].lines().next().unwrap_or("");
        Some(Err(line.to_string()))
    } else if log.contains("kompoz: a panic in") {
        Some(Err("the app panicked".into()))
    } else {
        None
    }
}

/// The steps the app said, in order: each one's name and details.
fn steps(log: &str) -> Vec<(String, String)> {
    log.lines()
        .filter_map(|l| l.split_once("kompoz: window check: step ").map(|(_, s)| s.trim()))
        .map(|s| match s.split_once(' ') {
            Some((name, details)) => (name.to_string(), details.trim().to_string()),
            None => (s.to_string(), String::new()),
        })
        .collect()
}

/// The points a step's details name (`picture=540,700 controls=…`).
fn probes(details: &str) -> Vec<(String, i32, i32)> {
    details
        .split_whitespace()
        .filter_map(|p| {
            let (name, at) = p.split_once('=')?;
            let (x, y) = at.split_once(',')?;
            Some((name.to_string(), x.parse().ok()?, y.parse().ok()?))
        })
        .collect()
}

/// Whether `pixel` is `want` (within what the compositor's blending and the display's encoding may move it).
fn near(pixel: [u8; 3], want: [u8; 3]) -> bool {
    pixel.iter().zip(want).all(|(&p, w)| (p as i32 - w as i32).abs() <= 24)
}

/// The screen now.
fn screen(o: &Options) -> Result<png::Picture, String> {
    png::decode(&adb_output(o, &["exec-out", "screencap", "-p"], None)?)
}

fn pixel(picture: &png::Picture, x: i32, y: i32) -> Option<[u8; 3]> {
    if x < 0 || y < 0 || x as usize >= picture.width || y as usize >= picture.height {
        return None;
    }
    let at = (y as usize * picture.width + x as usize) * 4;
    Some([picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2]])
}

/// Each of `want`'s probes the colour it should be on the screen (tried for ten seconds: the compositor's frame
/// may lag the app's); the screen kept in `out` as `name.png`.
///
/// On an emulator the system can say an app isn't responding as the app starts (the launcher, as the emulator's
/// runner pressed a key into it before it had a window; or the app itself: its first frame on the software GPU longer
/// than the five seconds the system waits for its window's focus): its dialog dims what is behind it to 40 % and
/// covers its middle (on CI's 320 × 640 emulator the picture was seen at 40 % magenta, the controls, the embedded
/// picture and the background in the dialog's light grey, for the whole ten seconds). While the probes are wrong,
/// the screen's tree is looked at for such a dialog — by its "Wait" button, not by the window with the focus: in run
/// 50581626932 `dumpsys window` named the launcher as focused with the dialog's dimming on the screen — and it is
/// answered and the ten seconds start again (three dialogs at most). A failure says which window had the focus,
/// which windows were visible and which apps the log says weren't responding; the window manager's dump and the
/// screen's tree are kept in `out` beside the screen (`name-window.txt`, `name-ui.xml`).
fn colours(
    o: &Options,
    details: &str,
    want: &[(&str, [u8; 3])],
    out: &Option<PathBuf>,
    name: &str,
) -> Result<(), String> {
    let points = probes(details);
    let emulator = super::is_emulator(o);
    let started = Instant::now();
    let mut until = started + Duration::from_secs(10);
    let mut answered = 0;
    loop {
        let picture = screen(o)?;
        let mut wrong = Vec::new();
        for (probe, colour) in want {
            let Some((_, x, y)) = points.iter().find(|(n, _, _)| n == probe) else {
                return Err(format!("the app named no {probe} point: {details}"));
            };
            match pixel(&picture, *x, *y) {
                Some(p) if near(p, *colour) => {}
                found => wrong.push(format!("{probe} at {x},{y}: {found:?}, not {colour:?}")),
            }
        }
        // (a second's grace first: the compositor's frame lagging the app's is the common case, a dump costs seconds)
        let ui = if !wrong.is_empty() && started.elapsed() > Duration::from_secs(1) {
            super::dump_once(o).ok()
        } else {
            None
        };
        if emulator
            && answered < 3
            && let Some(xml) = &ui
            && let Some(title) = super::answer_not_responding(o, xml)?
        {
            println!("  {name}: the system's dialog over the app ({title}) answered \"Wait\"");
            answered += 1;
            std::thread::sleep(Duration::from_secs(1));
            until = Instant::now() + Duration::from_secs(10);
            continue;
        }
        if wrong.is_empty() || Instant::now() > until {
            if let Some(out) = out {
                let _ = std::fs::write(out.join(format!("{name}.png")), png::encode(&picture));
            }
            if wrong.is_empty() {
                println!("  {name}: {want:?} as they should be");
                return Ok(());
            }
            return Err(format!("{name}: {}{}", wrong.join("; "), why(o, out, name, ui.as_deref())));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// What a failed look at the screen says of the windows (for a failure's message): the one with the focus, the app
/// with the focus, the visible windows (top first) and the apps the log says weren't responding; the window
/// manager's dump and the screen's tree (`ui`) kept in `out`.
fn why(o: &Options, out: &Option<PathBuf>, name: &str, ui: Option<&str>) -> String {
    let windows = shell(o, "dumpsys window").unwrap_or_default();
    let logcat = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d"], None).unwrap_or_default()).into_owned();
    if let Some(out) = out {
        let _ = std::fs::write(out.join(format!("{name}-window.txt")), &windows);
        if let Some(ui) = ui {
            let _ = std::fs::write(out.join(format!("{name}-ui.xml")), ui);
        }
    }
    let focus = super::ci::focused_window(&windows).unwrap_or("none");
    let app = focused_app(&windows).unwrap_or("none");
    format!(
        " (the window with the focus: {focus}; the app with the focus: {app}; the visible windows, top first: {:?}; \
         not responding, the log says: {:?})",
        visible_windows(&windows),
        super::ci::anr_dialogs(&logcat)
    )
}

/// The app with the focus (`dumpsys window`'s `mFocusedApp`), if any.
fn focused_app(dump: &str) -> Option<&str> {
    dump.lines().map(str::trim).find_map(|l| l.strip_prefix("mFocusedApp=")).filter(|w| *w != "null")
}

/// The windows `dumpsys window` says are visible, top first: each `Window #<n> Window{<id> u0 <title>}:` whose block
/// says `isVisible=true`, its title.
fn visible_windows(dump: &str) -> Vec<&str> {
    let mut visible = Vec::new();
    let mut current = None;
    for line in dump.lines().map(str::trim) {
        if line.starts_with("Window #") {
            // ("Window{b177b11 u0 <title>}:": the title)
            current = line
                .split_once("Window{")
                .and_then(|(_, w)| w.rsplit_once('}'))
                .map(|(w, _)| w.splitn(3, ' ').nth(2).unwrap_or(w));
        } else if let Some(title) = current
            && line.split_whitespace().any(|w| w == "isVisible=true")
        {
            visible.push(title);
            current = None;
        }
    }
    visible
}

/// The picture-in-picture window's bounds in `dumpsys activity activities` (its pinned task's
/// `mBounds=Rect(l, t - r, b)`).
fn pinned_bounds(text: &str) -> Option<[i32; 4]> {
    let mut pinned = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("* Task{") {
            pinned = l.contains("mode=pinned");
        }
        if pinned && let Some(at) = l.find("mBounds=Rect(") {
            let numbers: Vec<i32> = l[at + "mBounds=Rect(".len()..]
                .split(|c: char| !(c.is_ascii_digit() || c == '-'))
                .filter(|n| !n.is_empty() && *n != "-")
                .filter_map(|n| n.parse().ok())
                .take(4)
                .collect();
            if let Ok(b) = <[i32; 4]>::try_from(numbers)
                && b[2] > b[0]
                && b[3] > b[1]
            {
                return Some(b);
            }
        }
    }
    None
}

/// The screen's density (px a dp: `wm density`'s, over 160).
fn density(o: &Options) -> f32 {
    let text = shell(o, "wm density").unwrap_or_default();
    // ("Physical density: 440", maybe an "Override density" after it: the last one is in effect)
    let dpi = text.lines().filter_map(|l| l.rsplit(':').next()?.trim().parse::<f32>().ok()).next_back();
    dpi.map_or(2.75, |d| d / 160.0)
}

/// Presses picture-in-picture's one action: its window tapped (the system's menu shown over it: AOSP's PipMenuView,
/// not one UI Automator sees), then the action's button, centred at the window's bottom (24 dp up: the menu's
/// actions row of one); tried again, the menu let go first, until the app says it was pressed (`pressed`), for 40 s.
fn press_action(o: &Options, pressed: &dyn Fn() -> bool) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(40);
    let dp = density(o);
    while Instant::now() < until {
        let text = shell(o, "dumpsys activity activities")?;
        let Some(b) = pinned_bounds(&text) else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        let (cx, cy) = ((b[0] + b[2]) / 2, (b[1] + b[3]) / 2);
        let ay = b[3] - (24.0 * dp).round() as i32;
        println!("  picture-in-picture at {b:?}: its window tapped, then its action at {cx},{ay}");
        adb(o, &["shell", "input", "tap", &cx.to_string(), &cy.to_string()])?;
        std::thread::sleep(Duration::from_millis(1200));
        adb(o, &["shell", "input", "tap", &cx.to_string(), &ay.to_string()])?;
        // (the menu hides by itself after a while: the next try taps a window without it, not its middle button)
        for _ in 0..6 {
            std::thread::sleep(Duration::from_secs(1));
            if pressed() {
                return Ok(());
            }
        }
    }
    Err("picture-in-picture's action wasn't pressed (its menu's button)".into())
}

/// What the tool does at a step, before it says it did.
fn act(o: &Options, name: &str, details: &str) -> Result<(), String> {
    let log = || {
        String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None).unwrap_or_default())
            .into_owned()
    };
    match name {
        "surface" => {
            let want =
                [("picture", PICTURE), ("controls", CONTROLS), ("embedded", EMBEDDED), ("background", BACKGROUND)];
            colours(o, details, &want, &o.out, "window-surface")?;
            let windows = shell(o, "dumpsys window windows")?;
            if !windows.contains("sbrt=0.25") {
                return Err("the window's brightness isn't 0.25 (no sbrt=0.25 in dumpsys window)".into());
            }
            println!("  the window's brightness 0.25");
            Ok(())
        }
        "opaque" => colours(o, details, &[("picture", BACKGROUND), ("controls", BACKGROUND)], &o.out, "window-opaque"),
        "leave" => adb(o, &["shell", "input", "keyevent", "KEYCODE_HOME"]),
        "action" => press_action(o, &|| log().contains("kompoz: window check: its action pressed")),
        "back" | "back2" => adb(o, &["shell", "am", "start", "-n", ACTIVITY]).map(|_| ()),
        other => Err(format!("a step this tool doesn't know: {other}")),
    }
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    super::ci::boot(o)?;
    super::ci::prepare(o)?;
    let abi =
        String::from_utf8_lossy(&adb_output(o, &["shell", "getprop ro.product.cpu.abi"], None)?).trim().to_string();
    let apk = match &o.apk {
        Some(apk) => apk.clone(),
        None => build(workspace, o, &abi)?,
    };
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
    }
    let _ = adb(o, &["uninstall", PACKAGE]);
    adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    run_as(o, "mkdir -p files && rm -f files/kompoz-window-step-* && touch files/kompoz-window-check")?;
    adb(o, &["logcat", "-c"])?;
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
    let started = Instant::now();
    let timeout = o.timeout.min(Duration::from_secs(420)).max(Duration::from_secs(240));
    let mut done = 0;
    let result = loop {
        let log = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None)?).into_owned();
        let said = steps(&log);
        if let Some((name, details)) = said.get(done) {
            println!("step {name} {details}");
            if let Err(e) = act(o, name, details) {
                break Err(format!("{e}; its log:\n{log}"));
            }
            run_as(o, &format!("touch files/kompoz-window-step-{name}"))?;
            done += 1;
            continue;
        }
        if let Some(result) = verdict(&log) {
            for line in log.lines().filter(|l| l.contains("window check")) {
                println!("{line}");
            }
            break result.map_err(|e| format!("{e}; its log:\n{log}"));
        }
        let alive = adb_output(o, &["shell", "pidof", PACKAGE], None).is_ok_and(|p| !p.trim_ascii().is_empty());
        if !alive && started.elapsed() > Duration::from_secs(5) {
            let all = adb_output(o, &["logcat", "-d", "-v", "threadtime", "-s", "AndroidRuntime:E", "kompoz:*"], None)
                .unwrap_or_default();
            break Err(format!("the app ended without a verdict; its log:\n{}", String::from_utf8_lossy(&all)));
        }
        if started.elapsed() > timeout {
            break Err(format!("no verdict in {timeout:?}; its log:\n{log}"));
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    if let Some(out) = &o.out {
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let _ = std::fs::write(out.join("logcat-window.txt"), log);
    }
    let _ = run_as(o, "rm -f files/kompoz-window-check files/kompoz-window-step-*");
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apps_steps_and_verdict_are_read_from_its_log() {
        let log = "I kompoz: window check: surfaces: [\"created 1080x660\"]\n\
                   I kompoz: window check: step surface picture=540,430 controls=540,846 embedded=176,1010 background=356,1010\n\
                   I kompoz: window check: step leave \n\
                   I kompoz: window check: step action Play video\n";
        let s = steps(log);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].0, "surface");
        assert_eq!(
            probes(&s[0].1),
            [
                ("picture".to_string(), 540, 430),
                ("controls".to_string(), 540, 846),
                ("embedded".to_string(), 176, 1010),
                ("background".to_string(), 356, 1010),
            ]
        );
        assert_eq!((s[1].0.as_str(), s[1].1.as_str()), ("leave", ""));
        assert_eq!((s[2].0.as_str(), s[2].1.as_str()), ("action", "Play video"));
        assert_eq!(verdict(log), None);
        assert_eq!(verdict("I kompoz: window check: passed\n"), Some(Ok(())));
        assert!(verdict("E kompoz: window check: FAILED: timed out\n").is_some_and(|r| r.is_err()));
    }

    #[test]
    fn the_pinned_tasks_bounds_are_read() {
        let text = "  * Task{1a2b #93 type=standard A=10142:dev.kompozr.showcase.videowindow U=0 visible=true \
                    mode=fullscreen translucent=false sz=1}\n    mBounds=Rect(0, 0 - 1080, 2340)\n\
                    * Task{9415c93 #94 type=standard A=10142:x U=0 visible=true visibleRequested=true mode=pinned \
                    translucent=false sz=1}\n    mBounds=Rect(441, 1681 - 1036, 2016)\n";
        assert_eq!(pinned_bounds(text), Some([441, 1681, 1036, 2016]));
        assert_eq!(pinned_bounds("* Task{1 mode=fullscreen}\n mBounds=Rect(0, 0 - 1080, 2340)\n"), None);
    }

    /// As an API 34 emulator's `dumpsys window` says them (cut): a dialog over the app, the launcher focused.
    #[test]
    fn the_windows_shown_and_focused_are_read() {
        let dump = "  Window #0 Window{1a2b u0 Application Not Responding: com.google.android.apps.nexuslauncher}:\n\
            \x20   mDisplayId=0 rootTaskId=1\n\
            \x20   isOnScreen=true\n\
            \x20   isVisible=true\n\
            \x20 Window #1 Window{7c3c u0 dev.kompozr.showcase.videowindow/dev.kompozr.showcase.MainActivity}:\n\
            \x20   isVisible=true\n\
            \x20 Window #2 Window{b177b11 u0 com.google.android.apps.nexuslauncher/.NexusLauncherActivity}:\n\
            \x20   isVisible=false\n\
            \x20 mCurrentFocus=Window{b177b11 u0 com.google.android.apps.nexuslauncher/.NexusLauncherActivity}\n\
            \x20 mFocusedApp=ActivityRecord{5d6e u0 dev.kompozr.showcase.videowindow/.MainActivity t9}\n";
        assert_eq!(
            visible_windows(dump),
            [
                "Application Not Responding: com.google.android.apps.nexuslauncher",
                "dev.kompozr.showcase.videowindow/dev.kompozr.showcase.MainActivity"
            ]
        );
        assert!(super::super::ci::focused_window(dump).is_some_and(|f| f.contains("NexusLauncherActivity")));
        assert_eq!(
            focused_app(dump),
            Some("ActivityRecord{5d6e u0 dev.kompozr.showcase.videowindow/.MainActivity t9}")
        );
        assert_eq!(focused_app("  mFocusedApp=null\n"), None);
        assert!(visible_windows("  mCurrentFocus=null\n").is_empty());
    }

    #[test]
    fn colours_are_near_within_the_compositors_rounding() {
        assert!(near([250, 8, 255], PICTURE));
        assert!(!near([200, 0, 255], PICTURE));
        let picture = png::Picture { width: 2, height: 1, rgba: vec![1, 2, 3, 255, 4, 5, 6, 255] };
        assert_eq!(pixel(&picture, 1, 0), Some([4, 5, 6]));
        assert_eq!(pixel(&picture, 2, 0), None);
    }
}
