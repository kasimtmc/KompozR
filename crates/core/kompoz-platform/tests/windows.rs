//! The app's windows on the headless platform, with a GPU device each (lavapipe in CI): a `Window` opens on a
//! window of its own as it is composed and closes as it leaves, its content drawn with the caller's locals; scripts
//! reach it by its title ("@Title: command"); the user closing it is its `on_close_request` (the main window's ends
//! the app); its state is followed both ways (size, minimized, placement, position, to the front); hidden, its
//! composition and state stay; `application { }` ends with `exit_application` or with its last window — (stage 20)
//! once its effects' coroutines are done too: a desktop portal's backend opening and closing windows at run time,
//! running on with none open —; an app of
//! windows' script quits after its windows ran what it handed them; (stage 20) a transparent window's backdrop given to
//! the platform, what its content reads of it following the platform (stage 20 WP4c: the tray icon's tests are
//! kompoz-tray's). One device-holding test after another
//! on this thread; without a device they are skipped, unless `KOMPOZ_GPU_REQUIRED=1`.

#![allow(non_snake_case, non_upper_case_globals)]

use kompoz_coroutines::{LaunchedEffect, delay_ms};
use kompoz_foundation::gestures::PressGestureScope;
use kompoz_foundation::prelude::*;
use kompoz_gpu::device::{self, NATIVE_BACKEND, Surface};
use kompoz_graphics::*;
use kompoz_platform::headless::{HeadlessPlatform, HeadlessShared, headless_windows, run_windows};
use kompoz_platform::{AppConfig, AppContent, Event, GpuPriority, MouseButton};
use kompoz_runtime::*;
use kompoz_ui::input::{Key, KeyModifiers, PointerInputScope};
use kompoz_ui::window::*;
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

fn config() -> AppConfig {
    AppConfig {
        title: "KompozR windows test".into(),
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

/// A directory of the test's own.
fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kompoz-windows-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A PNG's size and pixels.
fn picture(path: &Path) -> ImageBitmap {
    let bytes = std::fs::read(path).unwrap_or_else(|_| panic!("{} was written", path.display()));
    decode_image(&bytes, ImageRequestSize::default()).expect("a PNG")
}

/// The pixel at `x`, `y` of a picture, RGBA.
fn pixel(image: &ImageBitmap, x: i32, y: i32) -> [u8; 4] {
    let p = image.pixels();
    let i = (y * image.width() + x) as usize * 4;
    [p[i], p[i + 1], p[i + 2], p[i + 3]]
}

/// Runs `content` (the main window's, or the app's composition's) on the headless platform with `script` until it
/// quits; what its windows shared, kept.
fn run(content: AppContent, script: &str, options: &[(&str, &str)]) -> Rc<HeadlessShared> {
    let mut platform = HeadlessPlatform::new();
    platform.set_option("KOMPOZ_SCRIPT", script);
    for (name, value) in options {
        platform.set_option(name, value);
    }
    let shared = platform.shared();
    let queue = platform.queue();
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start(), "the app starts");
    run_windows(&mut windows, &queue);
    shared
}

/// What a test saw, as the frames went.
type Seen = Rc<RefCell<Vec<String>>>;

static LocalTint: KompozitionLocal<Color> = KompozitionLocal::new_static(|| Color::Black);

#[kompozable]
fn Second(tint: Color) {
    Box(modifier = Modifier.fill_max_size().background(tint));
}

/// The main window: white, a click anywhere showing or hiding the window "Second" (its state the test's), the
/// locals it is composed under the test's blue tint.
#[kompozable]
fn TwoWindows(shown: MutableState<bool>, state: WindowState, closed: Rc<Cell<u32>>) {
    let toggle = shown.clone();
    Box(modifier =
        Modifier.fill_max_size().background(Color::White).clickable(on_click = move || toggle.set(!toggle.get())));
    if shown.get() {
        KompozitionLocalProvider(&[LocalTint.provides(Color::Blue)], move || {
            let (closed, shown) = (closed.clone(), shown.clone());
            Window(
                on_close_request = move || {
                    closed.set(closed.get() + 1);
                    shown.set(false);
                },
                state = state.clone(),
                title = "Second".to_string(),
                content = |_: &FrameWindowScope| Second(LocalTint.current()),
            );
        });
    }
}

#[kompozable]
fn SecureWindows(secret: MutableState<bool>) {
    Box(
        modifier = Modifier.fill_max_size().background(Color::White),
        content = || {
            if secret.get() {
                Box(modifier = Modifier.size(1.dp()).secure_window());
            }
        },
    );
    Window(
        on_close_request = || {},
        title = "Second".to_string(),
        content = |_: &FrameWindowScope| Second(Color::Blue),
    );
}

/// A secure window's platform is told before the frame that shows what it keeps, and the window it opened with it;
/// as the content leaves, only once the last frames that showed it are gone, woken for without anything else to do.
fn a_secure_window_and_those_it_opened() {
    let secret = mutable_state_of(false);
    let s = secret.clone();
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || SecureWindows(s.clone()))));
    let platform = HeadlessPlatform::new();
    let shared = platform.shared();
    shared.hold_clock();
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start(), "the app starts");
    let mut step = |by: u64| {
        shared.advance_clock(std::time::Duration::from_millis(by));
        let mut wakes = false;
        for _ in 0..3 {
            wakes = windows.app_mut().frame(None).wake_at.is_some();
            windows.sync();
            for core in windows.window_cores_mut() {
                core.frame(None);
            }
            windows.sync();
        }
        (shared.windows().values().map(|w| w.secure).collect::<Vec<_>>(), wakes)
    };
    assert_eq!(step(16).0, [false, false]);
    secret.set(true);
    assert_eq!(step(16).0, [true, true]);
    secret.set(false);
    assert_eq!(step(16), (vec![true, true], true));
    step(300); // (the opener's, then its window's own)
    assert_eq!(step(300).0, [false, false]);
    windows.quit();
}

fn two_windows(shown: MutableState<bool>, state: WindowState, closed: Rc<Cell<u32>>) -> AppContent {
    AppContent::Window(Rc::new(kompozable_lambda!(move || TwoWindows(shown.clone(), state.clone(), closed.clone()))))
}

/// A click opens the window of its own, its content drawn there (with the caller's tint) at its state's size; a
/// script's "@Second:" commands reach it; the user closing it (its `window close`) is its `on_close_request`, which
/// takes it out of the composition: it closes.
fn a_window_opens_draws_with_the_callers_locals_and_closes() {
    let dir = temp_dir("open");
    let (second, main, after) = (dir.join("second.png"), dir.join("main.png"), dir.join("after.png"));
    let shown = mutable_state_of(false);
    let state = WindowState::new(
        WindowPlacement::Floating,
        false,
        WindowPosition::PlatformDefault,
        DpSize(Dp(120.0), Dp(80.0)),
    );
    let closed = Rc::new(Cell::new(0));
    let script = format!(
        "wait 3; click 150 100; wait 5; @Second: shot {}; wait 3; shot {}; @Second: window close; wait 5; shot {}; quit",
        second.display(),
        main.display(),
        after.display()
    );
    let shared = run(two_windows(shown.clone(), state.clone(), closed.clone()), &script, &[]);
    let s = picture(&second);
    assert_eq!((s.width(), s.height()), (120, 80), "the window is its state's size");
    assert_eq!(pixel(&s, 60, 40), [0, 0, 255, 255], "drawn with the caller's tint");
    let m = picture(&main);
    assert_eq!((m.width(), m.height()), (300, 200));
    assert_eq!(pixel(&m, 10, 10), [255, 255, 255, 255], "the main window's own");
    assert_eq!(closed.get(), 1, "the user closing it is its on_close_request");
    assert!(!shown.peek(), "which took it out of the composition");
    assert!(shared.window_titled("Second").is_none(), "and it closed");
    assert!(after.exists(), "the main window goes on");
}

/// The main window's close ends the app: the script's quit never comes.
fn closing_the_main_window_ends_the_app() {
    let dir = temp_dir("main-close");
    let never = dir.join("never.png");
    let script = format!("wait 3; window close; wait 3; shot {}; quit", never.display());
    let shown = mutable_state_of(false);
    run(two_windows(shown, WindowState::default(), Rc::default()), &script, &[]);
    assert!(!never.exists(), "the app ended at the main window's close");
}

/// The window's state is followed both ways: minimized from code, the platform's window minimized; restored by
/// the user (`window restored`), the state told; resized by the user, its size read back (dp); its size set from
/// code, the window resized; to the front; an aligned position worked out in the screen; (stage 20) maximized, it
/// fills the screen (its size read back), floating again it has its own back.
fn the_windows_state_is_followed_both_ways() {
    let shown = mutable_state_of(true);
    let state = WindowState::new(
        WindowPlacement::Floating,
        false,
        WindowPosition::Aligned(Alignment::Center),
        DpSize(Dp(400.0), Dp(300.0)),
    );
    let seen: Seen = Rc::default();
    let (st, sn) = (state.clone(), seen.clone());
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        let (st, sn) = (st.clone(), sn.clone());
        TwoWindows(shown.clone(), st.clone(), Rc::default());
        // (What the state says each frame, as the app would read it.)
        let (placement, minimized, position, size) = (st.placement(), st.is_minimized(), st.position(), st.size());
        sn.borrow_mut().push(format!("{placement:?} {minimized} {position:?} {}x{}", size.width.0, size.height.0));
    })));
    let platform = HeadlessPlatform::new();
    let shared = platform.shared();
    let (st, sh) = (state.clone(), shared.clone());
    let checks = Rc::new(RefCell::new(Vec::<String>::new()));
    let script = "@Second: resize 250 150; wait 30; quit";
    {
        let mut platform = platform;
        platform.set_option("KOMPOZ_SCRIPT", script);
        let queue = platform.queue();
        let mut windows = headless_windows(platform, &config(), &content);
        assert!(windows.start());
        // Frames by hand: the state set from code between them, as an app's callbacks would.
        let mut step = 0;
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
            step += 1;
            let w = sh.window_titled("Second");
            match step {
                2 => {
                    let w = w.expect("open");
                    checks.borrow_mut().push(format!("aligned {:?}", w.position));
                    st.set_is_minimized(true);
                }
                4 => {
                    checks.borrow_mut().push(format!("minimized {}", w.expect("open").minimized));
                    st.to_front();
                }
                6 => {
                    let w = w.expect("open");
                    checks.borrow_mut().push(format!("fronted {} {}", w.fronted, w.minimized));
                    st.set_size(DpSize(Dp(320.0), Dp(240.0)));
                }
                8 => {
                    let w = w.expect("open");
                    checks.borrow_mut().push(format!("sized {:?}", w.size));
                    st.set_placement(WindowPlacement::Maximized);
                }
                10 => {
                    let w = w.expect("open");
                    checks.borrow_mut().push(format!("placed {:?} {:?}", w.placement, w.size));
                    checks.borrow_mut().push(format!("state {:?}", st.size()));
                    st.set_placement(WindowPlacement::Floating);
                }
                12 => {
                    let w = w.expect("open");
                    checks.borrow_mut().push(format!("floating {:?} {:?}", w.placement, w.size));
                }
                _ => {}
            }
            if windows.quitting() || step > 40 {
                break;
            }
        }
        windows.quit();
    }
    assert_eq!(
        *checks.borrow(),
        [
            "aligned Some((760, 390))",
            "minimized true",
            "fronted 1 false",
            "sized (320, 240)",
            "placed Maximized (1920, 1080)",
            "state DpSize { width: 1920.dp, height: 1080.dp }",
            "floating Floating (320, 240)"
        ],
        "the window followed its state (maximized: the screen's size, read back; floating again: its own)"
    );
    let seen = seen.borrow();
    assert!(seen.iter().any(|s| s.contains("250x150")), "the user's resize read back into the state: {seen:?}");
    assert!(seen.iter().any(|s| s.starts_with("Floating true")), "minimized: {seen:?}");
    assert_eq!(state.size(), DpSize(Dp(320.0), Dp(240.0)), "the app's last");
    assert_eq!(state.placement(), WindowPlacement::Floating);
}

/// Hidden (`visible = false`), the window goes but its composition and state stay: shown again, its counter is
/// where it was.
fn a_hidden_window_keeps_its_composition() {
    let dir = temp_dir("hidden");
    let shot = dir.join("again.png");
    let visible = mutable_state_of(true);
    let count = mutable_state_of(0);
    let made = Rc::new(Cell::new(0));
    let (m, c) = (made.clone(), count.clone());
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        let (m, c, toggle) = (m.clone(), c.clone(), visible.clone());
        Box(modifier =
            Modifier.fill_max_size().background(Color::White).clickable(on_click = move || toggle.set(!toggle.get())));
        Window(
            on_close_request = || {},
            visible = visible.get(),
            title = "Kept".to_string(),
            state = remember_window_state(size = DpSize(Dp(100.0), Dp(100.0))),
            content = move |_: &FrameWindowScope| {
                let kept = remember(|| {
                    m.set(m.get() + 1);
                    mutable_state_of(0)
                });
                c.set(kept.get());
                let k = kept.clone();
                Box(modifier = Modifier
                    .fill_max_size()
                    .background(if kept.get() > 0 { Color::Green } else { Color::Red })
                    .clickable(on_click = move || k.set(k.get() + 1)));
            },
        );
    })));
    let script = format!(
        "wait 3; @Kept: click 50 50; wait 3; click 10 10; wait 3; click 10 10; wait 5; @Kept: shot {}; wait 3; quit",
        shot.display()
    );
    let shared = run(content, &script, &[]);
    assert_eq!(made.get(), 1, "its composition stayed while it was hidden");
    assert_eq!(count.peek(), 1);
    assert_eq!(pixel(&picture(&shot), 50, 50), [0, 255, 0, 255], "shown again as it was");
    let _ = shared;
}

/// A window while `open` says, its close request taking it out.
#[kompozable]
fn LastWindow(open: MutableState<bool>) {
    if open.get() {
        Window(
            on_close_request = move || open.set(false),
            title = "Last".to_string(),
            content = |_: &FrameWindowScope| {},
        );
    }
}

/// `application { }`: windows of its own, no window of the app's; `exit_application` ends it. Another: its last
/// window closed, it ends.
fn an_application_ends_with_exit_or_its_last_window() {
    let dir = temp_dir("application");
    let (first, never) = (dir.join("first.png"), dir.join("never.png"));
    let exited = Rc::new(Cell::new(false));
    let e = exited.clone();
    let content = AppContent::Application(Rc::new(move |app: &ApplicationScope| {
        let (app, e) = (app.clone(), e.clone());
        kompozable_block!({
            Window(
                on_close_request = move || {
                    e.set(true);
                    app.exit_application();
                },
                title = "Only".to_string(),
                state = remember_window_state(size = DpSize(Dp(90.0), Dp(60.0))),
                content = |_: &FrameWindowScope| Second(Color::Green),
            );
        });
    }));
    let script = format!(
        "wait 3; @Only: shot {}; wait 2; @Only: window close; wait 5; @Only: shot {}; quit",
        first.display(),
        never.display()
    );
    run(content, &script, &[]);
    assert!(exited.get(), "its close request ran");
    assert_eq!(pixel(&picture(&first), 45, 30), [0, 255, 0, 255]);
    assert!(!never.exists(), "exit_application ended it");

    // Its last window gone (its own close request takes it out): it ends with nothing left in it.
    let open = mutable_state_of(true);
    let o = open.clone();
    let last = kompozable_lambda!(move || LastWindow(o.clone()));
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| last()));
    let after = dir.join("after.png");
    run(content, &format!("wait 3; @Last: window close; wait 10; shot {}; quit", after.display()), &[]);
    assert!(!open.peek());
}

/// (stage 20) A desktop portal's backend's windows: one per request open (`requests`' numbers), a dialog's (Close
/// alone, the calling app's X11 window its parent), each taken out by its close request.
#[kompozable]
fn PortalRequests(requests: MutableState<Vec<u32>>) {
    for n in requests.get() {
        let r = requests.clone();
        key(&n, move || {
            let r = r.clone();
            Window(
                on_close_request = move || r.update(|v| v.retain(|&m| m != n)),
                title = format!("Request {n}"),
                state = remember_window_state(size = DpSize(Dp(40.0), Dp(30.0))),
                minimizable = false,
                maximizable = false,
                foreign_parent = ForeignParent::parse(&format!("x11:{:x}", 0x400000 + n)),
                content = |_: &FrameWindowScope| Second(Color::Green),
            );
        });
    }
}

/// (stage 20) `application { }` as a desktop portal's backend: no window as it starts, its `LaunchedEffect` (serving
/// the portal) keeping it running (Compose Desktop's active composition); windows opened and closed at run time, two
/// at once, one closed by the user (its close request), one by the app, none open for a while (the app going on), one
/// opened after all had closed; the effect done, the app ends by itself. The windows opened as their `Window` says:
/// Close alone, their foreign parent.
fn a_portal_backend_opens_and_closes_windows_and_lives_on_with_none() {
    let platform = HeadlessPlatform::new();
    let (shared, queue) = (platform.shared(), platform.queue());
    let seen: Seen = Rc::default();
    let (s, sh, q) = (seen.clone(), shared.clone(), queue.clone());
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let (s, sh, q) = (s.clone(), sh.clone(), q.clone());
        kompozable_block!({
            let requests = remember(|| mutable_state_of(Vec::<u32>::new()));
            PortalRequests(requests.clone());
            let (s, sh, q, r) = (s.clone(), sh.clone(), q.clone(), requests.clone());
            LaunchedEffect((), async move {
                let open = |sh: &HeadlessShared| -> Vec<String> {
                    sh.windows().values().map(|w| w.title.clone()).collect::<Vec<_>>()
                };
                // (what the platform shows, waited for: up to 20 s, lavapipe's devices made one by one)
                let until = |want: Vec<&'static str>| {
                    let sh = sh.clone();
                    async move {
                        for _ in 0..1000 {
                            if open(&sh) == want {
                                return true;
                            }
                            delay_ms(20).await;
                        }
                        false
                    }
                };
                let note = |s: &Seen, what: String| s.borrow_mut().push(what);
                delay_ms(200).await;
                note(&s, format!("none: {:?}", open(&sh)));
                r.update(|v| v.extend([1, 2]));
                note(&s, format!("two: {}", until(vec!["Request 1", "Request 2"]).await));
                if let Some(w) = sh.window_titled("Request 2") {
                    note(&s, format!("{} {} {:?}", w.minimizable, w.maximizable, w.foreign_parent));
                }
                // (the user closes the first: its close request)
                let first = sh.windows().iter().find(|(_, w)| w.title == "Request 1").map(|(id, _)| *id);
                if let Some(id) = first {
                    q.post_to(id, Event::CloseRequest);
                }
                note(&s, format!("closed by the user: {}", until(vec!["Request 2"]).await));
                r.update(|v| v.clear());
                note(&s, format!("closed by the app: {}", until(vec![]).await));
                delay_ms(300).await;
                note(&s, format!("still going: {:?}", open(&sh)));
                r.update(|v| v.push(3));
                note(&s, format!("another: {}", until(vec!["Request 3"]).await));
                r.update(|v| v.clear());
                note(&s, format!("none again: {}", until(vec![]).await));
            });
        });
    }));
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start(), "the app starts");
    run_windows(&mut windows, &queue);
    drop(windows);
    assert_eq!(
        *seen.borrow(),
        [
            "none: []",
            "two: true",
            "false false Some(X11(4194306))",
            "closed by the user: true",
            "closed by the app: true",
            "still going: []",
            "another: true",
            "none again: true",
        ],
        "the app ran through its effect, then ended by itself"
    );
}

/// (stage 20) `application { }` with no window open (kept running as a tray icon keeps it): its `LocalClipboard` is
/// the platform's, not a stand-in's — what it copies is on the clipboard (read back through it), files and all.
fn an_application_copies_with_no_window_open() {
    let read: Rc<RefCell<Option<kompoz_ui::clipboard::ClipEntry>>> = Rc::default();
    let r = read.clone();
    // (an absolute path on any system: the temporary directory's)
    let file = std::env::temp_dir().join("kompoz pano").join("a.txt").to_string_lossy().into_owned();
    let f = file.clone();
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let (r, f) = (r.clone(), f.clone());
        kompozable_block!({
            let registry = LocalWindowRegistry.current().expect("the app's registry");
            let clipboard = kompoz_ui::platform::LocalClipboard.current();
            let (r, f) = (r.clone(), f.clone());
            DisposableEffect((), move || {
                registry.hold_keep_alive(7);
                clipboard.set_clip_entry_now(Some(kompoz_ui::clipboard::ClipEntry::with_files(vec![f])));
                *r.borrow_mut() = clipboard.get_clip_entry_now();
                on_dispose(move || registry.release_keep_alive(7))
            });
        });
    }));
    let shared = run(content, "wait 3; quit", &[]);
    assert!(shared.windows().is_empty(), "no window opened");
    let entry = read.borrow().clone().expect("the platform's clipboard holds it");
    assert_eq!(entry.files(), std::slice::from_ref(&file));
    assert_eq!(entry.uris(), [kompoz_ui::clipboard::file_uri(&file)]);
    assert!(entry.uris()[0].contains("kompoz%20pano"));
}

/// A `Window` composed in a window opens too; the window's own locals are its own (its registry), the caller's
/// theme carried.
fn a_window_in_a_window_opens_too() {
    let dir = temp_dir("nested");
    let shot = dir.join("inner.png");
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        KompozitionLocalProvider(&[LocalTint.provides(Color::Green)], || {
            Window(
                on_close_request = || {},
                title = "Outer".to_string(),
                state = remember_window_state(size = DpSize(Dp(80.0), Dp(80.0))),
                content = |_: &FrameWindowScope| {
                    Window(
                        on_close_request = || {},
                        title = "Inner".to_string(),
                        state = remember_window_state(size = DpSize(Dp(40.0), Dp(40.0))),
                        content = |_: &FrameWindowScope| Second(LocalTint.current()),
                    );
                },
            );
        });
    })));
    let shared = run(content, &format!("wait 5; @Inner: shot {}; wait 3; quit", shot.display()), &[]);
    assert_eq!(pixel(&picture(&shot), 20, 20), [0, 255, 0, 255], "the theme carried through both");
    let _ = shared;
}

/// A `Window` disabled while its mouse is pressed (as a modal dialog over it does): the release it no longer takes
/// still ends the press, called off — its tap detector's press not released, nothing tapped — rather than left
/// held; enabled again, a whole click taps once. The platform's events posted to the window, as its platform's
/// would come.
fn a_disabled_windows_press_is_called_off() {
    let seen: Seen = Rc::new(RefCell::new(Vec::new()));
    let mut platform = HeadlessPlatform::new();
    platform.set_option("KOMPOZ_SCRIPT", "wait 200; quit");
    let (shared, queue) = (platform.shared(), platform.queue());
    // (The platform's clock a minute ahead of the script's virtual one, as a process's after earlier tests and a
    // slow device's start: the window's input is on its frames' clock all the same.)
    shared.advance_clock(std::time::Duration::from_secs(60));
    let (s, sh, q) = (seen.clone(), shared.clone(), queue.clone());
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        let (s, sh, queue) = (s.clone(), sh.clone(), q.clone());
        let enabled = remember(|| mutable_state_of(true));
        let e = enabled.clone();
        Window(
            on_close_request = || {},
            title = "Kapalı".to_string(),
            enabled = enabled.get(),
            state = remember_window_state(size = DpSize(Dp(120.0), Dp(80.0))),
            content = move |_: &FrameWindowScope| {
                let (s, t, done) = (s.clone(), s.clone(), s.clone());
                Box(modifier = Modifier.fill_max_size().pointer_input(0, move |scope: PointerInputScope| {
                    let (s, t) = (s.clone(), t.clone());
                    async move {
                        scope
                            .detect_tap_gestures()
                            .on_press(move |press: PressGestureScope, _: Offset| {
                                let s = s.clone();
                                async move {
                                    s.borrow_mut().push("press".into());
                                    let released = press.try_await_release().await;
                                    s.borrow_mut().push(format!("released {released}"));
                                }
                            })
                            .on_tap(move |_| t.borrow_mut().push("tap".into()))
                            .await
                    }
                }));
                let (sh, queue, e) = (sh.clone(), queue.clone(), e.clone());
                LaunchedEffect((), async move {
                    delay_ms(100).await;
                    let Some(id) = sh.windows().into_iter().find(|(_, w)| w.title == "Kapalı").map(|(id, _)| id)
                    else {
                        return;
                    };
                    let (modifiers, button) = (KeyModifiers::None, MouseButton::Left);
                    let (x, y, time) = (20.0, 20.0, -1);
                    queue.post_to(id, Event::MouseDown { x, y, button, modifiers, time });
                    delay_ms(100).await;
                    e.set(false);
                    delay_ms(100).await;
                    queue.post_to(id, Event::MouseUp { x, y, button, modifiers, time });
                    delay_ms(100).await;
                    e.set(true);
                    delay_ms(100).await;
                    queue.post_to(id, Event::MouseDown { x, y, button, modifiers, time });
                    queue.post_to(id, Event::MouseUp { x, y, button, modifiers, time });
                    delay_ms(300).await;
                    done.borrow_mut().push("done".into());
                });
            },
        );
    })));
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start(), "the app starts");
    run_windows(&mut windows, &queue);
    assert_eq!(*seen.borrow(), ["press", "released false", "press", "tap", "released true", "done"]);
}

/// A window with a menu bar (Compose Desktop's `MenuBar`): File (Count, Ctrl+K; Shown, a checkbox; More, a submenu
/// with Deep) and a disabled Help; green below the bar; what ran told in `ran`.
fn menu_window(ran: Seen, shown: MutableState<bool>) -> AppContent {
    AppContent::Window(Rc::new(kompozable_lambda!(move || {
        let (ran, shown) = (ran.clone(), shown.clone());
        Window(
            on_close_request = || {},
            title = "Menus".to_string(),
            state = remember_window_state(size = DpSize(Dp(300.0), Dp(200.0))),
            content = move |scope: &FrameWindowScope| {
                let (ran, shown) = (ran.clone(), shown.clone());
                scope.MenuBar(move |bar: &MenuBarScope| {
                    let (ran, shown) = (ran.clone(), shown.clone());
                    bar.Menu(
                        text = "File".to_string(),
                        mnemonic = Some('F'),
                        content = move |m: &MenuScope| {
                            let (count, deep, toggle) = (ran.clone(), ran.clone(), shown.clone());
                            m.Item(
                                text = "Count".to_string(),
                                mnemonic = Some('C'),
                                shortcut = Some(KeyShortcut(Key::K, ctrl = true)),
                                on_click = move || count.borrow_mut().push("count".into()),
                            );
                            m.CheckboxItem(
                                text = "Shown".to_string(),
                                checked = shown.get(),
                                on_checked_change = move |on: bool| toggle.set(on),
                            );
                            m.Separator();
                            m.Menu(
                                text = "More".to_string(),
                                content = move |sub: &MenuScope| {
                                    let deep = deep.clone();
                                    sub.Item(
                                        text = "Deep".to_string(),
                                        on_click = move || deep.borrow_mut().push("deep".into()),
                                    );
                                },
                            );
                        },
                    );
                    bar.Menu(text = "Help".to_string(), enabled = false, content = |_: &MenuScope| {});
                });
                Box(modifier = Modifier.fill_max_size().background(Color::Green));
            },
        );
    })))
}

/// The menu bar KompozR draws (Linux's, as Compose Desktop's Swing JMenuBar): across the window's top, the content
/// below it; its item's shortcut runs it; Alt and the menu's mnemonic opens the menu (its first item highlighted),
/// Enter runs it; Down, Enter toggles the checkbox; into the submenu with Right; the pointer opens the menu and runs
/// an item; a press below closes it; the platform told the menus.
fn a_windows_menu_bar_is_drawn_and_driven() {
    let dir = temp_dir("menu-bar");
    let (closed, open) = (dir.join("closed.png"), dir.join("open.png"));
    let ran: Seen = Rc::default();
    let shown = mutable_state_of(false);
    let script = format!(
        "wait 3; @Menus: shot {closed}; @Menus: key ctrl+k; wait 2; @Menus: key alt+f; wait 3; @Menus: shot {open}; \
         @Menus: key enter; wait 2; @Menus: key alt+f; wait 2; @Menus: key down; @Menus: key enter; wait 2; \
         @Menus: key alt+f; wait 2; @Menus: key up; @Menus: key right; wait 2; @Menus: key enter; wait 2; \
         @Menus: click 20 14; wait 3; @Menus: click 60 46; wait 3; @Menus: click 20 14; wait 3; @Menus: click 150 150; \
         wait 3; @Menus: key enter; wait 2; quit",
        closed = closed.display(),
        open = open.display()
    );
    let shared = run(menu_window(ran.clone(), shown.clone()), &script, &[]);
    let c = picture(&closed);
    let bar = pixel(&c, 150, 10);
    assert_eq!(bar, [0xF2, 0xF2, 0xF2, 255], "the bar across the top");
    assert_eq!(pixel(&c, 150, 100), [0, 255, 0, 255], "the content below it");
    assert_eq!(pixel(&c, 150, 30), [0, 255, 0, 255], "right below it (28 dp)");
    let o = picture(&open);
    assert_eq!(pixel(&o, 250, 100), [0, 255, 0, 255], "beside the menu, the content");
    assert_ne!(pixel(&o, 60, 60), [0, 255, 0, 255], "the menu below File");
    assert_eq!(
        *ran.borrow(),
        ["count", "count", "deep", "count"],
        "Ctrl+K, Alt+F Enter, the submenu by keys, the pointer's click; the press below closed the menu (Enter then \
         did nothing)"
    );
    assert!(shown.peek(), "Alt+F, Down, Enter toggled the checkbox");
    let _ = shared;
}

/// A menu bar the platform shows (`KOMPOZ_HEADLESS_MENU_BAR`): not drawn (the content from the window's top); its
/// clicks come back as `Event::MenuBarItem`; exported (a global menu), its shortcuts are still KompozR's; native
/// (the platform's own menu), the platform's.
fn a_menu_bar_the_platform_shows() {
    for (how, shortcut_runs) in [("exported", true), ("native", false)] {
        let dir = temp_dir(&format!("menu-bar-{how}"));
        let shot = dir.join("shot.png");
        let ran: Seen = Rc::default();
        let shown = mutable_state_of(false);
        let mut platform = HeadlessPlatform::new();
        platform.set_option(
            "KOMPOZ_SCRIPT",
            &format!(
                "wait 3; @Menus: shot {}; @Menus: key ctrl+k; wait 2; @Menus: key alt+f; wait 2; quit",
                shot.display()
            ),
        );
        platform.set_option("KOMPOZ_HEADLESS_MENU_BAR", how);
        let shared = platform.shared();
        let queue = platform.queue();
        let mut windows = headless_windows(platform, &config(), &menu_window(ran.clone(), shown.clone()));
        assert!(windows.start());
        // A few frames, then the platform's menu clicked (More, Deep), as its event comes.
        let mut clicked = false;
        let mut told = None;
        loop {
            for (id, e) in queue.take() {
                windows.handle(id, &e);
            }
            windows.sync();
            for core in windows.cores_mut() {
                core.frame(None);
            }
            windows.sync();
            if !clicked
                && let Some((id, w)) = shared.windows().iter().find(|(_, w)| w.title == "Menus" && w.menu_bar.is_some())
            {
                clicked = true;
                told = w.menu_bar.clone();
                windows.handle(WindowId::MAIN, &Event::MenuBarItem { window: *id, path: vec![0, 3, 0] });
            }
            if windows.quitting() {
                break;
            }
        }
        windows.quit();
        assert_eq!(pixel(&picture(&shot), 150, 10), [0, 255, 0, 255], "{how}: not drawn");
        let mut expected = vec!["deep".to_string()];
        if shortcut_runs {
            expected.push("count".into());
        }
        assert_eq!(*ran.borrow(), expected, "{how}");
        let menus = told.expect("the platform told the menus");
        let texts: Vec<&str> = menus.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["File", "Help"]);
        assert_eq!(menus[0].mnemonic, Some('F'));
        assert_eq!(menus[0].items[1].kind, MenuItemKind::Checkbox { checked: false });
        assert_eq!(menus[0].items[0].shortcut, Some((KeyModifiers::Ctrl, "k".to_string())));
        assert_eq!(menus[0].items[3].items[0].text, "Deep");
        assert!(!menus[1].enabled);
    }
}

/// (stage 20) A window whose box opens the platform's context menu (`Modifier.platform_context_menu`), its fallback
/// recorded in `ran` with the place it was asked for, its items' clicks too.
fn context_menu_window(ran: Seen) -> AppContent {
    AppContent::Window(Rc::new(kompozable_lambda!(move || {
        let ran = ran.clone();
        Window(
            on_close_request = || {},
            title = "Menus".to_string(),
            state = remember_window_state(size = DpSize(Dp(300.0), Dp(200.0))),
            content = move |_: &FrameWindowScope| {
                let (items, fallback) = (ran.clone(), ran.clone());
                Box(modifier = Modifier.fill_max_size().background(Color::White).platform_context_menu(
                    fallback =
                        Some(Rc::new(move |p: Offset| fallback.borrow_mut().push(format!("fallback {} {}", p.x, p.y)))
                            as Rc<dyn Fn(Offset)>),
                    items = move |m: &MenuScope| {
                        let (open, name) = (items.clone(), items.clone());
                        m.Item(text = "Open".to_string(), on_click = move || open.borrow_mut().push("open".into()));
                        m.Separator();
                        m.Menu(
                            text = "Sort".to_string(),
                            content = move |sub: &MenuScope| {
                                let name = name.clone();
                                sub.Item(
                                    text = "By name".to_string(),
                                    on_click = move || name.borrow_mut().push("by name".into()),
                                );
                            },
                        );
                    },
                ));
            },
        );
    })))
}

/// (stage 20) The platform's own context menus through the app core (`KOMPOZ_HEADLESS_CONTEXT_MENUS=menu`): a
/// right click hands the platform the menu after the app's step (its items as the tray's, the anchor in points),
/// the platform's closing with an item (`Event::ContextMenuClosed`) runs its click; without menus of the
/// platform's own the fallback is called, at the click in the box's coordinates. (The app dark by its night mode,
/// the system light: the menu asked dark, the platform told the night mode as it is attached.)
fn the_platforms_context_menu_goes_through_the_app_core() {
    use kompoz_ui::night_mode::{NightMode, set_default_night_mode};
    for shows in [true, false] {
        set_default_night_mode(NightMode::Yes);
        let ran: Seen = Rc::default();
        let mut platform = HeadlessPlatform::new();
        platform.set_option("KOMPOZ_SCRIPT", "wait 3; @Menus: rclick 40 60; wait 4; quit");
        if shows {
            platform.set_option("KOMPOZ_HEADLESS_CONTEXT_MENUS", "menu");
        }
        let shared = platform.shared();
        let queue = platform.queue();
        let mut windows = headless_windows(platform, &config(), &context_menu_window(ran.clone()));
        assert!(windows.start());
        let mut told = None;
        loop {
            for (id, e) in queue.take() {
                windows.handle(id, &e);
            }
            windows.sync();
            for core in windows.cores_mut() {
                core.frame(None);
            }
            windows.sync();
            if told.is_none()
                && let Some((window, menu)) =
                    shared.windows().into_iter().find_map(|(id, w)| w.context_menu.clone().map(|m| (id, m)))
            {
                // (as the platform tells it: from the window the menu was shown in)
                windows.handle(window, &Event::ContextMenuClosed { id: menu.id, picked: Some(vec![2, 0]) });
                told = Some(menu);
            }
            if windows.quitting() {
                break;
            }
        }
        let night_modes: Vec<Vec<NightMode>> = shared.windows().into_values().map(|w| w.night_modes).collect();
        windows.quit();
        set_default_night_mode(NightMode::FollowSystem);
        assert!(!night_modes.is_empty() && night_modes.iter().all(|m| m == &[NightMode::Yes]), "{night_modes:?}");
        if !shows {
            assert!(told.is_none());
            assert_eq!(*ran.borrow(), ["fallback 40 60"]);
            continue;
        }
        let menu = told.expect("the platform shown the menu");
        let (anchor, style, items) = (menu.anchor, menu.style, menu.items);
        assert_eq!(style, kompoz_ui::context_menu::PlatformContextMenuStyle::Menu);
        assert!(menu.dark, "the app's dark form, the system's light");
        assert_eq!((anchor.left, anchor.top, anchor.width()), (40.0, 60.0, 0.0));
        let texts: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["Open", "", "Sort"]);
        assert_eq!(items[1].kind, MenuItemKind::Separator);
        assert_eq!(items[2].items[0].text, "By name");
        assert_eq!(*ran.borrow(), ["by name"]);
    }
}

/// (stage 20) Other apps' text actions through the app core (`KOMPOZ_HEADLESS_PROCESS_TEXT`): listed as the platform
/// lists them, one run on an editable text handed to the platform of its window, the text the platform gives back
/// (`Event::ProcessTextResult`, to that window) given to what ran it.
fn text_actions_go_through_the_app_core() {
    let ran: Seen = Rc::default();
    let mut platform = HeadlessPlatform::new();
    platform.set_option("KOMPOZ_SCRIPT", "wait 6; quit");
    platform.set_option("KOMPOZ_HEADLESS_PROCESS_TEXT", "Translate=app/.Translate, Define=dict/.Define");
    let shared = platform.shared();
    let queue = platform.queue();
    let r = ran.clone();
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        let r = r.clone();
        Window(
            on_close_request = || {},
            title = "Actions".to_string(),
            content = move |_: &FrameWindowScope| {
                let (r, menu) = (r.clone(), kompoz_ui::context_menu::LocalPlatformContextMenu.current());
                LaunchedEffect((), async move {
                    let actions = menu.process_text_actions();
                    r.borrow_mut().push(actions.iter().map(|a| a.label.as_str()).collect::<Vec<_>>().join(" "));
                    let result = r.clone();
                    let started = menu.process_text(&actions[0], "hello", true, move |text| {
                        result.borrow_mut().push(format!("result {text}"))
                    });
                    r.borrow_mut().push(format!("started {started}"));
                });
            },
        );
    })));
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start());
    let mut told = false;
    loop {
        for (id, e) in queue.take() {
            windows.handle(id, &e);
        }
        windows.sync();
        for core in windows.cores_mut() {
            core.frame(None);
        }
        windows.sync();
        if !told && let Some((window, id, ..)) = shared.processed_texts().first().cloned() {
            windows.handle(window, &Event::ProcessTextResult { id, text: "merhaba".into() });
            told = true;
        }
        if windows.quitting() {
            break;
        }
    }
    windows.quit();
    let processed = shared.processed_texts();
    assert_eq!(processed.len(), 1);
    let (_, _, component, text, editable) = processed[0].clone();
    assert_eq!((component.as_str(), text.as_str(), editable), ("app/.Translate", "hello", true));
    assert_eq!(*ran.borrow(), ["Translate Define", "started true", "result merhaba"]);
}

/// A transparent window (`Window(transparent = true)`, Compose Desktop's): its pixels where the app draws nothing
/// have no alpha (what is behind it shows), what it draws is as drawn; an opaque window's are white there. With
/// `KOMPOZ_HEADLESS_SWAPCHAIN=1` the same through a swapchain (its composite alpha the transparent window's).
fn a_transparent_window_shows_what_is_behind_it() {
    for swapchain in ["0", "1"] {
        #[cfg(not(any(target_family = "wasm", target_vendor = "apple")))]
        if swapchain == "1" && !kompoz_gpu::device::vulkan::has_headless_surface() {
            println!("  (no VK_EXT_headless_surface here: the swapchain's case left to where there is one)");
            continue;
        }
        let dir = temp_dir(&format!("transparent-{swapchain}"));
        let (clear, opaque) = (dir.join("clear.png"), dir.join("opaque.png"));
        let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
            for (title, transparent) in [("Clear", true), ("Opaque", false)] {
                Window(
                    on_close_request = || {},
                    title = title.to_string(),
                    undecorated = true,
                    transparent = transparent,
                    state = remember_window_state(size = DpSize(Dp(100.0), Dp(100.0))),
                    content = |_: &FrameWindowScope| {
                        Box(modifier = Modifier.size(Dp(40.0)).background(Color::Red));
                    },
                );
            }
        })));
        let script =
            format!("wait 4; @Clear: shot {}; @Opaque: shot {}; wait 2; quit", clear.display(), opaque.display());
        let shared = Rc::new(RefCell::new(None));
        let s = shared.clone();
        let mut platform = HeadlessPlatform::new();
        platform.set_option("KOMPOZ_SCRIPT", &script);
        platform.set_option("KOMPOZ_HEADLESS_SWAPCHAIN", swapchain);
        let seen = platform.shared();
        let queue = platform.queue();
        let mut windows = headless_windows(platform, &config(), &content);
        assert!(windows.start());
        loop {
            for (id, e) in queue.take() {
                windows.handle(id, &e);
            }
            windows.sync();
            for core in windows.cores_mut() {
                core.frame(None);
            }
            windows.sync();
            if s.borrow().is_none()
                && let Some(w) = seen.window_titled("Clear")
            {
                *s.borrow_mut() = Some(w.transparent);
            }
            if windows.quitting() {
                break;
            }
        }
        windows.quit();
        assert_eq!(*shared.borrow(), Some(true), "the platform's window is a transparent one");
        let c = picture(&clear);
        assert_eq!(pixel(&c, 20, 20), [255, 0, 0, 255], "what it draws as drawn (swapchain {swapchain})");
        assert_eq!(pixel(&c, 80, 80)[3], 0, "nothing where it draws nothing (swapchain {swapchain})");
        let o = picture(&opaque);
        assert_eq!(pixel(&o, 80, 80), [255, 255, 255, 255], "an opaque window's white (swapchain {swapchain})");
    }
}

/// `single_window_application`'s app (Compose Desktop's `singleWindowApplication`): its one window, its content
/// given the window's and the app's scopes (`window.title`, `exit_application`); the user closing it ends the app.
fn a_single_window_application_ends_with_its_window() {
    let dir = temp_dir("single");
    let never = dir.join("never.png");
    let seen: Seen = Rc::default();
    let s = seen.clone();
    let content = kompoz_platform::app::single_window_content(
        WindowState::new(WindowPlacement::Floating, false, WindowPosition::PlatformDefault, DpSize(Dp(80.0), Dp(60.0))),
        true,
        "Solo".to_string(),
        None,
        false,
        false,
        true,
        true,
        true,
        false,
        kompoz_ui::window::WindowBackdrop::None,
        kompoz_ui::window::WindowFrameStyle::None,
        Rc::new(|_: &kompoz_ui::input::KeyEvent| false),
        Rc::new(|_: &kompoz_ui::input::KeyEvent| false),
        Rc::new(move |scope: &SingleWindowApplicationScope| {
            s.borrow_mut().push(scope.window().title());
            kompozable_block!({
                Second(Color::Green);
            });
        }),
    );
    let script = format!("wait 3; @Solo: window close; wait 5; shot {}; quit", never.display());
    let shared = run(AppContent::Application(Rc::new(content)), &script, &[]);
    assert!(seen.borrow().iter().any(|t| t == "Solo"), "its scope's window: {:?}", seen.borrow());
    assert!(!never.exists(), "the window's close ended the app");
    assert!(shared.window_titled("Solo").is_none());
}

#[kompozable]
fn DoubleClickable(seen: Seen) {
    let (single, double, long) = (seen.clone(), seen.clone(), seen.clone());
    Box(
        modifier = Modifier.fill_max_size().background(Color::White).combined_clickable(
            on_long_click = Some(Rc::new(move || long.borrow_mut().push("long".into()))),
            on_double_click = Some(Rc::new(move || double.borrow_mut().push("double".into()))),
            on_click = move || single.borrow_mut().push("click".into()),
        ),
        content = || {},
    );
}

/// (stage 20) An app of windows' script in real time (`realtime`, the app's command) clicking a double-clickable in
/// its window (a file manager's item, with a long click too): a click once the double tap's timeout passed; two
/// clicks 100 ms apart a double click, 500 ms apart two clicks — the window's commands in real time too (before,
/// it took what the app handed it on its own script's virtual clock, its clicks at its last frame's time).
fn a_realtime_scripts_click_in_a_window_is_a_click() {
    let clicks = |script: &str| -> Vec<String> {
        let seen: Seen = Rc::default();
        let s = seen.clone();
        let content = kompoz_platform::app::single_window_content(
            WindowState::new(
                WindowPlacement::Floating,
                false,
                WindowPosition::PlatformDefault,
                DpSize(Dp(200.0), Dp(200.0)),
            ),
            true,
            "Files".to_string(),
            None,
            false,
            false,
            true,
            true,
            true,
            false,
            kompoz_ui::window::WindowBackdrop::None,
            kompoz_ui::window::WindowFrameStyle::None,
            Rc::new(|_: &kompoz_ui::input::KeyEvent| false),
            Rc::new(|_: &kompoz_ui::input::KeyEvent| false),
            Rc::new(move |_: &SingleWindowApplicationScope| {
                let s = s.clone();
                kompozable_block!({
                    DoubleClickable(s.clone());
                });
            }),
        );
        run(AppContent::Application(Rc::new(content)), script, &[]);
        seen.take()
    };
    assert_eq!(clicks("wait 3; click 70 70; wait 30; quit"), ["click"], "virtual time");
    assert_eq!(clicks("wait 3; realtime; click 70 70; wait 40; quit"), ["click"], "real time");
    assert_eq!(clicks("wait 3; realtime; click 70 70; sleep 600; quit"), ["click"], "real time, idle");
    assert_eq!(clicks("wait 3; realtime; sleep 500; click 70 70; wait 40; quit"), ["click"], "after a while");
    // (each click at the time it runs: before, the window's were at the last frame's time — its virtual clock's
    // from before `realtime` —, the two of them seconds apart on the double tap's clock)
    assert_eq!(clicks("wait 3; realtime; click 70 70; sleep 100; click 70 70; sleep 600; quit"), ["double"]);
    assert_eq!(clicks("wait 3; realtime; click 70 70; sleep 500; click 70 70; sleep 600; quit"), ["click", "click"]);
}

/// On a display a window frames at its own pace (at the compositor's beat), the app's root as often as it likes:
/// a script's shot handed on to the window with the app's `quit` after it — `shot x.png; quit`, in one step of the
/// root's — is taken all the same; the app ends after it (the root's `quit` waits for its windows' scripts).
fn an_app_of_windows_quits_after_its_windows_shots() {
    let dir = temp_dir("paced");
    let (first, last) = (dir.join("first.png"), dir.join("last.png"));
    let content = kompoz_platform::app::single_window_content(
        WindowState::new(WindowPlacement::Floating, false, WindowPosition::PlatformDefault, DpSize(Dp(80.0), Dp(60.0))),
        true,
        "Paced".to_string(),
        None,
        false,
        false,
        true,
        true,
        true,
        false,
        kompoz_ui::window::WindowBackdrop::None,
        kompoz_ui::window::WindowFrameStyle::None,
        Rc::new(|_: &kompoz_ui::input::KeyEvent| false),
        Rc::new(|_: &kompoz_ui::input::KeyEvent| false),
        Rc::new(move |_: &SingleWindowApplicationScope| {
            kompozable_block!({
                Second(Color::Green);
            });
        }),
    );
    let content = AppContent::Application(Rc::new(content));
    let script = format!("wait 3; shot {}; wait 10; shot {}; quit", first.display(), last.display());
    let mut platform = HeadlessPlatform::new();
    platform.set_option("KOMPOZ_SCRIPT", &script);
    let queue = platform.queue();
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start(), "the app starts");
    // Frames as a display gives them: the root's (no surface: whenever it wants one) three times for each of the
    // window's, each followed by the windows synced.
    let mut round = 0;
    while !windows.quitting() && round < 400 {
        for (id, e) in queue.take() {
            if e != Event::Wake {
                windows.handle(id, &e);
            }
        }
        windows.sync();
        windows.app_mut().frame(None);
        windows.sync();
        if windows.quitting() {
            break;
        }
        if round % 3 == 2 {
            for core in windows.window_cores_mut() {
                core.frame(None);
            }
            windows.sync();
        }
        round += 1;
    }
    windows.quit();
    assert!(round < 400, "the app quit");
    assert!(first.exists(), "the first shot taken");
    assert!(last.exists(), "the shot handed on with the quit taken before the app ended");
}

/// What the pipeline list's test draws: a rounded, see-through shape and text over white.
#[kompozable]
fn Listed() {
    Box(
        modifier = Modifier.fill_max_size().background(Color::White),
        content_alignment = Alignment::Center,
        content = || {
            Box(modifier = Modifier
                .size_wh(Dp(60.0), Dp(40.0))
                .background(Color::from_argb(0x803f51b5), shape = Arc::new(RoundedCornerShape(Dp(12.0)))));
            BasicText("Ab");
        },
    );
}

/// The pipelines in the app's list (`pipelines-<backend>.list` in its cache directory), each a line.
fn listed_pipelines(cache: &Path) -> std::collections::BTreeSet<String> {
    let list = std::fs::read_dir(cache.join(&config().title))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "list"));
    list.map(|l| std::fs::read_to_string(l).unwrap_or_default()).unwrap_or_default().lines().map(String::from).collect()
}

/// (stage 20) In an app of windows (`application { Window { … } }`) the window's renderer, not the root's (which
/// draws nothing), lists the pipelines its frames made, and is given the list to make ahead: the same as an app's
/// main window drawing the same.
fn an_app_of_windows_lists_its_windows_pipelines() {
    let dir = temp_dir("pipeline-list");
    let (main, windows) = (dir.join("main"), dir.join("windows"));
    kompoz_platform::system::set_cache_directory(Some(main.join(&config().title)));
    run(AppContent::Window(Rc::new(kompozable_lambda!(|| Listed()))), "wait 4; quit", &[]);
    kompoz_platform::system::set_cache_directory(Some(windows.join(&config().title)));
    let content = AppContent::Application(Rc::new(|_: &ApplicationScope| {
        kompozable_block!({
            Window(on_close_request = || {}, title = "Listed".to_string(), content = |_: &FrameWindowScope| Listed());
        });
    }));
    run(content, "wait 4; quit", &[]);
    kompoz_platform::system::set_cache_directory(None);
    let (by_main, by_window) = (listed_pipelines(&main), listed_pipelines(&windows));
    assert!(!by_main.is_empty(), "the main window listed its pipelines");
    assert!(by_main.is_subset(&by_window), "the window listed what the main window did: {by_main:?} {by_window:?}");
}

/// (stage 20) A script's `key F11` (in any case) reaches the app's own F11 handling, which takes its main window full
/// screen through `LocalWindowFullscreen` and back: the headless window fills its screen (`KOMPOZ_HEADLESS_SCREEN`)
/// and has its size back, the content reading both (its full screen, its window's size) as on a display; a key the
/// script doesn't know (an error in the log) does nothing.
fn f11_takes_the_main_window_full_screen_and_back() {
    let seen: Seen = Rc::default();
    let s = seen.clone();
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        let fullscreen = LocalWindowFullscreen.current();
        let size = kompoz_ui::platform::LocalWindowInfo.current().container_size();
        s.borrow_mut().push(format!("{} {}x{}", fullscreen.is_fullscreen(), size.width, size.height));
        let focus = remember(kompoz_ui::focus::FocusRequester::new);
        let f = focus.clone();
        LaunchedEffect((), async move {
            f.request_focus();
        });
        let on_key = move |e: &kompoz_ui::input::KeyEvent| {
            let f11 = e.key == Key::F11 && e.r#type == kompoz_ui::input::KeyEventType::KeyDown;
            if f11 {
                fullscreen.toggle();
            }
            f11
        };
        Box(modifier = Modifier.fill_max_size().focus_requester(&focus).focusable().on_key_event(on_key));
    })));
    let script = "wait 3; key F11; wait 3; key Hyper+F11; wait 3; key f11; wait 3; quit";
    run(content, script, &[("KOMPOZ_HEADLESS_SCREEN", "800x600")]);
    // (the content's state comes a frame before the window's size: those frames between left out)
    let mut seen: Vec<String> =
        seen.borrow().iter().filter(|s| *s == "false 300x200" || *s == "true 800x600").cloned().collect();
    seen.dedup();
    assert_eq!(seen, ["false 300x200", "true 800x600", "false 300x200"], "full screen and back, once each");
}

/// (stage 20) A transparent window's backdrop (KompozR's `Window(backdrop = …)`): given to the platform as the window
/// opens and as it changes, its corners the window's own (`corner_radius`: one radius for all of its shape); what the content reads of it (`LocalWindowBackdrop`) follows the platform — blurred while
/// its compositor blurs, not once its blur is turned off —; an opaque window's backdrop is left out (nothing given,
/// nothing blurred).
fn a_windows_backdrop_follows_the_compositor() {
    let backdrop = mutable_state_of(WindowBackdrop::Blur);
    let seen: Seen = Rc::default();
    let (b, s) = (backdrop.clone(), seen.clone());
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        for (title, transparent) in [("Glass", true), ("Plain", false)] {
            let s = s.clone();
            Window(
                on_close_request = || {},
                title = title.to_string(),
                undecorated = true,
                transparent = transparent,
                corner_radius = Dp(12.0),
                backdrop = b.get(),
                state = remember_window_state(size = DpSize(Dp(100.0), Dp(80.0))),
                content = move |_: &FrameWindowScope| {
                    let info = LocalWindowBackdrop.current();
                    let line = format!("{title}: {} {:?}", info.is_blurred(), info.backdrop().material);
                    let s = s.clone();
                    SideEffect(move || s.borrow_mut().push(line.clone()));
                    Box(modifier = Modifier.fill_max_size());
                },
            );
        }
    })));
    let platform = HeadlessPlatform::new();
    let shared = platform.shared();
    let queue = platform.queue();
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start(), "the app starts");
    let mut step = || {
        for _ in 0..3 {
            for (id, e) in queue.take() {
                windows.handle(id, &e);
            }
            windows.sync();
            for core in windows.cores_mut() {
                core.frame(None);
            }
            windows.sync();
        }
        let last = |title: &str| seen.borrow().iter().rev().find(|l| l.starts_with(title)).cloned().unwrap_or_default();
        (last("Glass"), last("Plain"))
    };
    // No compositor blur yet: asked for, not blurred; the opaque window's left out.
    assert_eq!(step(), ("Glass: false Some(Blur)".to_string(), "Plain: false None".to_string()));
    let glass = shared.window_titled("Glass").unwrap();
    assert_eq!((glass.backdrop, glass.corner_radius), (WindowBackdrop::Blur, Dp(12.0)));
    assert_eq!(shared.window_titled("Plain").unwrap().backdrop, WindowBackdrop::None);
    // The compositor blurs, then no longer (its blur effect turned off), then again.
    shared.set_blurs(true);
    assert_eq!(step(), ("Glass: true Some(Blur)".to_string(), "Plain: false None".to_string()));
    shared.set_blurs(false);
    assert_eq!(step().0, "Glass: false Some(Blur)");
    shared.set_blurs(true);
    assert_eq!(step().0, "Glass: true Some(Blur)");
    // Another backdrop: given to the platform; none: nothing blurred.
    backdrop.set(WindowBackdrop::Mica);
    assert_eq!(step().0, "Glass: true Some(Mica)");
    assert_eq!(shared.window_titled("Glass").unwrap().backdrop, WindowBackdrop::Mica);
    backdrop.set(WindowBackdrop::None);
    assert_eq!(step().0, "Glass: false None");
    assert_eq!(shared.window_titled("Glass").unwrap().backdrop, WindowBackdrop::None);
    windows.quit();
}

/// (stage 20) A window's frame style (KompozR's `Window(frameStyle = WindowFrameStyle(…))`): its rounded corners, its
/// shadow, its backdrop and its resize band given to the platform as one, each part over the window's own parameter
/// (`shadow` none in the style: the window's own); no style: the parameters as they are.
fn a_windows_frame_style_shapes_it() {
    let own = ShapeShadow::new(Dp(6.0), Dp(0.0), DpOffset::Zero, Color::Black, None, 0.5, BlendMode::SrcOver);
    let o = own.clone();
    let content = AppContent::Window(Rc::new(kompozable_lambda!(move || {
        Window(
            on_close_request = || {},
            title = "Styled".to_string(),
            undecorated = true,
            transparent = true,
            shadow = Some(o.clone()),
            frame_style = WindowFrameStyle(
                corner_radius = Dp(14.0),
                shadow = None,
                backdrop = WindowBackdrop::Blur,
                resize_band = false,
            ),
            state = remember_window_state(size = DpSize(Dp(100.0), Dp(80.0))),
            content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size()),
        );
        Window(
            on_close_request = || {},
            title = "Own".to_string(),
            undecorated = true,
            transparent = true,
            corner_radius = Dp(6.0),
            state = remember_window_state(size = DpSize(Dp(100.0), Dp(80.0))),
            content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size()),
        );
    })));
    let platform = HeadlessPlatform::new();
    let shared = platform.shared();
    let mut windows = headless_windows(platform, &config(), &content);
    assert!(windows.start(), "the app starts");
    for _ in 0..3 {
        windows.sync();
        for core in windows.cores_mut() {
            core.frame(None);
        }
    }
    let styled = shared.window_titled("Styled").expect("the styled window");
    assert_eq!(styled.corner_radius, Dp(14.0), "the style's radius");
    assert_eq!(styled.backdrop, WindowBackdrop::Blur, "the style's backdrop");
    assert_eq!(styled.shadow, Some(own), "the window's own shadow where the style gives none");
    assert!(!styled.resize_band, "no band of KompozR's");
    let plain = shared.window_titled("Own").expect("the other window");
    assert_eq!((plain.corner_radius, plain.backdrop, plain.shadow.is_none()), (Dp(6.0), WindowBackdrop::None, true));
    assert!(plain.resize_band, "the band by default");
    windows.quit();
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
        ("a_realtime_scripts_click_in_a_window_is_a_click", a_realtime_scripts_click_in_a_window_is_a_click),
        (
            "a_window_opens_draws_with_the_callers_locals_and_closes",
            a_window_opens_draws_with_the_callers_locals_and_closes,
        ),
        ("closing_the_main_window_ends_the_app", closing_the_main_window_ends_the_app),
        ("the_windows_state_is_followed_both_ways", the_windows_state_is_followed_both_ways),
        ("a_hidden_window_keeps_its_composition", a_hidden_window_keeps_its_composition),
        ("an_application_ends_with_exit_or_its_last_window", an_application_ends_with_exit_or_its_last_window),
        (
            "a_portal_backend_opens_and_closes_windows_and_lives_on_with_none",
            a_portal_backend_opens_and_closes_windows_and_lives_on_with_none,
        ),
        ("a_secure_window_and_those_it_opened", a_secure_window_and_those_it_opened),
        ("a_window_in_a_window_opens_too", a_window_in_a_window_opens_too),
        ("an_application_copies_with_no_window_open", an_application_copies_with_no_window_open),
        ("a_disabled_windows_press_is_called_off", a_disabled_windows_press_is_called_off),
        ("a_windows_menu_bar_is_drawn_and_driven", a_windows_menu_bar_is_drawn_and_driven),
        ("a_menu_bar_the_platform_shows", a_menu_bar_the_platform_shows),
        ("the_platforms_context_menu_goes_through_the_app_core", the_platforms_context_menu_goes_through_the_app_core),
        ("text_actions_go_through_the_app_core", text_actions_go_through_the_app_core),
        ("a_transparent_window_shows_what_is_behind_it", a_transparent_window_shows_what_is_behind_it),
        ("a_windows_backdrop_follows_the_compositor", a_windows_backdrop_follows_the_compositor),
        ("a_windows_frame_style_shapes_it", a_windows_frame_style_shapes_it),
        ("a_single_window_application_ends_with_its_window", a_single_window_application_ends_with_its_window),
        ("an_app_of_windows_quits_after_its_windows_shots", an_app_of_windows_quits_after_its_windows_shots),
        ("f11_takes_the_main_window_full_screen_and_back", f11_takes_the_main_window_full_screen_and_back),
        // (last: it sets the process's cache directory)
        ("an_app_of_windows_lists_its_windows_pipelines", an_app_of_windows_lists_its_windows_pipelines),
    ];
    kompoz_test_runner::run(tests);
}
