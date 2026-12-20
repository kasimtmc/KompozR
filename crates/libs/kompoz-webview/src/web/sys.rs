//! The page's calls of KompozR's WebView on the web, as imports of the web glue's module `kompoz` (their JavaScript is
//! webview.js beside this file, a part of the page's glue as the library is linked), each wrapped safely as the
//! core's are (kompoz-platform's web/sys.rs): strings go in as a pointer and a length, come back as the glue's
//! result.

#![allow(unsafe_code)]

use kompoz_web::take_string;

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_frame_new(id: u32) -> u32;
        pub(super) fn web_frame_drop(id: u32);
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_frame_set(
            id: u32,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            left: f64,
            top: f64,
            right: f64,
            bottom: f64,
            visible: u32,
        );
        pub(super) fn web_frame_load(id: u32, kind: u32, a: *const u8, a_length: usize, b: *const u8, b_length: usize);
        pub(super) fn web_frame_go(id: u32, what: u32);
        pub(super) fn web_frame_eval(id: u32, script: *const u8, length: usize, callback: u32);
        pub(super) fn web_frame_option(id: u32, name: *const u8, name_length: usize, value: *const u8, length: usize);
        pub(super) fn web_frame_state(id: u32) -> i32;
        pub(super) fn web_frame_scroll(id: u32) -> i32;
        pub(super) fn web_cookies() -> i32;
        pub(super) fn web_cookie_set(cookie: *const u8, length: usize);
    }
}

/// A WebView's `<iframe>` (id `id`), laid over the canvas, hidden until placed; false if the page has no room for it.
pub fn frame_new(id: u32) -> bool {
    // SAFETY: a number.
    unsafe { imports::web_frame_new(id) != 0 }
}

/// The iframe `id` gone.
pub fn frame_drop(id: u32) {
    // SAFETY: a number.
    unsafe { imports::web_frame_drop(id) }
}

/// Where the iframe `id` is (its top left and size, px of the canvas's) and the part of it shown (px from its top
/// left; none: hidden).
pub fn frame_set(id: u32, place: (f64, f64, f64, f64), visible: Option<(f64, f64, f64, f64)>) {
    let (x, y, w, h) = place;
    let (l, t, r, b) = visible.unwrap_or_default();
    // SAFETY: numbers.
    unsafe { imports::web_frame_set(id, x, y, w, h, l, t, r, b, visible.is_some() as u32) }
}

/// What the iframe `id` loads: `kind` 0 the URL `a`; 1 the HTML `a`, `b` its base URL, history URL and MIME type (a
/// line each, empty: none); 2 `b` (a form's body) posted to `a`; 3 the page's own navigation number `a`, let go; 4 the
/// saved history `a` ([`frame_state`]'s) restored, scrolled to `b` ("x,y").
pub fn frame_load(id: u32, kind: u32, a: &str, b: &str) {
    // SAFETY: a number, then each string's bytes at its pointer.
    unsafe { imports::web_frame_load(id, kind, a.as_ptr(), a.len(), b.as_ptr(), b.len()) }
}

/// The iframe `id` moved: 0 back, 1 forward, 2 reloaded, 3 stopped, 4 focused, 5 blurred.
pub fn frame_go(id: u32, what: u32) {
    // SAFETY: numbers.
    unsafe { imports::web_frame_go(id, what) }
}

/// `script` run in the iframe `id`'s page, its result recorded for `callback` (0: none).
pub fn frame_eval(id: u32, script: &str, callback: u32) {
    // SAFETY: numbers, and the script's bytes at its pointer.
    unsafe { imports::web_frame_eval(id, script.as_ptr(), script.len(), callback) }
}

/// The iframe `id`'s history as a saved state keeps it (JSON; empty: nothing shown yet).
pub fn frame_state(id: u32) -> String {
    // SAFETY: the import holds the text as the result and returns its length.
    take_string(unsafe { imports::web_frame_state(id) }).unwrap_or_default()
}

/// The iframe `id`'s page's scroll, px (another origin's page: none told, 0).
pub fn frame_scroll(id: u32) -> (i32, i32) {
    // SAFETY: the import holds the text as the result and returns its length.
    let text = take_string(unsafe { imports::web_frame_scroll(id) }).unwrap_or_default();
    let mut parts = text.split(',').map(|p| p.trim().parse().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// One of the iframe `id`'s scripts (`bridge`, `console`; empty: none) or its `settings`.
pub fn frame_option(id: u32, name: &str, value: &str) {
    // SAFETY: a number, then each string's bytes at its pointer.
    unsafe { imports::web_frame_option(id, name.as_ptr(), name.len(), value.as_ptr(), value.len()) }
}

/// The app's origin's cookies (`document.cookie`).
pub fn cookies() -> String {
    // SAFETY: the import holds the text as the result and returns its length.
    take_string(unsafe { imports::web_cookies() }).unwrap_or_default()
}

/// A cookie of the app's origin set (`document.cookie = …`: a Set-Cookie line).
pub fn cookie_set(cookie: &str) {
    // SAFETY: the line's bytes at its pointer.
    unsafe { imports::web_cookie_set(cookie.as_ptr(), cookie.len()) }
}
