//! What a platform's page engine is to a WebView (C++ Kompoz's `detail::WebEngine`): it loads what it is told,
//! shows the page — drawing it into frames the WebView draws as any other content (Linux's WPE WebKit, Android's
//! android.webkit.WebView, Windows' WebView2), or laying its own view over the window where the WebView is (macOS's
//! WKWebView, the web's `<iframe>`: cut to the part that shows, less what the app draws over it — [`visible_parts`]
//! —, never turned) — and reports how loading goes through its [`EngineEvents`]; the WebView gives it its size and
//! place, what covers it and the user's input.
//!
//! An engine is made and used on the UI thread; it may work on threads of its own (WPE's web thread) and report
//! from any of them: [`EngineEvents`] is `Send`, what it is told reaches the WebView on the UI thread (at once when
//! it is told there and the WebView isn't in the middle of something, else at the next turn of the UI thread's
//! dispatcher).
//!
//! The platform sets its engine maker as it starts ([`set_web_engine_factory`]: kompoz-platform's, one per
//! platform) and its cookie store ([`set_web_cookie_store`]); a test sets its own. Without a maker, a WebView says
//! pages can't be shown here (`Strings::web_view_unavailable`).

use crate::types::{Cookie, KLogSeverity, LoadingState, WebContent, WebRequest, WebSettings, WebViewError};
use kompoz_graphics::{IntRect, Rect};
use kompoz_ui::input::{KeyEvent, KeyModifiers};
use kompoz_ui::platform::{NativeWindow, PointerIcon};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::Waker;

kompoz_runtime::tls::thread_local! {
    /// What the WebViews tell of their work from this level up (`WebSettings.logSeverity`, KLogger's).
    pub(crate) static MIN_SEVERITY: Cell<KLogSeverity> = const { Cell::new(KLogSeverity::Info) };
}

/// Tells of a WebView's work (to stderr, "kompoz: webview: …") at `severity`, when its settings say to (the last
/// settings a WebView took: `WebSettings.log_severity`). An engine tells of its own through it too (on the UI
/// thread), at the same level: what the platform's engine reports, before it becomes the WebView's.
pub fn log(severity: KLogSeverity, what: impl FnOnce() -> String) {
    if severity >= MIN_SEVERITY.with(Cell::get) {
        eprintln!("kompoz: webview: {}", what());
    }
}

/// A frame of the page: RGBA rows of `width * 4` bytes, top row first — premultiplied, or, `kept`, already as the
/// WebView's image keeps them ([`WebFrame::kept`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebFrame {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
    /// The pixels are as the WebView's image keeps them (straight, as an Argb8888 bitmap with alpha keeps what is
    /// drawn into it): the UI thread takes them as they are.
    pub kept: bool,
}

impl WebFrame {
    /// A frame of premultiplied pixels.
    pub fn premultiplied(width: i32, height: i32, rgba: Vec<u8>) -> WebFrame {
        WebFrame { width, height, rgba, kept: false }
    }

    /// Its pixels made as the WebView's image keeps them, where it is (an engine whose frames come on a thread of
    /// its own calls it there: the per-pixel work off the UI thread, which only takes them then). The same pixels
    /// the WebView would keep of it.
    pub fn kept(self) -> WebFrame {
        if self.kept {
            return self;
        }
        let rgba = kompoz_graphics::ImageBitmap::kept_argb8888(&self.rgba, true);
        WebFrame { rgba, kept: true, ..self }
    }
}

/// A pointer event's kind, as an engine is told it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerKind {
    Press,
    Release,
    Move,
    Enter,
    Leave,
}

/// What an engine reports (C++'s `WebEngine::Events`), reaching the WebView on the UI thread.
pub enum EngineEvent {
    /// A new frame (a drawing engine's).
    Frame(WebFrame),
    /// How loading goes.
    Loading(LoadingState),
    /// The page's URL now.
    UrlChanged(String),
    /// The page's title now.
    TitleChanged(String),
    /// Whether the history goes back and forward from here.
    HistoryChanged { can_go_back: bool, can_go_forward: bool },
    /// A load failed.
    Error(WebViewError),
    /// The page's message to the JS bridge (JSON: `{methodName, params, callbackId}`).
    JsMessage(String),
    /// What a script [`WebEngine::evaluate_javascript`] ran with callback `id` gave (JSON; empty if it threw).
    JsResult { id: u64, result: String },
    /// A message of the page's console (`level`: log, info, warn, error, debug).
    Console { level: String, content: String, source_id: Option<String>, line_number: i32 },
    /// A navigation to decide on (when intercepting): `decide(true)` lets it go, `decide(false)` stops it. Decided
    /// on the UI thread: at once when the event is told there (Android's `shouldOverrideUrlLoading` answers
    /// synchronously), else when the WebView gets to it.
    Navigation { request: WebRequest, decide: Box<dyn FnOnce(bool) + Send> },
    /// Whether an editable part of the page has the focus, for an engine that takes text from KompozR's input method
    /// (WPE WebKit's): the WebView opens a text input session while it does, `area` the caret's (px in the page).
    InputMethod { active: bool, area: Option<IntRect> },
    /// A part of the page to show (px from its top left): the caret of the field typed in, as the keyboard comes
    /// up (Android's `requestChildRectangleOnScreen`): the scrollables around the WebView bring it into view, and
    /// again as the keyboard settles while the WebView has the focus.
    BringIntoView(Rect),
    /// The mouse pointer's look the page asks for where the pointer is (its CSS `cursor`): the WebView's
    /// `pointer_hover_icon`.
    Cursor(PointerIcon),
    /// The user pressed the page in a view of the engine's own over the window (an overlay engine's: the web's
    /// iframe, macOS's WKWebView), which the press reached without the app: the WebView takes the focus, as it does
    /// on every press it is told itself — so that the field the app had focused lets the keyboard go.
    Pressed,
}

impl std::fmt::Debug for EngineEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineEvent::Frame(frame) => write!(f, "Frame({}x{})", frame.width, frame.height),
            EngineEvent::Loading(s) => write!(f, "Loading({s:?})"),
            EngineEvent::UrlChanged(u) => write!(f, "UrlChanged({u})"),
            EngineEvent::TitleChanged(t) => write!(f, "TitleChanged({t})"),
            EngineEvent::HistoryChanged { can_go_back, can_go_forward } => {
                write!(f, "HistoryChanged({can_go_back}, {can_go_forward})")
            }
            EngineEvent::Error(e) => write!(f, "Error({e:?})"),
            EngineEvent::JsMessage(m) => write!(f, "JsMessage({m})"),
            EngineEvent::JsResult { id, result } => write!(f, "JsResult({id}, {result})"),
            EngineEvent::Console { level, content, .. } => write!(f, "Console({level}, {content})"),
            EngineEvent::Navigation { request, .. } => write!(f, "Navigation({})", request.url),
            EngineEvent::InputMethod { active, area } => write!(f, "InputMethod({active}, {area:?})"),
            EngineEvent::BringIntoView(r) => write!(f, "BringIntoView({r:?})"),
            EngineEvent::Cursor(icon) => write!(f, "Cursor({icon:?})"),
            EngineEvent::Pressed => write!(f, "Pressed"),
        }
    }
}

/// What handles an engine's events on the UI thread (the WebView's).
pub(crate) type EventHandler = Rc<dyn Fn(EngineEvent)>;

kompoz_runtime::tls::thread_local! {
    /// The WebViews' event handlers on this thread (the UI thread's), by their engines' sinks' ids.
    static HANDLERS: RefCell<HashMap<u64, EventHandler>> = RefCell::new(HashMap::new());
    /// Whether a handler is running (an event told meanwhile waits its turn: what handles it may be in use).
    static DISPATCHING: Cell<bool> = const { Cell::new(false) };
}

static NEXT_SINK: AtomicU64 = AtomicU64::new(1);

struct Queue {
    events: VecDeque<EngineEvent>,
    waker: Option<Waker>,
}

/// An engine's reports (C++'s `WebEngine::Events`): callable from any thread, each reaching its WebView on the UI
/// thread. Cheap to clone.
#[derive(Clone)]
pub struct EngineEvents {
    id: u64,
    queue: Arc<Mutex<Queue>>,
    ui: std::thread::ThreadId,
}

impl EngineEvents {
    /// Reports for a WebView made on this thread.
    pub(crate) fn new() -> EngineEvents {
        EngineEvents {
            id: NEXT_SINK.fetch_add(1, Ordering::Relaxed),
            queue: Arc::new(Mutex::new(Queue { events: VecDeque::new(), waker: None })),
            ui: std::thread::current().id(),
        }
    }

    /// Tells the WebView `event`: at once when told on the UI thread while nothing of it is running, else queued for
    /// it (its dispatcher woken).
    pub fn send(&self, event: EngineEvent) {
        if std::thread::current().id() == self.ui && !DISPATCHING.with(Cell::get) {
            let handler = HANDLERS.with(|h| h.borrow().get(&self.id).cloned());
            if let Some(handler) = handler {
                // (what was queued before goes first)
                let mut queued: Vec<EngineEvent> = self.queue.lock().events.drain(..).collect();
                queued.push(event);
                DISPATCHING.with(|d| d.set(true));
                let _reset = ResetOnDrop;
                for e in queued {
                    handler(e);
                }
                return;
            }
        }
        let waker = {
            let mut q = self.queue.lock();
            q.events.push_back(event);
            q.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    pub fn frame(&self, frame: WebFrame) {
        // (a frame not shown yet is replaced: only the latest counts)
        {
            let mut q = self.queue.lock();
            q.events.retain(|e| !matches!(e, EngineEvent::Frame(_)));
        }
        self.send(EngineEvent::Frame(frame));
    }
    pub fn loading(&self, state: LoadingState) {
        self.send(EngineEvent::Loading(state));
    }
    pub fn url_changed(&self, url: impl Into<String>) {
        self.send(EngineEvent::UrlChanged(url.into()));
    }
    pub fn title_changed(&self, title: impl Into<String>) {
        self.send(EngineEvent::TitleChanged(title.into()));
    }
    pub fn history_changed(&self, can_go_back: bool, can_go_forward: bool) {
        self.send(EngineEvent::HistoryChanged { can_go_back, can_go_forward });
    }
    pub fn error(&self, error: WebViewError) {
        self.send(EngineEvent::Error(error));
    }
    pub fn js_message(&self, json: impl Into<String>) {
        self.send(EngineEvent::JsMessage(json.into()));
    }
    pub fn js_result(&self, id: u64, result: impl Into<String>) {
        self.send(EngineEvent::JsResult { id, result: result.into() });
    }
    pub fn console(&self, level: impl Into<String>, content: impl Into<String>, source_id: Option<String>, line: i32) {
        self.send(EngineEvent::Console { level: level.into(), content: content.into(), source_id, line_number: line });
    }
    pub fn navigation(&self, request: WebRequest, decide: impl FnOnce(bool) + Send + 'static) {
        self.send(EngineEvent::Navigation { request, decide: Box::new(decide) });
    }
    pub fn input_method(&self, active: bool, area: Option<IntRect>) {
        self.send(EngineEvent::InputMethod { active, area });
    }
    pub fn bring_into_view(&self, px: Rect) {
        self.send(EngineEvent::BringIntoView(px));
    }
    /// The page pressed in the engine's own view (see [`EngineEvent::Pressed`]).
    pub fn pressed(&self) {
        self.send(EngineEvent::Pressed);
    }
    pub fn cursor(&self, icon: PointerIcon) {
        self.send(EngineEvent::Cursor(icon));
    }

    /// The events queued for the UI thread, `waker` woken when more come (the WebView's loop).
    pub(crate) fn take(&self, waker: &Waker) -> Vec<EngineEvent> {
        let mut q = self.queue.lock();
        let events: Vec<EngineEvent> = q.events.drain(..).collect();
        if events.is_empty() {
            q.waker = Some(waker.clone());
        }
        events
    }

    /// Hands the WebView's handler in (or out): events told on the UI thread go to it at once.
    pub(crate) fn set_handler(&self, handler: Option<EventHandler>) {
        HANDLERS.with(|h| match handler {
            Some(handler) => h.borrow_mut().insert(self.id, handler),
            None => h.borrow_mut().remove(&self.id),
        });
    }

    /// Runs `f` as a handler runs (an event told meanwhile is queued): what the WebView does while it calls its
    /// engine or handles a queued event.
    pub(crate) fn dispatching<R>(f: impl FnOnce() -> R) -> R {
        let was = DISPATCHING.with(|d| d.replace(true));
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                DISPATCHING.with(|d| d.set(self.0));
            }
        }
        let _restore = Restore(was);
        f()
    }
}

struct ResetOnDrop;

impl Drop for ResetOnDrop {
    fn drop(&mut self) {
        DISPATCHING.with(|d| d.set(false));
    }
}

/// What an engine is made with besides its events: the window the WebView is in (for an engine laying its own view
/// over it) and its density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineContext {
    pub window: Option<NativeWindow>,
    pub density: f32,
}

/// A page engine (C++'s `detail::WebEngine`): made and called on the UI thread.
pub trait WebEngine: kompoz_runtime::kt::KtClassOf {
    /// The page's size in px, at `scale` px a dp.
    fn resize(&mut self, width_px: i32, height_px: i32, scale: f32);
    /// Where the page is in the window, px (a platform view laid out there: its keyboard, selection handles and
    /// popups where the page is shown; an overlay's own place).
    fn place(&mut self, x_px: f32, y_px: f32) {
        let _ = (x_px, y_px);
    }
    /// The part of the page that shows (px from its top left, cut by what clips it and the window), none when none
    /// does (an overlay engine hides its view; a drawing engine needn't care).
    fn set_visible_rect(&mut self, visible: Option<IntRect>) {
        let _ = visible;
    }
    /// What the app draws over the page (px from its top left, cut to it: the layouts drawn after the WebView, the
    /// popups and dialogs above it), told to an overlay engine as it changes: its view cut there too (see
    /// [`visible_parts`]), so that the app's content shows over the page.
    fn set_covered(&mut self, covered: &[IntRect]) {
        let _ = covered;
    }
    fn load(&mut self, content: &WebContent);
    fn go_back(&mut self);
    fn go_forward(&mut self);
    fn reload(&mut self);
    fn stop_loading(&mut self);
    /// Runs `script` in the page; with a callback id, its result (as JSON) is reported as
    /// [`EngineEvent::JsResult`] with it.
    fn evaluate_javascript(&mut self, script: &str, callback: Option<u64>);
    fn apply_settings(&mut self, settings: &WebSettings);
    /// The pointer on the page (px from its top left): `button` 1 primary, 2 secondary, 3 tertiary, 4 back, 5
    /// forward; `click_count` the press's (1, 2 for a double click…).
    fn pointer(&mut self, kind: PointerKind, x: f32, y: f32, button: i32, modifiers: KeyModifiers, click_count: i32);
    /// A wheel's or touchpad's scroll at (`x`, `y`): `dx`, `dy` in notches, down and right positive.
    fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, modifiers: KeyModifiers);
    /// A key (`KeyEventType::Unknown`: a character typed, its `utf16_code_point`).
    fn key(&mut self, event: &KeyEvent);
    /// Text an input method committed (while the engine said an editable part has the focus).
    fn commit_text(&mut self, text: &str) {
        let _ = text;
    }
    /// An input method's composing text (empty: none), its caret at byte `cursor` of it.
    fn set_composing_text(&mut self, text: &str, cursor: usize) {
        let _ = (text, cursor);
    }
    /// An input method deleted `before` bytes before the caret and `after` after it.
    fn delete_surrounding_text(&mut self, before: usize, after: usize) {
        let _ = (before, after);
    }
    /// The WebView took the focus (the page's: the keys and the keyboard go to it) or lost it. Told again, focused,
    /// on each press of the page's: the platform's own focus given back to the page wherever it went meanwhile.
    fn focus(&mut self, focused: bool);
    /// The JS bridge as `window.<name>` in every page (empty: none).
    fn set_js_bridge(&mut self, name: &str) {
        let _ = name;
    }
    /// The console's messages reported ([`EngineEvent::Console`]) or not.
    fn set_console_capture(&mut self, capture: bool) {
        let _ = capture;
    }
    /// The main frame's navigations reported to be decided ([`EngineEvent::Navigation`]) or not.
    fn set_intercepting(&mut self, intercepting: bool) {
        let _ = intercepting;
    }
    /// A Modify's load comes next: let it go without asking (an engine that asks of its own loads).
    fn skip_next_decision(&mut self) {}
    /// Its session now (none yet: nothing shown).
    fn save_state(&mut self) -> Option<Vec<u8>> {
        None
    }
    /// The page's scroll, px.
    fn scroll_offset(&mut self) -> (i32, i32) {
        (0, 0)
    }
    /// A saved session shown again, scrolled to `scroll` once loaded.
    fn restore_state(&mut self, session: &[u8], scroll: (i32, i32)) {
        let _ = (session, scroll);
    }
    /// Whether the engine shows the page in a view of its own over the window (cut where the app draws over it:
    /// [`WebEngine::set_covered`]) rather than in frames.
    fn is_overlay(&self) -> bool {
        false
    }
}

/// The platform's engine maker: an engine reporting to `events`, or none (this window can't have one).
pub type WebEngineFactory = Rc<dyn Fn(EngineEvents, &EngineContext) -> Option<Box<dyn WebEngine>>>;

/// The platform's cookie store (its WebViews'): each call's `done` callable from any thread.
pub trait WebCookieStore: kompoz_runtime::kt::KtClassOf {
    fn set(&self, url: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>);
    fn get(&self, url: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>);
    fn remove_all(&self, done: Box<dyn FnOnce() + Send>);
    fn remove(&self, url: &str, done: Box<dyn FnOnce() + Send>);
}

kompoz_runtime::tls::thread_local! {
    static FACTORY: RefCell<Option<WebEngineFactory>> = const { RefCell::new(None) };
    static COOKIES: RefCell<Option<Rc<dyn WebCookieStore>>> = const { RefCell::new(None) };
}

/// Sets the platform's engine maker (the platform as it starts; a test's own), on the UI thread; none: WebViews
/// say pages can't be shown.
pub fn set_web_engine_factory(factory: Option<WebEngineFactory>) {
    FACTORY.with(|f| *f.borrow_mut() = factory);
}

/// Whether an engine maker is set.
pub fn has_web_engine_factory() -> bool {
    FACTORY.with(|f| f.borrow().is_some())
}

/// An engine of the platform's maker, if there is one.
pub fn make_web_engine(events: EngineEvents, context: &EngineContext) -> Option<Box<dyn WebEngine>> {
    let factory = FACTORY.with(|f| f.borrow().clone())?;
    factory(events, context)
}

/// Sets the platform's cookie store (the platform, with its engine maker), on the UI thread.
pub fn set_web_cookie_store(store: Option<Rc<dyn WebCookieStore>>) {
    COOKIES.with(|c| *c.borrow_mut() = store);
}

/// The platform's cookie store, if it has one.
pub fn web_cookie_store() -> Option<Rc<dyn WebCookieStore>> {
    COOKIES.with(|c| c.borrow().clone())
}

/// The pointer icon of a CSS `cursor` (what a page asks for, by name: WPE's, the scripts' of an engine that has no
/// cursor event of its own): the nearest of KompozR's, the default where there is none (`help`, `context-menu`,
/// the diagonal resizes, `none`, an image's).
pub fn pointer_icon_of_css(cursor: &str) -> PointerIcon {
    match cursor.trim().to_ascii_lowercase().as_str() {
        "pointer" | "hand" | "grab" | "grabbing" | "-webkit-grab" | "-webkit-grabbing" => PointerIcon::Hand,
        "text" | "vertical-text" | "ibeam" => PointerIcon::Text,
        "crosshair" | "cell" => PointerIcon::Crosshair,
        "move" | "all-scroll" => PointerIcon::Move,
        "ew-resize" | "col-resize" | "e-resize" | "w-resize" => PointerIcon::ResizeHorizontal,
        "ns-resize" | "row-resize" | "n-resize" | "s-resize" => PointerIcon::ResizeVertical,
        "not-allowed" | "no-drop" => PointerIcon::NotAllowed,
        "wait" | "progress" => PointerIcon::Wait,
        _ => PointerIcon::Default,
    }
}

/// The parts of `visible` that `covered` leaves (disjoint rectangles, px): what an overlay engine's view shows of
/// the page — the part of it the layouts around it don't clip, less what the app draws over it.
pub fn visible_parts(visible: IntRect, covered: &[IntRect]) -> Vec<IntRect> {
    let empty = |r: &IntRect| r.right <= r.left || r.bottom <= r.top;
    let mut parts = if empty(&visible) { Vec::new() } else { vec![visible] };
    for hole in covered.iter().filter(|h| !empty(h)) {
        let mut next = Vec::with_capacity(parts.len() + 3);
        for r in parts {
            if hole.right <= r.left || hole.left >= r.right || hole.bottom <= r.top || hole.top >= r.bottom {
                next.push(r);
                continue;
            }
            // (the bands above and below the hole, then the parts left and right of it between them)
            let (top, bottom) = (hole.top.max(r.top), hole.bottom.min(r.bottom));
            let pieces = [
                IntRect::new(r.left, r.top, r.right, top),
                IntRect::new(r.left, bottom, r.right, r.bottom),
                IntRect::new(r.left, top, hole.left.max(r.left), bottom),
                IntRect::new(hole.right.min(r.right), top, r.right, bottom),
            ];
            next.extend(pieces.into_iter().filter(|p| !empty(p)));
        }
        parts = next;
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_cursors_as_pointer_icons() {
        assert_eq!(pointer_icon_of_css("pointer"), PointerIcon::Hand);
        assert_eq!(pointer_icon_of_css(" Text "), PointerIcon::Text);
        assert_eq!(pointer_icon_of_css("ns-resize"), PointerIcon::ResizeVertical);
        assert_eq!(pointer_icon_of_css("col-resize"), PointerIcon::ResizeHorizontal);
        assert_eq!(pointer_icon_of_css("progress"), PointerIcon::Wait);
        assert_eq!(pointer_icon_of_css("not-allowed"), PointerIcon::NotAllowed);
        assert_eq!(pointer_icon_of_css("help"), PointerIcon::Default);
        assert_eq!(pointer_icon_of_css(""), PointerIcon::Default);
    }

    #[test]
    fn visible_parts_leave_out_what_covers() {
        let area = |parts: &[IntRect]| parts.iter().map(|r| (r.right - r.left) * (r.bottom - r.top)).sum::<i32>();
        let visible = IntRect::new(0, 0, 100, 50);
        assert_eq!(visible_parts(visible, &[]), [visible]);
        // (outside it, or empty: no change; all of it: nothing)
        assert_eq!(visible_parts(visible, &[IntRect::new(100, 0, 150, 50), IntRect::new(5, 5, 5, 40)]), [visible]);
        assert!(visible_parts(visible, &[IntRect::new(-10, -10, 200, 200)]).is_empty());
        assert!(visible_parts(IntRect::new(0, 0, 0, 10), &[]).is_empty());
        // Two holes, overlapping each other: what is left, disjoint, as much as the rest.
        let holes = [IntRect::new(10, 10, 40, 30), IntRect::new(30, 20, 60, 45)];
        let parts = visible_parts(visible, &holes);
        assert_eq!(area(&parts), 100 * 50 - (30 * 20 + 30 * 25 - 10 * 10));
        for (i, a) in parts.iter().enumerate() {
            assert!(a.left >= 0 && a.top >= 0 && a.right <= 100 && a.bottom <= 50, "{a:?}");
            for h in &holes {
                let overlaps = a.left < h.right && h.left < a.right && a.top < h.bottom && h.top < a.bottom;
                assert!(!overlaps, "{a:?} overlaps {h:?}");
            }
            for b in &parts[i + 1..] {
                let overlaps = a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
                assert!(!overlaps, "{a:?} overlaps {b:?}");
            }
        }
    }
}
