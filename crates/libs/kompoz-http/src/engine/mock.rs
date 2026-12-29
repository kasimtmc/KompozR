//! `MockEngine` (Ktor's `io.ktor.client.engine.mock`): an engine of handlers that answer requests in the test, no
//! network. Each request goes to the next handler (back to the first after the last where `reuse_handlers`); the
//! requests and the answers are kept (`request_history`, `response_history`). It follows no redirects and keeps no
//! timeouts itself: the client's `HttpRedirect` and `HttpTimeout` do, as Ktor's do over it.
//!
//! Its WebSockets (KompozR's: Ktor's mock has none) go to its WebSocket handlers in turn (as the request handlers
//! go), each a test's server end on a thread of its own ([`MockWebSocketServer`](crate::websocket::MockWebSocketServer));
//! with none, the request handlers answer the upgrade (a refusal: `respond_error(HttpStatusCode::Unauthorized, …)`).

use super::{EngineCapabilities, HttpClientEngine};
use crate::channel::ByteReadChannel;
use crate::exception::HttpException;
use crate::headers::{Headers, HeadersBuilder, HttpHeaders};
use crate::request::{HttpRequestData, LocalBoxFuture};
use crate::response::{HttpProtocolVersion, HttpResponseData};
use crate::status::HttpStatusCode;
use crate::websocket::{EngineWebSocket, WebSocketOptions};
use std::future::Future;
use std::sync::{Arc, Mutex};

/// A handler of a `MockEngine` (Ktor's `MockRequestHandler`): the request, its answer.
pub type MockRequestHandler =
    Arc<dyn Fn(HttpRequestData) -> LocalBoxFuture<'static, Result<HttpResponseData, HttpException>> + Send + Sync>;

/// A `MockEngine`'s config (Ktor's `MockEngineConfig`): its handlers, and whether they are used again after the last.
///
/// Kotlin: `MockEngineConfig`
pub struct MockEngineConfig {
    pub request_handlers: Vec<MockRequestHandler>,
    /// The WebSocket servers, each request's in turn (KompozR's).
    pub web_socket_handlers: Vec<crate::websocket::MockWebSocketHandler>,
    /// After the last handler, the first again (true, Ktor's default); else a request past them fails.
    pub reuse_handlers: bool,
}

impl Default for MockEngineConfig {
    fn default() -> Self {
        MockEngineConfig { request_handlers: Vec::new(), web_socket_handlers: Vec::new(), reuse_handlers: true }
    }
}

impl MockEngineConfig {
    /// `handler` added (Ktor's `addHandler { request -> … }`).
    pub fn add_handler<F>(&mut self, handler: impl Fn(HttpRequestData) -> F + Send + Sync + 'static)
    where
        F: Future<Output = Result<HttpResponseData, HttpException>> + 'static,
    {
        self.request_handlers.push(Arc::new(move |r| Box::pin(handler(r))));
    }

    /// `handler` added as a WebSocket's server (KompozR's): given the upgrade request and the server's end, run on
    /// a thread of its own while the session lives; as it ends, the server closes (normally, or with
    /// `INTERNAL_ERROR` and the error's text).
    pub fn add_web_socket_handler<F>(
        &mut self,
        handler: impl Fn(HttpRequestData, crate::websocket::MockWebSocketServer) -> F + Send + Sync + 'static,
    ) where
        F: Future<Output = Result<(), HttpException>> + 'static,
    {
        self.web_socket_handlers.push(Arc::new(move |r, s| Box::pin(handler(r, s))));
    }
}

/// An answer a `MockEngine` gave, as `response_history` keeps it (its body was the client's).
#[derive(Clone, Debug)]
pub struct MockResponse {
    pub status: HttpStatusCode,
    pub headers: Headers,
    pub version: HttpProtocolVersion,
}

struct MockState {
    invocations: usize,
    web_socket_invocations: usize,
    requests: Vec<HttpRequestData>,
    responses: Vec<MockResponse>,
}

/// An engine of test handlers (Ktor's `MockEngine`): `MockEngine::new(|request| async move { Ok(respond_ok("…")) })`.
/// Clones share its handlers and history: keep one to look at what was sent.
///
/// Kotlin: `MockEngine`
#[derive(Clone)]
pub struct MockEngine {
    config: Arc<MockEngineConfig>,
    state: Arc<Mutex<MockState>>,
}

impl MockEngine {
    /// An engine of the one `handler` (Ktor's `MockEngine { request -> … }`).
    pub fn new<F>(handler: impl Fn(HttpRequestData) -> F + Send + Sync + 'static) -> MockEngine
    where
        F: Future<Output = Result<HttpResponseData, HttpException>> + 'static,
    {
        let mut config = MockEngineConfig::default();
        config.add_handler(handler);
        MockEngine::of(config)
    }

    /// An engine of `config`'s handlers (Ktor's `MockEngine(config)`).
    pub fn of(config: MockEngineConfig) -> MockEngine {
        MockEngine {
            config: Arc::new(config),
            state: Arc::new(Mutex::new(MockState {
                invocations: 0,
                web_socket_invocations: 0,
                requests: Vec::new(),
                responses: Vec::new(),
            })),
        }
    }

    /// An engine configured by `block` (Ktor's `MockEngine.config { addHandler { … } }`).
    pub fn config(block: impl FnOnce(&mut MockEngineConfig)) -> MockEngine {
        let mut config = MockEngineConfig::default();
        block(&mut config);
        MockEngine::of(config)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MockState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The requests it was given (Ktor's `requestHistory`).
    pub fn request_history(&self) -> Vec<HttpRequestData> {
        self.lock().requests.clone()
    }

    /// An engine of the one WebSocket `handler` (KompozR's: `MockEngine::web_socket(|request, server| async move {
    /// … })`).
    pub fn web_socket<F>(
        handler: impl Fn(HttpRequestData, crate::websocket::MockWebSocketServer) -> F + Send + Sync + 'static,
    ) -> MockEngine
    where
        F: Future<Output = Result<(), HttpException>> + 'static,
    {
        MockEngine::config(|c| c.add_web_socket_handler(handler))
    }

    /// The answers it gave (Ktor's `responseHistory`).
    pub fn response_history(&self) -> Vec<MockResponse> {
        self.lock().responses.clone()
    }
}

impl HttpClientEngine for MockEngine {
    fn name(&self) -> String {
        "MockEngine".into()
    }

    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities { follows_redirects: false, keeps_timeouts: false }
    }

    fn execute(&self, request: HttpRequestData) -> LocalBoxFuture<'static, Result<HttpResponseData, HttpException>> {
        let handler = {
            let mut s = self.lock();
            let count = self.config.request_handlers.len();
            if s.invocations >= count {
                let url = request.url.to_string();
                return Box::pin(async move { Err(HttpException::IllegalArgument(format!("Unhandled {url}"))) });
            }
            let handler = self.config.request_handlers[s.invocations].clone();
            s.invocations += 1;
            if self.config.reuse_handlers {
                s.invocations %= count;
            }
            s.requests.push(request.clone());
            handler
        };
        let state = self.state.clone();
        let cancel = request.cancel.clone();
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(HttpException::Cancelled);
            }
            let answer = handler(request).await?;
            state.lock().unwrap_or_else(|e| e.into_inner()).responses.push(MockResponse {
                status: answer.status.clone(),
                headers: answer.headers.clone(),
                version: answer.version.clone(),
            });
            Ok(answer)
        })
    }

    fn web_socket(
        &self,
        request: HttpRequestData,
        options: WebSocketOptions,
    ) -> LocalBoxFuture<'static, Result<(HttpResponseData, EngineWebSocket), HttpException>> {
        self.web_socket_of(request, options)
    }
}

impl MockEngine {
    /// A WebSocket's upgrade: its server the next WebSocket handler's, or (none) the request handlers' answer.
    fn web_socket_of(
        &self,
        request: HttpRequestData,
        options: WebSocketOptions,
    ) -> LocalBoxFuture<'static, Result<(HttpResponseData, EngineWebSocket), HttpException>> {
        if self.config.web_socket_handlers.is_empty() {
            let answer = self.execute(request);
            return Box::pin(async move {
                let answer = answer.await?;
                if answer.status.value == 101 {
                    return Err(HttpException::IllegalArgument(
                        "MockEngine: a 101 answer and no WebSocket handler (add_web_socket_handler)".into(),
                    ));
                }
                let none = EngineWebSocket::new(|| {});
                none.finish(None);
                Ok((answer, none))
            });
        }
        let handler = {
            let mut s = self.lock();
            let count = self.config.web_socket_handlers.len();
            if s.web_socket_invocations >= count {
                let url = request.url.to_string();
                return Box::pin(async move { Err(HttpException::IllegalArgument(format!("Unhandled {url}"))) });
            }
            let handler = self.config.web_socket_handlers[s.web_socket_invocations].clone();
            s.web_socket_invocations += 1;
            if self.config.reuse_handlers {
                s.web_socket_invocations %= count;
            }
            s.requests.push(request.clone());
            handler
        };
        if request.cancel.is_cancelled() {
            return Box::pin(std::future::ready(Err(HttpException::Cancelled)));
        }
        let mut headers = HeadersBuilder::new();
        headers.append(HttpHeaders::Upgrade, "websocket");
        headers.append(HttpHeaders::Connection, "Upgrade");
        let head = HttpResponseData::new(HttpStatusCode::SwitchingProtocols, headers.build(), ByteReadChannel::empty());
        self.lock().responses.push(MockResponse {
            status: head.status.clone(),
            headers: head.headers.clone(),
            version: head.version.clone(),
        });
        let opened = crate::websocket::mock::connect(handler, request, options.max_frame_size);
        Box::pin(std::future::ready(opened.map(|socket| (head, socket))))
    }
}

/// What a mock answer's body can be: text, bytes, a channel.
pub trait MockContent {
    fn into_channel(self) -> ByteReadChannel;
}

impl MockContent for &str {
    fn into_channel(self) -> ByteReadChannel {
        ByteReadChannel::new(self.as_bytes().to_vec())
    }
}

impl MockContent for String {
    fn into_channel(self) -> ByteReadChannel {
        ByteReadChannel::new(self.into_bytes())
    }
}

impl MockContent for &[u8] {
    fn into_channel(self) -> ByteReadChannel {
        ByteReadChannel::new(self.to_vec())
    }
}

impl MockContent for Vec<u8> {
    fn into_channel(self) -> ByteReadChannel {
        ByteReadChannel::new(self)
    }
}

impl MockContent for ByteReadChannel {
    fn into_channel(self) -> ByteReadChannel {
        self
    }
}

/// An answer of `status` with `headers` and `content` (Ktor's `respond(content, status, headers)`).
pub fn respond(content: impl MockContent, status: HttpStatusCode, headers: Headers) -> HttpResponseData {
    HttpResponseData::new(status, headers, content.into_channel())
}

/// A 200 answer of `content` (Ktor's `respondOk(content)`).
pub fn respond_ok(content: impl MockContent) -> HttpResponseData {
    respond(content, HttpStatusCode::OK, Headers::empty())
}

/// An answer of `status` with `content` as its text (Ktor's `respondError(status, content)`: the status's
/// description where `content` is empty), `text/plain; charset=UTF-8`.
pub fn respond_error(status: HttpStatusCode, content: &str) -> HttpResponseData {
    let text = if content.is_empty() { status.description.to_string() } else { content.to_string() };
    let mut h = HeadersBuilder::new();
    h.append(HttpHeaders::ContentType, "text/plain; charset=UTF-8");
    respond(text, status, h.build())
}

/// A 400 answer (Ktor's `respondBadRequest()`).
pub fn respond_bad_request() -> HttpResponseData {
    respond(Vec::new(), HttpStatusCode::BadRequest, Headers::empty())
}
