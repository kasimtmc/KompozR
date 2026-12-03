//! The media player's HTTP headers on Windows: Media Foundation's network source sends no request headers of an
//! app's, so a source opened with headers is played through this loopback proxy, which adds them to every request
//! it forwards (Nucleus's `HeaderProxy`, the way its desktop engines do it). The proxied URL keeps the original path
//! under a per-source prefix, so the relative URLs an HLS or DASH manifest holds (its variants, segments, keys)
//! resolve to the proxy too and carry the headers; absolute URLs to another host bypass it. The method, the byte
//! range, the status, the body and the headers describing it pass through untouched; the origin is reached with
//! WinHTTP ([`super::http::request`]: the system's proxy settings, redirects followed).
//!
//! (stage 17 V6a) An adaptive stream's manifest can be served rewritten ([`uri_filtered`]): with the video variant
//! the app chose its only one, which the engine (adapting by itself, with no way to be told a variant) then keeps to.
//!
//! One listening thread on 127.0.0.1 (an ephemeral port, started with the first source that needs it), a thread per
//! connection, one request per connection (answered `Connection: close`).

use super::http;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// What rewrites a manifest's text as it is served.
pub(crate) type ManifestFilter = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// Where a prefix's requests go and what they carry.
struct Route {
    /// `scheme://host[:port]`.
    origin: String,
    headers: Vec<(String, String)>,
    /// The manifest's path (and query) under the route, and how it is rewritten.
    manifest: Option<(String, ManifestFilter)>,
}

struct Proxy {
    port: u16,
    routes: Mutex<HashMap<String, Route>>,
}

fn proxy() -> Option<&'static Proxy> {
    static PROXY: OnceLock<Option<Proxy>> = OnceLock::new();
    PROXY
        .get_or_init(|| {
            let listener = TcpListener::bind("127.0.0.1:0").ok()?;
            let port = listener.local_addr().ok()?.port();
            std::thread::Builder::new()
                .name("kompoz-media-proxy".into())
                .spawn(move || {
                    for stream in listener.incoming().flatten() {
                        let _ = std::thread::Builder::new()
                            .name("kompoz-media-proxy-request".into())
                            .spawn(move || forward(stream));
                    }
                })
                .ok()?;
            Some(Proxy { port, routes: Mutex::new(HashMap::new()) })
        })
        .as_ref()
}

/// `uri` itself without headers or when it isn't HTTP(S); otherwise its URL through the proxy.
pub(crate) fn uri_for(uri: &str, headers: &[(String, String)]) -> String {
    if headers.is_empty() {
        return uri.to_string();
    }
    route(uri, headers, None)
}

/// `uri` (an HTTP(S) manifest) through the proxy, its text served as `filter` rewrites it, its other requests passed
/// through with `headers`; `uri` itself when it isn't HTTP(S).
pub(crate) fn uri_filtered(uri: &str, headers: &[(String, String)], filter: ManifestFilter) -> String {
    route(uri, headers, Some(filter))
}

fn route(uri: &str, headers: &[(String, String)], filter: Option<ManifestFilter>) -> String {
    let lower = uri.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return uri.to_string();
    }
    let Some(proxy) = proxy() else { return uri.to_string() };
    let scheme_end = uri.find("://").map_or(0, |i| i + 3);
    let path_start = uri[scheme_end..].find(['/', '?']).map_or(uri.len(), |i| scheme_end + i);
    let origin = uri[..path_start].to_string();
    let rest = &uri[path_start..];
    let rest = if rest.starts_with('?') { format!("/{rest}") } else { rest.to_string() };
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let key = format!("r{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let manifest = filter.map(|f| (rest.trim_start_matches('/').to_string(), f));
    proxy
        .routes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key.clone(), Route { origin, headers: headers.to_vec(), manifest });
    format!("http://127.0.0.1:{}/{key}{}", proxy.port, if rest.is_empty() { "/" } else { &rest })
}

/// The headers of the response passed through: what describes its body.
const PASSED: [(&str, u32); 4] = [
    ("Content-Type", ::windows::Win32::Networking::WinHttp::WINHTTP_QUERY_CONTENT_TYPE),
    ("Content-Range", ::windows::Win32::Networking::WinHttp::WINHTTP_QUERY_CONTENT_RANGE),
    ("Accept-Ranges", ::windows::Win32::Networking::WinHttp::WINHTTP_QUERY_ACCEPT_RANGES),
    ("Content-Length", ::windows::Win32::Networking::WinHttp::WINHTTP_QUERY_CONTENT_LENGTH),
];

fn forward(mut client: TcpStream) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match client.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
        if head.len() > 64 * 1024 {
            return;
        }
    }
    let text = String::from_utf8_lossy(&head).to_string();
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (first.next().unwrap_or("GET").to_string(), first.next().unwrap_or("/").to_string());
    let range = lines.find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case("range").then(|| v.trim().to_string())
    });
    let path = target.trim_start_matches('/');
    let (key, rest) = path.split_once('/').unwrap_or((path, ""));
    let route = proxy().and_then(|p| {
        let routes = p.routes.lock().unwrap_or_else(|e| e.into_inner());
        routes.get(key).map(|r| (r.origin.clone(), r.headers.clone(), r.manifest.clone()))
    });
    let Some((origin, mut headers, manifest)) = route else {
        let _ = client.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let url = format!("{origin}/{rest}");
    // The manifest, whole and rewritten.
    if let Some((_, filter)) = manifest.filter(|(path, _)| path == rest) {
        let Ok(request) = http::request(&url, "GET", &headers) else { return };
        let mut body = Vec::new();
        let mut part = vec![0u8; 64 * 1024];
        while let Ok(n) = request.read(&mut part) {
            if n == 0 {
                break;
            }
            body.extend_from_slice(&part[..n]);
        }
        let text = filter(&String::from_utf8_lossy(&body));
        let kind = request.header(PASSED[0].1).unwrap_or_else(|| "application/octet-stream".into());
        let answer = format!(
            "HTTP/1.1 {} Proxied\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            request.status,
            text.len()
        );
        let _ = client.write_all(answer.as_bytes());
        if !method.eq_ignore_ascii_case("HEAD") {
            let _ = client.write_all(text.as_bytes());
        }
        return;
    }
    if let Some(range) = range {
        headers.retain(|(k, _)| !k.eq_ignore_ascii_case("range"));
        headers.push(("Range".into(), range));
    }
    let request = match http::request(&url, &method, &headers) {
        Ok(r) => r,
        // The origin can't be reached: the engine sees the connection fail, as it would.
        Err(_) => return,
    };
    let mut answer = format!("HTTP/1.1 {} Proxied\r\n", request.status);
    for (name, info) in PASSED {
        if let Some(value) = request.header(info) {
            answer.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    answer.push_str("Connection: close\r\n\r\n");
    if client.write_all(answer.as_bytes()).is_err() || method.eq_ignore_ascii_case("HEAD") {
        return;
    }
    let mut part = vec![0u8; 64 * 1024];
    while let Ok(n) = request.read(&mut part) {
        if n == 0 || client.write_all(&part[..n]).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn requests_go_through_with_the_headers_and_the_range() {
        // An origin of the test's own: it keeps each request's head and answers a range of a body.
        let origin = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = origin.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        std::thread::spawn(move || {
            for mut s in origin.incoming().flatten() {
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && s.read(&mut b).is_ok_and(|n| n == 1) {
                    head.push(b[0]);
                }
                kept.lock().unwrap().push(String::from_utf8_lossy(&head).to_string());
                let _ = s.write_all(
                    b"HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes 2-4/10\r\n\
                      Content-Length: 3\r\nConnection: close\r\n\r\ncde",
                );
            }
        });
        let headers = vec![("X-Kompoz".to_string(), "evet".to_string()), ("User-Agent".into(), "KompozR-test".into())];
        let url = uri_for(&format!("http://127.0.0.1:{port}/a/clip.mp4?x=1"), &headers);
        assert!(url.starts_with("http://127.0.0.1:") && url.ends_with("/a/clip.mp4?x=1"), "{url}");
        assert_eq!(uri_for("file:///C:/a.mp4", &headers), "file:///C:/a.mp4");
        assert_eq!(uri_for("http://e.org/a.mp4", &[]), "http://e.org/a.mp4");
        let rest = url.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        s.write_all(format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nRange: bytes=2-4\r\n\r\n").as_bytes()).unwrap();
        let mut answer = String::new();
        s.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 206"), "{answer}");
        assert!(answer.contains("Content-Range: bytes 2-4/10") && answer.ends_with("\r\n\r\ncde"), "{answer}");
        let request = seen.lock().unwrap()[0].to_ascii_lowercase();
        assert!(request.starts_with("get /a/clip.mp4?x=1 "), "{request}");
        assert!(request.contains("x-kompoz: evet") && request.contains("user-agent: kompozr-test"), "{request}");
        assert!(request.contains("range: bytes=2-4"), "{request}");
    }
}
