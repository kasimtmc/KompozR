//! The WebView's engine on macOS: WebKit's WKWebView (C++ Kompoz's has none here: this is KompozR's own), laid over
//! the app's view where the WebView is — nothing of the app's drawn over it, cut to a rectangle (the part of the
//! WebView that shows, less what the app draws over it), its input AppKit's own (the page's view takes the mouse, the
//! keyboard and the input methods itself: the WebView's pointer, key and scroll calls are a drawing engine's).
//!
//! How each part maps:
//! - the page's place: a flipped clipping view (`KompozWebClip`) over the visible part (what the layouts around the
//!   WebView — a scroll container's — leave of it), a subview of the app's (KompozR's layer-backed content view),
//!   the WKWebView the whole page offset in it; hidden when none of it shows. Points are the WebView's px over the
//!   window's px a point (the app's density);
//! - what the app draws over the page (its layouts after the WebView, popups, menus: `set_covered`): the clip's
//!   layer masked to the rest (a shape layer's path of the disjoint parts left, `visible_parts`), and its hit
//!   testing the same (a mask doesn't change AppKit's: a click there finds the app's view, as does WebKit's own
//!   check of the view under the mouse before it sets the cursor);
//! - the cursor: WebKit sets AppKit's cursor itself, and the app's view sets it too from the WebView's hover icon
//!   as the mouse moves over the window, so the page tells its cursor (`webview_overlay::cursor_script`, every
//!   frame) and the WebView's hover icon is it — the two say the same. The page tells it as it hears the mouse
//!   (WebKit's own tracking, the key window's only) and as the app's view's moves reach the WebView (the page asked
//!   for the cursor at the point: one question at a time, the latest point asked next), so the hover icon follows
//!   the app's mouse whether or not WebKit gives the page its moves;
//! - loading: the navigation delegate's provisional start, commit, finish and failures (a navigation cancelled —
//!   NSURLErrorCancelled, a policy's interruption — is no error), the progress, the title, the URL and the history
//!   followed by key-value observing (a script's `document.title`, `history.pushState` too);
//! - what is shown: a URL with headers and a post as an NSMutableURLRequest, HTML (and other data) by
//!   `loadData:MIMEType:characterEncodingName:baseURL:` at its base URL, a file by `loadFileURL:allowingReadAccessToURL:`
//!   (its own file readable; its folder with `allow_file_access_from_file_URLs`, the whole disk with
//!   `allow_universal_access_from_file_URLs`);
//! - the JS bridge, the console and the scroll's tracking: user scripts at the document's start (main frame only)
//!   and evaluated in the page shown, posting to the `kompoz` script message handler (`webview_overlay`'s channel); a
//!   script's result as JSON (`JSON.stringify` of what it evaluates to, in the page);
//! - interception: `webView:decidePolicyForNavigationAction:preferences:decisionHandler:` asks the app for the main
//!   frame's navigations, its decision handler kept until the WebView decides (cancelled if it never does); scripts'
//!   being on is that preferences' `allowsContentJavaScript` (macOS 11);
//! - a popup: never a window of WebKit's own (the UI delegate makes none); loaded in the WebView itself with
//!   `DesktopWebSettings.disable_popup_windows`, as C++'s WPE engine;
//! - settings: the user agent (`customUserAgent`), the zoom (`pageZoom`, macOS 11), pinching (`allowsMagnification`),
//!   the background (drawn or not: the WebView's `drawsBackground`; `underPageBackgroundColor`, macOS 12, from
//!   `IOSWebSettings`), `IOSWebSettings.is_inspectable` (macOS 13.3). `media_playback_requires_user_gesture` is
//!   WebKit's configuration's, fixed as the WKWebView is made, so it is WebKit's default here;
//! - the saved state: the WKWebView's `interactionState` (macOS 12: its whole back and forward history and scroll;
//!   WebKit's session state data, an NSData), its page alone before (its URL or HTML, and the scroll);
//! - cookies: the default data store's WKHTTPCookieStore (every WebView of the app's).

#![allow(unsafe_code)]

use crate::webview_overlay::{
    OnThread, POST_CONTENT_TYPE, PageMessage, Session, bridge_script, console_script, cookie_expiry, cookie_matches,
    cursor_at_script, cursor_script, file_path, host_of, now_seconds, page_message, scroll_script, scroll_to_script,
    shown_parts,
};
use block2::RcBlock;
use kompoz_graphics::IntRect;
use kompoz_ui::input::{KeyEvent, KeyModifiers};
use kompoz_ui::platform::{NativeWindow, PointerIcon};
use kompoz_webview::engine::{
    EngineContext, EngineEvents, PointerKind, WebCookieStore, WebEngine, log, pointer_icon_of_css,
    set_web_cookie_store, set_web_engine_factory,
};
use kompoz_webview::{
    Cookie, HTTPCookieSameSitePolicy, KLogSeverity, LoadingState, WebContent, WebRequest, WebSettings, WebViewError,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSColor, NSEventType, NSView};
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{
    NSArray, NSData, NSDate, NSError, NSHTTPCookie, NSHTTPCookieDiscard, NSHTTPCookieDomain, NSHTTPCookieExpires,
    NSHTTPCookieName, NSHTTPCookiePath, NSHTTPCookieSameSiteLax, NSHTTPCookieSameSitePolicy,
    NSHTTPCookieSameSiteStrict, NSHTTPCookieSecure, NSHTTPCookieValue, NSKeyValueObservingOptions, NSMutableDictionary,
    NSMutableURLRequest, NSNumber, NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSPoint, NSRect, NSSet,
    NSSize, NSString, NSURL, ns_string,
};
use objc2_quartz_core::CAShapeLayer;
use objc2_web_kit::{
    WKHTTPCookieStore, WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKScriptMessage, WKScriptMessageHandler, WKUIDelegate, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebpagePreferences, WKWebsiteDataStore,
    WKWebsiteDataTypeCookies, WKWindowFeatures,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};

/// The script message handler's name, and the channel the page's scripts post through.
const HANDLER: &str = "kompoz";
const POST: &str = "window.webkit.messageHandlers.kompoz.postMessage";
/// The WKWebView's properties followed (key-value observing).
const OBSERVED: [&str; 5] = ["title", "URL", "canGoBack", "canGoForward", "estimatedProgress"];

/// WKWebView as the platform's engine and the default data store's cookies as its store, set as the macOS platform
/// starts (on the main thread).
pub(super) fn install() {
    set_web_engine_factory(Some(Rc::new(|events, context: &EngineContext| {
        WkEngine::new(events, context).map(|e| Box::new(e) as Box<dyn WebEngine>)
    })));
    set_web_cookie_store(Some(Rc::new(WkCookies)));
}

/// The engine and the store let go of as the platform ends.
pub(super) fn uninstall() {
    set_web_engine_factory(None);
    set_web_cookie_store(None);
}

/// The delegate's state: its engine's.
pub struct DelegateIvars {
    inner: RefCell<Weak<Inner>>,
}

define_class!(
    // SAFETY: NSObject's subclassing rules are kept (nothing overridden but the protocols' methods and KVO's
    // `observeValueForKeyPath:…`, which calls nothing of super's: it observes only what it registered for); its
    // methods run on the main thread, where WebKit calls its delegates.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KompozWebViewDelegate"]
    #[ivars = DelegateIvars]
    pub struct WebDelegate;

    impl WebDelegate {
        /// A property of the WKWebView's changed (the title, the URL, the history, the progress).
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe(
            &self,
            key_path: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            if let (Some(inner), Some(key)) = (self.inner(), key_path) {
                inner.observed(&key.to_string());
            }
        }
    }

    // SAFETY: NSObject's protocol, nothing of its own.
    unsafe impl NSObjectProtocol for WebDelegate {}

    // SAFETY: the methods' signatures are WKNavigationDelegate's; each decision handler is called once (or kept to
    // be: `Decision`).
    unsafe impl WKNavigationDelegate for WebDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:preferences:decisionHandler:))]
        fn decide(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            preferences: &WKWebpagePreferences,
            handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy, NonNull<WKWebpagePreferences>)>,
        ) {
            let decision = Decision { handler: Some(handler.copy()), preferences: preferences.retain() };
            match self.inner() {
                Some(inner) => inner.decide(action, decision),
                None => decision.decide(true),
            }
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            if let Some(inner) = self.inner() {
                inner.scroll.set((0, 0));
                inner.events.loading(LoadingState::Loading { progress: 0.1 });
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            if let Some(inner) = self.inner() {
                inner.finished(None);
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            if let Some(inner) = self.inner() {
                inner.finished(Some(error));
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            if let Some(inner) = self.inner() {
                inner.finished(Some(error));
            }
        }
    }

    // SAFETY: the method's signature is WKUIDelegate's; it makes no WKWebView (none returned: no window of WebKit's).
    unsafe impl WKUIDelegate for WebDelegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            _web_view: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            if let Some(inner) = self.inner()
                && inner.popups_here.get()
            {
                // SAFETY: the action's request, loaded in the WebView itself.
                unsafe { inner.web.loadRequest(&action.request()) };
            }
            None
        }
    }

    // SAFETY: the method's signature is WKScriptMessageHandler's.
    unsafe impl WKScriptMessageHandler for WebDelegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            let Some(inner) = self.inner() else { return };
            // SAFETY: the message's body, what the page posted: a string from the scripts (anything else ignored).
            let body = unsafe { message.body() };
            let Ok(text) = body.downcast::<NSString>() else { return };
            match page_message(&text.to_string()) {
                Some(PageMessage::Bridge(json)) => inner.events.js_message(json),
                Some(PageMessage::Console { level, content, source_id, line_number }) => {
                    inner.events.console(level, content, source_id, line_number)
                }
                Some(PageMessage::Scroll(x, y)) => inner.scroll.set((x, y)),
                Some(PageMessage::Cursor(name)) => {
                    let icon = pointer_icon_of_css(&name);
                    log(KLogSeverity::Debug, || format!("page cursor: {name}: {icon:?}"));
                    inner.cursor_changed(icon);
                }
                None => {}
            }
        }
    }
);

impl WebDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<WebDelegate> {
        let this = WebDelegate::alloc(mtm).set_ivars(DelegateIvars { inner: RefCell::new(Weak::new()) });
        // SAFETY: NSObject's `init` on a freshly allocated object with its ivars set.
        unsafe { msg_send![super(this), init] }
    }

    fn inner(&self) -> Option<Rc<Inner>> {
        self.ivars().inner.borrow().upgrade()
    }
}

/// The clip's state: the parts of it that show the page (its points), none while all of it does; the WebView's
/// events, told as a press reaches the page.
pub struct ClipIvars {
    parts: RefCell<Option<Vec<NSRect>>>,
    events: RefCell<Option<EngineEvents>>,
    /// (stage 17 V7) A native layer's clip (a video's): never hit, the app's view under it takes the mouse.
    passive: Cell<bool>,
}

define_class!(
    // SAFETY: NSView's subclassing rules are kept: `isFlipped` is overridden, and `hitTest:`, which calls super's
    // where the page shows.
    #[unsafe(super(NSView, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KompozWebClip"]
    #[ivars = ClipIvars]
    pub struct WebClip;

    impl WebClip {
        /// Its points top down, as the app's (the page's offset in it is the visible part's from the page's top
        /// left).
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// The view under a point of its superview's: none where the app draws over the page (masked out: the
        /// search goes on to the views under it, the app's), the page's (super's answer) elsewhere. A mouse press
        /// found the page this way (AppKit's window asks as it sends the press down) is told the WebView, which
        /// takes the focus as on any press (the press itself is WebKit's: the app's view never sees it).
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // (no early return: the macro's method body is an expression of its own)
            let covered = self.ivars().passive.get() || self.ivars().parts.borrow().as_ref().is_some_and(|parts| {
                // SAFETY: the view's superview (the app's content view), on the main thread.
                let superview = unsafe { self.superview() };
                let p = self.convertPoint_fromView(point, superview.as_deref());
                let inside = |r: &NSRect| {
                    p.x >= r.origin.x
                        && p.x < r.origin.x + r.size.width
                        && p.y >= r.origin.y
                        && p.y < r.origin.y + r.size.height
                };
                !parts.iter().any(inside)
            });
            if covered {
                None
            } else {
                // SAFETY: NSView's `hitTest:` with the point it was given.
                let found: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
                let pressing = NSApplication::sharedApplication(self.mtm()).currentEvent().is_some_and(|e| {
                    matches!(
                        e.r#type(),
                        NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown
                    )
                });
                if found.is_some() && pressing && let Some(events) = self.ivars().events.borrow().as_ref() {
                    events.pressed();
                }
                found
            }
        }
    }

    // SAFETY: NSObject's protocol, nothing of its own.
    unsafe impl NSObjectProtocol for WebClip {}
);

impl WebClip {
    /// (stage 17 V7) Never hit (a native layer's clip).
    pub(super) fn set_passive(&self) {
        self.ivars().passive.set(true);
    }

    pub(super) fn new(mtm: MainThreadMarker) -> Retained<WebClip> {
        let this = WebClip::alloc(mtm).set_ivars(ClipIvars {
            parts: RefCell::new(None),
            events: RefCell::new(None),
            passive: Cell::new(false),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        // SAFETY: NSView's designated initializer on a freshly allocated view.
        let clip: Retained<WebClip> = unsafe { msg_send![super(this), initWithFrame: frame] };
        clip.setWantsLayer(true);
        // (what is outside it cut: `clipsToBounds` from macOS 14, which no longer clips by default; its layer's
        // masking before)
        if clip.respondsToSelector(sel!(setClipsToBounds:)) {
            // SAFETY: NSView's `setClipsToBounds:` where it has it.
            let _: () = unsafe { msg_send![&*clip, setClipsToBounds: true] };
        } else if let Some(layer) = clip.layer() {
            layer.setMasksToBounds(true);
        }
        clip.setHidden(true);
        clip
    }

    /// Shows the page only in `parts` (its points; none: all of it): its layer masked to them, its hit testing cut
    /// to them. A new mask each time (cheap: a path of a few rectangles), its path set before it is the layer's —
    /// a standalone layer's property change would animate, a view's layer's doesn't.
    pub(super) fn show_only(&self, parts: Option<Vec<NSRect>>) {
        if let Some(layer) = self.layer() {
            match &parts {
                // SAFETY: the clip's layer, unmasked.
                None => unsafe { layer.setMask(None) },
                Some(parts) => {
                    let path = CGMutablePath::new();
                    for r in parts {
                        // (in the layer's own space: AppKit's flipping of a flipped view's layer is its business)
                        let r = self.convertRectToLayer(*r);
                        // SAFETY: a rectangle added to a path of ours, with no transform (null).
                        unsafe { CGMutablePath::add_rect(Some(&path), std::ptr::null(), r) };
                    }
                    let mask = CAShapeLayer::new();
                    mask.setFrame(layer.bounds());
                    mask.setContentsScale(layer.contentsScale());
                    // (filled with its default fill, opaque black: the page shows there; disjoint, so no rule's
                    // holes)
                    mask.setPath(Some(&path));
                    // SAFETY: the clip's layer masked by a layer of ours (retained by it).
                    unsafe { layer.setMask(Some(&mask)) };
                }
            }
        }
        *self.ivars().parts.borrow_mut() = parts;
    }
}

/// A navigation's decision handler, kept until the WebView decides; cancelled if it never does (WebKit needs it
/// called once).
struct Decision {
    handler: Option<RcBlock<dyn Fn(WKNavigationActionPolicy, NonNull<WKWebpagePreferences>)>>,
    preferences: Retained<WKWebpagePreferences>,
}

impl Decision {
    fn decide(mut self, allow: bool) {
        self.call(allow);
    }

    fn call(&mut self, allow: bool) {
        if let Some(handler) = self.handler.take() {
            let policy = if allow { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel };
            handler.call((policy, NonNull::from(&*self.preferences)));
        }
    }
}

impl Drop for Decision {
    fn drop(&mut self) {
        self.call(false);
    }
}

/// The engine's state, on the main thread.
struct Inner {
    events: EngineEvents,
    parent: Retained<NSView>,
    clip: Retained<WebClip>,
    web: Retained<WKWebView>,
    delegate: Retained<WebDelegate>,
    /// The WebView's content controller (its user scripts and the script message handler).
    controller: Retained<WKUserContentController>,
    at: Cell<(f32, f32)>,
    size: Cell<(i32, i32)>,
    scale: Cell<f32>,
    visible: Cell<Option<IntRect>>,
    /// What the app draws over the page, px from its top left.
    covered: RefCell<Vec<IntRect>>,
    /// The cursor the page last told (its WebView's hover icon).
    cursor: Cell<PointerIcon>,
    /// Whether the page is being asked for its cursor at a point (its answer not in yet), and the point to ask next
    /// (px from the page's top left): one question at a time, the mouse's latest point after it.
    cursor_asked: Cell<bool>,
    cursor_next: Cell<Option<(f32, f32)>>,
    intercepting: Cell<bool>,
    skip_next: Cell<bool>,
    popups_here: Cell<bool>,
    scripts_on: Cell<bool>,
    file_access: Cell<(bool, bool)>,
    bridge: RefCell<Option<String>>,
    console: Cell<bool>,
    /// HTML last shown as data, and its base URL (for the saved state where WebKit has no interaction state).
    data: RefCell<Option<(String, Option<String>)>>,
    scroll: Cell<(i32, i32)>,
    scroll_back: Cell<Option<(i32, i32)>>,
}

fn ns_url(url: &str) -> Option<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(url))
}

impl Inner {
    /// The clip over the part of the page that shows (points), the page in it, masked to what the app doesn't draw
    /// over; hidden when none shows.
    fn lay_out(&self) {
        let s = f64::from(self.scale.get().max(0.01));
        let (x, y) = self.at.get();
        let (w, h) = self.size.get();
        let visible = self.visible.get().filter(|v| v.right > v.left && v.bottom > v.top && w > 0 && h > 0);
        // (the parts left of the visible one: all of it when nothing covers it, nothing when all is covered)
        let parts = visible.map(|v| shown_parts(v, &self.covered.borrow()));
        match visible.zip(parts).filter(|(_, parts)| parts.as_ref().is_none_or(|p| !p.is_empty())) {
            None => self.clip.setHidden(true),
            Some((v, parts)) => {
                // (each part in the clip's points)
                let parts = parts.map(|parts| {
                    let point = |px: i32| f64::from(px) / s;
                    parts
                        .iter()
                        .map(|p| {
                            let (left, top, right, bottom) =
                                (point(p.left), point(p.top), point(p.right), point(p.bottom));
                            NSRect::new(NSPoint::new(left, top), NSSize::new(right - left, bottom - top))
                        })
                        .collect()
                });
                let at = NSPoint::new((f64::from(x) + f64::from(v.left)) / s, (f64::from(y) + f64::from(v.top)) / s);
                let size = NSSize::new(f64::from(v.right - v.left) / s, f64::from(v.bottom - v.top) / s);
                self.clip.setFrame(NSRect::new(at, size));
                let page = NSRect::new(
                    NSPoint::new(-f64::from(v.left) / s, -f64::from(v.top) / s),
                    NSSize::new(f64::from(w) / s, f64::from(h) / s),
                );
                self.web.setFrame(page);
                self.clip.show_only(parts);
                self.clip.setHidden(false);
            }
        }
    }

    /// The page's cursor where the mouse is, the WebView's hover icon (told as it changes).
    fn cursor_changed(&self, icon: PointerIcon) {
        if self.cursor.replace(icon) != icon {
            self.events.cursor(icon);
        }
    }

    /// The page asked for its cursor at (`x`, `y`) px of it (the mouse there over the app's view): its answer the
    /// cursor's message, as for its own moves. One question at a time: a point asked meanwhile waits, only the
    /// latest, for the answer (a page busy with its scripts isn't flooded with the mouse's every move).
    fn ask_cursor_at(self: &Rc<Self>, x: f32, y: f32) {
        if self.cursor_asked.replace(true) {
            self.cursor_next.set(Some((x, y)));
            return;
        }
        // (the view's points, the page's CSS px at its zoom: `pageZoom`, macOS 11; a pinch's magnification is
        // the visual viewport's scale, which the script divides by)
        let s = f64::from(self.scale.get().max(0.01));
        // SAFETY: the WebView's property, where it has it.
        let zoom = if self.web.respondsToSelector(sel!(pageZoom)) { unsafe { self.web.pageZoom() } } else { 1.0 };
        let zoom = if zoom > 0.0 { zoom } else { 1.0 };
        let script = cursor_at_script(f64::from(x) / s / zoom, f64::from(y) / s / zoom);
        let weak = Rc::downgrade(self);
        // (WebKit calls it once, the page there or not: the next point asked then)
        let done = RcBlock::new(move |_: *mut AnyObject, _: *mut NSError| {
            if let Some(inner) = weak.upgrade() {
                inner.cursor_asked.set(false);
                if let Some((x, y)) = inner.cursor_next.take() {
                    inner.ask_cursor_at(x, y);
                }
            }
        });
        // SAFETY: the WebView's method, the handler copied by WebKit.
        unsafe { self.web.evaluateJavaScript_completionHandler(&NSString::from_str(&script), Some(&done)) };
    }

    /// The user scripts again: the scroll's and the cursor's always, the bridge's and the console's while on.
    fn refresh_scripts(&self) {
        let mtm = MainThreadMarker::from(&*self.clip);
        // (the content controller the WebView was made with: its scripts apply to the next documents)
        let controller = &self.controller;
        // SAFETY: the content controller's method.
        unsafe { controller.removeAllUserScripts() };
        // (the cursor's in every frame: a frame's document alone sees the mouse over it; the others the main
        // frame's)
        let mut sources = vec![(scroll_script(POST), true), (cursor_script(POST), false)];
        sources.extend(self.bridge.borrow().as_deref().map(|name| (bridge_script(name, POST), true)));
        if self.console.get() {
            sources.push((console_script(POST), true));
        }
        for (source, main_frame_only) in sources {
            // SAFETY: a user script made of its source, at the document's start, the main frame's (or every
            // frame's).
            unsafe {
                let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                    WKUserScript::alloc(mtm),
                    &NSString::from_str(&source),
                    WKUserScriptInjectionTime::AtDocumentStart,
                    main_frame_only,
                );
                controller.addUserScript(&script);
            }
        }
    }

    /// `script` run in the page now (nothing answered).
    fn run(&self, script: &str) {
        // SAFETY: the WebView's method, no completion handler.
        unsafe { self.web.evaluateJavaScript_completionHandler(&NSString::from_str(script), None) };
    }

    /// A main frame's navigation asked of the app while intercepting; the page's scripts on or off with it.
    fn decide(self: &Rc<Self>, action: &WKNavigationAction, decision: Decision) {
        if decision.preferences.respondsToSelector(sel!(setAllowsContentJavaScript:)) {
            // SAFETY: the navigation's preferences (macOS 11), where they have the property.
            unsafe { decision.preferences.setAllowsContentJavaScript(self.scripts_on.get()) };
        }
        // SAFETY: the action's frame and request.
        let main_frame = unsafe { action.targetFrame() }.is_none_or(|f| unsafe { f.isMainFrame() });
        if !main_frame || !self.intercepting.get() || self.skip_next.replace(false) {
            return decision.decide(true);
        }
        // SAFETY: as above.
        let request = unsafe { action.request() };
        let mut r =
            WebRequest::new(request.URL().and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default());
        r.is_for_main_frame = true;
        r.method = request.HTTPMethod().map_or_else(|| "GET".to_string(), |m| m.to_string());
        let mut headers = BTreeMap::new();
        if let Some(fields) = request.allHTTPHeaderFields() {
            for key in fields.allKeys() {
                if let Some(value) = fields.objectForKey(&key) {
                    headers.insert(key.to_string(), value.to_string());
                }
            }
        }
        r.headers = headers;
        // (WKNavigationAction doesn't tell a redirect's: `is_redirect` stays false)
        let decision = OnThread::new(decision);
        self.events.navigation(r, move |allow| {
            if let Some(d) = decision.take() {
                d.decide(allow);
            }
        });
    }

    /// A navigation done (or failed: its error, unless it was cancelled), the page as it now is told.
    fn finished(&self, error: Option<&NSError>) {
        if let Some(e) = error {
            let (domain, code) = (e.domain().to_string(), e.code());
            // (NSURLErrorCancelled: stopped, or a newer load; WebKitErrorFrameLoadInterruptedByPolicyChange: a
            // decision's)
            let cancelled =
                (domain == "NSURLErrorDomain" && code == -999) || (domain == "WebKitErrorDomain" && code == 102);
            if !cancelled {
                let description = e.localizedDescription().to_string();
                self.events.error(WebViewError::new(code as i32, description, true));
            }
        }
        self.events.loading(LoadingState::Finished);
        if error.is_none()
            && let Some((x, y)) = self.scroll_back.take()
        {
            self.run(&scroll_to_script(x, y));
        }
    }

    /// A property of the WKWebView's changed.
    fn observed(&self, key: &str) {
        let web = &self.web;
        match key {
            "title" => {
                // SAFETY: the WebView's property.
                let title = unsafe { web.title() }.map(|t| t.to_string()).unwrap_or_default();
                self.events.title_changed(title);
            }
            "URL" => {
                // SAFETY: the WebView's property.
                let url = unsafe { web.URL() }.and_then(|u| u.absoluteString()).map(|s| s.to_string());
                self.events.url_changed(url.unwrap_or_default());
            }
            "canGoBack" | "canGoForward" => {
                // SAFETY: the WebView's properties.
                let (back, forward) = unsafe { (web.canGoBack(), web.canGoForward()) };
                self.events.history_changed(back, forward);
            }
            // SAFETY: the WebView's property.
            "estimatedProgress" if unsafe { web.isLoading() } => {
                // SAFETY: as above.
                let progress = unsafe { web.estimatedProgress() } as f32;
                self.events.loading(LoadingState::Loading { progress: progress.clamp(0.1, 0.99) });
            }
            _ => {}
        }
    }

    fn load(&self, content: &WebContent) {
        match content {
            WebContent::Url { url, additional_http_headers } => {
                let Some(u) = ns_url(url) else {
                    return self.events.error(WebViewError::new(-1, format!("not a URL: {url}"), true));
                };
                let request = NSMutableURLRequest::requestWithURL(&u);
                for (k, v) in additional_http_headers {
                    request.setValue_forHTTPHeaderField(Some(&NSString::from_str(v)), &NSString::from_str(k));
                }
                // SAFETY: the WebView's method with a request alive through it.
                unsafe { self.web.loadRequest(&request) };
            }
            WebContent::Data { data, base_url, encoding, mime_type, .. } => {
                *self.data.borrow_mut() = Some((data.clone(), base_url.clone()));
                let base = base_url.as_deref().and_then(ns_url).or_else(|| ns_url("about:blank"));
                let Some(base) = base else { return };
                // SAFETY: the WebView's method with its arguments alive through it.
                unsafe {
                    self.web.loadData_MIMEType_characterEncodingName_baseURL(
                        &NSData::with_bytes(data.as_bytes()),
                        &NSString::from_str(mime_type.as_deref().unwrap_or("text/html")),
                        &NSString::from_str(encoding),
                        &base,
                    )
                };
            }
            WebContent::File { file_name, .. } => {
                let path = file_path(file_name);
                let file = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
                let (folder, universal) = self.file_access.get();
                let readable = if universal {
                    std::path::PathBuf::from("/")
                } else if folder {
                    path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| path.clone())
                } else {
                    path.clone()
                };
                let access = NSURL::fileURLWithPath(&NSString::from_str(&readable.to_string_lossy()));
                // SAFETY: the WebView's method with its URLs alive through it.
                unsafe { self.web.loadFileURL_allowingReadAccessToURL(&file, &access) };
            }
            WebContent::Post { url, post_data } => {
                let Some(u) = ns_url(url) else { return };
                let request = NSMutableURLRequest::requestWithURL(&u);
                request.setHTTPMethod(ns_string!("POST"));
                request.setHTTPBody(Some(&NSData::with_bytes(post_data)));
                request.setValue_forHTTPHeaderField(
                    Some(&NSString::from_str(POST_CONTENT_TYPE)),
                    ns_string!("Content-Type"),
                );
                // SAFETY: as above.
                unsafe { self.web.loadRequest(&request) };
            }
            WebContent::NavigatorOnly => {}
        }
    }
}

/// The WKWebView engine of a WebView.
pub(super) struct WkEngine {
    inner: Rc<Inner>,
}

impl WkEngine {
    /// An engine over `context`'s view (none: not an AppKit window, or not on the main thread).
    fn new(events: EngineEvents, context: &EngineContext) -> Option<WkEngine> {
        let Some(NativeWindow::AppKit { ns_view }) = context.window else { return None };
        let mtm = MainThreadMarker::new()?;
        // SAFETY: the window's content view, alive while its window is (the app's: a WebView is in it), retained
        // here for the engine's life.
        let parent = unsafe { Retained::retain(ns_view as *mut NSView) }?;
        // SAFETY: WebKit's classes made on the main thread: the configuration (the default data store's cookies),
        // the view with it, its delegates and the script message handler (the delegate).
        let (web, delegate, controller) = unsafe {
            let configuration = WKWebViewConfiguration::new(mtm);
            configuration.setWebsiteDataStore(&WKWebsiteDataStore::defaultDataStore(mtm));
            let delegate = WebDelegate::new(mtm);
            let controller = configuration.userContentController();
            controller.addScriptMessageHandler_name(ProtocolObject::from_ref(&*delegate), &NSString::from_str(HANDLER));
            let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
            let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &configuration);
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            web.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            (web, delegate, controller)
        };
        let clip = WebClip::new(mtm);
        *clip.ivars().events.borrow_mut() = Some(events.clone());
        clip.addSubview(&web);
        parent.addSubview(&clip);
        let inner = Rc::new(Inner {
            events,
            parent,
            clip,
            web,
            delegate,
            controller,
            at: Cell::new((0.0, 0.0)),
            size: Cell::new((-1, -1)),
            scale: Cell::new(context.density),
            visible: Cell::new(None),
            covered: RefCell::new(Vec::new()),
            cursor: Cell::new(PointerIcon::Default),
            cursor_asked: Cell::new(false),
            cursor_next: Cell::new(None),
            intercepting: Cell::new(false),
            skip_next: Cell::new(false),
            popups_here: Cell::new(false),
            scripts_on: Cell::new(true),
            file_access: Cell::new((false, false)),
            bridge: RefCell::new(None),
            console: Cell::new(false),
            data: RefCell::new(None),
            scroll: Cell::new((0, 0)),
            scroll_back: Cell::new(None),
        });
        *inner.delegate.ivars().inner.borrow_mut() = Rc::downgrade(&inner);
        for key in OBSERVED {
            // SAFETY: the delegate observes the WebView's property until the engine goes (removed in Drop).
            unsafe {
                inner.web.addObserver_forKeyPath_options_context(
                    &inner.delegate,
                    &NSString::from_str(key),
                    NSKeyValueObservingOptions::New,
                    std::ptr::null_mut(),
                )
            };
        }
        inner.refresh_scripts();
        Some(WkEngine { inner })
    }
}

impl WebEngine for WkEngine {
    fn resize(&mut self, width_px: i32, height_px: i32, scale: f32) {
        self.inner.size.set((width_px, height_px));
        self.inner.scale.set(scale);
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

    fn set_covered(&mut self, covered: &[IntRect]) {
        *self.inner.covered.borrow_mut() = covered.to_vec();
        self.inner.lay_out();
    }

    fn load(&mut self, content: &WebContent) {
        self.inner.load(content);
    }

    fn go_back(&mut self) {
        // SAFETY: the WebView's method.
        unsafe { self.inner.web.goBack() };
    }

    fn go_forward(&mut self) {
        // SAFETY: the WebView's method.
        unsafe { self.inner.web.goForward() };
    }

    fn reload(&mut self) {
        // SAFETY: the WebView's method.
        unsafe { self.inner.web.reload() };
    }

    fn stop_loading(&mut self) {
        // SAFETY: the WebView's method.
        unsafe { self.inner.web.stopLoading() };
    }

    fn evaluate_javascript(&mut self, script: &str, callback: Option<u64>) {
        let Some(id) = callback else { return self.inner.run(script) };
        // (its value as JSON, as WebView2 and WPE give it: evaluated as a script of the page's, indirectly)
        let wrapped = format!(
            "(function () {{ var r = (0, eval)({}); var s = JSON.stringify(r); return s === undefined ? 'null' : s; }})()",
            kompoz_webview::json::quoted(script)
        );
        let events = self.inner.events.clone();
        let done = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
            // SAFETY: the result WebKit hands the handler (an NSString here: the script returns one), alive through
            // the call.
            let object = if error.is_null() { unsafe { result.as_ref() } } else { None };
            let text = object.and_then(|r| r.downcast_ref::<NSString>().map(|s| s.to_string()));
            events.js_result(id, text.unwrap_or_default());
        });
        // SAFETY: the WebView's method, the handler copied by WebKit.
        unsafe { self.inner.web.evaluateJavaScript_completionHandler(&NSString::from_str(&wrapped), Some(&done)) };
    }

    fn apply_settings(&mut self, settings: &WebSettings) {
        let inner = &self.inner;
        let web = &inner.web;
        inner.popups_here.set(settings.desktop_web_settings.disable_popup_windows);
        inner.scripts_on.set(settings.is_java_script_enabled);
        inner
            .file_access
            .set((settings.allow_file_access_from_file_URLs, settings.allow_universal_access_from_file_URLs));
        let ios = &settings.iOSWebSettings;
        // SAFETY: the WebView's properties (the newer ones where it has them).
        unsafe {
            web.setCustomUserAgent(settings.custom_user_agent_string.as_deref().map(NSString::from_str).as_deref());
            web.setAllowsMagnification(settings.support_zoom);
            if web.respondsToSelector(sel!(setPageZoom:)) {
                web.setPageZoom(settings.zoom_level);
            }
            if web.respondsToSelector(sel!(setInspectable:)) {
                web.setInspectable(ios.is_inspectable);
            }
            let argb = settings.background_color.to_argb();
            let opaque = ios.opaque || argb >> 24 >= 0x80;
            let draws = NSNumber::new_bool(opaque);
            let _: () = msg_send![&**web, setValue: &*draws, forKey: ns_string!("drawsBackground")];
            let under = ios.under_page_background_color.or(opaque.then_some(settings.background_color));
            if let Some(color) = under
                && web.respondsToSelector(sel!(setUnderPageBackgroundColor:))
            {
                let c = color.to_argb();
                let ns = NSColor::colorWithSRGBRed_green_blue_alpha(
                    f64::from((c >> 16) & 0xff) / 255.0,
                    f64::from((c >> 8) & 0xff) / 255.0,
                    f64::from(c & 0xff) / 255.0,
                    f64::from(c >> 24) / 255.0,
                );
                web.setUnderPageBackgroundColor(Some(&ns));
            }
        }
    }

    /// The page's view takes AppKit's input itself: what the WebView is given of it is a drawing engine's. The
    /// mouse's hover too — the WKWebView's own tracking area gives the page its moves, entering and leaving, so CSS
    /// `:hover` follows it with nothing forwarded; where the app draws over the page, the clip's hit testing lets the
    /// app's view have the clicks. What the hover is given here (the app's view's moves over the WebView, px from
    /// its top left): the page's cursor at the point asked, the WebView's hover icon as the app's mouse moves —
    /// whether or not WebKit gives the page the move (it doesn't outside the active app's key window).
    fn pointer(&mut self, kind: PointerKind, x: f32, y: f32, _: i32, _: KeyModifiers, _: i32) {
        if matches!(kind, PointerKind::Enter | PointerKind::Move) {
            self.inner.ask_cursor_at(x, y);
        }
    }

    fn scroll(&mut self, _: f32, _: f32, _: f32, _: f32, _: KeyModifiers) {}

    fn key(&mut self, _: &KeyEvent) {}

    /// The keyboard given to the page as the WebView takes the focus (the keyboard's traversal reaching it), taken
    /// back to the app's view as it loses it.
    fn focus(&mut self, focused: bool) {
        let inner = &self.inner;
        let Some(window) = inner.parent.window() else { return };
        if focused {
            window.makeFirstResponder(Some(&inner.web));
        } else if let Some(responder) = window.firstResponder()
            && let Ok(view) = responder.downcast::<NSView>()
            && view.isDescendantOf(&inner.web)
        {
            window.makeFirstResponder(Some(&inner.parent));
        }
    }

    fn set_js_bridge(&mut self, name: &str) {
        let name = (!name.is_empty()).then(|| name.to_string());
        *self.inner.bridge.borrow_mut() = name.clone();
        self.inner.refresh_scripts();
        if let Some(name) = name {
            self.inner.run(&bridge_script(&name, POST));
        }
    }

    fn set_console_capture(&mut self, capture: bool) {
        self.inner.console.set(capture);
        self.inner.refresh_scripts();
        if capture {
            self.inner.run(&console_script(POST));
        }
    }

    fn set_intercepting(&mut self, intercepting: bool) {
        self.inner.intercepting.set(intercepting);
    }

    fn skip_next_decision(&mut self) {
        self.inner.skip_next.set(true);
    }

    fn save_state(&mut self) -> Option<Vec<u8>> {
        let web = &self.inner.web;
        if web.respondsToSelector(sel!(interactionState)) {
            // SAFETY: the WebView's property (macOS 12), an NSData of WebKit's.
            if let Some(state) = unsafe { web.interactionState() }
                && let Ok(data) = state.downcast::<NSData>()
            {
                return Some(Session::Engine(data.to_vec()).encode());
            }
        }
        // SAFETY: the WebView's property.
        let url = unsafe { web.URL() }.and_then(|u| u.absoluteString()).map(|s| s.to_string())?;
        let data = self.inner.data.borrow().clone();
        let session = match data {
            Some((data, base_url)) if url == "about:blank" || base_url.as_deref() == Some(url.as_str()) => {
                Session::Data { data, base_url }
            }
            _ => Session::Url(url),
        };
        Some(session.encode())
    }

    fn scroll_offset(&mut self) -> (i32, i32) {
        self.inner.scroll.get()
    }

    fn restore_state(&mut self, session: &[u8], scroll: (i32, i32)) {
        match Session::decode(session) {
            Some(Session::Engine(bytes)) => {
                if self.inner.web.respondsToSelector(sel!(setInteractionState:)) {
                    let data = NSData::with_bytes(&bytes);
                    // SAFETY: the WebView's property (macOS 12), given what it gave.
                    unsafe { self.inner.web.setInteractionState(Some(&data)) };
                }
                // (its scroll is in its interaction state)
            }
            Some(Session::Url(url)) => {
                self.inner.scroll_back.set((scroll != (0, 0)).then_some(scroll));
                self.inner.load(&WebContent::url(url));
            }
            Some(Session::Data { data, base_url }) => {
                self.inner.scroll_back.set((scroll != (0, 0)).then_some(scroll));
                let mut content = WebContent::data(data);
                if let WebContent::Data { base_url: b, .. } = &mut content {
                    *b = base_url;
                }
                self.inner.load(&content);
            }
            None => {}
        }
    }

    fn is_overlay(&self) -> bool {
        true
    }
}

impl Drop for WkEngine {
    fn drop(&mut self) {
        let inner = &self.inner;
        // SAFETY: what the engine registered, let go of: the observers, the handler, the delegates; the view taken
        // out of the app's.
        unsafe {
            for key in OBSERVED {
                inner.web.removeObserver_forKeyPath(&inner.delegate, &NSString::from_str(key));
            }
            inner.web.stopLoading();
            inner.controller.removeAllUserScripts();
            inner.controller.removeScriptMessageHandlerForName(&NSString::from_str(HANDLER));
            inner.web.setNavigationDelegate(None);
            inner.web.setUIDelegate(None);
        }
        inner.clip.removeFromSuperview();
    }
}

/// The default data store's cookie store.
fn cookie_store() -> Option<Retained<WKHTTPCookieStore>> {
    let mtm = MainThreadMarker::new()?;
    // SAFETY: WebKit's default data store, on the main thread.
    Some(unsafe { WKWebsiteDataStore::defaultDataStore(mtm).httpCookieStore() })
}

/// A cookie of WebKit's as the WebView's.
fn cookie_of(c: &NSHTTPCookie) -> Cookie {
    let mut cookie = Cookie::new(c.name().to_string(), c.value().to_string());
    cookie.domain = Some(c.domain().to_string());
    cookie.path = Some(c.path().to_string());
    cookie.is_session_only = c.isSessionOnly();
    cookie.expires_date = c.expiresDate().map(|d| d.timeIntervalSince1970() as i64);
    cookie.is_secure = Some(c.isSecure());
    cookie.is_http_only = Some(c.isHTTPOnly());
    // SAFETY: the SameSite constants are Foundation's statics (macOS 10.15).
    cookie.same_site = c.sameSitePolicy().map(|p| unsafe {
        if *p == *NSHTTPCookieSameSiteLax {
            HTTPCookieSameSitePolicy::LAX
        } else if *p == *NSHTTPCookieSameSiteStrict {
            HTTPCookieSameSitePolicy::STRICT
        } else {
            HTTPCookieSameSitePolicy::NONE
        }
    });
    cookie
}

/// The store's cookies that `url` is sent, to `done`.
fn cookies_for(store: &WKHTTPCookieStore, url: String, done: impl Fn(Vec<Retained<NSHTTPCookie>>) + 'static) {
    let block = RcBlock::new(move |all: NonNull<NSArray<NSHTTPCookie>>| {
        // SAFETY: the array WebKit hands the handler, alive through the call.
        let all = unsafe { all.as_ref() };
        let matching = all
            .iter()
            .filter(|c| cookie_matches(&url, &c.domain().to_string(), &c.path().to_string(), c.isSecure()))
            .collect();
        done(matching);
    });
    // SAFETY: the store's method, the handler copied by WebKit.
    unsafe { store.getAllCookies(&block) };
}

/// WKWebView's cookie store (the platform's [`WebCookieStore`]): the default data store's.
struct WkCookies;

impl WebCookieStore for WkCookies {
    fn set(&self, url: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>) {
        let Some(store) = cookie_store() else { return done() };
        let properties: Retained<NSMutableDictionary<NSString, AnyObject>> = NSMutableDictionary::new();
        let put = |key: &NSString, value: &AnyObject| {
            // SAFETY: a key and a value of Foundation's cookie properties, copied (the key) and retained (the
            // value) by the dictionary.
            unsafe { properties.setObject_forKey(value, ProtocolObject::from_ref(key)) };
        };
        let text = |s: &str| NSString::from_str(s);
        let domain = cookie.domain.clone().unwrap_or_else(|| host_of(url));
        // SAFETY: Foundation's cookie property keys (statics).
        unsafe {
            put(NSHTTPCookieName, &text(&cookie.name));
            put(NSHTTPCookieValue, &text(&cookie.value));
            put(NSHTTPCookieDomain, &text(&domain));
            put(NSHTTPCookiePath, &text(cookie.path.as_deref().unwrap_or("/")));
            match cookie_expiry(cookie, now_seconds()) {
                Some(at) => put(NSHTTPCookieExpires, &NSDate::dateWithTimeIntervalSince1970(at as f64)),
                None => put(NSHTTPCookieDiscard, &text("TRUE")),
            }
            if cookie.is_secure == Some(true) {
                put(NSHTTPCookieSecure, &text("TRUE"));
            }
            if cookie.is_http_only == Some(true) {
                // (Foundation reads it from its Set-Cookie name: there's no constant of it)
                put(&text("HttpOnly"), &text("TRUE"));
            }
            match cookie.same_site {
                Some(HTTPCookieSameSitePolicy::LAX) => put(NSHTTPCookieSameSitePolicy, NSHTTPCookieSameSiteLax),
                Some(HTTPCookieSameSitePolicy::STRICT) => put(NSHTTPCookieSameSitePolicy, NSHTTPCookieSameSiteStrict),
                // (None: Foundation's default, which sends it everywhere)
                Some(HTTPCookieSameSitePolicy::NONE) | None => {}
            }
        }
        // SAFETY: the dictionary is of cookie properties.
        let Some(made) = (unsafe { NSHTTPCookie::cookieWithProperties(&properties) }) else { return done() };
        let done = RefCell::new(Some(done));
        let block = RcBlock::new(move || {
            if let Some(done) = done.borrow_mut().take() {
                done();
            }
        });
        // SAFETY: the store's method, the handler copied by WebKit.
        unsafe { store.setCookie_completionHandler(&made, Some(&block)) };
    }

    fn get(&self, url: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>) {
        let Some(store) = cookie_store() else { return done(Vec::new()) };
        let done = RefCell::new(Some(done));
        cookies_for(&store, url.to_string(), move |cookies| {
            if let Some(done) = done.borrow_mut().take() {
                done(cookies.iter().map(|c| cookie_of(c)).collect());
            }
        });
    }

    fn remove_all(&self, done: Box<dyn FnOnce() + Send>) {
        let Some(mtm) = MainThreadMarker::new() else { return done() };
        let done = RefCell::new(Some(done));
        let block = RcBlock::new(move || {
            if let Some(done) = done.borrow_mut().take() {
                done();
            }
        });
        // SAFETY: the default data store's method, the cookies' type a static of WebKit's, the handler copied.
        unsafe {
            let types = NSSet::from_slice(&[WKWebsiteDataTypeCookies]);
            WKWebsiteDataStore::defaultDataStore(mtm).removeDataOfTypes_modifiedSince_completionHandler(
                &types,
                &NSDate::distantPast(),
                &block,
            );
        }
    }

    fn remove(&self, url: &str, done: Box<dyn FnOnce() + Send>) {
        let Some(store) = cookie_store() else { return done() };
        let done = Rc::new(RefCell::new(Some(done)));
        let kept = store.clone();
        cookies_for(&store, url.to_string(), move |cookies| {
            let finish = {
                let done = done.clone();
                move || {
                    if let Some(done) = done.borrow_mut().take() {
                        done();
                    }
                }
            };
            if cookies.is_empty() {
                return finish();
            }
            // (done when the last is deleted)
            let left = Rc::new(Cell::new(cookies.len()));
            let finish = Rc::new(finish);
            for c in &cookies {
                let (left, finish) = (left.clone(), finish.clone());
                let block = RcBlock::new(move || {
                    left.set(left.get() - 1);
                    if left.get() == 0 {
                        finish();
                    }
                });
                // SAFETY: the store's method, the handler copied by WebKit.
                unsafe { kept.deleteCookie_completionHandler(c, Some(&block)) };
            }
        });
    }
}
