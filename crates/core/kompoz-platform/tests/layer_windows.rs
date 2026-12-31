//! A `Window(layer = …)` on a real Wayland compositor (`KOMPOZ_DISPLAY_TESTS=1` with `WAYLAND_DISPLAY` set: the
//! session's own compositor, as it is; skipped otherwise), run in a process of its own (this test run again) with a
//! script, briefly: a panel at the top of its screen reserving its height is as wide as the screen (its width the
//! compositor's, told by its configure), and drawn; and with layer-shell ignored
//! (`KOMPOZ_WAYLAND_IGNORE=zwlr_layer_shell_v1`, as on GNOME) the layer opens as a plain window, drawn, the app ending
//! well. (stage 21) And on a kwin of the test's own with two virtual outputs (`kwin_wayland` and `kscreen-doctor` on
//! the PATH; skipped, said so, otherwise): the outputs turned off in turn (`kscreen-doctor`, as a monitor unplugged),
//! the panel's layer surface closed by the compositor each time it is on the one that goes, is opened again (its
//! renderer started afresh: the app's window and content kept, the app never closed by it) on the other, still drawn
//! at the end. (KWin refuses to turn every output off: the wait for one to come back is the unit tests'.)

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_platform::App;
use kompoz_runtime::*;
use kompoz_ui::Modifier;
use kompoz_ui::window::{ApplicationScope, FrameWindowScope, LayerAnchor, Window, WindowLayer, remember_window_state};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const CHILD: &str = "KOMPOZ_LAYER_WINDOWS_CHILD";
/// The panel's title (what the script reaches it by).
const TITLE: &str = "Tamga";

/// The screens' widths, their pixels (each output's current mode, turned as the output is), as the compositor tells a
/// client of its own.
#[cfg(target_os = "linux")]
fn screen_widths() -> Vec<i32> {
    use kompoz_platform::linux::wayland::ffi::{Connection, Object, ObjectId};
    use kompoz_platform::linux::wayland::generated::{self as wl, Event as E};
    use std::collections::HashMap;
    let connection = Connection::connect().expect("the compositor");
    let registry = connection.display().get_registry().expect("the registry");
    connection.roundtrip().unwrap();
    let mut outputs: Vec<wl::WlOutput> = Vec::new();
    while let Some(raw) = connection.take_event() {
        if let Some((_, E::WlRegistry(wl::WlRegistryEvent::Global { name, interface, version }))) =
            wl::Event::decode(raw)
            && interface == "wl_output"
            && let Some(output) = registry.bind::<wl::WlOutput>(name, version.min(2))
        {
            outputs.push(output);
        }
    }
    connection.roundtrip().unwrap();
    // (id: the current mode's size, whether it is turned a quarter)
    let mut told: HashMap<ObjectId, ((i32, i32), bool)> = HashMap::new();
    while let Some(raw) = connection.take_event() {
        match wl::Event::decode(raw) {
            Some((id, E::WlOutput(wl::WlOutputEvent::Mode { flags, width, height, .. })))
                if flags.0 & wl::WlOutputMode::CURRENT.0 != 0 =>
            {
                told.entry(id).or_default().0 = (width, height);
            }
            Some((id, E::WlOutput(wl::WlOutputEvent::Geometry { transform, .. }))) => {
                told.entry(id).or_default().1 = transform.0 % 2 == 1; // (90 and 270, flipped or not)
            }
            _ => {}
        }
    }
    outputs.iter().filter_map(|o| told.get(&o.id())).map(|&((w, h), turned)| if turned { h } else { w }).collect()
}

#[cfg(not(target_os = "linux"))]
fn screen_widths() -> Vec<i32> {
    Vec::new()
}

/// A panel at the top of its screen, 36 dp high, reserving its height (namespace: the app's title, "tamga"); its
/// window's width (px) said each time it is composed with it; closed, the app ends.
fn panel(app: &ApplicationScope) {
    let app = app.clone();
    kompozable_block!({
        let app = app.clone();
        Window(
            on_close_request = move || app.exit_application(),
            title = TITLE.to_string(),
            layer = Some(named_args!(WindowLayer(anchor = LayerAnchor::Top, reserve_space = true))),
            state = remember_window_state(size = DpSize(400.dp(), 36.dp())),
            content = |_: &FrameWindowScope| {
                let size = kompoz_ui::platform::LocalWindowInfo.current().container_size();
                SideEffect(move || eprintln!("kompoz-test: layer width {}", size.width));
                Box(modifier = Modifier.fill_max_size().background(Color::Green));
            },
        );
    });
}

fn lavapipe_icd() -> String {
    let dir = Path::new("/usr/share/vulkan/icd.d");
    ["lvp_icd.json".to_string(), format!("lvp_icd.{}.json", std::env::consts::ARCH)]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.exists())
        .map(|path| path.display().to_string())
        .expect("lavapipe (Mesa's lvp_icd.json) for the display tests")
}

/// A directory of the test's own, empty.
fn work(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kompoz-layer-windows-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The panel run with `script` (and `env`) in `dir`: what it logged, once it ended well (within 60 s).
fn run_panel(dir: &Path, script: &str, env: &[(&str, &str)]) -> String {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .current_dir(dir)
        .env(CHILD, "panel")
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", "wayland")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("VK_DRIVER_FILES", lavapipe_icd())
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("KOMPOZ_SCALE")
        .env_remove("KOMPOZ_WAYLAND_IGNORE")
        .env_remove("DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for (name, value) in env {
        command.env(name, value);
    }
    let mut child = command.spawn().expect("the app starts");
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the app's status") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the app didn't quit within 60 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    if let Some(mut e) = child.stderr.take() {
        use std::io::Read;
        let _ = e.read_to_string(&mut stderr);
    }
    assert!(status.success(), "the app failed ({status}):\n{stderr}");
    for wrong in ["the connection broke", "GPU validation:", "panicked"] {
        assert!(!stderr.contains(wrong), "{wrong}:\n{stderr}");
    }
    stderr
}

/// The script: a few frames, the panel's shot, the app ended.
fn script(dir: &Path) -> String {
    format!("wait 10; @{TITLE}: shot {}; wait 2; quit", dir.join("layer.png").display())
}

/// Its shot drawn: green.
fn drawn(dir: &Path, out: &str) -> (i32, i32) {
    let bytes = std::fs::read(dir.join("layer.png")).unwrap_or_else(|e| panic!("the panel's shot ({e}):\n{out}"));
    let image = decode_png(&bytes).expect("the shot decodes");
    let i = (((image.height / 2) * image.width + image.width / 2) * 4) as usize;
    assert_eq!(image.rgba[i..i + 3], [0, 255, 0], "the panel drawn green:\n{out}");
    (image.width, image.height)
}

/// The widths the panel said it had.
fn widths(out: &str) -> Vec<i32> {
    out.lines().filter_map(|l| l.strip_prefix("kompoz-test: layer width ")).filter_map(|w| w.parse().ok()).collect()
}

/// (Focus 1) A panel at the top reserving its height spans its screen: its width (px) the screen's.
fn a_top_panel_spans_its_screen() {
    let dir = work("panel");
    let out = run_panel(&dir, &script(&dir), &[]);
    let screens = screen_widths();
    let said = widths(&out);
    eprintln!("screens' widths (px): {screens:?}; the panel's: {said:?}");
    let last = *said.last().unwrap_or_else(|| panic!("the panel said its width:\n{out}"));
    assert!(screens.contains(&last), "the panel ({last} px) is as wide as its screen ({screens:?}):\n{out}");
    let (width, _) = drawn(&dir, &out);
    assert_eq!(width, last, "its frame is that wide");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (Focus 3) Without layer-shell (as on GNOME) the layer is a plain window: opened, drawn, the app ending well.
fn a_layer_without_layer_shell_opens_plain() {
    let dir = work("plain");
    let out = run_panel(&dir, &script(&dir), &[("KOMPOZ_WAYLAND_IGNORE", "zwlr_layer_shell_v1")]);
    assert!(out.contains("no wlr-layer-shell"), "said once that it opens plain:\n{out}");
    assert_eq!(out.matches("no wlr-layer-shell").count(), 1, "once:\n{out}");
    eprintln!("the plain window's widths (px): {:?}", widths(&out));
    drawn(&dir, &out);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether `program` runs (on the PATH).
fn found(program: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {program}")])
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// (stage 21) A kwin_wayland of the test's own, two virtual outputs side by side (`Virtual-0`, `Virtual-1`), on a
/// session bus and configuration of its own; stopped (its whole process group) when dropped.
struct TwoOutputs {
    child: std::process::Child,
    socket: String,
    bus: String,
    dir: PathBuf,
}

impl TwoOutputs {
    fn start(dir: &Path) -> TwoOutputs {
        let socket = format!("kompoz-layer-outputs-{}", std::process::id());
        for d in ["config", "data", "cache"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let mut c = Command::new("dbus-run-session");
        c.args(["--", "sh", "-c", "echo \"$DBUS_SESSION_BUS_ADDRESS\" > \"$0\"; exec \"$@\""]).arg(dir.join("bus"));
        c.args(["kwin_wayland", "--virtual", "--no-lockscreen", "--no-global-shortcuts", "--no-kactivities"]);
        c.args(["--width", "800", "--height", "600", "--output-count", "2", "--socket", &socket]);
        c.env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(dir.join("compositor.log")).unwrap());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        let child = c.spawn().expect("dbus-run-session and kwin_wayland");
        let runtime = PathBuf::from(std::env::var("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR"));
        let start = Instant::now();
        while !runtime.join(&socket).exists() || !dir.join("bus").exists() {
            assert!(start.elapsed() < Duration::from_secs(20), "kwin didn't start (see compositor.log)");
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_millis(500)); // (its outputs set up)
        let bus = std::fs::read_to_string(dir.join("bus")).unwrap().trim().to_string();
        TwoOutputs { child, socket, bus, dir: dir.to_path_buf() }
    }

    /// `kscreen-doctor` with `settings` on this kwin (`output.Virtual-0.disable` …): whether it did them.
    fn screens(&self, settings: &[&str]) -> bool {
        let status = Command::new("timeout")
            .arg("20")
            .arg("kscreen-doctor")
            .args(settings)
            .env("WAYLAND_DISPLAY", &self.socket)
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus)
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("QT_QPA_PLATFORM", "wayland")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        std::thread::sleep(Duration::from_millis(1500)); // (the outputs changed, the panel opened again)
        status.is_ok_and(|s| s.success())
    }
}

impl Drop for TwoOutputs {
    fn drop(&mut self) {
        let group = format!("-{}", self.child.id());
        let _ = Command::new("kill").args(["-TERM", "--", &group]).status();
        let _ = self.child.wait();
    }
}

/// (stage 21) The panel's layer surface closed by the compositor as its output goes (wlr-layer-shell's `closed`) is
/// opened again — never closed: its `on_close_request` would end the app before its shot — on the output left; its
/// renderer started afresh each time (the app's window and content kept), the panel drawn at the end.
fn a_panel_whose_output_goes_is_opened_again() {
    if !found("kwin_wayland") || !found("kscreen-doctor") {
        eprintln!("skipped: kwin_wayland and kscreen-doctor are needed for the outputs to go and come");
        return;
    }
    let dir = work("outputs");
    let kwin = TwoOutputs::start(&dir);
    let shot = dir.join("layer.png");
    let script = format!("wait 10; sleep 20000; wait 10; @{TITLE}: shot {}; wait 2; quit", shot.display());
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .current_dir(&dir)
        .env(CHILD, "panel")
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", "wayland")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("VK_DRIVER_FILES", lavapipe_icd())
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("WAYLAND_DISPLAY", &kwin.socket)
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("KOMPOZ_SCALE")
        .env_remove("KOMPOZ_WAYLAND_IGNORE")
        .env_remove("DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("the app starts");
    // (what it logs, read as it comes)
    let log = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let reader = {
        let (log, stderr) = (log.clone(), child.stderr.take().unwrap());
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut log = log.lock().unwrap();
                log.push_str(&line);
                log.push('\n');
            }
        })
    };
    let renderers = || log.lock().unwrap().matches("kompoz: renderer:").count();
    let start = Instant::now();
    while renderers() < 2 {
        // (the app's composition's renderer, then the panel's)
        assert!(start.elapsed() < Duration::from_secs(30), "the panel didn't open:\n{}", log.lock().unwrap());
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(1000)); // (shown)
    let opened = renderers();
    // Each output off in turn (the panel on one of them: closed once at least).
    for settings in [
        &["output.Virtual-0.disable"][..],
        &["output.Virtual-0.enable"],
        &["output.Virtual-1.disable"],
        &["output.Virtual-1.enable"],
    ] {
        assert!(kwin.screens(settings), "kscreen-doctor {settings:?}");
    }
    let again = renderers();
    assert!(
        again > opened,
        "the panel opened again as its output went ({opened} renderers, then {again}):\n{}",
        log.lock().unwrap()
    );
    eprintln!("renderers: {opened} as the panel opened, {again} after its outputs went in turn");
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the app's status") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the app didn't quit within 60 s:\n{}", log.lock().unwrap());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = reader.join();
    let out = log.lock().unwrap().clone();
    assert!(status.success(), "the app failed ({status}):\n{out}");
    for wrong in ["the connection broke", "GPU validation:", "panicked"] {
        assert!(!out.contains(wrong), "{wrong}:\n{out}");
    }
    drawn(&dir, &out);
    drop(kwin);
    let _ = std::fs::remove_dir_all(&dir);
}

fn main() -> ExitCode {
    if std::env::var_os(CHILD).is_some_and(|c| c == "panel") {
        return App::new("tamga").application(panel);
    }
    if std::env::var("KOMPOZ_DISPLAY_TESTS").as_deref() != Ok("1") || !cfg!(target_os = "linux") {
        println!("skipped: the layer windows' tests run with KOMPOZ_DISPLAY_TESTS=1 on a Wayland compositor");
        return ExitCode::SUCCESS;
    }
    // (on the session's compositor; a kwin of their own for the outputs')
    let mut tests: Vec<(&str, fn())> = Vec::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        tests.push(("a_top_panel_spans_its_screen", a_top_panel_spans_its_screen));
        tests.push(("a_layer_without_layer_shell_opens_plain", a_layer_without_layer_shell_opens_plain));
    } else {
        println!("the session's compositor's tests skipped: WAYLAND_DISPLAY isn't set");
    }
    tests.push(("a_panel_whose_output_goes_is_opened_again", a_panel_whose_output_goes_is_opened_again));
    let outcome = kompoz_test_runner::Runner::new().run(&tests);
    if outcome.passed() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
