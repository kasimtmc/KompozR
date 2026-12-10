//! The WebView composable (compose-webview-multiplatform's `WebView`) over the platform's engine: it makes the
//! engine as it enters the composition and drops it as it leaves, tells it what its state says to show, its
//! settings, its size and place, the user's input; draws its frames (an engine drawing them) or leaves the room
//! its view is laid over (an overlay engine); keeps its state, navigator and bridge told of what the engine
//! reports.

use crate::bridge::{ConsoleBridge, WebViewJsBridge, js_message_of, utc_now};
use crate::engine::{EngineContext, EngineEvent, EngineEvents, MIN_SEVERITY, PointerKind, log, make_web_engine};
use crate::navigator::{JsCallback, Waiting, WebViewNavigator, remember_web_view_navigator};
use crate::state::{EngineCell, WebViewState};
use crate::types::{KLogSeverity, WebContent, WebRequestInterceptResult, WebSettings, WebViewBundle};
use kompoz_coroutines::{LaunchedEffect, remember_coroutine_scope};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{ImageBitmap, ImageBitmapConfig, IntOffset, IntRect, IntSize, Offset, Rect};
use kompoz_runtime::{DisposableEffect, MutableState, SideEffect, kompozable, mutable_confined_state_of, remember};
use kompoz_ui::back::BackHandler;
use kompoz_ui::focus::{FocusRequester, FocusState};
use kompoz_ui::input::{Key, KeyEvent, KeyEventType, KeyModifiers, PointerEventType, PointerInputScope};
use kompoz_ui::platform::{ImeAction, ImeOptions, TextEditState};
use kompoz_ui::platform::{InsetsKind, LocalDensity, LocalPlatform, LocalSystemInsets, LocalWindowInfo, PointerIcon};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::text_input::{EditCommand, LocalTextInputService};
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// A WebView's engine and what it shows: its latest frame (a new bitmap when the size changes), redrawn as frames
/// come; what it was told, so that it is told again only what changed.
struct Holder {
    events: EngineEvents,
    engine: RefCell<Option<EngineCell>>,
    tried: Cell<bool>,
    frame: RefCell<Option<ImageBitmap>>,
    frame_tick: MutableState<u64>,
    loaded: RefCell<Option<WebContent>>,
    applied: RefCell<Option<WebSettings>>,
    navigator: RefCell<Option<WebViewNavigator>>,
    bridge: RefCell<Option<WebViewJsBridge>>,
    console: RefCell<Option<ConsoleBridge>>,
    state: RefCell<Option<WebViewState>>,
    bridge_name: RefCell<String>,
    capturing: Cell<bool>,
    intercepting: Cell<bool>,
    density: Cell<f32>,
    /// The size the engine was given, px, and at which density.
    size_px: Cell<(i32, i32)>,
    sized_at: Cell<f32>,
    placed: Cell<Option<(f32, f32)>>,
    visible: Cell<Option<Option<IntRect>>>,
    focused: Cell<bool>,
    /// Whether the WebView has the focus, as a state (what the text input session follows).
    has_focus: MutableState<bool>,
    /// The input method's composing text now (what finishing it commits).
    composing: RefCell<String>,
    /// The scripts' callbacks, by the ids the engine reports their results with.
    callbacks: RefCell<HashMap<u64, JsCallback>>,
    next_callback: Cell<u64>,
    on_dispose: RefCell<Option<Box<dyn Fn()>>>,
    /// Whether an editable part of the page has the focus (the engine says so): a text input session open while
    /// the WebView has the focus.
    editing: MutableState<Option<Option<IntRect>>>,
    /// What the page asked to show (px from its top left: the caret typed at), shown again when the room left for
    /// it shrinks (asked as the keyboard starts coming up, before the viewport is shorter); the keyboard's height
    /// as it last settled, and the window's height above it.
    shown: Cell<Option<Rect>>,
    ime: Cell<f32>,
    room: Cell<f32>,
    /// Brings a part of the WebView into view (the composition's requester and scope), and the bringing under way.
    bring: RefCell<Option<Rc<dyn Fn(Rect)>>>,
    bringing: RefCell<Option<kompoz_coroutines::Job>>,
    /// The pointer's look the page asks for over it (its hover icon).
    cursor: MutableState<PointerIcon>,
    /// What the app draws over it, px in the window, as `on_occlusions_changed` last told it — kept, as a scroll
    /// moves the WebView under what stays (a box laid over the scroll container) without that changing.
    occlusions: RefCell<Vec<IntRect>>,
    /// What the app draws over it, px from its top left, as an overlay engine was last told.
    covered: RefCell<Option<Vec<IntRect>>>,
    /// What focuses it (the composition's): on a press of the page in an overlay engine's own view.
    requester: RefCell<Option<FocusRequester>>,
}

impl Holder {
    fn new() -> Holder {
        Holder {
            events: EngineEvents::new(),
            engine: RefCell::new(None),
            tried: Cell::new(false),
            frame: RefCell::new(None),
            frame_tick: mutable_confined_state_of(0),
            loaded: RefCell::new(None),
            applied: RefCell::new(None),
            navigator: RefCell::new(None),
            bridge: RefCell::new(None),
            console: RefCell::new(None),
            state: RefCell::new(None),
            bridge_name: RefCell::new(String::new()),
            capturing: Cell::new(false),
            intercepting: Cell::new(false),
            density: Cell::new(1.0),
            size_px: Cell::new((-1, -1)),
            sized_at: Cell::new(0.0),
            placed: Cell::new(None),
            visible: Cell::new(None),
            focused: Cell::new(false),
            has_focus: mutable_confined_state_of(false),
            composing: RefCell::new(String::new()),
            callbacks: RefCell::new(HashMap::new()),
            next_callback: Cell::new(1),
            on_dispose: RefCell::new(None),
            editing: mutable_confined_state_of(None),
            shown: Cell::new(None),
            ime: Cell::new(0.0),
            room: Cell::new(-1.0),
            bring: RefCell::new(None),
            bringing: RefCell::new(None),
            cursor: mutable_confined_state_of(PointerIcon::Default),
            occlusions: RefCell::new(Vec::new()),
            covered: RefCell::new(None),
            requester: RefCell::new(None),
        }
    }

    /// An overlay engine told what the app draws over the page, px from its top left — what is drawn over it in the
    /// window (`occlusions`) where the WebView is now (`placed`) —, if that changed. Asked as either changes: a
    /// scroll moves the WebView, not what covers it in the window (the same rects, no new occlusions), so the page's
    /// covered part moves by the scroll; and the frame's occlusions and its placing come in either order.
    fn tell_covered(&self) {
        let (x, y) = self.placed.get().unwrap_or((0.0, 0.0));
        let (x, y) = (x.round() as i32, y.round() as i32);
        let rects: Vec<IntRect> = self
            .occlusions
            .borrow()
            .iter()
            .map(|r| IntRect::new(r.left - x, r.top - y, r.right - x, r.bottom - y))
            .collect();
        if self.covered.borrow().as_ref() != Some(&rects) {
            self.with_engine(|e| e.set_covered(&rects));
            *self.covered.borrow_mut() = Some(rects);
        }
    }

    fn engine(&self) -> Option<EngineCell> {
        self.engine.borrow().clone()
    }

    /// Calls the engine (events it tells meanwhile wait their turn).
    fn with_engine(&self, f: impl FnOnce(&mut dyn crate::engine::WebEngine)) {
        if let Some(engine) = self.engine() {
            EngineEvents::dispatching(|| f(&mut **engine.borrow_mut()));
        }
    }

    /// Runs `script` with `callback` (kept by its id until the engine reports its result).
    fn evaluate(&self, script: &str, callback: Option<JsCallback>) {
        let id = callback.map(|c| {
            let id = self.next_callback.get();
            self.next_callback.set(id + 1);
            self.callbacks.borrow_mut().insert(id, c);
            id
        });
        self.with_engine(|e| e.evaluate_javascript(script, id));
    }

    /// What the input method did, to the page.
    fn edit(&self, commands: &[EditCommand]) {
        for command in commands {
            match command {
                EditCommand::CommitText { text, .. } => {
                    self.composing.borrow_mut().clear();
                    self.with_engine(|e| e.commit_text(text));
                }
                EditCommand::SetComposingText { text, .. } => {
                    *self.composing.borrow_mut() = text.clone();
                    let cursor = text.len();
                    self.with_engine(|e| e.set_composing_text(text, cursor));
                }
                EditCommand::FinishComposingText => {
                    let text = std::mem::take(&mut *self.composing.borrow_mut());
                    if !text.is_empty() {
                        self.with_engine(|e| e.commit_text(&text));
                    }
                }
                EditCommand::DeleteSurroundingText { before, after }
                | EditCommand::DeleteSurroundingTextInCodePoints { before, after } => {
                    let (before, after) = (*before, *after);
                    self.with_engine(|e| e.delete_surrounding_text(before, after));
                }
                EditCommand::Backspace => {
                    let down = KeyEvent::new(Key::Backspace, KeyEventType::KeyDown, KeyModifiers::None);
                    let up = KeyEvent::new(Key::Backspace, KeyEventType::KeyUp, KeyModifiers::None);
                    self.with_engine(|e| {
                        e.key(&down);
                        e.key(&up);
                    });
                }
                // (the page keeps its own selection and caret: what moves them in the session's empty text has
                // nothing of the page's to move)
                _ => {}
            }
        }
    }

    /// Lets go of what used the engine: what it was kept in the state for the next WebView; the navigator and
    /// the bridge without it.
    fn detach(&self) {
        let Some(engine) = self.engine() else { return };
        if let Some(state) = self.state.borrow().as_ref()
            && state.engine().is_some_and(|e| Rc::ptr_eq(&e, &engine))
        {
            let (session, scroll) = EngineEvents::dispatching(|| {
                let mut e = engine.borrow_mut();
                (e.save_state(), e.scroll_offset())
            });
            if let Some(session) = session {
                *state.0.view_state.borrow_mut() = Some(WebViewBundle { data: session });
            }
            state.0.scroll.set(scroll);
            *state.0.engine.borrow_mut() = std::rc::Weak::new();
        }
        if let Some(n) = self.navigator.borrow().as_ref()
            && n.engine().is_some_and(|e| Rc::ptr_eq(&e, &engine))
        {
            *n.0.engine.borrow_mut() = std::rc::Weak::new();
            *n.0.evaluate.borrow_mut() = None;
        }
        if let Some(b) = self.bridge.borrow().as_ref()
            && b.0.engine.borrow().upgrade().is_some_and(|e| Rc::ptr_eq(&e, &engine))
        {
            *b.0.engine.borrow_mut() = std::rc::Weak::new();
        }
    }

    /// What the engine reported, on the UI thread.
    fn handle(self: &Rc<Self>, event: EngineEvent) {
        let state = self.state.borrow().clone();
        match event {
            EngineEvent::Frame(frame) => {
                if frame.width <= 0 || frame.height <= 0 {
                    return;
                }
                let mut slot = self.frame.borrow_mut();
                let fits = slot.as_ref().is_some_and(|f| f.width() == frame.width && f.height() == frame.height);
                if !fits {
                    let space = &kompoz_graphics::colorspace::ColorSpaces::Srgb;
                    *slot = Some(ImageBitmap::new(frame.width, frame.height, ImageBitmapConfig::Argb8888, true, space));
                }
                if let Some(bitmap) = slot.as_ref() {
                    if frame.kept {
                        bitmap.replace_pixels(frame.rgba);
                    } else {
                        bitmap.store(&frame.rgba, true);
                    }
                }
                drop(slot);
                self.frame_tick.set(self.frame_tick.peek() + 1);
            }
            EngineEvent::Loading(s) => {
                if let Some(state) = state {
                    // (a new load: its errors anew)
                    if s.is_loading() && !state.0.loading_state.peek().is_loading() {
                        state.0.errors.set(Vec::new());
                    }
                    state.0.loading_state.set(s);
                }
            }
            EngineEvent::UrlChanged(url) => {
                if let Some(state) = state {
                    state.0.last_loaded_url.set(Some(url));
                }
            }
            EngineEvent::TitleChanged(title) => {
                if let Some(state) = state {
                    state.0.page_title.set(Some(title));
                }
            }
            EngineEvent::HistoryChanged { can_go_back, can_go_forward } => {
                if let Some(n) = self.navigator.borrow().as_ref() {
                    n.0.can_go_back.set(can_go_back);
                    n.0.can_go_forward.set(can_go_forward);
                }
            }
            EngineEvent::Error(e) => {
                log(KLogSeverity::Error, || format!("load failed: {} {}", e.code, e.description));
                if let Some(state) = state {
                    state.0.errors.update(|errors| errors.push(e));
                }
            }
            EngineEvent::JsMessage(text) => {
                let Some(bridge) = self.bridge.borrow().clone() else { return };
                match js_message_of(&text) {
                    Some(message) => {
                        log(KLogSeverity::Debug, || format!("JS bridge: {} {}", message.method_name, message.params));
                        bridge.dispatch(message);
                    }
                    None => log(KLogSeverity::Warn, || format!("not a JS bridge message: {text}")),
                }
            }
            EngineEvent::JsResult { id, result } => {
                let callback = self.callbacks.borrow_mut().remove(&id);
                if let Some(callback) = callback {
                    callback(result);
                }
            }
            EngineEvent::Console { level, content, source_id, line_number } => {
                let console = self.console.borrow().clone();
                if let Some(console) = console {
                    console.emit_from_platform(&level, &content, source_id.as_deref(), line_number, &utc_now());
                }
            }
            EngineEvent::Navigation { request, decide } => {
                let navigator = self.navigator.borrow().clone();
                let Some((navigator, interceptor)) =
                    navigator.and_then(|n| n.request_interceptor().map(|i| (n.clone(), i)))
                else {
                    return decide(true);
                };
                match interceptor.on_intercept_url_request(request.clone(), navigator.clone()) {
                    WebRequestInterceptResult::Modify(modified) => {
                        log(KLogSeverity::Debug, || format!("request {} made {}", request.url, modified.url));
                        decide(false);
                        // (the load it makes isn't asked again)
                        self.with_engine(|e| e.skip_next_decision());
                        navigator.stop_loading();
                        kompoz_runtime::named_args!(
                            navigator.load_url(modified.url, additional_http_headers = modified.headers)
                        );
                    }
                    WebRequestInterceptResult::Reject => {
                        log(KLogSeverity::Debug, || format!("request {} rejected", request.url));
                        decide(false);
                    }
                    WebRequestInterceptResult::Allow => decide(true),
                }
            }
            EngineEvent::InputMethod { active, area } => {
                self.editing.set(if active { Some(area) } else { None });
            }
            EngineEvent::BringIntoView(r) => {
                self.shown.set(Some(r));
                let bring = self.bring.borrow().clone();
                if let Some(bring) = bring {
                    bring(r);
                }
            }
            EngineEvent::Cursor(icon) => {
                log(KLogSeverity::Debug, || format!("hover icon {icon:?}"));
                self.cursor.set(icon);
            }
            // (every press focuses the WebView: those an overlay's own view had too)
            EngineEvent::Pressed => {
                let requester = self.requester.borrow().clone();
                if let Some(r) = requester {
                    r.request_focus();
                }
            }
        }
    }
}

/// The page's pointer as the engine's.
fn kind_of(r#type: PointerEventType) -> Option<PointerKind> {
    match r#type {
        PointerEventType::Press => Some(PointerKind::Press),
        PointerEventType::Release => Some(PointerKind::Release),
        PointerEventType::Move => Some(PointerKind::Move),
        PointerEventType::Enter => Some(PointerKind::Enter),
        PointerEventType::Exit => Some(PointerKind::Leave),
        _ => None,
    }
}

/// The page's pointer events (the engine's, in px from its top left): a press focuses the WebView, and is counted
/// as the platform counts clicks (quick and near the last one).
async fn pointer_loop(scope: PointerInputScope, holder: Rc<Holder>, requester: FocusRequester) {
    scope
        .await_pointer_event_scope(|s| async move {
            let (mut last_press, mut last_at, mut clicks) = (None::<i64>, Offset::Zero, 0);
            loop {
                let e = s.await_pointer_event().await;
                let Some(kind) = kind_of(e.r#type) else { continue };
                let Some(change) = e.changes.first() else { continue };
                if holder.engine().is_none() {
                    continue;
                }
                let p = change.position;
                let button = e.button.map_or(1, |b| b.index() as i32 + 1);
                if kind == PointerKind::Press {
                    let config = s.view_configuration();
                    let again = last_press.is_some_and(|t| {
                        change.uptime_millis - t < config.double_tap_timeout_millis()
                            && (p - last_at).get_distance() < config.touch_slop
                    });
                    clicks = if again { clicks + 1 } else { 1 };
                    last_press = Some(change.uptime_millis);
                    last_at = p;
                    change.consume();
                    // Every press gives the WebView the focus, as an interop view's own press does (Compose's
                    // AndroidView: the view takes Android's focus, the composable's focus follows). (Each press:
                    // pointing ends the keyboard focus of all but text fields; this takes it back in the same frame,
                    // so the page doesn't see it leave.) Focused already, the engine is told again: the platform's
                    // own focus may have gone back to the app's window meanwhile (the activity's view as it resumed,
                    // the window's as it was activated) while KompozR's stayed here.
                    if holder.focused.get() {
                        holder.with_engine(|engine| engine.focus(true));
                    } else {
                        requester.request_focus();
                    }
                }
                if kind == PointerKind::Move && change.pressed {
                    change.consume();
                }
                let modifiers = KeyModifiers(e.keyboard_modifiers.0);
                holder.with_engine(|engine| engine.pointer(kind, p.x, p.y, button, modifiers, clicks));
            }
        })
        .await
}

/// A WebView showing what `state` says (compose-webview-multiplatform's `WebView`), moved by `navigator` (one of
/// its own by default), the page's calls to `web_view_js_bridge`'s handlers, its console to `console_bridge`;
/// `on_created` as its engine is made (before it loads anything: settings changed there are the first page's),
/// `on_dispose` as it goes. With `capture_back_presses`, the system's back goes back in the page's history while
/// it can. Each platform's own engine shows the page; without one, the WebView says pages can't be shown here.
///
/// Kotlin: `WebView(state: WebViewState, modifier: Modifier = Modifier, captureBackPresses: Boolean = true, navigator: WebViewNavigator = rememberWebViewNavigator(), webViewJsBridge: WebViewJsBridge? = null, consoleBridge: ConsoleBridge? = null, onCreated: () -> Unit = {}, onDispose: () -> Unit = {})`
#[kompozable]
#[allow(non_snake_case, clippy::too_many_arguments)]
pub fn WebView(
    state: WebViewState,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] capture_back_presses: bool,
    #[default(remember_web_view_navigator())] navigator: WebViewNavigator,
    #[default(None)] web_view_js_bridge: Option<WebViewJsBridge>,
    #[default(None)] console_bridge: Option<ConsoleBridge>,
    #[default(|| {})] on_created: impl Fn(),
    #[default(|| {})] on_dispose: impl Fn() + 'static,
) {
    let holder: Rc<Holder> = remember(|| Rc::new(Holder::new()));
    let density = LocalDensity.current().density;
    holder.density.set(density);
    *holder.on_dispose.borrow_mut() = Some(Box::new(on_dispose));
    if !holder.tried.replace(true) {
        let context = EngineContext { window: LocalPlatform.current().get().native_window(), density };
        let engine = EngineEvents::dispatching(|| make_web_engine(holder.events.clone(), &context));
        if let Some(engine) = engine {
            *holder.engine.borrow_mut() = Some(Rc::new(RefCell::new(engine)));
            // (events told on the UI thread go to the WebView at once)
            let weak = Rc::downgrade(&holder);
            holder.events.set_handler(Some(Rc::new(move |event| {
                if let Some(h) = weak.upgrade() {
                    h.handle(event);
                }
            })));
            on_created();
        }
    }
    let engine = holder.engine();

    if let Some(engine) = &engine {
        // The navigator's commands go to this engine (those it was asked before, below).
        if !navigator.engine().is_some_and(|e| Rc::ptr_eq(&e, engine)) {
            if let Some(old) = holder.navigator.borrow().as_ref()
                && old.engine().is_some_and(|e| Rc::ptr_eq(&e, engine))
            {
                *old.0.engine.borrow_mut() = std::rc::Weak::new();
                *old.0.evaluate.borrow_mut() = None;
            }
            *navigator.0.engine.borrow_mut() = Rc::downgrade(engine);
            let weak = Rc::downgrade(&holder);
            *navigator.0.evaluate.borrow_mut() = Some(Rc::new(move |script: &str, callback| {
                if let Some(h) = weak.upgrade() {
                    h.evaluate(script, callback);
                }
            }));
            *holder.navigator.borrow_mut() = Some(navigator.clone());
        }
        // The state it shows (its engine's: what is saved is this one's).
        let same_state = holder.state.borrow().as_ref() == Some(&state);
        if !same_state {
            if let Some(old) = holder.state.borrow().as_ref()
                && old.engine().is_some_and(|e| Rc::ptr_eq(&e, engine))
            {
                *old.0.engine.borrow_mut() = std::rc::Weak::new();
            }
            *state.0.engine.borrow_mut() = Rc::downgrade(engine);
            *holder.state.borrow_mut() = Some(state.clone());
        }
        // The JS bridge, the console, the interceptor: told to the engine before it loads anything.
        if *holder.bridge.borrow() != web_view_js_bridge {
            if let Some(old) = holder.bridge.borrow().as_ref()
                && old.0.engine.borrow().upgrade().is_some_and(|e| Rc::ptr_eq(&e, engine))
            {
                *old.0.engine.borrow_mut() = std::rc::Weak::new();
            }
            if let Some(b) = &web_view_js_bridge {
                *b.0.engine.borrow_mut() = Rc::downgrade(engine);
            }
            *holder.bridge.borrow_mut() = web_view_js_bridge.clone();
        }
        let bridge_name = web_view_js_bridge.as_ref().map(WebViewJsBridge::js_bridge_name).unwrap_or_default();
        if *holder.bridge_name.borrow() != bridge_name {
            holder.with_engine(|e| e.set_js_bridge(&bridge_name));
            *holder.bridge_name.borrow_mut() = bridge_name;
        }
        let capturing = console_bridge.is_some();
        *holder.console.borrow_mut() = console_bridge;
        if holder.capturing.get() != capturing {
            holder.capturing.set(capturing);
            holder.with_engine(|e| e.set_console_capture(capturing));
        }
        let intercepting = navigator.request_interceptor().is_some();
        if holder.intercepting.get() != intercepting {
            holder.intercepting.set(intercepting);
            holder.with_engine(|e| e.set_intercepting(intercepting));
        }
    }

    let h = holder.clone();
    DisposableEffect(Rc::as_ptr(&holder) as usize, move || {
        kompoz_runtime::on_dispose(move || {
            if h.engine().is_some()
                && let Some(f) = h.on_dispose.borrow_mut().take()
            {
                f();
            }
            h.detach();
            h.events.set_handler(None);
            let engine = h.engine.borrow_mut().take();
            // (the engine dropped as an engine call is: what it tells as it goes waits)
            EngineEvents::dispatching(|| drop(engine));
            h.callbacks.borrow_mut().clear();
        })
    });

    let Some(_) = engine else {
        // No engine here: said where the page would be.
        let text = LocalStrings.current().web_view_unavailable;
        Box(
            modifier = modifier.fill_max_size(),
            content_alignment = Alignment::Center,
            content = move || {
                BasicText(text);
            },
        );
        return;
    };

    // What the engine told on another thread (or while the WebView was busy), handled on the UI thread.
    let h = holder.clone();
    LaunchedEffect(Rc::as_ptr(&holder) as usize, async move {
        loop {
            let events = std::future::poll_fn(|cx| {
                let events = h.events.take(cx.waker());
                if events.is_empty() { std::task::Poll::Pending } else { std::task::Poll::Ready(events) }
            })
            .await;
            for event in events {
                EngineEvents::dispatching(|| h.handle(event));
            }
        }
    });

    // The settings, and what to show, as they change (the settings first: the page loads with them).
    let settings = state.web_settings().clone();
    if holder.applied.borrow().as_ref() != Some(&settings) {
        MIN_SEVERITY.with(|m| m.set(settings.log_severity));
        holder.with_engine(|e| e.apply_settings(&settings));
        *holder.applied.borrow_mut() = Some(settings);
    }
    let content = state.content();
    if holder.loaded.borrow().as_ref() != Some(&content) {
        let first = holder.loaded.borrow().is_none();
        *holder.loaded.borrow_mut() = Some(content.clone());
        if content != WebContent::NavigatorOnly {
            holder.with_engine(|e| e.load(&content));
        } else if first && let Some(bundle) = state.view_state() {
            // (shown again)
            let scroll = state.scroll_offset();
            holder.with_engine(|e| e.restore_state(&bundle.data, scroll));
        }
    }
    // What the navigator was asked before it had this engine, now (after what the state shows).
    let waiting = std::mem::take(&mut *navigator.0.waiting.borrow_mut());
    for w in waiting {
        match w {
            Waiting::Command(command) => holder.with_engine(command),
            Waiting::Script(script, callback) => holder.evaluate(&script, callback),
        }
    }
    // The system's back: back in the page's history while it can.
    let nav = navigator.clone();
    BackHandler(capture_back_presses && navigator.can_go_back(), move || nav.navigate_back());

    // What the page asks to show, brought into view (as Compose's AndroidView does); again as the keyboard settles
    // while it has the focus (the caret of the field typed in stays above it).
    let bring_requester: BringIntoViewRequester = remember(BringIntoViewRequester::new);
    let coroutines = remember_coroutine_scope();
    {
        let (weak, requester, scope) = (Rc::downgrade(&holder), bring_requester.clone(), coroutines.clone());
        *holder.bring.borrow_mut() = Some(Rc::new(move |r: Rect| {
            let Some(h) = weak.upgrade() else { return };
            if let Some(job) = h.bringing.borrow_mut().take() {
                job.cancel();
            }
            let future = requester.bring_into_view_rect(Some(r));
            *h.bringing.borrow_mut() = Some(scope.launch(future));
        }));
    }
    let insets = LocalSystemInsets.current();
    let keyboard = insets.insets(InsetsKind::Ime).bottom as f32;
    let animating = insets.animation(InsetsKind::Ime).is_some();
    let window_height = LocalWindowInfo.current().container_size().height as f32;
    let h = holder.clone();
    SideEffect(move || {
        if !animating {
            h.ime.set(keyboard);
        }
        let room = window_height - h.ime.get();
        let less = h.room.get() >= 0.0 && room < h.room.get();
        h.room.set(room);
        if less
            && h.focused.get()
            && let Some(shown) = h.shown.get()
        {
            let bring = h.bring.borrow().clone();
            if let Some(bring) = bring {
                bring(shown);
            }
        }
    });

    // A press focuses it (its keys, then, are the page's).
    let requester: FocusRequester = remember(FocusRequester::new);
    *holder.requester.borrow_mut() = Some(requester.clone());
    let (sized, placed, drawn, pointed, scrolled, focused, keyed) = (
        holder.clone(),
        holder.clone(),
        holder.clone(),
        holder.clone(),
        holder.clone(),
        holder.clone(),
        holder.clone(),
    );
    let r = requester.clone();
    let m = modifier
        .on_size_changed(move |size: IntSize| {
            // (told again as the WebView is laid out again: the engine only when it changed)
            let h = &sized;
            let (w, hgt) = (size.width, size.height);
            if h.size_px.get() == (w, hgt) && h.sized_at.get() == h.density.get() {
                return;
            }
            h.size_px.set((w, hgt));
            h.sized_at.set(h.density.get());
            let scale = h.density.get();
            h.with_engine(|e| e.resize(w, hgt, scale));
        })
        .on_globally_positioned(move |c| {
            let h = &placed;
            let at = c.position_in_window();
            if h.placed.get() != Some((at.x, at.y)) {
                h.placed.set(Some((at.x, at.y)));
                h.with_engine(|e| e.place(at.x, at.y));
                // (an overlay's covered part, px of the page, moved with it — once it has been told one)
                if h.covered.borrow().is_some() {
                    h.tell_covered();
                }
            }
            // (the part that shows, from its top left: an overlay's view cut to it)
            let bounds = c.bounds_in_window();
            let visible = (bounds.width() > 0.0 && bounds.height() > 0.0).then(|| {
                IntRect::new(
                    (bounds.left - at.x).round() as i32,
                    (bounds.top - at.y).round() as i32,
                    (bounds.right - at.x).round() as i32,
                    (bounds.bottom - at.y).round() as i32,
                )
            });
            if h.visible.get() != Some(visible) {
                h.visible.set(Some(visible));
                h.with_engine(|e| e.set_visible_rect(visible));
            }
        })
        .clip_to_bounds()
        // (the pointer looks as the page asks over it)
        .pointer_hover_icon(holder.cursor.get())
        .draw_behind(move |d| {
            let _ = drawn.frame_tick.get(); // (drawn again with each frame)
            if let Some(frame) = drawn.frame.borrow().as_ref() {
                let size = IntSize::new(frame.width(), frame.height());
                d.draw_image_rect(frame, IntOffset::Zero, size, IntOffset::Zero, size);
            }
        })
        .pointer_input(Rc::as_ptr(&holder) as usize, move |scope| pointer_loop(scope, pointed.clone(), r.clone()))
        .on_pointer_event(PointerEventType::Scroll, move |_, e| {
            let Some(change) = e.changes.first() else { return };
            let p = change.position;
            let (dx, dy) = (change.scroll_delta.x, change.scroll_delta.y);
            let modifiers = KeyModifiers(e.keyboard_modifiers.0);
            scrolled.with_engine(|engine| engine.scroll(p.x, p.y, dx, dy, modifiers));
            change.consume();
        })
        .on_focus_changed(move |f: FocusState| {
            if focused.engine().is_some() && focused.focused.get() != f.is_focused() {
                focused.focused.set(f.is_focused());
                focused.has_focus.set(f.is_focused());
                if !f.is_focused() {
                    focused.shown.set(None);
                }
                let on = f.is_focused();
                focused.with_engine(|e| e.focus(on));
            }
        })
        .on_key_event(move |e: &KeyEvent| {
            if keyed.engine().is_none() || !keyed.focused.get() {
                return false;
            }
            keyed.with_engine(|engine| engine.key(e));
            true // (the page's, as a text field's)
        })
        .focus_requester(&requester)
        .bring_into_view_requester(&bring_requester)
        .focusable();
    // An overlay engine's view cut where the app draws over the page (popups, menus, what is laid out over it), so
    // that what is drawn there shows; a drawing engine's frames are content, drawn over as any.
    let overlay = holder.engine().is_some_and(|e| e.borrow().is_overlay());
    let m = if overlay {
        let covered = holder.clone();
        m.on_occlusions_changed(move |occlusions: &[IntRect]| {
            *covered.occlusions.borrow_mut() = occlusions.to_vec();
            covered.tell_covered();
        })
    } else {
        m
    };
    Box(modifier = m);

    // While an editable part of the page has the focus (the engine says so) and the WebView has it: a text input
    // session of the platform's input method, its commits, compositions and deletions the page's, its candidates
    // shown by the caret.
    let editing = holder.editing.get().filter(|_| holder.has_focus.get());
    let service = LocalTextInputService.current();
    let h = holder.clone();
    DisposableEffect(editing, move || {
        let Some(area) = editing else { return kompoz_runtime::on_dispose(|| {}) };
        let (on_edit, on_action) = (h.clone(), h.clone());
        let session = Rc::new(service.start_input(
            TextEditState::default(),
            ImeOptions::default(),
            move |commands: &[EditCommand]| on_edit.edit(commands),
            move |_: ImeAction| {
                // (the action key: Enter, as the page takes it)
                let down = KeyEvent::new(Key::Enter, KeyEventType::KeyDown, KeyModifiers::None);
                let up = KeyEvent::new(Key::Enter, KeyEventType::KeyUp, KeyModifiers::None);
                on_action.with_engine(|e| {
                    e.key(&down);
                    e.key(&up);
                });
            },
        ));
        if let (Some(a), Some((x, y))) = (area, h.placed.get()) {
            session.notify_focused_rect(Rect::new(
                x + a.left as f32,
                y + a.top as f32,
                x + a.right as f32,
                y + a.bottom as f32,
            ));
        }
        let h = h.clone();
        kompoz_runtime::on_dispose(move || {
            session.dispose();
            h.composing.borrow_mut().clear();
        })
    });
}
