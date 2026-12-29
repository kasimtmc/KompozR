//! (stage 17 V6a) What every platform's media engine shares for offline downloads: on the desktop the downloads
//! ([`kompoz_media_engine::offline::FileDownloads`] in the app's data directory) with the platform's HTTP client.
//! (The adaptive streams' formats are registered by their own libraries since stage 20: kompoz-media-hls, -dash,
//! -smoothstreaming, each as it is linked.)
//!
//! (stage 20, H1) The media modules' HTTP client is the core HTTP layer's ([`PlatformHttp`]: libcurl, WinHTTP,
//! `NSURLSession`, Android's HttpEngine or HttpURLConnection, through `kompoz_platform_sys::http::http_execute`): one
//! client per platform.

#[cfg(not(target_family = "wasm"))]
use kompoz_media_engine::http::{HttpBodySink, HttpHead, HttpResponse, MediaHttp};
#[cfg(not(target_family = "wasm"))]
use kompoz_platform_sys::http::{HttpExchange, HttpRequest, http_collect, http_execute, stopping};
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
use std::sync::Arc;
#[cfg(not(target_family = "wasm"))]
use std::time::Duration;

/// The desktop's downloads, kept in the app's data directory (`KOMPOZ_MEDIA_DOWNLOADS_DIR` instead), fetched with
/// `http`; none where there is no such directory (no home).
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
pub fn install_desktop_downloads(http: Arc<dyn MediaHttp>) {
    use kompoz_media_engine::downloads::set_downloads_backend;
    use kompoz_media_engine::offline::{FileDownloads, default_downloads_dir};
    kompoz_media_engine::http::set_media_http(Some(http));
    match default_downloads_dir(&kompoz_platform_sys::system::app_id()) {
        Some(root) => set_downloads_backend(Some(Arc::new(FileDownloads::new(root)))),
        None => kompoz_platform_sys::system::log("kompoz: media downloads: no data directory to keep them in"),
    }
}

/// The media modules' HTTP client on every platform but the web: the core HTTP layer's. Plain HTTP allowed (a
/// media's URL is the app's, as Media3's `DefaultHttpDataSource` takes it), redirects followed, 15 seconds to
/// connect and 20 without a byte; a request whole or by parts 60 seconds at most, a body read as it arrives no limit
/// on the whole; the bytes as the server has them (`Accept-Encoding: identity` unless the request asks otherwise:
/// a compressed body's bytes and length wouldn't be the media's); given up as the app quits.
#[cfg(not(target_family = "wasm"))]
pub struct PlatformHttp;

/// A media request: `headers` and `range`, `Accept-Encoding: identity` added where they have none.
#[cfg(not(target_family = "wasm"))]
fn request_headers(headers: &[(String, String)], range: Option<(u64, Option<u64>)>) -> Vec<(String, String)> {
    let mut all = headers.to_vec();
    if let Some((first, last)) = range {
        all.retain(|(k, _)| !k.eq_ignore_ascii_case("range"));
        all.push(("Range".into(), format!("bytes={first}-{}", last.map(|l| l.to_string()).unwrap_or_default())));
    }
    if !all.iter().any(|(k, _)| k.eq_ignore_ascii_case("accept-encoding")) {
        all.push(("Accept-Encoding".into(), "identity".into()));
    }
    all
}

#[cfg(not(target_family = "wasm"))]
fn media_request<'a>(url: &'a str, headers: &'a [(String, String)], whole: Option<Duration>) -> HttpRequest<'a> {
    let mut request = HttpRequest::get(url);
    request.headers = headers;
    request.https_only = false;
    request.connect_timeout = Some(Duration::from_secs(15));
    request.socket_timeout = Some(Duration::from_secs(20));
    request.request_timeout = whole;
    request
}

#[cfg(not(target_family = "wasm"))]
impl PlatformHttp {
    /// A GET whose body is read up to `limit` bytes (the request ended there).
    fn get_up_to(
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
        limit: usize,
    ) -> Result<HttpResponse, String> {
        let headers = request_headers(headers, range);
        let request = media_request(url, &headers, Some(Duration::from_secs(60)));
        let answer = http_collect(request, limit, &stopping).map_err(|e| e.to_string())?;
        let head = answer.head;
        Ok(response(i64::from(head.status), answer.body, &head.headers, Some(head.final_url)))
    }
}

#[cfg(not(target_family = "wasm"))]
impl MediaHttp for PlatformHttp {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<HttpResponse, String> {
        PlatformHttp::get_up_to(url, headers, range, usize::MAX)
    }

    fn get_part(
        &self,
        url: &str,
        headers: &[(String, String)],
        first: u64,
        length: u64,
    ) -> Result<HttpResponse, String> {
        let last = first.saturating_add(length.max(1)) - 1;
        PlatformHttp::get_up_to(url, headers, Some((first, Some(last))), usize::try_from(length).unwrap_or(usize::MAX))
    }

    /// The body as it arrives (a live stream's): each part handed over as the client reads it.
    fn stream(&self, url: &str, headers: &[(String, String)], sink: &mut dyn HttpBodySink) -> Result<(), String> {
        struct Sink<'s>(&'s mut dyn HttpBodySink);
        impl HttpExchange for Sink<'_> {
            fn on_head(&mut self, head: &kompoz_platform_sys::http::HttpHead) -> bool {
                let final_url = Some(head.final_url.clone());
                self.0.head(&HttpHead::of_headers(head.status, &head.headers, final_url))
            }
            fn on_data(&mut self, bytes: &[u8]) -> bool {
                self.0.data(bytes)
            }
            fn cancelled(&self) -> bool {
                self.0.cancelled() || stopping()
            }
        }
        let headers = request_headers(headers, None);
        match http_execute(media_request(url, &headers, None), &mut Sink(sink)) {
            Ok(()) | Err(kompoz_platform_sys::http::HttpError::Cancelled) => Ok(()),
            Err(why) => Err(why.to_string()),
        }
    }
}

/// A response's fields from its status, body and headers (names in any case): its whole size from `Content-Range`'s
/// total, else `Content-Length`.
pub fn response(
    status: i64,
    body: Vec<u8>,
    headers: &[(String, String)],
    final_url: Option<String>,
) -> kompoz_media_engine::http::HttpResponse {
    let get = |name: &str| headers.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
    let total = get("content-range")
        .and_then(|r| r.rsplit('/').next().and_then(|t| t.trim().parse().ok()))
        .or_else(|| get("content-length").and_then(|l| l.trim().parse().ok()));
    kompoz_media_engine::http::HttpResponse {
        status: status.clamp(0, i64::from(u16::MAX)) as u16,
        body,
        total_length: total,
        content_type: get("content-type"),
        final_url,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_response_tells_its_whole_size() {
        let r = super::response(206, vec![1, 2], &[("content-range".into(), "bytes 0-1/900".into())], None);
        assert_eq!((r.status, r.total_length), (206, Some(900)));
        let r = super::response(200, vec![1], &[("content-length".into(), "1".into())], None);
        assert_eq!(r.total_length, Some(1));
    }

    /// (stage 20) The core HTTP layer's body (the platform's client's) handed over as it arrives: a chunked body of no
    /// length, its first part before the rest is sent, asked for with no range and the bytes as they are; and a
    /// cancel ends the transfer.
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    #[test]
    fn the_platform_client_streams_a_chunked_body_as_it_arrives() {
        use kompoz_media_engine::http::{HttpBodySink, HttpHead, MediaHttp};
        use std::io::{BufRead, BufReader, Write};
        use std::sync::mpsc;
        #[cfg(target_os = "linux")]
        if kompoz_platform_sys::linux::curl::load().is_err() {
            eprintln!("no libcurl here: not checked");
            return;
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (gate_tx, gate) = mpsc::channel::<()>();
        let (request_tx, requests) = mpsc::channel::<String>();
        let server = std::thread::spawn(move || {
            for round in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    head.push_str(&line);
                }
                request_tx.send(head).unwrap();
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nTransfer-Encoding: chunked\r\n\r\n");
                let _ = stream.write_all(b"5\r\nfirst\r\n");
                let _ = stream.flush();
                if round == 0 {
                    gate.recv().unwrap();
                    let _ = stream.write_all(b"4\r\nrest\r\n0\r\n\r\n");
                } else {
                    // (the client cancels: the connection is left open until it goes)
                    use std::io::Read;
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                    let _ = reader.read(&mut [0; 1]);
                }
            }
        });
        struct Sink {
            head: Option<HttpHead>,
            body: Vec<u8>,
            gate: Option<mpsc::Sender<()>>,
            cancel_after_first: bool,
        }
        impl HttpBodySink for Sink {
            fn head(&mut self, head: &HttpHead) -> bool {
                self.head = Some(head.clone());
                true
            }
            fn data(&mut self, bytes: &[u8]) -> bool {
                self.body.extend_from_slice(bytes);
                // (the first part came before the server sent the rest)
                if self.body == b"first"
                    && let Some(gate) = self.gate.take()
                {
                    gate.send(()).unwrap();
                }
                true
            }
            fn cancelled(&self) -> bool {
                self.cancel_after_first && !self.body.is_empty()
            }
        }
        let url = format!("http://127.0.0.1:{port}/live.mp4");
        let mut sink = Sink { head: None, body: Vec::new(), gate: Some(gate_tx), cancel_after_first: false };
        super::PlatformHttp.stream(&url, &[("X-Check".into(), "1".into())], &mut sink).unwrap();
        let head = sink.head.unwrap();
        assert_eq!((head.status, head.total_length, head.accepts_ranges), (200, None, None));
        assert_eq!(sink.body, b"firstrest");
        let request = requests.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("x-check: 1") && !request.contains("range:"), "{request}");
        assert!(request.contains("accept-encoding: identity"), "{request}");
        let started = std::time::Instant::now();
        let mut sink = Sink { head: None, body: Vec::new(), gate: None, cancel_after_first: true };
        let _ = super::PlatformHttp.stream(&url, &[], &mut sink);
        assert_eq!(sink.body, b"first");
        assert!(started.elapsed() < std::time::Duration::from_secs(4), "the cancel took {:?}", started.elapsed());
        server.join().unwrap();
    }
}
