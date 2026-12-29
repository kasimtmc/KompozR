//! Authentication headers (Ktor's `HttpAuthHeader` and `AuthScheme`): a `WWW-Authenticate`'s challenges read as
//! RFC 9110 §11 writes them (several in one header, a token68 or parameters each, quoted values unescaped), and an
//! `Authorization`'s credentials written.

use std::fmt;

/// The schemes Ktor names (its `AuthScheme`).
///
/// Kotlin: `AuthScheme`
#[derive(Clone, Copy, Debug)]
pub struct AuthScheme;

#[allow(non_upper_case_globals)]
impl AuthScheme {
    pub const Basic: &'static str = "Basic";
    pub const Digest: &'static str = "Digest";
    pub const Negotiate: &'static str = "Negotiate";
    pub const OAuth: &'static str = "OAuth";
    pub const Bearer: &'static str = "Bearer";
}

/// A challenge or credentials (Ktor's `HttpAuthHeader`): a scheme with a token68 (`Single`) or parameters
/// (`Parameterized`).
///
/// Kotlin: `HttpAuthHeader`
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpAuthHeader {
    /// A scheme and one value (Ktor's `HttpAuthHeader.Single`: `Bearer abc`, `Negotiate …`).
    Single { auth_scheme: String, blob: String },
    /// A scheme and its parameters in order, their values unquoted (Ktor's `HttpAuthHeader.Parameterized`).
    Parameterized { auth_scheme: String, parameters: Vec<(String, String)> },
}

impl HttpAuthHeader {
    /// Its scheme as it was written (Ktor's `authScheme`).
    pub fn auth_scheme(&self) -> &str {
        match self {
            HttpAuthHeader::Single { auth_scheme, .. } | HttpAuthHeader::Parameterized { auth_scheme, .. } => {
                auth_scheme
            }
        }
    }

    /// Whether its scheme is `scheme` (schemes are case-insensitive).
    pub fn is_scheme(&self, scheme: &str) -> bool {
        self.auth_scheme().eq_ignore_ascii_case(scheme)
    }

    /// The value of its parameter `name` (names are case-insensitive; Ktor's `parameter(name)`).
    pub fn parameter(&self, name: &str) -> Option<&str> {
        match self {
            HttpAuthHeader::Parameterized { parameters, .. } => {
                parameters.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
            }
            HttpAuthHeader::Single { .. } => None,
        }
    }

    /// As a header writes it (Ktor's `render()`): its parameters' values quoted where they aren't tokens.
    pub fn render(&self) -> String {
        match self {
            HttpAuthHeader::Single { auth_scheme, blob } => format!("{auth_scheme} {blob}"),
            HttpAuthHeader::Parameterized { auth_scheme, parameters } => {
                let params: Vec<String> = parameters
                    .iter()
                    .map(|(n, v)| {
                        if !v.is_empty() && v.bytes().all(is_tchar) {
                            format!("{n}={v}")
                        } else {
                            format!("{n}={}", quote(v))
                        }
                    })
                    .collect();
                if params.is_empty() { auth_scheme.clone() } else { format!("{auth_scheme} {}", params.join(", ")) }
            }
        }
    }
}

impl fmt::Display for HttpAuthHeader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render())
    }
}

/// `value` as a quoted string (`"` and `\` escaped).
pub(crate) fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// RFC 9110's `tchar`.
fn is_tchar(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c)
}

/// RFC 9110's `token68` characters (its `=` padding aside).
fn is_token68(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"-._~+/".contains(&c)
}

struct Reader<'a> {
    s: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.at).copied()
    }

    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }

    fn skip_spaces_and_commas(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b',')) {
            self.at += 1;
        }
    }

    fn token(&mut self) -> &str {
        let start = self.at;
        while self.peek().is_some_and(is_tchar) {
            self.at += 1;
        }
        std::str::from_utf8(&self.s[start..self.at]).unwrap_or("")
    }

    /// Whether what follows (after spaces) is `name =`: an auth-param, not another challenge's scheme.
    fn param_follows(&self) -> bool {
        let mut r = Reader { s: self.s, at: self.at };
        r.skip_spaces();
        if r.token().is_empty() {
            return false;
        }
        r.skip_spaces();
        if r.peek() != Some(b'=') {
            return false;
        }
        r.at += 1;
        r.skip_spaces();
        // (`=` again, or the end: a token68's padding)
        !matches!(r.peek(), None | Some(b'=' | b','))
    }

    fn quoted(&mut self) -> String {
        // (at the opening quote)
        self.at += 1;
        let mut out = Vec::new();
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    if let Some(n) = self.peek() {
                        out.push(n);
                        self.at += 1;
                    }
                }
                c => out.push(c),
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

/// The challenges of a `WWW-Authenticate` header (Ktor's `parseAuthorizationHeaders`): several in one header, each a
/// scheme with a token68 or parameters; what can't be read ends the list.
pub fn parse_authorization_headers(header: &str) -> Vec<HttpAuthHeader> {
    let mut r = Reader { s: header.as_bytes(), at: 0 };
    let mut out = Vec::new();
    loop {
        r.skip_spaces_and_commas();
        if r.peek().is_none() {
            return out;
        }
        let scheme = r.token().to_string();
        if scheme.is_empty() {
            return out;
        }
        r.skip_spaces();
        // (a token68: `Bearer abc==`, not `realm=…`)
        if r.peek().is_some_and(is_token68) && !r.param_follows() {
            let start = r.at;
            while r.peek().is_some_and(is_token68) {
                r.at += 1;
            }
            while r.peek() == Some(b'=') {
                r.at += 1;
            }
            let blob = String::from_utf8_lossy(&r.s[start..r.at]).into_owned();
            r.skip_spaces();
            if !matches!(r.peek(), None | Some(b',')) {
                return out;
            }
            out.push(HttpAuthHeader::Single { auth_scheme: scheme, blob });
            continue;
        }
        let mut parameters = Vec::new();
        while r.param_follows() {
            r.skip_spaces();
            let name = r.token().to_string();
            r.skip_spaces();
            r.at += 1;
            r.skip_spaces();
            let value = if r.peek() == Some(b'"') { r.quoted() } else { r.token().to_string() };
            parameters.push((name, value));
            r.skip_spaces();
            if r.peek() == Some(b',') {
                // (another parameter, or the next challenge)
                let at = r.at;
                r.at += 1;
                r.skip_spaces_and_commas();
                if !r.param_follows() {
                    r.at = at;
                    break;
                }
            } else {
                break;
            }
        }
        out.push(HttpAuthHeader::Parameterized { auth_scheme: scheme, parameters });
        r.skip_spaces();
        if !matches!(r.peek(), None | Some(b',')) {
            return out;
        }
    }
}

/// An `Authorization` header read (Ktor's `parseAuthorizationHeader`): its one credentials.
pub fn parse_authorization_header(header: &str) -> Option<HttpAuthHeader> {
    parse_authorization_headers(header).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(scheme: &str, p: &[(&str, &str)]) -> HttpAuthHeader {
        HttpAuthHeader::Parameterized {
            auth_scheme: scheme.into(),
            parameters: p.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
        }
    }

    #[test]
    fn challenges_read() {
        assert_eq!(
            parse_authorization_headers(r#"Basic realm="Admin, \"x\"", charset="UTF-8""#),
            vec![params("Basic", &[("realm", "Admin, \"x\""), ("charset", "UTF-8")])]
        );
        assert_eq!(
            parse_authorization_headers(
                r#"Newauth realm="apps", type=1, title="Login to \"apps\"", Basic realm="simple""#
            ),
            vec![
                params("Newauth", &[("realm", "apps"), ("type", "1"), ("title", "Login to \"apps\"")]),
                params("Basic", &[("realm", "simple")]),
            ]
        );
        assert_eq!(
            parse_authorization_headers("Bearer, Negotiate abc+/9==, Bearer realm=x"),
            vec![
                params("Bearer", &[]),
                HttpAuthHeader::Single { auth_scheme: "Negotiate".into(), blob: "abc+/9==".into() },
                params("Bearer", &[("realm", "x")]),
            ]
        );
        assert_eq!(
            parse_authorization_headers(
                r#"Bearer error="invalid_token", error_description="The access token expired""#
            )[0]
            .parameter("ERROR"),
            Some("invalid_token")
        );
        assert_eq!(parse_authorization_headers(""), vec![]);
    }

    #[test]
    fn credentials_written() {
        let h = params("Digest", &[("username", "Mufasa"), ("nc", "00000001"), ("uri", "/a b")]);
        assert_eq!(h.render(), r#"Digest username=Mufasa, nc=00000001, uri="/a b""#);
        assert_eq!(HttpAuthHeader::Single { auth_scheme: "Bearer".into(), blob: "t".into() }.render(), "Bearer t");
        assert_eq!(quote(r#"a"b\"#), r#""a\"b\\""#);
    }
}
