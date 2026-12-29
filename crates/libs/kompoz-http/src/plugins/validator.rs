//! `HttpCallValidator` (Ktor's; `HttpResponseValidator { }` installs it, and it is installed by default): a call's
//! answer checked — `expect_success`'s check (a 3xx, 4xx or 5xx answer fails the call with Ktor's
//! `RedirectResponseException`, `ClientRequestException` or `ServerResponseException`, its text read), then the
//! app's validators — and a call's failure handed to the app's handlers.

use crate::client::HttpClientConfig;
use crate::exception::HttpException;
use crate::plugin::{FailureHook, HttpClientPlugin, PluginInstaller, ResponseHook};
use crate::request::{EXPECT_SUCCESS, HttpRequestBuilder};
use crate::response::HttpResponse;
use std::fmt;
use std::sync::Arc;

/// The validators and failure handlers (Ktor's `HttpCallValidatorConfig`).
///
/// Kotlin: `HttpCallValidatorConfig`
#[derive(Clone, Default)]
pub struct HttpCallValidatorConfig {
    validators: Vec<ResponseHook>,
    handlers: Vec<FailureHook>,
}

impl HttpCallValidatorConfig {
    /// `block` checks each call's answer: an error fails the call (Ktor's `validateResponse { response -> }`).
    pub fn validate_response<F>(&mut self, block: impl Fn(HttpResponse) -> F + Send + Sync + 'static) -> &mut Self
    where
        F: Future<Output = Result<(), HttpException>> + 'static,
    {
        self.validators.push(Arc::new(move |r| Box::pin(block(r))));
        self
    }

    /// `block` given each call's failure and its request: an error of its own fails the call instead (Ktor's
    /// `handleResponseExceptionWithRequest { cause, request -> }`).
    pub fn handle_response_exception_with_request<F>(
        &mut self,
        block: impl Fn(HttpException, HttpRequestBuilder) -> F + Send + Sync + 'static,
    ) -> &mut Self
    where
        F: Future<Output = Result<(), HttpException>> + 'static,
    {
        self.handlers.push(Arc::new(move |e, r| Box::pin(block(e, r))));
        self
    }
}

impl fmt::Debug for HttpCallValidatorConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpCallValidatorConfig({} validators, {} handlers)", self.validators.len(), self.handlers.len())
    }
}

/// The validating plugin (Ktor's `HttpCallValidator`).
///
/// Kotlin: `HttpCallValidator`
#[derive(Clone, Copy, Debug)]
pub struct HttpCallValidator;

impl HttpClientPlugin for HttpCallValidator {
    type Config = HttpCallValidatorConfig;
    type Plugin = HttpCallValidatorConfig;
    const KEY: &'static str = "HttpResponseValidator";

    fn prepare(&self, config: HttpCallValidatorConfig) -> HttpCallValidatorConfig {
        config
    }

    fn install(plugin: Arc<HttpCallValidatorConfig>, scope: &mut PluginInstaller<'_>) {
        let expect_success = scope.expect_success();
        scope.validate_response(move |response| async move {
            let expect = response.request.attributes.get(EXPECT_SUCCESS).copied().unwrap_or(expect_success);
            let status = response.status.value;
            if !expect || status < 300 {
                return Ok(());
            }
            // (the text the exception says: the body is held whole where the call read it)
            if !response.is_saved() {
                response.save().await?;
            }
            let response = Box::new(response);
            Err(match status {
                300..=399 => HttpException::RedirectResponse(response),
                400..=499 => HttpException::ClientRequest(response),
                _ => HttpException::ServerResponse(response),
            })
        });
        for v in &plugin.validators {
            let v = v.clone();
            scope.validate_response(move |r| v(r));
        }
        for h in &plugin.handlers {
            let h = h.clone();
            scope.on_call_failure(move |e, r| h(e, r));
        }
    }
}

impl HttpClientConfig {
    /// The answers' validators and the failures' handlers (Ktor's `HttpResponseValidator { }`).
    pub fn http_response_validator(&mut self, block: impl FnOnce(&mut HttpCallValidatorConfig)) {
        self.install(HttpCallValidator, block);
    }
}
