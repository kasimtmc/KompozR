//! KompozR's text viewer, a KompozR library (stage 20): huge text and code files shown as they are read — never all
//! of a file in memory, never all of it in one string — with their lines' numbers, simple syntax highlighting, search
//! and selection, in a monospace font:
//!
//! ```text
//! val state = rememberTextViewerState("/var/log/syslog")
//! Column {
//!     TextField(query, onValueChange = { query = it; state.search(it, ignoreCase = true) })
//!     Text("${state.matchCount()} matches · ${state.lineCount()} lines")
//!     TextViewer(state, modifier = Modifier.fillMaxSize())
//! }
//! ```
//!
//! **The document** ([`TextDocument`]): a file (or bytes in memory, or an app's own [`TextDocumentSource`]) whose rows are
//! found once, a piece at a time off the UI thread, a checkpoint kept every [`ROWS_PER_BLOCK`] rows (8 bytes per 64
//! rows: a file of a hundred million lines in a dozen megabytes); a row is read with its block when it is shown, the
//! blocks read last kept. A line longer than [`MAX_ROW_BYTES`] goes on in the rows after it (a minified file's one
//! line of megabytes is shown and searched a row at a time). Bytes that aren't UTF-8 show as U+FFFD; tabs as spaces
//! to the next stop ([`TAB_WIDTH`]); `\r\n` line ends as `\n`'s; a UTF-8 byte order mark is left out.
//!
//! **The viewer** ([`TextViewer`], [`TextViewerState`]): a lazy list of the rows found so far (a big file's shown as
//! its rows are found), the line numbers in a gutter that stays as the rows scroll sideways (or wrapped:
//! `softWrap`), a `SelectionContainer` over them (the rows in view selected and copied; [`TextViewerState::text`]
//! any rows'), a scrollbar. Its search ([`TextViewerState::search`]) runs a piece at a time off the UI thread, its
//! matches marked as they come, [`next_match`](TextViewerState::next_match) /
//! [`previous_match`](TextViewerState::previous_match) scrolling to them.
//!
//! **Highlighting** ([`SyntaxLanguage`]): a language's keywords, types, comments, strings, numbers and annotations
//! ([`TokenClass`]), found row by row with what is open at a row's end (a block comment, a string over lines)
//! carried on; the built-in languages (Rust, Kotlin, Java, C, C++, C#, JavaScript, TypeScript, Python, Go, Swift,
//! Dart, shell, Ruby, PHP, Lua, SQL, JSON, YAML, TOML, XML/HTML, CSS, Makefiles) by a file's name or its first line,
//! or an app's own (`SyntaxLanguage.new("Zig").keywords(…).lineComment("//")`). Highlighting starts from a block whose
//! opening state is known, else from [`HIGHLIGHT_LOOKBACK_BLOCKS`] blocks back (a jump to a file's end doesn't read
//! all of it first).

#![deny(unsafe_code)]
#![allow(non_snake_case)]

mod document;
mod syntax;
mod viewer;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

pub use document::{
    BLOCK_CACHE, INDEX_STEP, MAX_ROW_BYTES, ROWS_PER_BLOCK, TAB_WIDTH, TextDocument, TextDocumentSource, TextMatch,
    TextRow, find_in_row, search_rows,
};
pub use syntax::{HighlightState, StringRule, SyntaxLanguage, Token, TokenClass};
pub use viewer::{
    MAX_MATCHES, TextViewer, TextViewerColors, TextViewerDefaults, TextViewerState, remember_text_viewer_state,
    remember_text_viewer_state_of,
};

/// How many blocks back highlighting starts where what is open before a block isn't known yet.
pub const HIGHLIGHT_LOOKBACK_BLOCKS: u64 = 16;

#[cfg(test)]
mod tests;
