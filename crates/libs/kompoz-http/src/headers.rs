//! Names with values: Ktor's `StringValues` — a request's and a response's [`Headers`] (names in any case) and a
//! URL's or a form's [`Parameters`] (names as written) — with their builders, and Ktor's `HttpHeaders` names.

use std::fmt;

/// Names, each with its values in order, the names in the order first given (Ktor's `StringValues`). The one store
/// of [`Headers`] and [`Parameters`].
#[derive(Clone, Default, PartialEq, Eq)]
struct Values {
    entries: Vec<(String, Vec<String>)>,
    /// Names matched in any case (headers').
    case_insensitive: bool,
}

impl Values {
    fn new(case_insensitive: bool) -> Values {
        Values { entries: Vec::new(), case_insensitive }
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|(n, _)| if self.case_insensitive { n.eq_ignore_ascii_case(name) } else { n == name })
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.position(name).and_then(|i| self.entries[i].1.first()).map(String::as_str)
    }

    fn get_all(&self, name: &str) -> Option<&[String]> {
        self.position(name).map(|i| self.entries[i].1.as_slice())
    }

    fn append(&mut self, name: &str, value: &str) {
        match self.position(name) {
            Some(i) => self.entries[i].1.push(value.to_string()),
            None => self.entries.push((name.to_string(), vec![value.to_string()])),
        }
    }

    fn set(&mut self, name: &str, value: &str) {
        match self.position(name) {
            Some(i) => self.entries[i].1 = vec![value.to_string()],
            None => self.entries.push((name.to_string(), vec![value.to_string()])),
        }
    }

    fn remove(&mut self, name: &str) -> bool {
        match self.position(name) {
            Some(i) => {
                self.entries.remove(i);
                true
            }
            None => false,
        }
    }

    fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().flat_map(|(n, vs)| vs.iter().map(move |v| (n.as_str(), v.as_str())))
    }
}

// (the types are written out, their doc lines the Kotlin index's: `Headers`, `HeadersBuilder`; the macro gives them
// their methods)
macro_rules! string_values {
    ($name:ident, $builder:ident, $insensitive:literal) => {
        impl $name {
            /// None.
            pub fn empty() -> $name {
                $name(Values::new($insensitive))
            }

            /// Built by `builder` (Ktor's `build { }`).
            pub fn build(builder: impl FnOnce(&mut $builder)) -> $name {
                let mut b = $builder::new();
                builder(&mut b);
                b.build()
            }

            /// The first value of `name`.
            pub fn get(&self, name: &str) -> Option<&str> {
                self.0.get(name)
            }

            /// Every value of `name`, in order (Ktor's `getAll`: none where there is no such name).
            pub fn get_all(&self, name: &str) -> Option<&[String]> {
                self.0.get_all(name)
            }

            /// Whether it has `name`.
            pub fn contains(&self, name: &str) -> bool {
                self.0.position(name).is_some()
            }

            /// Whether it has `name` with `value`.
            pub fn contains_value(&self, name: &str, value: &str) -> bool {
                self.0.get_all(name).is_some_and(|vs| vs.iter().any(|v| v == value))
            }

            /// The names, in the order first given.
            pub fn names(&self) -> Vec<&str> {
                self.0.entries.iter().map(|(n, _)| n.as_str()).collect()
            }

            /// Each name with its values (Ktor's `entries()`).
            pub fn entries(&self) -> &[(String, Vec<String>)] {
                &self.0.entries
            }

            /// Each name and value, a name once for each of its values, in order.
            pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
                self.0.pairs()
            }

            /// Whether it has none (Ktor's `isEmpty()`).
            pub fn is_empty(&self) -> bool {
                self.0.entries.is_empty()
            }

            /// Its builder, holding the same (to change a copy).
            pub fn to_builder(&self) -> $builder {
                $builder(self.0.clone())
            }
        }

        impl $builder {
            /// An empty one.
            pub fn new() -> $builder {
                $builder(Values::new($insensitive))
            }

            /// `value` added to `name`'s values.
            pub fn append(&mut self, name: impl AsRef<str>, value: impl AsRef<str>) -> &mut Self {
                self.0.append(name.as_ref(), value.as_ref());
                self
            }

            /// Every value of `values` added to `name`'s.
            pub fn append_all_values(
                &mut self,
                name: &str,
                values: impl IntoIterator<Item = impl AsRef<str>>,
            ) -> &mut Self {
                for v in values {
                    self.0.append(name, v.as_ref());
                }
                self
            }

            /// Every name and value of `other` added (Ktor's `appendAll`).
            pub fn append_all(&mut self, other: &$name) -> &mut Self {
                for (n, v) in other.pairs() {
                    self.0.append(n, v);
                }
                self
            }

            /// The values of `other` of the names this has none of added (Ktor's `appendMissing`).
            pub fn append_missing(&mut self, other: &$name) -> &mut Self {
                for (n, vs) in other.entries() {
                    if self.0.position(n).is_none() {
                        for v in vs {
                            self.0.append(n, v);
                        }
                    }
                }
                self
            }

            /// `name`'s only value from now on.
            pub fn set(&mut self, name: impl AsRef<str>, value: impl AsRef<str>) -> &mut Self {
                self.0.set(name.as_ref(), value.as_ref());
                self
            }

            /// `name` and its values taken away; whether it had them.
            pub fn remove(&mut self, name: &str) -> bool {
                self.0.remove(name)
            }

            /// Everything taken away.
            pub fn clear(&mut self) {
                self.0.entries.clear();
            }

            /// The first value of `name`.
            pub fn get(&self, name: &str) -> Option<&str> {
                self.0.get(name)
            }

            /// Every value of `name`.
            pub fn get_all(&self, name: &str) -> Option<&[String]> {
                self.0.get_all(name)
            }

            /// Whether it has `name`.
            pub fn contains(&self, name: &str) -> bool {
                self.0.position(name).is_some()
            }

            /// The names, in the order first given.
            pub fn names(&self) -> Vec<&str> {
                self.0.entries.iter().map(|(n, _)| n.as_str()).collect()
            }

            /// Whether it has none.
            pub fn is_empty(&self) -> bool {
                self.0.entries.is_empty()
            }

            /// What it holds, built.
            pub fn build(&self) -> $name {
                $name(self.0.clone())
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_map().entries(self.0.entries.iter().map(|(n, v)| (n, v))).finish()
            }
        }

        impl fmt::Debug for $builder {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_map().entries(self.0.entries.iter().map(|(n, v)| (n, v))).finish()
            }
        }

        impl fmt::Display for $name {
            /// As Ktor's `toString()`: `Headers [Accept=[text/plain], …]`.
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{} [", stringify!($name))?;
                for (i, (n, vs)) in self.0.entries.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{n}=[{}]", vs.join(", "))?;
                }
                f.write_str("]")
            }
        }

        impl<N: AsRef<str>, V: AsRef<str>> FromIterator<(N, V)> for $name {
            fn from_iter<I: IntoIterator<Item = (N, V)>>(iter: I) -> $name {
                let mut b = $builder::new();
                for (n, v) in iter {
                    b.append(n, v);
                }
                b.build()
            }
        }
    };
}

/// A request's or a response's headers (Ktor's `io.ktor.http.Headers`): names in any case, each with its values in
/// order, as they were sent.
///
/// Kotlin: `Headers`
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Headers(Values);

/// What builds [`Headers`] (Ktor's `HeadersBuilder`, the receiver of `headers { }` and `Headers.build { }`).
///
/// Kotlin: `HeadersBuilder`
#[derive(Clone, Default, PartialEq, Eq)]
pub struct HeadersBuilder(Values);

string_values!(Headers, HeadersBuilder, true);

/// A URL's query parameters or a form's fields (Ktor's `io.ktor.http.Parameters`): names as written, each with its
/// values in order, decoded.
///
/// Kotlin: `Parameters`
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Parameters(Values);

/// What builds [`Parameters`] (Ktor's `ParametersBuilder`, the receiver of `parameters { }`).
///
/// Kotlin: `ParametersBuilder`
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ParametersBuilder(Values);

string_values!(Parameters, ParametersBuilder, false);

/// Headers of `pairs` (Ktor's `headersOf(vararg pairs: Pair<String, List<String>>)`, one value each here; repeat a
/// name for more).
pub fn headers_of<N: AsRef<str>, V: AsRef<str>>(pairs: impl IntoIterator<Item = (N, V)>) -> Headers {
    pairs.into_iter().collect()
}

/// Headers built by `builder` (Ktor's `headers { append(…) }`).
pub fn headers(builder: impl FnOnce(&mut HeadersBuilder)) -> Headers {
    Headers::build(builder)
}

/// Parameters of `pairs` (Ktor's `parametersOf(…)`).
pub fn parameters_of<N: AsRef<str>, V: AsRef<str>>(pairs: impl IntoIterator<Item = (N, V)>) -> Parameters {
    pairs.into_iter().collect()
}

/// Parameters built by `builder` (Ktor's `parameters { append("a", "1") }`: a form's fields).
pub fn parameters(builder: impl FnOnce(&mut ParametersBuilder)) -> Parameters {
    Parameters::build(builder)
}

/// Why a header can't be sent: its name isn't a token, or its value has a line end or a NUL (Ktor's
/// `IllegalHeaderNameException`, `IllegalHeaderValueException`).
pub(crate) fn check_header(name: &str, value: &str) -> Result<(), String> {
    let token = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
    if !token {
        return Err(format!("Header name '{name}' contains illegal character"));
    }
    if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(format!("Header value '{value}' contains illegal character"));
    }
    Ok(())
}

/// Ktor's `io.ktor.http.HttpHeaders`: the standard headers' names, as Ktor writes them.
///
/// Kotlin: `HttpHeaders`
pub struct HttpHeaders;

macro_rules! header_names {
    ($($name:ident $value:literal,)*) => {
        #[allow(non_upper_case_globals)]
        impl HttpHeaders {
            $(
                #[doc = concat!("`", $value, "`.")]
                pub const $name: &'static str = $value;
            )*
        }
    };
}

header_names! {
    Accept "Accept",
    AcceptCharset "Accept-Charset",
    AcceptEncoding "Accept-Encoding",
    AcceptLanguage "Accept-Language",
    AcceptRanges "Accept-Ranges",
    Age "Age",
    Allow "Allow",
    ALPN "ALPN",
    AuthenticationInfo "Authentication-Info",
    Authorization "Authorization",
    CacheControl "Cache-Control",
    Connection "Connection",
    ContentDisposition "Content-Disposition",
    ContentEncoding "Content-Encoding",
    ContentLanguage "Content-Language",
    ContentLength "Content-Length",
    ContentLocation "Content-Location",
    ContentRange "Content-Range",
    ContentType "Content-Type",
    Cookie "Cookie",
    DASL "DASL",
    Date "Date",
    DAV "DAV",
    Depth "Depth",
    Destination "Destination",
    ETag "ETag",
    Expect "Expect",
    Expires "Expires",
    From "From",
    Forwarded "Forwarded",
    Host "Host",
    HTTP2Settings "HTTP2-Settings",
    If "If",
    IfMatch "If-Match",
    IfModifiedSince "If-Modified-Since",
    IfNoneMatch "If-None-Match",
    IfRange "If-Range",
    IfScheduleTagMatch "If-Schedule-Tag-Match",
    IfUnmodifiedSince "If-Unmodified-Since",
    LastModified "Last-Modified",
    Location "Location",
    LockToken "Lock-Token",
    Link "Link",
    MaxForwards "Max-Forwards",
    MIMEVersion "MIME-Version",
    OrderingType "Ordering-Type",
    Origin "Origin",
    Overwrite "Overwrite",
    Position "Position",
    Pragma "Pragma",
    Prefer "Prefer",
    PreferenceApplied "Preference-Applied",
    ProxyAuthenticate "Proxy-Authenticate",
    ProxyAuthenticationInfo "Proxy-Authentication-Info",
    ProxyAuthorization "Proxy-Authorization",
    PublicKeyPins "Public-Key-Pins",
    PublicKeyPinsReportOnly "Public-Key-Pins-Report-Only",
    Range "Range",
    Referrer "Referer",
    RetryAfter "Retry-After",
    ScheduleReply "Schedule-Reply",
    ScheduleTag "Schedule-Tag",
    SecWebSocketAccept "Sec-WebSocket-Accept",
    SecWebSocketExtensions "Sec-WebSocket-Extensions",
    SecWebSocketKey "Sec-WebSocket-Key",
    SecWebSocketProtocol "Sec-WebSocket-Protocol",
    SecWebSocketVersion "Sec-WebSocket-Version",
    Server "Server",
    SetCookie "Set-Cookie",
    SLUG "SLUG",
    StrictTransportSecurity "Strict-Transport-Security",
    TE "TE",
    Timeout "Timeout",
    Trailer "Trailer",
    TransferEncoding "Transfer-Encoding",
    Upgrade "Upgrade",
    UserAgent "User-Agent",
    Vary "Vary",
    Via "Via",
    Warning "Warning",
    WWWAuthenticate "WWW-Authenticate",
    AccessControlAllowOrigin "Access-Control-Allow-Origin",
    AccessControlAllowMethods "Access-Control-Allow-Methods",
    AccessControlAllowCredentials "Access-Control-Allow-Credentials",
    AccessControlAllowHeaders "Access-Control-Allow-Headers",
    AccessControlRequestMethod "Access-Control-Request-Method",
    AccessControlRequestHeaders "Access-Control-Request-Headers",
    AccessControlExposeHeaders "Access-Control-Expose-Headers",
    AccessControlMaxAge "Access-Control-Max-Age",
    XHttpMethodOverride "X-Http-Method-Override",
    XForwardedHost "X-Forwarded-Host",
    XForwardedServer "X-Forwarded-Server",
    XForwardedProto "X-Forwarded-Proto",
    XForwardedFor "X-Forwarded-For",
    XForwardedPort "X-Forwarded-Port",
    XRequestId "X-Request-ID",
    XCorrelationId "X-Correlation-ID",
    XTotalCount "X-Total-Count",
    LastEventID "Last-Event-ID",
}

impl HttpHeaders {
    /// The headers the engine writes itself, never a request's own (Ktor's `UnsafeHeadersList`; `Content-Type` is
    /// the body's, taken from the request's headers as it is sent).
    pub const UNSAFE_HEADERS_LIST: [&'static str; 3] = ["Content-Length", "Transfer-Encoding", "Upgrade"];

    /// Whether `name` is one the engine writes itself ([`UNSAFE_HEADERS_LIST`](Self::UNSAFE_HEADERS_LIST)).
    pub fn is_unsafe(name: &str) -> bool {
        HttpHeaders::UNSAFE_HEADERS_LIST.iter().any(|h| h.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_match_names_in_any_case_and_parameters_as_written() {
        let h = Headers::build(|h| {
            h.append("Accept", "a");
            h.append("accept", "b");
            h.append("X-One", "1");
        });
        assert_eq!(h.get("ACCEPT"), Some("a"));
        assert_eq!(h.get_all("Accept").unwrap(), ["a", "b"]);
        assert_eq!(h.names(), ["Accept", "X-One"]);
        assert_eq!(h.to_string(), "Headers [Accept=[a, b], X-One=[1]]");
        let p = parameters(|p| {
            p.append("a", "1");
            p.append("A", "2");
        });
        assert_eq!(p.get("a"), Some("1"));
        assert_eq!(p.names(), ["a", "A"]);
        let mut b = h.to_builder();
        b.set("accept", "c");
        b.append_missing(&headers_of([("X-One", "9"), ("X-Two", "2")]));
        assert_eq!(b.build().pairs().collect::<Vec<_>>(), [("Accept", "c"), ("X-One", "1"), ("X-Two", "2")]);
    }

    #[test]
    fn header_names_and_values_are_checked() {
        assert!(check_header("X-A", "b c").is_ok());
        assert!(check_header("X A", "b").is_err());
        assert!(check_header("X-A", "b\r\nEvil: 1").is_err());
        assert!(HttpHeaders::is_unsafe("content-length") && !HttpHeaders::is_unsafe(HttpHeaders::ContentType));
    }
}
