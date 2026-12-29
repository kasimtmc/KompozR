//! Plugins: Ktor's `HttpClientPlugin` — a key, a config, the plugin made of it and installed into a client's
//! pipeline — and the pipeline's hooks a plugin is installed by:
//!
//! - **requests**: [`on_request`](PluginInstaller::on_request), in phases (Ktor's `Before`, `State`, `Transform`):
//!   `DefaultRequest` before, `UserAgent` and cookies at the state, `ContentNegotiation`'s `Accept` at the
//!   transform; then [`transform_request_body`](PluginInstaller::transform_request_body), a typed body written
//!   (`ContentNegotiation`);
//! - **sending**: [`on_send`](PluginInstaller::on_send), interceptors around each send in the order installed
//!   (`HttpRedirect`, `HttpRequestRetry`, `Auth`: a 401 sent again), and
//!   [`on_send_monitoring`](PluginInstaller::on_send_monitoring) inside them (`Logging`: each hop);
//!   [`on_request_data`](PluginInstaller::on_request_data), what an engine is asked (`HttpTimeout`'s timeouts,
//!   `HttpRedirect`'s policy); [`on_response`](PluginInstaller::on_response), each answer as it comes (cookies'
//!   `Set-Cookie`);
//! - **the call's answer**: [`validate_response`](PluginInstaller::validate_response) (`expect_success`,
//!   `HttpCallValidator`), then [`transform_response_body`](PluginInstaller::transform_response_body), a body read as
//!   a type (`ContentNegotiation`);
//! - [`on_call_failure`](PluginInstaller::on_call_failure), a call's failure (`HttpCallValidator`'s handlers);
//! - [`on_close`](PluginInstaller::on_close), the client closed.
//!
//! The plugins of KompozR's to come sit on these: `HttpCookies` and `Auth` (`plugins::cookies`, `plugins::auth`),
//! `WebSockets` (`websocket`, with the engine's WebSocket call) and `SSE` (`sse`, on the streamed body).

use crate::client::{ClientSettings, HttpClient};
use crate::content::{OutgoingContent, TypedBody};
use crate::exception::HttpException;
use crate::request::{HttpRequestBuilder, HttpRequestData, LocalBoxFuture};
use crate::response::{HttpResponse, TypeTarget};
use std::any::Any;
use std::sync::Arc;

/// A plugin of a client (Ktor's `HttpClientPlugin<TConfig, TPlugin>`): a value naming it (`HttpTimeout`), its
/// config (what `install(HttpTimeout, |t| …)`'s block sets), the plugin made of the config and installed into the
/// pipeline. Installed twice, its blocks change one config.
///
/// Kotlin: `HttpClientPlugin`
pub trait HttpClientPlugin: 'static {
    /// What its block configures (Ktor's `TConfig`).
    type Config: Default + 'static;
    /// What it is once made, shared by the client (Ktor's `TPlugin`): `client.plugin(P)`.
    type Plugin: Send + Sync + 'static;
    /// Its key's name (Ktor's `key`): one plugin of a name in a client.
    const KEY: &'static str;

    /// The plugin made of its config (Ktor's `prepare`).
    fn prepare(&self, config: Self::Config) -> Self::Plugin;

    /// Its hooks put into the client's pipeline (Ktor's `install(plugin, scope)`).
    fn install(plugin: Arc<Self::Plugin>, scope: &mut PluginInstaller<'_>);
}

/// When a request hook runs (Ktor's `HttpRequestPipeline` phases).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequestPhase {
    /// First (`DefaultRequest`: the URL resolved, the default headers).
    Before,
    /// The request's state (`UserAgent`, cookies, `Accept-Charset`).
    State,
    /// Its body and what it accepts (`ContentNegotiation`).
    Transform,
}

pub type RequestHook = Arc<
    dyn Fn(HttpClient, HttpRequestBuilder) -> LocalBoxFuture<'static, Result<HttpRequestBuilder, HttpException>>
        + Send
        + Sync,
>;
pub type RequestBodyHook =
    Arc<dyn Fn(&HttpRequestBuilder, &TypedBody) -> Option<Result<OutgoingContent, HttpException>> + Send + Sync>;
pub type SendHook = Arc<
    dyn Fn(Sender, HttpRequestBuilder) -> LocalBoxFuture<'static, Result<HttpResponse, HttpException>> + Send + Sync,
>;
pub type RequestDataHook =
    Arc<dyn Fn(&HttpRequestBuilder, &mut HttpRequestData) -> Result<(), HttpException> + Send + Sync>;
pub type ResponseHook = Arc<dyn Fn(HttpResponse) -> LocalBoxFuture<'static, Result<(), HttpException>> + Send + Sync>;
pub type ResponseBodyHook =
    Arc<dyn Fn(&HttpResponse, &TypeTarget, &[u8]) -> Option<Result<Box<dyn Any>, HttpException>> + Send + Sync>;
pub type FailureHook =
    Arc<dyn Fn(HttpException, HttpRequestBuilder) -> LocalBoxFuture<'static, Result<(), HttpException>> + Send + Sync>;
pub type CloseHook = Arc<dyn Fn() + Send + Sync>;

/// A client's pipeline: its plugins' hooks.
#[derive(Default, Clone)]
pub(crate) struct Pipeline {
    pub on_request: Vec<(RequestPhase, RequestHook)>,
    pub request_body: Vec<RequestBodyHook>,
    pub send: Vec<SendHook>,
    pub send_monitoring: Vec<SendHook>,
    /// How many of `send_monitoring`'s first are the send pipeline's `State` hooks (`on_send_state`).
    pub send_state: usize,
    pub request_data: Vec<RequestDataHook>,
    pub response: Vec<ResponseHook>,
    pub validate: Vec<ResponseHook>,
    pub response_body: Vec<ResponseBodyHook>,
    pub failure: Vec<FailureHook>,
    pub close: Vec<CloseHook>,
}

/// What a plugin installs its hooks with (Ktor's `HttpClient` scope of `install`).
pub struct PluginInstaller<'a> {
    pub(crate) pipeline: &'a mut Pipeline,
    pub(crate) settings: &'a ClientSettings,
}

impl PluginInstaller<'_> {
    /// Whether the client allows plain HTTP (`allow_insecure_http`).
    pub fn allow_insecure_http(&self) -> bool {
        self.settings.allow_insecure_http
    }

    /// Whether the client fails on a non-2xx answer (`expect_success`).
    pub fn expect_success(&self) -> bool {
        self.settings.expect_success
    }

    /// Whether the client follows redirects (`follow_redirects`).
    pub fn follow_redirects(&self) -> bool {
        self.settings.follow_redirects
    }

    /// `hook` run on each request before it is sent, at `phase` (in the order installed within a phase): it
    /// changes the request, or fails the call.
    pub fn on_request<F>(
        &mut self,
        phase: RequestPhase,
        hook: impl Fn(HttpClient, HttpRequestBuilder) -> F + Send + Sync + 'static,
    ) where
        F: Future<Output = Result<HttpRequestBuilder, HttpException>> + 'static,
    {
        self.pipeline.on_request.push((phase, Arc::new(move |c, r| Box::pin(hook(c, r)))));
    }

    /// `hook` asked to write a typed body (`set_body(value)`), none where it doesn't (another's turn).
    pub fn transform_request_body(
        &mut self,
        hook: impl Fn(&HttpRequestBuilder, &TypedBody) -> Option<Result<OutgoingContent, HttpException>>
        + Send
        + Sync
        + 'static,
    ) {
        self.pipeline.request_body.push(Arc::new(hook));
    }

    /// `hook` around each send (Ktor's `HttpSend` interceptor): it sends the request on with `sender.execute(…)`,
    /// as often as it wants (a redirect, a retry, an authenticated resend), and gives the answer.
    pub fn on_send<F>(&mut self, hook: impl Fn(Sender, HttpRequestBuilder) -> F + Send + Sync + 'static)
    where
        F: Future<Output = Result<HttpResponse, HttpException>> + 'static,
    {
        self.pipeline.send.push(Arc::new(move |s, r| Box::pin(hook(s, r))));
    }

    /// `hook` around each request the engine is given, inside every [`on_send`](Self::on_send) (Ktor's
    /// `Monitoring` phase: `Logging` sees each hop).
    pub fn on_send_monitoring<F>(&mut self, hook: impl Fn(Sender, HttpRequestBuilder) -> F + Send + Sync + 'static)
    where
        F: Future<Output = Result<HttpResponse, HttpException>> + 'static,
    {
        self.pipeline.send_monitoring.push(Arc::new(move |s, r| Box::pin(hook(s, r))));
    }

    /// `hook` around each request the engine is given, before the monitoring hooks (Ktor's send pipeline's `State`
    /// phase: `HttpCookies`' `Cookie` of each hop, which `Logging` then sees).
    pub(crate) fn on_send_state<F>(&mut self, hook: impl Fn(Sender, HttpRequestBuilder) -> F + Send + Sync + 'static)
    where
        F: Future<Output = Result<HttpResponse, HttpException>> + 'static,
    {
        let at = self.pipeline.send_state;
        self.pipeline.send_monitoring.insert(at, Arc::new(move |s, r| Box::pin(hook(s, r))));
        self.pipeline.send_state += 1;
    }

    /// `hook` given what the engine is asked for a request (its timeouts, its redirects, HTTPS only).
    pub fn on_request_data(
        &mut self,
        hook: impl Fn(&HttpRequestBuilder, &mut HttpRequestData) -> Result<(), HttpException> + Send + Sync + 'static,
    ) {
        self.pipeline.request_data.push(Arc::new(hook));
    }

    /// `hook` given each answer as the engine gives it (each hop's: a redirect's, a 401's), its body streamed.
    pub fn on_response<F>(&mut self, hook: impl Fn(HttpResponse) -> F + Send + Sync + 'static)
    where
        F: Future<Output = Result<(), HttpException>> + 'static,
    {
        self.pipeline.response.push(Arc::new(move |r| Box::pin(hook(r))));
    }

    /// `hook` given the call's answer to check (Ktor's `HttpResponseValidator { validateResponse { } }`): an error
    /// fails the call.
    pub fn validate_response<F>(&mut self, hook: impl Fn(HttpResponse) -> F + Send + Sync + 'static)
    where
        F: Future<Output = Result<(), HttpException>> + 'static,
    {
        self.pipeline.validate.push(Arc::new(move |r| Box::pin(hook(r))));
    }

    /// `hook` asked to read a body as a type (`body::<T>()`), none where it doesn't.
    pub fn transform_response_body(
        &mut self,
        hook: impl Fn(&HttpResponse, &TypeTarget, &[u8]) -> Option<Result<Box<dyn Any>, HttpException>>
        + Send
        + Sync
        + 'static,
    ) {
        self.pipeline.response_body.push(Arc::new(hook));
    }

    /// `hook` given a call's failure and its request (Ktor's `handleResponseExceptionWithRequest`): an error of its
    /// own fails the call instead.
    pub fn on_call_failure<F>(&mut self, hook: impl Fn(HttpException, HttpRequestBuilder) -> F + Send + Sync + 'static)
    where
        F: Future<Output = Result<(), HttpException>> + 'static,
    {
        self.pipeline.failure.push(Arc::new(move |e, r| Box::pin(hook(e, r))));
    }

    /// `hook` run as the client closes.
    pub fn on_close(&mut self, hook: impl Fn() + Send + Sync + 'static) {
        self.pipeline.close.push(Arc::new(hook));
    }
}

/// What sends a request on from a send interceptor (Ktor's `Sender`): the next interceptor, at the end the engine.
#[derive(Clone)]
pub struct Sender {
    pub(crate) client: HttpClient,
    pub(crate) at: usize,
}

impl Sender {
    /// The client sending.
    pub fn client(&self) -> &HttpClient {
        &self.client
    }

    /// `request` sent on: its answer, its body streamed (Ktor's `execute(requestBuilder)`).
    pub fn execute(&self, request: HttpRequestBuilder) -> LocalBoxFuture<'static, Result<HttpResponse, HttpException>> {
        let client = self.client.clone();
        let at = self.at;
        Box::pin(async move { client.send_from(at, request).await })
    }
}
