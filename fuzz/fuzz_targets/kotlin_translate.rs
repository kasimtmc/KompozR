//! The whole Kotlin translation (`kompoz!`, `kompoz_file!`, the language server's): lexed, parsed, generated into
//! Rust; any text gives Rust and diagnostics, never a panic.
#![no_main]

use kompoz_kotlin::{OneSpan, Options, Pos, translate};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some(text) = kompoz_fuzz::text(data) else { return };
    // (The analysis too: what the language server asks for.)
    let opts = Options { analyze: data.first().is_some_and(|b| b & 1 == 1), ..Options::default() };
    let _ = translate(text, Pos::start(1, 1), &OneSpan::default(), &opts);
});
