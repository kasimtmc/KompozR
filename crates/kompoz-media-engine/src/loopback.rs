//! An HTTP server on loopback (127.0.0.1, a port of its own) for the desktop's engines, which read adaptive streams
//! over HTTP only (Nucleus's `OfflineServer`: Media Foundation's and AVFoundation's HLS sources don't read playlists
//! from files): the stored streams of the downloads ([`crate::offline`]), and the bridge's HLS of a DASH or Smooth
//! Streaming presentation ([`crate::bridge`]). Started when first asked for a URL; each path prefix answered by the
//! route registered for it; byte ranges answered (206) for any body. One thread per connection, closed after each
//! answer.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

/// A request the server got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopbackRequest {
    /// `GET` or `HEAD`.
    pub method: String,
    /// The path after the route's prefix, its `%XX` escapes decoded.
    pub path: String,
    /// The query, as sent (without `?`).
    pub query: String,
    /// Its headers, names lowercase.
    pub headers: BTreeMap<String, String>,
}

/// What a route answers with.
pub enum LoopbackBody {
    Bytes(Vec<u8>),
    /// A file of the disk, read as it is sent.
    File(PathBuf),
}

/// A route's answer.
pub struct LoopbackResponse {
    pub status: u16,
    pub content_type: String,
    pub body: LoopbackBody,
}

impl LoopbackResponse {
    pub fn bytes(content_type: &str, body: Vec<u8>) -> LoopbackResponse {
        LoopbackResponse { status: 200, content_type: content_type.into(), body: LoopbackBody::Bytes(body) }
    }
    pub fn file(content_type: &str, path: PathBuf) -> LoopbackResponse {
        LoopbackResponse { status: 200, content_type: content_type.into(), body: LoopbackBody::File(path) }
    }
    pub fn status(status: u16, message: &str) -> LoopbackResponse {
        LoopbackResponse {
            status,
            content_type: "text/plain".into(),
            body: LoopbackBody::Bytes(message.as_bytes().to_vec()),
        }
    }
}

/// What answers the paths under a prefix: given the request (its `path` after the prefix).
pub type LoopbackRoute = Arc<dyn Fn(&LoopbackRequest) -> LoopbackResponse + Send + Sync>;

static ROUTES: RwLock<BTreeMap<String, LoopbackRoute>> = RwLock::new(BTreeMap::new());
static PORT: OnceLock<Result<u16, String>> = OnceLock::new();

/// Answers the paths under `/<prefix>/` with `route` from now on.
pub fn register_loopback_route(prefix: &str, route: LoopbackRoute) {
    ROUTES.write().unwrap_or_else(|e| e.into_inner()).insert(prefix.to_string(), route);
}

/// The URL of `path` under `/<prefix>/` (each segment of `path` escaped as a URL path needs), the server started if
/// it wasn't.
pub fn loopback_url(prefix: &str, path: &str) -> Result<String, String> {
    let port = PORT.get_or_init(start).clone()?;
    let escaped: Vec<String> = path.split('/').map(escape_segment).collect();
    Ok(format!("http://127.0.0.1:{port}/{prefix}/{}", escaped.join("/")))
}

/// A path segment with what a URL path can't hold (or would read otherwise) escaped; `(`, `)` and `=` kept, as
/// Smooth Streaming's fragment names have them.
pub fn escape_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~()=,!$&'*+;:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn start() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("loopback server: {e}"))?;
    let port = listener.local_addr().map_err(|e| format!("loopback server: {e}"))?.port();
    std::thread::Builder::new()
        .name("kompoz-media-loopback".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ =
                    std::thread::Builder::new().name("kompoz-media-loopback-conn".into()).spawn(move || serve(stream));
            }
        })
        .map_err(|e| format!("loopback server: {e}"))?;
    Ok(port)
}

/// `bytes=a-b`, `bytes=a-`, `bytes=-n` (the last n) against a body of `length`: (first, last).
pub fn parse_range(header: &str, length: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    if length == 0 {
        return None;
    }
    let (first, last) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        (length.saturating_sub(n), length - 1)
    } else {
        let first: u64 = a.parse().ok()?;
        let last = if b.is_empty() { length - 1 } else { b.parse::<u64>().ok()?.min(length - 1) };
        (first, last)
    };
    (first <= last && first < length).then_some((first, last))
}

fn serve(stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("/").to_string());
    let mut headers = BTreeMap::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.clone(), String::new()),
    };
    let path = path.trim_start_matches('/');
    let (prefix, rest) = path.split_once('/').unwrap_or((path, ""));
    let route = ROUTES.read().unwrap_or_else(|e| e.into_inner()).get(prefix).cloned();
    let response = match route {
        _ if method != "GET" && method != "HEAD" => LoopbackResponse::status(405, "only GET and HEAD"),
        Some(route) => route(&LoopbackRequest {
            method: method.clone(),
            path: crate::http::percent_decode(rest),
            query,
            headers: headers.clone(),
        }),
        None => LoopbackResponse::status(404, "no such route"),
    };
    let _ = respond(stream, &method, headers.get("range").map(String::as_str), response);
}

fn respond(
    mut stream: TcpStream,
    method: &str,
    range: Option<&str>,
    response: LoopbackResponse,
) -> std::io::Result<()> {
    let length = match &response.body {
        LoopbackBody::Bytes(b) => b.len() as u64,
        LoopbackBody::File(p) => match std::fs::metadata(p) {
            Ok(m) => m.len(),
            Err(_) => return respond(stream, method, None, LoopbackResponse::status(404, "no such file")),
        },
    };
    let ok = response.status == 200;
    let span = if ok { range.and_then(|r| parse_range(r, length)) } else { None };
    if ok && range.is_some() && span.is_none() && length > 0 {
        let head = format!(
            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{length}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        return stream.write_all(head.as_bytes());
    }
    let (first, last) = span.unwrap_or((0, length.saturating_sub(1)));
    let count = if length == 0 { 0 } else { last - first + 1 };
    let status = match (response.status, span.is_some()) {
        (200, true) => "206 Partial Content",
        (200, false) => "200 OK",
        (404, _) => "404 Not Found",
        (405, _) => "405 Method Not Allowed",
        (502, _) => "502 Bad Gateway",
        (403, _) => "403 Forbidden",
        _ => "500 Internal Server Error",
    };
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {count}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
        response.content_type
    );
    if span.is_some() {
        head.push_str(&format!("Content-Range: bytes {first}-{last}/{length}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    if method == "HEAD" || count == 0 {
        return Ok(());
    }
    match response.body {
        LoopbackBody::Bytes(b) => stream.write_all(&b[first as usize..=last as usize]),
        LoopbackBody::File(p) => {
            let mut file = std::fs::File::open(p)?;
            std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(first))?;
            let mut left = count;
            let mut buffer = vec![0u8; 64 * 1024];
            while left > 0 {
                let want = left.min(buffer.len() as u64) as usize;
                let n = file.read(&mut buffer[..want])?;
                if n == 0 {
                    break;
                }
                stream.write_all(&buffer[..n])?;
                left -= n as u64;
            }
            Ok(())
        }
    }
}

/// The MIME type a stored or bridged file is served as, by its name.
pub fn content_type_of(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let ext = crate::streaming::extension_of(&lower);
    match ext.as_str() {
        ".m3u8" => "application/vnd.apple.mpegurl",
        ".mpd" => "application/dash+xml",
        ".mp4" | ".m4s" | ".m4v" | ".cmfv" => "video/mp4",
        ".m4a" | ".cmfa" => "audio/mp4",
        ".ts" => "video/mp2t",
        ".aac" => "audio/aac",
        ".mp3" => "audio/mpeg",
        ".vtt" | ".webvtt" => "text/vtt",
        ".webm" => "video/webm",
        ".mkv" => "video/x-matroska",
        _ if lower.ends_with("manifest") || lower.ends_with("/manifest") => "application/vnd.ms-sstr+xml",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_read_as_http_says() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=500-5000", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=2000-", 1000), None);
        assert_eq!(escape_segment("Fragments(video=0) a"), "Fragments(video=0)%20a");
    }

    #[test]
    fn routes_answer_with_ranges() {
        register_loopback_route(
            "test-route",
            Arc::new(|r: &LoopbackRequest| LoopbackResponse::bytes("text/plain", format!("<{}>", r.path).into_bytes())),
        );
        let url = loopback_url("test-route", "a b/c").unwrap();
        let addr = url.trim_start_matches("http://").split('/').next().unwrap().to_string();
        let ask = |range: Option<&str>| {
            let mut s = TcpStream::connect(&addr).unwrap();
            let path = url.split_once(&addr).unwrap().1;
            let extra = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
            write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n{extra}\r\n").unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).unwrap();
            answer
        };
        let whole = ask(None);
        assert!(whole.starts_with("HTTP/1.1 200") && whole.ends_with("<a b/c>"), "{whole}");
        let part = ask(Some("bytes=1-3"));
        assert!(
            part.starts_with("HTTP/1.1 206") && part.contains("Content-Range: bytes 1-3/7") && part.ends_with("a b"),
            "{part}"
        );
    }
}
