//! The page's calls of the browser's picture-in-picture window (Document Picture-in-Picture), as imports of the web
//! glue's module `kompoz` (their JavaScript is pip.js beside this file, a part of the page's glue as the library is
//! linked): the core's `DocumentPip`.

#![allow(unsafe_code)]

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_pip_enter(width: f64, height: f64) -> u32;
        pub(super) fn web_pip_leave();
        pub(super) fn web_pip_auto(width: f64, height: f64);
        pub(super) fn web_pip_supported() -> u32;
    }
}

/// The app into the browser's picture-in-picture window (Document Picture-in-Picture), `width` × `height`
/// CSS pixels (again while in it: that size): false if the browser has none.
pub(crate) fn enter(width: f64, height: f64) -> bool {
    // SAFETY: numbers.
    unsafe { imports::web_pip_enter(width, height) != 0 }
}

/// Out of the picture-in-picture window.
pub(crate) fn leave() {
    // SAFETY: no arguments.
    unsafe { imports::web_pip_leave() }
}

/// The browser's own entering of picture-in-picture (the media session's) at that size; 0 by 0: none.
pub(crate) fn auto(width: f64, height: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_pip_auto(width, height) }
}

/// Whether the browser has Document Picture-in-Picture.
pub(crate) fn supported() -> bool {
    // SAFETY: no arguments.
    unsafe { imports::web_pip_supported() != 0 }
}

/// The core's hook of them.
pub(crate) fn document() -> kompoz_platform::DocumentPip {
    kompoz_platform::DocumentPip { supported, enter, leave, auto }
}
