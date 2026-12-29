//! The core HTTP layer (`http_execute`) through the platform's own client against an HTTP/1.1 server of the test's
//! own on 127.0.0.1 (no network, no TLS: the requests opt in to plain HTTP): methods, bodies both ways, streamed
//! uploads and downloads with progress, redirects (followed, not, too many), the three timeouts, cancel mid-body, a
//! body ended early, repeated headers, and the platform's own cookie jar off. On Linux skipped where libcurl can't be
//! loaded, unless `KOMPOZ_CURL_REQUIRED=1`.

#![cfg(any(target_os = "linux", windows, target_os = "macos"))]

use kompoz_platform_sys::http::{
    HttpError, HttpExchange, HttpHead, HttpMethod, HttpRequest, HttpRequestBody, HttpVersion, http_collect,
    http_execute,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A request as the server read it.
#[derive(Clone, Debug, Default)]
struct Seen {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    chunked: bool,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// The test's server: a thread per connection, one request each (`Connection: close`), every request kept.
struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
}

impl Server {
    fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st) = (seen.clone(), stop.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if st.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (s, st) = (s.clone(), st.clone());
                std::thread::spawn(move || serve(stream, &s, &st));
            }
        });
        Server { port, seen, stop }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn last(&self, path: &str) -> Seen {
        self.seen.lock().unwrap().iter().rev().find(|s| s.target == path).cloned().expect("asked for")
    }

    fn count(&self, path: &str) -> usize {
        self.seen.lock().unwrap().iter().filter(|s| s.target == path).count()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Seen> {
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let mut seen = Seen { method: parts.next()?.to_string(), target: parts.next()?.to_string(), ..Seen::default() };
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (k, v) = line.split_once(':')?;
        seen.headers.push((k.trim().to_string(), v.trim().to_string()));
    }
    if seen.header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        seen.chunked = true;
        loop {
            let mut size = String::new();
            reader.read_line(&mut size).ok()?;
            let size = usize::from_str_radix(size.trim().split(';').next()?, 16).ok()?;
            let mut part = vec![0; size + 2];
            reader.read_exact(&mut part).ok()?;
            if size == 0 {
                break;
            }
            seen.body.extend_from_slice(&part[..size]);
        }
    } else if let Some(n) = seen.header("content-length").and_then(|v| v.parse::<usize>().ok()) {
        seen.body = vec![0; n];
        reader.read_exact(&mut seen.body).ok()?;
    }
    Some(seen)
}

/// The type of a body whose first bytes must come as they are sent: NSURLSession holds back a body's first 512
/// bytes (and its head) to sniff its type where the server leaves it open (no Content-Type, or one it sniffs), as a
/// browser does; a type said for sure isn't.
const NOT_SNIFFED: &str = "Content-Type: application/json\r\nX-Content-Type-Options: nosniff\r\n";

fn head(status: &str, extra: &str, length: Option<usize>) -> String {
    let length = length.map(|n| format!("Content-Length: {n}\r\n")).unwrap_or_default();
    format!("HTTP/1.1 {status}\r\n{length}Connection: close\r\n{extra}\r\n")
}

fn serve(stream: TcpStream, seen: &Mutex<Vec<Seen>>, stop: &AtomicBool) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let Some(request) = read_request(&mut reader) else { return };
    seen.lock().unwrap().push(request.clone());
    let mut out = stream;
    let path = request.target.split('?').next().unwrap_or_default().to_string();
    let query = request.target.split_once('?').map(|(_, q)| q.to_string()).unwrap_or_default();
    let _ = match path.as_str() {
        // What was asked: the method, then the body.
        "/echo" => {
            let mut body = format!("{} ", request.method).into_bytes();
            body.extend_from_slice(&request.body);
            let extra = format!("X-Chunked: {}\r\nContent-Type: text/plain\r\n", request.chunked);
            let length = (request.method != "HEAD").then_some(body.len());
            out.write_all(head("200 OK", &extra, Some(length.unwrap_or(body.len()))).as_bytes())
                .and_then(|_| if request.method == "HEAD" { Ok(()) } else { out.write_all(&body) })
        }
        "/redirect" => {
            // `?<status>&<location>`
            let (status, to) = query.split_once('&').unwrap();
            let line = format!("{status} Moved");
            out.write_all(head(&line, &format!("Location: {to}\r\n"), Some(0)).as_bytes())
        }
        "/loop" => out.write_all(head("302 Found", "Location: /loop\r\n", Some(0)).as_bytes()),
        "/repeated" => out
            .write_all(
                head(
                    "200 OK",
                    "Set-Cookie: a=1; Path=/\r\nSet-Cookie: b=2; Path=/\r\nX-Folded: one\r\n two\r\n",
                    Some(2),
                )
                .as_bytes(),
            )
            .and_then(|_| out.write_all(b"ok")),
        // A body of `query` bytes in parts of 64 KiB, its length not told (until the connection closes). The parts
        // come 10 ms apart, as a download's do: written at once on the loopback, the whole of it may be there before
        // the client reads (NSURLSession then hands it over in one piece), and nothing would show that the body is
        // handed over as it arrives.
        "/big" => {
            let n: usize = query.parse().unwrap();
            let mut r = out.write_all(head("200 OK", NOT_SNIFFED, None).as_bytes());
            let data: Vec<u8> = (0..n).map(|i| (i % 251) as u8).collect();
            for part in data.chunks(64 * 1024) {
                r = r.and_then(|_| out.write_all(part)).and_then(|_| out.flush());
                if r.is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            r
        }
        // Parts 300 ms apart, three of them.
        "/slow" => {
            let mut r = out.write_all(head("200 OK", "", Some(3)).as_bytes());
            for _ in 0..3 {
                std::thread::sleep(Duration::from_millis(300));
                r = r.and_then(|_| out.write_all(b"x")).and_then(|_| out.flush());
            }
            r
        }
        // A head and a little of the body, then nothing (until the test ends).
        "/stall" => {
            let r = out
                .write_all(head("200 OK", NOT_SNIFFED, Some(1 << 20)).as_bytes())
                .and_then(|_| out.write_all(b"first"));
            let _ = out.flush();
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
            }
            r
        }
        // No answer at all.
        "/silent" => {
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(())
        }
        // 100 bytes said, 10 sent, the connection closed (its type said for sure: NSURLSession, sniffing, would hold
        // the head back until the end, and a connection lost before a head is no broken body).
        "/short" => {
            out.write_all(head("200 OK", NOT_SNIFFED, Some(100)).as_bytes()).and_then(|_| out.write_all(b"0123456789"))
        }
        "/missing" => out.write_all(head("404 Not Found", "", Some(4)).as_bytes()).and_then(|_| out.write_all(b"none")),
        // A body sent in chunks, its second 300 ms after the first.
        "/chunked" => {
            let r =
                out.write_all(head("200 OK", &format!("Transfer-Encoding: chunked\r\n{NOT_SNIFFED}"), None).as_bytes());
            let r = r.and_then(|_| out.write_all(b"5\r\nfirst\r\n")).and_then(|_| out.flush());
            std::thread::sleep(Duration::from_millis(300));
            r.and_then(|_| out.write_all(b"4\r\nrest\r\n0\r\n\r\n"))
        }
        _ => out.write_all(head("500 Internal Server Error", "", Some(0)).as_bytes()),
    };
    let _ = out.flush();
}

/// Everything an exchange was told.
#[derive(Default)]
struct Record {
    head: Option<HttpHead>,
    heads: usize,
    body: Vec<u8>,
    parts: usize,
    uploads: Vec<(u64, Option<u64>)>,
    /// Stop after this many body bytes (cancel, or not wanted).
    cancel_after: Option<usize>,
    stop_after: Option<usize>,
}

impl HttpExchange for Record {
    fn on_upload(&mut self, sent: u64, total: Option<u64>) {
        self.uploads.push((sent, total));
    }
    fn on_head(&mut self, head: &HttpHead) -> bool {
        self.heads += 1;
        self.head = Some(head.clone());
        true
    }
    fn on_data(&mut self, bytes: &[u8]) -> bool {
        self.body.extend_from_slice(bytes);
        self.parts += 1;
        self.stop_after.is_none_or(|n| self.body.len() < n)
    }
    fn cancelled(&self) -> bool {
        self.cancel_after.is_some_and(|n| self.body.len() >= n)
    }
}

fn plain(method: HttpMethod, url: &str) -> HttpRequest<'_> {
    let mut r = HttpRequest::new(method, url);
    r.https_only = false;
    r
}

fn run(request: HttpRequest<'_>) -> (Result<(), HttpError>, Record) {
    let mut record = Record::default();
    let result = http_execute(request, &mut record);
    (result, record)
}

fn client_available() -> bool {
    #[cfg(target_os = "linux")]
    if let Err(why) = kompoz_platform_sys::linux::curl::load() {
        assert!(
            std::env::var("KOMPOZ_CURL_REQUIRED").as_deref() != Ok("1"),
            "KOMPOZ_CURL_REQUIRED=1 but libcurl can't be loaded: {why}"
        );
        println!("skipped: libcurl can't be loaded ({why})");
        return false;
    }
    true
}

/// (Proxies of the environment aren't the test's.) Once, before any test's client runs: every test calls it first,
/// and the others wait while the first one does it.
fn no_proxy() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for name in ["http_proxy", "HTTP_PROXY", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
            // SAFETY: no other thread reads the environment yet (each test waits for this before its client runs).
            unsafe { std::env::remove_var(name) };
        }
    });
}

#[test]
fn methods_headers_and_bodies() {
    no_proxy();
    if !client_available() {
        return;
    }
    let server = Server::start();
    let url = server.url("/echo");
    // A GET: the head (status, reason, version, length, final URL), the body.
    let headers = vec![("X-One".to_string(), "1".to_string()), ("Accept".to_string(), "text/plain".to_string())];
    let mut request = plain(HttpMethod::Get, &url);
    request.headers = &headers;
    let (result, r) = run(request);
    result.unwrap();
    let head = r.head.unwrap();
    // (NSURLSession gives no status line's reason)
    let reason = if cfg!(target_os = "macos") { "" } else { "OK" };
    assert_eq!((head.status, head.reason.as_str(), head.version), (200, reason, HttpVersion::Http11));
    assert_eq!((head.content_length, head.final_url.as_str()), (Some(4), url.as_str()));
    assert_eq!(head.header("content-type"), Some("text/plain"));
    assert_eq!((r.heads, r.body.as_slice()), (1, b"GET ".as_slice()));
    let seen = server.last("/echo");
    assert_eq!((seen.header("x-one"), seen.header("accept")), (Some("1"), Some("text/plain")));
    assert_eq!(seen.header("cookie"), None);
    // Every method, with and without a body.
    for method in
        [HttpMethod::Post, HttpMethod::Put, HttpMethod::Patch, HttpMethod::Delete, HttpMethod::Other("PROPFIND".into())]
    {
        let mut request = plain(method.clone(), &url);
        request.body = HttpRequestBody::Bytes(b"payload");
        let (result, r) = run(request);
        result.unwrap();
        assert_eq!(r.body, format!("{method} payload").as_bytes(), "{method}");
        let seen = server.last("/echo");
        assert_eq!((seen.method.as_str(), seen.header("content-length")), (method.as_str(), Some("7")));
        assert_eq!(seen.header("expect"), None, "{method}");
    }
    let (result, r) = run(plain(HttpMethod::Options, &url));
    result.unwrap();
    assert_eq!(r.body, b"OPTIONS ");
    let (result, r) = run(plain(HttpMethod::Delete, &url));
    result.unwrap();
    assert_eq!(r.body, b"DELETE ");
    // A POST without a body says so.
    let (result, _) = run(plain(HttpMethod::Post, &url));
    result.unwrap();
    assert_eq!(server.last("/echo").header("content-length"), Some("0"));
    // A HEAD: the head, no body.
    let (result, r) = run(plain(HttpMethod::Head, &url));
    result.unwrap();
    assert_eq!((r.head.unwrap().status, r.body.len()), (200, 0));
    // Not 2xx: the answer all the same.
    let missing = server.url("/missing");
    let answer = http_collect(plain(HttpMethod::Get, &missing), usize::MAX, &|| false).unwrap();
    assert_eq!((answer.head.status, answer.body.as_slice()), (404, b"none".as_slice()));
    // Repeated headers kept, in order; a folded one joined.
    let repeated = server.url("/repeated");
    let answer = http_collect(plain(HttpMethod::Get, &repeated), usize::MAX, &|| false).unwrap();
    assert_eq!(answer.head.headers_named("set-cookie").collect::<Vec<_>>(), ["a=1; Path=/", "b=2; Path=/"]);
    // The platform's own cookie jar is off: what was set isn't sent back.
    let (result, _) = run(plain(HttpMethod::Get, &url));
    result.unwrap();
    assert_eq!(server.last("/echo").header("cookie"), None, "the platform's cookie jar sent a cookie");
}

#[test]
fn streamed_bodies_and_progress() {
    no_proxy();
    if !client_available() {
        return;
    }
    let server = Server::start();
    let url = server.url("/echo");
    let data: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    for length in [Some(data.len() as u64), None] {
        let mut source = std::io::Cursor::new(data.clone());
        let mut reads = 0;
        let mut read = |buf: &mut [u8]| {
            reads += 1;
            source.read(buf)
        };
        let mut request = plain(HttpMethod::Put, &url);
        request.body = HttpRequestBody::Stream { length, read: &mut read };
        let (result, r) = run(request);
        result.unwrap();
        assert!(reads > 1, "read in parts");
        let seen = server.last("/echo");
        assert_eq!(seen.body.len(), data.len(), "{length:?}");
        assert!(seen.body == data, "{length:?}");
        assert_eq!(seen.chunked, length.is_none(), "chunked when its length isn't known");
        assert_eq!(r.body.len(), data.len() + 4);
        // Upload progress, growing, ending at the whole.
        assert!(!r.uploads.is_empty(), "upload progress told");
        assert!(r.uploads.windows(2).all(|w| w[0].0 <= w[1].0));
        assert_eq!(r.uploads.last().unwrap().0, data.len() as u64);
        if length.is_some() {
            assert_eq!(r.uploads.last().unwrap().1, Some(data.len() as u64));
        }
    }
    // A body of bytes: its progress told too, ending at the whole of its length.
    let mut request = plain(HttpMethod::Post, &url);
    request.body = HttpRequestBody::Bytes(&data);
    let (result, r) = run(request);
    result.unwrap();
    assert!(server.last("/echo").body == data);
    assert!(!r.uploads.is_empty(), "upload progress told");
    assert!(r.uploads.windows(2).all(|w| w[0].0 <= w[1].0));
    assert_eq!(r.uploads.last().unwrap(), &(data.len() as u64, Some(data.len() as u64)));
    // A failing reader fails the exchange.
    let mut read = |_: &mut [u8]| -> std::io::Result<usize> { Err(std::io::Error::other("disk gone")) };
    let mut request = plain(HttpMethod::Post, &url);
    request.body = HttpRequestBody::Stream { length: Some(10), read: &mut read };
    let (result, _) = run(request);
    assert!(matches!(result, Err(HttpError::Body(_))), "{result:?}");
    // A body in chunks, handed over as they come.
    let chunked = server.url("/chunked");
    let (result, r) = run(plain(HttpMethod::Get, &chunked));
    result.unwrap();
    assert_eq!((r.body.as_slice(), r.head.unwrap().content_length), (b"firstrest".as_slice(), None));
    assert!(r.parts >= 2, "the first chunk came before the second was sent");
    // A download in parts, of no told length.
    let big = server.url("/big?2000000");
    let (result, r) = run(plain(HttpMethod::Get, &big));
    result.unwrap();
    assert_eq!((r.body.len(), r.head.unwrap().content_length), (2_000_000, None));
    assert!(r.parts > 1);
    assert!(r.body.iter().enumerate().all(|(i, b)| *b == (i % 251) as u8));
    // Not wanted after a while: ended, Ok.
    let mut record = Record { stop_after: Some(100_000), ..Record::default() };
    http_execute(plain(HttpMethod::Get, &big), &mut record).unwrap();
    assert!(record.body.len() >= 100_000 && record.body.len() < 2_000_000);
    // Collected up to a limit.
    let answer = http_collect(plain(HttpMethod::Get, &big), 1000, &|| false).unwrap();
    assert_eq!((answer.body.len(), answer.truncated), (1000, true));
    // A body that ends before its length: a failure.
    let short = server.url("/short");
    let (result, r) = run(plain(HttpMethod::Get, &short));
    assert!(matches!(result, Err(HttpError::Body(_))), "{result:?}");
    assert_eq!(r.head.unwrap().content_length, Some(100));
}

#[test]
fn redirects() {
    no_proxy();
    if !client_available() {
        return;
    }
    let server = Server::start();
    // Followed: the final URL, the head of the last answer only.
    let start = server.url("/redirect?302&/redirect?301&/echo");
    let (result, r) = run(plain(HttpMethod::Get, &start));
    result.unwrap();
    assert_eq!((r.heads, r.head.as_ref().unwrap().final_url.as_str()), (1, server.url("/echo").as_str()));
    assert_eq!(r.body, b"GET ");
    // Not followed: the redirect is the answer.
    let mut request = plain(HttpMethod::Get, &start);
    request.follow_redirects = false;
    let (result, r) = run(request);
    result.unwrap();
    let head = r.head.unwrap();
    assert_eq!((head.status, head.header("location")), (302, Some("/redirect?301&/echo")));
    // Too many.
    let looping = server.url("/loop");
    let mut request = plain(HttpMethod::Get, &looping);
    request.max_redirects = 5;
    assert_eq!(run(request).0, Err(HttpError::TooManyRedirects));
    assert_eq!(server.count("/loop"), 6);
    // A POST's 303: a GET without the body; a 307: the POST again with it.
    let see_other = server.url("/redirect?303&/echo");
    let mut request = plain(HttpMethod::Post, &see_other);
    request.body = HttpRequestBody::Bytes(b"form");
    let (result, r) = run(request);
    result.unwrap();
    assert_eq!(r.body, b"GET ");
    let temporary = server.url("/redirect?307&/echo");
    let mut request = plain(HttpMethod::Post, &temporary);
    request.body = HttpRequestBody::Bytes(b"form");
    let (result, r) = run(request);
    result.unwrap();
    assert_eq!(r.body, b"POST form");
    // To plain HTTP with https_only is refused before the client is asked (and so is the first URL).
    assert!(matches!(run(HttpRequest::get(&start)).0, Err(HttpError::Insecure(_))));
    // A redirect to another scheme isn't followed.
    let ftp = server.url("/redirect?302&ftp://127.0.0.1/x");
    assert!(matches!(run(plain(HttpMethod::Get, &ftp)).0, Err(HttpError::Other(_))));
}

#[test]
fn timeouts_and_cancel() {
    no_proxy();
    if !client_available() {
        return;
    }
    let server = Server::start();
    // The whole exchange: three parts 300 ms apart don't fit in 500 ms.
    let slow = server.url("/slow");
    let mut request = plain(HttpMethod::Get, &slow);
    request.request_timeout = Some(Duration::from_millis(500));
    let t0 = Instant::now();
    assert_eq!(run(request).0, Err(HttpError::RequestTimeout));
    assert!(t0.elapsed() < Duration::from_millis(2500), "{:?}", t0.elapsed());
    // ...but do in 5 s.
    let mut request = plain(HttpMethod::Get, &slow);
    request.request_timeout = Some(Duration::from_secs(5));
    let (result, r) = run(request);
    result.unwrap();
    assert_eq!(r.body, b"xxx");
    // A stall: a body begun, then nothing for the socket timeout.
    let stall = server.url("/stall");
    let mut request = plain(HttpMethod::Get, &stall);
    request.socket_timeout = Some(Duration::from_secs(1));
    let t0 = Instant::now();
    let (result, r) = run(request);
    assert_eq!(result, Err(HttpError::SocketTimeout));
    assert_eq!(r.body, b"first");
    assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
    // A server that never answers: the socket timeout too (connected, nothing comes).
    let silent = server.url("/silent");
    let mut request = plain(HttpMethod::Get, &silent);
    request.socket_timeout = Some(Duration::from_secs(1));
    let (result, _) = run(request);
    assert_eq!(result, Err(HttpError::SocketTimeout));
    // Cancelled mid-body: within about a second.
    let mut record = Record { cancel_after: Some(1), ..Record::default() };
    let t0 = Instant::now();
    assert_eq!(http_execute(plain(HttpMethod::Get, &stall), &mut record), Err(HttpError::Cancelled));
    assert!(t0.elapsed() < Duration::from_millis(3000), "the cancel took {:?}", t0.elapsed());
    // Refused at once: a connection failure.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let refused = format!("http://127.0.0.1:{closed}/");
    assert!(matches!(run(plain(HttpMethod::Get, &refused)).0, Err(HttpError::Connect(_))));
    // A connection that can't be made: TEST-NET-1 drops what is sent to it (where a host has no route at all, it
    // fails at once instead).
    let mut request = plain(HttpMethod::Get, "http://192.0.2.1:81/");
    request.connect_timeout = Some(Duration::from_secs(1));
    let t0 = Instant::now();
    match run(request).0 {
        Err(HttpError::ConnectTimeout) => assert!(t0.elapsed() < Duration::from_secs(4), "{:?}", t0.elapsed()),
        Err(HttpError::Connect(why)) => println!("  no route to TEST-NET-1 here ({why}): the timeout not checked"),
        other => panic!("{other:?}"),
    }
}
