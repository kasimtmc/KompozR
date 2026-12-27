//! (stage 17 V6a) What every platform's media engine shares for offline downloads: on the desktop the downloads
//! ([`kompoz_media_engine::offline::FileDownloads`] in the app's data directory) with the platform's HTTP client.
//! (The adaptive streams' formats are registered by their own libraries since stage 20: kompoz-media-hls, -dash,
//! -smoothstreaming, each as it is linked.)

#[cfg(not(any(target_family = "wasm", target_os = "android")))]
use std::sync::Arc;

/// The desktop's downloads, kept in the app's data directory (`KOMPOZ_MEDIA_DOWNLOADS_DIR` instead), fetched with
/// `http`; none where there is no such directory (no home).
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
pub fn install_desktop_downloads(http: Arc<dyn kompoz_media_engine::http::MediaHttp>) {
    use kompoz_media_engine::downloads::set_downloads_backend;
    use kompoz_media_engine::offline::{FileDownloads, default_downloads_dir};
    kompoz_media_engine::http::set_media_http(Some(http));
    match default_downloads_dir(&kompoz_platform_sys::system::app_id()) {
        Some(root) => set_downloads_backend(Some(Arc::new(FileDownloads::new(root)))),
        None => kompoz_platform_sys::system::log("kompoz: media downloads: no data directory to keep them in"),
    }
}

/// Linux's HTTP client for the media modules: libcurl's (loaded at run time).
#[cfg(target_os = "linux")]
pub struct CurlHttp;

#[cfg(target_os = "linux")]
impl kompoz_media_engine::http::MediaHttp for CurlHttp {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<kompoz_media_engine::http::HttpResponse, String> {
        curl_get(url, headers, range, usize::MAX)
    }

    fn get_part(
        &self,
        url: &str,
        headers: &[(String, String)],
        first: u64,
        length: u64,
    ) -> Result<kompoz_media_engine::http::HttpResponse, String> {
        curl_get(url, headers, Some(part(first, length)), usize::try_from(length).unwrap_or(usize::MAX))
    }

    /// (stage 20) The body as it arrives (a live stream's): libcurl's write callback hands each part over.
    fn stream(
        &self,
        url: &str,
        headers: &[(String, String)],
        sink: &mut dyn kompoz_media_engine::http::HttpBodySink,
    ) -> Result<(), String> {
        use kompoz_media_engine::http::HttpHead;
        // (both callbacks hand over to the one sink: never at the same time, on libcurl's one thread)
        let sink = std::cell::RefCell::new(sink);
        kompoz_platform_sys::linux::curl::stream(
            url,
            headers,
            &mut |status, fields| {
                let status = status.clamp(0, i64::from(u16::MAX)) as u16;
                sink.borrow_mut().head(&HttpHead::of_headers(status, fields, None))
            },
            &mut |bytes| sink.borrow_mut().data(bytes),
            &|| sink.try_borrow().is_ok_and(|s| s.cancelled()),
        )
    }
}

#[cfg(target_os = "linux")]
fn curl_get(
    url: &str,
    headers: &[(String, String)],
    range: Option<(u64, Option<u64>)>,
    limit: usize,
) -> Result<kompoz_media_engine::http::HttpResponse, String> {
    let r = kompoz_platform_sys::linux::curl::request(url, headers, range, limit)?;
    Ok(response(r.status, r.body, &r.headers, Some(r.url)))
}

/// The range of `length` bytes from `first` on.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub fn part(first: u64, length: u64) -> (u64, Option<u64>) {
    (first, Some(first.saturating_add(length.max(1)) - 1))
}

/// Windows' HTTP client for the media modules: WinHTTP's (the system's proxy settings, redirects followed).
#[cfg(windows)]
pub struct WinHttp;

#[cfg(windows)]
impl kompoz_media_engine::http::MediaHttp for WinHttp {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<kompoz_media_engine::http::HttpResponse, String> {
        WinHttp::get_up_to(url, headers, range, usize::MAX)
    }

    fn get_part(
        &self,
        url: &str,
        headers: &[(String, String)],
        first: u64,
        length: u64,
    ) -> Result<kompoz_media_engine::http::HttpResponse, String> {
        WinHttp::get_up_to(url, headers, Some(part(first, length)), usize::try_from(length).unwrap_or(usize::MAX))
    }

    /// (stage 20) The body as it arrives (a live stream's): each part WinHTTP has handed over as it reads it.
    fn stream(
        &self,
        url: &str,
        headers: &[(String, String)],
        sink: &mut dyn kompoz_media_engine::http::HttpBodySink,
    ) -> Result<(), String> {
        use ::windows::Win32::Networking::WinHttp::{
            WINHTTP_QUERY_ACCEPT_RANGES, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_CONTENT_TYPE,
            WINHTTP_QUERY_TRANSFER_ENCODING,
        };
        let request = kompoz_platform_sys::windows::http::request(url, "GET", headers)?;
        let mut found = Vec::new();
        for (name, info) in [
            ("content-length", WINHTTP_QUERY_CONTENT_LENGTH),
            ("content-type", WINHTTP_QUERY_CONTENT_TYPE),
            ("accept-ranges", WINHTTP_QUERY_ACCEPT_RANGES),
            ("transfer-encoding", WINHTTP_QUERY_TRANSFER_ENCODING),
        ] {
            if let Some(v) = request.header(info) {
                found.push((name.to_string(), v));
            }
        }
        let status = u16::try_from(request.status).unwrap_or(0);
        if !sink.head(&kompoz_media_engine::http::HttpHead::of_headers(status, &found, None)) {
            return Ok(());
        }
        let mut part = vec![0u8; 64 * 1024];
        while !sink.cancelled() {
            let n = request.read(&mut part)?;
            if n == 0 || !sink.data(&part[..n]) {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
impl WinHttp {
    /// A GET whose body is read up to `limit` bytes (the request closed there).
    fn get_up_to(
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
        limit: usize,
    ) -> Result<kompoz_media_engine::http::HttpResponse, String> {
        use ::windows::Win32::Networking::WinHttp::{
            WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_CONTENT_RANGE, WINHTTP_QUERY_CONTENT_TYPE,
        };
        let mut all = headers.to_vec();
        if let Some((first, last)) = range {
            all.push(("Range".into(), format!("bytes={first}-{}", last.map(|l| l.to_string()).unwrap_or_default())));
        }
        let request = kompoz_platform_sys::windows::http::request(url, "GET", &all)?;
        let mut body = Vec::new();
        let mut part = vec![0u8; 64 * 1024];
        while body.len() < limit {
            let n = request.read(&mut part)?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&part[..n]);
        }
        body.truncate(limit);
        let mut found = Vec::new();
        for (name, info) in [
            ("content-range", WINHTTP_QUERY_CONTENT_RANGE),
            ("content-length", WINHTTP_QUERY_CONTENT_LENGTH),
            ("content-type", WINHTTP_QUERY_CONTENT_TYPE),
        ] {
            if let Some(v) = request.header(info) {
                found.push((name.to_string(), v));
            }
        }
        Ok(response(i64::from(request.status), body, &found, None))
    }
}

/// A response's fields from its status, body and headers (names lowercase): its whole size from `Content-Range`'s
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

    /// (stage 20) libcurl's body handed over as it arrives: a chunked body of no length, its first part before the
    /// rest is sent, asked for with no range; and a cancel ends the transfer.
    #[cfg(target_os = "linux")]
    #[test]
    fn libcurl_streams_a_chunked_body_as_it_arrives() {
        use kompoz_media_engine::http::{HttpBodySink, HttpHead, MediaHttp};
        use std::io::{BufRead, BufReader, Write};
        use std::sync::mpsc;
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
                if self.body == b"first" {
                    if let Some(gate) = self.gate.take() {
                        gate.send(()).unwrap();
                    }
                }
                true
            }
            fn cancelled(&self) -> bool {
                self.cancel_after_first && !self.body.is_empty()
            }
        }
        let url = format!("http://127.0.0.1:{port}/live.mp4");
        let mut sink = Sink { head: None, body: Vec::new(), gate: Some(gate_tx), cancel_after_first: false };
        super::CurlHttp.stream(&url, &[("X-Check".into(), "1".into())], &mut sink).unwrap();
        let head = sink.head.unwrap();
        assert_eq!((head.status, head.total_length, head.accepts_ranges), (200, None, None));
        assert_eq!(sink.body, b"firstrest");
        let request = requests.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("x-check: 1") && !request.contains("range:"), "{request}");
        let started = std::time::Instant::now();
        let mut sink = Sink { head: None, body: Vec::new(), gate: None, cancel_after_first: true };
        let _ = super::CurlHttp.stream(&url, &[], &mut sink);
        assert_eq!(sink.body, b"first");
        assert!(started.elapsed() < std::time::Duration::from_secs(4), "the cancel took {:?}", started.elapsed());
        server.join().unwrap();
    }
}
