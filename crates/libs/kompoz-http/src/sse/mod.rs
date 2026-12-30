//! Server-sent events (Ktor's `io.ktor.client.plugins.sse`): the [`SSE`] plugin, a stream's session, its events.
//!
//! ```ignore
//! use kompoz_http::prelude::*;
//!
//! let client = HttpClient::new(|c| c.install(SSE, |s| {
//!     s.show_comment_events();
//!     s.reconnection_time = Duration::from_secs(3);
//!     s.max_reconnection_attempts = 5;
//! }));
//! client.sse("https://example.com/events", |session| async move {
//!     let mut incoming = session.incoming();
//!     while let Some(event) = incoming.next().await {
//!         println!("{:?}: {:?}", event.event, event.data);
//!     }
//!     Ok(())
//! }).await?;
//! let session = client.sse_session("https://example.com/events").bearer_auth(&token).await?;
//! ```
//!
//! - **No client of its own**: a stream is a GET (the request block may change it) sent with `Accept:
//!   text/event-stream` and `Cache-Control: no-store`, its answer's body read as it comes (the streamed body every
//!   engine gives: the platform's, the web's `fetch`, `MockEngine`). An answer other than a 200 of
//!   `text/event-stream` (a 204 among them) fails with Ktor's `SSEClientException`
//!   ([`HttpException::SseClient`]). `HttpTimeout`'s request and socket timeouts aren't applied to a stream (Ktor's
//!   aren't: it is open-ended, and may be quiet for long), its connect timeout is; a timeout the request block sets
//!   is.
//! - **The parser** follows the WHATWG HTML standard's event-stream rules (the `parser` module): `data`, `event`,
//!   `id` and `retry`, comments, CR, LF and CRLF line ends, a BOM, events split across reads.
//! - **Reconnection**: a connection that ends or drops is made again after the reconnection time (the server's
//!   `retry`, else the config's `reconnection_time`) with `Last-Event-ID` (the stream's last event ID, where it has
//!   one), at most `max_reconnection_attempts` times in a row without an event between (Ktor's default 0: none). A
//!   reconnection's failure to connect counts as an attempt; an answer that isn't an event stream ends it.
//! - **Typed events**: [`ClientSSESession::deserialize`] reads an event's data as a `T` with kompoz-json (Ktor 3's
//!   `deserialize<T>(event.data)`), the JSON format the client's `ContentNegotiation` has unless the call gives a
//!   deserializer of its own ([`SseSessionBuilder::deserialize`]).

mod event;
mod parser;
mod session;
#[cfg(test)]
mod tests;

pub use event::{ServerSentEvent, TypedServerSentEvent};
pub use session::{ClientSSESession, SseIncoming};

use crate::attributes::AttributeKey;
use crate::client::HttpClient;
use crate::content_type::{ContentTypeApplication, ContentTypeText};
use crate::exception::HttpException;
use crate::headers::HttpHeaders;
use crate::plugin::{HttpClientPlugin, PluginInstaller, RequestPhase};
use crate::plugins::content_negotiation::ContentNegotiation;
use crate::plugins::timeout::{HttpTimeout, INFINITE_TIMEOUT_MS};
use crate::request::{HttpRequestBuilder, LocalBoxFuture, TIMEOUT, UrlArg};
use crate::response::{HttpResponse, TypeTarget};
use crate::status::HttpStatusCode;
use session::SseStream;
use std::any::Any;
use std::collections::VecDeque;
use std::fmt;
use std::future::{Future, IntoFuture};
use std::sync::Arc;
use std::time::Duration;

/// A request of a stream (Ktor's `sseRequestAttr`): the plugin's headers go on it.
pub(crate) const SSE_REQUEST: AttributeKey<bool> = AttributeKey::new("SSERequestFlag");

/// What reads an event's data as a type (Ktor's `deserialize: (TypeInfo, String) -> Any?`): the type, the data, the
/// value of that type.
pub type SseDeserializer = Arc<dyn Fn(&TypeTarget, &str) -> Result<Box<dyn Any>, HttpException> + Send + Sync>;

/// How streams reconnect, and what they show (Ktor's `SSEConfig`).
///
/// Kotlin: `SSEConfig`
#[derive(Clone, Debug, PartialEq, Eq, kompoz_runtime::KotlinProperties)]
#[kotlin(set)]
pub struct SSEConfig {
    /// The wait before a reconnection where the server asked for none (`retry`) (Ktor's: 3 seconds;
    /// [`set_reconnection_time`] in Kotlin syntax, a Kotlin `Duration` taken).
    ///
    /// [`set_reconnection_time`]: SSEConfig::set_reconnection_time()
    #[kotlin(skip)]
    pub reconnection_time: Duration,
    /// How many reconnections in a row, without an event between (Ktor's: 0, none).
    pub max_reconnection_attempts: u32,
    /// Whether comment events (comments and nothing else) are given (false; [`show_comment_events`]).
    ///
    /// [`show_comment_events`]: SSEConfig::show_comment_events()
    #[kotlin(skip)]
    pub show_comment_events: bool,
    /// Whether retry events (a `retry` and nothing else) are given (false; [`show_retry_events`]).
    ///
    /// [`show_retry_events`]: SSEConfig::show_retry_events()
    #[kotlin(skip)]
    pub show_retry_events: bool,
}

impl Default for SSEConfig {
    fn default() -> Self {
        SSEConfig {
            reconnection_time: Duration::from_millis(3000),
            max_reconnection_attempts: 0,
            show_comment_events: false,
            show_retry_events: false,
        }
    }
}

impl SSEConfig {
    /// The wait before a reconnection set (Ktor's `reconnectionTime = 3.seconds`: a Kotlin `Duration` too).
    pub fn set_reconnection_time(&mut self, time: impl Into<Duration>) {
        self.reconnection_time = time.into();
    }

    /// Comment events given too (Ktor's `showCommentEvents()`).
    pub fn show_comment_events(&mut self) {
        self.show_comment_events = true;
    }

    /// Retry events given too (Ktor's `showRetryEvents()`).
    pub fn show_retry_events(&mut self) {
        self.show_retry_events = true;
    }
}

/// The server-sent events plugin (Ktor's `SSE`): what `client.sse` and `client.sse_session` need installed.
///
/// Kotlin: `SSE`
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug)]
pub struct SSE;

impl HttpClientPlugin for SSE {
    type Config = SSEConfig;
    type Plugin = SSEConfig;
    const KEY: &'static str = "SSE";

    fn prepare(&self, config: SSEConfig) -> SSEConfig {
        config
    }

    fn install(_plugin: Arc<SSEConfig>, scope: &mut PluginInstaller<'_>) {
        scope.on_request(RequestPhase::State, |_, mut request| async move {
            if request.attributes.contains(SSE_REQUEST) {
                request.headers.set(HttpHeaders::Accept, ContentTypeText::EventStream.to_string());
                if !request.headers.contains(HttpHeaders::CacheControl) {
                    request.headers.set(HttpHeaders::CacheControl, "no-store");
                }
            }
            Ok(request)
        });
    }
}

/// `e`, a stream's failure to connect, as Ktor's `SSEClientException` (`mapToSSEException`): its response where it
/// was an answer's; a cancel stays one.
fn sse_exception(e: HttpException) -> HttpException {
    match e {
        HttpException::Cancelled | HttpException::SseClient { .. } => e,
        other => HttpException::SseClient {
            response: other.response().cloned().map(Box::new),
            message: Some(other.to_string()),
            cause: Some(Box::new(other)),
        },
    }
}

/// `request` sent, its answer checked to be an event stream (a 200 of `text/event-stream`), its body not read.
pub(crate) async fn connect(client: &HttpClient, request: HttpRequestBuilder) -> Result<HttpResponse, HttpException> {
    let response = client.execute(request, false).await.map_err(sse_exception)?;
    let wrong = |message: String| {
        response.cancel_body();
        HttpException::SseClient { response: Some(Box::new(response.clone())), cause: None, message: Some(message) }
    };
    if response.status != HttpStatusCode::OK {
        return Err(wrong(format!(
            "Expected status code {} but was {}",
            HttpStatusCode::OK.value,
            response.status.value
        )));
    }
    let content_type = response.content_type();
    if content_type.as_ref().map(|c| c.without_parameters()) != Some(ContentTypeText::EventStream) {
        let was = content_type.map_or_else(|| "null".to_string(), |c| c.to_string());
        return Err(wrong(format!("Expected Content-Type {} but was {was}", ContentTypeText::EventStream)));
    }
    Ok(response)
}

/// A stream's request being made (Ktor's `sseSession(url) { … }` and `sse(url, request = { … }) { … }`'s
/// arguments): its request (the builder's methods, or `apply(|r| …)` for the Kotlin block), the call's own
/// reconnection time and shown events over the config's, and its deserializer. Awaited, the stream is connected:
/// its session; [`execute`](Self::execute) hands the session to a block and closes it after.
pub struct SseSessionBuilder {
    client: HttpClient,
    request: HttpRequestBuilder,
    reconnection_time: Option<Duration>,
    show_comment_events: Option<bool>,
    show_retry_events: Option<bool>,
    deserializer: Option<SseDeserializer>,
}

impl SseSessionBuilder {
    /// The Kotlin block: `block` changes its request (Ktor's `request = { … }`).
    pub fn apply(mut self, block: impl FnOnce(&mut HttpRequestBuilder)) -> SseSessionBuilder {
        block(&mut self.request);
        self
    }

    /// [`HttpRequestBuilder::header`].
    pub fn header(mut self, name: &str, value: impl fmt::Display) -> SseSessionBuilder {
        self.request.header(name, value);
        self
    }

    /// [`HttpRequestBuilder::parameter`].
    pub fn parameter(mut self, name: &str, value: impl fmt::Display) -> SseSessionBuilder {
        self.request.parameter(name, value);
        self
    }

    /// [`HttpRequestBuilder::basic_auth`].
    pub fn basic_auth(mut self, username: &str, password: &str) -> SseSessionBuilder {
        self.request.basic_auth(username, password);
        self
    }

    /// [`HttpRequestBuilder::bearer_auth`].
    pub fn bearer_auth(mut self, token: &str) -> SseSessionBuilder {
        self.request.bearer_auth(token);
        self
    }

    /// The wait before a reconnection where the server asked for none, this call's (Ktor's `reconnectionTime`
    /// argument).
    pub fn reconnection_time(mut self, time: impl Into<Duration>) -> SseSessionBuilder {
        self.reconnection_time = Some(time.into());
        self
    }

    /// Whether comment events are given, this call's (Ktor's `showCommentEvents` argument).
    pub fn show_comment_events(mut self, show: bool) -> SseSessionBuilder {
        self.show_comment_events = Some(show);
        self
    }

    /// Whether retry events are given, this call's (Ktor's `showRetryEvents` argument).
    pub fn show_retry_events(mut self, show: bool) -> SseSessionBuilder {
        self.show_retry_events = Some(show);
        self
    }

    /// What reads the events' data as a type in [`ClientSSESession::deserialize`] (Ktor's `deserialize` argument).
    pub fn deserialize(
        mut self,
        deserializer: impl Fn(&TypeTarget, &str) -> Result<Box<dyn Any>, HttpException> + Send + Sync + 'static,
    ) -> SseSessionBuilder {
        self.deserializer = Some(Arc::new(deserializer));
        self
    }

    /// The events' data read as JSON of `json`'s format (Ktor's `deserialize = { type, it ->
    /// json.decodeFromString(serializer(type), it) }`).
    pub fn json(self, json: kompoz_json::Json) -> SseSessionBuilder {
        self.deserialize(json_deserializer(json))
    }

    /// Its request.
    pub fn request(&self) -> &HttpRequestBuilder {
        &self.request
    }

    /// Connected; `block` given the session; the session closed after it (Ktor's `client.sse(url) { … }`). A
    /// failure the stream ended with that the block didn't see (its `incoming.next()` gave none) fails the call.
    pub async fn execute<R, Fut>(self, block: impl FnOnce(ClientSSESession) -> Fut) -> Result<R, HttpException>
    where
        Fut: Future<Output = Result<R, HttpException>>,
    {
        let session = self.into_future().await?;
        let result = block(session.clone()).await;
        let unseen = session.take_unseen_failure();
        session.close();
        match (result, unseen) {
            (Ok(_), Some(e)) => Err(e),
            (result, _) => result,
        }
    }
}

impl fmt::Debug for SseSessionBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SseSessionBuilder").field("request", &self.request).finish_non_exhaustive()
    }
}

/// A deserializer reading JSON of `json`'s format.
fn json_deserializer(
    json: kompoz_json::Json,
) -> impl Fn(&TypeTarget, &str) -> Result<Box<dyn Any>, HttpException> + Send + Sync + 'static {
    move |target, text| target.decode_json(&json, text).map_err(HttpException::Serialization)
}

/// Awaited, it connects: in Kotlin syntax a call giving one is Ktor's suspending one, awaited where it is made
/// (`client.sseSession(url)` a `ClientSSESession`; the Kotlin index's `into-future` record).
///
/// Kotlin: `suspend`
impl IntoFuture for SseSessionBuilder {
    type Output = Result<ClientSSESession, HttpException>;
    type IntoFuture = LocalBoxFuture<'static, Self::Output>;

    /// Connected: the stream's session (Ktor's `sseSession`).
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let client = self.client;
            let config = client.plugin_of::<SSE>().ok_or_else(|| {
                HttpException::IllegalArgument(
                    "Plugin SSE is not installed. Consider using `install(SSE)` in client config first.".into(),
                )
            })?;
            let mut request = self.request;
            request.attributes.put(SSE_REQUEST, true);
            if client.plugin_of::<HttpTimeout>().is_some() {
                // (a stream is open-ended: no request or socket timeout but its own)
                let mut own = request.attributes.get(TIMEOUT).cloned().unwrap_or_default();
                own.request_timeout_millis.get_or_insert(INFINITE_TIMEOUT_MS);
                own.socket_timeout_millis.get_or_insert(INFINITE_TIMEOUT_MS);
                request.attributes.put(TIMEOUT, own);
            }
            let deserializer = self.deserializer.unwrap_or_else(|| {
                let json = client
                    .plugin_of::<ContentNegotiation>()
                    .and_then(|n| {
                        n.registrations
                            .iter()
                            .find(|r| r.content_type == ContentTypeApplication::Json)
                            .map(|r| r.json.clone())
                    })
                    .unwrap_or(kompoz_json::Json::Default);
                Arc::new(json_deserializer(json))
            });
            let response = connect(&client, request.clone()).await?;
            let stream = SseStream {
                client,
                request,
                body: Some(response.body_as_channel()),
                parser: parser::EventParser::new(),
                ready: VecDeque::new(),
                reconnection_time: self.reconnection_time.unwrap_or(config.reconnection_time),
                max_reconnection_attempts: config.max_reconnection_attempts,
                attempts: 0,
                show_comment_events: self.show_comment_events.unwrap_or(config.show_comment_events),
                show_retry_events: self.show_retry_events.unwrap_or(config.show_retry_events),
                failure: None,
                ended: false,
            };
            Ok(ClientSSESession::new(stream, response, deserializer))
        })
    }
}

impl HttpClient {
    /// A stream of server-sent events of `url` (Ktor's `sse(urlString) { … }`): connected, `block` given its
    /// session, the session closed after it. Needs [`SSE`] installed. Its request, reconnection time, shown events
    /// and deserializer set: [`sse_session`](Self::sse_session)`(url)…`[`.execute(block)`](SseSessionBuilder::execute).
    ///
    /// Kotlin: `sse(urlString: String, block: suspend ClientSSESession.() -> Unit)`
    pub async fn sse<R, Fut>(
        &self,
        url: impl UrlArg,
        block: impl FnOnce(ClientSSESession) -> Fut,
    ) -> Result<R, HttpException>
    where
        Fut: Future<Output = Result<R, HttpException>>,
    {
        self.sse_session(url).execute(block).await
    }

    /// A stream of server-sent events of `url` to make (Ktor's `sseSession(urlString) { … }`): awaited, it is
    /// connected, its session given (closed by [`ClientSSESession::close`]). Needs [`SSE`] installed.
    pub fn sse_session(&self, url: impl UrlArg) -> SseSessionBuilder {
        SseSessionBuilder {
            client: self.clone(),
            request: self.get(url),
            reconnection_time: None,
            show_comment_events: None,
            show_retry_events: None,
            deserializer: None,
        }
    }
}
