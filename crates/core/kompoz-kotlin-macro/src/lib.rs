//! KompozR's Kotlin syntax in Rust sources: `kompoz! { … }` (Kotlin declarations in place) and
//! `kompoz_file!("ui.kr")` (a `.kr` file's), translated by kompoz-kotlin into the Rust `#[kompozable]` processes.
//!
//! ```ignore
//! kompoz! {
//!     @Kompozable
//!     fun Greeting() {}
//! }
//! kompoz_file!("src/screens.kr");
//! ```
//!
//! `kompoz!` takes its text from the tokens' source text (see `text`): positions are the Rust file's own lines and
//! columns, every generated token carries the span of the Kotlin token it comes from. Rust's lexer reads the input
//! first, so Kotlin it rejects can't be written here (backtick names, the escapes `\$`, `\b` and four-digit `\u`:
//! write `${'$'}`, `\u{8}`, `\u{41}`; raw strings with backslashes; a name right before a quote, `else"y"`) — rustc
//! reports it, and so does the macro (`rejected`), saying what to write instead; `kompoz_file!` has no such limits.
//! `kompoz_file!` reads the file relative to the crate's directory (`CARGO_MANIFEST_DIR`), rebuilds when it changes
//! (an `include_bytes!` of it: stable proc macros have no tracked paths) and has rustc read the file's mirror (see
//! `file`), so that its tokens have spans of their own too: rustc's errors in the Rust it becomes (a type mismatch)
//! are at the file's line and column, in the mirror under the target directory, and the front end's own name the
//! file's `file:line:column` in their message besides. The calls that keep something in the composition get their
//! identity from a key of their Kotlin line and column (`Options::keyed_calls`). Without a mirror (rust-analyzer's
//! proc-macro server, a file the front end's lexer refuses) every token has the call's span.

use kompoz_kotlin::{Diagnostic, Options, Severity, SpanMap, TextSource};
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Ts;
use quote::{format_ident, quote, quote_spanned};

mod file;
mod paths;
mod rejected;
mod text;

/// Kotlin declarations, translated in place.
#[proc_macro]
pub fn kompoz(input: TokenStream) -> TokenStream {
    let acquired = text::acquire(input);
    let opts = Options {
        paths: paths::resolve(),
        text: acquired.source,
        keyed_calls: false,
        module: module_table(),
        call_file: call_file(),
        call_line: Some(proc_macro::Span::call_site().line() as u32),
        analyze: false,
    };
    let t = kompoz_kotlin::translate(&acquired.text, acquired.base, &acquired.spans, &opts);
    let mut out = t.tokens;
    out.extend(report(&acquired.rejected, &acquired.spans, None));
    out.extend(report(&t.diagnostics, &acquired.spans, None));
    out.into()
}

/// A `.kr` file's declarations (a path relative to the crate's directory), translated in place.
#[proc_macro]
pub fn kompoz_file(input: TokenStream) -> TokenStream {
    file::file(input)
}

/// What `kompoz_file!` has rustc read a `.kr` file as (its mirror: see `file`); not to be called.
#[doc(hidden)]
#[proc_macro]
pub fn __kompoz_kr(input: TokenStream) -> TokenStream {
    file::mirrored(input)
}

/// What `kompoz!` reads its input as, for tests of the text acquisition: `(text, base line, rebuilt)`, the text's
/// first character at the base line's column 1, `rebuilt` when it came from the tokens rather than the source.
#[doc(hidden)]
#[proc_macro]
pub fn __kompoz_text(input: TokenStream) -> TokenStream {
    let a = text::acquire(input);
    let (text, line, rebuilt) = (a.text, a.base.line, a.source == TextSource::Rebuilt);
    quote!((#text, #line, #rebuilt)).into()
}

/// The module table of the crate being compiled (its other Kotlin sources and its `pub` Rust items), found from
/// cargo's `CARGO_MANIFEST_DIR` and `CARGO_CRATE_NAME` and the file the macro is called from; none outside cargo.
fn module_table() -> Option<std::sync::Arc<kompoz_kotlin::module::ModuleTable>> {
    let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let name = std::env::var("CARGO_CRATE_NAME").ok();
    let call_file = proc_macro::Span::call_site().local_file();
    Some(kompoz_kotlin::module::cached(&dir, name.as_deref(), call_file.as_deref()))
}

/// (stage 17 K8) The file the macro is called from, as the module table names it (its private functions are the
/// Kotlin's to call).
fn call_file() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let file = proc_macro::Span::call_site().local_file()?;
    kompoz_kotlin::module::call_file(&dir, &file)
}

/// The diagnostics as Rust's: an error is a `compile_error!` at its span; a warning, a deprecated constant used
/// there (stable proc macros have no warnings of their own; rustc shows the note).
fn report(diagnostics: &[Diagnostic], spans: &dyn SpanMap, file: Option<&str>) -> Ts {
    let mut out = Ts::new();
    for (i, d) in diagnostics.iter().enumerate() {
        let span = spans.span_of(d.loc);
        let message = d.render(file);
        out.extend(match d.severity {
            Severity::Error => quote_spanned!(span=> ::core::compile_error! { #message }),
            Severity::Warning => {
                let name = format_ident!("kompoz_warning_{}", i, span = span);
                quote! {
                    const _: () = {
                        #[deprecated(note = #message)]
                        #[allow(non_upper_case_globals)]
                        const #name: () = ();
                        #name
                    };
                }
            }
        });
    }
    out
}
