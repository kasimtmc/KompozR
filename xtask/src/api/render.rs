//! A crate's public API read from its rustdoc JSON (`--output-format json`): every public path it gives and what is
//! there, as text, so two versions compare path by path.
//!
//! What a path holds ([`Node`]) is its item's kind and signature without the name — a function's qualifiers,
//! generics, parameters' types and return type (the parameters' names are not the API), a struct's generics and
//! whether it has private fields or is `#[non_exhaustive]` — and the item's members by name: a type's public fields,
//! variants, inherent methods (with the impl's generics) and trait impls (`impl Clone`, `impl From<u8>`: the impl's
//! generics and the type it is for), a trait's items. Types are written by their last path segment (`Modifier`, not
//! `kompoz_ui::modifier::Modifier`): a type that moves between modules or crates, re-exported where it was, isn't a
//! change. `#[doc(hidden)]` items are left out by rustdoc itself; blanket impls (`impl<T> From<T> for T`) are the
//! standard library's, not the crate's, and are left out too.
//!
//! What another crate's item re-exported here is (`pub use kompoz_ui::Modifier`, `pub use kompoz_material3::*`) is
//! that crate's: it is kept as a [`Reexport`] and resolved against that crate's own paths (`super::flatten`), so the
//! umbrella's `kompoz::prelude::Button` is the same node as `kompoz_material3::Button`.

use crate::json::Json;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What is at a public path, or a member of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The kind: `fn`, `struct`, `field`, `variant`, `impl`, `trait fn`, `mod`, …
    pub kind: &'static str,
    /// The signature without the name (empty where the kind says all).
    pub sig: String,
    /// `#[deprecated]` here (removing it is allowed in the next breaking release).
    pub deprecated: bool,
}

/// An item at a public path and its members (a type's fields, variants, methods and trait impls; a trait's items),
/// by their names. A re-export shares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub entry: Entry,
    pub members: BTreeMap<String, Entry>,
}

/// Another crate's path re-exported at a path of this crate.
#[derive(Clone, Debug)]
pub struct Reexport {
    /// Where (`prelude::Button`; for a glob the module it is in: `prelude`).
    pub at: Vec<String>,
    /// The crate it is from (its Rust name: `kompoz_material3`).
    pub krate: String,
    /// Its path there as the re-export writes it (`prelude::Button`), and its definition's path (rustdoc's).
    pub source: Vec<String>,
    pub definition: Vec<String>,
    /// `pub use …::*`.
    pub glob: bool,
}

/// A crate's own public API: its paths' items, and what it re-exports of other crates.
#[derive(Clone, Debug, Default)]
pub struct RawCrate {
    pub items: BTreeMap<Vec<String>, Node>,
    pub reexports: Vec<Reexport>,
    /// The first public path of each item by its definition's path (`modifier::Modifier` → `Modifier`): how another
    /// crate's re-export by a definition path finds it.
    pub public_of: HashMap<Vec<String>, Vec<String>>,
}

/// The crate's rustdoc JSON read.
pub fn read(doc: &Json) -> Result<RawCrate, String> {
    let index: HashMap<u64, &Json> = match doc.get("index") {
        Json::Object(members) => members.iter().filter_map(|(k, v)| k.parse().ok().map(|id| (id, v))).collect(),
        _ => return Err("rustdoc JSON without an index".into()),
    };
    let paths: HashMap<u64, &Json> = match doc.get("paths") {
        Json::Object(members) => members.iter().filter_map(|(k, v)| k.parse().ok().map(|id| (id, v))).collect(),
        _ => HashMap::new(),
    };
    let root = id_of(doc.get("root")).ok_or("rustdoc JSON without a root")?;
    let mut r = Reader { doc, index, paths, out: RawCrate::default(), stack: HashSet::new() };
    r.module(root, &[]);
    Ok(r.out)
}

fn id_of(v: &Json) -> Option<u64> {
    match v {
        Json::Number(n) => Some(*n as u64),
        _ => None,
    }
}

/// The one key of an object (rustdoc's enums: `{"function": {…}}`, or a bare string) and its value.
fn variant(v: &Json) -> Option<(&str, &Json)> {
    match v {
        Json::Object(m) if m.len() == 1 => Some((m[0].0.as_str(), &m[0].1)),
        Json::String(s) => Some((s.as_str(), &Json::Null)),
        _ => None,
    }
}

fn yes(v: &Json) -> bool {
    v == &Json::Bool(true)
}

fn deprecated(item: &Json) -> bool {
    item.get("deprecation") != &Json::Null
}

struct Reader<'a> {
    doc: &'a Json,
    index: HashMap<u64, &'a Json>,
    paths: HashMap<u64, &'a Json>,
    out: RawCrate,
    /// (module, path) pairs being walked (a module re-exporting itself).
    stack: HashSet<(u64, Vec<String>)>,
}

impl<'a> Reader<'a> {
    fn item(&self, id: u64) -> Option<&'a Json> {
        self.index.get(&id).copied()
    }

    fn local(&self, id: u64) -> bool {
        self.item(id).is_some_and(|i| id_of(i.get("crate_id")) == Some(0))
    }

    /// The item at `path` (the first one put there stays: a glob's name never shadows the module's own).
    fn put(&mut self, path: &[String], kind: &'static str, sig: String, deprecated: bool) -> bool {
        if self.out.items.contains_key(path) {
            return false;
        }
        self.out.items.insert(path.to_vec(), Node { entry: Entry { kind, sig, deprecated }, members: BTreeMap::new() });
        true
    }

    /// A member of the item at `path`.
    fn member(&mut self, path: &[String], name: String, kind: &'static str, sig: String, deprecated: bool) {
        let Some(node) = self.out.items.get_mut(path) else { return };
        match node.members.get_mut(&name) {
            // (two inherent impls with a method of one name, for different type arguments)
            Some(e) if e.kind == kind && e.sig != sig => {
                let mut sigs: Vec<&str> = e.sig.split(" | ").chain([sig.as_str()]).collect();
                sigs.sort();
                sigs.dedup();
                e.sig = sigs.join(" | ");
            }
            Some(_) => {}
            None => {
                node.members.insert(name, Entry { kind, sig, deprecated });
            }
        }
    }

    /// A module's items at `path`.
    fn module(&mut self, id: u64, path: &[String]) {
        let Some(m) = self.item(id) else { return };
        let key = (id, path.to_vec());
        if path.len() > 24 || !self.stack.insert(key.clone()) {
            return;
        }
        let items: Vec<u64> = m.get("inner").get("module").get("items").as_array().iter().filter_map(id_of).collect();
        // (the module's own items before its globs: a glob's name never shadows one of them)
        let is_glob = |i: &u64| self.item(*i).is_some_and(|it| yes(it.get("inner").get("use").get("is_glob")));
        let (globs, own): (Vec<u64>, Vec<u64>) = items.into_iter().partition(is_glob);
        for i in own.into_iter().chain(globs) {
            self.module_item(i, path);
        }
        self.stack.remove(&key);
    }

    /// An item of a module at `path` (a `use` brings its target there).
    fn module_item(&mut self, id: u64, path: &[String]) {
        let Some(item) = self.item(id) else { return };
        if item.get("visibility").as_str() != Some("public") {
            return;
        }
        let Some(("use", u)) = variant(item.get("inner")) else {
            if let Some(name) = item.get("name").as_str() {
                let mut p = path.to_vec();
                p.push(name.to_string());
                self.visit(id, &p, deprecated(item));
            }
            return;
        };
        let glob = yes(u.get("is_glob"));
        let Some(target) = id_of(u.get("id")) else { return };
        if self.local(target) {
            if glob {
                self.module(target, path);
            } else if let Some(name) = u.get("name").as_str() {
                let mut p = path.to_vec();
                p.push(name.to_string());
                self.visit(target, &p, deprecated(item));
            }
            return;
        }
        // (another crate's: by its paths entry)
        let summary = self.paths.get(&target).copied().unwrap_or(&Json::Null);
        let definition = summary.get("path").strings();
        let krate = id_of(summary.get("crate_id"))
            .and_then(|c| self.doc.get("external_crates").get(&c.to_string()).get("name").as_str())
            .map(String::from)
            .or_else(|| definition.first().cloned())
            .unwrap_or_default();
        let written: Vec<String> = u.get("source").as_str().unwrap_or("").split("::").map(String::from).collect();
        let strip = |p: &[String]| -> Vec<String> {
            match p.first() {
                Some(first) if first.trim_start_matches("::") == krate => p[1..].to_vec(),
                _ => p.to_vec(),
            }
        };
        let source = if written.first().map(|s| s.trim_start_matches("::")) == Some(krate.as_str()) {
            strip(&written)
        } else {
            strip(&definition)
        };
        let mut at = path.to_vec();
        if !glob {
            match u.get("name").as_str() {
                Some(name) => at.push(name.to_string()),
                None => return,
            }
        }
        self.out.reexports.push(Reexport { at, krate: krate.clone(), source, definition: strip(&definition), glob });
    }

    /// An item at `path`, and its members.
    fn visit(&mut self, id: u64, path: &[String], dep: bool) {
        let Some(item) = self.item(id) else { return };
        let Some((kind, inner)) = variant(item.get("inner")) else { return };
        let dep = dep || deprecated(item);
        let attrs = attrs(item);
        if let Some(def) = self.definition(id)
            && def != path
        {
            self.out.public_of.entry(def).or_insert_with(|| path.to_vec());
        }
        match kind {
            "module" => {
                if self.put(path, "mod", String::new(), dep) {
                    self.module(id, path);
                }
            }
            "struct" | "union" => {
                let (params, wheres) = generics(inner.get("generics"));
                let shape = self.struct_shape(inner);
                let kind = if kind == "struct" { "struct" } else { "union" };
                if !self.put(path, kind, format!("{params}{shape}{wheres}{attrs}").trim().to_string(), dep) {
                    return;
                }
                let fields: Vec<u64> = match variant(inner.get("kind")) {
                    Some(("tuple", f)) => f.as_array().iter().filter_map(id_of).collect(),
                    Some(("plain", p)) => p.get("fields").as_array().iter().filter_map(id_of).collect(),
                    _ => inner.get("fields").as_array().iter().filter_map(id_of).collect(),
                };
                for (i, f) in fields.into_iter().enumerate() {
                    let Some(field) = self.item(f) else { continue };
                    if field.get("visibility").as_str() != Some("public") {
                        continue;
                    }
                    let name = field.get("name").as_str().map(String::from).unwrap_or_else(|| i.to_string());
                    let t = ty(field.get("inner").get("struct_field"));
                    self.member(path, name, "field", t, dep || deprecated(field));
                }
                self.impls(inner.get("impls"), path, dep);
            }
            "enum" => {
                let (params, wheres) = generics(inner.get("generics"));
                let stripped = if yes(inner.get("has_stripped_variants")) { " (private variants)" } else { "" };
                if !self.put(path, "enum", format!("{params}{wheres}{stripped}{attrs}").trim().to_string(), dep) {
                    return;
                }
                for v in inner.get("variants").as_array() {
                    let Some(v) = id_of(v).and_then(|v| self.item(v)) else { continue };
                    let Some(name) = v.get("name").as_str() else { continue };
                    let sig =
                        format!("{}{}", self.variant_shape(v.get("inner").get("variant").get("kind")), attrs_of(v));
                    self.member(path, name.to_string(), "variant", sig.trim().to_string(), dep || deprecated(v));
                }
                self.impls(inner.get("impls"), path, dep);
            }
            "trait" => {
                let (params, wheres) = generics(inner.get("generics"));
                let mut sig = String::new();
                if yes(inner.get("is_unsafe")) {
                    sig.push_str("unsafe ");
                }
                if yes(inner.get("is_auto")) {
                    sig.push_str("auto ");
                }
                sig.push_str(&params);
                let supers = bounds(inner.get("bounds"));
                if !supers.is_empty() {
                    sig.push_str(&format!(": {supers}"));
                }
                sig.push_str(&wheres);
                if inner.get("is_dyn_compatible") == &Json::Bool(false) {
                    sig.push_str(" (not dyn-compatible)");
                }
                if !self.put(path, "trait", sig.trim().to_string(), dep) {
                    return;
                }
                for t in inner.get("items").as_array() {
                    let Some(t) = id_of(t).and_then(|t| self.item(t)) else { continue };
                    let Some(name) = t.get("name").as_str() else { continue };
                    if let Some((k, s)) = assoc(t, true) {
                        self.member(path, name.to_string(), k, s, dep || deprecated(t));
                    }
                }
            }
            "function" => {
                self.put(path, "fn", format!("{}{attrs}", fn_sig(inner)), dep);
            }
            "constant" => {
                self.put(path, "const", ty(inner.get("type")), dep);
            }
            "static" => {
                let mut sig = String::new();
                if yes(inner.get("is_unsafe")) {
                    sig.push_str("unsafe ");
                }
                if yes(inner.get("is_mutable")) {
                    sig.push_str("mut ");
                }
                sig.push_str(&ty(inner.get("type")));
                self.put(path, "static", sig, dep);
            }
            "type_alias" => {
                let (params, wheres) = generics(inner.get("generics"));
                self.put(path, "type", format!("{params} = {}{wheres}", ty(inner.get("type"))), dep);
            }
            "trait_alias" => {
                let (params, wheres) = generics(inner.get("generics"));
                self.put(path, "trait alias", format!("{params} = {}{wheres}", bounds(inner.get("params"))), dep);
            }
            "macro" => {
                self.put(path, "macro", String::new(), dep);
            }
            "proc_macro" => {
                let helpers = inner.get("helpers").strings();
                let mut sig = inner.get("kind").as_str().unwrap_or("").to_string();
                if !helpers.is_empty() {
                    sig.push_str(&format!(" (helpers {})", helpers.join(", ")));
                }
                self.put(path, "proc macro", sig, dep);
            }
            "extern_type" => {
                self.put(path, "extern type", String::new(), dep);
            }
            _ => {}
        }
    }

    /// An item's definition path (rustdoc's `paths`), where it is the crate's own.
    fn definition(&self, id: u64) -> Option<Vec<String>> {
        let s = self.paths.get(&id)?;
        if id_of(s.get("crate_id")) != Some(0) {
            return None;
        }
        let p = s.get("path").strings();
        (p.len() > 1).then(|| p[1..].to_vec())
    }

    fn field_types(&self, ids: &Json) -> String {
        let parts: Vec<String> = ids
            .as_array()
            .iter()
            .map(|f| match id_of(f).and_then(|f| self.item(f)) {
                Some(f) => ty(f.get("inner").get("struct_field")),
                None => "_".into(),
            })
            .collect();
        format!("({})", parts.join(", "))
    }

    /// A struct's or union's shape: ` (unit)`, `(T, _)` (`_` a private field), ` { }` (its public fields are its
    /// members), ` { .. }` (it has private ones too).
    fn struct_shape(&self, inner: &Json) -> String {
        match variant(inner.get("kind")) {
            Some(("unit", _)) => " (unit)".into(),
            Some(("tuple", fields)) => self.field_types(fields),
            Some(("plain", p)) => if yes(p.get("has_stripped_fields")) { " { .. }" } else { " { }" }.into(),
            _ => if yes(inner.get("has_stripped_fields")) { " { .. }" } else { " { }" }.into(),
        }
    }

    fn variant_shape(&self, kind: &Json) -> String {
        match variant(kind) {
            Some(("tuple", fields)) => self.field_types(fields),
            Some(("struct", s)) => {
                let mut parts: Vec<String> = s
                    .get("fields")
                    .as_array()
                    .iter()
                    .filter_map(|f| id_of(f).and_then(|f| self.item(f)))
                    .map(|f| {
                        format!("{}: {}", f.get("name").as_str().unwrap_or("_"), ty(f.get("inner").get("struct_field")))
                    })
                    .collect();
                if yes(s.get("has_stripped_fields")) {
                    parts.push("..".into());
                }
                format!("{{ {} }}", parts.join(", "))
            }
            _ => String::new(),
        }
    }

    /// A type's impls: its inherent items as members by their names, each trait impl as `impl Trait<…>`.
    fn impls(&mut self, impls: &Json, path: &[String], dep: bool) {
        for i in impls.as_array() {
            let Some(item) = id_of(i).and_then(|i| self.item(i)) else { continue };
            let imp = item.get("inner").get("impl");
            if imp.get("blanket_impl") != &Json::Null {
                continue;
            }
            let (params, wheres) = generics(imp.get("generics"));
            let for_ty = ty(imp.get("for"));
            match imp.get("trait") {
                Json::Null => {
                    for m in imp.get("items").as_array() {
                        let Some(m) = id_of(m).and_then(|m| self.item(m)) else { continue };
                        if m.get("visibility").as_str() != Some("public") {
                            continue;
                        }
                        let (Some(name), Some((k, s))) = (m.get("name").as_str(), assoc(m, false)) else { continue };
                        let sig = format!("impl{params} {for_ty}{wheres}: {s}");
                        self.member(path, name.to_string(), k, sig, dep || deprecated(m));
                    }
                }
                tr => {
                    let neg = if yes(imp.get("is_negative")) { "!" } else { "" };
                    let unsafe_ = if yes(imp.get("is_unsafe")) { "unsafe " } else { "" };
                    let name = format!("impl {neg}{}", path_of(tr));
                    self.member(path, name, "impl", format!("{unsafe_}impl{params} for {for_ty}{wheres}"), dep);
                }
            }
        }
    }
}

/// An associated item (a trait's own, `in_trait`, or an impl's): its kind and signature.
fn assoc(t: &Json, in_trait: bool) -> Option<(&'static str, String)> {
    let (kind, inner) = variant(t.get("inner"))?;
    Some(match kind {
        "function" => {
            let provided = in_trait && yes(inner.get("has_body"));
            let k = if in_trait { "trait fn" } else { "fn" };
            (k, format!("{}{}{}", fn_sig(inner), if provided { " (provided)" } else { "" }, attrs_of(t)))
        }
        "assoc_type" => {
            let (params, wheres) = generics(inner.get("generics"));
            let b = bounds(inner.get("bounds"));
            let mut sig = params;
            if !b.is_empty() {
                sig.push_str(&format!(": {b}"));
            }
            if inner.get("type") != &Json::Null {
                sig.push_str(&format!(" = {}", ty(inner.get("type"))));
            }
            sig.push_str(&wheres);
            (if in_trait { "trait type" } else { "type" }, sig.trim().to_string())
        }
        "assoc_const" => {
            let mut sig = ty(inner.get("type"));
            if in_trait && inner.get("value") != &Json::Null {
                sig.push_str(" (provided)");
            }
            (if in_trait { "trait const" } else { "const" }, sig)
        }
        _ => return None,
    })
}

/// The attributes that are API: `#[non_exhaustive]` (it changes what a caller may write; `#[repr]`, `#[must_use]`
/// and `#[inline]` don't).
fn attrs(item: &Json) -> String {
    attrs_of(item)
}

fn attrs_of(item: &Json) -> String {
    let non_exhaustive = item.get("attrs").as_array().iter().any(|a| match a {
        Json::String(s) => s == "non_exhaustive",
        _ => a.get("other").as_str().is_some_and(|s| s.contains("non_exhaustive")),
    });
    if non_exhaustive { " #[non_exhaustive]".into() } else { String::new() }
}

/// `<T: Bound, 'a, const N: usize>` and ` where …` (both empty where there are none).
fn generics(g: &Json) -> (String, String) {
    let mut params = Vec::new();
    for p in g.get("params").as_array() {
        let name = p.get("name").as_str().unwrap_or("_");
        match variant(p.get("kind")) {
            Some(("lifetime", l)) => {
                let outlives = l.get("outlives").strings();
                params.push(if outlives.is_empty() {
                    name.to_string()
                } else {
                    format!("{name}: {}", outlives.join(" + "))
                });
            }
            Some(("type", t)) => {
                // (`impl Trait` in a parameter's place: the parameter's type says it)
                if yes(t.get("is_synthetic")) {
                    continue;
                }
                let mut s = name.to_string();
                let b = bounds(t.get("bounds"));
                if !b.is_empty() {
                    s.push_str(&format!(": {b}"));
                }
                if t.get("default") != &Json::Null {
                    s.push_str(&format!(" = {}", ty(t.get("default"))));
                }
                params.push(s);
            }
            Some(("const", c)) => {
                let mut s = format!("const {name}: {}", ty(c.get("type")));
                if let Some(d) = c.get("default").as_str() {
                    s.push_str(&format!(" = {d}"));
                }
                params.push(s);
            }
            _ => {}
        }
    }
    let mut wheres = Vec::new();
    for w in g.get("where_predicates").as_array() {
        match variant(w) {
            Some(("bound_predicate", b)) => {
                let hr = hrtb(b.get("generic_params"));
                wheres.push(format!("{hr}{}: {}", ty(b.get("type")), bounds(b.get("bounds"))));
            }
            Some(("lifetime_predicate", l)) => wheres.push(format!(
                "{}: {}",
                l.get("lifetime").as_str().unwrap_or("'_"),
                l.get("outlives").strings().join(" + ")
            )),
            Some(("eq_predicate", e)) => wheres.push(format!("{} = {}", ty(e.get("lhs")), term(e.get("rhs")))),
            _ => {}
        }
    }
    (
        if params.is_empty() { String::new() } else { format!("<{}>", params.join(", ")) },
        if wheres.is_empty() { String::new() } else { format!(" where {}", wheres.join(", ")) },
    )
}

fn hrtb(params: &Json) -> String {
    let names: Vec<&str> = params.as_array().iter().filter_map(|p| p.get("name").as_str()).collect();
    if names.is_empty() { String::new() } else { format!("for<{}> ", names.join(", ")) }
}

fn bounds(b: &Json) -> String {
    let parts: Vec<String> = b
        .as_array()
        .iter()
        .map(|b| match variant(b) {
            Some(("trait_bound", t)) => {
                let modifier = match t.get("modifier").as_str() {
                    Some("maybe") => "?",
                    Some("maybe_const") => "~const ",
                    _ => "",
                };
                format!("{}{modifier}{}", hrtb(t.get("generic_params")), path_of(t.get("trait")))
            }
            Some(("outlives", l)) => l.as_str().unwrap_or("'_").to_string(),
            Some(("use", u)) => {
                let names: Vec<String> = u
                    .as_array()
                    .iter()
                    .map(|a| match a {
                        Json::String(s) => s.clone(),
                        _ => variant(a).and_then(|(_, v)| v.as_str()).unwrap_or("_").to_string(),
                    })
                    .collect();
                format!("use<{}>", names.join(", "))
            }
            _ => "_".into(),
        })
        .collect();
    parts.join(" + ")
}

/// A path by its last segment and its arguments (`Vec<T>`, `Fn(i32) -> u8`).
fn path_of(p: &Json) -> String {
    let full = p.get("path").as_str().unwrap_or("_");
    let name = full.rsplit("::").next().unwrap_or(full);
    format!("{name}{}", args(p.get("args")))
}

fn args(a: &Json) -> String {
    match variant(a) {
        Some(("angle_bracketed", ab)) => {
            let mut parts: Vec<String> = ab
                .get("args")
                .as_array()
                .iter()
                .map(|g| match variant(g) {
                    Some(("type", t)) => ty(t),
                    Some(("lifetime", l)) => l.as_str().unwrap_or("'_").to_string(),
                    Some(("const", c)) => c.get("expr").as_str().unwrap_or("_").to_string(),
                    _ => "_".into(),
                })
                .collect();
            for c in ab.get("constraints").as_array() {
                let name = c.get("name").as_str().unwrap_or("_");
                let a = args(c.get("args"));
                match variant(c.get("binding")) {
                    Some(("equality", t)) => parts.push(format!("{name}{a} = {}", term(t))),
                    Some(("constraint", b)) => parts.push(format!("{name}{a}: {}", bounds(b))),
                    _ => parts.push(name.to_string()),
                }
            }
            if parts.is_empty() { String::new() } else { format!("<{}>", parts.join(", ")) }
        }
        Some(("parenthesized", p)) => {
            let inputs: Vec<String> = p.get("inputs").as_array().iter().map(ty).collect();
            let output = match p.get("output") {
                Json::Null => String::new(),
                o => format!(" -> {}", ty(o)),
            };
            format!("({}){output}", inputs.join(", "))
        }
        Some(("return_type_notation", _)) => "(..)".into(),
        _ => String::new(),
    }
}

fn term(t: &Json) -> String {
    match variant(t) {
        Some(("type", t)) => ty(t),
        Some(("constant", c)) => c.get("expr").as_str().unwrap_or("_").to_string(),
        _ => ty(t),
    }
}

/// A type as a signature writes it.
pub fn ty(t: &Json) -> String {
    let Some((kind, v)) = variant(t) else { return "_".into() };
    match kind {
        "resolved_path" => path_of(v),
        "dyn_trait" => {
            let mut parts: Vec<String> = v
                .get("traits")
                .as_array()
                .iter()
                .map(|p| format!("{}{}", hrtb(p.get("generic_params")), path_of(p.get("trait"))))
                .collect();
            if let Some(l) = v.get("lifetime").as_str() {
                parts.push(l.to_string());
            }
            format!("dyn {}", parts.join(" + "))
        }
        "generic" | "primitive" => v.as_str().unwrap_or("_").to_string(),
        "function_pointer" => {
            format!("{}{}fn{}", hrtb(v.get("generic_params")), header(v.get("header")), params(v.get("sig")))
        }
        "tuple" => {
            let parts: Vec<String> = v.as_array().iter().map(ty).collect();
            if parts.len() == 1 { format!("({},)", parts[0]) } else { format!("({})", parts.join(", ")) }
        }
        "slice" => format!("[{}]", ty(v)),
        "array" => format!("[{}; {}]", ty(v.get("type")), v.get("len").as_str().unwrap_or("_")),
        "pat" => ty(v.get("type")),
        "impl_trait" => format!("impl {}", bounds(v)),
        "raw_pointer" => {
            let m = if yes(v.get("is_mutable")) { "mut" } else { "const" };
            format!("*{m} {}", ty(v.get("type")))
        }
        "borrowed_ref" => {
            let l = v.get("lifetime").as_str().map(|l| format!("{l} ")).unwrap_or_default();
            let m = if yes(v.get("is_mutable")) { "mut " } else { "" };
            format!("&{l}{m}{}", ty(v.get("type")))
        }
        "qualified_path" => {
            let name = v.get("name").as_str().unwrap_or("_");
            let self_ty = ty(v.get("self_type"));
            match v.get("trait") {
                tr if tr == &Json::Null || tr.get("path").as_str() == Some("") => {
                    format!("{self_ty}::{name}{}", args(v.get("args")))
                }
                tr => format!("<{self_ty} as {}>::{name}{}", path_of(tr), args(v.get("args"))),
            }
        }
        _ => "_".into(),
    }
}

fn header(h: &Json) -> String {
    let mut s = String::new();
    if yes(h.get("is_const")) {
        s.push_str("const ");
    }
    if yes(h.get("is_async")) {
        s.push_str("async ");
    }
    if yes(h.get("is_unsafe")) {
        s.push_str("unsafe ");
    }
    match h.get("abi") {
        Json::String(a) if a == "Rust" => {}
        Json::String(a) => s.push_str(&format!("extern \"{a}\" ")),
        Json::Object(m) if !m.is_empty() => s.push_str(&format!("extern \"{}\" ", m[0].0)),
        _ => {}
    }
    s
}

/// `(T, &U) -> R`: the parameters' types.
fn params(sig: &Json) -> String {
    let mut inputs: Vec<String> = sig.get("inputs").as_array().iter().map(|p| ty(&p.as_array()[1])).collect();
    if yes(sig.get("is_c_variadic")) {
        inputs.push("...".into());
    }
    let output = match sig.get("output") {
        Json::Null => String::new(),
        o => format!(" -> {}", ty(o)),
    };
    format!("({}){output}", inputs.join(", "))
}

/// A function's signature without its name: `const unsafe <T: Clone>(T, &str) -> R where …`.
fn fn_sig(f: &Json) -> String {
    let (g, w) = generics(f.get("generics"));
    format!("{}{g}{}{w}", header(f.get("header")), params(f.get("sig")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn types_are_written_by_their_last_segment() {
        let t = json::parse(
            r#"{"borrowed_ref":{"lifetime":"'a","is_mutable":true,"type":{"resolved_path":{"path":"kompoz_ui::Modifier",
            "id":1,"args":{"angle_bracketed":{"args":[{"type":{"generic":"T"}}],"constraints":[]}}}}}}"#,
        )
        .unwrap();
        assert_eq!(ty(&t), "&'a mut Modifier<T>");
        let f = json::parse(
            r#"{"impl_trait":[{"trait_bound":{"trait":{"path":"Fn","id":2,"args":{"parenthesized":{"inputs":
            [{"primitive":"i32"}],"output":{"tuple":[]}}}},"generic_params":[],"modifier":"none"}}]}"#,
        )
        .unwrap();
        assert_eq!(ty(&f), "impl Fn(i32) -> ()");
    }

    #[test]
    fn a_crate_reads_into_paths_and_reexports() {
        let doc = json::parse(
            r#"{"root":0,"paths":{"9":{"crate_id":1,"path":["dep","inner","Thing"],"kind":"struct"}},
            "external_crates":{"1":{"name":"dep"}},"index":{
            "0":{"id":0,"crate_id":0,"name":"c","visibility":"public","attrs":[],"deprecation":null,
                 "inner":{"module":{"is_crate":true,"items":[1,2,3],"is_stripped":false}}},
            "1":{"id":1,"crate_id":0,"name":"f","visibility":"public","attrs":[],"deprecation":{"since":null,"note":"x"},
                 "inner":{"function":{"sig":{"inputs":[["a",{"primitive":"u8"}]],"output":{"primitive":"bool"},
                 "is_c_variadic":false},"generics":{"params":[],"where_predicates":[]},
                 "header":{"is_const":false,"is_unsafe":false,"is_async":false,"abi":"Rust"},"has_body":true}}},
            "2":{"id":2,"crate_id":0,"name":null,"visibility":"public","attrs":[],"deprecation":null,
                 "inner":{"use":{"source":"dep::Thing","name":"Thing","id":9,"is_glob":false}}},
            "3":{"id":3,"crate_id":0,"name":"g","visibility":"crate","attrs":[],"deprecation":null,
                 "inner":{"function":{"sig":{"inputs":[],"output":null,"is_c_variadic":false},
                 "generics":{"params":[],"where_predicates":[]},
                 "header":{"is_const":false,"is_unsafe":false,"is_async":false,"abi":"Rust"},"has_body":true}}}}}"#,
        )
        .unwrap();
        let c = read(&doc).unwrap();
        let f = &c.items[&vec!["f".to_string()]].entry;
        assert_eq!((f.kind, f.sig.as_str(), f.deprecated), ("fn", "(u8) -> bool", true));
        assert_eq!(c.items.len(), 1, "the crate-visible function isn't API");
        let r = &c.reexports[0];
        assert_eq!(
            (r.krate.as_str(), r.source.join("::"), r.definition.join("::")),
            ("dep", "Thing".into(), "inner::Thing".into())
        );
        assert_eq!(r.at, ["Thing"]);
    }
}
