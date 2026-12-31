//! (stage 20) The names the umbrella's prelude really brings into scope, read from the sources with syn (nothing
//! compiled): its `pub use`s by name, and its globs (`pub use kompoz_ui::*`, `pub use kompoz_material3::prelude::*`)
//! followed into the module they name — its public items, its own `pub use`s by name, and its globs in turn, within
//! the crate or into another workspace crate. Items behind any `#[cfg]` count (every feature on); items a macro
//! makes aren't seen.
//!
//! The Kotlin syntax names a KompozR type bare (`clipboard: ClipboardManager`), as Compose code does, and the
//! generated Rust finds it through the prelude: a type of a crate's Kotlin package that the prelude doesn't bring is
//! "cannot find type" in rustc. `cargo xtask kotlin-index` checks that every type of the packages is reachable so.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// A module's file and the directory its child modules' files are in.
struct ModuleFile {
    items: Vec<syn::Item>,
    dir: PathBuf,
}

/// The source directory of a workspace crate (`kompoz_ui` → `crates/core/kompoz-ui/src`), if there is one.
fn crate_src(root: &Path, krate: &str) -> Option<PathBuf> {
    let dir = krate.replace('_', "-");
    ["crates/core", "crates/libs"].iter().map(|base| root.join(base).join(&dir).join("src")).find(|p| p.is_dir())
}

thread_local! {
    /// The files already parsed (each crate's modules are read again for every module under them).
    static PARSED: std::cell::RefCell<std::collections::HashMap<PathBuf, Vec<syn::Item>>> = Default::default();
}

fn parse(path: &Path) -> Result<Vec<syn::Item>, String> {
    if let Some(items) = PARSED.with(|p| p.borrow().get(path).cloned()) {
        return Ok(items);
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let items = syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?.items;
    PARSED.with(|p| p.borrow_mut().insert(path.to_path_buf(), items.clone()));
    Ok(items)
}

/// The module `path` of a crate whose root file is `src/lib.rs` (none: no such module, a private one too).
fn module(src: &Path, path: &[String]) -> Result<Option<ModuleFile>, String> {
    let mut m = ModuleFile { items: parse(&src.join("lib.rs"))?, dir: src.to_path_buf() };
    for seg in path {
        let Some(found) = m.items.iter().find_map(|i| match i {
            syn::Item::Mod(md) if unraw(&md.ident) == *seg => Some(md.clone()),
            _ => None,
        }) else {
            return Ok(None);
        };
        let dir = m.dir.join(seg);
        m = match &found.content {
            Some((_, items)) => ModuleFile { items: items.clone(), dir },
            None => {
                let file = m.dir.join(format!("{seg}.rs"));
                let file = if file.is_file() { file } else { dir.join("mod.rs") };
                if !file.is_file() {
                    return Ok(None);
                }
                ModuleFile { items: parse(&file)?, dir }
            }
        };
    }
    Ok(Some(m))
}

/// The names `krate`'s module `path` makes public, its globs followed (`seen`: the modules already read).
fn module_names(
    root: &Path,
    krate: &str,
    path: &[String],
    seen: &mut BTreeSet<(String, Vec<String>)>,
    out: &mut BTreeSet<String>,
) -> Result<(), String> {
    if !seen.insert((krate.to_string(), path.to_vec())) {
        return Ok(());
    }
    let Some(src) = crate_src(root, krate) else { return Ok(()) };
    let Some(m) = module(&src, path)? else { return Ok(()) };
    let public = |v: &syn::Visibility| matches!(v, syn::Visibility::Public(_));
    for item in &m.items {
        let ident = match item {
            syn::Item::Struct(i) if public(&i.vis) => Some(&i.ident),
            syn::Item::Enum(i) if public(&i.vis) => Some(&i.ident),
            syn::Item::Trait(i) if public(&i.vis) => Some(&i.ident),
            syn::Item::Type(i) if public(&i.vis) => Some(&i.ident),
            syn::Item::Union(i) if public(&i.vis) => Some(&i.ident),
            syn::Item::Fn(i) if public(&i.vis) => Some(&i.sig.ident),
            syn::Item::Const(i) if public(&i.vis) => Some(&i.ident),
            syn::Item::Static(i) if public(&i.vis) => Some(&i.ident),
            syn::Item::Use(u) if public(&u.vis) => {
                let mut uses = Vec::new();
                use_tree(&u.tree, &mut Vec::new(), &mut uses);
                for (prefix, name) in uses {
                    match name {
                        Some(n) => {
                            out.insert(n);
                        }
                        None => {
                            // (a glob: of this crate's module — `crate::`, `self::`, `super::`, a child's name — or of
                            // another crate's)
                            let Some(first) = prefix.first() else { continue };
                            let (target_crate, target): (String, Vec<String>) = match first.as_str() {
                                "crate" => (krate.to_string(), prefix[1..].to_vec()),
                                "self" => (krate.to_string(), [path, &prefix[1..]].concat()),
                                "super" => {
                                    let up = &path[..path.len().saturating_sub(1)];
                                    (krate.to_string(), [up, &prefix[1..]].concat())
                                }
                                f if f.starts_with("kompoz") && crate_src(root, f).is_some() && f != krate => {
                                    (f.to_string(), prefix[1..].to_vec())
                                }
                                _ => (krate.to_string(), [path, &prefix[..]].concat()),
                            };
                            module_names(root, &target_crate, &target, seen, out)?;
                        }
                    }
                }
                None
            }
            _ => None,
        };
        if let Some(i) = ident {
            out.insert(unraw(i));
        }
    }
    Ok(())
}

/// A `use` tree's leaves: (the path before it, its name — the rename's — or none for a glob).
fn use_tree(tree: &syn::UseTree, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, Option<String>)>) {
    match tree {
        syn::UseTree::Path(p) => {
            prefix.push(unraw(&p.ident));
            use_tree(&p.tree, prefix, out);
            prefix.pop();
        }
        syn::UseTree::Name(n) => out.push((prefix.clone(), Some(unraw(&n.ident)))),
        syn::UseTree::Rename(r) => out.push((prefix.clone(), Some(unraw(&r.rename)))),
        syn::UseTree::Glob(_) => out.push((prefix.clone(), None)),
        syn::UseTree::Group(g) => g.items.iter().for_each(|t| use_tree(t, prefix, out)),
    }
}

/// (stage 20) Every public module of a workspace crate (`::`-separated; the root is empty) whose every module on
/// the way is public, with the names it makes public (its own items, its `pub use`s, its globs followed): where a
/// path from outside the crate reaches each of the crate's public items (`kompoz_ui::window::Dialog`, defined in the
/// private `window::dialog`).
pub(crate) fn public_modules(root: &Path, krate: &str) -> Result<Vec<(String, BTreeSet<String>)>, String> {
    let mut out = Vec::new();
    if crate_src(root, krate).is_some() {
        walk_public(root, krate, &mut Vec::new(), &mut out)?;
    }
    Ok(out)
}

fn walk_public(
    root: &Path,
    krate: &str,
    path: &mut Vec<String>,
    out: &mut Vec<(String, BTreeSet<String>)>,
) -> Result<(), String> {
    let Some(src) = crate_src(root, krate) else { return Ok(()) };
    let Some(m) = module(&src, path)? else { return Ok(()) };
    let mut names = BTreeSet::new();
    module_names(root, krate, path, &mut BTreeSet::new(), &mut names)?;
    out.push((path.join("::"), names));
    for item in &m.items {
        if let syn::Item::Mod(md) = item
            && matches!(md.vis, syn::Visibility::Public(_))
        {
            path.push(unraw(&md.ident));
            walk_public(root, krate, path, out)?;
            path.pop();
        }
    }
    Ok(())
}

/// (stage 20) The public module a path from outside the crate names an item `name` defined in module `defined` by
/// (`window` for `Dialog` of the private `window::dialog`), of `modules` ([`public_modules`]): its own module where
/// that is public, else the nearest module above it that makes the name public, else the shortest of any; none
/// where no public module has it.
pub(crate) fn public_module_of<'m>(
    name: &str,
    defined: &str,
    modules: &'m [(String, BTreeSet<String>)],
) -> Option<&'m str> {
    let within = |m: &str| m.is_empty() || defined == m || defined.starts_with(&format!("{m}::"));
    let having = || modules.iter().filter(|(_, names)| names.contains(name)).map(|(m, _)| m.as_str());
    having()
        .filter(|m| within(m))
        .max_by_key(|m| if m.is_empty() { 0 } else { m.split("::").count() })
        .or_else(|| having().min_by_key(|m| (if m.is_empty() { 0 } else { m.split("::").count() }, *m)))
}

/// Every name the umbrella's prelude (`pub mod prelude` of `lib`, the umbrella's `lib.rs`) brings into scope.
pub(crate) fn prelude_names(root: &Path, lib: &str) -> Result<BTreeSet<String>, String> {
    let file = syn::parse_file(lib).map_err(|e| format!("the umbrella's lib.rs: {e}"))?;
    let mut out = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for item in &file.items {
        let syn::Item::Mod(m) = item else { continue };
        if m.ident != "prelude" {
            continue;
        }
        let Some((_, items)) = &m.content else { continue };
        for it in items {
            let syn::Item::Use(u) = it else { continue };
            let mut uses = Vec::new();
            use_tree(&u.tree, &mut Vec::new(), &mut uses);
            for (prefix, name) in uses {
                match (name, prefix.split_first()) {
                    (Some(n), _) => {
                        out.insert(n);
                    }
                    (None, Some((krate, path))) => module_names(root, krate, path, &mut seen, &mut out)?,
                    (None, None) => {}
                }
            }
        }
    }
    Ok(out)
}

// ---- What a crate exports: the items a path from outside it reaches ----

/// A `use` leaf of a module: the path before it and, for a name, (the name it imports, the name it is imported as);
/// none for a glob.
struct UseLeaf {
    public: bool,
    prefix: Vec<String>,
    name: Option<(String, String)>,
}

/// A module of a crate, as [`Exports`] reads it.
#[derive(Default)]
struct ModuleItems {
    /// Whether it and every module on the way to it is public.
    public: bool,
    /// The items it defines (types, traits, functions, constants, statics), by name: whether one of them is `pub`.
    defs: BTreeMap<String, bool>,
    uses: Vec<UseLeaf>,
    children: BTreeSet<String>,
}

/// (stage 21) What a crate's sources export: the items a path from outside the crate reaches — defined `pub` in a
/// public module (every module on the way public), or re-exported by a public module's `pub use` (by name or by a
/// glob, through any chain of `use`s within the crate). A `pub` item of a private module that nothing re-exports
/// (kompoz-trash's `mod recycle_info;` and its `pub fn parse`, a test module's helpers) isn't the crate's API, and
/// the Kotlin syntax mustn't name it. Read from the sources the Kotlin index reads; items behind any `#[cfg]` count.
#[derive(Default)]
pub(crate) struct Exports {
    modules: BTreeMap<Vec<String>, ModuleItems>,
}

impl Exports {
    /// A file module of the crate: its path (the root's empty), whether it is public all the way, its items (its
    /// inline modules read too).
    pub(crate) fn add_file(&mut self, module: &[String], public: bool, items: &[syn::Item]) {
        if let Some((name, parent)) = module.split_last() {
            self.modules.entry(parent.to_vec()).or_default().children.insert(name.clone());
        }
        self.add(module.to_vec(), public, items);
    }

    fn add(&mut self, module: Vec<String>, public: bool, items: &[syn::Item]) {
        let is_pub = |v: &syn::Visibility| matches!(v, syn::Visibility::Public(_));
        let mut inline = Vec::new();
        let m = self.modules.entry(module.clone()).or_default();
        m.public = public;
        for item in items {
            let def = match item {
                syn::Item::Struct(i) => Some((&i.ident, &i.vis)),
                syn::Item::Enum(i) => Some((&i.ident, &i.vis)),
                syn::Item::Trait(i) => Some((&i.ident, &i.vis)),
                syn::Item::Type(i) => Some((&i.ident, &i.vis)),
                syn::Item::Union(i) => Some((&i.ident, &i.vis)),
                syn::Item::Fn(i) => Some((&i.sig.ident, &i.vis)),
                syn::Item::Const(i) => Some((&i.ident, &i.vis)),
                syn::Item::Static(i) => Some((&i.ident, &i.vis)),
                syn::Item::Use(u) => {
                    let mut leaves = Vec::new();
                    use_leaves(&u.tree, &mut Vec::new(), &mut leaves);
                    for (prefix, name) in leaves {
                        m.uses.push(UseLeaf { public: is_pub(&u.vis), prefix, name });
                    }
                    None
                }
                syn::Item::Mod(md) => {
                    let name = unraw(&md.ident);
                    m.children.insert(name.clone());
                    // (a module is an item too: a `pub use` re-exports one, `pub use press::PressInteraction`)
                    *m.defs.entry(name.clone()).or_default() |= is_pub(&md.vis);
                    if let Some((_, inner)) = &md.content {
                        inline.push((name, is_pub(&md.vis), inner));
                    }
                    None
                }
                _ => None,
            };
            if let Some((ident, vis)) = def {
                *m.defs.entry(unraw(ident)).or_default() |= is_pub(vis);
            }
        }
        for (name, is_pub, inner) in inline {
            let mut path = module.clone();
            path.push(name);
            self.add(path, public && is_pub, inner);
        }
    }

    /// The module a `use` path's module part names from the module `from` (`crate::a`, `self::a`, `super::a`, a
    /// child's `a`); none for another crate's (or a type's: an enum's variants).
    fn resolve(&self, from: &[String], prefix: &[String]) -> Option<Vec<String>> {
        let mut at: Vec<String> = from.to_vec();
        for (i, seg) in prefix.iter().enumerate() {
            let leading = prefix[..i].iter().all(|s| s == "super" || s == "self");
            match seg.as_str() {
                "crate" if i == 0 => at.clear(),
                "self" if i == 0 => {}
                "super" if leading => {
                    at.pop()?;
                }
                _ if self.modules.get(&at).is_some_and(|m| m.children.contains(seg)) => at.push(seg.clone()),
                // (a module a `use` of the module names: `use crate::model;`, or a glob of an ancestor's)
                _ if i == 0 => at = self.imported_module(from, seg)?,
                _ => return None,
            }
        }
        Some(at)
    }

    /// The module of the crate that a `use` of the module `from` names `name` by (`use crate::a::model;`, `use
    /// super::*` of a parent with a child `name`).
    fn imported_module(&self, from: &[String], name: &str) -> Option<Vec<String>> {
        let m = self.modules.get(from)?;
        m.uses.iter().find_map(|u| {
            // (a `use` path starting at the crate or above the module, never at the module itself: no cycle)
            let anchored = matches!(u.prefix.first().map(String::as_str), Some("crate" | "super"));
            match &u.name {
                Some((source, alias)) if alias == name && anchored => {
                    let mut path = u.prefix.clone();
                    path.push(source.clone());
                    self.resolve(from, &path)
                }
                None if anchored => {
                    let target = self.resolve(from, &u.prefix)?;
                    let child = self.modules.get(&target)?.children.contains(name);
                    child.then(|| [target, vec![name.to_string()]].concat())
                }
                _ => None,
            }
        })
    }

    /// The module defining the item the name `name` names in the module `from` (by its definition, a `use`, a glob),
    /// within the crate; `public`: only by what the module makes public.
    fn defining(
        &self,
        from: &[String],
        name: &str,
        public: bool,
        seen: &mut BTreeSet<(Vec<String>, String, bool)>,
    ) -> Option<(Vec<String>, String)> {
        if !seen.insert((from.to_vec(), name.to_string(), public)) {
            return None;
        }
        let m = self.modules.get(from)?;
        if m.defs.get(name).is_some_and(|p| *p || !public) {
            return Some((from.to_vec(), name.to_string()));
        }
        for u in m.uses.iter().filter(|u| u.public || !public) {
            let Some(target) = self.resolve(from, &u.prefix) else { continue };
            let found = match &u.name {
                Some((source, alias)) if alias == name => self.defining(&target, source, false, seen),
                Some(_) => None,
                // (a glob brings what the module makes public; an ancestor's, `use super::*`, every name of it)
                None => self.defining(&target, name, !from.starts_with(&target), seen),
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// Whether a path from outside the crate reaches the item `name` defined in the module `module` (by its name, or
    /// by a name a `use … as` gives it).
    pub(crate) fn exported(&self, module: &[String], name: &str) -> bool {
        if self.modules.get(module).is_some_and(|m| m.defs.get(name) == Some(&true)) && self.reached(module) {
            return true;
        }
        let mut names = BTreeSet::from([name.to_string()]);
        loop {
            let renames: Vec<String> = self
                .modules
                .values()
                .flat_map(|m| &m.uses)
                .filter_map(|u| u.name.as_ref())
                .filter(|(source, alias)| names.contains(source) && !names.contains(alias))
                .map(|(_, alias)| alias.clone())
                .collect();
            if renames.is_empty() {
                break;
            }
            names.extend(renames);
        }
        let target = (module.to_vec(), name.to_string());
        self.modules.iter().filter(|(_, m)| m.public).any(|(path, _)| {
            names.iter().any(|n| self.defining(path, n, true, &mut BTreeSet::new()).as_ref() == Some(&target))
        })
    }

    /// Whether a path from outside the crate reaches the module `module`: public all the way, or re-exported (an
    /// item of its parent's that is exported).
    fn reached(&self, module: &[String]) -> bool {
        self.modules.get(module).is_some_and(|m| m.public)
            || module.split_last().is_some_and(|(name, parent)| self.exported(parent, name))
    }
}

fn unraw(ident: &syn::Ident) -> String {
    ident.to_string().trim_start_matches("r#").to_string()
}

/// A `use` tree's leaves: (the path before it, (the name imported, the name it is imported as) or none for a glob).
fn use_leaves(tree: &syn::UseTree, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, Option<(String, String)>)>) {
    match tree {
        syn::UseTree::Path(p) => {
            prefix.push(unraw(&p.ident));
            use_leaves(&p.tree, prefix, out);
            prefix.pop();
        }
        syn::UseTree::Name(n) => out.push((prefix.clone(), Some((unraw(&n.ident), unraw(&n.ident))))),
        syn::UseTree::Rename(r) => out.push((prefix.clone(), Some((unraw(&r.ident), unraw(&r.rename))))),
        syn::UseTree::Glob(_) => out.push((prefix.clone(), None)),
        syn::UseTree::Group(g) => g.items.iter().for_each(|t| use_leaves(t, prefix, out)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exports of a crate of inline modules (`lib.rs`'s text).
    fn exports_of(lib: &str) -> Exports {
        let mut e = Exports::default();
        e.add_file(&[], true, &syn::parse_file(lib).unwrap().items);
        e
    }

    fn m(path: &str) -> Vec<String> {
        path.split("::").filter(|s| !s.is_empty()).map(String::from).collect()
    }

    #[test]
    fn a_private_modules_item_is_exported_only_when_a_public_module_re_exports_it() {
        let e = exports_of(
            "mod recycle_info { pub fn parse() {} pub struct RecycleInfo; }
             mod tests { use super::*; pub fn helper() {} }
             mod model { pub struct Block; pub fn render() {} pub fn inner() {} }
             mod deep { pub mod a { pub fn deep_fn() {} } }
             mod globbed { pub fn by_glob() {} fn private_one() {} }
             mod executor { pub async fn r#yield() {} pub fn r#type() {} }
             mod press { pub mod PressInteraction { pub struct Press; } pub mod Hidden { pub struct Gone; } }
             pub mod interaction { pub use crate::press::PressInteraction; }
             pub mod parser { pub fn parse() {} }
             pub mod facade { pub use crate::deep::a::deep_fn as renamed; }
             pub use model::{Block, render};
             pub use self::globbed::*;
             pub use executor::r#yield;
             pub fn root_fn() {}
             pub(crate) fn crate_only() {}",
        );
        // (a private module's item nothing re-exports, a test module's: not exported; the public module's of the
        // same name is)
        assert!(!e.exported(&m("recycle_info"), "parse"));
        assert!(!e.exported(&m("recycle_info"), "RecycleInfo"));
        assert!(!e.exported(&m("tests"), "helper"));
        assert!(e.exported(&m("parser"), "parse"));
        // (re-exported by name, by a rename in a public module, by a glob; not what the glob doesn't reach)
        assert!(e.exported(&m("model"), "Block"));
        assert!(e.exported(&m("model"), "render"));
        assert!(!e.exported(&m("model"), "inner"));
        assert!(e.exported(&m("deep::a"), "deep_fn"));
        assert!(e.exported(&m("globbed"), "by_glob"));
        assert!(!e.exported(&m("globbed"), "private_one"));
        // (a raw identifier re-exported: by its name, as its definition is — not one nothing re-exports)
        assert!(e.exported(&m("executor"), "yield"));
        assert!(!e.exported(&m("executor"), "type"));
        // (a private module's module re-exported, and its items with it; not one nothing re-exports)
        assert!(e.exported(&m("press"), "PressInteraction"));
        assert!(e.exported(&m("press::PressInteraction"), "Press"));
        assert!(!e.exported(&m("press::Hidden"), "Gone"));
        assert!(e.exported(&m(""), "root_fn"));
        assert!(!e.exported(&m(""), "crate_only"));
    }

    #[test]
    fn the_preludes_names_are_followed_through_its_globs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let lib = fs::read_to_string(root.join("crates/core/kompoz/src/lib.rs")).unwrap();
        let names = prelude_names(root, &lib).unwrap();
        // (by name; kompoz_ui's root's own `pub use`; foundation's prelude's `pub use` of kompoz_ui's module; a
        // glob of foundation's prelude and its module's own items)
        for n in ["LocalClipboardManager", "Modifier", "DragAndDropEvent", "Row", "Column"] {
            assert!(names.contains(n), "{n}");
        }
        // (kompoz_ui::platform's type no glob reaches: the Kotlin syntax names it by its path)
        assert!(!names.contains("ClipboardManager"));
        // (stage 20: neither are window's Dialog and Popup, defined in its private modules)
        for n in ["Dialog", "DialogProperties", "Popup", "PopupProperties"] {
            assert!(!names.contains(n), "{n}");
        }
    }

    #[test]
    fn public_items_are_reached_through_public_modules() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let modules = public_modules(root, "kompoz_ui").unwrap();
        // (no private module: `window::dialog` isn't one)
        assert!(modules.iter().any(|(m, _)| m == "window"));
        assert!(!modules.iter().any(|(m, _)| m == "window::dialog"));
        // (an item of a private module by the public one re-exporting it; of a public module, that one)
        assert_eq!(public_module_of("Dialog", "window::dialog", &modules), Some("window"));
        assert_eq!(public_module_of("PopupProperties", "window::popup", &modules), Some("window"));
        assert_eq!(public_module_of("ClipboardManager", "platform", &modules), Some("platform"));
        assert_eq!(public_module_of("NoSuchItem", "window", &modules), None);
    }
}
