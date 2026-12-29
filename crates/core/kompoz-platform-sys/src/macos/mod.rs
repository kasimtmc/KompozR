//! What the macOS platform and the KompozR libraries' macOS backends share: the system's C functions below AppKit
//! ([`sys`]: the unified log, the display kept awake, quit signals, the main run loop of a program without an AppKit
//! loop), the catch of Objective-C exceptions before they reach Rust ([`exception`]) and the core HTTP layer's client,
//! `NSURLSession` ([`http`]), with its WebSocket tasks (`websocket`).

pub mod exception;
pub mod http;
pub mod sys;
#[cfg(feature = "websocket")]
pub(crate) mod websocket;
