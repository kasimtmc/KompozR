//! The core's WebSockets: one connection call ([`ws_connect`]) over each platform's own WebSocket client, and
//! RFC 6455's framing and handshake done by KompozR where a platform has none — libcurl's WebSocket API on Linux
//! (`curl_ws_recv`/`curl_ws_send`, libcurl 7.86 on, on by default from 8.11) and, where libcurl has none, KompozR's
//! framing ([`frame`], [`handshake`]) over libcurl's own raw connection (its TLS, proxies and certificates kept);
//! WinHTTP's WebSocket on Windows; `NSURLSessionWebSocketTask` on macOS; KompozR's framing over an `SSLSocket` on
//! Android (KompozWebSocket, Kotlin: the system's trust store and host name check, an HTTP proxy through `CONNECT`).
//! None on the web (its `WebSocket` is kompoz-http's).
//!
//! A connection ([`WsConnection`]) sends whole messages from any thread ([`send`](WsConnection::send)), gives the
//! next one to the thread that waits for it ([`receive`](WsConnection::receive): blocking, a worker's), closes with
//! a code and a reason ([`close`](WsConnection::close): the server's close comes to `receive`), and is given up at
//! once from any thread ([`abort`](WsConnection::abort)). Pings and pongs are the connection's own: a ping is
//! answered as it comes, and with [`WsRequest::ping_interval`] one is sent that often while `receive` waits, the
//! connection failing ([`WsError::PongTimeout`]) when no pong came within [`WsRequest::pong_timeout`]. Only `wss://`
//! unless the request allows `ws://`; no redirect is followed; no extension (per-message deflate) is offered (but on
//! macOS `NSURLSessionWebSocketTask`'s own, which it runs itself where a server takes it).

pub mod frame;
#[cfg_attr(not(any(target_os = "linux", target_os = "android", test)), allow(dead_code))]
pub(crate) mod framed;
pub mod handshake;

use crate::http::url::Url;
use crate::http::{HttpError, HttpHead};
use std::time::{Duration, Instant};

/// A connection's request: its URL, the app's headers, what is allowed, its limits and pings.
#[derive(Clone, Debug)]
pub struct WsRequest<'a> {
    /// `wss://` (or `ws://` without `https_only`); `https://` and `http://` are taken as them (as browsers take them).
    pub url: &'a str,
    /// Sent with the upgrade request, in order (a subprotocol offered as `Sec-WebSocket-Protocol`); the handshake's
    /// own (`Host`, `Upgrade`, `Connection`, `Sec-WebSocket-Key`, `-Version`, `-Extensions`) are refused.
    pub headers: &'a [(String, String)],
    /// Only `wss://` (true unless the caller opts in to plain `ws://`).
    pub https_only: bool,
    /// The longest the connection and its handshake take (none: as long as the platform's client lets them).
    pub connect_timeout: Option<Duration>,
    /// The largest message taken (a larger one fails the connection with 1009; Ktor's `maxFrameSize`, by message).
    pub max_message_size: usize,
    /// A ping sent this often while [`WsConnection::receive`] waits (none: no ping; Ktor's `pingInterval`). WinHTTP
    /// sends its own keep-alive instead, 15 seconds apart at the least.
    pub ping_interval: Option<Duration>,
    /// How long a ping's pong is waited for (15 seconds, Ktor's `timeoutMillis`).
    pub pong_timeout: Duration,
}

impl<'a> WsRequest<'a> {
    /// A connection to `url`: no headers, `wss://` only, no connect timeout, no size limit, no pings.
    pub fn new(url: &'a str) -> WsRequest<'a> {
        WsRequest {
            url,
            headers: &[],
            https_only: true,
            connect_timeout: None,
            max_message_size: usize::MAX,
            ping_interval: None,
            pong_timeout: Duration::from_secs(15),
        }
    }
}

/// A whole message (its fragments put together).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
}

/// A close frame's code and reason (Ktor's `CloseReason`): no code where the frame had none (1005).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct WsClose {
    pub code: Option<u16>,
    pub reason: String,
}

/// What [`WsConnection::receive`] gives.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WsEvent {
    Message(WsMessage),
    /// The server's close frame (in answer to [`WsConnection::close`], or of its own, answered): the connection is
    /// over.
    Closed(WsClose),
}

/// Which client a connection goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WsClientKind {
    /// libcurl's WebSocket API (Linux).
    Curl,
    /// KompozR's framing over libcurl's raw connection (Linux: a libcurl without the WebSocket API).
    CurlRaw,
    /// WinHTTP's WebSocket (Windows).
    WinHttp,
    /// `NSURLSessionWebSocketTask` (macOS).
    UrlSession,
    /// KompozR's framing over an `SSLSocket` or a `Socket` (Android).
    AndroidSocket,
}

/// Why a connection failed or ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsError {
    /// No client: no libcurl on this Linux, the web, KompozWebSocket not there (why).
    NoClient(String),
    /// A `ws://` URL with `https_only`.
    Insecure(String),
    /// No connection: the name not resolved, refused, unreachable, TLS failed (what the client said).
    Connect(String),
    /// The connection and its handshake took longer than `connect_timeout`.
    ConnectTimeout,
    /// Given up: the connect call's `cancelled`, or [`WsConnection::abort`].
    Cancelled,
    /// The server didn't take the upgrade: its answer's status (0 where none came) and what was wrong.
    Handshake { status: u16, why: String },
    /// The server broke RFC 6455 (the connection failed with 1002, or 1007 for a text that isn't UTF-8).
    Protocol(String),
    /// A message over `max_message_size` (the connection failed with 1009).
    TooBig(usize),
    /// No pong came within `pong_timeout` of a ping (the connection failed with 1011, as Ktor's does).
    PongTimeout,
    /// The connection ended without a close frame (1006: dropped, reset; what was seen).
    Lost(String),
    /// The connection is over (its close came, it was closed or given up): nothing more is sent or received.
    Closed,
    /// Anything else (not a URL, a header refused, the client's own failure).
    Other(String),
}

impl std::fmt::Display for WsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WsError::NoClient(why) => write!(f, "no WebSocket client: {why}"),
            WsError::Insecure(url) => write!(f, "plain ws:// is not allowed: {url}"),
            WsError::Connect(why) => write!(f, "no connection: {why}"),
            WsError::ConnectTimeout => f.write_str("the connection timed out"),
            WsError::Cancelled => f.write_str("cancelled"),
            WsError::Handshake { status: 0, why } => write!(f, "the WebSocket handshake failed: {why}"),
            WsError::Handshake { status, why } => write!(f, "the WebSocket handshake failed (HTTP {status}): {why}"),
            WsError::Protocol(why) => write!(f, "the WebSocket protocol was broken: {why}"),
            WsError::TooBig(limit) => write!(f, "a WebSocket message over {limit} bytes"),
            WsError::PongTimeout => f.write_str("no pong came in time (ping timeout)"),
            WsError::Lost(why) => write!(f, "the WebSocket connection was lost: {why}"),
            WsError::Closed => f.write_str("the WebSocket connection is closed"),
            WsError::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for WsError {}

impl From<HttpError> for WsError {
    fn from(e: HttpError) -> WsError {
        match e {
            HttpError::NoClient(why) => WsError::NoClient(why),
            HttpError::Insecure(url) => WsError::Insecure(url),
            HttpError::Connect(why) => WsError::Connect(why),
            HttpError::ConnectTimeout | HttpError::RequestTimeout => WsError::ConnectTimeout,
            HttpError::Cancelled => WsError::Cancelled,
            HttpError::SocketTimeout => WsError::Lost("the connection stalled".into()),
            HttpError::Body(why) => WsError::Lost(why),
            HttpError::TooManyRedirects => WsError::Other("too many redirects".into()),
            HttpError::UnsupportedMethod(m) => WsError::Other(format!("the method {m} can't be sent")),
            HttpError::Other(why) => WsError::Other(why),
        }
    }
}

/// What each platform's connection does ([`WsConnection`]'s, which checks what is asked first).
pub(crate) trait Transport: Send + Sync {
    fn send(&self, message: &WsMessage) -> Result<(), WsError>;
    fn receive(&self) -> Result<WsEvent, WsError>;
    /// Sends the close frame (its code valid, its reason short: checked); once (again: nothing).
    fn close(&self, code: u16, reason: &str) -> Result<(), WsError>;
    fn abort(&self);
}

/// An open WebSocket connection: `Send` and `Sync` — messages sent from any thread, received by one at a time.
/// Given up when dropped (no close frame: [`close`](Self::close) first for a clean end).
pub struct WsConnection {
    transport: Box<dyn Transport>,
    head: HttpHead,
    protocol: Option<String>,
    client: WsClientKind,
}

impl std::fmt::Debug for WsConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WsConnection")
            .field("client", &self.client)
            .field("protocol", &self.protocol)
            .field("url", &self.head.final_url)
            .finish()
    }
}

impl WsConnection {
    // (the web has no core WebSocket client: the browser's WebSocket is kompoz-http's own)
    #[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")), allow(dead_code))]
    pub(crate) fn new(
        transport: Box<dyn Transport>,
        head: HttpHead,
        protocol: Option<String>,
        client: WsClientKind,
    ) -> WsConnection {
        WsConnection { transport, head, protocol, client }
    }

    /// The server's 101 answer: its headers (on macOS what `NSURLSession` tells of them).
    pub fn head(&self) -> &HttpHead {
        &self.head
    }

    /// The subprotocol the server chose (of those offered), if it chose one.
    pub fn protocol(&self) -> Option<&str> {
        self.protocol.as_deref()
    }

    /// Which client the connection goes through.
    pub fn client(&self) -> WsClientKind {
        self.client
    }

    /// Sends `message` whole (one frame), from any thread; waits while the connection takes it. After
    /// [`close`](Self::close), or once the connection is over: [`WsError::Closed`].
    pub fn send(&self, message: &WsMessage) -> Result<(), WsError> {
        self.transport.send(message)
    }

    /// The next message, or the server's close (then the connection is over and anything more is
    /// [`WsError::Closed`]); blocking: one thread waits at a time (a worker's). Pings are answered and sent here.
    pub fn receive(&self) -> Result<WsEvent, WsError> {
        self.transport.receive()
    }

    /// Starts the close handshake: the close frame with `code` (1000, 1001–1003, 1007–1014 or 3000–4999) and
    /// `reason` (123 bytes at most) sent; the server's comes to [`receive`](Self::receive). Again: nothing.
    pub fn close(&self, code: u16, reason: &str) -> Result<(), WsError> {
        if !frame::is_valid_close_code(code) {
            return Err(WsError::Other(format!("{code} isn't a close code that can be sent")));
        }
        if reason.len() > frame::MAX_CLOSE_REASON {
            return Err(WsError::Other(format!("a close reason over {} bytes", frame::MAX_CLOSE_REASON)));
        }
        self.transport.close(code, reason)
    }

    /// Gives the connection up at once, from any thread: a `receive` waiting ends ([`WsError::Cancelled`]), no
    /// close frame is sent.
    pub fn abort(&self) {
        self.transport.abort();
    }
}

impl Drop for WsConnection {
    fn drop(&mut self) {
        self.transport.abort();
    }
}

/// Opens a WebSocket connection to `request.url` through the platform's client: connected, upgraded and checked
/// (the server's accept, its subprotocol one of those offered, no extension). Blocking: called on a worker;
/// `cancelled` is asked about about once a second meanwhile ([`WsError::Cancelled`]).
pub fn ws_connect(request: WsRequest<'_>, cancelled: &dyn Fn() -> bool) -> Result<WsConnection, WsError> {
    let url = check_url(request.url, request.https_only)?;
    handshake::check_headers(request.headers)?;
    platform_connect(&request, &url, cancelled)
}

/// `url` checked before anything is sent and taken as ws or wss: an absolute ws, wss, http or https URL with a
/// host, wss when `https_only`; its fragment dropped (§3).
pub fn check_url(url: &str, https_only: bool) -> Result<Url, WsError> {
    let mut parsed = Url::parse(url).ok_or_else(|| WsError::Other(format!("not a WebSocket URL: {url}")))?;
    parsed.scheme = match parsed.scheme.as_str() {
        "wss" | "https" => "wss".into(),
        "ws" | "http" if https_only => return Err(WsError::Insecure(url.to_string())),
        "ws" | "http" => "ws".into(),
        other => return Err(WsError::Other(format!("not a WebSocket URL (its scheme is {other}): {url}"))),
    };
    parsed.fragment = None;
    parsed.userinfo = None;
    Ok(parsed)
}

#[cfg(target_os = "linux")]
fn platform_connect(request: &WsRequest<'_>, url: &Url, cancelled: &dyn Fn() -> bool) -> Result<WsConnection, WsError> {
    crate::linux::curl::ws_connect(request, url, cancelled)
}

#[cfg(windows)]
fn platform_connect(request: &WsRequest<'_>, url: &Url, cancelled: &dyn Fn() -> bool) -> Result<WsConnection, WsError> {
    crate::windows::websocket::connect(request, url, cancelled)
}

#[cfg(target_os = "macos")]
fn platform_connect(request: &WsRequest<'_>, url: &Url, cancelled: &dyn Fn() -> bool) -> Result<WsConnection, WsError> {
    crate::macos::websocket::connect(request, url, cancelled)
}

#[cfg(target_os = "android")]
fn platform_connect(request: &WsRequest<'_>, url: &Url, cancelled: &dyn Fn() -> bool) -> Result<WsConnection, WsError> {
    crate::android::websocket::connect(request, url, cancelled)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")))]
fn platform_connect(_: &WsRequest<'_>, _: &Url, _: &dyn Fn() -> bool) -> Result<WsConnection, WsError> {
    Err(WsError::NoClient("this platform has no WebSocket client in the core (the web's is kompoz-http's)".into()))
}

/// The most a wait for something to come lasts before what the connection keeps time for (pings, the close's
/// answer, being given up) is looked at again.
pub(crate) const TICK: Duration = Duration::from_secs(1);
/// How long the server's answer to a close frame is waited for before the connection is let go.
pub(crate) const CLOSE_WAIT: Duration = Duration::from_secs(10);

/// A connection's pings: when the next is due, and the pong waited for.
#[derive(Debug)]
pub(crate) struct Pings {
    interval: Option<Duration>,
    timeout: Duration,
    next: Option<Instant>,
    /// When the ping whose pong is waited for went.
    waiting: Option<Instant>,
    sent: u64,
}

/// What a connection's pings ask for now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PingDue {
    Nothing,
    /// Send a ping with this payload.
    Send(Vec<u8>),
    /// No pong came in time.
    TimedOut,
}

#[cfg_attr(windows, allow(dead_code))]
impl Pings {
    pub fn of(request: &WsRequest<'_>) -> Pings {
        let interval = request.ping_interval.filter(|i| !i.is_zero());
        Pings {
            interval,
            timeout: request.pong_timeout,
            next: interval.map(|i| Instant::now() + i),
            waiting: None,
            sent: 0,
        }
    }

    /// What is due at `now`.
    pub fn due(&mut self, now: Instant) -> PingDue {
        if let Some(sent) = self.waiting
            && now.duration_since(sent) >= self.timeout
        {
            return PingDue::TimedOut;
        }
        match (self.interval, self.next) {
            (Some(interval), Some(next)) if now >= next && self.waiting.is_none() => {
                self.next = Some(now + interval);
                self.waiting = Some(now);
                self.sent += 1;
                PingDue::Send(format!("kompoz {}", self.sent).into_bytes())
            }
            _ => PingDue::Nothing,
        }
    }

    /// A pong came.
    pub fn pong(&mut self) {
        self.waiting = None;
    }

    /// How long to wait at `now` before something is due ([`TICK`] at most).
    pub fn wait(&self, now: Instant) -> Duration {
        let mut wait = TICK;
        if let Some(next) = self.next.filter(|_| self.waiting.is_none()) {
            wait = wait.min(next.saturating_duration_since(now));
        }
        if let Some(sent) = self.waiting {
            wait = wait.min((sent + self.timeout).saturating_duration_since(now));
        }
        wait
    }
}

/// A connect's clock: its deadline, and the waits a second at a time that ask about cancel.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ConnectClock {
    pub deadline: Option<Instant>,
}

#[cfg_attr(not(any(target_os = "linux", target_os = "android", windows, target_os = "macos")), allow(dead_code))]
impl ConnectClock {
    pub fn of(request: &WsRequest<'_>) -> ConnectClock {
        ConnectClock { deadline: request.connect_timeout.map(|t| Instant::now() + t) }
    }

    /// Why the connect stops now, if it does.
    pub fn check(&self, cancelled: &dyn Fn() -> bool) -> Result<(), WsError> {
        if cancelled() {
            return Err(WsError::Cancelled);
        }
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(WsError::ConnectTimeout);
        }
        Ok(())
    }

    /// How long to wait for the next thing (a second at most, never past the deadline).
    pub fn tick(&self) -> Duration {
        match self.deadline {
            Some(d) => d.saturating_duration_since(Instant::now()).min(TICK),
            None => TICK,
        }
    }
}

#[cfg(test)]
mod tests;
