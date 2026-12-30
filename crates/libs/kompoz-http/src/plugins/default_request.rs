//! `DefaultRequest` (Ktor's, `defaultRequest { }`): what every request has unless it sets its own — a base URL its
//! relative URL is resolved against (Ktor's rules: a path after the base's last `/`, from the root where it starts
//! with one; the base's query parameters it has none of), headers it has none of, attributes.

use crate::attributes::Attributes;
use crate::exception::HttpException;
use crate::headers::HeadersBuilder;
use crate::plugin::{HttpClientPlugin, PluginInstaller, RequestPhase};
use crate::url::URLBuilder;
use std::fmt;
use std::sync::Arc;

/// What a `defaultRequest { }` block sets (Ktor's `DefaultRequestBuilder`).
///
/// Kotlin: `DefaultRequest.DefaultRequestBuilder`
#[derive(Clone, Debug, Default)]
pub struct DefaultRequestBuilder {
    pub url: URLBuilder,
    pub headers: HeadersBuilder,
    pub attributes: Attributes,
    pending_error: Option<HttpException>,
}

impl DefaultRequestBuilder {
    /// The base URL (Ktor's `url(urlString)`).
    pub fn url(&mut self, url: &str) -> &mut Self {
        if let Err(e) = self.url.take_from(url) {
            self.pending_error = Some(e);
        }
        self
    }

    /// The base URL changed by `block` (Ktor's `url { … }`).
    ///
    /// Kotlin: `url(block: URLBuilder.() -> Unit)`
    pub fn url_with(&mut self, block: impl FnOnce(&mut URLBuilder)) -> &mut Self {
        block(&mut self.url);
        self
    }

    /// The base URL's host (Ktor's `host = …`).
    pub fn host(&mut self, host: &str) -> &mut Self {
        self.url.host = host.into();
        self
    }

    /// The base URL's port (Ktor's `port = …`).
    pub fn port(&mut self, port: u16) -> &mut Self {
        self.url.port = Some(port);
        self
    }

    /// A default header (Ktor's `header(key, value)`).
    pub fn header(&mut self, name: &str, value: impl fmt::Display) -> &mut Self {
        self.headers.append(name, value.to_string());
        self
    }

    /// The default headers changed by `block` (Ktor's `headers { }`).
    pub fn headers(&mut self, block: impl FnOnce(&mut HeadersBuilder)) -> &mut Self {
        block(&mut self.headers);
        self
    }
}

type Block = Arc<dyn Fn(&mut DefaultRequestBuilder) + Send + Sync>;

/// `DefaultRequest`'s blocks, run for each request in the order given.
#[derive(Clone, Default)]
pub struct DefaultRequestConfig {
    blocks: Vec<Block>,
}

impl DefaultRequestConfig {
    /// `block` run for each request (after the blocks before it).
    pub fn add_block(&mut self, block: Arc<dyn Fn(&mut DefaultRequestBuilder) + Send + Sync>) {
        self.blocks.push(block);
    }

    /// `block` run for each request (Ktor's `defaultRequest { }`'s block).
    pub fn apply(&mut self, block: impl Fn(&mut DefaultRequestBuilder) + Send + Sync + 'static) {
        self.blocks.push(Arc::new(block));
    }
}

impl fmt::Debug for DefaultRequestConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DefaultRequestConfig({} blocks)", self.blocks.len())
    }
}

/// The defaults plugin (Ktor's `DefaultRequest`; `HttpClientConfig::default_request` installs it).
///
/// Kotlin: `DefaultRequest`
#[derive(Clone, Copy, Debug)]
pub struct DefaultRequest;

impl HttpClientPlugin for DefaultRequest {
    type Config = DefaultRequestConfig;
    type Plugin = DefaultRequestConfig;
    const KEY: &'static str = "DefaultRequest";

    fn prepare(&self, config: DefaultRequestConfig) -> DefaultRequestConfig {
        config
    }

    fn install(plugin: Arc<DefaultRequestConfig>, scope: &mut PluginInstaller<'_>) {
        scope.on_request(RequestPhase::Before, move |_, mut request| {
            let plugin = plugin.clone();
            async move {
                let mut defaults = DefaultRequestBuilder::default();
                for block in &plugin.blocks {
                    block(&mut defaults);
                }
                if let Some(e) = defaults.pending_error {
                    return Err(e);
                }
                if !defaults.url.host.is_empty() {
                    let base = defaults.url.build()?;
                    request.url.resolve_against(&base);
                }
                let own = request.headers.build();
                let mut headers = defaults.headers;
                for name in own.names() {
                    headers.remove(name);
                }
                headers.append_all(&own);
                request.headers = headers;
                request.attributes.put_missing(&defaults.attributes);
                Ok(request)
            }
        });
    }
}
