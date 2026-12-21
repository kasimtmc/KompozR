//! The WebView on the platform's own engine in a real window (`KOMPOZ_DISPLAY_TESTS=1`; on Windows — WebView2,
//! preinstalled on CI's runners — and macOS — WKWebView —, skipped elsewhere): the app (this test run again, in a
//! process of its own) shows a WebView over its window and drives it from a coroutine, saying each step's outcome on
//! its standard error ("webview: ok <step>", "webview: FAILED <step>: …", "webview: done"), the test reading them:
//! - the cookie store before any WebView is shown: a cookie set and read back;
//! - HTML shown: loaded, its title;
//! - a script's result (JSON);
//! - the JS bridge both ways: the page's `kmpJsBridge.callNative` to the app's handler, its answer to the page's
//!   callback;
//! - the console's messages to the app's `ConsoleBridge`;
//! - the history: two pages (files) one after the other, back and forward;
//! - cookies: set, read back, removed for their URL, all removed;
//! - interception: a page's own navigation rejected (it stays), a load turned into another page's (Modify);
//! - HTML at a base URL (WebView2: served there by `WebResourceRequested`, as `NavigateToString` has none): its
//!   address and origin the base's (its relative links of it, the site's cookie read by its script), told at it;
//! - (macOS) the WKWebView cut to a scroll container's clip and masked where the app draws over it (its hit testing
//!   too), the page's cursor the app's, the interaction state's history kept as the WebView goes and comes back;
//! - (Windows) the page drawn into the app's content (its pixels on the screen where the WebView is, the app's box
//!   drawn over it), the mouse's hover reaching the page and its cursor the app's, a press giving the page the
//!   keyboard (typed into its field through WebView2's own input window), a press elsewhere taking it back, the
//!   saved state (the page's URL and its scroll: WebView2 has no session to give) restored as the WebView comes back.

#![allow(non_snake_case)]

// (the library linked as an app links it: its start hook sets the platform's engine as the app starts)
#[cfg(any(windows, target_os = "macos"))]
kompoz_platform::link_libraries!(kompoz_webview);

#[cfg(any(windows, target_os = "macos"))]
mod on_platform {
    use kompoz_coroutines::{LaunchedEffect, delay_ms};
    use kompoz_foundation::prelude::*;
    use kompoz_runtime::*;
    use kompoz_ui::Modifier;
    use kompoz_webview::*;
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::rc::Rc;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    pub const CHILD: &str = "KOMPOZ_WEBVIEW_DISPLAY_CHILD";
    const DIR: &str = "KOMPOZ_WEBVIEW_DISPLAY_DIR";
    /// The site the cookies are of (and the HTML at a base URL is shown at).
    const SITE: &str = "https://kompoz.example/";

    thread_local! {
        /// Whether the first WebView (`Pages`' own, under the platform's scene) has the focus (for the log: a press
        /// that reaches it gives its page the keyboard).
        static FIRST_FOCUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The interceptor: the page's own navigation to blocked.html stopped, a load of old.html turned into c.html's;
    /// what it was asked, kept.
    #[derive(Default)]
    struct Interceptor {
        asked: RefCell<Vec<String>>,
    }

    impl RequestInterceptor for Interceptor {
        fn on_intercept_url_request(&self, request: WebRequest, _: WebViewNavigator) -> WebRequestInterceptResult {
            self.asked.borrow_mut().push(request.url.clone());
            if request.url.ends_with("blocked.html") {
                return WebRequestInterceptResult::Reject;
            }
            if request.url.ends_with("old.html") {
                let url = request.url.replace("old.html", "c.html");
                return WebRequestInterceptResult::Modify(WebRequest::new(url));
            }
            WebRequestInterceptResult::Allow
        }
    }

    /// The bridge's handler: `{"n": k}` answered with `{"n": k + 1}`.
    struct Increment;

    impl IJsMessageHandler for Increment {
        fn method_name(&self) -> String {
            "Increment".into()
        }
        fn handle(&self, message: JsMessage, _: Option<WebViewNavigator>, callback: Rc<dyn Fn(String)>) {
            let n = JsonValue::parse(&message.params).ok().and_then(|v| v.get("n").and_then(JsonValue::as_i64));
            callback(format!("{{\"n\":{}}}", n.unwrap_or(-100) + 1));
        }
    }

    fn say(line: &str) {
        eprintln!("webview: {line}");
    }

    /// Until `done` holds (polled every 50 ms), at most `seconds`: whether it did.
    async fn until(seconds: u64, done: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < deadline {
            if done() {
                return true;
            }
            delay_ms(50).await;
        }
        done()
    }

    /// A script's result (JSON), or none after 20 s.
    async fn evaluated(navigator: &WebViewNavigator, script: &str) -> Option<String> {
        let result: Rc<RefCell<Option<String>>> = Rc::default();
        let r = result.clone();
        kompoz_runtime::named_args!(
            navigator.evaluate_java_script(
                script,
                callback = Some(Rc::new(move |json: String| *r.borrow_mut() = Some(json)))
            )
        );
        until(20, || result.borrow().is_some()).await;
        result.borrow().clone()
    }

    /// A file's `file://` URL as the engines write it.
    fn file_url(path: &Path) -> String {
        let p = path.to_string_lossy().replace('\\', "/");
        let p = p.replace(' ', "%20");
        if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") }
    }

    /// The steps, each said as it ends (the first that fails ends the run).
    async fn steps(
        state: WebViewState,
        navigator: WebViewNavigator,
        bridge: WebViewJsBridge,
        console: Rc<RefCell<Vec<String>>>,
        interceptor: Rc<Interceptor>,
        dir: PathBuf,
    ) {
        macro_rules! check {
            ($step:expr, $ok:expr, $why:expr) => {
                if $ok {
                    say(&format!("ok {}", $step));
                } else {
                    say(&format!("FAILED {}: {}", $step, $why));
                    return;
                }
            };
        }
        let title = {
            let state = state.clone();
            move || state.page_title().unwrap_or_default()
        };

        // HTML shown, its title.
        let s = state.clone();
        let loaded = until(60, || s.loading_state().is_finished() && title() == "Bir").await;
        check!("html", loaded, format!("loading {:?}, title {:?}", state.loading_state(), title()));

        // A script's result, as JSON.
        let result: Rc<RefCell<Option<String>>> = Rc::default();
        let r = result.clone();
        kompoz_runtime::named_args!(navigator.evaluate_java_script(
            "document.getElementById('p').textContent + (1 + 1)",
            callback = Some(Rc::new(move |json: String| *r.borrow_mut() = Some(json)))
        ));
        let got = until(20, || result.borrow().is_some()).await;
        check!("script", got && result.borrow().as_deref() == Some("\"one2\""), format!("{:?}", result.borrow()));

        // The bridge: the page calls the app, the app's answer comes back to its callback (shown as the title).
        bridge.register(Increment);
        navigator.evaluate_java_script(
            "window.kmpJsBridge.callNative('Increment', JSON.stringify({ n: 41 }), function (d) { document.title = 'cb ' + d; })");
        let answered = until(20, || title() == "cb {\"n\":42}").await;
        check!("bridge", answered, format!("title {:?}", title()));

        // The console.
        navigator.evaluate_java_script("console.warn('dikkat', 5)");
        let heard = until(20, || console.borrow().iter().any(|l| l.contains("\"content\":\"dikkat 5\""))).await;
        let warned = console.borrow().iter().any(|l| l.contains("\"level\":\"warn\"") && l.contains("dikkat 5"));
        check!("console", heard && warned, format!("{:?}", console.borrow()));

        // The history: two files, back, forward.
        kompoz_runtime::named_args!(navigator.load_html_file(
            dir.join("a.html").to_string_lossy().into_owned(),
            read_type = WebViewFileReadType::KOMPOZ_RESOURCE_FILES
        ));
        let a = until(30, || title() == "A").await;
        kompoz_runtime::named_args!(navigator.load_html_file(
            dir.join("b.html").to_string_lossy().into_owned(),
            read_type = WebViewFileReadType::KOMPOZ_RESOURCE_FILES
        ));
        let b = until(30, || title() == "B").await;
        let n = navigator.clone();
        let can_back = until(20, || n.can_go_back()).await;
        check!("history pages", a && b && can_back, format!("title {:?}, back {}", title(), navigator.can_go_back()));
        navigator.navigate_back();
        let back = until(30, || title() == "A").await;
        let n = navigator.clone();
        let can_forward = until(20, || n.can_go_forward()).await;
        check!(
            "history back",
            back && can_forward,
            format!("title {:?}, forward {}", title(), navigator.can_go_forward())
        );
        navigator.navigate_forward();
        let forward = until(30, || title() == "B").await;
        check!("history forward", forward, format!("title {:?}", title()));
        let url = state.last_loaded_url().unwrap_or_default();
        check!("url", url.ends_with("b.html"), format!("url {url:?}"));

        // Cookies.
        let cookies = state.cookie_manager();
        let site = SITE;
        cookies.set_cookie(site, Cookie { expires_date: Some(4_102_444_800), ..Cookie::new("tat", "lokum") }).await;
        cookies.set_cookie(site, Cookie::new("renk", "mavi")).await;
        let read: Vec<String> =
            cookies.get_cookies(site).await.iter().map(|c| format!("{}={}", c.name, c.value)).collect();
        check!(
            "cookies set",
            read.contains(&"tat=lokum".to_string()) && read.contains(&"renk=mavi".to_string()),
            format!("{read:?}")
        );
        cookies.remove_cookies(site).await;
        let left = cookies.get_cookies(site).await.len();
        check!("cookies removed", left == 0, format!("{left} left"));
        cookies.set_cookie(site, Cookie::new("son", "1")).await;
        cookies.remove_all_cookies().await;
        let left = cookies.get_cookies(site).await.len();
        check!("cookies all removed", left == 0, format!("{left} left"));

        // Interception: the page's own navigation to blocked.html stopped (it stays on b.html), a load of old.html
        // turned into c.html's.
        let blocked = file_url(&dir.join("blocked.html"));
        navigator.evaluate_java_script(format!("window.location.href = '{blocked}'"));
        let i = interceptor.clone();
        let asked = until(20, || i.asked.borrow().iter().any(|u| u.ends_with("blocked.html"))).await;
        delay_ms(1500).await;
        let url = state.last_loaded_url().unwrap_or_default();
        check!(
            "interception rejected",
            asked && title() == "B" && !url.ends_with("blocked.html"),
            format!("asked {:?}, title {:?}, url {url:?}", interceptor.asked.borrow(), title())
        );
        navigator.load_url(file_url(&dir.join("old.html")));
        let modified = until(30, || title() == "C").await;
        let url = state.last_loaded_url().unwrap_or_default();
        check!(
            "interception modified",
            modified && url.ends_with("c.html"),
            format!("title {:?}, url {url:?}", title())
        );

        // HTML at a base URL: the page at the base's address, of its origin (its relative link of the base, the
        // site's cookie read by its script), told at it.
        cookies.set_cookie(site, Cookie::new("taban", "evet")).await;
        let base = format!("{site}dizin/sayfa");
        kompoz_runtime::named_args!(navigator.load_html(
            "<!DOCTYPE html><html><head><title>Taban</title></head><body><a id='rel' href='yan'>yan</a></body></html>",
            base_url = Some(base.clone())
        ));
        let shown = until(30, || title() == "Taban" && state.loading_state().is_finished()).await;
        let script = "location.href + ' ' + document.getElementById('rel').href + ' ' + document.cookie";
        let wanted = format!("{base} {site}dizin/yan taban=evet");
        let mut seen = None;
        for _ in 0..40 {
            seen = evaluated(&navigator, script).await;
            if seen.as_deref().is_some_and(|s| s.trim_matches('"') == wanted) {
                break;
            }
            delay_ms(250).await;
        }
        let url = state.last_loaded_url().unwrap_or_default();
        check!(
            "html at a base url",
            shown && seen.as_deref().is_some_and(|s| s.trim_matches('"') == wanted) && url == base,
            format!("title {:?}, the page says {seen:?} (wanted {wanted:?}), url {url:?}", title())
        );
        cookies.remove_all_cookies().await;

        #[cfg(target_os = "macos")] // (macOS)
        {
            if !mac::steps(&dir).await {
                return;
            }
        }
        #[cfg(windows)] // (Windows)
        {
            if !win::steps().await {
                return;
            }
        }
        say("done");
    }

    /// macOS's own steps: WKWebView laid over the window, cut to what shows of the WebView — a scroll container's
    /// clip, the app's content drawn over it (the clip's mask and its hit testing) —, the page's cursor the app's, the
    /// interaction state (its history) saved as the WebView goes and restored as it comes back. A scene of its own
    /// (`Scene`, in `Pages`, empty until these steps show it): over the whole window (the first WebView all covered,
    /// so hidden), a 300×250 dp scroll container (a Column) holding 100 dp of space, a 300×300 dp WebView, 400 dp
    /// more; a 60×40 dp box drawn over the WebView at (200, 120) dp of the window. The app at 1 px a dp a point
    /// (`KOMPOZ_SCALE=1`): its points are dp, the page's CSS px too.
    #[cfg(target_os = "macos")]
    pub mod mac {
        use super::{evaluated, say, until};
        use kompoz_coroutines::delay_ms;
        use kompoz_foundation::prelude::*;
        use kompoz_graphics::{Color, UnitExt};
        use kompoz_runtime::*;
        use kompoz_ui::Modifier;
        use kompoz_webview::*;
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2::{MainThreadMarker, msg_send, sel};
        use objc2_app_kit::{
            NSApplication, NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSTrackingAreaOptions, NSView,
            NSWindow,
        };
        use objc2_core_graphics::CGPath;
        use objc2_foundation::NSPoint;
        use objc2_quartz_core::CAShapeLayer;
        use std::cell::RefCell;
        use std::path::Path;

        /// The page: a link (a pointing hand), text (an I-beam), a box asking for a vertical resize's cursor, CSS px
        /// from its top left.
        const PAGE: &str = "<html><head><title>Mac</title><style>body { margin: 0 } p { margin: 0 }</style>\
            <script>window.moves = []; document.addEventListener('mousemove', function (e) { window.moves.push(e.clientX + ',' + e.clientY); });</script>\
            </head><body>\
            <a href='#' style='position: absolute; left: 10px; top: 10px; width: 120px; height: 40px; display: block; background: #ccd'></a>\
            <p style='position: absolute; left: 10px; top: 70px; font-size: 20px; line-height: 24px'>metin metin metin</p>\
            <div style='position: absolute; left: 10px; top: 110px; width: 100px; height: 30px; cursor: ns-resize'></div>\
            </body></html>";

        /// What the steps drive of the scene.
        #[derive(Clone)]
        struct Handles {
            shown: MutableState<bool>,
            web_shown: MutableState<bool>,
            state: WebViewState,
            navigator: WebViewNavigator,
            scroll: ScrollState,
        }

        thread_local! {
            static SCENE: RefCell<Option<Handles>> = const { RefCell::new(None) };
        }

        #[kompozable]
        pub fn Scene() {
            let shown = remember(|| mutable_state_of(false));
            let web_shown = remember(|| mutable_state_of(true));
            let state = remember_saveable_web_view_state("");
            let navigator = remember_web_view_navigator();
            let scroll = remember_scroll_state();
            let handles = Handles { shown, web_shown, state, navigator, scroll };
            SCENE.with(|s| *s.borrow_mut() = Some(handles.clone()));
            if handles.shown.get() {
                let h = handles.clone();
                Box(
                    modifier = Modifier.fill_max_size().background(Color::White),
                    content = move || {
                        let inner = h.clone();
                        Column(
                            modifier = Modifier.width(300.dp()).height(250.dp()).vertical_scroll(&h.scroll),
                            content = move || {
                                Spacer(Modifier.height(100.dp()));
                                if inner.web_shown.get() {
                                    WebView(
                                        inner.state.clone(),
                                        modifier = Modifier.width(300.dp()).height(300.dp()),
                                        navigator = inner.navigator.clone(),
                                    );
                                } else {
                                    Spacer(Modifier.height(300.dp()));
                                }
                                Spacer(Modifier.height(400.dp()));
                            },
                        );
                        Box(modifier =
                            Modifier.offset(200.dp(), 120.dp()).width(60.dp()).height(40.dp()).background(Color::Red));
                    },
                );
            }
        }

        fn handles() -> Handles {
            SCENE.with(|s| s.borrow().clone()).expect("Pages shows the scene")
        }

        fn mtm() -> MainThreadMarker {
            MainThreadMarker::new().expect("the app's coroutines run on the main thread")
        }

        /// The app's window, and its content view.
        fn window() -> Option<(Retained<NSWindow>, Retained<NSView>)> {
            let w = NSApplication::sharedApplication(mtm()).windows().iter().find(|w| w.isVisible())?;
            let content = w.contentView()?;
            Some((w, content))
        }

        /// The views of class `name` under `view`, in their order (subviews in the order they were added).
        fn views_of(view: &NSView, name: &std::ffi::CStr, out: &mut Vec<Retained<NSView>>) {
            for v in view.subviews().iter() {
                if v.class().name() == name {
                    out.push(v.clone());
                }
                views_of(&v, name, out);
            }
        }

        /// The WKWebViews' clips (KompozWebClip): the first WebView's first, the scene's after it.
        fn clips() -> Vec<Retained<NSView>> {
            let mut out = Vec::new();
            if let Some((_, content)) = window() {
                views_of(&content, c"KompozWebClip", &mut out);
            }
            out
        }

        /// `view`'s frame in the content view, top down (x, y, width, height).
        fn frame_in_content(view: &NSView) -> (f64, f64, f64, f64) {
            let Some((_, content)) = window() else { return (f64::NAN, f64::NAN, 0.0, 0.0) };
            let r = content.convertRect_fromView(view.bounds(), Some(view));
            let y = if content.isFlipped() {
                r.origin.y
            } else {
                content.bounds().size.height - r.origin.y - r.size.height
            };
            (r.origin.x, y, r.size.width, r.size.height)
        }

        fn near(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
            (a.0 - b.0).abs() <= 1.0 && (a.1 - b.1).abs() <= 1.0 && (a.2 - b.2).abs() <= 1.0 && (a.3 - b.3).abs() <= 1.0
        }

        /// The scene's clip and its WKWebView (its only subview).
        fn scene_clip() -> Option<(Retained<NSView>, Retained<NSView>)> {
            let clips = clips();
            let clip = clips.get(1)?.clone();
            let web = clip.subviews().firstObject()?;
            Some((clip, web))
        }

        /// Whether the clip's mask shows the page at (`x`, `y`) of the clip (its points, top down): none: no mask.
        fn mask_shows(clip: &NSView, x: f64, y: f64) -> Option<bool> {
            let layer = clip.layer()?;
            let mask = layer.mask()?;
            let shape = mask.downcast::<CAShapeLayer>().ok()?;
            let path = shape.path()?;
            let p = clip.convertPointToLayer(NSPoint::new(x, y));
            // SAFETY: a path of the mask's, no transform (null).
            Some(unsafe { CGPath::contains_point(Some(&path), std::ptr::null(), p, false) })
        }

        /// What the clip's hit testing finds at (`x`, `y`) of the clip: whether it's the page (a view in the
        /// WKWebView), none where it lets the app's view have it.
        fn hits_page(clip: &NSView, web: &NSView, x: f64, y: f64) -> bool {
            // (hitTest: takes its superview's points)
            let Some(superview) = (unsafe { clip.superview() }) else { return false };
            let p = superview.convertPoint_fromView(NSPoint::new(x, y), Some(clip));
            clip.hitTest(p).is_some_and(|v| v.isDescendantOf(web))
        }

        /// The owners of the tracking areas of `view` and of the views in it that ask for the mouse's moves and
        /// hold the window's point `at` (an area "in the visible rect" holds the view's visible part), with their
        /// classes: those AppKit tells a move there.
        fn move_owners(view: &NSView, at: NSPoint, out: &mut Vec<(Retained<AnyObject>, String)>) {
            let p = view.convertPoint_fromView(at, None);
            for area in view.trackingAreas().iter() {
                let options = area.options();
                if !options.contains(NSTrackingAreaOptions::MouseMoved) {
                    continue;
                }
                let r = if options.contains(NSTrackingAreaOptions::InVisibleRect) {
                    view.visibleRect()
                } else {
                    area.rect()
                };
                let inside = p.x >= r.origin.x
                    && p.x < r.origin.x + r.size.width
                    && p.y >= r.origin.y
                    && p.y < r.origin.y + r.size.height;
                if let Some(owner) = area.owner().filter(|_| inside) {
                    let class = owner.class().name().to_string_lossy().into_owned();
                    out.push((owner, format!("{class} (options {:#x})", options.0)));
                }
            }
            for sub in view.subviews().iter() {
                move_owners(&sub, at, out);
            }
        }

        /// The mouse moved to (`x`, `y`) of the page (CSS px, its points): told to the app's view (as entered,
        /// then moved: its hover) and to the owners of the WKWebView's tracking areas there (WebKit's own handler:
        /// the page's mouse events), as AppKit's tracking of the mouse tells them. Those told, named.
        fn move_mouse(web: &NSView, x: f64, y: f64) -> String {
            let Some((window, content)) = window() else { return "no window".into() };
            let at = web.convertPoint_toView(NSPoint::new(x, y), None);
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                NSEventType::MouseMoved,
                at,
                NSEventModifierFlags(0),
                0.0,
                window.windowNumber(),
                None,
                0,
                0,
                0.0,
            );
            let Some(event) = event else { return "no event".into() };
            // SAFETY: NSResponder's mouse methods, with a mouse event, on the main thread.
            unsafe {
                let _: () = msg_send![&*content, mouseEntered: &*event];
                let _: () = msg_send![&*content, mouseMoved: &*event];
            }
            let mut owners = Vec::new();
            move_owners(web, at, &mut owners);
            let mut told = Vec::new();
            for (owner, name) in owners {
                // SAFETY: NSObject's `respondsToSelector:` (an owner is an NSObject).
                let answers: bool = unsafe { msg_send![&*owner, respondsToSelector: sel!(mouseMoved:)] };
                if answers {
                    // SAFETY: a tracking area owner's mouse method (it answers it), with a mouse event, on the main
                    // thread.
                    let _: () = unsafe { msg_send![&*owner, mouseMoved: &*event] };
                    told.push(name);
                }
            }
            if told.is_empty() { "no tracking area of WebKit's there".into() } else { told.join(", ") }
        }

        /// The app's cursor now, named where it is one of those the app shows (for the log).
        #[allow(deprecated)]
        fn shown_cursor() -> String {
            let now = NSCursor::currentCursor();
            let named = [
                (NSCursor::arrowCursor(), "arrow"),
                (NSCursor::pointingHandCursor(), "pointing hand"),
                (NSCursor::IBeamCursor(), "I-beam"),
                (NSCursor::resizeUpDownCursor(), "up-down resize"),
                (NSCursor::resizeLeftRightCursor(), "left-right resize"),
                (NSCursor::crosshairCursor(), "crosshair"),
                (NSCursor::closedHandCursor(), "closed hand"),
                (NSCursor::operationNotAllowedCursor(), "not allowed"),
            ];
            named.iter().find(|(c, _)| *c == now).map_or_else(|| format!("{now:?}"), |(_, name)| (*name).to_string())
        }

        /// The app made active and its window key (as a click on it would).
        fn act_key() {
            let app = NSApplication::sharedApplication(mtm());
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
            if let Some((window, _)) = window() {
                window.makeKeyAndOrderFront(None);
            }
        }

        /// Whether the app's window is the key window of the active app (where WebKit's page hears the mouse).
        fn is_key() -> bool {
            NSApplication::sharedApplication(mtm()).isActive() && window().is_some_and(|(w, _)| w.isKeyWindow())
        }

        /// The app's activity, its window's and its window's first responder (for the log).
        fn activity() -> String {
            let app = NSApplication::sharedApplication(mtm());
            let (key, responder) = window().map_or((false, "no window".to_string()), |(w, _)| {
                let responder =
                    w.firstResponder().map_or("none".to_string(), |r| r.class().name().to_string_lossy().into_owned());
                (w.isKeyWindow(), responder)
            });
            format!("app active {}, window key {key}, first responder {responder}", app.isActive())
        }

        /// The page's `document.title` (asked of the page itself: the state's title is the last one told, kept as
        /// the WebView goes), once it is `title` or after 15 s.
        async fn title_becomes(navigator: &WebViewNavigator, title: &str) -> Option<String> {
            let mut got = None;
            for _ in 0..60 {
                got = evaluated(navigator, "document.title")
                    .await
                    .and_then(|json| JsonValue::parse(&json).ok().and_then(|v| v.as_str().map(str::to_string)));
                if got.as_deref() == Some(title) {
                    break;
                }
                delay_ms(250).await;
            }
            got
        }

        /// The steps, each said as it ends; false at the first that fails.
        pub async fn steps(dir: &Path) -> bool {
            macro_rules! check {
                ($step:expr, $ok:expr, $why:expr) => {
                    if $ok {
                        say(&format!("ok {}", $step));
                    } else {
                        say(&format!("FAILED {}: {}", $step, $why));
                        return false;
                    }
                };
            }
            let h = handles();
            // (the engine's work told: the page's cursor as WebKit's page reports it, the WebView's hover icon)
            h.state.web_settings().log_severity = KLogSeverity::Debug;
            h.shown.set(true);
            h.navigator.load_html(PAGE);
            let s = h.state.clone();
            let loaded =
                until(60, || s.loading_state().is_finished() && s.page_title().as_deref() == Some("Mac")).await;
            check!("macos scene", loaded, format!("title {:?}", h.state.page_title()));

            // The scroll container's clip: the WebView's top 150 dp shows (from 100 dp down to the container's 250),
            // the page whole in the clip from its top; the first WebView, all covered by the scene, hidden.
            let laid = until(20, || {
                scene_clip().is_some_and(|(clip, web)| {
                    !clip.isHidden()
                        && near(frame_in_content(&clip), (0.0, 100.0, 300.0, 150.0))
                        && near(frame_in_content(&web), (0.0, 100.0, 300.0, 300.0))
                })
            })
            .await;
            let first_hidden = clips().first().is_some_and(|c| c.isHidden());
            let (clip, web) = scene_clip().expect("the scene's WebView");
            check!(
                "macos scroll clip",
                laid && first_hidden,
                format!(
                    "clip {:?}, page {:?}, first hidden {first_hidden}",
                    frame_in_content(&clip),
                    frame_in_content(&web)
                )
            );

            // The box drawn over it: at (200..260, 20..60) of the clip, masked out and not hit there; the page's
            // elsewhere.
            let masked = until(20, || mask_shows(&clip, 230.0, 40.0) == Some(false)).await;
            let shows = mask_shows(&clip, 50.0, 40.0) == Some(true) && mask_shows(&clip, 230.0, 100.0) == Some(true);
            check!(
                "macos covered mask",
                masked && shows,
                format!(
                    "under the box {:?}, beside it {:?}, below it {:?}",
                    mask_shows(&clip, 230.0, 40.0),
                    mask_shows(&clip, 50.0, 40.0),
                    mask_shows(&clip, 230.0, 100.0)
                )
            );
            let (under, beside) = (hits_page(&clip, &web, 230.0, 40.0), hits_page(&clip, &web, 50.0, 40.0));
            check!("macos covered hit test", !under && beside, format!("under the box {under}, beside it {beside}"));

            // The page's cursor, the app's: a link's hand, text's I-beam, a CSS ns-resize, the default elsewhere.
            // (AppKit's up-down resize: deprecated for the row and frame resizes of macOS 15, still the one the app
            // shows for ResizeVertical — services::cursor)
            #[allow(deprecated)]
            let cursors: [(f64, f64, Retained<NSCursor>, &str); 4] = [
                (60.0, 30.0, NSCursor::pointingHandCursor(), "pointing hand"),
                (30.0, 82.0, NSCursor::IBeamCursor(), "I-beam"),
                (40.0, 125.0, NSCursor::resizeUpDownCursor(), "up-down resize"),
                (150.0, 140.0, NSCursor::arrowCursor(), "arrow"),
            ];
            // The page hears the mouse only in the key window of the active app: WebKit gives an inactive page's
            // moves to its scrollbars alone (WebPage's handleMouseEvent, its focus controller not active), as a Mac
            // app's background window shows no hover. So the app made active and the window key first; where this
            // machine doesn't make it so, the page can't hear the mouse — there the app's half is checked: the
            // page's cursor told of a move of the page's own at the point (a DOM mousemove), shown by the app's view
            // as the mouse moves over it.
            act_key();
            let key = until(10, is_key).await;
            say(&format!("macos window key in the active app: {key} ({})", activity()));
            for (x, y, cursor, name) in cursors {
                let mut shown = until(10, || {
                    move_mouse(&web, x, y);
                    NSCursor::currentCursor() == cursor
                })
                .await;
                say(&format!("macos cursor at ({x}, {y}): moves told to {}", move_mouse(&web, x, y)));
                // (what the page heard of the mouse: with the engine's log of the page's cursor and the WebView's
                // hover icon, where it stopped if it did)
                let moves = evaluated(&h.navigator, "window.moves.slice(-3).join(' ')").await;
                let heard = moves.as_deref().is_some_and(|m| m.contains(&format!("{x},{y}")));
                say(&format!(
                    "macos cursor at ({x}, {y}): shows {}, the page's last moves {moves:?}, {}",
                    shown_cursor(),
                    activity()
                ));
                if !shown && !heard && !is_key() {
                    say(&format!("macos cursor at ({x}, {y}): the window isn't key here: the page's own move"));
                    let script = format!(
                        "(function () {{ var t = document.elementFromPoint({x}, {y}); \
                         var e = {{ clientX: {x}, clientY: {y}, bubbles: true }}; \
                         t.dispatchEvent(new MouseEvent('mousemove', e)); \
                         return t.nodeName; }})()"
                    );
                    let target = evaluated(&h.navigator, &script).await;
                    shown = until(10, || {
                        move_mouse(&web, x, y);
                        NSCursor::currentCursor() == cursor
                    })
                    .await;
                    say(&format!("macos cursor at ({x}, {y}): over {target:?}: shows {}", shown_cursor()));
                }
                check!(
                    format!("macos cursor {name}"),
                    shown,
                    format!("at ({x}, {y}): {}, {}", shown_cursor(), activity())
                );
            }

            // Scrolled 150 dp: the WebView from -50 to 250 of the window, its top 50 cut by the container; the box
            // (which stays: 120..160 of the window, the same rects drawn over it there) now at the page's 170..210,
            // 120..160 of the clip — masked there, shown where the page's 20..60 under it was before (its part in
            // the shown rows 50..300 would be 0..10 of the clip, had the engine not been told the box moved on the
            // page).
            h.scroll.scroll_to(150).await;
            let scrolled = until(20, || {
                near(frame_in_content(&clip), (0.0, 0.0, 300.0, 250.0))
                    && near(frame_in_content(&web), (0.0, -50.0, 300.0, 300.0))
                    && mask_shows(&clip, 230.0, 140.0) == Some(false)
                    && mask_shows(&clip, 230.0, 5.0) == Some(true)
            })
            .await;
            check!(
                "macos scrolled clip",
                scrolled,
                format!(
                    "clip {:?}, page {:?}, under the box {:?}, at the page's 20..60 under it before {:?}",
                    frame_in_content(&clip),
                    frame_in_content(&web),
                    mask_shows(&clip, 230.0, 140.0),
                    mask_shows(&clip, 230.0, 5.0)
                )
            );
            let (under, above) = (hits_page(&clip, &web, 230.0, 140.0), hits_page(&clip, &web, 230.0, 5.0));
            check!("macos scrolled hit test", !under && above, format!("under the box {under}, above it {above}"));
            h.scroll.scroll_to(0).await;

            // The interaction state: two pages, the WebView gone (its state saved) and back — the same page, its
            // history with it (WKWebView's interactionState: only it has the history).
            for (name, title) in [("a.html", "A"), ("b.html", "B")] {
                kompoz_runtime::named_args!(h.navigator.load_html_file(
                    dir.join(name).to_string_lossy().into_owned(),
                    read_type = WebViewFileReadType::KOMPOZ_RESOURCE_FILES
                ));
                let got = title_becomes(&h.navigator, title).await;
                check!(format!("macos page {title}"), got.as_deref() == Some(title), format!("{got:?}"));
            }
            h.web_shown.set(false);
            let gone = until(20, || clips().len() == 1).await;
            check!("macos web view gone", gone && h.state.view_state().is_some(), format!("{} clips", clips().len()));
            h.web_shown.set(true);
            let back = until(20, || clips().len() == 2).await;
            let title = title_becomes(&h.navigator, "B").await;
            check!("macos state restored", back && title.as_deref() == Some("B"), format!("title {title:?}"));
            h.navigator.navigate_back();
            let previous = title_becomes(&h.navigator, "A").await;
            check!("macos restored history", previous.as_deref() == Some("A"), format!("title {previous:?}"));
            h.shown.set(false);
            true
        }
    }

    /// Windows' own steps: the page drawn into the app's content — captured from WebView2's visual, so that the app
    /// draws over it —, the mouse's hover sent to the page and its cursor shown by the app, the keyboard the page's
    /// as it is pressed (its field typed into through WebView2's input window, a child of the app's) and the app's
    /// again as something else is pressed. A scene of its own (`Scene`, in `Pages`, empty until these steps show
    /// it): over the whole window (white), a 300×200 dp WebView at its top left, a 60×40 dp red box drawn over it at
    /// (200, 20) dp. The app at 1 px a dp (`KOMPOZ_SCALE=1`): the page's CSS px are the window's px.
    #[cfg(windows)]
    pub mod win {
        use super::{evaluated, say, until};
        use kompoz_foundation::prelude::*;
        use kompoz_graphics::{Color, UnitExt};
        use kompoz_runtime::*;
        use kompoz_ui::Modifier;
        use kompoz_ui::input::PointerInputScope;
        use kompoz_webview::*;
        use std::cell::RefCell;
        use std::ffi::c_void;
        use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
        use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, ClientToScreen, CreateCompatibleBitmap,
            CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetPixel, HDC, ReleaseDC,
            SRCCOPY, SelectObject,
        };
        use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow};
        use windows::Win32::UI::HiDpi::GetDpiForWindow;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetCapture, GetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
            KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, CURSOR_SUPPRESSED, CURSORINFO, EnumChildWindows, EnumWindows, FindWindowW, GA_ROOT,
            GW_HWNDPREV, GetAncestor, GetClassNameW, GetClientRect, GetCursor, GetCursorInfo, GetCursorPos,
            GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
            HCURSOR, IDC_APPSTARTING, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM, IDC_SIZENS, IDC_SIZEWE, IDC_WAIT,
            IsChild, IsIconic, IsWindowVisible, LoadCursorW, PW_RENDERFULLCONTENT, SM_CXSCREEN, SM_CXVIRTUALSCREEN,
            SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE, SetCursorPos,
            SetForegroundWindow, ShowWindow, WindowFromPoint,
        };
        use windows_core::{BOOL, PCWSTR, w};

        /// The page: a link (a pointing hand), a field, text; its mouse moves and presses kept for the steps to read.
        const PAGE: &str = "<html><head><title>Win</title><style>body { margin: 0; background: rgb(0, 128, 255) }</style>\
            <script>window.moves = []; document.addEventListener('mousemove', function (e) { window.moves.push(e.clientX + ',' + e.clientY); });</script>\
            </head><body>\
            <a href='#' style='position: absolute; left: 10px; top: 10px; width: 120px; height: 40px; display: block; background: #ccd'></a>\
            <input id='i' style='position: absolute; left: 10px; top: 70px; width: 150px; height: 24px'>\
            <p style='position: absolute; left: 10px; top: 110px; margin: 0; font-size: 20px; line-height: 24px'>metin metin metin</p>\
            </body></html>";

        #[derive(Clone)]
        struct Handles {
            shown: MutableState<bool>,
            web_shown: MutableState<bool>,
            state: WebViewState,
            navigator: WebViewNavigator,
        }

        thread_local! {
            static SCENE: RefCell<Option<Handles>> = const { RefCell::new(None) };
        }

        #[kompozable]
        pub fn Scene() {
            let shown = remember(|| mutable_state_of(false));
            let web_shown = remember(|| mutable_state_of(true));
            let state = remember_saveable_web_view_state("");
            let navigator = remember_web_view_navigator();
            let handles = Handles { shown, web_shown, state, navigator };
            SCENE.with(|s| *s.borrow_mut() = Some(handles.clone()));
            if handles.shown.get() {
                let h = handles.clone();
                // (the scene's surface takes the mouse, as an app's screen does: a press beside its WebView is the
                // app's — without it the press would go through to the first WebView under the scene, Compose's hit
                // testing passing it by a node with no pointer input, and that page would take the keyboard)
                Box(
                    modifier = Modifier
                        .fill_max_size()
                        .background(Color::White)
                        .pointer_input((), |_: PointerInputScope| async {}),
                    content = move || {
                        if h.web_shown.get() {
                            WebView(
                                h.state.clone(),
                                modifier = Modifier.width(300.dp()).height(200.dp()),
                                navigator = h.navigator.clone(),
                            );
                        }
                        Box(modifier =
                            Modifier.offset(200.dp(), 20.dp()).width(60.dp()).height(40.dp()).background(Color::Red));
                    },
                );
            }
        }

        fn handles() -> Handles {
            SCENE.with(|s| s.borrow().clone()).expect("Pages shows the scene")
        }

        /// The app's window (KompozR's class, the app's title).
        fn window() -> Option<HWND> {
            // SAFETY: a query by class and title.
            unsafe { FindWindowW(w!("KompozWindow"), w!("WebView")) }.ok()
        }

        /// (`x`, `y`) of the window's client area on the screen.
        fn on_screen(x: i32, y: i32) -> Option<POINT> {
            let mut p = POINT { x, y };
            // SAFETY: the window's handle, the point written.
            unsafe { ClientToScreen(window()?, &mut p) }.as_bool().then_some(p)
        }

        /// The screen's color at (`x`, `y`) of the window's client area (r, g, b).
        fn pixel(x: i32, y: i32) -> Option<(u8, u8, u8)> {
            let p = on_screen(x, y)?;
            // SAFETY: the screen's device context, released after the read.
            let c = unsafe {
                let dc = GetDC(None);
                let c = GetPixel(dc, p.x, p.y);
                ReleaseDC(None, dc);
                c
            };
            (c.0 != u32::MAX).then_some((c.0 as u8, (c.0 >> 8) as u8, (c.0 >> 16) as u8))
        }

        fn near(a: Option<(u8, u8, u8)>, b: (u8, u8, u8)) -> bool {
            a.is_some_and(|a| a.0.abs_diff(b.0) <= 8 && a.1.abs_diff(b.1) <= 8 && a.2.abs_diff(b.2) <= 8)
        }

        /// Window `h` made the foreground window, as a user's click on it would. Windows lets a process take the
        /// foreground (SetForegroundWindow) only on its terms — among them, that it received the last input — and a
        /// test's process has none of the user's: on CI's runner the foreground is another process's (the desktop's,
        /// Progman, once the agent's console is minimized). A mouse input without flags is none (nothing moved or
        /// pressed: Windows drops it), so the window is brought in front in three ways, by turns, until it is (five
        /// seconds at most):
        /// - a hot key of this thread's (F22, on no keyboard) pressed (SendInput): Windows gives it to the thread
        ///   (WM_HOTKEY), to no window, and the thread is the last input's — how Chromium's interactive tests take the
        ///   foreground (ui::ForegroundHelper). Enough on the window's own thread; on another thread of the process (a
        ///   reader beside the app's message loop) CI's runner has refused it;
        /// - an Alt tap (SendInput): pressing Alt lets SetForegroundWindow through (LockSetForegroundWindow's
        ///   documentation; AutoHotkey's WinActivate does it so). It goes to the foreground window, so it is sent only
        ///   while that is another process's — none of the app's windows sees it (no menu entered) — and given time to
        ///   arrive before the window comes in front;
        /// - this thread's input joined to the foreground window's thread's for the moment (AttachThreadInput): a
        ///   thread sharing the foreground's input queue may set the foreground window, whatever the last input was.
        ///
        /// What brought it is logged ("to_foreground: in front after …"), or, if nothing did, what was tried.
        fn to_foreground(h: HWND) {
            use std::time::{Duration, Instant};
            use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
            use windows::Win32::UI::Input::KeyboardAndMouse::{
                HOT_KEY_MODIFIERS, KEYBD_EVENT_FLAGS, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY, VK_F22, VK_MENU,
            };
            use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY};
            /// The hot key's id (the thread's own).
            const HOT_KEY: i32 = 0x4B46;
            fn press(vk: VIRTUAL_KEY) {
                let key = |flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } },
                };
                let keys = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
                // SAFETY: inputs of the system's, their size told.
                let _ = unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
            }
            // Window `w`'s thread and process.
            let owner = |w: HWND| {
                let mut pid = 0;
                // SAFETY: a query, `pid` written.
                let thread = unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
                (thread, pid)
            };
            // SAFETY: a query.
            if unsafe { GetForegroundWindow() } == h {
                return;
            }
            // SAFETY: a hot key of the thread's (no window's), taken out below.
            let hot_key = unsafe { RegisterHotKey(None, HOT_KEY, HOT_KEY_MODIFIERS(0), u32::from(VK_F22.0)) }.is_ok();
            // SAFETY: a query.
            let me = unsafe { GetCurrentThreadId() };
            let deadline = Instant::now() + Duration::from_secs(5);
            let (mut way, mut hot_keys, mut joined) = (None, 0, 0);
            for turn in 0.. {
                // SAFETY: a query.
                let front = unsafe { GetForegroundWindow() };
                if front == h {
                    if let Some(way) = way {
                        eprintln!("to_foreground: in front after {way}");
                    }
                    break;
                }
                if Instant::now() >= deadline {
                    eprintln!(
                        "to_foreground: not in front in 5 s (the hot key registered: {hot_key}, its messages received: \
                         {hot_keys}; the foreground's input joined: {joined} times)"
                    );
                    break;
                }
                let (front_thread, front_process) = owner(front);
                let mut set = true;
                if front_process != owner(h).1 {
                    match turn % 3 {
                        0 if hot_key => {
                            press(VK_F22);
                            let given = Instant::now() + Duration::from_secs(1);
                            let mut msg = MSG::default();
                            // SAFETY: the thread's hot key messages taken, `msg` written.
                            while !unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool() {
                                if Instant::now() >= given {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            hot_keys += usize::from(msg.message == WM_HOTKEY);
                            way = Some("the hot key");
                        }
                        2 if front_thread != 0 && front_thread != me => {
                            // SAFETY: this thread's input joined to the foreground's thread's, parted below.
                            if unsafe { AttachThreadInput(me, front_thread, true) }.as_bool() {
                                joined += 1;
                                // SAFETY: the app's window, by its handle; the input parted as it was joined.
                                unsafe {
                                    let _ = windows::Win32::UI::WindowsAndMessaging::BringWindowToTop(h);
                                    let _ = SetForegroundWindow(h);
                                    let _ = AttachThreadInput(me, front_thread, false);
                                }
                                set = false;
                                way = Some("joining the foreground's input");
                            }
                        }
                        _ => {
                            press(VK_MENU);
                            std::thread::sleep(Duration::from_millis(50));
                            way = Some("an Alt tap");
                        }
                    }
                }
                if set {
                    // SAFETY: the app's window, by its handle.
                    let _ = unsafe { SetForegroundWindow(h) };
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if hot_key {
                // SAFETY: the thread's hot key, registered above.
                let _ = unsafe { UnregisterHotKey(None, HOT_KEY) };
            }
        }

        /// The mouse moved to (`x`, `y`) of the window's client area (the real mouse: its messages Windows' own).
        fn move_mouse(x: i32, y: i32) {
            if let (Some(window), Some(p)) = (window(), on_screen(x, y)) {
                to_foreground(window);
                // SAFETY: the cursor moved.
                let _ = unsafe { SetCursorPos(p.x, p.y) };
            }
        }

        /// The points the drawn check reads (the window's client area's): the page, the app's box over it, the
        /// window's white beside it.
        const DRAWN_POINTS: [(i32, i32); 3] = [(150, 170), (230, 40), (400, 100)];

        /// Whether the screen shows the app's window at (`x`, `y`) of its client area: the window there (its
        /// top-level one) the app's, the app's window neither minimized nor cloaked (DWM's: placed but not drawn).
        fn shown_at(x: i32, y: i32) -> bool {
            let (Some(app), Some(p)) = (window(), on_screen(x, y)) else { return false };
            let mut cloaked = 0u32;
            // SAFETY: queries of the windows' (the value written, its size told).
            unsafe {
                let _ = DwmGetWindowAttribute(
                    app,
                    DWMWA_CLOAKED,
                    (&raw mut cloaked).cast::<c_void>(),
                    size_of::<u32>() as u32,
                );
                cloaked == 0 && !IsIconic(app).as_bool() && GetAncestor(WindowFromPoint(p), GA_ROOT) == app
            }
        }

        /// Whether the app's window is in front where the drawn check reads the screen: the one the screen shows at
        /// each of the points (what the check reads is the screen's; the keyboard's foreground is the later steps').
        fn in_front() -> bool {
            DRAWN_POINTS.iter().all(|&(x, y)| shown_at(x, y))
        }

        /// The app's window brought in front (restored if minimized, the foreground window, the top of the z-order),
        /// the mouse over its white beside the WebView — as on the runs where the drawn check passed —, until it is
        /// [`in_front`] (true) or `seconds` pass (false).
        async fn bring_in_front(seconds: u64) -> bool {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
            loop {
                if in_front() {
                    return true;
                }
                if std::time::Instant::now() > deadline {
                    return false;
                }
                if let Some(app) = window() {
                    // SAFETY: the app's window shown and brought forward.
                    unsafe {
                        if IsIconic(app).as_bool() {
                            let _ = ShowWindow(app, SW_RESTORE);
                        }
                        let _ = BringWindowToTop(app);
                    }
                }
                move_mouse(400, 300);
                kompoz_coroutines::delay_ms(100).await;
            }
        }

        /// The left button pressed and released where the mouse is.
        fn click() {
            let input = |flags| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } },
            };
            // SAFETY: inputs of the system's, their size told.
            unsafe { SendInput(&[input(MOUSEEVENTF_LEFTDOWN), input(MOUSEEVENTF_LEFTUP)], size_of::<INPUT>() as i32) };
        }

        /// `text` typed (its characters, as an input method's).
        fn type_text(text: &str) {
            let mut inputs = Vec::new();
            for unit in text.encode_utf16() {
                for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                    inputs.push(INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: unit, dwFlags: flags, ..Default::default() } },
                    });
                }
            }
            // SAFETY: as above.
            unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        }

        /// The cursor the screen shows (none: no cursor info), with its flags: `CURSOR_SHOWING`, or
        /// `CURSOR_SUPPRESSED` — a machine without a mouse (CI's runners): the system draws no cursor, its info's
        /// cursor is none whatever the windows set.
        fn screen_cursor() -> Option<CURSORINFO> {
            let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
            // SAFETY: the info written (its size told).
            unsafe { GetCursorInfo(&mut info) }.is_ok().then_some(info)
        }

        /// Whether the system draws no cursor here (`CURSOR_SUPPRESSED`).
        fn suppressed() -> bool {
            screen_cursor().is_some_and(|i| i.flags.0 & CURSOR_SUPPRESSED.0 != 0)
        }

        /// The cursor shown: the screen's; where the system suppresses it, the one the app's window set (its
        /// thread's, `SetCursor`'s in WM_SETCURSOR as the mouse moved: the steps run on the window's thread) — what
        /// would show with a mouse.
        fn shown() -> HCURSOR {
            if suppressed() {
                // SAFETY: a query of this thread's cursor.
                unsafe { GetCursor() }
            } else {
                screen_cursor().map(|i| i.hCursor).unwrap_or_default()
            }
        }

        /// Whether the cursor shown now is the system's `id`.
        fn cursor_is(id: PCWSTR) -> bool {
            // SAFETY: a system cursor loaded (shared, never freed).
            unsafe { LoadCursorW(None, id) }.is_ok_and(|c| c == shown())
        }

        /// A cursor named where it is one of the system's (for the log).
        fn cursor_name(cursor: HCURSOR) -> String {
            [
                (IDC_ARROW, "arrow"),
                (IDC_HAND, "hand"),
                (IDC_IBEAM, "I-beam"),
                (IDC_CROSS, "cross"),
                (IDC_SIZENS, "size NS"),
                (IDC_SIZEWE, "size WE"),
                (IDC_WAIT, "wait"),
                (IDC_APPSTARTING, "app starting"),
            ]
            .into_iter()
            // SAFETY: a system cursor loaded (shared, never freed).
            .find(|&(id, _)| unsafe { LoadCursorW(None, id) }.is_ok_and(|c| c == cursor))
            .map_or_else(|| format!("{:?}", cursor.0), |(_, name)| name.to_string())
        }

        /// The cursor the screen shows, named, its flags (1 showing, 2 suppressed — a machine without a mouse), the
        /// one the app's window set (its thread's), and the window under the mouse: the app's, a child of it (its
        /// class), or another (for the log).
        fn shown_cursor() -> String {
            let Some(info) = screen_cursor() else { return "no cursor info".into() };
            // SAFETY: a query of this thread's cursor.
            let set = cursor_name(unsafe { GetCursor() });
            // SAFETY: a query of the window at a point, its class name written into the buffer.
            let under = unsafe {
                let at = WindowFromPoint(info.ptScreenPos);
                if Some(at) == window() {
                    "the app's window".to_string()
                } else {
                    let mut class = [0u16; 64];
                    let n = GetClassNameW(at, &mut class).max(0) as usize;
                    let class = String::from_utf16_lossy(&class[..n]);
                    let whose = if window().is_some_and(|w| IsChild(w, at).as_bool()) { "a child" } else { "another" };
                    format!("{whose} ({class})")
                }
            };
            format!("{} (flags {}), the app's window set {set}, over {under}", cursor_name(info.hCursor), info.flags.0)
        }

        /// Who has the keyboard: the app's window itself, one of its child windows (WebView2's input window), or
        /// neither.
        fn focus() -> &'static str {
            let Some(window) = window() else { return "no window" };
            // SAFETY: queries of the thread's focus and of the windows' tree.
            let focus = unsafe { GetFocus() };
            if focus == window {
                "the app"
            } else if unsafe { IsChild(window, focus) }.as_bool() {
                "a child"
            } else {
                "neither"
            }
        }

        /// A window's class and handle (for the log; none: "none").
        fn class_of(window: HWND) -> String {
            if window.is_invalid() {
                return "none".into();
            }
            let mut name = [0u16; 128];
            // SAFETY: a query of a window's class, written into the buffer.
            let n = unsafe { GetClassNameW(window, &mut name) };
            format!("{} {:?}", String::from_utf16_lossy(&name[..n.max(0) as usize]), window.0)
        }

        /// A window for the diagnosis: its class and handle, title, process (the app's or another's), rectangle on
        /// the screen, and whether it is visible, minimized and cloaked (DWM's: on the screen but not drawn).
        fn window_line(window: HWND) -> String {
            if window.is_invalid() {
                return "none".into();
            }
            let mut title = [0u16; 128];
            let mut process = 0u32;
            let mut r = RECT::default();
            let mut cloaked = 0u32;
            // SAFETY: queries of a window's, written into the buffers and values given (their sizes told).
            let (n, visible, minimized) = unsafe {
                let n = GetWindowTextW(window, &mut title).max(0) as usize;
                GetWindowThreadProcessId(window, Some(&mut process));
                let _ = GetWindowRect(window, &mut r);
                let _ = DwmGetWindowAttribute(
                    window,
                    DWMWA_CLOAKED,
                    (&raw mut cloaked).cast::<c_void>(),
                    size_of::<u32>() as u32,
                );
                (n, IsWindowVisible(window).as_bool(), IsIconic(window).as_bool())
            };
            let whose = if process == std::process::id() { "the app's" } else { "another's" };
            format!(
                "{} {:?}, process {process} ({whose}), ({}, {})-({}, {}), visible {visible}, minimized {minimized}, \
                 cloaked {cloaked}",
                class_of(window),
                String::from_utf16_lossy(&title[..n]),
                r.left,
                r.top,
                r.right,
                r.bottom
            )
        }

        unsafe extern "system" fn collect(window: HWND, into: LPARAM) -> BOOL {
            // SAFETY: `into` is the `Vec` the caller gave, alive through the enumeration.
            unsafe { (*(into.0 as *mut Vec<HWND>)).push(window) };
            BOOL(1)
        }

        /// The top-level windows (`parent` none) or a window's descendants, in z-order, top first.
        fn windows_of(parent: Option<HWND>) -> Vec<HWND> {
            let mut found: Vec<HWND> = Vec::new();
            let into = LPARAM(&raw mut found as isize);
            // SAFETY: the callback pushes into `found`, alive through the call.
            unsafe {
                match parent {
                    Some(parent) => {
                        let _ = EnumChildWindows(Some(parent), Some(collect), into);
                    }
                    None => {
                        let _ = EnumWindows(Some(collect), into);
                    }
                }
            }
            found
        }

        /// What the screen and the app's windows say where the drawn check failed: the app's window (where, its
        /// DPI, its client area), the screen, the cursor, the foreground window, the window under each point
        /// checked, the app's process's top-level windows, the app's window's children, and the visible windows above
        /// it that overlap it. A line each, for the log.
        fn diagnosis() -> Vec<String> {
            let mut lines = Vec::new();
            let Some(app) = window() else {
                lines.push("no window of class KompozWindow titled WebView".into());
                return lines;
            };
            let mut client = RECT::default();
            // SAFETY: queries of the app's window and of the system's metrics.
            let (dpi, screen, virtual_screen) = unsafe {
                let _ = GetClientRect(app, &mut client);
                (
                    GetDpiForWindow(app),
                    (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)),
                    (
                        GetSystemMetrics(SM_XVIRTUALSCREEN),
                        GetSystemMetrics(SM_YVIRTUALSCREEN),
                        GetSystemMetrics(SM_CXVIRTUALSCREEN),
                        GetSystemMetrics(SM_CYVIRTUALSCREEN),
                    ),
                )
            };
            lines.push(format!("the app's window: {}", window_line(app)));
            lines.push(format!(
                "its client area {}x{} at {:?} on the screen, DPI {dpi}; the screen {}x{}, the virtual screen {:?}",
                client.right,
                client.bottom,
                on_screen(0, 0).map(|p| (p.x, p.y)),
                screen.0,
                screen.1,
                virtual_screen
            ));
            let mut cursor = POINT::default();
            // SAFETY: the point written.
            let _ = unsafe { GetCursorPos(&mut cursor) };
            lines.push(format!("the cursor at ({}, {}): {}", cursor.x, cursor.y, shown_cursor()));
            // SAFETY: a query of the system's.
            lines.push(format!("the foreground window: {}", window_line(unsafe { GetForegroundWindow() })));
            for (x, y) in DRAWN_POINTS {
                let Some(p) = on_screen(x, y) else { continue };
                // SAFETY: queries of the window at a point and of its top-level window.
                let (at, root) = unsafe {
                    let at = WindowFromPoint(p);
                    (at, GetAncestor(at, GA_ROOT))
                };
                lines.push(format!(
                    "at ({x}, {y}) (({}, {}) on the screen) {:?}: {}, its top-level window {}",
                    p.x,
                    p.y,
                    pixel(x, y),
                    class_of(at),
                    window_line(root)
                ));
            }
            for top in windows_of(None) {
                let mut process = 0u32;
                // SAFETY: a query of a window's process.
                unsafe { GetWindowThreadProcessId(top, Some(&mut process)) };
                if process == std::process::id() {
                    lines.push(format!("a top-level window of the app's process: {}", window_line(top)));
                }
            }
            for child in windows_of(Some(app)) {
                lines.push(format!("a child of the app's window: {}", window_line(child)));
            }
            let mut r = RECT::default();
            // SAFETY: the app's window's rectangle written.
            let _ = unsafe { GetWindowRect(app, &mut r) };
            let mut above = app;
            for _ in 0..200 {
                // SAFETY: a walk up the z-order from the app's window.
                let Ok(next) = (unsafe { GetWindow(above, GW_HWNDPREV) }) else { break };
                above = next;
                let mut o = RECT::default();
                // SAFETY: queries of a window's.
                let shown = unsafe { IsWindowVisible(above).as_bool() && GetWindowRect(above, &mut o).is_ok() };
                if shown && o.left < r.right && r.left < o.right && o.top < r.bottom && r.top < o.bottom {
                    lines.push(format!("above the app's window, over it: {}", window_line(above)));
                }
            }
            lines
        }

        /// The pixels of a memory bitmap `width`×`height` that `draw` fills through its device context, top row
        /// first, BGRA (none: GDI failed).
        fn drawn_pixels(width: i32, height: i32, draw: impl FnOnce(HDC) -> bool) -> Option<Vec<u8>> {
            if width <= 0 || height <= 0 {
                return None;
            }
            // SAFETY: GDI objects made, used and freed here; the bitmap deselected before its bits are read.
            unsafe {
                let screen = GetDC(None);
                let memory = CreateCompatibleDC(Some(screen));
                let bitmap = CreateCompatibleBitmap(screen, width, height);
                let old = SelectObject(memory, bitmap.into());
                let drawn = draw(memory);
                SelectObject(memory, old);
                let mut info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width,
                        biHeight: -height,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut pixels = vec![0u8; (width * height * 4) as usize];
                let rows = GetDIBits(
                    memory,
                    bitmap,
                    0,
                    height as u32,
                    Some(pixels.as_mut_ptr().cast()),
                    &mut info,
                    DIB_RGB_COLORS,
                );
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(memory);
                ReleaseDC(None, screen);
                (drawn && rows == height).then_some(pixels)
            }
        }

        /// `pixels` (BGRA, top row first) written as a 32-bit BMP at `path`.
        fn write_bmp(path: &std::path::Path, width: i32, height: i32, pixels: &[u8]) -> std::io::Result<()> {
            let mut bmp = Vec::with_capacity(54 + pixels.len());
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
            bmp.extend_from_slice(&[0; 4]);
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&width.to_le_bytes());
            bmp.extend_from_slice(&(-height).to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&[0; 24]);
            bmp.extend_from_slice(pixels);
            std::fs::write(path, bmp)
        }

        /// Two shots in the test's directory (CI keeps them: `windows-shots`): the whole screen as DWM shows it
        /// (`<name>-screen.bmp`) and the app's window's client area as it draws itself (`PrintWindow`'s full content:
        /// `<name>-window.bmp`) — the same scene in both where the window is on the screen unhidden.
        fn save_shots(name: &str) {
            let dir = std::path::PathBuf::from(std::env::var(super::DIR).unwrap_or_default());
            // SAFETY: queries of the system's metrics.
            let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
            let screen = drawn_pixels(w, h, |memory| {
                // SAFETY: the screen's device context, released after the copy.
                unsafe {
                    let screen = GetDC(None);
                    let copied = BitBlt(memory, 0, 0, w, h, Some(screen), 0, 0, SRCCOPY | CAPTUREBLT).is_ok();
                    ReleaseDC(None, screen);
                    copied
                }
            });
            let path = dir.join(format!("{name}-screen.bmp"));
            match screen.map(|p| write_bmp(&path, w, h, &p)) {
                Some(Ok(())) => say(&format!("windows diagnosis: the screen saved, {}", path.display())),
                other => say(&format!("windows diagnosis: no shot of the screen ({other:?})")),
            }
            let Some(app) = window() else { return };
            let mut client = RECT::default();
            // SAFETY: the app's window's client area written.
            let _ = unsafe { GetClientRect(app, &mut client) };
            let (w, h) = (client.right, client.bottom);
            let flags = PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT);
            // SAFETY: the app's window drawn into the memory context.
            let window = drawn_pixels(w, h, |memory| unsafe { PrintWindow(app, memory, flags) }.as_bool());
            let path = dir.join(format!("{name}-window.bmp"));
            match window.map(|p| write_bmp(&path, w, h, &p)) {
                Some(Ok(())) => say(&format!("windows diagnosis: the app's window saved, {}", path.display())),
                other => say(&format!("windows diagnosis: no shot of the app's window ({other:?})")),
            }
        }

        /// The steps, each said as it ends; false at the first that fails.
        pub async fn steps() -> bool {
            macro_rules! check {
                ($step:expr, $ok:expr, $why:expr) => {
                    if $ok {
                        say(&format!("ok {}", $step));
                    } else {
                        say(&format!("FAILED {}: {}", $step, $why));
                        return false;
                    }
                };
            }
            let h = handles();
            // (the engine's work told: WebView2's cursor as it changes, the WebView's hover icon)
            h.state.web_settings().log_severity = KLogSeverity::Debug;
            h.shown.set(true);
            h.navigator.load_html(PAGE);
            let s = h.state.clone();
            let loaded =
                until(60, || s.loading_state().is_finished() && s.page_title().as_deref() == Some("Win")).await;
            check!("windows scene", loaded, format!("title {:?}", h.state.page_title()));

            // The page's pixels where the WebView is (its blue), the app's box drawn over it (red), the window's white
            // beside it — read from the screen (what DWM composes: WebView2's visual under the app's drawing), so the
            // app's window is made to be what the screen shows there first. Until now nothing had brought it in front:
            // on a run where it wasn't (run 50566420047) even the white beside the WebView read another window's
            // light blue for the whole 30 s, a failure of the screen's, not of the drawing.
            let front = bring_in_front(20).await;
            let drawn = front
                && until(30, || {
                    near(pixel(150, 170), (0, 128, 255))
                        && near(pixel(230, 40), (255, 0, 0))
                        && near(pixel(400, 100), (255, 255, 255))
                        && in_front()
                })
                .await;
            if !drawn {
                // (what settles why on CI: the window, what is over it, the screen and the window's own drawing
                // saved — the step fails either way)
                say(&format!("windows diagnosis: in front {front}, now {}", in_front()));
                for line in diagnosis() {
                    say(&format!("windows diagnosis: {line}"));
                }
                save_shots("windows-drawn");
            }
            check!(
                "windows drawn into the content",
                drawn,
                format!(
                    "{}page {:?}, box {:?}, beside {:?}",
                    if front { "" } else { "the app's window not brought in front in 20 s; " },
                    pixel(150, 170),
                    pixel(230, 40),
                    pixel(400, 100)
                )
            );

            // The hover: the page hears the mouse move where it is (CSS px = px here), its cursor the app's.
            let n = h.navigator.clone();
            let heard = {
                let mut heard = false;
                for _ in 0..40 {
                    move_mouse(62, 31);
                    kompoz_coroutines::delay_ms(100).await;
                    move_mouse(60, 30);
                    let moves = evaluated(&n, "window.moves.join(' ')").await.unwrap_or_default();
                    if moves.contains("60,30") {
                        heard = true;
                        break;
                    }
                }
                heard
            };
            let moves = evaluated(&n, "window.moves.slice(-3).join(' ')").await;
            check!("windows hover", heard, format!("the page's last moves {moves:?}"));
            // The page's cursor, the app's: the screen's where the system draws one; on a machine without a mouse
            // (CURSOR_SUPPRESSED: no cursor on the screen, whatever is set) the one the app's window set as the mouse
            // moved over it — what a mouse would show.
            if suppressed() {
                say("windows cursor: suppressed (no mouse here): the app's window's own checked");
            }
            for (x, y, id, name) in
                [(60, 30, IDC_HAND, "hand"), (30, 120, IDC_IBEAM, "I-beam"), (250, 170, IDC_ARROW, "arrow")]
            {
                let shown = until(10, || {
                    move_mouse(x, y);
                    cursor_is(id)
                })
                .await;
                // (with the engine's log of WebView2's cursor and the WebView's hover icon, where it stopped if it
                // did)
                say(&format!("windows cursor at ({x}, {y}): shows {}", shown_cursor()));
                check!(format!("windows cursor {name}"), shown, format!("at ({x}, {y}): {}", shown_cursor()));
            }

            // A press on the field: the keyboard the page's (WebView2's input window, a child of the app's), what is
            // typed in the field.
            move_mouse(50, 82);
            click();
            let focused = until(20, || focus() == "a child").await;
            check!("windows page focused", focused, format!("the keyboard: {}", focus()));
            type_text("kz");
            let mut value = None;
            for _ in 0..40 {
                value = evaluated(&n, "document.getElementById('i').value").await;
                if value.as_deref() == Some("\"kz\"") {
                    break;
                }
                kompoz_coroutines::delay_ms(250).await;
            }
            check!("windows typed", value.as_deref() == Some("\"kz\""), format!("the field: {value:?}"));

            // A press beside the WebView: the keyboard the app's window's again.
            move_mouse(400, 300);
            click();
            let back = until(20, || focus() == "the app").await;
            // (where the keyboard went: the window that has it, the mouse's capture, whether the first WebView —
            // under the scene — took the focus)
            // SAFETY: queries of the thread's focus and capture.
            let (focused, captured) = unsafe { (GetFocus(), GetCapture()) };
            say(&format!(
                "windows focus after the press beside: {}, focus window {}, capture {}, first WebView focused {}",
                focus(),
                class_of(focused),
                class_of(captured),
                super::FIRST_FOCUSED.get()
            ));
            check!("windows focus back", back, format!("the keyboard: {}", focus()));

            // The saved state: WebView2 has no session to give, so the page alone — HTML at its base URL here, served
            // there again — and its scroll, as the WebView goes and comes back.
            let base = format!("{}uzun", super::SITE);
            kompoz_runtime::named_args!(h.navigator.load_html(
                "<html><head><title>Uzun</title></head><body style='margin: 0'><div style='height: 3000px'>uzun</div></body></html>",
                base_url = Some(base.clone())
            ));
            let s = h.state.clone();
            let tall = until(30, || s.loading_state().is_finished() && s.page_title().as_deref() == Some("Uzun")).await;
            check!("windows tall page", tall, format!("title {:?}", h.state.page_title()));
            evaluated(&n, "scrollTo(0, 700); 1").await;
            // (the scroll as the page tells it, before the WebView goes)
            kompoz_coroutines::delay_ms(500).await;
            h.web_shown.set(false);
            let s = h.state.clone();
            let saved = until(20, || s.view_state().is_some() && s.scroll_offset() == (0, 700)).await;
            check!("windows state saved", saved, format!("scroll {:?}", h.state.scroll_offset()));
            h.web_shown.set(true);
            let mut page = None;
            for _ in 0..60 {
                page = evaluated(&h.navigator, "document.title + ' ' + scrollY + ' ' + location.href").await;
                if page.as_deref() == Some(&format!("\"Uzun 700 {base}\"")) {
                    break;
                }
                kompoz_coroutines::delay_ms(250).await;
            }
            check!(
                "windows state restored",
                page.as_deref() == Some(&format!("\"Uzun 700 {base}\"")),
                format!("the page says {page:?}")
            );
            h.shown.set(false);
            true
        }
    }

    // (each platform's own scene, shown by its own steps)
    #[cfg(target_os = "macos")]
    use mac::Scene as PlatformScene;
    #[cfg(windows)]
    use win::Scene as PlatformScene;

    /// The cookie store before any WebView is shown (WebView2's through a hidden controller of its own, WebKit's
    /// default data store's): a cookie set and read back; then the pages.
    #[kompozable]
    pub fn Pages() {
        let ready = remember(|| mutable_state_of(false));
        if !ready.get() {
            LaunchedEffect((), async move {
                let cookies = WebViewCookieManager();
                cookies.set_cookie(SITE, Cookie::new("once", "1")).await;
                let read: Vec<String> =
                    cookies.get_cookies(SITE).await.iter().map(|c| format!("{}={}", c.name, c.value)).collect();
                if read.contains(&"once=1".to_string()) {
                    say("ok cookies before a WebView");
                    ready.set(true);
                } else {
                    say(&format!("FAILED cookies before a WebView: {read:?}"));
                }
            });
            return;
        }
        Shown();
    }

    #[kompozable]
    fn Shown() {
        let dir = PathBuf::from(std::env::var(DIR).unwrap_or_default());
        let state = remember_web_view_state_with_html_data(
            "<html><head><title>Bir</title></head><body><p id='p'>one</p></body></html>",
        );
        let interceptor: Rc<Interceptor> = remember(|| Rc::new(Interceptor::default()));
        let navigator =
            remember_web_view_navigator(request_interceptor = Some(interceptor.clone() as Rc<dyn RequestInterceptor>));
        let bridge = remember_web_view_js_bridge(navigator = Some(navigator.clone()));
        let console: Rc<RefCell<Vec<String>>> = remember(Rc::default);
        let heard = console.clone();
        WebView(
            state.clone(),
            modifier = Modifier.fill_max_size().on_focus_changed(|f| FIRST_FOCUSED.set(f.is_focused())),
            navigator = navigator.clone(),
            web_view_js_bridge = Some(bridge.clone()),
            console_bridge = Some(ConsoleBridge::new(move |line| heard.borrow_mut().push(line))),
        );
        PlatformScene();
        LaunchedEffect((), steps(state, navigator, bridge, console, interceptor, dir));
    }

    pub fn webview_on_the_platform() {
        let dir: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR")).join("webview-display");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, title) in [("a", "A"), ("b", "B"), ("c", "C"), ("blocked", "Blocked"), ("old", "Old")] {
            let page = format!("<html><head><title>{title}</title></head><body><h1>{title}</h1></body></html>");
            std::fs::write(dir.join(format!("{name}.html")), page).unwrap();
        }
        let mut app = Command::new(std::env::current_exe().unwrap())
            .current_dir(&dir)
            .env(CHILD, "1")
            .env(DIR, &dir)
            .env("KOMPOZ_SCALE", "1")
            // (the run's limit: the test ends it sooner)
            .env("KOMPOZ_SCRIPT", "sleep 240000;quit")
            .env_remove("KOMPOZ_HEADLESS")
            .env_remove("KOMPOZ_PLATFORM")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the app starts");
        let (sender, lines) = channel();
        let stderr = app.stderr.take().expect("its standard error");
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                println!("{line}");
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let deadline = Instant::now() + Duration::from_secs(240);
        let mut passed = Vec::new();
        let outcome = loop {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break Err(format!("no end in time; passed: {passed:?}"));
            };
            match lines.recv_timeout(left) {
                Ok(line) => {
                    let Some(said) = line.strip_prefix("webview: ") else { continue };
                    if said == "done" {
                        break Ok(());
                    }
                    if let Some(step) = said.strip_prefix("ok ") {
                        passed.push(step.to_string());
                    } else if said.starts_with("FAILED") {
                        break Err(said.to_string());
                    }
                }
                Err(_) => break Err(format!("the app ended or went quiet; passed: {passed:?}")),
            }
        };
        let _ = app.kill();
        let _ = app.wait();
        if let Err(why) = outcome {
            panic!("{why}");
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn main() -> std::process::ExitCode {
    use kompoz_graphics::UnitExt;
    if std::env::var_os(on_platform::CHILD).is_some() {
        return kompoz_platform::App::new("WebView").size(480.dp(), 360.dp()).run(on_platform::Pages);
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return std::process::ExitCode::SUCCESS;
    }
    let ok = std::panic::catch_unwind(on_platform::webview_on_the_platform).is_ok();
    println!("{} webview_on_the_platform", if ok { "ok    " } else { "FAILED" });
    if ok { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    println!("skipped: the overlay WebView engines (WebView2, WKWebView) run on Windows and macOS");
}
