//! A KompozR library for kompoz-platform-sys's tests: registered by being linked (`library!`), its hooks recording
//! what they were called with — into a log the tests' own libraries record into too ([`record`]), so their order
//! shows — and saying it into the app's log (`kompoz_platform_sys::system::log`), for a program that uses nothing
//! of this crate but anchors it (`link_libraries!`).

use kompoz_platform_sys::library::{Library, Start, Stop};
use std::sync::Mutex;

/// What the hooks were called with, in order: `<library>: <hook> [<platform>]`.
static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A hook's call into the log.
pub fn record(line: String) {
    CALLS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
}

/// A call of this library's hooks: recorded, and said in the app's log.
fn called(line: String) {
    kompoz_platform_sys::system::log(&line);
    record(line);
}

fn register() {
    called(format!("{NAME}: register"));
}

fn start(start: &Start) {
    called(format!("{NAME}: start {:?}", start.platform));
}

fn stop(stop: &Stop) {
    called(format!("{NAME}: stop {:?}", stop.platform));
}

/// The library's name.
pub const NAME: &str = "kompoz-platform-sys-fixture";

kompoz_platform_sys::library!(Library::new(NAME).on_register(register).on_start(start).on_stop(stop));

/// The hooks' calls so far, taken.
pub fn take_calls() -> Vec<String> {
    std::mem::take(&mut *CALLS.lock().unwrap_or_else(|e| e.into_inner()))
}
