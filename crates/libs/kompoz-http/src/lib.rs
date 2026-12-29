//! KompozR's HTTP client: Ktor's client API (`io.ktor.client`) for KompozR apps, a KompozR library.
//!
//! An [`HttpClient`] — the platform's own client underneath (the core HTTP layer: libcurl on Linux, WinHTTP on
//! Windows, NSURLSession on Apple systems, HttpEngine or HttpURLConnection on Android; `fetch` on the web), or a
//! [`MockEngine`] in tests — configured with Ktor's settings and plugins, and its calls:
//!
//! ```ignore
//! use kompoz_http::prelude::*;
//!
//! let client = HttpClient::new(|c| {
//!     c.install(ContentNegotiation, |n| { n.json(Json::Default); });
//!     c.install(HttpTimeout, |t| t.request_timeout_millis = Some(15_000));
//!     c.default_request(|d| { d.url("https://api.example.org/v1/"); });
//! });
//! let user: User = client.get("users/42").await?.body().await?;
//! let created = client.post("users").content_type(ContentTypeApplication::Json).set_body(user).await?;
//! ```
//!
//! - **calls**: `get`, `post`, `put`, `patch`, `delete`, `head`, `options`, `request` give a request builder (Ktor's
//!   block: its methods, or `apply(|r| …)`) that is sent as it is awaited, its answer's body read whole;
//!   `prepare_get` … give an [`HttpStatement`] that streams it ([`HttpStatement::execute`]); `submit_form` and
//!   `submit_form_with_binary_data` send forms;
//! - **bodies**: text, bytes, files ([`LocalFileContent`]), channels ([`ByteReadChannel`]), forms
//!   ([`FormDataContent`], [`MultiPartFormDataContent`] of [`form_data`]) and any `Serializable` value through
//!   `ContentNegotiation`; an answer read as text, bytes, a `Serializable` type or a channel;
//! - **plugins**: `HttpTimeout`, `ContentNegotiation` (kompoz-json), `UserAgent`, `DefaultRequest`,
//!   `HttpRequestRetry`, `HttpRedirect` (installed by default), `Logging`, `HttpCallValidator`, `HttpCookies`
//!   (RFC 6265; in memory, fixed, or with the feature `persistent-cookies` kept across launches in a Preferences
//!   DataStore) and `Auth` (bearer tokens with their refresh, basic, digest; credentials over https only); a plugin
//!   of the app's own implements [`HttpClientPlugin`] on the pipeline's hooks ([`PluginInstaller`]);
//! - **server-sent events**: [`sse`] (`SSE`, `client.sse(url, |session| …)`, the WHATWG parser, reconnection with
//!   `Last-Event-ID`, typed events);
//! - **WebSockets** ([`websocket`]): the `WebSockets` plugin, `web_socket`/`ws`/`wss` and `web_socket_session`, the
//!   session's frames, its close, values through kompoz-json's converter;
//! - **failures**: [`HttpException`], Ktor's exceptions (`ClientRequestException` … `HttpRequestTimeoutException`).
//!
//! What KompozR adds: HTTPS only unless the config sets `allow_insecure_http` (a device on the LAN); the futures
//! are awaited where they are made (a KompozR coroutine's thread: `HttpRequestRetry`'s waits on its clock), the
//! client itself is `Send + Sync`; the platform's engine runs each exchange on a thread of its own, its body handed
//! over through a bounded channel (the exchange waits while the reader is behind).

mod attributes;
mod base64;
mod channel;
mod client;
mod content;
mod content_type;
pub mod engine;
mod exception;
mod forms;
mod headers;
mod kotlin_names;
mod method;
mod plugin;
pub mod plugins;
mod request;
mod response;
pub mod sse;
mod status;
mod sync;
mod timer;
mod url;
#[cfg(target_family = "wasm")]
mod web;
pub mod websocket;

pub use attributes::{AttributeKey, Attributes};
pub use channel::{ByteReadChannel, ByteWriter, PART_SIZE};
pub use client::{HttpClient, HttpClientConfig};
pub use content::{
    AsContent, AsSerializable, Body, ByteArrayContent, IntoBody, LocalFileContent, OutgoingContent, ReadOpener,
    TextContent, TypedBody, default_for_file,
};
pub use content_type::{
    ContentType, ContentTypeApplication, ContentTypeAudio, ContentTypeFont, ContentTypeImage, ContentTypeMessage,
    ContentTypeMultiPart, ContentTypeText, ContentTypeVideo, HeaderValueParam, escape_if_needed,
};
pub use engine::{EngineCapabilities, HttpClientEngine, MockEngine, MockEngineConfig};
pub use exception::HttpException;
pub use forms::{
    FormBuilder, FormDataContent, FormValue, InputProvider, MultiPartFormDataContent, PartData, form_data,
    form_url_encode, generate_boundary,
};
pub use headers::{
    Headers, HeadersBuilder, HttpHeaders, Parameters, ParametersBuilder, headers, headers_of, parameters, parameters_of,
};
pub use method::HttpMethod;
pub use plugin::{HttpClientPlugin, PluginInstaller, RequestPhase, Sender};
pub use request::{
    CancelToken, DOWNLOAD_PROGRESS, EXPECT_SUCCESS, HttpRequest, HttpRequestBuilder, HttpRequestData, HttpStatement,
    LocalBoxFuture, ProgressListener, TIMEOUT, UPLOAD_PROGRESS, UrlArg,
};
pub use response::{HttpProtocolVersion, HttpResponse, HttpResponseData, TypeTarget, decode_text};
pub use status::HttpStatusCode;
pub use url::{
    URLBuilder, URLProtocol, Url, decode_url_part, decode_url_query_component, encode_url_parameter, encode_url_path,
    encode_url_path_part,
};

// The library's start: on the web, the page's `http` records (the fetch engine's answers) handed to its engine.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(target_family = "wasm")]
    if start.platform == kompoz_platform_sys::library::PlatformKind::Web {
        web::start();
        websocket::web::start();
    }
    let _ = start;
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-http").on_start(start));

/// What an app's HTTP code uses (Ktor's `io.ktor.client.*`, `io.ktor.client.request.*`, `io.ktor.http.*` …
/// imports): the client, its plugins, the builders, the types; and kompoz-json's `Json`.
pub mod prelude {
    pub use crate::engine::{respond, respond_bad_request, respond_error, respond_ok};
    pub use crate::plugins::auth::{
        Auth, AuthProvider, BasicAuthCredentials, BasicAuthProvider, BearerAuthProvider, BearerTokens,
        DigestAuthCredentials, DigestAuthProvider, RefreshTokensParams,
    };
    pub use crate::plugins::content_negotiation::ContentNegotiation;
    #[cfg(feature = "persistent-cookies")]
    pub use crate::plugins::cookies::PersistentCookiesStorage;
    pub use crate::plugins::cookies::{
        AcceptAllCookiesStorage, ConstantCookiesStorage, Cookie, CookieEncoding, CookiesStorage, HttpCookies,
        RequestCredentials,
    };
    pub use crate::plugins::default_request::DefaultRequest;
    pub use crate::plugins::logging::{LogLevel, Logger, Logging};
    pub use crate::plugins::redirect::HttpRedirect;
    pub use crate::plugins::retry::HttpRequestRetry;
    pub use crate::plugins::timeout::HttpTimeout;
    pub use crate::plugins::user_agent::UserAgent;
    pub use crate::plugins::validator::HttpCallValidator;
    pub use crate::sse::{ClientSSESession, SSE, ServerSentEvent, TypedServerSentEvent};
    pub use crate::websocket::{
        CloseReason, CloseReasonCodes, DefaultClientWebSocketSession, Frame, FrameType,
        KotlinxWebsocketSerializationConverter, WebSockets,
    };
    pub use crate::{
        ByteReadChannel, ContentType, ContentTypeApplication, ContentTypeImage, ContentTypeMultiPart, ContentTypeText,
        FormDataContent, Headers, HttpClient, HttpClientConfig, HttpException, HttpHeaders, HttpMethod,
        HttpRequestBuilder, HttpResponse, HttpStatement, HttpStatusCode, LocalFileContent, MockEngine,
        MultiPartFormDataContent, Parameters, Url, form_data, headers_of, parameters,
    };
    pub use kompoz_json::Json;
}

#[cfg(test)]
pub(crate) mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake};

    struct Unpark(std::thread::Thread);

    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    /// `future` run to its end on this thread.
    pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
        let waker = Arc::new(Unpark(std::thread::current())).into();
        let mut cx = Context::from_waker(&waker);
        let mut future = pin!(future);
        loop {
            if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::park();
        }
    }

    /// The plugins' config setters the Kotlin syntax's assignments call (`storage = …`, `realm = …`,
    /// `pingIntervalMillis = …`, `reconnectionTime = 3.seconds` …) set what the fields say.
    #[test]
    fn kotlin_setters_of_the_configs() {
        use crate::plugins::auth::{BasicAuthConfig, BearerAuthConfig, DigestAuthConfig};
        use crate::plugins::cookies::{ConstantCookiesStorage, Cookie, HttpCookiesConfig};
        use crate::sse::SSEConfig;
        use crate::websocket::{KotlinxWebsocketSerializationConverter, WebSocketsConfig};
        use std::time::Duration;

        let mut cookies = <HttpCookiesConfig as Default>::default();
        let lang = Cookie { domain: Some("example.com".into()), ..Cookie::new("lang", "tr") };
        cookies.set_storage(ConstantCookiesStorage::new([lang]));
        let url = crate::Url::parse("https://example.com/").expect("a URL");
        let sent = block_on(cookies.storage.get(&url));
        assert_eq!(sent.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["lang"]);

        let mut basic = BasicAuthConfig::default();
        basic.set_realm(Some("Admin".into()));
        basic.set_allow_insecure(true);
        assert_eq!((basic.realm.as_deref(), basic.allow_insecure), (Some("Admin"), true));
        let mut bearer = BearerAuthConfig::default();
        bearer.set_realm(None);
        assert_eq!(bearer.realm, None);
        let mut digest = DigestAuthConfig::default();
        digest.set_algorithm_name("SHA-256");
        digest.set_realm(Some("Files".into()));
        assert_eq!((digest.algorithm_name.as_str(), digest.realm.as_deref()), ("SHA-256", Some("Files")));

        let mut ws = WebSocketsConfig::default();
        ws.set_ping_interval_millis(Some(20_000));
        ws.set_max_frame_size(1 << 20);
        ws.set_content_converter(Some(KotlinxWebsocketSerializationConverter::new(kompoz_json::Json::Default)));
        assert_eq!((ws.ping_interval_millis, ws.max_frame_size), (Some(20_000), 1 << 20));
        assert!(ws.content_converter.is_some());
        // (0, Ktor's PINGER_DISABLED, is none)
        ws.set_ping_interval_millis(Some(0));
        assert_eq!(ws.ping_interval_millis, None);

        let mut sse = SSEConfig::default();
        sse.set_reconnection_time(kompoz_runtime::kt::Duration::from(Duration::from_secs(5)));
        assert_eq!(sse.reconnection_time, Duration::from_secs(5));
        sse.set_reconnection_time(Duration::from_millis(250));
        assert_eq!(sse.reconnection_time, Duration::from_millis(250));
    }
}
