# HTTP istemcisi: KompozR'da Ktor'un API'si

`kompoz-http` (`http` özelliği) Ktor'un istemcisidir: aynı sınıflar, işlevler, eklentiler ve istisnalar; Kotlin
yazımında Ktor'un içe aktarmalarıyla, Rust'ta `kompoz::http::prelude::*` ile yazılır. Bu sayfa Ktor'un her adının
burada nasıl olduğunu anlatır; kılavuzun "HTTP" bölümü onları iş başında gösterir. In English:
[http-client.md](../en/http-client.md).

## İstemci

| Ktor | Kotlin yazımı | Rust |
|---|---|---|
| `HttpClient { … }` | aynısı | `HttpClient::new(\|c\| …)` (`HttpClient::default()`: `HttpClient()`) |
| `HttpClient(engine) { … }` | aynısı (`engine: HttpClientEngine`) | `HttpClient::with_shared_engine(Arc<dyn HttpClientEngine>, \|c\| …)`, `HttpClient::with_engine(engine, \|c\| …)` |
| `expectSuccess`, `followRedirects` | aynısı | `c.expect_success`, `c.follow_redirects` |
| — (Ktor'un motorları http'ye izin verir) | `allowInsecureHttp = true` | `c.allow_insecure_http = true` |
| `install(Plugin) { … }` | aynısı | `c.install(Plugin, \|config\| …)` |
| `defaultRequest { … }` | aynısı | `c.default_request(\|d\| …)` |
| `client.close()` | aynısı | `client.close()`: yeni çağrılar reddedilir, çalışanlar iptal edilir |

Bir istemci `Clone`'dur (paylaşılır) ve `Send + Sync`'tir. Her çağrı Kotlin'de bir `suspend` işlev, Rust'ta bir
future'dır, yapıldığı yerde beklenir.

## İstekler ve yanıtlar

- `get`, `post`, `put`, `patch`, `delete`, `head`, `options`, `request(method)` bir istek oluşturucu verir, beklenince
  gönderilir. Ktor'un bloğu Kotlin'in sondaki lambdasıdır; Rust'ta yöntemleri zincirlenir (`header`, `headers`,
  `parameter`, `url`, `content_type`, `accept`, `set_body`, `timeout`, `on_download`, `on_upload`, `basic_auth`,
  `bearer_auth`) ya da `apply(|r| …)` bloğu alır.
- `prepareGet` … `prepareRequest` bir `HttpStatement` verir: `execute { response -> … }` gövdeyi akıtır, yanıt
  bloktan sonra kapanır.
- `submitForm(url, parameters, encodeInQuery)` ve `submitFormWithBinaryData(url, formData)`; gövdeler: metin,
  baytlar, `LocalFileContent`, `ByteReadChannel`, `FormDataContent`, `MultiPartFormDataContent`, `ContentNegotiation`
  ile `@Serializable` bir değer.
- `HttpResponse`: `status` (`HttpStatusCode`: `value`, `description`, `isSuccess()`), `headers`, `version`,
  `request`; `bodyAsText()` (karakter kümesiyle, varsayılan UTF-8), `bodyAsBytes()`, `body<T>()`, `bodyAsChannel()`.
- `ByteReadChannel`: `readAvailable`, `readRemaining`, `readFully`, `copyTo`, `isClosedForRead`, `discard`; sınırlı
  bir kanaldan 64 KiB'lik parçalarla beslenir (okuyan geride kaldıkça alışveriş bekler).
- Ktor'un adlarıyla türler: `HttpHeaders`, `ContentType` (`ContentType.Application.Json`, Rust'ta
  `ContentTypeApplication::Json`), `HttpMethod`, `Url`, `URLBuilder`, `Parameters`, `Headers`, `HeadersBuilder`.

## Eklentiler

| Eklenti | Ne yapar | Yapılandırması |
|---|---|---|
| `HttpTimeout` | isteğin, bağlantının ve soketin süresi; istek başına `timeout { … }` | `requestTimeoutMillis`, `connectTimeoutMillis`, `socketTimeoutMillis` |
| `ContentNegotiation` | kompoz-json üzerinden iki yönde `@Serializable` gövdeler | `json(Json { … })` |
| `UserAgent` | `User-Agent` başlığı | `agent` |
| `DefaultRequest` | her isteğin temel URL'si, başlıkları ve parametreleri | Ktor'un `defaultRequest { … }`'i |
| `HttpRequestRetry` | bir 5xx'te ya da bir istisnada isteğin bir gecikmeyle yeniden gönderilmesi | `retryOnServerErrors(maxRetries)`, `retryOnException`, `exponentialDelay()` |
| `HttpRedirect` (kurulu) | KompozR'ın kurallarıyla yönlendirmeler (en çok 20; her adımın şeması denetlenir) | `checkHttpMethod`, `allowHttpsDowngrade` (yalnızca `allowInsecureHttp` ile) |
| `Logging` | istekler ve yanıtlar uygulamanın günlüğüne; `Authorization`, `Cookie`, `Set-Cookie` gizli | `level`, `logger` |
| `HttpCallValidator` | uygulamanın bir yanıtı kendi denetlemesi | `validateResponse`, `handleResponseExceptionWithRequest` |
| `HttpCookies` | çerez kavanozu (RFC 6265) | `storage`: `AcceptAllCookiesStorage()`, `ConstantCookiesStorage(…)`, `PersistentCookiesStorage(ad)` (`datastore` ile) |
| `Auth` | kimlik bilgileriyle yanıtlanan 401'ler | `bearer { loadTokens; refreshTokens; sendWithoutRequest }`, `basic { credentials; realm }`, `digest { … }` |
| `WebSockets` | `webSocket`, `ws`, `wss`, `webSocketSession` | `pingIntervalMillis`, `maxFrameSize`, `contentConverter` |
| `SSE` | `sse`, `sseSession` | `reconnectionTime`, `maxReconnectionAttempts`, `showCommentEvents()`, `showRetryEvents()` |

Uygulamanın kendi eklentisi `HttpClientPlugin`'i boru hattının kancaları üzerinde uygular (`PluginInstaller`:
isteğin evreleri, gövdesi, gönderim, yanıt, doğrulaması ve gövdesi, bir başarısızlık, kapanış).

## İstisnalar

Kotlin yazımında bunlar Ktor'un istisnaları olarak fırlatılır (`catch (e: ClientRequestException)`); Rust'ta
`HttpException`'ın türevleridir, bir çağrının `Err`'i:

| Rust | Kotlin | |
|---|---|---|
| `ClientRequest`, `ServerResponse`, `RedirectResponse` | `ClientRequestException`, `ServerResponseException`, `RedirectResponseException` | `expectSuccess` ile bir 4xx, 5xx ya da 3xx; `response()` yanıttır |
| `RequestTimeout`, `ConnectTimeout`, `SocketTimeout` | `HttpRequestTimeoutException`, `ConnectTimeoutException`, `SocketTimeoutException` | `IOException`'lar |
| `InsecureUrl` | `InsecureHttpException` | `allowInsecureHttp` olmadan `http://` (KompozR'ınki) |
| `UnsupportedMethod` | `UnsupportedOperationException` | platformun istemcisinin gönderemediği bir yöntem |
| `Serialization`, `NoTransformationFound` | `SerializationException`, `NoTransformationFoundException` | tür olmayan bir gövde; `ContentNegotiation` yok |
| `Io` | `IOException` | bağlantı yok, DNS, TLS, bağlantı koptu |
| `NoEngine` | `NoHttpEngineException` | bu Linux'ta libcurl yok |
| `Cancelled` | `CancellationException` | eşyordam iptal edildi |
| `TooManyRedirects` | `SendCountExceedException` | 20'den çok yönlendirme |
| `EngineClosed` | `ClientEngineClosedException` | `close()`'dan sonra bir çağrı |
| `SseClient` | `SSEClientException` | bir 204 ya da `text/event-stream` olmayan bir yanıt |
| `WebSocket`, `WebsocketConverterNotFound`, `WebsocketDeserialize`, `ClosedSendChannel`, `ClosedReceiveChannel` | Ktor'un aynı adlıları | reddedilen bir yükseltme; dönüştürücü yok; tür olmayan bir çerçeve; kapanmış bir oturum |

## Motorlar

| Motor | Nerede | Nedir |
|---|---|---|
| platformunki | her yerel platform (`HttpClient { … }`) | çekirdek HTTP katmanı (`kompoz-net`, yalnızca ağdan bir şey alan bir uygulamanın derlediği bir çekirdek paketi): libcurl (Linux), WinHTTP (Windows), `NSURLSession` (macOS), Cronet'in `HttpEngine`'i ya da `HttpURLConnection` (Android); WebSocket'ler her birinin kendi istemcisinde |
| web'inki | web | kütüphanenin JS modülü: bir `AbortController` ile `fetch`, tarayıcının `WebSocket`'i |
| `MockEngine` | her yerde, testler için | Ktor'unki: `MockEngine { request -> respond(…) }`, `respondOk`, `respondError`, `respondBadRequest`, `requestHistory`, `responseHistory`; KompozR'ın `MockEngine::web_socket`'i |
| uygulamanın kendisi | her yerde | `HttpClientEngine`: `execute(request)`, `web_socket(request)`, `capabilities()`, `close()` |

Güvenlik varsayılanları: `allowInsecureHttp` olmadıkça her URL ve yönlendirme için yalnızca HTTPS (ve `wss://`);
platformun sertifikaları ve vekil sunucuları; çerezler yalnızca `HttpCookies` üzerinden; kimlik bilgileri yalnızca
HTTPS üzerinden; `Logging` kimlik bilgilerini asla yazmaz. Sınırlar: [docs/limits.tr.md](../../limits.tr.md#http-istemcisi-kompoz-http).
