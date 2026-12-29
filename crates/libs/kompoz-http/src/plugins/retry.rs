//! `HttpRequestRetry` (Ktor's): a request sent again after an answer or a failure its config retries — by default a
//! 5xx answer or a failure other than a timeout or a cancel, three times, waiting longer each time (Ktor's
//! `retryOnExceptionOrServerErrors(3)` and `exponentialDelay()`). The waits are the coroutine's `delay` (a test's
//! virtual clock) where the call runs in a KompozR coroutine. A request's own config (`retry { }`) is used over the
//! plugin's. A body sent from a channel can't be sent again: its request is not retried.

use crate::attributes::AttributeKey;
use crate::exception::HttpException;
use crate::headers::HttpHeaders;
use crate::plugin::{HttpClientPlugin, PluginInstaller};
use crate::request::{HttpRequestBuilder, LocalBoxFuture};
use crate::response::HttpResponse;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::time::Duration;

/// A request's own retry config (Ktor's `HttpRequestRetry`'s `RetryOptions` attribute: `retry { }`).
pub const RETRY: AttributeKey<HttpRequestRetryConfig> = AttributeKey::new("RetryFeatureConfig");

/// What a retry is decided from (Ktor's `HttpRetryShouldRetryContext`): how many retries were sent so far.
#[derive(Clone, Copy, Debug)]
pub struct HttpRetryShouldRetryContext {
    pub retry_count: u32,
}

/// What a request sent again is changed with (Ktor's `HttpRetryModifyRequestContext`).
pub struct HttpRetryModifyRequestContext<'a> {
    pub request: &'a mut HttpRequestBuilder,
    /// The answer retried, where it was one.
    pub response: Option<&'a HttpResponse>,
    /// The failure retried, where it was one.
    pub cause: Option<&'a HttpException>,
    /// The retry it is (1 for the first).
    pub retry_count: u32,
}

/// What a wait is decided from (Ktor's `HttpRetryDelayContext`).
pub struct HttpRetryDelayContext<'a> {
    pub request: &'a HttpRequestBuilder,
    pub response: Option<&'a HttpResponse>,
    pub cause: Option<&'a HttpException>,
}

type ShouldRetry = Arc<dyn Fn(HttpRetryShouldRetryContext, &HttpRequestBuilder, &HttpResponse) -> bool + Send + Sync>;
type ShouldRetryOnException =
    Arc<dyn Fn(HttpRetryShouldRetryContext, &HttpRequestBuilder, &HttpException) -> bool + Send + Sync>;
type DelayMillis = Arc<dyn Fn(&HttpRetryDelayContext<'_>, u32) -> u64 + Send + Sync>;
type ModifyRequest = Arc<dyn Fn(&mut HttpRetryModifyRequestContext<'_>) + Send + Sync>;
type Delay = Arc<dyn Fn(u64) -> LocalBoxFuture<'static, ()> + Send + Sync>;

/// When and how a request is sent again (Ktor's `HttpRequestRetryConfig`).
///
/// Kotlin: `HttpRequestRetryConfig`
#[derive(Clone)]
pub struct HttpRequestRetryConfig {
    /// How many times at most (Ktor's `maxRetries`).
    pub max_retries: u32,
    should_retry: ShouldRetry,
    should_retry_on_exception: ShouldRetryOnException,
    delay_millis: DelayMillis,
    modify_request: ModifyRequest,
    delay: Delay,
}

impl Default for HttpRequestRetryConfig {
    /// Ktor's defaults: `retryOnExceptionOrServerErrors(3)`, `exponentialDelay()`.
    fn default() -> Self {
        let mut c = HttpRequestRetryConfig {
            max_retries: 0,
            should_retry: Arc::new(|_, _, _| false),
            should_retry_on_exception: Arc::new(|_, _, _| false),
            delay_millis: Arc::new(|_, _| 0),
            modify_request: Arc::new(|_| {}),
            delay: Arc::new(|millis| Box::pin(crate::timer::sleep(Duration::from_millis(millis)))),
        };
        c.retry_on_exception_or_server_errors(3);
        c.exponential_delay(2.0, 60_000, 1_000, false);
        c
    }
}

impl fmt::Debug for HttpRequestRetryConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpRequestRetryConfig(max_retries={})", self.max_retries)
    }
}

/// A random wait of up to `millis` (Ktor's `randomMs`).
fn random_millis(millis: u64) -> u64 {
    if millis == 0 {
        return 0;
    }
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64));
    h.finish() % millis
}

impl HttpRequestRetryConfig {
    /// No retries (Ktor's `noRetry()`).
    pub fn no_retry(&mut self) -> &mut Self {
        self.max_retries = 0;
        self.should_retry = Arc::new(|_, _, _| false);
        self.should_retry_on_exception = Arc::new(|_, _, _| false);
        self
    }

    /// Answers retried where `block` says so, `max_retries` times at most (Ktor's `retryIf`).
    pub fn retry_if(
        &mut self,
        max_retries: u32,
        block: impl Fn(&HttpRequestBuilder, &HttpResponse) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.max_retries = max_retries;
        self.should_retry = Arc::new(move |_, req, res| block(req, res));
        self
    }

    /// Failures retried where `block` says so, `max_retries` times at most (Ktor's `retryOnExceptionIf`).
    pub fn retry_on_exception_if(
        &mut self,
        max_retries: u32,
        block: impl Fn(&HttpRequestBuilder, &HttpException) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.max_retries = max_retries;
        self.should_retry_on_exception = Arc::new(move |_, req, e| block(req, e));
        self
    }

    /// 5xx answers retried (Ktor's `retryOnServerErrors(maxRetries)`).
    pub fn retry_on_server_errors(&mut self, max_retries: u32) -> &mut Self {
        self.retry_if(max_retries, |_, response| (500..1000).contains(&response.status.value))
    }

    /// Failures retried: any but a cancel (the client closed too), a timeout only where `retry_on_timeout` (Ktor's
    /// `retryOnException`).
    pub fn retry_on_exception(&mut self, max_retries: u32, retry_on_timeout: bool) -> &mut Self {
        self.retry_on_exception_if(max_retries, move |_, e| match e {
            HttpException::Cancelled | HttpException::EngineClosed => false,
            e if e.is_timeout() => retry_on_timeout,
            _ => true,
        })
    }

    /// Both: 5xx answers and failures (Ktor's `retryOnExceptionOrServerErrors(maxRetries)`).
    pub fn retry_on_exception_or_server_errors(&mut self, max_retries: u32) -> &mut Self {
        self.retry_on_server_errors(max_retries);
        self.retry_on_exception(max_retries, false)
    }

    /// The wait before a retry, of its number (1 for the first), at least the answer's `Retry-After` where
    /// `respect_retry_after` (Ktor's `delayMillis`).
    pub fn delay_millis(
        &mut self,
        respect_retry_after: bool,
        block: impl Fn(u32) -> u64 + Send + Sync + 'static,
    ) -> &mut Self {
        self.delay_millis = Arc::new(move |ctx, retry| {
            let wait = block(retry);
            let after = if respect_retry_after {
                ctx.response
                    .and_then(|r| r.headers.get(HttpHeaders::RetryAfter))
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .map_or(0, |s| s.saturating_mul(1000))
            } else {
                0
            };
            wait.max(after)
        });
        self
    }

    /// The same wait each time, plus up to `random_millis` (Ktor's `constantDelay(millis, randomizationMs,
    /// respectRetryAfter)`; 1000, 0, false).
    pub fn constant_delay(&mut self, millis: u64, random_millis_max: u64, respect_retry_after: bool) -> &mut Self {
        self.delay_millis(respect_retry_after, move |_| millis + random_millis(random_millis_max))
    }

    /// `base`^retry seconds, `max_delay_millis` at most, plus up to `randomization_millis` (Ktor's
    /// `exponentialDelay(base, maxDelayMs, randomizationMs, respectRetryAfter)`; 2.0, 60000, 1000, false).
    pub fn exponential_delay(
        &mut self,
        base: f64,
        max_delay_millis: u64,
        randomization_millis: u64,
        respect_retry_after: bool,
    ) -> &mut Self {
        self.delay_millis(respect_retry_after, move |retry| {
            let wait = (base.powi(retry as i32) * 1000.0).min(max_delay_millis as f64) as u64;
            wait.min(max_delay_millis) + random_millis(randomization_millis)
        })
    }

    /// What a request sent again is changed with (Ktor's `modifyRequest`).
    pub fn modify_request(
        &mut self,
        block: impl Fn(&mut HttpRetryModifyRequestContext<'_>) + Send + Sync + 'static,
    ) -> &mut Self {
        self.modify_request = Arc::new(block);
        self
    }

    /// How a wait is waited (Ktor's `delay { }`; the coroutine's `delay`): a test's own.
    pub fn delay<F>(&mut self, block: impl Fn(u64) -> F + Send + Sync + 'static) -> &mut Self
    where
        F: Future<Output = ()> + 'static,
    {
        self.delay = Arc::new(move |m| Box::pin(block(m)));
        self
    }
}

impl HttpRequestBuilder {
    /// This request's own retries, over the client's `HttpRequestRetry`'s (Ktor's `retry { }`).
    pub fn retry(&mut self, block: impl FnOnce(&mut HttpRequestRetryConfig)) -> &mut Self {
        let mut c = self.attributes.get(RETRY).cloned().unwrap_or_default();
        block(&mut c);
        self.attributes.put(RETRY, c);
        self
    }
}

/// The retrying plugin (Ktor's `HttpRequestRetry`).
///
/// Kotlin: `HttpRequestRetry`
#[derive(Clone, Copy, Debug)]
pub struct HttpRequestRetry;

impl HttpClientPlugin for HttpRequestRetry {
    type Config = HttpRequestRetryConfig;
    type Plugin = HttpRequestRetryConfig;
    const KEY: &'static str = "RetryFeature";

    fn prepare(&self, config: HttpRequestRetryConfig) -> HttpRequestRetryConfig {
        config
    }

    fn install(plugin: Arc<HttpRequestRetryConfig>, scope: &mut PluginInstaller<'_>) {
        scope.on_send(move |sender, request| {
            let plugin = plugin.clone();
            async move {
                let config = request.attributes.get(RETRY).cloned().unwrap_or_else(|| (*plugin).clone());
                let repeatable = match request.body() {
                    crate::content::Body::Content(c) => c.is_repeatable(),
                    _ => true,
                };
                let mut retry_count = 0u32;
                let mut last: Option<Result<HttpResponse, HttpException>> = None;
                loop {
                    let mut sent = request.clone();
                    if let Some(previous) = &last {
                        let (response, cause) = match previous {
                            Ok(r) => (Some(r), None),
                            Err(e) => (None, Some(e)),
                        };
                        (config.modify_request)(&mut HttpRetryModifyRequestContext {
                            request: &mut sent,
                            response,
                            cause,
                            retry_count,
                        });
                    }
                    let result = sender.execute(sent).await;
                    let ctx = HttpRetryShouldRetryContext { retry_count };
                    let again = repeatable
                        && retry_count < config.max_retries
                        && match &result {
                            Ok(r) => (config.should_retry)(ctx, &request, r),
                            Err(e) => (config.should_retry_on_exception)(ctx, &request, e),
                        };
                    if !again {
                        return result;
                    }
                    if let Ok(r) = &result {
                        r.cancel_body();
                    }
                    retry_count += 1;
                    let wait = {
                        let (response, cause) = match &result {
                            Ok(r) => (Some(r), None),
                            Err(e) => (None, Some(e)),
                        };
                        (config.delay_millis)(
                            &HttpRetryDelayContext { request: &request, response, cause },
                            retry_count,
                        )
                    };
                    (config.delay)(wait).await;
                    last = Some(result);
                }
            }
        });
    }
}
