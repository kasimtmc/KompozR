//! `UserAgent` (Ktor's): the `User-Agent` header of every request that sets none.

use crate::headers::HttpHeaders;
use crate::plugin::{HttpClientPlugin, PluginInstaller, RequestPhase};
use std::sync::Arc;

/// What `UserAgent` sends (Ktor's `UserAgentConfig`).
///
/// Kotlin: `UserAgentConfig`
#[derive(Clone, Debug, kompoz_runtime::KotlinProperties)]
#[kotlin(set)]
pub struct UserAgentConfig {
    pub agent: String,
}

impl Default for UserAgentConfig {
    fn default() -> Self {
        UserAgentConfig { agent: concat!("KompozR/", env!("CARGO_PKG_VERSION"), " http-client").into() }
    }
}

/// The `User-Agent` plugin (Ktor's `UserAgent`).
///
/// Kotlin: `UserAgent`
#[derive(Clone, Copy, Debug)]
pub struct UserAgent;

impl HttpClientPlugin for UserAgent {
    type Config = UserAgentConfig;
    type Plugin = UserAgentConfig;
    const KEY: &'static str = "UserAgent";

    fn prepare(&self, config: UserAgentConfig) -> UserAgentConfig {
        config
    }

    fn install(plugin: Arc<UserAgentConfig>, scope: &mut PluginInstaller<'_>) {
        scope.on_request(RequestPhase::State, move |_, mut request| {
            let plugin = plugin.clone();
            async move {
                if !request.headers.contains(HttpHeaders::UserAgent) {
                    request.headers.set(HttpHeaders::UserAgent, &plugin.agent);
                }
                Ok(request)
            }
        });
    }
}
