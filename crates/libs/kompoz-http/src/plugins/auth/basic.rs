//! Basic (Ktor's `basic { }`, RFC 7617): `Authorization: Basic base64(user:password)`, its user and password (UTF-8)
//! from `credentials`, cached until `clear_token()`; sent after a `Basic` challenge, or up front where
//! `send_without_request` says so.

use super::header::{AuthScheme, HttpAuthHeader};
use super::holder::{AuthTokenHolder, Loader};
use super::{AUTH_CIRCUIT_BREAKER, AuthProvider};
use crate::headers::HttpHeaders;
use crate::request::{HttpRequestBuilder, LocalBoxFuture};
use crate::response::HttpResponse;
use std::fmt;
use std::future::Future;
use std::sync::Arc;

/// A user and password (Ktor's `BasicAuthCredentials`).
///
/// Kotlin: `BasicAuthCredentials(username: String, password: String)`
#[derive(Clone, PartialEq, Eq)]
pub struct BasicAuthCredentials {
    pub username: String,
    pub password: String,
}

impl BasicAuthCredentials {
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> BasicAuthCredentials {
        BasicAuthCredentials { username: username.into(), password: password.into() }
    }
}

impl fmt::Debug for BasicAuthCredentials {
    /// (the password is never written)
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BasicAuthCredentials(username={:?}, password=***)", self.username)
    }
}

type SendWithoutRequest = Arc<dyn Fn(&HttpRequestBuilder) -> bool + Send + Sync>;

/// How a basic provider gets its credentials (Ktor's `BasicAuthConfig`).
///
/// Kotlin: `BasicAuthConfig`
pub struct BasicAuthConfig {
    /// The realm it answers, any where none (Ktor's `realm`).
    pub realm: Option<String>,
    /// Whether it may send its credentials over plain `http://` (KompozR's: false).
    pub allow_insecure: bool,
    credentials: Loader<BasicAuthCredentials>,
    send_without_request: SendWithoutRequest,
}

impl Default for BasicAuthConfig {
    fn default() -> Self {
        BasicAuthConfig {
            realm: None,
            allow_insecure: false,
            credentials: Arc::new(|| Box::pin(std::future::ready(None))),
            send_without_request: Arc::new(|_| false),
        }
    }
}

impl fmt::Debug for BasicAuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BasicAuthConfig(realm={:?}, allow_insecure={})", self.realm, self.allow_insecure)
    }
}

impl BasicAuthConfig {
    /// Its realm set, none for any (Ktor's `realm = "…"`, in Kotlin syntax the assignment).
    pub fn set_realm(&mut self, realm: Option<String>) {
        self.realm = realm;
    }

    /// Whether it may send its credentials over plain `http://` set (in Kotlin syntax `allowInsecure = true`).
    pub fn set_allow_insecure(&mut self, allow: bool) {
        self.allow_insecure = allow;
    }

    /// Where the user and password come from (Ktor's `credentials { }`): cached until `clear_token()`.
    pub fn credentials<F>(&mut self, block: impl Fn() -> F + Send + Sync + 'static) -> &mut Self
    where
        F: Future<Output = Option<BasicAuthCredentials>> + 'static,
    {
        self.credentials = Arc::new(move || Box::pin(block()));
        self
    }

    /// Which requests get the credentials before any challenge (Ktor's `sendWithoutRequest { }`; none by default).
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

/// A basic provider (Ktor's `BasicAuthProvider`).
///
/// Kotlin: `BasicAuthProvider`
pub struct BasicAuthProvider {
    holder: AuthTokenHolder<BasicAuthCredentials>,
    send_without_request: SendWithoutRequest,
    realm: Option<String>,
    allow_insecure: bool,
}

impl fmt::Debug for BasicAuthProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BasicAuthProvider(realm={:?})", self.realm)
    }
}

/// `Basic base64(user:password)` (Ktor's `constructBasicAuthValue`).
pub(crate) fn basic_auth_value(credentials: &BasicAuthCredentials) -> String {
    let pair = format!("{}:{}", credentials.username, credentials.password);
    format!("Basic {}", kompoz_crypto::base64::encode(pair.as_bytes()))
}

impl BasicAuthProvider {
    pub fn new(config: BasicAuthConfig) -> BasicAuthProvider {
        BasicAuthProvider {
            holder: AuthTokenHolder::new(config.credentials),
            send_without_request: config.send_without_request,
            realm: config.realm,
            allow_insecure: config.allow_insecure,
        }
    }

    /// The cached credentials dropped: the next request asks for them again (Ktor's `clearToken()`).
    pub fn clear_token(&self) {
        self.holder.clear_token();
    }
}

impl AuthProvider for BasicAuthProvider {
    fn send_without_request(&self, request: &HttpRequestBuilder) -> bool {
        (self.send_without_request)(request)
    }

    fn is_applicable(&self, auth: &HttpAuthHeader) -> bool {
        if !auth.is_scheme(AuthScheme::Basic) {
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
            let credentials = if request.attributes.contains(AUTH_CIRCUIT_BREAKER) {
                self.holder.cached()
            } else {
                self.holder.load_token().await
            };
            if let Some(c) = credentials {
                request.headers.set(HttpHeaders::Authorization, basic_auth_value(&c));
            }
        })
    }

    fn refresh_token<'a>(&'a self, _response: &'a HttpResponse) -> LocalBoxFuture<'a, bool> {
        Box::pin(async move {
            // (Ktor's: the credentials asked for again; sent again whatever they are)
            self.holder.reload().await;
            true
        })
    }

    fn allow_insecure(&self) -> bool {
        self.allow_insecure
    }
}
