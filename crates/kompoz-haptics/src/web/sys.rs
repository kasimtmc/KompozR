//! The page's calls of the haptics engine on the web (the Vibration API), as imports of the web glue's module `kompoz`
//! (their JavaScript is haptics.js beside this file, a part of the page's glue as the library is linked).

#![allow(unsafe_code)]

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_can_vibrate() -> u32;
        pub(super) fn web_vibrate_pattern(numbers: *const u8, length: usize) -> u32;
    }
}

/// Whether the browser vibrates and the device is one held in the hand (its main pointer a finger: a computer's
/// browser has the function too, and no motor).
pub fn can_vibrate() -> bool {
    // SAFETY: no arguments.
    unsafe { imports::web_can_vibrate() != 0 }
}

/// Vibrates on, off, on, … for these milliseconds, in place of what vibrates (none: that stops); whether the browser
/// took it (it doesn't before the user touched the page).
pub fn vibrate_pattern(numbers: &[i32]) -> bool {
    let text = numbers.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    // SAFETY: the import reads `text.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_vibrate_pattern(text.as_ptr(), text.len()) != 0 }
}
