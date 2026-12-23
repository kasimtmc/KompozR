//! The tray icon in an app on the headless platform, with a GPU device (lavapipe in CI; its icon drawn by the app's
//! renderer), through the library's recording backend: its menu and notifications reach the backend and its clicks
//! come back to its callbacks; a click at a point opens a panel (`Window(popup = …)`) there. (Stage 20 WP4c: moved
//! here from kompoz-platform's window tests with the tray.) Without a device they are skipped, unless
//! `KOMPOZ_GPU_REQUIRED=1`.

use kompoz_foundation::prelude::*;
use kompoz_gpu::device::{self, NATIVE_BACKEND, Surface};
use kompoz_graphics::*;
use kompoz_notifications::{Notification, NotificationManager, NotificationType, RecordingNotifications};
use kompoz_platform::headless::{HeadlessPlatform, headless_windows};
use kompoz_platform::{AppConfig, AppContent, Event, GpuPriority, TrayMenuItem};
use kompoz_runtime::*;
use kompoz_tray::{RecordingTray, Tray, TrayEvent, TrayState, deliver, set_tray_backend};
use kompoz_ui::Modifier;
use kompoz_ui::draw::{ColorPainter, Painter};
use kompoz_ui::input::{Key, KeyModifiers};
use kompoz_ui::window::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

fn config() -> AppConfig {
    AppConfig {
        title: "KompozR tray test".into(),
        id: None,
        width: Dp(300.0),
        height: Dp(200.0),
        image_disk_cache_bytes: 0,
        args: vec!["test".into()],
        single_instance: false,
        gpu_priority: GpuPriority::Auto,
        gpu_backend: Default::default(),
        gpu_fallback: Default::default(),
    }
}

#[kompozable]
fn Panel(tint: Color) {
    Box(modifier = Modifier.fill_max_size().background(tint));
}

/// A tray icon: its tooltip and menu reach the platform (its icon drawn by the app's renderer); a click on a menu
/// item comes back to it; a checkbox toggles; a notification sent through its state reaches the platform once.
fn the_tray_icon_its_menu_and_notifications_reach_the_platform() {
    let clicks = Rc::new(Cell::new(0));
    let checked = mutable_state_of(false);
    let (c, k) = (clicks.clone(), checked.clone());
    let state = TrayState::new();
    let tray = state.clone();
    let content = AppContent::Application(Rc::new(move |app: &ApplicationScope| {
        let (c, tray, app, k) = (c.clone(), tray.clone(), app.clone(), k.clone());
        kompozable_block!({
            let icon: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Red));
            Tray(
                icon = icon,
                state = tray.clone(),
                tooltip = Some("KompozR".to_string()),
                on_action = {
                    let tray = tray.clone();
                    move || tray.send_notification(Notification::new("Hi", "there", NotificationType::Info))
                },
                menu = move |menu: &MenuScope| {
                    let (c, app, k, set) = (c.clone(), app.clone(), k.clone(), k.clone());
                    menu.Item(text = "Count".to_string(), mnemonic = Some('C'), on_click = move || c.set(c.get() + 1));
                    menu.CheckboxItem(
                        text = "Check".to_string(),
                        checked = k.get(),
                        on_checked_change = move |v| set.set(v),
                    );
                    menu.Separator();
                    menu.Menu(
                        text = "More".to_string(),
                        content = move |sub: &MenuScope| {
                            let app = app.clone();
                            sub.Item(text = "Quit".to_string(), on_click = move || app.exit_application());
                        },
                    );
                },
            );
        });
    }));
    let recording = Rc::new(RecordingTray::default());
    set_tray_backend(Some(recording.clone()));
    let platform = HeadlessPlatform::new();
    let queue = platform.queue();
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start());
    let mut rounds = 0;
    let mut posted = false;
    loop {
        for (id, e) in queue.take() {
            if e != Event::Wake {
                windows.handle(id, &e);
            }
        }
        windows.sync();
        for core in windows.cores_mut() {
            core.frame(None);
        }
        windows.sync();
        rounds += 1;
        if !posted && !recording.trays().is_empty() {
            posted = true;
            let tray = recording.trays()[0].id;
            deliver(TrayEvent::MenuItem { tray, path: vec![0] });
            deliver(TrayEvent::MenuItem { tray, path: vec![1] });
            deliver(TrayEvent::Action { tray, at: None });
            deliver(TrayEvent::MenuItem { tray, path: vec![3, 0] });
        }
        if windows.quitting() || rounds > 60 {
            break;
        }
    }
    let trays = recording.trays();
    windows.quit();
    drop(windows); // (the app's composition gone: its Tray's too)
    assert!(rounds <= 60, "the submenu's Quit ended the app");
    assert_eq!(clicks.get(), 1);
    assert!(checked.peek(), "the checkbox toggled");
    assert_eq!(trays.len(), 1);
    let t = &trays[0];
    assert_eq!(t.tooltip, "KompozR");
    let texts: Vec<&str> = t.menu.iter().map(|i: &TrayMenuItem| i.text.as_str()).collect();
    assert_eq!(texts, ["Count", "Check", "", "More"]);
    assert_eq!(t.menu[0].mnemonic, Some('C'));
    assert_eq!(t.menu[1].kind, MenuItemKind::Checkbox { checked: true }, "shown again as it changed");
    assert_eq!(t.menu[3].items[0].text, "Quit");
    let image = t.images.iter().find(|i| i.width == 22).expect("drawn at 22 px");
    assert_eq!(&image.rgba[..4], &[255, 0, 0, 255], "by the app's renderer");
    assert_eq!(
        recording.notifications(),
        [(t.id, Notification::new("Hi", "there", NotificationType::Info))],
        "the notification reached the platform once"
    );
    assert!(recording.trays().is_empty(), "the tray icon went with the app");
}

/// A tray icon's panel: the icon clicked at a point (`on_action` taking it) opens a `Window`
/// with `popup = WindowPopup(anchor = at, …)` there, the platform given the popup; losing the focus in its first
/// 300 ms (the opening click's) leaves it; after them it closes it (its `on_close_request`), unless
/// `dismiss_on_focus_loss` is false; Escape its content uses leaves it, Escape left unused closes it.
fn a_tray_panel_opens_at_the_click_and_goes_as_the_focus_does() {
    for dismiss in [true, false] {
        let popup: MutableState<Option<WindowPopup>> = mutable_state_of(None);
        let (closed, eats_escape) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(true)));
        let (p, c, e) = (popup.clone(), closed.clone(), eats_escape.clone());
        let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
            let (p, c, e) = (p.clone(), c.clone(), e.clone());
            kompozable_block!({
                let icon: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Red));
                let toggle = p.clone();
                Tray(
                    icon = icon,
                    on_action =
                        move |at: Option<IntOffset>| {
                            let open = toggle.peek().is_none();
                            toggle.set(open.then(|| {
                                WindowPopup(anchor = at, dismiss_on_focus_loss = dismiss, focus_on_hover = true)
                            }));
                        },
                );
                if let Some(shown) = p.get() {
                    let (p, c, e) = (p.clone(), c.clone(), e.clone());
                    Window(
                        on_close_request = move || {
                            c.set(c.get() + 1);
                            p.set(None);
                        },
                        popup = Some(shown),
                        title = "Panel".to_string(),
                        state = remember_window_state(size = DpSize(Dp(380.0), Dp(560.0))),
                        on_key_event = move |k: &kompoz_ui::input::KeyEvent| k.key == Key::Escape && e.get(),
                        content = |_: &FrameWindowScope| Panel(Color::Green),
                    );
                }
            });
        }));
        let recording = Rc::new(RecordingTray::default());
        set_tray_backend(Some(recording.clone()));
        let platform = HeadlessPlatform::new();
        let shared = platform.shared();
        let queue = platform.queue();
        let mut windows = headless_windows(platform, &config(), &content);
        assert!(windows.start());
        let mut rounds = |n: usize| {
            for _ in 0..n {
                for (id, e) in queue.take() {
                    if e != Event::Wake {
                        windows.handle(id, &e);
                    }
                }
                windows.sync();
                for core in windows.cores_mut() {
                    core.frame(None);
                }
                windows.sync();
            }
        };
        rounds(3);
        let tray = recording.trays().first().expect("the tray icon shown").id;
        let anchor = IntOffset { x: 1800, y: 1060 };
        // (The clock held: the frames' real time — a slow software renderer's — isn't the panel's first moments.)
        shared.hold_clock();
        deliver(TrayEvent::Action { tray, at: Some(anchor) });
        rounds(4);
        let panel = || shared.windows().into_iter().find(|(_, w)| w.title == "Panel");
        let (id, w) = panel().expect("the panel opened");
        let asked = WindowPopup { anchor: Some(anchor), dismiss_on_focus_loss: dismiss, focus_on_hover: true };
        assert_eq!(w.popup, Some(asked), "the platform was given the popup");
        assert_eq!(w.size, (380, 560));
        // (Its first moments: the focus going is the opening click's.)
        queue.post_to(id, Event::FocusLost);
        rounds(2);
        assert!(panel().is_some(), "the opening click's focus lost leaves it (dismiss {dismiss})");
        shared.advance_clock(std::time::Duration::from_millis(320));
        queue.post_to(id, Event::FocusLost);
        rounds(4);
        if dismiss {
            assert!(panel().is_none(), "the focus gone elsewhere closes it");
            assert_eq!(closed.get(), 1, "through its on_close_request");
            continue;
        }
        assert!(panel().is_some(), "dismiss_on_focus_loss = false: it stays");
        assert_eq!(closed.get(), 0);
        let escape = || Event::KeyDown {
            key: Key::Escape,
            code_point: 0,
            modifiers: KeyModifiers::None,
            time: 0,
            from_soft_keyboard: false,
        };
        queue.post_to(id, escape());
        rounds(3);
        assert!(panel().is_some(), "an Escape its content used leaves it");
        eats_escape.set(false);
        queue.post_to(id, escape());
        rounds(4);
        assert!(panel().is_none(), "an Escape left unused closes it");
        assert_eq!(closed.get(), 1);
        // The icon clicked again opens it again; clicked once more, the app closes it itself.
        deliver(TrayEvent::Action { tray, at: None });
        rounds(4);
        assert_eq!(panel().and_then(|(_, w)| w.popup).map(|p| p.anchor), Some(None), "no point: none to place it at");
        deliver(TrayEvent::Action { tray, at: None });
        rounds(4);
        assert!(panel().is_none());
        drop(rounds);
        windows.quit();
    }
}

/// The app's icon's first pixel as the platform painted it for the system services (none: there is none).
fn app_icon_color() -> Option<[u8; 4]> {
    kompoz_platform_sys::system::app_icon().map(|i| [i.rgba[0], i.rgba[1], i.rgba[2], i.rgba[3]])
}

/// The app's icon notification `id` went with, its first pixel, as `recording` saw it.
fn sent_icon_color(recording: &RecordingNotifications, id: i32) -> Option<[u8; 4]> {
    let icon = recording.app_icons().get(&id).cloned().flatten()?;
    Some([icon.rgba[0], icon.rgba[1], icon.rgba[2], icon.rgba[3]])
}

/// A notification sent under `id` through `recording`.
fn send(recording: &Arc<RecordingNotifications>, id: i32) {
    NotificationManager::with_backend(recording.clone())
        .notify(id, Notification::new("Hi", "", NotificationType::Info));
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// `content` run on the headless platform for `frames` frames (its windows opened between them), then ended.
fn run_app(content: AppContent, frames: usize) {
    set_tray_backend(Some(Rc::new(RecordingTray::default())));
    let mut windows = headless_windows(HeadlessPlatform::new(), &config(), &content);
    assert!(windows.start());
    for _ in 0..frames {
        windows.sync();
        for core in windows.cores_mut() {
            core.frame(None);
        }
    }
    windows.quit();
    drop(windows); // (the app's composition gone: its Tray's and Window's too)
    set_tray_backend(None);
}

/// (stage 20) An app of no window (started in the background: its tray icon only) has its tray icon as its icon: a
/// notification it sends as it starts (its first composition's effect) and one sent later carry it; it goes with the
/// tray.
fn a_windowless_apps_notification_carries_its_tray_icon() {
    let recording = Arc::new(RecordingNotifications::new());
    let r = recording.clone();
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let r = r.clone();
        kompozable_block!({
            let icon: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Red));
            Tray(icon = icon, on_action = || {});
            let (first, later) = (r.clone(), r.clone());
            SideEffect(move || send(&first, 1));
            kompoz_coroutines::LaunchedEffect((), async move { send(&later, 2) });
        });
    }));
    run_app(content, 3);
    assert_eq!(sent_icon_color(&recording, 1), Some(RED), "the tray's icon, in the first composition");
    assert_eq!(sent_icon_color(&recording, 2), Some(RED), "and after");
    assert_eq!(app_icon_color(), None, "the tray gone, its icon too");
}

/// (stage 20) A window's icon is the app's as the window is composed — before it is opened or drawn, hidden too —,
/// before a tray's: a notification sent in the composition that asks for the window, before any frame of it is
/// drawn, has it.
fn a_notification_before_the_first_frame_has_the_windows_icon() {
    let recording = Arc::new(RecordingNotifications::new());
    let r = recording.clone();
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let r = r.clone();
        kompozable_block!({
            let tray: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Red));
            Tray(icon = tray, on_action = || {});
            let shown: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Blue));
            Window(
                on_close_request = || {},
                title = "Shown".to_string(),
                icon = Some(shown),
                content = |_: &FrameWindowScope| {},
            );
            let hidden: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Green));
            Window(
                on_close_request = || {},
                title = "Hidden".to_string(),
                visible = false,
                icon = Some(hidden),
                content = |_: &FrameWindowScope| {},
            );
            let r = r.clone();
            SideEffect(move || send(&r, 1));
        });
    }));
    run_app(content, 2);
    assert_eq!(sent_icon_color(&recording, 1), Some(BLUE), "the first window's, before it was opened or drawn");
    assert_eq!(app_icon_color(), None);
    // (a hidden window's counts too)
    let recording = Arc::new(RecordingNotifications::new());
    let r = recording.clone();
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let r = r.clone();
        kompozable_block!({
            let hidden: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Green));
            Window(on_close_request = || {}, visible = false, icon = Some(hidden), content = |_: &FrameWindowScope| {});
            let r = r.clone();
            SideEffect(move || send(&r, 1));
        });
    }));
    run_app(content, 1);
    assert_eq!(sent_icon_color(&recording, 1), Some(GREEN), "a hidden window's");
}

/// (stage 20) The app's own icon (`App::icon`, `application(icon = …)`) comes before its windows' and its tray
/// icons'; from an image file's bytes (`App::icon_bytes`, `app_icon!()`'s) it is there at once, before any renderer.
fn the_apps_own_icon_wins() {
    let green: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Green));
    let _app = kompoz_platform::App::new("KompozR tray test").icon(green);
    let recording = Arc::new(RecordingNotifications::new());
    let r = recording.clone();
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let r = r.clone();
        kompozable_block!({
            let tray: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Red));
            Tray(icon = tray, on_action = || {});
            let icon: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Blue));
            Window(on_close_request = || {}, icon = Some(icon), content = |_: &FrameWindowScope| {});
            let r = r.clone();
            SideEffect(move || send(&r, 1));
        });
    }));
    run_app(content, 2);
    assert_eq!(sent_icon_color(&recording, 1), Some(GREEN), "the app's own, before its window's and its tray's");
    assert_eq!(app_icon_color(), Some(GREEN), "the app's own stays");
    // (from a PNG's bytes: decoded at once, no renderer needed; the painter given before replaced)
    let png = encode_png(2, 2, &[0, 0, 255, 255].repeat(4)).expect("a PNG");
    let _app = kompoz_platform::App::new("KompozR tray test").icon_bytes(&png);
    let recording = Arc::new(RecordingNotifications::new());
    send(&recording, 2);
    assert_eq!(sent_icon_color(&recording, 2), Some(BLUE), "the bytes' picture, with no app running");
    assert!(kompoz_ui::window::app_icon_painter(kompoz_ui::window::AppIconSource::Explicit).is_none());
    let _app = kompoz_platform::App::new("KompozR tray test").icon_bytes(b"not a picture");
    assert_eq!(app_icon_color(), Some(BLUE), "bytes that aren't a picture change nothing");
    kompoz_platform_sys::system::set_app_icon(None);
    assert_eq!(app_icon_color(), None);
}

fn main() {
    kompoz_runtime::set_ui_thread();
    let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
    match device::create(NATIVE_BACKEND, Surface::default()) {
        Ok(d) => println!("device: {}", d.device_name()),
        Err(why) => {
            println!("skipped: {why}");
            std::process::exit(if required { 1 } else { 0 });
        }
    }
    let tests: &[(&str, fn())] = &[
        (
            "the_tray_icon_its_menu_and_notifications_reach_the_platform",
            the_tray_icon_its_menu_and_notifications_reach_the_platform,
        ),
        (
            "a_tray_panel_opens_at_the_click_and_goes_as_the_focus_does",
            a_tray_panel_opens_at_the_click_and_goes_as_the_focus_does,
        ),
        ("a_windowless_apps_notification_carries_its_tray_icon", a_windowless_apps_notification_carries_its_tray_icon),
        (
            "a_notification_before_the_first_frame_has_the_windows_icon",
            a_notification_before_the_first_frame_has_the_windows_icon,
        ),
        ("the_apps_own_icon_wins", the_apps_own_icon_wins),
    ];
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
    if failed > 0 {
        std::process::exit(1);
    }
}
