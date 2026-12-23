//! The module table: what the other sources of the crate being compiled declare, so that a `kompoz!` block or a
//! `.kr` file sees them as Kotlin sees a package's declarations (another file's classes, objects, functions,
//! properties and type aliases), and the Rust items of the crate (its `pub` functions, structs, enums, constants,
//! `thread_local!`s, type aliases) as it sees the API index's.
//!
//! [`scan`] reads a crate's sources the way rustc does: from its root file (found by the crate's name among its
//! targets' files, or by the file a macro is called from) through its `mod` declarations, the `kompoz! { … }` blocks
//! (their Kotlin text as written, at its file's lines and columns) and the `.kr` files `kompoz_file!("…")` reads in
//! them, and a `syn` scan of the `pub` Rust items. [`cached`] keeps one table per crate root for the life of the
//! process (a rustc, rust-analyzer's proc-macro server, a language server), made again when one of the files it read
//! changes (their modification times and lengths are checked on each use).
//!
//! The generator reads the table's Kotlin sources as declarations only (headers: classes and their members,
//! objects, functions with their parameters, properties with their types, type aliases); a declaration of the
//! translation's own text wins over one of the table, and a `private` one of another file isn't seen (Kotlin's
//! file-private).

mod rust_items;
mod scan;

pub use rust_items::{default_impls, private_items, rust_items};
pub use scan::{RustFileKotlin, cached, call_file, kotlin_in, pos_in, scan};

use crate::pos::Pos;
use std::path::PathBuf;

/// A crate's other sources, as the generator sees them.
#[derive(Clone, Debug, Default)]
pub struct ModuleTable {
    /// The Kotlin sources: each `kompoz!` block's text, each `.kr` file `kompoz_file!` reads.
    pub sources: Vec<ModuleSource>,
    /// The crate's own `pub` Rust items.
    pub rust: Vec<RustItem>,
    /// (stage 17 K8) Each file's private functions (by the file's canonical path): what the Kotlin of
    /// that file sees ([`crate::Options::call_file`]).
    pub private: Vec<(PathBuf, RustItem)>,
    /// (stage 17 K10) The crate's `kompoz!` and `kompoz_file!` calls, in file order: which Rust module each is in
    /// (an inline `mod`'s too), so that the Kotlin it translates sees the private functions of that module only, as
    /// Rust's own code there does ([`ModuleTable::call_module`]).
    pub calls: Vec<MacroCall>,
    /// The files read (a dependency of whatever uses the table): `.kr` files and the crate's `.rs` files.
    pub files: Vec<PathBuf>,
}

/// (stage 17 K10) A `kompoz!` or `kompoz_file!` call of the crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroCall {
    /// The `.rs` file it is in (canonical).
    pub file: PathBuf,
    /// The line of its name (`kompoz_file`) in that file.
    pub line: u32,
    /// The Rust module it is in, `::`-separated from the crate's root (empty at the root).
    pub module: String,
    /// The `.kr` file a `kompoz_file!` reads (canonical).
    pub kt: Option<PathBuf>,
}

impl ModuleTable {
    /// (stage 17 K10) The call of `file` (canonical) at `line` (the last one starting there or before; none known:
    /// none).
    pub fn call_at(&self, file: &std::path::Path, line: u32) -> Option<&MacroCall> {
        self.calls.iter().filter(|c| c.file == file && c.line <= line).max_by_key(|c| c.line)
    }

    /// (stage 17 K10) The Rust module the macro call of `file` at `line` is in (see [`ModuleTable::call_at`]).
    pub fn call_module(&self, file: &std::path::Path, line: u32) -> Option<&str> {
        self.call_at(file, line).map(|c| c.module.as_str())
    }

    /// (stage 17 K8, K10) The private functions the Kotlin translated by the call of `file` at `line` sees: those of
    /// the Rust module the call is in, as Rust's own code there sees them by name (a sibling inline module's are
    /// another module's, reached only through a path Kotlin doesn't write; no line or no call known there: the
    /// file's).
    pub fn private_seen<'a>(
        &'a self,
        file: Option<&'a std::path::Path>,
        line: Option<u32>,
    ) -> impl Iterator<Item = &'a RustItem> + 'a {
        let module = file.zip(line).and_then(|(f, line)| self.call_module(f, line));
        self.private
            .iter()
            .filter(move |(f, r)| Some(f.as_path()) == file && module.is_none_or(|m| r.module == m))
            .map(|(_, r)| r)
    }

    /// (stage 17 K10) The first `kompoz_file!` call reading `kt` (canonical): where its Kotlin is translated.
    pub fn kt_call(&self, kt: &std::path::Path) -> Option<&MacroCall> {
        self.calls.iter().find(|c| c.kt.as_deref() == Some(kt))
    }
}

/// One Kotlin source of the crate.
#[derive(Clone, Debug)]
pub struct ModuleSource {
    /// The file it is in (a `.rs` file holding a `kompoz!` block, or a `.kr` file).
    pub file: PathBuf,
    /// The Kotlin text: a `kompoz!` block's from just after its opening delimiter to just before its closing one, a
    /// `.kr` file whole (no byte order mark, LF line ends).
    pub text: String,
    /// Where the text starts in its file (a `.kr` file: 1:1).
    pub base: Pos,
    /// It is a `.kr` file (read by `kompoz_file!`), not a `kompoz!` block.
    pub kt_file: bool,
}

/// A `pub` Rust item of the crate, as the API index has its items (see [`crate::index::Item`]; owned here, the
/// generator interns them).
///
/// Besides the index's kinds:
/// - a type (a `pub` struct or enum, or the type a `#[named(type)]` function makes) is an item of kind
///   [`crate::index::Kind::Value`] whose [`owner`](RustItem::owner), [`rust`](RustItem::rust) and
///   [`kotlin`](RustItem::kotlin) are all its name ([`ret`](RustItem::ret) too), with no flags;
/// - a type alias, `pub type Name = Target;`, is an item of kind [`crate::index::Kind::Value`], no owner, with
///   [`alias`](RustItem::alias) its target;
/// - a `thread_local! { pub static X: T = …; }` is a [`crate::index::Kind::Value`] with
///   [`thread_local`](RustItem::thread_local) set.
///
/// "`pub`" is any visibility but the inherited one and `pub(self)` (`pub(crate)`, `pub(super)` count).
#[derive(Clone, Debug, PartialEq)]
pub struct RustItem {
    /// Kotlin's name: the Rust one in camelCase for functions, methods and fields (`set_title` → `setTitle`),
    /// PascalCase and constants as they are, or what a doc line ``Kotlin: `name(…)` `` says (whose parameters, where
    /// it writes them, give theirs Kotlin's names, defaults and `vararg`: see [`RustParam`]).
    pub kotlin: String,
    pub rust: String,
    pub kind: crate::index::Kind,
    /// The module it is in, `::`-separated from the crate's root (`screens::list`; empty at the root).
    pub module: String,
    /// A method's, associated function's or constant's, field property's, enum variant's type; empty for a free item.
    pub owner: String,
    /// A `#[named(trait Name)]` impl's trait.
    pub via: String,
    pub receiver: crate::index::Receiver,
    pub params: Vec<RustParam>,
    /// Its type or result, Rust's text (as `quote` prints it, spaces normalized: `Vec<String>`, `Option<Rc<dyn Fn()>>`).
    pub ret: String,
    /// [`crate::index::flags`].
    pub flags: u16,
    /// A `thread_local!` static (read with `.with(…)`); a `static`/`const` is read in place.
    pub thread_local: bool,
    /// A `type Name = Target;`'s target (the item's kind is then [`crate::index::Kind::Value`], its owner empty).
    pub alias: Option<String>,
    /// (stage 14 WPA) A trait that is a base class of Kotlin's (a doc line ``Kotlin: `open class X` ``): whether it is
    /// open (else abstract), and its methods without a default body; the item's kind [`crate::index::Kind::Value`],
    /// its owner and Rust name the trait's, its Kotlin name the class's.
    pub base: Option<(bool, Vec<String>)>,
}

/// A parameter of a Rust function or method.
#[derive(Clone, Debug, PartialEq)]
pub struct RustParam {
    pub rust: String,
    /// Kotlin's name (camelCase of the Rust one).
    pub kotlin: String,
    pub ty: String,
    /// A `#[default(expr)]`'s expression (Rust's text).
    pub default: Option<String>,
    /// (stage 19) The function's doc line ``Kotlin: `name(p: T = default, …)` ``'s default for it: a Kotlin
    /// expression, translated where a call leaves the parameter out (as the API index's are).
    pub kotlin_default: Option<String>,
    /// (stage 19) Its doc line declares it `vararg` (``Kotlin: `log(vararg args: Any?)` ``): Kotlin passes it as
    /// several arguments (or a spread, `*xs`), Rust takes them as one `Vec` (or slice).
    pub vararg: bool,
}
