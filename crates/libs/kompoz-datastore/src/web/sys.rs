//! The page's storage calls of the stores on the web (localStorage), as imports of the web glue's module `kompoz`
//! (their JavaScript is datastore.js beside this file, a part of the page's glue as the library is linked).

#![allow(unsafe_code)]

use crate::DataStoreError;

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_datastore_get(key: *const u8, length: usize) -> i32;
        pub(super) fn web_datastore_set(key: *const u8, key_length: usize, data: *const u8, length: usize) -> u32;
    }
}

/// The bytes kept under `key`; none if none are.
pub(crate) fn get(key: &str) -> Result<Option<Vec<u8>>, DataStoreError> {
    // SAFETY: the import reads `key.len()` bytes at its pointer, which are the string's, and holds what it gives as
    // the glue's result (its length; negative: nothing held).
    let length = unsafe { imports::web_datastore_get(key.as_ptr(), key.len()) };
    if length == -2 {
        return Err(DataStoreError::Io {
            message: format!("{key}: the page's localStorage can't be read"),
            kind: std::io::ErrorKind::PermissionDenied,
        });
    }
    Ok(kompoz_web::take_result(length))
}

/// `data` kept under `key`.
pub(crate) fn set(key: &str, data: &[u8]) -> Result<(), DataStoreError> {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    let kept = unsafe { imports::web_datastore_set(key.as_ptr(), key.len(), data.as_ptr(), data.len()) };
    if kept == 0 {
        return Err(DataStoreError::Io {
            message: format!("{key}: the page's localStorage is full or can't be written"),
            kind: std::io::ErrorKind::Other,
        });
    }
    Ok(())
}
