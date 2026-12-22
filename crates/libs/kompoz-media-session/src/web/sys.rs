//! The page's calls of the media session on the web (navigator.mediaSession), as imports of the web glue's module
//! `kompoz` (their JavaScript is session.js beside this file, a part of the page's glue as the library is linked).

#![allow(unsafe_code)]

use kompoz_web::take_string;

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_session_show(
            title: *const u8,
            title_length: usize,
            artist: *const u8,
            artist_length: usize,
            artwork: *const u8,
            artwork_length: usize,
            playing: u32,
            position: f64,
            duration: f64,
        );
        pub(super) fn web_session_listen();
        pub(super) fn web_session_clear();
        pub(super) fn web_session_state() -> i32;
        pub(super) fn web_session_act(action: *const u8, length: usize, value: f64) -> u32;
    }
}

// ---- The media session (navigator.mediaSession) ---------------------------------------------------------------------

/// What the browser's media controls show: the item (its title, artist, artwork URL; empty: none), whether it plays,
/// where it stands of how long (seconds; a duration of 0: unknown).
pub fn session_show(title: &str, artist: &str, artwork: &str, playing: bool, position: f64, duration: f64) {
    // SAFETY: the import reads the strings' bytes at their pointers.
    unsafe {
        imports::web_session_show(
            title.as_ptr(),
            title.len(),
            artist.as_ptr(),
            artist.len(),
            artwork.as_ptr(),
            artwork.len(),
            playing as u32,
            position,
            duration,
        )
    }
}

/// The browser's media controls' actions told from now on (`mediasession` records).
pub fn session_listen() {
    // SAFETY: a plain call.
    unsafe { imports::web_session_listen() }
}

/// What the browser's controls show now: title, artist, artwork, playback state, position and duration (-1: no
/// position state), tab-separated; empty without `navigator.mediaSession`.
pub fn session_state() -> String {
    // SAFETY: the import holds the string as the result and returns its length.
    take_string(unsafe { imports::web_session_state() }).unwrap_or_default()
}

/// The handler of `action` called as the browser calls it (`value`: its seek time or offset, seconds); whether
/// there was one.
pub fn session_act(action: &str, value: f64) -> bool {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_session_act(action.as_ptr(), action.len(), value) != 0 }
}

/// The session cleared: nothing shown, no action handled.
pub fn session_clear() {
    // SAFETY: a plain call.
    unsafe { imports::web_session_clear() }
}
