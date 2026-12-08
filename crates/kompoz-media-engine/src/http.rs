//! The HTTP client the media modules fetch with where the platform's engine doesn't fetch itself: manifests and
//! segments for offline downloads, the bridge's segments, an adaptive stream's manifest read for its variants. The
//! platform's own (libcurl on Linux, WinHTTP on Windows, `NSURLSession` on macOS), set as it starts; request headers
//! and a byte range on each request, the whole body of each answer (large files are fetched by ranges).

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
