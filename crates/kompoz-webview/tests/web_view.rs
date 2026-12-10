//! The WebView over an engine of the test's: the C++ Kompoz's WebView tests by name
//! (web_view_loads_what_its_state_says_and_its_navigator_moves_it, web_view_draws_its_frames_and_takes_input,
//! web_view_js_bridge_console_and_request_interceptor, web_view_cookies_in_a_coroutine,
//! web_view_saveable_state_shows_its_page_again, web_view_without_an_engine_says_pages_cant_be_shown), KompozR's own
//! hover, cursor and overlay covering, and the JSON of kotlinx.serialization's `Json` for the bridge's params.

#![allow(non_snake_case)]

use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::input::{Key, KeyEvent, KeyEventType, KeyModifiers, PointerButton};
use kompoz_ui::platform::LocalDensity;
use kompoz_ui::*;
use kompoz_webview::engine::{
    EngineContext, EngineEvents, PointerKind, WebCookieStore, WebEngine, WebFrame, set_web_cookie_store,
    set_web_engine_factory,
};
use kompoz_webview::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

fn log_of(log: &Log) -> Vec<String> {
    log.borrow().clone()
}

/// What the test reaches of the engine it made: its events, the session and scroll it says it has.
#[derive(Clone)]
struct Made {
    events: EngineEvents,
    session: Rc<RefCell<Option<Vec<u8>>>>,
    scrolled: Rc<Cell<(i32, i32)>>,
}

/// A page engine of the test's: what it was told, logged.
struct FakeEngine {
    log: Log,
    made: Made,
}

impl Drop for FakeEngine {
    fn drop(&mut self) {
        self.log.borrow_mut().push("gone".into());
    }
}

impl WebEngine for FakeEngine {
    fn resize(&mut self, w: i32, h: i32, scale: f32) {
        self.log.borrow_mut().push(format!("size {w}x{h} @{}", scale as i32));
    }
    fn load(&mut self, c: &WebContent) {
        let line = match c {
            WebContent::Url { url, additional_http_headers } => {
                format!("url {url}{}", if additional_http_headers.is_empty() { "" } else { " +headers" })
            }
            WebContent::Data { data, base_url, .. } => {
                format!("data {data}{}", base_url.as_ref().map(|b| format!(" @{b}")).unwrap_or_default())
            }
            WebContent::File { file_name, .. } => format!("file {file_name}"),
            WebContent::Post { url, post_data } => format!("post {url} {}", post_data.len()),
            WebContent::NavigatorOnly => return,
        };
        self.log.borrow_mut().push(line);
    }
    fn go_back(&mut self) {
        self.log.borrow_mut().push("back".into());
    }
    fn go_forward(&mut self) {
        self.log.borrow_mut().push("forward".into());
    }
    fn reload(&mut self) {
        self.log.borrow_mut().push("reload".into());
    }
    fn stop_loading(&mut self) {
        self.log.borrow_mut().push("stop".into());
    }
    fn evaluate_javascript(&mut self, script: &str, callback: Option<u64>) {
        self.log.borrow_mut().push(format!("js {script}"));
        if let Some(id) = callback {
            self.made.events.js_result(id, "42");
        }
    }
    fn apply_settings(&mut self, s: &WebSettings) {
        self.log.borrow_mut().push(format!("settings js={}", if s.is_java_script_enabled { "on" } else { "off" }));
    }
    fn pointer(&mut self, kind: PointerKind, x: f32, y: f32, _: i32, _: KeyModifiers, clicks: i32) {
        let name = match kind {
            PointerKind::Press => "press",
            PointerKind::Release => "release",
            _ => return,
        };
        self.log.borrow_mut().push(format!("{name} {},{} x{clicks}", x.round() as i32, y.round() as i32));
    }
    fn scroll(&mut self, _: f32, _: f32, _: f32, dy: f32, _: KeyModifiers) {
        self.log.borrow_mut().push(format!("scroll {}", dy as i32));
    }
    fn key(&mut self, e: &KeyEvent) {
        match e.r#type {
            KeyEventType::Unknown => {
                let c = char::from_u32(e.utf16_code_point as u32).unwrap_or('?');
                self.log.borrow_mut().push(format!("text {c}"));
            }
            KeyEventType::KeyDown => self.log.borrow_mut().push("key".into()),
            KeyEventType::KeyUp => {}
        }
    }
    fn focus(&mut self, focused: bool) {
        self.log.borrow_mut().push(if focused { "focus" } else { "blur" }.into());
    }
    fn commit_text(&mut self, text: &str) {
        self.log.borrow_mut().push(format!("commit {text}"));
    }
    fn set_composing_text(&mut self, text: &str, cursor: usize) {
        self.log.borrow_mut().push(format!("compose {text} @{cursor}"));
    }
    fn delete_surrounding_text(&mut self, before: usize, after: usize) {
        self.log.borrow_mut().push(format!("delete {before},{after}"));
    }
    fn set_js_bridge(&mut self, name: &str) {
        self.log.borrow_mut().push(format!("bridge {name}"));
    }
    fn set_console_capture(&mut self, capture: bool) {
        self.log.borrow_mut().push(if capture { "console on" } else { "console off" }.into());
    }
    fn set_intercepting(&mut self, intercepting: bool) {
        self.log.borrow_mut().push(if intercepting { "intercept on" } else { "intercept off" }.into());
    }
    fn skip_next_decision(&mut self) {
        self.log.borrow_mut().push("skip next".into());
    }
    fn save_state(&mut self) -> Option<Vec<u8>> {
        self.made.session.borrow().clone()
    }
    fn scroll_offset(&mut self) -> (i32, i32) {
        self.made.scrolled.get()
    }
    fn restore_state(&mut self, saved: &[u8], scroll: (i32, i32)) {
        self.log.borrow_mut().push(format!("restore {} bytes at {},{}", saved.len(), scroll.0, scroll.1));
    }
}

/// Sets the test's engine maker: the engine it makes last in the slot.
fn install(log: &Log) -> Rc<RefCell<Option<Made>>> {
    let slot: Rc<RefCell<Option<Made>>> = Rc::new(RefCell::new(None));
    let (l, s) = (log.clone(), slot.clone());
    set_web_engine_factory(Some(Rc::new(move |events: EngineEvents, _: &EngineContext| {
        let made = Made { events, session: Rc::new(RefCell::new(None)), scrolled: Rc::new(Cell::new((0, 0))) };
        *s.borrow_mut() = Some(made.clone());
        Some(Box::new(FakeEngine { log: l.clone(), made }) as Box<dyn WebEngine>)
    })));
    slot
}

fn made(slot: &Rc<RefCell<Option<Made>>>) -> Made {
    slot.borrow().clone().expect("an engine made")
}

fn now(rule: &KompozTestRule) -> i64 {
    rule.main_clock().current_time() * 1_000_000
}

fn web_view_loads_what_its_state_says_and_its_navigator_moves_it() {
    let log: Log = Rc::default();
    let slot = install(&log);
    let url = mutable_state_of("https://kotlinlang.org".to_string());
    let shown = mutable_state_of(true);
    let state: Rc<RefCell<Option<WebViewState>>> = Rc::default();
    let navigator: Rc<RefCell<Option<WebViewNavigator>>> = Rc::default();
    let (created, disposed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (u, sh, st, nav, c, d) =
        (url.clone(), shown.clone(), state.clone(), navigator.clone(), created.clone(), disposed.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = remember_web_view_state(
            u.get(),
            extra_settings = |s: &mut WebSettings| {
                s.is_java_script_enabled = false;
                s.log_severity = KLogSeverity::Assert; // (its 404 below not logged)
            },
        );
        *st.borrow_mut() = Some(s.clone());
        let n = remember_web_view_navigator();
        *nav.borrow_mut() = Some(n.clone());
        if sh.get() {
            let (c, d) = (c.clone(), d.clone());
            WebView(
                s,
                modifier = Modifier.size_wh(200.dp(), 100.dp()).test_tag("sayfa"),
                navigator = n,
                on_created = move || c.set(c.get() + 1),
                on_dispose = move || d.set(d.get() + 1),
            );
        }
    }));
    let state = state.borrow().clone().unwrap();
    let navigator = navigator.borrow().clone().unwrap();
    // Made once, told the settings and what to load, sized.
    assert_eq!(created.get(), 1);
    assert_eq!(log_of(&log), ["settings js=off", "url https://kotlinlang.org", "size 200x100 @1"]);
    // How loading goes, the title, the URL, the history: in the state and the navigator.
    log.borrow_mut().clear();
    assert!(state.loading_state() == LoadingState::Initializing && state.is_loading() && state.page_title().is_none());
    let events = made(&slot).events;
    events.loading(LoadingState::Loading { progress: 0.5 });
    events.title_changed("Kotlin");
    events.url_changed("https://kotlinlang.org/");
    events.history_changed(true, false);
    rule.wait_for_idle();
    assert!(state.loading_state().is_loading() && (state.loading_state().progress() - 0.5).abs() < 0.01);
    assert_eq!(state.page_title().as_deref(), Some("Kotlin"));
    assert_eq!(state.last_loaded_url().as_deref(), Some("https://kotlinlang.org/"));
    assert!(navigator.can_go_back() && !navigator.can_go_forward());
    events.error(WebViewError::new(404, "Not Found", true));
    events.loading(LoadingState::Finished);
    rule.wait_for_idle();
    assert!(!state.is_loading() && state.errors_for_current_request().len() == 1);
    assert_eq!(state.errors_for_current_request()[0].code, 404);
    events.loading(LoadingState::Loading { progress: 0.1 }); // a new load: its errors anew
    rule.wait_for_idle();
    assert!(state.errors_for_current_request().is_empty());
    // A new URL loads it; the same doesn't again. The settings changed in place: taken as it is composed.
    state.web_settings().support_zoom = false;
    url.set("https://example.com".into());
    rule.wait_for_idle();
    url.set("https://example.com".into());
    rule.wait_for_idle();
    assert_eq!(log_of(&log), ["settings js=off", "url https://example.com"]);
    // The navigator's commands, JavaScript's result on the UI thread.
    log.borrow_mut().clear();
    let result: Rc<RefCell<String>> = Rc::default();
    navigator.navigate_back();
    navigator.navigate_forward();
    navigator.reload();
    navigator.stop_loading();
    named_args!(navigator.load_html("<p>hi</p>", base_url = Some("https://base/".into())));
    navigator.post_url("https://form", vec![1, 2, 3]);
    navigator.load_html_file("index.html");
    let r = result.clone();
    named_args!(navigator.evaluate_java_script("6*7", callback = Some(Rc::new(move |v: String| *r.borrow_mut() = v))));
    assert!(result.borrow().is_empty());
    rule.wait_for_idle();
    assert_eq!(*result.borrow(), "42");
    assert_eq!(
        log_of(&log),
        [
            "back",
            "forward",
            "reload",
            "stop",
            "data <p>hi</p> @https://base/",
            "post https://form 3",
            "file index.html",
            "js 6*7"
        ]
    );
    // The system's back goes back in the page while it can; then not.
    log.borrow_mut().clear();
    assert!(rule.host().key_down(Key::Escape, KeyModifiers::None));
    assert_eq!(log_of(&log), ["back"]);
    events.history_changed(false, false);
    rule.wait_for_idle();
    log.borrow_mut().clear();
    assert!(!rule.host().key_down(Key::Escape, KeyModifiers::None) && log.borrow().is_empty());
    // Gone: the engine with it; commands wait for the next WebView.
    shown.set(false);
    rule.wait_for_idle();
    assert!(disposed.get() == 1 && log.borrow().last().map(String::as_str) == Some("gone"));
    log.borrow_mut().clear();
    navigator.reload();
    assert!(log.borrow().is_empty());
    shown.set(true);
    rule.wait_for_idle();
    assert!(created.get() == 2 && log.borrow().iter().any(|l| l == "reload"));
    set_web_engine_factory(None);
}

fn web_view_draws_its_frames_and_takes_input() {
    let log: Log = Rc::default();
    let slot = install(&log);
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        KompozitionLocalProvider(&[LocalDensity.provides(Density::new(2.0, 1.0))], || {
            Column(
                content = || {
                    Box(modifier = Modifier.height(10.dp()));
                    WebView(
                        remember_web_view_state_with_html_data("<p>hi</p>"),
                        modifier = Modifier.size_wh(50.dp(), 40.dp()).test_tag("sayfa"),
                    );
                },
            );
        });
    }));
    // Sized in px; a frame comes: drawn where the WebView is, at its size in px.
    assert!(log.borrow().iter().any(|l| l == "size 100x80 @2"), "{:?}", log.borrow());
    made(&slot).events.frame(WebFrame::premultiplied(100, 80, vec![200; 100 * 80 * 4]));
    rule.wait_for_idle();
    let canvas = rule.draw();
    assert_eq!(canvas.drawn_images.len(), 1);
    assert!(canvas.drawn_images[0].width() == 100 && canvas.drawn_images[0].height() == 80);
    assert_eq!(canvas.image_sources[0], Rect::new(0.0, 0.0, 100.0, 80.0));
    assert_eq!(canvas.image_destinations[0], Rect::new(0.0, 20.0, 100.0, 100.0));
    // A frame made ready on the engine's own thread (kept there, as Android's are): the image holds what its
    // premultiplied pixels make.
    let premultiplied: Vec<u8> = (0..100 * 80)
        .flat_map(|i: u32| {
            let a = (i % 256) as u8;
            [a / 2, a / 3, a, a]
        })
        .collect();
    let (events, p) = (made(&slot).events.clone(), premultiplied.clone());
    std::thread::spawn(move || events.frame(WebFrame::premultiplied(100, 80, p).kept())).join().unwrap();
    rule.wait_for_idle();
    let canvas = rule.draw();
    let expected =
        ImageBitmap::new(100, 80, ImageBitmapConfig::Argb8888, true, &kompoz_graphics::colorspace::ColorSpaces::Srgb);
    expected.store(&premultiplied, true);
    assert!(canvas.drawn_images.len() == 1 && canvas.drawn_images[0].cpu_copy().1 == expected.cpu_copy().1);
    // A press focuses it (the page is told, before the press: KompozR's focus moves as it is asked, where C++'s
    // came after the click) and goes to it in px; again, a double click — the page told it has the focus again on
    // that press too (the platform's own focus given back to it, wherever it went meanwhile).
    log.borrow_mut().clear();
    for _ in 0..2 {
        let host = rule.host();
        host.mouse_button(Offset::new(20.0, 40.0), now(&rule), PointerButton::Primary, true);
        host.mouse_button(Offset::new(20.0, 40.0), now(&rule) + 1_000_000, PointerButton::Primary, false);
        rule.wait_for_idle();
    }
    assert_eq!(
        log_of(&log),
        ["focus", "press 20,20 x1", "release 20,20 x1", "focus", "press 20,20 x2", "release 20,20 x2"]
    );
    // Focused, the keys and the text typed are the page's.
    log.borrow_mut().clear();
    rule.host().send_key_event(KeyEvent::with_code_point(
        Key::Unknown,
        KeyEventType::Unknown,
        'ğ' as i32,
        KeyModifiers::None,
    ));
    assert!(rule.host().key_down(Key::Tab, KeyModifiers::None));
    rule.host().scroll(Offset::new(20.0, 40.0), Offset::new(0.0, 1.0));
    assert_eq!(log_of(&log), ["text ğ", "key", "scroll 1"]);
    set_web_engine_factory(None);
}

/// A press beside a focused WebView, over another WebView under the first's surface (the platform test's scene, a
/// WebView over a window-sized one): where that surface takes no pointer input, the press goes through to the
/// WebView under it (Compose's hit testing), whose page takes the focus — its engine focused and pressed, the first's
/// blurred; where the surface takes the pointer (as an app's screen does), only the first's focus ends (its engine
/// blurred: the keyboard back to the app's window), the one under it untouched.
fn web_view_press_beside_it_goes_to_what_is_under_it() {
    let logs: Rc<RefCell<Vec<Log>>> = Rc::default();
    let l = logs.clone();
    set_web_engine_factory(Some(Rc::new(move |events: EngineEvents, _: &EngineContext| {
        let log: Log = Rc::default();
        l.borrow_mut().push(log.clone());
        let made = Made { events, session: Rc::new(RefCell::new(None)), scrolled: Rc::new(Cell::new((0, 0))) };
        Some(Box::new(FakeEngine { log, made }) as Box<dyn WebEngine>)
    })));
    let surface = mutable_state_of(false);
    let shown = surface.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let surface = shown.clone();
        Box(
            modifier = Modifier.size(200.dp()),
            content = move || {
                WebView(remember_web_view_state_with_html_data("<p>alt</p>"), modifier = Modifier.fill_max_size());
                let m = Modifier.fill_max_size().background(Color::White);
                let m = if surface.get() {
                    m.pointer_input((), |_: kompoz_ui::input::PointerInputScope| async {})
                } else {
                    m
                };
                Box(
                    modifier = m,
                    content = || {
                        WebView(
                            remember_web_view_state_with_html_data("<p>üst</p>"),
                            modifier = Modifier.size(50.dp()),
                        );
                    },
                );
            },
        );
    }));
    let (under, over) = {
        let logs = logs.borrow();
        assert_eq!(logs.len(), 2);
        (logs[0].clone(), logs[1].clone())
    };
    let click = |at: Offset| {
        let host = rule.host();
        host.mouse_button(at, now(&rule), PointerButton::Primary, true);
        host.mouse_button(at, now(&rule) + 1_000_000, PointerButton::Primary, false);
        rule.wait_for_idle();
    };
    for taken in [false, true] {
        surface.set(taken);
        rule.wait_for_idle();
        click(Offset::new(20.0, 20.0));
        under.borrow_mut().clear();
        over.borrow_mut().clear();
        click(Offset::new(150.0, 150.0));
        if taken {
            assert_eq!(log_of(&over), ["blur"]);
            assert!(log_of(&under).is_empty(), "{:?}", log_of(&under));
        } else {
            assert_eq!(log_of(&over), ["blur"]);
            assert_eq!(log_of(&under), ["focus", "press 150,150 x1", "release 150,150 x1"]);
        }
    }
    set_web_engine_factory(None);
}

/// An overlay engine of the test's: its hover and what covers it, logged.
struct OverlayEngine {
    log: Log,
}

impl WebEngine for OverlayEngine {
    fn resize(&mut self, _: i32, _: i32, _: f32) {}
    fn set_covered(&mut self, covered: &[IntRect]) {
        let rects: Vec<String> =
            covered.iter().map(|r| format!("{},{},{},{}", r.left, r.top, r.right, r.bottom)).collect();
        self.log.borrow_mut().push(format!("covered [{}]", rects.join(" ")));
    }
    fn load(&mut self, _: &WebContent) {}
    fn go_back(&mut self) {}
    fn go_forward(&mut self) {}
    fn reload(&mut self) {}
    fn stop_loading(&mut self) {}
    fn evaluate_javascript(&mut self, _: &str, _: Option<u64>) {}
    fn apply_settings(&mut self, _: &WebSettings) {}
    fn pointer(&mut self, kind: PointerKind, x: f32, y: f32, _: i32, _: KeyModifiers, _: i32) {
        let name = match kind {
            PointerKind::Enter => "enter",
            PointerKind::Move => "move",
            PointerKind::Leave => "leave",
            _ => return,
        };
        self.log.borrow_mut().push(format!("{name} {},{}", x.round() as i32, y.round() as i32));
    }
    fn scroll(&mut self, _: f32, _: f32, _: f32, _: f32, _: KeyModifiers) {}
    fn key(&mut self, _: &KeyEvent) {}
    fn focus(&mut self, _: bool) {}
    fn is_overlay(&self) -> bool {
        true
    }
}

/// A platform that writes down the cursors it is told.
struct Cursors(Rc<RefCell<Vec<kompoz_ui::platform::PointerIcon>>>);

impl kompoz_ui::platform::PlatformCallbacks for Cursors {
    fn cursor(&self, icon: kompoz_ui::platform::PointerIcon) {
        self.0.borrow_mut().push(icon);
    }
}

fn web_view_hover_cursor_and_what_covers_an_overlay() {
    // KompozR's own: the mouse's hover told to the page (entering, moving, leaving), the page's cursor the
    // WebView's hover icon, and an overlay engine told what the app draws over it (px from its top left) as that
    // changes — a box drawn after it, a popup.
    use kompoz_ui::platform::PointerIcon;
    let log: Log = Rc::default();
    let slot: Rc<RefCell<Option<EngineEvents>>> = Rc::default();
    let (l, s) = (log.clone(), slot.clone());
    set_web_engine_factory(Some(Rc::new(move |events: EngineEvents, _: &EngineContext| {
        *s.borrow_mut() = Some(events);
        Some(Box::new(OverlayEngine { log: l.clone() }) as Box<dyn WebEngine>)
    })));
    let (over, popup) = (mutable_state_of(false), mutable_state_of(false));
    let (o, p) = (over.clone(), popup.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (o, p) = (o.clone(), p.clone());
        Box(Modifier.size(300.dp()), || {
            WebView(
                remember_web_view_state_with_html_data("<p>hi</p>"),
                modifier = Modifier.offset(10.dp(), 20.dp()).size_wh(200.dp(), 100.dp()),
            );
            if o.get() {
                Box(Modifier.offset(150.dp(), 50.dp()).size(100.dp()));
            }
            if p.get() {
                kompoz_ui::window::Popup(content = || Box(Modifier.size(30.dp())));
            }
        });
    }));
    let events = slot.borrow().clone().expect("an engine made");
    let cursors = Rc::new(RefCell::new(Vec::new()));
    rule.host().set_callbacks(Rc::new(Cursors(cursors.clone())));
    // The hover: in, along, out; px from the page's top left.
    for (x, y) in [(50.0, 50.0), (60.0, 55.0), (250.0, 250.0)] {
        rule.host().pointer_move(Offset::new(x, y), -1, 0);
        rule.wait_for_idle();
    }
    let hover: Vec<String> = log_of(&log).into_iter().filter(|l| !l.starts_with("covered")).collect();
    assert_eq!(hover, ["enter 40,30", "move 50,35", "leave 240,230"]);
    // The page's cursor: the hover icon over it.
    events.cursor(PointerIcon::Hand);
    rule.wait_for_idle();
    rule.host().pointer_move(Offset::new(50.0, 50.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(cursors.borrow().last(), Some(&PointerIcon::Hand));
    // (a change while the mouse is over it shown at once, the mouse still: Compose's icon set on a hovered node —
    // a page's cursor comes after the move that made it)
    events.cursor(PointerIcon::Text);
    rule.wait_for_idle();
    assert_eq!(cursors.borrow().last(), Some(&PointerIcon::Text));
    rule.host().pointer_move(Offset::new(51.0, 50.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(cursors.borrow().last(), Some(&PointerIcon::Text));
    // What covers it: a box drawn after it (150..250, 50..150 of the window: 140..200, 30..100 of the page), then
    // a popup at the window's top left too (0..30: 0..20, 0..10 of the page), then neither.
    log.borrow_mut().clear();
    over.set(true);
    rule.wait_for_idle();
    popup.set(true);
    rule.wait_for_idle();
    popup.set(false);
    over.set(false);
    rule.wait_for_idle();
    let covered: Vec<String> = log_of(&log).into_iter().filter(|l| l.starts_with("covered")).collect();
    assert_eq!(covered, ["covered [140,30,200,100]", "covered [140,30,200,100 0,0,20,10]", "covered []"]);
    set_web_engine_factory(None);
}

/// An overlay engine's page pressed in its own view (the web's iframe, macOS's WKWebView: the press never reaches
/// the app): the WebView takes the focus as on any press of its own — the field the app had focused lets it go, the
/// engine told its page has the keyboard.
fn web_view_overlay_pressed_in_its_own_view_takes_the_focus() {
    struct FocusLog(OverlayEngine);
    impl WebEngine for FocusLog {
        fn resize(&mut self, w: i32, h: i32, s: f32) {
            self.0.resize(w, h, s)
        }
        fn load(&mut self, _: &WebContent) {}
        fn go_back(&mut self) {}
        fn go_forward(&mut self) {}
        fn reload(&mut self) {}
        fn stop_loading(&mut self) {}
        fn evaluate_javascript(&mut self, _: &str, _: Option<u64>) {}
        fn apply_settings(&mut self, _: &WebSettings) {}
        fn pointer(&mut self, _: PointerKind, _: f32, _: f32, _: i32, _: KeyModifiers, _: i32) {}
        fn scroll(&mut self, _: f32, _: f32, _: f32, _: f32, _: KeyModifiers) {}
        fn key(&mut self, _: &KeyEvent) {}
        fn focus(&mut self, focused: bool) {
            self.0.log.borrow_mut().push(format!("focus {focused}"));
        }
        fn is_overlay(&self) -> bool {
            true
        }
    }
    let log: Log = Rc::default();
    let slot: Rc<RefCell<Option<EngineEvents>>> = Rc::default();
    let (l, s) = (log.clone(), slot.clone());
    set_web_engine_factory(Some(Rc::new(move |events: EngineEvents, _: &EngineContext| {
        *s.borrow_mut() = Some(events);
        Some(Box::new(FocusLog(OverlayEngine { log: l.clone() })) as Box<dyn WebEngine>)
    })));
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        Column(
            content = || {
                Box(Modifier.size(40.dp()).focusable().test_tag("alan"));
                WebView(
                    remember_web_view_state_with_html_data("<p>hi</p>"),
                    modifier = Modifier.size_wh(200.dp(), 100.dp()).test_tag("sayfa"),
                );
            },
        );
    }));
    let events = slot.borrow().clone().expect("an engine made");
    rule.on_node_with_tag("alan").request_focus();
    rule.wait_for_idle();
    rule.on_node_with_tag("alan").assert_is_focused();
    log.borrow_mut().clear();
    events.pressed();
    rule.wait_for_idle();
    rule.on_node_with_tag("sayfa").assert_is_focused();
    rule.on_node_with_tag("alan").assert_is_not_focused();
    assert_eq!(log_of(&log), ["focus true"]);
    // (pressed again while it has the focus: nothing more)
    events.pressed();
    rule.wait_for_idle();
    assert_eq!(log_of(&log), ["focus true"]);
    set_web_engine_factory(None);
}

/// An overlay engine's covered part follows a scroll: the WebView moved under a box laid over its scroll container
/// (macOS's test scene) — what covers it in the window the same rects, so no new occlusions — is told the box's new
/// place on the page.
fn web_view_overlay_covered_part_moves_as_it_scrolls() {
    let log: Log = Rc::default();
    let (l, scroll) = (log.clone(), Rc::new(RefCell::new(None::<ScrollState>)));
    set_web_engine_factory(Some(Rc::new(move |_: EngineEvents, _: &EngineContext| {
        Some(Box::new(OverlayEngine { log: l.clone() }) as Box<dyn WebEngine>)
    })));
    let sc = scroll.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = remember_scroll_state();
        *sc.borrow_mut() = Some(s.clone());
        Box(Modifier.size(400.dp()), move || {
            let s = s.clone();
            Column(
                modifier = Modifier.width(300.dp()).height(250.dp()).vertical_scroll(&s),
                content = || {
                    Spacer(Modifier.height(100.dp()));
                    WebView(remember_web_view_state_with_html_data("<p>hi</p>"), modifier = Modifier.size(300.dp()));
                    Spacer(Modifier.height(400.dp()));
                },
            );
            Box(Modifier.offset(200.dp(), 120.dp()).size_wh(60.dp(), 40.dp()));
        });
    }));
    let scroll = scroll.borrow().clone().expect("the scroll state");
    let scrolled_to = |to: i32| {
        let s = scroll.clone();
        CoroutineScope::new(rule.host().dispatcher()).launch(async move {
            s.scroll_to(to).await;
        });
        rule.wait_for_idle();
    };
    // (the box at 200..260, 120..160 of the window: the page's 20..60 from its top at 100; scrolled 150, its top at
    // -50, the page's 170..210; back, 20..60 again)
    scrolled_to(150);
    scrolled_to(0);
    let covered: Vec<String> = log_of(&log).into_iter().filter(|l| l.starts_with("covered")).collect();
    assert_eq!(covered, ["covered [200,20,260,60]", "covered [200,170,260,210]", "covered [200,20,260,60]"]);
    set_web_engine_factory(None);
}

fn web_view_takes_the_input_methods_text_where_the_page_edits() {
    let log: Log = Rc::default();
    let slot = install(&log);
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        WebView(remember_web_view_state_with_html_data("<input>"), modifier = Modifier.size_wh(100.dp(), 50.dp()));
    }));
    let events = made(&slot).events;
    // No editable part focused: no session (an input method's text goes nowhere).
    rule.host().mouse_button(Offset::new(10.0, 10.0), now(&rule), PointerButton::Primary, true);
    rule.host().mouse_button(Offset::new(10.0, 10.0), now(&rule) + 1_000_000, PointerButton::Primary, false);
    rule.wait_for_idle();
    assert!(!rule.host().text_input("x"));
    // The page's field takes the focus: the input method's commits, compositions and deletions are the page's.
    events.input_method(true, Some(IntRect::new(4, 5, 6, 20)));
    rule.wait_for_idle();
    log.borrow_mut().clear();
    assert!(rule.host().set_composing_text("ğı", 1));
    assert!(rule.host().text_input("ğıl"));
    assert!(
        rule.host()
            .send_edit_commands(&[kompoz_ui::text_input::EditCommand::DeleteSurroundingText { before: 1, after: 0 }])
    );
    assert_eq!(log_of(&log), ["compose ğı @4", "commit ğıl", "delete 1,0"]);
    // The field lets go of it: the session closes.
    events.input_method(false, None);
    rule.wait_for_idle();
    assert!(!rule.host().text_input("y"));
    set_web_engine_factory(None);
}

fn tap(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, kompoz_ui::input::PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.advance_frame();
}

fn keyboard(height: i32, animating: bool) -> kompoz_ui::platform::SystemInsets {
    let ime = kompoz_ui::platform::Insets { left: 0, top: 0, right: 0, bottom: height };
    kompoz_ui::platform::SystemInsets {
        ime,
        ime_animating: animating,
        ime_visible: height > 0,
        ime_animation_target: if animating { kompoz_ui::platform::Insets { bottom: 300, ..ime } } else { ime },
        ..Default::default()
    }
}

fn web_view_brings_what_its_page_asks_into_view_and_keeps_it_above_the_keyboard() {
    let log: Log = Rc::default();
    let slot = install(&log);
    let scroll: Rc<RefCell<Option<ScrollState>>> = Rc::default();
    let sc = scroll.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let state = remember_web_view_state_with_html_data("<input>");
            let s = remember_scroll_state();
            *sc.borrow_mut() = Some(s.clone());
            Column(
                modifier = Modifier.fill_max_size().ime_padding().vertical_scroll(&s),
                content = move || {
                    Spacer(Modifier.height(900.dp()));
                    WebView(state.clone(), modifier = Modifier.size_wh(400.dp(), 700.dp()).test_tag("sayfa"));
                    Spacer(Modifier.height(900.dp()));
                },
            );
        }),
        IntSize::new(400, 800),
    );
    let scroll = scroll.borrow().clone().unwrap();
    let events = made(&slot).events;
    let near = |v: i32, want: i32| (v - want).abs() <= 1;
    // The page asks to show a part of it (px; density 1 here): scrolled just into view.
    events.bring_into_view(Rect::new(10.0, 250.0, 12.0, 270.0));
    rule.wait_for_idle();
    assert!(near(scroll.value(), 900 + 270 - 800), "{}", scroll.value());
    // A field in it tapped: focused (KompozR's scrollable keeps the focused WebView in view as Compose's does: all
    // of it, here, as its viewport shrinks for the keyboard too), and the page asks for its caret as the keyboard
    // starts coming up, before the viewport is shorter.
    tap(&rule, Offset::new(100.0, 600.0));
    rule.wait_for_idle();
    rule.on_node_with_tag("sayfa").assert_is_focused();
    events.bring_into_view(Rect::new(10.0, 650.0, 12.0, 670.0));
    rule.wait_for_idle();
    rule.host().set_system_insets(keyboard(150, true));
    rule.wait_for_idle();
    // Up: the caret (900 + 650..670 in the column; the WebView taller than the 500 px left) above it.
    rule.host().set_system_insets(keyboard(300, false));
    rule.wait_for_idle();
    let v = scroll.value();
    assert!(v <= 1550 && 1570 <= v + 500, "{v}");
    // Down, and up again with the WebView no longer focused: nothing scrolls.
    rule.host().set_system_insets(keyboard(0, false));
    rule.wait_for_idle();
    rule.host().clear_focus(true);
    let s = scroll.clone();
    kompoz_coroutines::CoroutineScope::new(rule.host().dispatcher()).launch(async move {
        s.scroll_to(0).await;
    });
    rule.wait_for_idle();
    rule.host().set_system_insets(keyboard(300, false));
    rule.wait_for_idle();
    assert!(near(scroll.value(), 0), "{}", scroll.value());
    set_web_engine_factory(None);
}

/// A message's params (a @Serializable class's: its fields by name).
#[derive(Clone, Debug, Default, PartialEq, Saveable)]
struct GreetModel {
    message: String,
    #[saveable(default)]
    count: i32,
    #[saveable(default)]
    note: Option<String>,
    #[saveable(default)]
    scores: Vec<f64>,
}

struct GreetHandler;

impl IJsMessageHandler for GreetHandler {
    fn method_name(&self) -> String {
        "Greet".into()
    }
    fn handle(&self, message: JsMessage, navigator: Option<WebViewNavigator>, callback: Rc<dyn Fn(String)>) {
        let mut model: GreetModel = process_params(&message);
        model.message = format!("got {}", model.message);
        model.count += if navigator.is_some() { 10 } else { 1 };
        callback(data_to_json_string(&model));
    }
}

/// The interceptor: stops bad.example, sends old.example to new.example with a header.
#[derive(Default)]
struct Interceptor {
    asked: Cell<i32>,
}

impl RequestInterceptor for Interceptor {
    fn on_intercept_url_request(&self, request: WebRequest, _: WebViewNavigator) -> WebRequestInterceptResult {
        self.asked.set(self.asked.get() + 1);
        if request.url.starts_with("https://bad.example") {
            return WebRequestInterceptResult::Reject;
        }
        if request.url.starts_with("https://old.example") {
            let mut headers = BTreeMap::new();
            headers.insert("X-Kompoz".to_string(), "1".to_string());
            return WebRequestInterceptResult::Modify(WebRequest {
                url: "https://new.example".into(),
                headers,
                ..WebRequest::default()
            });
        }
        WebRequestInterceptResult::Allow
    }
}

fn web_view_js_bridge_console_and_request_interceptor() {
    let log: Log = Rc::default();
    let slot = install(&log);
    let interceptor = Rc::new(Interceptor::default());
    let logs: Log = Rc::default();
    let bridge: Rc<RefCell<Option<WebViewJsBridge>>> = Rc::default();
    let (i, l, b) = (interceptor.clone(), logs.clone(), bridge.clone());
    let _rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_web_view_state("https://kotlinlang.org");
        let navigator =
            remember_web_view_navigator(request_interceptor = Some(i.clone() as Rc<dyn RequestInterceptor>));
        let js = remember_web_view_js_bridge(navigator = Some(navigator.clone()));
        *b.borrow_mut() = Some(js.clone());
        let l = l.clone();
        WebView(
            state,
            modifier = Modifier.size_wh(200.dp(), 100.dp()),
            navigator = navigator,
            web_view_js_bridge = Some(js),
            console_bridge = Some(ConsoleBridge::new(move |payload| l.borrow_mut().push(payload))),
        );
    }));
    let bridge = bridge.borrow().clone().unwrap();
    let events = made(&slot).events;
    // Told before the page loads: the bridge's name, the console, the interceptor.
    assert_eq!(log.borrow()[..4], ["bridge kmpJsBridge", "console on", "intercept on", "settings js=on"]);
    // A call from the page: to its handler, the params as the model, the answer to the page's callback.
    bridge.register(GreetHandler);
    log.borrow_mut().clear();
    events.js_message(
        r#"{"methodName":"Greet","params":"{\"message\":\"hi\",\"count\":2,\"note\":null,\"scores\":[1.5,2]}","callbackId":3}"#,
    );
    assert_eq!(
        log_of(&log),
        [
            r#"js window.kmpJsBridge.onCallback(3, "{\"message\":\"got hi\",\"count\":12,\"note\":null,\"scores\":[1.5,2.0]}")"#
        ]
    );
    // None for the method, or no callback asked: nothing; unregistered: not handled.
    events.js_message(r#"{"methodName":"Other","params":"{}","callbackId":4}"#);
    events.js_message(r#"{"methodName":"Greet","params":"{\"message\":\"x\"}","callbackId":-1}"#);
    bridge.unregister(GreetHandler);
    events.js_message(r#"{"methodName":"Greet","params":"{\"message\":\"y\"}","callbackId":5}"#);
    assert_eq!(log.borrow().len(), 1);
    // JSON as kotlinx.serialization's: a key the class hasn't is an error; one it lacks keeps its default.
    let wrong = JsMessage { params: r#"{"message":"a","age":3}"#.into(), ..JsMessage::default() };
    assert!(try_process_params::<GreetModel>(&wrong).is_err());
    let lacking: GreetModel =
        process_params(&JsMessage { params: r#"{"message":"ç\"\\ 😀"}"#.into(), ..JsMessage::default() });
    assert!(lacking.message == "ç\"\\ 😀" && lacking.count == 0 && lacking.note.is_none());
    // The console: as the platforms' console bridge gives it.
    events.console("warn", "dikkat", Some("https://kotlinlang.org/js/app.js".into()), 12);
    let logs = log_of(&logs);
    assert_eq!(logs.len(), 1);
    assert!(logs[0].starts_with(
        r#"{"emoji":"⚠","type":"normal","level":"warn","content":"dikkat","cause":"warning","lineNumber":12,"fileName":"app.js","filePath":"https://kotlinlang.org/js/app.js","timestamp":""#
    ));
    assert!(logs[0].ends_with("Z\"}") && logs[0].len() == logs[0].find("\"timestamp\":\"").unwrap() + 13 + 24 + 2);
    // Navigations: allowed, rejected, or another loaded instead (the engine told not to ask of that one).
    let decided: Rc<RefCell<Vec<bool>>> = Rc::default();
    log.borrow_mut().clear();
    for url in ["https://kotlinlang.org/docs", "https://bad.example/x", "https://old.example/"] {
        let d = decided.clone();
        // (decided from another thread's view: the decision itself is Send)
        let (tx, rx) = std::sync::mpsc::channel::<bool>();
        events.navigation(WebRequest { url: url.into(), is_for_main_frame: true, ..WebRequest::default() }, move |a| {
            let _ = tx.send(a);
        });
        d.borrow_mut().push(rx.recv().expect("decided"));
    }
    assert!(*decided.borrow() == [true, false, false] && interceptor.asked.get() == 3);
    assert_eq!(log_of(&log), ["skip next", "stop", "url https://new.example +headers"]);
    set_web_engine_factory(None);
}

/// A platform's cookie store of the test's: a list.
#[derive(Default)]
struct FakeCookieStore {
    cookies: RefCell<Vec<(String, Cookie)>>,
}

impl WebCookieStore for FakeCookieStore {
    fn set(&self, url: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>) {
        self.cookies.borrow_mut().push((url.to_string(), cookie.clone()));
        done();
    }
    fn get(&self, url: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>) {
        done(self.cookies.borrow().iter().filter(|(u, _)| u == url).map(|(_, c)| c.clone()).collect());
    }
    fn remove_all(&self, done: Box<dyn FnOnce() + Send>) {
        self.cookies.borrow_mut().clear();
        done();
    }
    fn remove(&self, url: &str, done: Box<dyn FnOnce() + Send>) {
        self.cookies.borrow_mut().retain(|(u, _)| u != url);
        done();
    }
}

fn web_view_cookies_in_a_coroutine() {
    set_web_cookie_store(Some(Rc::new(FakeCookieStore::default())));
    let scope: Rc<RefCell<Option<CoroutineScope>>> = Rc::default();
    let state: Rc<RefCell<Option<WebViewState>>> = Rc::default();
    let (sc, st) = (scope.clone(), state.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        *sc.borrow_mut() = Some(remember_coroutine_scope());
        *st.borrow_mut() = Some(remember_web_view_state("https://kotlinlang.org"));
    }));
    let seen: Rc<RefCell<Vec<String>>> = Rc::default();
    let cookies = state.borrow().as_ref().unwrap().cookie_manager();
    let s = seen.clone();
    scope.borrow().as_ref().unwrap().launch(async move {
        let a = Cookie {
            domain: Some("kotlinlang.org".into()),
            expires_date: Some(1_896_863_778),
            ..Cookie::new("a", "1")
        };
        cookies.set_cookie("https://kotlinlang.org", a).await;
        cookies.set_cookie("https://kotlinlang.org", Cookie { is_secure: Some(true), ..Cookie::new("b", "2") }).await;
        cookies.set_cookie("https://example.com", Cookie::new("c", "3")).await;
        for c in cookies.get_cookies("https://kotlinlang.org").await {
            s.borrow_mut().push(c.to_string());
        }
        cookies.remove_cookies("https://kotlinlang.org").await;
        let left = cookies.get_cookies("https://kotlinlang.org").await.len();
        s.borrow_mut().push(left.to_string());
        cookies.remove_all_cookies().await;
        let left = cookies.get_cookies("https://example.com").await.len();
        s.borrow_mut().push(left.to_string());
    });
    rule.wait_for_idle();
    assert_eq!(
        *seen.borrow(),
        ["a=1; Domain=kotlinlang.org; Expires=Sat, 09 Feb 2030 10:36:18 GMT", "b=2; Secure", "0", "0"]
    );
    set_web_cookie_store(None);
}

/// Whether a saved value has, somewhere in it, the library's saved state: its bundle, title, URL and scroll.
fn has_saved_state(v: &SavedValue) -> bool {
    if let Some(m) = v.as_map() {
        if let Some(b) = m.get("bundle").and_then(SavedValue::as_str) {
            return b == "AQIDBA=="
                && v.get("pagetitle").as_str() == Some("Kotlin")
                && v.get("lastloaded").as_str() == Some("https://kotlinlang.org/")
                && v.get("scrollOffset").as_list().is_some_and(|l| l.len() == 2 && l[1].as_int() == Some(40));
        }
        return m.values().any(has_saved_state);
    }
    v.as_list().is_some_and(|l| l.iter().any(has_saved_state))
}

struct Run {
    made: MutableState<bool>,
    shown: MutableState<bool>,
    state: Rc<RefCell<Option<WebViewState>>>,
    navigator: Rc<RefCell<Option<WebViewNavigator>>>,
}

impl Run {
    fn new() -> Run {
        Run {
            made: mutable_state_of(false),
            shown: mutable_state_of(true),
            state: Rc::default(),
            navigator: Rc::default(),
        }
    }
    fn app(&self) -> impl Fn() + 'static {
        let (made, shown, st, nav) =
            (self.made.clone(), self.shown.clone(), self.state.clone(), self.navigator.clone());
        kompozable_lambda!(move || {
            if !made.get() {
                return; // (made after the state came back, as on Android)
            }
            let s = remember_saveable_web_view_state("https://kotlinlang.org");
            *st.borrow_mut() = Some(s.clone());
            let n = remember_web_view_navigator();
            *nav.borrow_mut() = Some(n.clone());
            if shown.get() {
                WebView(s, modifier = Modifier.size_wh(200.dp(), 100.dp()), navigator = n);
            }
        })
    }
    fn state(&self) -> WebViewState {
        self.state.borrow().clone().unwrap()
    }
}

fn web_view_saveable_state_shows_its_page_again() {
    let log: Log = Rc::default();
    let slot = install(&log);
    let bytes = {
        let r = Run::new();
        let rule = KompozTestRule::with_viewport(r.app(), IntSize::new(400, 800));
        r.made.set(true);
        rule.wait_for_idle();
        // NavigatorOnly: nothing loads but what the navigator is told.
        assert!(r.state().view_state().is_none() && !log.borrow().iter().any(|l| l.starts_with("url ")));
        r.navigator.borrow().as_ref().unwrap().load_url("https://kotlinlang.org");
        let m = made(&slot);
        m.events.title_changed("Kotlin");
        m.events.url_changed("https://kotlinlang.org/");
        *m.session.borrow_mut() = Some(vec![1, 2, 3, 4]);
        m.scrolled.set((0, 40));
        rule.wait_for_idle();
        // Saved as the library's saver saves it: its WebView's session now, the scroll, the title and URL.
        let bytes = rule.host().save_state();
        let saved = SavedValue::decode(&bytes).expect("a saved state");
        assert!(has_saved_state(&saved), "{saved:?}");
        bytes
    };
    // The app made again: the WebView shows the session again (its scroll with it), the title and URL back.
    log.borrow_mut().clear();
    let r = Run::new();
    let rule = KompozTestRule::with_viewport(r.app(), IntSize::new(400, 800));
    rule.host().restore_state(&bytes);
    r.made.set(true);
    rule.wait_for_idle();
    assert!(log.borrow().iter().any(|l| l == "restore 4 bytes at 0,40"), "{:?}", log.borrow());
    let state = r.state();
    assert_eq!(state.page_title().as_deref(), Some("Kotlin"));
    assert_eq!(state.last_loaded_url().as_deref(), Some("https://kotlinlang.org/"));
    assert_eq!(state.view_state().map(|b| b.data), Some(vec![1, 2, 3, 4]));
    // Hidden and shown again: what its WebView was when it went.
    let m = made(&slot);
    *m.session.borrow_mut() = Some(vec![9, 9]);
    m.scrolled.set((5, 6));
    r.shown.set(false);
    rule.wait_for_idle();
    assert!(state.view_state().map(|b| b.data) == Some(vec![9, 9]) && state.scroll_offset() == (5, 6));
    log.borrow_mut().clear();
    r.shown.set(true);
    rule.wait_for_idle();
    assert!(log.borrow().iter().any(|l| l == "restore 2 bytes at 5,6"), "{:?}", log.borrow());
    set_web_engine_factory(None);
}

fn web_view_without_an_engine_says_pages_cant_be_shown() {
    set_web_engine_factory(None);
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        WebView(remember_web_view_state("https://kotlinlang.org"), modifier = Modifier.size_wh(200.dp(), 100.dp()));
    }));
    rule.on_node_with_text("Web pages can't be shown here").assert_is_displayed();
}

fn json_as_kotlinx_serialization_writes_it() {
    // Values parsed and written back as they were (numbers as written, escapes, surrogate pairs).
    let v = JsonValue::parse(r#" {"a": [1, 2.5, -3e2, true, null], "b": "ç😀\n", "c": {}} "#).unwrap();
    assert_eq!(v.to_string(), "{\"a\":[1,2.5,-3e2,true,null],\"b\":\"ç😀\\n\",\"c\":{}}");
    assert!(JsonValue::parse("{\"a\":1} x").is_err() && JsonValue::parse("[1,").is_err());
    // A class written in its fields' order, doubles as Kotlin writes them, read back.
    let model = GreetModel { message: "a\"b".into(), count: 3, note: Some("n".into()), scores: vec![1.0, 0.25] };
    let json = data_to_json_string(&model);
    assert_eq!(json, r#"{"message":"a\"b","count":3,"note":"n","scores":[1.0,0.25]}"#);
    assert_eq!(decode_from_string::<GreetModel>(&json).unwrap(), model);
    // A number that isn't of its type's is an error, as a string where a number is.
    assert!(decode_from_string::<GreetModel>(r#"{"message":"a","count":1.5}"#).is_err());
    assert!(decode_from_string::<GreetModel>(r#"{"message":"a","count":"1"}"#).is_err());
    // Cookies as Set-Cookie lines.
    let c = Cookie {
        path: Some("/".into()),
        max_age: Some(60),
        is_http_only: Some(true),
        same_site: Some(HTTPCookieSameSitePolicy::LAX),
        ..Cookie::new("k", "v")
    };
    assert_eq!(c.to_string(), "k=v; Path=/; Max-Age=60; HttpOnly; SameSite=Lax");
    assert_eq!(http_date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        (
            "web_view_loads_what_its_state_says_and_its_navigator_moves_it",
            web_view_loads_what_its_state_says_and_its_navigator_moves_it,
        ),
        ("web_view_draws_its_frames_and_takes_input", web_view_draws_its_frames_and_takes_input),
        ("web_view_press_beside_it_goes_to_what_is_under_it", web_view_press_beside_it_goes_to_what_is_under_it),
        ("web_view_hover_cursor_and_what_covers_an_overlay", web_view_hover_cursor_and_what_covers_an_overlay),
        ("web_view_overlay_covered_part_moves_as_it_scrolls", web_view_overlay_covered_part_moves_as_it_scrolls),
        (
            "web_view_overlay_pressed_in_its_own_view_takes_the_focus",
            web_view_overlay_pressed_in_its_own_view_takes_the_focus,
        ),
        (
            "web_view_brings_what_its_page_asks_into_view_and_keeps_it_above_the_keyboard",
            web_view_brings_what_its_page_asks_into_view_and_keeps_it_above_the_keyboard,
        ),
        ("web_view_js_bridge_console_and_request_interceptor", web_view_js_bridge_console_and_request_interceptor),
        (
            "web_view_takes_the_input_methods_text_where_the_page_edits",
            web_view_takes_the_input_methods_text_where_the_page_edits,
        ),
        ("web_view_cookies_in_a_coroutine", web_view_cookies_in_a_coroutine),
        ("web_view_saveable_state_shows_its_page_again", web_view_saveable_state_shows_its_page_again),
        ("web_view_without_an_engine_says_pages_cant_be_shown", web_view_without_an_engine_says_pages_cant_be_shown),
        ("json_as_kotlinx_serialization_writes_it", json_as_kotlinx_serialization_writes_it),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        if std::panic::catch_unwind(test).is_err() {
            failed.push(*name);
            println!("FAILED {name}");
        } else {
            println!("ok     {name}");
        }
    }
    println!("\n{} failed", failed.len());
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
