//! The core HTTP layer's client on macOS: `NSURLSession` ([`http`]), with its WebSocket tasks (`websocket`).

pub mod http;
#[cfg(feature = "websocket")]
pub(crate) mod websocket;
