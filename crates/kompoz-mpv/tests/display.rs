//! mpv in a real window (`KOMPOZ_DISPLAY_TESTS=1`, libmpv installed, a display; skipped otherwise), each run in a
//! process of its own (this test run again): lavfi's test pattern played in an `MpvPlayer` filling the window, for
//! five real seconds. The Wayland tests where `WAYLAND_DISPLAY` is set, the X11 ones where `DISPLAY` is: kwin's
//! virtual session with its Xwayland runs both, on a session bus and a configuration of its own (kwin writes its
//! outputs' settings: never into the user's), with no screen locker (else it starts locked while the desktop is,
//! and the window stays suspended):
//!
//! ```text
//! dbus-run-session -- env XDG_CONFIG_HOME=$W/config XDG_DATA_HOME=$W/data XDG_CACHE_HOME=$W/cache \
//!   kwin_wayland --virtual --no-lockscreen --no-global-shortcuts --no-kactivities --xwayland \
//!   --socket kompoz-mpv --width 1280 --height 800 --exit-with-session "$W/run.sh"
//! ```
//!
//! (`run.sh`: `KOMPOZ_DISPLAY_TESTS=1 exec target/debug/deps/display-… > $W/out.txt 2>&1`.)
//!
//! - As content (`Texture`) on the window's platform: what draws it logged (OpenGL into dmabufs on a GPU KompozR's
//!   renderer imports them from; read back elsewhere), and mpv's picture in the window's shot, the right way up.
//! - In a native layer on X11: mpv's own window in the layer's (`vo=gpu`, its `wid`), its output configured.
//! - In a native layer on Wayland: a subsurface of the layer's mpv's render API draws into, presenting frames.
//!
//! The app's log says, every half second, what the player's state says (`mpv: …`), what the parent checks.

#![allow(non_snake_case)]

use kompoz_coroutines::LaunchedEffect;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_mpv::*;
use kompoz_platform::App;
use kompoz_runtime::*;
use kompoz_ui::Modifier;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const CHILD: &str = "KOMPOZ_MPV_DISPLAY_CHILD";
const TEST_SOURCE: &str = "av://lavfi:testsrc2=size=640x360:rate=25";

/// The player filling the window (black around it), playing the test pattern, its state logged.
#[kompozable]
fn Player() {
    let native = std::env::var(CHILD).is_ok_and(|v| v == "native");
    // (mpv's own log on stderr too: what the parent shows when a run fails)
    let options =
        [("ao", "null"), ("hwdec", "no"), ("loop-file", "inf"), ("terminal", "yes"), ("msg-level", "all=warn")]
            .map(|(k, v)| (k.to_string(), v.to_string()));
    let state = remember_mpv_player_state(options.into_iter().collect());
    {
        let state = state.clone();
        LaunchedEffect((), async move {
            state.load(TEST_SOURCE);
            loop {
                kompoz_coroutines::delay_ms(500).await;
                let mpv = state.mpv();
                let prop = |n: &str| mpv.as_ref().and_then(|m| m.get_property_string(n).ok()).unwrap_or_default();
                eprintln!(
                    "mpv: output={:?} vo={} configured={} size={}x{} error={:?}",
                    state.video_output(),
                    prop("vo"),
                    prop("vo-configured"),
                    state.video_width(),
                    state.video_height(),
                    state.error().map(|e| e.message()),
                );
            }
        });
    }
    let surface = if native { MpvSurfaceType::NativeLayer } else { MpvSurfaceType::Texture };
    MpvPlayer(state, modifier = Modifier.fill_max_size().background(Color::Black), surface_type = surface);
}

fn lavapipe_icd() -> Option<String> {
    let dir = Path::new("/usr/share/vulkan/icd.d");
    ["lvp_icd.json".to_string(), format!("lvp_icd.{}.json", std::env::consts::ARCH)]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.exists())
        .map(|path| path.display().to_string())
}

/// The app run on `platform` ("wayland", "x11") as `child` ("texture", "native") with `script` in `dir`, on
/// lavapipe (`lavapipe`) or the system's GPU: what it logged.
fn run_app(dir: &Path, platform: &str, child: &str, script: &str, lavapipe: bool) -> String {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .current_dir(dir)
        .env(CHILD, child)
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", platform)
        .env("KOMPOZ_SCALE", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("KOMPOZ_NO_MPV")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if lavapipe && let Some(icd) = lavapipe_icd() {
        command.env("VK_DRIVER_FILES", icd);
    }
    if platform == "x11" {
        command.env_remove("WAYLAND_DISPLAY");
    }
    let mut child = command.spawn().expect("the app starts");
    let reader = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut s = String::new();
            let _ = e.read_to_string(&mut s);
            s
        })
    });
    let deadline = Instant::now() + Duration::from_secs(90);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the app's status") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            let log = reader.map(|r| r.join().unwrap_or_default()).unwrap_or_default();
            panic!("the app didn't quit within 90 s:\n{log}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let log = reader.map(|r| r.join().unwrap_or_default()).unwrap_or_default();
    assert!(status.success(), "the app failed ({status}):\n{log}");
    log
}

/// The last state the app logged.
fn last_state(log: &str) -> String {
    log.lines().rev().find(|l| l.starts_with("mpv: ")).unwrap_or_else(|| panic!("no state logged:\n{log}")).to_string()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kompoz-mpv-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// As content: mpv's picture in the window's shot, what drew it said.
fn texture(platform: &str, lavapipe: bool) {
    let dir = temp_dir(&format!("texture-{platform}-{lavapipe}"));
    let log = run_app(&dir, platform, "texture", "realtime;sleep 5000;shot main.png;quit", lavapipe);
    let state = last_state(&log);
    eprintln!("{platform}, {}: {state}", if lavapipe { "lavapipe" } else { "the system's GPU" });
    assert!(state.contains("vo=libmpv") && state.contains("configured=yes"), "{log}");
    assert!(state.contains("output=\"OpenGL"), "drawn with OpenGL:\n{log}");
    let bytes = std::fs::read(dir.join("main.png")).expect("the shot");
    let shot = decode_png(&bytes).expect("a PNG");
    // (testsrc2's picture: colours, moving; a black window where it wasn't drawn)
    let lit = shot.rgba.chunks(4).filter(|p| p[0] > 64 || p[1] > 64 || p[2] > 64).count();
    assert!(lit > shot.rgba.len() / 4 / 4, "mpv's picture isn't in the window ({lit} lit pixels)");
    // The right way up: the picture's rows (lit in its blue bar, 60% across); its time in a dark box at its top
    // left, nothing dark at its bottom left (its first bar's red, the rainbow crossing it).
    let w = shot.width as usize;
    let px = |x: usize, y: usize| &shot.rgba[(y * w + x) * 4..][..3];
    let x = w * 6 / 10;
    let rows: Vec<usize> = (0..shot.height as usize).filter(|&y| px(x, y)[2] > 128).collect();
    let (top, bottom) = (rows[0], *rows.last().unwrap());
    let (bw, bh) = ((bottom - top) * 15 / 100, (bottom - top) * 8 / 100);
    let dark = |y0: usize| {
        (y0..y0 + bh)
            .flat_map(|y| (0..bw).map(move |x| (x, y)))
            .filter(|&(x, y)| px(x, y).iter().all(|&c| c < 100))
            .count()
    };
    let (at_top, at_bottom) = (dark(top + 1), dark(bottom - bh));
    assert!(
        at_top > bw * bh / 2 && at_bottom < bw * bh / 10,
        "upside down: {at_top} dark at the top, {at_bottom} at the bottom"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn texture_on_wayland() {
    texture("wayland", true);
}
fn texture_on_wayland_gpu() {
    texture("wayland", false);
}
fn texture_on_x11() {
    texture("x11", true);
}

/// In a native layer on X11: mpv's own window, its output configured.
fn native_layer_on_x11() {
    let dir = temp_dir("native-x11");
    let log = run_app(&dir, "x11", "native", "realtime;sleep 5000;quit", true);
    let state = last_state(&log);
    eprintln!("x11: {state}");
    assert!(state.contains("output=\"mpv's own window (X11)\""), "{log}");
    assert!(state.contains("vo=gpu") && state.contains("configured=yes"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// In a native layer on Wayland: a subsurface mpv's render API draws into.
fn native_layer_on_wayland() {
    let dir = temp_dir("native-wayland");
    let log = run_app(&dir, "wayland", "native", "realtime;sleep 5000;quit", true);
    let state = last_state(&log);
    eprintln!("wayland: {state}");
    assert!(state.contains("output=\"a Wayland subsurface (OpenGL"), "{log}");
    assert!(state.contains("vo=libmpv") && state.contains("configured=yes"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn main() -> ExitCode {
    if std::env::var_os(CHILD).is_some() {
        return App::new("mpv").size(480.dp(), 300.dp()).run(Player);
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 (a display, libmpv installed) runs it");
        return ExitCode::SUCCESS;
    }
    if let Some(why) = mpv_unavailable_reason() {
        println!("skipped: {why}");
        return ExitCode::SUCCESS;
    }
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let x11 = std::env::var_os("DISPLAY").is_some();
    assert!(wayland || x11, "KOMPOZ_DISPLAY_TESTS=1 but neither WAYLAND_DISPLAY nor DISPLAY is set");
    let mut tests: Vec<(&str, fn())> = Vec::new();
    if wayland {
        tests.extend([
            ("texture_on_wayland", texture_on_wayland as fn()),
            ("texture_on_wayland_gpu", texture_on_wayland_gpu),
            ("native_layer_on_wayland", native_layer_on_wayland),
        ]);
    }
    if x11 {
        tests.extend([("texture_on_x11", texture_on_x11 as fn()), ("native_layer_on_x11", native_layer_on_x11)]);
    }
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = 0;
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        let ok = std::panic::catch_unwind(test).is_ok();
        failed += usize::from(!ok);
        println!("{} {name}", if ok { "ok    " } else { "FAILED" });
    }
    if failed > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
