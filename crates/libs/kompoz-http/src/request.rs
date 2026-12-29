//! Requests: Ktor's `HttpRequestBuilder` (the receiver of `client.get(url) { … }`: its URL, method, headers, body,
//! per-request settings), `HttpRequestData` (what an engine is given) and `HttpRequest` (what a response's request
//! was).
//!
//! A builder made by a client's `get`, `post` … is sent by awaiting it (`client.get(url).await`); each builder method
//! changes it and returns it to chain (`client.post(url).content_type(…).set_body(…).await`), and `apply(|r| …)` is
//! the Kotlin block.

use crate::attributes::{AttributeKey, Attributes};
use crate::client::HttpClient;
use crate::content::{Body, IntoBody, OutgoingContent};
use crate::content_type::ContentType;
use crate::exception::HttpException;
use crate::headers::{Headers, HeadersBuilder, HttpHeaders};
use crate::method::HttpMethod;
use crate::plugins::timeout::HttpTimeoutConfig;
use crate::response::HttpResponse;
use crate::url::{URLBuilder, Url};
use std::fmt;
use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A future of the library's: awaited where it was made (a KompozR coroutine's thread, or any executor's).
pub type LocalBoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// What is told a transfer's progress (Ktor's `onDownload`/`onUpload` listener): the bytes so far, of the length
/// where it is known. Called where the bytes move: an upload's on the engine's worker, a download's as the body is
/// read.
pub type ProgressListener = Arc<dyn Fn(u64, Option<u64>) + Send + Sync>;

/// A request's download listener (Ktor's `DownloadProgressListenerAttributeKey`).
pub const DOWNLOAD_PROGRESS: AttributeKey<ProgressListener> = AttributeKey::new("DownloadProgressListenerAttributeKey");
/// A request's upload listener (Ktor's `UploadProgressListenerAttributeKey`).
pub const UPLOAD_PROGRESS: AttributeKey<ProgressListener> = AttributeKey::new("UploadProgressListenerAttributeKey");
/// A request's own timeouts (`timeout { }`; Ktor's `HttpTimeoutCapability`'s).
pub const TIMEOUT: AttributeKey<HttpTimeoutConfig> = AttributeKey::new("HttpTimeoutCapability");
/// A request's own `expectSuccess` (Ktor's `ExpectSuccessAttributeKey`).
pub const EXPECT_SUCCESS: AttributeKey<bool> = AttributeKey::new("ExpectSuccessAttributeKey");

/// Whether a call was cancelled (Ktor's call's `Job`): set as its coroutine drops it or its client closes; what an
/// engine's exchange checks (a second at most between checks) and is told by.
#[derive(Clone, Default)]
pub struct CancelToken(Arc<CancelInner>);

#[derive(Default)]
pub(crate) struct CancelInner {
    cancelled: AtomicBool,
    listeners: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

impl CancelToken {
    pub fn new() -> CancelToken {
        CancelToken::default()
    }

    /// Whether it was cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }

    /// Cancelled: its listeners told, once.
    pub fn cancel(&self) {
        if self.0.cancelled.swap(true, Ordering::AcqRel) {
            return;
        }
        let listeners = std::mem::take(&mut *self.0.listeners.lock().unwrap_or_else(|e| e.into_inner()));
        for l in listeners {
            l();
        }
    }

    /// `listener` told as it is cancelled (at once where it is already).
    pub fn on_cancel(&self, listener: impl FnOnce() + Send + 'static) {
        let mut ls = self.0.listeners.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_cancelled() {
            drop(ls);
            listener();
        } else {
            ls.push(Box::new(listener));
        }
    }

    pub(crate) fn downgrade(&self) -> std::sync::Weak<CancelInner> {
        Arc::downgrade(&self.0)
    }

    pub(crate) fn cancel_weak(weak: &std::sync::Weak<CancelInner>) {
        if let Some(inner) = weak.upgrade() {
            CancelToken(inner).cancel();
        }
    }
}

impl fmt::Debug for CancelToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CancelToken(cancelled={})", self.is_cancelled())
    }
}

/// What a request's URL can be set from (`url("https://…")`, `url(Url)`, `url(|u| u.path(…))`).
pub trait UrlArg {
    fn apply_to(self, builder: &mut HttpRequestBuilder);
}

impl UrlArg for &str {
    fn apply_to(self, b: &mut HttpRequestBuilder) {
        if let Err(e) = b.url.take_from(self) {
            b.pending_error = Some(e);
        }
    }
}

impl UrlArg for String {
    fn apply_to(self, b: &mut HttpRequestBuilder) {
        self.as_str().apply_to(b)
    }
}

impl UrlArg for &String {
    fn apply_to(self, b: &mut HttpRequestBuilder) {
        self.as_str().apply_to(b)
    }
}

impl UrlArg for Url {
    fn apply_to(self, b: &mut HttpRequestBuilder) {
        b.url.take_from_url(&self);
    }
}

impl UrlArg for &Url {
    fn apply_to(self, b: &mut HttpRequestBuilder) {
        b.url.take_from_url(self);
    }
}

impl<F: FnOnce(&mut URLBuilder)> UrlArg for F {
    fn apply_to(self, b: &mut HttpRequestBuilder) {
        self(&mut b.url)
    }
}

/// A request being built (Ktor's `HttpRequestBuilder`): its method, URL (relative to the client's `DefaultRequest`
/// until sent), headers, body and attributes. Awaited, it is sent by the client that made it: the response, its body
/// read whole (Ktor's `client.get(url)`; [`HttpStatement`] streams it).
///
/// Kotlin: `HttpRequestBuilder`
#[derive(Clone, Default)]
pub struct HttpRequestBuilder {
    pub(crate) client: Option<HttpClient>,
    pub method: HttpMethod,
    pub url: URLBuilder,
    pub headers: HeadersBuilder,
    pub(crate) body: Body,
    pub attributes: Attributes,
    /// What a step that can't fail as it is written failed with (a URL that isn't one): the call's error.
    pub(crate) pending_error: Option<HttpException>,
}

impl HttpRequestBuilder {
    /// A request of no client's (GET, nothing set): one to send with [`HttpClient::request_with`] or to `take_from`.
    pub fn new() -> HttpRequestBuilder {
        HttpRequestBuilder::default()
    }

    pub(crate) fn of(client: &HttpClient, method: HttpMethod, url: impl UrlArg) -> HttpRequestBuilder {
        let mut b = HttpRequestBuilder { client: Some(client.clone()), method, ..HttpRequestBuilder::default() };
        url.apply_to(&mut b);
        b
    }

    /// The Kotlin block: `block` changes it (Ktor's `client.get(url) { … }`).
    pub fn apply(&mut self, block: impl FnOnce(&mut HttpRequestBuilder)) -> &mut Self {
        block(self);
        self
    }

    /// Its method (Ktor's `method = HttpMethod.Post`).
    pub fn method(&mut self, method: HttpMethod) -> &mut Self {
        self.method = method;
        self
    }

    /// Its URL, or a change of it (Ktor's `url(urlString)`, `url { … }`).
    pub fn url(&mut self, url: impl UrlArg) -> &mut Self {
        url.apply_to(self);
        self
    }

    /// `name: value` added (Ktor's `header(key, value)`).
    pub fn header(&mut self, name: &str, value: impl fmt::Display) -> &mut Self {
        self.headers.append(name, value.to_string());
        self
    }

    /// Its headers changed by `block` (Ktor's `headers { append(…) }`).
    pub fn headers(&mut self, block: impl FnOnce(&mut HeadersBuilder)) -> &mut Self {
        block(&mut self.headers);
        self
    }

    /// The query parameter `name=value` added (Ktor's `parameter(key, value)`).
    pub fn parameter(&mut self, name: &str, value: impl fmt::Display) -> &mut Self {
        self.url.parameter(name, &value.to_string());
        self
    }

    /// Its body's type (Ktor's `contentType(type)`: the `Content-Type` header).
    pub fn content_type(&mut self, content_type: ContentType) -> &mut Self {
        self.headers.set(HttpHeaders::ContentType, content_type.to_string());
        self
    }

    /// The type of its body as set, if one is.
    pub fn content_type_of(&self) -> Option<ContentType> {
        self.headers.get(HttpHeaders::ContentType).and_then(ContentType::parse)
    }

    /// `Accept: content_type` added (Ktor's `accept(type)`).
    pub fn accept(&mut self, content_type: ContentType) -> &mut Self {
        self.headers.append(HttpHeaders::Accept, content_type.to_string());
        self
    }

    /// Its body (Ktor's `setBody(body)`): text, bytes, a channel, a file, a form, or any `Serializable` value
    /// written by `ContentNegotiation` (set its `content_type`).
    pub fn set_body<M>(&mut self, body: impl IntoBody<M>) -> &mut Self {
        self.body = body.into_body();
        self
    }

    /// Its body as set.
    pub fn body(&self) -> &Body {
        &self.body
    }

    /// Its timeouts, over the client's `HttpTimeout`'s (Ktor's `timeout { requestTimeoutMillis = … }`; the client
    /// must have `HttpTimeout`).
    pub fn timeout(&mut self, block: impl FnOnce(&mut HttpTimeoutConfig)) -> &mut Self {
        let mut t = self.attributes.get(TIMEOUT).cloned().unwrap_or_default();
        block(&mut t);
        self.attributes.put(TIMEOUT, t);
        self
    }

    /// `listener` told the response body's bytes as they are read, of its length where it is known (Ktor's
    /// `onDownload { bytesSentTotal, contentLength -> }`).
    pub fn on_download(&mut self, listener: impl Fn(u64, Option<u64>) + Send + Sync + 'static) -> &mut Self {
        self.attributes.put(DOWNLOAD_PROGRESS, Arc::new(listener) as ProgressListener);
        self
    }

    /// `listener` told the request body's bytes as they are sent (Ktor's `onUpload { bytesSentTotal, contentLength
    /// -> }`), on the engine's worker; the web's `fetch` sends a body whole, told once at the end.
    pub fn on_upload(&mut self, listener: impl Fn(u64, Option<u64>) + Send + Sync + 'static) -> &mut Self {
        self.attributes.put(UPLOAD_PROGRESS, Arc::new(listener) as ProgressListener);
        self
    }

    /// `Authorization: Basic …` of `username` and `password` (Ktor's `basicAuth`).
    pub fn basic_auth(&mut self, username: &str, password: &str) -> &mut Self {
        let token = crate::base64::encode(format!("{username}:{password}").as_bytes());
        self.headers.set(HttpHeaders::Authorization, format!("Basic {token}"));
        self
    }

    /// `Authorization: Bearer token` (Ktor's `bearerAuth`).
    pub fn bearer_auth(&mut self, token: &str) -> &mut Self {
        self.headers.set(HttpHeaders::Authorization, format!("Bearer {token}"));
        self
    }

    /// `User-Agent: agent` (Ktor's `userAgent(agent)`).
    pub fn user_agent(&mut self, agent: &str) -> &mut Self {
        self.headers.set(HttpHeaders::UserAgent, agent);
        self
    }

    /// Whether a non-2xx answer fails the call, for this request (Ktor's `expectSuccess` of the request).
    pub fn expect_success(&mut self, expect: bool) -> &mut Self {
        self.attributes.put(EXPECT_SUCCESS, expect);
        self
    }

    /// Everything of `other` taken (Ktor's `takeFrom(builder)`): its method, URL, headers, body and attributes.
    pub fn take_from(&mut self, other: &HttpRequestBuilder) -> &mut Self {
        let client = self.client.take();
        *self = other.clone();
        if self.client.is_none() {
            self.client = client;
        }
        self
    }

    /// The request it builds, as an engine is given it (Ktor's `build()`): an error where its URL isn't absolute
    /// or a header can't be sent.
    pub fn build(&self) -> Result<HttpRequestData, HttpException> {
        if let Some(e) = &self.pending_error {
            return Err(e.clone());
        }
        let url = self.url.build()?;
        let mut headers = HeadersBuilder::new();
        for (name, value) in self.headers.build().pairs() {
            crate::headers::check_header(name, value).map_err(HttpException::IllegalArgument)?;
            if HttpHeaders::is_unsafe(name) {
                return Err(HttpException::IllegalArgument(format!(
                    "Header(s) [{name}] are controlled by the engine and cannot be set explicitly"
                )));
            }
            if !name.eq_ignore_ascii_case(HttpHeaders::ContentType) {
                headers.append(name, value);
            }
        }
        let content_type = self.content_type_of();
        let body = match &self.body {
            Body::Empty => OutgoingContent::NoContent,
            Body::Content(c) => match content_type {
                Some(ct) if c.content_type().is_none() => c.clone().with_content_type(Some(ct)),
                _ => c.clone(),
            },
            Body::Text(t) => crate::content::text_content(t, content_type),
            Body::Bytes(b) => crate::content::bytes_content(b.clone(), content_type),
            Body::Typed(t) => {
                return Err(HttpException::NoTransformationFound(format!(
                    "Fail to prepare request body for sending. The body type is: {}, with Content-Type: {}. If you \
                     expect serialized body, please check that you have installed the corresponding plugin(like \
                     `ContentNegotiation`) and set `Content-Type` header.",
                    t.type_name,
                    content_type.map_or_else(|| "null".to_string(), |c| c.to_string())
                )));
            }
        };
        Ok(HttpRequestData {
            url,
            method: self.method.clone(),
            headers: headers.build(),
            body,
            attributes: self.attributes.clone(),
            https_only: true,
            follow_redirects: false,
            max_redirects: 20,
            connect_timeout: None,
            socket_timeout: None,
            request_timeout: None,
            cancel: CancelToken::new(),
        })
    }

    /// The client that sends it.
    fn sender(&self) -> Result<HttpClient, HttpException> {
        self.client.clone().ok_or_else(|| {
            HttpException::IllegalArgument(
                "a request builder of no client's: send it with client.request_with(…)".into(),
            )
        })
    }
}

impl fmt::Debug for HttpRequestBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpRequestBuilder")
            .field("method", &self.method)
            .field("url", &self.url.build_string())
            .field("headers", &self.headers)
            .field("body", &self.body)
            .field("attributes", &self.attributes)
            .finish()
    }
}

/// Awaited, it is sent: in Kotlin syntax a call giving one is Ktor's suspending one, awaited where it is made
/// (`client.get(url)` an `HttpResponse`; the Kotlin index's `into-future` record).
///
/// Kotlin: `suspend`
impl IntoFuture for HttpRequestBuilder {
    type Output = Result<HttpResponse, HttpException>;
    type IntoFuture = LocalBoxFuture<'static, Self::Output>;

    /// Sent by its client, the body read whole (Ktor's `client.get(url)`).
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let client = self.sender()?;
            client.execute(self, true).await
        })
    }
}

impl IntoFuture for &mut HttpRequestBuilder {
    type Output = Result<HttpResponse, HttpException>;
    type IntoFuture = LocalBoxFuture<'static, Self::Output>;

    /// Sent as it is now (what a chain of its methods ends with: `client.get(url).header(…).await`).
    fn into_future(self) -> Self::IntoFuture {
        std::mem::take(self).into_future()
    }
}

/// A request as an engine is given it (Ktor's `HttpRequestData`): its absolute URL, method, headers (`Content-Type`
/// and `Content-Length` are the body's), body and attributes, and what the client asks of the engine — HTTPS only,
/// redirects, timeouts —, and its cancel.
///
/// Kotlin: `HttpRequestData`
#[derive(Clone, Debug)]
pub struct HttpRequestData {
    pub url: Url,
    pub method: HttpMethod,
    pub headers: Headers,
    pub body: OutgoingContent,
    pub attributes: Attributes,
    /// Only https:// for the URL and every redirect the engine follows.
    pub https_only: bool,
    /// Whether the engine follows redirects itself (its `follows_redirects`; else the client's `HttpRedirect` does).
    pub follow_redirects: bool,
    pub max_redirects: u32,
    pub connect_timeout: Option<std::time::Duration>,
    pub socket_timeout: Option<std::time::Duration>,
    pub request_timeout: Option<std::time::Duration>,
    /// Set as the call is cancelled.
    pub cancel: CancelToken,
}

impl HttpRequestData {
    /// The listener of its upload, if it has one.
    pub fn upload_listener(&self) -> Option<ProgressListener> {
        self.attributes.get(UPLOAD_PROGRESS).cloned()
    }

    /// Its body's bytes, read whole (what a `MockEngine` handler checks).
    pub async fn body_bytes(&self) -> Result<Vec<u8>, HttpException> {
        self.body.to_byte_array().await
    }

    /// Its body's text, read whole (UTF-8).
    pub async fn body_text(&self) -> Result<String, HttpException> {
        Ok(String::from_utf8_lossy(&self.body_bytes().await?).into_owned())
    }

    /// The value of its header `name`, its body's `Content-Type` and `Content-Length` too.
    pub fn header(&self, name: &str) -> Option<String> {
        if name.eq_ignore_ascii_case(HttpHeaders::ContentType) {
            return self.body.content_type().map(|c| c.to_string());
        }
        if name.eq_ignore_ascii_case(HttpHeaders::ContentLength) {
            return self.body.content_length().filter(|_| !self.body.is_empty()).map(|l| l.to_string());
        }
        self.headers.get(name).map(str::to_string)
    }

    /// The headers as they are sent, its body's `Content-Type` among them.
    pub(crate) fn wire_headers(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> =
            self.headers.pairs().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        if let Some(ct) = self.body.content_type() {
            out.push((HttpHeaders::ContentType.to_string(), ct.to_string()));
        }
        out
    }
}

/// What a response's request was (Ktor's `HttpRequest`: `response.request`): its method, URL, headers, body and
/// attributes as sent.
///
/// Kotlin: `HttpRequest`
#[derive(Clone, Debug)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: Url,
    pub headers: Headers,
    pub content: OutgoingContent,
    pub attributes: Attributes,
}

impl From<&HttpRequestData> for HttpRequest {
    fn from(d: &HttpRequestData) -> HttpRequest {
        HttpRequest {
            method: d.method.clone(),
            url: d.url.clone(),
            headers: d.headers.clone(),
            content: d.body.clone(),
            attributes: d.attributes.clone(),
        }
    }
}

/// A request prepared to be sent with its body streamed (Ktor's `HttpStatement`: `client.prepareGet(url)`):
/// [`execute`](Self::execute) hands the response to a block, its body read as it comes, and closes it after.
///
/// Kotlin: `HttpStatement`
#[derive(Clone, Debug)]
pub struct HttpStatement {
    builder: HttpRequestBuilder,
}

macro_rules! forward {
    ($($(#[$m:meta])* fn $name:ident($($arg:ident: $ty:ty),*);)*) => {
        impl HttpStatement {
            $(
                $(#[$m])*
                pub fn $name(mut self, $($arg: $ty),*) -> HttpStatement {
                    self.builder.$name($($arg),*);
                    self
                }
            )*
        }
    };
}

forward! {
    /// [`HttpRequestBuilder::header`].
    fn header(name: &str, value: &str);
    /// [`HttpRequestBuilder::parameter`].
    fn parameter(name: &str, value: &str);
    /// [`HttpRequestBuilder::content_type`].
    fn content_type(content_type: ContentType);
    /// [`HttpRequestBuilder::accept`].
    fn accept(content_type: ContentType);
    /// [`HttpRequestBuilder::basic_auth`].
    fn basic_auth(username: &str, password: &str);
    /// [`HttpRequestBuilder::bearer_auth`].
    fn bearer_auth(token: &str);
    /// [`HttpRequestBuilder::expect_success`].
    fn expect_success(expect: bool);
}

impl HttpStatement {
    pub(crate) fn new(builder: HttpRequestBuilder) -> HttpStatement {
        HttpStatement { builder }
    }

    /// The Kotlin block: `block` changes its request (Ktor's `client.prepareGet(url) { … }`).
    pub fn apply(mut self, block: impl FnOnce(&mut HttpRequestBuilder)) -> HttpStatement {
        block(&mut self.builder);
        self
    }

    /// [`HttpRequestBuilder::set_body`].
    pub fn set_body<M>(mut self, body: impl IntoBody<M>) -> HttpStatement {
        self.builder.set_body(body);
        self
    }

    /// [`HttpRequestBuilder::timeout`].
    pub fn timeout(mut self, block: impl FnOnce(&mut HttpTimeoutConfig)) -> HttpStatement {
        self.builder.timeout(block);
        self
    }

    /// [`HttpRequestBuilder::on_download`].
    pub fn on_download(mut self, listener: impl Fn(u64, Option<u64>) + Send + Sync + 'static) -> HttpStatement {
        self.builder.on_download(listener);
        self
    }

    /// [`HttpRequestBuilder::on_upload`].
    pub fn on_upload(mut self, listener: impl Fn(u64, Option<u64>) + Send + Sync + 'static) -> HttpStatement {
        self.builder.on_upload(listener);
        self
    }

    /// Its request.
    pub fn request(&self) -> &HttpRequestBuilder {
        &self.builder
    }

    /// Sent; `block` given the response with its body streamed ([`HttpResponse::body_as_channel`]); the response
    /// closed after it (what it didn't read dropped, the exchange stopped) (Ktor's `execute { response -> … }`).
    pub async fn execute<R, Fut>(self, block: impl FnOnce(HttpResponse) -> Fut) -> Result<R, HttpException>
    where
        Fut: Future<Output = Result<R, HttpException>>,
    {
        let client = self.builder.sender()?;
        let response = client.execute(self.builder, false).await?;
        let closing = response.clone();
        let result = block(response).await;
        closing.cancel_body();
        result
    }

    /// Sent, the response's body read whole (Ktor's `execute()` without a block, `fetchResponse()`).
    pub async fn fetch_response(self) -> Result<HttpResponse, HttpException> {
        let client = self.builder.sender()?;
        client.execute(self.builder, true).await
    }

    /// Sent, its body read as `T` (Ktor's `HttpStatement.body<T>()`).
    pub async fn body<T: kompoz_json::Serializable + 'static>(self) -> Result<T, HttpException> {
        self.fetch_response().await?.body::<T>().await
    }
}
