//! WebSockets (Ktor's `io.ktor.client.plugins.websocket` and `io.ktor.websocket`): the [`WebSockets`] plugin and
//! its config (pings, the largest message, the content converter), the calls — [`HttpClient::web_socket`] (a block
//! given the session, closed after it), `ws`, `wss`, [`HttpClient::web_socket_session`] (the session itself) —, the
//! session ([`DefaultClientWebSocketSession`]: `incoming`, `outgoing`, `send`, `close`, `close_reason`,
//! `send_serialized`/`receive_deserialized`), [`Frame`] and [`CloseReason`], and kotlinx.serialization's converter
//! of kompoz-json ([`KotlinxWebsocketSerializationConverter`]).
//!
//! ```ignore
//! let client = HttpClient::new(|c| c.install(WebSockets, |w| {
//!     w.ping_interval_millis = Some(20_000);
//!     w.content_converter = Some(Arc::new(KotlinxWebsocketSerializationConverter::new(Json::Default)));
//! }));
//! client.web_socket("wss://echo.example.com/chat", |session| async move {
//!     session.send("hello").await?;
//!     while let Some(frame) = session.incoming.receive().await {
//!         if let Frame::Text(text) = frame { println!("{text}"); }
//!     }
//!     Ok(())
//! }).await?;
//! ```
//!
//! A WebSocket call goes through the client's pipeline as its other requests do (`DefaultRequest`, `UserAgent`,
//! cookies, `Auth`'s headers, `Logging`), then its engine connects: the platform's own WebSocket client natively
//! (the core's `ws_connect`: libcurl's WebSocket API or KompozR's framing over libcurl's connection on Linux, WinHTTP's
//! WebSocket, `NSURLSessionWebSocketTask`, KompozR's framing over an `SSLSocket` on Android), the browser's
//! `WebSocket` on the web, a test's handler with `MockEngine`. `wss://` only unless the client sets
//! `allow_insecure_http` (an `https://` URL is taken as `wss://`, `http://` as `ws://`). The connection keeps the
//! pings, answers the server's, and keeps the close handshake; messages come whole. The connect timeout is
//! `HttpTimeout`'s; its request and socket timeouts don't apply to a WebSocket (Ktor's rule).
//!
//! On the web the browser's `WebSocket` sends no headers of the request but its subprotocols
//! (`Sec-WebSocket-Protocol`), keeps its pings itself (`ping_interval_millis` has no effect there), can't be made to
//! wait (what it receives is buffered whole), and closes only with 1000 or a code of 3000–4999 (another is sent as
//! 1000).

pub mod converter;
pub mod engine;
pub mod frame;
pub mod mock;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod platform;
mod session;
#[cfg(target_family = "wasm")]
pub(crate) mod web;

pub use converter::{KotlinxWebsocketSerializationConverter, WebsocketContentConverter};
pub use engine::{CloseReasonCell, EngineWebSocket, FRAME_CHANNEL_CAPACITY, WebSocketOptions};
pub use frame::{CloseReason, CloseReasonCodes, Frame, FrameType};
pub use mock::{MockWebSocketHandler, MockWebSocketServer};
pub use session::DefaultClientWebSocketSession;

use crate::attributes::AttributeKey;
use crate::client::HttpClient;
use crate::exception::HttpException;
use crate::method::HttpMethod;
use crate::plugin::{HttpClientPlugin, PluginInstaller};
use crate::plugins::timeout::HttpTimeoutConfig;
use crate::request::{HttpRequestBuilder, LocalBoxFuture, UrlArg};
use crate::url::URLProtocol;
use std::fmt;
use std::future::{Future, IntoFuture};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a ping's pong is waited for, in milliseconds (Ktor's `timeoutMillis`, 15 seconds).
pub const TIMEOUT_MILLIS: u64 = 15_000;

/// The `WebSockets` plugin's config (Ktor's `WebSockets.Config`).
///
/// Kotlin: `WebSockets.Config`
#[derive(Clone)]
pub struct WebSocketsConfig {
    /// A ping sent this often, none for none (Ktor's `pingIntervalMillis`; none, its `PINGER_DISABLED`). A pong
    /// not come within 15 seconds closes the session (`INTERNAL_ERROR`, "Ping timeout").
    pub ping_interval_millis: Option<u64>,
    /// The largest message taken, in bytes: a larger one closes the session (`TOO_BIG`) (Ktor's `maxFrameSize`;
    /// `Int.MAX_VALUE`).
    pub max_frame_size: u64,
    /// What `send_serialized` and `receive_deserialized` convert with (Ktor's `contentConverter`; none).
    pub content_converter: Option<Arc<dyn WebsocketContentConverter>>,
}

impl Default for WebSocketsConfig {
    fn default() -> WebSocketsConfig {
        WebSocketsConfig { ping_interval_millis: None, max_frame_size: i32::MAX as u64, content_converter: None }
    }
}

impl fmt::Debug for WebSocketsConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebSocketsConfig")
            .field("ping_interval_millis", &self.ping_interval_millis)
            .field("max_frame_size", &self.max_frame_size)
            .field("content_converter", &self.content_converter.is_some())
            .finish()
    }
}

impl WebSocketsConfig {
    /// The ping interval set, none (or 0) for none (Ktor's `pingIntervalMillis = 20_000`; its `PINGER_DISABLED`,
    /// 0).
    pub fn set_ping_interval_millis(&mut self, millis: Option<u64>) {
        self.ping_interval_millis = millis.filter(|&m| m > 0);
    }

    /// The largest message taken set (Ktor's `maxFrameSize = …`).
    pub fn set_max_frame_size(&mut self, bytes: u64) {
        self.max_frame_size = bytes;
    }

    /// What `send_serialized` and `receive_deserialized` convert with set (Ktor's `contentConverter =
    /// KotlinxWebsocketSerializationConverter(Json)`).
    pub fn set_content_converter<C: WebsocketContentConverter>(&mut self, converter: Option<C>) {
        self.content_converter = converter.map(|c| Arc::new(c) as Arc<dyn WebsocketContentConverter>);
    }

    /// What a connection is asked for.
    fn options(&self) -> WebSocketOptions {
        WebSocketOptions {
            max_frame_size: self.max_frame_size,
            ping_interval: self.ping_interval_millis.filter(|&m| m > 0).map(Duration::from_millis),
            pong_timeout: Duration::from_millis(TIMEOUT_MILLIS),
        }
    }
}

/// The WebSockets plugin (Ktor's `WebSockets`): installed, the client's `web_socket` calls connect.
///
/// Kotlin: `WebSockets`
#[derive(Clone, Copy, Debug)]
pub struct WebSockets;

impl HttpClientPlugin for WebSockets {
    type Config = WebSocketsConfig;
    type Plugin = WebSocketsConfig;
    const KEY: &'static str = "Websocket";

    fn prepare(&self, config: WebSocketsConfig) -> WebSocketsConfig {
        config
    }

    fn install(_: Arc<WebSocketsConfig>, _: &mut PluginInstaller<'_>) {
        // (its calls mark their requests: the client hands them to the engine's WebSocket)
    }
}

/// A WebSocket call, as its request carries it to the engine: what the connection is asked for, and where the
/// engine leaves the open WebSocket.
pub(crate) struct WebSocketCall {
    pub options: WebSocketOptions,
    pub socket: Mutex<Option<EngineWebSocket>>,
}

impl Drop for WebSocketCall {
    /// (a WebSocket the call never took — its future dropped as the pipeline ran on —: given up)
    fn drop(&mut self) {
        if let Some(s) = self.socket.get_mut().unwrap_or_else(|e| e.into_inner()).take() {
            s.abort();
        }
    }
}

/// A request's WebSocket call (Ktor's `WebSocketCapability`).
pub(crate) const WEB_SOCKET: AttributeKey<Arc<WebSocketCall>> = AttributeKey::new("WebSocketCapability");

/// The session of `builder`'s WebSocket, connected by `client`'s engine.
async fn open(
    client: HttpClient,
    mut builder: HttpRequestBuilder,
) -> Result<DefaultClientWebSocketSession, HttpException> {
    let Some(plugin) = client.plugin_of::<WebSockets>() else {
        return Err(HttpException::IllegalState(
            "Plugin WebSockets is not installed. Consider using `install(WebSockets)` in client config first.".into(),
        ));
    };
    let call = Arc::new(WebSocketCall { options: plugin.options(), socket: Mutex::new(None) });
    builder.method = HttpMethod::Get;
    builder.attributes.put(WEB_SOCKET, call.clone());
    let response = client.execute(builder, false).await;
    let socket = call.socket.lock().unwrap_or_else(|e| e.into_inner()).take();
    let response = match response {
        Ok(r) => r,
        Err(e) => {
            // (opened, then failed in the pipeline: given up)
            if let Some(s) = socket {
                s.abort();
            }
            return Err(e);
        }
    };
    if response.status.value != 101 {
        response.cancel_body();
        if let Some(s) = socket {
            s.abort();
        }
        return Err(HttpException::WebSocket(format!(
            "Handshake exception, expected status code 101 but was {}",
            response.status.value
        )));
    }
    let Some(socket) = socket else {
        return Err(HttpException::WebSocket("Handshake exception: the engine gave no WebSocket".into()));
    };
    Ok(DefaultClientWebSocketSession::new(
        socket,
        response,
        plugin.content_converter.clone(),
        plugin.ping_interval_millis.filter(|&m| m > 0),
        plugin.max_frame_size,
    ))
}

/// `block` given the session of `builder`'s WebSocket, the session closed after it (normally, where it didn't
/// close).
async fn run<R, Fut>(
    client: HttpClient,
    builder: HttpRequestBuilder,
    block: impl FnOnce(DefaultClientWebSocketSession) -> Fut,
) -> Result<R, HttpException>
where
    Fut: Future<Output = Result<R, HttpException>>,
{
    let session = open(client, builder).await?;
    let result = block(session.clone()).await;
    let _ = session.close(CloseReason::default()).await;
    result
}

impl HttpClient {
    /// A WebSocket to `url` (`wss://…`, or a path of `DefaultRequest`'s), `block` given its session, the session
    /// closed after it (Ktor's `webSocket(urlString) { … }`). The `WebSockets` plugin must be installed.
    ///
    /// Kotlin: `webSocket(urlString: String, block: suspend DefaultClientWebSocketSession.() -> Unit)`
    pub async fn web_socket<R, Fut>(
        &self,
        url: impl UrlArg,
        block: impl FnOnce(DefaultClientWebSocketSession) -> Fut,
    ) -> Result<R, HttpException>
    where
        Fut: Future<Output = Result<R, HttpException>>,
    {
        run(self.clone(), self.get(url), block).await
    }

    /// The same, its request changed by `request` first — a header, a subprotocol offered as
    /// `Sec-WebSocket-Protocol`, a parameter (Ktor's `webSocket(urlString, request = { … }) { … }`).
    ///
    /// Kotlin: `webSocket(urlString: String, request: HttpRequestBuilder.() -> Unit, block: suspend DefaultClientWebSocketSession.() -> Unit)`
    pub async fn web_socket_with<R, Fut>(
        &self,
        url: impl UrlArg,
        request: impl FnOnce(&mut HttpRequestBuilder),
        block: impl FnOnce(DefaultClientWebSocketSession) -> Fut,
    ) -> Result<R, HttpException>
    where
        Fut: Future<Output = Result<R, HttpException>>,
    {
        let mut builder = self.get(url);
        request(&mut builder);
        run(self.clone(), builder, block).await
    }

    /// [`web_socket`](Self::web_socket) (Ktor's `ws(urlString) { … }`).
    ///
    /// Kotlin: `ws(urlString: String, block: suspend DefaultClientWebSocketSession.() -> Unit)`
    pub async fn ws<R, Fut>(
        &self,
        url: impl UrlArg,
        block: impl FnOnce(DefaultClientWebSocketSession) -> Fut,
    ) -> Result<R, HttpException>
    where
        Fut: Future<Output = Result<R, HttpException>>,
    {
        self.web_socket(url, block).await
    }

    /// A WebSocket to `url` over TLS whatever its scheme (`wss://` and its port; Ktor's `wss(urlString) { … }`).
    ///
    /// Kotlin: `wss(urlString: String, block: suspend DefaultClientWebSocketSession.() -> Unit)`
    pub async fn wss<R, Fut>(
        &self,
        url: impl UrlArg,
        block: impl FnOnce(DefaultClientWebSocketSession) -> Fut,
    ) -> Result<R, HttpException>
    where
        Fut: Future<Output = Result<R, HttpException>>,
    {
        self.web_socket_with(
            url,
            |r| {
                r.url.protocol = Some(URLProtocol::WSS);
                r.url.port = None;
            },
            block,
        )
        .await
    }

    /// A WebSocket's session to `url` (Ktor's `webSocketSession(urlString) { … }`): its request's builder methods
    /// chain, and awaited it connects. Close the session when done with it (`close`), or it closes normally as
    /// the last of its clones goes.
    pub fn web_socket_session(&self, url: impl UrlArg) -> WebSocketSessionBuilder {
        WebSocketSessionBuilder { builder: self.get(url) }
    }
}

/// A WebSocket's session being asked for (`client.web_socket_session(url)`): its request's methods (Ktor's block),
/// then awaited, the session.
#[derive(Debug)]
pub struct WebSocketSessionBuilder {
    builder: HttpRequestBuilder,
}

impl WebSocketSessionBuilder {
    /// The Kotlin block: `block` changes its request (Ktor's `webSocketSession(url) { … }`).
    pub fn apply(mut self, block: impl FnOnce(&mut HttpRequestBuilder)) -> WebSocketSessionBuilder {
        block(&mut self.builder);
        self
    }

    /// [`HttpRequestBuilder::header`] (a subprotocol: `Sec-WebSocket-Protocol`).
    pub fn header(mut self, name: &str, value: impl fmt::Display) -> WebSocketSessionBuilder {
        self.builder.header(name, value);
        self
    }

    /// [`HttpRequestBuilder::parameter`].
    pub fn parameter(mut self, name: &str, value: impl fmt::Display) -> WebSocketSessionBuilder {
        self.builder.parameter(name, value);
        self
    }

    /// [`HttpRequestBuilder::bearer_auth`].
    pub fn bearer_auth(mut self, token: &str) -> WebSocketSessionBuilder {
        self.builder.bearer_auth(token);
        self
    }

    /// [`HttpRequestBuilder::basic_auth`].
    pub fn basic_auth(mut self, username: &str, password: &str) -> WebSocketSessionBuilder {
        self.builder.basic_auth(username, password);
        self
    }

    /// [`HttpRequestBuilder::user_agent`].
    pub fn user_agent(mut self, agent: &str) -> WebSocketSessionBuilder {
        self.builder.user_agent(agent);
        self
    }

    /// [`HttpRequestBuilder::timeout`] (its connect timeout: the rest don't apply to a WebSocket).
    pub fn timeout(mut self, block: impl FnOnce(&mut HttpTimeoutConfig)) -> WebSocketSessionBuilder {
        self.builder.timeout(block);
        self
    }

    /// Its request.
    pub fn request(&self) -> &HttpRequestBuilder {
        &self.builder
    }
}

/// Awaited, it connects: in Kotlin syntax a call giving one is Ktor's suspending one, awaited where it is made
/// (`client.webSocketSession(url)` a `DefaultClientWebSocketSession`; the Kotlin index's `into-future` record).
///
/// Kotlin: `suspend`
impl IntoFuture for WebSocketSessionBuilder {
    type Output = Result<DefaultClientWebSocketSession, HttpException>;
    type IntoFuture = LocalBoxFuture<'static, Self::Output>;

    /// Connected: the session.
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let client = self
                .builder
                .client
                .clone()
                .ok_or_else(|| HttpException::IllegalArgument("a WebSocket's request of no client's".into()))?;
            open(client, self.builder).await
        })
    }
}
