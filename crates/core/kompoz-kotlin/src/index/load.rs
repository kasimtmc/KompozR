//! (stage 20 WP-IDX) The index as the crate being compiled sees it: the fragments of the libraries it depends on
//! (`kompoz-index/kotlin.txt` of each, the umbrella's `umbrella.txt`; their format and how they are found:
//! kompoz-api-index), read once per process and merged in the index's order — what the tables of [`super`] are.
//! A library's fragment is read by its one parser, kompoz-api-index's `fragment` (as a reader: a library may be
//! written for a newer KompozR, whose new kinds of record are left out).

use super::*;
use kompoz_api_index::fragment::{self, Field, Record};
use kompoz_api_index::{discover, packages, unescape};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The merged index.
#[derive(Debug, Default)]
pub struct Index {
    pub items: Vec<Item>,
    pub derefs: Vec<(&'static str, &'static str)>,
    pub types: Vec<(&'static str, &'static str)>,
    /// (stage 20) The crate of each of [`Self::types`]: (Kotlin, crate, Rust).
    pub type_crates: Vec<(&'static str, &'static str, &'static str)>,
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
    /// (stage 20, format 1.3) The types that are Kotlin exceptions (`exception`).
    pub exceptions: Vec<&'static str>,
    /// (stage 20) The Kotlin classes the exceptions are thrown as, each with its type (`exception`'s classes):
    /// `("ClientRequestException", "HttpException")`.
    pub exception_classes: Vec<(&'static str, &'static str)>,
    /// (stage 20, format 1.3) The types a call gives that Kotlin awaits, and their outputs (`into-future`).
    pub into_futures: Vec<(&'static str, &'static str)>,
    /// (stage 20, format 1.3) Traits' associated types of the types implementing them: (type, trait, name, target)
    /// (`assoc-type`).
    pub assoc_types: Vec<(&'static str, &'static str, &'static str, &'static str)>,
    /// (stage 20) The public items the umbrella's prelude brings into scope, by the public module a path reaches
    /// them by: (name, crate, module).
    pub modules: Vec<(&'static str, &'static str, &'static str)>,
    /// (stage 20) The modules of each crate a Kotlin import may name ([`kompoz_api_index::importable_module`]):
    /// (crate, module).
    pub importable: Vec<(&'static str, &'static str)>,
    /// (stage 20) The Kotlin packages the libraries that aren't KompozR's own declare (`kotlin-package`): (package,
    /// crate, module — empty for the crate's own package), sorted. Those of the build's libraries the crate being
    /// compiled doesn't depend on too.
    pub kotlin_packages: Vec<(&'static str, &'static str, &'static str)>,
    /// (stage 20) The libraries the fragments' crates are, as their packages name them: (crate, `example-charts`).
    pub library_names: Vec<(&'static str, &'static str)>,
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
    /// (stage 20) Each library's documentation for the editors (`kompoz-index/docs.txt` beside its fragment), read
    /// when a tool first asks for one of its items' ([`Index::docs`]); a build never reads it.
    pub docs: Vec<CrateDocs>,
    /// (stage 20) The items by (owner, Rust name), made when first asked for ([`Index::item_of`]).
    by_owner: OnceLock<HashMap<(&'static str, &'static str), usize>>,
    /// What went wrong finding or reading the fragments.
    pub errors: Vec<String>,
}

/// (stage 20) Where a library's documentation for the editors is, and what was read of it (kompoz-api-index's
/// `docs`): nothing until a tool asks ([`Index::docs`]).
#[derive(Debug)]
pub struct CrateDocs {
    pub krate: &'static str,
    /// The package's directory (its `kompoz-index/` holds the file).
    pub dir: PathBuf,
    read: OnceLock<Option<kompoz_api_index::docs::Docs>>,
}

impl CrateDocs {
    pub fn new(krate: &'static str, dir: PathBuf) -> CrateDocs {
        CrateDocs { krate, dir, read: OnceLock::new() }
    }

    /// The crate's documentation given (a tool's or a test's own, not read from the package).
    pub fn given(krate: &'static str, docs: kompoz_api_index::docs::Docs) -> CrateDocs {
        let read = OnceLock::new();
        let _ = read.set(Some(docs));
        CrateDocs { krate, dir: PathBuf::new(), read }
    }

    /// The file read (once): none where the package has none, or it doesn't read (a newer major's: left out, as the
    /// editor can show the items without it).
    pub fn get(&self) -> Option<&kompoz_api_index::docs::Docs> {
        self.read
            .get_or_init(|| {
                let path = self.dir.join(kompoz_api_index::DIR).join(kompoz_api_index::DOCS);
                let text = std::fs::read_to_string(path).ok()?;
                kompoz_api_index::docs::read(&text, kompoz_api_index::docs::Mode::Reader).ok()
            })
            .as_ref()
    }
}

/// A crate of a library: of the umbrella's (`kompoz_media_player` of `media`), or (stage 20) a third party's library
/// the build has that the crate being compiled doesn't depend on (`example_charts` of `example-charts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Library {
    pub krate: &'static str,
    /// The library's name (`media`; a third party's package, `example-charts`).
    pub library: &'static str,
    /// The umbrella's feature enabling it (`media`); `-` for the core, and for a third party's.
    pub feature: &'static str,
    /// The umbrella has the feature (else the library is always there).
    pub gated: bool,
}

impl Library {
    /// Whether it is a library that isn't KompozR's own: one an app depends on by itself, not by a feature of the
    /// umbrella.
    pub fn third_party(&self) -> bool {
        !packages::own_crate(self.krate)
    }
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

/// A field of a fragment kept for the process.
fn kept(f: Field<'static>) -> &'static str {
    match f {
        Field::Borrowed(b) => b,
        Field::Owned(o) => leak(o),
    }
}

/// A field of a fragment kept for the process, the record keeping it too.
fn kept_ref(f: &Field<'static>) -> &'static str {
    match f {
        Field::Borrowed(b) => b,
        Field::Owned(o) => leak(o.clone()),
    }
}

/// A list of fields kept for the process.
fn kept_list(list: Vec<Field<'static>>) -> &'static [&'static str] {
    leak_slice(list.into_iter().map(kept).collect())
}

/// A record's fields, read in order (the umbrella's fragment's).
struct Fields(std::str::Split<'static, char>);

impl Fields {
    fn next(&mut self) -> Result<&'static str, String> {
        self.0.next().map(field).ok_or_else(|| "a field missing".to_string())
    }

    fn flag(&mut self) -> Result<bool, String> {
        match self.next()? {
            "0" => Ok(false),
            "1" => Ok(true),
            f => Err(format!("`{f}` isn't a flag")),
        }
    }
}

/// An item being read, its parameters to come.
struct Pending {
    item: Item,
    params: Vec<Param>,
}

impl Index {
    /// (stage 20) The documentation of the crate `krate` for the editors, read when first asked for (none where its
    /// package has none).
    pub fn docs(&self, krate: &str) -> Option<&kompoz_api_index::docs::Docs> {
        self.docs.iter().find(|d| d.krate == krate)?.get()
    }

    /// (stage 20) The item `rust` of the type `owner` (empty: a free item, not a trait's method), by a table made when
    /// first asked for: what a Rust path a default or a documentation names is in Kotlin.
    pub fn item_of(&self, owner: &str, rust: &str) -> Option<&Item> {
        let map = self.by_owner.get_or_init(|| {
            let mut map = HashMap::new();
            for (n, i) in self.items.iter().enumerate() {
                if i.kind == Kind::Overload || (i.owner.is_empty() && !i.via.is_empty()) {
                    continue;
                }
                map.entry((i.owner, i.rust)).or_insert(n);
            }
            map
        });
        map.get(&(owner, rust)).map(|n| &self.items[*n])
    }

    /// The fragments the crate being compiled sees (kompoz-api-index's `discover::current`); with the feature
    /// `workspace-index` (KompozR's own tests and tools), every fragment of the workspace this crate is in.
    pub fn current() -> Index {
        #[cfg(any(test, feature = "workspace-index"))]
        {
            Index::workspace()
        }
        #[cfg(not(any(test, feature = "workspace-index")))]
        {
            match (discover::current(), discover::current_graph()) {
                (Ok(found), graph) => Index::read_in(found, graph.unwrap_or_default()),
                (Err(e), _) => Index { errors: vec![e.to_string()], ..Index::default() },
            }
        }
    }

    /// Every fragment of the workspace of this crate's sources, and (stage 20) those the crate cargo is compiling
    /// depends on that the walk of the workspace's tree doesn't reach (KompozR's tests' stand-in for a third
    /// party's library, below the umbrella's tests): the workspace's index never hides what a crate depends on.
    pub fn workspace() -> Index {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut found = discover::in_tree(&root);
        if let Ok(own) = discover::current() {
            let same = |a: &Path, b: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
                (Ok(a), Ok(b)) => a == b,
                _ => a == b,
            };
            for p in own {
                if !found.iter().any(|f| same(&f.dir, &p.dir)) {
                    found.push(p.clone());
                }
            }
        }
        Index::read(&found)
    }

    /// The fragments of the packages the package in `dir` depends on (a tool's, for the project it works in).
    pub fn for_package(dir: &Path) -> Index {
        match discover::for_package(dir) {
            Ok(found) => Index::read_in(&found, &discover::in_graph(dir).unwrap_or_default()),
            Err(e) => Index { errors: vec![e], ..Index::default() },
        }
    }

    /// The fragments of `packages`, merged.
    pub fn read(packages: &[discover::Found]) -> Index {
        Index::read_in(packages, &[])
    }

    /// The fragments of `packages` merged, in a build of `graph`'s packages: (stage 20) a library of the graph that
    /// isn't KompozR's own and isn't among `packages` — one the crate being compiled doesn't depend on, another
    /// crate of its workspace does — is known by its Kotlin packages and their names only ([`Self::add_absent`]),
    /// as the umbrella's libraries the crate hasn't are by the umbrella's catalog.
    pub fn read_in(packages: &[discover::Found], graph: &[discover::Found]) -> Index {
        let mut ix = Index::default();
        let text_of = |path: &Path, ix: &mut Index| match std::fs::read_to_string(path) {
            Ok(text) => Some(leak(text)),
            Err(e) => {
                ix.errors.push(format!("{}: {e}", path.display()));
                None
            }
        };
        for p in packages {
            for (file, umbrella) in [(kompoz_api_index::KOTLIN, false), (kompoz_api_index::UMBRELLA, true)] {
                let Some(path) = p.fragment(file) else { continue };
                let Some(text) = text_of(&path, &mut ix) else { continue };
                let added = if umbrella { ix.add_umbrella(text) } else { ix.add_library(text, &p.package) };
                match added {
                    // ((stage 20) where its documentation is, read only when a tool asks)
                    Ok(()) if !umbrella => {
                        if let Some(krate) = ix.crates.last() {
                            ix.docs.push(CrateDocs::new(krate, p.dir.clone()));
                        }
                    }
                    Ok(()) => {}
                    Err(e) => ix.errors.push(format!("{}: {e}", path.display())),
                }
            }
        }
        // (KompozR's own aren't read: the umbrella's catalog has their names)
        let others = graph.iter().filter(|p| !packages::own_crate(&p.package));
        for p in others.filter(|p| !packages.iter().any(|q| q.dir == p.dir)) {
            let Some(path) = p.fragment(kompoz_api_index::KOTLIN) else { continue };
            let Some(text) = text_of(&path, &mut ix) else { continue };
            if let Err(e) = ix.add_absent(text, &p.package) {
                ix.errors.push(format!("{}: {e}", path.display()));
            }
        }
        ix.settle();
        ix
    }

    /// One fragment's text (`umbrella`: an `umbrella.txt`; else a library's `kotlin.txt`, the library named as its
    /// crate).
    pub fn add(&mut self, text: &'static str, umbrella: bool) -> Result<(), String> {
        if umbrella { self.add_umbrella(text) } else { self.add_library(text, "") }
    }

    /// A library's fragment (`kotlin.txt`), read by kompoz-api-index's parser as a reader; `library`: the
    /// library's name, as its package says it (empty: its crate's). The Kotlin packages it declares must keep the
    /// rules (kompoz-api-index's `packages::check_fragment`): an error else, and its records aren't the index's.
    pub fn add_library(&mut self, text: &'static str, library: &str) -> Result<(), String> {
        let mut reader = fragment::Reader::open(text, fragment::Mode::Reader)?;
        let krate = kept(reader.krate.clone());
        // (its records apart, until the fragment is read whole: one that doesn't read adds nothing)
        let mut own = Index::default();
        let mut pending: Option<Pending> = None;
        let flush = |pending: &mut Option<Pending>, items: &mut Vec<Item>| {
            if let Some(mut p) = pending.take() {
                p.item.params = leak_slice(p.params);
                items.push(p.item);
            }
        };
        let mut declared: Vec<(usize, &'static str, &'static str)> = Vec::new();
        for record in reader.by_ref() {
            let (line, record) = record?;
            if !matches!(record, Record::Param { .. }) {
                flush(&mut pending, &mut own.items);
            }
            // ((stage 20) the module an import may name by the record, the catalog's rule too)
            if let Some(module) = record.importable_module() {
                own.importable.push((krate, kept_ref(module)));
            }
            match record {
                Record::Item { kotlin, rust, kind, module, owner, via, receiver, ret, flags } => {
                    let (kotlin, rust, module, owner) = (kept(kotlin), kept(rust), kept(module), kept(owner));
                    let (via, ret) = (kept(via), kept(ret));
                    let item =
                        Item { kotlin, rust, kind, krate, module, owner, via, receiver, params: &[], ret, flags };
                    pending = Some(Pending { item, params: Vec::new() });
                }
                Record::Param { rust, kotlin, ty, default, vararg, lambda } => {
                    let default = match default {
                        fragment::Default::None => Default::None,
                        fragment::Default::Rust(d) => Default::Rust(kept(d)),
                        fragment::Default::Kotlin(d) => Default::Kotlin(kept(d)),
                    };
                    let lambda = lambda.map(|l| Lambda {
                        kind: l.kind,
                        inputs: kept_list(l.inputs),
                        output: kept(l.output),
                        receiver: kept(l.receiver),
                        suspend: l.suspend,
                        boxed: l.boxed,
                    });
                    let Some(p) = pending.as_mut() else {
                        return Err(format!("line {line}: a `param` before any `item`"));
                    };
                    p.params.push(Param {
                        rust: kept(rust),
                        kotlin: kept(kotlin),
                        ty: kept(ty),
                        default,
                        vararg,
                        lambda,
                    });
                }
                Record::Deref { ty, target } => own.derefs.push((kept(ty), kept(target))),
                Record::Type { kotlin, rust } => {
                    let (kotlin, rust) = (kept(kotlin), kept(rust));
                    own.types.push((kotlin, rust));
                    own.type_crates.push((kotlin, krate, rust));
                }
                Record::Generics { ty, params } => own.generics.push((kept(ty), kept_list(params))),
                Record::Twin { module, owner, rust, param, suspending, crossinline } => {
                    own.twin_bounds.push(TwinBound {
                        krate,
                        module: kept(module),
                        owner: kept(owner),
                        rust: kept(rust),
                        param: kept(param),
                        suspending: kept_list(suspending),
                        crossinline: kept_list(crossinline),
                    })
                }
                Record::FnBounds { module, owner, rust, bounds } => {
                    let pairs = bounds.into_iter().map(|(p, b)| (kept(p), kept(b))).collect();
                    own.fn_bounds.push((krate, kept(module), kept(owner), kept(rust), leak_slice(pairs)));
                }
                Record::Alias { name, target } => own.aliases.push((kept(name), kept(target))),
                Record::Base { kotlin, rust, open, value, required, params, assoc } => own.bases.push(Base {
                    kotlin: kept(kotlin),
                    rust: kept(rust),
                    open,
                    required: kept_list(required),
                    value: kept(value),
                    params: kept_list(params),
                    assoc: kept_list(assoc),
                }),
                Record::ParamBounds { ty, each } => {
                    own.param_bounds.push((kept(ty), leak_slice(each.into_iter().map(kept_list).collect())))
                }
                Record::Subtype { sub, sup } => own.subtypes.push((kept(sub), kept(sup))),
                Record::ThreadSafe(name) => own.thread_safe.push(kept(name)),
                Record::SupertraitsOnly(name) => own.supertraits_only.push(kept(name)),
                Record::Package(name) => own.packages.push((kept(name), krate)),
                Record::Outside { name, module } => own.outside.push((kept(name), krate, kept(module))),
                Record::Copy(name) => own.copy.push(kept(name)),
                Record::Module { name, module } => own.modules.push((kept(name), krate, kept(module))),
                Record::KotlinPackage { package, module } => declared.push((line, kept(package), kept(module))),
                // ((stage 20, format 1.2) a public field: a property read and written as the field)
                Record::Field { kotlin, rust, module, owner, ty } => own.items.push(Item {
                    kotlin: kept(kotlin),
                    rust: kept(rust),
                    kind: Kind::Property,
                    krate,
                    module: kept(module),
                    owner: kept(owner),
                    via: "",
                    receiver: Receiver::Ref,
                    params: &[],
                    ret: kept(ty),
                    flags: flags::FIELD,
                }),
                // ((stage 20, format 1.3) a Kotlin exception, a type Kotlin awaits, an associated type)
                Record::Exception { ty, classes } => {
                    let ty = kept(ty);
                    own.exceptions.push(ty);
                    for class in kept(classes).split(' ').filter(|c| !c.is_empty()) {
                        own.exception_classes.push((class, ty));
                    }
                }
                Record::IntoFuture { ty, output } => own.into_futures.push((kept(ty), kept(output))),
                Record::AssocType { ty, trait_, name, target } => {
                    own.assoc_types.push((kept(ty), kept(trait_), kept(name), kept(target)))
                }
            }
        }
        flush(&mut pending, &mut own.items);
        check_declared(krate, &declared)?;
        own.kotlin_packages.extend(declared.iter().map(|(_, package, module)| (*package, krate, *module)));
        self.crates.push(krate);
        if !library.is_empty() {
            self.library_names.push((krate, leak(library.to_string())));
        }
        self.take(own);
        Ok(())
    }

    /// (stage 20) The fragment of a library the build has that the crate being compiled doesn't depend on, one that
    /// isn't KompozR's own (the umbrella's catalog has those): its Kotlin packages and their names only, each name
    /// the catalog's, the library a [`Library`] of its package's name — so that a use of one says what it needs
    /// ("`LineChart` needs the `example-charts` library"). A fragment declaring no package of its own adds nothing.
    pub fn add_absent(&mut self, text: &'static str, library: &str) -> Result<(), String> {
        let mut reader = fragment::Reader::open(text, fragment::Mode::Reader)?;
        let krate = kept(reader.krate.clone());
        if packages::own_crate(krate) {
            return Ok(());
        }
        let (mut declared, mut names) = (Vec::new(), Vec::new());
        for record in reader.by_ref() {
            match record? {
                (line, Record::KotlinPackage { package, module }) => declared.push((line, kept(package), kept(module))),
                (_, Record::Package(name)) => names.push((kept(name), krate)),
                _ => {}
            }
        }
        check_declared(krate, &declared)?;
        let library = leak(if library.is_empty() { krate.replace('_', "-") } else { library.to_string() });
        self.kotlin_packages.extend(declared.iter().map(|(_, package, module)| (*package, krate, *module)));
        self.library_names.push((krate, library));
        self.libraries.push(Library { krate, library, feature: "-", gated: false });
        self.catalog.extend(names);
        Ok(())
    }

    /// `other`'s records added to this index's (a fragment's, read whole).
    fn take(&mut self, other: Index) {
        self.items.extend(other.items);
        self.derefs.extend(other.derefs);
        self.types.extend(other.types);
        self.type_crates.extend(other.type_crates);
        self.generics.extend(other.generics);
        self.twin_bounds.extend(other.twin_bounds);
        self.fn_bounds.extend(other.fn_bounds);
        self.aliases.extend(other.aliases);
        self.bases.extend(other.bases);
        self.param_bounds.extend(other.param_bounds);
        self.subtypes.extend(other.subtypes);
        self.thread_safe.extend(other.thread_safe);
        self.supertraits_only.extend(other.supertraits_only);
        self.packages.extend(other.packages);
        self.outside.extend(other.outside);
        self.copy.extend(other.copy);
        self.exceptions.extend(other.exceptions);
        self.exception_classes.extend(other.exception_classes);
        self.into_futures.extend(other.into_futures);
        self.assoc_types.extend(other.assoc_types);
        self.modules.extend(other.modules);
        self.importable.extend(other.importable);
        self.kotlin_packages.extend(other.kotlin_packages);
    }

    /// The umbrella's fragment (`umbrella.txt`, written with the umbrella crate by `cargo xtask kotlin-index`).
    pub fn add_umbrella(&mut self, text: &'static str) -> Result<(), String> {
        let mut lines = text.lines().enumerate().filter(|(_, l)| kompoz_api_index::is_record(l));
        let header = kompoz_api_index::UMBRELLA_HEADER;
        match lines.next() {
            Some((_, l)) if l == header => {}
            Some((_, l)) => return Err(format!("`{l}` isn't `{header}` (another version of the format?)")),
            None => return Err("an empty fragment".to_string()),
        }
        if !lines.next().is_some_and(|(_, l)| l.starts_with("crate\t")) {
            return Err("no `crate` line after the header".to_string());
        }
        for (n, line) in lines {
            let mut f = Fields(line.split('\t'));
            let mut read = || -> Result<(), String> {
                match f.next()? {
                    "library" => {
                        let (krate, library, feature) = (f.next()?, f.next()?, f.next()?);
                        self.libraries.push(Library { krate, library, feature, gated: f.flag()? });
                    }
                    "pick" => self.prelude_picks.push((f.next()?, f.next()?)),
                    "catalog" => self.catalog.push((f.next()?, f.next()?)),
                    "icon-theme" => self.icon_themes.push((f.next()?, f.next()?, f.flag()?)),
                    "icon-core" => self.icon_core.push((f.next()?, f.next()?)),
                    record => return Err(format!("an unknown record `{record}`")),
                }
                Ok(())
            };
            read().map_err(|e| format!("line {}: {e}", n + 1))?;
        }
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
        set(&mut self.type_crates);
        set(&mut self.generics);
        set(&mut self.aliases);
        set(&mut self.param_bounds);
        set(&mut self.subtypes);
        set(&mut self.thread_safe);
        set(&mut self.supertraits_only);
        set(&mut self.packages);
        set(&mut self.outside);
        set(&mut self.copy);
        set(&mut self.exceptions);
        self.exception_classes.sort_unstable();
        self.exception_classes.dedup();
        set(&mut self.into_futures);
        set(&mut self.assoc_types);
        set(&mut self.modules);
        set(&mut self.importable);
        set(&mut self.kotlin_packages);
        set(&mut self.library_names);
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
        // ((stage 20) two libraries of the build with one Kotlin package, or one fully-qualified name)
        let clashes = self.package_clashes();
        self.errors.extend(clashes);
    }
}

/// The error of the Kotlin packages a fragment declares that don't keep the rules (kompoz-api-index's
/// `packages::check_fragment`), each with its line.
fn check_declared(krate: &str, declared: &[(usize, &'static str, &'static str)]) -> Result<(), String> {
    let claims: Vec<packages::Declared> =
        declared.iter().map(|(line, package, module)| packages::Declared { line: *line, package, module }).collect();
    let errors = packages::check_fragment(krate, &claims);
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}
