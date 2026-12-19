//! The tray icon in an app on the headless platform, with a GPU device (lavapipe in CI; its icon drawn by the app's
//! renderer), through the library's recording backend: its menu and notifications reach the backend and its clicks
//! come back to its callbacks; a click at a point opens a panel (`Window(popup = …)`) there. (Stage 20 WP4c: moved
//! here from kompoz-platform's window tests with the tray.) Without a device they are skipped, unless
//! `KOMPOZ_GPU_REQUIRED=1`.

use kompoz_foundation::prelude::*;
use kompoz_gpu::device::{self, NATIVE_BACKEND, Surface};
use kompoz_graphics::*;
use kompoz_notifications::{Notification, NotificationType};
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
