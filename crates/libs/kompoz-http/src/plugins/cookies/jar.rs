//! RFC 6265's storage model (§5.3) and its retrieval (§5.4): what `AcceptAllCookiesStorage` and
//! `PersistentCookiesStorage` keep their cookies in.
//!
//! - A cookie is host-only unless it has a `Domain`; a `Domain` the request's host doesn't domain-match is refused,
//!   and so is one of a single label (`com`: no public suffix list, as Ktor's) unless it is the host itself (then
//!   the cookie is host-only). An IP address matches only itself.
//! - `Max-Age` wins over `Expires`; a cookie with neither is a session cookie. One already expired removes the cookie
//!   it replaces and isn't kept.
//! - A cookie replaces the one of the same name, domain and path, keeping its creation time.
//! - `Secure` ones are sent only over https (and wss); from an `http://` answer a `Secure` cookie isn't taken, nor one
//!   replacing a `Secure` cookie (RFC 6265bis, as browsers); the `__Secure-` and `__Host-` prefixes are checked.
//! - Limits as RFC 6265 §6.1's least: 4096 bytes a cookie, 50 a domain, 3000 in all (the least recently used go).
//! - Sent longest path first, then the oldest first.

use super::cookie::Cookie;
use crate::url::Url;

/// A cookie's name and value at most (RFC 6265 §6.1).
pub(crate) const MAX_COOKIE_BYTES: usize = 4096;
/// Cookies a domain keeps at most.
pub(crate) const MAX_PER_DOMAIN: usize = 50;
/// Cookies kept at most.
pub(crate) const MAX_COOKIES: usize = 3000;

/// A cookie as the jar keeps it (RFC 6265 §5.3's record).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stored {
    /// Its domain and path filled in.
    pub cookie: Cookie,
    pub host_only: bool,
    /// When it expires (milliseconds since the epoch); none: a session cookie.
    pub expiry: Option<i64>,
    pub creation: i64,
    pub last_access: i64,
    /// Its order among those created at the same millisecond.
    pub seq: u64,
}

impl Stored {
    #[cfg_attr(not(feature = "persistent-cookies"), allow(dead_code))]
    pub(crate) fn is_persistent(&self) -> bool {
        self.expiry.is_some()
    }

    pub(crate) fn is_expired(&self, now: i64) -> bool {
        self.expiry.is_some_and(|e| e <= now)
    }

    /// What it is kept under: its name, domain and path.
    #[cfg_attr(not(feature = "persistent-cookies"), allow(dead_code))]
    pub(crate) fn key(&self) -> (String, String, String) {
        (
            self.cookie.name.clone(),
            self.cookie.domain.clone().unwrap_or_default(),
            self.cookie.path.clone().unwrap_or_default(),
        )
    }

    fn same_key(&self, other: &Stored) -> bool {
        self.cookie.name == other.cookie.name
            && self.cookie.domain == other.cookie.domain
            && self.cookie.path == other.cookie.path
    }
}

/// What an addition changed: the cookies it removed (replaced, evicted, expired) and the one it kept.
#[derive(Debug, Default)]
pub(crate) struct Change {
    pub removed: Vec<Stored>,
    pub added: Option<Stored>,
}

/// The cookies kept.
#[derive(Debug, Default)]
pub(crate) struct Jar {
    pub cookies: Vec<Stored>,
    next_seq: u64,
}

/// A host as cookies compare it: lowercase, without a final dot.
pub(crate) fn canonical_host(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// Whether `host` is an IP address (v4, or v6 in its brackets or not).
pub(crate) fn is_ip(host: &str) -> bool {
    host.parse::<std::net::Ipv4Addr>().is_ok() || host.contains(':')
}

/// RFC 6265 §5.1.3: whether `host` domain-matches `domain` (both canonical).
pub(crate) fn domain_match(host: &str, domain: &str) -> bool {
    host == domain
        || (!is_ip(host)
            && host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

/// RFC 6265 §5.1.4: the default path of a request's path (its directory).
pub(crate) fn default_path(path: &str) -> String {
    if !path.starts_with('/') {
        return "/".into();
    }
    match path.rfind('/') {
        Some(0) | None => "/".into(),
        Some(at) => path[..at].to_string(),
    }
}

/// RFC 6265 §5.1.4: whether a request's `path` path-matches `cookie_path`.
pub(crate) fn path_match(path: &str, cookie_path: &str) -> bool {
    path == cookie_path
        || (path.starts_with(cookie_path)
            && (cookie_path.ends_with('/') || path.as_bytes().get(cookie_path.len()) == Some(&b'/')))
}

/// A request's path as cookies match it (`/` for none).
pub(crate) fn request_path(url: &Url) -> &str {
    if url.encoded_path.is_empty() { "/" } else { &url.encoded_path }
}

impl Jar {
    /// `cookie` from an answer to `url` kept as RFC 6265 §5.3 says, at `now`: what changed (nothing where it was
    /// refused).
    pub(crate) fn add(&mut self, url: &Url, cookie: Cookie, now: i64) -> Change {
        let mut change = Change::default();
        let Some(record) = self.record(url, cookie, now) else { return change };
        let from_secure = url.protocol.is_secure();
        // (RFC 6265bis §5.7 step 16: an insecure answer doesn't replace a secure cookie, nor shadow one by its name)
        let new_domain = record.cookie.domain.as_deref().unwrap_or("");
        let new_path = record.cookie.path.as_deref().unwrap_or("/");
        if !from_secure
            && self.cookies.iter().any(|old| {
                let old_domain = old.cookie.domain.as_deref().unwrap_or("");
                old.cookie.secure
                    && old.cookie.name == record.cookie.name
                    && (domain_match(old_domain, new_domain) || domain_match(new_domain, old_domain))
                    && path_match(old.cookie.path.as_deref().unwrap_or("/"), new_path)
            })
        {
            return change;
        }
        let mut record = record;
        if let Some(at) = self.cookies.iter().position(|old| old.same_key(&record)) {
            let old = self.cookies.remove(at);
            record.creation = old.creation;
            record.seq = old.seq;
            change.removed.push(old);
        }
        if record.is_expired(now) {
            return change;
        }
        self.cookies.push(record.clone());
        change.removed.extend(self.evict(record.cookie.domain.as_deref().unwrap_or(""), now));
        change.added = Some(record);
        change
    }

    /// The record of `cookie` from `url`, none where it is refused.
    fn record(&mut self, url: &Url, cookie: Cookie, now: i64) -> Option<Stored> {
        if cookie.name.is_empty() || cookie.name.len() + cookie.value.len() > MAX_COOKIE_BYTES {
            return None;
        }
        let host = canonical_host(&url.host);
        let secure_origin = url.protocol.is_secure();
        if cookie.secure && !secure_origin {
            return None;
        }
        let name = cookie.name.as_str();
        let prefixed_secure = name.len() >= 9 && name[..9].eq_ignore_ascii_case("__Secure-");
        let prefixed_host = name.len() >= 7 && name[..7].eq_ignore_ascii_case("__Host-");
        if (prefixed_secure || prefixed_host) && !(cookie.secure && secure_origin) {
            return None;
        }
        if prefixed_host && (cookie.domain.is_some() || cookie.path.as_deref() != Some("/")) {
            return None;
        }
        let (domain, host_only) = match cookie.domain.as_deref().map(canonical_host) {
            Some(d) if d.is_empty() => (host.clone(), true),
            // (a single label: a top-level domain, unless it is the host itself)
            Some(d) if !d.contains('.') && !is_ip(&d) => {
                if d == host {
                    (host.clone(), true)
                } else {
                    return None;
                }
            }
            Some(d) => {
                if !domain_match(&host, &d) {
                    return None;
                }
                (d, false)
            }
            None => (host.clone(), true),
        };
        let path = match cookie.path.as_deref() {
            Some(p) if p.starts_with('/') => p.to_string(),
            _ => default_path(request_path(url)),
        };
        let expiry = match (cookie.max_age, cookie.expires) {
            (Some(age), _) if age <= 0 => Some(i64::MIN),
            (Some(age), _) => Some(now.saturating_add(age.saturating_mul(1000))),
            (None, Some(date)) => Some(date.timestamp),
            (None, None) => None,
        };
        let seq = self.next_seq;
        self.next_seq += 1;
        Some(Stored {
            cookie: Cookie { domain: Some(domain), path: Some(path), ..cookie },
            host_only,
            expiry,
            creation: now,
            last_access: now,
            seq,
        })
    }

    /// The least recently used of `domain`'s over its limit, then of all over theirs, removed (expired ones first).
    fn evict(&mut self, domain: &str, now: i64) -> Vec<Stored> {
        let mut removed = self.drop_expired(now);
        let mut over = |cookies: &mut Vec<Stored>, of: &dyn Fn(&Stored) -> bool, most: usize| {
            loop {
                let count = cookies.iter().filter(|c| of(c)).count();
                if count <= most {
                    break;
                }
                let oldest = cookies
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| of(c))
                    .min_by_key(|(_, c)| (c.last_access, c.seq))
                    .map(|(i, _)| i);
                match oldest {
                    Some(i) => removed.push(cookies.remove(i)),
                    None => break,
                }
            }
        };
        over(&mut self.cookies, &|c| c.cookie.domain.as_deref() == Some(domain), MAX_PER_DOMAIN);
        over(&mut self.cookies, &|_| true, MAX_COOKIES);
        removed
    }

    /// Those expired by `now` removed.
    pub(crate) fn drop_expired(&mut self, now: i64) -> Vec<Stored> {
        let (gone, kept): (Vec<Stored>, Vec<Stored>) = self.cookies.drain(..).partition(|c| c.is_expired(now));
        self.cookies = kept;
        gone
    }

    /// The cookies a request to `url` sends at `now` (RFC 6265 §5.4), in their order; their last access now.
    pub(crate) fn get(&mut self, url: &Url, now: i64) -> Vec<Cookie> {
        self.drop_expired(now);
        let host = canonical_host(&url.host);
        let path = request_path(url).to_string();
        let secure = url.protocol.is_secure();
        let mut matched: Vec<&mut Stored> = self
            .cookies
            .iter_mut()
            .filter(|c| {
                let domain = c.cookie.domain.as_deref().unwrap_or("");
                (if c.host_only { host == domain } else { domain_match(&host, domain) })
                    && path_match(&path, c.cookie.path.as_deref().unwrap_or("/"))
                    && (secure || !c.cookie.secure)
            })
            .collect();
        matched.sort_by(|a, b| {
            let (pa, pb) =
                (a.cookie.path.as_ref().map_or(0, String::len), b.cookie.path.as_ref().map_or(0, String::len));
            pb.cmp(&pa).then(a.creation.cmp(&b.creation)).then(a.seq.cmp(&b.seq))
        });
        matched
            .into_iter()
            .map(|c| {
                c.last_access = now;
                c.cookie.clone()
            })
            .collect()
    }

    /// `record` kept as it is (one read back from a persistent store).
    #[cfg_attr(not(feature = "persistent-cookies"), allow(dead_code))]
    pub(crate) fn restore(&mut self, record: Stored) {
        self.next_seq = self.next_seq.max(record.seq + 1);
        self.cookies.retain(|c| !c.same_key(&record));
        self.cookies.push(record);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::cookies::cookie::parse_server_set_cookie_header;

    fn url(u: &str) -> Url {
        Url::parse(u).unwrap()
    }

    fn set(jar: &mut Jar, from: &str, header: &str, now: i64) -> Change {
        jar.add(&url(from), parse_server_set_cookie_header(header).unwrap(), now)
    }

    fn sent(jar: &mut Jar, to: &str, now: i64) -> String {
        jar.get(&url(to), now).iter().map(|c| format!("{}={}", c.name, c.value)).collect::<Vec<_>>().join("; ")
    }

    #[test]
    fn domains_matched_and_refused() {
        let mut jar = Jar::default();
        set(&mut jar, "https://www.example.com/", "host=1", 0);
        set(&mut jar, "https://www.example.com/", "dom=2; Domain=example.com", 0);
        // (refused: another site, a top-level domain, a host's own child, an IP's parent)
        assert!(set(&mut jar, "https://www.example.com/", "x=1; Domain=other.com", 0).added.is_none());
        assert!(set(&mut jar, "https://www.example.com/", "x=1; Domain=com", 0).added.is_none());
        assert!(set(&mut jar, "https://www.example.com/", "x=1; Domain=a.www.example.com", 0).added.is_none());
        assert!(set(&mut jar, "https://10.0.0.1/", "x=1; Domain=0.0.1", 0).added.is_none());
        // (a single label that is the host itself: host-only)
        assert!(set(&mut jar, "https://localhost/", "l=1; Domain=localhost", 0).added.unwrap().host_only);
        assert_eq!(sent(&mut jar, "https://www.example.com/", 1), "host=1; dom=2");
        assert_eq!(sent(&mut jar, "https://example.com/", 1), "dom=2");
        assert_eq!(sent(&mut jar, "https://a.b.example.com/", 1), "dom=2");
        assert_eq!(sent(&mut jar, "https://wwwexample.com/", 1), "");
        assert_eq!(sent(&mut jar, "https://sub.www.example.com/", 1), "dom=2");
        assert_eq!(sent(&mut jar, "https://LOCALHOST/", 1), "l=1");
    }

    #[test]
    fn paths_matched_and_defaulted() {
        let mut jar = Jar::default();
        set(&mut jar, "https://e.org/docs/page.html", "d=1", 0);
        set(&mut jar, "https://e.org/docs/page.html", "root=1; Path=/", 1);
        set(&mut jar, "https://e.org/", "deep=1; Path=/docs/web/", 2);
        assert_eq!(jar.cookies[0].cookie.path.as_deref(), Some("/docs"));
        assert_eq!(sent(&mut jar, "https://e.org/docs", 3), "d=1; root=1");
        assert_eq!(sent(&mut jar, "https://e.org/docs/web/x", 3), "deep=1; d=1; root=1");
        assert_eq!(sent(&mut jar, "https://e.org/docsets", 3), "root=1");
        assert_eq!(sent(&mut jar, "https://e.org/", 3), "root=1");
        assert_eq!(default_path(""), "/");
        assert_eq!(default_path("/"), "/");
        assert_eq!(default_path("/a"), "/");
        assert_eq!(default_path("/a/b/"), "/a/b");
    }

    #[test]
    fn secure_expiry_and_replacement() {
        let mut jar = Jar::default();
        set(&mut jar, "https://e.org/", "s=1; Secure", 0);
        assert_eq!(sent(&mut jar, "http://e.org/", 1), "");
        assert_eq!(sent(&mut jar, "https://e.org/", 1), "s=1");
        // (an insecure answer: no Secure cookie, nor one over a Secure one's name)
        assert!(set(&mut jar, "http://e.org/", "t=1; Secure", 1).added.is_none());
        assert!(set(&mut jar, "http://e.org/", "s=2", 1).added.is_none());
        // (Max-Age over Expires; replaced keeping its creation; removed by an expired one)
        set(&mut jar, "https://e.org/", "m=1; Max-Age=10; Expires=Wed, 09 Jun 2021 10:18:14 GMT", 1000);
        assert_eq!(jar.cookies.last().unwrap().expiry, Some(11_000));
        set(&mut jar, "https://e.org/", "m=2; Max-Age=100", 5000);
        let m = jar.cookies.iter().find(|c| c.cookie.name == "m").unwrap();
        assert_eq!((m.cookie.value.as_str(), m.creation, m.expiry), ("2", 1000, Some(105_000)));
        assert_eq!(sent(&mut jar, "https://e.org/", 104_000), "s=1; m=2");
        assert_eq!(sent(&mut jar, "https://e.org/", 105_000), "s=1");
        set(&mut jar, "https://e.org/", "e=1", 0);
        let c = set(&mut jar, "https://e.org/", "e=; Expires=Thu, 01 Jan 1970 00:00:00 GMT", 10);
        assert_eq!((c.removed.len(), c.added.is_none()), (1, true));
        set(&mut jar, "https://e.org/", "z=1; Max-Age=0", 0);
        assert_eq!(sent(&mut jar, "https://e.org/", 0), "s=1");
        // (prefixes)
        assert!(set(&mut jar, "https://e.org/", "__Secure-a=1", 0).added.is_none());
        assert!(set(&mut jar, "https://e.org/", "__Secure-a=1; Secure", 0).added.is_some());
        assert!(set(&mut jar, "https://e.org/", "__Host-a=1; Secure; Path=/; Domain=e.org", 0).added.is_none());
        assert!(set(&mut jar, "https://e.org/x/", "__Host-a=1; Secure", 0).added.is_none());
        assert!(set(&mut jar, "https://e.org/", "__Host-a=1; Secure; Path=/", 0).added.is_some());
    }

    #[test]
    fn limits_evict_the_least_recently_used() {
        let mut jar = Jar::default();
        assert!(set(&mut jar, "https://e.org/", &format!("big={}", "x".repeat(4094)), 0).added.is_none());
        for i in 0..MAX_PER_DOMAIN + 2 {
            set(&mut jar, "https://e.org/", &format!("c{i}=1"), i as i64);
        }
        assert_eq!(jar.cookies.len(), MAX_PER_DOMAIN);
        assert!(!jar.cookies.iter().any(|c| c.cookie.name == "c0" || c.cookie.name == "c1"));
    }
}
