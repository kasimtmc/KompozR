//! Digest (Ktor's `digest { }`, RFC 7616): the response to a `Digest` challenge — its algorithm `MD5`, `MD5-sess`,
//! `SHA-256` or `SHA-256-sess` (the challenge's, else the config's `algorithm_name`), its `qop` `auth` (or `auth-int`
//! where that is all the server offers and the body is held), a nonce count per nonce, a client nonce of the system's
//! randomness, `userhash` where the server asks for it. The last challenge is kept: `send_without_request` sends a
//! request's credentials on its nonce before any new challenge.
//!
//! What Ktor's does otherwise, RFC 7616 is followed in: the count is eight hexadecimal digits, one `qop` is chosen of
//! those offered, and the challenge's algorithm is used.

use super::header::{AuthScheme, HttpAuthHeader, quote};
use super::holder::{AuthTokenHolder, Loader};
use super::{AUTH_CIRCUIT_BREAKER, AuthProvider};
use crate::headers::HttpHeaders;
use crate::request::{HttpRequestBuilder, LocalBoxFuture};
use crate::response::HttpResponse;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};

/// A user and password (Ktor's `DigestAuthCredentials`).
///
/// Kotlin: `DigestAuthCredentials(username: String, password: String)`
#[derive(Clone, PartialEq, Eq)]
pub struct DigestAuthCredentials {
    pub username: String,
    pub password: String,
}

impl DigestAuthCredentials {
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> DigestAuthCredentials {
        DigestAuthCredentials { username: username.into(), password: password.into() }
    }
}

impl fmt::Debug for DigestAuthCredentials {
    /// (the password is never written)
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DigestAuthCredentials(username={:?}, password=***)", self.username)
    }
}

/// A digest's hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Algorithm {
    Md5,
    Md5Sess,
    Sha256,
    Sha256Sess,
}

impl Algorithm {
    pub(crate) fn of(name: &str) -> Option<Algorithm> {
        Some(match name.to_ascii_uppercase().as_str() {
            "MD5" => Algorithm::Md5,
            "MD5-SESS" => Algorithm::Md5Sess,
            "SHA-256" => Algorithm::Sha256,
            "SHA-256-SESS" => Algorithm::Sha256Sess,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Algorithm::Md5 => "MD5",
            Algorithm::Md5Sess => "MD5-sess",
            Algorithm::Sha256 => "SHA-256",
            Algorithm::Sha256Sess => "SHA-256-sess",
        }
    }

    fn is_session(self) -> bool {
        matches!(self, Algorithm::Md5Sess | Algorithm::Sha256Sess)
    }

    /// `H(data)`, lowercase hexadecimal.
    fn h(self, data: &[u8]) -> String {
        let digest: Vec<u8> = match self {
            Algorithm::Md5 | Algorithm::Md5Sess => kompoz_crypto::md5::md5(data).to_vec(),
            Algorithm::Sha256 | Algorithm::Sha256Sess => kompoz_crypto::sha256::sha256(data).to_vec(),
        };
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// A server's challenge as a digest answers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Challenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    /// The `qop` chosen (`auth`, `auth-int`); none for RFC 2069's digest.
    pub qop: Option<String>,
    pub algorithm: Algorithm,
    pub userhash: bool,
}

impl Challenge {
    /// `auth` read as a challenge this provider can answer (`default_algorithm` where it names none).
    pub(crate) fn of(auth: &HttpAuthHeader, default_algorithm: &str) -> Option<Challenge> {
        if !auth.is_scheme(AuthScheme::Digest) {
            return None;
        }
        let algorithm = Algorithm::of(auth.parameter("algorithm").unwrap_or(default_algorithm))?;
        let qop = match auth.parameter("qop") {
            None => None,
            Some(offered) => {
                let offered: Vec<&str> = offered.split(',').map(str::trim).collect();
                if offered.iter().any(|q| q.eq_ignore_ascii_case("auth")) {
                    Some("auth".to_string())
                } else if offered.iter().any(|q| q.eq_ignore_ascii_case("auth-int")) {
                    Some("auth-int".to_string())
                } else {
                    return None;
                }
            }
        };
        Some(Challenge {
            realm: auth.parameter("realm")?.to_string(),
            nonce: auth.parameter("nonce")?.to_string(),
            opaque: auth.parameter("opaque").map(str::to_string),
            qop,
            algorithm,
            userhash: auth.parameter("userhash").is_some_and(|u| u.eq_ignore_ascii_case("true")),
        })
    }
}

/// The `Authorization` value answering `challenge` for a request of `method` to `uri` (RFC 7616 §3.4): its count
/// `nc`, its client nonce `cnonce`, the body's bytes where the `qop` is `auth-int`.
pub(crate) fn authorization(
    challenge: &Challenge,
    credentials: &DigestAuthCredentials,
    method: &str,
    uri: &str,
    body: &[u8],
    nc: u32,
    cnonce: &str,
) -> String {
    let alg = challenge.algorithm;
    let nc = format!("{nc:08x}");
    let mut a1 = alg.h(format!("{}:{}:{}", credentials.username, challenge.realm, credentials.password).as_bytes());
    if alg.is_session() {
        a1 = alg.h(format!("{a1}:{}:{cnonce}", challenge.nonce).as_bytes());
    }
    let a2 = match challenge.qop.as_deref() {
        Some("auth-int") => alg.h(format!("{method}:{uri}:{}", alg.h(body)).as_bytes()),
        _ => alg.h(format!("{method}:{uri}").as_bytes()),
    };
    let response = match &challenge.qop {
        Some(qop) => alg.h(format!("{a1}:{}:{nc}:{cnonce}:{qop}:{a2}", challenge.nonce).as_bytes()),
        None => alg.h(format!("{a1}:{}:{a2}", challenge.nonce).as_bytes()),
    };
    let username = if challenge.userhash {
        alg.h(format!("{}:{}", credentials.username, challenge.realm).as_bytes())
    } else {
        credentials.username.clone()
    };
    let mut parts = vec![
        format!("username={}", quote(&username)),
        format!("realm={}", quote(&challenge.realm)),
        format!("uri={}", quote(uri)),
        format!("algorithm={}", alg.name()),
        format!("nonce={}", quote(&challenge.nonce)),
    ];
    if let Some(qop) = &challenge.qop {
        parts.push(format!("nc={nc}"));
        parts.push(format!("cnonce={}", quote(cnonce)));
        parts.push(format!("qop={qop}"));
    }
    parts.push(format!("response={}", quote(&response)));
    if let Some(opaque) = &challenge.opaque {
        parts.push(format!("opaque={}", quote(opaque)));
    }
    if challenge.userhash {
        parts.push("userhash=true".into());
    }
    format!("Digest {}", parts.join(", "))
}

/// A client nonce: 16 bytes of the system's randomness, in hexadecimal.
fn client_nonce() -> Option<String> {
    let mut bytes = [0u8; 16];
    #[cfg(not(target_family = "wasm"))]
    kompoz_crypto::random::fill(&mut bytes).ok()?;
    #[cfg(target_family = "wasm")]
    crate::web::random(&mut bytes).then_some(())?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

type SendWithoutRequest = Arc<dyn Fn(&HttpRequestBuilder) -> bool + Send + Sync>;

/// How a digest provider gets its credentials (Ktor's `DigestAuthConfig`).
///
/// Kotlin: `DigestAuthConfig`
pub struct DigestAuthConfig {
    /// The algorithm where a challenge names none (Ktor's `algorithmName`, `MD5`).
    pub algorithm_name: String,
    /// The realm it answers, any where none (Ktor's `realm`).
    pub realm: Option<String>,
    /// Whether it may send its credentials over plain `http://` (KompozR's: false).
    pub allow_insecure: bool,
    credentials: Loader<DigestAuthCredentials>,
    send_without_request: SendWithoutRequest,
}

impl Default for DigestAuthConfig {
    fn default() -> Self {
        DigestAuthConfig {
            algorithm_name: "MD5".into(),
            realm: None,
            allow_insecure: false,
            credentials: Arc::new(|| Box::pin(std::future::ready(None))),
            send_without_request: Arc::new(|_| false),
        }
    }
}

impl fmt::Debug for DigestAuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DigestAuthConfig(algorithm_name={:?}, realm={:?})", self.algorithm_name, self.realm)
    }
}

impl DigestAuthConfig {
    /// Its realm set, none for any (Ktor's `realm = "…"`, in Kotlin syntax the assignment).
    pub fn set_realm(&mut self, realm: Option<String>) {
        self.realm = realm;
    }

    /// The algorithm where a challenge names none set (Ktor's `algorithmName = "SHA-256"`).
    pub fn set_algorithm_name(&mut self, name: impl Into<String>) {
        self.algorithm_name = name.into();
    }

    /// Whether it may send its credentials over plain `http://` set (in Kotlin syntax `allowInsecure = true`).
    pub fn set_allow_insecure(&mut self, allow: bool) {
        self.allow_insecure = allow;
    }

    /// Where the user and password come from (Ktor's `credentials { }`): cached until `clear_token()`.
    pub fn credentials<F>(&mut self, block: impl Fn() -> F + Send + Sync + 'static) -> &mut Self
    where
        F: Future<Output = Option<DigestAuthCredentials>> + 'static,
    {
        self.credentials = Arc::new(move || Box::pin(block()));
        self
    }

    /// Which requests get credentials before a new challenge, on the last one's nonce (KompozR's, as basic's
    /// `sendWithoutRequest { }`; none by default, and none before a first challenge).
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

/// The nonce answered last and its count.
#[derive(Default)]
struct Count {
    nonce: String,
    nc: u32,
}

/// A digest provider (Ktor's `DigestAuthProvider`).
///
/// Kotlin: `DigestAuthProvider`
pub struct DigestAuthProvider {
    holder: AuthTokenHolder<DigestAuthCredentials>,
    send_without_request: SendWithoutRequest,
    algorithm_name: String,
    realm: Option<String>,
    allow_insecure: bool,
    challenge: Mutex<Option<Challenge>>,
    count: Mutex<Count>,
}

impl fmt::Debug for DigestAuthProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DigestAuthProvider(realm={:?})", self.realm)
    }
}

impl DigestAuthProvider {
    pub fn new(config: DigestAuthConfig) -> DigestAuthProvider {
        DigestAuthProvider {
            holder: AuthTokenHolder::new(config.credentials),
            send_without_request: config.send_without_request,
            algorithm_name: config.algorithm_name,
            realm: config.realm,
            allow_insecure: config.allow_insecure,
            challenge: Mutex::new(None),
            count: Mutex::new(Count::default()),
        }
    }

    /// The cached credentials and the last challenge dropped (Ktor's `clearToken()`).
    pub fn clear_token(&self) {
        self.holder.clear_token();
        *self.challenge.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// The next count of `nonce`'s.
    fn next_count(&self, nonce: &str) -> u32 {
        let mut c = self.count.lock().unwrap_or_else(|e| e.into_inner());
        if c.nonce != nonce {
            c.nonce = nonce.to_string();
            c.nc = 0;
        }
        c.nc = c.nc.wrapping_add(1);
        c.nc
    }
}

impl AuthProvider for DigestAuthProvider {
    fn send_without_request(&self, request: &HttpRequestBuilder) -> bool {
        self.challenge.lock().unwrap_or_else(|e| e.into_inner()).is_some() && (self.send_without_request)(request)
    }

    fn is_applicable(&self, auth: &HttpAuthHeader) -> bool {
        match Challenge::of(auth, &self.algorithm_name) {
            Some(c) => self.realm.as_ref().is_none_or(|r| *r == c.realm),
            None => false,
        }
    }

    fn add_request_headers<'a>(
        &'a self,
        request: &'a mut HttpRequestBuilder,
        auth_header: Option<&'a HttpAuthHeader>,
    ) -> LocalBoxFuture<'a, ()> {
        Box::pin(async move {
            let challenge = match auth_header.and_then(|h| Challenge::of(h, &self.algorithm_name)) {
                Some(c) => {
                    *self.challenge.lock().unwrap_or_else(|e| e.into_inner()) = Some(c.clone());
                    c
                }
                None => match self.challenge.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                    Some(c) => c,
                    None => return,
                },
            };
            let credentials = if request.attributes.contains(AUTH_CIRCUIT_BREAKER) {
                self.holder.cached()
            } else {
                self.holder.load_token().await
            };
            let Some(credentials) = credentials else { return };
            let Ok(data) = request.build() else { return };
            let body = match (challenge.qop.as_deref(), data.body.bytes()) {
                (Some("auth-int"), Some(b)) => b.to_vec(),
                // (a body not held can't be hashed: `auth-int` can't be answered)
                (Some("auth-int"), None) => return,
                _ => Vec::new(),
            };
            let Some(cnonce) = client_nonce() else {
                kompoz_platform_sys::system::log("kompoz-http: no randomness for a digest's client nonce");
                return;
            };
            let nc = self.next_count(&challenge.nonce);
            let uri = data.url.encoded_path_and_query();
            let value = authorization(&challenge, &credentials, data.method.value(), &uri, &body, nc, &cnonce);
            request.headers.set(HttpHeaders::Authorization, value);
        })
    }

    fn refresh_token<'a>(&'a self, _response: &'a HttpResponse) -> LocalBoxFuture<'a, bool> {
        Box::pin(async move {
            self.holder.reload().await;
            true
        })
    }

    fn allow_insecure(&self) -> bool {
        self.allow_insecure
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::auth::header::parse_authorization_header;

    fn challenge(header: &str) -> Challenge {
        Challenge::of(&parse_authorization_header(header).unwrap(), "MD5").unwrap()
    }

    #[test]
    fn rfc_7616_examples() {
        // (RFC 7616 §3.9.1: the same challenge with SHA-256 and MD5)
        let credentials = DigestAuthCredentials::new("Mufasa", "Circle of Life");
        let cnonce = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";
        let sha = challenge(
            r#"Digest realm="http-auth@example.org", qop="auth, auth-int", algorithm=SHA-256, nonce="7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v", opaque="FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS""#,
        );
        assert_eq!(
            authorization(&sha, &credentials, "GET", "/dir/index.html", b"", 1, cnonce),
            r#"Digest username="Mufasa", realm="http-auth@example.org", uri="/dir/index.html", algorithm=SHA-256, nonce="7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v", nc=00000001, cnonce="f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ", qop=auth, response="753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1", opaque="FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS""#
        );
        let md5 = challenge(
            r#"Digest realm="http-auth@example.org", qop="auth, auth-int", algorithm=MD5, nonce="7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v", opaque="FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS""#,
        );
        let header = authorization(&md5, &credentials, "GET", "/dir/index.html", b"", 1, cnonce);
        assert!(header.contains(r#"response="8ca523f5e9506fed4657c9700eebdbec""#), "{header}");
        // (RFC 2617 §3.5's: no algorithm named, MD5)
        let old = challenge(
            r#"Digest realm="testrealm@host.com", qop="auth,auth-int", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="5ccc069c403ebaf9f0171e9517f40e41""#,
        );
        let header = authorization(
            &old,
            &DigestAuthCredentials::new("Mufasa", "Circle Of Life"),
            "GET",
            "/dir/index.html",
            b"",
            1,
            "0a4f113b",
        );
        assert!(header.contains(r#"response="6629fae49393a05397450978507c4ef1""#), "{header}");
        assert!(header.contains("algorithm=MD5, "));
    }

    #[test]
    fn challenges_answered_or_not() {
        let c = challenge(r#"Digest realm="r", nonce="n", qop="auth-int", userhash=true, algorithm=sha-256-sess"#);
        assert_eq!((c.algorithm, c.qop.as_deref(), c.userhash), (Algorithm::Sha256Sess, Some("auth-int"), true));
        let header = authorization(&c, &DigestAuthCredentials::new("u", "p"), "POST", "/x", b"body", 255, "c");
        assert!(header.contains("nc=000000ff") && header.contains("userhash=true") && header.contains("qop=auth-int"));
        assert!(!header.contains("username=\"u\""));
        // (RFC 2069: no qop, no count)
        let c = challenge(r#"Digest realm="r", nonce="n""#);
        let header = authorization(&c, &DigestAuthCredentials::new("u", "p"), "GET", "/", b"", 1, "c");
        assert!(!header.contains("nc=") && !header.contains("qop="));
        // (refused: another scheme, an algorithm not had, no nonce, an unknown qop)
        let refused = |h: &str| Challenge::of(&parse_authorization_header(h).unwrap(), "MD5").is_none();
        assert!(refused(r#"Basic realm="r""#));
        assert!(refused(r#"Digest realm="r", nonce="n", algorithm=SHA-512-256"#));
        assert!(refused(r#"Digest realm="r""#));
        assert!(refused(r#"Digest realm="r", nonce="n", qop="other""#));
    }
}
