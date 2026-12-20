//! The app's HTTP client: what fetches an http(s) URL's body — the image loader's (kompoz-platform's), a media
//! player's side files, a library's downloads — through the platform's own client: libcurl on Linux (loaded at run
//! time: [`linux::curl`](crate::linux::curl)), WinHTTP on Windows (`windows::http`), Java's HttpURLConnection on
//! Android (`android::content`); none elsewhere until one is set ([`set_http_client`]). Whether the app is quitting
//! ([`stopping`]), what a long download checks to stop early.

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// What fetches an http(s) URL's body (none if it failed): the platform's HTTP client.
pub type HttpGet = fn(&str) -> Option<Vec<u8>>;

/// The platform's own HTTP client, used until [`set_http_client`] says otherwise: libcurl on Linux (the headless
/// platform's too), loaded when a URL is first fetched; WinHTTP on Windows; Java's HttpURLConnection on Android.
#[cfg(target_os = "linux")]
const PLATFORM_HTTP: Option<HttpGet> = Some(crate::linux::curl::http_get);
#[cfg(windows)]
const PLATFORM_HTTP: Option<HttpGet> = Some(crate::windows::http::http_get);
#[cfg(target_os = "android")]
const PLATFORM_HTTP: Option<HttpGet> = Some(crate::android::content::http_get);
#[cfg(not(any(target_os = "linux", windows, target_os = "android")))]
const PLATFORM_HTTP: Option<HttpGet> = None;

static HTTP: RwLock<Option<HttpGet>> = RwLock::new(PLATFORM_HTTP);
static STOPPING: AtomicBool = AtomicBool::new(false);

/// The HTTP client from now on (the platform's own until then: Linux's libcurl); none: no URL is fetched.
pub fn set_http_client(get: Option<HttpGet>) {
    *HTTP.write().unwrap_or_else(|e| e.into_inner()) = get;
}

/// The app's HTTP client (none: there is none in this build, or it was taken away).
pub fn http_client() -> Option<HttpGet> {
    *HTTP.read().unwrap_or_else(|e| e.into_inner())
}

/// An http(s) URL's body through the app's HTTP client (none: it failed, or there is no client). Any thread.
pub fn http_get(url: &str) -> Option<Vec<u8>> {
    http_client().and_then(|get| get(url))
}

/// Whether the app is quitting (what a long download checks to stop early).
pub fn stopping() -> bool {
    STOPPING.load(Ordering::Relaxed)
}

/// Whether the app is quitting from now on ([`stopping`]): the platform says so at exit (and not as an app starts
/// again in the process).
pub fn set_stopping(stopping: bool) {
    STOPPING.store(stopping, Ordering::Relaxed);
}
