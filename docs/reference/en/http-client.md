# The HTTP client: Ktor's API in KompozR

`kompoz-http` (feature `http`) is Ktor's client: the same classes, functions, plugins and exceptions, written in
Kotlin's syntax with Ktor's imports and in Rust with `kompoz::http::prelude::*`. This page is how each of Ktor's
names is there; the guide's "HTTP" part shows them at work. Türkçesi: [http-client.md](../tr/http-client.md).

## The client

| Ktor | Kotlin syntax | Rust |
|---|---|---|
| `HttpClient { … }` | the same | `HttpClient::new(\|c\| …)` (`HttpClient::default()`: `HttpClient()`) |
| `HttpClient(engine) { … }` | the same (`engine: HttpClientEngine`) | `HttpClient::with_shared_engine(Arc<dyn HttpClientEngine>, \|c\| …)`, `HttpClient::with_engine(engine, \|c\| …)` |
| `expectSuccess`, `followRedirects` | the same | `c.expect_success`, `c.follow_redirects` |
| — (Ktor's engines allow http) | `allowInsecureHttp = true` | `c.allow_insecure_http = true` |
| `install(Plugin) { … }` | the same | `c.install(Plugin, \|config\| …)` |
| `defaultRequest { … }` | the same | `c.default_request(\|d\| …)` |
| `client.close()` | the same | `client.close()`: new calls refused, running ones cancelled |

A client is `Clone` (shared) and `Send + Sync`. Each call is a `suspend` function in Kotlin and a future in Rust,
awaited where it is made.

## Requests and responses

- `get`, `post`, `put`, `patch`, `delete`, `head`, `options`, `request(method)` give a request builder, sent as it is
  awaited. Ktor's block is Kotlin's trailing lambda; in Rust its methods chain (`header`, `headers`, `parameter`,
  `url`, `content_type`, `accept`, `set_body`, `timeout`, `on_download`, `on_upload`, `basic_auth`, `bearer_auth`),
  or `apply(|r| …)` takes the block.
- `prepareGet` … `prepareRequest` give an `HttpStatement`: `execute { response -> … }` streams the body, the response
  closed after the block.
- `submitForm(url, parameters, encodeInQuery)` and `submitFormWithBinaryData(url, formData)`; bodies: text, bytes,
  `LocalFileContent`, `ByteReadChannel`, `FormDataContent`, `MultiPartFormDataContent`, a `@Serializable` value with
  `ContentNegotiation`.
- `HttpResponse`: `status` (`HttpStatusCode`: `value`, `description`, `isSuccess()`), `headers`, `version`,
  `request`; `bodyAsText()` (its charset, UTF-8 by default), `bodyAsBytes()`, `body<T>()`, `bodyAsChannel()`.
- `ByteReadChannel`: `readAvailable`, `readRemaining`, `readFully`, `copyTo`, `isClosedForRead`, `discard`; fed in
  parts of 64 KiB through a bounded channel (the exchange waits while the reader is behind).
- Types with Ktor's names: `HttpHeaders`, `ContentType` (`ContentType.Application.Json` is
  `ContentTypeApplication::Json` in Rust), `HttpMethod`, `Url`, `URLBuilder`, `Parameters`, `Headers`,
  `HeadersBuilder`.

## Plugins

| Plugin | What it does | Its config |
|---|---|---|
| `HttpTimeout` | the request's, the connection's and the socket's time; per request `timeout { … }` | `requestTimeoutMillis`, `connectTimeoutMillis`, `socketTimeoutMillis` |
| `ContentNegotiation` | `@Serializable` bodies both ways through kompoz-json | `json(Json { … })` |
| `UserAgent` | the `User-Agent` header | `agent` |
| `DefaultRequest` | a base URL, headers and parameters of every request | Ktor's `defaultRequest { … }` |
| `HttpRequestRetry` | a request sent again on a 5xx or an exception, with a delay | `retryOnServerErrors(maxRetries)`, `retryOnException`, `exponentialDelay()` |
| `HttpRedirect` (installed) | redirects by KompozR's rules (at most 20; the scheme of each hop checked) | `checkHttpMethod`, `allowHttpsDowngrade` (with `allowInsecureHttp` only) |
| `Logging` | requests and responses to the app's log; `Authorization`, `Cookie`, `Set-Cookie` hidden | `level`, `logger` |
| `HttpCallValidator` | the app's own checks of a response | `validateResponse`, `handleResponseExceptionWithRequest` |
| `HttpCookies` | the cookie jar (RFC 6265) | `storage`: `AcceptAllCookiesStorage()`, `ConstantCookiesStorage(…)`, `PersistentCookiesStorage(name)` (with `datastore`) |
| `Auth` | 401s answered with credentials | `bearer { loadTokens; refreshTokens; sendWithoutRequest }`, `basic { credentials; realm }`, `digest { … }` |
| `WebSockets` | `webSocket`, `ws`, `wss`, `webSocketSession` | `pingIntervalMillis`, `maxFrameSize`, `contentConverter` |
| `SSE` | `sse`, `sseSession` | `reconnectionTime`, `maxReconnectionAttempts`, `showCommentEvents()`, `showRetryEvents()` |

A plugin of the app's own implements `HttpClientPlugin` on the pipeline's hooks (`PluginInstaller`: the request's
phases, its body, the send, the response, its validation and body, a failure, the close).

## Exceptions

In Kotlin's syntax these are thrown as Ktor's exceptions (`catch (e: ClientRequestException)`); in Rust they are
`HttpException`'s variants, a call's `Err`:

| Rust | Kotlin | |
|---|---|---|
| `ClientRequest`, `ServerResponse`, `RedirectResponse` | `ClientRequestException`, `ServerResponseException`, `RedirectResponseException` | a 4xx, 5xx or 3xx with `expectSuccess`; `response()` is the answer |
| `RequestTimeout`, `ConnectTimeout`, `SocketTimeout` | `HttpRequestTimeoutException`, `ConnectTimeoutException`, `SocketTimeoutException` | `IOException`s |
| `InsecureUrl` | `InsecureHttpException` | `http://` without `allowInsecureHttp` (KompozR's) |
| `UnsupportedMethod` | `UnsupportedOperationException` | a method the platform's client can't send |
| `Serialization`, `NoTransformationFound` | `SerializationException`, `NoTransformationFoundException` | a body that isn't the type; no `ContentNegotiation` |
| `Io` | `IOException` | no connection, DNS, TLS, the connection dropped |
| `NoEngine` | `NoHttpEngineException` | no libcurl on this Linux |
| `Cancelled` | `CancellationException` | the coroutine cancelled |
| `TooManyRedirects` | `SendCountExceedException` | more than 20 redirects |
| `EngineClosed` | `ClientEngineClosedException` | a call after `close()` |
| `SseClient` | `SSEClientException` | a 204 or an answer that isn't `text/event-stream` |
| `WebSocket`, `WebsocketConverterNotFound`, `WebsocketDeserialize`, `ClosedSendChannel`, `ClosedReceiveChannel` | Ktor's of the same names | a refused upgrade; no converter; a frame that isn't the type; a closed session |

## Engines

| Engine | Where | What it is |
|---|---|---|
| the platform's | every native platform (`HttpClient { … }`) | the core HTTP layer (`kompoz-net`, a core crate only an app that fetches builds): libcurl (Linux), WinHTTP (Windows), `NSURLSession` (macOS), Cronet's `HttpEngine` or `HttpURLConnection` (Android); WebSockets on each one's own client |
| the web's | the web | the library's JS module: `fetch` with an `AbortController`, the browser's `WebSocket` |
| `MockEngine` | everywhere, for tests | Ktor's: `MockEngine { request -> respond(…) }`, `respondOk`, `respondError`, `respondBadRequest`, `requestHistory`, `responseHistory`; KompozR's `MockEngine::web_socket` |
| the app's own | anywhere | `HttpClientEngine`: `execute(request)`, `web_socket(request)`, `capabilities()`, `close()` |

Security defaults: HTTPS (and `wss://`) only, for every URL and redirect, unless `allowInsecureHttp`; the platform's
certificates and proxies; cookies only through `HttpCookies`; credentials only over HTTPS; `Logging` never writes
credentials. The limits: [docs/limits.md](../../limits.md#http-client-kompoz-http).
