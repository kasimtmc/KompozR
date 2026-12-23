//! (stage 20) The names the umbrella's prelude really brings into scope, read from the sources with syn (nothing
//! compiled): its `pub use`s by name, and its globs (`pub use kompoz_ui::*`, `pub use kompoz_material3::prelude::*`)
//! followed into the module they name — its public items, its own `pub use`s by name, and its globs in turn, within
//! the crate or into another workspace crate. Items behind any `#[cfg]` count (every feature on); items a macro
//! makes aren't seen.
//!
//! The Kotlin syntax names a KompozR type bare (`clipboard: ClipboardManager`), as Compose code does, and the
//! generated Rust finds it through the prelude: a type of a crate's Kotlin package that the prelude doesn't bring is
//! "cannot find type" in rustc. `cargo xtask kotlin-index` checks that every type of the packages is reachable so.

use std::collections::BTreeSet;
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

fn parse(path: &Path) -> Result<Vec<syn::Item>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?.items)
}

/// The module `path` of a crate whose root file is `src/lib.rs` (none: no such module, a private one too).
fn module(src: &Path, path: &[String]) -> Result<Option<ModuleFile>, String> {
    let mut m = ModuleFile { items: parse(&src.join("lib.rs"))?, dir: src.to_path_buf() };
    for seg in path {
        let Some(found) = m.items.iter().find_map(|i| match i {
            syn::Item::Mod(md) if md.ident == seg => Some(md.clone()),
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
            out.insert(i.to_string());
        }
    }
    Ok(())
}

/// A `use` tree's leaves: (the path before it, its name — the rename's — or none for a glob).
fn use_tree(tree: &syn::UseTree, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, Option<String>)>) {
    match tree {
        syn::UseTree::Path(p) => {
            prefix.push(p.ident.to_string());
            use_tree(&p.tree, prefix, out);
            prefix.pop();
        }
        syn::UseTree::Name(n) => out.push((prefix.clone(), Some(n.ident.to_string()))),
        syn::UseTree::Rename(r) => out.push((prefix.clone(), Some(r.rename.to_string()))),
        syn::UseTree::Glob(_) => out.push((prefix.clone(), None)),
        syn::UseTree::Group(g) => g.items.iter().for_each(|t| use_tree(t, prefix, out)),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
