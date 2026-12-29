//! http(s) URLs as the core's clients need them (RFC 3986): split into their parts, a reference (a redirect's
//! `Location`) resolved against the URL it came from, the scheme checked before anything is sent. What isn't
//! needed (percent-decoding, IDNA) is left to the clients, which send the URL as it is.

use super::HttpError;

/// An absolute URL's parts (RFC 3986 §3): the scheme and host lowercase, the rest as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub scheme: String,
    /// `user:password@`'s text, without its `@` (none where there is none).
    pub userinfo: Option<String>,
    /// The host (an IPv6 address with its brackets).
    pub host: String,
    pub port: Option<u16>,
    /// The path (empty where there is none: `/` is sent).
    pub path: String,
    /// The query without its `?`.
    pub query: Option<String>,
    /// The fragment without its `#` (never sent).
    pub fragment: Option<String>,
}

impl Url {
    /// `text` as an absolute URL with an authority (`scheme://host…`); none if it isn't one.
    pub fn parse(text: &str) -> Option<Url> {
        let text = text.trim();
        let colon = text.find(':')?;
        let scheme = &text[..colon];
        if scheme.is_empty()
            || !scheme.as_bytes()[0].is_ascii_alphabetic()
            || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
        {
            return None;
        }
        let rest = text[colon + 1..].strip_prefix("//")?;
        let (rest, fragment) = split_off(rest, '#');
        let (rest, query) = split_off(rest, '?');
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, ""),
        };
        let (userinfo, hostport) = match authority.rfind('@') {
            Some(i) => (Some(authority[..i].to_string()), &authority[i + 1..]),
            None => (None, authority),
        };
        let (host, port) = if hostport.starts_with('[') {
            let end = hostport.find(']')?;
            let after = &hostport[end + 1..];
            let port = match after.strip_prefix(':') {
                Some(p) => parse_port(p)?,
                None if after.is_empty() => None,
                None => return None,
            };
            (&hostport[..=end], port)
        } else {
            match hostport.rfind(':') {
                Some(i) => (&hostport[..i], parse_port(&hostport[i + 1..])?),
                None => (hostport, None),
            }
        };
        if host.is_empty() || host.bytes().any(|b| b.is_ascii_whitespace() || b"/?#@".contains(&b)) {
            return None;
        }
        Some(Url {
            scheme: scheme.to_ascii_lowercase(),
            userinfo,
            host: host.to_ascii_lowercase(),
            port,
            path: path.to_string(),
            query: query.map(str::to_string),
            fragment: fragment.map(str::to_string),
        })
    }

    /// The port it is reached on: its own, else its scheme's (80, 443).
    pub fn port_or_default(&self) -> u16 {
        self.port.unwrap_or(if self.scheme == "https" || self.scheme == "wss" { 443 } else { 80 })
    }

    /// Whether `other` is of the same origin (scheme, host, port: RFC 6454).
    pub fn same_origin(&self, other: &Url) -> bool {
        self.scheme == other.scheme && self.host == other.host && self.port_or_default() == other.port_or_default()
    }

    /// What a request line asks for: the path (`/` where there is none) and the query.
    pub fn request_target(&self) -> String {
        let path = if self.path.is_empty() { "/" } else { &self.path };
        match &self.query {
            Some(q) => format!("{path}?{q}"),
            None => path.to_string(),
        }
    }

    /// `reference` (absolute, or relative as a `Location` may be) resolved against this URL (RFC 3986 §5.2.2); none
    /// if the result isn't an absolute URL with a host.
    pub fn join(&self, reference: &str) -> Option<Url> {
        let reference = reference.trim();
        // An absolute reference (a scheme of its own).
        if let Some(colon) = reference.find(':')
            && reference[..colon].bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
            && reference.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        {
            let mut url = Url::parse(reference)?;
            url.path = remove_dot_segments(&url.path);
            return Some(url);
        }
        let (rest, fragment) = split_off(reference, '#');
        let fragment = fragment.map(str::to_string);
        // A network-path reference (`//host/…`).
        if rest.starts_with("//") {
            let mut url = Url::parse(&format!("{}:{rest}", self.scheme))?;
            url.path = remove_dot_segments(&url.path);
            url.fragment = fragment;
            return Some(url);
        }
        let (path, query) = split_off(rest, '?');
        let mut url = self.clone();
        url.fragment = fragment;
        if path.is_empty() {
            if let Some(q) = query {
                url.query = Some(q.to_string());
            }
            return Some(url);
        }
        url.query = query.map(str::to_string);
        url.path = if path.starts_with('/') {
            remove_dot_segments(path)
        } else {
            // Merged with the base's directory (RFC 3986 §5.2.3).
            let base = if self.path.is_empty() { "/" } else { &self.path };
            let dir = &base[..base.rfind('/').map_or(0, |i| i + 1)];
            remove_dot_segments(&format!("{dir}{path}"))
        };
        Some(url)
    }
}

impl std::fmt::Display for Url {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}://", self.scheme)?;
        if let Some(u) = &self.userinfo {
            write!(f, "{u}@")?;
        }
        f.write_str(&self.host)?;
        if let Some(p) = self.port {
            write!(f, ":{p}")?;
        }
        f.write_str(&self.path)?;
        if let Some(q) = &self.query {
            write!(f, "?{q}")?;
        }
        if let Some(fr) = &self.fragment {
            write!(f, "#{fr}")?;
        }
        Ok(())
    }
}

fn split_off(text: &str, at: char) -> (&str, Option<&str>) {
    match text.find(at) {
        Some(i) => (&text[..i], Some(&text[i + 1..])),
        None => (text, None),
    }
}

/// A port's digits (empty: none, as RFC 3986 allows).
fn parse_port(digits: &str) -> Option<Option<u16>> {
    if digits.is_empty() {
        return Some(None);
    }
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().map(Some)
}

/// RFC 3986 §5.2.4: `.` and `..` segments removed.
pub fn remove_dot_segments(path: &str) -> String {
    let mut input = path;
    let mut output: Vec<&str> = Vec::new();
    // (each output entry is a segment with its leading `/`, or the leading text of a relative path)
    while !input.is_empty() {
        if let Some(rest) = input.strip_prefix("../") {
            input = rest;
        } else if let Some(rest) = input.strip_prefix("./") {
            input = rest;
        } else if input.starts_with("/./") {
            input = &input[2..];
        } else if input == "/." {
            input = "/";
        } else if input.starts_with("/../") {
            input = &input[3..];
            output.pop();
        } else if input == "/.." {
            input = "/";
            output.pop();
        } else if input == "." || input == ".." {
            input = "";
        } else {
            let start = usize::from(input.starts_with('/'));
            let end = input[start..].find('/').map_or(input.len(), |i| i + start);
            output.push(&input[..end]);
            input = &input[end..];
        }
    }
    output.concat()
}

/// `url` checked before anything is sent: an absolute http or https URL with a host, https when `https_only`.
pub fn check(url: &str, https_only: bool) -> Result<Url, HttpError> {
    let parsed = Url::parse(url).ok_or_else(|| HttpError::Other(format!("not an http(s) URL: {url}")))?;
    match parsed.scheme.as_str() {
        "https" => Ok(parsed),
        "http" if https_only => Err(HttpError::Insecure(url.to_string())),
        "http" => Ok(parsed),
        other => Err(HttpError::Other(format!("not an http(s) URL (its scheme is {other}): {url}"))),
    }
}
