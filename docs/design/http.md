# Design: `kompoz-http`, Ktor's client for KompozR apps, and the core HTTP layer under it

Status: **design, decisions taken** (the user: a public HTTP library comes now, with the updater). Nothing is
implemented yet. The updater's design is [updater.md](updater.md); the work packages of both are in its section 12.

## 1. Split

| Crate | Kind | What it has |
|---|---|---|
| `kompoz-platform-sys` (core) | the core HTTP layer, `kompoz_platform_sys::http` | one blocking request/stream call over each native platform's own client: libcurl (Linux, loaded at run time), WinHTTP (Windows), NSURLSession (macOS, moved here from kompoz-media), HttpURLConnection (Android, through `KompozContent`). Methods, headers, a request body (bytes or streamed), the response streamed, progress both ways, cancel, timeouts, HTTPS only unless asked. The image loader's `http_get` and the media modules' `MediaHttp` become thin wrappers over it |
| `kompoz-http` (library, feature `http`) | the public client | Ktor's client API: `HttpClient`, its config and plugins (`HttpTimeout`, `ContentNegotiation` with kompoz-json, `UserAgent`, `DefaultRequest`, `HttpRequestRetry`), request builders, `HttpResponse`, `HttpStatement` for streaming, `ByteReadChannel`, `onDownload`/`onUpload`, forms and multipart, the exceptions. Engines: the platform's (the core layer above), the web's (`fetch`, the library's own JS module), and `MockEngine` for tests |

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
| Android | HttpURLConnection | `KompozContent.httpOpen(request bytes) → handle`, `httpWrite(handle, bytes)`, `httpHead(handle) → head bytes`, `httpRead(handle, buffer) → count`, `httpClose(handle)` (redirects followed by hand, each hop's scheme checked, at most `max_redirects`); JNI from the worker in 64 KiB parts; `disconnect()` on cancel; `setFixedLengthStreamingMode`/`setChunkedStreamingMode` for uploads. HttpURLConnection can't send PATCH (its `setRequestMethod` refuses it): `UnsupportedMethod` (section 6, question for the lead) |
| Web | none in the core | the library's fetch engine (section 3.5) |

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

## 4. Security defaults

HTTPS only for every URL and redirect unless the client sets `allow_insecure_http`; certificates are the
platform's (system trust store, its proxies). No cookie store (not in Ktor's defaults either; `HttpCookies` is a
later plugin: section 6). `Logging` never writes credentials.

## 5. Tests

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

## 6. For the lead (not the user)

- **PATCH on Android**: HttpURLConnection refuses it. Either `UnsupportedMethod` there (limits.md), or the
  platform's own Cronet, `android.net.http.HttpEngine` (API 34+, and Android 11+ through SDK extension 7), with
  HttpURLConnection below it: PATCH, HTTP/2 and HTTP/3 where available, ≈300 more lines of Kotlin. Proposed: HttpEngine
  where present, HttpURLConnection otherwise.
- **Cookies, auth plugins, WebSockets, SSE**: not in this stage (Ktor's `HttpCookies`, `Auth`, `WebSockets`,
  `SSE`): listed in docs/limits.md as later work, unless wanted now.
