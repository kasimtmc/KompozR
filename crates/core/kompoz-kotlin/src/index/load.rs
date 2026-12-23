//! (stage 20 WP-IDX) The index as the crate being compiled sees it: the fragments of the libraries it depends on
//! (`kompoz-index/kotlin.txt` of each, the umbrella's `umbrella.txt`; their format and how they are found:
//! kompoz-api-index), read once per process and merged in the index's order — what the tables of [`super`] are.

use super::*;
use kompoz_api_index::{discover, unescape};
use std::path::Path;
use std::sync::OnceLock;

/// The merged index.
#[derive(Debug, Default)]
pub struct Index {
    pub items: Vec<Item>,
    pub derefs: Vec<(&'static str, &'static str)>,
    pub types: Vec<(&'static str, &'static str)>,
    pub generics: Vec<(&'static str, &'static [&'static str])>,
    pub twin_bounds: Vec<TwinBound>,
    pub fn_bounds:
        Vec<(&'static str, &'static str, &'static str, &'static str, &'static [(&'static str, &'static str)])>,
    pub aliases: Vec<(&'static str, &'static str)>,
    pub bases: Vec<Base>,
    pub param_bounds: Vec<(&'static str, &'static [&'static [&'static str]])>,
    pub subtypes: Vec<(&'static str, &'static str)>,
    pub thread_safe: Vec<&'static str>,
    pub supertraits_only: Vec<&'static str>,
    pub packages: Vec<(&'static str, &'static str)>,
    /// (stage 20) The public types the umbrella's prelude doesn't bring into scope: (name, crate, module).
    pub outside: Vec<(&'static str, &'static str, &'static str)>,
    /// (stage 20) The public types that are `Copy`.
    pub copy: Vec<&'static str>,
    /// (stage 20) The public items the umbrella's prelude brings into scope, by the public module a path reaches
    /// them by: (name, crate, module).
    pub modules: Vec<(&'static str, &'static str, &'static str)>,
    /// (stage 20) The modules of each crate a Kotlin import may name ([`kompoz_api_index::importable_module`]):
    /// (crate, module).
    pub importable: Vec<(&'static str, &'static str)>,
    pub prelude_picks: Vec<(&'static str, &'static str)>,
    /// The umbrella's libraries: each crate's library and feature.
    pub libraries: Vec<Library>,
    /// The umbrella's catalog: every library's Kotlin package names (name, crate), sorted.
    pub catalog: Vec<(&'static str, &'static str)>,
    /// The umbrella's icon themes: (theme, feature having every icon of it, whether the `icons` library has the core
    /// set's icons of it).
    pub icon_themes: Vec<(&'static str, &'static str, bool)>,
    /// The core set's icons of those themes (theme — `Filled`, `AutoMirrored.Filled` —, name), sorted.
    pub icon_core: Vec<(&'static str, &'static str)>,
    /// The crates whose fragments were read, sorted.
    pub crates: Vec<&'static str>,
    /// What went wrong finding or reading the fragments.
    pub errors: Vec<String>,
}

/// A crate of a library of the umbrella's (`kompoz_media_player` of `media`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Library {
    pub krate: &'static str,
    /// The library's name (`media`).
    pub library: &'static str,
    /// The umbrella's feature enabling it (`media`); `-` for the core.
    pub feature: &'static str,
    /// The umbrella has the feature (else the library is always there).
    pub gated: bool,
}

static INDEX: OnceLock<Index> = OnceLock::new();

thread_local! {
    /// The index [`with_index`] gives this thread for a while.
    static OVERRIDE: std::cell::Cell<Option<&'static Index>> = const { std::cell::Cell::new(None) };
}

/// The index of this process: what [`with_index`] gives the thread, else what [`install`] gave, else the fragments
/// the crate being compiled sees.
pub fn index() -> &'static Index {
    OVERRIDE.with(|o| o.get()).unwrap_or_else(|| INDEX.get_or_init(Index::current))
}

/// `f` run with `index` as this thread's (a tool's of several projects: each its own; a test's).
pub fn with_index<R>(index: &'static Index, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<&'static Index>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.with(|o| o.set(self.0));
        }
    }
    let _restore = Restore(OVERRIDE.with(|o| o.replace(Some(index))));
    f()
}

/// Makes `index` the process's (a tool's: the language server's of its workspace), unless one is in use already
/// (given back then). With the feature `workspace-index` the workspace's is in use from the start (KompozR's own
/// tests: the language server's see the workspace's fragments, whatever project they open).
pub fn install(index: Index) -> Result<(), Box<Index>> {
    if cfg!(any(test, feature = "workspace-index")) {
        let _ = self::index();
    }
    INDEX.set(index).map_err(Box::new)
}

/// Whether the index is read already (always, with the feature `workspace-index`: the workspace's is the
/// process's).
pub fn installed() -> bool {
    cfg!(any(test, feature = "workspace-index")) || INDEX.get().is_some()
}

/// A table of the index: the merged index's, as a slice (`ITEMS.iter()`, `&PACKAGES[..]`).
pub struct Table<T: 'static>(pub(super) fn(&'static Index) -> &'static [T]);

impl<T> Clone for Table<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Table<T> {}

impl<T> Table<T> {
    pub fn get(self) -> &'static [T] {
        (self.0)(index())
    }
}

impl<T> std::ops::Deref for Table<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        self.get()
    }
}

impl<T> IntoIterator for Table<T> {
    type Item = &'static T;
    type IntoIter = std::slice::Iter<'static, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.get().iter()
    }
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn field(s: &'static str) -> &'static str {
    match unescape(s) {
        std::borrow::Cow::Borrowed(b) => b,
        std::borrow::Cow::Owned(o) => leak(o),
    }
}

fn leak_slice<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// A record's fields, read in order.
struct Fields(std::str::Split<'static, char>);

impl Fields {
    fn next(&mut self) -> Result<&'static str, String> {
        self.0.next().map(field).ok_or_else(|| "a field missing".to_string())
    }

    fn rest(&mut self) -> bool {
        self.0.clone().next().is_some()
    }

    fn flag(&mut self) -> Result<bool, String> {
        match self.next()? {
            "0" => Ok(false),
            "1" => Ok(true),
            f => Err(format!("`{f}` isn't a flag")),
        }
    }

    fn count(&mut self) -> Result<usize, String> {
        let f = self.next()?;
        f.parse().map_err(|_| format!("`{f}` isn't a length"))
    }

    fn list(&mut self) -> Result<&'static [&'static str], String> {
        let n = self.count()?;
        let v = (0..n).map(|_| self.next()).collect::<Result<Vec<_>, _>>()?;
        Ok(leak_slice(v))
    }
}

fn kind(s: &str) -> Result<Kind, String> {
    Ok(match s {
        "Function" => Kind::Function,
        "Method" => Kind::Method,
        "Property" => Kind::Property,
        "Value" => Kind::Value,
        "Constant" => Kind::Constant,
        "Variant" => Kind::Variant,
        "Overload" => Kind::Overload,
        "FunInterface" => Kind::FunInterface,
        _ => return Err(format!("`{s}` isn't an item's kind")),
    })
}

fn receiver(s: &str) -> Result<Receiver, String> {
    Ok(match s {
        "None" => Receiver::None,
        "Value" => Receiver::Value,
        "Ref" => Receiver::Ref,
        "RefMut" => Receiver::RefMut,
        _ => return Err(format!("`{s}` isn't a receiver")),
    })
}

fn lambda_kind(s: &str) -> Result<LambdaKind, String> {
    Ok(match s {
        "Fn" => LambdaKind::Fn,
        "FnMut" => LambdaKind::FnMut,
        "FnOnce" => LambdaKind::FnOnce,
        "Future" => LambdaKind::Future,
        _ => return Err(format!("`{s}` isn't a lambda's kind")),
    })
}

fn flag_bits(s: &str) -> Result<u16, String> {
    let mut bits = 0;
    for name in s.split('|').filter(|n| !n.is_empty()) {
        bits |= flags::NAMES
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, b)| *b)
            .ok_or_else(|| format!("`{name}` isn't a flag"))?;
    }
    Ok(bits)
}

/// An item being read, its parameters to come.
struct Pending {
    item: Item,
    params: Vec<Param>,
}

impl Index {
    /// The fragments the crate being compiled sees (kompoz-api-index's `discover::current`); with the feature
    /// `workspace-index` (KompozR's own tests and tools), every fragment of the workspace this crate is in.
    pub fn current() -> Index {
        #[cfg(any(test, feature = "workspace-index"))]
        {
            Index::workspace()
        }
        #[cfg(not(any(test, feature = "workspace-index")))]
        {
            match discover::current() {
                Ok(found) => Index::read(found),
                Err(e) => Index { errors: vec![e.to_string()], ..Index::default() },
            }
        }
    }

    /// Every fragment of the workspace of this crate's sources.
    pub fn workspace() -> Index {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        Index::read(&discover::in_tree(&root))
    }

    /// The fragments of the packages the package in `dir` depends on (a tool's, for the project it works in).
    pub fn for_package(dir: &Path) -> Index {
        match discover::for_package(dir) {
            Ok(found) => Index::read(&found),
            Err(e) => Index { errors: vec![e], ..Index::default() },
        }
    }

    /// The fragments of `packages`, merged.
    pub fn read(packages: &[discover::Found]) -> Index {
        let mut ix = Index::default();
        for p in packages {
            for (file, umbrella) in [(kompoz_api_index::KOTLIN, false), (kompoz_api_index::UMBRELLA, true)] {
                let Some(path) = p.fragment(file) else { continue };
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        if let Err(e) = ix.add(leak(text), umbrella) {
                            ix.errors.push(format!("{}: {e}", path.display()));
                        }
                    }
                    Err(e) => ix.errors.push(format!("{}: {e}", path.display())),
                }
            }
        }
        ix.settle();
        ix
    }

    /// One fragment's text (`umbrella`: an `umbrella.txt`).
    pub fn add(&mut self, text: &'static str, umbrella: bool) -> Result<(), String> {
        let mut lines = text.lines().enumerate().filter(|(_, l)| kompoz_api_index::is_record(l));
        let header = if umbrella { kompoz_api_index::UMBRELLA_HEADER } else { kompoz_api_index::KOTLIN_HEADER };
        match lines.next() {
            Some((_, l)) if l == header => {}
            Some((_, l)) => return Err(format!("`{l}` isn't `{header}` (another version of the format?)")),
            None => return Err("an empty fragment".to_string()),
        }
        let krate = match lines.next() {
            Some((_, l)) if l.starts_with("crate\t") => field(&l["crate\t".len()..]),
            _ => return Err("no `crate` line after the header".to_string()),
        };
        if !umbrella {
            self.crates.push(krate);
        }
        let mut pending: Option<Pending> = None;
        let flush = |pending: &mut Option<Pending>, items: &mut Vec<Item>| {
            if let Some(mut p) = pending.take() {
                p.item.params = leak_slice(p.params);
                items.push(p.item);
            }
        };
        for (n, line) in lines {
            // ((stage 20) the module an import may name by the record, the catalog's rule too)
            if !umbrella && let Some(m) = kompoz_api_index::importable_module(&line.split('\t').collect::<Vec<_>>()) {
                self.importable.push((krate, m));
            }
            let mut f = Fields(line.split('\t'));
            let record = f.next()?;
            let read = |f: &mut Fields, this: &mut Index, pending: &mut Option<Pending>| -> Result<(), String> {
                match (umbrella, record) {
                    (false, "item") => {
                        let kotlin = f.next()?;
                        let rust = f.next()?;
                        let kind = kind(f.next()?)?;
                        let (module, owner, via) = (f.next()?, f.next()?, f.next()?);
                        let receiver = receiver(f.next()?)?;
                        let ret = f.next()?;
                        let flags = flag_bits(f.next()?)?;
                        let item =
                            Item { kotlin, rust, kind, krate, module, owner, via, receiver, params: &[], ret, flags };
                        *pending = Some(Pending { item, params: Vec::new() });
                    }
                    (false, "param") => {
                        let (rust, kotlin, ty) = (f.next()?, f.next()?, f.next()?);
                        let default = match (f.next()?, f.next()?) {
                            ("none", _) => Default::None,
                            ("rust", d) => Default::Rust(d),
                            ("kotlin", d) => Default::Kotlin(d),
                            (k, _) => return Err(format!("`{k}` isn't a default's kind")),
                        };
                        let vararg = f.flag()?;
                        let lambda = if f.rest() {
                            let kind = lambda_kind(f.next()?)?;
                            let inputs = f.list()?;
                            let (output, receiver) = (f.next()?, f.next()?);
                            Some(Lambda { kind, inputs, output, receiver, suspend: f.flag()?, boxed: f.flag()? })
                        } else {
                            None
                        };
                        let Some(p) = pending.as_mut() else { return Err("a `param` before any `item`".to_string()) };
                        p.params.push(Param { rust, kotlin, ty, default, vararg, lambda });
                    }
                    (false, "deref") => this.derefs.push((f.next()?, f.next()?)),
                    (false, "type") => this.types.push((f.next()?, f.next()?)),
                    (false, "generics") => this.generics.push((f.next()?, f.list()?)),
                    (false, "twin") => {
                        let (module, owner, rust, param) = (f.next()?, f.next()?, f.next()?, f.next()?);
                        let (suspending, crossinline) = (f.list()?, f.list()?);
                        this.twin_bounds.push(TwinBound { krate, module, owner, rust, param, suspending, crossinline });
                    }
                    (false, "fn-bounds") => {
                        let (module, owner, rust) = (f.next()?, f.next()?, f.next()?);
                        let n = f.count()?;
                        let pairs = (0..n).map(|_| Ok((f.next()?, f.next()?))).collect::<Result<Vec<_>, String>>()?;
                        this.fn_bounds.push((krate, module, owner, rust, leak_slice(pairs)));
                    }
                    (false, "alias") => this.aliases.push((f.next()?, f.next()?)),
                    (false, "base") => {
                        let (kotlin, rust, open, value) = (f.next()?, f.next()?, f.flag()?, f.next()?);
                        let (required, params, assoc) = (f.list()?, f.list()?, f.list()?);
                        this.bases.push(Base { kotlin, rust, open, required, value, params, assoc });
                    }
                    (false, "param-bounds") => {
                        let name = f.next()?;
                        let n = f.count()?;
                        let each = (0..n).map(|_| f.list()).collect::<Result<Vec<_>, String>>()?;
                        this.param_bounds.push((name, leak_slice(each)));
                    }
                    (false, "subtype") => this.subtypes.push((f.next()?, f.next()?)),
                    (false, "thread-safe") => this.thread_safe.push(f.next()?),
                    (false, "supertraits-only") => this.supertraits_only.push(f.next()?),
                    (false, "package") => this.packages.push((f.next()?, krate)),
                    (false, "outside") => this.outside.push((f.next()?, krate, f.next()?)),
                    (false, "copy") => this.copy.push(f.next()?),
                    (false, "module") => this.modules.push((f.next()?, krate, f.next()?)),
                    (true, "library") => {
                        let (krate, library, feature) = (f.next()?, f.next()?, f.next()?);
                        this.libraries.push(Library { krate, library, feature, gated: f.flag()? });
                    }
                    (true, "pick") => this.prelude_picks.push((f.next()?, f.next()?)),
                    (true, "catalog") => this.catalog.push((f.next()?, f.next()?)),
                    (true, "icon-theme") => this.icon_themes.push((f.next()?, f.next()?, f.flag()?)),
                    (true, "icon-core") => this.icon_core.push((f.next()?, f.next()?)),
                    _ => return Err(format!("an unknown record `{record}`")),
                }
                Ok(())
            };
            if record != "param" {
                flush(&mut pending, &mut self.items);
            }
            read(&mut f, self, &mut pending).map_err(|e| format!("line {}: {e}", n + 1))?;
        }
        flush(&mut pending, &mut self.items);
        Ok(())
    }

    /// Sorted as the index's order is (each fragment's items are in it already: a stable sort keeps them so), the
    /// facts two fragments say once.
    pub fn settle(&mut self) {
        self.items.sort_by(|a, b| {
            (a.kotlin, a.krate, a.module, a.owner, a.rust).cmp(&(b.kotlin, b.krate, b.module, b.owner, b.rust))
        });
        fn set<T: Ord>(v: &mut Vec<T>) {
            v.sort();
            v.dedup();
        }
        set(&mut self.derefs);
        set(&mut self.types);
        set(&mut self.generics);
        set(&mut self.aliases);
        set(&mut self.param_bounds);
        set(&mut self.subtypes);
        set(&mut self.thread_safe);
        set(&mut self.supertraits_only);
        set(&mut self.packages);
        set(&mut self.outside);
        set(&mut self.copy);
        set(&mut self.modules);
        set(&mut self.importable);
        set(&mut self.prelude_picks);
        set(&mut self.catalog);
        set(&mut self.icon_themes);
        set(&mut self.icon_core);
        set(&mut self.crates);
        self.twin_bounds.sort_by_key(|b| (b.krate, b.module, b.owner, b.rust, b.param));
        self.twin_bounds.dedup();
        self.fn_bounds.sort_by_key(|b| (b.0, b.1, b.2, b.3));
        self.fn_bounds.dedup();
        self.bases.sort_by_key(|b| (b.kotlin, b.rust));
        self.bases.dedup();
        self.libraries.sort_by_key(|l| l.krate);
        self.libraries.dedup();
    }
}
