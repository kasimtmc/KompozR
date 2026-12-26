//! The glue's Rust side (js/kompoz.js is its JavaScript side): the core imports every part shares.

#![allow(unsafe_code)]

use std::num::NonZeroU32;

#[link(wasm_import_module = "kompoz")]
unsafe extern "C" {
    fn handle_release(handle: u32);
    fn handle_clone(handle: u32) -> u32;
    fn result_take(into: *mut u8);
    fn result_drop();
    fn log_message(level: u32, message: *const u8, length: usize);
    fn clock_monotonic() -> f64;
    fn clock_unix() -> f64;
    fn page_query() -> i32;
    fn page_languages() -> i32;
    fn page_time_zone() -> i32;
    fn page_find(name: *const u8, length: usize) -> u32;
    fn exports_with_prefix(prefix: *const u8, length: usize) -> i32;
    fn page_blob_url(data: *const u8, length: usize, mime: *const u8, mime_length: usize) -> i32;
}

/// A JavaScript object of the glue's table that this value owns: dropped, the table lets go of it (the page's
/// garbage collector may then take it).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct JsObject(NonZeroU32);

impl JsObject {
    /// Owns the object of `handle` (0: none), as an import returned it.
    pub fn from_raw(handle: u32) -> Option<JsObject> {
        NonZeroU32::new(handle).map(JsObject)
    }

    /// Its handle, for an import's argument (still owned by this value).
    pub fn raw(&self) -> u32 {
        self.0.get()
    }

    /// Its handle, no longer owned by a value: whoever has it lets go of it ([`release`]).
    pub fn into_raw(self) -> u32 {
        let raw = self.0.get();
        std::mem::forget(self);
        raw
    }

    /// Another handle of the same object (each let go of on its own).
    pub fn share(&self) -> JsObject {
        JsObject::share_raw(self.raw()).expect("an owned handle's object")
    }

    /// A handle of our own of the object of a handle someone else owns (the platform's); none if there is none.
    pub fn share_raw(handle: u32) -> Option<JsObject> {
        if handle == 0 {
            return None;
        }
        // SAFETY: handle_clone only reads the table at the handle; it returns a new handle (0 if there is nothing
        // at it).
        JsObject::from_raw(unsafe { handle_clone(handle) })
    }
}

impl Clone for JsObject {
    fn clone(&self) -> JsObject {
        self.share()
    }
}

impl Drop for JsObject {
    fn drop(&mut self) {
        release(self.0.get());
    }
}

/// Lets go of a handle that no [`JsObject`] owns (0: nothing).
pub fn release(handle: u32) {
    if handle != 0 {
        // SAFETY: handle_release only removes the table's entry at the handle (none there: nothing).
        unsafe { handle_release(handle) }
    }
}

/// What an import held as the glue's result, `length` bytes as it returned (negative: it held none), copied out
/// (the glue then holds nothing).
pub fn take_result(length: i32) -> Option<Vec<u8>> {
    let length = usize::try_from(length).ok()?;
    let mut bytes = Vec::<u8>::with_capacity(length);
    // SAFETY: the glue holds exactly `length` bytes (the import that held them said so, and nothing has run in
    // between), which result_take copies into the `length` bytes of capacity at the pointer, then drops.
    unsafe {
        result_take(bytes.as_mut_ptr());
        bytes.set_len(length);
    }
    Some(bytes)
}

/// The same as a string (UTF-8; a malformed one: none).
pub fn take_string(length: i32) -> Option<String> {
    String::from_utf8(take_result(length)?).ok()
}

/// Lets go of what an import held as the result without reading it.
pub fn drop_result() {
    // SAFETY: result_drop only clears the glue's result.
    unsafe { result_drop() }
}

/// How a message is written to the console.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Info,
    Warning,
    Error,
}

/// A message to the page's console (`console.log`, `.warn`, `.error`; a page that listens to the glue's log, as the
/// test runner's, gets it too).
pub fn log(level: Level, message: &str) {
    let level = match level {
        Level::Info => 0,
        Level::Warning => 1,
        Level::Error => 2,
    };
    // SAFETY: the import reads `message.len()` bytes at its pointer, which are the string's.
    unsafe { log_message(level, message.as_ptr(), message.len()) }
}

/// An object the page made before the module started, by its name (`"gpu.device"`: the `GPUDevice` the loader asked
/// for), as a handle of its own; none if the page has none by that name.
pub fn page_object(name: &str) -> Option<JsObject> {
    // SAFETY: the import reads `name.len()` bytes at its pointer, which are the string's.
    JsObject::from_raw(unsafe { page_find(name.as_ptr(), name.len()) })
}

/// The addresses the module's exported globals whose names start with `prefix` hold, in the module's order of
/// exports (each a static's address in the memory, as rustc exports a `#[unsafe(export_name = …)]` static): what a
/// registry of statics gathered by name reads (kompoz-preview's previews on the web, which has no sections a module
/// can read). The page reads its own module's exports: no export is called.
pub fn exported_addresses(prefix: &str) -> Vec<u32> {
    // SAFETY: the import reads `prefix.len()` bytes at its pointer, which are the string's; it holds the addresses
    // (4 bytes each, little-endian) as the result and returns their length.
    let bytes = take_result(unsafe { exports_with_prefix(prefix.as_ptr(), prefix.len()) }).unwrap_or_default();
    bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
}

/// A `blob:` URL of these bytes (of type `mime`, empty: none), valid in the page for as long as it lives (never
/// revoked: the bytes the app embeds, which are its own for good): what the page loads where it wants a URL of the
/// app's own file (a `<video>`, an `<iframe>`, a fetch). None where the page can't make one.
pub fn blob_url(data: &[u8], mime: &str) -> Option<String> {
    // SAFETY: the import copies the slice's range and reads the string's bytes, then holds the URL as the result
    // and returns its length.
    take_string(unsafe { page_blob_url(data.as_ptr(), data.len(), mime.as_ptr(), mime.len()) })
}

/// Now on the page's monotonic clock (`performance.now()`), in ns: the clock its events' times are on.
pub fn now_nanos() -> i64 {
    (monotonic_millis() * 1e6) as i64
}

fn monotonic_millis() -> f64 {
    // SAFETY: no arguments; performance.now().
    unsafe { clock_monotonic() }
}

fn unix_millis() -> f64 {
    // SAFETY: no arguments; Date.now().
    unsafe { clock_unix() }
}

/// The page's query string's variables (`?A=1&B=x%20y`: decoded as `URLSearchParams` does).
pub fn query_variables() -> Vec<(String, String)> {
    // SAFETY: the import holds the variables (`name=value` lines, decoded) as the result and returns their length.
    let text = take_string(unsafe { page_query() }).unwrap_or_default();
    text.lines().filter_map(|line| line.split_once('=')).map(|(n, v)| (n.to_string(), v.to_string())).collect()
}

/// The browser's languages read again as the system's ([`browser_languages`](crate::browser_languages): its own
/// first, then `navigator.languages`): when the glue starts, and when the page says they changed (its
/// `languagechange`).
pub fn read_languages() {
    // SAFETY: the import holds its answer (lines: the browser's own language, then the user's list) as the result
    // and returns its length.
    let text = take_string(unsafe { page_languages() }).unwrap_or_default();
    let mut lines = text.lines();
    let own = lines.next().unwrap_or("");
    let preferred: Vec<&str> = lines.collect();
    let languages = crate::browser_languages(own, &preferred);
    if !languages.is_empty() {
        kompoz_runtime::environment::set_system_languages(Some(languages));
    }
}

/// The page's time zone read again as the system's (`Intl.DateTimeFormat().resolvedOptions().timeZone`), told
/// only if it is another than last read: when the glue starts, and as the page comes back or the languages change
/// (a browser has no event for its zone: a laptop carried to another one finds it then).
pub fn read_time_zone() {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    // SAFETY: the import holds its answer (a zone's id) as the result and returns its length.
    let Some(zone) = take_string(unsafe { page_time_zone() }).filter(|z| !z.is_empty()) else { return };
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != zone {
        *last = zone.clone();
        kompoz_runtime::environment::set_system_time_zone(Some(zone));
    }
}

/// Starts the glue's part of the runtime (once; later calls do nothing): the page's clocks, what reads the
/// registries gathered by name (`kompoz_runtime::linked`), its query string as the environment, the browser's
/// languages and time zone, the embedded time zone database, and a panic hook writing panics to the console (the
/// web's std writes nowhere). The web platform calls it first thing; so do the tests run in a browser.
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        kompoz_runtime::clock::set_source(kompoz_runtime::clock::ClockSource { monotonic_millis, unix_millis });
        kompoz_runtime::environment::set_vars(query_variables());
        // (the registries gathered by name: kompoz_runtime::linked)
        kompoz_runtime::linked::set_export_reader(exported_addresses);
        read_languages();
        read_time_zone();
        // The zones' rules: the bundle embedded (the web has no zoneinfo files).
        static TZDATA: &[u8] = include_bytes!("../tzdata/tzdata");
        kompoz_runtime::environment::set_time_zone_database(Some(Box::new(|id: &str| {
            crate::zone_in(TZDATA, id).map(std::borrow::Cow::Borrowed)
        })));
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log(Level::Error, &info.to_string());
            previous(info);
        }));
    });
}
