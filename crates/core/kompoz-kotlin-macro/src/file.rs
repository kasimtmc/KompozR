//! `kompoz_file!("ui.kr")`: a `.kr` file's declarations, translated in place.
//!
//! The file is pure Kotlin, which rustc doesn't read, and a stable proc macro can't make a span in a file rustc
//! hasn't read. So that rustc's errors in the Rust the file becomes (a type mismatch, a method that isn't there) are
//! at the file's own lines all the same, `kompoz_file!` has rustc read the file's mirror
//! (`kompoz_kotlin::mirror`: the file's text, each token at its line and column, as Rust's lexer takes it):
//!
//! 1. `kompoz_file!` writes the mirror under the build's target directory
//!    (`<target>/<profile>/kompoz-kr/<crate>/<the file's path>`), wrapped in a call of `__kompoz_kr!`, and expands
//!    to an `include!` of it (and an `include_bytes!` of the file itself: the build follows its changes).
//! 2. rustc reads the mirror; `__kompoz_kr!` gets its tokens, each with a span at the Kotlin token's place, reads
//!    the `.kr` file's text and translates it, every generated token carrying the span of the Kotlin token it comes
//!    from, as `kompoz!`'s do.
//!
//! An error then names the mirror's path and the file's line and column, and shows the line. Where there is no
//! mirror — outside rustc's own run (rust-analyzer's proc-macro server: no target directory is told), a target
//! directory that can't be written, a file the front end's lexer refuses — the file is translated as it was: every
//! token the call's span, the front end's own diagnostics naming the file's `file:line:column` in their message.
//! Either way the calls that keep something in the composition are keyed by their Kotlin line and column.

use crate::text::TokenSpans;
use crate::{paths, report};
use kompoz_kotlin::{OneSpan, Options, Pos, SpanMap, TextSource};
use proc_macro::{TokenStream, TokenTree};
use proc_macro_crate::{FoundCrate, crate_name};
use quote::quote_spanned;
use std::path::{Component, Path, PathBuf};

/// The macro `kompoz_file!` has the mirror call (kompoz-kotlin-macro's, re-exported by the umbrella crate).
const MIRROR_MACRO: &str = "__kompoz_kr";

/// A `.kr` file as `kompoz_file!` names it: its path relative to the crate's directory, and its text as rustc's
/// view of a source is (no byte order mark, LF line ends).
struct Source {
    name: String,
    path: PathBuf,
    text: String,
}

fn read(name: &str) -> Result<Source, String> {
    kompoz_kotlin::check_file_name(name).map_err(|e| format!("kompoz: {e}"))?;
    let dir = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from).unwrap_or_default();
    let path = dir.join(name);
    let content = std::fs::read_to_string(&path).map_err(|e| format!("kompoz: can't read {}: {e}", path.display()))?;
    let text = content.strip_prefix('\u{feff}').unwrap_or(&content).replace("\r\n", "\n");
    Ok(Source { name: name.to_string(), path, text })
}

/// Where the macro was called from: the Rust file (as rustc names it) and the line.
struct Call {
    file: Option<PathBuf>,
    line: u32,
}

/// The file's Rust, its tokens' spans from `spans`.
fn translated(source: &Source, spans: &dyn SpanMap, call: &Call) -> proc_macro2::TokenStream {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    let module = dir.as_ref().map(|dir| {
        let name = std::env::var("CARGO_CRATE_NAME").ok();
        kompoz_kotlin::module::cached(dir, name.as_deref(), call.file.as_deref())
    });
    let call_file = match (&dir, &call.file) {
        (Some(dir), Some(file)) => kompoz_kotlin::module::call_file(dir, file),
        _ => None,
    };
    let opts = Options {
        paths: paths::resolve(),
        text: TextSource::Exact,
        keyed_calls: true,
        module,
        call_file,
        call_line: Some(call.line),
        analyze: false,
    };
    let t = kompoz_kotlin::translate(&source.text, Pos::start(1, 1), spans, &opts);
    let mut out = t.tokens;
    out.extend(report(&t.diagnostics, spans, Some(&source.name)));
    out
}

/// `kompoz_file!`.
pub(crate) fn file(input: TokenStream) -> TokenStream {
    let lit = match syn::parse::<syn::LitStr>(input) {
        Ok(lit) => lit,
        Err(e) => {
            return syn::Error::new(e.span(), "kompoz: kompoz_file! takes a file's path: kompoz_file!(\"ui.kr\")")
                .to_compile_error()
                .into();
        }
    };
    let span = lit.span();
    let source = match read(&lit.value()) {
        Ok(s) => s,
        Err(message) => return quote_spanned!(span=> ::core::compile_error! { #message }).into(),
    };
    let site = proc_macro::Span::call_site();
    let call = Call { file: site.local_file(), line: site.line() as u32 };
    // (the build follows the file's changes: stable proc macros have no tracked paths)
    let tracked = source.path.to_string_lossy().into_owned();
    let mut out = quote_spanned!(span=> const _: &[u8] = ::core::include_bytes!(#tracked););
    match mirror(&source, &call) {
        Some(mirror) => {
            let mirror = mirror.to_string_lossy().into_owned();
            out.extend(quote_spanned!(span=> ::core::include! { #mirror }));
        }
        None => out.extend(translated(&source, &OneSpan(span), &call)),
    }
    out.into()
}

/// The file's mirror written where rustc reads it, if it has one and there is such a place: its path.
fn mirror(source: &Source, call: &Call) -> Option<PathBuf> {
    let dir = mirror_dir()?;
    let macro_path = mirror_macro()?;
    let text = kompoz_kotlin::mirror::rust_readable(&source.text)?;
    // (the file's path under the mirrors' directory: its own parts, none leading out of it)
    let mut path = dir.join(std::env::var("CARGO_CRATE_NAME").ok()?);
    for part in Path::new(&source.name).components() {
        match part {
            Component::Normal(p) => path.push(p),
            Component::ParentDir => path.push("__"),
            _ => {}
        }
    }
    // (the call's head on the file's first line — its columns moved by the head's length, which `mirrored` takes
    // off —, every other line the file's own)
    let file = call.file.as_ref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let content = format!("{macro_path}!{{{:?} {file:?} {} {text}\n}}\n", source.name, call.line);
    // (the mirror as old as the file it mirrors: cargo takes a file of the build that is newer than the build's start
    // as changed since, and would build the crate once more the next time)
    let modified = std::fs::metadata(&source.path).and_then(|m| m.modified()).ok();
    write_if_changed(&path, &content, modified).ok()?;
    Some(path)
}

/// Where the mirrors of this build go: `kompoz-kr` beside the directory rustc was told to write the crate to
/// (cargo's `--out-dir <target>/<profile>/deps`: `<target>/<profile>/kompoz-kr`). None where the process isn't
/// rustc's own run (rust-analyzer's proc-macro server): nothing would read an `include!`'s file as rustc does.
fn mirror_dir() -> Option<PathBuf> {
    let mut out = None;
    // (a command line too long for the system — Windows', with a crate of many dependencies — is in a file cargo
    // names with an `@`: an argument a line)
    let mut all = Vec::new();
    for a in std::env::args_os() {
        match a.to_str().and_then(|a| a.strip_prefix('@')).and_then(|file| std::fs::read_to_string(file).ok()) {
            Some(listed) => all.extend(listed.lines().map(std::ffi::OsString::from)),
            None => all.push(a),
        }
    }
    let mut args = all.into_iter();
    while let Some(a) = args.next() {
        if a == "--out-dir" {
            out = args.next().map(PathBuf::from);
        } else if let Some(dir) = a.to_str().and_then(|a| a.strip_prefix("--out-dir=")) {
            out = Some(PathBuf::from(dir));
        }
    }
    let out = std::path::absolute(out?).ok()?;
    let beside = if out.file_name().is_some_and(|n| n == "deps") { out.parent()? } else { &out };
    Some(beside.join("kompoz-kr"))
}

/// The path the calling crate names [`MIRROR_MACRO`] by: the umbrella crate's, else kompoz-kotlin-macro's own.
fn mirror_macro() -> Option<String> {
    let named = |package: &str| match crate_name(package) {
        Ok(FoundCrate::Name(n)) => Some(n),
        Ok(FoundCrate::Itself) => Some(package.replace('-', "_")),
        Err(_) => None,
    };
    let krate = named("kompoz").or_else(|| named("kompoz-kotlin-macro"))?;
    Some(format!("::{krate}::{MIRROR_MACRO}"))
}

/// `content` at `path`, written whole (another rustc of the same build may be writing or reading the same mirror: a
/// lib and its tests), left alone where it is that already; its time `modified`.
fn write_if_changed(path: &Path, content: &str, modified: Option<std::time::SystemTime>) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|c| c == content) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(".{}.partial", std::process::id()));
    let partial = PathBuf::from(partial);
    std::fs::write(&partial, content)?;
    if let Some(modified) = modified {
        std::fs::File::options().write(true).open(&partial)?.set_modified(modified)?;
    }
    std::fs::rename(&partial, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })
}

/// `__kompoz_kr!`: the call a mirror is ([`mirror`] writes it) — the file's name, where `kompoz_file!` was called
/// from (the Rust file, the line), then the mirror's tokens.
pub(crate) fn mirrored(input: TokenStream) -> TokenStream {
    let site = proc_macro2::Span::call_site();
    let error = |message: &str| -> TokenStream {
        let message = format!("kompoz: {MIRROR_MACRO}! is what kompoz_file! writes, not to be called: {message}");
        quote_spanned!(site=> ::core::compile_error! { #message }).into()
    };
    let mut tokens = input.into_iter();
    let mut head = || tokens.next().map(|t| (t.span(), TokenStream::from(t)));
    let (Some((_, name)), Some((_, file)), Some((line_span, line))) = (head(), head(), head()) else {
        return error("its head is missing");
    };
    let (Ok(name), Ok(file), Ok(line)) =
        (syn::parse::<syn::LitStr>(name), syn::parse::<syn::LitStr>(file), syn::parse::<syn::LitInt>(line))
    else {
        return error("its head isn't a file's name, the call's file and its line");
    };
    let Ok(line) = line.base10_parse::<u32>() else { return error("the call's line isn't a number") };
    let source = match read(&name.value()) {
        Ok(s) => s,
        Err(message) => return quote_spanned!(site=> ::core::compile_error! { #message }).into(),
    };
    // (the file's first line starts one space after the head)
    let head_columns = line_span.end().column() as u32;
    let rest: Vec<TokenTree> = tokens.collect();
    let spans = TokenSpans::of_mirror(&rest, &source.text, head_columns);
    let file = Some(file.value()).filter(|f| !f.is_empty()).map(PathBuf::from);
    translated(&source, &spans, &Call { file, line }).into()
}
