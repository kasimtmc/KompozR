//! Engines: what does a client's exchanges (Ktor's `HttpClientEngine`). The platform's engine — the core HTTP
//! layer's client natively (libcurl, WinHTTP, NSURLSession, HttpEngine or HttpURLConnection), `fetch` on the web —,
//! and [`MockEngine`] for tests. An engine of the app's own implements the trait.

pub mod mock;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod platform;

use crate::exception::HttpException;
use crate::request::{HttpRequestData, LocalBoxFuture};
use crate::response::HttpResponseData;
use crate::websocket::{EngineWebSocket, WebSocketOptions};
use std::sync::Arc;

pub use crate::websocket::{MockWebSocketHandler, MockWebSocketServer};
pub use mock::{
    MockContent, MockEngine, MockEngineConfig, MockRequestHandler, MockResponse, respond, respond_bad_request,
    respond_error, respond_ok,
};

/// What an engine does itself, the rest the client does (Ktor's engine capabilities).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EngineCapabilities {
    /// It follows redirects as [`HttpRequestData::follow_redirects`] asks (the core layer's, `fetch`'s); else the
    /// client's `HttpRedirect` sends each hop.
    pub follows_redirects: bool,
    /// It keeps the request timeout ([`HttpRequestData::request_timeout`]) itself; else the client gives up after it.
    pub keeps_timeouts: bool,
}

/// An engine (Ktor's `HttpClientEngine`): it sends a request and answers with the head and the body as it comes.
/// Its futures are awaited where the call is made; a blocking exchange runs on a thread of its own. It checks
/// [`HttpRequestData::cancel`] and gives up as it is set.
///
/// Kotlin: `HttpClientEngine`
pub trait HttpClientEngine: Send + Sync + 'static {
    /// Its name (`"platform (libcurl)"`, `"MockEngine"`).
    fn name(&self) -> String;

    /// What it does itself.
    fn capabilities(&self) -> EngineCapabilities;

    /// `request` sent: the answer's head and its body as it comes (Ktor's `execute`).
    fn execute(&self, request: HttpRequestData) -> LocalBoxFuture<'static, Result<HttpResponseData, HttpException>>;

    /// `request` connected as a WebSocket (Ktor's `WebSocketCapability`): the server's 101 answer and the open
    /// WebSocket, its frames moved by the engine; as `options` say. An engine without WebSockets fails (Ktor's
    /// `IllegalArgumentException`: the default).
    fn web_socket(
        &self,
        request: HttpRequestData,
        options: WebSocketOptions,
    ) -> LocalBoxFuture<'static, Result<(HttpResponseData, EngineWebSocket), HttpException>> {
        let _ = (request, options);
        Box::pin(std::future::ready(Err(HttpException::IllegalArgument(
            "Engine doesn't support WebSocketCapability".into(),
        ))))
    }

    /// Closed with its client (Ktor's `close`).
    fn close(&self) {}
}

/// The platform's engine: the core HTTP layer's client natively, `fetch` on the web.
pub(crate) fn platform_engine() -> Arc<dyn HttpClientEngine> {
    #[cfg(not(target_family = "wasm"))]
    {
        Arc::new(platform::PlatformEngine)
    }
    #[cfg(target_family = "wasm")]
    {
        Arc::new(crate::web::FetchEngine)
    }
}
