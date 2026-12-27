//! The HTTP client the media modules fetch with where the platform's engine doesn't fetch itself: manifests and
//! segments for offline downloads, the bridge's segments, an adaptive stream's manifest read for its variants. The
//! platform's own (libcurl on Linux, WinHTTP on Windows, `NSURLSession` on macOS), set as it starts; request headers
//! and a byte range on each request, the whole body of each answer (large files are fetched by ranges); (stage 20) and
//! a body read as it arrives ([`MediaHttp::stream`]: a live stream's, of no known length, on one connection).

use std::sync::{Arc, RwLock};

/// What a server answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpResponse {
    /// The final answer's status (redirects followed).
    pub status: u16,
    pub body: Vec<u8>,
    /// The whole resource's size when the server told it (`Content-Range`'s total for a range, else
    /// `Content-Length`).
    pub total_length: Option<u64>,
    pub content_type: Option<String>,
    /// The URL answered after redirects, when the client tells it.
    pub final_url: Option<String>,
}

impl HttpResponse {
    /// A 2xx status.
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// (stage 20) What a server answered before its body ([`MediaHttp::stream`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpHead {
    /// The final answer's status (redirects followed).
    pub status: u16,
    /// The body's length when the server told it (`Content-Length`; none for a body sent in chunks or until the
    /// connection closes: a live stream's).
    pub total_length: Option<u64>,
    /// What its `Accept-Ranges` says: `bytes` (true), `none` (false), or nothing (none).
    pub accepts_ranges: Option<bool>,
    pub content_type: Option<String>,
    /// The URL answered after redirects, when the client tells it.
    pub final_url: Option<String>,
}

impl HttpHead {
    /// A 2xx status.
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The head of a response with these headers (names in any case): its length from `Content-Length` (none with
    /// `Transfer-Encoding: chunked`), `Accept-Ranges`, `Content-Type`.
    pub fn of_headers(status: u16, headers: &[(String, String)], final_url: Option<String>) -> HttpHead {
        let get = |name: &str| headers.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim());
        let chunked = get("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
        HttpHead {
            status,
            total_length: get("content-length").filter(|_| !chunked).and_then(|v| v.parse().ok()),
            accepts_ranges: get("accept-ranges").map(|v| v.eq_ignore_ascii_case("bytes")),
            content_type: get("content-type").map(str::to_string),
            final_url,
        }
    }
}

/// (stage 20) What takes a body read as it arrives ([`MediaHttp::stream`]).
pub trait HttpBodySink {
    /// The answer's head, before its body; false: the body isn't wanted (the request is closed).
    fn head(&mut self, head: &HttpHead) -> bool;
    /// The body's next bytes; false: no more is wanted (the request is closed).
    fn data(&mut self, bytes: &[u8]) -> bool;
    /// Whether to give up (asked as the transfer waits, about once a second while nothing comes).
    fn cancelled(&self) -> bool;
}

/// A platform's HTTP client.
pub trait MediaHttp: Send + Sync {
    /// GETs `url` with `headers`, only `range` of it when given (`(first, last)`: `last` none for the rest),
    /// following redirects; the answer whatever its status, an error when there was none (no connection, a timeout).
    /// Called off the UI thread.
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<HttpResponse, String>;

    /// GETs `length` bytes of `url` from `first` on, reading no more than `length` bytes of the answer even from a
    /// server that ignores ranges (its status is 200 then, not 206, its body the resource's first bytes). A client
    /// that can't stop in the middle reads it all.
    fn get_part(
        &self,
        url: &str,
        headers: &[(String, String)],
        first: u64,
        length: u64,
    ) -> Result<HttpResponse, String> {
        let mut r = self.get(url, headers, Some((first, Some(first.saturating_add(length.max(1)) - 1))))?;
        r.body.truncate(usize::try_from(length).unwrap_or(usize::MAX));
        Ok(r)
    }

    /// (stage 20) GETs `url` with `headers` and no range (Media3's `DefaultHttpDataSource` asks for none from the
    /// start), following redirects, `sink` given the answer's head and then its body as it arrives, for as long as
    /// the server sends it and `sink` wants it (no time limit on the whole: a live stream's lasts as long as it
    /// plays; a connection that stalls fails as a read times out). Ok once the body ended or `sink` closed it; an
    /// error when there was no answer or the connection failed. Called off the UI thread, it returns when it is
    /// over. A client that reads no body as it arrives hands over the whole of it at once ([`get`](Self::get)'s).
    fn stream(&self, url: &str, headers: &[(String, String)], sink: &mut dyn HttpBodySink) -> Result<(), String> {
        let r = self.get(url, headers, None)?;
        let head = HttpHead {
            status: r.status,
            total_length: Some(r.body.len() as u64),
            accepts_ranges: None,
            content_type: r.content_type,
            final_url: r.final_url,
        };
        if sink.head(&head) && !r.body.is_empty() {
            sink.data(&r.body);
        }
        Ok(())
    }
}

static HTTP: RwLock<Option<Arc<dyn MediaHttp>>> = RwLock::new(None);

/// Sets the platform's client (as it starts).
pub fn set_media_http(client: Option<Arc<dyn MediaHttp>>) {
    *HTTP.write().unwrap_or_else(|e| e.into_inner()) = client;
}

/// The platform's client, if it set one.
pub fn media_http() -> Option<Arc<dyn MediaHttp>> {
    HTTP.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `url`'s body as text through the platform's client (a manifest), with `headers`; an error naming the status
/// when it isn't 2xx. A `file:` URI or a path is read from the disk.
pub fn fetch_text(url: &str, headers: &[(String, String)]) -> Result<(String, String), String> {
    let (bytes, final_url) = fetch(url, headers, None)?;
    Ok((String::from_utf8_lossy(&bytes).into_owned(), final_url))
}

/// `url`'s body (or `range` of it) and the URL answered; an error naming the status when it isn't 2xx. A `file:`
/// URI or a path is read from the disk.
pub fn fetch(
    url: &str,
    headers: &[(String, String)],
    range: Option<(u64, Option<u64>)>,
) -> Result<(Vec<u8>, String), String> {
    if let Some(path) = local_path(url) {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let data = match range {
            Some((first, last)) => {
                let end = last.map_or(data.len(), |l| (l as usize + 1).min(data.len()));
                data.get(first as usize..end).ok_or(format!("{}: a range past its end", path.display()))?.to_vec()
            }
            None => data,
        };
        return Ok((data, url.to_string()));
    }
    let client = media_http().ok_or("no HTTP client on this platform")?;
    let r = client.get(url, headers, range)?;
    if !r.ok() {
        return Err(format!("HTTP {} for {url}", r.status));
    }
    Ok((r.body, r.final_url.unwrap_or_else(|| url.to_string())))
}

/// Whether `uri` is an http(s) URL (what the platform's client fetches).
pub fn is_http(uri: &str) -> bool {
    let scheme = uri.get(..8).unwrap_or(uri).to_ascii_lowercase();
    scheme.starts_with("http://") || scheme.starts_with("https://")
}

/// GETs `range` of the http(s) URL `url` for a media engine through the platform's client, `headers` on the
/// request: the answer, or why there is none as ExoPlayer's `HttpDataSource` says it (its `PlaybackException` codes,
/// which Nucleus's Android engine classifies). No answer — no connection, a timeout (`ERROR_CODE_IO_NETWORK_
/// CONNECTION_FAILED`, `_TIMEOUT`), or no client at all: an engine with no network, as a device offline — is the
/// network's ([`SessionErrorKind::Network`](crate::engine::SessionErrorKind)); an answer that isn't 2xx
/// (`ERROR_CODE_IO_BAD_HTTP_STATUS`) is the source's.
pub fn get_media(
    url: &str,
    headers: &[(String, String)],
    range: Option<(u64, Option<u64>)>,
) -> Result<HttpResponse, (crate::engine::SessionErrorKind, String)> {
    get_media_by(media_http(), url, headers, range)
}

/// [`get_media`] through `client`.
fn get_media_by(
    client: Option<Arc<dyn MediaHttp>>,
    url: &str,
    headers: &[(String, String)],
    range: Option<(u64, Option<u64>)>,
) -> Result<HttpResponse, (crate::engine::SessionErrorKind, String)> {
    use crate::engine::SessionErrorKind;
    let client = client.ok_or_else(|| no_network(url))?;
    let r = client.get(url, headers, range).map_err(|e| (SessionErrorKind::Network, format!("{url}: {e}")))?;
    if !r.ok() {
        return Err((SessionErrorKind::Source, format!("{url}: HTTP {}", r.status)));
    }
    Ok(r)
}

/// Why an http(s) URL can't be fetched where the engine has no network (no HTTP client: the headless platform's
/// engines, KompozR's clocked one): ExoPlayer's `ERROR_CODE_IO_NETWORK_CONNECTION_FAILED` on a device offline, the
/// network's error.
pub fn no_network(url: &str) -> (crate::engine::SessionErrorKind, String) {
    (crate::engine::SessionErrorKind::Network, format!("{url}: no network connection (this engine fetches nothing)"))
}

/// The file a `file:` URI or a plain path names (none for a URL of another scheme).
pub fn local_path(uri: &str) -> Option<std::path::PathBuf> {
    if let Some(rest) = uri.strip_prefix("file://") {
        let decoded = percent_decode(rest);
        let windows_drive = decoded.as_bytes().get(2) == Some(&b':') && decoded.starts_with('/');
        return Some(std::path::PathBuf::from(if cfg!(windows) && windows_drive {
            &decoded[1..]
        } else {
            &decoded[..]
        }));
    }
    if uri.contains("://") || uri.starts_with("data:") || uri.starts_with("blob:") {
        return None;
    }
    Some(std::path::PathBuf::from(uri))
}

/// Why a local file can't be played as it is opened, by ExoPlayer's mapping (its `FileDataSource`'s
/// `PlaybackException` codes, which Nucleus's Android engine classifies): missing or a folder
/// (`ERROR_CODE_IO_FILE_NOT_FOUND`) and not to be read by the app (`ERROR_CODE_IO_NO_PERMISSION`) are the source's
/// ([`SessionErrorKind::Source`](crate::engine::SessionErrorKind)); any other failure to open it
/// (`ERROR_CODE_IO_UNSPECIFIED`) is unknown. None: it opens.
pub fn local_file_error(path: &std::path::Path) -> Option<(crate::engine::SessionErrorKind, String)> {
    use crate::engine::SessionErrorKind;
    use std::io::ErrorKind;
    let shown = path.display();
    // (a folder opens on some systems and fails as it is read: ExoPlayer's RandomAccessFile refuses it as not found)
    if path.is_dir() {
        return Some((SessionErrorKind::Source, format!("{shown}: a folder, not a file")));
    }
    let e = std::fs::File::open(path).err()?;
    Some(match e.kind() {
        ErrorKind::NotFound => (SessionErrorKind::Source, format!("{shown}: no such file")),
        ErrorKind::PermissionDenied => (SessionErrorKind::Source, format!("{shown}: no permission to read it")),
        ErrorKind::IsADirectory => (SessionErrorKind::Source, format!("{shown}: a folder, not a file")),
        _ => (SessionErrorKind::Unknown, format!("{shown} can't be opened: {e}")),
    })
}

/// `%XX` escapes decoded (as UTF-8).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::engine::SessionErrorKind;

    /// A local file that doesn't open is classified as ExoPlayer's FileDataSource's codes are (Nucleus's mapping):
    /// missing and a folder (IO_FILE_NOT_FOUND), unreadable (IO_NO_PERMISSION): the source's; one that opens, none.
    #[test]
    fn a_local_file_that_doesnt_open_is_the_sources_error() {
        let dir = std::env::temp_dir().join(format!("kompoz-local-file-error-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("missing.mkv");
        let (kind, why) = local_file_error(&missing).expect("missing");
        assert_eq!(kind, SessionErrorKind::Source);
        assert!(why.contains("no such file") && why.contains("missing.mkv"), "{why}");
        let (kind, why) = local_file_error(&dir).expect("a folder");
        assert_eq!((kind, why.contains("a folder")), (SessionErrorKind::Source, true), "{why}");
        let file = dir.join("clip.mkv");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(local_file_error(&file), None);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
            // (root reads it anyway)
            if std::fs::File::open(&file).is_err() {
                let (kind, why) = local_file_error(&file).expect("refused");
                assert_eq!((kind, why.contains("no permission")), (SessionErrorKind::Source, true), "{why}");
            }
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A client answering each URL as its table says (an error: no connection).
    struct Answers;

    impl MediaHttp for Answers {
        fn get(
            &self,
            url: &str,
            _: &[(String, String)],
            _: Option<(u64, Option<u64>)>,
        ) -> Result<HttpResponse, String> {
            match url {
                "http://a.test/ok" => Ok(HttpResponse { status: 206, body: b"abc".to_vec(), ..Default::default() }),
                "http://a.test/gone" => Ok(HttpResponse { status: 404, ..Default::default() }),
                _ => Err("connection refused".into()),
            }
        }
    }

    /// An http(s) URL that can't be fetched is classified as ExoPlayer's HttpDataSource's codes are: no answer (no
    /// connection; no client at all, an engine with no network) the network's, a status that isn't 2xx
    /// (IO_BAD_HTTP_STATUS) the source's.
    #[test]
    fn an_http_url_that_cant_be_fetched_is_the_networks_or_the_sources_error() {
        assert!(is_http("http://a.test/x") && is_http("HTTPS://a.test/x"));
        assert!(!is_http("/tmp/x.mkv") && !is_http("file:///tmp/x.mkv") && !is_http("data:video/mp4;base64,"));
        let (kind, why) = get_media_by(None, "http://127.0.0.1:9/clip.mkv", &[], None).unwrap_err();
        assert_eq!(kind, SessionErrorKind::Network, "{why}");
        assert!(why.contains("127.0.0.1:9") && why.contains("no network"), "{why}");
        let get = |url| get_media_by(Some(Arc::new(Answers)), url, &[], Some((0, None)));
        assert_eq!(get("http://a.test/ok").unwrap().body, b"abc");
        let (kind, why) = get("http://a.test/refused").unwrap_err();
        assert_eq!((kind, why.contains("connection refused")), (SessionErrorKind::Network, true), "{why}");
        let (kind, why) = get("http://a.test/gone").unwrap_err();
        assert_eq!((kind, why.contains("HTTP 404")), (SessionErrorKind::Source, true), "{why}");
    }
}
