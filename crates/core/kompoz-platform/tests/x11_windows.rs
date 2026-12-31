//! The app's windows on X11 on a real display (`KOMPOZ_DISPLAY_TESTS=1`, with `DISPLAY` naming an X server: Xvfb in
//! CI, kwin's Xwayland here; skipped otherwise): one connection, an X window each, a Vulkan device each. A click
//! opens a `Window` of its own (its state's size and place, its title on the X window), a script reaches it by its
//! title, the window manager's close (`window close`) is its `on_close_request` (it closes, the main window going on),
//! another opened minimized and maximized as its state says; no validation errors. And a transparent, undecorated
//! window (a 32-bit visual) with an icon and a menu bar: its menu bar drawn and driven by the keyboard, or, with a
//! global menu's registrar on the session bus, registered with it by the X window's id (the bar not drawn, its
//! item's shortcut still the app's). (stage 19) And picture-in-picture: the window above the others, sticky, out of
//! the taskbar, at 16:9. (stage 20) And a transparent window's backdrop: KWin's blur region on its X window, its
//! rounded corners as rectangles. And an undecorated transparent window with rounded corners and a shadow of
//! KompozR's: its X window the window and 12 px of room round it for the shadow (`_GTK_FRAME_EXTENTS` telling the
//! window manager so, where there is one), the shadow drawn there following the rounded corners, nothing of the window
//! outside them. And a window hidden to the tray and shown again from the tray's menu, three times
//! (support/hide_to_tray.rs: the test the desktop's tray on a D-Bus of its own): its X window gone, then back at its
//! size with a frame of it presented (green on the screen, read back where ImageMagick's `import` is), its state kept.
//! Run in a process of its own (this test run again).

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_platform::App;

// (stage 20 U2: the activity's picture-in-picture is the kompoz-pip library's, started with the app)
kompoz_platform::link_libraries!(kompoz_pip);
// (stage 20) The tray is the KompozR library kompoz-tray's: linked, its start picks the platform's backend.
#[cfg(target_os = "linux")]
kompoz_platform::link_libraries!(kompoz_tray);

#[cfg(target_os = "linux")]
#[path = "support/hide_to_tray.rs"]
mod hide_to_tray;
use kompoz_runtime::*;
use kompoz_ui::Modifier;
use kompoz_ui::input::Key;
use kompoz_ui::window::{
    FrameWindowScope, KeyShortcut, MenuBarScope, MenuScope, Window, WindowPlacement, WindowPosition,
    remember_window_state,
};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "linux")]
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CHILD: &str = "KOMPOZ_X11_WINDOWS_CHILD";

/// (stage 20) An undecorated transparent window, "Gölgeli X11" (160 by 120 dp, blue) at 300, 200 dp (its own
/// position: the room for its shadow outside it), its corners rounded by 14 dp, a shadow of KompozR's 12 dp round
/// it; its state's position (what the platform tells back of where it is) logged. A click on it moves it to 340, 240
/// dp (the mapped window moved).
#[kompozable]
fn Shaped() {
    Box(modifier = Modifier.fill_max_size().background(Color::White));
    let state = remember_window_state(
        position = WindowPosition::Absolute { x: 300.dp(), y: 200.dp() },
        size = DpSize(160.dp(), 120.dp()),
    );
    let told = state.clone();
    let mover = state.clone();
    Window(
        on_close_request = || {},
        title = "Gölgeli X11".to_string(),
        transparent = true,
        undecorated = true,
        corner_radius = 14.dp(),
        shadow = Some(ShapeShadow::new(12.dp(), 0.dp(), DpOffset::Zero, Color::Black, None, 0.6, BlendMode::SrcOver)),
        state = state,
        content = move |_: &FrameWindowScope| {
            let line = format!("kompoz-test: position {:?}", told.position());
            SideEffect(move || eprintln!("{line}"));
            let mover = mover.clone();
            let moving = move || {
                eprintln!("kompoz-test: moving");
                mover.set_position(WindowPosition::Absolute { x: 340.dp(), y: 240.dp() });
            };
            Box(modifier = Modifier.fill_max_size().background(Color::Blue).clickable(on_click = moving));
        },
    );
}

/// The main window white; a click shows "İkinci" (160 by 120 dp at 40, 50, red) and "Üçüncü" (maximized, blue); the
/// second's close request takes it out.
#[kompozable]
fn TwoWindows() {
    let shown = remember(|| mutable_state_of(false));
    let toggle = shown.clone();
    Box(modifier = Modifier.fill_max_size().background(Color::White).clickable(on_click = move || toggle.set(true)));
    if shown.get() {
        let hide = shown.clone();
        Window(
            on_close_request = move || hide.set(false),
            title = "İkinci".to_string(),
            state = remember_window_state(
                position = WindowPosition::Absolute { x: 40.dp(), y: 50.dp() },
                size = DpSize(160.dp(), 120.dp()),
            ),
            content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size().background(Color::Red)),
        );
        Window(
            on_close_request = || {},
            title = "Üçüncü".to_string(),
            state = remember_window_state(placement = WindowPlacement::Maximized, size = DpSize(100.dp(), 80.dp())),
            content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size().background(Color::Blue)),
        );
    }
}

/// (stage 19) The activity's picture-in-picture, entered by a click (16:9: a window manager isn't needed, as
/// minimizing's auto-enter would need one); blue, a white square at its top left.
#[kompozable]
fn PictureInPicture() {
    let activity = kompoz_lifecycle::LocalActivity.current();
    let enter = move || {
        if let Some(a) = &activity {
            let params = kompoz_lifecycle::PictureInPictureParamsBuilder()
                .set_aspect_ratio(Some(kompoz_lifecycle::Rational(16, 9)))
                .build();
            a.enter_picture_in_picture_mode(&params);
        }
    };
    Box(
        modifier = Modifier.fill_max_size().background(Color::Blue).clickable(on_click = enter),
        content = || Box(modifier = Modifier.size(40.dp()).background(Color::White)),
    );
}

/// A transparent, undecorated window of its own with an icon and a menu bar (Dosya: Bitti, Ctrl+B), over the
/// main window (white; green once Bitti ran); its content a red square 40 dp down.
#[kompozable]
fn Extras() {
    let done = remember(|| mutable_state_of(false));
    Box(modifier = Modifier.fill_max_size().background(if done.get() { Color::Green } else { Color::White }));
    let d = done.clone();
    Window(
        on_close_request = || {},
        title = "Üçüncü".to_string(),
        transparent = true,
        undecorated = true,
        icon = Some(Rc::new(kompoz_ui::draw::ColorPainter(Color::Blue)) as Rc<dyn kompoz_ui::draw::Painter>),
        state = remember_window_state(size = DpSize(200.dp(), 150.dp())),
        content = move |scope: &FrameWindowScope| {
            let d = d.clone();
            scope.MenuBar(move |bar: &MenuBarScope| {
                let d = d.clone();
                bar.Menu(
                    text = "Dosya".to_string(),
                    mnemonic = Some('D'),
                    content = move |m: &MenuScope| {
                        let d = d.clone();
                        m.Item(
                            text = "Bitti".to_string(),
                            shortcut = Some(KeyShortcut(Key::B, ctrl = true)),
                            on_click = move || d.set(true),
                        );
                    },
                );
            });
            Box(modifier = Modifier.padding_sides(top = 40.dp()).size(60.dp()).background(Color::Red));
        },
    );
}

/// (stage 20) A transparent window with a backdrop (KompozR's `Window(backdrop = …)`: a blur), undecorated, its
/// corners 12 dp (`cornerRadius`) — or, with `KOMPOZ_TEST_DECORATED`, decorated by the window manager, square —, its
/// content a translucent card; what its content reads of it (`LocalWindowBackdrop`) logged.
#[kompozable]
fn Backdrop() {
    Box(modifier = Modifier.fill_max_size().background(Color::White));
    let decorated = std::env::var_os("KOMPOZ_TEST_DECORATED").is_some();
    Window(
        on_close_request = || {},
        title = "Glass".to_string(),
        transparent = true,
        undecorated = !decorated,
        backdrop = kompoz_ui::window::WindowBackdrop::Blur,
        // (stage 20) undecorated, its frame as one style: 12 dp corners, the default shadow round it, the blur
        frame_style = if decorated {
            kompoz_ui::window::WindowFrameStyle::None
        } else {
            kompoz_ui::window::WindowFrameStyle(
                corner_radius = 12.dp(),
                backdrop = kompoz_ui::window::WindowBackdrop::Blur,
            )
        },
        state = remember_window_state(size = DpSize(200.dp(), 150.dp())),
        content = |_: &FrameWindowScope| {
            let info = kompoz_ui::window::LocalWindowBackdrop.current();
            let line = format!("kompoz-test: blurred {}", info.is_blurred());
            SideEffect(move || eprintln!("{line}"));
            Box(modifier = Modifier.padding(20.dp()).fill_max_size().background(Color::White.copy(alpha = 0.5)));
        },
    );
}

/// A `com.canonical.AppMenu.Registrar` on a session bus of the test's own (a dbus-daemon, stopped when dropped),
/// what it was asked kept: the windows registered (their X ids, their menus' paths). (Linux's D-Bus client: the
/// display tests are Linux's.)
#[cfg(target_os = "linux")]
struct GlobalMenu {
    daemon: std::process::Child,
    address: String,
    stop: Arc<AtomicBool>,
    registered: Arc<Mutex<Vec<(u32, String)>>>,
    registrar: Option<std::thread::JoinHandle<()>>,
}

#[cfg(target_os = "linux")]
impl GlobalMenu {
    fn start(dir: &Path) -> GlobalMenu {
        use kompoz_platform::linux::dbus::{Connection, MessageType, Value};
        let address = format!("unix:abstract=kompoz-x11-test-bus-{}", std::process::id());
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\" \
                 \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
                 <busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                 <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                 <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>\n"
            ),
        )
        .unwrap();
        let daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--nopidfile"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon");
        let start = Instant::now();
        let mut bus = loop {
            match Connection::open(&address) {
                Ok(c) => break c,
                Err(e) if start.elapsed() > Duration::from_secs(10) => panic!("the test bus doesn't answer: {e}"),
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        assert_eq!(bus.request_name("com.canonical.AppMenu.Registrar", 4).unwrap(), 1);
        let stop = Arc::new(AtomicBool::new(false));
        let registered = Arc::new(Mutex::new(Vec::new()));
        let (stopped, heard) = (stop.clone(), registered.clone());
        let registrar = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let Ok(Some(m)) = bus.read(Some(Duration::from_millis(50)), None) else { continue };
                if m.kind != MessageType::MethodCall || bus.answer_peer(&m).unwrap_or(true) {
                    continue;
                }
                if m.member.as_deref() == Some("RegisterWindow") {
                    let xid = m.arg(0).and_then(Value::as_u32).unwrap_or(0);
                    let path = match m.arg(1) {
                        Some(Value::ObjectPath(p)) => p.clone(),
                        _ => String::new(),
                    };
                    heard.lock().unwrap().push((xid, path));
                }
                let _ = bus.reply(&m, vec![]);
            }
        });
        GlobalMenu { daemon, address, stop, registered, registrar: Some(registrar) }
    }
}

#[cfg(target_os = "linux")]
impl Drop for GlobalMenu {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(r) = self.registrar.take() {
            let _ = r.join();
        }
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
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

/// The app run with `script` on X11 in `dir`: what it logged.
fn run_app(dir: &Path, script: &str) -> String {
    run_app_on(dir, "windows", script, "unix:path=/nonexistent")
}

/// The app `app` ("windows", "extras") run with `script` on X11 in `dir`, its session bus `bus`: what it logged.
fn run_app_on(dir: &Path, app: &str, script: &str, bus: &str) -> String {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .current_dir(dir)
        .env(CHILD, app)
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", "x11")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_SCALE", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("VK_DRIVER_FILES", lavapipe_icd())
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", bus) // (the desktop's services: none, or the test's registrar)
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the app starts");
    let deadline = Instant::now() + Duration::from_secs(90);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the app's status") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the app didn't quit within 90 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    if let Some(mut e) = child.stderr.take() {
        use std::io::Read;
        let _ = e.read_to_string(&mut stderr);
    }
    assert!(status.success(), "the app failed ({status}):\n{stderr}");
    stderr
}

fn shot(dir: &Path, name: &str) -> RgbaImage {
    let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    decode_png(&bytes).unwrap_or_else(|| panic!("{name} decodes"))
}

fn pixel(image: &RgbaImage, x: i32, y: i32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2], image.rgba[i + 3]]
}

fn windows_on_x11() {
    let dir: PathBuf = std::env::temp_dir().join(format!("kompoz-x11-windows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = "wait 30;click 100 100;wait 60;@İkinci: shot second.png;@Üçüncü: shot third.png;wait 5;\
                  shot main.png;@İkinci: window close;wait 30;shot after.png;quit";
    let log = run_app(&dir, script);
    for line in ["GPU validation:", "no window", "couldn't be opened", "no window titled", "kompoz: vulkan:"] {
        assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
    }
    assert_eq!(log.matches("renderer: KompozR on vulkan").count(), 3, "a device each:\n{log}");
    let second = shot(&dir, "second.png");
    assert_eq!((second.width, second.height), (160, 120), "the second window at its state's size");
    assert_eq!(pixel(&second, 80, 60), [255, 0, 0, 255]);
    let third = shot(&dir, "third.png");
    assert_eq!(pixel(&third, 10, 10), [0, 0, 255, 255]);
    assert_eq!(pixel(&shot(&dir, "main.png"), 300, 400), [255, 255, 255, 255]);
    assert!(dir.join("after.png").exists(), "the main window went on after the second closed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The transparent window with its icon and menu bar on X11: see-through where it draws nothing (its 32-bit
/// visual's), the bar drawn and Alt+D, Enter running its item; with a global menu's registrar, the window registered
/// by its X id with its menu's path, the bar not drawn, Ctrl+B running the item; no X or validation errors.
#[cfg(target_os = "linux")]
fn extras_on_x11() {
    for global in [false, true] {
        let dir: PathBuf = std::env::temp_dir().join(format!("kompoz-x11-extras-{}-{global}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = global.then(|| GlobalMenu::start(&dir));
        let run = if global {
            "@Üçüncü: key ctrl+b"
        } else {
            "@Üçüncü: key alt+d;wait 10;@Üçüncü: shot menu.png;@Üçüncü: key enter"
        };
        let script = format!("wait 40;@Üçüncü: shot third.png;{run};wait 10;shot main.png;quit");
        let address = bus.as_ref().map_or("unix:path=/nonexistent".to_string(), |b| b.address.clone());
        let log = run_app_on(&dir, "extras", &script, &address);
        for line in ["GPU validation:", "no window", "couldn't be opened", "kompoz: vulkan:", "X error"] {
            assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
        }
        let third = shot(&dir, "third.png");
        assert_eq!((third.width, third.height), (200, 150));
        assert_eq!(pixel(&third, 150, 120)[3], 0, "see-through where it draws nothing");
        assert_eq!(pixel(&third, 20, 90), [255, 0, 0, 255], "its content as drawn");
        if global {
            assert_eq!(pixel(&third, 150, 10)[3], 0, "the global menu's: not drawn");
            let registered = bus.as_ref().unwrap().registered.lock().unwrap().clone();
            assert_eq!(registered.len(), 1, "registered once: {registered:?}");
            assert!(registered[0].0 != 0 && registered[0].1.starts_with("/WindowMenu/"), "{registered:?}");
        } else {
            assert_eq!(pixel(&third, 150, 10), [0xf2, 0xf2, 0xf2, 255], "the menu bar drawn at its top");
            assert_eq!(pixel(&third, 40, 45)[3], 0, "nothing below the bar before");
            assert_eq!(pixel(&shot(&dir, "menu.png"), 40, 45)[3], 255, "its menu open below it");
        }
        assert_eq!(pixel(&shot(&dir, "main.png"), 300, 400), [0, 255, 0, 255], "the menu's item ran");
        drop(bus);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// (stage 19) Picture-in-picture on X11, entered by a click: logged at its size (16:9), the shot its content;
/// meanwhile, where a window manager runs, it is told the window is above the others, out of the taskbar and the
/// pager (`xprop`'s `_NET_WM_STATE`), its size hints keeping 16:9; no X or validation errors.
#[cfg(target_os = "linux")]
fn pip_on_x11() {
    let dir: PathBuf = std::env::temp_dir().join(format!("kompoz-x11-pip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = "wait 30;click 200 300;wait 60;shot pip.png;sleep 3000;quit";
    let mut child = Command::new(std::env::current_exe().unwrap())
        .current_dir(&dir)
        .env(CHILD, "pip")
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", "x11")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_SCALE", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("VK_DRIVER_FILES", lavapipe_icd())
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the app starts");
    // (its state read while it is in picture-in-picture: once the shot is there)
    let deadline = Instant::now() + Duration::from_secs(90);
    while !dir.join("pip.png").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(200));
    // (xprop, where there is one: CI's bare Xvfb has neither it nor a window manager to set the states)
    let xprop = |args: &[&str]| {
        let out = Command::new("xprop").args(args).output().ok()?;
        Some(format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    if let Some(status) = child.try_wait().expect("the app's status") {
        let mut log = String::new();
        if let Some(mut e) = child.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut log);
        }
        panic!("the app quit ({status}) before its picture-in-picture was looked at:\n{log}");
    }
    // (the app's X window: the window manager's client whose _NET_WM_NAME is its title — where a window manager
    // says it is one, `_NET_SUPPORTING_WM_CHECK`)
    let managed = xprop(&["-root", "_NET_SUPPORTING_WM_CHECK"]).filter(|w| w.contains("window id #"));
    let props = managed.map(|_| {
        let clients = xprop(&["-root", "_NET_CLIENT_LIST"]).unwrap_or_default();
        let id = clients
            .split(['#', ','])
            .skip(1)
            .map(str::trim)
            .find(|id| xprop(&["-id", id, "_NET_WM_NAME"]).is_some_and(|n| n.contains("\"PiP X11\"")))
            .unwrap_or_else(|| panic!("the app's window among {clients:?}"))
            .to_string();
        let of = |what: &str| xprop(&["-id", &id, what]).unwrap_or_default();
        (of("_NET_WM_STATE"), of("WM_NORMAL_HINTS"), of("_NET_WM_DESKTOP"))
    });
    let status = child.wait().expect("the app's status");
    let mut log = String::new();
    if let Some(mut e) = child.stderr.take() {
        use std::io::Read;
        let _ = e.read_to_string(&mut log);
    }
    assert!(status.success(), "the app failed ({status}):\n{log}");
    for line in ["GPU validation:", "no window", "kompoz: vulkan:", "X error"] {
        assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
    }
    let said = log
        .lines()
        .find_map(|l| l.split_once("kompoz: picture-in-picture: ").map(|(_, s)| s.to_string()))
        .unwrap_or_else(|| panic!("not in picture-in-picture:\n{log}"));
    let (w, h) = said.trim_end_matches(" points").split_once(" by ").expect("its size");
    let (w, h): (i32, i32) = (w.trim().parse().unwrap(), h.trim().parse().unwrap());
    assert_eq!(w * 9 / 16, h, "16:9: {said}");
    let pip = shot(&dir, "pip.png");
    assert_eq!((pip.width, pip.height), (w, h), "the window at its picture-in-picture size");
    assert_eq!(pixel(&pip, 10, 10), [255, 255, 255, 255], "its content");
    assert_eq!(pixel(&pip, w - 10, h - 10), [0, 0, 255, 255], "its content");
    match props {
        Some((state, hints, desktop)) => {
            for atom in ["_NET_WM_STATE_ABOVE", "_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER"] {
                assert!(state.contains(atom), "{atom} in {state:?}");
            }
            // (on every desktop, asked by the sticky state and desktop 0xFFFFFFFF: not checked — KWin's virtual
            // session of one desktop keeps it on desktop 0 and drops the sticky state)
            println!("  (its desktop: {}; its state: {})", desktop.trim(), state.trim());
            assert!(
                hints.contains("minimum aspect ratio: 16/9") && hints.contains("maximum aspect ratio: 16/9"),
                "16:9 kept by its hints: {hints:?}"
            );
        }
        None => println!("  (no window manager, or no xprop: its window manager states not checked)"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// (stage 20) A transparent window's backdrop on X11: KWin's blur region set on its X window
/// (`_KDE_NET_WM_BLUR_BEHIND_REGION`, read by `xprop` where there is one), undecorated (its rounded corners' rows,
/// 12 pixels' arc — the first row inset 9, whole rows from the 9th —, its middle the whole width) or decorated (the
/// whole client window, the window manager's frame its own: `_NET_FRAME_EXTENTS` round it where a window manager
/// decorates it); its content told it is blurred where KWin's blur effect announces the property on the root window
/// (kwin's Xwayland here; CI's bare Xvfb: not); see-through around its card; no X or validation errors.
#[cfg(target_os = "linux")]
fn backdrop_on_x11() {
    backdrop_run(false);
}

/// (stage 20) The same, the window decorated (the system's title bar kept: the case apps mostly take).
#[cfg(target_os = "linux")]
fn decorated_backdrop_on_x11() {
    backdrop_run(true);
}

#[cfg(target_os = "linux")]
fn backdrop_run(decorated: bool) {
    let dir: PathBuf = std::env::temp_dir().join(format!("kompoz-x11-backdrop-{decorated}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = "wait 40;@Glass: shot glass.png;sleep 2500;quit";
    let mut command = Command::new(std::env::current_exe().unwrap());
    if decorated {
        command.env("KOMPOZ_TEST_DECORATED", "1");
    }
    let mut child = command
        .current_dir(&dir)
        .env(CHILD, "backdrop")
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", "x11")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_SCALE", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("VK_DRIVER_FILES", lavapipe_icd())
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the app starts");
    let deadline = Instant::now() + Duration::from_secs(90);
    while !dir.join("glass.png").exists() && Instant::now() < deadline && child.try_wait().ok().flatten().is_none() {
        std::thread::sleep(Duration::from_millis(50));
    }
    // (xprop, where there is one, finds the window by its name: no window manager needed)
    let xprop = |args: &[&str]| {
        let out = Command::new("xprop").args(args).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let region = xprop(&["-name", "Glass", "_KDE_NET_WM_BLUR_BEHIND_REGION"]);
    let root = xprop(&["-root", "_KDE_NET_WM_BLUR_BEHIND_REGION"]);
    let extents = xprop(&["-name", "Glass", "_NET_FRAME_EXTENTS"]);
    let room = xprop(&["-name", "Glass", "_GTK_FRAME_EXTENTS"]);
    let status = child.wait().expect("the app's status");
    let mut log = String::new();
    if let Some(mut e) = child.stderr.take() {
        use std::io::Read;
        let _ = e.read_to_string(&mut log);
    }
    assert!(status.success(), "the app failed ({status}):\n{log}");
    for line in ["GPU validation:", "no window", "couldn't be opened", "kompoz: vulkan:", "X error"] {
        assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
    }
    // (stage 20: an undecorated window inside the room for its shadow — the frame style's default shadow's insets at
    // scale 1: left, right, top, bottom —; none round a decorated one. Where there is xprop, the room told the
    // window manager (`_GTK_FRAME_EXTENTS`: left, right, top, bottom) is that; CI's bare Xvfb has no xprop, the
    // shot's size checks the room there.)
    let expected: [i64; 4] = if decorated {
        [0; 4]
    } else {
        let shadow = kompoz_ui::window::WindowFrameStyle::default_shadow();
        let (l, t, r, b) = kompoz_ui::window::window_shadow_insets(&shadow);
        [l, r, t, b].map(|d| d.0.round() as i64)
    };
    if let Some(room) = room {
        let told: Vec<i64> = room
            .split_once(" = ")
            .map(|(_, v)| v.split(',').filter_map(|n| n.trim().parse().ok()).collect())
            .unwrap_or_default();
        if decorated {
            assert!(told.is_empty(), "no shadow's room round a decorated window: {room:?}");
        } else {
            assert_eq!(told, expected, "the shadow's room told the window manager: {room:?}");
        }
    }
    backdrop_checked(decorated, &dir, region, root, extents, log, expected);
}

/// The backdrop's run checked: the shot (the window and the room for its shadow), its blur region, the content told.
#[cfg(target_os = "linux")]
fn backdrop_checked(
    decorated: bool,
    dir: &Path,
    region: Option<String>,
    root: Option<String>,
    extents: Option<String>,
    log: String,
    [l, r, t, b]: [i64; 4],
) {
    let glass = shot(dir, "glass.png");
    assert_eq!((glass.width as i64, glass.height as i64), (200 + l + r, 150 + t + b), "the window and its room");
    assert_eq!(pixel(&glass, l as i32 + 5, t as i32 + 5)[3], 0, "see-through around its card");
    let card = pixel(&glass, l as i32 + 100, t as i32 + 75)[3];
    assert!((100..=160).contains(&card), "the card translucent: alpha {card}");
    let blurred = log.lines().rfind(|l| l.contains("kompoz-test: blurred")).unwrap_or_default().to_string();
    match (region, root) {
        (Some(region), Some(root)) => {
            let value = region.split_once(" = ").map(|(_, v)| v.trim().to_string()).unwrap_or_default();
            if decorated {
                assert_eq!(value, "0, 0, 200, 150", "the whole client window, square: {region:?}");
                // (a window manager's frame round it, where one decorates it: its extents' top its title bar)
                let frame = extents.unwrap_or_default();
                let sides: Vec<i64> = frame
                    .split_once(" = ")
                    .map(|(_, v)| v.split(',').filter_map(|n| n.trim().parse().ok()).collect())
                    .unwrap_or_default();
                println!("  (the window manager's frame round it: {sides:?})");
                if let [_, _, top, _] = sides[..] {
                    assert!(top > 0, "a decorated window's title bar the window manager's: {frame:?}");
                }
            } else {
                println!("  (the shadow's room: {:?})", [l, r, t, b]);
                assert!(l > 0 && t > 0, "a shadow's room round the window");
                let first = format!("{}, {t}, 182, 1, {}, {}, 188, 1,", l + 9, l + 6, t + 1);
                assert!(value.starts_with(&first), "its region's first rows, inside the room: {region:?}");
                assert!(value.contains(&format!("{l}, {}, 200, 132", t + 9)), "its middle the whole width: {region:?}");
                // Every rectangle inside the window: none of the shadow's room blurred.
                let words: Vec<i64> = value.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                for r in words.chunks(4) {
                    if let [x, y, w, h] = r[..] {
                        assert!(x >= l && y >= t && x + w <= l + 200 && y + h <= t + 150, "outside: {r:?}");
                    }
                }
            }
            let kwin_blurs = !root.contains("not found") && root.contains('(');
            println!("  (KWin's blur effect announced on the root: {kwin_blurs}; {blurred})");
            assert_eq!(blurred.ends_with("true"), kwin_blurs, "the content told it is blurred as KWin says:\n{log}");
        }
        _ => {
            println!("  (no xprop: its region not read; {blurred})");
            assert!(blurred.contains("kompoz-test: blurred"), "the content read its backdrop:\n{log}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// (stage 20) The shaped window: its frame (the window and the room round it, the shadow there following its
/// rounded corners), and the room told the window manager (xprop, where there is one and a window manager).
#[cfg(target_os = "linux")]
fn shaped_on_x11() {
    let dir: PathBuf = std::env::temp_dir().join(format!("kompoz-x11-shaped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = format!(
        "wait 40;@Gölgeli X11: shot {}/shaped.png;sleep 1500;@Gölgeli X11: click 80 60;wait 40;sleep 1500;quit",
        dir.display()
    );
    let mut child = Command::new(std::env::current_exe().unwrap())
        .env(CHILD, "shaped")
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", "x11")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_SCALE", "1")
        .env("KOMPOZ_SCRIPT", script)
        .env("VK_DRIVER_FILES", lavapipe_icd())
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the app starts");
    let deadline = Instant::now() + Duration::from_secs(90);
    while !dir.join("shaped.png").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(200));
    let xprop = |args: &[&str]| {
        let out = Command::new("xprop").args(args).output().ok()?;
        Some(format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let managed = xprop(&["-root", "_NET_SUPPORTING_WM_CHECK"]).filter(|w| w.contains("window id #"));
    let props = managed.map(|_| {
        let clients = xprop(&["-root", "_NET_CLIENT_LIST"]).unwrap_or_default();
        let id = clients
            .split(['#', ','])
            .skip(1)
            .map(str::trim)
            .find(|id| xprop(&["-id", id, "_NET_WM_NAME"]).is_some_and(|n| n.contains("\"Gölgeli X11\"")))
            .unwrap_or_else(|| panic!("the app's window among {clients:?}"))
            .to_string();
        xprop(&["-id", &id, "_GTK_FRAME_EXTENTS", "WM_NORMAL_HINTS"]).unwrap_or_default()
    });
    let status = child.wait().expect("the app's status");
    let mut log = String::new();
    if let Some(mut e) = child.stderr.take() {
        use std::io::Read;
        let _ = e.read_to_string(&mut log);
    }
    assert!(status.success(), "the app failed ({status}):\n{log}");
    for line in ["GPU validation:", "no window", "kompoz: vulkan:", "X error"] {
        assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
    }
    if log.contains("no 32-bit visual") {
        println!("  (no compositing manager: the window opaque, its shape unchecked)");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let shaped = shot(&dir, "shaped.png");
    assert_eq!((shaped.width, shaped.height), (184, 144), "the window and 12 px of room round it");
    assert_eq!(pixel(&shaped, 92, 72), [0, 0, 255, 255], "its content");
    let side = pixel(&shaped, 9, 72)[3];
    let corner = pixel(&shaped, 9, 9)[3];
    println!("  (the shadow's alpha beside it {side}, off its corner {corner})");
    assert!(side >= 20, "its shadow beside it: {side}");
    assert!(corner * 2 < side, "a rectangular shadow's corner off the rounded one: {corner} by {side}");
    assert_ne!(pixel(&shaped, 13, 13)[2], 255, "nothing of the window outside its rounded corner");
    // (stage 20) The room told the window manager, and the place the app asked for as the user's own (ICCCM's
    // USPosition | PPosition, as AWT asks for it): the X window's, 12 px up and to the left of the window's own.
    match props {
        Some(p) => {
            assert!(p.contains("= 12, 12, 12, 12"), "the room told the window manager: {p:?}");
            assert!(p.contains("user specified location: 288, 188"), "the place the user's own: {p:?}");
            assert!(p.contains("program specified location: 288, 188"), "and the program's: {p:?}");
        }
        None => println!("  (no window manager, or no xprop: _GTK_FRAME_EXTENTS and WM_NORMAL_HINTS not checked)"),
    }
    // (stage 20) Where it was put: its own position, the X window 12 px up and to the left of it for the room (as
    // `set_position` and `window_position` have it); its state told back the same — with no window manager (CI's
    // bare Xvfb) and with one keeping the place asked for as the user's (KWin).
    // Then moved (a click: its state's position set) to 340, 240 dp, the window manager following.
    let (before, after) = log.split_once("kompoz-test: moving").unwrap_or_else(|| panic!("the click moved it:\n{log}"));
    let last = |part: &str| part.lines().rfind(|l| l.contains("kompoz-test: position")).unwrap_or_default().to_string();
    let asked = format!("{:?}", WindowPosition::Absolute { x: 300.dp(), y: 200.dp() });
    let position = last(before);
    assert!(position.ends_with(&asked), "its position its own, the room outside it: {position:?}\n{log}");
    let moved = format!("{:?}", WindowPosition::Absolute { x: 340.dp(), y: 240.dp() });
    let position = last(after);
    assert!(position.ends_with(&moved), "moved there: {position:?}\n{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (stage 20) Hidden to the tray and shown again (support/hide_to_tray.rs) on X11: the X window (found by its
/// `_NET_WM_NAME` in the window tree, on a connection of the test's own) gone as it is hidden, back as it is shown —
/// shown (mapped) at its size, a frame of it presented, and that frame green on the screen (read back by
/// ImageMagick's `import` where there is one: CI's Xvfb has none) — three times; the app ended from the tray.
#[cfg(target_os = "linux")]
fn hide_to_tray_on_x11() {
    use hide_to_tray::*;
    use kompoz_platform::linux::x11::ffi::{Display, Window as XWindow};
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("x11-hide-to-tray");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut tray = TrayHost::start();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env(CHILD, "tray")
        .env("KOMPOZ_ATSPI", "0")
        .env("KOMPOZ_PLATFORM", "x11")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_SCALE", "1")
        .env("KOMPOZ_FRAME_TIMES", "1")
        .env("VK_DRIVER_FILES", lavapipe_icd())
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", tray.address()) // (the desktop's tray: the test's)
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("KOMPOZ_SCRIPT")
        .env_remove("WAYLAND_DISPLAY");
    let app = AppRun::start(command, &dir);
    let display = Display::open().expect("the X display");
    let net_wm_name = display.intern_atom("_NET_WM_NAME");
    // (the window titled so, anywhere in the tree: a window manager puts it in a frame of its own)
    let find = || -> Option<XWindow> {
        let mut windows = vec![display.root()];
        while let Some(w) = windows.pop() {
            if display.property(w, net_wm_name, false).is_some_and(|p| p.bytes == TITLE.as_bytes()) {
                return Some(w);
            }
            windows.extend(display.children(w));
        }
        None
    };
    let import = Command::new("import").arg("-version").output().is_ok_and(|o| o.status.success());
    if !import {
        println!("  (no ImageMagick `import`: the window's pixels not read back)");
    }
    let green_on_screen = |window: XWindow| {
        let file = dir.join("window.png");
        let _ = std::fs::remove_file(&file);
        let taken = Command::new("import").args(["-window", &window.to_string()]).arg(&file).status();
        if !taken.is_ok_and(|s| s.success()) {
            return false;
        }
        let image = shot(&dir, "window.png");
        let (w, h) = (image.width, image.height);
        [(w / 2, h / 2), (5, 5), (w - 5, h - 5)].into_iter().all(|(x, y)| pixel(&image, x, y) == [0, 255, 0, 255])
    };
    let back = |_round: usize| {
        let Some(window) = find() else { return false };
        let shown = display.geometry(window).is_some_and(|g| g.viewable && (g.width, g.height) == SIZE);
        shown && (!import || green_on_screen(window))
    };
    let gone = |_round: usize| find().is_none();
    let out = drive(&mut tray, app, &dir, back, gone);
    println!("  hidden and shown {ROUNDS} times; {} frames presented", frames_shown(&out));
    let _ = std::fs::remove_dir_all(&dir);
}

fn main() -> ExitCode {
    if let Some(child) = std::env::var_os(CHILD) {
        #[cfg(target_os = "linux")]
        if child == "tray" {
            let app =
                kompozable_lambda!(|app: &kompoz_ui::window::ApplicationScope| hide_to_tray::HideToTray(app.clone()));
            return App::new("Tepsi testi").application(app);
        }
        if child == "shaped" {
            return App::new("Gölge X11").size(360.dp(), 480.dp()).run(Shaped);
        }
        if child == "pip" {
            return App::new("PiP X11").size(360.dp(), 480.dp()).run(PictureInPicture);
        }
        if child == "backdrop" {
            return App::new("Arka plan X11").size(360.dp(), 480.dp()).run(Backdrop);
        }
        if child == "extras" {
            return App::new("Ekstralar").size(360.dp(), 480.dp()).run(Extras);
        }
        return App::new("Pencereler").size(360.dp(), 480.dp()).run(TwoWindows);
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 (and an X display) runs it");
        return ExitCode::SUCCESS;
    }
    assert!(std::env::var_os("DISPLAY").is_some(), "KOMPOZ_DISPLAY_TESTS=1 but DISPLAY isn't set");
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut tests: Vec<(&str, fn())> = vec![("windows_on_x11", windows_on_x11)];
    #[cfg(target_os = "linux")]
    tests.push(("hide_to_tray_on_x11", hide_to_tray_on_x11));
    #[cfg(target_os = "linux")]
    tests.push(("extras_on_x11", extras_on_x11));
    #[cfg(target_os = "linux")]
    tests.push(("pip_on_x11", pip_on_x11));
    #[cfg(target_os = "linux")]
    tests.push(("backdrop_on_x11", backdrop_on_x11));
    #[cfg(target_os = "linux")]
    tests.push(("decorated_backdrop_on_x11", decorated_backdrop_on_x11));
    #[cfg(target_os = "linux")]
    tests.push(("shaped_on_x11", shaped_on_x11));
    let outcome = kompoz_test_runner::Runner::new().run(&tests);
    if outcome.passed() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
