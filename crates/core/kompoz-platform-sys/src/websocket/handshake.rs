//! RFC 6455's opening handshake (§4), KompozR's own where the platform's client has none (libcurl's raw connection,
//! Android's `SSLSocket`): the upgrade request written ([`request`]: a fresh `Sec-WebSocket-Key`, version 13, the
//! app's headers), the server's answer checked ([`check_answer`]: 101, `Upgrade: websocket`, `Connection: Upgrade`,
//! the key's `Sec-WebSocket-Accept`, no extension, a subprotocol only of those offered), and a server's side of it
//! ([`server_answer`]: a test's server). The checks of the subprotocol and the extensions are every client's
//! ([`check_protocol`]).

use super::WsError;
use crate::http::HttpHead;
use crate::http::head::{HeaderLines, make_head, status_line};
use crate::http::url::Url;

/// The GUID a key's accept is made with (§1.3).
pub const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// The request headers that are the client's own (the handshake's, the connection's): an app's are refused.
const OWN_HEADERS: [&str; 8] = [
    "host",
    "upgrade",
    "connection",
    "sec-websocket-key",
    "sec-websocket-version",
    "sec-websocket-extensions",
    "content-length",
    "transfer-encoding",
];

/// A new `Sec-WebSocket-Key`: 16 random bytes (the system's randomness), in base64 (§4.1).
pub fn new_key() -> Result<String, WsError> {
    let mut nonce = [0u8; 16];
    kompoz_crypto::random::fill(&mut nonce).map_err(|e| WsError::Other(format!("no randomness for the key ({e})")))?;
    Ok(kompoz_crypto::base64::encode(&nonce))
}

/// The `Sec-WebSocket-Accept` a server answers `key` with: base64 of the SHA-1 of the key and the GUID (§4.2.2).
pub fn accept_of(key: &str) -> String {
    let mut sha1 = kompoz_crypto::sha1::Sha1::new();
    sha1.update(key.trim().as_bytes());
    sha1.update(GUID.as_bytes());
    kompoz_crypto::base64::encode(&sha1.digest())
}

/// The app's request headers checked: none of the client's own (`Host`, `Upgrade`, `Connection`, the
/// `Sec-WebSocket-` ones but `Sec-WebSocket-Protocol`), no line break or NUL in a name or a value.
pub fn check_headers(headers: &[(String, String)]) -> Result<(), WsError> {
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if OWN_HEADERS.contains(&lower.as_str()) {
            return Err(WsError::Other(format!("the {name} header is the WebSocket client's own")));
        }
        let token =
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
        if !token || value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
            return Err(WsError::Other(format!("not a header that can be sent: {name}")));
        }
    }
    Ok(())
}

/// The subprotocols the request offers (its `Sec-WebSocket-Protocol` headers' comma-separated tokens), in order.
pub fn offered_protocols(headers: &[(String, String)]) -> Vec<String> {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("sec-websocket-protocol"))
        .flat_map(|(_, v)| v.split(','))
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// The upgrade request of `url` (ws or wss, its `Host` with its port where it isn't the scheme's) with `key` and the
/// app's `headers`, as it is written (§4.1).
pub fn request(url: &Url, key: &str, headers: &[(String, String)]) -> String {
    let default = if matches!(url.scheme.as_str(), "wss" | "https") { 443 } else { 80 };
    let host = match url.port {
        Some(port) if port != default => format!("{}:{port}", url.host),
        _ => url.host.clone(),
    };
    let mut out = format!(
        "GET {} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n\
         Sec-WebSocket-Version: 13\r\n",
        url.request_target()
    );
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str("\r\n");
    out
}

/// Where a head ends in `bytes` (just past its blank line), if it does.
pub fn head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

/// A response's head as its text gives it (`url` the URL asked: no redirect is followed).
pub fn parse_head(text: &str, url: &str) -> Option<HttpHead> {
    let mut lines = text.split("\r\n");
    let (version, status, reason) = status_line(lines.next()?)?;
    let mut headers = HeaderLines::default();
    for line in lines {
        headers.push(line);
    }
    Some(make_head(version, status, reason, headers.headers, url.to_string(), false))
}

/// The subprotocol and the extensions of a server's answer checked against what was offered (every client's
/// check): a subprotocol only one offered (none is fine: the server chose none), no extension (none is offered).
/// The subprotocol chosen.
pub fn check_protocol(head: &HttpHead, offered: &[String]) -> Result<Option<String>, WsError> {
    let bad = |why: String| WsError::Handshake { status: head.status, why };
    if let Some(extensions) = head.header("sec-websocket-extensions").filter(|v| !v.trim().is_empty()) {
        return Err(bad(format!("the server answered with an extension that wasn't offered ({extensions})")));
    }
    match head.header("sec-websocket-protocol").map(str::trim).filter(|p| !p.is_empty()) {
        None => Ok(None),
        Some(p) if offered.iter().any(|o| o == p) => Ok(Some(p.to_string())),
        Some(p) => Err(bad(format!("the server chose a subprotocol that wasn't offered ({p})"))),
    }
}

/// A server's answer to the upgrade request sent with `key` checked (§4.1's client requirements): the head and the
/// subprotocol chosen.
pub fn check_answer(head: &HttpHead, key: &str, offered: &[String]) -> Result<Option<String>, WsError> {
    let bad = |why: &str| WsError::Handshake { status: head.status, why: why.to_string() };
    if head.status != 101 {
        return Err(bad("the server didn't switch protocols"));
    }
    if !head.header("upgrade").is_some_and(|v| v.trim().eq_ignore_ascii_case("websocket")) {
        return Err(bad("the answer's Upgrade isn't websocket"));
    }
    let upgrade_token = |v: &str| v.split(',').any(|t| t.trim().eq_ignore_ascii_case("upgrade"));
    if !head.headers_named("connection").any(upgrade_token) {
        return Err(bad("the answer's Connection has no Upgrade"));
    }
    if head.header("sec-websocket-accept").map(str::trim) != Some(accept_of(key).as_str()) {
        return Err(bad("the answer's Sec-WebSocket-Accept isn't the key's"));
    }
    check_protocol(head, offered)
}

/// A server's side (a test's server, kompoz-http's mock): the 101 answer to a client's upgrade request `request`
/// (its head's text), choosing the first subprotocol of `protocols` it offers; none if it isn't one (§4.2.1).
pub fn server_answer(request: &str, protocols: &[&str]) -> Option<String> {
    let mut lines = request.split("\r\n");
    let start = lines.next()?;
    let mut parts = start.split(' ');
    if parts.next() != Some("GET") || parts.next().is_none() || parts.next() != Some("HTTP/1.1") {
        return None;
    }
    let mut headers = HeaderLines::default();
    for line in lines {
        headers.push(line);
    }
    let headers = headers.headers;
    let value = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    if !value("upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
        || value("sec-websocket-version") != Some("13")
    {
        return None;
    }
    let key = value("sec-websocket-key")?;
    let offered = offered_protocols(&headers);
    let chosen = protocols.iter().find(|p| offered.iter().any(|o| o == *p));
    let mut answer = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n",
        accept_of(key)
    );
    if let Some(p) = chosen {
        answer.push_str(&format!("Sec-WebSocket-Protocol: {p}\r\n"));
    }
    answer.push_str("\r\n");
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_6455s_key_and_accept() {
        // §1.3's example.
        assert_eq!(accept_of("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert_ne!(a, b);
        assert_eq!(kompoz_crypto::base64::decode(&a).map(|k| k.len()), Some(16));
    }

    #[test]
    fn the_request_and_its_answer() {
        let url = Url::parse("wss://example.com:8443/chat?room=1").unwrap();
        let headers = vec![
            ("Sec-WebSocket-Protocol".to_string(), "chat, superchat".to_string()),
            ("Authorization".to_string(), "Bearer t".to_string()),
        ];
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let text = request(&url, key, &headers);
        assert!(text.starts_with("GET /chat?room=1 HTTP/1.1\r\nHost: example.com:8443\r\nUpgrade: websocket\r\n"));
        assert!(text.contains("Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n"));
        assert!(text.ends_with("Authorization: Bearer t\r\n\r\n"));
        assert!(request(&Url::parse("ws://h:80/").unwrap(), key, &[]).contains("Host: h\r\n"));
        assert!(request(&Url::parse("wss://h:443").unwrap(), key, &[]).starts_with("GET / HTTP/1.1\r\nHost: h\r\n"));

        let answer = server_answer(&text, &["superchat"]).unwrap();
        let end = head_end(answer.as_bytes()).unwrap();
        assert_eq!(end, answer.len());
        let head = parse_head(&answer[..end], "wss://example.com:8443/chat").unwrap();
        let offered = offered_protocols(&headers);
        assert_eq!(offered, ["chat", "superchat"]);
        assert_eq!(check_answer(&head, key, &offered).unwrap().as_deref(), Some("superchat"));

        // Each of the checks.
        let failing = |answer: &str| {
            let head = parse_head(answer, "wss://h/").unwrap();
            assert!(matches!(check_answer(&head, key, &offered), Err(WsError::Handshake { .. })), "{answer}");
        };
        let ok = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n";
        assert!(check_answer(&parse_head(ok, "wss://h/").unwrap(), key, &offered).unwrap().is_none());
        failing(&ok.replace("101 Switching Protocols", "200 OK"));
        failing(&ok.replace("Upgrade: websocket", "Upgrade: h2c"));
        failing(&ok.replace("Connection: Upgrade", "Connection: keep-alive"));
        failing(&ok.replace("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=", "x3JJHMbDL1EzLkh9GBhXDw=="));
        failing(&format!("{ok}Sec-WebSocket-Extensions: permessage-deflate\r\n"));
        failing(&format!("{ok}Sec-WebSocket-Protocol: other\r\n"));
        // (Connection's tokens, any case)
        let lists = ok.replace("Connection: Upgrade", "Connection: keep-alive, UPGRADE");
        assert!(check_answer(&parse_head(&lists, "wss://h/").unwrap(), key, &offered).is_ok());
        let status = |answer: &str| match check_answer(&parse_head(answer, "wss://h/").unwrap(), key, &offered) {
            Err(WsError::Handshake { status, .. }) => status,
            other => panic!("{other:?}"),
        };
        assert_eq!(status("HTTP/1.1 403 Forbidden\r\n"), 403);
    }

    #[test]
    fn an_apps_headers_are_checked() {
        let h = |name: &str, value: &str| vec![(name.to_string(), value.to_string())];
        assert!(check_headers(&h("Sec-WebSocket-Protocol", "chat")).is_ok());
        assert!(check_headers(&h("Origin", "https://example.com")).is_ok());
        for name in
            ["Host", "upgrade", "Connection", "Sec-WebSocket-Key", "sec-websocket-version", "Sec-WebSocket-Extensions"]
        {
            assert!(check_headers(&h(name, "x")).is_err(), "{name}");
        }
        assert!(check_headers(&h("X-A", "1\r\nX-B: 2")).is_err());
        assert!(check_headers(&h("X A", "1")).is_err());
        assert!(server_answer("POST / HTTP/1.1\r\nUpgrade: websocket\r\n", &[]).is_none());
    }
}
