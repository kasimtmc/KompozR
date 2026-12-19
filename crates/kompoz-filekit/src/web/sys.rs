//! The page's calls of FileKit on the web, as imports of the web glue's module `kompoz` (their JavaScript is
//! filekit.js beside this file, a part of the page's glue as the library is linked), each wrapped safely as the
//! core's are (kompoz-platform's web/sys.rs): strings and bytes go in as a pointer and a length.

#![allow(unsafe_code)]

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_file_pick(
            id: u32,
            kind: u32,
            accept: *const u8,
            accept_length: usize,
            multiple: u32,
            name: *const u8,
            name_length: usize,
        );
        pub(super) fn web_file_write(key: *const u8, key_length: usize, data: *const u8, length: usize);
        pub(super) fn web_file_folder(key: *const u8, key_length: usize, remove: u32);
    }
}

/// The browser's file dialog `id` (`kind` 0 files to open, 1 a folder, 2 where to save; `accept` its input's:
/// `.txt,.md`, `image/*`; `name` a save's): its answer comes as a `filepick` record.
pub fn file_pick(id: u32, kind: u32, accept: &str, multiple: bool, name: &str) {
    // SAFETY: numbers, then each string's bytes at its pointer.
    unsafe {
        imports::web_file_pick(id, kind, accept.as_ptr(), accept.len(), multiple as u32, name.as_ptr(), name.len())
    }
}

/// What the app wrote to a picked file (`key`: `<id>/<path>`): the user's file written through its handle, or
/// downloaded under its name.
pub fn file_write(key: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_file_write(key.as_ptr(), key.len(), data.as_ptr(), data.len()) }
}

/// A folder made in a picked folder (`remove`: an entry of one removed), through its handle where there is one.
pub fn file_folder(key: &str, remove: bool) {
    // SAFETY: the string's bytes at its pointer, then a number.
    unsafe { imports::web_file_folder(key.as_ptr(), key.len(), remove as u32) }
}
