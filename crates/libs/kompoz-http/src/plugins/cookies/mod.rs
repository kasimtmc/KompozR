//! `HttpCookies` (Ktor's): the client's cookie jar — the cookies of each answer's `Set-Cookie` kept in its storage,
//! a request's `Cookie` header made of what the storage has for its URL, on every hop (a redirect's too: the client
//! follows them itself while the plugin is installed, so each hop's cookies are taken and sent). RFC 6265's rules
//! (its parsing, the domain and path matching, `Secure`, expiry; see [`AcceptAllCookiesStorage`]); no public suffix
//! list (as Ktor's: a domain cookie of a single label, `com`, is refused).
//!
//! Storages: [`AcceptAllCookiesStorage`] (Ktor's default, in memory), [`ConstantCookiesStorage`] (Ktor's: fixed
//! cookies, none taken), and KompozR's [`PersistentCookiesStorage`] (the feature `persistent-cookies`: kept across
//! launches in a Preferences DataStore, the session cookies in memory only). A storage of the app's own implements
//! [`CookiesStorage`].
//!
//! The plugin is the only jar: the core layer turns each platform's own off. On the web the browser keeps the
//! cookies, hides `Set-Cookie` from scripts and never lets a script write a `Cookie` header: there the plugin can't
//! take an answer's cookies nor send its own, and a request carries the browser's cookies by its `credentials`
//! ([`RequestCredentials`]: Fetch's `same-origin` unless a request or the client's `DefaultRequest` says otherwise).

mod cookie;
mod date;
mod jar;
#[cfg(feature = "persistent-cookies")]
mod persistent;

pub use cookie::{
    Cookie, CookieEncoding, decode_cookie_value, encode_cookie_value, parse_client_cookies_header,
    parse_server_set_cookie_header, render_client_cookies,
};
pub use date::{GMTDate, Month, WeekDay, parse_cookie_date};
#[cfg(feature = "persistent-cookies")]
pub use persistent::PersistentCookiesStorage;

use crate::attributes::AttributeKey;
use crate::client::HttpClient;
use crate::headers::HttpHeaders;
use crate::plugin::{HttpClientPlugin, PluginInstaller, RequestPhase};
use crate::plugins::default_request::DefaultRequestBuilder;
use crate::plugins::redirect::REDIRECTS_BY_CLIENT;
use crate::request::{HttpRequestBuilder, LocalBoxFuture};
use crate::sync::AsyncLock;
use crate::url::Url;
use jar::Jar;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};

/// The wall clock in milliseconds (the web's too).
pub(crate) fn now_millis() -> i64 {
    kompoz_runtime::clock::current_time_millis()
}

/// Where a client's cookies are kept (Ktor's `CookiesStorage`): the cookies a request to a URL sends, and a cookie
/// an answer from a URL gave. Its futures are awaited where the call runs.
///
/// Kotlin: `CookiesStorage`
pub trait CookiesStorage: Send + Sync + 'static {
    /// The cookies a request to `request_url` sends, in the order they are sent (Ktor's `get`).
    fn get<'a>(&'a self, request_url: &'a Url) -> LocalBoxFuture<'a, Vec<Cookie>>;

    /// `cookie`, from an answer of `request_url`, kept where the storage's rules take it (Ktor's `addCookie`).
    fn add_cookie<'a>(&'a self, request_url: &'a Url, cookie: Cookie) -> LocalBoxFuture<'a, ()>;

    /// Closed with its client (Ktor's `close`).
    fn close(&self) {}
}

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Every cookie an answer gives kept in memory, by RFC 6265's rules (Ktor's `AcceptAllCookiesStorage`, the plugin's
/// default): host-only unless `Domain` says otherwise, a `Domain` the host isn't in refused (and a single label's, as
/// `com`), the default path the request's directory, `Max-Age` over `Expires`, the expired ones dropped, one of a
/// name, domain and path replaced by the next; `Secure` ones sent over https only; at most 4096 bytes a cookie, 50 a
/// domain and 3000 in all (the least recently used go). Clones are the same storage.
///
/// Kotlin: `AcceptAllCookiesStorage(clock: () -> Long = { getTimeMillis() })`
#[derive(Clone)]
pub struct AcceptAllCookiesStorage {
    jar: Arc<Mutex<Jar>>,
    clock: Clock,
}

impl Default for AcceptAllCookiesStorage {
    fn default() -> Self {
        AcceptAllCookiesStorage::new()
    }
}

impl AcceptAllCookiesStorage {
    /// An empty storage on the wall clock (Ktor's `AcceptAllCookiesStorage()`).
    pub fn new() -> AcceptAllCookiesStorage {
        AcceptAllCookiesStorage::with_clock(now_millis)
    }

    /// An empty storage on `clock` (milliseconds since the epoch: a test's; Ktor's `AcceptAllCookiesStorage(clock)`).
    pub fn with_clock(clock: impl Fn() -> i64 + Send + Sync + 'static) -> AcceptAllCookiesStorage {
        AcceptAllCookiesStorage { jar: Arc::new(Mutex::new(Jar::default())), clock: Arc::new(clock) }
    }

    fn jar(&self) -> std::sync::MutexGuard<'_, Jar> {
        self.jar.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl CookiesStorage for AcceptAllCookiesStorage {
    fn get<'a>(&'a self, request_url: &'a Url) -> LocalBoxFuture<'a, Vec<Cookie>> {
        let cookies = self.jar().get(request_url, (self.clock)());
        Box::pin(std::future::ready(cookies))
    }

    fn add_cookie<'a>(&'a self, request_url: &'a Url, cookie: Cookie) -> LocalBoxFuture<'a, ()> {
        let now = (self.clock)();
        self.jar().add(request_url, cookie, now);
        Box::pin(std::future::ready(()))
    }
}

impl fmt::Debug for AcceptAllCookiesStorage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AcceptAllCookiesStorage({} cookies)", self.jar().cookies.len())
    }
}

/// Fixed cookies, none of the answers' taken (Ktor's `ConstantCookiesStorage`): each sent where its domain and
/// path match (a cookie of no domain is `localhost`'s, of no path `/`'s, as Ktor fills them), a `Secure` one over
/// https only, an expired one never.
///
/// Kotlin: `ConstantCookiesStorage(vararg cookies: Cookie)`
#[derive(Clone, Debug)]
pub struct ConstantCookiesStorage {
    cookies: Arc<Vec<Cookie>>,
}

impl ConstantCookiesStorage {
    /// The storage of `cookies` (Ktor's `ConstantCookiesStorage(vararg cookies)`).
    pub fn new(cookies: impl IntoIterator<Item = Cookie>) -> ConstantCookiesStorage {
        let cookies = cookies
            .into_iter()
            .map(|c| Cookie {
                domain: Some(jar::canonical_host(c.domain.as_deref().unwrap_or("localhost").trim_start_matches('.'))),
                path: Some(c.path.clone().filter(|p| p.starts_with('/')).unwrap_or_else(|| "/".into())),
                ..c
            })
            .collect();
        ConstantCookiesStorage { cookies: Arc::new(cookies) }
    }
}

impl CookiesStorage for ConstantCookiesStorage {
    fn get<'a>(&'a self, request_url: &'a Url) -> LocalBoxFuture<'a, Vec<Cookie>> {
        let host = jar::canonical_host(&request_url.host);
        let path = jar::request_path(request_url);
        let now = now_millis();
        let cookies = self
            .cookies
            .iter()
            .filter(|c| {
                let expired = match (c.max_age, c.expires) {
                    (Some(age), _) => age <= 0,
                    (None, Some(d)) => d.timestamp <= now,
                    (None, None) => false,
                };
                !expired
                    && jar::domain_match(&host, c.domain.as_deref().unwrap_or(""))
                    && jar::path_match(path, c.path.as_deref().unwrap_or("/"))
                    && (!c.secure || request_url.protocol.is_secure())
            })
            .cloned()
            .collect();
        Box::pin(std::future::ready(cookies))
    }

    fn add_cookie<'a>(&'a self, _: &'a Url, _: Cookie) -> LocalBoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }
}

type DefaultBlock = Arc<dyn Fn(Arc<dyn CookiesStorage>) -> LocalBoxFuture<'static, ()> + Send + Sync>;

/// How `HttpCookies` is set up (Ktor's `HttpCookiesConfig`): its storage, and what is put in it before the first
/// request.
///
/// Kotlin: `HttpCookiesConfig`
pub struct HttpCookiesConfig {
    /// Where the cookies are kept (Ktor's `storage`; an [`AcceptAllCookiesStorage`] by default).
    pub storage: Box<dyn CookiesStorage>,
    defaults: Vec<DefaultBlock>,
}

impl Default for HttpCookiesConfig {
    fn default() -> Self {
        HttpCookiesConfig { storage: Box::new(AcceptAllCookiesStorage::new()), defaults: Vec::new() }
    }
}

impl fmt::Debug for HttpCookiesConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HttpCookiesConfig({} default blocks)", self.defaults.len())
    }
}

impl HttpCookiesConfig {
    /// Where the cookies are kept set (Ktor's `storage = AcceptAllCookiesStorage()`, in Kotlin syntax the
    /// assignment).
    pub fn set_storage(&mut self, storage: impl CookiesStorage) {
        self.storage = Box::new(storage);
    }

    /// `block` run with the storage once, before the client's first request reads or writes it (Ktor's
    /// `default { addCookie(url, cookie) }`).
    pub fn default<F>(&mut self, block: impl Fn(Arc<dyn CookiesStorage>) -> F + Send + Sync + 'static) -> &mut Self
    where
        F: Future<Output = ()> + 'static,
    {
        self.defaults.push(Arc::new(move |s| Box::pin(block(s))));
        self
    }
}

/// The plugin installed (Ktor's `HttpCookies` instance): its storage.
///
/// Kotlin: `HttpCookies`
pub struct HttpCookiesPlugin {
    storage: Arc<dyn CookiesStorage>,
    defaults: Vec<DefaultBlock>,
    initialized: Mutex<bool>,
    initializing: AsyncLock,
}

impl fmt::Debug for HttpCookiesPlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HttpCookies")
    }
}

impl HttpCookiesPlugin {
    /// Its storage.
    pub fn storage(&self) -> &Arc<dyn CookiesStorage> {
        &self.storage
    }

    /// The config's `default` blocks run, once.
    async fn initialized(&self) {
        let done = || *self.initialized.lock().unwrap_or_else(|e| e.into_inner());
        if done() {
            return;
        }
        let _turn = self.initializing.lock().await;
        if done() {
            return;
        }
        for block in &self.defaults {
            block(self.storage.clone()).await;
        }
        *self.initialized.lock().unwrap_or_else(|e| e.into_inner()) = true;
    }

    /// The cookies a request to `request_url` sends (Ktor's `HttpCookies.get`).
    pub async fn get(&self, request_url: &Url) -> Vec<Cookie> {
        self.initialized().await;
        self.storage.get(request_url).await
    }
}

/// The cookies plugin (Ktor's `HttpCookies`).
///
/// Kotlin: `HttpCookies`
#[derive(Clone, Copy, Debug)]
pub struct HttpCookies;

/// What a request's own `Cookie` header had (Ktor's `CLIENT_COOKIES`): sent with the storage's to its origin.
#[derive(Clone, Debug)]
struct ClientCookies {
    origin: Url,
    pairs: Vec<(String, String)>,
}

const CLIENT_COOKIES: AttributeKey<ClientCookies> = AttributeKey::new("KtorClientCookies");

impl HttpClientPlugin for HttpCookies {
    type Config = HttpCookiesConfig;
    type Plugin = HttpCookiesPlugin;
    const KEY: &'static str = "HttpCookies";

    fn prepare(&self, config: HttpCookiesConfig) -> HttpCookiesPlugin {
        HttpCookiesPlugin {
            storage: Arc::from(config.storage),
            defaults: config.defaults,
            initialized: Mutex::new(false),
            initializing: AsyncLock::default(),
        }
    }

    fn install(plugin: Arc<HttpCookiesPlugin>, scope: &mut PluginInstaller<'_>) {
        // (the request's own cookies taken out of its header, sent again on each hop to its origin; the client's
        // redirects followed by the client, so each hop goes through the plugin)
        scope.on_request(RequestPhase::State, |_, mut request: HttpRequestBuilder| async move {
            request.attributes.put(REDIRECTS_BY_CLIENT, ());
            if let Some(header) = request.headers.get_all(HttpHeaders::Cookie).map(|v| v.join("; ")) {
                request.headers.remove(HttpHeaders::Cookie);
                if let Ok(origin) = request.url.build() {
                    let pairs = parse_client_cookies_header(&header);
                    request.attributes.put(CLIENT_COOKIES, ClientCookies { origin, pairs });
                }
            }
            Ok(request)
        });
        // (each hop's `Cookie`: before the monitoring hooks, so `Logging` sees it, as Ktor's send pipeline's State
        // comes before its Monitoring)
        let sending = plugin.clone();
        scope.on_send_state(move |sender, mut request: HttpRequestBuilder| {
            let plugin = sending.clone();
            async move {
                if let Ok(url) = request.url.build() {
                    let mut parts: Vec<String> = Vec::new();
                    if let Some(own) = request.attributes.get(CLIENT_COOKIES)
                        && own.origin.same_origin(&url)
                    {
                        parts.extend(own.pairs.iter().map(|(n, v)| format!("{n}={v}")));
                    }
                    let stored = plugin.get(&url).await;
                    parts.extend(stored.iter().map(Cookie::to_string));
                    if parts.is_empty() {
                        request.headers.remove(HttpHeaders::Cookie);
                    } else {
                        request.headers.set(HttpHeaders::Cookie, parts.join("; "));
                    }
                }
                sender.execute(request).await
            }
        });
        // (each answer's `Set-Cookie`s, a redirect's and a 401's too, kept as from the URL that answered)
        let taking = plugin.clone();
        scope.on_response(move |response| {
            let plugin = taking.clone();
            async move {
                plugin.initialized().await;
                let url = response.request.url.clone();
                let headers: Vec<String> =
                    response.headers.get_all(HttpHeaders::SetCookie).map(<[String]>::to_vec).unwrap_or_default();
                for header in &headers {
                    for one in cookie::split_set_cookie_headers(header) {
                        if let Some(c) = parse_server_set_cookie_header(one) {
                            plugin.storage.add_cookie(&url, c).await;
                        }
                    }
                }
                Ok(())
            }
        });
        let closing = plugin;
        scope.on_close(move || closing.storage.close());
    }
}

impl HttpClient {
    /// The cookies a request to `url` would send (Ktor's `client.cookies(urlString)`): none where the client has no
    /// `HttpCookies` or `url` isn't one.
    pub async fn cookies(&self, url: &str) -> Vec<Cookie> {
        match Url::parse(url) {
            Ok(u) => self.cookies_of(&u).await,
            Err(_) => Vec::new(),
        }
    }

    /// The cookies a request to `url` would send (Ktor's `client.cookies(url: Url)`).
    pub async fn cookies_of(&self, url: &Url) -> Vec<Cookie> {
        match self.plugin_of::<HttpCookies>() {
            Some(p) => p.get(url).await,
            None => Vec::new(),
        }
    }
}

/// Whether the web's `fetch` sends the browser's cookies and credentials with a request (Fetch's
/// `RequestCredentials`; Ktor's JS engine's `credentials` of its `RequestInit`). Natively nothing: the platform's
/// own jars are off.
///
/// Kotlin: `RequestCredentials`
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RequestCredentials {
    /// Never.
    OMIT,
    /// To the page's own origin only (Fetch's default).
    #[default]
    SAME_ORIGIN,
    /// To every origin (the server must allow it: `Access-Control-Allow-Credentials`).
    INCLUDE,
}

/// A request's own [`RequestCredentials`] (the web's `fetch`).
pub const FETCH_CREDENTIALS: AttributeKey<RequestCredentials> = AttributeKey::new("FetchCredentials");

impl HttpRequestBuilder {
    /// Whether the web's `fetch` sends the browser's cookies with this request (Fetch's `credentials`): Ktor's
    /// `fetchOptions { credentials = … }`. Natively it changes nothing.
    pub fn credentials(&mut self, credentials: RequestCredentials) -> &mut Self {
        self.attributes.put(FETCH_CREDENTIALS, credentials);
        self
    }
}

impl DefaultRequestBuilder {
    /// The web's `fetch` credentials of every request that sets none ([`HttpRequestBuilder::credentials`]): a
    /// client's `defaultRequest { credentials(INCLUDE) }`.
    pub fn credentials(&mut self, credentials: RequestCredentials) -> &mut Self {
        self.attributes.put(FETCH_CREDENTIALS, credentials);
        self
    }
}
