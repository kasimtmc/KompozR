//! The WebView's engine on the web: an `<iframe>` laid over the canvas where the WebView is (compose-webview-
//! multiplatform's wasm target's way), placed and cut to the WebView's shown part as it moves, and cut where the app
//! draws over it (a `clip-path` of the parts left: what the app draws there shows, and has the mouse there); cut to
//! rectangles (no rounded clip, no transform).
//!
//! Its input is the browser's: the mouse's moves, hover and cursor over the iframe are the page's own (the browser
//! shows the cursor the page's CSS asks for over it, which the canvas's doesn't change), so nothing is forwarded
//! and no cursor is told. A press on the page (the iframe taking the keyboard) is told the WebView, which takes the
//! focus as on any press (`EngineEvents::pressed`).
//!
//! The history is the engine's own list (webview.js's `entries`), which the navigator's back and forward go through,
//! and the tab's session history never has an entry of the iframe's — so the browser's back button stays the app's,
//! and the page's history and the navigator agree: every load goes in with `location.replace` (a URL; HTML given as
//! data as a blob of the app's origin, at its base URL by a `<base>`, told at its history URL, else its base URL,
//! else `about:blank`, as Android tells `loadDataWithBaseURL`'s), a post (`postUrl`, a page's form) as a form
//! submitted into a fresh iframe (whose first navigation replaces its blank page). A page of the app's own origin
//! has its history taken over by a script (webview.js's `frameHistoryScript`): its links, forms and scripts' navigations
//! come to the engine — asked of the interceptor, as the main frame's navigations are elsewhere — to be loaded so;
//! its `pushState` and fragments are the list's entries of its document (gone back to in place, `popstate` told);
//! its `history.back()` is the list's. The saved state is the list (its pages' URLs, or their HTML) and the page's
//! scroll.
//!
//! The browser keeps a page of another origin to itself: no script runs in it (`evaluate_java_script`'s result is
//! empty, the JS bridge and the console aren't there), its title and its URL as it navigates within itself aren't
//! told, its navigations aren't intercepted (and each is an entry of the tab's history, beyond the engine's
//! reach), its cookies are its own. Headers can't be given to a URL; no request of a page's (an image, a script, a
//! fetch) is intercepted — compose-webview-multiplatform's web target intercepts none either; cookies are the app's
//! origin's (`document.cookie`).
//!
//! What the iframe tells comes back as the page's records (webview.js's `webview` records, handed here by the
//! platform's loop: kompoz_platform::backend::web's record handlers). Its JavaScript is webview.js beside this file
//! (the crate's `package.metadata.kompoz.web`).

mod sys;

use crate::engine::{
    EngineContext, EngineEvents, PointerKind, WebCookieStore, WebEngine, set_web_cookie_store, set_web_engine_factory,
};
use crate::overlay::{
    PageMessage, Session, bridge_script, console_script, cookie_header, covered_option, page_message, shown_parts,
};
use crate::{Cookie, LoadingState, WebContent, WebRequest, WebSettings};
use kompoz_graphics::IntRect;
use kompoz_ui::input::{KeyEvent, KeyModifiers};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

kompoz_runtime::tls::thread_local! {
    /// The engines' reports, by their iframes' ids.
    static FRAMES: RefCell<HashMap<u32, Frame>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

/// What a frame's records go to.
struct Frame {
    events: EngineEvents,
    intercepting: Rc<Cell<bool>>,
}

/// The web's WebView engine and cookie store, set as the platform starts (the library's start hook), and the
/// iframes' records taken.
pub(crate) fn start() {
    kompoz_platform::backend::web::on_record("webview", webview_record);
    set_web_engine_factory(Some(Rc::new(|events: EngineEvents, _: &EngineContext| {
        FrameEngine::new(events).map(|e| Box::new(e) as Box<dyn WebEngine>)
    })));
    set_web_cookie_store(Some(Rc::new(OriginCookies)));
}

/// A `webview` record (the iframe's id, what, its fields), to its engine.
fn webview_record(fields: &[String]) {
    let (Some(Ok(id)), Some(what)) = (fields.first().map(|id| id.parse::<u32>()), fields.get(1)) else { return };
    record(id, what, &fields[2..]);
}

/// A record of the iframe `id`'s (`what` and its fields), to its engine.
fn record(id: u32, what: &str, fields: &[String]) {
    let Some((events, intercepting)) =
        FRAMES.with(|f| f.borrow().get(&id).map(|f| (f.events.clone(), f.intercepting.clone())))
    else {
        return;
    };
    let field = |i: usize| fields.get(i).map(String::as_str).unwrap_or("");
    match what {
        "loading" => events.loading(LoadingState::Loading { progress: 0.0 }),
        "loaded" => {
            events.url_changed(field(0));
            // (a page of another origin's title isn't told)
            if field(2) == "1" {
                events.title_changed(field(1));
            }
            events.history_changed(field(3) == "1", field(4) == "1");
            events.loading(LoadingState::Finished);
        }
        // (a same-origin page's title as it changes it)
        "title" => events.title_changed(field(0)),
        // (its page pressed — the iframe took the keyboard —: the WebView takes the focus, as on a press of its own)
        "pressed" => events.pressed(),
        "message" => match page_message(field(0)) {
            Some(PageMessage::Bridge(json)) => events.js_message(json),
            Some(PageMessage::Console { level, content, source_id, line_number }) => {
                events.console(level, content, source_id, line_number)
            }
            // (the browser shows the iframe's own cursor: its scripts don't post one)
            Some(PageMessage::Scroll(..) | PageMessage::Cursor(..)) | None => {}
        },
        "result" => {
            if let Ok(callback) = field(0).parse::<u64>() {
                events.js_result(callback, field(1));
            }
        }
        "navigate" => {
            // (a navigation of the page's own, held back by its history script: loaded if the interceptor lets it
            // go — fields: its URL, its number, its method)
            let (url, number) = (field(0).to_string(), field(1).to_string());
            if !intercepting.get() {
                sys::frame_load(id, 3, &number, "");
                return;
            }
            let method = if field(2).is_empty() { "GET" } else { field(2) };
            let request =
                WebRequest { url, is_for_main_frame: true, method: method.to_string(), ..WebRequest::default() };
            events.navigation(request, move |allow| {
                if allow {
                    sys::frame_load(id, 3, &number, "");
                }
            });
        }
        _ => {}
    }
}

/// A WebView's page in an iframe.
struct FrameEngine {
    id: u32,
    density: f32,
    place: (f32, f32),
    size: (i32, i32),
    visible: Option<IntRect>,
    /// What the app draws over the page (px from its top left), and what the iframe was last told shows of it.
    covered: Vec<IntRect>,
    shown: Option<String>,
    intercepting: Rc<Cell<bool>>,
}

impl FrameEngine {
    fn new(events: EngineEvents) -> Option<FrameEngine> {
        let id = NEXT.with(|n| {
            let id = n.get();
            n.set(id + 1);
            id
        });
        if !sys::frame_new(id) {
            return None;
        }
        let intercepting = Rc::new(Cell::new(false));
        FRAMES.with(|f| f.borrow_mut().insert(id, Frame { events, intercepting: intercepting.clone() }));
        Some(FrameEngine {
            id,
            density: 1.0,
            place: (0.0, 0.0),
            size: (0, 0),
            visible: None,
            covered: Vec::new(),
            shown: None,
            intercepting,
        })
    }

    /// The iframe placed as the WebView is now, cut to what the app doesn't draw over.
    fn update(&mut self) {
        let (x, y) = self.place;
        let (w, h) = self.size;
        let visible = self.visible.map(|r| (r.left as f64, r.top as f64, r.right as f64, r.bottom as f64));
        sys::frame_set(self.id, (x as f64, y as f64, w as f64, h as f64), visible.filter(|_| w > 0 && h > 0));
        // (its parts from the shown part's top left, where the iframe's box starts; told as they change)
        let parts = self.visible.and_then(|v| shown_parts(v, &self.covered));
        let shown = covered_option(parts.as_deref());
        if self.shown.as_ref() != Some(&shown) {
            sys::frame_option(self.id, "covered", &shown);
            self.shown = Some(shown);
        }
    }
}

impl Drop for FrameEngine {
    fn drop(&mut self) {
        FRAMES.with(|f| f.borrow_mut().remove(&self.id));
        sys::frame_drop(self.id);
    }
}

impl WebEngine for FrameEngine {
    fn resize(&mut self, width_px: i32, height_px: i32, scale: f32) {
        self.size = (width_px, height_px);
        self.density = scale;
        self.update();
    }
    fn place(&mut self, x_px: f32, y_px: f32) {
        self.place = (x_px, y_px);
        self.update();
    }
    fn set_visible_rect(&mut self, visible: Option<IntRect>) {
        self.visible = visible;
        self.update();
    }
    fn set_covered(&mut self, covered: &[IntRect]) {
        self.covered = covered.to_vec();
        self.update();
    }
    fn load(&mut self, content: &WebContent) {
        match content {
            // (a URL's headers can't be given: an iframe's request is the browser's)
            WebContent::Url { url, .. } => sys::frame_load(self.id, 0, url, ""),
            WebContent::Data { data, base_url, encoding: _, mime_type, history_url } => {
                // (no encoding to give: the HTML is text here, the blob's UTF-8)
                let lines = [base_url, history_url, mime_type].map(|v| v.as_deref().unwrap_or("").replace('\n', ""));
                sys::frame_load(self.id, 1, data, &lines.join("\n"));
            }
            // (the app's files, either kind, are the page's: relative to it, as its assets are served)
            WebContent::File { file_name, .. } => self.load(&WebContent::url(file_name.clone())),
            WebContent::Post { url, post_data } => {
                sys::frame_load(self.id, 2, url, &String::from_utf8_lossy(post_data));
            }
            WebContent::NavigatorOnly => {}
        }
    }
    fn go_back(&mut self) {
        sys::frame_go(self.id, 0);
    }
    fn go_forward(&mut self) {
        sys::frame_go(self.id, 1);
    }
    fn reload(&mut self) {
        sys::frame_go(self.id, 2);
    }
    fn stop_loading(&mut self) {
        sys::frame_go(self.id, 3);
    }
    fn evaluate_javascript(&mut self, script: &str, callback: Option<u64>) {
        sys::frame_eval(self.id, script, callback.map_or(0, |c| c as u32));
    }
    fn apply_settings(&mut self, settings: &WebSettings) {
        let w = &settings.wasm_JS_web_settings;
        let mut lines = Vec::new();
        let color = w.background_color.unwrap_or(settings.background_color).in_srgb();
        lines.push(format!(
            "background=rgba({},{},{},{})",
            (color.red() * 255.0).round(),
            (color.green() * 255.0).round(),
            (color.blue() * 255.0).round(),
            color.alpha()
        ));
        if w.show_border {
            lines.push(format!("border={}", percent(&w.border_style)));
        }
        // (scripts off: a sandbox without allow-scripts, as the page can be told nothing else)
        if w.enable_sandbox || !settings.is_java_script_enabled {
            let permissions = if settings.is_java_script_enabled {
                w.sandbox_permissions.clone()
            } else {
                w.sandbox_permissions.split_whitespace().filter(|p| *p != "allow-scripts").collect::<Vec<_>>().join(" ")
            };
            lines.push(format!("sandbox={}", percent(&permissions)));
        }
        if w.allow_fullscreen {
            lines.push("fullscreen=1".into());
        }
        // (`enableConsoleLogging`: the engine's work told in the browser's console)
        if w.enable_console_logging {
            lines.push("debug=1".into());
        }
        if let Some(style) = &w.custom_container_style {
            lines.push(format!("style={}", percent(style)));
        }
        sys::frame_option(self.id, "settings", &lines.join("\n"));
    }
    /// (An overlay: the page has the browser's own pointer — its hover and cursor too —, keys and focus.)
    fn pointer(&mut self, _: PointerKind, _: f32, _: f32, _: i32, _: KeyModifiers, _: i32) {}
    fn scroll(&mut self, _: f32, _: f32, _: f32, _: f32, _: KeyModifiers) {}
    fn key(&mut self, _: &KeyEvent) {}
    fn focus(&mut self, focused: bool) {
        sys::frame_go(self.id, if focused { 4 } else { 5 });
    }
    fn set_js_bridge(&mut self, name: &str) {
        let post = format!("window.parent.kompozFrame{}", self.id);
        let script = if name.is_empty() { String::new() } else { bridge_script(name, &post) };
        sys::frame_option(self.id, "bridge", &script);
    }
    fn set_console_capture(&mut self, capture: bool) {
        let post = format!("window.parent.kompozFrame{}", self.id);
        sys::frame_option(self.id, "console", &if capture { console_script(&post) } else { String::new() });
    }
    /// (The page's own navigations come to the engine whatever this says — its history script holds them back so
    /// that they add nothing to the tab's history —: asked of the interceptor while it is set.)
    fn set_intercepting(&mut self, intercepting: bool) {
        self.intercepting.set(intercepting);
    }
    /// (The interceptor is asked only of the page's own navigations, never of the engine's loads.)
    fn skip_next_decision(&mut self) {}
    /// The engine's list: its pages' URLs (or their HTML), the current one's place.
    fn save_state(&mut self) -> Option<Vec<u8>> {
        let state = sys::frame_state(self.id);
        (!state.is_empty()).then(|| Session::Engine(state.into_bytes()).encode())
    }
    fn scroll_offset(&mut self) -> (i32, i32) {
        sys::frame_scroll(self.id)
    }
    fn restore_state(&mut self, session: &[u8], scroll: (i32, i32)) {
        if let Some(Session::Engine(state)) = Session::decode(session) {
            sys::frame_load(self.id, 4, &String::from_utf8_lossy(&state), &format!("{},{}", scroll.0, scroll.1));
        }
    }
    fn is_overlay(&self) -> bool {
        true
    }
}

/// `s` percent-encoded (a settings line's value).
fn percent(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~ ".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out.replace(' ', "%20")
}

/// The WebViews' cookies on the web: the app's origin's (`document.cookie`), which its pages share; another
/// origin's are its own.
struct OriginCookies;

impl WebCookieStore for OriginCookies {
    fn set(&self, _: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>) {
        sys::cookie_set(&cookie.to_string());
        done();
    }
    fn get(&self, _: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>) {
        done(cookie_header(&sys::cookies()));
    }
    fn remove_all(&self, done: Box<dyn FnOnce() + Send>) {
        for c in cookie_header(&sys::cookies()) {
            sys::cookie_set(&format!("{}=; Max-Age=0; Path=/", c.name));
        }
        done();
    }
    fn remove(&self, url: &str, done: Box<dyn FnOnce() + Send>) {
        // (the origin's cookies are the only ones the page reads: removed for the URL's path)
        let path = url.split_once("://").and_then(|(_, rest)| rest.find('/').map(|i| &rest[i..])).unwrap_or("/");
        for c in cookie_header(&sys::cookies()) {
            sys::cookie_set(&format!("{}=; Max-Age=0; Path={}", c.name, path));
            sys::cookie_set(&format!("{}=; Max-Age=0; Path=/", c.name));
        }
        done();
    }
}
