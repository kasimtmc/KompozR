//! The image loader's HTTP client: what fetches an http(s) URL's body for kompoz-platform's image loader (and the
//! media players' side files), and whether the app is quitting ([`stopping`]), what a long download checks to stop
//! early.
//!
//! The client itself isn't here: it is the core HTTP layer's (kompoz-net's `platform_http_get`: libcurl, WinHTTP,
//! `NSURLSession`, Cronet's `HttpEngine` or HttpURLConnection), which an app has only when it added something that
//! fetches (network images, kompoz-http, the media libraries…): kompoz-net gives it here as it registers
//! ([`set_platform_http_client`]). An app without it fetches no URL (the image loader says so), and builds and ships
//! none of the HTTP layer. An app's own client ([`set_http_client`]) stands over the platform's either way.

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// What fetches an http(s) URL's body (none if it failed): the image loader's client.
pub type HttpGet = fn(&str) -> Option<Vec<u8>>;

/// The platform's client (kompoz-net's, as it registers) and the app's choice over it (none: not chosen).
struct Clients {
    platform: Option<HttpGet>,
    chosen: Option<Option<HttpGet>>,
}

static CLIENTS: RwLock<Clients> = RwLock::new(Clients { platform: None, chosen: None });
static STOPPING: AtomicBool = AtomicBool::new(false);

/// The platform's own client: kompoz-net's, given as it registers (the image loader's until the app chooses another
/// with [`set_http_client`]).
pub fn set_platform_http_client(get: HttpGet) {
    CLIENTS.write().unwrap_or_else(|e| e.into_inner()).platform = Some(get);
}

/// The image loader's HTTP client from now on (the platform's own until then, where the app has one); none: no URL
/// is fetched.
pub fn set_http_client(get: Option<HttpGet>) {
    CLIENTS.write().unwrap_or_else(|e| e.into_inner()).chosen = Some(get);
}

/// The image loader's HTTP client: the app's, else the platform's (none: there is none in this build — no
/// kompoz-net —, or it was taken away).
pub fn http_client() -> Option<HttpGet> {
    let clients = CLIENTS.read().unwrap_or_else(|e| e.into_inner());
    clients.chosen.unwrap_or(clients.platform)
}

/// An http(s) URL's body through the image loader's HTTP client (none: it failed, or there is no client). Any thread.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn one(_: &str) -> Option<Vec<u8>> {
        Some(vec![1])
    }

    fn two(_: &str) -> Option<Vec<u8>> {
        Some(vec![2])
    }

    #[test]
    fn the_apps_client_stands_over_the_platforms() {
        // (one test: the clients are the process's)
        assert!(http_client().is_none(), "no platform client until kompoz-net gives one");
        assert_eq!(http_get("https://example.com/"), None);
        set_platform_http_client(one);
        assert_eq!(http_get("https://example.com/"), Some(vec![1]));
        set_http_client(Some(two));
        assert_eq!(http_get("https://example.com/"), Some(vec![2]));
        set_http_client(None);
        assert_eq!(http_get("https://example.com/"), None, "taken away");
        set_platform_http_client(one);
        assert_eq!(http_get("https://example.com/"), None, "the app's choice stays");
    }
}
