//! The Kotlin front end's lexer and parser (what an editor's language server runs on every keystroke): any text,
//! valid or not, gives a syntax tree and diagnostics, never a panic.
#![no_main]

use kompoz_kotlin::{Diagnostics, Pos, lexer, parser};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some(text) = kompoz_fuzz::text(data) else { return };
    let mut diags = Diagnostics::default();
    let tokens = lexer::lex(text, Pos::start(1, 1), &mut diags);
    let _ = parser::parse(&tokens, &mut diags);
});
