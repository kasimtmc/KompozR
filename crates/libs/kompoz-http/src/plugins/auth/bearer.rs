//! Bearer tokens (Ktor's `bearer { }`, RFC 6750): loaded once by `load_tokens` and cached, sent as
//! `Authorization: Bearer <access token>`, refreshed by `refresh_tokens` after a 401 — once for every request
//! waiting on it.

use super::header::{AuthScheme, HttpAuthHeader};
use super::holder::{AuthTokenHolder, Loader};
use super::{AUTH_CIRCUIT_BREAKER, AuthProvider};
use crate::client::HttpClient;
use crate::headers::HttpHeaders;
use crate::request::{HttpRequestBuilder, LocalBoxFuture};
use crate::response::HttpResponse;
use std::fmt;
use std::future::Future;
use std::sync::Arc;

/// A bearer provider's tokens (Ktor's `BearerTokens`): the access token sent, the refresh token kept for the
/// refresh.
///
/// Kotlin: `BearerTokens(accessToken: String, refreshToken: String?)`
#[derive(Clone, PartialEq, Eq)]
pub struct BearerTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

impl BearerTokens {
    pub fn new(access_token: impl Into<String>, refresh_token: Option<String>) -> BearerTokens {
        BearerTokens { access_token: access_token.into(), refresh_token }
    }
}

impl fmt::Debug for BearerTokens {
    /// (the tokens' values are never written)
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "BearerTokens(accessToken=***, refreshToken={})",
            if self.refresh_token.is_some() { "***" } else { "null" }
        )
    }
}

/// What a refresh is given (Ktor's `RefreshTokensParams`, the receiver of `refreshTokens { }`): the client (to send
/// the refresh with: mark that request [`mark_as_refresh_token_request`](HttpRequestBuilder::mark_as_refresh_token_request)),
/// the 401 answered, and the tokens it answered.
///
/// Kotlin: `RefreshTokensParams`
#[derive(Clone)]
pub struct RefreshTokensParams {
    pub client: HttpClient,
    pub response: HttpResponse,
    pub old_tokens: Option<BearerTokens>,
}

impl RefreshTokensParams {
    /// `request` marked as the refresh's own (Ktor's `markAsRefreshTokenRequest()` in the block).
    pub fn mark_as_refresh_token_request(&self, request: &mut HttpRequestBuilder) {
        request.mark_as_refresh_token_request();
    }
}

type Refresh = Arc<dyn Fn(RefreshTokensParams) -> LocalBoxFuture<'static, Option<BearerTokens>> + Send + Sync>;
type SendWithoutRequest = Arc<dyn Fn(&HttpRequestBuilder) -> bool + Send + Sync>;

/// How a bearer provider gets its tokens (Ktor's `BearerAuthConfig`).
///
/// Kotlin: `BearerAuthConfig`
pub struct BearerAuthConfig {
    /// The realm it answers, any where none (Ktor's `realm`).
    pub realm: Option<String>,
    /// Whether it may send its tokens over plain `http://` (KompozR's: false).
    pub allow_insecure: bool,
    load_tokens: Loader<BearerTokens>,
    refresh_tokens: Refresh,
    send_without_request: SendWithoutRequest,
}

impl Default for BearerAuthConfig {
    fn default() -> Self {
        BearerAuthConfig {
            realm: None,
            allow_insecure: false,
            load_tokens: Arc::new(|| Box::pin(std::future::ready(None))),
            refresh_tokens: Arc::new(|_| Box::pin(std::future::ready(None))),
            send_without_request: Arc::new(|_| true),
        }
    }
}

impl fmt::Debug for BearerAuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BearerAuthConfig(realm={:?}, allow_insecure={})", self.realm, self.allow_insecure)
    }
}

impl BearerAuthConfig {
    /// Its realm set, none for any (Ktor's `realm = "…"`, in Kotlin syntax the assignment).
    pub fn set_realm(&mut self, realm: Option<String>) {
        self.realm = realm;
    }

    /// Whether it may send its credentials over plain `http://` set (in Kotlin syntax `allowInsecure = true`).
    pub fn set_allow_insecure(&mut self, allow: bool) {
        self.allow_insecure = allow;
    }

    /// Where the tokens come from first (Ktor's `loadTokens { }`): its tokens cached until `clear_token()`, none
    /// asked again next time.
    pub fn load_tokens<F>(&mut self, block: impl Fn() -> F + Send + Sync + 'static) -> &mut Self
    where
        F: Future<Output = Option<BearerTokens>> + 'static,
    {
        self.load_tokens = Arc::new(move || Box::pin(block()));
        self
    }

    /// New tokens after a 401 (Ktor's `refreshTokens { }`): once while every request waiting on it waits; none: the
    /// 401 is the answer (and the tokens are dropped).
    ///
    /// Kotlin: `refreshTokens(block: suspend RefreshTokensParams.() -> BearerTokens?)`
    pub fn refresh_tokens<F>(&mut self, block: impl Fn(RefreshTokensParams) -> F + Send + Sync + 'static) -> &mut Self
    where
        F: Future<Output = Option<BearerTokens>> + 'static,
    {
        self.refresh_tokens = Arc::new(move |p| Box::pin(block(p)));
        self
    }

    /// Which requests get the token before any challenge (Ktor's `sendWithoutRequest { }`; every one by default).
    ///
    /// Kotlin: `sendWithoutRequest(block: (HttpRequestBuilder) -> Boolean)`
    pub fn send_without_request(
        &mut self,
        block: impl Fn(&HttpRequestBuilder) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.send_without_request = Arc::new(block);
        self
    }
}

/// A bearer provider (Ktor's `BearerAuthProvider`): `client.auth_provider::<BearerAuthProvider>()`.
///
/// Kotlin: `BearerAuthProvider`
pub struct BearerAuthProvider {
    holder: AuthTokenHolder<BearerTokens>,
    refresh_tokens: Refresh,
    send_without_request: SendWithoutRequest,
    realm: Option<String>,
    allow_insecure: bool,
}

impl fmt::Debug for BearerAuthProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BearerAuthProvider(realm={:?})", self.realm)
    }
}

impl BearerAuthProvider {
    pub fn new(config: BearerAuthConfig) -> BearerAuthProvider {
        BearerAuthProvider {
            holder: AuthTokenHolder::new(config.load_tokens),
            refresh_tokens: config.refresh_tokens,
            send_without_request: config.send_without_request,
            realm: config.realm,
            allow_insecure: config.allow_insecure,
        }
    }

    /// The cached tokens dropped: the next request loads them again (Ktor's `clearToken()`; after logging out).
    pub fn clear_token(&self) {
        self.holder.clear_token();
    }
}

impl AuthProvider for BearerAuthProvider {
    fn send_without_request(&self, request: &HttpRequestBuilder) -> bool {
        (self.send_without_request)(request)
    }

    fn is_applicable(&self, auth: &HttpAuthHeader) -> bool {
        if !auth.is_scheme(AuthScheme::Bearer) {
            return false;
        }
        match &self.realm {
            None => true,
            Some(realm) => auth.parameter("realm") == Some(realm.as_str()),
        }
    }

    fn add_request_headers<'a>(
        &'a self,
        request: &'a mut HttpRequestBuilder,
        _auth_header: Option<&'a HttpAuthHeader>,
    ) -> LocalBoxFuture<'a, ()> {
        Box::pin(async move {
            // (a refresh's own request: the tokens held now, never waiting on the refresh it is part of)
            let tokens = if request.attributes.contains(AUTH_CIRCUIT_BREAKER) {
                self.holder.cached()
            } else {
                self.holder.load_token().await
            };
            if let Some(t) = tokens {
                request.headers.set(HttpHeaders::Authorization, format!("Bearer {}", t.access_token));
            }
        })
    }

    fn refresh_token<'a>(&'a self, response: &'a HttpResponse) -> LocalBoxFuture<'a, bool> {
        Box::pin(async move {
            let params = RefreshTokensParams {
                client: response.client().clone(),
                response: response.clone(),
                old_tokens: self.holder.cached(),
            };
            let refresh = self.refresh_tokens.clone();
            self.holder.set_token(async move { refresh(params).await }).await.is_some()
        })
    }

    fn allow_insecure(&self) -> bool {
        self.allow_insecure
    }
}
