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
//! same files (its own generator, or by hand: the format is plain text, below) and is found the same way.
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
//!
//! # The text format of `kotlin.txt` and `umbrella.txt`
//!
//! UTF-8, one record per line, its fields separated by tabs; blank lines and lines starting with `#` are ignored.
//! In a field, `\` is written `\\`, a tab `\t`, a line feed `\n`, a carriage return `\r` ([`escape`]); an empty
//! field is an empty string. A field written `<name…>` below is a list: its length, then its elements, each a field
//! (`fn-bounds`' elements are pairs of fields, `param-bounds`' lists themselves). Flags are `0` or `1`.
//!
//! `kotlin.txt` starts with the line `kompoz-kotlin-index 1` ([`KOTLIN_HEADER`]), then `crate <name>`: the crate's
//! name as Rust writes it (`kompoz_foundation`), whose items every record is. Then the records:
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
pub mod bridges;
pub mod compat;
pub mod dependencies;
pub mod discover;
pub mod format;
mod json;
pub mod libraries;
pub mod linked;
pub mod manifest;
pub mod sha256;

pub use json::{Value as JsonValue, parse as parse_json, quote as quote_json};

use std::borrow::Cow;

/// The directory of a package's fragments, beside its `Cargo.toml`.
pub const DIR: &str = "kompoz-index";
/// The Kotlin front end's fragment.
pub const KOTLIN: &str = "kotlin.txt";
/// The macros' fragment.
pub const MACROS: &str = "macros.txt";
/// The umbrella crate's table of libraries, catalog and prelude picks.
pub const UMBRELLA: &str = "umbrella.txt";
/// The first line of [`KOTLIN`].
pub const KOTLIN_HEADER: &str = "kompoz-kotlin-index 1";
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

/// (stage 20) The module of its crate a Kotlin import may name by one record of a Kotlin fragment (its fields, split
/// at the tabs: [`fields`]), the one rule kompoz-kotlin's imports and the catalog's lists of importable submodules
/// follow: an `outside` record's (a name the prelude doesn't reach, by the public module a path reaches it through),
/// a `module` record's (one it does reach, the same), an `item` of no owner, not a method, that a public path reaches
/// (`REACHABLE`): its module. None for the crate's root (no module) and every other record.
pub fn importable_module<'a>(fields: &[&'a str]) -> Option<&'a str> {
    let module = match *fields.first()? {
        "outside" | "module" => *fields.get(2)?,
        "item" => {
            let (kind, module, owner, flags) = (*fields.get(3)?, *fields.get(4)?, *fields.get(5)?, *fields.get(9)?);
            if !owner.is_empty() || kind == "Method" || !flags.split('|').any(|f| f == "REACHABLE") {
                return None;
            }
            module
        }
        _ => return None,
    };
    (!module.is_empty()).then_some(module)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importable_modules_are_the_records_paths() {
        let m = |l: &'static str| importable_module(&fields(l).collect::<Vec<_>>());
        assert_eq!(m("outside\tClipboardManager\tplatform"), Some("platform"));
        assert_eq!(m("module\tFocusRequester\tfocus"), Some("focus"));
        assert_eq!(
            m("item\tPullToRefreshBox\tPullToRefreshBox\tFunction\tpulltorefresh\t\t\tNone\t()\tKOMPOZABLE|REACHABLE"),
            Some("pulltorefresh")
        );
        // (no public path to it, a method, a member, the root, another record)
        assert_eq!(m("item\tCarousel\tCarousel\tFunction\tcarousel::carousel\t\t\tNone\t()\t"), None);
        assert_eq!(m("item\tshape\tshape\tMethod\tchip\t\tChipDefaults\tRef\tShape\tREACHABLE"), None);
        assert_eq!(m("item\tshape\tshape\tProperty\tchip\tChipDefaults\t\tRef\tShape\tREACHABLE"), None);
        assert_eq!(m("outside\tDialog\t"), None);
        assert_eq!(m("package\tDialog"), None);
    }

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
