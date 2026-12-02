//! KompozR's WebView as compose-webview-multiplatform's sample writes a browser (`src/browser.kt`, Kotlin's syntax
//! through `kompoz_file!`), on the platform's engine; and a check of that engine (`KOMPOZ_WEBVIEW_CHECK=1`, or a
//! file `kompoz-webview-check` in the app's files on Android): pages given as HTML loaded, their titles, a script's
//! result, the JS bridge both ways, back and forward, cookies, the interceptor rejecting a page and loading another
//! instead — each step logged ("kompoz: webview check: …"), then "passed" or "FAILED", and the app quits.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

kompoz_file!("src/browser.kt");

/// The app: the browser, or the engine's check.
#[kompozable]
pub fn WebViewApp() {
    if check_asked() { Check() } else { Browser() }
}

/// Whether the check was asked for.
fn check_asked() -> bool {
    kompoz::runtime::environment::var("KOMPOZ_WEBVIEW_CHECK").is_some_and(|v| v == "1")
        || std::path::Path::new("kompoz-webview-check").exists()
}

fn say(what: &str) {
    kompoz::platform::system::log(&format!("kompoz: webview check: {what}"));
}

const FIRST: &str = "<html><head><title>Bir</title></head><body style='background:#c00'>\
    <a id=bad href='https://kompoz.test/bad'>bad</a> <a id=old href='https://kompoz.test/old'>old</a></body></html>";
const SECOND: &str = "<html><head><title>Iki</title></head><body>iki</body></html>";
const THIRD_URL: &str = "data:text/html,<html><head><title>Uc</title></head><body>uc</body></html>";
const SECOND_URL: &str = "data:text/html,<html><head><title>Iki</title></head><body>iki</body></html>";

/// The bridge's handler: `Greet` answered with its message.
struct Greet;

impl IJsMessageHandler for Greet {
    fn method_name(&self) -> String {
        "Greet".into()
    }
    fn handle(&self, message: JsMessage, _: Option<WebViewNavigator>, callback: Rc<dyn Fn(String)>) {
        let params = kompoz::webview::json::JsonValue::parse(&message.params).ok();
        let said = params.as_ref().and_then(|p| p.get("message")).and_then(|m| m.as_str()).unwrap_or("").to_string();
        callback(format!("Kompoz: {said}"));
    }
}

/// Rejects `…/bad`; loads a page of its own for `…/old`.
struct Interceptor(Rc<RefCell<Vec<String>>>);

impl RequestInterceptor for Interceptor {
    fn on_intercept_url_request(&self, request: WebRequest, _: WebViewNavigator) -> WebRequestInterceptResult {
        self.0.borrow_mut().push(request.url.clone());
        if request.url.ends_with("/bad") {
            WebRequestInterceptResult::Reject
        } else if request.url.ends_with("/old") {
            WebRequestInterceptResult::Modify(WebRequest::new("data:text/html,<title>Yeni</title>"))
        } else {
            WebRequestInterceptResult::Allow
        }
    }
}

/// Waits (50 ms at a time, 20 s at most) for `done`.
async fn until(what: &str, done: impl Fn() -> bool) -> Result<(), String> {
    for _ in 0..400 {
        if done() {
            return Ok(());
        }
        delay_ms(50).await;
    }
    Err(format!("timed out waiting for {what}"))
}

/// A script's result, through the navigator.
async fn evaluate(navigator: &WebViewNavigator, script: &str) -> Result<String, String> {
    let result: Rc<RefCell<Option<String>>> = Rc::default();
    let r = result.clone();
    kompoz::named_args!(
        navigator.evaluate_java_script(script, callback = Some(Rc::new(move |v: String| *r.borrow_mut() = Some(v))))
    );
    until(&format!("the result of {script}"), || result.borrow().is_some()).await?;
    let value = result.borrow().clone().unwrap_or_default();
    Ok(value)
}

async fn steps(
    state: WebViewState,
    navigator: WebViewNavigator,
    asked: Rc<RefCell<Vec<String>>>,
) -> Result<(), String> {
    let title = |t: &'static str| {
        let state = state.clone();
        move || state.page_title().as_deref() == Some(t) && !state.is_loading()
    };
    until("the first page", title("Bir")).await?;
    say("a page given as HTML: its title");
    let answer = evaluate(&navigator, "6 * 7").await?;
    if answer != "42" {
        return Err(format!("6 * 7 gave {answer}"));
    }
    say("a script's result");
    evaluate(
        &navigator,
        "window.kmpJsBridge.callNative('Greet', JSON.stringify({ message: 'merhaba' }), \
         function (r) { document.title = 'cb:' + r; }); 1",
    )
    .await?;
    until("the bridge's answer", title("cb:Kompoz: merhaba")).await?;
    say("the JS bridge both ways");
    // (on the web: the tab's session history as the engine's loads, back and forward begin — they add nothing to it,
    // the browser's back button staying the app's)
    let tab_history = if cfg!(target_family = "wasm") {
        Some(evaluate(&navigator, "window.parent.history.length").await?)
    } else {
        None
    };
    // (a second page: on the web an HTML document of the iframe's own, which its history keeps; elsewhere a `data:`
    // URL, a navigation the engine's history keeps — WebKit keeps none of a page given as HTML)
    if cfg!(target_family = "wasm") {
        kompoz::named_args!(navigator.load_html(SECOND, base_url = Some("https://kompoz.test/two".into())));
    } else {
        navigator.load_url(THIRD_URL);
        until("a page of a data: URL", title("Uc")).await?;
        navigator.load_url(SECOND_URL);
    }
    until("the second page", title("Iki")).await?;
    until("history back", || navigator.can_go_back()).await?;
    navigator.navigate_back();
    until("the first page again", || state.page_title().as_deref() != Some("Iki") && !state.is_loading()).await?;
    until("history forward", || navigator.can_go_forward()).await?;
    navigator.navigate_forward();
    until("the second page again", title("Iki")).await?;
    if let Some(before) = tab_history {
        let after = evaluate(&navigator, "window.parent.history.length").await?;
        if after != before {
            return Err(format!("the engine's loads added to the tab's history: {before} entries, then {after}"));
        }
    }
    say("back and forward");
    let cookies = state.cookie_manager();
    cookies.set_cookie("https://kompoz.test", Cookie::new("tema", "koyu")).await;
    let got = cookies.get_cookies("https://kompoz.test").await;
    if !got.iter().any(|c| c.name == "tema" && c.value == "koyu") {
        return Err(format!("the cookie set isn't there: {got:?}"));
    }
    cookies.remove_cookies("https://kompoz.test").await;
    if cookies.get_cookies("https://kompoz.test").await.iter().any(|c| c.name == "tema") {
        return Err("the cookie removed is still there".into());
    }
    say("cookies set, read and removed");
    // The interceptor, of the page's links (where the engine asks of them before they load: Android, the web; WPE
    // WebKit asks as a page's response comes, which these addresses never give: its own test has a server).
    if cfg!(any(target_os = "android", target_family = "wasm")) {
        kompoz::named_args!(navigator.load_html(
            FIRST,
            base_url = Some("https://kompoz.test/one".into()),
            history_url = Some("https://kompoz.test/one".into())
        ));
        until("the first page", title("Bir")).await?;
        evaluate(&navigator, "document.getElementById('bad').click(); 1").await?;
        until("the interceptor asked", || asked.borrow().iter().any(|u| u.ends_with("/bad"))).await?;
        delay_ms(500).await;
        if state.page_title().as_deref() != Some("Bir") {
            return Err(format!("the rejected page showed: {:?}", state.page_title()));
        }
        evaluate(&navigator, "document.getElementById('old').click(); 1").await?;
        if cfg!(target_family = "wasm") {
            // (a `data:` URL's page is of no origin: the browser keeps its title from the app, not its address)
            let url = || state.last_loaded_url().is_some_and(|u| u.starts_with("data:text/html"));
            until("the page loaded instead", url).await?;
        } else {
            until("the page loaded instead", title("Yeni")).await?;
        }
        say("the interceptor rejecting a page and loading another instead");
    }
    Ok(())
}

/// The engine's check.
#[kompozable]
fn Check() {
    let asked: Rc<RefCell<Vec<String>>> = remember(Rc::default);
    let state = kompoz::named_args!(remember_web_view_state_with_html_data(
        FIRST,
        base_url = Some("https://kompoz.test/one".into()),
        history_url = Some("https://kompoz.test/one".into())
    ));
    let interceptor: Rc<dyn RequestInterceptor> = remember(|| Rc::new(Interceptor(asked.clone())));
    let navigator = kompoz::named_args!(remember_web_view_navigator(request_interceptor = Some(interceptor)));
    let bridge = kompoz::named_args!(remember_web_view_js_bridge(navigator = Some(navigator.clone())));
    let (s, n, b, a) = (state.clone(), navigator.clone(), bridge.clone(), asked.clone());
    LaunchedEffect((), async move {
        b.register(Greet);
        match steps(s, n, a).await {
            Ok(()) => say("passed"),
            Err(why) => say(&format!("FAILED: {why}")),
        }
        exit_application();
    });
    kompoz::named_args!(WebView(
        state,
        modifier = Modifier.fill_max_size(),
        navigator = navigator,
        web_view_js_bridge = Some(bridge)
    ));
}

// On Android: this library built as the app's `libwebview.so` (a cdylib, by cargo-ndk from the showcase's Gradle
// project with `-Pkompozr.crate=webview`), its activity showing what the desktop program's window does.
kompoz::android_app!(kompoz::platform::App::new("KompozR WebView"), WebViewApp);
