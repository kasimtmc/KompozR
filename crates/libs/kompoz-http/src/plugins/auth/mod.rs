//! `Auth` (Ktor's): a request's credentials from the client's providers — `bearer` (tokens loaded, cached and
//! refreshed), `basic`, `digest` (RFC 7616: MD5 and SHA-256, their `-sess` forms) or one of the app's own
//! ([`AuthProvider`]).
//!
//! As Ktor's:
//! - each provider whose `send_without_request` says so adds its credentials before the request is first sent (a
//!   bearer's by default, a basic's or digest's only where asked);
//! - a 401 picks the provider by its `WWW-Authenticate`'s scheme (and realm, where the provider has one; the one
//!   provider where the answer has no challenge), and the request is sent once again with its credentials;
//! - a provider's tokens are refreshed once while every request waiting on the same 401 waits for that refresh
//!   (and then is sent with the new ones); a request marked as a refresh's own
//!   ([`HttpRequestBuilder::mark_as_refresh_token_request`]) is never answered by a refresh, so there is no loop;
//! - tokens are cached after they are first loaded, until the provider's `clear_token()`.
//!
//! What KompozR adds: **credentials go only over https** — a provider adds nothing to an `http://` request, even
//! with the client's `allow_insecure_http`, unless the provider itself sets `allow_insecure`. `Logging` hides
//! `Authorization`. Where tokens are kept is the app's choice (kompoz-secrets is the platform's keychain).

mod basic;
mod bearer;
mod digest;
mod header;
mod holder;

pub use basic::{BasicAuthConfig, BasicAuthCredentials, BasicAuthProvider};
pub use bearer::{BearerAuthConfig, BearerAuthProvider, BearerTokens, RefreshTokensParams};
pub use digest::{DigestAuthConfig, DigestAuthCredentials, DigestAuthProvider};
pub use header::{AuthScheme, HttpAuthHeader, parse_authorization_header, parse_authorization_headers};

use crate::attributes::AttributeKey;
use crate::client::HttpClient;
use crate::content::Body;
use crate::headers::HttpHeaders;
use crate::plugin::{HttpClientPlugin, PluginInstaller, RequestPhase};
use crate::request::{HttpRequestBuilder, LocalBoxFuture};
use crate::response::HttpResponse;
use crate::status::HttpStatusCode;
use crate::sync::AsyncLock;
use std::any::Any;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A way of authenticating requests (Ktor's `AuthProvider`): whether it sends credentials up front, which challenges
/// it answers, how it adds its credentials, how it refreshes them after a 401.
///
/// Kotlin: `AuthProvider`
pub trait AuthProvider: Send + Sync + 'static {
    /// Whether `request` gets its credentials before any challenge (Ktor's `sendWithoutRequest`).
    fn send_without_request(&self, request: &HttpRequestBuilder) -> bool;

    /// Whether it answers the challenge `auth` (Ktor's `isApplicable`).
    fn is_applicable(&self, auth: &HttpAuthHeader) -> bool;

    /// Its credentials added to `request`, for the challenge `auth_header` where there was one (Ktor's
    /// `addRequestHeaders`).
    fn add_request_headers<'a>(
        &'a self,
        request: &'a mut HttpRequestBuilder,
        auth_header: Option<&'a HttpAuthHeader>,
    ) -> LocalBoxFuture<'a, ()>;

    /// Its credentials refreshed after `response`'s 401: whether there are some to send again (Ktor's
    /// `refreshToken`).
    fn refresh_token<'a>(&'a self, response: &'a HttpResponse) -> LocalBoxFuture<'a, bool> {
        let _ = response;
        Box::pin(std::future::ready(true))
    }

    /// Whether it may send its credentials over plain `http://` (KompozR's: false, https only).
    fn allow_insecure(&self) -> bool {
        false
    }
}

/// A request that answers no challenge itself: a refresh's own request, or one already sent again with credentials
/// (Ktor's `AuthCircuitBreaker`).
pub const AUTH_CIRCUIT_BREAKER: AttributeKey<()> = AttributeKey::new("auth-request");

/// The versions of the providers' tokens a request was given (its providers' indices and versions).
const TOKEN_VERSIONS: AttributeKey<Vec<(usize, u64)>> = AttributeKey::new("ProviderTokenVersions");

impl HttpRequestBuilder {
    /// This request marked as a token refresh's own (Ktor's `markAsRefreshTokenRequest()`): a 401 answering it is
    /// given back as it is, never refreshed again (no loop); a bearer provider adds only the tokens it holds now.
    pub fn mark_as_refresh_token_request(&mut self) -> &mut Self {
        self.attributes.put(AUTH_CIRCUIT_BREAKER, ());
        self
    }
}

type ReAuthorize = Arc<dyn Fn(&HttpResponse) -> bool + Send + Sync>;

/// The providers of `Auth` (Ktor's `AuthConfig`, the receiver of `install(Auth) { }`).
///
/// Kotlin: `AuthConfig`
pub struct AuthConfig {
    providers: Vec<(Arc<dyn AuthProvider>, Arc<dyn Any + Send + Sync>)>,
    re_authorize_on_response: ReAuthorize,
}

impl Default for AuthConfig {
    fn default() -> Self {
        AuthConfig {
            providers: Vec::new(),
            re_authorize_on_response: Arc::new(|r| r.status == HttpStatusCode::Unauthorized),
        }
    }
}

impl fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AuthConfig({} providers)", self.providers.len())
    }
}

impl AuthConfig {
    /// `provider` added (Ktor's `providers.add(provider)`).
    pub fn provider<P: AuthProvider>(&mut self, provider: P) -> &mut Self {
        let p = Arc::new(provider);
        self.providers.push((p.clone(), p));
        self
    }

    /// A bearer provider set up by `block` (Ktor's `bearer { }`).
    pub fn bearer(&mut self, block: impl FnOnce(&mut BearerAuthConfig)) -> &mut Self {
        let mut config = BearerAuthConfig::default();
        block(&mut config);
        self.provider(BearerAuthProvider::new(config))
    }

    /// A basic provider set up by `block` (Ktor's `basic { }`).
    pub fn basic(&mut self, block: impl FnOnce(&mut BasicAuthConfig)) -> &mut Self {
        let mut config = BasicAuthConfig::default();
        block(&mut config);
        self.provider(BasicAuthProvider::new(config))
    }

    /// A digest provider set up by `block` (Ktor's `digest { }`).
    pub fn digest(&mut self, block: impl FnOnce(&mut DigestAuthConfig)) -> &mut Self {
        let mut config = DigestAuthConfig::default();
        block(&mut config);
        self.provider(DigestAuthProvider::new(config))
    }

    /// Which answers are answered with credentials (Ktor's `reAuthorizeOnResponse`; a 401 by default).
    pub fn re_authorize_on_response(
        &mut self,
        block: impl Fn(&HttpResponse) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.re_authorize_on_response = Arc::new(block);
        self
    }
}

struct Entry {
    provider: Arc<dyn AuthProvider>,
    any: Arc<dyn Any + Send + Sync>,
    /// Its tokens' version: one more each refresh.
    version: AtomicU64,
    /// Held while its tokens are refreshed.
    refreshing: AsyncLock,
}

/// The plugin installed (Ktor's `Auth` instance): its providers.
///
/// Kotlin: `Auth`
pub struct AuthPlugin {
    entries: Vec<Entry>,
    re_authorize_on_response: ReAuthorize,
}

impl fmt::Debug for AuthPlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Auth({} providers)", self.entries.len())
    }
}

impl AuthPlugin {
    /// Its providers, in the order they were added (Ktor's `providers`).
    pub fn providers(&self) -> Vec<Arc<dyn AuthProvider>> {
        self.entries.iter().map(|e| e.provider.clone()).collect()
    }

    /// The provider of type `P`, the first of them (Ktor's `authProvider<T>()`).
    pub fn provider<P: AuthProvider>(&self) -> Option<Arc<P>> {
        self.entries.iter().find_map(|e| e.any.clone().downcast::<P>().ok())
    }
}

/// Whether `provider` may send credentials to `request`'s URL: https (or wss), or a provider that allows plain HTTP.
fn may_send(provider: &dyn AuthProvider, request: &HttpRequestBuilder) -> bool {
    provider.allow_insecure() || request.url.build().is_ok_and(|u| u.protocol.is_secure())
}

/// The authentication plugin (Ktor's `Auth`).
///
/// Kotlin: `Auth`
#[derive(Clone, Copy, Debug)]
pub struct Auth;

impl HttpClientPlugin for Auth {
    type Config = AuthConfig;
    type Plugin = AuthPlugin;
    const KEY: &'static str = "DigestAuth";

    fn prepare(&self, config: AuthConfig) -> AuthPlugin {
        AuthPlugin {
            entries: config
                .providers
                .into_iter()
                .map(|(provider, any)| Entry {
                    provider,
                    any,
                    version: AtomicU64::new(0),
                    refreshing: AsyncLock::default(),
                })
                .collect(),
            re_authorize_on_response: config.re_authorize_on_response,
        }
    }

    fn install(plugin: Arc<AuthPlugin>, scope: &mut PluginInstaller<'_>) {
        // (the credentials sent up front, each provider's version of them noted)
        let up_front = plugin.clone();
        scope.on_request(RequestPhase::State, move |_, mut request: HttpRequestBuilder| {
            let plugin = up_front.clone();
            async move {
                let mut versions = Vec::new();
                for (i, e) in plugin.entries.iter().enumerate() {
                    if e.provider.send_without_request(&request) && may_send(&*e.provider, &request) {
                        let version = e.version.load(Ordering::Acquire);
                        e.provider.add_request_headers(&mut request, None).await;
                        versions.push((i, version));
                    }
                }
                if !versions.is_empty() {
                    request.attributes.put(TOKEN_VERSIONS, versions);
                }
                Ok(request)
            }
        });
        // (a 401 answered: the provider of its challenge, a refresh where the request's tokens are the latest, the
        // request sent again once with the credentials)
        scope.on_send(move |sender, request: HttpRequestBuilder| {
            let plugin = plugin.clone();
            async move {
                let mut call = sender.execute(request.clone()).await?;
                if !(plugin.re_authorize_on_response)(&call) || request.attributes.contains(AUTH_CIRCUIT_BREAKER) {
                    return Ok(call);
                }
                let repeatable = match request.body() {
                    Body::Content(c) => c.is_repeatable(),
                    _ => true,
                };
                if !repeatable {
                    return Ok(call);
                }
                let mut candidates: Vec<usize> =
                    (0..plugin.entries.len()).filter(|i| may_send(&*plugin.entries[*i].provider, &request)).collect();
                let mut versions = request.attributes.get(TOKEN_VERSIONS).cloned().unwrap_or_default();
                while (plugin.re_authorize_on_response)(&call) {
                    let Some((i, challenge)) = find_provider(&plugin, &call, &candidates) else { return Ok(call) };
                    let entry = &plugin.entries[i];
                    // (a refresh where this request had the latest tokens; where another's refresh came after them,
                    // that one's are sent)
                    if let Some(at) = versions.iter().position(|(p, _)| *p == i) {
                        let _turn = entry.refreshing.lock().await;
                        let current = entry.version.load(Ordering::Acquire);
                        if versions[at].1 >= current {
                            if !entry.provider.refresh_token(&call).await {
                                return Ok(call);
                            }
                            versions[at].1 = entry.version.fetch_add(1, Ordering::AcqRel) + 1;
                        } else {
                            versions[at].1 = current;
                        }
                    }
                    candidates.retain(|c| *c != i);
                    let mut again = request.clone();
                    entry.provider.add_request_headers(&mut again, challenge.as_ref()).await;
                    again.attributes.put(AUTH_CIRCUIT_BREAKER, ());
                    again.attributes.put(TOKEN_VERSIONS, versions.clone());
                    call.cancel_body();
                    call = sender.execute(again).await?;
                }
                Ok(call)
            }
        });
    }
}

/// The provider of `call`'s challenge among `candidates` (Ktor's `findProvider`): the first challenge one of them
/// answers; with no challenge, the one candidate where there is one.
fn find_provider(
    plugin: &AuthPlugin,
    call: &HttpResponse,
    candidates: &[usize],
) -> Option<(usize, Option<HttpAuthHeader>)> {
    let challenges: Vec<HttpAuthHeader> = call
        .headers
        .get_all(HttpHeaders::WWWAuthenticate)
        .unwrap_or_default()
        .iter()
        .flat_map(|h| parse_authorization_headers(h))
        .collect();
    if challenges.is_empty() {
        return match candidates {
            [one] => Some((*one, None)),
            _ => None,
        };
    }
    challenges.into_iter().find_map(|challenge| {
        candidates
            .iter()
            .find(|i| plugin.entries[**i].provider.is_applicable(&challenge))
            .map(|i| (*i, Some(challenge)))
    })
}

impl HttpClient {
    /// The client's provider of type `P`, if its `Auth` has one (Ktor's `authProvider<T>()`):
    /// `client.auth_provider::<BearerAuthProvider>().map(|p| p.clear_token())` after logging out.
    pub fn auth_provider<P: AuthProvider>(&self) -> Option<Arc<P>> {
        self.plugin_of::<Auth>().and_then(|a| a.provider::<P>())
    }

    /// The client's providers (Ktor's `authProviders`).
    pub fn auth_providers(&self) -> Vec<Arc<dyn AuthProvider>> {
        self.plugin_of::<Auth>().map(|a| a.providers()).unwrap_or_default()
    }
}
