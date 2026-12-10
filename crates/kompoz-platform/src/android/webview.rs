//! The WebView's engine on Android (C++ Kompoz's android_webview.cpp): KompozWebView (a Kotlin class of this crate's
//! `android/` module), an android.webkit.WebView in the activity's window drawing into an ImageReader, its frames
//! copied into the WebView's image; pointer events handed to it by KompozR (a mouse's hover too, as Android's hover
//! events: the page's CSS `:hover` and its cursor follow it), its keys and keyboard its own while its composable has
//! the focus (Android's focus is the page's view then); the cursor the page asks for (the WebView's
//! `setPointerIcon`) told back as the WebView's hover icon. All on the UI thread: the engine calls
//! KompozWebView's methods, its callbacks come back as this module's natives. The WebViews' cookies are
//! android.webkit.CookieManager's.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::app::VM;
use super::jni::{Env, Global, JNIEnv, JObject, Local, MethodId, jboolean, jfloat, jint, jlong, jvalue, native};
use super::log_error;
use super::natives::{env, guard};
use crate::webview_overlay::{PageMessage, bridge_script, cookie_header, page_message};
use kompoz_ui::input::{KeyEvent, KeyModifiers};
use kompoz_ui::platform::PointerIcon;
use kompoz_webview::engine::{
    EngineContext, EngineEvents, PointerKind, WebCookieStore, WebEngine, WebFrame, set_web_cookie_store,
    set_web_engine_factory,
};
use kompoz_webview::{Cookie, LoadingState, WebContent, WebRequest, WebSettings, WebViewError, WebViewFileReadType};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

/// KompozWebView's class and its methods.
struct Java {
    class: Global,
    make: MethodId,
    destroy: MethodId,
    resize: MethodId,
    place: MethodId,
    pointer: MethodId,
    scroll: MethodId,
    focus: MethodId,
    load_url: MethodId,
    load_data: MethodId,
    post_url: MethodId,
    go_back: MethodId,
    go_forward: MethodId,
    reload: MethodId,
    stop_loading: MethodId,
    evaluate: MethodId,
    apply: MethodId,
    set_bridge: MethodId,
    set_console: MethodId,
    set_intercepting: MethodId,
    skip_next: MethodId,
    save_state: MethodId,
    scroll_offset: MethodId,
    restore_state: MethodId,
    set_cookie: MethodId,
    get_cookies: MethodId,
    remove_all_cookies: MethodId,
    remove_cookies: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads"),
// this one the process's for good (a static, never dropped); the method ids are plain identifiers. Only the UI thread
// calls through them.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// The channel the page's scripts post to (KompozWebView's JavaScript interface).
const POST: &str = "window.kompozAndroid.post";

kompoz_runtime::tls::thread_local! {
    /// The engines' reports, by their ids (what KompozWebView's natives are given).
    static ENGINES: RefCell<HashMap<jlong, EngineEvents>> = RefCell::new(HashMap::new());
    /// What the cookie calls under way call when they are done, by their ids.
    static COOKIES_DONE: RefCell<HashMap<jlong, Box<dyn FnOnce(Option<String>)>>> = RefCell::new(HashMap::new());
    static NEXT: Cell<jlong> = const { Cell::new(1) };
}

/// The engines' reports again, for their frames: those come on KompozWebView's frames thread (made ready there, the
/// UI thread only takes them).
static FRAME_SINKS: Mutex<Option<HashMap<jlong, EngineEvents>>> = Mutex::new(None);

fn frame_sinks() -> std::sync::MutexGuard<'static, Option<HashMap<jlong, EngineEvents>>> {
    FRAME_SINKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn next_id() -> jlong {
    NEXT.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    })
}

/// KompozWebView found and its natives registered (JNI_OnLoad, on the UI thread, where the app's classes are), the
/// engine maker and cookie store set; logged if it isn't there (WebViews then say pages can't be shown).
pub(super) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/KompozWebView")?;
        let m = |name: &CStr, signature: &CStr| env.method(&class, name, signature);
        let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            make: s(c"make", c"(J)Ldev/kompozr/KompozWebView;")?,
            destroy: m(c"destroy", c"()V")?,
            resize: m(c"resize", c"(II)V")?,
            place: m(c"place", c"(FF)V")?,
            pointer: m(c"pointer", c"(IFFZ)V")?,
            scroll: m(c"scroll", c"(FFFF)V")?,
            focus: m(c"focus", c"(Z)V")?,
            load_url: m(c"loadUrl", c"([B[B)V")?,
            load_data: m(c"loadData", c"([B[B[B[B[B)V")?,
            post_url: m(c"postUrl", c"([B[B)V")?,
            go_back: m(c"goBack", c"()V")?,
            go_forward: m(c"goForward", c"()V")?,
            reload: m(c"reload", c"()V")?,
            stop_loading: m(c"stopLoading", c"()V")?,
            evaluate: m(c"evaluate", c"([BJ)V")?,
            apply: m(c"apply", c"(Z[BZZZIZIZ[BIZZZZZZZZIF)V")?,
            set_bridge: m(c"setBridge", c"([B[B)V")?,
            set_console: m(c"setConsole", c"(Z)V")?,
            set_intercepting: m(c"setIntercepting", c"(Z)V")?,
            skip_next: m(c"skipNextDecision", c"()V")?,
            save_state: m(c"saveState", c"()[B")?,
            scroll_offset: m(c"scrollOffset", c"()[I")?,
            restore_state: m(c"restoreState", c"([BII)V")?,
            set_cookie: s(c"setCookie", c"([B[BJ)V")?,
            get_cookies: s(c"getCookies", c"([BJ)V")?,
            remove_all_cookies: s(c"removeAllCookies", c"(J)V")?,
            remove_cookies: s(c"removeCookies", c"([BJ)V")?,
            class: env.new_global(class.object())?,
        };
        env.register_natives(&class, &natives()).then_some(java)
    })();
    let Some(java) = found else {
        log_error("kompoz: KompozWebView isn't there: WebViews can't show pages");
        return;
    };
    let _ = JAVA.set(java);
    set_web_engine_factory(Some(Rc::new(|events: EngineEvents, _: &EngineContext| {
        AndroidWebEngine::new(events).map(|e| Box::new(e) as Box<dyn WebEngine>)
    })));
    set_web_cookie_store(Some(Rc::new(AndroidCookieStore)));
}

/// The UI thread's env and KompozWebView.
fn java() -> Option<(Env<'static>, &'static Java)> {
    Some((VM.get()?.env()?, JAVA.get()?))
}

fn bytes<'a>(env: &Env<'a>, s: &str) -> Option<Local<'a>> {
    env.new_bytes(s.as_bytes())
}

/// An optional string as a `byte[]` argument (null for none).
fn object(local: &Option<Local<'_>>) -> jvalue {
    local.as_ref().map_or(JObject::null(), |l| l.object()).into()
}

/// A WebView's page in an android.webkit.WebView.
struct AndroidWebEngine {
    id: jlong,
    page: Global,
    /// Whether the pointer is down on it.
    pressed: bool,
    /// Whether a mouse hovers over it (told the page as Android's hover events: entered, moved, exited).
    hovering: bool,
}

impl AndroidWebEngine {
    fn new(events: EngineEvents) -> Option<AndroidWebEngine> {
        let (env, java) = java()?;
        let id = next_id();
        let page = env.call_static_object(java.class.object(), java.make, &[id.into()])?;
        let page = env.new_global(page.object())?;
        frame_sinks().get_or_insert_with(HashMap::new).insert(id, events.clone());
        ENGINES.with(|e| e.borrow_mut().insert(id, events));
        Some(AndroidWebEngine { id, page, pressed: false, hovering: false })
    }

    /// `page.method(args)`.
    fn call(&self, method: impl FnOnce(&Java) -> MethodId, args: &[jvalue]) {
        if let Some((env, java)) = java() {
            env.call_void(self.page.object(), method(java), args);
        }
    }
}

impl Drop for AndroidWebEngine {
    fn drop(&mut self) {
        ENGINES.with(|e| e.borrow_mut().remove(&self.id));
        if let Some(sinks) = frame_sinks().as_mut() {
            sinks.remove(&self.id);
        }
        self.call(|j| j.destroy, &[]);
    }
}

impl WebEngine for AndroidWebEngine {
    fn resize(&mut self, width_px: i32, height_px: i32, _: f32) {
        self.call(|j| j.resize, &[width_px.into(), height_px.into()]);
    }
    fn place(&mut self, x_px: f32, y_px: f32) {
        self.call(|j| j.place, &[x_px.into(), y_px.into()]);
    }
    fn load(&mut self, content: &WebContent) {
        let Some((env, java)) = java() else { return };
        let page = self.page.object();
        match content {
            WebContent::Url { url, additional_http_headers } => {
                let mut headers = String::new();
                for (k, v) in additional_http_headers {
                    headers.push_str(&format!("{k}\0{v}\0"));
                }
                let (u, h) = (bytes(&env, url), bytes(&env, &headers));
                env.call_void(page, java.load_url, &[object(&u), object(&h)]);
            }
            WebContent::Data { data, base_url, encoding, mime_type, history_url } => {
                let d = bytes(&env, data);
                let b = base_url.as_deref().and_then(|b| bytes(&env, b));
                let m = bytes(&env, mime_type.as_deref().unwrap_or("text/html"));
                let e = bytes(&env, encoding);
                let h = history_url.as_deref().and_then(|h| bytes(&env, h));
                env.call_void(page, java.load_data, &[object(&d), object(&b), object(&m), object(&e), object(&h)]);
            }
            WebContent::File { file_name, read_type } => {
                // (the app's assets, as the library's Android reads them; else a path)
                let url = match read_type {
                    WebViewFileReadType::ASSET_RESOURCES => format!("file:///android_asset/{file_name}"),
                    WebViewFileReadType::KOMPOZ_RESOURCE_FILES => format!("file://{file_name}"),
                };
                self.load(&WebContent::url(url));
            }
            WebContent::Post { url, post_data } => {
                let (u, d) = (bytes(&env, url), env.new_bytes(post_data));
                env.call_void(page, java.post_url, &[object(&u), object(&d)]);
            }
            WebContent::NavigatorOnly => {}
        }
    }
    fn go_back(&mut self) {
        self.call(|j| j.go_back, &[]);
    }
    fn go_forward(&mut self) {
        self.call(|j| j.go_forward, &[]);
    }
    fn reload(&mut self) {
        self.call(|j| j.reload, &[]);
    }
    fn stop_loading(&mut self) {
        self.call(|j| j.stop_loading, &[]);
    }
    fn evaluate_javascript(&mut self, script: &str, callback: Option<u64>) {
        let Some((env, java)) = java() else { return };
        let s = bytes(&env, script);
        // (the callback's id given back with the result: 0 for none)
        let id = callback.map_or(0, |id| id as jlong);
        env.call_void(self.page.object(), java.evaluate, &[object(&s), id.into()]);
    }
    fn apply_settings(&mut self, s: &WebSettings) {
        let Some((env, java)) = java() else { return };
        let a = &s.android_web_settings;
        let agent = s.custom_user_agent_string.as_deref().and_then(|u| bytes(&env, u));
        let font = bytes(&env, &a.standard_font_family);
        let argb = s.background_color.to_argb() as jint;
        let args: [jvalue; 21] = [
            s.is_java_script_enabled.into(),
            object(&agent),
            s.support_zoom.into(),
            s.allow_file_access_from_file_URLs.into(),
            s.allow_universal_access_from_file_URLs.into(),
            argb.into(),
            a.allow_file_access.into(),
            a.text_zoom.into(),
            a.use_wide_view_port.into(),
            object(&font),
            a.default_font_size.into(),
            a.loads_images_automatically.into(),
            a.is_algorithmic_darkening_allowed.into(),
            a.safe_browsing_enabled.into(),
            a.dom_storage_enabled.into(),
            a.media_playback_requires_user_gesture.into(),
            a.allow_protected_media.into(),
            a.allow_midi_sysex_messages.into(),
            a.hide_default_video_poster.into(),
            a.layer_type.into(),
            (s.zoom_level as jfloat).into(),
        ];
        env.call_void(self.page.object(), java.apply, &args);
    }
    /// A press, a drag and a release as touches (the page scrolls under a finger, as KompozR's own content does); a
    /// pointer moving over it unpressed — a mouse's, a stylus's hover: a touch has none — as Android's hover events
    /// of a mouse (KompozWebView's actions 4 enter, 5 move, 6 exit), as Android's own input sends them: entered
    /// before the first move, exited before a press and as it leaves.
    fn pointer(&mut self, kind: PointerKind, x: f32, y: f32, _: i32, _: KeyModifiers, _: i32) {
        let send = |action: jint| self.call(|j| j.pointer, &[action.into(), x.into(), y.into(), false.into()]);
        let hovering = match kind {
            PointerKind::Press => {
                if self.hovering {
                    send(6);
                }
                send(0);
                false
            }
            PointerKind::Release => {
                send(1);
                false
            }
            PointerKind::Move if self.pressed => {
                send(2);
                false
            }
            PointerKind::Enter | PointerKind::Move => {
                if !self.hovering {
                    send(4);
                }
                if kind == PointerKind::Move {
                    send(5);
                }
                true
            }
            PointerKind::Leave => {
                if self.hovering {
                    send(6);
                }
                false
            }
        };
        self.hovering = hovering;
        self.pressed = kind == PointerKind::Press || (self.pressed && kind != PointerKind::Release);
    }
    fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, _: KeyModifiers) {
        self.call(|j| j.scroll, &[x.into(), y.into(), dx.into(), dy.into()]);
    }
    /// (The page's view has Android's focus while its composable has KompozR's: the keys and the keyboard go to it.)
    fn key(&mut self, _: &KeyEvent) {}
    fn focus(&mut self, focused: bool) {
        self.call(|j| j.focus, &[focused.into()]);
    }
    fn set_js_bridge(&mut self, name: &str) {
        let Some((env, java)) = java() else { return };
        let script = if name.is_empty() { String::new() } else { bridge_script(name, POST) };
        let (n, s) = (bytes(&env, name), bytes(&env, &script));
        env.call_void(self.page.object(), java.set_bridge, &[object(&n), object(&s)]);
    }
    fn set_console_capture(&mut self, capture: bool) {
        self.call(|j| j.set_console, &[capture.into()]);
    }
    fn set_intercepting(&mut self, intercepting: bool) {
        self.call(|j| j.set_intercepting, &[intercepting.into()]);
    }
    fn skip_next_decision(&mut self) {
        self.call(|j| j.skip_next, &[]);
    }
    fn save_state(&mut self) -> Option<Vec<u8>> {
        let (env, java) = java()?;
        let saved = env.call_object(self.page.object(), java.save_state, &[])?;
        env.bytes(saved.object())
    }
    fn scroll_offset(&mut self) -> (i32, i32) {
        let Some((env, java)) = java() else { return (0, 0) };
        let at = env.call_object(self.page.object(), java.scroll_offset, &[]).map(|a| env.ints(a.object()));
        match at.as_deref() {
            Some([x, y]) => (*x, *y),
            _ => (0, 0),
        }
    }
    fn restore_state(&mut self, session: &[u8], scroll: (i32, i32)) {
        let Some((env, java)) = java() else { return };
        let b = env.new_bytes(session);
        env.call_void(self.page.object(), java.restore_state, &[object(&b), scroll.0.into(), scroll.1.into()]);
    }
}

// ---- Cookies ---------------------------------------------------------------------------------------------------------

/// The WebViews' cookies: android.webkit.CookieManager's (its "a=1; b=2" parsed).
struct AndroidCookieStore;

/// `done` kept for KompozWebView's answer; its id.
fn hold(done: impl FnOnce(Option<String>) + 'static) -> jlong {
    let id = next_id();
    COOKIES_DONE.with(|d| d.borrow_mut().insert(id, Box::new(done)));
    id
}

/// Calls the static cookie method `method` with `url` (none: no URL) and the answer's id; without Java, done now.
fn cookie_call(method: impl FnOnce(&Java) -> MethodId, url: Option<&str>, extra: Option<&str>, done: jlong) {
    let Some((env, java)) = java() else {
        if let Some(f) = COOKIES_DONE.with(|d| d.borrow_mut().remove(&done)) {
            f(None);
        }
        return;
    };
    let u = url.and_then(|u| bytes(&env, u));
    let x = extra.and_then(|x| bytes(&env, x));
    let mut args = Vec::new();
    if u.is_some() {
        args.push(object(&u));
    }
    if x.is_some() {
        args.push(object(&x));
    }
    args.push(done.into());
    if !env.call_static_void(java.class.object(), method(java), &args)
        && let Some(f) = COOKIES_DONE.with(|d| d.borrow_mut().remove(&done))
    {
        f(None);
    }
}

impl WebCookieStore for AndroidCookieStore {
    fn set(&self, url: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>) {
        let id = hold(move |_| done());
        cookie_call(|j| j.set_cookie, Some(url), Some(&cookie.to_string()), id);
    }
    fn get(&self, url: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>) {
        let id = hold(move |text| done(cookie_header(text.as_deref().unwrap_or(""))));
        cookie_call(|j| j.get_cookies, Some(url), None, id);
    }
    fn remove_all(&self, done: Box<dyn FnOnce() + Send>) {
        let id = hold(move |_| done());
        cookie_call(|j| j.remove_all_cookies, None, None, id);
    }
    fn remove(&self, url: &str, done: Box<dyn FnOnce() + Send>) {
        let id = hold(move |_| done());
        cookie_call(|j| j.remove_cookies, Some(url), None, id);
    }
}

// ---- KompozWebView's natives ---------------------------------------------------------------------------------------

fn natives() -> Vec<super::jni::JNINativeMethod> {
    vec![
        native(c"nativeFrame", c"(JLjava/nio/ByteBuffer;III)V", native_frame as *mut c_void),
        native(c"nativeLoading", c"(JFZ)V", native_loading as *mut c_void),
        native(c"nativeTitle", c"(J[B)V", native_title as *mut c_void),
        native(c"nativeUrl", c"(J[B)V", native_url as *mut c_void),
        native(c"nativeHistory", c"(JZZ)V", native_history as *mut c_void),
        native(c"nativeError", c"(JI[BZ)V", native_error as *mut c_void),
        native(c"nativeMessage", c"(J[B)V", native_message as *mut c_void),
        native(c"nativeJsResult", c"(JJ[B)V", native_js_result as *mut c_void),
        native(c"nativeConsole", c"(J[B[B[BI)V", native_console as *mut c_void),
        native(c"nativeNavigation", c"(J[B[BZZ[B)Z", native_navigation as *mut c_void),
        native(c"nativeCookiesDone", c"(J[B)V", native_cookies_done as *mut c_void),
        native(c"nativeBringIntoView", c"(JIIII)V", native_bring_into_view as *mut c_void),
        native(c"nativeCursor", c"(JI)V", native_cursor as *mut c_void),
    ]
}

/// `f` with engine `id`'s reports (while it is there).
fn with_events(id: jlong, f: impl FnOnce(&EngineEvents)) {
    let events = ENGINES.with(|e| e.borrow().get(&id).cloned());
    if let Some(events) = events {
        f(&events);
    }
}

extern "system" fn native_frame(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    pixels: JObject,
    w: jint,
    h: jint,
    stride: jint,
) {
    // (on KompozWebView's frames thread: the frame made as the WebView's image keeps it here, the UI thread only
    // takes it)
    guard("KompozWebView.nativeFrame", (), || {
        let Some(events) = frame_sinks().as_ref().and_then(|s| s.get(&id).cloned()) else { return };
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let Some(data) = env.direct_buffer(pixels) else { return };
        let (w, h, stride) = (w.max(0) as usize, h.max(0) as usize, stride.max(0) as usize);
        if w == 0 || h == 0 || stride < w * 4 || data.len() < stride * (h - 1) + w * 4 {
            return;
        }
        // (premultiplied RGBA already: the surface's canvas draws premultiplied)
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            rgba[y * w * 4..(y + 1) * w * 4].copy_from_slice(&data[y * stride..y * stride + w * 4]);
        }
        events.frame(WebFrame::premultiplied(w as i32, h as i32, rgba).kept());
    });
}

extern "system" fn native_loading(_: *mut JNIEnv, _: JObject, id: jlong, progress: jfloat, finished: jboolean) {
    guard("KompozWebView.nativeLoading", (), || {
        let state = if finished != 0 { LoadingState::Finished } else { LoadingState::Loading { progress } };
        with_events(id, |e| e.loading(state));
    });
}

extern "system" fn native_title(raw: *mut JNIEnv, _: JObject, id: jlong, title: JObject) {
    guard("KompozWebView.nativeTitle", (), || {
        // SAFETY: the env of this native call.
        let title = unsafe { env(raw) }.utf8(title).unwrap_or_default();
        with_events(id, |e| e.title_changed(title));
    });
}

extern "system" fn native_url(raw: *mut JNIEnv, _: JObject, id: jlong, url: JObject) {
    guard("KompozWebView.nativeUrl", (), || {
        // SAFETY: the env of this native call.
        let url = unsafe { env(raw) }.utf8(url).unwrap_or_default();
        with_events(id, |e| e.url_changed(url));
    });
}

extern "system" fn native_history(_: *mut JNIEnv, _: JObject, id: jlong, back: jboolean, forward: jboolean) {
    guard("KompozWebView.nativeHistory", (), || with_events(id, |e| e.history_changed(back != 0, forward != 0)));
}

extern "system" fn native_error(raw: *mut JNIEnv, _: JObject, id: jlong, code: jint, what: JObject, main: jboolean) {
    guard("KompozWebView.nativeError", (), || {
        // SAFETY: the env of this native call.
        let what = unsafe { env(raw) }.utf8(what).unwrap_or_default();
        with_events(id, |e| e.error(WebViewError::new(code, what, main != 0)));
    });
}

extern "system" fn native_message(raw: *mut JNIEnv, _: JObject, id: jlong, message: JObject) {
    guard("KompozWebView.nativeMessage", (), || {
        // SAFETY: the env of this native call.
        let message = unsafe { env(raw) }.utf8(message).unwrap_or_default();
        match page_message(&message) {
            Some(PageMessage::Bridge(json)) => with_events(id, |e| e.js_message(json)),
            Some(PageMessage::Console { level, content, source_id, line_number }) => {
                with_events(id, |e| e.console(level, content, source_id, line_number))
            }
            // (Android keeps the page's scroll itself: WebView.getScrollX/Y; its cursor comes as the WebView's
            // pointer icon: nativeCursor)
            Some(PageMessage::Scroll(..) | PageMessage::Cursor(..)) | None => {}
        }
    });
}

extern "system" fn native_js_result(raw: *mut JNIEnv, _: JObject, id: jlong, callback: jlong, value: JObject) {
    guard("KompozWebView.nativeJsResult", (), || {
        // SAFETY: the env of this native call.
        let value = unsafe { env(raw) }.utf8(value).unwrap_or_default();
        with_events(id, |e| e.js_result(callback as u64, value));
    });
}

extern "system" fn native_console(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    level: JObject,
    content: JObject,
    source: JObject,
    line: jint,
) {
    guard("KompozWebView.nativeConsole", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let (level, content, source) = (env.utf8(level), env.utf8(content), env.utf8(source));
        with_events(id, |e| e.console(level.unwrap_or_default(), content.unwrap_or_default(), source, line));
    });
}

/// Whether the page may go to the request (the interceptor's answer, asked synchronously as
/// `shouldOverrideUrlLoading` must answer: true lets it go).
extern "system" fn native_navigation(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    url: JObject,
    headers: JObject,
    main: jboolean,
    redirect: jboolean,
    method: JObject,
) -> jboolean {
    guard("KompozWebView.nativeNavigation", 1, || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let mut map = BTreeMap::new();
        let text = env.utf8(headers).unwrap_or_default();
        let parts: Vec<&str> = text.split('\0').collect();
        for pair in parts.as_chunks::<2>().0 {
            map.insert(pair[0].to_string(), pair[1].to_string());
        }
        let request = WebRequest {
            url: env.utf8(url).unwrap_or_default(),
            headers: map,
            is_for_main_frame: main != 0,
            is_redirect: redirect != 0,
            method: env.utf8(method).filter(|m| !m.is_empty()).unwrap_or_else(|| "GET".into()),
        };
        let decided = Arc::new(Mutex::new(None::<bool>));
        let d = decided.clone();
        with_events(id, |e| {
            e.navigation(request, move |allow| *d.lock().unwrap_or_else(|e| e.into_inner()) = Some(allow))
        });
        // (decided at once on the UI thread; a WebView busy as it came lets it go, as WebView would)
        let allow = decided.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(true);
        jboolean::from(allow)
    })
}

/// What the page asks to show (px from its top left: the caret typed at), to the WebView's scrollables.
extern "system" fn native_bring_into_view(_: *mut JNIEnv, _: JObject, id: jlong, x: jint, y: jint, w: jint, h: jint) {
    guard("KompozWebView.nativeBringIntoView", (), || {
        let r = kompoz_graphics::Rect::new(x as f32, y as f32, (x + w) as f32, (y + h) as f32);
        with_events(id, |e| e.bring_into_view(r));
    });
}

/// The cursor the page asks for (the WebView's pointer icon, as KompozWebView found its `PointerIcon.TYPE_*`), the
/// WebView's hover icon: KompozR's view shows it over the WebView, as its own hover icon.
extern "system" fn native_cursor(_: *mut JNIEnv, _: JObject, id: jlong, r#type: jint) {
    guard("KompozWebView.nativeCursor", (), || with_events(id, |e| e.cursor(icon_of_type(r#type))));
}

/// An Android `PointerIcon.TYPE_*` as KompozR's icon (what KompozR's view shows of it: text_input's mapping back,
/// the nearest where KompozR has none of its own — the default for a help's, a context menu's, a zoom's, an image's).
fn icon_of_type(r#type: jint) -> PointerIcon {
    match r#type {
        1002 | 1020 | 1021 => PointerIcon::Hand, // TYPE_HAND, TYPE_GRAB, TYPE_GRABBING
        1004 => PointerIcon::Wait,               // TYPE_WAIT
        1006 | 1007 => PointerIcon::Crosshair,   // TYPE_CELL, TYPE_CROSSHAIR
        1008 | 1009 => PointerIcon::Text,        // TYPE_TEXT, TYPE_VERTICAL_TEXT
        1012 => PointerIcon::NotAllowed,         // TYPE_NO_DROP
        1013 => PointerIcon::Move,               // TYPE_ALL_SCROLL
        1014 => PointerIcon::ResizeHorizontal,   // TYPE_HORIZONTAL_DOUBLE_ARROW
        1015 => PointerIcon::ResizeVertical,     // TYPE_VERTICAL_DOUBLE_ARROW
        1022 => PointerIcon::Handwriting,        // TYPE_HANDWRITING
        _ => PointerIcon::Default,
    }
}

extern "system" fn native_cookies_done(raw: *mut JNIEnv, _: JObject, done: jlong, cookies: JObject) {
    guard("KompozWebView.nativeCookiesDone", (), || {
        // SAFETY: the env of this native call.
        let text = unsafe { env(raw) }.utf8(cookies);
        if let Some(f) = COOKIES_DONE.with(|d| d.borrow_mut().remove(&done)) {
            f(text);
        }
    });
}
