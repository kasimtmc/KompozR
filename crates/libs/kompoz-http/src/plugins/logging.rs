//! `Logging` (Ktor's): each request the engine is given and each answer, logged as Ktor's logs them (its `REQUEST:`,
//! `METHOD:`, `COMMON HEADERS`, `BODY START` … lines) to the platform's log by default. `level` says how much;
//! the values of `Authorization`, `Cookie` and `Set-Cookie` are written `***` (more with `sanitize_header`);
//! `filter` says which requests are logged.

use crate::channel::Tap;
use crate::content::OutgoingContent;
use crate::headers::{Headers, HttpHeaders};
use crate::plugin::{HttpClientPlugin, PluginInstaller};
use crate::request::HttpRequestBuilder;
use crate::response::{HttpResponse, decode_text};
use std::fmt;
use std::sync::Arc;

/// How much is logged (Ktor's `LogLevel`).
///
/// Kotlin: `LogLevel`
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogLevel {
    /// The request and answer lines, the headers and the bodies.
    ALL,
    /// The lines and the headers (the default).
    #[default]
    HEADERS,
    /// The lines and the bodies.
    BODY,
    /// The request's URL and method, the answer's status.
    INFO,
    /// Nothing.
    NONE,
}

impl LogLevel {
    fn info(self) -> bool {
        self != LogLevel::NONE
    }
    fn headers(self) -> bool {
        matches!(self, LogLevel::ALL | LogLevel::HEADERS)
    }
    fn body(self) -> bool {
        matches!(self, LogLevel::ALL | LogLevel::BODY)
    }
}

/// Where the lines go (Ktor's `Logger`).
///
/// Kotlin: `Logger`
pub trait Logger: Send + Sync {
    fn log(&self, message: &str);
}

/// The platform's log (Ktor's `Logger.DEFAULT`): `kompoz_platform_sys::system::log`.
#[derive(Clone, Copy, Debug)]
pub struct DefaultLogger;

impl Logger for DefaultLogger {
    fn log(&self, message: &str) {
        kompoz_platform_sys::system::log(&format!("HttpClient: {message}"));
    }
}

/// Standard output (Ktor's `Logger.SIMPLE`).
#[derive(Clone, Copy, Debug)]
pub struct SimpleLogger;

impl Logger for SimpleLogger {
    fn log(&self, message: &str) {
        println!("HttpClient: {message}");
    }
}

/// Nowhere (Ktor's `Logger.EMPTY`).
#[derive(Clone, Copy, Debug)]
pub struct EmptyLogger;

impl Logger for EmptyLogger {
    fn log(&self, _: &str) {}
}

type Filter = Arc<dyn Fn(&HttpRequestBuilder) -> bool + Send + Sync>;
type Sanitizer = (Arc<dyn Fn(&str) -> bool + Send + Sync>, String);

/// What is logged and where (Ktor's `LoggingConfig`).
///
/// Kotlin: `LoggingConfig`
#[derive(Clone, kompoz_runtime::KotlinProperties)]
pub struct LoggingConfig {
    #[kotlin(set)]
    pub level: LogLevel,
    #[kotlin(skip)]
    pub logger: Arc<dyn Logger>,
    filters: Vec<Filter>,
    sanitizers: Vec<Sanitizer>,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        let secret: Sanitizer = (
            Arc::new(|name: &str| {
                [HttpHeaders::Authorization, HttpHeaders::Cookie, HttpHeaders::SetCookie]
                    .iter()
                    .any(|h| h.eq_ignore_ascii_case(name))
            }),
            "***".into(),
        );
        LoggingConfig {
            level: LogLevel::HEADERS,
            logger: Arc::new(DefaultLogger),
            filters: Vec::new(),
            sanitizers: vec![secret],
        }
    }
}

impl fmt::Debug for LoggingConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LoggingConfig(level={:?})", self.level)
    }
}

impl LoggingConfig {
    /// Only requests `predicate` says yes to are logged (Ktor's `filter { request -> }`; all of them by default).
    pub fn filter(&mut self, predicate: impl Fn(&HttpRequestBuilder) -> bool + Send + Sync + 'static) -> &mut Self {
        self.filters.push(Arc::new(predicate));
        self
    }

    /// The values of the headers `predicate` says yes to written `placeholder` (Ktor's `sanitizeHeader`).
    pub fn sanitize_header(
        &mut self,
        placeholder: &str,
        predicate: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.sanitizers.push((Arc::new(predicate), placeholder.into()));
        self
    }

    /// The lines go to `logger` (Ktor's `logger = …`).
    pub fn logger(&mut self, logger: impl Logger + 'static) -> &mut Self {
        self.logger = Arc::new(logger);
        self
    }

    fn value<'a>(&'a self, name: &str, value: &'a str) -> &'a str {
        self.sanitizers.iter().find(|(p, _)| p(name)).map_or(value, |(_, placeholder)| placeholder.as_str())
    }

    fn headers(&self, out: &mut String, headers: &Headers) {
        let mut names: Vec<&str> = headers.names();
        names.sort_unstable();
        for name in names {
            let values = headers.get_all(name).unwrap_or(&[]);
            let value = values.iter().map(|v| self.value(name, v)).collect::<Vec<_>>().join("; ");
            out.push_str(&format!("-> {name}: {value}\n"));
        }
    }
}

/// The logging plugin (Ktor's `Logging`).
///
/// Kotlin: `Logging`
#[derive(Clone, Copy, Debug)]
pub struct Logging;

fn request_text(content: &OutgoingContent) -> String {
    let charset =
        content.content_type().and_then(|c| c.charset().map(str::to_string)).unwrap_or_else(|| "UTF-8".into());
    match content {
        OutgoingContent::NoContent => String::new(),
        OutgoingContent::ByteArray { bytes, .. } => decode_text(bytes, &charset),
        OutgoingContent::Read { open, .. } => {
            let mut bytes = Vec::new();
            match open().and_then(|mut r| std::io::Read::read_to_end(&mut r, &mut bytes)) {
                Ok(_) => decode_text(&bytes, &charset),
                Err(e) => format!("[request body omitted: {e}]"),
            }
        }
        OutgoingContent::Channel { .. } => "[request body omitted: a channel's, sent as it is read]".into(),
    }
}

impl HttpClientPlugin for Logging {
    type Config = LoggingConfig;
    type Plugin = LoggingConfig;
    const KEY: &'static str = "ClientLogging";

    fn prepare(&self, config: LoggingConfig) -> LoggingConfig {
        config
    }

    fn install(plugin: Arc<LoggingConfig>, scope: &mut PluginInstaller<'_>) {
        scope.on_send_monitoring(move |sender, request| {
            let plugin = plugin.clone();
            async move {
                let level = plugin.level;
                if !level.info() || !plugin.filters.iter().all(|f| f(&request)) {
                    return sender.execute(request).await;
                }
                let logged = request.build();
                if let Ok(data) = &logged {
                    let mut out = format!("REQUEST: {}\nMETHOD: {}\n", data.url, data.method);
                    if level.headers() {
                        out.push_str("COMMON HEADERS\n");
                        plugin.headers(&mut out, &data.headers);
                        out.push_str("CONTENT HEADERS\n");
                        if let Some(l) = data.body.content_length().filter(|_| !data.body.is_empty()) {
                            out.push_str(&format!("-> {}: {l}\n", HttpHeaders::ContentLength));
                        }
                        if let Some(t) = data.body.content_type() {
                            out.push_str(&format!("-> {}: {t}\n", HttpHeaders::ContentType));
                        }
                    }
                    if level.body() {
                        let t = data.body.content_type().map_or_else(|| "null".into(), |t| t.to_string());
                        out.push_str(&format!(
                            "BODY Content-Type: {t}\nBODY START\n{}\nBODY END",
                            request_text(&data.body)
                        ));
                    }
                    plugin.logger.log(out.trim_end());
                }
                let method = request.method.clone();
                match sender.execute(request).await {
                    Ok(response) => {
                        log_response(&plugin, &response, &method);
                        Ok(response)
                    }
                    Err(e) => {
                        plugin.logger.log(&format!(
                            "REQUEST {} failed with exception: {e}",
                            logged.map_or_else(|_| "?".into(), |d| d.url.to_string())
                        ));
                        Err(e)
                    }
                }
            }
        });
    }
}

fn log_response(plugin: &Arc<LoggingConfig>, response: &HttpResponse, method: &crate::method::HttpMethod) {
    let level = plugin.level;
    let mut out = format!("RESPONSE: {}\nMETHOD: {method}\nFROM: {}\n", response.status, response.request.url);
    if level.headers() {
        out.push_str("COMMON HEADERS\n");
        plugin.headers(&mut out, &response.headers);
    }
    if !level.body() {
        plugin.logger.log(out.trim_end());
        return;
    }
    let t = response.content_type().map_or_else(|| "null".into(), |t| t.to_string());
    out.push_str(&format!("BODY Content-Type: {t}\nBODY START\n"));
    // (the body logged as it is read: the head's lines and its text in one entry, at its end)
    let charset = response.charset();
    let logger = plugin.logger.clone();
    let mut bytes = Vec::new();
    let mut head = Some(out);
    response.tap_body(Box::new(move |tap| match tap {
        Tap::Data(part) => bytes.extend_from_slice(part),
        Tap::End => {
            if let Some(head) = head.take() {
                logger.log(&format!("{head}{}\nBODY END", decode_text(&bytes, &charset)));
            }
        }
    }));
}
