# 16. HTTP

`kompoz-http` is [Ktor](https://ktor.io/docs/client-create-and-configure.html)'s client for KompozR apps: an `HttpClient` with Ktor's settings, plugins, request builders, responses and exceptions. It is a KompozR library, the umbrella's feature `http`. In Kotlin's syntax Ktor's own imports find its names (`import io.ktor.client.*`, `io.ktor.client.request.*`, `io.ktor.http.*` …); in Rust they are in `kompoz::http::prelude`.

Underneath is the platform's own client, the core HTTP layer's: libcurl on Linux, WinHTTP on Windows, `NSURLSession` on macOS, Cronet's `HttpEngine` on Android (or `HttpURLConnection` where the system has no `HttpEngine`), `fetch` on the web. Certificates, proxies and HTTP/2 are the platform's. That layer is a crate of its own, `kompoz-net`, which only an app that fetches builds and ships: `kompoz-http`, Coil's network images (`kompoz-coil`) and the media libraries bring it, and on Android its Gradle module `:kompoz-net` (KompozHttp) comes with it, and `:kompoz-net-websocket` (KompozWebSocket) only where the app has WebSockets: `kompoz-http` has them, network images and the media libraries don't. An app that fetches nothing carries none of it, and its image loader then loads no http(s) URL. Two things differ from Ktor on purpose:

- **HTTPS only.** A request to `http://`, or a redirect to it, fails with `InsecureUrl` unless the client sets `allowInsecureHttp = true` (a device on the LAN). Ktor's engines allow http.
- **Calls are awaited where they are made.** A call is a `suspend` function in Kotlin and a future in Rust, awaited on the coroutine's thread; the blocking exchange runs on a thread of its own, its body handed over as it comes. A coroutine's cancellation cancels its request, as in Ktor.

## A client and its plugins

A client is made once and shared (a clone is the same client, any thread may use it); `close()` refuses new calls and cancels the running ones. `HttpClient { … }` takes the platform's engine; `HttpClient(engine) { … }` another one, which is how an app's tests give it a `MockEngine` (below). Its block installs plugins with Ktor's names and fields:

- `HttpTimeout`: the whole request, the connection, the time with no byte either way (per request too, `timeout { … }`).
- `ContentNegotiation` with kompoz-json's `Json`: a `@Serializable` class (`#[derive(Serializable)]` in Rust) sent with `setBody` and read with `body()`.
- `UserAgent`, `DefaultRequest` (a base URL and headers for every request), `HttpRequestRetry`, `HttpRedirect` (installed by default), `Logging` (the values of `Authorization`, `Cookie` and `Set-Cookie` never written) and `HttpCallValidator`.
- `expectSuccess = true` makes a 4xx answer Ktor's `ClientRequestException` and a 5xx `ServerResponseException`; in Rust they are `HttpException`'s `ClientRequest` and `ServerResponse`, the response in them.

<!-- example: kr/http/github.kr -->
```kotlin
package guide.http

import io.ktor.client.*
import io.ktor.client.call.*
import io.ktor.client.engine.*
import io.ktor.client.plugins.*
import io.ktor.client.plugins.contentnegotiation.*
import io.ktor.client.request.*
import io.ktor.http.*
import io.ktor.serialization.kotlinx.json.*
import kotlinx.serialization.*
import kotlinx.serialization.json.*

// A release as GitHub's API answers it: the fields the app reads, the others ignored.
@Serializable
data class Release(val tag_name: String, val name: String = "", val prerelease: Boolean = false)

// The app's client of GitHub's API. In the app its engine is the platform's own (`HttpClient { … }` makes that one);
// its tests give it a MockEngine.
fun githubClient(engine: HttpClientEngine): HttpClient = HttpClient(engine) {
    expectSuccess = true
    install(HttpTimeout) {
        requestTimeoutMillis = 30_000
        connectTimeoutMillis = 15_000
    }
    install(ContentNegotiation) { json(Json { ignoreUnknownKeys = true }) }
    install(UserAgent) { agent = "Notes/1.2.0" }
    defaultRequest {
        url("https://api.github.com/")
        header(HttpHeaders.Accept, "application/vnd.github+json")
    }
}

// The newest release of `repository` ("owner/repo"): GitHub's answer read as a Release.
suspend fun latestRelease(client: HttpClient, repository: String): Release =
    client.get("repos/$repository/releases/latest").body()

// What the app says of it: the release, or why there is none (a 4xx is Ktor's ClientRequestException).
suspend fun releaseText(client: HttpClient, repository: String): String =
    try {
        val release = latestRelease(client, repository)
        "${release.tag_name}: ${release.name}"
    } catch (e: ClientRequestException) {
        "No release (${e.response?.status?.value})"
    }
```

<!-- example: rs/http/github.rs -->
```rust
use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use kompoz::prelude::*;
use std::sync::Arc;

// A release as GitHub's API answers it: the fields the app reads, the others ignored.
#[derive(Serializable, Clone, Debug, PartialEq)]
pub struct Release {
    pub tag_name: String,
    #[default_value]
    pub name: String,
    #[default_value]
    pub prerelease: bool,
}

// The app's client of GitHub's API. In the app its engine is the platform's own (`HttpClient::new(|c| …)` makes
// that one); its tests give it a MockEngine.
pub fn github_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.expect_success = true;
        c.install(HttpTimeout, |t| {
            t.request_timeout_millis = Some(30_000);
            t.connect_timeout_millis = Some(15_000);
        });
        c.install(ContentNegotiation, |n| {
            n.json(Json::new(|j| j.ignore_unknown_keys = true));
        });
        c.install(UserAgent, |u| u.agent = "Notes/1.2.0".into());
        c.default_request(|d| {
            d.url("https://api.github.com/");
            d.header(HttpHeaders::Accept, "application/vnd.github+json");
        });
    })
}

// The newest release of `repository` ("owner/repo"): GitHub's answer read as a Release.
pub async fn latest_release(client: &HttpClient, repository: &str) -> Result<Release, HttpException> {
    client.get(format!("repos/{repository}/releases/latest")).await?.body().await
}

// What the app says of it: the release, or why there is none (a 4xx is Ktor's ClientRequestException).
pub async fn release_text(client: &HttpClient, repository: &str) -> Result<String, HttpException> {
    match latest_release(client, repository).await {
        Ok(release) => Ok(format!("{}: {}", release.tag_name, release.name)),
        Err(e @ HttpException::ClientRequest(_)) => {
            Ok(format!("No release ({})", e.response().map_or(0, |r| r.status.value)))
        }
        Err(e) => Err(e),
    }
}
```

A Kotlin `catch (e: ClientRequestException)` catches what the Rust call returns as `Err(HttpException::ClientRequest(…))`: an exception of Ktor's type is thrown in Kotlin and is the `Result`'s error in Rust.

Bodies besides JSON: text, bytes, a file streamed (`LocalFileContent`), a `ByteReadChannel`, a form (`submitForm`, `FormDataContent`) and a multipart form (`submitFormWithBinaryData` with `formData { … }`). `prepareGet(url).execute { response -> … }` streams the answer through `bodyAsChannel()` instead of reading it whole, with `onDownload { sent, total -> … }` and `onUpload` telling the progress. kompoz-http's own samples show each of them.

## Cookies and authentication

`HttpCookies` is the client's cookie jar (RFC 6265: domains, paths, `Secure`, expiry). Its storage is `AcceptAllCookiesStorage()` in memory (Ktor's default), `ConstantCookiesStorage(…)` fixed, or KompozR's `PersistentCookiesStorage("name")`, kept across launches in a Preferences DataStore of that name when the app has `datastore` too (session cookies stay in memory). `client.cookies(url)` gives the cookies a request to that URL would send. The platforms' own cookie handling is off: `HttpCookies` is the only jar.

`Auth` answers a 401 with credentials and sends the request again:

- **`bearer`**: `loadTokens` gives the saved tokens (cached until `clearToken()`); `refreshTokens` asks for new ones once for every request waiting on the same 401, its own request marked `markAsRefreshTokenRequest()` so that it is never refreshed itself; `sendWithoutRequest` sends the token before any 401.
- **`basic`** and **`digest`** (RFC 7616, MD5 and SHA-256): `credentials { … }`, a `realm` to answer only that one.
- Credentials go only over HTTPS, even with `allowInsecureHttp`, unless the provider allows it. Where the tokens are kept is the app's choice: kompoz-secrets' store is the platform's keychain.

<!-- example: kr/http/account.kr -->
```kotlin
package guide.http

import io.ktor.client.*
import io.ktor.client.call.*
import io.ktor.client.engine.*
import io.ktor.client.plugins.auth.*
import io.ktor.client.plugins.auth.providers.*
import io.ktor.client.plugins.cookies.*
import io.ktor.client.request.*
import io.ktor.client.statement.*
import io.ktor.http.*

// A client of an account's API: its cookies kept as a browser keeps them (in memory), its requests signed with a
// bearer token, a fresh one asked for when the server answers 401.
fun accountClient(engine: HttpClientEngine): HttpClient = HttpClient(engine) {
    install(HttpCookies) { storage = AcceptAllCookiesStorage() }
    install(Auth) {
        bearer {
            // (the tokens the app saved, kompoz-secrets' store in a real app)
            loadTokens { BearerTokens("saved-access", "saved-refresh") }
            // (once for every request waiting on the same 401; the refresh's own request is never refreshed)
            refreshTokens { params ->
                val refreshToken = params.oldTokens?.refreshToken ?: ""
                val fresh = params.client.post("https://auth.example.com/token") {
                    markAsRefreshTokenRequest()
                    contentType(ContentType.Application.FormUrlEncoded)
                    setBody("grant_type=refresh_token&refresh_token=$refreshToken")
                }.bodyAsText()
                BearerTokens(fresh, refreshToken)
            }
        }
    }
}

// The account's name, and how many cookies the server set on the way.
suspend fun accountName(client: HttpClient): String {
    val name = client.get("https://api.example.com/me").bodyAsText()
    val cookies = client.cookies("https://api.example.com/")
    return "$name, cookies: ${cookies.size}"
}
```

<!-- example: rs/http/account.rs -->
```rust
use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use std::sync::Arc;

// A client of an account's API: its cookies kept as a browser keeps them (in memory), its requests signed with a
// bearer token, a fresh one asked for when the server answers 401.
pub fn account_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.install(HttpCookies, |k| k.set_storage(AcceptAllCookiesStorage::new()));
        c.install(Auth, |a| {
            a.bearer(|b| {
                // (the tokens the app saved, kompoz-secrets' store in a real app)
                b.load_tokens(|| async { Some(BearerTokens::new("saved-access", Some("saved-refresh".into()))) });
                // (once for every request waiting on the same 401; the refresh's own request is never refreshed)
                b.refresh_tokens(|params: RefreshTokensParams| async move {
                    let refresh_token = params.old_tokens.as_ref()?.refresh_token.clone().unwrap_or_default();
                    let mut request = params.client.post("https://auth.example.com/token");
                    request.mark_as_refresh_token_request();
                    let fresh = request
                        .content_type(ContentTypeApplication::FormUrlEncoded)
                        .set_body(format!("grant_type=refresh_token&refresh_token={refresh_token}"))
                        .await
                        .ok()?
                        .body_as_text()
                        .await
                        .ok()?;
                    Some(BearerTokens::new(fresh, Some(refresh_token)))
                });
            });
        });
    })
}

// The account's name, and how many cookies the server set on the way.
pub async fn account_name(client: &HttpClient) -> Result<String, HttpException> {
    let name = client.get("https://api.example.com/me").await?.body_as_text().await?;
    let cookies = client.cookies("https://api.example.com/").await;
    Ok(format!("{name}, cookies: {}", cookies.len()))
}
```

After logging out, `client.authProvider<BearerAuthProvider>()?.clearToken()` (`client.auth_provider::<BearerAuthProvider>()` in Rust) makes the next request load the tokens again.

## WebSockets

The `WebSockets` plugin gives `webSocket(url) { … }` (the session closed after the block), `ws` and `wss`, and `webSocketSession(url)` for a session of its own. The session is Ktor's `DefaultClientWebSocketSession`: `incoming` and `outgoing` (channels of frames), `send`, `close(reason)`, `closeReason`, and, with a `contentConverter`, `sendSerialized` / `receiveDeserialized` of `@Serializable` values. `wss://` only unless `allowInsecureHttp`; a subprotocol is offered with `header("Sec-WebSocket-Protocol", …)`.

<!-- example: kr/http/chat.kr -->
```kotlin
package guide.http

import io.ktor.client.*
import io.ktor.client.engine.*
import io.ktor.client.plugins.websocket.*
import io.ktor.serialization.kotlinx.*
import io.ktor.websocket.*
import kotlinx.serialization.*
import kotlinx.serialization.json.*

@Serializable
data class ChatMessage(val text: String)

// A client of a chat's WebSocket: a ping every 20 s (no pong within 15 s ends the session), messages as JSON.
fun chatClient(engine: HttpClientEngine): HttpClient = HttpClient(engine) {
    install(WebSockets) {
        pingIntervalMillis = 20_000
        contentConverter = KotlinxWebsocketSerializationConverter(Json)
    }
}

// One question asked over the chat's WebSocket, its answer read back; the session is closed after the block.
// (The session is the block's parameter here: Ktor's block has it as its receiver.)
suspend fun ask(client: HttpClient, question: String): String {
    var answer = ""
    client.wss("wss://chat.example.com/ask") { session ->
        session.sendSerialized(ChatMessage(question))
        val reply: ChatMessage = session.receiveDeserialized()
        answer = reply.text
    }
    return answer
}
```

<!-- example: rs/http/chat.rs -->
```rust
use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use kompoz::prelude::*;
use std::sync::Arc;

#[derive(Serializable, Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub text: String,
}

// A client of a chat's WebSocket: a ping every 20 s (no pong within 15 s ends the session), messages as JSON.
pub fn chat_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.install(WebSockets, |w| {
            w.ping_interval_millis = Some(20_000);
            w.set_content_converter(Some(KotlinxWebsocketSerializationConverter::new(Json)));
        });
    })
}

// One question asked over the chat's WebSocket, its answer read back; the session is closed after the block.
pub async fn ask(client: &HttpClient, question: &str) -> Result<String, HttpException> {
    let question = question.to_string();
    client
        .wss("wss://chat.example.com/ask", |session| async move {
            session.send_serialized(ChatMessage { text: question }).await?;
            let reply: ChatMessage = session.receive_deserialized().await?;
            Ok(reply.text)
        })
        .await
}
```

Each platform's own WebSocket client is used: libcurl's WebSocket API (or KompozR's RFC 6455 framing over libcurl's connection where the system's libcurl is older), WinHTTP's, `NSURLSessionWebSocketTask`, the browser's `WebSocket`; on Android, which has none, KompozR's framing over the system's TLS socket. A message comes whole; pings are sent at `pingIntervalMillis` and a missing pong ends the session.

## Server-sent events

`SSE` reads a stream of server-sent events on the streaming body of any engine: `sse(url) { … }` or `sseSession(url)`, its `incoming` a flow of `ServerSentEvent` (`data`, `event`, `id`, `retry`, comments). A dropped stream is opened again after `reconnectionTime` (or the server's own `retry`) with `Last-Event-ID`, at most `maxReconnectionAttempts` times in a row; a 204, or an answer that isn't `text/event-stream`, ends it with Ktor's `SSEClientException`. `typed<T>(event)` reads an event's data with kompoz-json.

<!-- example: kr/http/prices.kr -->
```kotlin
package guide.http

import io.ktor.client.*
import io.ktor.client.engine.*
import io.ktor.client.plugins.sse.*
import io.ktor.sse.*
import kotlinx.serialization.*
import kotlin.time.Duration.Companion.seconds

@Serializable
data class Price(val symbol: String, val value: Double)

// A client of a stream of server-sent events: a dropped connection is opened again after 3 s (or the server's own
// `retry`) with the last event's id, five times in a row at most.
fun pricesClient(engine: HttpClientEngine): HttpClient = HttpClient(engine) {
    install(SSE) {
        reconnectionTime = 3.seconds
        maxReconnectionAttempts = 5
    }
}

// The prices the stream sends until its `end` event, each event's data read as a Price.
// (The session is the block's parameter here: Ktor's block has it as its receiver.)
suspend fun prices(client: HttpClient): List<String> {
    val seen = mutableListOf<String>()
    client.sse("https://prices.example.com/stream") { session ->
        session.incoming.collect { event ->
            if (event.event == "end") {
                session.close()
            } else {
                val price: Price? = session.typed<Price>(event).data
                if (price != null) seen.add("${price.symbol} ${price.value}")
            }
        }
    }
    return seen
}
```

<!-- example: rs/http/prices.rs -->
```rust
use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use kompoz::prelude::*;
use std::sync::Arc;
use std::time::Duration;

#[derive(Serializable, Clone, Debug, PartialEq)]
pub struct Price {
    pub symbol: String,
    pub value: f64,
}

// A client of a stream of server-sent events: a dropped connection is opened again after 3 s (or the server's own
// `retry`) with the last event's id, five times in a row at most.
pub fn prices_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.install(SSE, |s| {
            s.set_reconnection_time(Duration::from_secs(3));
            s.max_reconnection_attempts = 5;
        });
    })
}

// The prices the stream sends until its `end` event, each event's data read as a Price.
pub async fn prices(client: &HttpClient) -> Result<Vec<String>, HttpException> {
    client
        .sse("https://prices.example.com/stream", |session| async move {
            let mut seen = Vec::new();
            let mut incoming = session.incoming();
            while let Some(event) = incoming.next().await {
                if event.event.as_deref() == Some("end") {
                    session.close();
                } else if let Some(price) = session.typed::<Price>(&event)?.data {
                    seen.push(format!("{} {}", price.symbol, price.value));
                }
            }
            Ok(seen)
        })
        .await
}
```

## Engines and tests

`MockEngine` is Ktor's test engine, always there (no network, no plain-HTTP exception): its handler answers each request with `respond(content, status, headers)`, `respondOk` or `respondError`, and `requestHistory` keeps what was sent. `MockEngine::web_socket` (KompozR's: Ktor's mock has none) plays a WebSocket's server. The guide's tests run every example above against one; from a Rust test:

```rust
let engine = MockEngine::new(|request| async move {
    assert_eq!(request.url.encoded_path, "/repos/kasimtmc/Notes/releases/latest");
    Ok(respond(r#"{"tag_name":"v1.3.0"}"#, HttpStatusCode::OK, headers_of([(HttpHeaders::ContentType, "application/json")])))
});
let client = github_client(Arc::new(engine.clone()));
let release = kompoz::resources::run_blocking(latest_release(&client, "kasimtmc/Notes"))?;
assert_eq!(release.tag_name, "v1.3.0");
assert_eq!(engine.request_history().len(), 1);
```

An engine of the app's own implements `HttpClientEngine` (`execute`, and `web_socket` for WebSockets).

What the platforms can't do (a PATCH on an Android without `HttpEngine`, the web's uploads, cookies and WebSocket headers, no public suffix list) is in [the known limits](../../limits.md#http-client-kompoz-http).
