//! HTTP servers on loopback (127.0.0.1, a port for each presentation) for the desktop's engines, which read adaptive streams
//! over HTTP only (Nucleus's `OfflineServer`: Media Foundation's and AVFoundation's HLS sources don't read playlists
//! from files): the stored streams of the downloads ([`crate::offline`]), and the bridge's HLS of a DASH or Smooth
//! Streaming presentation ([`crate::bridge`]). Each path prefix answered by the route registered for it; byte
//! ranges answered (206) for any body. One thread per connection, closed after each answer.
//!
//! (stage 17 V6d) Each presentation — a download's, a bridged stream's: the first segment of the path under the
//! prefix — is served by a listener of its own ([`LoopbackListener`]: on Windows an address of its own, started when
//! its first URL is asked for, until [`close_loopback`]). An engine's HTTP client keeps a few connections to each
//! host at most (Media Foundation's: by host name, ports apart or not): were every presentation one host, two players
//! holding theirs (a long download read as it plays holds its connection for as long) would leave a third's requests
//! waiting until they end.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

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
/// The presentations' servers, by `<prefix>/<id>`.
static SERVERS: Mutex<BTreeMap<String, LoopbackListener>> = Mutex::new(BTreeMap::new());

/// Answers the paths under `/<prefix>/` with `route` from now on.
pub fn register_loopback_route(prefix: &str, route: LoopbackRoute) {
    ROUTES.write().unwrap_or_else(|e| e.into_inner()).insert(prefix.to_string(), route);
}

/// The URL of `path` under `/<prefix>/` (each segment of `path` escaped as a URL path needs) on its presentation's
/// server (`path`'s first segment its id), started if it wasn't.
pub fn loopback_url(prefix: &str, path: &str) -> Result<String, String> {
    let id = path.split('/').next().unwrap_or("");
    let base = {
        let mut servers = SERVERS.lock().unwrap_or_else(|e| e.into_inner());
        let key = format!("{prefix}/{id}");
        match servers.get(&key) {
            Some(server) => server.base_url(),
            None => {
                let server = LoopbackListener::start("kompoz-media-loopback", Arc::new(serve))?;
                let base = server.base_url();
                servers.insert(key, server);
                base
            }
        }
    };
    let escaped: Vec<String> = path.split('/').map(escape_segment).collect();
    Ok(format!("{base}/{prefix}/{}", escaped.join("/")))
}

/// Closes the server of the presentation `id` under `/<prefix>/` (a bridged stream's, its session released): its port
/// no longer answers (what it is answering finishes).
pub fn close_loopback(prefix: &str, id: &str) {
    let server = SERVERS.lock().unwrap_or_else(|e| e.into_inner()).remove(&format!("{prefix}/{id}"));
    drop(server);
}

/// A listening socket on loopback of its own, each connection handed to `serve` on a thread of its own, until it is
/// dropped (connections being answered then finish). What the loopback server and Windows' header proxy serve each
/// presentation on.
///
/// On Windows each listens on an address of its own (127.0.0.2, 127.0.0.3, …: Windows answers all of 127/8): Media
/// Foundation's HTTP client counts its connections by host name, ports apart or not (CI's runner: a third player on
/// another port of 127.0.0.1 waited 15 s for two others' long downloads to end; on 127.0.0.2, 3.6 s). Elsewhere
/// (macOS answers 127.0.0.1 alone, and AVFoundation's limit didn't show) on 127.0.0.1, an ephemeral port each.
pub struct LoopbackListener {
    host: [u8; 4],
    port: u16,
    stop: Arc<AtomicBool>,
}

/// The addresses of 127/8 the listeners hold (their last byte), on Windows.
static HOSTS: Mutex<BTreeSet<u8>> = Mutex::new(BTreeSet::new());

/// A loopback address for a listener: on Windows the lowest of 127.0.0.2–254 no listener holds (127.0.0.1 when all
/// are), elsewhere 127.0.0.1.
fn take_host() -> [u8; 4] {
    if cfg!(windows) {
        let mut held = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = (2..=254u8).find(|n| !held.contains(n)) {
            held.insert(n);
            return [127, 0, 0, n];
        }
    }
    [127, 0, 0, 1]
}

fn give_back(host: [u8; 4]) {
    if host[3] != 1 {
        HOSTS.lock().unwrap_or_else(|e| e.into_inner()).remove(&host[3]);
    }
}

impl LoopbackListener {
    /// Listens, its accepting thread (and each connection's) named `name`.
    pub fn start(name: &str, serve: Arc<dyn Fn(TcpStream) + Send + Sync>) -> Result<LoopbackListener, String> {
        let mut host = take_host();
        let listener = match TcpListener::bind((std::net::Ipv4Addr::from(host), 0)) {
            Ok(l) => l,
            // (an address the system doesn't answer: 127.0.0.1's)
            Err(_) if host[3] != 1 => {
                give_back(host);
                host = [127, 0, 0, 1];
                TcpListener::bind("127.0.0.1:0").map_err(|e| format!("loopback server: {e}"))?
            }
            Err(e) => return Err(format!("loopback server: {e}")),
        };
        let port = match listener.local_addr() {
            Ok(a) => a.port(),
            Err(e) => {
                give_back(host);
                return Err(format!("loopback server: {e}"));
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let connection = format!("{name}-conn");
        let spawned = std::thread::Builder::new().name(name.to_string()).spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let serve = serve.clone();
                let _ = std::thread::Builder::new().name(connection.clone()).spawn(move || serve(stream));
            }
        });
        if let Err(e) = spawned {
            give_back(host);
            return Err(format!("loopback server: {e}"));
        }
        Ok(LoopbackListener { host, port, stop })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// `http://<address>:<port>`.
    pub fn base_url(&self) -> String {
        format!("http://{}:{}", std::net::Ipv4Addr::from(self.host), self.port)
    }
}

impl Drop for LoopbackListener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // (the accepting thread woken by a connection of its own, which it drops as it ends)
        let _ = TcpStream::connect((std::net::Ipv4Addr::from(self.host), self.port));
        give_back(self.host);
    }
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

    #[test]
    fn each_presentation_has_a_server_of_its_own_until_closed() {
        register_loopback_route(
            "test-own",
            Arc::new(|r: &LoopbackRequest| LoopbackResponse::bytes("text/plain", r.path.clone().into_bytes())),
        );
        // (a server's address and port: its URLs' authority)
        let port = |url: &str| url.trim_start_matches("http://").split('/').next().unwrap().to_string();
        let (a, a2, b) = (
            loopback_url("test-own", "1/master.m3u8").unwrap(),
            loopback_url("test-own", "1/v/0.m4s").unwrap(),
            loopback_url("test-own", "2/master.m3u8").unwrap(),
        );
        // (one presentation's URLs on one server; another's on another: a client's connections to each counted apart)
        assert_eq!(port(&a), port(&a2));
        assert_ne!(port(&a), port(&b));
        let get = |url: &str| -> Option<String> {
            let mut s = TcpStream::connect(port(url)).ok()?;
            let path = url.splitn(4, '/').nth(3).unwrap();
            write!(s, "GET /{path} HTTP/1.1\r\nHost: x\r\n\r\n").ok()?;
            let mut answer = String::new();
            s.read_to_string(&mut answer).ok()?;
            (!answer.is_empty()).then_some(answer)
        };
        assert!(get(&b).is_some_and(|answer| answer.ends_with("2/master.m3u8")));
        close_loopback("test-own", "1");
        // (closed: its port answers no more — refused, or accepted by nothing that answers)
        let mut closed = false;
        for _ in 0..100 {
            if get(&a).is_none() {
                closed = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(closed, "the closed presentation's server still answers");
        assert!(get(&b).is_some(), "the other one still answers");
        // (asked again, it has a server again)
        assert!(get(&loopback_url("test-own", "1/master.m3u8").unwrap()).is_some());
    }
}
