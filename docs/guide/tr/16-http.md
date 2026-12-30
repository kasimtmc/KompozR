# 16. HTTP

`kompoz-http`, KompozR uygulamaları için [Ktor](https://ktor.io/docs/client-create-and-configure.html)'un istemcisidir: Ktor'un ayarları, eklentileri, istek oluşturucuları, yanıtları ve istisnalarıyla bir `HttpClient`. Bir KompozR kütüphanesidir, şemsiye crate'in `http` özelliği. Kotlin yazımında Ktor'un kendi içe aktarmaları adlarını bulur (`import io.ktor.client.*`, `io.ktor.client.request.*`, `io.ktor.http.*` …); Rust'ta adlar `kompoz::http::prelude` içindedir.

Altında platformun kendi istemcisi, çekirdek HTTP katmanınınki vardır: Linux'ta libcurl, Windows'ta WinHTTP, macOS'ta `NSURLSession`, Android'de Cronet'in `HttpEngine`'i (sistemde `HttpEngine` yoksa `HttpURLConnection`), web'de `fetch`. Sertifikalar, vekil sunucular ve HTTP/2 platformundur. Bu katman kendi crate'idir, `kompoz-net`; onu yalnızca ağdan bir şey alan uygulama derler ve taşır: `kompoz-http`, Coil'in ağ görselleri (`kompoz-coil`) ve medya kütüphaneleri onu getirir, Android'de de Gradle modülü `:kompoz-net` (KompozHttp) onunla gelir; `:kompoz-net-websocket` (KompozWebSocket) ise yalnızca uygulamada WebSocket'ler olduğunda gelir: `kompoz-http`'de vardır, ağ görsellerinde ve medya kütüphanelerinde yoktur. Ağdan hiçbir şey almayan bir uygulamada ondan hiçbir şey yoktur; o zaman görsel yükleyicisi http(s) adreslerini yüklemez. İki şey bilerek Ktor'dan farklıdır:

- **Yalnızca HTTPS.** `http://`'ye bir istek ya da oraya bir yönlendirme, istemci `allowInsecureHttp = true` demedikçe (yerel ağdaki bir cihaz) `InsecureUrl` ile başarısız olur. Ktor'un motorları http'ye izin verir.
- **Çağrılar yapıldıkları yerde beklenir.** Bir çağrı Kotlin'de bir `suspend` işlev, Rust'ta bir future'dır ve eşyordamın iş parçacığında beklenir; engelleyen alışveriş kendi iş parçacığında çalışır, gövdesi geldikçe aktarılır. Bir eşyordamın iptali, Ktor'daki gibi isteğini iptal eder.

## Bir istemci ve eklentileri

Bir istemci bir kez yapılır ve paylaşılır (bir kopyası aynı istemcidir, her iş parçacığı kullanabilir); `close()` yeni çağrıları reddeder, çalışanları iptal eder. `HttpClient { … }` platformun motorunu alır; `HttpClient(engine) { … }` başka birini, bir uygulamanın testleri ona böyle bir `MockEngine` verir (aşağıda). Bloğu eklentileri Ktor'un adları ve alanlarıyla kurar:

- `HttpTimeout`: isteğin tamamı, bağlantı, iki yönde de hiç bayt gelmeyen süre (istek başına da: `timeout { … }`).
- kompoz-json'un `Json`'uyla `ContentNegotiation`: `@Serializable` bir sınıf (Rust'ta `#[derive(Serializable)]`) `setBody` ile gönderilir, `body()` ile okunur.
- `UserAgent`, `DefaultRequest` (her istek için bir temel URL ve başlıklar), `HttpRequestRetry`, `HttpRedirect` (varsayılan olarak kurulu), `Logging` (`Authorization`, `Cookie` ve `Set-Cookie` değerleri asla yazılmaz) ve `HttpCallValidator`.
- `expectSuccess = true` bir 4xx yanıtını Ktor'un `ClientRequestException`'ı, bir 5xx'i `ServerResponseException` yapar; Rust'ta bunlar `HttpException`'ın `ClientRequest` ve `ServerResponse`'udur, yanıt içlerindedir.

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

Bir Kotlin `catch (e: ClientRequestException)`'ı, Rust çağrısının `Err(HttpException::ClientRequest(…))` olarak döndürdüğünü yakalar: Ktor türündeki bir istisna Kotlin'de fırlatılır, Rust'ta `Result`'ın hatasıdır.

JSON dışındaki gövdeler: metin, baytlar, akıtılan bir dosya (`LocalFileContent`), bir `ByteReadChannel`, bir form (`submitForm`, `FormDataContent`) ve çok parçalı bir form (`formData { … }` ile `submitFormWithBinaryData`). `prepareGet(url).execute { response -> … }` yanıtı bütün okumak yerine `bodyAsChannel()` ile akıtır; ilerlemeyi `onDownload { sent, total -> … }` ve `onUpload` söyler. kompoz-http'nin kendi örnekleri her birini gösterir.

## Çerezler ve kimlik doğrulama

`HttpCookies` istemcinin çerez kavanozudur (RFC 6265: alan adları, yollar, `Secure`, süre dolumu). Deposu bellekte `AcceptAllCookiesStorage()` (Ktor'un varsayılanı), sabit `ConstantCookiesStorage(…)` ya da KompozR'ın `PersistentCookiesStorage("ad")`'ıdır; sonuncusu, uygulamada `datastore` da varsa çerezleri o adda bir Preferences DataStore'da açılışlar arasında saklar (oturum çerezleri bellekte kalır). `client.cookies(url)` o URL'ye bir isteğin göndereceği çerezleri verir. Platformların kendi çerez işleyişi kapalıdır: tek kavanoz `HttpCookies`'tir.

`Auth` bir 401'i kimlik bilgileriyle yanıtlar ve isteği yeniden gönderir:

- **`bearer`**: `loadTokens` saklanan belirteçleri verir (`clearToken()`'a dek önbellekte kalır); `refreshTokens` aynı 401'i bekleyen her istek için bir kez yenilerini ister, kendi isteği `markAsRefreshTokenRequest()` ile işaretlenir, böylece kendisi asla yenilenmez; `sendWithoutRequest` belirteci herhangi bir 401'den önce gönderir.
- **`basic`** ve **`digest`** (RFC 7616, MD5 ve SHA-256): `credentials { … }`, yalnızca onu yanıtlamak için bir `realm`.
- Kimlik bilgileri, sağlayıcı izin vermedikçe `allowInsecureHttp` ile bile yalnızca HTTPS üzerinden gider. Belirteçlerin nerede saklanacağı uygulamanın seçimidir: kompoz-secrets'ın deposu platformun anahtarlığıdır.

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

Oturum kapandıktan sonra `client.authProvider<BearerAuthProvider>()?.clearToken()` (Rust'ta `client.auth_provider::<BearerAuthProvider>()`) sonraki isteğin belirteçleri yeniden yüklemesini sağlar.

## WebSocket'ler

`WebSockets` eklentisi `webSocket(url) { … }` (oturum bloktan sonra kapanır), `ws` ve `wss` ile kendi başına bir oturum için `webSocketSession(url)`'i verir. Oturum Ktor'un `DefaultClientWebSocketSession`'ıdır: `incoming` ve `outgoing` (çerçeve kanalları), `send`, `close(reason)`, `closeReason` ve bir `contentConverter` ile `@Serializable` değerlerin `sendSerialized` / `receiveDeserialized`'ı. `allowInsecureHttp` olmadıkça yalnızca `wss://`; bir alt protokol `header("Sec-WebSocket-Protocol", …)` ile önerilir.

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

Her platformun kendi WebSocket istemcisi kullanılır: libcurl'ün WebSocket API'si (sistemin libcurl'ü daha eskiyse libcurl'ün bağlantısı üzerinde KompozR'ın RFC 6455 çerçevelemesi), WinHTTP'ninki, `NSURLSessionWebSocketTask`, tarayıcının `WebSocket`'i; hiç istemcisi olmayan Android'de sistemin TLS soketi üzerinde KompozR'ın çerçevelemesi. Bir ileti bütün gelir; ping'ler `pingIntervalMillis` aralığıyla gönderilir ve gelmeyen bir pong oturumu bitirir.

## Sunucunun gönderdiği olaylar

`SSE`, sunucunun gönderdiği olayların akışını her motorun akan gövdesi üzerinde okur: `sse(url) { … }` ya da `sseSession(url)`; `incoming`'i bir `ServerSentEvent` akışıdır (`data`, `event`, `id`, `retry`, yorumlar). Kopan bir akış `reconnectionTime`'dan (ya da sunucunun kendi `retry`'ından) sonra `Last-Event-ID` ile yeniden açılır, art arda en çok `maxReconnectionAttempts` kez; bir 204 ya da `text/event-stream` olmayan bir yanıt onu Ktor'un `SSEClientException`'ıyla bitirir. `typed<T>(event)` bir olayın verisini kompoz-json ile okur.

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

## Motorlar ve testler

`MockEngine` Ktor'un test motorudur, hep vardır (ağ yok, düz HTTP istisnası yok): işleyicisi her isteği `respond(content, status, headers)`, `respondOk` ya da `respondError` ile yanıtlar, `requestHistory` gönderileni saklar. `MockEngine::web_socket` (KompozR'ınki: Ktor'un sahtesinde yoktur) bir WebSocket sunucusunu oynar. Kılavuzun testleri yukarıdaki her örneği bir tanesine karşı çalıştırır; bir Rust testinden:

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

Uygulamanın kendi motoru `HttpClientEngine`'i uygular (`execute`, WebSocket'ler için `web_socket`).

Platformların yapamadıkları (`HttpEngine`'i olmayan bir Android'de PATCH, web'in yüklemeleri, çerezleri ve WebSocket başlıkları, genel sonek listesinin olmaması) [bilinen sınırlarda](../../limits.tr.md#http-istemcisi-kompoz-http).
