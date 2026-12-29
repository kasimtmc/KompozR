//! libcurl on Linux, loaded at run time (where it isn't installed, requests fail with
//! [`NoClient`](crate::http::HttpError::NoClient)): the core HTTP layer's client there ([`http`]: one easy transfer
//! per hop). Its FFI — the library's table, the options' numbers, the easy handle — is the `ffi` module's (W1's
//! WebSockets add theirs beside it).

mod ffi;
mod http;

pub(crate) use http::execute;

/// Whether libcurl can be had (why not if not): loaded (and initialized) once, when first asked or used.
pub fn load() -> Result<(), String> {
    ffi::lib().map(|_| ())
}

/// What libcurl here can do (loaded first): its version, HTTP/2 and HTTP/3 where it was built with them.
pub fn features() -> crate::http::HttpFeatures {
    use crate::http::{HttpClientKind, HttpFeatures};
    match ffi::lib() {
        Ok(lib) => HttpFeatures {
            client: HttpClientKind::Curl,
            version: Some(lib.version.clone()).filter(|v| !v.is_empty()),
            patch: true,
            http2: lib.http2,
            http3: lib.http3,
            unavailable: None,
        },
        Err(why) => HttpFeatures::none(format!("libcurl can't be loaded ({why})")),
    }
}
