//! KompozR's core HTTP layer and WebSockets, over each platform's own client. A part of the core that only an app
//! that fetches has (kompoz-http, network images, the media libraries depend on it): an app that fetches nothing
//! builds none of it and ships none of it — neither its Rust nor, on Android, its Kotlin module.
//!
//! - [`http`]: the core HTTP layer (`http_execute`: any method, headers, a body sent and received as it goes,
//!   timeouts, cancel, redirects by KompozR's own rules, HTTPS only unless a request opts in) over the platform's own
//!   client — libcurl, WinHTTP, `NSURLSession`, Cronet's `HttpEngine` or HttpURLConnection —, and the image loader's
//!   client on it ([`http::platform_http_get`]: kompoz-platform-sys's `http_get`, given there as this library
//!   registers).
//! - `websocket` (feature `websocket`, kompoz-http's): the core's WebSockets (`ws_connect`: whole messages sent from
//!   any thread and received by a worker, pings, the close handshake, cancel) over the platform's own client —
//!   libcurl's WebSocket API, WinHTTP's, `NSURLSessionWebSocketTask` — and RFC 6455's framing and handshake of
//!   KompozR's own where there is none (libcurl's raw connection, Android's `SSLSocket`).
//! - `linux`: libcurl (`linux::curl`: HTTP and WebSockets), loaded at run time.
//! - `windows`: WinHTTP (its requests, `windows::http`, and its WebSockets).
//! - `macos`: `NSURLSession` (`macos::http`, and its WebSocket tasks).
//! - `android`: KompozHttp (`android::http`), a Kotlin class of this crate's Gradle module (`:kompoz-net`, package
//!   `dev.kompozr.net`), and KompozWebSocket (`android::websocket`), kompoz-net-websocket's module's
//!   (`:kompoz-net-websocket`, package `dev.kompozr.net.websocket`), which the `websocket` feature brings: an app that
//!   fetches without WebSockets ships neither its Rust nor its Kotlin.
//!
//! **A library of the registry.** It registers itself ([`kompoz_platform_sys::library!`]): as a platform registers
//! its libraries the image loader gets its client ([`install`]), and on Android KompozHttp's and KompozWebSocket's
//! methods are found in `JNI_OnLoad`. A crate that uses it is linked with it; one that only needs it there (network
//! images) anchors it (`kompoz_platform_sys::link_libraries!(kompoz_net)`).
//!
//! `unsafe` code is confined to the FFI modules (`linux::curl`'s `ffi`, `http` and `ws`, `windows::http`,
//! `windows::websocket`, `macos::http`, `macos::websocket`, `android::http`, `android::websocket`), each block with
//! a `// SAFETY:` comment; everything else is safe.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod http;
#[cfg(feature = "websocket")]
pub mod websocket;

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

/// The image loader's client given to the core (kompoz-platform-sys's `http_get`): this crate's
/// [`platform_http_get`](http::platform_http_get) where the platform has a client (none on the web: the browser
/// fetches its images). The registry's hook calls it as a platform registers its libraries; a program that fetches
/// before that (a test) calls it itself. Any thread, any number of times.
pub fn install() {
    #[cfg(any(target_os = "linux", windows, target_os = "macos", target_os = "android"))]
    kompoz_platform_sys::http::set_platform_http_client(http::platform_http_get);
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-net").on_register(install).on_jni_load(jni_load)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-net").on_register(install));
