//! The WebView in Kotlin's syntax, as compose-webview-multiplatform's sample and README write it: the C++ Kompoz's
//! Browser (kompozable_tests.cpp `web_view_as_compose_webview_multiplatform_writes_it`: the state with its settings,
//! the navigator, the progress while it loads — `is LoadingState.Loading` —, the title, back), BridgedPage
//! (`web_view_js_bridge_and_cookies_as_kotlin_writes_them`: a JS bridge with a handler object, its params a
//! `@Serializable` class, a request interceptor object, the console, cookies in a coroutine) and SavedPage (a
//! saveable state loaded through the navigator when there is no saved bundle), over an engine of the test's.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::webview::engine::{
    EngineContext, EngineEvents, PointerKind, WebCookieStore, WebEngine, set_web_cookie_store, set_web_engine_factory,
};
use std::cell::RefCell;
use std::rc::Rc;

kompoz! {
    @Kompozable
    fun Browser() {
        val state = rememberWebViewState("https://github.com/KevinnZou/compose-webview-multiplatform", extraSettings = { customUserAgentString = "Kompoz" })
        val navigator = rememberWebViewNavigator()
        Column {
            val loadingState = state.loadingState
            if (loadingState is LoadingState.Loading) {
                LinearProgressIndicator(progress = { loadingState.progress }, modifier = Modifier.fillMaxWidth().testTag("yükleniyor"))
            }
            Text(text = "${state.pageTitle ?: "-"}", modifier = Modifier.testTag("başlık"))
            Row {
                Button(onClick = { navigator.navigateBack() }, enabled = navigator.canGoBack) { Text("Geri") }
                Button(onClick = { navigator.loadUrl("https://kotlinlang.org") }) { Text("Kotlin") }
            }
            WebView(state = state, modifier = Modifier.fillMaxSize(), navigator = navigator, onCreated = { state.webSettings.zoomLevel = 1.5 })
        }
    }

    @Serializable
    data class JsGreeting(val message: String, val count: Int = 0)

    @Kompozable
    fun BridgedPage() {
        val state = rememberWebViewStateWithHTMLData(data = "<p>hi</p>")
        val navigator = rememberWebViewNavigator(requestInterceptor = object : RequestInterceptor {
            override fun onInterceptUrlRequest(request: WebRequest, navigator: WebViewNavigator): WebRequestInterceptResult {
                return if (request.url.contains("ads")) WebRequestInterceptResult.Reject
                       else if (request.url.contains("old.example")) WebRequestInterceptResult.Modify(WebRequest(url = "https://kotlinlang.org/docs"))
                       else WebRequestInterceptResult.Allow
            }
        })
        val jsBridge = rememberWebViewJsBridge(navigator)
        var console by remember { mutableStateOf("") }
        var cookies by remember { mutableStateOf("") }
        LaunchedEffect(jsBridge) {
            jsBridge.register(object : IJsMessageHandler {
                override fun methodName(): String = "Greet"
                override fun handle(message: JsMessage, navigator: WebViewNavigator?, callback: (String) -> Unit) {
                    val param = processParams<JsGreeting>(message)
                    callback(dataToJsonString(JsGreeting("Kompoz: ${param.message}", param.count + 1)))
                }
            })
        }
        LaunchedEffect(Unit) {
            state.cookieManager.setCookie("https://kotlinlang.org", Cookie(name = "theme", value = "dark", isSecure = true))
            cookies = state.cookieManager.getCookies("https://kotlinlang.org").joinToString { it.name + "=" + it.value }
        }
        Column {
            Text(console, modifier = Modifier.testTag("konsol"))
            Text(cookies, modifier = Modifier.testTag("çerezler"))
            WebView(state = state, navigator = navigator, webViewJsBridge = jsBridge, consoleBridge = ConsoleBridge(onLog = { console = it }),
                    modifier = Modifier.fillMaxSize())
        }
    }

    @Kompozable
    fun SavedPage() {
        val state = rememberSaveableWebViewState("https://kotlinlang.org")
        val navigator = rememberWebViewNavigator()
        LaunchedEffect(navigator) {
            val bundle = state.viewState
            if (bundle == null) {
                navigator.loadUrl("https://kotlinlang.org")
            }
        }
        Text("kaydırma ${state.scrollOffset.second}", modifier = Modifier.testTag("kaydırma"))
        WebView(state = state, navigator = navigator, modifier = Modifier.fillMaxSize())
    }
}

type Log = Rc<RefCell<Vec<String>>>;

/// A page engine of the test's: what it loads, and its events to send.
struct BrowserEngine {
    log: Log,
}

impl WebEngine for BrowserEngine {
    fn resize(&mut self, _: i32, _: i32, _: f32) {}
    fn load(&mut self, c: &WebContent) {
        if let WebContent::Url { url, .. } = c {
            self.log.borrow_mut().push(url.clone());
        }
    }
    fn go_back(&mut self) {
        self.log.borrow_mut().push("back".into());
    }
    fn go_forward(&mut self) {}
    fn reload(&mut self) {}
    fn stop_loading(&mut self) {}
    fn evaluate_javascript(&mut self, script: &str, _: Option<u64>) {
        self.log.borrow_mut().push(script.into());
    }
    fn apply_settings(&mut self, s: &WebSettings) {
        let agent = s.custom_user_agent_string.clone().unwrap_or_default();
        self.log.borrow_mut().push(format!("{agent} {:.1}", s.zoom_level));
    }
    fn pointer(&mut self, _: PointerKind, _: f32, _: f32, _: i32, _: kompoz::ui::input::KeyModifiers, _: i32) {}
    fn scroll(&mut self, _: f32, _: f32, _: f32, _: f32, _: kompoz::ui::input::KeyModifiers) {}
    fn key(&mut self, _: &kompoz::ui::input::KeyEvent) {}
    fn focus(&mut self, _: bool) {}
}

fn install(log: &Log) -> Rc<RefCell<Option<EngineEvents>>> {
    let slot: Rc<RefCell<Option<EngineEvents>>> = Rc::default();
    let (l, s) = (log.clone(), slot.clone());
    set_web_engine_factory(Some(Rc::new(move |events: EngineEvents, _: &EngineContext| {
        *s.borrow_mut() = Some(events);
        Some(Box::new(BrowserEngine { log: l.clone() }) as Box<dyn WebEngine>)
    })));
    slot
}

/// A platform's cookie store of the test's: a list.
#[derive(Default)]
struct ListCookieStore(RefCell<Vec<Cookie>>);

impl WebCookieStore for ListCookieStore {
    fn set(&self, _: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>) {
        self.0.borrow_mut().push(cookie.clone());
        done();
    }
    fn get(&self, _: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>) {
        done(self.0.borrow().clone());
    }
    fn remove_all(&self, done: Box<dyn FnOnce() + Send>) {
        done();
    }
    fn remove(&self, _: &str, done: Box<dyn FnOnce() + Send>) {
        done();
    }
}

fn web_view_as_compose_webview_multiplatform_writes_it() {
    let log: Log = Rc::default();
    let slot = install(&log);
    let rule = KompozTestRule::with_viewport(kompozable_lambda!(|| Browser()), IntSize::new(400, 800));
    // Made with the settings onCreated gave (before the first load), loading what the state says.
    assert_eq!(*log.borrow(), ["Kompoz 1.5", "https://github.com/KevinnZou/compose-webview-multiplatform"]);
    rule.on_node_with_tag("başlık").assert_text_equals(&["-"]);
    assert!(!rule.on_node_with_tag("yükleniyor").exists());
    let events = slot.borrow().clone().unwrap();
    events.loading(LoadingState::Loading { progress: 0.3 });
    events.title_changed("Sayfa");
    events.history_changed(true, false);
    rule.wait_for_idle();
    assert!(rule.on_node_with_tag("yükleniyor").exists());
    rule.on_node_with_tag("başlık").assert_text_equals(&["Sayfa"]);
    rule.on_node_with_text("Geri").perform_click();
    rule.on_node_with_text("Kotlin").perform_click();
    assert!(log.borrow().len() == 4 && log.borrow()[2] == "back" && log.borrow()[3] == "https://kotlinlang.org");
    events.loading(LoadingState::Finished);
    rule.wait_for_idle();
    assert!(!rule.on_node_with_tag("yükleniyor").exists());
    set_web_engine_factory(None);
}

fn web_view_js_bridge_and_cookies_as_kotlin_writes_them() {
    let log: Log = Rc::default();
    let slot = install(&log);
    set_web_cookie_store(Some(Rc::new(ListCookieStore::default())));
    let rule = KompozTestRule::with_viewport(kompozable_lambda!(|| BridgedPage()), IntSize::new(400, 800));
    rule.on_node_with_tag("çerezler").assert_text_equals(&["theme=dark"]);
    log.borrow_mut().clear();
    let events = slot.borrow().clone().unwrap();
    events.js_message(r#"{"methodName":"Greet","params":"{\"message\":\"merhaba\"}","callbackId":0}"#);
    assert_eq!(*log.borrow(), [r#"window.kmpJsBridge.onCallback(0, "{\"message\":\"Kompoz: merhaba\",\"count\":1}")"#]);
    events.console("log", "yüklendi", None, 0);
    rule.wait_for_idle();
    rule.on_node_with_tag("konsol").assert_text_contains_with(r#""content":"yüklendi""#, true, false);
    let decided: Rc<RefCell<Vec<bool>>> = Rc::default();
    for url in ["https://ads.example", "https://kotlinlang.org"] {
        let (tx, rx) = std::sync::mpsc::channel();
        events.navigation(WebRequest::new(url), move |allow| {
            let _ = tx.send(allow);
        });
        decided.borrow_mut().push(rx.recv().unwrap());
    }
    assert_eq!(*decided.borrow(), [false, true]);
    // Another loaded instead.
    log.borrow_mut().clear();
    let (tx, rx) = std::sync::mpsc::channel();
    events.navigation(WebRequest::new("https://old.example/"), move |allow| {
        let _ = tx.send(allow);
    });
    assert!(!rx.recv().unwrap());
    assert_eq!(*log.borrow(), ["https://kotlinlang.org/docs"]);
    set_web_engine_factory(None);
    set_web_cookie_store(None);
}

fn web_view_saveable_state_as_its_kdoc_writes_it() {
    let log: Log = Rc::default();
    install(&log);
    let rule = KompozTestRule::with_viewport(kompozable_lambda!(|| SavedPage()), IntSize::new(400, 800));
    // No saved bundle: loaded through the navigator; the scroll as the state says it.
    assert!(log.borrow().iter().any(|l| l == "https://kotlinlang.org"), "{:?}", log.borrow());
    rule.on_node_with_tag("kaydırma").assert_text_equals(&["kaydırma 0"]);
    set_web_engine_factory(None);
}

fn main() {
    common::run(&[
        ("web_view_as_compose_webview_multiplatform_writes_it", web_view_as_compose_webview_multiplatform_writes_it),
        ("web_view_js_bridge_and_cookies_as_kotlin_writes_them", web_view_js_bridge_and_cookies_as_kotlin_writes_them),
        ("web_view_saveable_state_as_its_kdoc_writes_it", web_view_saveable_state_as_its_kdoc_writes_it),
    ]);
}
