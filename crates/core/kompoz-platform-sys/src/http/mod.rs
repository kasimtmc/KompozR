//! The core HTTP layer: one blocking exchange ([`http_execute`]) over each platform's own client — libcurl on Linux
//! (loaded at run time: [`linux::curl`](crate::linux::curl)), WinHTTP on Windows (`windows::http`), `NSURLSession` on
//! macOS (`macos::http`), Cronet's `HttpEngine` where Android has it and HttpURLConnection where it doesn't
//! (`android::http`); none on the web (its fetch is kompoz-http's). Any method, request headers, a body sent as bytes
//! or read in parts as it goes, the response's head and then its body handed over as it arrives, progress both ways,
//! cancel, the three timeouts (connect, a stall, the whole), redirects followed by KompozR's own rules
//! ([`redirect`](self::redirect): each hop's scheme checked), and HTTPS only unless a request opts in to plain HTTP.
//! The platforms' own cookie jars and caches are off: cookies are kompoz-http's `HttpCookies`.
//!
//! What the rest of the core and the KompozR libraries fetch with sits on it: the image loader's [`http_get`] (its
//! client until [`set_http_client`] says otherwise) and the media modules' client (kompoz-media's `PlatformHttp`).
//! Whether the app is quitting ([`stopping`]) is what a long download checks to stop early.
//!
//! (W1's WebSockets sit beside it in `websocket`, sharing [`url`] and the heads' parsing.)

mod collect;
// (the clients' own reading of heads and following of redirects: unused where the core has no client, the web's)
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")), allow(dead_code))]
pub(crate) mod head;
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")), allow(dead_code))]
pub(crate) mod redirect;
pub mod url;

pub use collect::{HttpCollected, http_collect};

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// A request's method (Ktor's `HttpMethod`'s).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HttpMethod {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
    Options,
    /// Any other token (`PROPFIND`, `QUERY`, …), sent as it is.
    Other(String),
}

impl HttpMethod {
    /// Its name on the wire.
    pub fn as_str(&self) -> &str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Head => "HEAD",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Options => "OPTIONS",
            HttpMethod::Other(name) => name,
        }
    }

    /// The method named `name` (the standard ones by their names in any case, anything else as [`Other`](Self::Other)).
    pub fn parse(name: &str) -> HttpMethod {
        match name.to_ascii_uppercase().as_str() {
            "GET" => HttpMethod::Get,
            "HEAD" => HttpMethod::Head,
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "PATCH" => HttpMethod::Patch,
            "DELETE" => HttpMethod::Delete,
            "OPTIONS" => HttpMethod::Options,
            _ => HttpMethod::Other(name.to_string()),
        }
    }

    /// Whether it is a token (RFC 9110's `tchar`s, at least one): what can be sent.
    pub(crate) fn is_valid(&self) -> bool {
        let name = self.as_str();
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
    }
}

impl std::fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What reads a streamed request body: fills the buffer, how much it wrote (0 at the end).
pub type HttpBodyReader<'a> = &'a mut dyn FnMut(&mut [u8]) -> std::io::Result<usize>;

/// A request's body.
pub enum HttpRequestBody<'a> {
    None,
    Bytes(&'a [u8]),
    /// Read in parts as it is sent (a file upload): `read` fills the buffer, 0 at the end. Sent with its `length`
    /// (`Content-Length`) where it is known, else in chunks (HTTP/1.1's `Transfer-Encoding: chunked`).
    Stream {
        length: Option<u64>,
        read: HttpBodyReader<'a>,
    },
}

impl HttpRequestBody<'_> {
    /// Its length, where it is known (0 for none).
    pub fn length(&self) -> Option<u64> {
        match self {
            HttpRequestBody::None => Some(0),
            HttpRequestBody::Bytes(bytes) => Some(bytes.len() as u64),
            HttpRequestBody::Stream { length, .. } => *length,
        }
    }

    /// Whether there is one.
    pub fn is_some(&self) -> bool {
        !matches!(self, HttpRequestBody::None)
    }
}

impl std::fmt::Debug for HttpRequestBody<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpRequestBody::None => f.write_str("None"),
            HttpRequestBody::Bytes(bytes) => write!(f, "Bytes({} bytes)", bytes.len()),
            HttpRequestBody::Stream { length, .. } => write!(f, "Stream {{ length: {length:?} }}"),
        }
    }
}

/// One exchange's request.
#[derive(Debug)]
pub struct HttpRequest<'a> {
    pub method: HttpMethod,
    pub url: &'a str,
    /// Sent as they are, in order (`Host`, `Content-Length` and `Transfer-Encoding` are the client's own).
    pub headers: &'a [(String, String)],
    pub body: HttpRequestBody<'a>,
    /// Only https:// for the URL and every redirect (true unless the caller opts in to plain HTTP).
    pub https_only: bool,
    pub follow_redirects: bool,
    /// The most redirects followed (20, Ktor's): one more fails with [`HttpError::TooManyRedirects`].
    pub max_redirects: u32,
    /// The longest a connection takes to be made (its TLS handshake included).
    pub connect_timeout: Option<Duration>,
    /// No byte either way for this long: a stall (Ktor's socket timeout).
    pub socket_timeout: Option<Duration>,
    /// The whole exchange, redirects and body included (Ktor's request timeout).
    pub request_timeout: Option<Duration>,
}

impl<'a> HttpRequest<'a> {
    /// A request of `method` to `url`: no headers, no body, HTTPS only, redirects followed (20 at most), no timeouts.
    pub fn new(method: HttpMethod, url: &'a str) -> HttpRequest<'a> {
        HttpRequest {
            method,
            url,
            headers: &[],
            body: HttpRequestBody::None,
            https_only: true,
            follow_redirects: true,
            max_redirects: 20,
            connect_timeout: None,
            socket_timeout: None,
            request_timeout: None,
        }
    }

    /// A GET of `url` ([`new`](Self::new)'s defaults).
    pub fn get(url: &'a str) -> HttpRequest<'a> {
        HttpRequest::new(HttpMethod::Get, url)
    }
}

/// The HTTP version a response came in, where the client tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum HttpVersion {
    Http10,
    #[default]
    Http11,
    Http2,
    Http3,
}

impl HttpVersion {
    /// As a status line writes it (`HTTP/1.1`, `HTTP/2`): Ktor's `HttpProtocolVersion`'s text.
    pub fn as_str(self) -> &'static str {
        match self {
            HttpVersion::Http10 => "HTTP/1.0",
            HttpVersion::Http11 => "HTTP/1.1",
            HttpVersion::Http2 => "HTTP/2",
            HttpVersion::Http3 => "HTTP/3",
        }
    }
}

/// What a server answered before its body (the final answer: redirects followed are not told).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct HttpHead {
    pub status: u16,
    /// The status line's reason (empty where there is none: HTTP/2 and 3 have none, and NSURLSession gives none).
    pub reason: String,
    pub version: HttpVersion,
    /// In order, names as sent; repeated names kept.
    pub headers: Vec<(String, String)>,
    /// The body's length as `Content-Length` tells it (none: sent in chunks or until the connection closes, or a body
    /// the platform's client decoded from its `Content-Encoding`, whose length isn't the header's).
    pub content_length: Option<u64>,
    /// The URL that answered (after the redirects followed).
    pub final_url: String,
}

impl HttpHead {
    /// The first value of the header `name` (any case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// Every value of the header `name` (any case), in order.
    pub fn headers_named<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s str> + 's {
        self.headers.iter().filter(move |(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// A 2xx status.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// What takes an exchange's progress, head and body as they come (on the thread that called [`http_execute`]).
pub trait HttpExchange {
    /// The request body's bytes sent so far, of `total` where it is known.
    fn on_upload(&mut self, sent: u64, total: Option<u64>) {
        let _ = (sent, total);
    }
    /// Once, before the body; false: the body isn't wanted (the exchange ends, Ok).
    fn on_head(&mut self, head: &HttpHead) -> bool;
    /// Each part of the body; false: no more is wanted (the exchange ends, Ok).
    fn on_data(&mut self, bytes: &[u8]) -> bool;
    /// Whether to give up ([`HttpError::Cancelled`]): asked about once a second and between parts.
    fn cancelled(&self) -> bool;
}

/// Why an exchange failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    /// No client: no libcurl on this Linux, the web, a platform with none (why).
    NoClient(String),
    /// An http:// URL (or a redirect to one) with `https_only`.
    Insecure(String),
    /// A method the platform's client can't send (its name): PATCH through HttpURLConnection, a name that isn't a
    /// token.
    UnsupportedMethod(String),
    /// No connection: the name not resolved, refused, unreachable, TLS failed (what the client said).
    Connect(String),
    ConnectTimeout,
    /// Nothing either way for `socket_timeout`.
    SocketTimeout,
    /// The whole exchange took longer than `request_timeout`.
    RequestTimeout,
    TooManyRedirects,
    Cancelled,
    /// The body couldn't be sent or read to its end (the request body's reader failed, the connection dropped, the
    /// body ended before its length).
    Body(String),
    /// Anything else (not a URL, the client's own failure).
    Other(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::NoClient(why) => write!(f, "no HTTP client: {why}"),
            HttpError::Insecure(url) => write!(f, "plain HTTP is not allowed: {url}"),
            HttpError::UnsupportedMethod(method) => write!(f, "the platform's HTTP client can't send {method}"),
            HttpError::Connect(why) => write!(f, "no connection: {why}"),
            HttpError::ConnectTimeout => f.write_str("the connection timed out"),
            HttpError::SocketTimeout => f.write_str("the connection stalled (socket timeout)"),
            HttpError::RequestTimeout => f.write_str("the request timed out"),
            HttpError::TooManyRedirects => f.write_str("too many redirects"),
            HttpError::Cancelled => f.write_str("cancelled"),
            HttpError::Body(why) => write!(f, "the body: {why}"),
            HttpError::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for HttpError {}

/// Sends `request` through the platform's client and hands its answer to `exchange` as it comes: its head, then its
/// body in parts. Blocking: called on a worker. Ok once the body ended or the exchange stopped it.
///
/// Checked before anything is sent: the URL (http or https; https only unless `https_only` is false) and the method
/// (a token). Redirects (301, 302, 303, 307, 308 with a `Location`) are followed while `follow_redirects` says so,
/// as [`redirect`](self::redirect) says: each hop's scheme checked as the URL's, a 303 (and a 301 or 302 of a POST)
/// sent again as a GET without its body, a 307 or 308 with its method and body (a streamed body can't be sent twice:
/// [`HttpError::Body`]), credentials and cookies dropped where the origin changes. Not following, a redirect is the
/// answer.
pub fn http_execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    url::check(request.url, request.https_only)?;
    if !request.method.is_valid() {
        return Err(HttpError::UnsupportedMethod(request.method.as_str().to_string()));
    }
    platform_execute(request, exchange)
}

#[cfg(target_os = "linux")]
fn platform_execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    crate::linux::curl::execute(request, exchange)
}

#[cfg(windows)]
fn platform_execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    crate::windows::http::execute(request, exchange)
}

#[cfg(target_os = "macos")]
fn platform_execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    crate::macos::http::execute(request, exchange)
}

#[cfg(target_os = "android")]
fn platform_execute(request: HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError> {
    crate::android::http::execute(request, exchange)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")))]
fn platform_execute(_: HttpRequest<'_>, _: &mut dyn HttpExchange) -> Result<(), HttpError> {
    Err(HttpError::NoClient("this platform has no HTTP client in the core (the web's is kompoz-http's fetch)".into()))
}

/// Which client the platform's exchanges go through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HttpClientKind {
    /// libcurl (Linux, loaded at run time).
    Curl,
    /// WinHTTP (Windows).
    WinHttp,
    /// `NSURLSession` (macOS).
    UrlSession,
    /// Cronet's `android.net.http.HttpEngine` (Android 11 and later with SDK extension 7, every Android 14).
    HttpEngine,
    /// `java.net.HttpURLConnection` (Android without HttpEngine).
    HttpUrlConnection,
    /// None (the web, a Linux without libcurl, a platform with none).
    None,
}

/// What the platform's client can do (Kotlin syntax: `platformHttpFeatures()`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpFeatures {
    pub client: HttpClientKind,
    /// Its version, where it tells one (libcurl's `8.11.1`).
    pub version: Option<String>,
    /// PATCH can be sent (not through HttpURLConnection).
    pub patch: bool,
    pub http2: bool,
    pub http3: bool,
    /// Why there is no client (with [`HttpClientKind::None`]).
    pub unavailable: Option<String>,
}

impl HttpFeatures {
    /// A platform with no client, for `why`.
    pub fn none(why: impl Into<String>) -> HttpFeatures {
        HttpFeatures {
            client: HttpClientKind::None,
            version: None,
            patch: false,
            http2: false,
            http3: false,
            unavailable: Some(why.into()),
        }
    }
}

/// What the platform's client is and can do (its library loaded first where it is loaded at run time).
pub fn platform_http_features() -> HttpFeatures {
    #[cfg(target_os = "linux")]
    return crate::linux::curl::features();
    #[cfg(windows)]
    return crate::windows::http::features();
    #[cfg(target_os = "macos")]
    return crate::macos::http::features();
    #[cfg(target_os = "android")]
    return crate::android::http::features();
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")))]
    HttpFeatures::none("no HTTP client in the core on this platform")
}

/// What fetches an http(s) URL's body (none if it failed): the image loader's client.
pub type HttpGet = fn(&str) -> Option<Vec<u8>>;

/// The image loader's client until [`set_http_client`] says otherwise: [`platform_http_get`] where the platform has
/// a client.
#[cfg(any(target_os = "linux", windows, target_os = "macos", target_os = "android"))]
const PLATFORM_HTTP: Option<HttpGet> = Some(platform_http_get);
#[cfg(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")))]
const PLATFORM_HTTP: Option<HttpGet> = None;

static HTTP: RwLock<Option<HttpGet>> = RwLock::new(PLATFORM_HTTP);
static STOPPING: AtomicBool = AtomicBool::new(false);

/// The image loader's HTTP client from now on (the platform's own until then); none: no URL is fetched.
pub fn set_http_client(get: Option<HttpGet>) {
    *HTTP.write().unwrap_or_else(|e| e.into_inner()) = get;
}

/// The image loader's HTTP client (none: there is none in this build, or it was taken away).
pub fn http_client() -> Option<HttpGet> {
    *HTTP.read().unwrap_or_else(|e| e.into_inner())
}

/// An http(s) URL's body through the image loader's HTTP client (none: it failed, or there is no client). Any thread.
pub fn http_get(url: &str) -> Option<Vec<u8>> {
    http_client().and_then(|get| get(url))
}

/// The image loader's GET through [`http_execute`]: the body of a 2xx answer, none otherwise (why logged). Plain
/// HTTP allowed (an image's URL is the app's or its content's, as Coil's are), redirects followed, 15 seconds to
/// connect, 20 without a byte, 30 in all, given up as the app quits ([`stopping`]).
pub fn platform_http_get(url: &str) -> Option<Vec<u8>> {
    let mut request = HttpRequest::get(url);
    request.https_only = false;
    request.connect_timeout = Some(Duration::from_secs(15));
    request.socket_timeout = Some(Duration::from_secs(20));
    request.request_timeout = Some(Duration::from_secs(30));
    match http_collect(request, usize::MAX, &stopping) {
        Ok(answer) if answer.head.is_success() => Some(answer.body),
        Ok(answer) => {
            crate::system::log(&format!("kompoz: {url}: HTTP {}", answer.head.status));
            None
        }
        Err(HttpError::Cancelled) => None,
        Err(why) => {
            crate::system::log(&format!("kompoz: {url}: {why}"));
            None
        }
    }
}

/// Whether the app is quitting (what a long download checks to stop early).
pub fn stopping() -> bool {
    STOPPING.load(Ordering::Relaxed)
}

/// Whether the app is quitting from now on ([`stopping`]): the platform says so at exit (and not as an app starts
/// again in the process).
pub fn set_stopping(stopping: bool) {
    STOPPING.store(stopping, Ordering::Relaxed);
}

/// What the clients that wait for their events shares (WinHTTP, `NSURLSession`, Android's): the whole exchange's
/// deadline, and the waits a second at a time that ask about cancel.
#[cfg_attr(not(any(windows, target_os = "android", target_os = "macos")), allow(dead_code))]
pub(crate) struct Deadlines {
    pub request: Option<std::time::Instant>,
}

#[cfg_attr(not(any(windows, target_os = "android", target_os = "macos")), allow(dead_code))]
impl Deadlines {
    pub fn of(request: &HttpRequest<'_>) -> Deadlines {
        Deadlines { request: request.request_timeout.map(|t| std::time::Instant::now() + t) }
    }

    /// The whole exchange's time is up.
    pub fn expired(&self) -> bool {
        self.request.is_some_and(|d| std::time::Instant::now() >= d)
    }

    /// How long to wait for the next event: a second at most (cancel is asked about once a second), and no later
    /// than the whole exchange's end.
    pub fn tick(&self) -> Duration {
        let second = Duration::from_secs(1);
        match self.request {
            Some(d) => d.saturating_duration_since(std::time::Instant::now()).min(second),
            None => second,
        }
    }
}

#[cfg(test)]
mod tests;
