//! The Kotlin half of KompozR's core WebSockets on Android: KompozWebSocket (an `SSLSocket` to the host, through the
//! system's proxy, TLS by the system), the class of this crate's Gradle module (`:kompoz-net-websocket`, package
//! `dev.kompozr.net.websocket`). The crate has no Rust: it is there for its module, which an app's Android build
//! includes where the crate is in its graph — kompoz-net brings it on Android with its `websocket` feature
//! (kompoz-http's WebSockets), so that an app that fetches without WebSockets ships none of it. The Rust side,
//! `kompoz_net::android::websocket`, is kompoz-net's.
