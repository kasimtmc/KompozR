//! `PersistentCookiesStorage` (KompozR's; the feature `persistent-cookies`): the cookies kept across launches in a
//! Preferences DataStore of the app's (kompoz-datastore). The rules are `AcceptAllCookiesStorage`'s (RFC 6265's);
//! session cookies (no `Max-Age`, no `Expires`) stay in memory only, and the expired ones are dropped as the store
//! is first read. Each cookie is a preference of its own (`cookie\t<name>\t<domain>\t<path>`), so the store may hold
//! the app's other settings too.

use super::cookie::{Cookie, CookieEncoding};
use super::jar::{Jar, Stored};
use super::{CookiesStorage, now_millis};
use crate::request::LocalBoxFuture;
use crate::sync::AsyncLock;
use crate::url::Url;
use kompoz_datastore::{DataStore, MutablePreferences, Preferences, PreferencesValue, string_preferences_key};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The prefix of the preferences that are cookies.
const KEY_PREFIX: &str = "cookie\t";
/// The records' format.
const FORMAT: &str = "1";

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

struct Inner {
    store: DataStore<Preferences>,
    jar: Mutex<Jar>,
    loaded: Mutex<bool>,
    loading: AsyncLock,
    clock: Clock,
}

/// Cookies kept across launches (KompozR's; Ktor has none): RFC 6265's rules as `AcceptAllCookiesStorage`'s, the
/// persistent cookies written to a Preferences DataStore, the session cookies in memory only. Clones are the same
/// storage; `PersistentCookiesStorage::new(name)` gives the same one for a name each time (its store is the app's
/// `preferences_data_store(name)`).
///
/// Kotlin: `PersistentCookiesStorage(name: String)`
#[derive(Clone)]
pub struct PersistentCookiesStorage {
    inner: Arc<Inner>,
}

static BY_NAME: Mutex<Option<HashMap<String, PersistentCookiesStorage>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl PersistentCookiesStorage {
    /// The storage kept in the app's preferences store `name` (`preferences_data_store(name)`): the same storage
    /// each time it is asked for by that name.
    pub fn new(name: &str) -> PersistentCookiesStorage {
        let mut by_name = lock(&BY_NAME);
        by_name
            .get_or_insert_with(HashMap::new)
            .entry(name.to_string())
            .or_insert_with(|| PersistentCookiesStorage::with_store(kompoz_datastore::preferences_data_store(name)))
            .clone()
    }

    /// A storage kept in `store` (one store, one storage: make it once).
    pub fn with_store(store: DataStore<Preferences>) -> PersistentCookiesStorage {
        PersistentCookiesStorage::with_store_and_clock(store, Arc::new(now_millis))
    }

    /// A storage kept in `store` whose time is `clock`'s (milliseconds since the epoch: a test's).
    pub fn with_store_and_clock(store: DataStore<Preferences>, clock: Clock) -> PersistentCookiesStorage {
        PersistentCookiesStorage {
            inner: Arc::new(Inner {
                store,
                jar: Mutex::new(Jar::default()),
                loaded: Mutex::new(false),
                loading: AsyncLock::default(),
                clock,
            }),
        }
    }

    /// The store read into memory, once: its expired cookies dropped from it.
    async fn load(&self) {
        if *lock(&self.inner.loaded) {
            return;
        }
        let _turn = self.inner.loading.lock().await;
        if *lock(&self.inner.loaded) {
            return;
        }
        let now = (self.inner.clock)();
        let mut read = Vec::new();
        let edited = self
            .inner
            .store
            .try_edit(|prefs| {
                let entries: Vec<(String, PreferencesValue)> = prefs
                    .to_preferences()
                    .as_map()
                    .iter()
                    .filter(|(k, _)| k.starts_with(KEY_PREFIX))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                for (key, value) in entries {
                    let record = match &value {
                        PreferencesValue::String(text) => decode(text),
                        _ => None,
                    };
                    match record {
                        Some(r) if !r.is_expired(now) && key == key_of(&r) => read.push(r),
                        _ => prefs.minus_assign(&string_preferences_key(&key)),
                    }
                }
            })
            .await;
        if let Err(e) = edited {
            kompoz_platform_sys::system::log(&format!("kompoz-http: the cookies' store couldn't be read: {e}"));
            read.clear();
        }
        let mut jar = lock(&self.inner.jar);
        for r in read {
            jar.restore(r);
        }
        drop(jar);
        *lock(&self.inner.loaded) = true;
    }

    /// The records under `keys` written as the jar has them now (removed where it has none, or a session one).
    async fn write(&self, keys: Vec<String>) {
        if keys.is_empty() {
            return;
        }
        let inner = self.inner.clone();
        let edited = self
            .inner
            .store
            .try_edit(move |prefs: &mut MutablePreferences| {
                let jar = lock(&inner.jar);
                for key in keys {
                    let k = string_preferences_key(&key);
                    match jar.cookies.iter().find(|c| c.is_persistent() && key_of(c) == key) {
                        Some(record) => prefs.set(&k, encode(record)),
                        None => prefs.minus_assign(&k),
                    }
                }
            })
            .await;
        if let Err(e) = edited {
            kompoz_platform_sys::system::log(&format!("kompoz-http: the cookies' store couldn't be written: {e}"));
        }
    }
}

impl CookiesStorage for PersistentCookiesStorage {
    fn get<'a>(&'a self, request_url: &'a Url) -> LocalBoxFuture<'a, Vec<Cookie>> {
        Box::pin(async move {
            self.load().await;
            let now = (self.inner.clock)();
            lock(&self.inner.jar).get(request_url, now)
        })
    }

    fn add_cookie<'a>(&'a self, request_url: &'a Url, cookie: Cookie) -> LocalBoxFuture<'a, ()> {
        Box::pin(async move {
            self.load().await;
            let now = (self.inner.clock)();
            let change = lock(&self.inner.jar).add(request_url, cookie, now);
            let mut keys: Vec<String> =
                change.removed.iter().chain(change.added.as_ref()).filter(|c| c.is_persistent()).map(key_of).collect();
            keys.dedup();
            self.write(keys).await;
        })
    }
}

/// The preference a record is kept under.
fn key_of(r: &Stored) -> String {
    let (name, domain, path) = r.key();
    format!("{KEY_PREFIX}{}\t{}\t{}", escape(&name), escape(&domain), escape(&path))
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

fn encoding_name(e: CookieEncoding) -> &'static str {
    match e {
        CookieEncoding::RAW => "RAW",
        CookieEncoding::DQUOTES => "DQUOTES",
        CookieEncoding::URI_ENCODING => "URI_ENCODING",
        CookieEncoding::BASE64_ENCODING => "BASE64_ENCODING",
    }
}

/// A record as its preference's text: its fields by tabs (escaped), the extensions last, `name=value` or `name`.
fn encode(r: &Stored) -> String {
    let c = &r.cookie;
    let mut fields: Vec<String> = vec![
        FORMAT.into(),
        escape(&c.name),
        escape(&c.value),
        encoding_name(c.encoding).into(),
        escape(c.domain.as_deref().unwrap_or("")),
        escape(c.path.as_deref().unwrap_or("/")),
        u8::from(r.host_only).to_string(),
        u8::from(c.secure).to_string(),
        u8::from(c.http_only).to_string(),
        r.expiry.unwrap_or(i64::MIN).to_string(),
        r.creation.to_string(),
        r.last_access.to_string(),
        r.seq.to_string(),
        c.max_age.map_or_else(String::new, |a| a.to_string()),
        c.expires.map_or_else(String::new, |d| d.timestamp.to_string()),
    ];
    for (name, value) in &c.extensions {
        fields.push(match value {
            Some(v) => format!("{}={}", escape(name), escape(v)),
            None => escape(name),
        });
    }
    fields.join("\t")
}

/// A record read back from its preference's text, none where it isn't one.
fn decode(text: &str) -> Option<Stored> {
    let f: Vec<&str> = text.split('\t').collect();
    if f.len() < 15 || f[0] != FORMAT {
        return None;
    }
    let flag = |s: &str| match s {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    let encoding = match f[3] {
        "RAW" => CookieEncoding::RAW,
        "DQUOTES" => CookieEncoding::DQUOTES,
        "URI_ENCODING" => CookieEncoding::URI_ENCODING,
        "BASE64_ENCODING" => CookieEncoding::BASE64_ENCODING,
        _ => return None,
    };
    let expiry: i64 = f[9].parse().ok()?;
    let optional = |s: &str| if s.is_empty() { Some(None) } else { s.parse::<i64>().ok().map(Some) };
    let extensions = f[15..]
        .iter()
        .map(|e| match e.split_once('=') {
            Some((n, v)) => (unescape(n), Some(unescape(v))),
            None => (unescape(e), None),
        })
        .collect();
    Some(Stored {
        cookie: Cookie {
            name: unescape(f[1]),
            value: unescape(f[2]),
            encoding,
            max_age: optional(f[13])?,
            expires: optional(f[14])?.map(super::date::GMTDate::of_timestamp),
            domain: Some(unescape(f[4])),
            path: Some(unescape(f[5])),
            secure: flag(f[7])?,
            http_only: flag(f[8])?,
            extensions,
        },
        host_only: flag(f[6])?,
        // (a session cookie is never written: a record without an expiry isn't one)
        expiry: (expiry != i64::MIN).then_some(expiry),
        creation: f[10].parse().ok()?,
        last_access: f[11].parse().ok()?,
        seq: f[12].parse().ok()?,
    })
    .filter(|r| r.expiry.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::cookies::cookie::parse_server_set_cookie_header;

    #[test]
    fn records_written_and_read_back() {
        let mut jar = Jar::default();
        let url = Url::parse("https://e.org/a/b").unwrap();
        let c = parse_server_set_cookie_header("n\\x=v\tw; Max-Age=60; Secure; HttpOnly; SameSite=Lax; Partitioned")
            .unwrap();
        let r = jar.add(&url, c, 1000).added.unwrap();
        let back = decode(&encode(&r)).unwrap();
        assert_eq!(back, r);
        assert_eq!(key_of(&back), "cookie\tn\\\\x\te.org\t/a");
        assert_eq!(decode("2\tx"), None);
        assert_eq!(decode(""), None);
    }
}
