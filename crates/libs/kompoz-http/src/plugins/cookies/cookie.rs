//! A cookie (Ktor's `Cookie` and `CookieEncoding`), read from a `Set-Cookie` by RFC 6265 §5.2's algorithm, and
//! written into a request's `Cookie` header.

use super::date::{GMTDate, parse_cookie_date};
use crate::url::decode_url_query_component;
use std::fmt;

/// How a cookie's value is written (Ktor's `CookieEncoding`).
///
/// Kotlin: `CookieEncoding`
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CookieEncoding {
    /// As it is (what a server's cookie is, sent back as it came).
    RAW,
    /// In double quotes (a server's quoted value: its value without them, sent back with them).
    DQUOTES,
    /// Percent-encoded, every byte but letters and digits (Ktor's default for a cookie of the app's own).
    #[default]
    URI_ENCODING,
    /// Base64.
    BASE64_ENCODING,
}

/// A cookie (Ktor's `Cookie`): its name and value, how the value is written, its attributes as `Set-Cookie` gave
/// them (`Max-Age` in seconds, `Expires`, `Domain`, `Path`, `Secure`, `HttpOnly`) and the others it had
/// (`SameSite` …) as `extensions`. Read from a storage, its domain and path are the ones it is kept for.
///
/// Kotlin: `Cookie(name: String, value: String, encoding: CookieEncoding = CookieEncoding.URI_ENCODING, maxAge: Int? = null, expires: GMTDate? = null, domain: String? = null, path: String? = null, secure: Boolean = false, httpOnly: Boolean = false, extensions: Map<String, String?> = emptyMap())`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub encoding: CookieEncoding,
    /// Seconds it lives (`Max-Age`; 0 or less: gone at once). Over `expires`.
    pub max_age: Option<i64>,
    pub expires: Option<GMTDate>,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub secure: bool,
    pub http_only: bool,
    pub extensions: Vec<(String, Option<String>)>,
}

impl Cookie {
    /// `name=value` of no attribute, its value percent-encoded as it is sent (Ktor's `Cookie(name, value)`).
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Cookie {
        Cookie {
            name: name.into(),
            value: value.into(),
            encoding: CookieEncoding::URI_ENCODING,
            max_age: None,
            expires: None,
            domain: None,
            path: None,
            secure: false,
            http_only: false,
            extensions: Vec::new(),
        }
    }

    /// The extension `name` (any case), its value where it has one (`SameSite`'s `Lax`).
    pub fn extension(&self, name: &str) -> Option<Option<&str>> {
        self.extensions.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_deref())
    }
}

impl fmt::Display for Cookie {
    /// As a `Cookie` header writes it: `name=value`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={}", self.name, encode_cookie_value(&self.value, self.encoding))
    }
}

/// `value` written as `encoding` says (Ktor's `encodeCookieValue`).
pub fn encode_cookie_value(value: &str, encoding: CookieEncoding) -> String {
    match encoding {
        CookieEncoding::RAW => value.to_string(),
        CookieEncoding::DQUOTES => format!("\"{value}\""),
        CookieEncoding::BASE64_ENCODING => kompoz_crypto::base64::encode(value.as_bytes()),
        CookieEncoding::URI_ENCODING => {
            let mut out = String::with_capacity(value.len());
            for b in value.bytes() {
                if b.is_ascii_alphanumeric() {
                    out.push(b as char);
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        }
    }
}

/// `encoded` read as `encoding` says (Ktor's `decodeCookieValue`): a raw or quoted value without its quotes.
pub fn decode_cookie_value(encoded: &str, encoding: CookieEncoding) -> String {
    match encoding {
        CookieEncoding::RAW | CookieEncoding::DQUOTES => {
            let t = encoded.trim();
            match t.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
                Some(inner) => inner.to_string(),
                None => encoded.to_string(),
            }
        }
        CookieEncoding::URI_ENCODING => decode_url_query_component(encoded, true),
        CookieEncoding::BASE64_ENCODING => kompoz_crypto::base64::decode(encoded)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_else(|| encoded.to_string()),
    }
}

/// RFC 6265's whitespace around a name or a value: spaces and tabs.
fn trim_wsp(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

/// A `Set-Cookie` header's value read by RFC 6265 §5.2's algorithm (Ktor's `parseServerSetCookieHeader`): none where
/// it is to be ignored (no `=` in its first part, no name). Its value is kept as it came (`RAW`; a quoted one
/// `DQUOTES`, without its quotes); its attributes' names any case, the last of a name used; an `Expires` that isn't a
/// date, a `Max-Age` that isn't a number and an empty `Domain` ignored; a `Path` that doesn't start with `/` left to
/// the request's default.
pub fn parse_server_set_cookie_header(header: &str) -> Option<Cookie> {
    let (pair, attributes) = match header.find(';') {
        Some(at) => (&header[..at], &header[at + 1..]),
        None => (header, ""),
    };
    let (name, value) = pair.split_once('=')?;
    let (name, value) = (trim_wsp(name), trim_wsp(value));
    if name.is_empty() {
        return None;
    }
    let quoted = value.len() >= 2 && value.starts_with('"') && value.ends_with('"');
    let mut cookie = Cookie {
        encoding: if quoted { CookieEncoding::DQUOTES } else { CookieEncoding::RAW },
        ..Cookie::new(name, if quoted { &value[1..value.len() - 1] } else { value })
    };
    for av in attributes.split(';') {
        let (key, val) = match av.split_once('=') {
            Some((k, v)) => (trim_wsp(k), Some(trim_wsp(v))),
            None => (trim_wsp(av), None),
        };
        if key.is_empty() {
            continue;
        }
        let v = val.unwrap_or("");
        match key.to_ascii_lowercase().as_str() {
            "expires" => {
                if let Some(d) = parse_cookie_date(v) {
                    cookie.expires = Some(d);
                }
            }
            "max-age" => {
                let digits = v.strip_prefix('-').unwrap_or(v);
                if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
                    // (a number too large for its type: as far as it goes)
                    let n = digits.parse::<i64>().unwrap_or(i64::MAX);
                    cookie.max_age = Some(if v.starts_with('-') { -n } else { n });
                }
            }
            "domain" => {
                if !v.is_empty() {
                    cookie.domain = Some(v.strip_prefix('.').unwrap_or(v).to_ascii_lowercase());
                }
            }
            "path" => cookie.path = v.starts_with('/').then(|| v.to_string()),
            "secure" => cookie.secure = true,
            "httponly" => cookie.http_only = true,
            _ => {
                let value = val.map(str::to_string);
                match cookie.extensions.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(key)) {
                    Some(e) => e.1 = value,
                    None => cookie.extensions.push((key.to_string(), value)),
                }
            }
        }
    }
    Some(cookie)
}

/// The `Set-Cookie` headers in `value`, where a client joined several with commas (macOS's `NSURLSession` does): a
/// comma starts another where what follows it is a name and `=` (a cookie's value has no comma, an `Expires` date's
/// comma is followed by its day).
pub(crate) fn split_set_cookie_headers(value: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = value.as_bytes();
    for (i, c) in bytes.iter().enumerate() {
        if *c != b',' {
            continue;
        }
        let rest = value[i + 1..].trim_start_matches([' ', '\t']);
        let name_end = rest.find(['=', ';', ',', ' ', '\t']).unwrap_or(rest.len());
        if name_end > 0 && rest[name_end..].trim_start_matches([' ', '\t']).starts_with('=') {
            out.push(&value[start..i]);
            start = i + 1;
        }
    }
    out.push(&value[start..]);
    out.into_iter().map(trim_wsp).filter(|s| !s.is_empty()).collect()
}

/// A request's own `Cookie` header read (Ktor's `parseClientCookiesHeader`): its `name=value` pairs, those whose
/// names start with `$` skipped.
pub fn parse_client_cookies_header(header: &str) -> Vec<(String, String)> {
    header
        .split(';')
        .filter_map(|pair| {
            let (n, v) = pair.split_once('=').unwrap_or((pair, ""));
            let n = trim_wsp(n);
            (!n.is_empty() && !n.starts_with('$')).then(|| (n.to_string(), trim_wsp(v).to_string()))
        })
        .collect()
}

/// Cookies as a request's `Cookie` header writes them (Ktor's `renderClientCookies`): `a=1; b=2`.
pub fn render_client_cookies(cookies: &[Cookie]) -> String {
    cookies.iter().map(Cookie::to_string).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_cookie_read_as_rfc_6265_says() {
        // (RFC 6265 §3.1's examples)
        let c = parse_server_set_cookie_header("SID=31d4d96e407aad42; Path=/; Domain=example.com").unwrap();
        assert_eq!((c.name.as_str(), c.value.as_str()), ("SID", "31d4d96e407aad42"));
        assert_eq!((c.path.as_deref(), c.domain.as_deref()), (Some("/"), Some("example.com")));
        assert_eq!(c.encoding, CookieEncoding::RAW);
        let c = parse_server_set_cookie_header("SID=31d4d96e407aad42; Path=/; Secure; HttpOnly").unwrap();
        assert!(c.secure && c.http_only);
        let c = parse_server_set_cookie_header("lang=en-US; Expires=Wed, 09 Jun 2021 10:18:14 GMT").unwrap();
        assert_eq!(c.expires.unwrap().to_http_date(), "Wed, 09 Jun 2021 10:18:14 GMT");
        let c = parse_server_set_cookie_header("lang=; Expires=Sun, 06 Nov 1994 08:49:37 GMT").unwrap();
        assert_eq!(c.value, "");
        // (names any case, the last of a name, a leading dot, odd values ignored)
        let c = parse_server_set_cookie_header(
            " a = b ; max-age=10; MAX-AGE=-5; DOMAIN=.Example.COM; path=nope; expires=never; samesite=Lax; Foo",
        )
        .unwrap();
        assert_eq!((c.name.as_str(), c.value.as_str()), ("a", "b"));
        assert_eq!(c.max_age, Some(-5));
        assert_eq!(c.domain.as_deref(), Some("example.com"));
        assert_eq!(c.path, None);
        assert_eq!(c.expires, None);
        assert_eq!(c.extension("SameSite"), Some(Some("Lax")));
        assert_eq!(c.extension("foo"), Some(None));
        let c = parse_server_set_cookie_header("a=b; Max-Age=1x; Domain=").unwrap();
        assert_eq!((c.max_age, c.domain), (None, None));
        // (a quoted value: without its quotes, sent back with them)
        let c = parse_server_set_cookie_header("q=\"x y\"").unwrap();
        assert_eq!((c.value.as_str(), c.encoding), ("x y", CookieEncoding::DQUOTES));
        assert_eq!(c.to_string(), "q=\"x y\"");
        // (ignored: no `=`, no name)
        assert_eq!(parse_server_set_cookie_header("novalue"), None);
        assert_eq!(parse_server_set_cookie_header("=x; Path=/"), None);
        // (a value with `=` in it)
        assert_eq!(parse_server_set_cookie_header("t=a=b==").unwrap().value, "a=b==");
    }

    #[test]
    fn joined_set_cookie_headers_split() {
        assert_eq!(
            split_set_cookie_headers("a=1; Expires=Wed, 09 Jun 2021 10:18:14 GMT; Path=/, b=2, c=3;Secure"),
            vec!["a=1; Expires=Wed, 09 Jun 2021 10:18:14 GMT; Path=/", "b=2", "c=3;Secure"]
        );
        assert_eq!(split_set_cookie_headers("a=1"), vec!["a=1"]);
    }

    #[test]
    fn values_encoded_and_decoded() {
        assert_eq!(encode_cookie_value("a b/ç", CookieEncoding::URI_ENCODING), "a%20b%2F%C3%A7");
        assert_eq!(decode_cookie_value("a%20b%2F%C3%A7+", CookieEncoding::URI_ENCODING), "a b/ç ");
        assert_eq!(encode_cookie_value("hi", CookieEncoding::BASE64_ENCODING), "aGk=");
        assert_eq!(decode_cookie_value("aGk=", CookieEncoding::BASE64_ENCODING), "hi");
        assert_eq!(decode_cookie_value("\"q\"", CookieEncoding::RAW), "q");
        assert_eq!(Cookie::new("lang", "tr").to_string(), "lang=tr");
        assert_eq!(
            render_client_cookies(&[
                Cookie::new("a", "1"),
                Cookie { encoding: CookieEncoding::RAW, ..Cookie::new("b", "x.y") }
            ]),
            "a=1; b=x.y"
        );
        assert_eq!(
            parse_client_cookies_header("a=1; $Version=1;b = 2 ;c"),
            vec![("a".into(), "1".into()), ("b".into(), "2".into()), ("c".into(), String::new())]
        );
    }
}
