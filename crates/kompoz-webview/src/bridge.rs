//! JavaScript and the app (compose-webview-multiplatform's JS bridge): the page's calls (`window.kmpJsBridge
//! .callNative(methodName, params, callback)`) to the handler registered for their method, its answer to the page's
//! callback; and the page's console to the app ([`ConsoleBridge`]).

use crate::engine::WebEngine;
use crate::json::{JsonValue, quote};
use crate::navigator::WebViewNavigator;
use crate::types::JsMessage;
use kompoz_runtime::{kompozable, remember};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// What handles one method of the page's calls (compose-webview-multiplatform's `IJsMessageHandler`):
/// `callback(result)` answers it (the page's callback is given the result).
///
/// Kotlin: `IJsMessageHandler`
pub trait IJsMessageHandler: kompoz_runtime::kt::KtClassOf {
    fn method_name(&self) -> String;
    fn can_handle(&self, method_name: String) -> bool {
        self.method_name() == method_name
    }
    fn handle(&self, message: JsMessage, navigator: Option<WebViewNavigator>, callback: Rc<dyn Fn(String)>);
}

pub(crate) struct BridgeData {
    navigator: Option<WebViewNavigator>,
    name: String,
    /// By their method, in the order registered.
    handlers: RefCell<Vec<(String, Rc<dyn IJsMessageHandler>)>>,
    /// The engine of the WebView using it now.
    pub(crate) engine: RefCell<Weak<RefCell<Box<dyn WebEngine>>>>,
}

/// The page's calls to the app (compose-webview-multiplatform's `WebViewJsBridge`): `window.<jsBridgeName>
/// .callNative(…)` in every page its WebView shows, each to the handler registered for its method. Clones share it.
///
/// Kotlin: `WebViewJsBridge(navigator: WebViewNavigator? = null, jsBridgeName: String = "kmpJsBridge")`
#[derive(Clone)]
pub struct WebViewJsBridge(pub(crate) Rc<BridgeData>);

impl PartialEq for WebViewJsBridge {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for WebViewJsBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WebViewJsBridge({})", self.0.name)
    }
}

impl Default for WebViewJsBridge {
    fn default() -> Self {
        WebViewJsBridge::new(None, "kmpJsBridge")
    }
}

#[kompoz_runtime::named]
impl WebViewJsBridge {
    /// A bridge named `js_bridge_name` in the page (`window.<name>`).
    pub fn new(navigator: Option<WebViewNavigator>, js_bridge_name: impl Into<String>) -> WebViewJsBridge {
        WebViewJsBridge(Rc::new(BridgeData {
            navigator,
            name: js_bridge_name.into(),
            handlers: RefCell::new(Vec::new()),
            engine: RefCell::new(Weak::new()),
        }))
    }
    pub fn navigator(&self) -> Option<WebViewNavigator> {
        self.0.navigator.clone()
    }
    pub fn js_bridge_name(&self) -> String {
        self.0.name.clone()
    }
    /// Registers `handler` for its method (replacing the one before of that method).
    pub fn register(&self, handler: impl IntoJsMessageHandler) {
        let handler = handler.into_handler();
        let method = handler.method_name();
        let mut handlers = self.0.handlers.borrow_mut();
        match handlers.iter_mut().find(|(m, _)| *m == method) {
            Some(slot) => slot.1 = handler,
            None => handlers.push((method, handler)),
        }
    }
    /// Unregisters the handler of `handler`'s method.
    pub fn unregister(&self, handler: impl IntoJsMessageHandler) {
        let method = handler.into_handler().method_name();
        self.0.handlers.borrow_mut().retain(|(m, _)| *m != method);
    }
    /// Unregisters every handler.
    pub fn clear(&self) {
        self.0.handlers.borrow_mut().clear();
    }
    /// Hands `message` to the first handler that can handle it; its answer goes to the page's callback (none when
    /// the page asked for none).
    pub fn dispatch(&self, message: JsMessage) {
        let handler = {
            let handlers = self.0.handlers.borrow();
            handlers.iter().find(|(_, h)| h.can_handle(message.method_name.clone())).map(|(_, h)| h.clone())
        };
        let Some(handler) = handler else { return };
        let id = message.callback_id;
        let weak = Rc::downgrade(&self.0);
        handler.handle(
            message,
            self.0.navigator.clone(),
            Rc::new(move |result: String| {
                let Some(d) = weak.upgrade() else { return };
                if id < 0 {
                    return; // (no callback in the page: nothing to answer)
                }
                let Some(engine) = d.engine.borrow().upgrade() else { return };
                let mut script = format!("window.{}.onCallback({id}, ", d.name);
                quote(&mut script, &result);
                script.push(')');
                crate::engine::EngineEvents::dispatching(|| engine.borrow_mut().evaluate_javascript(&script, None));
            }),
        );
    }
}

/// What [`WebViewJsBridge::register`] takes: a handler (an `Rc` of one, or one by value).
pub trait IntoJsMessageHandler {
    fn into_handler(self) -> Rc<dyn IJsMessageHandler>;
}

impl IntoJsMessageHandler for Rc<dyn IJsMessageHandler> {
    fn into_handler(self) -> Rc<dyn IJsMessageHandler> {
        self
    }
}

impl<H: IJsMessageHandler + 'static> IntoJsMessageHandler for H {
    fn into_handler(self) -> Rc<dyn IJsMessageHandler> {
        Rc::new(self)
    }
}

impl<H: IJsMessageHandler + 'static> IntoJsMessageHandler for Rc<H> {
    fn into_handler(self) -> Rc<dyn IJsMessageHandler> {
        self
    }
}

/// A bridge remembered (compose-webview-multiplatform's `rememberWebViewJsBridge`).
///
/// Kotlin: `rememberWebViewJsBridge(navigator: WebViewNavigator? = null)`
#[kompozable]
pub fn remember_web_view_js_bridge(#[default(None)] navigator: Option<WebViewNavigator>) -> WebViewJsBridge {
    remember(move || WebViewJsBridge::new(navigator, "kmpJsBridge"))
}

/// The page's postMessage to the bridge as a message: `{methodName, params, callbackId}` (params a string, or any
/// JSON as its text).
pub(crate) fn js_message_of(text: &str) -> Option<JsMessage> {
    let JsonValue::Object(members) = JsonValue::parse(text).ok()? else { return None };
    let mut m = JsMessage::default();
    for (key, item) in members {
        match (key.as_str(), item) {
            ("methodName", JsonValue::String(s)) => m.method_name = s,
            ("callbackId", n @ JsonValue::Number(_)) => m.callback_id = n.as_i64().unwrap_or(-1) as i32,
            ("params", JsonValue::String(s)) => m.params = s,
            ("params", JsonValue::Null) => {}
            ("params", other) => m.params = other.to_string(),
            _ => {}
        }
    }
    Some(m)
}

/// The page's console (compose-webview-multiplatform's `ConsoleBridge`): each `console.log`, `info`, `warn`,
/// `error` and `debug` as JSON (emoji, type, level, content, cause, lineNumber, fileName, filePath, timestamp) to
/// `on_log` (made by [`ConsoleBridge()`](fn@ConsoleBridge), Kotlin's constructor).
#[derive(Clone)]
pub struct ConsoleBridge {
    pub(crate) on_log: Rc<dyn Fn(String)>,
}

impl ConsoleBridge {
    pub fn new(on_log: impl Fn(String) + 'static) -> ConsoleBridge {
        ConsoleBridge { on_log: Rc::new(on_log) }
    }

    /// A platform's console message, as the library's platforms give it (`timestamp`: UTC,
    /// `yyyy-MM-dd'T'HH:mm:ss.SSS'Z'`).
    pub fn emit_from_platform(
        &self,
        level: &str,
        content: &str,
        source_id: Option<&str>,
        line_number: i32,
        timestamp: &str,
    ) {
        let level = level.to_lowercase();
        let r#type = match level.as_str() {
            "error" => "error",
            "exception" => "exception",
            _ => "normal",
        };
        let cause = match level.as_str() {
            "warn" | "warning" => "warning",
            "error" => "error",
            "debug" => "debug",
            _ => "user_code",
        };
        let emoji = match level.as_str() {
            "error" => "❌",
            "warn" | "warning" => "⚠",
            "debug" => "🔍",
            "info" => "ℹ",
            _ => "📝",
        };
        let file_path = source_id.unwrap_or("");
        let file_name = file_path.rsplit(['/', '\\']).next().unwrap_or("");
        let mut out = String::from("{");
        let mut field = |key: &str, value: &str| {
            quote(&mut out, key);
            out.push(':');
            quote(&mut out, value);
            out.push(',');
        };
        field("emoji", emoji);
        field("type", r#type);
        field("level", &level);
        field("content", content);
        field("cause", cause);
        out.push_str(&format!("\"lineNumber\":{line_number},"));
        quote(&mut out, "fileName");
        out.push(':');
        quote(&mut out, file_name);
        out.push(',');
        quote(&mut out, "filePath");
        out.push(':');
        quote(&mut out, file_path);
        out.push(',');
        quote(&mut out, "timestamp");
        out.push(':');
        quote(&mut out, timestamp);
        out.push('}');
        (self.on_log)(out);
    }
}

/// A console bridge (Kotlin's constructor, `ConsoleBridge(onLog = { … })`).
///
/// Kotlin: `ConsoleBridge(onLog: (String) -> Unit)`
#[allow(non_snake_case)]
pub fn ConsoleBridge(on_log: Rc<dyn Fn(String)>) -> ConsoleBridge {
    ConsoleBridge { on_log }
}

/// The time as the platforms' console bridge gives it: UTC, `yyyy-MM-dd'T'HH:mm:ss.SSS'Z'`.
pub(crate) fn utc_now() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let ms = now.as_millis() as i64;
    let seconds = ms.div_euclid(1000);
    let secs = seconds.rem_euclid(86_400);
    let (year, month, day) = crate::types::civil_from_days(seconds.div_euclid(86_400));
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        ms.rem_euclid(1000)
    )
}
