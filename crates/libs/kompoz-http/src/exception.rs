//! What goes wrong: Ktor's client exceptions as one value, [`HttpException`]; thrown as the Kotlin exception each is
//! in Kotlin syntax.

use crate::method::HttpMethod;
use crate::response::HttpResponse;
use kompoz_json::SerializationException;
use std::fmt;
use std::rc::Rc;

/// Why a call failed: Ktor's exceptions (`ClientRequestException`, `HttpRequestTimeoutException` …), as a value. The
/// response ones carry the response, its body read (as Ktor's `ResponseException` does: `e.response.bodyAsText()`).
#[derive(Clone, Debug)]
pub enum HttpException {
    /// A 4xx answer with `expect_success` (Ktor's `ClientRequestException`).
    ClientRequest(Box<HttpResponse>),
    /// A 5xx answer with `expect_success` (Ktor's `ServerResponseException`).
    ServerResponse(Box<HttpResponse>),
    /// A 3xx answer not followed, with `expect_success` (Ktor's `RedirectResponseException`).
    RedirectResponse(Box<HttpResponse>),
    /// The whole exchange took longer than its request timeout (Ktor's `HttpRequestTimeoutException`).
    RequestTimeout,
    /// No connection within the connect timeout (Ktor's `ConnectTimeoutException`).
    ConnectTimeout,
    /// Nothing either way for the socket timeout (Ktor's `SocketTimeoutException`).
    SocketTimeout,
    /// An `http://` URL (or a redirect to one) of a client without `allow_insecure_http` (KompozR's: HTTPS only
    /// unless asked); the URL.
    InsecureUrl(String),
    /// A method the platform's client can't send (Ktor's `UnsupportedOperationException`): PATCH through Android's
    /// HttpURLConnection.
    UnsupportedMethod(HttpMethod),
    /// A body that couldn't be written as JSON or read back as its type (kotlinx's `SerializationException`, through
    /// `ContentNegotiation`).
    Serialization(SerializationException),
    /// A body asked for as a type nothing installed reads, or sent as one nothing writes (Ktor's
    /// `NoTransformationFoundException`: no `ContentNegotiation`, or none for the body's content type).
    NoTransformationFound(String),
    /// No connection (DNS, refused, TLS), or the connection dropped (Ktor's `IOException`s); what was said.
    Io(String),
    /// No engine for the platform's requests: no libcurl on this Linux, a platform with no client (KompozR's).
    NoEngine(String),
    /// The call was cancelled: its coroutine, or the client closed while it ran (Kotlin's `CancellationException`).
    Cancelled,
    /// Not a URL, or a relative one with no `DefaultRequest` to resolve it (Ktor's `URLParserException`).
    UrlParser(String),
    /// More redirects than a request follows, 20 (Ktor's `SendCountExceedException`).
    TooManyRedirects,
    /// A call of a client that was closed (Ktor's `ClientEngineClosedException`).
    EngineClosed,
    /// A request that can't be sent as it is (Ktor's `IllegalArgumentException`): a header the engine writes
    /// itself, a name or value with a line end, a per-request `timeout` without `HttpTimeout` installed.
    IllegalArgument(String),
    /// A stream of server-sent events that couldn't be connected (Ktor's `SSEClientException`): an answer other than
    /// a 200 of `text/event-stream` (a 204 among them; `response` it), or the call's failure (`cause`); what was said.
    SseClient { response: Option<Box<HttpResponse>>, cause: Option<Box<HttpException>>, message: Option<String> },
    /// A call that can't be made in the client's state (Kotlin's `IllegalStateException`): a WebSocket of a client
    /// without the `WebSockets` plugin.
    IllegalState(String),
    /// A WebSocket that didn't open (Ktor's `WebSocketException`): the server's answer wasn't 101 (`Handshake
    /// exception, expected status code 101 but was 404`), the handshake failed.
    WebSocket(String),
    /// A WebSocket's value with no converter for it, or a frame the converter doesn't read (Ktor's
    /// `WebsocketConverterNotFoundException`).
    WebsocketConverterNotFound(String),
    /// A WebSocket's frame that couldn't be read as the type asked for, the frame (Ktor's
    /// `WebsocketDeserializeException`).
    WebsocketDeserialize(String, Box<crate::websocket::Frame>),
    /// A frame sent to a WebSocket session that closed (Kotlin's `ClosedSendChannelException`).
    ClosedSendChannel,
    /// A frame received from a WebSocket session that closed (Kotlin's `ClosedReceiveChannelException`).
    ClosedReceiveChannel,
}

impl HttpException {
    /// The response of a response exception ([`ClientRequest`](Self::ClientRequest),
    /// [`ServerResponse`](Self::ServerResponse), [`RedirectResponse`](Self::RedirectResponse); Ktor's
    /// `ResponseException.response`).
    pub fn response(&self) -> Option<&HttpResponse> {
        match self {
            HttpException::ClientRequest(r) | HttpException::ServerResponse(r) | HttpException::RedirectResponse(r) => {
                Some(r)
            }
            HttpException::SseClient { response, .. } => response.as_deref(),
            _ => None,
        }
    }

    /// Whether it is one of the timeouts (what `HttpRequestRetry`'s `retry_on_timeout` takes).
    pub fn is_timeout(&self) -> bool {
        matches!(self, HttpException::RequestTimeout | HttpException::ConnectTimeout | HttpException::SocketTimeout)
    }

    /// Its Kotlin exception's class (`ClientRequestException` …).
    pub fn kotlin_class(&self) -> &'static str {
        match self {
            HttpException::ClientRequest(_) => "ClientRequestException",
            HttpException::ServerResponse(_) => "ServerResponseException",
            HttpException::RedirectResponse(_) => "RedirectResponseException",
            HttpException::RequestTimeout => "HttpRequestTimeoutException",
            HttpException::ConnectTimeout => "ConnectTimeoutException",
            HttpException::SocketTimeout => "SocketTimeoutException",
            HttpException::InsecureUrl(_) => "InsecureHttpException",
            HttpException::UnsupportedMethod(_) => "UnsupportedOperationException",
            HttpException::Serialization(_) => "SerializationException",
            HttpException::NoTransformationFound(_) => "NoTransformationFoundException",
            HttpException::Io(_) => "IOException",
            HttpException::NoEngine(_) => "NoHttpEngineException",
            HttpException::Cancelled => "CancellationException",
            HttpException::UrlParser(_) => "URLParserException",
            HttpException::TooManyRedirects => "SendCountExceedException",
            HttpException::EngineClosed => "ClientEngineClosedException",
            HttpException::IllegalArgument(_) => "IllegalArgumentException",
            HttpException::SseClient { .. } => "SSEClientException",
            HttpException::IllegalState(_) => "IllegalStateException",
            HttpException::WebSocket(_) => "WebSocketException",
            HttpException::WebsocketConverterNotFound(_) => "WebsocketConverterNotFoundException",
            HttpException::WebsocketDeserialize(..) => "WebsocketDeserializeException",
            HttpException::ClosedSendChannel => "ClosedSendChannelException",
            HttpException::ClosedReceiveChannel => "ClosedReceiveChannelException",
        }
    }

    /// The standard exception class its Kotlin one derives from (what a `catch (e: IOException)` takes).
    fn kotlin_base(&self) -> &'static str {
        match self {
            HttpException::RequestTimeout
            | HttpException::ConnectTimeout
            | HttpException::SocketTimeout
            | HttpException::Io(_) => "IOException",
            HttpException::UnsupportedMethod(_) | HttpException::NoTransformationFound(_) => {
                "UnsupportedOperationException"
            }
            HttpException::Serialization(_) | HttpException::IllegalArgument(_) => "IllegalArgumentException",
            // (Ktor's ContentConvertException: an Exception)
            HttpException::WebsocketConverterNotFound(_) | HttpException::WebsocketDeserialize(..) => "Exception",
            HttpException::ClosedReceiveChannel => "NoSuchElementException",
            _ => "IllegalStateException",
        }
    }

    /// Thrown as its Kotlin exception (a panic the Kotlin syntax's `catch` and `kompoz_runtime::kt::catching` take
    /// back as it, this exception its object): what the Kotlin syntax's calls do with it.
    pub fn throw(self) -> ! {
        kompoz_runtime::kt::throw(self)
    }
}

/// A Kotlin exception (Ktor's, [`HttpException::kotlin_class`]): what `throw` takes, and (the Kotlin index's
/// `exception` record) what the Kotlin syntax's call of a function giving a `Result<T, HttpException>` throws, the
/// call giving `T` (Ktor's `client.get(url).body<T>()`). Its Kotlin classes, the doc line's: what a `catch (e:
/// ClientRequestException)` takes as an `HttpException` (`e.response`).
///
/// Kotlin: `ClientRequestException, ServerResponseException, RedirectResponseException, HttpRequestTimeoutException, ConnectTimeoutException, SocketTimeoutException, InsecureHttpException, NoTransformationFoundException, NoHttpEngineException, URLParserException, SendCountExceedException, ClientEngineClosedException, SSEClientException, WebSocketException, WebsocketConverterNotFoundException, WebsocketDeserializeException`
impl kompoz_runtime::kt::KtThrowable for HttpException {
    fn to_throwable(&self) -> kompoz_runtime::kt::Throwable {
        kompoz_runtime::kt::Throwable::of_object(
            self.kotlin_class(),
            self.kotlin_base(),
            Some(self.to_string()),
            None,
            Rc::new(self.clone()),
        )
    }
}

/// A response exception's text (Ktor's: the request's method and URL, the status, the body's text).
fn response_text(f: &mut fmt::Formatter<'_>, lead: &str, r: &HttpResponse, mid: &str) -> fmt::Result {
    let text = r.cached_text();
    write!(f, "{lead}({} {}){mid} {}. Text: \"{text}\"", r.request.method, r.request.url, r.status)
}

impl fmt::Display for HttpException {
    /// As Ktor's exceptions say it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpException::ClientRequest(r) => response_text(f, "Client request", r, " invalid:"),
            HttpException::ServerResponse(r) => response_text(f, "Server error", r, ":"),
            HttpException::RedirectResponse(r) => response_text(f, "Unhandled redirect", r, ". Status:"),
            HttpException::RequestTimeout => f.write_str("Request timeout has expired"),
            HttpException::ConnectTimeout => f.write_str("Connect timeout has expired"),
            HttpException::SocketTimeout => f.write_str("Socket timeout has expired"),
            HttpException::InsecureUrl(url) => {
                write!(f, "Plain HTTP is not allowed ({url}): HTTPS only, unless the client sets allow_insecure_http")
            }
            HttpException::UnsupportedMethod(m) => write!(f, "The platform's HTTP client can't send {m}"),
            HttpException::Serialization(e) => write!(f, "{}", e.message()),
            HttpException::NoTransformationFound(why) => f.write_str(why),
            HttpException::Io(why) => f.write_str(why),
            HttpException::NoEngine(why) => write!(f, "No HTTP engine: {why}"),
            HttpException::Cancelled => f.write_str("The call was cancelled"),
            HttpException::UrlParser(why) => f.write_str(why),
            HttpException::TooManyRedirects => f.write_str(
                "Max send count 20 exceeded. Consider increasing the property maxSendCount if more is required.",
            ),
            HttpException::EngineClosed => f.write_str("Client already closed"),
            HttpException::IllegalArgument(why) => f.write_str(why),
            HttpException::SseClient { message, .. } => f.write_str(message.as_deref().unwrap_or("SSE client failed")),
            HttpException::IllegalState(why)
            | HttpException::WebSocket(why)
            | HttpException::WebsocketConverterNotFound(why)
            | HttpException::WebsocketDeserialize(why, _) => f.write_str(why),
            HttpException::ClosedSendChannel | HttpException::ClosedReceiveChannel => f.write_str("Channel was closed"),
        }
    }
}

impl std::error::Error for HttpException {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            HttpException::SseClient { cause: Some(cause), .. } => Some(&**cause),
            _ => None,
        }
    }
}

impl From<SerializationException> for HttpException {
    fn from(e: SerializationException) -> HttpException {
        HttpException::Serialization(e)
    }
}

impl From<kompoz_platform_sys::http::HttpError> for HttpException {
    /// The core layer's failure as Ktor's exception.
    fn from(e: kompoz_platform_sys::http::HttpError) -> HttpException {
        use kompoz_platform_sys::http::HttpError;
        match e {
            HttpError::NoClient(why) => HttpException::NoEngine(why),
            HttpError::Insecure(url) => HttpException::InsecureUrl(url),
            HttpError::UnsupportedMethod(m) => HttpException::UnsupportedMethod(HttpMethod::parse(&m)),
            HttpError::Connect(why) => HttpException::Io(why),
            HttpError::ConnectTimeout => HttpException::ConnectTimeout,
            HttpError::SocketTimeout => HttpException::SocketTimeout,
            HttpError::RequestTimeout => HttpException::RequestTimeout,
            HttpError::TooManyRedirects => HttpException::TooManyRedirects,
            HttpError::Cancelled => HttpException::Cancelled,
            HttpError::Body(why) => HttpException::Io(why),
            HttpError::Other(why) => HttpException::Io(why),
        }
    }
}
