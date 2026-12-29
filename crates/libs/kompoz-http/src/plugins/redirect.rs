//! `HttpRedirect` (Ktor's; installed by default while `follow_redirects` is set): redirects followed — by the
//! engine where it follows them (the core layer's rules: a 303, or a 301/302 of a POST, sent again as a GET; the
//! credentials dropped as the origin changes), else by the plugin, hop by hop as Ktor's does (always while a plugin
//! needs each hop: `HttpCookies`). Only GET and HEAD are
//! followed while `check_http_method`; an `https` → `http` hop is not, unless `allow_https_downgrade`.

use crate::exception::HttpException;
use crate::headers::HttpHeaders;
use crate::plugin::{HttpClientPlugin, PluginInstaller};
use crate::request::HttpRequestBuilder;
use crate::url::{URLBuilder, URLProtocol};
use std::sync::Arc;

/// Ktor's `HttpRedirect`'s `MAX_JUMPS`: a call gives up after this many.
pub const MAX_REDIRECTS: u32 = 20;

/// A request whose redirects the plugin follows hop by hop even where the engine could follow them: a plugin that
/// must see each hop puts it (`HttpCookies`: each hop's `Set-Cookie` taken, its own `Cookie` sent).
pub(crate) const REDIRECTS_BY_CLIENT: crate::attributes::AttributeKey<()> =
    crate::attributes::AttributeKey::new("RedirectsByClient");

/// How redirects are followed (Ktor's `HttpRedirectConfig`).
///
/// Kotlin: `HttpRedirectConfig`
#[derive(Clone, Debug, kompoz_runtime::KotlinProperties)]
#[kotlin(set)]
pub struct HttpRedirectConfig {
    /// Only GET and HEAD followed (true).
    pub check_http_method: bool,
    /// An `https` → `http` hop followed (false; it needs `allow_insecure_http` too).
    pub allow_https_downgrade: bool,
}

impl Default for HttpRedirectConfig {
    fn default() -> Self {
        HttpRedirectConfig { check_http_method: true, allow_https_downgrade: false }
    }
}

/// The redirects plugin (Ktor's `HttpRedirect`).
///
/// Kotlin: `HttpRedirect`
#[derive(Clone, Copy, Debug)]
pub struct HttpRedirect;

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

impl HttpClientPlugin for HttpRedirect {
    type Config = HttpRedirectConfig;
    type Plugin = HttpRedirectConfig;
    const KEY: &'static str = "HttpRedirect";

    fn prepare(&self, config: HttpRedirectConfig) -> HttpRedirectConfig {
        config
    }

    fn install(plugin: Arc<HttpRedirectConfig>, scope: &mut PluginInstaller<'_>) {
        let follow = scope.follow_redirects();
        let asked = plugin.clone();
        scope.on_request_data(move |_, data| {
            data.max_redirects = MAX_REDIRECTS;
            data.follow_redirects = follow
                && (!asked.check_http_method || data.method.is_safe())
                && !data.attributes.contains(REDIRECTS_BY_CLIENT);
            if !asked.allow_https_downgrade && data.url.protocol == URLProtocol::HTTPS {
                data.https_only = true;
            }
            Ok(())
        });
        if !follow {
            return;
        }
        scope.on_send(move |sender, request| {
            let plugin = plugin.clone();
            async move {
                if sender.client().engine().capabilities().follows_redirects
                    && !request.attributes.contains(REDIRECTS_BY_CLIENT)
                {
                    return sender.execute(request).await;
                }
                let mut request = request;
                let mut hops = 0;
                loop {
                    let response = sender.execute(request.clone()).await?;
                    if !is_redirect(response.status.value) || (plugin.check_http_method && !request.method.is_safe()) {
                        return Ok(response);
                    }
                    let Some(location) = response.headers.get(HttpHeaders::Location).map(str::to_string) else {
                        return Ok(response);
                    };
                    let from = response.request.url.clone();
                    let mut url: URLBuilder = from.to_builder();
                    url.encoded_parameters.clear();
                    url.encoded_fragment.clear();
                    url.take_from(&location)?;
                    let to = url.build()?;
                    if from.protocol == URLProtocol::HTTPS
                        && to.protocol == URLProtocol::HTTP
                        && !plugin.allow_https_downgrade
                    {
                        return Ok(response);
                    }
                    hops += 1;
                    if hops > MAX_REDIRECTS {
                        response.cancel_body();
                        return Err(HttpException::TooManyRedirects);
                    }
                    response.cancel_body();
                    let mut next = HttpRequestBuilder::default();
                    next.take_from(&request);
                    next.url = url;
                    if !from.same_origin(&to) {
                        next.headers.remove(HttpHeaders::Authorization);
                    }
                    request = next;
                }
            }
        });
    }
}
