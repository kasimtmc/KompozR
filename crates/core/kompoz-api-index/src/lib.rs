//! KompozR's per-library API index: what each library tells the macros and the Kotlin front end of its API, without
//! them compiling it, and how they find it.
//!
//! (stage 20) Its [`compat`] module is the other thing each package tells the tools: the core versions it works with,
//! the tested version set and the compatibility matrix.
//!
//! (stage 20) And it is where the files of KompozR's that other programs read have their one model and parser, so
//! that no reader keeps a copy that a change of the format breaks: the umbrella's table of libraries
//! ([`libraries`]), the crates of an app's build with their libraries and JavaScript ([`linked`]), the prebuilt
//! Android bridges' index and sources' hash ([`bridges`]). A file that outlives the parser reading it says its
//! format's version, and [`format`] is the rule for what a parser does with another version.
//!
//! Every library ships its own part of the index, a *fragment*, in a `kompoz-index/` directory beside its
//! `Cargo.toml` (published with the package): the macros and the Kotlin front end read the fragments of the
//! packages the crate being compiled depends on ([`discover`]), so a crate sees the API of the libraries it has and
//! nothing else — a library added is known at once, one left out costs nothing. KompozR's own fragments are written
//! by `cargo xtask kotlin-index` from the sources (checked in, `--check` in CI); a third-party library writes the
//! same files (its own generator, or by hand: the format is plain text, below) and is found the same way; its
//! fragment says the Kotlin package its names are imported by ([`packages`]), and [`fragment::check`] is the check
//! of what it wrote (`kompoz index check`; `cargo xtask kotlin-index` runs it on KompozR's own tests' library).
//!
//! # The files
//!
//! - `kompoz-index/kotlin.txt` ([`KOTLIN`]): the Kotlin front end's index of the library's public API (names,
//!   parameters with their types and defaults, lambdas, receivers, what suspends, what is `#[kompozable]`, value
//!   objects, constants, the Kotlin package's names; see kompoz-kotlin's `index` module for what each means).
//! - `kompoz-index/macros.txt` ([`MACROS`]): the macros' index, the `#[named]` and `#[kompozable]` functions and
//!   the `#[named]` methods with defaults (its format: kompoz-macros' `api_index`).
//! - `kompoz-index/umbrella.txt` ([`UMBRELLA`]), the umbrella crate's (`kompoz`) only: which library and which
//!   feature of the umbrella each crate is, the names of every library's Kotlin packages (so a name of a library
//!   that isn't enabled is told as such: "`VideoPlayerSurface` needs the `media` library (feature `media` of
//!   `kompoz`)"), and the prelude's picks of names two libraries have.
//! - `kompoz-index/docs.txt` ([`DOCS`]), (stage 20) the library's documentation for the editors: each item's
//!   description, its parameters' and the defaults Kotlin shows, as Markdown for a Kotlin reader ([`docs`], its format
//!   and its one parser; [`kotlin_text`], how Rust's documentation is written for Kotlin), and the samples of its
//!   composables (written in `.kr` files of its `samples/` directory, [`samples`]). Tools read it, a build never
//!   does.
//!
//! # The text format of `kotlin.txt` and `umbrella.txt`
//!
//! UTF-8, one record per line, its fields separated by tabs; blank lines and lines starting with `#` are ignored.
//! In a field, `\` is written `\\`, a tab `\t`, a line feed `\n`, a carriage return `\r` ([`escape`]); an empty
//! field is an empty string. A field written `<name…>` below is a list: its length, then its elements, each a field
//! (`fn-bounds`' elements are pairs of fields, `param-bounds`' lists themselves). Flags are `0` or `1`.
//!
//! `kotlin.txt` starts with the line `kompoz-kotlin-index <major>[.<minor>]`, its format's version (`kompoz-kotlin-
//! index 1.1`: [`fragment::header`]; the versions and what a parser does with another one: [`fragment`], the file's
//! one parser), then `crate <name>`: the crate's name as Rust writes it (`kompoz_foundation`), whose items every
//! record is. Then the records:
//!
//! ```text
//! item <kotlin> <rust> <kind> <module> <owner> <via> <receiver> <ret> <flags>
//! param <rust> <kotlin> <type> <default kind> <default> <vararg> [<lambda kind> <inputs…> <output> <receiver> <suspend> <boxed>]
//! deref <type> <target>
//! type <kotlin> <rust>
//! generics <type> <parameters…>
//! twin <module> <owner> <rust> <parameter> <suspending…> <crossinline…>
//! fn-bounds <module> <owner> <rust> <parameter-and-bounds…>
//! alias <name> <target>
//! base <kotlin> <rust> <open> <value> <required…> <params…> <assoc…>
//! param-bounds <type> <traits-of-each-parameter…>
//! subtype <sub> <super>
//! thread-safe <trait>
//! supertraits-only <trait>
//! package <name>
//! outside <name> <module>
//! copy <type>
//! module <name> <module>
//! kotlin-package <package> <module>
//! field <kotlin> <rust> <module> <owner> <type>
//! exception <type>
//! into-future <type> <output>
//! assoc-type <type> <trait> <name> <target>
//! ```
//!
//! - `item`: an item of the API: `kind` one of `Function`, `Method`, `Property`, `Value`, `Constant`, `Variant`,
//!   `Overload`, `FunInterface`; `receiver` one of `None`, `Value` (`self`), `Ref`, `RefMut`; `flags` the names of
//!   its flags joined by `|` (`KOMPOZABLE|NAMED`), empty for none. `module` is its module in the crate (`layout::
//!   padding`), `owner` its type (empty for a free item), `via` the trait it is reached through, `ret` what it gives
//!   (Rust's type as text).
//! - `param`: a parameter of the `item` before it, in order: `default kind` `none`, `rust` (a `#[default(…)]`
//!   expression) or `kotlin` (a doc line's Kotlin default), `default` its text; a lambda's `lambda kind` is `Fn`,
//!   `FnMut`, `FnOnce` or `Future`, `inputs` a list (its parameters' types).
//! - `deref`: a type's values have the members of `target` (a `Deref`, a supertrait, an interface implemented).
//! - `type`: Kotlin's name of a type Rust names otherwise (`Arrangement.Absolute` → `AbsoluteArrangement`).
//! - `generics`: a generic type's type parameters in order; `param-bounds`: the traits bounding each of them.
//! - `twin`: a suspending twin's parameter taking fewer types than its function (two lists); `fn-bounds`: a generic
//!   function's type parameters' bounds.
//! - `alias`: a `pub type`; `base`: an abstract or open class (a trait whose doc line says so); `subtype`: Kotlin's
//!   subtyping Rust has as a conversion; `thread-safe`, `supertraits-only`: traits.
//! - `package`: a name the crate's Kotlin package has (what `import <package>.<name>` imports).
//! - `outside`: a public item of the crate's Kotlin package that the umbrella's prelude doesn't bring into scope — a
//!   type, a free function, a value, by Rust's name —, and the public module a path reaches it by (`ClipboardManager`,
//!   `platform`; `Dialog`, `window`): the Kotlin syntax names it bare, the generated Rust by its path.
//! - `module`: a public item of the crate's Kotlin package the prelude does bring into scope, and the public module a
//!   path reaches it by (`FocusRequester`, `focus`): what an import may name it by (the generated Rust names it bare).
//! - `copy`: a public type that is `Copy` (`#[derive(Copy)]`, `impl Copy`), not generic, and no other crate's type of
//!   its name isn't: the generated Rust copies its values, no `.clone()`.
//! - `kotlin-package` (format 1.1): the Kotlin package of a library that isn't one of KompozR's own crates — what a
//!   Kotlin file imports its names by (`kotlin-package com.example.charts` with an empty `module`: the crate's
//!   package, `import com.example.charts.LineChart`), and each module's that is a package of its own (`kotlin-package
//!   com.example.charts.axis axis`: the names of the Rust module `axis`, `import com.example.charts.axis.AxisStyle`).
//!   KompozR's own crates have none: theirs is their name's (`kompoz-material3` → `dev.kompozr.material3`). The rules:
//!   [`packages`].
//! - `field` (format 1.2): a public field of a public struct, Kotlin's property read as the field itself.
//! - `exception` (format 1.3): a type that is a Kotlin exception (`impl kompoz_runtime::kt::KtThrowable for
//!   HttpException`): a function giving a `Result<T, E>` of it is Kotlin's giving `T` that throws `E` (Ktor's
//!   `body<T>()`), a lambda whose Rust closure gives such a `Result` Kotlin's giving `T`. Any other `Result` is
//!   Kotlin's `Result<T>`. Then the Kotlin classes its values are thrown as, space-separated (the impl's doc line
//!   ``Kotlin: `ClientRequestException, ServerResponseException` ``): a `catch` of one takes the type's value.
//! - `into-future` (format 1.3): a type a call gives that Kotlin awaits (`impl IntoFuture for HttpRequestBuilder`,
//!   doc-lined ``Kotlin: `suspend` ``), and its `Output`: a function giving one is `SUSPEND`, its value the output
//!   (Ktor's `client.get(url)`, an `HttpResponse`).
//! - `assoc-type` (format 1.3): a trait's associated type of a type implementing it (`HttpTimeout`'s
//!   `HttpClientPlugin::Config`, `HttpTimeoutConfig`): what a generic function's `P::Config` is where its `P` is given
//!   a value of the type (`install(HttpTimeout) { … }`'s block's receiver).
//!
//! A library that isn't KompozR's own is outside the umbrella's prelude whole: each of its types, free functions and
//! values has an `outside` record (the module empty for one its crate's root has), and the generated Rust names it
//! by its path in the library's crate (`::example_charts::axis::AxisStyle`), the app depending on the library under
//! its own name.
//!
//! `umbrella.txt` starts with `kompoz-umbrella-index 1` ([`UMBRELLA_HEADER`]), then `crate <name>`, then:
//!
//! ```text
//! library <crate> <library> <feature> <gated>
//! pick <name> <crate>
//! catalog <name> <crate>
//! icon-theme <theme> <feature> <core>
//! icon-core <theme> <name>
//! ```
//!
//! - `library`: the crate is part of `library`, enabled by the umbrella's `feature`; `gated` 1 when the umbrella
//!   has the feature (else the crate is always there).
//! - `pick`: where several crates' preludes have `name`, the umbrella's prelude means `crate`'s.
//! - `catalog`: a name of a crate's Kotlin package, for every crate of the umbrella, enabled or not.
//! - `icon-theme`: a Material icon theme (`Outlined`, Kotlin's `Icons.Outlined` and `Icons.AutoMirrored.Outlined`)
//!   and the umbrella's feature having every icon of it; `core` 1 when the `icons` library has the core set's icons
//!   of the theme (listed by `icon-core`), the feature only the rest.
//! - `icon-core`: an icon of the core set in a `core` theme (`Filled`, `AutoMirrored.Filled`).

pub mod add;
#[cfg(feature = "crypto")]
pub mod bridges;
pub mod compat;
pub mod dependencies;
pub mod discover;
pub mod docs;
pub mod format;
pub mod fragment;
#[cfg(feature = "archives")]
pub mod jar;
pub mod json;
pub mod kotlin_text;
pub mod libraries;
pub mod linked;
pub mod manifest;
pub mod packages;
#[cfg(feature = "archives")]
pub mod png;
pub mod samples;
/// SHA-256, moved to kompoz-crypto (the updater checks a release's files with it, and an app shouldn't build the
/// tools' index for it): kept here for one release, with the feature `crypto`.
#[cfg(feature = "crypto")]
#[deprecated(note = "SHA-256 moved to kompoz-crypto: use `kompoz_crypto::sha256`")]
pub mod sha256 {
    pub use kompoz_crypto::sha256::*;
}
pub mod shipped;
pub mod xml;

use std::borrow::Cow;

/// The first line of a `kotlin.txt` of format 1.0, KompozR 0.4.0's. A fragment says its format's version now:
/// [`fragment::header`] writes the line, [`fragment::Reader`] reads it.
#[deprecated(note = "a fragment's first line says its format's version: use `fragment::header(fragment::FORMAT)`")]
pub const KOTLIN_HEADER: &str = "kompoz-kotlin-index 1";

/// The directory of a package's fragments, beside its `Cargo.toml`.
pub const DIR: &str = "kompoz-index";
/// The Kotlin front end's fragment.
pub const KOTLIN: &str = "kotlin.txt";
/// (stage 20) The library's documentation for the editors ([`docs`]).
pub const DOCS: &str = "docs.txt";
/// The macros' fragment.
pub const MACROS: &str = "macros.txt";
/// The umbrella crate's table of libraries, catalog and prelude picks.
pub const UMBRELLA: &str = "umbrella.txt";
/// The first line of [`UMBRELLA`].
pub const UMBRELLA_HEADER: &str = "kompoz-umbrella-index 1";

/// A field as the text format writes it: `\`, tab, line feed and carriage return escaped.
pub fn escape(s: &str) -> Cow<'_, str> {
    if !s.contains(['\\', '\t', '\n', '\r']) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 4);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

/// A field read back ([`escape`]'s inverse; an unknown escape is kept as written).
pub fn unescape(s: &str) -> Cow<'_, str> {
    if !s.contains('\\') {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    Cow::Owned(out)
}

/// A record's fields (a line split at its tabs, not unescaped).
pub fn fields(line: &str) -> std::str::Split<'_, char> {
    line.split('\t')
}

/// Whether a line is a record (not blank, not a comment).
pub fn is_record(line: &str) -> bool {
    !line.trim().is_empty() && !line.starts_with('#')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_round_trip() {
        for s in ["", "plain", "a\tb", "line\nfeed\r", "back\\slash", "\\t literally", "é\t\\"] {
            let e = escape(s);
            assert!(!e.contains(['\t', '\n', '\r']));
            assert_eq!(unescape(&e), s);
        }
        assert!(matches!(escape("plain"), Cow::Borrowed(_)));
        assert!(matches!(unescape("plain"), Cow::Borrowed(_)));
    }
}
