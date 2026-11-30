//! The WebView on Linux's engine, WPE WebKit, for real: pages from a tiny HTTP server of the test's own on 127.0.0.1
//! shown in a WebView of a test rule (no display: KompozR's own WPE display draws into shared memory) — its frames
//! drawn, the title and URL followed, a script's result, the JS bridge both ways and the console, back and
//! forward, cookies, the interceptor rejecting a page and loading another instead, the session kept as the WebView
//! goes. Skipped where WPE WebKit (with the WPE Platform API KompozR knows) isn't installed, unless
//! `KOMPOZ_WPE_REQUIRED=1`. One thread, in sequence.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::*;
    use kompoz_runtime::*;
    use kompoz_test::KompozTestRule;
    use kompoz_ui::*;
    use kompoz_webview::*;
    use std::cell::{Cell, RefCell};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    /// A tiny HTTP/1.1 server on 127.0.0.1: each connection answered (by its path) and closed; its base URL.
    fn serve() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => request.extend_from_slice(&buf[..n]),
                        }
                    }
                    let text = String::from_utf8_lossy(&request);
                    let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let body = page(&path);
                    let status = if body.is_some() { "200 OK" } else { "404 Not Found" };
                    let body = body.unwrap_or_else(|| "<title>404</title>".into());
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(body.as_bytes());
                });
            }
        });
        base
    }

    fn page(path: &str) -> Option<String> {
        let red = "<body style='margin:0;background:#ff0000'>";
        Some(match path {
            "/a" => format!("<html><head><title>A</title></head>{red}a</body></html>"),
            "/b" => "<html><head><title>B</title></head><body>b</body></html>".into(),
            "/c" => "<html><head><title>C</title></head><body>c</body></html>".into(),
            "/input" => "<html><head><title>Input</title></head><body style='margin:0'>\
                <input id=i style='width:100%;height:100px;border:0'></body></html>"
                .into(),
            "/bad" => "<html><head><title>Bad</title></head><body>bad</body></html>".into(),
            "/old" => "<html><head><title>Old</title></head><body>old</body></html>".into(),
            "/bridge" => "<html><head><title>Bridge</title><script>
                console.warn('dikkat', 3);
                window.kmpJsBridge.callNative('Greet', JSON.stringify({ message: 'hi' }), function (r) {
                    document.title = 'cb:' + JSON.parse(r).message;
                });
                </script></head><body>bridge</body></html>"
                .into(),
            _ => return None,
        })
    }

    /// Composes, sleeps a little, until `condition` holds (20 s at most: the web process starts on the first page).
    fn wait(rule: &KompozTestRule, what: &str, condition: impl Fn() -> bool) {
        let start = Instant::now();
        loop {
            rule.wait_for_idle();
            if condition() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[derive(Clone, Debug, Default, PartialEq, Saveable)]
    struct Greeting {
        message: String,
    }

    struct Greet;

    impl IJsMessageHandler for Greet {
        fn method_name(&self) -> String {
            "Greet".into()
        }
        fn handle(&self, message: JsMessage, _: Option<WebViewNavigator>, callback: Rc<dyn Fn(String)>) {
            let g: Greeting = process_params(&message);
            callback(data_to_json_string(&Greeting { message: format!("Kompoz: {}", g.message) }));
        }
    }

    /// Rejects `/bad`, loads `/c` for `/old`.
    struct Interceptor {
        base: String,
        asked: Rc<RefCell<Vec<String>>>,
    }

    impl RequestInterceptor for Interceptor {
        fn on_intercept_url_request(&self, request: WebRequest, _: WebViewNavigator) -> WebRequestInterceptResult {
            self.asked.borrow_mut().push(request.url.clone());
            if request.url.ends_with("/bad") {
                WebRequestInterceptResult::Reject
            } else if request.url.ends_with("/old") {
                WebRequestInterceptResult::Modify(WebRequest::new(format!("{}/c", self.base)))
            } else {
                WebRequestInterceptResult::Allow
            }
        }
    }

    pub fn a_page_shows_talks_and_moves() {
        kompoz_platform::linux::webview::install_web_engine();
        let base = serve();
        let state: Rc<RefCell<Option<WebViewState>>> = Rc::default();
        let navigator: Rc<RefCell<Option<WebViewNavigator>>> = Rc::default();
        let bridge: Rc<RefCell<Option<WebViewJsBridge>>> = Rc::default();
        let logs: Rc<RefCell<Vec<String>>> = Rc::default();
        let asked: Rc<RefCell<Vec<String>>> = Rc::default();
        let shown = mutable_state_of(true);
        let interceptor: Rc<dyn RequestInterceptor> = Rc::new(Interceptor { base: base.clone(), asked: asked.clone() });
        let (st, nav, br, l, sh, url) =
            (state.clone(), navigator.clone(), bridge.clone(), logs.clone(), shown.clone(), format!("{base}/a"));
        let rule = KompozTestRule::with_viewport(
            kompozable_lambda!(move || {
                let s = remember_web_view_state(url.clone());
                *st.borrow_mut() = Some(s.clone());
                let n = remember_web_view_navigator(request_interceptor = Some(interceptor.clone()));
                *nav.borrow_mut() = Some(n.clone());
                let js = remember_web_view_js_bridge(navigator = Some(n.clone()));
                *br.borrow_mut() = Some(js.clone());
                let l = l.clone();
                if sh.get() {
                    WebView(
                        s,
                        modifier = Modifier.size_wh(200.dp(), 100.dp()),
                        navigator = n,
                        web_view_js_bridge = Some(js),
                        console_bridge = Some(ConsoleBridge::new(move |m| l.borrow_mut().push(m))),
                    );
                }
            }),
            IntSize::new(200, 100),
        );
        let state = state.borrow().clone().unwrap();
        let navigator = navigator.borrow().clone().unwrap();
        bridge.borrow().as_ref().unwrap().register(Greet);
        // The page loads: its title and URL, its frames drawn (its red).
        wait(&rule, "page A", || state.page_title().as_deref() == Some("A") && !state.is_loading());
        assert_eq!(state.last_loaded_url(), Some(format!("{base}/a")));
        wait(&rule, "a red frame", || {
            let canvas = rule.draw();
            canvas.drawn_images.first().is_some_and(|image| {
                let p = image.pixels();
                let at = ((image.height() / 2 * image.width() + image.width() / 2) * 4) as usize;
                p.len() > at + 3 && p[at] > 200 && p[at + 1] < 50 && p[at + 2] < 50
            })
        });
        // A script's result, as JSON.
        let result: Rc<RefCell<Option<String>>> = Rc::default();
        let r = result.clone();
        named_args!(navigator.evaluate_java_script(
            "({ answer: 6 * 7 })",
            callback = Some(Rc::new(move |v: String| *r.borrow_mut() = Some(v)))
        ));
        wait(&rule, "the script's result", || result.borrow().is_some());
        assert_eq!(result.borrow().as_deref(), Some(r#"{"answer":42}"#));
        // The JS bridge both ways (the page's call answered into its callback), the console.
        navigator.load_url(format!("{base}/bridge"));
        wait(&rule, "the bridge's answer", || state.page_title().as_deref() == Some("cb:Kompoz: hi"));
        assert!(
            logs.borrow().iter().any(|m| m.contains(r#""level":"warn","content":"dikkat 3""#)),
            "{:?}",
            logs.borrow()
        );
        // Back and forward.
        navigator.load_url(format!("{base}/b"));
        wait(&rule, "page B", || state.page_title().as_deref() == Some("B") && navigator.can_go_back());
        navigator.navigate_back();
        // (the history's change comes as its own event, after the page's: waited for with it)
        wait(&rule, "back to the bridge page", || {
            state.last_loaded_url() == Some(format!("{base}/bridge"))
                && navigator.can_go_forward()
                && !state.is_loading()
        });
        navigator.navigate_forward();
        // (the URL is the navigation's from its start: its load waited for too, or the next load cancels it and the
        // page stays the one before)
        wait(&rule, "forward to B", || {
            state.last_loaded_url() == Some(format!("{base}/b"))
                && state.page_title().as_deref() == Some("B")
                && !state.is_loading()
        });
        // The interceptor: a rejected page doesn't show; a modified one loads another instead.
        navigator.load_url(format!("{base}/bad"));
        wait(&rule, "the rejection", || asked.borrow().iter().any(|u| u.ends_with("/bad")));
        std::thread::sleep(Duration::from_millis(300));
        rule.wait_for_idle();
        assert_eq!(state.last_loaded_url(), Some(format!("{base}/b")));
        navigator.load_url(format!("{base}/old"));
        wait(&rule, "page C instead", || state.page_title().as_deref() == Some("C"));
        assert!(
            !asked.borrow().iter().any(|u| u.ends_with("/c")),
            "the modified load asked again: {:?}",
            asked.borrow()
        );
        // KompozR's input method types into the page's field: a click focuses it, a session opens, its commit and
        // composition are the field's.
        navigator.load_url(format!("{base}/input"));
        wait(&rule, "the input page", || state.page_title().as_deref() == Some("Input") && !state.is_loading());
        let start = Instant::now();
        loop {
            let at = Offset::new(50.0, 50.0);
            rule.host().mouse_button(at, 0, kompoz_ui::input::PointerButton::Primary, true);
            rule.host().mouse_button(at, 0, kompoz_ui::input::PointerButton::Primary, false);
            std::thread::sleep(Duration::from_millis(100));
            rule.wait_for_idle();
            if rule.host().text_input("ğ") {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for the field's session");
        }
        rule.host().set_composing_text("ış", 2);
        rule.host().text_input("ıl");
        let value: Rc<RefCell<Option<String>>> = Rc::default();
        wait(&rule, "the field's text", || {
            let v = value.clone();
            named_args!(navigator.evaluate_java_script(
                "document.getElementById('i').value",
                callback = Some(Rc::new(move |s: String| *v.borrow_mut() = Some(s)))
            ));
            std::thread::sleep(Duration::from_millis(50));
            rule.wait_for_idle();
            value.borrow().as_deref() == Some("\"ğıl\"")
        });
        // Cookies: set, seen by the page and the manager, removed.
        let seen: Rc<RefCell<Vec<String>>> = Rc::default();
        let done = Rc::new(Cell::new(false));
        let (s, d, b) = (seen.clone(), done.clone(), base.clone());
        let scope = kompoz_coroutines::CoroutineScope::new(rule.host().dispatcher());
        let cookies = state.cookie_manager();
        scope.launch(async move {
            cookies.set_cookie(b.clone(), Cookie::new("theme", "dark")).await;
            for c in cookies.get_cookies(b.clone()).await {
                s.borrow_mut().push(format!("{}={}", c.name, c.value));
            }
            cookies.remove_cookies(b.clone()).await;
            let left = cookies.get_cookies(b.clone()).await.len();
            s.borrow_mut().push(left.to_string());
            d.set(true);
        });
        wait(&rule, "the cookies", || done.get());
        assert_eq!(*seen.borrow(), ["theme=dark", "0"]);
        // Gone: its session kept in the state for the next WebView.
        shown.set(false);
        rule.wait_for_idle();
        assert!(state.view_state().is_some_and(|b| !b.data.is_empty()));
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        kompoz_runtime::set_ui_thread();
        if !kompoz_platform::linux::webview::wpe_available() {
            if std::env::var("KOMPOZ_WPE_REQUIRED").is_ok_and(|v| v == "1") {
                eprintln!("WPE WebKit is required (KOMPOZ_WPE_REQUIRED=1) but can't be used");
                std::process::exit(1);
            }
            println!("skipped: no WPE WebKit with the platform API KompozR knows");
            return;
        }
        let tests: &[(&str, fn())] = &[("a_page_shows_talks_and_moves", linux::a_page_shows_talks_and_moves)];
        let mut failed = 0;
        for (name, test) in tests {
            if std::panic::catch_unwind(test).is_err() {
                failed += 1;
                println!("FAILED {name}");
            } else {
                println!("ok     {name}");
            }
        }
        println!("\n{failed} failed");
        if failed > 0 {
            std::process::exit(1);
        }
    }
}
