//! (stage 20) Hidden to the tray and shown again from it, on a real display (x11_windows' and wayland_display's):
//! an app of a tray icon (kompoz-tray's StatusNotifierItem) and a window shown as its state says
//! (`Window(visible = …)`, Compose Desktop's way of hiding to the tray), its menu's "Gizle" hiding the window and
//! "Göster" showing it again, "Çık" ending the app. The test plays the desktop's tray (the StatusNotifierWatcher and
//! the host that clicks the menu's items, over dbusmenu) on a D-Bus of its own, and the display's side is each test's
//! own: the window gone and back (the X window, the Wayland toplevel), a frame of it shown each time it is back.
//! What the app logs says its window's content was made once (its state kept while hidden: Compose's) and drawn
//! green (its state as it was set after it was made) each time.

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_platform::linux::dbus::testing::{TIMEOUT, TestBus};
use kompoz_platform::linux::dbus::{Connection, MessageType, Type, Value};
use kompoz_runtime::*;
use kompoz_tray::Tray;
use kompoz_ui::Modifier;
use kompoz_ui::draw::{ColorPainter, Painter};
use kompoz_ui::window::{ApplicationScope, FrameWindowScope, MenuScope, Window, remember_window_state};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// The window's title, as the display's side finds it.
pub const TITLE: &str = "Tepsiye gizlenen";
/// The window's size (points: the tests run at scale 1).
pub const SIZE: (i32, i32) = (240, 160);
/// What the app logs as its window's content is made, and as it is drawn green.
pub const MADE: &str = "kompoz-test: the window's content made";
/// How many times it is hidden and shown again.
pub const ROUNDS: usize = 3;

/// The app: a tray icon whose menu hides, shows and ends; its window (green once its content set its state).
#[kompozable]
pub fn HideToTray(app: ApplicationScope) {
    let shown = remember(|| mutable_state_of(true));
    let (hide, show) = (shown.clone(), shown.clone());
    let icon: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Blue));
    Tray(
        icon = icon,
        tooltip = Some("Tepsi".to_string()),
        on_action = || {},
        menu = move |menu: &MenuScope| {
            let (hide, show, app) = (hide.clone(), show.clone(), app.clone());
            menu.Item(text = "Gizle".to_string(), on_click = move || hide.set(false));
            menu.Item(text = "Göster".to_string(), on_click = move || show.set(true));
            menu.Item(text = "Çık".to_string(), on_click = move || app.exit_application());
        },
    );
    Window(
        on_close_request = || {},
        title = TITLE.to_string(),
        visible = shown.get(),
        resizable = false,
        state = remember_window_state(size = DpSize(Dp(SIZE.0 as f32), Dp(SIZE.1 as f32))),
        content = |_: &FrameWindowScope| {
            // (made once while the window's composition lives: logged; set green after it is made)
            let state = remember(|| {
                eprintln!("{MADE}");
                mutable_state_of(false)
            });
            let set = state.clone();
            SideEffect(move || {
                if !set.get() {
                    set.set(true);
                }
            });
            let color = if state.get() { Color::Green } else { Color::Red };
            Box(modifier = Modifier.fill_max_size().background(color));
        },
    );
}

/// The desktop's tray on a D-Bus of the test's own: the watcher the app's icon registers with (on a thread of its
/// own), and a host's connection that reads the icon's menu and clicks its items.
pub struct TrayHost {
    bus: TestBus,
    stop: Arc<AtomicBool>,
    watcher: Option<std::thread::JoinHandle<()>>,
    registered: mpsc::Receiver<(String, String)>,
    /// The icon's bus name and its menu's path, once it registered.
    item: Option<(String, String)>,
    host: Option<Connection>,
}

impl TrayHost {
    /// The bus and its watcher (dbus-daemon is needed: the display tests' machines have it).
    pub fn start() -> TrayHost {
        let bus = TestBus::start().expect("dbus-daemon for the tray's bus");
        let mut watcher = bus.connect();
        assert_eq!(watcher.request_name("org.kde.StatusNotifierWatcher", 4).unwrap(), 1);
        let (tell, registered) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let watcher = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let Ok(Some(m)) = watcher.read(Some(Duration::from_millis(50)), None) else { continue };
                if m.kind != MessageType::MethodCall || watcher.answer_peer(&m).unwrap_or(true) {
                    continue;
                }
                if m.member.as_deref() == Some("RegisterStatusNotifierItem") {
                    let path = m.arg(0).and_then(Value::as_str).unwrap_or("").to_string();
                    let _ = tell.send((m.sender.clone().unwrap_or_default(), path));
                }
                let _ = watcher.reply(&m, vec![]);
            }
        });
        TrayHost { bus, stop, watcher: Some(watcher), registered, item: None, host: None }
    }

    /// The bus's address: the app's session bus.
    pub fn address(&self) -> &str {
        &self.bus.address
    }

    /// Waits (a minute at most) for the app's icon to register; its menu's path read.
    pub fn wait_for_icon(&mut self) {
        let (sender, path) = self.registered.recv_timeout(Duration::from_secs(60)).expect("the tray icon registered");
        let mut host = self.bus.connect();
        let menu = host.get_property(&sender, &path, "org.kde.StatusNotifierItem", "Menu", TIMEOUT).unwrap();
        let menu = match menu.unwrap_variants() {
            Value::ObjectPath(p) => p.clone(),
            other => panic!("the icon's menu: {other:?}"),
        };
        self.item = Some((sender, menu));
        self.host = Some(host);
    }

    /// The menu's item labelled `label` clicked, as the desktop's tray does it (dbusmenu's `Event`, "clicked").
    pub fn click(&mut self, label: &str) {
        let (sender, menu) = self.item.clone().expect("the icon registered");
        let host = self.host.as_mut().unwrap();
        let iface = "com.canonical.dbusmenu";
        let args = vec![Value::Int32(0), Value::Int32(-1), Value::array(Type::String, vec![])];
        let layout = host.call_method(&sender, &menu, iface, "GetLayout", args, TIMEOUT).unwrap();
        let [_, _, children] = layout[1].fields().unwrap() else { panic!("the menu's layout: {layout:?}") };
        let id = children
            .items()
            .unwrap()
            .iter()
            .map(|c| c.unwrap_variants().clone())
            .find(|c| {
                c.fields().unwrap()[1].get("label").map(|v| v.unwrap_variants().clone()) == Some(Value::str(label))
            })
            .and_then(|c| c.fields().unwrap()[0].as_i32())
            .unwrap_or_else(|| panic!("no item '{label}' in the tray's menu: {layout:?}"));
        let args = vec![Value::Int32(id), Value::str("clicked"), Value::variant(Value::Int32(0)), Value::Uint32(0)];
        host.call_method(&sender, &menu, iface, "Event", args, TIMEOUT).unwrap();
    }
}

impl Drop for TrayHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.watcher.take() {
            let _ = w.join();
        }
    }
}

/// Waits (`seconds` at most) until `done`; false if it didn't come.
pub fn wait_until(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    done()
}

/// The frames the app logged shown (`KOMPOZ_FRAME_TIMES`' lines of frames presented) in `log`.
pub fn frames_shown(log: &str) -> usize {
    log.lines().filter(|l| l.starts_with("kompoz: frame-times ") && l.ends_with('%') && l.contains(" shown 1 ")).count()
}

/// The app's log so far (its standard error, in `dir`).
pub fn log(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("app.err")).unwrap_or_default()
}

/// The app's whole run checked from its log: its window's content made once (kept while hidden), nothing wrong
/// logged (the GPU's validation, a window that couldn't be shown again, an X error).
pub fn check_log(out: &str) {
    for line in ["GPU validation:", "couldn't be shown again", "couldn't be opened", "kompoz: vulkan:", "X error"] {
        assert!(!out.lines().any(|l| l.contains(line)), "logged '{line}':\n{out}");
    }
    let made = out.lines().filter(|l| l.contains(MADE)).count();
    assert_eq!(made, 1, "the window's content made once, its state kept while it was hidden:\n{out}");
}

/// The app's process, its standard error in `app.err` of its directory; killed if the test ends before it does.
pub struct AppRun(std::process::Child);

impl AppRun {
    /// `command` (the test's program as the app, its variables set) started in `dir`.
    pub fn start(mut command: std::process::Command, dir: &Path) -> AppRun {
        let err = std::fs::File::create(dir.join("app.err")).unwrap();
        command.current_dir(dir).stdout(std::process::Stdio::null()).stderr(err);
        AppRun(command.spawn().expect("the app starts"))
    }

    /// Waits (a minute at most) for it to end; it must end well.
    pub fn finish(mut self, dir: &Path) -> String {
        let ended = wait_until(60, || self.0.try_wait().ok().flatten().is_some());
        let out = log(dir);
        assert!(ended, "the app didn't end from its tray's menu:\n{out}");
        let status = self.0.wait().unwrap();
        assert!(status.success(), "the app failed ({status}):\n{out}");
        out
    }
}

impl Drop for AppRun {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// The run: the icon registered; the window shown and a frame of it presented; `ROUNDS` times hidden from the
/// tray's menu (gone: `gone(round)`) and shown again (back, `back(round)`, and a frame of it presented since:
/// `KOMPOZ_FRAME_TIMES`' lines); the app ended from the menu, its log checked. What the app logged.
pub fn drive(
    tray: &mut TrayHost,
    app: AppRun,
    dir: &Path,
    mut back: impl FnMut(usize) -> bool,
    mut gone: impl FnMut(usize) -> bool,
) -> String {
    tray.wait_for_icon();
    let shown = |after: usize| frames_shown(&log(dir)) > after;
    assert!(wait_until(60, || back(0) && shown(0)), "the window shown first, a frame of it presented:\n{}", log(dir));
    for round in 1..=ROUNDS {
        tray.click("Gizle");
        assert!(wait_until(30, || gone(round)), "round {round}: the window not gone as it was hidden:\n{}", log(dir));
        let frames = frames_shown(&log(dir));
        tray.click("Göster");
        assert!(
            wait_until(30, || back(round) && shown(frames)),
            "round {round}: the window not back, or no frame of it presented, as it was shown:\n{}",
            log(dir)
        );
    }
    tray.click("Çık");
    let out = app.finish(dir);
    check_log(&out);
    out
}
