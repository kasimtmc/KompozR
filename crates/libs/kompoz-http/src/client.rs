//! The client: Ktor's `HttpClient` and `HttpClientConfig` — its engine, its settings (`expect_success`,
//! `follow_redirects`, KompozR's `allow_insecure_http`), its plugins —, the calls (`get`, `post` … `request`,
//! `prepare_*`, the forms'), and the way a call goes through the pipeline to the engine.

use crate::content::Body;
use crate::engine::{EngineCapabilities, HttpClientEngine};
use crate::exception::HttpException;
use crate::forms::{FormDataContent, MultiPartFormDataContent, PartData};
use crate::headers::{HttpHeaders, Parameters};
use crate::method::HttpMethod;
use crate::plugin::{HttpClientPlugin, Pipeline, PluginInstaller, RequestPhase, Sender};
use crate::plugins::default_request::{DefaultRequest, DefaultRequestBuilder};
use crate::plugins::redirect::HttpRedirect;
use crate::plugins::validator::HttpCallValidator;
use crate::request::{
    CancelInner, CancelToken, DOWNLOAD_PROGRESS, HttpRequest, HttpRequestBuilder, HttpStatement, UrlArg,
};
use crate::response::{HttpResponse, TypeTarget};
use crate::url::URLProtocol;
use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// A client's settings, as its config left them.
#[derive(Clone, Debug)]
pub(crate) struct ClientSettings {
    pub expect_success: bool,
    pub follow_redirects: bool,
    pub allow_insecure_http: bool,
}

/// A plugin as a config holds it: its config, and how it is made and installed.
struct PluginEntry {
    key: &'static str,
    config: Box<dyn Any>,
    install: Box<dyn FnOnce(Box<dyn Any>, &mut PluginInstaller<'_>) -> Arc<dyn Any + Send + Sync>>,
}

/// What configures a client (Ktor's `HttpClientConfig`, the receiver of `HttpClient { … }`'s block): its settings
/// and its plugins.
///
/// Kotlin: `HttpClientConfig`
#[derive(kompoz_runtime::KotlinProperties)]
#[kotlin(set)]
pub struct HttpClientConfig {
    /// Whether a non-2xx answer fails the call with Ktor's response exceptions (Ktor's `expectSuccess`; false).
    pub expect_success: bool,
    /// Whether redirects are followed (Ktor's `followRedirects`; true: `HttpRedirect` installed).
    pub follow_redirects: bool,
    /// Whether `http://` (and `ws://`) URLs may be used (KompozR's: false, HTTPS only; Ktor's engines allow both).
    /// A client for a device on the LAN sets it.
    pub allow_insecure_http: bool,
    plugins: Vec<PluginEntry>,
}

impl Default for HttpClientConfig {
    fn default() -> Self {
        HttpClientConfig {
            expect_success: false,
            follow_redirects: true,
            allow_insecure_http: false,
            plugins: Vec::new(),
        }
    }
}

impl HttpClientConfig {
    /// `plugin` installed, its config set by `configure` (Ktor's `install(Plugin) { … }`; installed again, the block
    /// changes the same config).
    ///
    /// Kotlin: `install(plugin: HttpClientPlugin<TBuilder, TPlugin>, configure: TBuilder.() -> Unit = {})`
    pub fn install<P: HttpClientPlugin>(&mut self, plugin: P, configure: impl FnOnce(&mut P::Config)) {
        if let Some(entry) = self.plugins.iter_mut().find(|e| e.key == P::KEY) {
            configure(entry.config.downcast_mut::<P::Config>().expect("a plugin's config of its type"));
            return;
        }
        let mut config = P::Config::default();
        configure(&mut config);
        self.plugins.push(PluginEntry {
            key: P::KEY,
            config: Box::new(config),
            install: Box::new(move |config, scope| {
                let config = *config.downcast::<P::Config>().expect("a plugin's config of its type");
                let made = Arc::new(plugin.prepare(config));
                P::install(made.clone(), scope);
                made as Arc<dyn Any + Send + Sync>
            }),
        });
    }

    /// Whether `plugin` is installed.
    pub fn is_installed<P: HttpClientPlugin>(&self, _plugin: &P) -> bool {
        self.plugins.iter().any(|e| e.key == P::KEY)
    }

    /// The defaults of every request (Ktor's `defaultRequest { url(…); header(…) }`: `DefaultRequest` installed),
    /// `block` run for each request.
    pub fn default_request(&mut self, block: impl Fn(&mut DefaultRequestBuilder) + Send + Sync + 'static) {
        self.install(DefaultRequest, |d| d.add_block(Arc::new(block)));
    }
}

impl fmt::Debug for HttpClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpClientConfig")
            .field("expect_success", &self.expect_success)
            .field("follow_redirects", &self.follow_redirects)
            .field("allow_insecure_http", &self.allow_insecure_http)
            .field("plugins", &self.plugins.iter().map(|p| p.key).collect::<Vec<_>>())
            .finish()
    }
}

struct ClientInner {
    engine: Arc<dyn HttpClientEngine>,
    capabilities: EngineCapabilities,
    settings: ClientSettings,
    pipeline: Pipeline,
    plugins: HashMap<&'static str, Arc<dyn Any + Send + Sync>>,
    closed: AtomicBool,
    /// The calls' cancels, for `close()`.
    running: Mutex<Vec<Weak<CancelInner>>>,
}

/// An HTTP client (Ktor's `HttpClient`): an engine (the platform's own client unless given another), its settings
/// and plugins. Clones share it; it is `Send + Sync`. Its calls are futures awaited where they are made (a KompozR
/// coroutine's thread, any executor's); the platform's engine does the blocking exchange on a thread of its own.
/// HTTPS only unless its config sets `allow_insecure_http`. [`close`](Self::close) refuses new calls and cancels the
/// running ones.
///
/// Kotlin: `HttpClient(block: HttpClientConfig.() -> Unit = {})`
#[derive(Clone)]
pub struct HttpClient {
    inner: Arc<ClientInner>,
}

impl Default for HttpClient {
    /// A client of the platform's engine with the defaults (Ktor's `HttpClient()`).
    fn default() -> Self {
        HttpClient::new(|_| {})
    }
}

impl HttpClient {
    /// A client of the platform's engine (the core HTTP layer's client natively, `fetch` on the web), configured by
    /// `block` (Ktor's `HttpClient { … }`).
    ///
    /// Kotlin: `HttpClient(block: HttpClientConfig.() -> Unit = {})`
    pub fn new(block: impl FnOnce(&mut HttpClientConfig)) -> HttpClient {
        HttpClient::with_shared_engine(crate::engine::platform_engine(), block)
    }

    /// A client of `engine` (a `MockEngine` in tests), configured by `block` (Ktor's `HttpClient(engine) { … }`).
    pub fn with_engine(engine: impl HttpClientEngine, block: impl FnOnce(&mut HttpClientConfig)) -> HttpClient {
        HttpClient::with_shared_engine(Arc::new(engine), block)
    }

    /// A client of a shared `engine`, configured by `block` (Ktor's `HttpClient(engine) { … }`: a `MockEngine` in
    /// tests, given as a function's `engine: HttpClientEngine`).
    ///
    /// Kotlin: `HttpClient(engine: HttpClientEngine, block: HttpClientConfig.() -> Unit = {})`
    pub fn with_shared_engine(
        engine: Arc<dyn HttpClientEngine>,
        block: impl FnOnce(&mut HttpClientConfig),
    ) -> HttpClient {
        let mut config = HttpClientConfig::default();
        block(&mut config);
        let settings = ClientSettings {
            expect_success: config.expect_success,
            follow_redirects: config.follow_redirects,
            allow_insecure_http: config.allow_insecure_http,
        };
        // (Ktor's defaults, installed first, the app's config of them kept: the call validator, HttpRedirect where
        // redirects are followed)
        let mut defaults = HttpClientConfig::default();
        defaults.install(HttpCallValidator, |_| {});
        if settings.follow_redirects {
            defaults.install(HttpRedirect, |_| {});
        }
        let mut entries: Vec<PluginEntry> = Vec::new();
        for default in defaults.plugins {
            match config.plugins.iter().position(|e| e.key == default.key) {
                Some(at) => entries.push(config.plugins.remove(at)),
                None => entries.push(default),
            }
        }
        entries.append(&mut config.plugins);
        let mut pipeline = Pipeline::default();
        // (Ktor's HttpPlainText: the charset the client reads, asked for)
        pipeline.on_request.push((
            RequestPhase::State,
            Arc::new(|_, mut r: HttpRequestBuilder| {
                Box::pin(async move {
                    if !r.headers.contains(HttpHeaders::AcceptCharset) {
                        r.headers.set(HttpHeaders::AcceptCharset, "UTF-8");
                    }
                    Ok(r)
                })
            }),
        ));
        let mut plugins = HashMap::new();
        for entry in entries {
            let mut scope = PluginInstaller { pipeline: &mut pipeline, settings: &settings };
            let made = (entry.install)(entry.config, &mut scope);
            plugins.insert(entry.key, made);
        }
        // (the request hooks by phase, each phase's in the order installed)
        pipeline.on_request.sort_by_key(|(phase, _)| *phase);
        let capabilities = engine.capabilities();
        HttpClient {
            inner: Arc::new(ClientInner {
                engine,
                capabilities,
                settings,
                pipeline,
                plugins,
                closed: AtomicBool::new(false),
                running: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Its engine (Ktor's `engine`).
    pub fn engine(&self) -> &Arc<dyn HttpClientEngine> {
        &self.inner.engine
    }

    /// The plugin installed as `plugin`, if it is (Ktor's `pluginOrNull`).
    pub fn plugin<P: HttpClientPlugin>(&self, _plugin: P) -> Option<Arc<P::Plugin>> {
        self.plugin_of::<P>()
    }

    /// The plugin installed of type `P`, if it is.
    pub fn plugin_of<P: HttpClientPlugin>(&self) -> Option<Arc<P::Plugin>> {
        self.inner.plugins.get(P::KEY).cloned().and_then(|p| p.downcast::<P::Plugin>().ok())
    }

    /// Whether `expect_success` is set.
    pub fn expect_success(&self) -> bool {
        self.inner.settings.expect_success
    }

    /// Whether `allow_insecure_http` is set.
    pub fn allow_insecure_http(&self) -> bool {
        self.inner.settings.allow_insecure_http
    }

    /// Whether it was closed.
    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    /// Closed (Ktor's `close()`): new calls fail (`EngineClosed`), running ones are cancelled, the engine and the
    /// plugins closed.
    pub fn close(&self) {
        if self.inner.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let running = std::mem::take(&mut *self.inner.running.lock().unwrap_or_else(|e| e.into_inner()));
        for r in &running {
            CancelToken::cancel_weak(r);
        }
        self.inner.engine.close();
        for hook in &self.inner.pipeline.close {
            hook();
        }
    }

    // ---- the calls ----

    /// A request of `method` to `url` (Ktor's `request(urlString) { method = … }`): awaited, it is sent.
    pub fn request(&self, method: HttpMethod, url: impl UrlArg) -> HttpRequestBuilder {
        HttpRequestBuilder::of(self, method, url)
    }

    /// `builder` (one of no client's, `HttpRequestBuilder::new()`) as this client's request (Ktor's
    /// `request(builder)`).
    pub fn request_with(&self, builder: HttpRequestBuilder) -> HttpRequestBuilder {
        HttpRequestBuilder { client: Some(self.clone()), ..builder }
    }

    /// A GET of `url` (Ktor's `get(urlString)`).
    pub fn get(&self, url: impl UrlArg) -> HttpRequestBuilder {
        self.request(HttpMethod::Get, url)
    }

    /// A POST to `url` (Ktor's `post`).
    pub fn post(&self, url: impl UrlArg) -> HttpRequestBuilder {
        self.request(HttpMethod::Post, url)
    }

    /// A PUT to `url` (Ktor's `put`).
    pub fn put(&self, url: impl UrlArg) -> HttpRequestBuilder {
        self.request(HttpMethod::Put, url)
    }

    /// A PATCH to `url` (Ktor's `patch`).
    pub fn patch(&self, url: impl UrlArg) -> HttpRequestBuilder {
        self.request(HttpMethod::Patch, url)
    }

    /// A DELETE of `url` (Ktor's `delete`).
    pub fn delete(&self, url: impl UrlArg) -> HttpRequestBuilder {
        self.request(HttpMethod::Delete, url)
    }

    /// A HEAD of `url` (Ktor's `head`).
    pub fn head(&self, url: impl UrlArg) -> HttpRequestBuilder {
        self.request(HttpMethod::Head, url)
    }

    /// An OPTIONS of `url` (Ktor's `options`).
    pub fn options(&self, url: impl UrlArg) -> HttpRequestBuilder {
        self.request(HttpMethod::Options, url)
    }

    /// A request of `method` to `url` prepared to stream its answer (Ktor's `prepareRequest`).
    pub fn prepare_request(&self, method: HttpMethod, url: impl UrlArg) -> HttpStatement {
        HttpStatement::new(self.request(method, url))
    }

    /// A GET of `url` prepared to stream its answer (Ktor's `prepareGet`).
    pub fn prepare_get(&self, url: impl UrlArg) -> HttpStatement {
        self.prepare_request(HttpMethod::Get, url)
    }

    /// A POST to `url` prepared to stream its answer (Ktor's `preparePost`).
    pub fn prepare_post(&self, url: impl UrlArg) -> HttpStatement {
        self.prepare_request(HttpMethod::Post, url)
    }

    /// A PUT to `url` prepared to stream its answer (Ktor's `preparePut`).
    pub fn prepare_put(&self, url: impl UrlArg) -> HttpStatement {
        self.prepare_request(HttpMethod::Put, url)
    }

    /// A HEAD of `url` prepared (Ktor's `prepareHead`).
    pub fn prepare_head(&self, url: impl UrlArg) -> HttpStatement {
        self.prepare_request(HttpMethod::Head, url)
    }

    /// `builder` prepared to stream its answer (Ktor's `prepareRequest(builder)`).
    pub fn prepare_request_with(&self, builder: HttpRequestBuilder) -> HttpStatement {
        HttpStatement::new(self.request_with(builder))
    }

    /// A form's fields sent to `url` (Ktor's `submitForm(url, formParameters, encodeInQuery)`): a POST of them
    /// URL-encoded, or (`encode_in_query`) a GET with them in its query.
    ///
    /// Kotlin: `submitForm(url: String, formParameters: Parameters, encodeInQuery: Boolean = false)`
    pub fn submit_form(
        &self,
        url: impl UrlArg,
        form_parameters: Parameters,
        encode_in_query: bool,
    ) -> HttpRequestBuilder {
        if encode_in_query {
            let mut b = self.get(url);
            for (k, v) in form_parameters.pairs() {
                b.url.parameter(k, v);
            }
            b
        } else {
            let mut b = self.post(url);
            b.set_body(FormDataContent::new(form_parameters));
            b
        }
    }

    /// A multipart form posted to `url` (Ktor's `submitFormWithBinaryData(url, formData)`).
    pub fn submit_form_with_binary_data(&self, url: impl UrlArg, form_data: Vec<PartData>) -> HttpRequestBuilder {
        let mut b = self.post(url);
        b.set_body(MultiPartFormDataContent::new(form_data));
        b
    }

    // ---- the pipeline ----

    /// A call: the request hooks, the send interceptors to the engine, the body read whole where `save` says so,
    /// the answer checked.
    pub(crate) async fn execute(&self, builder: HttpRequestBuilder, save: bool) -> Result<HttpResponse, HttpException> {
        if self.is_closed() {
            return Err(HttpException::EngineClosed);
        }
        let failing = &self.inner.pipeline.failure;
        let asked = if failing.is_empty() { None } else { Some(builder.clone()) };
        match self.call(builder, save).await {
            Ok(r) => Ok(r),
            Err(e) => {
                if let Some(asked) = asked {
                    for hook in failing {
                        hook(e.clone(), asked.clone()).await?;
                    }
                }
                Err(e)
            }
        }
    }

    async fn call(&self, builder: HttpRequestBuilder, save: bool) -> Result<HttpResponse, HttpException> {
        let mut builder = builder;
        for (_, hook) in &self.inner.pipeline.on_request {
            builder = hook(self.clone(), builder).await?;
        }
        if let Body::Typed(typed) = &builder.body {
            let written = self.inner.pipeline.request_body.iter().find_map(|h| h(&builder, typed));
            if let Some(content) = written {
                builder.body = Body::Content(content?);
            }
        }
        let response = self.send_from(0, builder).await?;
        if save {
            response.save().await?;
        }
        for hook in &self.inner.pipeline.validate {
            if let Err(e) = hook(response.clone()).await {
                response.cancel_body();
                return Err(e);
            }
        }
        Ok(response)
    }

    /// `builder` sent on from the send interceptor `at` (then the monitoring ones, then the engine).
    pub(crate) async fn send_from(
        &self,
        at: usize,
        builder: HttpRequestBuilder,
    ) -> Result<HttpResponse, HttpException> {
        let p = &self.inner.pipeline;
        if at < p.send.len() + p.send_monitoring.len() {
            let hook = if at < p.send.len() { &p.send[at] } else { &p.send_monitoring[at - p.send.len()] };
            return hook(Sender { client: self.clone(), at: at + 1 }, builder).await;
        }
        self.send_to_engine(builder).await
    }

    /// `builder` given to the engine: its typed body written, its data made (what the plugins ask of the engine
    /// added), the request timeout kept where the engine doesn't keep it, the answer's hooks run.
    async fn send_to_engine(&self, builder: HttpRequestBuilder) -> Result<HttpResponse, HttpException> {
        if self.is_closed() {
            return Err(HttpException::EngineClosed);
        }
        if builder.attributes.contains(crate::request::TIMEOUT)
            && self.plugin_of::<crate::plugins::timeout::HttpTimeout>().is_none()
        {
            return Err(HttpException::IllegalArgument(
                "Consider installing HttpTimeout plugin because you are using timeout in the request".into(),
            ));
        }
        let mut data = builder.build()?;
        data.https_only = !self.inner.settings.allow_insecure_http;
        for hook in &self.inner.pipeline.request_data {
            hook(&builder, &mut data)?;
        }
        let web_socket = data.attributes.get(crate::websocket::WEB_SOCKET).cloned();
        if web_socket.is_some() {
            // (a WebSocket: ws or wss, an http(s) URL taken as it; its request and socket timeouts don't apply,
            // Ktor's rule)
            let protocol = &data.url.protocol;
            if *protocol == URLProtocol::HTTP || *protocol == URLProtocol::WS {
                data.url.protocol = URLProtocol::WS;
            } else if *protocol == URLProtocol::HTTPS || *protocol == URLProtocol::WSS {
                data.url.protocol = URLProtocol::WSS;
            } else {
                return Err(HttpException::UrlParser(format!("{}: not a WebSocket URL", data.url)));
            }
            data.request_timeout = None;
            data.socket_timeout = None;
        }
        let protocol = &data.url.protocol;
        let secure = *protocol == URLProtocol::HTTPS || *protocol == URLProtocol::WSS;
        if web_socket.is_none() && *protocol != URLProtocol::HTTP && *protocol != URLProtocol::HTTPS {
            return Err(HttpException::UrlParser(format!("{}: not an http(s) URL", data.url)));
        }
        if data.https_only && !secure {
            return Err(HttpException::InsecureUrl(data.url.to_string()));
        }
        let token = data.cancel.clone();
        {
            let mut running = self.inner.running.lock().unwrap_or_else(|e| e.into_inner());
            running.retain(|w| w.strong_count() > 0);
            running.push(token.downgrade());
        }
        if self.is_closed() {
            token.cancel();
            return Err(HttpException::EngineClosed);
        }
        let request = HttpRequest::from(&data);
        let request_timeout = data.request_timeout.filter(|_| !self.inner.capabilities.keeps_timeouts);
        let download = data.attributes.get(DOWNLOAD_PROGRESS).cloned();
        let guard = CancelOnDrop(Some(token.clone()));
        let exchange = match web_socket {
            Some(call) => {
                let opened = self.inner.engine.web_socket(data, call.options);
                Box::pin(async move {
                    let (head, socket) = opened.await?;
                    // (a hop's before it, sent again: given up)
                    if let Some(earlier) = call.socket.lock().unwrap_or_else(|e| e.into_inner()).replace(socket) {
                        earlier.abort();
                    }
                    Ok(head)
                })
            }
            None => self.inner.engine.execute(data),
        };
        let answered = match request_timeout {
            Some(limit) => match crate::timer::within(limit, exchange).await {
                Some(r) => r,
                None => {
                    token.cancel();
                    Err(HttpException::RequestTimeout)
                }
            },
            None => exchange.await,
        };
        let answered = match answered {
            Ok(a) => a,
            Err(e) => {
                // (cancelled by the client's close: Ktor's closed engine)
                return Err(if self.is_closed() && matches!(e, HttpException::Cancelled) {
                    HttpException::EngineClosed
                } else {
                    e
                });
            }
        };
        guard.disarm();
        let response = HttpResponse::new(self, request, answered);
        if let Some(listener) = download {
            let total = response.content_length();
            let mut read = 0u64;
            response.tap_body(Box::new(move |t| {
                if let crate::channel::Tap::Data(part) = t {
                    read += part.len() as u64;
                    listener(read, total);
                }
            }));
        }
        for hook in &self.inner.pipeline.response {
            if let Err(e) = hook(response.clone()).await {
                response.cancel_body();
                return Err(e);
            }
        }
        Ok(response)
    }

    /// A body read as `target` by the plugins' converters (`ContentNegotiation`): the first that reads it.
    pub(crate) fn transform_response_body(
        &self,
        response: &HttpResponse,
        target: &TypeTarget,
        bytes: &[u8],
    ) -> Result<Box<dyn Any>, HttpException> {
        for hook in &self.inner.pipeline.response_body {
            if let Some(r) = hook(response, target, bytes) {
                return r;
            }
        }
        Err(HttpException::NoTransformationFound(format!(
            "No transformation found: ByteReadChannel -> {}\nwith response from {}:\nstatus: {}\nresponse headers: \n{}",
            target.type_name,
            response.request.url,
            response.status,
            response.headers.pairs().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n")
        )))
    }
}

impl fmt::Debug for HttpClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpClient[{:?}]", self.inner.engine.name())
    }
}

/// A call's cancel set where its future is dropped before its answer came.
struct CancelOnDrop(Option<CancelToken>);

impl CancelOnDrop {
    fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if let Some(t) = self.0.take() {
            t.cancel();
        }
    }
}
