//! The WebView's engine on Windows: Microsoft Edge WebView2 (C++ Kompoz's has none here: this is KompozR's own),
//! its controller's window laid over the app's where the WebView is — nothing of the app's drawn over it, cut to a
//! rectangle (the part of the WebView that shows), its input Windows' own (the page's view takes the mouse, the
//! keyboard and the input methods itself: the WebView's pointer, key and scroll calls are a drawing engine's).
//!
//! The WebView2 runtime is the system's (Windows 11 and updated Windows 10 have it; an app may ship the SDK's
//! `WebView2Loader.dll` beside it instead: `loader`); without either, WebViews say pages can't be shown here. One
//! environment for the process (its browser process, its profile in its user data folder: the cookies the app's
//! WebViews share), one controller each, made asynchronously: what a WebView asks before its controller is there waits
//! for it, in order.
//!
//! How each part maps:
//! - the page's place: a child window of the app's (`KompozWebView`) over the visible part, the controller's
//!   bounds the whole page offset in it (Windows clips a child window to its parent: the cut); hidden (and the
//!   controller's `IsVisible` off, its rendering paused) when none of it shows; WebView2 told as the app's window
//!   moves (`NotifyParentWindowPositionChanged`, its dropdowns' places);
//! - loading: `NavigationStarting` (0.1), `ContentLoading` (0.5), `NavigationCompleted` (done; a failure its
//!   `WebErrorStatus` as the error, a navigation cancelled being none), `SourceChanged`, `DocumentTitleChanged`,
//!   `HistoryChanged`;
//! - what is shown: a URL with headers and a post through `NavigateWithWebResourceRequest` (its body a memory
//!   stream), HTML by `NavigateToString`, HTML at a base URL served at that URL (`WebResourceRequested`: the page's
//!   origin and relative links the base's, as Android's `loadDataWithBaseURL`), a file by its `file:` URL;
//! - the JS bridge, the console and the scroll's tracking: scripts given every page as it is created
//!   (`AddScriptToExecuteOnDocumentCreated`) and the page shown now, posting to the app through
//!   `window.chrome.webview.postMessage` (`WebMessageReceived`; `webview_overlay`'s channel); a script's result
//!   `ExecuteScript`'s JSON;
//! - interception: `NavigationStarting` asks the app (the WebView decides at once on the UI thread): stopped by
//!   its `Cancel`; one decided later (the WebView busy as it came) is cancelled, then loaded again by its URL if
//!   allowed (a form's post then a GET: NavigationStarting has no deferral to wait with);
//! - a popup (`window.open`, a link to `_blank`): never a window of WebView2's own; loaded in the WebView itself
//!   with `DesktopWebSettings.disable_popup_windows`, as C++'s WPE engine;
//! - settings: scripts, the user agent (`ICoreWebView2Settings2`), the zoom (the controller's factor), pinch and
//!   Ctrl+wheel zoom, the background (`ICoreWebView2Controller2`: WebView2 takes only opaque or fully transparent
//!   ones). The file access settings have no WebView2 counterpart (its `file:` pages are never given other files);
//! - the saved state: WebView2 has no session to give or take, so what it keeps is the page alone — its URL (or the
//!   HTML it was given, and its base URL) and its scroll; its back and forward history is lost;
//! - cookies: WebView2's cookie manager (`ICoreWebView2_2::CookieManager`, the profile's), through a hidden
//!   controller of the store's own (`cookies`).

#![allow(unsafe_code)]

mod com;
mod cookies;
mod loader;

use self::com::*;
use super::sys;
use crate::webview_overlay::{
    OnThread, POST_CONTENT_TYPE, PageMessage, Session, bridge_script, console_script, file_path, file_url,
    page_message, scroll_script, scroll_to_script,
};
use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use ::windows::Win32::System::Com::{CoTaskMemFree, IStream};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use ::windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SHCreateMemStream, SetWindowSubclass};
use ::windows::Win32::UI::WindowsAndMessaging as wm;
use ::windows_core::{BOOL, HRESULT, Interface, PCWSTR, PWSTR};
use kompoz_graphics::IntRect;
use kompoz_ui::input::{KeyEvent, KeyModifiers};
use kompoz_ui::platform::NativeWindow;
use kompoz_webview::engine::{
    EngineContext, EngineEvents, PointerKind, WebEngine, set_web_cookie_store, set_web_engine_factory,
};
use kompoz_webview::{LoadingState, WebContent, WebRequest, WebSettings, WebViewError};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};

/// The channel the page's scripts post through.
const POST: &str = "window.chrome.webview.postMessage";
/// The container's message: what waited for the engine (or for an event's handling to end) run now.
const WM_RUN: u32 = wm::WM_APP + 0x4b57;
const CLASS: &str = "KompozWebView";

/// WebView2 as the platform's engine and cookie store, set as the Windows platform starts (on the UI thread).
pub(super) fn install() {
    set_web_engine_factory(Some(Rc::new(|events, context: &EngineContext| {
        WebView2Engine::new(events, context).map(|e| Box::new(e) as Box<dyn WebEngine>)
    })));
    set_web_cookie_store(Some(Rc::new(cookies::WebView2Cookies)));
}

/// The engine and the store let go of as the platform ends.
pub(super) fn uninstall() {
    set_web_engine_factory(None);
    set_web_cookie_store(None);
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A string WebView2 gave (its memory freed: `CoTaskMemFree`, as its out strings are).
fn take_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: a 0-terminated string of WebView2's, read once, then freed as its API says.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// A string property of WebView2's (`get_…(LPWSTR*)`), none where it fails.
fn string_of(get: impl FnOnce(*mut PWSTR) -> HRESULT) -> Option<String> {
    let mut p = PWSTR::null();
    get(&mut p).is_ok().then(|| take_string(p))
}

/// A BOOL property of WebView2's, false where it fails.
fn bool_of(get: impl FnOnce(*mut BOOL) -> HRESULT) -> bool {
    let mut b = BOOL(0);
    get(&mut b).is_ok() && b.as_bool()
}

/// An interface WebView2 gave through an out pointer (`get_…(IFoo**)`): owned by the caller.
fn interface_of<T: Interface>(get: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Option<T> {
    let mut p = std::ptr::null_mut();
    if get(&mut p).is_err() || p.is_null() {
        return None;
    }
    // SAFETY: WebView2 handed over a reference of this interface (its out parameter's type).
    Some(unsafe { T::from_raw(p) })
}

/// A memory stream of `bytes` (a post's body, a page's).
fn stream_of(bytes: &[u8]) -> Option<IStream> {
    // SAFETY: the bytes are copied into the stream.
    unsafe { SHCreateMemStream(Some(bytes)) }
}

/// What a `WebErrorStatus` is (`COREWEBVIEW2_WEB_ERROR_STATUS`).
fn error_name(status: i32) -> &'static str {
    match status {
        1 => "the certificate's common name is incorrect",
        2 => "the certificate has expired",
        3 => "the client certificate contains errors",
        4 => "the certificate has been revoked",
        5 => "the certificate is invalid",
        6 => "the server is unreachable",
        7 => "the connection timed out",
        8 => "the server's HTTP response was invalid",
        9 => "the connection was aborted",
        10 => "the connection was reset",
        11 => "the network was disconnected",
        12 => "the connection couldn't be made",
        13 => "the host name couldn't be resolved",
        14 => "the operation was canceled",
        15 => "the redirect failed",
        16 => "an unexpected error occurred",
        17 => "the server asked for valid authentication credentials",
        18 => "a proxy server asked for valid authentication credentials",
        _ => "the load failed",
    }
}

/// What the WebView2 objects of a WebView are, once its controller is made.
struct Web {
    env: ICoreWebView2Environment,
    controller: ICoreWebView2Controller,
    web: ICoreWebView2,
}

impl Web {
    fn navigate(&self, url: &str) {
        let w = wide(url);
        // SAFETY: the string lives through the call (WebView2 copies it).
        let _ = unsafe { self.web.Navigate(PCWSTR(w.as_ptr())) };
    }

    /// A request of `method` with `headers` (and a body) navigated to (WebView2's way to send them).
    fn navigate_with(&self, url: &str, method: &str, body: Option<&[u8]>, headers: &str) {
        let (Ok(env2), Ok(web2)) = (self.env.cast::<ICoreWebView2Environment2>(), self.web.cast::<ICoreWebView2_2>())
        else {
            // (a runtime before ICoreWebView2_2: the URL alone)
            return self.navigate(url);
        };
        let stream = body.and_then(stream_of);
        let (u, m, h) = (wide(url), wide(method), wide(headers));
        let request: Option<ICoreWebView2WebResourceRequest> = interface_of(|out| {
            // SAFETY: the strings and the stream live through the call (WebView2 copies or references them).
            unsafe {
                env2.CreateWebResourceRequest(
                    PCWSTR(u.as_ptr()),
                    PCWSTR(m.as_ptr()),
                    stream.as_ref().map_or(std::ptr::null_mut(), |s| s.as_raw()),
                    PCWSTR(h.as_ptr()),
                    out,
                )
            }
        });
        match request {
            Some(r) => {
                // SAFETY: the request is alive through the call.
                let _ = unsafe { web2.NavigateWithWebResourceRequest(r.as_raw()) };
            }
            None => self.navigate(url),
        }
    }

    /// `script` run in the page shown, its result (JSON; empty if it threw) to `done`.
    fn execute(&self, script: &str, done: impl Fn(Option<String>) + 'static) {
        let w = wide(script);
        let handler = ExecuteScriptCompleted::make(move |code, result| {
            let json = (code.is_ok() && !result.is_null())
                // SAFETY: WebView2's string, alive through the call.
                .then(|| unsafe { result.to_string() }.unwrap_or_default());
            done(json);
            HRESULT(0)
        });
        // SAFETY: the script lives through the call; the handler is AddRef'ed by WebView2.
        let _ = unsafe { self.web.ExecuteScript(PCWSTR(w.as_ptr()), handler.as_raw()) };
    }

    fn settings(&self) -> Option<ICoreWebView2Settings> {
        // SAFETY: an out pointer of the interface's type.
        interface_of(|out| unsafe { self.web.get_Settings(out) })
    }
}

/// A script given every page, and its id once WebView2 says it (what removes it); removed before the id came: removed
/// as it comes.
#[derive(Default)]
struct ScriptSlot {
    id: RefCell<Option<String>>,
    removed: Cell<bool>,
}

/// HTML served at a base URL (`WebContent.Data` with one): the page's request for it answered with it.
struct Served {
    url: String,
    filter: String,
    data: String,
    content_type: String,
}

/// A command for WebView2, run once the controller is there (and no event of it is being handled).
type Command = Box<dyn FnOnce(&Rc<Inner>, &Web)>;

/// The engine's state, on the UI thread (its WebView2 handlers hold it weakly).
struct Inner {
    events: EngineEvents,
    parent: HWND,
    container: HWND,
    web: RefCell<Option<Rc<Web>>>,
    gone: Cell<bool>,
    queue: RefCell<VecDeque<Command>>,
    posted: Cell<bool>,
    /// The WebView2 events being handled (commands meanwhile wait for the loop: WebView2's calls aren't made from
    /// inside its own handlers).
    handling: Cell<u32>,
    at: Cell<(f32, f32)>,
    size: Cell<(i32, i32)>,
    visible: Cell<Option<IntRect>>,
    intercepting: Cell<bool>,
    skip_next: Cell<bool>,
    popups_here: Cell<bool>,
    bridge: RefCell<Option<Rc<ScriptSlot>>>,
    console: RefCell<Option<Rc<ScriptSlot>>>,
    default_user_agent: RefCell<Option<String>>,
    served: RefCell<Option<Served>>,
    /// The HTML last shown by `NavigateToString` (what a page of `about:blank` is, for the saved state).
    data: RefCell<Option<String>>,
    /// What the page is (the saved state's).
    shown: RefCell<Option<Session>>,
    scroll: Cell<(i32, i32)>,
    scroll_back: Cell<Option<(i32, i32)>>,
}

impl Inner {
    /// `f` with the WebView2 objects: now if they are there and no event is being handled, else in turn.
    fn act(self: &Rc<Self>, f: impl FnOnce(&Rc<Inner>, &Web) + 'static) {
        let web = self.web.borrow().clone();
        match web {
            Some(web) if self.handling.get() == 0 && self.queue.borrow().is_empty() => f(self, &web),
            _ => {
                self.queue.borrow_mut().push_back(Box::new(f));
                if web.is_some() {
                    self.post_run();
                }
            }
        }
    }

    fn post_run(&self) {
        if !self.posted.replace(true) {
            // SAFETY: a message to the engine's own window (gone: nothing).
            let _ = unsafe { wm::PostMessageW(Some(self.container), WM_RUN, WPARAM(0), LPARAM(0)) };
        }
    }

    /// What waited, run in order.
    fn run_queued(self: &Rc<Self>) {
        self.posted.set(false);
        let Some(web) = self.web.borrow().clone() else { return };
        loop {
            let next = self.queue.borrow_mut().pop_front();
            let Some(f) = next else { break };
            f(self, &web);
        }
    }

    /// `f` handling an event of WebView2's (commands meanwhile wait their turn).
    fn handling<R>(self: &Rc<Self>, f: impl FnOnce() -> R) -> R {
        struct Done<'a>(&'a Inner);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                let n = self.0.handling.get() - 1;
                self.0.handling.set(n);
                if n == 0 && !self.0.queue.borrow().is_empty() && self.0.web.borrow().is_some() {
                    self.0.post_run();
                }
            }
        }
        self.handling.set(self.handling.get() + 1);
        let _done = Done(self);
        f()
    }

    /// The container over the part of the page that shows, the page in it (hidden when none shows).
    fn lay_out(&self) {
        let (x, y) = self.at.get();
        let (w, h) = self.size.get();
        let part = self.visible.get().filter(|v| v.right > v.left && v.bottom > v.top && w > 0 && h > 0);
        let web = self.web.borrow().clone();
        // (nothing shown before the controller is there: its window would be an empty hole meanwhile)
        let part = part.filter(|_| web.is_some());
        match part {
            None => {
                // SAFETY: the engine's own window.
                let _ = unsafe { wm::ShowWindow(self.container, wm::SW_HIDE) };
                if let Some(web) = web {
                    // SAFETY: a property of the controller's.
                    let _ = unsafe { web.controller.put_IsVisible(BOOL(0)) };
                }
            }
            Some(v) => {
                // SAFETY: the engine's own window, placed among the app's window's children, on top.
                let _ = unsafe {
                    wm::SetWindowPos(
                        self.container,
                        Some(wm::HWND_TOP),
                        x.round() as i32 + v.left,
                        y.round() as i32 + v.top,
                        v.right - v.left,
                        v.bottom - v.top,
                        wm::SWP_NOACTIVATE | wm::SWP_SHOWWINDOW,
                    )
                };
                if let Some(web) = web {
                    let bounds = RECT { left: -v.left, top: -v.top, right: w - v.left, bottom: h - v.top };
                    // SAFETY: properties of the controller's.
                    unsafe {
                        let _ = web.controller.put_Bounds(bounds);
                        let _ = web.controller.put_IsVisible(BOOL(1));
                    }
                }
            }
        }
    }

    /// A script given every page from now on (and the page shown now), in `slot` (the one there before removed);
    /// none: removed.
    fn set_script(self: &Rc<Self>, slot: fn(&Inner) -> &RefCell<Option<Rc<ScriptSlot>>>, js: Option<String>) {
        self.act(move |inner, web| {
            if let Some(old) = slot(inner).borrow_mut().take() {
                match old.id.borrow().as_deref() {
                    Some(id) => {
                        let w = wide(id);
                        // SAFETY: the id lives through the call.
                        let _ = unsafe { web.web.RemoveScriptToExecuteOnDocumentCreated(PCWSTR(w.as_ptr())) };
                    }
                    None => old.removed.set(true),
                }
            }
            let Some(js) = js else { return };
            let added = Rc::new(ScriptSlot::default());
            *slot(inner).borrow_mut() = Some(added.clone());
            add_script(web, &js, Some(added));
            web.execute(&js, |_| {});
        });
    }

    /// Whatever is served at a base URL no more.
    fn stop_serving(&self, web: &Web) {
        if let Some(served) = self.served.borrow_mut().take() {
            let w = wide(&served.filter);
            // SAFETY: the filter lives through the call.
            let _ = unsafe { web.web.RemoveWebResourceRequestedFilter(PCWSTR(w.as_ptr()), WEB_RESOURCE_CONTEXT_ALL) };
        }
    }

    fn load_now(self: &Rc<Self>, web: &Web, content: &WebContent) {
        self.stop_serving(web);
        match content {
            WebContent::Url { url, additional_http_headers } => {
                if additional_http_headers.is_empty() {
                    web.navigate(url);
                } else {
                    let headers: String =
                        additional_http_headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
                    web.navigate_with(url, "GET", None, &headers);
                }
            }
            WebContent::Data { data, base_url: None, .. } => {
                *self.data.borrow_mut() = Some(data.clone());
                let w = wide(data);
                // SAFETY: the HTML lives through the call (WebView2 copies it).
                let _ = unsafe { web.web.NavigateToString(PCWSTR(w.as_ptr())) };
            }
            WebContent::Data { data, base_url: Some(base), encoding, mime_type, .. } => {
                let filter = format!("{}*", base.trim_end_matches('/'));
                let w = wide(&filter);
                // SAFETY: the filter lives through the call.
                let _ = unsafe { web.web.AddWebResourceRequestedFilter(PCWSTR(w.as_ptr()), WEB_RESOURCE_CONTEXT_ALL) };
                *self.served.borrow_mut() = Some(Served {
                    url: base.clone(),
                    filter,
                    data: data.clone(),
                    content_type: format!("{}; charset={encoding}", mime_type.as_deref().unwrap_or("text/html")),
                });
                web.navigate(base);
            }
            WebContent::File { file_name, .. } => {
                web.navigate(&file_url(&file_path(file_name).to_string_lossy()));
            }
            WebContent::Post { url, post_data } => {
                web.navigate_with(url, "POST", Some(post_data), &format!("Content-Type: {POST_CONTENT_TYPE}\r\n"));
            }
            WebContent::NavigatorOnly => {}
        }
    }

    /// The page's URL now, and what the saved state keeps of it.
    fn source_changed(self: &Rc<Self>, web: &Web) {
        // SAFETY: an out string of the WebView's.
        let url = string_of(|p| unsafe { web.web.get_Source(p) }).unwrap_or_default();
        let served = self.served.borrow().as_ref().filter(|s| same_url(&s.url, &url)).map(|s| s.data.clone());
        let shown = match served {
            Some(data) => Session::Data { data, base_url: Some(url.clone()) },
            None if url == "about:blank" || url.starts_with("data:") => match self.data.borrow().clone() {
                Some(data) => Session::Data { data, base_url: None },
                None => Session::Url(url.clone()),
            },
            None => Session::Url(url.clone()),
        };
        *self.shown.borrow_mut() = Some(shown);
        self.events.url_changed(url);
    }
}

/// Two URLs the same but for a trailing slash (Chromium's way of writing `https://host`).
fn same_url(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// `js` given every page from now on; its id kept in `slot` (or removed at once if it was removed meanwhile).
fn add_script(web: &Web, js: &str, slot: Option<Rc<ScriptSlot>>) {
    let w = wide(js);
    let core = web.web.clone();
    let handler = AddScriptCompleted::make(move |code, id| {
        if code.is_err() || id.is_null() {
            return HRESULT(0);
        }
        // SAFETY: WebView2's string, alive through the call.
        let id = unsafe { id.to_string() }.unwrap_or_default();
        if let Some(slot) = &slot {
            if slot.removed.get() {
                let w = wide(&id);
                // SAFETY: the id lives through the call.
                let _ = unsafe { core.RemoveScriptToExecuteOnDocumentCreated(PCWSTR(w.as_ptr())) };
            } else {
                *slot.id.borrow_mut() = Some(id);
            }
        }
        HRESULT(0)
    });
    // SAFETY: the script lives through the call; the handler is AddRef'ed by WebView2.
    let _ = unsafe { web.web.AddScriptToExecuteOnDocumentCreated(PCWSTR(w.as_ptr()), handler.as_raw()) };
}

/// The WebView2 engine of a WebView.
pub(super) struct WebView2Engine {
    inner: Rc<Inner>,
}

impl WebView2Engine {
    /// An engine over `context`'s window (none: not a Win32 window, or no WebView2 here).
    fn new(events: EngineEvents, context: &EngineContext) -> Option<WebView2Engine> {
        let Some(NativeWindow::Win32 { hwnd }) = context.window else { return None };
        if !loader::available() {
            return None;
        }
        let parent = HWND(hwnd as *mut c_void);
        let container = make_container(parent)?;
        let inner = Rc::new(Inner {
            events,
            parent,
            container,
            web: RefCell::new(None),
            gone: Cell::new(false),
            queue: RefCell::new(VecDeque::new()),
            posted: Cell::new(false),
            handling: Cell::new(0),
            at: Cell::new((0.0, 0.0)),
            size: Cell::new((-1, -1)),
            visible: Cell::new(None),
            intercepting: Cell::new(false),
            skip_next: Cell::new(false),
            popups_here: Cell::new(false),
            bridge: RefCell::new(None),
            console: RefCell::new(None),
            default_user_agent: RefCell::new(None),
            served: RefCell::new(None),
            data: RefCell::new(None),
            shown: RefCell::new(None),
            scroll: Cell::new((0, 0)),
            scroll_back: Cell::new(None),
        });
        let weak = Box::into_raw(Box::new(Rc::downgrade(&inner)));
        // SAFETY: the container's user data is the engine's weak reference, freed at its WM_NCDESTROY; the app's
        // window subclassed (its moves told to WebView2) until the engine goes, by the container's id.
        unsafe {
            wm::SetWindowLongPtrW(container, wm::GWLP_USERDATA, weak as isize);
            let _ = SetWindowSubclass(parent, Some(parent_moved), container.0 as usize, container.0 as usize);
            // (the app's drawing leaves the engine's window alone)
            let style = wm::GetWindowLongPtrW(parent, wm::GWL_STYLE);
            wm::SetWindowLongPtrW(parent, wm::GWL_STYLE, style | wm::WS_CLIPCHILDREN.0 as isize);
        }
        let w = Rc::downgrade(&inner);
        loader::with_environment(move |env| {
            let Some(inner) = w.upgrade() else { return };
            match env {
                Ok(env) => create_controller(&inner, env),
                Err(why) => inner.events.error(WebViewError::new(-1, why, true)),
            }
        });
        Some(WebView2Engine { inner })
    }
}

/// The engine's own child window of the app's (hidden until part of the page shows).
fn make_container(parent: HWND) -> Option<HWND> {
    let class = wide(CLASS);
    // SAFETY: the class's strings live through the calls (RegisterClassExW copies them); the procedure is a plain
    // function alive for the process's life; the window is the UI thread's.
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null()).ok()?;
        let c = wm::WNDCLASSEXW {
            cbSize: std::mem::size_of::<wm::WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(container_procedure),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = wm::RegisterClassExW(&c);
        wm::CreateWindowExW(
            wm::WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR::null(),
            wm::WS_CHILD | wm::WS_CLIPCHILDREN | wm::WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}

/// The engine of a container window (its user data), if it is still there.
fn engine_of(hwnd: HWND) -> Option<Rc<Inner>> {
    // SAFETY: the container's user data is a `Box<Weak<Inner>>` of the engine's (0 before it is set, and after it is
    // freed).
    unsafe {
        let p = wm::GetWindowLongPtrW(hwnd, wm::GWLP_USERDATA) as *const Weak<Inner>;
        p.as_ref().and_then(Weak::upgrade)
    }
}

unsafe extern "system" fn container_procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_RUN => {
            sys::catch_panic((), || {
                if let Some(inner) = engine_of(hwnd) {
                    inner.run_queued();
                }
            });
            LRESULT(0)
        }
        wm::WM_NCDESTROY => {
            // SAFETY: the user data set at the engine's making, freed once, here.
            unsafe {
                let p = wm::SetWindowLongPtrW(hwnd, wm::GWLP_USERDATA, 0) as *mut Weak<Inner>;
                if !p.is_null() {
                    drop(Box::from_raw(p));
                }
                wm::DefWindowProcW(hwnd, message, w, l)
            }
        }
        // SAFETY: Windows' own handling of the rest.
        _ => unsafe { wm::DefWindowProcW(hwnd, message, w, l) },
    }
}

/// The app's window moved: WebView2 told (where its dropdowns and the like go), each engine's own subclass.
unsafe extern "system" fn parent_moved(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _id: usize,
    container: usize,
) -> LRESULT {
    if message == wm::WM_MOVE || message == wm::WM_WINDOWPOSCHANGED {
        sys::catch_panic((), || {
            if let Some(inner) = engine_of(HWND(container as *mut c_void))
                && let Some(web) = inner.web.borrow().clone()
            {
                // SAFETY: a method of the controller's.
                let _ = unsafe { web.controller.NotifyParentWindowPositionChanged() };
            }
        });
    }
    // SAFETY: the next procedure of the chain.
    unsafe { DefSubclassProc(hwnd, message, w, l) }
}

/// The controller made over the engine's window; its events handled, what waited run.
fn create_controller(inner: &Rc<Inner>, env: &ICoreWebView2Environment) {
    let w = Rc::downgrade(inner);
    let env_kept = env.clone();
    let handler = ControllerCompleted::make(move |code, result| {
        // SAFETY: the controller WebView2 hands the handler, borrowed for the call: cloned (AddRef) to keep.
        let controller = (code.is_ok() && !result.is_null())
            .then(|| unsafe { ICoreWebView2Controller::from_raw_borrowed(&result) }.cloned())
            .flatten();
        let Some(inner) = w.upgrade().filter(|i| !i.gone.get()) else {
            if let Some(c) = controller {
                // SAFETY: a method of the controller's (its WebView gone meanwhile).
                let _ = unsafe { c.Close() };
            }
            return HRESULT(0);
        };
        let Some(controller) = controller else {
            let why = format!("WebView2's controller couldn't be made ({:#010x})", code.0);
            inner.events.error(WebViewError::new(code.0, why, true));
            return HRESULT(0);
        };
        // SAFETY: an out pointer of the interface's type.
        let Some(web) = interface_of::<ICoreWebView2>(|out| unsafe { controller.get_CoreWebView2(out) }) else {
            return HRESULT(0);
        };
        let web = Rc::new(Web { env: env_kept.clone(), controller, web });
        wire(&inner, &web);
        *inner.web.borrow_mut() = Some(web);
        inner.lay_out();
        inner.run_queued();
        HRESULT(0)
    });
    // SAFETY: the container is the engine's window; the handler is AddRef'ed by WebView2.
    let _ = unsafe { env.CreateCoreWebView2Controller(inner.container, handler.as_raw()) };
}

/// The WebView's handlers added, its defaults set (the page's messages on, its scroll followed).
fn wire(inner: &Rc<Inner>, web: &Web) {
    let mut token = EventRegistrationToken::default();
    let core = &web.web;
    if let Some(settings) = web.settings() {
        // SAFETY: properties of the settings'.
        unsafe {
            let _ = settings.put_IsWebMessageEnabled(BOOL(1));
        }
        if let Ok(s2) = settings.cast::<ICoreWebView2Settings2>() {
            // SAFETY: an out string of the settings'.
            *inner.default_user_agent.borrow_mut() = string_of(|p| unsafe { s2.get_UserAgent(p) });
        }
    }
    add_script(web, &scroll_script(POST), None);

    let w = Rc::downgrade(inner);
    let h = NavigationStarting::make(move |_, args| {
        if let Some(inner) = w.upgrade() {
            // SAFETY: the event's arguments, borrowed for the call.
            if let Some(args) = unsafe { ICoreWebView2NavigationStartingEventArgs::from_raw_borrowed(&args) } {
                inner.handling(|| navigation_starting(&inner, args));
            }
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_NavigationStarting(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = ContentLoading::make(move |_, _| {
        if let Some(inner) = w.upgrade() {
            inner.handling(|| inner.events.loading(LoadingState::Loading { progress: 0.5 }));
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_ContentLoading(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = SourceChanged::make(move |_, _| {
        if let Some(inner) = w.upgrade()
            && let Some(web) = inner.web.borrow().clone()
        {
            inner.handling(|| inner.source_changed(&web));
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_SourceChanged(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = HistoryChanged::make(move |_, _| {
        if let Some(inner) = w.upgrade()
            && let Some(web) = inner.web.borrow().clone()
        {
            // SAFETY: properties of the WebView's.
            let back = bool_of(|b| unsafe { web.web.get_CanGoBack(b) });
            // SAFETY: as above.
            let forward = bool_of(|b| unsafe { web.web.get_CanGoForward(b) });
            inner.handling(|| inner.events.history_changed(back, forward));
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_HistoryChanged(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = DocumentTitleChanged::make(move |_, _| {
        if let Some(inner) = w.upgrade()
            && let Some(web) = inner.web.borrow().clone()
        {
            // SAFETY: an out string of the WebView's.
            let title = string_of(|p| unsafe { web.web.get_DocumentTitle(p) }).unwrap_or_default();
            inner.handling(|| inner.events.title_changed(title));
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_DocumentTitleChanged(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = NavigationCompleted::make(move |_, args| {
        let Some(inner) = w.upgrade() else { return HRESULT(0) };
        // SAFETY: the event's arguments, borrowed for the call.
        let Some(args) = (unsafe { ICoreWebView2NavigationCompletedEventArgs::from_raw_borrowed(&args) }) else {
            return HRESULT(0);
        };
        // SAFETY: properties of the arguments'.
        let success = bool_of(|b| unsafe { args.get_IsSuccess(b) });
        let mut status = 0;
        // SAFETY: as above.
        let _ = unsafe { args.get_WebErrorStatus(&mut status) };
        inner.handling(|| {
            if !success && status != WEB_ERROR_STATUS_OPERATION_CANCELED {
                inner.events.error(WebViewError::new(status, error_name(status), true));
            }
            inner.events.loading(LoadingState::Finished);
        });
        if success && let Some((x, y)) = inner.scroll_back.take() {
            inner.act(move |_, web| web.execute(&scroll_to_script(x, y), |_| {}));
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_NavigationCompleted(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = WebMessageReceived::make(move |_, args| {
        let Some(inner) = w.upgrade() else { return HRESULT(0) };
        // SAFETY: the event's arguments, borrowed for the call.
        let Some(args) = (unsafe { ICoreWebView2WebMessageReceivedEventArgs::from_raw_borrowed(&args) }) else {
            return HRESULT(0);
        };
        // SAFETY: an out string of the arguments' (fails for a message that isn't a string: not the scripts').
        let Some(text) = string_of(|p| unsafe { args.TryGetWebMessageAsString(p) }) else { return HRESULT(0) };
        inner.handling(|| match page_message(&text) {
            Some(PageMessage::Bridge(json)) => inner.events.js_message(json),
            Some(PageMessage::Console { level, content, source_id, line_number }) => {
                inner.events.console(level, content, source_id, line_number)
            }
            Some(PageMessage::Scroll(x, y)) => inner.scroll.set((x, y)),
            None => {}
        });
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_WebMessageReceived(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = NewWindowRequested::make(move |_, args| {
        let Some(inner) = w.upgrade() else { return HRESULT(0) };
        // SAFETY: the event's arguments, borrowed for the call.
        let Some(args) = (unsafe { ICoreWebView2NewWindowRequestedEventArgs::from_raw_borrowed(&args) }) else {
            return HRESULT(0);
        };
        // (never a window of WebView2's own; here when popups are to load in the WebView itself)
        // SAFETY: properties of the arguments'.
        let _ = unsafe { args.put_Handled(BOOL(1)) };
        if inner.popups_here.get() {
            // SAFETY: as above.
            let uri = string_of(|p| unsafe { args.get_Uri(p) }).unwrap_or_default();
            if !uri.is_empty() {
                inner.act(move |_, web| web.navigate(&uri));
            }
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_NewWindowRequested(h.as_raw(), &mut token) };

    let w = Rc::downgrade(inner);
    let h = WebResourceRequested::make(move |_, args| {
        if let Some(inner) = w.upgrade() {
            // SAFETY: the event's arguments, borrowed for the call.
            if let Some(args) = unsafe { ICoreWebView2WebResourceRequestedEventArgs::from_raw_borrowed(&args) } {
                serve(&inner, args);
            }
        }
        HRESULT(0)
    });
    // SAFETY: a handler added, the token written; WebView2 keeps (AddRefs) it until the controller closes.
    let _ = unsafe { core.add_WebResourceRequested(h.as_raw(), &mut token) };
}

/// A navigation starting: asked of the app while intercepting (decided now, or later: cancelled, loaded again if
/// allowed), its loading told.
fn navigation_starting(inner: &Rc<Inner>, args: &ICoreWebView2NavigationStartingEventArgs) {
    // SAFETY: properties of the arguments'.
    let url = string_of(|p| unsafe { args.get_Uri(p) }).unwrap_or_default();
    if inner.intercepting.get() && !inner.skip_next.replace(false) {
        let mut request = WebRequest::new(url.clone());
        request.is_for_main_frame = true;
        // SAFETY: as above.
        request.is_redirect = bool_of(|b| unsafe { args.get_IsRedirected(b) });
        request.headers = request_headers(args);
        // (decided before `navigation` returns when the WebView is free; else later, the navigation cancelled now)
        let decision = Arc::new(Mutex::new((false, None::<bool>)));
        let later = OnThread::new((Rc::downgrade(inner), url.clone()));
        let d = decision.clone();
        inner.events.navigation(request, move |allow| {
            let mut g = d.lock().unwrap_or_else(|e| e.into_inner());
            if !g.0 {
                g.1 = Some(allow);
                return;
            }
            drop(g);
            if allow
                && let Some((weak, url)) = later.take()
                && let Some(inner) = weak.upgrade()
            {
                inner.skip_next.set(true);
                inner.act(move |_, web| web.navigate(&url));
            }
        });
        let allowed = {
            let mut g = decision.lock().unwrap_or_else(|e| e.into_inner());
            g.0 = true;
            g.1
        };
        if allowed != Some(true) {
            // SAFETY: a property of the arguments'.
            let _ = unsafe { args.put_Cancel(BOOL(1)) };
            return;
        }
    }
    inner.scroll.set((0, 0));
    inner.events.loading(LoadingState::Loading { progress: 0.1 });
}

/// A navigation's request headers.
fn request_headers(args: &ICoreWebView2NavigationStartingEventArgs) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    // SAFETY: out pointers of the interfaces' types.
    let Some(headers) = interface_of::<ICoreWebView2HttpRequestHeaders>(|p| unsafe { args.get_RequestHeaders(p) })
    else {
        return out;
    };
    // SAFETY: as above.
    let Some(it) = interface_of::<ICoreWebView2HttpHeadersCollectionIterator>(|p| unsafe { headers.GetIterator(p) })
    else {
        return out;
    };
    // SAFETY: the iterator's methods, its out strings taken.
    while bool_of(|b| unsafe { it.get_HasCurrentHeader(b) }) {
        let (mut name, mut value) = (PWSTR::null(), PWSTR::null());
        // SAFETY: as above.
        if unsafe { it.GetCurrentHeader(&mut name, &mut value) }.is_ok() {
            out.insert(take_string(name), take_string(value));
        }
        // SAFETY: as above.
        if !bool_of(|b| unsafe { it.MoveNext(b) }) {
            break;
        }
    }
    out
}

/// The HTML served at its base URL, as the page asks for it.
fn serve(inner: &Rc<Inner>, args: &ICoreWebView2WebResourceRequestedEventArgs) {
    // SAFETY: out pointers and strings of WebView2's.
    let Some(request) = interface_of::<ICoreWebView2WebResourceRequest>(|p| unsafe { args.get_Request(p) }) else {
        return;
    };
    // SAFETY: as above.
    let uri = string_of(|p| unsafe { request.get_Uri(p) }).unwrap_or_default();
    let (data, content_type) = {
        let served = inner.served.borrow();
        let Some(s) = served.as_ref().filter(|s| same_url(&s.url, &uri)) else { return };
        (s.data.clone(), s.content_type.clone())
    };
    let Some(web) = inner.web.borrow().clone() else { return };
    let Some(stream) = stream_of(data.as_bytes()) else { return };
    let (reason, headers) = (wide("OK"), wide(&format!("Content-Type: {content_type}")));
    let response: Option<::windows_core::IUnknown> = interface_of(|out| {
        // SAFETY: the strings and the stream live through the call.
        unsafe {
            web.env.CreateWebResourceResponse(
                stream.as_raw(),
                200,
                PCWSTR(reason.as_ptr()),
                PCWSTR(headers.as_ptr()),
                out,
            )
        }
    });
    if let Some(response) = response {
        // SAFETY: the response is alive through the call (WebView2 AddRefs it).
        let _ = unsafe { args.put_Response(response.as_raw()) };
    }
}

impl WebEngine for WebView2Engine {
    fn resize(&mut self, width_px: i32, height_px: i32, _scale: f32) {
        self.inner.size.set((width_px, height_px));
        self.inner.lay_out();
    }

    fn place(&mut self, x_px: f32, y_px: f32) {
        self.inner.at.set((x_px, y_px));
        self.inner.lay_out();
    }

    fn set_visible_rect(&mut self, visible: Option<IntRect>) {
        self.inner.visible.set(visible);
        self.inner.lay_out();
    }

    fn load(&mut self, content: &WebContent) {
        let content = content.clone();
        self.inner.act(move |inner, web| inner.load_now(web, &content));
    }

    fn go_back(&mut self) {
        self.inner.act(|_, web| {
            // SAFETY: a method of the WebView's.
            let _ = unsafe { web.web.GoBack() };
        });
    }

    fn go_forward(&mut self) {
        self.inner.act(|_, web| {
            // SAFETY: a method of the WebView's.
            let _ = unsafe { web.web.GoForward() };
        });
    }

    fn reload(&mut self) {
        self.inner.act(|_, web| {
            // SAFETY: a method of the WebView's.
            let _ = unsafe { web.web.Reload() };
        });
    }

    fn stop_loading(&mut self) {
        self.inner.act(|_, web| {
            // SAFETY: a method of the WebView's.
            let _ = unsafe { web.web.Stop() };
        });
    }

    fn evaluate_javascript(&mut self, script: &str, callback: Option<u64>) {
        let script = script.to_string();
        self.inner.act(move |inner, web| {
            let events = inner.events.clone();
            web.execute(&script, move |json| {
                if let Some(id) = callback {
                    events.js_result(id, json.unwrap_or_default());
                }
            });
        });
    }

    fn apply_settings(&mut self, settings: &WebSettings) {
        self.inner.popups_here.set(settings.desktop_web_settings.disable_popup_windows);
        let settings = settings.clone();
        self.inner.act(move |inner, web| {
            if let Some(s) = web.settings() {
                // SAFETY: properties of the settings'.
                unsafe {
                    let _ = s.put_IsScriptEnabled(BOOL::from(settings.is_java_script_enabled));
                    let _ = s.put_IsZoomControlEnabled(BOOL::from(settings.support_zoom));
                }
                if let Ok(s2) = s.cast::<ICoreWebView2Settings2>() {
                    let agent =
                        settings.custom_user_agent_string.clone().or_else(|| inner.default_user_agent.borrow().clone());
                    if let Some(agent) = agent {
                        let w = wide(&agent);
                        // SAFETY: the string lives through the call.
                        let _ = unsafe { s2.put_UserAgent(PCWSTR(w.as_ptr())) };
                    }
                }
            }
            // SAFETY: properties of the controller's.
            let _ = unsafe { web.controller.put_ZoomFactor(settings.zoom_level.max(0.01)) };
            if let Ok(c2) = web.controller.cast::<ICoreWebView2Controller2>() {
                // (WebView2 takes an opaque color or a transparent one only)
                let argb = settings.background_color.to_argb();
                let color = if argb >> 24 >= 0x80 {
                    Color { a: 255, r: (argb >> 16) as u8, g: (argb >> 8) as u8, b: argb as u8 }
                } else {
                    Color::default()
                };
                // SAFETY: as above.
                let _ = unsafe { c2.put_DefaultBackgroundColor(color) };
            }
        });
    }

    // (The page's view takes Windows' input itself: what the WebView is given of it is a drawing engine's.)
    fn pointer(&mut self, _: PointerKind, _: f32, _: f32, _: i32, _: KeyModifiers, _: i32) {}

    fn scroll(&mut self, _: f32, _: f32, _: f32, _: f32, _: KeyModifiers) {}

    fn key(&mut self, _: &KeyEvent) {}

    /// The focus given to the page as the WebView takes it (the keyboard's traversal reaching it), taken back to
    /// the app's window as it loses it.
    fn focus(&mut self, focused: bool) {
        if focused {
            self.inner.act(|_, web| {
                // SAFETY: a method of the controller's.
                let _ = unsafe { web.controller.MoveFocus(MOVE_FOCUS_REASON_PROGRAMMATIC) };
            });
        } else {
            let (container, parent) = (self.inner.container, self.inner.parent);
            // SAFETY: windows of the UI thread's.
            unsafe {
                let focus = GetFocus();
                if focus == container || wm::IsChild(container, focus).as_bool() {
                    let _ = SetFocus(Some(parent));
                }
            }
        }
    }

    fn set_js_bridge(&mut self, name: &str) {
        let js = (!name.is_empty()).then(|| bridge_script(name, POST));
        self.inner.set_script(|i| &i.bridge, js);
    }

    fn set_console_capture(&mut self, capture: bool) {
        self.inner.set_script(|i| &i.console, capture.then(|| console_script(POST)));
    }

    fn set_intercepting(&mut self, intercepting: bool) {
        self.inner.intercepting.set(intercepting);
    }

    fn skip_next_decision(&mut self) {
        self.inner.skip_next.set(true);
    }

    fn save_state(&mut self) -> Option<Vec<u8>> {
        self.inner.shown.borrow().as_ref().map(Session::encode)
    }

    fn scroll_offset(&mut self) -> (i32, i32) {
        self.inner.scroll.get()
    }

    fn restore_state(&mut self, session: &[u8], scroll: (i32, i32)) {
        let content = match Session::decode(session) {
            Some(Session::Url(url)) => WebContent::url(url),
            Some(Session::Data { data, base_url }) => {
                let mut content = WebContent::data(data);
                if let WebContent::Data { base_url: b, .. } = &mut content {
                    *b = base_url;
                }
                content
            }
            Some(Session::Engine(_)) | None => return,
        };
        if scroll != (0, 0) {
            self.inner.scroll_back.set(Some(scroll));
        }
        self.load(&content);
    }

    fn is_overlay(&self) -> bool {
        true
    }
}

impl Drop for WebView2Engine {
    fn drop(&mut self) {
        let inner = &self.inner;
        inner.gone.set(true);
        inner.queue.borrow_mut().clear();
        if let Some(web) = inner.web.borrow_mut().take() {
            // SAFETY: a method of the controller's: its window and browser frame let go.
            let _ = unsafe { web.controller.Close() };
        }
        // SAFETY: the subclass this engine added, and its own window (its user data freed at WM_NCDESTROY).
        unsafe {
            let _ = RemoveWindowSubclass(inner.parent, Some(parent_moved), inner.container.0 as usize);
            let _ = wm::DestroyWindow(inner.container);
        }
    }
}
