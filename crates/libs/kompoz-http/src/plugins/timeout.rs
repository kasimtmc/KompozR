//! `HttpTimeout` (Ktor's): how long a request may take in all, to connect, and without a byte; a request's own
//! (`timeout { }`) over the plugin's. The platform's engine keeps them (the core layer's deadlines); the client
//! keeps the request timeout of an engine that doesn't. A timeout fails the call with Ktor's
//! `HttpRequestTimeoutException`, `ConnectTimeoutException` or `SocketTimeoutException`.

use crate::plugin::{HttpClientPlugin, PluginInstaller};
use crate::request::TIMEOUT;
use std::sync::Arc;
use std::time::Duration;

/// Ktor's `HttpTimeoutConfig.INFINITE_TIMEOUT_MS`: no timeout.
pub const INFINITE_TIMEOUT_MS: u64 = u64::MAX;

/// The timeouts (Ktor's `HttpTimeoutConfig`), in milliseconds; none: the plugin's (a request's), or none at all.
///
/// Kotlin: `HttpTimeoutConfig`
#[derive(Clone, Debug, Default, PartialEq, Eq, kompoz_runtime::KotlinProperties)]
#[kotlin(set)]
pub struct HttpTimeoutConfig {
    /// The whole request, its answer's body read whole.
    pub request_timeout_millis: Option<u64>,
    /// Connecting.
    pub connect_timeout_millis: Option<u64>,
    /// Between two bytes sent or received.
    pub socket_timeout_millis: Option<u64>,
}

impl HttpTimeoutConfig {
    /// `self`'s, `base`'s where it has none.
    fn over(&self, base: &HttpTimeoutConfig) -> HttpTimeoutConfig {
        HttpTimeoutConfig {
            request_timeout_millis: self.request_timeout_millis.or(base.request_timeout_millis),
            connect_timeout_millis: self.connect_timeout_millis.or(base.connect_timeout_millis),
            socket_timeout_millis: self.socket_timeout_millis.or(base.socket_timeout_millis),
        }
    }
}

fn duration(millis: Option<u64>) -> Option<Duration> {
    millis.filter(|&m| m != INFINITE_TIMEOUT_MS).map(Duration::from_millis)
}

/// The timeouts plugin (Ktor's `HttpTimeout`).
///
/// Kotlin: `HttpTimeout`
#[derive(Clone, Copy, Debug)]
pub struct HttpTimeout;

impl HttpClientPlugin for HttpTimeout {
    type Config = HttpTimeoutConfig;
    type Plugin = HttpTimeoutConfig;
    const KEY: &'static str = "TimeoutPlugin";

    fn prepare(&self, config: HttpTimeoutConfig) -> HttpTimeoutConfig {
        config
    }

    fn install(plugin: Arc<HttpTimeoutConfig>, scope: &mut PluginInstaller<'_>) {
        scope.on_request_data(move |request, data| {
            let t = match request.attributes.get(TIMEOUT) {
                Some(own) => own.over(&plugin),
                None => (*plugin).clone(),
            };
            data.request_timeout = duration(t.request_timeout_millis);
            data.connect_timeout = duration(t.connect_timeout_millis);
            data.socket_timeout = duration(t.socket_timeout_millis);
            Ok(())
        });
    }
}
