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
}
