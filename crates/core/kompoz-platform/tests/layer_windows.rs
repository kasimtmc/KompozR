//! A `Window(layer = …)` on a real Wayland compositor (`KOMPOZ_DISPLAY_TESTS=1` with `WAYLAND_DISPLAY` set: the
//! session's own compositor, as it is; skipped otherwise), run in a process of its own (this test run again) with a
//! script, briefly: a panel at the top of its screen reserving its height is as wide as the screen (its width the
//! compositor's, told by its configure), and drawn; and with layer-shell ignored (`KOMPOZ_WAYLAND_NO_LAYER_SHELL=1`,
//! a debug build's switch: as on GNOME) the layer opens as a plain window, drawn, the app ending well.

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
        .env_remove("KOMPOZ_WAYLAND_NO_LAYER_SHELL")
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
    let out = run_panel(&dir, &script(&dir), &[("KOMPOZ_WAYLAND_NO_LAYER_SHELL", "1")]);
    assert!(out.contains("no wlr-layer-shell"), "said once that it opens plain:\n{out}");
    assert_eq!(out.matches("no wlr-layer-shell").count(), 1, "once:\n{out}");
    eprintln!("the plain window's widths (px): {:?}", widths(&out));
    drawn(&dir, &out);
    let _ = std::fs::remove_dir_all(&dir);
}

fn main() -> ExitCode {
    if std::env::var_os(CHILD).is_some_and(|c| c == "panel") {
        return App::new("tamga").application(panel);
    }
    if std::env::var("KOMPOZ_DISPLAY_TESTS").as_deref() != Ok("1")
        || std::env::var_os("WAYLAND_DISPLAY").is_none()
        || !cfg!(target_os = "linux")
    {
        println!("skipped: the layer windows' tests run with KOMPOZ_DISPLAY_TESTS=1 on a Wayland compositor");
        return ExitCode::SUCCESS;
    }
    let tests: Vec<(&str, fn())> = vec![
        ("a_top_panel_spans_its_screen", a_top_panel_spans_its_screen),
        ("a_layer_without_layer_shell_opens_plain", a_layer_without_layer_shell_opens_plain),
    ];
    let outcome = kompoz_test_runner::Runner::new().run(&tests);
    if outcome.passed() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
