//! The core HTTP layer's client on Android, KompozHttp ([`http`]: Cronet's `HttpEngine` or HttpURLConnection), a
//! Kotlin class of this crate's Gradle module (`:kompoz-net`), and the WebSockets' connection, KompozWebSocket
//! (`websocket`: an `SSLSocket`), kompoz-net-websocket's module's (`:kompoz-net-websocket`, with the `websocket`
//! feature): found as the library loads ([`load`]).

pub mod http;
#[cfg(feature = "websocket")]
pub mod websocket;

/// KompozHttp's methods found, and KompozWebSocket's (this library's JNI hook, in the platform's `JNI_OnLoad`).
pub(crate) fn load(env: &kompoz_platform_sys::android::jni::Env<'_>) {
    http::load(env);
    #[cfg(feature = "websocket")]
    websocket::load(env);
}
