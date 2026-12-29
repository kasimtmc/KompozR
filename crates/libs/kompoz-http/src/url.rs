//! URLs: Ktor's `Url`, `URLBuilder` and `URLProtocol`, and its percent-encodings (`encodeURLParameter`,
//! `encodeURLPath` …). A URL's query keeps the text it was given (a signed URL's signature stays as it was); what
//! is added through [`URLBuilder::parameter`] is encoded as Ktor encodes it.

use crate::exception::HttpException;
use crate::headers::{Parameters, ParametersBuilder};
use std::borrow::Cow;
use std::fmt;

/// A URL's scheme and its default port (Ktor's `URLProtocol`: `URLProtocol.HTTPS` …).
///
/// Kotlin: `URLProtocol(name: String, defaultPort: Int)`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct URLProtocol {
    /// Its name, lowercase (`https`).
    pub name: Cow<'static, str>,
    pub default_port: u16,
}

impl URLProtocol {
    pub const HTTP: URLProtocol = URLProtocol { name: Cow::Borrowed("http"), default_port: 80 };
    pub const HTTPS: URLProtocol = URLProtocol { name: Cow::Borrowed("https"), default_port: 443 };
    pub const WS: URLProtocol = URLProtocol { name: Cow::Borrowed("ws"), default_port: 80 };
    pub const WSS: URLProtocol = URLProtocol { name: Cow::Borrowed("wss"), default_port: 443 };
    pub const SOCKS: URLProtocol = URLProtocol { name: Cow::Borrowed("socks"), default_port: 1080 };

    /// The protocol named `name` (any case; Ktor's `createOrDefault`: the known ones with their ports, another with
    /// none, 0).
    pub fn create_or_default(name: &str) -> URLProtocol {
        let lower = name.to_ascii_lowercase();
        [URLProtocol::HTTP, URLProtocol::HTTPS, URLProtocol::WS, URLProtocol::WSS, URLProtocol::SOCKS]
            .into_iter()
            .find(|p| p.name == lower)
            .unwrap_or(URLProtocol { name: Cow::Owned(lower), default_port: 0 })
    }

    /// Whether it is a secure one: `https` or `wss` (Ktor's `isSecure()`).
    pub fn is_secure(&self) -> bool {
        self.name == "https" || self.name == "wss"
    }

    /// Whether it is a WebSocket one: `ws` or `wss` (Ktor's `isWebsocket()`).
    pub fn is_websocket(&self) -> bool {
        self.name == "ws" || self.name == "wss"
    }
}

/// An absolute URL (Ktor's `io.ktor.http.Url`): its parts, the path and query as they are sent (encoded).
///
/// Kotlin: `Url(urlString: String)`
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Url {
    pub protocol: URLProtocol,
    pub host: String,
    /// The port the URL names, none for its protocol's default (Ktor's `specifiedPort`, 0 there).
    pub specified_port: Option<u16>,
    /// The path, encoded, from its `/` (empty: none).
    pub encoded_path: String,
    /// The query without its `?`, encoded as given (empty: none).
    pub encoded_query: String,
    /// Whether the URL ends with a `?` and no query (Ktor's `trailingQuery`).
    pub trailing_query: bool,
    /// The fragment without its `#`, encoded (empty: none).
    pub encoded_fragment: String,
    /// The user and password before the host, decoded.
    pub user: Option<String>,
    pub password: Option<String>,
}

impl Url {
    /// The URL `text` writes (Ktor's `Url(urlString)`); an error where it isn't an absolute one (Ktor's
    /// `URLParserException`).
    pub fn parse(text: &str) -> Result<Url, HttpException> {
        let mut b = URLBuilder::new();
        b.take_from(text)?;
        b.build()
    }

    /// Its port: the one named, else the protocol's default (Ktor's `port`).
    pub fn port(&self) -> u16 {
        self.specified_port.unwrap_or(self.protocol.default_port)
    }

    /// Its query's parameters, decoded (Ktor's `parameters`).
    pub fn parameters(&self) -> Parameters {
        parse_query(&self.encoded_query)
    }

    /// Its fragment, decoded (Ktor's `fragment`).
    pub fn fragment(&self) -> String {
        decode_url_part(&self.encoded_fragment)
    }

    /// Its path's segments, decoded (Ktor's `pathSegments`): `/a/b%20c` → `["", "a", "b c"]`.
    pub fn path_segments(&self) -> Vec<String> {
        if self.encoded_path.is_empty() {
            return Vec::new();
        }
        self.encoded_path.split('/').map(decode_url_part).collect()
    }

    /// The path and query as a request line sends them (Ktor's `encodedPathAndQuery`; `/` for an empty path).
    pub fn encoded_path_and_query(&self) -> String {
        let mut s = if self.encoded_path.is_empty() { "/".to_string() } else { self.encoded_path.clone() };
        if !self.encoded_query.is_empty() || self.trailing_query {
            s.push('?');
            s.push_str(&self.encoded_query);
        }
        s
    }

    /// The path and the query (Ktor's `fullPath`).
    pub fn full_path(&self) -> String {
        let mut s = self.encoded_path.clone();
        if !self.encoded_query.is_empty() || self.trailing_query {
            s.push('?');
            s.push_str(&self.encoded_query);
        }
        s
    }

    /// The host with the port where it isn't the protocol's default (Ktor's `hostWithPort` writes it always; this is
    /// `authority`'s part after the user).
    pub fn host_with_port(&self) -> String {
        match self.specified_port {
            Some(p) if p != self.protocol.default_port => format!("{}:{p}", self.host),
            _ => self.host.clone(),
        }
    }

    /// Whether `other` has the same protocol, host and port (an origin's parts).
    pub fn same_origin(&self, other: &Url) -> bool {
        self.protocol == other.protocol && self.host.eq_ignore_ascii_case(&other.host) && self.port() == other.port()
    }

    /// Its builder, holding the same (Ktor's `URLBuilder(url)`).
    pub fn to_builder(&self) -> URLBuilder {
        URLBuilder {
            protocol: Some(self.protocol.clone()),
            host: self.host.clone(),
            port: self.specified_port,
            user: self.user.clone(),
            password: self.password.clone(),
            encoded_path: self.encoded_path.clone(),
            encoded_parameters: query_pairs(&self.encoded_query),
            trailing_query: self.trailing_query,
            encoded_fragment: self.encoded_fragment.clone(),
        }
    }
}

impl fmt::Display for Url {
    /// As Ktor writes it: `https://user@host:8443/path?query#fragment`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://", self.protocol.name)?;
        if let Some(user) = &self.user {
            f.write_str(&encode_url_parameter(user, false))?;
            if let Some(password) = &self.password {
                write!(f, ":{}", encode_url_parameter(password, false))?;
            }
            f.write_str("@")?;
        }
        f.write_str(&self.host_with_port())?;
        f.write_str(&self.full_path())?;
        if !self.encoded_fragment.is_empty() {
            write!(f, "#{}", self.encoded_fragment)?;
        }
        Ok(())
    }
}

impl fmt::Debug for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Url({self})")
    }
}

impl std::str::FromStr for Url {
    type Err = HttpException;
    fn from_str(s: &str) -> Result<Url, HttpException> {
        Url::parse(s)
    }
}

/// What builds a [`Url`] (Ktor's `URLBuilder`, a request builder's `url`): absolute, or relative to the client's
/// `DefaultRequest` until it is sent (no protocol or no host yet).
///
/// Kotlin: `URLBuilder`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct URLBuilder {
    /// None: not given yet (a relative URL; `https` once built without a `DefaultRequest`'s).
    pub protocol: Option<URLProtocol>,
    /// Empty: not given yet (a relative URL).
    pub host: String,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub password: Option<String>,
    /// The path, encoded (`a/b` is relative, `/a/b` from the root; empty: none).
    pub encoded_path: String,
    /// The query's parameters, encoded, in order.
    pub encoded_parameters: Vec<(String, Option<String>)>,
    pub trailing_query: bool,
    pub encoded_fragment: String,
}

impl URLBuilder {
    /// An empty one (relative, nothing given).
    pub fn new() -> URLBuilder {
        URLBuilder::default()
    }

    /// The parts `url` writes, taken (Ktor's `takeFrom(urlString)`): an absolute URL replaces everything; `//host/…`
    /// keeps the protocol; a path from `/` keeps the protocol and host, a relative path too (resolved against the
    /// `DefaultRequest`'s as it is sent); a query or fragment alone keeps the path. An error where it can't be read.
    pub fn take_from(&mut self, url: &str) -> Result<&mut Self, HttpException> {
        let bad = |why: &str| HttpException::UrlParser(format!("Fail to parse url: {url} ({why})"));
        let text = url.trim();
        if text.chars().any(|c| c.is_control()) {
            return Err(bad("a control character"));
        }
        let (rest, fragment) = match text.find('#') {
            Some(i) => (&text[..i], Some(&text[i + 1..])),
            None => (text, None),
        };
        let (rest, query) = match rest.find('?') {
            Some(i) => (&rest[..i], Some(&rest[i + 1..])),
            None => (rest, None),
        };
        let scheme_end = rest.find(':').filter(|&i| {
            i > 0
                && rest[..i].starts_with(|c: char| c.is_ascii_alphabetic())
                && rest[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
                && !rest[..i].contains('/')
        });
        let mut path = rest;
        if let Some(i) = scheme_end {
            self.protocol = Some(URLProtocol::create_or_default(&rest[..i]));
            path = &rest[i + 1..];
            if !path.starts_with("//") {
                return Err(bad("no host after the scheme"));
            }
        }
        if let Some(after) = path.strip_prefix("//") {
            let end = after.find('/').unwrap_or(after.len());
            let authority = &after[..end];
            path = &after[end..];
            let (userinfo, hostport) = match authority.rfind('@') {
                Some(i) => (Some(&authority[..i]), &authority[i + 1..]),
                None => (None, authority),
            };
            self.user = None;
            self.password = None;
            if let Some(info) = userinfo {
                let (u, p) = match info.find(':') {
                    Some(i) => (&info[..i], Some(&info[i + 1..])),
                    None => (info, None),
                };
                self.user = Some(decode_url_part(u));
                self.password = p.map(decode_url_part);
            }
            let (host, port) = split_host_port(hostport).ok_or_else(|| bad("a bad host or port"))?;
            if host.is_empty() {
                return Err(bad("no host"));
            }
            self.host = host.to_string();
            self.port = port;
            self.encoded_path = encode_url_path(path);
        } else if !path.is_empty() {
            self.encoded_path = encode_url_path(path);
        } else if query.is_none() && fragment.is_none() {
            self.encoded_path = String::new();
        }
        if query.is_some() || !path.is_empty() || scheme_end.is_some() {
            self.encoded_parameters = query.map(query_pairs).unwrap_or_default();
            self.trailing_query = query == Some("");
        }
        if fragment.is_some() || !path.is_empty() || query.is_some() {
            self.encoded_fragment = fragment.map(encode_fragment).unwrap_or_default();
        }
        Ok(self)
    }

    /// The parts of `url`, taken (Ktor's `takeFrom(url: Url)`).
    pub fn take_from_url(&mut self, url: &Url) -> &mut Self {
        *self = url.to_builder();
        self
    }

    /// The path set to `segments`, each encoded, from the root (Ktor's `path(vararg path: String)`).
    pub fn path(&mut self, segments: &[&str]) -> &mut Self {
        self.encoded_path = String::new();
        self.append_path_segments(segments)
    }

    /// `segments` added to the path, each encoded (Ktor's `appendPathSegments`; a segment's `/`s split it).
    pub fn append_path_segments(&mut self, segments: &[&str]) -> &mut Self {
        for segment in segments.iter().flat_map(|s| s.split('/')).filter(|s| !s.is_empty()) {
            if !self.encoded_path.ends_with('/') {
                self.encoded_path.push('/');
            }
            self.encoded_path.push_str(&encode_url_path_part(segment));
        }
        self
    }

    /// `name=value` added to the query, both encoded as Ktor encodes a parameter (Ktor's `parameters.append`).
    pub fn parameter(&mut self, name: &str, value: &str) -> &mut Self {
        self.encoded_parameters.push((encode_url_parameter(name, false), Some(encode_url_parameter(value, true))));
        self
    }

    /// The query's parameters, decoded (Ktor's `parameters`).
    pub fn parameters(&self) -> Parameters {
        let mut b = ParametersBuilder::new();
        for (k, v) in &self.encoded_parameters {
            b.append(
                decode_url_query_component(k, true),
                v.as_deref().map(|v| decode_url_query_component(v, true)).unwrap_or_default(),
            );
        }
        b.build()
    }

    /// The fragment set to `fragment`, encoded.
    pub fn fragment(&mut self, fragment: &str) -> &mut Self {
        self.encoded_fragment = encode_fragment(fragment);
        self
    }

    /// Whether it has no host yet: a URL relative to the `DefaultRequest`'s.
    pub fn is_relative(&self) -> bool {
        self.host.is_empty()
    }

    /// It resolved against `base` (Ktor's `DefaultRequest`'s rules): with no host, `base`'s protocol, host, port and
    /// user; its path after `base`'s last `/` (from the root where it starts with `/`; `base`'s where it has none);
    /// `base`'s query parameters it has none of added.
    pub(crate) fn resolve_against(&mut self, base: &Url) {
        if self.protocol.is_none() && !self.host.is_empty() {
            self.protocol = Some(base.protocol.clone());
        }
        if !self.host.is_empty() {
            return;
        }
        let mut result = base.to_builder();
        if let Some(p) = self.protocol.take() {
            result.protocol = Some(p);
        }
        if self.port.is_some() {
            result.port = self.port;
        }
        result.encoded_path = concatenate_path(&result.encoded_path, &self.encoded_path);
        if !self.encoded_fragment.is_empty() {
            result.encoded_fragment = std::mem::take(&mut self.encoded_fragment);
        } else {
            result.encoded_fragment = String::new();
        }
        let defaults = std::mem::take(&mut result.encoded_parameters);
        result.encoded_parameters = std::mem::take(&mut self.encoded_parameters);
        for (k, v) in defaults {
            if !result.encoded_parameters.iter().any(|(n, _)| *n == k) {
                result.encoded_parameters.push((k, v));
            }
        }
        result.trailing_query = self.trailing_query || result.trailing_query;
        *self = result;
    }

    /// The URL it holds (Ktor's `build()`): `https` where no protocol is given; an error where it has no host
    /// (a relative URL no `DefaultRequest` resolved).
    pub fn build(&self) -> Result<Url, HttpException> {
        if self.host.is_empty() {
            return Err(HttpException::UrlParser(format!(
                "Fail to parse url: {} (a relative URL: no host, and no DefaultRequest's to resolve it against)",
                self.build_string()
            )));
        }
        let protocol = self.protocol.clone().unwrap_or(URLProtocol::HTTPS);
        let encoded_path = match self.encoded_path.as_str() {
            "" => String::new(),
            p if p.starts_with('/') => p.to_string(),
            p => format!("/{p}"),
        };
        Ok(Url {
            specified_port: self.port.filter(|&p| p != 0),
            protocol,
            host: self.host.clone(),
            encoded_path,
            encoded_query: self.encoded_query(),
            trailing_query: self.trailing_query,
            encoded_fragment: self.encoded_fragment.clone(),
            user: self.user.clone(),
            password: self.password.clone(),
        })
    }

    /// The query it holds, encoded.
    fn encoded_query(&self) -> String {
        let mut s = String::new();
        for (i, (k, v)) in self.encoded_parameters.iter().enumerate() {
            if i > 0 {
                s.push('&');
            }
            s.push_str(k);
            if let Some(v) = v {
                s.push('=');
                s.push_str(v);
            }
        }
        s
    }

    /// The URL it holds as text, relative ones too (Ktor's `buildString()`).
    pub fn build_string(&self) -> String {
        if !self.host.is_empty() {
            return self.build().map(|u| u.to_string()).unwrap_or_default();
        }
        let mut s = self.encoded_path.clone();
        let q = self.encoded_query();
        if !q.is_empty() || self.trailing_query {
            s.push('?');
            s.push_str(&q);
        }
        if !self.encoded_fragment.is_empty() {
            s.push('#');
            s.push_str(&self.encoded_fragment);
        }
        s
    }
}

/// A path resolved against a base path (Ktor's `concatenatePath`): the base's where there is none; the path from the
/// root where it starts with `/`; else the base's up to its last `/`, then it.
fn concatenate_path(parent: &str, child: &str) -> String {
    if child.is_empty() {
        return parent.to_string();
    }
    if parent.is_empty() || child.starts_with('/') {
        return if child.starts_with('/') { child.to_string() } else { format!("/{child}") };
    }
    match parent.rfind('/') {
        Some(i) => format!("{}{child}", &parent[..=i]),
        None => format!("/{child}"),
    }
}

/// A host and its port (`[::1]:8080`, `example.com`); none where the port isn't a number.
fn split_host_port(text: &str) -> Option<(&str, Option<u16>)> {
    if let Some(rest) = text.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = &text[..end + 2];
        let after = &rest[end + 1..];
        return match after.strip_prefix(':') {
            Some(p) if !p.is_empty() => Some((host, Some(p.parse().ok()?))),
            Some(_) | None if after.is_empty() || after == ":" => Some((host, None)),
            _ => None,
        };
    }
    match text.rfind(':') {
        Some(i) if i + 1 < text.len() => Some((&text[..i], Some(text[i + 1..].parse().ok()?))),
        Some(i) => Some((&text[..i], None)),
        None => Some((text, None)),
    }
}

/// A query's pairs as written (`a=1&b&c=`): names and values kept encoded.
fn query_pairs(query: &str) -> Vec<(String, Option<String>)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.find('=') {
            Some(i) => (p[..i].to_string(), Some(p[i + 1..].to_string())),
            None => (p.to_string(), None),
        })
        .collect()
}

/// A query's parameters, decoded (`+` a space, as Ktor's `parseQueryString` reads it).
pub(crate) fn parse_query(query: &str) -> Parameters {
    let mut b = ParametersBuilder::new();
    for (k, v) in query_pairs(query) {
        b.append(
            decode_url_query_component(&k, true),
            v.map(|v| decode_url_query_component(&v, true)).unwrap_or_default(),
        );
    }
    b.build()
}

/// Whether `b` is one of Ktor's `URL_ALPHABET`: ASCII letters and digits.
fn alphabet(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

fn percent(out: &mut String, b: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.push('%');
    out.push(HEX[(b >> 4) as usize] as char);
    out.push(HEX[(b & 15) as usize] as char);
}

/// `text` encoded as a URL's parameter (Ktor's `encodeURLParameter`): letters, digits and `-._~` kept, a space a
/// `+` where `space_to_plus` says so, every other byte of its UTF-8 `%XX`.
pub fn encode_url_parameter(text: &str, space_to_plus: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for &b in text.as_bytes() {
        if alphabet(b) || b"-._~".contains(&b) {
            out.push(b as char);
        } else if space_to_plus && b == b' ' {
            out.push('+');
        } else {
            percent(&mut out, b);
        }
    }
    out
}

/// `text` encoded as one segment of a path (Ktor's `encodeURLPathPart`): letters, digits and
/// `:@-._~!$&'()*+,;=` kept, every other byte (`/` too) `%XX`.
pub fn encode_url_path_part(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for &b in text.as_bytes() {
        if alphabet(b) || b":@-._~!$&'()*+,;=".contains(&b) {
            out.push(b as char);
        } else {
            percent(&mut out, b);
        }
    }
    out
}

/// `text` encoded as a path (Ktor's `encodeURLPath`): as [`encode_url_path_part`] with its `/`s and its `%XX`s kept.
pub fn encode_url_path(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%'
            && bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
            && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit)
        {
            out.push_str(&text[i..i + 3]);
            i += 3;
            continue;
        }
        if alphabet(b) || b"/:@-._~!$&'()*+,;=".contains(&b) {
            out.push(b as char);
        } else {
            percent(&mut out, b);
        }
        i += 1;
    }
    out
}

/// A fragment's text encoded (its `%XX`s kept; spaces and what a fragment can't have `%XX`).
fn encode_fragment(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%'
            && bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
            && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit)
        {
            out.push_str(&text[i..i + 3]);
            i += 3;
            continue;
        }
        if alphabet(b) || b"/?:@-._~!$&'()*+,;=".contains(&b) {
            out.push(b as char);
        } else {
            percent(&mut out, b);
        }
        i += 1;
    }
    out
}

/// `text`'s `%XX`s decoded (Ktor's `decodeURLPart`; bytes that aren't UTF-8 replaced, as Kotlin's decoder does).
pub fn decode_url_part(text: &str) -> String {
    decode_url_query_component(text, false)
}

/// `text`'s `%XX`s decoded, a `+` a space where `plus_is_space` says so (Ktor's `decodeURLQueryComponent`).
pub fn decode_url_query_component(text: &str, plus_is_space: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = text
                    .get(i + 1..i + 3)
                    .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' if plus_is_space => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_parsed_and_written_back() {
        let u = Url::parse("HTTPS://ada:p%40ss@Example.com:8443/a/b%20c?x=1&y=a+b&z#frag").unwrap();
        assert_eq!(u.protocol, URLProtocol::HTTPS);
        assert_eq!((u.host.as_str(), u.port()), ("Example.com", 8443));
        assert_eq!(u.password.as_deref(), Some("p@ss"));
        assert_eq!(u.path_segments(), ["", "a", "b c"]);
        assert_eq!(u.parameters().get("y"), Some("a b"));
        assert_eq!(u.parameters().get("z"), Some(""));
        assert_eq!(u.to_string(), "https://ada:p%40ss@Example.com:8443/a/b%20c?x=1&y=a+b&z#frag");
        assert_eq!(Url::parse("https://example.com").unwrap().encoded_path_and_query(), "/");
        assert_eq!(Url::parse("https://example.com:443/").unwrap().to_string(), "https://example.com/");
        assert_eq!(Url::parse("http://[::1]:8080/x").unwrap().host, "[::1]");
        // (a signed query kept as written)
        let signed = "https://cdn.example.com/f?X-Sig=a%2Fb~c*&e=%20";
        assert_eq!(Url::parse(signed).unwrap().to_string(), signed);
        assert!(matches!(Url::parse("not a url"), Err(HttpException::UrlParser(_))));
        assert!(Url::parse("https://example.com:99999/").is_err());
    }

    #[test]
    fn builders_encode_as_ktor_does() {
        let mut b = URLBuilder::new();
        b.take_from("https://example.com/").unwrap();
        b.path(&["a b", "c/d"]).parameter("q", "a b&c").parameter("ü", "ok");
        assert_eq!(b.build().unwrap().to_string(), "https://example.com/a%20b/c/d?q=a+b%26c&%C3%BC=ok");
        assert_eq!(encode_url_parameter("a-b_c.d~e f*", false), "a-b_c.d~e%20f%2A");
        assert_eq!(encode_url_path_part("a/b:c"), "a%2Fb:c");
        assert_eq!(decode_url_query_component("a+b%2Bc%zz", true), "a b+c%zz");
    }

    #[test]
    fn relative_urls_resolve_as_default_request_does() {
        let base = Url::parse("https://api.github.com/v3/?per_page=10").unwrap();
        let resolve = |s: &str| {
            let mut b = URLBuilder::new();
            b.take_from(s).unwrap();
            b.resolve_against(&base);
            b.build().unwrap().to_string()
        };
        assert_eq!(resolve("repos/a/b"), "https://api.github.com/v3/repos/a/b?per_page=10");
        assert_eq!(resolve("/repos/a"), "https://api.github.com/repos/a?per_page=10");
        assert_eq!(resolve("x?per_page=5&q=1"), "https://api.github.com/v3/x?per_page=5&q=1");
        assert_eq!(resolve(""), "https://api.github.com/v3/?per_page=10");
        assert_eq!(resolve("https://other.org/p"), "https://other.org/p");
        assert_eq!(resolve("//cdn.org/p"), "https://cdn.org/p");
        let mut b = URLBuilder::new();
        b.take_from("relative").unwrap();
        assert!(matches!(b.build(), Err(HttpException::UrlParser(_))));
    }
}
