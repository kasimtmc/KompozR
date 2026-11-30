//! The WebView on the platform's own engine in a real window (`KOMPOZ_DISPLAY_TESTS=1`; on Windows — WebView2,
//! preinstalled on CI's runners — and macOS — WKWebView —, skipped elsewhere): the app (this test run again, in a
//! process of its own) shows a WebView over its window and drives it from a coroutine, saying each step's outcome on
//! its standard error ("webview: ok <step>", "webview: FAILED <step>: …", "webview: done"), the test reading them:
//! - HTML shown: loaded, its title;
//! - a script's result (JSON);
//! - the JS bridge both ways: the page's `kmpJsBridge.callNative` to the app's handler, its answer to the page's
//!   callback;
//! - the console's messages to the app's `ConsoleBridge`;
//! - the history: two pages (files) one after the other, back and forward;
//! - cookies: set, read back, removed for their URL, all removed;
//! - interception: a page's own navigation rejected (it stays), a load turned into another page's (Modify).

#![allow(non_snake_case)]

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
            read_type = WebViewFileReadType::COMPOSE_RESOURCE_FILES
        ));
        let a = until(30, || title() == "A").await;
        kompoz_runtime::named_args!(navigator.load_html_file(
            dir.join("b.html").to_string_lossy().into_owned(),
            read_type = WebViewFileReadType::COMPOSE_RESOURCE_FILES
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
        let site = "https://kompoz.example/";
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

        say("done");
    }

    #[kompozable]
    pub fn Pages() {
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
            modifier = Modifier.fill_max_size(),
            navigator = navigator.clone(),
            web_view_js_bridge = Some(bridge.clone()),
            console_bridge = Some(ConsoleBridge::new(move |line| heard.borrow_mut().push(line))),
        );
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
