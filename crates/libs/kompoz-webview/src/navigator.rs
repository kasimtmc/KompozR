//! What moves a WebView (compose-webview-multiplatform's `WebViewNavigator`) and what decides on its navigations
//! (`RequestInterceptor`).

use crate::engine::WebEngine;
use crate::state::EngineCell;
use crate::types::{WebContent, WebRequest, WebRequestInterceptResult, WebViewFileReadType};
use kompoz_runtime::{MutableState, kompozable, mutable_state_of, remember};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// What decides on the page's navigations (compose-webview-multiplatform's `RequestInterceptor`): asked of the main
/// frame's pages before they show (not of the load a `Modify` made), on the UI thread.
///
/// Kotlin: `RequestInterceptor`
pub trait RequestInterceptor: kompoz_runtime::kt::KtClassOf {
    fn on_intercept_url_request(&self, request: WebRequest, navigator: WebViewNavigator) -> WebRequestInterceptResult;
}

/// What a navigator was asked while no WebView used it: a command for the engine, or a script with its callback
/// (run through the WebView, which keeps the callback).
pub(crate) enum Waiting {
    Command(Box<dyn FnOnce(&mut dyn WebEngine)>),
    Script(String, Option<JsCallback>),
}

/// A JS evaluation's callback (Kotlin's `((String) -> Unit)?`).
pub type JsCallback = Rc<dyn Fn(String)>;

pub(crate) struct NavigatorData {
    pub(crate) can_go_back: MutableState<bool>,
    pub(crate) can_go_forward: MutableState<bool>,
    pub(crate) interceptor: Option<Rc<dyn RequestInterceptor>>,
    /// The engine of the WebView using it now.
    pub(crate) engine: RefCell<Weak<RefCell<Box<dyn WebEngine>>>>,
    /// What it was asked while no WebView used it.
    pub(crate) waiting: RefCell<Vec<Waiting>>,
    /// Asks a WebView's holder to run a script with a callback (the holder keeps the callback by its id).
    pub(crate) evaluate: RefCell<Option<Rc<dyn Fn(&str, Option<JsCallback>)>>>,
}

/// Moves a WebView (compose-webview-multiplatform's `WebViewNavigator`): back and forward, reload, stop, load
/// something else, run JavaScript (its result, as JSON, to the callback). What it is asked while no WebView uses it
/// waits for one. Clones share it.
///
/// Kotlin: `WebViewNavigator(coroutineScope: CoroutineScope, requestInterceptor: RequestInterceptor? = null)`
#[derive(Clone)]
pub struct WebViewNavigator(pub(crate) Rc<NavigatorData>);

impl PartialEq for WebViewNavigator {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for WebViewNavigator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WebViewNavigator")
    }
}

impl Default for WebViewNavigator {
    fn default() -> Self {
        WebViewNavigator::new(None)
    }
}

#[kompoz_runtime::named]
impl WebViewNavigator {
    /// A navigator with `request_interceptor` deciding on its WebView's navigations.
    pub fn new(request_interceptor: Option<Rc<dyn RequestInterceptor>>) -> WebViewNavigator {
        WebViewNavigator(Rc::new(NavigatorData {
            can_go_back: mutable_state_of(false),
            can_go_forward: mutable_state_of(false),
            interceptor: request_interceptor,
            engine: RefCell::new(Weak::new()),
            waiting: RefCell::new(Vec::new()),
            evaluate: RefCell::new(None),
        }))
    }

    pub fn request_interceptor(&self) -> Option<Rc<dyn RequestInterceptor>> {
        self.0.interceptor.clone()
    }
    /// Whether the history goes back from the page (a state).
    pub fn can_go_back(&self) -> bool {
        self.0.can_go_back.get()
    }
    /// Whether it goes forward (a state).
    pub fn can_go_forward(&self) -> bool {
        self.0.can_go_forward.get()
    }

    pub(crate) fn engine(&self) -> Option<EngineCell> {
        self.0.engine.borrow().upgrade()
    }

    /// Runs `command` on the engine (now, or when a WebView uses it).
    fn run(&self, command: impl FnOnce(&mut dyn WebEngine) + 'static) {
        match self.engine() {
            Some(engine) => crate::engine::EngineEvents::dispatching(|| command(&mut **engine.borrow_mut())),
            None => self.0.waiting.borrow_mut().push(Waiting::Command(Box::new(command))),
        }
    }

    pub fn navigate_back(&self) {
        self.run(|e| e.go_back());
    }
    pub fn navigate_forward(&self) {
        self.run(|e| e.go_forward());
    }
    pub fn reload(&self) {
        self.run(|e| e.reload());
    }
    pub fn stop_loading(&self) {
        self.run(|e| e.stop_loading());
    }
    /// Loads `url` with `additional_http_headers`.
    ///
    /// Kotlin: `loadUrl(url: String, additionalHttpHeaders: Map<String, String> = emptyMap())`
    pub fn load_url(
        &self,
        url: impl Into<String>,
        #[default(BTreeMap::new())] additional_http_headers: BTreeMap<String, String>,
    ) {
        let content = WebContent::Url { url: url.into(), additional_http_headers };
        self.run(move |e| e.load(&content));
    }
    /// Shows `html`.
    ///
    /// Kotlin: `loadHtml(html: String? = null, baseUrl: String? = null, mimeType: String? = "text/html", encoding: String? = "utf-8", historyUrl: String? = null)`
    pub fn load_html(
        &self,
        html: impl Into<String>,
        #[default(None)] base_url: Option<String>,
        #[default(None)] mime_type: Option<String>,
        #[default(Some("utf-8".to_string()))] encoding: Option<String>,
        #[default(None)] history_url: Option<String>,
    ) {
        let content = WebContent::Data {
            data: html.into(),
            base_url,
            encoding: encoding.unwrap_or_else(|| "utf-8".to_string()),
            mime_type,
            history_url,
        };
        self.run(move |e| e.load(&content));
    }
    /// Shows a file of the app's.
    ///
    /// Kotlin: `loadHtmlFile(fileName: String, readType: WebViewFileReadType = WebViewFileReadType.ASSET_RESOURCES)`
    pub fn load_html_file(
        &self,
        file_name: impl Into<String>,
        #[default(WebViewFileReadType::ASSET_RESOURCES)] read_type: WebViewFileReadType,
    ) {
        let content = WebContent::File { file_name: file_name.into(), read_type };
        self.run(move |e| e.load(&content));
    }
    /// Posts `post_data` to `url` and shows the answer.
    pub fn post_url(&self, url: impl Into<String>, post_data: Vec<u8>) {
        let content = WebContent::Post { url: url.into(), post_data };
        self.run(move |e| e.load(&content));
    }
    /// Runs `script` in the page, its result (JSON) to `callback` on the UI thread.
    ///
    /// Kotlin: `evaluateJavaScript(script: String, callback: ((String) -> Unit)? = null)`
    pub fn evaluate_java_script(&self, script: impl Into<String>, #[default(None)] callback: Option<JsCallback>) {
        let script = script.into();
        let evaluate = self.0.evaluate.borrow().clone();
        match evaluate {
            Some(evaluate) if self.engine().is_some() => evaluate(&script, callback),
            _ => self.0.waiting.borrow_mut().push(Waiting::Script(script, callback)),
        }
    }
}

/// A navigator remembered (compose-webview-multiplatform's `rememberWebViewNavigator`).
///
/// Kotlin: `rememberWebViewNavigator(coroutineScope: CoroutineScope = rememberCoroutineScope(), requestInterceptor: RequestInterceptor? = null)`
#[kompozable]
pub fn remember_web_view_navigator(
    #[default(None)] request_interceptor: Option<Rc<dyn RequestInterceptor>>,
) -> WebViewNavigator {
    remember(move || WebViewNavigator::new(request_interceptor))
}
