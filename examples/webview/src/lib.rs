//! KompozR's WebView as compose-webview-multiplatform's sample writes a browser (`src/browser.kr`, Kotlin's syntax
//! through `kompoz_file!`), on the platform's engine; and a check of that engine (`KOMPOZ_WEBVIEW_CHECK=1`, or a
//! file `kompoz-webview-check` in the app's files on Android): pages given as HTML loaded, their titles, a script's
//! result, the JS bridge both ways, back and forward, cookies, the interceptor rejecting a page and loading another
//! instead — each step logged ("kompoz: webview check: …"), then "passed" or "FAILED", and the app quits.

#![allow(non_snake_case)]
// (the app writes Material's value-based text field, the Compose code most apps still have, which Compose
// deprecated for the state-based one: its use warns since `#[deprecated]` reaches callers)
#![allow(deprecated)]

use kompoz::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

kompoz_file!("src/browser.kr");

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
        let params = kompoz::json::Json.try_parse_to_json_element(&message.params).ok();
        let said =
            params.as_ref().and_then(|p| p.get("message")).map(|m| m.json_primitive().content()).unwrap_or_default();
        callback(format!("KompozR: {said}"));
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
    until("the bridge's answer", title("cb:KompozR: merhaba")).await?;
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

/// What `/webview-echo` was posted: its type and body.
const POSTED: &str = "document.getElementById('type').textContent + ' ' + document.getElementById('body').textContent";

/// A script's result once it is `wanted` (or the last one after 20 s): what a page coming tells.
async fn settled(navigator: &WebViewNavigator, script: &str, wanted: &str) -> Result<String, String> {
    let mut got = String::new();
    for _ in 0..80 {
        got = evaluate(navigator, script).await?;
        if got == wanted {
            break;
        }
        delay_ms(250).await;
    }
    Ok(got)
}

/// The web engine's own steps (an iframe of the app's origin, whose server answers `/webview-echo`: xtask's
/// `webview_echo_page`), on the saveable state's WebView (`which` 1; 2: none shown): the history the engine keeps of
/// the page's own moves — its links, a script's `location`, its `pushState`, a fragment, its `history.back()`, its
/// forms (a file posted with one) — and of `postUrl`, none of them an entry of the tab's history; HTML at a base URL
/// (in standards mode, its links of the base, told at it); the container's style of the settings; the saved state
/// (the history and the page's scroll) as the WebView goes and comes back.
async fn web_steps(state: WebViewState, navigator: WebViewNavigator, which: MutableState<u8>) -> Result<(), String> {
    let n = &navigator;
    let url_ends = |end: &'static str| {
        let state = state.clone();
        move || state.last_loaded_url().is_some_and(|u| u.ends_with(end)) && !state.is_loading()
    };
    let title = |t: &'static str| {
        let state = state.clone();
        move || state.page_title().as_deref() == Some(t) && !state.is_loading()
    };
    let expect = |what: &str, got: String, wanted: &str| {
        if got == wanted { Ok(()) } else { Err(format!("{what}: {got} (wanted {wanted})")) }
    };
    which.set(1);
    // (the navigator the new WebView's once it is composed)
    delay_ms(500).await;
    // HTML at a base URL: in standards mode (the `<base>` put after its doctype), its links of the base, told at it.
    kompoz::named_args!(n.load_html(
        "<!DOCTYPE html><html><head><title>Taban</title></head><body><a id=rel href='yan'>yan</a></body></html>",
        base_url = Some("https://kompoz.test/dizin/sayfa".into())
    ));
    until("the page at its base URL", title("Taban")).await?;
    let page = evaluate(n, "document.compatMode + ' ' + document.getElementById('rel').href").await?;
    expect("the page's mode and link", page, "\"CSS1Compat https://kompoz.test/dizin/yan\"")?;
    let url = state.last_loaded_url().unwrap_or_default();
    expect("the URL told", url, "https://kompoz.test/dizin/sayfa")?;
    // (the settings' container style, on the iframe's box)
    let outline = evaluate(n, "window.frameElement.parentElement.style.outlineColor").await?;
    expect("the container's style", outline, "\"rgb(1, 2, 3)\"")?;
    say("HTML at its base URL: standards mode, its links of the base, told at it; the container's style");
    let tab = evaluate(n, "window.parent.history.length").await?;
    let origin = evaluate(n, "window.parent.location.origin").await?.trim_matches('"').to_string();
    let navigation_api = evaluate(n, "typeof window.parent.navigation").await? == "\"object\"";
    navigator.load_url(format!("{origin}/webview-echo?title=Ilk"));
    until("the app's page", title("Ilk")).await?;
    // The page's own link, a script's location: the engine's entries.
    evaluate(n, "document.getElementById('next').click(); 1").await?;
    until("the page's link followed", title("Sonraki")).await?;
    until("back from it", || navigator.can_go_back()).await?;
    if navigation_api {
        evaluate(n, "location.href = '/webview-echo?title=Betik'; 1").await?;
    } else {
        navigator.load_url(format!("{origin}/webview-echo?title=Betik"));
    }
    until("a script's location followed", title("Betik")).await?;
    // Its pushState: an entry of the same document, back to it in place (`popstate` told), forward again.
    evaluate(n, "history.pushState({ n: 1 }, '', '?title=Betik&durum=1'); 1").await?;
    until("the page's pushState", url_ends("durum=1")).await?;
    navigator.navigate_back();
    until("back from the pushState", url_ends("title=Betik")).await?;
    expect("popstate back", evaluate(n, "pops.join(' ')").await?, "\"null\"")?;
    navigator.navigate_forward();
    until("forward to the pushState", url_ends("durum=1")).await?;
    expect(
        "popstate forward",
        evaluate(n, "pops.join(' ') + ' ' + history.state.n").await?,
        "\"null {\\\"n\\\":1} 1\"",
    )?;
    // A fragment, then the page's own history.back() twice: the navigator's list.
    evaluate(n, "document.getElementById('frag').click(); 1").await?;
    until("the fragment", url_ends("#alt")).await?;
    evaluate(n, "history.back(); 1").await?;
    until("the page's history.back()", url_ends("durum=1")).await?;
    evaluate(n, "history.back(); 1").await?;
    until("the page's history.back() again", url_ends("title=Betik")).await?;
    let same = evaluate(n, "pops.length > 2 && document.title").await?;
    expect("the same document", same, "\"Betik\"")?;
    say("the page's links, location, pushState, fragments and history.back() as the navigator's entries");
    // Its forms: one getting a page, one posting a field and a file.
    evaluate(n, "document.getElementById('get').requestSubmit(); 1").await?;
    until("the page's form got", title("Aranan")).await?;
    evaluate(
        n,
        "var t = new DataTransfer(); t.items.add(new File(['dosya içi'], 'a.txt', { type: 'text/plain' })); \
         document.getElementById('file').files = t.files; document.getElementById('post').requestSubmit(); 1",
    )
    .await?;
    until("the page's form posted", title("posted")).await?;
    let posted = evaluate(n, POSTED).await?;
    for part in ["multipart/form-data", "name=\\\"c\\\"", "ç", "filename=\\\"a.txt\\\"", "dosya içi"] {
        if !posted.contains(part) {
            return Err(format!("the page's post lacks {part}: {posted}"));
        }
    }
    // postUrl: a form's body posted.
    navigator.post_url(format!("{origin}/webview-echo"), b"a=1&b=x+y".to_vec());
    let wanted = "\"application/x-www-form-urlencoded a=1&b=x+y\"";
    expect("postUrl's post", settled(n, POSTED, wanted).await?, wanted)?;
    say("forms of the page's (a file posted with one) and postUrl posted");
    let after = evaluate(n, "window.parent.history.length").await?;
    expect("the tab's history (no entry of the page's)", after, &tab)?;
    say("the tab's history unchanged by the page's own moves");
    // The saved state: the WebView gone and back, its history and the page's scroll with it.
    navigator.load_url(format!("{origin}/webview-echo?title=Uzun"));
    until("a tall page", title("Uzun")).await?;
    evaluate(n, "scrollTo(0, 1234); 1").await?;
    which.set(2);
    until("the WebView gone", || state.view_state().is_some() && state.scroll_offset() == (0, 1234)).await?;
    which.set(1);
    let wanted = "\"Uzun 1234\"";
    expect("the page and its scroll restored", settled(n, "document.title + ' ' + scrollY", wanted).await?, wanted)?;
    until("its history back", || navigator.can_go_back()).await?;
    navigator.navigate_back();
    // (a form's answer is gone back to by its URL: a GET of it)
    until("the page before it", url_ends("/webview-echo")).await?;
    say("the saved state: the history and the scroll back");
    which.set(0);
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
    // (the web's own steps' WebView: a saveable state's, which a WebView shown again restores)
    let saveable = remember_saveable_web_view_state("");
    saveable.web_settings().wasm_JS_web_settings.custom_container_style =
        Some("outline: 2px solid rgb(1, 2, 3)".into());
    saveable.web_settings().wasm_JS_web_settings.enable_console_logging = true;
    // (a handle: the web's steps change it)
    let which = remember(mutable_state_of(0u8));
    let interceptor: Rc<dyn RequestInterceptor> = remember(Rc::new(Interceptor(asked.clone())));
    let navigator = kompoz::named_args!(remember_web_view_navigator(request_interceptor = Some(interceptor)));
    let bridge = kompoz::named_args!(remember_web_view_js_bridge(navigator = Some(navigator.clone())));
    LaunchedEffect((), {
        bridge.register(Greet);
        let mut result = steps(state, navigator.clone(), asked).await;
        if result.is_ok() && cfg!(target_family = "wasm") {
            result = web_steps(saveable, navigator, which).await;
        }
        match result {
            Ok(()) => say("passed"),
            Err(why) => say(&format!("FAILED: {why}")),
        }
        exit_application();
    });
    match which.get() {
        0 => kompoz::named_args!(WebView(
            state,
            modifier = Modifier.fill_max_size(),
            navigator = navigator,
            web_view_js_bridge = Some(bridge)
        )),
        1 => kompoz::named_args!(WebView(saveable, modifier = Modifier.fill_max_size(), navigator = navigator)),
        _ => {}
    }
}

// On Android: this library built as the app's `libwebview.so` (a cdylib, by cargo-ndk from the showcase's Gradle
// project with `-Pkompozr.crate=webview`), its activity showing what the desktop program's window does.
kompoz::android_app!(kompoz::platform::App::new("KompozR WebView"), WebViewApp);
