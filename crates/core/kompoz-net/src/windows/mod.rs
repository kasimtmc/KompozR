//! The core HTTP layer's client on Windows: WinHTTP ([`http`]) and its WebSockets (`websocket`).

pub mod http;
#[cfg(feature = "websocket")]
pub(crate) mod websocket;
