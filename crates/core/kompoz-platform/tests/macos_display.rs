//! The macOS platform on a real display (`KOMPOZ_DISPLAY_TESTS=1`; on macOS — CI's macos runner —, skipped
//! otherwise), each app in a process of its own (this test run again), `KOMPOZ_SCALE=1` (shots of known sizes on
//! any display), Metal's validation where the environment asks for it (`MTL_DEBUG_LAYER=1`):
//! - the Counter run by CI's script in an NSWindow: a shot, a click on its button, another, the window resized, a
//!   third — the click changed what is shown, the shots the window's size, the resized one the new size;
//! - the app's windows: a click opening two `Window`s of their own (an NSWindow and a Metal device each), one at its
//!   state's size and place, one zoomed (maximized) as its state says, a script reaching each by its title, the
//!   first's close its `on_close_request` (it closes, the main window going on);
//! - a transparent, borderless window with an icon (the Dock's) and a menu bar (the menu bar's: macOS's own, not
//!   drawn in the window): see-through where it draws nothing, its content as drawn;
//! - (stage 20) a transparent window's backdrop: an NSVisualEffectView behind it, its content told it is blurred;
//!   and a titled (decorated) one's: the system's title bar kept, the effect view all of its content;
//! - the windows' states followed both ways, from inside the app (a thread of its own acting on the main thread
//!   through its dispatch queue): two `Window`s opened where their states say (one at its place and size, one
//!   centered in the screen's visible part); moved, resized, zoomed and back, minimized and back by AppKit — their
//!   states following —, and by their states — the NSWindows following —; one made full screen by its state, out of
//!   it by AppKit; the focus (a window made key, the other brought to the front by its state, each content's
//!   LocalWindowInfo); one closed by AppKit (its close request, which takes it out; the other staying). Where the
//!   machine itself can't do a step — minimizing, full screen, making the app active (CI's virtual Macs may not:
//!   their Dock, their spaces, their activation) — that step is skipped with the reason logged, but only once a plain
//!   NSWindow of the test's own (not the platform's) fails at it as well: where AppKit does it, the platform's window
//!   must too;
//! - two tray icons read from the status bar (NSStatusItems: their tooltips, their pictures' sizes for 1x and 2x, the
//!   first's menu with its separator, checked item and submenu), the menu's item chosen (its `on_click`), the second's
//!   button pressed (its `on_action`, which takes it away); a notification sent from the bare program (osascript's);
//! - a tray icon's panel (`Window(popup = WindowPopup(…))`): opened below its status item as its button is pressed,
//!   borderless at the pop-up menus' level under the menu bar, the key window as the pointer comes over it
//!   (`focus_on_hover`), staying as another window becomes key (`dismiss_on_focus_loss = false`);
//! - the same app copied into an app bundle (signed ad hoc, made known to Launch Services): its notification through
//!   the Notification Center (UNUserNotificationCenter; the permission asked — CI's runner has no one to answer it,
//!   so its answer is only printed);
//! - the Counter with a text field read through NSAccessibility from inside the app, as AppKit's server reads it for
//!   the assistive technologies (a thread of the app's process asking on the main thread through its dispatch
//!   queue): the view's elements, their roles, labels, values and frames, the element at a point, the old attribute
//!   API's role and WebKit's AXInvalid; the button pressed and the count read again; the mouse pressed on it, its
//!   release taken by another tracking loop (a move with no button held next): called off, nothing clicked, a whole
//!   click after counting; the field focused, its text, its caret's line and box, its selection set and read back.
//!   (In-process: asking from another process through ApplicationServices' AXUIElement needs the Accessibility
//!   permission, which CI's runners may not give.)
//!
//! - (stage 20) undecorated transparent windows with rounded corners (14 dp), one with a shadow and one without:
//!   macOS's own shadow on the first alone (`hasShadow`, read on the main thread from inside the app), no room for a
//!   shadow round either (its frame the window's size), KompozR drawing none (outside its rounded corner clear);
//! - (stage 20) the platform's own context menu: a right click opening macOS's NSMenu (not the app's fallback), the
//!   app stepped as the menu tracks, the menu closed by the app.
//!
//! Each run: the app ended as its script says (the last as its reader asks), a renderer on Metal for each window,
//! nothing wrong logged.

#![allow(non_snake_case)]

// (stage 20 WP4c) The tray is the KompozR library kompoz-tray's: linked, its start picks the platform's backend.
#[cfg(target_os = "macos")]
kompoz_platform::link_libraries!(kompoz_tray);

#[cfg(target_os = "macos")]
mod on_macos {
    use kompoz_coroutines::{LaunchedEffect, delay_ms};
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::*;
    use kompoz_notifications::{Notification, NotificationType};
    use kompoz_runtime::*;
    use kompoz_text::TextStyle;
    use kompoz_tray::{Tray, remember_tray_state};
    use kompoz_ui::context_menu::LocalPlatformContextMenu;
    use kompoz_ui::draw::{ColorPainter, Painter};
    use kompoz_ui::platform::LocalWindowInfo;
    use kompoz_ui::semantics::Role;
    use kompoz_ui::window::{
        FrameWindowScope, MenuScope, Window, WindowPlacement, WindowPopup, WindowPosition, WindowState,
        remember_window_state,
    };
    use kompoz_ui::{Alignment, Modifier};
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// The app the child process runs (its value: "counter", "windows", "extras", "accessibility", "states", "tray",
    /// "panel", "bundled").
    pub const CHILD: &str = "KOMPOZ_MACOS_DISPLAY_CHILD";

    /// The Counter (examples/counter's).
    #[kompozable]
    pub fn Counter() {
        let count = remember_saveable(|| mutable_state_of(0));
        Column(
            modifier = Modifier.fill_max_size().background(Color::White).padding(24.dp()),
            vertical_arrangement = Arrangement::spaced_by(16.dp()),
            content = move || {
                Box(
                    modifier = Modifier
                        .size_wh(120.dp(), 80.dp())
                        .background(Color::from_argb(0xff3f51b5), shape = Arc::new(RoundedCornerShape(16.dp())))
                        .clickable(role = Some(Role::Button), on_click = move || count.set(count.get() + 1)),
                    content_alignment = Alignment::Center,
                    content = || {
                        BasicText(
                            "+1",
                            style = TextStyle { font_size: 28.sp(), color: Color::White, ..TextStyle::Default },
                        );
                    },
                );
                BasicText(
                    format!("Sayaç: {}", count.get()),
                    style = TextStyle { font_size: 32.sp(), color: Color::from_argb(0xff1c1b1f), ..TextStyle::Default },
                );
            },
        );
    }

    /// The main window white; a click shows "İkinci" (160 by 120 dp at 40, 50, red) and "Üçüncü" (maximized, blue);
    /// the second's close request takes it out.
    #[kompozable]
    pub fn TwoWindows() {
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

    /// A transparent, undecorated window of its own with an icon and a menu bar (Dosya: Bitti, Cmd+B), over the main
    /// window (white); its content a red square 40 dp down.
    #[kompozable]
    pub fn Extras() {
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
                scope.MenuBar(move |bar: &kompoz_ui::window::MenuBarScope| {
                    let d = d.clone();
                    bar.Menu(
                        text = "Dosya".to_string(),
                        mnemonic = Some('D'),
                        content = move |m: &kompoz_ui::window::MenuScope| {
                            let d = d.clone();
                            m.Item(
                                text = "Bitti".to_string(),
                                shortcut = Some(kompoz_ui::window::KeyShortcut(kompoz_ui::input::Key::B, meta = true)),
                                on_click = move || d.set(true),
                            );
                        },
                    );
                });
                Box(modifier = Modifier.padding_sides(top = 40.dp()).size(60.dp()).background(Color::Red));
            },
        );
    }

    /// (stage 20) A transparent, undecorated window with a backdrop (KompozR's `Window(backdrop = …)`: a blur, its
    /// corners 12 dp: `cornerRadius`), its content a translucent card; what its content reads of it (`LocalWindowBackdrop`) logged.
    #[kompozable]
    pub fn Backdrop() {
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        Window(
            on_close_request = || {},
            title = "Glass".to_string(),
            transparent = true,
            undecorated = true,
            corner_radius = 12.dp(),
            backdrop = kompoz_ui::window::WindowBackdrop::Blur,
            state = remember_window_state(size = DpSize(200.dp(), 150.dp())),
            content = |_: &FrameWindowScope| {
                let info = kompoz_ui::window::LocalWindowBackdrop.current();
                let line = format!("kompoz-test: blurred {}", info.is_blurred());
                SideEffect(move || eprintln!("{line}"));
                Box(modifier = Modifier.padding(20.dp()).fill_max_size().background(Color::White.copy(alpha = 0.5)));
            },
        );
    }

    /// (stage 20) A titled (decorated) transparent window with a backdrop (`Window(transparent = true, backdrop =
    /// WindowBackdrop.Blur)`: the system's title bar kept), its content a translucent card.
    #[kompozable]
    pub fn TitledBackdrop() {
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        Window(
            on_close_request = || {},
            title = "Glass titled".to_string(),
            transparent = true,
            backdrop = kompoz_ui::window::WindowBackdrop::Blur,
            state = remember_window_state(size = DpSize(200.dp(), 150.dp())),
            content = |_: &FrameWindowScope| {
                let info = kompoz_ui::window::LocalWindowBackdrop.current();
                let line = format!("kompoz-test: blurred {}", info.is_blurred());
                SideEffect(move || eprintln!("{line}"));
                Box(modifier = Modifier.padding(20.dp()).fill_max_size().background(Color::White.copy(alpha = 0.5)));
            },
        );
    }

    /// (stage 20) The titled glass window read on the main thread once it is shown: whether it has the system's
    /// title bar, and the visual effect view in its content (its size), logged (`kompoz-test: titled <titled>
    /// <width>x<height>`; none: 0x0).
    pub fn read_the_titled_glass() {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let seen = ax::on_main(|mtm| {
            use objc2::ClassType;
            use objc2_foundation::NSObjectProtocol;
            fn effect_in(view: &objc2_app_kit::NSView) -> Option<objc2_foundation::NSSize> {
                if view.isKindOfClass(objc2_app_kit::NSVisualEffectView::class()) {
                    return Some(view.frame().size);
                }
                view.subviews().iter().find_map(|v| effect_in(&v))
            }
            let windows = objc2_app_kit::NSApplication::sharedApplication(mtm).windows();
            windows
                .iter()
                .filter(|w| w.title().to_string() == "Glass titled")
                .map(|w| {
                    let titled = w.styleMask().contains(objc2_app_kit::NSWindowStyleMask::Titled);
                    let size = w.contentView().and_then(|v| effect_in(&v)).unwrap_or_default();
                    format!("kompoz-test: titled {titled} {}x{}", size.width, size.height)
                })
                .collect::<Vec<_>>()
        });
        for line in seen {
            eprintln!("{line}");
        }
    }

    /// (stage 20) A titled transparent window's backdrop: the system's title bar kept, an NSVisualEffectView behind
    /// all of its content (200 by 150 points), the content see-through around its card and told it is blurred
    /// (unless Reduce transparency is on).
    pub fn a_titled_window_s_backdrop() {
        let dir = dir("titled-backdrop");
        let log = run_app("titled-backdrop", &dir, "wait 40;@Glass titled: shot glass.png;sleep 4000;quit");
        println!("{log}");
        check_log(&log, 2);
        assert!(
            log.contains("kompoz-test: titled true 200x150"),
            "the title bar the system's, the effect view all of its content:\n{log}"
        );
        let glass = shot(&dir, "glass.png");
        assert_eq!((glass.width, glass.height), (200, 150), "its content alone");
        assert_eq!(pixel(&glass, 5, 5)[3], 0, "see-through around its card");
        let reduced = Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "reduceTransparency"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "1");
        let blurred = log.lines().rfind(|l| l.contains("kompoz-test: blurred")).unwrap_or_default();
        assert_eq!(blurred, format!("kompoz-test: blurred {}", !reduced), "Reduce transparency {reduced}:\n{log}");
    }

    /// (stage 20) A white window whose content opens the platform's context menu (`Modifier.platform_context_menu`:
    /// Open, a separator, a checked item, a Sort submenu), its fallback logged; the menu watched as it shows (the
    /// app stepped by its tracking timer: its coroutines go on), then closed by the app after a second and a half,
    /// logged as `kompoz-test: context menu <step>`.
    #[kompozable]
    pub fn ContextMenus() {
        let menu = LocalPlatformContextMenu.current();
        Box(modifier = Modifier.fill_max_size().background(Color::White).platform_context_menu(
            fallback = Some(Rc::new(|_: Offset| eprintln!("kompoz-test: context menu fallback")) as Rc<dyn Fn(Offset)>),
            items = |m: &MenuScope| {
                m.Item(text = "Open".to_string(), on_click = || eprintln!("kompoz-test: context menu picked"));
                m.Separator();
                m.CheckboxItem(text = "Hidden".to_string(), checked = true, on_checked_change = |_| {});
                m.Menu(
                    text = "Sort".to_string(),
                    content = |sub: &MenuScope| sub.Item(text = "By name".to_string(), on_click = || {}),
                );
            },
        ));
        LaunchedEffect((), async move {
            while !menu.is_shown() {
                delay_ms(50).await;
            }
            eprintln!("kompoz-test: context menu shown");
            delay_ms(1500).await;
            eprintln!("kompoz-test: context menu still shown {}", menu.is_shown());
            menu.dismiss();
            delay_ms(500).await;
            eprintln!("kompoz-test: context menu closed {}", !menu.is_shown());
        });
    }

    /// (stage 20) The platform's own context menu: a right click (the script's) opens macOS's NSMenu at it (not the
    /// fallback); the app keeps running while it tracks (its coroutines step: the menu seen still shown after a second
    /// and a half), and closes it (`cancelTracking`), the app going on to its script's end. In real time from the
    /// click (`realtime`): the app's delays and the script's sleep then run on one clock — in the script's virtual
    /// time each frame is 1/60 s whatever it took, and a slow machine's frames (Metal validated on CI's paravirtual
    /// GPU, the menu tracking) left the app's two seconds unfinished within the sleep's four real ones.
    pub fn the_platforms_context_menu() {
        let dir = dir("context-menu");
        let log = run_app("context-menu", &dir, "wait 30;realtime;rclick 40 60;sleep 4000;wait 5;quit");
        println!("{log}");
        check_log(&log, 1);
        assert!(!log.contains("kompoz-test: context menu fallback"), "macOS shows menus of its own:\n{log}");
        assert!(log.contains("kompoz-test: context menu shown"), "the menu shown:\n{log}");
        assert!(log.contains("kompoz-test: context menu still shown true"), "the app stepped as it tracks:\n{log}");
        assert!(log.contains("kompoz-test: context menu closed true"), "closed by the app:\n{log}");
        assert!(!log.contains("kompoz-test: context menu picked"), "nothing picked:\n{log}");
    }

    /// (stage 20) Two undecorated transparent windows rounded by 14 dp (blue): "Gölgeli" with a shadow, "Gölgesiz"
    /// without one; over the main window (white).
    #[kompozable]
    pub fn Shaped() {
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        for (title, shadow) in [("Gölgeli", true), ("Gölgesiz", false)] {
            let shadow = shadow.then(|| {
                ShapeShadow::new(12.dp(), 0.dp(), DpOffset::Zero, Color::Black, None, 0.6, BlendMode::SrcOver)
            });
            Window(
                on_close_request = || {},
                title = title.to_string(),
                transparent = true,
                undecorated = true,
                corner_radius = 14.dp(),
                shadow = shadow,
                state = remember_window_state(size = DpSize(200.dp(), 150.dp())),
                content = |_: &FrameWindowScope| {
                    Box(modifier = Modifier.fill_max_size().background(Color::Blue));
                },
            );
        }
    }

    /// (stage 20) The shaped windows read on the main thread once they are shown: each one's `hasShadow` and frame
    /// size, logged (`kompoz-test: shaped <title> <shadow> <width>x<height>`).
    pub fn read_the_shapes() {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let seen = ax::on_main(|mtm| {
            let windows = objc2_app_kit::NSApplication::sharedApplication(mtm).windows();
            windows
                .iter()
                .map(|w| {
                    let size = w.frame().size;
                    format!("kompoz-test: shaped {} {} {}x{}", w.title(), w.hasShadow(), size.width, size.height)
                })
                .collect::<Vec<_>>()
        });
        for line in seen {
            eprintln!("{line}");
        }
    }

    pub fn undecorated_windows_with_rounded_corners() {
        let dir = dir("shaped");
        let script = "wait 40;@Gölgeli: shot shaped.png;sleep 4000;quit";
        let log = run_app("shaped", &dir, script);
        println!("{log}");
        check_log(&log, 3);
        assert!(log.contains("kompoz-test: shaped Gölgeli true 200x150"), "macOS's shadow, no room for it:\n{log}");
        assert!(log.contains("kompoz-test: shaped Gölgesiz false 200x150"), "no shadow:\n{log}");
        let shaped = shot(&dir, "shaped.png");
        assert_eq!((shaped.width, shaped.height), (200, 150), "the window alone, no room round it");
        assert_eq!(pixel(&shaped, 1, 1)[3], 0, "outside its rounded corner: clear (no shadow of KompozR's)");
        assert_eq!(pixel(&shaped, 100, 75), [0, 0, 255, 255], "its content");
    }

    /// The app `which` run with `script` in `dir`: what it logged. Fails if it doesn't end well within two minutes.
    fn run_app(which: &str, dir: &Path, script: &str) -> String {
        run_program(&std::env::current_exe().expect("the test's program"), which, dir, script)
    }

    /// The app `which` run by `program` (this test's, or a copy of it) with `script` in `dir`: what it logged.
    fn run_program(program: &Path, which: &str, dir: &Path, script: &str) -> String {
        let mut child = Command::new(program)
            .current_dir(dir)
            .env(CHILD, which)
            .env("KOMPOZ_SCALE", "1")
            .env("KOMPOZ_SCRIPT", script)
            .env("KOMPOZ_NO_DESKTOP_ACCENT", "1")
            .env_remove("KOMPOZ_HEADLESS")
            .env_remove("KOMPOZ_PLATFORM")
            .env_remove("KOMPOZ_STATE_FILE")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the app starts");
        let reader = child.stderr.take().map(|mut e| {
            std::thread::spawn(move || {
                use std::io::Read;
                let mut s = String::new();
                let _ = e.read_to_string(&mut s);
                s
            })
        });
        let deadline = Instant::now() + Duration::from_secs(120);
        let status = loop {
            if let Some(status) = child.try_wait().expect("the app's status") {
                break status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the app '{which}' didn't quit within two minutes");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let log = reader.map(|r| r.join().unwrap_or_default()).unwrap_or_default();
        assert!(status.success(), "the app '{which}' failed ({status}):\n{log}");
        log
    }

    fn dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("macos-display").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory for the shots");
        dir
    }

    fn shot(dir: &Path, name: &str) -> RgbaImage {
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        decode_png(&bytes).unwrap_or_else(|| panic!("{name} decodes"))
    }

    fn pixel(image: &RgbaImage, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * image.width + x) * 4) as usize;
        [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2], image.rgba[i + 3]]
    }

    /// Nothing wrong logged, and `renderers` renderers on Metal.
    fn check_log(log: &str, renderers: usize) {
        for line in ["GPU validation:", "no window", "couldn't be opened", "no window titled"] {
            assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
        }
        assert_eq!(log.matches("renderer: KompozR on metal").count(), renderers, "a device each:\n{log}");
    }

    /// (stage 20) A transparent window's backdrop: an NSVisualEffectView behind its view, its content told it is
    /// blurred (unless Accessibility's Reduce transparency is on: then not); see-through around its card, the card
    /// translucent; nothing wrong logged.
    pub fn a_transparent_window_s_backdrop() {
        let dir = dir("backdrop");
        let log = run_app("backdrop", &dir, "wait 40;@Glass: shot glass.png;wait 5;quit");
        println!("{log}");
        check_log(&log, 2);
        let glass = shot(&dir, "glass.png");
        assert_eq!((glass.width, glass.height), (200, 150));
        assert_eq!(pixel(&glass, 5, 5)[3], 0, "see-through around its card");
        let card = pixel(&glass, 100, 75)[3];
        assert!((100..=160).contains(&card), "the card translucent: alpha {card}");
        let reduced = Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "reduceTransparency"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "1");
        let blurred = log.lines().rfind(|l| l.contains("kompoz-test: blurred")).unwrap_or_default();
        assert_eq!(blurred, format!("kompoz-test: blurred {}", !reduced), "Reduce transparency {reduced}:\n{log}");
    }

    pub fn the_counter_in_a_window() {
        let dir = dir("counter");
        let script = "wait 30;shot before.png;click 70 70;wait 30;shot after.png;resize 500 400;sleep 1500;wait 10;\
                      shot resized.png;quit";
        let log = run_app("counter", &dir, script);
        println!("{log}");
        check_log(&log, 1);
        let (before, after) = (shot(&dir, "before.png"), shot(&dir, "after.png"));
        assert_eq!((before.width, before.height), (360, 480), "the window's size");
        assert_ne!(before.rgba, after.rgba, "the click changed nothing");
        assert_eq!(pixel(&before, 300, 400), [255, 255, 255, 255], "its background");
        let resized = shot(&dir, "resized.png");
        assert_eq!((resized.width, resized.height), (500, 400), "the window wasn't resized");
    }

    pub fn several_windows() {
        let dir = dir("windows");
        let script = "wait 30;click 100 100;wait 60;@İkinci: shot second.png;@Üçüncü: shot third.png;wait 5;\
                      shot main.png;@İkinci: window close;wait 30;shot after.png;quit";
        let log = run_app("windows", &dir, script);
        println!("{log}");
        check_log(&log, 3);
        let second = shot(&dir, "second.png");
        assert_eq!((second.width, second.height), (160, 120), "the second window at its state's size");
        assert_eq!(pixel(&second, 80, 60), [255, 0, 0, 255]);
        let third = shot(&dir, "third.png");
        assert!(third.width > 100 && third.height > 80, "the third zoomed: {}x{}", third.width, third.height);
        assert_eq!(pixel(&third, 10, 10), [0, 0, 255, 255]);
        assert_eq!(pixel(&shot(&dir, "main.png"), 300, 400), [255, 255, 255, 255]);
        assert!(dir.join("after.png").exists(), "the main window went on after the second closed");
    }

    pub fn a_transparent_window_with_an_icon_and_a_menu_bar() {
        let dir = dir("extras");
        let script = "wait 40;@Üçüncü: shot third.png;wait 10;shot main.png;quit";
        let log = run_app("extras", &dir, script);
        println!("{log}");
        check_log(&log, 2);
        let third = shot(&dir, "third.png");
        assert_eq!((third.width, third.height), (200, 150));
        assert_eq!(pixel(&third, 150, 120)[3], 0, "see-through where it draws nothing");
        assert_eq!(pixel(&third, 20, 90), [255, 0, 0, 255], "its content as drawn");
        assert_eq!(pixel(&third, 150, 10)[3], 0, "its menu bar macOS's, not drawn in it");
        assert_eq!(pixel(&shot(&dir, "main.png"), 300, 400), [255, 255, 255, 255]);
    }

    /// The Counter with a text field ("merhaba", tagged "alan", its input wrong: "Zorunlu alan").
    #[kompozable]
    pub fn Accessible() {
        let count = remember_saveable(|| mutable_state_of(0));
        let field = remember_text_field_state("merhaba".to_string());
        Column(
            modifier = Modifier.fill_max_size().background(Color::White).padding(24.dp()),
            vertical_arrangement = Arrangement::spaced_by(16.dp()),
            content = move || {
                Box(
                    modifier = Modifier
                        .size_wh(120.dp(), 80.dp())
                        .background(Color::from_argb(0xff3f51b5))
                        .clickable(role = Some(Role::Button), on_click = move || count.set(count.get() + 1)),
                    content_alignment = Alignment::Center,
                    content = || BasicText("+1"),
                );
                BasicText(format!("Sayaç: {}", count.get()));
                BasicTextField(
                    field.clone(),
                    modifier = Modifier.width(200.dp()).test_tag("alan").semantics(|c| c.error("Zorunlu alan")),
                    line_limits = TextFieldLineLimits::SingleLine,
                );
            },
        );
    }

    /// What the accessibility test reads of an element (NSAccessibility's properties, as plain data: the elements
    /// stay on the main thread).
    #[derive(Clone, Debug, Default)]
    pub struct Seen {
        pub role: String,
        pub subrole: String,
        pub label: String,
        pub title: String,
        pub value: String,
        pub identifier: String,
        pub frame: (f64, f64, f64, f64),
        pub focused: bool,
    }

    /// NSAccessibility asked as an assistive technology asks (AppKit's server calls these same methods), from the
    /// app's own process.
    mod ax {
        use super::Seen;
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2::{MainThreadMarker, msg_send};
        use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSWindow};
        use objc2_foundation::{NSArray, NSNumber, NSPoint, NSProcessInfo, NSRange, NSRect, NSString};

        /// `f` on the main thread (inside the app's loop, which serves the main dispatch queue as it waits).
        pub fn on_main<R: Send>(f: impl FnOnce(MainThreadMarker) -> R + Send) -> R {
            let mut out = None;
            dispatch2::DispatchQueue::main().exec_sync(|| {
                out = Some(f(MainThreadMarker::new().expect("the main queue runs on the main thread")));
            });
            out.expect("the main queue ran it")
        }

        /// The app's KompozView (a window's content).
        pub fn view(mtm: MainThreadMarker) -> Option<Retained<AnyObject>> {
            let windows = NSApplication::sharedApplication(mtm).windows();
            let mut views = windows.iter().filter_map(|w| w.contentView());
            views.find(|v| v.class().name().to_str() == Ok("KompozView")).map(Into::into)
        }

        /// An NSString property (a number's as its decimal).
        fn text(obj: &AnyObject, which: &str) -> String {
            // SAFETY: NSAccessibility's getters of an object (an NSString, an NSNumber for a value) or none.
            let value: Option<Retained<AnyObject>> = unsafe {
                match which {
                    "role" => msg_send![obj, accessibilityRole],
                    "subrole" => msg_send![obj, accessibilitySubrole],
                    "label" => msg_send![obj, accessibilityLabel],
                    "title" => msg_send![obj, accessibilityTitle],
                    "identifier" => msg_send![obj, accessibilityIdentifier],
                    _ => msg_send![obj, accessibilityValue],
                }
            };
            let Some(value) = value else { return String::new() };
            if let Some(s) = value.downcast_ref::<NSString>() {
                return s.to_string();
            }
            value.downcast_ref::<NSNumber>().map(|n| n.as_f64().to_string()).unwrap_or_default()
        }

        pub fn seen(obj: &AnyObject) -> Seen {
            // SAFETY: NSAccessibility's frame (an NSRect) and focus (a BOOL).
            let (frame, focused): (NSRect, bool) =
                unsafe { (msg_send![obj, accessibilityFrame], msg_send![obj, isAccessibilityFocused]) };
            Seen {
                role: text(obj, "role"),
                subrole: text(obj, "subrole"),
                label: text(obj, "label"),
                title: text(obj, "title"),
                value: text(obj, "value"),
                identifier: text(obj, "identifier"),
                frame: (frame.origin.x, frame.origin.y, frame.size.width, frame.size.height),
                focused,
            }
        }

        pub fn children(obj: &AnyObject) -> Vec<Retained<AnyObject>> {
            // SAFETY: NSAccessibility's children (an array of elements, or none).
            let kids: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![obj, accessibilityChildren] };
            kids.map(|k| k.to_vec()).unwrap_or_default()
        }

        /// The view's elements, depth first, each with what is seen of it.
        pub fn walk(view: &Retained<AnyObject>) -> Vec<(Retained<AnyObject>, Seen)> {
            let mut out = Vec::new();
            let mut stack = children(view);
            stack.reverse();
            while let Some(e) = stack.pop() {
                let mut kids = children(&e);
                kids.reverse();
                let seen = seen(&e);
                out.push((e, seen));
                stack.extend(kids);
            }
            out
        }

        /// The first of the view's elements `pick` takes.
        pub fn find(mtm: MainThreadMarker, pick: impl Fn(&Seen) -> bool) -> Option<Retained<AnyObject>> {
            walk(&view(mtm)?).into_iter().find(|(_, s)| pick(s)).map(|(e, _)| e)
        }

        pub fn press(obj: &AnyObject) -> bool {
            // SAFETY: NSAccessibility's press action.
            unsafe { msg_send![obj, accessibilityPerformPress] }
        }

        pub fn focus(obj: &AnyObject) {
            // SAFETY: NSAccessibility's focus setter.
            unsafe { msg_send![obj, setAccessibilityFocused: true] }
        }

        pub fn selected_range(obj: &AnyObject) -> (usize, usize) {
            // SAFETY: NSAccessibility's selected text range (an NSRange).
            let r: NSRange = unsafe { msg_send![obj, accessibilitySelectedTextRange] };
            (r.location, r.length)
        }

        pub fn select(obj: &AnyObject, location: usize, length: usize) {
            // SAFETY: NSAccessibility's selected text range setter.
            unsafe { msg_send![obj, setAccessibilitySelectedTextRange: NSRange::new(location, length)] }
        }

        pub fn selected_text(obj: &AnyObject) -> String {
            // SAFETY: NSAccessibility's selected text (an NSString, or none).
            let s: Option<Retained<NSString>> = unsafe { msg_send![obj, accessibilitySelectedText] };
            s.map(|s| s.to_string()).unwrap_or_default()
        }

        pub fn characters(obj: &AnyObject) -> isize {
            // SAFETY: NSAccessibility's number of characters (an NSInteger).
            unsafe { msg_send![obj, accessibilityNumberOfCharacters] }
        }

        pub fn line(obj: &AnyObject) -> isize {
            // SAFETY: NSAccessibility's insertion point's line (an NSInteger).
            unsafe { msg_send![obj, accessibilityInsertionPointLineNumber] }
        }

        pub fn frame_for_range(obj: &AnyObject, location: usize, length: usize) -> NSRect {
            // SAFETY: NSAccessibility's frame of a text range (an NSRect).
            unsafe { msg_send![obj, accessibilityFrameForRange: NSRange::new(location, length)] }
        }

        /// Whether the old (attribute) API lists attribute `name`, and its value as text.
        pub fn attribute(obj: &AnyObject, name: &str) -> (bool, String) {
            let name = NSString::from_str(name);
            // SAFETY: NSObject's (NSAccessibility) attribute names (an array of NSStrings) and an attribute's value.
            let (names, value): (Retained<NSArray<NSString>>, Option<Retained<AnyObject>>) = unsafe {
                (msg_send![obj, accessibilityAttributeNames], msg_send![obj, accessibilityAttributeValue: &*name])
            };
            let listed = names.iter().any(|n| *n == *name);
            let value = value.and_then(|v| v.downcast_ref::<NSString>().map(|s| s.to_string())).unwrap_or_default();
            (listed, value)
        }

        /// The element at a point of the screen, as the view answers.
        pub fn hit(view: &Retained<AnyObject>, x: f64, y: f64) -> Option<Retained<AnyObject>> {
            // SAFETY: NSAccessibility's hit test (a point of the screen; an element, or none).
            unsafe { msg_send![view, accessibilityHitTest: NSPoint::new(x, y)] }
        }

        pub fn focused(view: &Retained<AnyObject>) -> Option<Retained<AnyObject>> {
            // SAFETY: NSAccessibility's focused element (an element, or none).
            unsafe { msg_send![view, accessibilityFocusedUIElement] }
        }

        /// The mouse's event of `kind` sent to the view at its point (`x`, `y` points from its top left), as AppKit
        /// sends a view its mouse (left button: down, up; a move with no button held).
        pub fn mouse(mtm: MainThreadMarker, kind: NSEventType, x: f64, y: f64) {
            let Some(view) = view(mtm) else { return };
            // SAFETY: NSView's window, flippedness, bounds and conversion to its window's base coordinates.
            let (window, flipped, bounds): (Option<Retained<NSWindow>>, bool, NSRect) =
                unsafe { (msg_send![&*view, window], msg_send![&*view, isFlipped], msg_send![&*view, bounds]) };
            let Some(window) = window else { return };
            let p = NSPoint::new(x, if flipped { y } else { bounds.size.height - y });
            // SAFETY: as above (none: the window's base coordinates).
            let at: NSPoint = unsafe { msg_send![&*view, convertPoint: p, toView: None::<&AnyObject>] };
            let time = NSProcessInfo::processInfo().systemUptime();
            let Some(event) = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind,
                at,
                NSEventModifierFlags(0),
                time,
                window.windowNumber(),
                None,
                0,
                if kind == NSEventType::MouseMoved { 0 } else { 1 },
                if kind == NSEventType::LeftMouseDown { 1.0 } else { 0.0 },
            ) else {
                return;
            };
            // SAFETY: NSResponder's mouse methods, given an event of their kind.
            unsafe {
                match kind {
                    NSEventType::LeftMouseDown => msg_send![&*view, mouseDown: &*event],
                    NSEventType::LeftMouseUp => msg_send![&*view, mouseUp: &*event],
                    _ => msg_send![&*view, mouseMoved: &*event],
                }
            }
        }

        /// The app asked to quit (its delegate's: the loop ends, its state written).
        pub fn quit(mtm: MainThreadMarker) {
            NSApplication::sharedApplication(mtm).terminate(None);
        }
    }

    /// Until `f` (on the main thread) gives something, within 30 s.
    fn until<R: Send>(what: &str, f: impl Fn(objc2::MainThreadMarker) -> Option<R> + Send + Sync) -> R {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(r) = ax::on_main(&f) {
                return r;
            }
            assert!(Instant::now() < deadline, "{what}: not within 30 s");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn is_button(s: &Seen) -> bool {
        s.role == "AXButton" && s.label == "+1"
    }

    fn is_field(s: &Seen) -> bool {
        s.role == "AXTextField"
    }

    /// In the app's process, on a thread of its own (the app on the main thread): its accessibility read and acted
    /// on, the verdict logged ("accessibility: passed", or what failed), then the app asked to quit.
    pub fn read_the_accessibility() {
        let verdict = std::panic::catch_unwind(|| {
            // The tree (published as AppKit first asks for the view's children): the button, the count, the field.
            let all = until("the view's elements", |mtm| {
                let all: Vec<Seen> = ax::walk(&ax::view(mtm)?).into_iter().map(|(_, s)| s).collect();
                (all.iter().any(is_button) && all.iter().any(is_field)).then_some(all)
            });
            eprintln!("accessibility: the view's elements: {all:#?}");
            assert!(all.iter().any(|s| s.role == "AXStaticText" && s.value == "Sayaç: 0"), "the count");
            let field = all.iter().find(|s| is_field(s)).expect("the field");
            assert_eq!((field.value.as_str(), field.identifier.as_str()), ("merhaba", "alan"));
            // (A plain field: no subrole; no title without a label of its own.)
            assert_eq!((field.subrole.as_str(), field.title.as_str()), ("", ""));
            let button = all.iter().find(|s| is_button(s)).expect("the button").clone();
            let (_, _, w, h) = button.frame;
            assert!(w > 50.0 && h > 30.0, "the button's frame: {:?}", button.frame);
            // The view's hit test at the button's middle: the button.
            let hit = ax::on_main(move |mtm| {
                let (x, y, w, h) = button.frame;
                ax::hit(&ax::view(mtm)?, x + w / 2.0, y + h / 2.0).map(|e| ax::seen(&e))
            });
            assert_eq!(hit.map(|s| (s.role, s.label)), Some(("AXButton".into(), "+1".into())), "the hit test");
            // Through the old (attribute) API: its role; WebKit's AXInvalid on the field whose input is wrong.
            let role = ax::on_main(|mtm| ax::find(mtm, is_button).map(|e| ax::attribute(&e, "AXRole")));
            assert_eq!(role, Some((true, "AXButton".into())), "AXRole");
            let invalid = ax::on_main(|mtm| ax::find(mtm, is_field).map(|e| ax::attribute(&e, "AXInvalid")));
            assert_eq!(invalid, Some((true, "true".into())), "AXInvalid");
            // Pressed: the count goes up.
            assert!(ax::on_main(|mtm| ax::find(mtm, is_button).is_some_and(|e| ax::press(&e))), "pressed");
            until("the count after the press", |mtm| {
                ax::find(mtm, |s| s.role == "AXStaticText" && s.value == "Sayaç: 1").map(|_| ())
            });
            // The mouse pressed on the button, its release taken by another tracking loop (a menu's, a modal
            // session's): the view hears a move with no button held next — the press called off (Compose's pointer
            // input cancellation), its late release left out — nothing clicked. Then a whole click counts.
            let middle = (24.0 + 60.0, 24.0 + 40.0);
            ax::on_main(|mtm| {
                ax::mouse(mtm, objc2_app_kit::NSEventType::LeftMouseDown, middle.0, middle.1);
                ax::mouse(mtm, objc2_app_kit::NSEventType::MouseMoved, middle.0 + 2.0, middle.1);
                ax::mouse(mtm, objc2_app_kit::NSEventType::LeftMouseUp, middle.0 + 2.0, middle.1);
            });
            std::thread::sleep(Duration::from_millis(800));
            let counted = ax::on_main(|mtm| {
                ax::find(mtm, |s| s.role == "AXStaticText" && s.value.starts_with("Sayaç")).map(|e| ax::seen(&e).value)
            });
            assert_eq!(counted.as_deref(), Some("Sayaç: 1"), "a press whose release went elsewhere clicked nothing");
            ax::on_main(|mtm| {
                ax::mouse(mtm, objc2_app_kit::NSEventType::LeftMouseDown, middle.0, middle.1);
                ax::mouse(mtm, objc2_app_kit::NSEventType::LeftMouseUp, middle.0, middle.1);
            });
            until("the count after a whole click", |mtm| {
                ax::find(mtm, |s| s.role == "AXStaticText" && s.value == "Sayaç: 2").map(|_| ())
            });
            // The field focused: its focus, the view's focused element, its text and its caret.
            ax::on_main(|mtm| ax::find(mtm, is_field).map(|e| ax::focus(&e)));
            let caret = until("the field focused", |mtm| {
                let e = ax::find(mtm, |s| is_field(s) && s.focused)?;
                let focused = ax::focused(&ax::view(mtm)?).map(|f| ax::seen(&f).role);
                (focused.as_deref() == Some("AXTextField")).then(|| ax::selected_range(&e))
            });
            assert!(caret.0 + caret.1 <= 7, "the caret in the text: {caret:?}");
            let (count, line, caret_box) = ax::on_main(|mtm| {
                let e = ax::find(mtm, is_field).expect("the field");
                (ax::characters(&e), ax::line(&e), ax::frame_for_range(&e, 0, 1).size.height)
            });
            assert_eq!((count, line), (7, 0), "its characters, its caret's line");
            assert!(caret_box > 0.0, "the caret's box");
            // Its characters where they are laid out (its text layout): the first narrower than the whole text.
            let (first, all) = ax::on_main(|mtm| {
                let e = ax::find(mtm, is_field).expect("the field");
                (ax::frame_for_range(&e, 0, 1), ax::frame_for_range(&e, 0, 7))
            });
            assert!(
                first.size.width > 0.0 && first.size.width < all.size.width && first.origin.x <= all.origin.x + 0.5,
                "the first character's frame {first:?}, the text's {all:?}"
            );
            // Its selection set: read back, its text.
            ax::on_main(|mtm| ax::find(mtm, is_field).map(|e| ax::select(&e, 1, 3)));
            let selected = until("the selection set", |mtm| {
                let e = ax::find(mtm, is_field)?;
                (ax::selected_range(&e) == (1, 3)).then(|| ax::selected_text(&e))
            });
            assert_eq!(selected, "erh");
        });
        match verdict {
            Ok(()) => eprintln!("accessibility: passed"),
            Err(e) => {
                let why =
                    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                eprintln!("accessibility: FAILED: {}", why.unwrap_or_default());
            }
        }
        ax::on_main(ax::quit);
    }

    pub fn the_accessibility_from_inside() {
        let dir = dir("accessibility");
        let log = run_app("accessibility", &dir, "");
        println!("{log}");
        check_log(&log, 1);
        assert!(!log.contains("accessibility: FAILED"), "{log}");
        assert!(log.contains("accessibility: passed"), "the accessibility wasn't read:\n{log}");
    }
    // ---- The windows' states, both ways ----

    thread_local! {
        /// The windows' states by title (on the app's main thread: the reader reaches them through the main queue).
        static STATES: RefCell<Vec<(&'static str, WindowState)>> = const { RefCell::new(Vec::new()) };
        /// Whether each window has the focus, as its content reads it (LocalWindowInfo).
        static FOCUSED: RefCell<Vec<(&'static str, bool)>> = const { RefCell::new(Vec::new()) };
    }

    /// "Bir"'s `on_close_request` ran.
    static CLOSED: AtomicBool = AtomicBool::new(false);

    /// The main window white, "Bir" (200 by 150 dp at 100, 120, red; its close request takes it out) and "İki" (220 by
    /// 160 dp, centered, blue), their states where the reader finds them.
    #[kompozable]
    pub fn States() {
        let shown = remember(|| mutable_state_of(true));
        let first = remember_window_state(
            position = WindowPosition::Absolute { x: 100.dp(), y: 120.dp() },
            size = DpSize(200.dp(), 150.dp()),
        );
        let second = remember_window_state(
            position = WindowPosition::Aligned(Alignment::Center),
            size = DpSize(220.dp(), 160.dp()),
        );
        {
            let (first, second) = (first.clone(), second.clone());
            SideEffect(move || {
                STATES.with(|s| *s.borrow_mut() = vec![("Bir", first.clone()), ("İki", second.clone())]);
            });
        }
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        if shown.get() {
            let hide = shown.clone();
            Window(
                on_close_request = move || {
                    CLOSED.store(true, Ordering::SeqCst);
                    hide.set(false);
                },
                title = "Bir".to_string(),
                state = first,
                content = |_: &FrameWindowScope| Focus("Bir", Color::Red),
            );
        }
        Window(
            on_close_request = || {},
            title = "İki".to_string(),
            state = second,
            content = |_: &FrameWindowScope| Focus("İki", Color::Blue),
        );
    }

    /// A window's content: `color`, and whether the window has the focus told to the reader.
    #[kompozable]
    fn Focus(title: &'static str, color: Color) {
        let focused = LocalWindowInfo.current().is_window_focused();
        SideEffect(move || {
            FOCUSED.with(|f| {
                let mut f = f.borrow_mut();
                f.retain(|(t, _)| *t != title);
                f.push((title, focused));
            });
        });
        Box(modifier = Modifier.fill_max_size().background(color));
    }

    /// The app's windows as AppKit has them, asked on the main thread.
    mod win {
        use super::{FOCUSED, STATES};
        use kompoz_ui::window::WindowState;
        use objc2::MainThreadMarker;
        use objc2::rc::Retained;
        use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSScreen, NSWindow};
        use objc2_foundation::{NSPoint, NSSize};

        /// The app's visible window titled `title`.
        pub fn window(mtm: MainThreadMarker, title: &str) -> Option<Retained<NSWindow>> {
            NSApplication::sharedApplication(mtm)
                .windows()
                .iter()
                .find(|w| w.isVisible() && w.title().to_string() == title)
        }

        /// The first screen's height: AppKit's y (up from its bottom) to the desktop's (down from its top).
        fn top(mtm: MainThreadMarker) -> f64 {
            NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
        }

        /// The window's frame's top left, the desktop's points (from the first screen's top left, down).
        pub fn top_left(mtm: MainThreadMarker, w: &NSWindow) -> (f64, f64) {
            let f = w.frame();
            (f.origin.x, top(mtm) - (f.origin.y + f.size.height))
        }

        /// The window's content's size, points.
        pub fn content_size(w: &NSWindow) -> (f64, f64) {
            let r = w.contentRectForFrameRect(w.frame());
            (r.size.width, r.size.height)
        }

        /// Moved by AppKit, its frame's top left to `x`, `y` of the desktop.
        pub fn move_to(mtm: MainThreadMarker, w: &NSWindow, x: f64, y: f64) {
            w.setFrameTopLeftPoint(NSPoint::new(x, top(mtm) - y));
        }

        pub fn resize(w: &NSWindow, width: f64, height: f64) {
            w.setContentSize(NSSize::new(width, height));
        }

        /// The app's loop woken (an application-defined event): it steps, its windows synced with their states.
        pub fn wake(mtm: MainThreadMarker) {
            let event =
                NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                    NSEventType::ApplicationDefined,
                    NSPoint::new(0.0, 0.0),
                    NSEventModifierFlags(0),
                    0.0,
                    0,
                    None,
                    0,
                    0,
                    0,
                );
            if let Some(event) = event {
                NSApplication::sharedApplication(mtm).postEvent_atStart(&event, false);
            }
        }

        /// Window `title`'s state.
        pub fn state(title: &str) -> WindowState {
            STATES.with(|s| s.borrow().iter().find(|(t, _)| *t == title).map(|(_, s)| s.clone())).expect("its state")
        }

        /// Whether window `title`'s content says it has the focus.
        pub fn focused(title: &str) -> bool {
            FOCUSED.with(|f| f.borrow().iter().any(|(t, on)| *t == title && *on))
        }

        /// The app in front (a program started from a shell isn't, until it asks).
        pub fn activate(mtm: MainThreadMarker) {
            #[allow(deprecated)]
            NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        }

        /// The title of the app's key window, and of its front window.
        pub fn key_and_front(mtm: MainThreadMarker) -> (String, String) {
            let app = NSApplication::sharedApplication(mtm);
            let key = app.keyWindow().map(|w| w.title().to_string()).unwrap_or_default();
            let front = app.orderedWindows().firstObject().map(|w| w.title().to_string()).unwrap_or_default();
            (key, front)
        }
    }

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() <= 1.0 && (a.1 - b.1).abs() <= 1.0
    }

    fn absolute(x: f32, y: f32) -> WindowPosition {
        WindowPosition::Absolute { x: Dp(x), y: Dp(y) }
    }

    /// `f` on the main thread, then the app's loop woken (what `f` changed synced at its next step).
    fn act<R: Send>(f: impl FnOnce(objc2::MainThreadMarker) -> R + Send) -> R {
        ax::on_main(move |mtm| {
            let r = f(mtm);
            win::wake(mtm);
            r
        })
    }

    /// In the app's process, on a thread of its own: its windows moved, resized, zoomed, minimized, made full screen,
    /// focused and closed by AppKit (their states following) and by their states (the windows following), the verdict
    /// logged ("states: passed", or what failed), then the app asked to quit.
    pub fn follow_the_states() {
        let verdict = std::panic::catch_unwind(|| {
            use objc2_app_kit::NSWindowStyleMask;
            until("both windows", |mtm| {
                (win::window(mtm, "Bir").is_some() && win::window(mtm, "İki").is_some()).then_some(())
            });
            ax::on_main(win::activate);
            // As they opened: "Bir" where its state put it, at its size; "İki" in the middle of the screen's visible
            // part (the menu bar and the Dock left out).
            let (at, size) = ax::on_main(|mtm| {
                let w = win::window(mtm, "Bir").expect("Bir");
                (win::top_left(mtm, &w), win::content_size(&w))
            });
            assert!(near(at, (100.0, 120.0)) && near(size, (200.0, 150.0)), "Bir at {at:?}, {size:?}");
            let (offset, expected) = ax::on_main(|mtm| {
                let w = win::window(mtm, "İki").expect("İki");
                let v = w.screen().expect("its screen").visibleFrame();
                let f = w.frame();
                let (cw, ch) = win::content_size(&w);
                let left = f.origin.x - v.origin.x;
                let down = (v.origin.y + v.size.height) - (f.origin.y + f.size.height);
                ((left, down), ((v.size.width - cw) / 2.0, (v.size.height - ch) / 2.0))
            });
            assert!(near(offset, (expected.0.round(), expected.1.round())), "İki at {offset:?}, centered {expected:?}");
            // The window → its state: moved, resized, zoomed and back, minimized and back.
            act(|mtm| win::move_to(mtm, &win::window(mtm, "Bir").expect("Bir"), 150.0, 200.0));
            until("Bir's state at its new place", |_| {
                (win::state("Bir").position() == absolute(150.0, 200.0)).then_some(())
            });
            act(|mtm| win::resize(&win::window(mtm, "Bir").expect("Bir"), 240.0, 170.0));
            until("Bir's state at its new size", |_| {
                (win::state("Bir").size() == DpSize(240.dp(), 170.dp())).then_some(())
            });
            act(|mtm| win::window(mtm, "Bir").expect("Bir").zoom(None));
            until("Bir's state maximized", |_| {
                (win::state("Bir").placement() == WindowPlacement::Maximized).then_some(())
            });
            act(|mtm| win::window(mtm, "Bir").expect("Bir").zoom(None));
            until("Bir's state floating", |_| {
                (win::state("Bir").placement() == WindowPlacement::Floating).then_some(())
            });
            act(|mtm| win::window(mtm, "Bir").expect("Bir").miniaturize(None));
            // (AppKit's own answer first: where it never minimizes the window, a plain one tells whether this machine
            // minimizes any — its Dock does it — or the platform's window is at fault.)
            let minimizes = within(Duration::from_secs(30), |mtm| any_window(mtm, "Bir").isMiniaturized());
            if minimizes {
                followed("Bir's state minimized", "Bir", || win::state("Bir").is_minimized());
                act(|mtm| any_window(mtm, "Bir").deminiaturize(None));
                followed("Bir's state restored", "Bir", || !win::state("Bir").is_minimized());
            } else {
                let how = machine("Bir");
                assert!(
                    !plain_window_can(|w| w.miniaturize(None), |w| w.isMiniaturized(), |w| w.deminiaturize(None)),
                    "Bir not minimized by AppKit's miniaturize: in 30 s, though a plain window is ({how})"
                );
                skipped("minimizing (AppKit's miniaturize: minimizes no window here)", &how);
            }
            // The state → its window: moved, resized, zoomed and back, minimized and back.
            act(|_| win::state("Bir").set_position(absolute(60.0, 90.0)));
            until("Bir moved by its state", |mtm| {
                let w = win::window(mtm, "Bir")?;
                near(win::top_left(mtm, &w), (60.0, 90.0)).then_some(())
            });
            act(|_| win::state("Bir").set_size(DpSize(180.dp(), 140.dp())));
            until("Bir resized by its state", |mtm| {
                let w = win::window(mtm, "Bir")?;
                near(win::content_size(&w), (180.0, 140.0)).then_some(())
            });
            act(|_| win::state("Bir").set_placement(WindowPlacement::Maximized));
            until("Bir zoomed by its state", |mtm| win::window(mtm, "Bir")?.isZoomed().then_some(()));
            act(|_| win::state("Bir").set_placement(WindowPlacement::Floating));
            until("Bir unzoomed by its state", |mtm| (!win::window(mtm, "Bir")?.isZoomed()).then_some(()));
            if minimizes {
                act(|_| win::state("Bir").set_is_minimized(true));
                until("Bir minimized by its state", |mtm| any_window(mtm, "Bir").isMiniaturized().then_some(()));
                act(|_| win::state("Bir").set_is_minimized(false));
                until("Bir restored by its state", |mtm| {
                    win::window(mtm, "Bir").is_some_and(|w| !w.isMiniaturized()).then_some(())
                });
            }
            // Full screen by its state, out of it by AppKit (its own space, animated: each waits for the other).
            act(|_| win::state("İki").set_placement(WindowPlacement::Fullscreen));
            let full = within(Duration::from_secs(30), |mtm| {
                win::window(mtm, "İki").is_some_and(|w| w.styleMask().contains(NSWindowStyleMask::FullScreen))
            });
            if full {
                until("İki's state full screen", |_| {
                    (win::state("İki").placement() == WindowPlacement::Fullscreen).then_some(())
                });
                std::thread::sleep(Duration::from_secs(1)); // (the space's animation over)
                act(|mtm| win::window(mtm, "İki").expect("İki").toggleFullScreen(None));
                until("İki's state out of full screen", |mtm| {
                    let w = win::window(mtm, "İki")?;
                    (!w.styleMask().contains(NSWindowStyleMask::FullScreen)
                        && win::state("İki").placement() == WindowPlacement::Floating)
                        .then_some(())
                });
                std::thread::sleep(Duration::from_secs(1));
            } else {
                let how = machine("İki");
                let is_full = |w: &objc2_app_kit::NSWindow| w.styleMask().contains(NSWindowStyleMask::FullScreen);
                assert!(
                    !plain_window_can(|w| w.toggleFullScreen(None), is_full, |w| w.toggleFullScreen(None)),
                    "İki not made full screen by its state in 30 s, though a plain window is ({how})"
                );
                skipped("full screen (AppKit's toggleFullScreen: takes no window to a space of its own here)", &how);
                act(|_| win::state("İki").set_placement(WindowPlacement::Floating));
            }
            // The focus: "İki" made key by AppKit, then "Bir" brought to the front by its state. A window is key only
            // in the active app: where this machine doesn't make the app active (activateIgnoringOtherApps:, as the
            // platform asks), only the order of the windows is checked.
            act(|mtm| {
                win::activate(mtm);
                win::window(mtm, "İki").expect("İki").makeKeyAndOrderFront(None);
            });
            let active =
                within(Duration::from_secs(10), |mtm| objc2_app_kit::NSApplication::sharedApplication(mtm).isActive());
            if active {
                until("İki focused", |_| (win::focused("İki") && !win::focused("Bir")).then_some(()));
                act(|_| win::state("Bir").to_front());
                until("Bir to the front with the focus", |mtm| {
                    let (key, front) = win::key_and_front(mtm);
                    (key == "Bir" && front == "Bir" && win::focused("Bir") && !win::focused("İki")).then_some(())
                });
            } else {
                skipped("the focus (the app isn't made active here)", &machine("İki"));
                until("İki in front", |mtm| (win::key_and_front(mtm).1 == "İki").then_some(()));
                act(|_| win::state("Bir").to_front());
                until("Bir to the front", |mtm| (win::key_and_front(mtm).1 == "Bir").then_some(()));
            }
            // Closed by AppKit (its close button's): its close request, which takes it out; the other stays.
            act(|mtm| win::window(mtm, "Bir").expect("Bir").performClose(None));
            until("Bir closed by its close request", |mtm| {
                (CLOSED.load(Ordering::SeqCst) && win::window(mtm, "Bir").is_none()).then_some(())
            });
            assert!(ax::on_main(|mtm| win::window(mtm, "İki").is_some()), "İki stays open");
        });
        report("states", verdict);
        ax::on_main(ax::quit);
    }

    /// Window `title`'s state follows what AppKit did to it (`done`, read on the main thread) within 30 s — without
    /// the test waking the app's loop: AppKit tells some of it on its own time (miniaturize:'s end), and the platform
    /// must wake its loop for that itself. If not, the failure says why: who AppKit tells (the window's delegate,
    /// which must be the platform's view, answering the notification's methods), and whether the state follows once
    /// the loop is woken (the notification came, the loop slept through it) or not even then (it never came, or went
    /// elsewhere).
    fn followed(what: &str, title: &'static str, done: impl Fn() -> bool + Send + Sync) {
        if within(Duration::from_secs(30), |_| done()) {
            return;
        }
        let told = ax::on_main(move |mtm| {
            use objc2::runtime::{AnyObject, Sel};
            let w = any_window(mtm, title);
            let class = |o: Option<&AnyObject>| o.map_or("none".to_string(), |o| format!("{:?}", o.class().name()));
            let delegate = w.delegate();
            let delegate: Option<&AnyObject> = delegate.as_deref().map(|d| d.as_ref());
            let view = w.contentView();
            let view: Option<&AnyObject> = view.as_deref().map(|v| v.as_ref());
            let same = matches!((delegate, view), (Some(d), Some(v)) if std::ptr::eq(d, v));
            let answers = |name: &std::ffi::CStr| {
                // SAFETY: NSObject's respondsToSelector: on the delegate (an NSObject).
                delegate.is_some_and(|d| -> bool {
                    unsafe { objc2::msg_send![d, respondsToSelector: Sel::register(name)] }
                })
            };
            format!(
                "AppKit: minimized {}, zoomed {}, visible {}; its delegate {} (its view {}: the same {same}), \
                 answering windowDidMiniaturize: {}, windowDidDeminiaturize: {}",
                w.isMiniaturized(),
                w.isZoomed(),
                w.isVisible(),
                class(delegate),
                class(view),
                answers(c"windowDidMiniaturize:"),
                answers(c"windowDidDeminiaturize:"),
            )
        });
        act(|_| ());
        let after_wake = within(Duration::from_secs(5), |_| done());
        panic!(
            "{what}: not within 30 s ({told}; {}; {})",
            if after_wake { "followed once the test woke the loop" } else { "not even once the test woke the loop" },
            machine(title)
        );
    }

    /// The app's window titled `title`, visible or not (a minimized one isn't).
    fn any_window(mtm: objc2::MainThreadMarker, title: &str) -> objc2::rc::Retained<objc2_app_kit::NSWindow> {
        objc2_app_kit::NSApplication::sharedApplication(mtm)
            .windows()
            .iter()
            .find(|w| w.title().to_string() == title)
            .expect("the window")
    }

    /// Whether `f` (on the main thread) says so within `limit`.
    fn within(limit: Duration, f: impl Fn(objc2::MainThreadMarker) -> bool + Send + Sync) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            if ax::on_main(&f) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The plain windows opened so far (each its own title: a closed one stays in the app's list).
    static PLAIN_WINDOWS: AtomicUsize = AtomicUsize::new(0);

    /// Whether AppKit does a thing to a plain NSWindow of the test's own (titled, closable, minimizable, resizable,
    /// able to go full screen: as the platform's are, without anything of the platform's) on this machine: `start` on
    /// it, then `done` within 30 s; `undo` after if it was (until `done` no more), and the window closed.
    fn plain_window_can(
        start: fn(&objc2_app_kit::NSWindow),
        done: fn(&objc2_app_kit::NSWindow) -> bool,
        undo: fn(&objc2_app_kit::NSWindow),
    ) -> bool {
        use objc2::MainThreadOnly;
        use objc2_app_kit::{NSBackingStoreType, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};
        use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
        let title = format!("Düz {}", PLAIN_WINDOWS.fetch_add(1, Ordering::SeqCst));
        {
            let title = title.clone();
            act(move |mtm| {
                let style = NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable
                    | NSWindowStyleMask::Resizable;
                let rect = NSRect::new(NSPoint::new(300.0, 300.0), NSSize::new(200.0, 120.0));
                // SAFETY: NSWindow's designated initializer on a window just allocated.
                let w = unsafe {
                    NSWindow::initWithContentRect_styleMask_backing_defer(
                        NSWindow::alloc(mtm),
                        rect,
                        style,
                        NSBackingStoreType::Buffered,
                        false,
                    )
                };
                // SAFETY: the app's window list keeps it (each probe's own title finds it), so AppKit mustn't release
                // it as it closes.
                unsafe { w.setReleasedWhenClosed(false) };
                w.setTitle(&NSString::from_str(&title));
                w.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
                w.makeKeyAndOrderFront(None);
                start(&w);
            });
        }
        let can = {
            let title = title.clone();
            within(Duration::from_secs(30), move |mtm| done(&any_window(mtm, &title)))
        };
        if can {
            let (first, second) = (title.clone(), title.clone());
            act(move |mtm| undo(&any_window(mtm, &first)));
            within(Duration::from_secs(30), move |mtm| !done(&any_window(mtm, &second)));
            std::thread::sleep(Duration::from_secs(1)); // (an animation of AppKit's over)
        }
        act(move |mtm| any_window(mtm, &title).close());
        can
    }

    /// What this machine shows of `title`'s window and the app: for a step that didn't happen.
    fn machine(title: &'static str) -> String {
        let dock = Command::new("pgrep").args(["-x", "Dock"]).output().is_ok_and(|o| o.status.success());
        let seen = ax::on_main(move |mtm| {
            let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
            let w = any_window(mtm, title);
            format!(
                "app active {}, {title} visible {}, minimized {}, zoomed {}, on the active space {}, style {:#x}, \
                 key window {:?}",
                app.isActive(),
                w.isVisible(),
                w.isMiniaturized(),
                w.isZoomed(),
                w.isOnActiveSpace(),
                w.styleMask().0,
                app.keyWindow().map(|k| k.title().to_string()),
            )
        });
        format!("{seen}, Dock running {dock}")
    }

    /// A step this machine can't do, logged as skipped with what it showed.
    fn skipped(what: &str, how: &str) {
        eprintln!("states: skipped {what}: {how}");
    }

    /// The verdict of a reader in the app's process, logged for the test ("<what>: passed", or what failed).
    fn report(what: &str, verdict: std::thread::Result<()>) {
        match verdict {
            Ok(()) => eprintln!("{what}: passed"),
            Err(e) => {
                let why =
                    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                eprintln!("{what}: FAILED: {}", why.unwrap_or_default());
            }
        }
    }

    /// What the app's reader logged: it passed.
    fn check_verdict(log: &str, what: &str) {
        assert!(!log.contains(&format!("{what}: FAILED")), "{log}");
        assert!(log.contains(&format!("{what}: passed")), "{what} wasn't read:\n{log}");
    }

    pub fn the_windows_states_both_ways() {
        let dir = dir("states");
        let log = run_app("states", &dir, "");
        println!("{log}");
        check_log(&log, 3);
        check_verdict(&log, "states");
    }

    // ---- Tray icons and notifications ----

    static TRAY_ACTION: AtomicBool = AtomicBool::new(false);
    static MENU_CLICKED: AtomicBool = AtomicBool::new(false);
    static SECOND_ACTION: AtomicBool = AtomicBool::new(false);

    /// Two tray icons: "Kompoz tepsisi" (blue) with a menu (Aç; a separator; Seçenek, checked; Alt: Bir, disabled),
    /// and "İkinci tepsi" (red) without one, which its action takes away; a notification sent through the first as
    /// the app starts.
    #[kompozable]
    pub fn TrayIcons() {
        let second = remember(|| mutable_state_of(true));
        let tray = remember_tray_state();
        {
            let tray = tray.clone();
            remember(move || tray.send_notification(Notification::new("Kompoz", "Merhaba", NotificationType::Info)));
        }
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        Tray(
            icon = Rc::new(ColorPainter(Color::Blue)) as Rc<dyn Painter>,
            state = tray,
            tooltip = Some("Kompoz tepsisi".to_string()),
            on_action = || TRAY_ACTION.store(true, Ordering::SeqCst),
            menu = |menu: &MenuScope| {
                menu.Item(text = "Aç".to_string(), on_click = || MENU_CLICKED.store(true, Ordering::SeqCst));
                menu.Separator();
                menu.CheckboxItem(text = "Seçenek".to_string(), checked = true, on_checked_change = |_| {});
                menu.Menu(
                    text = "Alt".to_string(),
                    content = |sub: &MenuScope| sub.Item(text = "Bir".to_string(), enabled = false, on_click = || {}),
                );
            },
        );
        if second.get() {
            let s = second.clone();
            Tray(
                icon = Rc::new(ColorPainter(Color::Red)) as Rc<dyn Painter>,
                tooltip = Some("İkinci tepsi".to_string()),
                on_action = move || {
                    SECOND_ACTION.store(true, Ordering::SeqCst);
                    s.set(false);
                },
            );
        }
    }

    /// The status bar's buttons, as AppKit has them (their windows among the app's).
    mod status {
        use objc2::MainThreadMarker;
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2_app_kit::{NSApplication, NSImage, NSMenu, NSView};
        use objc2_foundation::NSString;

        /// What the test sees of a status item's button.
        #[derive(Clone, Debug, PartialEq)]
        pub struct Seen {
            pub tooltip: String,
            pub image_height: f64,
            pub reps: usize,
            pub menu: Vec<(String, bool, isize, Vec<(String, bool)>)>,
        }

        fn buttons_in(view: &NSView, out: &mut Vec<Retained<NSView>>) {
            for sub in view.subviews().iter() {
                if sub.class().name().to_str().is_ok_and(|n| n.contains("StatusBarButton")) {
                    out.push(sub.clone());
                }
                buttons_in(&sub, out);
            }
        }

        /// The app's status items' buttons.
        pub fn buttons(mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
            let mut out = Vec::new();
            for w in NSApplication::sharedApplication(mtm).windows().iter() {
                if !w.class().name().to_str().is_ok_and(|n| n.contains("StatusBar")) {
                    continue;
                }
                if let Some(view) = w.contentView() {
                    if view.class().name().to_str().is_ok_and(|n| n.contains("StatusBarButton")) {
                        out.push(view.clone());
                    }
                    buttons_in(&view, &mut out);
                }
            }
            out
        }

        fn menu_items(menu: &NSMenu) -> Vec<(String, bool, isize, Vec<(String, bool)>)> {
            menu.itemArray()
                .iter()
                .map(|i| {
                    let sub = i
                        .submenu()
                        .map(|s| s.itemArray().iter().map(|j| (j.title().to_string(), j.isEnabled())).collect())
                        .unwrap_or_default();
                    // (A separator as "-", enabled or not as AppKit's own says: not the app's.)
                    let separator = i.isSeparatorItem();
                    let title = if separator { "-".to_string() } else { i.title().to_string() };
                    (title, separator || i.isEnabled(), i.state(), sub)
                })
                .collect()
        }

        pub fn seen(button: &NSView) -> Seen {
            let tooltip = button.toolTip().map(|t| t.to_string()).unwrap_or_default();
            // SAFETY: NSButton's image (an NSImage, or none).
            let image: Option<Retained<NSImage>> = unsafe { msg_send![button, image] };
            let menu = button.menu().map(|m| menu_items(&m)).unwrap_or_default();
            Seen {
                tooltip,
                image_height: image.as_ref().map_or(0.0, |i| i.size().height),
                reps: image.map_or(0, |i| i.representations().len()),
                menu,
            }
        }

        /// The button's menu's item `index` chosen (as a click on it).
        pub fn choose(button: &NSView, index: isize) {
            if let Some(menu) = button.menu() {
                menu.performActionForItemAtIndex(index);
            }
        }

        /// The button pressed.
        pub fn press(button: &NSView) {
            let none: Option<&AnyObject> = None;
            // SAFETY: NSControl's performClick: (a sender, or none).
            let _: () = unsafe { msg_send![button, performClick: none] };
        }

        pub fn tooltip_is(button: &NSView, text: &str) -> bool {
            button.toolTip().is_some_and(|t| *t == *NSString::from_str(text))
        }
    }

    /// In the app's process, on a thread of its own: its tray icons read from the status bar (tooltips, pictures,
    /// the menu), the menu's item chosen, the second's button pressed (its action, which takes it away); the verdict
    /// logged ("tray: passed", or what failed), then the app asked to quit.
    pub fn read_the_tray() {
        let verdict = std::panic::catch_unwind(|| {
            let seen = until("both status items", |mtm| {
                let all: Vec<status::Seen> = status::buttons(mtm).iter().map(|b| status::seen(b)).collect();
                (all.len() >= 2).then_some(all)
            });
            eprintln!("tray: the status items: {seen:#?}");
            let first = seen.iter().find(|s| s.tooltip == "Kompoz tepsisi").expect("the first tray icon");
            let second = seen.iter().find(|s| s.tooltip == "İkinci tepsi").expect("the second tray icon");
            assert!((first.image_height - 18.0).abs() < 0.5, "18 points tall: {first:?}");
            assert!(first.reps >= 2, "pictures for 1x and 2x: {first:?}");
            let none = Vec::new();
            assert_eq!(
                first.menu,
                vec![
                    ("Aç".to_string(), true, 0, none.clone()),
                    ("-".to_string(), true, 0, none.clone()),
                    ("Seçenek".to_string(), true, 1, none.clone()),
                    ("Alt".to_string(), true, 0, vec![("Bir".to_string(), false)]),
                ],
                "the first's menu"
            );
            assert!(second.menu.is_empty(), "the second has no menu");
            // The menu's first item chosen: its on_click.
            ax::on_main(|mtm| {
                let b = status::buttons(mtm).into_iter().find(|b| status::tooltip_is(b, "Kompoz tepsisi"));
                status::choose(&b.expect("the first's button"), 0);
            });
            until("the menu item's click", |_| MENU_CLICKED.load(Ordering::SeqCst).then_some(()));
            assert!(!TRAY_ACTION.load(Ordering::SeqCst), "the menu's item isn't the action");
            // The second's button pressed (it has no menu): its action, which takes it out of the status bar.
            ax::on_main(|mtm| {
                let b = status::buttons(mtm).into_iter().find(|b| status::tooltip_is(b, "İkinci tepsi"));
                status::press(&b.expect("the second's button"));
            });
            until("the second's action, and it gone", |mtm| {
                let gone = !status::buttons(mtm).iter().any(|b| status::tooltip_is(b, "İkinci tepsi"));
                (SECOND_ACTION.load(Ordering::SeqCst) && gone).then_some(())
            });
            assert!(
                ax::on_main(|mtm| status::buttons(mtm).iter().any(|b| status::tooltip_is(b, "Kompoz tepsisi"))),
                "the first stays"
            );
        });
        report("tray", verdict);
        ax::on_main(ax::quit);
    }

    pub fn tray_icons_in_the_status_bar() {
        let dir = dir("tray");
        let log = run_app("tray", &dir, "");
        println!("{log}");
        check_log(&log, 1);
        check_verdict(&log, "tray");
        // A bare program (no bundle): its notification by osascript.
        assert!(log.contains("no app bundle: notifications shown by osascript"), "{log}");
        assert!(!log.contains("osascript couldn't run"), "{log}");
    }

    // ---- A tray icon's panel ----

    /// The panel's anchor as the status item gave it, and whether its close request ran.
    static PANEL_AT: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);
    static PANEL_CLOSED: AtomicBool = AtomicBool::new(false);

    /// A tray icon (without a menu: a click is its action) whose click opens a panel at the status item:
    /// `Window(popup = WindowPopup(anchor = at, dismiss_on_focus_loss = false, focus_on_hover =
    /// true))`, 180 by 120 dp, green; its close request takes it out.
    #[kompozable]
    pub fn TrayPanel() {
        let popup = remember(|| mutable_state_of(None::<WindowPopup>));
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        let open = popup.clone();
        Tray(
            icon = Rc::new(ColorPainter(Color::Green)) as Rc<dyn Painter>,
            tooltip = Some("Panel tepsisi".to_string()),
            on_action = move |at: Option<IntOffset>| {
                *PANEL_AT.lock().unwrap() = at.map(|a| (a.x, a.y));
                if at.is_none() {
                    // (what AppKit had where the click came: the status bar's windows, their buttons, the screens)
                    let mtm = objc2::MainThreadMarker::new().expect("on_action on the main thread");
                    for w in objc2_app_kit::NSApplication::sharedApplication(mtm).windows().iter() {
                        let class = w.class().name().to_str().unwrap_or("?").to_string();
                        if class.contains("StatusBar") {
                            let tip = w.contentView().and_then(|v| v.toolTip()).map(|t| t.to_string());
                            eprintln!(
                                "panel: at the click: {class} {:?} visible {} tooltip {tip:?}",
                                w.frame(),
                                w.isVisible()
                            );
                        }
                    }
                    for s in objc2_app_kit::NSScreen::screens(mtm).iter() {
                        eprintln!("panel: at the click: a screen {:?}", s.frame());
                    }
                }
                open.set(Some(WindowPopup { anchor: at, dismiss_on_focus_loss: false, focus_on_hover: true }));
            },
        );
        if let Some(shown) = popup.get() {
            let close = popup.clone();
            Window(
                on_close_request = move || {
                    PANEL_CLOSED.store(true, Ordering::SeqCst);
                    close.set(None);
                },
                title = "Panel".to_string(),
                popup = Some(shown),
                state = remember_window_state(size = DpSize(180.dp(), 120.dp())),
                content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size().background(Color::Green)),
            );
        }
    }

    /// What AppKit has of the status bar now, for the log: the app's status bar windows (class, frame, shown,
    /// number, level, occlusion state, whether the panel's item is in it), the screens (frame, visible part), whether
    /// the menu bar shows, the app's activity and presentation options.
    fn status_bar_now(mtm: objc2::MainThreadMarker) -> String {
        use objc2_app_kit::{NSApplication, NSMenu, NSScreen};
        let app = NSApplication::sharedApplication(mtm);
        let item =
            status::buttons(mtm).into_iter().find(|b| status::tooltip_is(b, "Panel tepsisi")).and_then(|b| b.window());
        let mut out = Vec::new();
        for w in app.windows().iter() {
            let class = w.class().name().to_str().unwrap_or("?").to_string();
            if !class.contains("StatusBar") {
                continue;
            }
            let holds = item.as_ref().is_some_and(|i| std::ptr::eq(&**i, &*w));
            out.push(format!(
                "{class} #{} {:?} shown {} level {} occlusion {:#x} the panel's item's {holds}",
                w.windowNumber(),
                w.frame(),
                w.isVisible(),
                w.level(),
                w.occlusionState().0
            ));
        }
        for s in NSScreen::screens(mtm).iter() {
            out.push(format!("a screen {:?} visible {:?}", s.frame(), s.visibleFrame()));
        }
        out.push(format!(
            "menu bar shown {}, app active {}, presentation options {:#x}",
            NSMenu::menuBarVisible(mtm),
            app.isActive(),
            app.presentationOptions().0
        ));
        out.join("; ")
    }

    /// In the app's process, on a thread of its own: the status item's button pressed opens the panel — a borderless
    /// window at the pop-up menus' level; where the item's window was on a screen at the press, at the top of the
    /// screen's visible part (below the menu bar) along it at the item, else (no anchor) where windows open, the
    /// case logged ("panel: case: …") with where AppKit had the item before, at and after the press —; the pointer coming over it (its view's mouseEntered:) makes it the key window, the
    /// main window key before; the main window made key again after its first moments leaves it (it stays); the
    /// verdict logged ("panel: passed"), then the app asked to quit. (Where the machine can't make the main window
    /// key — CI's virtual Macs' activation —, the hover's step is skipped with the reason logged.)
    pub fn use_the_panel() {
        let verdict = std::panic::catch_unwind(|| {
            use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSScreen};
            use objc2_foundation::NSPoint;
            until("the status item", |mtm| {
                status::buttons(mtm).into_iter().any(|b| status::tooltip_is(&b, "Panel tepsisi")).then_some(())
            });
            // Where the item's window is: AppKit puts it on the menu bar a moment after it is made (below the
            // screens until then), or never where the menu bar has no room for it (CI's virtual Macs, at times).
            let item_frame = |mtm| {
                status::buttons(mtm)
                    .into_iter()
                    .find(|b| status::tooltip_is(b, "Panel tepsisi"))
                    .and_then(|b| b.window())
                    .map(|w| w.frame())
            };
            // (wholly: before AppKit lays the menu bar out, an item's window is at (0, -26), its top 4 points over
            // the first screen — the product's rule, tray.rs's status_item_on)
            let on_a_screen = |mtm, r: objc2_foundation::NSRect| {
                NSScreen::screens(mtm).iter().any(|s| {
                    let f = s.frame();
                    r.origin.x >= f.origin.x - 1.0
                        && r.origin.y >= f.origin.y - 1.0
                        && r.origin.x + r.size.width <= f.origin.x + f.size.width + 1.0
                        && r.origin.y + r.size.height <= f.origin.y + f.size.height + 1.0
                })
            };
            // The item on the menu bar a second in a row before the press, where AppKit gets there within 15 s (it
            // lays the menu bar out again as the app's windows open and the app activates: CI's run 46842037790
            // saw the item's window on the menu bar before the press, at (0, -26) at it, back after the panel);
            // each place it was in logged, with when.
            let started = Instant::now();
            let mut places: Vec<(u128, Option<objc2_foundation::NSRect>)> = Vec::new();
            let mut on_since: Option<Instant> = None;
            let settled = loop {
                let (frame, on) = ax::on_main(|mtm| {
                    let f = item_frame(mtm);
                    (f, f.is_some_and(|r| on_a_screen(mtm, r)))
                });
                if places.last().is_none_or(|(_, last)| *last != frame) {
                    places.push((started.elapsed().as_millis(), frame));
                }
                on_since = if on { on_since.or(Some(Instant::now())) } else { None };
                if on_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) {
                    break true;
                }
                if started.elapsed() >= Duration::from_secs(15) {
                    break false;
                }
                std::thread::sleep(Duration::from_millis(20));
            };
            eprintln!("panel: the status item's window before the press (ms: frame): {places:?}");
            eprintln!("panel: on the menu bar a second in a row before the press: {settled}");
            // Pressed, its window's frame read in the same turn of the main thread just before and just after:
            // AppKit's action (statusItemClicked:, where the product reads it) runs inside performClick:, and
            // nothing else of the main thread's runs between, so the frame the product saw is one of the two (both,
            // unless the press itself moves it).
            let (before, after, before_on, after_on) = ax::on_main(|mtm| {
                eprintln!("panel: before the press: {}", status_bar_now(mtm));
                let b = status::buttons(mtm).into_iter().find(|b| status::tooltip_is(b, "Panel tepsisi"));
                let b = b.expect("the panel's status item");
                let before = b.window().map(|w| w.frame());
                status::press(&b);
                let after = b.window().map(|w| w.frame());
                eprintln!("panel: after the press: {}", status_bar_now(mtm));
                let on = |r: Option<objc2_foundation::NSRect>| r.is_some_and(|r| on_a_screen(mtm, r));
                (before, after, on(before), on(after))
            });
            eprintln!(
                "panel: the item's window at the press: before {before:?} (on a screen {before_on}), after {after:?} \
                 (on a screen {after_on})"
            );
            // (where it goes after: every change for 1.5 s)
            let traced = Instant::now();
            let mut after_press: Vec<(u128, Option<objc2_foundation::NSRect>)> = Vec::new();
            while traced.elapsed() < Duration::from_millis(1500) {
                let frame = ax::on_main(item_frame);
                if after_press.last().is_none_or(|(_, last)| *last != frame) {
                    after_press.push((traced.elapsed().as_millis(), frame));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            eprintln!("panel: the status item's window after the press (ms: frame): {after_press:?}");
            until("the panel", |mtm| win::window(mtm, "Panel").map(|_| ()));
            eprintln!("panel: with the panel open: {}", ax::on_main(status_bar_now));
            let at = *PANEL_AT.lock().unwrap();
            let (level, style, frame, visible, screen_frame, top) = ax::on_main(|mtm| {
                let w = win::window(mtm, "Panel").expect("the panel");
                let screen = w.screen().or_else(|| NSScreen::mainScreen(mtm)).expect("its screen");
                let top = NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height);
                (w.level(), w.styleMask().0, w.frame(), screen.visibleFrame(), screen.frame(), top)
            });
            assert_eq!(level, 101, "at the pop-up menus' level (NSPopUpMenuWindowLevel)");
            assert_eq!(style, 0, "borderless");
            assert!((frame.size.width - 180.0).abs() < 1.0 && (frame.size.height - 120.0).abs() < 1.0, "{frame:?}");
            let panel_top = top - (frame.origin.y + frame.size.height);
            let visible_top = top - (visible.origin.y + visible.size.height);
            // (the anchor of an item's window: its bottom's middle, points down from the first screen's top)
            let anchor_of = |r: objc2_foundation::NSRect| {
                ((r.origin.x + r.size.width / 2.0).round() as i32, (top - r.origin.y).round() as i32)
            };
            let near = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
            match at {
                // The item's window not wholly on a screen at the press (an item the menu bar has no room for, or
                // one AppKit is placing again): no anchor, the documented fallback — the panel where windows open,
                // AppKit's center: across the middle of its screen, in its visible part.
                None => {
                    eprintln!(
                        "panel: case: the fallback (the item's window off the screens at the press: before \
                         {before:?}, after {after:?})"
                    );
                    assert!(
                        !(before_on && after_on),
                        "no anchor from an item whose window was on a screen at the press: before {before:?}, after \
                         {after:?}"
                    );
                    let middle = frame.origin.x + frame.size.width / 2.0;
                    let centered =
                        |f: objc2_foundation::NSRect| (middle - (f.origin.x + f.size.width / 2.0)).abs() <= 1.0;
                    assert!(
                        centered(visible) || centered(screen_frame),
                        "where windows open, across the middle: {frame:?} on {screen_frame:?} (visible {visible:?})"
                    );
                    assert!(
                        frame.origin.y >= visible.origin.y - 1.0 && panel_top >= visible_top - 1.0,
                        "in the screen's visible part: {frame:?} in {visible:?}"
                    );
                }
                // On a screen at the press: the anchor is its bottom's middle, and the panel below the menu bar
                // along it there.
                Some(at) => {
                    eprintln!("panel: case: at the status item (anchor {at:?}, its window before {before:?})");
                    let seen: Vec<(i32, i32)> = [(before, before_on), (after, after_on)]
                        .into_iter()
                        .filter_map(|(r, on)| r.filter(|_| on).map(anchor_of))
                        .collect();
                    assert!(
                        seen.iter().any(|a| near(*a, at)),
                        "the anchor is the bottom's middle of the item's window on a screen at the press: {at:?}, \
                         its window before {before:?} (on a screen {before_on}), after {after:?} (on {after_on})"
                    );
                    // (the anchor first: a panel is placed at the screen's edge nearer it)
                    assert!(
                        (at.1 as f64 - visible_top).abs() <= 30.0,
                        "the item's bottom near the menu bar's: anchor {at:?}, the visible frame {visible:?}, the \
                         first screen {top} high"
                    );
                    assert!((panel_top - visible_top).abs() <= 1.0, "below the menu bar: {frame:?} in {visible:?}");
                    assert!(
                        frame.origin.x <= at.0 as f64 + 1.0 && at.0 as f64 <= frame.origin.x + frame.size.width + 1.0,
                        "along it at the status item ({at:?}): {frame:?}"
                    );
                }
            }
            // The pointer coming over it, the main window key before: the key window.
            act(|mtm| {
                win::activate(mtm);
                if let Some(main) = win::window(mtm, "Panelli") {
                    main.makeKeyAndOrderFront(None);
                }
            });
            if within(Duration::from_secs(10), |mtm| win::key_and_front(mtm).0 == "Panelli") {
                act(|mtm| {
                    let w = win::window(mtm, "Panel").expect("the panel");
                    let entered = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                        NSEventType::MouseMoved,
                        NSPoint::new(20.0, 20.0),
                        NSEventModifierFlags(0),
                        0.0,
                        w.windowNumber(),
                        None,
                        0,
                        0,
                        0.0,
                    )
                    .expect("an event");
                    let view = w.contentView().expect("its view");
                    // SAFETY: the view's NSResponder method, given an event (its tracking area's, as AppKit sends).
                    let _: () = unsafe { objc2::msg_send![&*view, mouseEntered: &*entered] };
                });
                until("the panel key as the pointer came", |mtm| (win::key_and_front(mtm).0 == "Panel").then_some(()));
            } else {
                skipped("the hover's key window", &format!("the main window not made key: {}", machine("Panelli")));
            }
            // Its focus lost after its first moments: it stays (dismiss_on_focus_loss = false).
            std::thread::sleep(Duration::from_millis(400));
            act(|mtm| {
                if let Some(main) = win::window(mtm, "Panelli") {
                    main.makeKeyAndOrderFront(None);
                }
            });
            std::thread::sleep(Duration::from_millis(500));
            assert!(
                ax::on_main(|mtm| win::window(mtm, "Panel").is_some()) && !PANEL_CLOSED.load(Ordering::SeqCst),
                "it stays"
            );
        });
        report("panel", verdict);
        ax::on_main(ax::quit);
    }

    pub fn a_tray_panel_at_its_status_item() {
        let dir = dir("panel");
        let log = run_app("panel", &dir, "");
        println!("{log}");
        check_log(&log, 2);
        check_verdict(&log, "panel");
    }

    /// The test's program copied into an app bundle of its own (`KompozBildirim.app`, bundle identifier
    /// `dev.kompozr.macos-display`), signed ad hoc and made known to Launch Services: what the Notification Center
    /// asks of an app. Its program's path.
    fn bundled(dir: &Path) -> PathBuf {
        let exe = std::env::current_exe().expect("the test's program");
        let name = exe.file_name().expect("its name").to_string_lossy().to_string();
        let app = dir.join("KompozBildirim.app");
        let programs = app.join("Contents").join("MacOS");
        std::fs::create_dir_all(&programs).expect("the bundle's directories");
        let program = programs.join(&name);
        std::fs::copy(&exe, &program).expect("the program in the bundle");
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\"><dict>\n\
             <key>CFBundleIdentifier</key><string>dev.kompozr.macos-display</string>\n\
             <key>CFBundleExecutable</key><string>{name}</string>\n\
             <key>CFBundleName</key><string>KompozBildirim</string>\n\
             <key>CFBundlePackageType</key><string>APPL</string>\n\
             <key>CFBundleVersion</key><string>1</string>\n\
             <key>CFBundleShortVersionString</key><string>1.0</string>\n\
             <key>NSPrincipalClass</key><string>NSApplication</string>\n\
             </dict></plist>\n"
        );
        std::fs::write(app.join("Contents").join("Info.plist"), plist).expect("its Info.plist");
        let signed = Command::new("codesign").args(["--force", "--sign", "-"]).arg(&app).status();
        println!("codesign: {signed:?}");
        let lsregister = concat!(
            "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/",
            "Support/lsregister"
        );
        let registered = Command::new(lsregister).arg("-f").arg(&app).status();
        println!("lsregister: {registered:?}");
        program
    }

    pub fn notifications_from_a_bundle() {
        let dir = dir("bundled");
        let program = bundled(&dir);
        // (Time for the permission's answer: on CI's runner there is no one to give it, so it may not come.)
        let log = run_program(&program, "bundled", &dir, "wait 20;sleep 5000;wait 2;quit");
        println!("{log}");
        check_log(&log, 1);
        assert!(log.contains("notifications through the Notification Center (dev.kompozr.macos-display)"), "{log}");
        assert!(!log.contains("shown by osascript"), "{log}");
        let answer =
            log.lines().find(|l| l.contains("notifications allowed") || l.contains("notifications not allowed"));
        println!("the permission's answer: {}", answer.unwrap_or("none within 5 s"));
    }
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    use kompoz_graphics::UnitExt;
    use kompoz_platform::App;
    if let Some(which) = std::env::var_os(on_macos::CHILD) {
        let app = App::new("Pencereler").size(360.dp(), 480.dp());
        return match which.to_str() {
            Some("counter") => App::new("Sayaç").size(360.dp(), 480.dp()).run(on_macos::Counter),
            Some("windows") => app.run(on_macos::TwoWindows),
            Some("accessibility") => {
                // (Its reader on a thread of its own, the app on the main thread: AppKit's.)
                std::thread::spawn(on_macos::read_the_accessibility);
                App::new("Erişilebilirlik").size(360.dp(), 480.dp()).run(on_macos::Accessible)
            }
            Some("states") => {
                std::thread::spawn(on_macos::follow_the_states);
                App::new("Durumlar").size(360.dp(), 480.dp()).run(on_macos::States)
            }
            Some("tray") => {
                std::thread::spawn(on_macos::read_the_tray);
                App::new("Tepsi").size(360.dp(), 480.dp()).run(on_macos::TrayIcons)
            }
            Some("panel") => {
                std::thread::spawn(on_macos::use_the_panel);
                App::new("Panelli").size(300.dp(), 200.dp()).run(on_macos::TrayPanel)
            }
            Some("bundled") => App::new("KompozBildirim").size(360.dp(), 480.dp()).run(on_macos::TrayIcons),
            Some("backdrop") => app.run(on_macos::Backdrop),
            Some("context-menu") => app.run(on_macos::ContextMenus),
            Some("titled-backdrop") => {
                std::thread::spawn(on_macos::read_the_titled_glass);
                app.run(on_macos::TitledBackdrop)
            }
            Some("shaped") => {
                std::thread::spawn(on_macos::read_the_shapes);
                app.run(on_macos::Shaped)
            }
            _ => app.run(on_macos::Extras),
        };
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return std::process::ExitCode::SUCCESS;
    }
    let tests: [(&str, fn()); 12] = [
        ("the_counter_in_a_window", on_macos::the_counter_in_a_window),
        ("several_windows", on_macos::several_windows),
        (
            "a_transparent_window_with_an_icon_and_a_menu_bar",
            on_macos::a_transparent_window_with_an_icon_and_a_menu_bar,
        ),
        ("the_accessibility_from_inside", on_macos::the_accessibility_from_inside),
        ("the_windows_states_both_ways", on_macos::the_windows_states_both_ways),
        ("tray_icons_in_the_status_bar", on_macos::tray_icons_in_the_status_bar),
        ("a_tray_panel_at_its_status_item", on_macos::a_tray_panel_at_its_status_item),
        ("notifications_from_a_bundle", on_macos::notifications_from_a_bundle),
        ("a_transparent_window_s_backdrop", on_macos::a_transparent_window_s_backdrop),
        ("a_titled_window_s_backdrop", on_macos::a_titled_window_s_backdrop),
        ("undecorated_windows_with_rounded_corners", on_macos::undecorated_windows_with_rounded_corners),
        ("the_platforms_context_menu", on_macos::the_platforms_context_menu),
    ];
    let outcome = kompoz_test_runner::Runner::new().run(&tests);
    if outcome.passed() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("skipped: the macOS platform's display tests run on macOS");
}
