//! What the macOS platform and the KompozR libraries' macOS backends share: the system's C functions below AppKit
//! ([`sys`]: the unified log, the display kept awake, quit signals, the main run loop of a program without an AppKit
//! loop) and the catch of Objective-C exceptions before they reach Rust ([`exception`]). (The core HTTP layer's
//! client, `NSURLSession`, is kompoz-net's.)

pub mod exception;
pub mod sys;
