//! KompozR's language server, `kompoz-lsp`: one server for a crate's Rust and its Kotlin syntax (`kompoz! { … }`
//! blocks in `.rs` files, `.kr` files read by `kompoz_file!`), rust-analyzer behind it for the Rust. And for its
//! `Cargo.toml`: whether its KompozR libraries go with its core.
//!
//! - [`server`]: the editor on stdin/stdout, the toolchain's rust-analyzer as a child (started when first needed,
//!   once) for everything outside the Kotlin; inside it, the server's own answers.
//! - [`kotlin`]: those answers, from kompoz-kotlin's translation of each Kotlin region with the analysis on
//!   ([`kompoz_kotlin::analysis`]) and the crate's module table ([`workspace`]): diagnostics, semantic tokens
//!   ([`tokens`]), completion, hover, definition (an API item's through rust-analyzer's workspace symbols),
//!   highlights, document symbols. No Kotlin formatter: formatting there is refused.
//! - [`doc`], [`text`]: open documents, their Kotlin regions and positions (LSP's UTF-16, rustc's view of the text
//!   the Kotlin's offsets are into).
//! - [`bridge`]: the seam for a second source of facts about the Kotlin; [`shadow`]: the one there is, the
//!   shadow-project bridge (rustc's errors on the Kotlin's lines, rust-analyzer's hover of the Rust it becomes).
//! - [`json`], [`rpc`]: JSON and LSP's framing, the server's own.
//! - [`process`]: the server's rust-analyzers, stopped together at `exit` with one deadline (killed after it).
//! - [`kate`]: `kompoz-lsp --kate`, Kate's highlighting definition, its LSP client's settings and its preview command.
//! - [`names`]: KompozR's own names (`dev.kompozr.*` packages, `@Kompozable`): imports added by completion, import
//!   lines completed, the generator's suggestions for Compose's names as quick fixes.
//! - [`preview`]: the editor's preview pane: a saved source's previews drawn into PNGs (`kompoz/previews`).
//! - [`rank`]: the Kotlin's completion ranked: prefix and hump matches, composables where they can be called, the
//!   libraries the package depends on first.
//! - [`signature`]: the API's items as Kotlin declares them (Kotlin's types and defaults), signature help.
//! - [`skeleton`]: the call a completion of a callable writes (`LazyColumn { … }`, `Text(text = …)`), as a snippet
//!   or as plain text.
//! - [`manifest`], [`compat`]: a `Cargo.toml`'s dependencies where they are written, and their compatibility with
//!   the app's core: KompozR's own rule (`kompoz doctor`'s, [`kompoz_api_index::compat::graph`]) as warnings on the
//!   dependency lines, its suggestions as quick fixes.
//! - [`check`]: `kompoz-lsp --check` (`kompoz check`): a package's `cargo check` with rustc's errors and warnings
//!   on the Kotlin's lines, through its shadow project.

pub mod bridge;
pub mod check;
pub mod compat;
pub mod doc;
pub mod json;
pub mod kate;
pub mod kotlin;
pub mod library;
/// A `Cargo.toml`'s dependencies as written: the API index's reader, which the `kompoz` tool edits a manifest by too.
pub use kompoz_api_index::dependencies as manifest;
pub mod names;
pub mod preview;
pub mod process;
pub mod rank;
pub mod rpc;
pub mod server;
pub mod shadow;
pub mod signature;
pub mod skeleton;
pub mod text;
pub mod tokens;
pub mod workspace;
