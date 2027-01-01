# Design: `kompoz-http`, Ktor's client for KompozR apps, and the core HTTP layer under it

Status: **implemented** (`kompoz-http`, the umbrella's `http` feature; the core layer in `kompoz-net`). This page is
the design record: the decisions and why they were taken. What the library does is in [the HTTP client
reference](../reference/en/http-client.md), the guide and the [limits](../limits.md); where the code and those
pages differ from a detail here, they are right. The updater's design is [updater.md](updater.md).

The core HTTP layer and the WebSockets below are the core crate `kompoz-net` (`kompoz_net::http`,
`kompoz_net::websocket`, the Gradle module `:kompoz-net` with KompozHttp, and KompozWebSocket in
`:kompoz-net-websocket`, kompoz-net-websocket's, which only the `websocket` feature brings), not kompoz-platform-sys:
an app that fetches nothing builds and ships none of it — the Counter's APK carried 48 KB of its Rust and 50 KB of
its classes. kompoz-platform-sys keeps the image loader's client hook (`http_get`, `set_http_client`, `stopping`),
which kompoz-net fills as it registers; kompoz-coil brings it for network images. Where this page says
`kompoz_platform_sys::http` or `websocket`, read `kompoz_net`'s.

## 1. Split

| Crate | Kind | What it has |
|---|---|---|
| `kompoz-platform-sys` (core) | the core HTTP layer, `kompoz_platform_sys::http` | one blocking request/stream call over each native platform's own client: libcurl (Linux, loaded at run time), WinHTTP (Windows), NSURLSession (macOS, moved here from kompoz-media), Cronet's `HttpEngine` where present, else HttpURLConnection (Android, through `KompozContent`). And (section 6) a WebSocket call over each platform's own WebSocket client, with KompozR's own RFC 6455 framing where a platform has none. Methods, headers, a request body (bytes or streamed), the response streamed, progress both ways, cancel, timeouts, HTTPS only unless asked. The image loader's `http_get` and the media modules' `MediaHttp` become thin wrappers over it |
| `kompoz-http` (library, feature `http`) | the public client | Ktor's client API: `HttpClient`, its config and plugins (`HttpTimeout`, `ContentNegotiation` with kompoz-json, `UserAgent`, `DefaultRequest`, `HttpRequestRetry`, `HttpCookies`, `Auth`, `WebSockets`, `SSE`), request builders, `HttpResponse`, `HttpStatement` for streaming, `ByteReadChannel`, `onDownload`/`onUpload`, forms and multipart, the exceptions. Engines: the platform's (the core layer above), the web's (`fetch`, the library's own JS module), and `MockEngine` for tests |

Why the core keeps a layer of its own: the image loader and the media modules fetch without an app having
`kompoz-http` (platform lightness: an app that never adds the library builds none of it). `kompoz-http` adds only the
API, its plugins and the web engine.

Kotlin: the Kotlin front end answers Ktor's own imports, as kompoz-json answers kotlinx.serialization's
(`import io.ktor.client.*`, `io.ktor.client.request.*`, `io.ktor.client.statement.*`, `io.ktor.client.plugins.*`,
`io.ktor.client.plugins.contentnegotiation.*`, `io.ktor.serialization.kotlinx.json.*`, `io.ktor.http.*`,
`io.ktor.utils.io.*`); the crate's own package for KompozR's additions is `dev.kompozr.http`.

## 2. The core layer (`kompoz_platform_sys::http`)

```rust
pub enum HttpMethod { Get, Head, Post, Put, Patch, Delete, Options, Other(String) }

pub enum HttpRequestBody<'a> {
    None,
    Bytes(&'a [u8]),
    /// Read in parts as it is sent (a file upload): `read` fills the buffer, 0 at the end.
    Stream { length: Option<u64>, read: &'a mut dyn FnMut(&mut [u8]) -> std::io::Result<usize> },
}

pub struct HttpRequest<'a> {
    pub method: HttpMethod,
    pub url: &'a str,
    pub headers: &'a [(String, String)],
    pub body: HttpRequestBody<'a>,
    /// Only https:// for the URL and every redirect (true unless the caller opts in to plain HTTP).
    pub https_only: bool,
    pub follow_redirects: bool,
    pub max_redirects: u32,              // 20, Ktor's
    pub connect_timeout: Option<Duration>,
    /// No byte either way for this long: a stall (Ktor's socket timeout).
    pub socket_timeout: Option<Duration>,
    /// The whole exchange (Ktor's request timeout).
    pub request_timeout: Option<Duration>,
}

pub struct HttpHead {
    pub status: u16,
    pub reason: String,
    pub version: HttpVersion,            // 1.0, 1.1, 2, 3 where the client says
    pub headers: Vec<(String, String)>,  // in order, names as sent; repeated names kept
    pub content_length: Option<u64>,
    pub final_url: String,
}

pub trait HttpExchange {
    fn on_upload(&mut self, sent: u64, total: Option<u64>) {}
    /// Once, before the body; false: the body isn't wanted.
    fn on_head(&mut self, head: &HttpHead) -> bool;
    /// Each part of the body; false: no more is wanted.
    fn on_data(&mut self, bytes: &[u8]) -> bool;
    /// Asked about once a second and between parts.
    fn cancelled(&self) -> bool;
}

/// Blocking: called on a worker. Ok once the body ended or the exchange stopped it.
pub fn http_execute(request: &HttpRequest<'_>, exchange: &mut dyn HttpExchange) -> Result<(), HttpError>;

pub enum HttpError {
    NoClient(String),       // no libcurl on this Linux, the web, a platform with none
    Insecure(String),       // http:// (or a redirect to it) with https_only
    UnsupportedMethod,      // a method the platform's client can't send
    Connect(String), ConnectTimeout, SocketTimeout, RequestTimeout,
    TooManyRedirects, Cancelled, Body(String), Other(String),
}
```

| Platform | Client | What is added |
|---|---|---|
| Linux | libcurl (`linux::curl`) | methods (`CURLOPT_CUSTOMREQUEST`, `CURLOPT_NOBODY` for HEAD, `CURLOPT_UPLOAD`/`CURLOPT_READFUNCTION` or `CURLOPT_POSTFIELDS`), `CURLOPT_PROTOCOLS_STR`/`CURLOPT_REDIR_PROTOCOLS_STR = "https"` (the bitmask options on libcurl before 7.85), `CURLOPT_MAXREDIRS`, `CURLOPT_CONNECTTIMEOUT_MS`, the stall as `CURLOPT_LOW_SPEED_*`, the whole as a deadline checked in the progress callback, upload progress from the same callback, `CURLINFO_HTTP_VERSION` |
| Windows | WinHTTP (`windows::http`) | a method and body on `request` (`WinHttpSendRequest` with the first part, `WinHttpWriteData` for the rest), `WINHTTP_OPTION_REDIRECT_POLICY` (never when `follow_redirects` is false; https→http already refused), `WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS`, timeouts by `WinHttpSetTimeouts`, the final URL's scheme checked, `http_execute` over `Request::read` |
| macOS | NSURLSession | `NsHttp` moved from `kompoz-media/src/macos/http.rs` into the core (objc2 and objc2-foundation are the core's already; block2 joins them); a data task per exchange with a delegate: `willPerformHTTPRedirection` refusing an http:// step or any when not following, `didSendBodyData` for upload progress, `didReceiveData` for the body, `cancel` on `cancelled`; an upload stream as `HTTPBodyStream` |
| Android | Cronet's `android.net.http.HttpEngine` where present, else HttpURLConnection | **HttpEngine** (the system's Cronet: HTTP/2, HTTP/3, PATCH) where `SdkExtensions.getExtensionVersion(Build.VERSION_CODES.S) >= 7` (Android 11 and later with that extension, every Android 14+). One engine for the app and a `UrlRequest` per exchange. Its `UrlRequest.Callback`: `onRedirectReceived` checks each hop's scheme and the redirect limit, `onResponseStarted` gives the head, `onReadCompleted` each part of the body; `cancel()` on `cancelled`. Bodies through an `UploadDataProvider`. HttpEngine has no per-request timeouts, so KompozR's own deadline and stall checks enforce them. **Without it** (Android 10, or 11–13 without the extension): HttpURLConnection, through `KompozContent.httpOpen/httpWrite/httpHead/httpRead/httpClose`. Redirects are followed by hand with each hop's scheme checked, uploads use `setFixedLengthStreamingMode`/`setChunkedStreamingMode`, and `disconnect()` cancels. Every method works but PATCH, which HttpURLConnection can't send: a PATCH there fails at once with `UnsupportedMethod(PATCH)` and nothing is sent (in Kotlin syntax, Ktor's `UnsupportedOperationException`). HTTP/1.1 only. `platformHttpFeatures()` tells an app which path it has. Both move bytes by JNI from the worker in 64 KiB parts |
| Web | none in the core | the library's fetch engine (section 3.4) |

`http_get` (the image loader's `HttpGet`) and `kompoz-media-engine`'s `MediaHttp` implementations are rewritten
over `http_execute`; the media modules' own Linux and macOS clients go away (one client per platform).

## 3. `kompoz-http`: the API

### 3.1 Kotlin syntax (`.kr`), Ktor's

```kotlin
import io.ktor.client.*
import io.ktor.client.call.*
import io.ktor.client.plugins.*
import io.ktor.client.plugins.contentnegotiation.*
import io.ktor.client.request.*
import io.ktor.client.request.forms.*
import io.ktor.client.statement.*
import io.ktor.http.*
import io.ktor.serialization.kotlinx.json.*
import io.ktor.utils.io.*
import kotlinx.serialization.*

@Serializable data class Release(val tag_name: String, val body: String = "", val draft: Boolean = false)

val client = HttpClient {
    expectSuccess = true
    install(HttpTimeout) { requestTimeoutMillis = 30_000; connectTimeoutMillis = 15_000; socketTimeoutMillis = 20_000 }
    install(ContentNegotiation) { json(Json { ignoreUnknownKeys = true }) }
    install(UserAgent) { agent = "Raf/0.1.0" }
    defaultRequest { url("https://api.github.com/"); header(HttpHeaders.Accept, "application/vnd.github+json") }
}

suspend fun latest(): Release = client.get("repos/kasimtmc/Raf/releases/latest").body()

suspend fun send(text: String): HttpStatusCode =
    client.post("https://example.com/notes") {
        contentType(ContentType.Application.Json)
        setBody(buildJsonObject { put("text", text) })
        timeout { requestTimeoutMillis = 5_000 }
    }.status

suspend fun download(url: String, to: File) =
    client.prepareGet(url) {
        onDownload { bytesSentTotal, contentLength -> progress = bytesSentTotal.toFloat() / (contentLength ?: 1L) }
    }.execute { response ->
        val channel: ByteReadChannel = response.bodyAsChannel()
        to.outputStream().use { out -> channel.copyTo(out) }
    }

suspend fun upload(file: File) = client.submitFormWithBinaryData(
    url = "https://example.com/upload",
    formData = formData {
        append("description", "a picture")
        append("file", file.readBytes(), Headers.build { append(HttpHeaders.ContentDisposition, "filename=\"pic.png\"") })
    },
) { onUpload { sent, total -> /* … */ } }

// Plain HTTP, only where an app asks for it (a device on the LAN):
val lan = HttpClient { allowInsecureHttp = true }    // KompozR's switch; Ktor has none (its engines allow http)
```

A coroutine's cancellation cancels its request (Ktor's behaviour): the transfer stops within a second, the call
ends with `CancellationException`.

### 3.2 Rust

```rust
use kompoz::http::prelude::*;                  // (umbrella feature `http`)

let client = HttpClient::new(|c| {             // HttpClient { … }   (HttpClient::default(): HttpClient())
    c.expect_success = true;
    c.install(HttpTimeout, |t| { t.request_timeout_millis = Some(30_000); t.connect_timeout_millis = Some(15_000); });
    c.install(ContentNegotiation, |n| n.json(Json::new(|j| j.ignore_unknown_keys = true)));
    c.install(UserAgent, |u| u.agent = "Raf/0.1.0".into());
    c.default_request(|r| { r.url("https://api.github.com/"); r.header(HttpHeaders::Accept, "application/vnd.github+json"); });
});

let release: Release = client.get("repos/kasimtmc/Raf/releases/latest").await?.body().await?;

let status = client
    .post("https://example.com/notes")
    .apply(|r| {                                 // the Kotlin block; each builder call also chains
        r.content_type(ContentType::Application::Json);
        r.set_body(json_of!({ "text": text }));
        r.timeout(|t| t.request_timeout_millis = Some(5_000));
    })
    .await?
    .status;

client
    .prepare_get(url)
    .on_download(move |sent, total| progress.set(sent as f32 / total.unwrap_or(1) as f32))
    .execute(|response| async move {
        let mut channel = response.body_as_channel();
        while let Some(part) = channel.read_available(64 * 1024).await? {
            file.write_all(&part)?;
        }
        Ok(())
    })
    .await?;
```

- `get`/`post`/`put`/`patch`/`delete`/`head`/`options`/`request(method)` return an `HttpRequestBuilder` that is
  `IntoFuture` (so `client.get(url).await` sends it) with builder methods (`header`, `headers(|h| …)`,
  `parameter`, `url(|u| …)`, `content_type`, `accept`, `set_body`, `timeout`, `on_download`, `on_upload`,
  `basic_auth`, `bearer_auth`) and `apply(|r| …)` for the Kotlin block. `prepare_get`/`prepare_request` give an
  `HttpStatement` (`execute(|response| …)`: the body streamed, the response closed after the block).
- `HttpResponse`: `status: HttpStatusCode` (`value`, `description`, `is_success()`; `HttpStatusCode::OK` …),
  `headers: Headers` (`get`, `get_all`, case-insensitive), `version`, `request` (method, URL), and the bodies:
  `body_as_text()` (charset from `Content-Type`, UTF-8 by default), `body_as_bytes()` (`readRawBytes()`),
  `body::<T>()` (through ContentNegotiation: `T: Serializable`, kompoz-json's derive), `body_as_channel()`.
- `ByteReadChannel` (Ktor's `io.ktor.utils.io`): `read_available`, `read_remaining(limit)`, `read_fully`,
  `copy_to(writer)`, `is_closed_for_read`, `discard`. Fed from the worker through a bounded channel of the
  coroutines (four parts of 64 KiB: the worker waits while the reader is behind).
- Bodies: text, bytes, `JsonElement` and any `Serializable` (with ContentNegotiation), `FormDataContent`
  (`parameters { append(…) }`, `application/x-www-form-urlencoded`), `MultiPartFormDataContent` (`formData { … }`),
  a file streamed (`LocalFileContent(path)`, Ktor's), a `ByteReadChannel`. `submit_form`,
  `submit_form_with_binary_data` as Ktor's.
- Types with Ktor's names: `HttpHeaders` (constants), `ContentType` (`Application::Json`, `Text::Plain`,
  `MultiPart::FormData`, `parse`, `with_charset`), `HttpMethod`, `Url`/`URLBuilder` (parse, `parameters`,
  percent-encoding), `Parameters`, `Headers`, `HeadersBuilder`.
- Plugins (Ktor's names, config fields as Ktor's): `HttpTimeout` (`request_timeout_millis`,
  `connect_timeout_millis`, `socket_timeout_millis`, per request through `timeout`), `ContentNegotiation`
  (`json(Json)`), `UserAgent`, `DefaultRequest`, `HttpRequestRetry` (`retry_on_server_errors(max_retries)`,
  `retry_on_exception`, `exponential_delay()`), `HttpRedirect` (`check_http_method`, `allow_https_downgrade`: false
  and only meaningful with `allow_insecure_http`), `Logging` (to KompozR's log, headers' values of
  `Authorization`/`Cookie` hidden). Config: `expect_success` (Ktor's default false), `follow_redirects` (true),
  `allow_insecure_http` (KompozR's, false).
- `HttpClient` is `Clone` (shared), `Send + Sync`; its calls run on the coroutines (`Dispatchers.IO`'s workers for
  the blocking exchange), any thread may await them; `close()` refuses new calls and cancels running ones.

### 3.3 Errors (Ktor's exceptions)

```rust
pub enum HttpException {
    ClientRequest(HttpResponse),     // 4xx with expect_success (ClientRequestException)
    ServerResponse(HttpResponse),    // 5xx with expect_success (ServerResponseException)
    RedirectResponse(HttpResponse),  // 3xx not followed, with expect_success
    RequestTimeout, ConnectTimeout, SocketTimeout,     // HttpRequestTimeoutException, ConnectTimeoutException, SocketTimeoutException
    InsecureUrl(String),             // KompozR's: http:// without allow_insecure_http
    UnsupportedMethod(HttpMethod),
    Serialization(SerializationException),             // body::<T>() / set_body(T)
    Io(String),                      // no connection, DNS, TLS, the connection dropped
    NoEngine(String),                // no libcurl on this Linux; a platform without a client
    Cancelled,
}
```

In Kotlin syntax they are thrown as Ktor's exceptions (`catch (e: ClientRequestException) { e.response.status }`).

### 3.4 Engines

`HttpClientEngine` (Ktor's interface): `execute(request: HttpRequestData) -> HttpResponseData` with a streamed
body. `HttpClient::new` takes the platform's; `HttpClient::with_engine(engine, |c| …)` another:

- **The platform's**: the core layer (section 2) on a worker.
- **The web's**: the library's JS module (`[package.metadata.kompoz.web] module = "src/web/http.js"`): `fetch`
  with an `AbortController` (cancel and the request timeout), the body read from `response.body`'s
  `ReadableStream`, `redirect: "follow"` with the final `response.url`'s scheme checked (`"manual"` when not
  following); a request body as bytes (`fetch` streams no uploads in every browser: `onUpload` is told once, at the
  end), CORS the browser's. A limit of the web, said in docs/limits.md.
- **`MockEngine`** (ktor-client-mock's): `MockEngine(|request| respond(content, status, headers))`,
  `respond_error`, `respond_ok`, the requests recorded (`engine.request_history`). Always there (a few hundred
  lines, no dependency): tests of apps and of the updater use it with no network and no plain-HTTP exception.

## 4. Cookies: `HttpCookies`

Ktor's plugin and its two storages, plus a persistent storage of KompozR's:

```kotlin
val client = HttpClient {
    install(HttpCookies) { storage = AcceptAllCookiesStorage() }            // Ktor's default: in memory
}
val persistent = HttpClient {
    install(HttpCookies) { storage = PersistentCookiesStorage("session") }   // KompozR's: kept across launches
}
val fixed = HttpClient {
    install(HttpCookies) { storage = ConstantCookiesStorage(Cookie("lang", "tr", domain = "example.com")) }
}
val cookies: List<Cookie> = client.cookies("https://example.com/")
```

```rust
let client = HttpClient::new(|c| c.install(HttpCookies, |k| k.storage = Box::new(AcceptAllCookiesStorage::new())));
let persistent = HttpClient::new(|c| c.install(HttpCookies, |k| k.storage = Box::new(PersistentCookiesStorage::new("session"))));
let cookies: Vec<Cookie> = client.cookies("https://example.com/").await;

pub trait CookiesStorage: Send + Sync {                       // Ktor's interface
    fn get(&self, request_url: &Url) -> BoxFuture<'_, Vec<Cookie>>;
    fn add_cookie(&self, request_url: &Url, cookie: Cookie) -> BoxFuture<'_, ()>;
    fn close(&self) {}
}
pub struct Cookie {
    pub name: String, pub value: String, pub encoding: CookieEncoding, pub max_age: Option<i64>,
    pub expires: Option<GMTDate>, pub domain: Option<String>, pub path: Option<String>,
    pub secure: bool, pub http_only: bool, pub extensions: Vec<(String, Option<String>)>,
}
```

- **RFC 6265.** `Set-Cookie` is parsed with every attribute. `Max-Age` wins over `Expires`, and dates are read in
  RFC 6265's lenient grammar. A cookie is host-only unless `Domain` is given. Domains and paths are matched.
  `Secure` cookies go only over https, and expired ones are dropped. A `Domain` that isn't the request host or a
  parent of it is refused. `SameSite` is kept as an extension (a client makes no cross-site requests).
- **No public suffix list.** Ktor's storage has none either. A domain cookie for a bare top-level domain such as
  `com` is refused. docs/limits.md says so.
- **`PersistentCookiesStorage(name)`** keeps the cookies in a Preferences DataStore of that name. It is behind
  kompoz-http's feature `persistent-cookies` (kompoz-datastore), which the umbrella enables when an app has both
  `http` and `datastore`. Session cookies (no `Max-Age`/`Expires`) stay in memory only. Expired cookies are dropped
  as it loads.
- **The plugin is the only cookie jar.** The core layer turns each platform's own cookie handling off:
  - WinHTTP: `WINHTTP_DISABLE_COOKIES`.
  - NSURLSession: `HTTPShouldSetCookies = NO` and no `HTTPCookieStorage`.
  - Android: no `CookieHandler` for HttpURLConnection; HttpEngine built without a cookie store (to verify in H1).
  - libcurl: its cookie engine is never started.
- **The web.** The browser keeps the cookies and hides `Set-Cookie` from scripts. There `HttpCookies` sends what
  its storage has where the browser allows it, and can't read the answers' cookies. Requests carry the browser's
  own cookies through `credentials` (Ktor's `fetchOptions`: `"same-origin"` by default, `"include"` per client).
  In docs/limits.md.

## 5. Authentication: `Auth`

```kotlin
val client = HttpClient {
    install(Auth) {
        bearer {
            loadTokens { tokens.load() }                                   // BearerTokens(access, refresh)?
            refreshTokens {                                                // on a 401: once for every waiting request
                val fresh: TokenInfo = client.submitForm(
                    url = "https://auth.example.com/token",
                    formParameters = parameters {
                        append("grant_type", "refresh_token")
                        append("refresh_token", oldTokens!!.refreshToken!!)
                    },
                ) { markAsRefreshTokenRequest() }.body()
                BearerTokens(fresh.accessToken, oldTokens?.refreshToken).also { tokens.save(it) }
            }
            sendWithoutRequest { request -> request.url.host == "api.example.com" }
        }
        basic {
            credentials { BasicAuthCredentials(username = "ada", password = secrets.password()) }
            realm = "Admin"
        }
    }
}
client.authProvider<BearerAuthProvider>()?.clearToken()                   // after logging out
```

```rust
let client = HttpClient::new(|c| c.install(Auth, |a| {
    a.bearer(|b| {
        b.load_tokens(|| async { store.load() });
        b.refresh_tokens(|params: RefreshTokensParams| async move {
            // params.client, params.old_tokens, params.response
            Some(BearerTokens::new(access, refresh))
        });
        b.send_without_request(|request| request.url.host == "api.example.com");
    });
    a.basic(|b| {
        b.credentials(|| async { Some(BasicAuthCredentials::new("ada", password())) });
        b.realm = Some("Admin".into());
    });
}));
client.auth_provider::<BearerAuthProvider>().map(|p| p.clear_token());
```

- **Ktor's behaviour.**
  - A 401's `WWW-Authenticate` picks the provider by scheme and realm, and the request is sent again once with
    the credentials.
  - A bearer refresh runs once while every request waiting on the same 401 waits for it (one flight).
  - A request marked `markAsRefreshTokenRequest()` is never refreshed itself, so there is no loop.
  - Tokens are cached after `loadTokens` until `clearToken()`.
  - `sendWithoutRequest` sends the credentials up front.
- **Credentials go only over https.** That holds with `allow_insecure_http` too, unless the provider sets
  `allow_insecure = true`. `Logging` hides `Authorization`.
- **Where tokens are kept is the app's choice.** kompoz-secrets is the framework's keychain, and the guide's
  example uses it.
- **Digest.** Ktor's `digest {}` is included too: MD5 and SHA-256 per RFC 7616, with MD5 added to kompoz-crypto.

## 6. WebSockets: `WebSockets`

```kotlin
val client = HttpClient {
    install(WebSockets) {
        pingIntervalMillis = 20_000
        maxFrameSize = 1L shl 20
        contentConverter = KotlinxWebsocketSerializationConverter(Json)
    }
}

client.webSocket("wss://echo.example.com/chat") {                        // DefaultClientWebSocketSession
    send(Frame.Text("hello"))
    sendSerialized(Message("hi"))
    for (frame in incoming) {
        when (frame) {
            is Frame.Text -> println(frame.readText())
            is Frame.Binary -> handle(frame.readBytes())
            else -> {}
        }
    }
    println(closeReason.await())
}

val session = client.webSocketSession("wss://example.com/feed") { header("Authorization", "Bearer $token") }
session.close(CloseReason(CloseReason.Codes.NORMAL, "bye"))
```

```rust
let client = HttpClient::new(|c| c.install(WebSockets, |w| {
    w.ping_interval_millis = Some(20_000);
    w.max_frame_size = 1 << 20;
}));
client.web_socket("wss://echo.example.com/chat", |session| async move {
    session.send(Frame::Text("hello".into())).await?;
    while let Some(frame) = session.incoming.receive().await {
        if let Frame::Text(text) = frame { println!("{text}"); }
    }
    Ok(())
}).await?;
let session = client.web_socket_session("wss://example.com/feed").header("Authorization", bearer).await?;
session.close(CloseReason::new(CloseReasonCodes::Normal, "bye")).await?;
```

- **Ktor's types.**
  - `Frame` (`Text`, `Binary`, `Close`, `Ping`, `Pong`), `CloseReason` and its `Codes`.
  - `DefaultClientWebSocketSession`: `incoming` (a channel), `outgoing`, `send`, `close`, `closeReason`, and
    `sendSerialized`/`receiveDeserialized` through the converter.
  - The `ws`/`wss` helpers and `webSocketSession`.
- **`wss://` only** unless `allow_insecure_http`, which allows `ws://` too.
- Subprotocols go through `header("Sec-WebSocket-Protocol", …)`. Per-message deflate is used where the platform's
  client offers it.
- **The core part**, `kompoz_platform_sys::websocket`: `ws_connect(request, …) -> WsConnection` with
  `send(frame)`, a blocking `receive() -> frame` (on a worker), `close(code, reason)` and cancel. The library's
  session runs it on the workers and feeds the channels. Each platform uses its own client:

| Platform | Client | Without it |
|---|---|---|
| Linux | libcurl's WebSocket API: `curl_ws_recv`, `curl_ws_send`, `curl_ws_meta`, `CURLOPT_CONNECT_ONLY = 2`. It is on by default from libcurl 8.11; a libcurl that has it lists `ws`/`wss` among `curl_version_info`'s protocols and exports `curl_ws_recv` | A libcurl without it (older, or built without): KompozR does RFC 6455's framing itself (the core's `websocket::frame`) over libcurl's own raw connection (`CURLOPT_CONNECT_ONLY = 1`, `curl_easy_send`/`curl_easy_recv`, libcurl 7.18+). The TLS, proxies and certificates stay libcurl's; KompozR writes the upgrade handshake (`Sec-WebSocket-Key`/`Accept`, with SHA-1 added to kompoz-crypto). So WebSockets work with any libcurl. With no libcurl at all, the call fails with `NoEngine`, as HTTP does |
| Windows | WinHTTP's WebSocket: `WinHttpWebSocketCompleteUpgrade`, `…Send`, `…Receive`, `…Close` (Windows 8+) | — (every supported Windows has it) |
| macOS | `NSURLSessionWebSocketTask` (macOS 10.15+) | — |
| Android | Android has no platform WebSocket client: HttpURLConnection and Cronet's HttpEngine have none, and OkHttp isn't used. So: RFC 6455's framing (the core's `websocket::frame`) over `javax.net.ssl.SSLSocket` from `SSLSocketFactory.getDefault()` with `endpointIdentificationAlgorithm = "HTTPS"` (the system's trust store and hostname check). Through an HTTP proxy with `CONNECT` where `ProxySelector.getDefault()` names one. Bytes move by JNI in 64 KiB parts | — |
| Web | the browser's `WebSocket` (the library's JS module) | — |

- **Limits** (docs/limits.md):
  - On the web a WebSocket can't send request headers (the browser's API has none, only subprotocols), and can't
    see pings and pongs (the browser answers them).
  - On Android and on the libcurl fallback there is no per-message deflate: frames go uncompressed and the
    extension isn't offered.
- **The frame codec** covers masking, fragmentation, control frames, the close handshake, the UTF-8 check of text
  and size limits. It is tested against RFC 6455's examples and the Autobahn suite's cases, written into the tests
  by hand (no download).

## 7. Server-sent events: `SSE`

```kotlin
val client = HttpClient {
    install(SSE) { showCommentEvents(); reconnectionTime = 3.seconds; maxReconnectionAttempts = 5 }
}

client.sse("https://example.com/events") {                                // ClientSSESession
    incoming.collect { event: ServerSentEvent -> println("${event.event}: ${event.data}") }
}
val session = client.sseSession("https://example.com/events") { header("Authorization", "Bearer $token") }
```

```rust
let client = HttpClient::new(|c| c.install(SSE, |s| {
    s.show_comment_events();
    s.reconnection_time = Duration::from_secs(3);
    s.max_reconnection_attempts = 5;
}));
client.sse("https://example.com/events", |session| async move {
    let mut incoming = session.incoming();
    while let Some(event) = incoming.next().await {
        println!("{:?}: {:?}", event.event, event.data);
    }
    Ok(())
}).await?;
```

- **No client of its own.** SSE is built on the streaming body (section 3, `prepareGet().execute`) and sends
  `Accept: text/event-stream`.
- **The parser** follows the WHATWG HTML standard's event-stream rules as the body arrives: the fields `data`,
  `event`, `id` and `retry`, comments, CR/LF/CRLF line ends, a BOM. Each event is
  `ServerSentEvent(data, event, id, retry, comments)`, as Ktor's.
- **Reconnection.** A dropped connection reconnects after `reconnectionTime` (or the server's `retry`) with
  `Last-Event-ID`, at most `maxReconnectionAttempts` times. A 204, or an answer that isn't `text/event-stream`,
  ends it with Ktor's `SSEClientException`.
- **Typed events** are read with kompoz-json (`deserialize`, Ktor 3's `sse<T>`).
- **It works on every engine**: the web's (fetch's streamed body) and `MockEngine` included.

## 8. Security defaults

- HTTPS (and `wss://`) only, for every URL and redirect, unless the client sets `allow_insecure_http`.
- Certificates are the platform's (the system's trust store, its proxies).
- Cookies only through `HttpCookies`; the platforms' own jars are off.
- Credentials only over https.
- `Logging` never writes the values of `Authorization`, `Cookie` or `Set-Cookie`.

## 9. Tests

- The core layer on each desktop CI job against a test server of the test's own on 127.0.0.1 (as
  `kompoz-platform/tests/http_images.rs`), with `https_only: false` (the test's own requests only): methods, bodies
  both ways, streamed uploads and downloads with progress, redirects (followed, not, too many, to http refused with
  `https_only`), the three timeouts, cancel mid-body, a body ended early, repeated headers.
- An `https_only` request to `http://127.0.0.1` refused before connecting (no server needed).
- Android: the Kotlin side's unit test where the Android job runs one; the JNI path on the emulator/phone by hand.
- `kompoz-http` against `MockEngine` on every platform: the builders, `DefaultRequest`, `expect_success`, the
  exceptions, `ContentNegotiation` both ways, forms and multipart bytes (compared with Ktor's output for the same
  inputs, written into the test), `HttpRequestRetry`'s delays (virtual time), `onDownload`, channel backpressure,
  cancellation from the coroutine.
- The `.kr` sample of section 3.1 compiled by the samples test; Kotlin index fragments checked (`kotlin-index --check`).
- The web engine: the web job's headless Chrome against the page's own origin.
- **Cookies:** RFC 6265's parsing and matching cases (its examples, dates, domains, paths, `Secure`, expiry,
  refused domains); the persistent store across a reopened DataStore; the platforms' own jars shown off (a test
  server's `Set-Cookie` isn't sent back without the plugin).
- **Auth** against MockEngine:
  - 401, then refresh, then retry; one refresh for many waiting requests; no loop on a refresh request's own 401;
  - `sendWithoutRequest`; Basic's header; Digest's RFC 7616 examples; no credentials over http.
- **WebSockets:**
  - the frame codec: RFC 6455's examples, fragmentation, masking, close codes, bad UTF-8, oversized frames;
  - a test WebSocket server of the test's own on 127.0.0.1 for each desktop client: libcurl's API and its fallback
    (forced by a test switch), WinHTTP, NSURLSession;
  - pings, close handshakes both ways, cancel;
  - Android's path on the emulator or phone by hand; the web's in headless Chrome against a server the test starts.
- **SSE:**
  - the WHATWG parser's cases: multi-line data, comments, `retry`, CRLF, a BOM, an event split across reads;
  - reconnection with `Last-Event-ID` and the server's `retry`, against MockEngine and the 127.0.0.1 server.
- **Android's two HTTP paths:** HttpEngine and HttpURLConnection each tested where the phone or emulator has it;
  PATCH's `UnsupportedMethod` on the latter (forced by a test switch).
