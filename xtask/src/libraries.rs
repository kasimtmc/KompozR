//! (stage 20 WP-IDX, U7/U14/U15) The umbrella crate's table of libraries (`crates/core/kompoz/libraries.txt`: which
//! library and feature each of its crates is, the prelude's picks of the names several crates have), and what
//! `cargo xtask kotlin-index` makes of it:
//!
//! - `crates/core/kompoz/kompoz-index/umbrella.txt`: the Kotlin front end's table — each crate's library, its feature
//!   and whether the umbrella gates it, the picks, and the catalog of every crate's Kotlin package names (a name of
//!   a library that isn't there is told as such);
//! - `crates/core/kompoz/src/prelude_picks.rs`: the prelude's picks (`pub use kompoz_ui::draw::Canvas;`), each of a
//!   gated library under its feature, a placeholder that can't be used in its place without it (a name never means
//!   another crate's item when a feature is off);
//! - `crates/core/kompoz/src/libraries.rs`: for each gated feature, the marker the Kotlin output calls at a use of its
//!   names (`::kompoz::__kompoz_feature_media!("VideoPlayerSurface")`: nothing with the feature, the "needs the
//!   `media` library" error without it), and for each icon theme's feature (`icon-theme` lines) the marker of
//!   the Kotlin syntax's icons of the theme (`::kompoz::__kompoz_feature_icons_outlined!("Icons.Outlined.Search")`).
//!
//! The icon themes are a table, not an item an icon: `umbrella.txt` has each theme's feature and the names of the
//! core set's icons the `icons` library has (kompoz-material-icons-core's data), a few dozen lines the Kotlin front
//! end reads at expansion; the thousands of extended icons cost nothing there.
//!
//! And it checks the prelude (`crates/core/kompoz/src/lib.rs`): a name several crates' packages have is picked by the
//! table, never by a hand-written `use` (nor by which glob comes first); every such name of a type's form is the
//! table's (`pick`, `none`, `only` or `by-import`: none left for the order of the globs or rustc to decide); a gated
//! crate's `pub use` is under its feature; and enabling a feature only adds names — in every key combination of the features (the core alone, each
//! library alone, all of them) each name the prelude has means the item it means with all of them, or is absent.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub const TABLE: &str = "crates/core/kompoz/libraries.txt";
const UMBRELLA_INDEX: &str = "crates/core/kompoz/kompoz-index/umbrella.txt";
const PRELUDE_PICKS: &str = "crates/core/kompoz/src/prelude_picks.rs";
const MARKERS: &str = "crates/core/kompoz/src/libraries.rs";
const UMBRELLA_LIB: &str = "crates/core/kompoz/src/lib.rs";
const UMBRELLA_MANIFEST: &str = "crates/core/kompoz/Cargo.toml";
/// kompoz-material-icons-core's data: a theme's icons, a file a theme.
const ICONS_CORE_DATA: &str = "crates/libs/kompoz-material-icons-core/data";

/// A library of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    pub name: String,
    /// The umbrella's feature enabling it; `None` for the core.
    pub feature: Option<String>,
    pub crates: Vec<String>,
}

/// A pick of the prelude.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub name: String,
    pub krate: String,
    /// Its path in the crate (`draw::Canvas`).
    pub path: String,
}

/// An icon theme of the table: its Kotlin name (`Outlined`), the umbrella's feature having every icon of it, and
/// whether the `icons` library has the core set's icons of it (`Filled`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconTheme {
    pub theme: String,
    pub feature: String,
    pub core: bool,
}

impl IconTheme {
    /// Its data files' name (`TwoTone` → `two_tone`).
    fn snake(&self) -> String {
        let mut out = String::new();
        for (i, c) in self.theme.chars().enumerate() {
            if c.is_ascii_uppercase() && i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        }
        out
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub libraries: Vec<Library>,
    /// Material's icon themes (`icon-theme` lines).
    pub icon_themes: Vec<IconTheme>,
    pub picks: Vec<Pick>,
    /// The names the packages' catalogs have that no crate's prelude has as an item (a method's, a variant's, a
    /// private module's): never the prelude's.
    pub nones: Vec<String>,
    /// The names several crates' packages have that only one crate's prelude has as a Rust item of that name (the
    /// others' Kotlin name is another Rust one's: Material 3's `WindowSizeClass` is `Material3WindowSizeClass`):
    /// (name, crate). Not a pick: Kotlin's files go on naming theirs by their imports.
    pub onlys: Vec<(String, String)>,
    /// (stage 20) The names several crates' packages have that the prelude has none of and that have no Compose
    /// default (`MediaInfo`: the media engine's, Nucleus's, and the UI's host's): a Kotlin file says which by its
    /// import, the front end's error naming the imports where a bare name could be more than one item.
    pub by_imports: Vec<String>,
}

impl Table {
    pub fn parse(text: &str) -> Result<Table, String> {
        let mut t = Table::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["library", name, feature, ref crates @ ..] if !crates.is_empty() => t.libraries.push(Library {
                    name: name.to_string(),
                    feature: (feature != "-").then(|| feature.to_string()),
                    crates: crates.iter().map(|c| c.to_string()).collect(),
                }),
                ["pick", name, krate, path] => {
                    t.picks.push(Pick { name: name.to_string(), krate: krate.to_string(), path: path.to_string() })
                }
                ["none", name] => t.nones.push(name.to_string()),
                ["only", name, krate] => t.onlys.push((name.to_string(), krate.to_string())),
                ["by-import", name] => t.by_imports.push(name.to_string()),
                ["icon-theme", theme, feature, ref rest @ ..] if matches!(rest, [] | ["core"]) => t
                    .icon_themes
                    .push(IconTheme { theme: theme.to_string(), feature: feature.to_string(), core: !rest.is_empty() }),
                _ => {
                    return Err(format!(
                        "{TABLE}:{}: neither `library …`, `pick …`, `none …`, `only …`, `by-import …` nor \
                         `icon-theme …`: {line}",
                        n + 1
                    ));
                }
            }
        }
        let mut seen = BTreeSet::new();
        for k in t.libraries.iter().flat_map(|l| &l.crates) {
            if !seen.insert(k) {
                return Err(format!("{TABLE}: the crate {k} is in two libraries"));
            }
        }
        let mut names = BTreeSet::new();
        let all = t.picks.iter().map(|p| &p.name).chain(&t.nones).chain(t.onlys.iter().map(|(n, _)| n));
        for n in all.chain(&t.by_imports) {
            if !names.insert(n) {
                return Err(format!("{TABLE}: `{n}` is picked twice"));
            }
        }
        Ok(t)
    }

    pub fn library_of(&self, krate: &str) -> Option<&Library> {
        self.libraries.iter().find(|l| l.crates.iter().any(|c| c == krate))
    }
}

/// The key combinations of the umbrella's features besides each one alone, the core alone and all of them: those
/// the prelude's check and `cargo xtask features` take (the template's set is `kompoz new`'s app's).
pub const KEY_COMBINATIONS: &[&[&str]] = &[
    &["material3", "icons"],
    &["media", "media-streaming", "media-control"],
    // (the template's)
    &["material3"],
    &["material3", "material3-adaptive", "navigation", "icons-outlined"],
];

/// The features of the umbrella's manifest (`[features]`'s keys).
fn manifest_features(manifest: &str) -> BTreeSet<String> {
    manifest_feature_map(manifest).into_keys().collect()
}

/// The umbrella's features and what each enables (`[features]`: `media = ["dep:kompoz-media", "video"]`), an array
/// over several lines too.
pub fn manifest_feature_map(manifest: &str) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let mut current: Option<(String, String)> = None;
    for line in section(manifest, "features") {
        let line = line.split(" #").next().unwrap_or(line);
        let (key, rest) = match current.take() {
            Some((k, acc)) => (k, acc + line),
            None => match line.split_once('=') {
                Some((k, v)) => (k.trim().to_string(), v.trim().to_string()),
                None => continue,
            },
        };
        if rest.contains(']') {
            let items = rest.trim_start_matches('[').split(']').next().unwrap_or("");
            let items = items.split(',').map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty());
            out.insert(key, items.collect());
        } else {
            current = Some((key, rest));
        }
    }
    out
}

/// The features `enabled` turn on: themselves and those they enable (not a dependency's: `dep:…`, `crate/feature`).
pub fn closure<'a>(map: &'a BTreeMap<String, Vec<String>>, enabled: &[&str]) -> BTreeSet<&'a str> {
    let mut out = BTreeSet::new();
    let mut todo: Vec<String> = enabled.iter().map(|f| f.to_string()).collect();
    while let Some(f) = todo.pop() {
        let Some((key, implied)) = map.get_key_value(&f) else { continue };
        if out.insert(key.as_str()) {
            todo.extend(implied.iter().filter(|i| !i.contains(':') && !i.contains('/')).cloned());
        }
    }
    out
}

/// The `kompoz-*` dependencies of the umbrella's manifest, as crate names.
fn manifest_crates(manifest: &str) -> BTreeSet<String> {
    section(manifest, "dependencies")
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim().to_string()))
        .filter(|k| k.starts_with("kompoz-"))
        .map(|k| k.replace('-', "_"))
        .collect()
}

/// The lines of a TOML section (`[name]`), comments and blank lines left out.
fn section<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let header = format!("[{name}]");
    let mut inside = false;
    text.lines().map(str::trim).filter(move |l| {
        if l.starts_with('[') {
            inside = *l == header;
            return false;
        }
        inside && !l.is_empty() && !l.starts_with('#')
    })
}

/// The files the table makes (their paths from the workspace's root, their text), after checking the table against
/// the umbrella's manifest and prelude. `packages`: every crate's Kotlin package names (name, crate).
pub fn generate(root: &Path, packages: &BTreeSet<(String, String)>) -> Result<Vec<(String, String)>, String> {
    let read = |p: &str| fs::read_to_string(root.join(p)).map_err(|e| format!("{p}: {e}"));
    let table = Table::parse(&read(TABLE)?)?;
    let manifest = read(UMBRELLA_MANIFEST)?;
    let feature_map = manifest_feature_map(&manifest);
    let features = manifest_features(&manifest);
    let deps = manifest_crates(&manifest);
    let listed: BTreeSet<String> = table.libraries.iter().flat_map(|l| l.crates.iter().cloned()).collect();
    if let Some(k) = deps.difference(&listed).next() {
        return Err(format!("{TABLE}: the umbrella's dependency {k} is in no library"));
    }
    if let Some(k) = listed.difference(&deps).next() {
        return Err(format!("{TABLE}: {k} isn't a dependency of the umbrella ({UMBRELLA_MANIFEST})"));
    }
    let gated = |l: &Library| l.feature.as_ref().is_some_and(|f| features.contains(f));
    if let Some(t) = table.icon_themes.iter().find(|t| !features.contains(&t.feature)) {
        return Err(format!("{TABLE}: the icon theme {}'s feature {} isn't the umbrella's", t.theme, t.feature));
    }
    let icons = icon_core(root, &table)?;
    let lib = read(UMBRELLA_LIB)?;
    check_prelude(&table, &lib, packages, &feature_map)?;
    // (a `by-import` name is one the prelude has none of, through any glob)
    let in_scope = crate::reachable::prelude_names(root, &lib)?;
    if let Some(n) = table.by_imports.iter().find(|n| in_scope.contains(*n)) {
        return Err(format!("{TABLE}: the prelude has `{n}`: pick it, no `by-import`"));
    }
    Ok(vec![
        (UMBRELLA_INDEX.to_string(), render_umbrella(&table, packages, &icons, &gated)),
        (PRELUDE_PICKS.to_string(), render_picks(&table, &gated)),
        (MARKERS.to_string(), render_markers(&table, &gated)),
    ])
}

/// The core set's icons of the themes the `icons` library has (`core`): (theme — `Filled`, `AutoMirrored.Filled` —,
/// name), from kompoz-material-icons-core's data files (an icon a line, its name first).
fn icon_core(root: &Path, table: &Table) -> Result<BTreeSet<(String, String)>, String> {
    let mut out = BTreeSet::new();
    for t in table.icon_themes.iter().filter(|t| t.core) {
        for (theme, file) in [
            (t.theme.clone(), format!("{ICONS_CORE_DATA}/{}.txt", t.snake())),
            (format!("AutoMirrored.{}", t.theme), format!("{ICONS_CORE_DATA}/auto_mirrored_{}.txt", t.snake())),
        ] {
            let text = fs::read_to_string(root.join(&file)).map_err(|e| format!("{file}: {e}"))?;
            for line in text.lines().filter(|l| !l.is_empty()) {
                out.insert((theme.clone(), line.split('|').next().unwrap_or_default().to_string()));
            }
        }
    }
    Ok(out)
}

fn render_umbrella(
    table: &Table,
    packages: &BTreeSet<(String, String)>,
    icons: &BTreeSet<(String, String)>,
    gated: &dyn Fn(&Library) -> bool,
) -> String {
    let rec = |fields: &[&str]| fields.iter().map(|f| kompoz_api_index::escape(f)).collect::<Vec<_>>().join("\t");
    let mut out = format!(
        "{}\n# The umbrella crate's libraries, the prelude's picks and every library's Kotlin package names. Written by\n\
         # `cargo xtask kotlin-index` from crates/core/kompoz/libraries.txt (don't edit by hand; `--check` in CI). The\n\
         # format: crates/core/kompoz-api-index/src/lib.rs.\ncrate\tkompoz\n",
        kompoz_api_index::UMBRELLA_HEADER
    );
    let mut rows: Vec<(&str, &Library)> =
        table.libraries.iter().flat_map(|l| l.crates.iter().map(move |c| (c.as_str(), l))).collect();
    rows.sort_by_key(|(k, _)| *k);
    for (krate, l) in rows {
        let feature = l.feature.as_deref().unwrap_or("-");
        let _ = writeln!(out, "{}", rec(&["library", krate, &l.name, feature, if gated(l) { "1" } else { "0" }]));
    }
    let mut picks: Vec<&Pick> = table.picks.iter().collect();
    picks.sort_by(|a, b| a.name.cmp(&b.name));
    for p in picks {
        let _ = writeln!(out, "{}", rec(&["pick", &p.name, &p.krate]));
    }
    for (name, krate) in packages {
        if table.library_of(krate).is_some() {
            let _ = writeln!(out, "{}", rec(&["catalog", name, krate]));
        }
    }
    for t in &table.icon_themes {
        let _ = writeln!(out, "{}", rec(&["icon-theme", &t.theme, &t.feature, if t.core { "1" } else { "0" }]));
    }
    for (theme, name) in icons {
        let _ = writeln!(out, "{}", rec(&["icon-core", theme, name]));
    }
    out
}

fn render_picks(table: &Table, gated: &dyn Fn(&Library) -> bool) -> String {
    let mut out = String::from(
        "// @generated by `cargo xtask kotlin-index` from crates/core/kompoz/libraries.txt (do not edit): the prelude's\n\
         // picks of the names several crates have — the Kotlin front end's PRELUDE_PICKS are the same table's. A pick\n\
         // of a gated library is under its feature, a placeholder without it: no name means another crate's item when\n\
         // a feature is off.\n",
    );
    let mut picks: Vec<&Pick> = table.picks.iter().collect();
    picks.sort_by(|a, b| a.name.cmp(&b.name));
    for p in picks {
        let path = format!("{}::{}", p.krate, p.path);
        match table.library_of(&p.krate).filter(|l| gated(l)).and_then(|l| l.feature.as_ref()) {
            Some(f) => {
                let _ = writeln!(out, "#[cfg(feature = \"{f}\")]\n#[allow(deprecated)]\npub use {path};");
                let _ = writeln!(
                    out,
                    "#[cfg(not(feature = \"{f}\"))]\n#[allow(deprecated)]\npub use crate::__unavailable::{};",
                    p.name
                );
            }
            None => {
                let _ = writeln!(out, "#[allow(deprecated)]\npub use {path};");
            }
        }
    }
    out
}

/// The identifier of a feature's marker (`media-streaming` → `__kompoz_feature_media_streaming`).
pub fn marker(feature: &str) -> String {
    format!("__kompoz_feature_{}", feature.replace('-', "_"))
}

fn render_markers(table: &Table, gated: &dyn Fn(&Library) -> bool) -> String {
    let mut out = String::from(
        "//! @generated by `cargo xtask kotlin-index` from crates/core/kompoz/libraries.txt (do not edit): for each library\n\
         //! the umbrella's features gate, the marker the Kotlin syntax's output calls where it uses one of the library's\n\
         //! names (`::kompoz::__kompoz_feature_media!(\"VideoPlayerSurface\")`): nothing with the feature, a clear\n\
         //! error without it (an icon theme's feature's too: `__kompoz_feature_icons_outlined!(\"Icons.Outlined.Search\")`);\n\
         //! and the placeholders the prelude has for a gated library's picks without its feature.\n",
    );
    let mut features: Vec<(&str, &str)> = table
        .libraries
        .iter()
        .filter(|l| gated(l))
        .filter_map(|l| l.feature.as_deref().map(|f| (f, l.name.as_str())))
        .collect();
    // (an icon theme's feature: "`Icons.Outlined.Search` needs the `icons-outlined` library")
    features.extend(table.icon_themes.iter().map(|t| (t.feature.as_str(), t.feature.as_str())));
    features.sort();
    features.dedup();
    for (f, name) in &features {
        let m = marker(f);
        let _ = write!(
            out,
            "\n#[cfg(feature = \"{f}\")]\n#[doc(hidden)]\n#[macro_export]\nmacro_rules! {m} {{\n    ($name:literal) => {{}};\n}}\n\
             #[cfg(not(feature = \"{f}\"))]\n#[doc(hidden)]\n#[macro_export]\nmacro_rules! {m} {{\n    ($name:literal) => {{\n        \
             ::core::compile_error!(::core::concat!(\"`\", $name, \"` needs the `{name}` library (feature `{f}` of `kompoz`)\"));\n    }};\n}}\n"
        );
    }
    let unavailable: Vec<(&Pick, &str, &str)> = table
        .picks
        .iter()
        .filter_map(|p| {
            let l = table.library_of(&p.krate).filter(|l| gated(l))?;
            Some((p, l.name.as_str(), l.feature.as_deref()?))
        })
        .collect();
    if !unavailable.is_empty() {
        out.push_str(
            "\n/// The prelude's names of gated libraries without their feature: a unit type that is no item of any other\n\
             /// crate (the name means nothing else), deprecated with what to enable.\n#[doc(hidden)]\npub mod __unavailable {\n",
        );
        for (p, l, f) in unavailable {
            let _ = writeln!(
                out,
                "    #[deprecated(note = \"`{}` needs the `{l}` library (feature `{f}` of `kompoz`)\")]\n    #[allow(non_camel_case_types)]\n    pub struct {};",
                p.name, p.name
            );
        }
        out.push_str("}\n");
    }
    out
}

/// What the prelude's `pub use`s are: (the crate, a name or none for a glob, the feature it is under).
fn prelude_uses(lib: &str) -> Result<Vec<(String, Option<String>, Option<String>)>, String> {
    let file = syn::parse_file(lib).map_err(|e| format!("{UMBRELLA_LIB}: {e}"))?;
    let mut out = Vec::new();
    fn walk(
        tree: &syn::UseTree,
        krate: Option<&str>,
        feature: &Option<String>,
        out: &mut Vec<(String, Option<String>, Option<String>)>,
    ) {
        match tree {
            syn::UseTree::Path(p) => {
                let first = p.ident.to_string();
                walk(&p.tree, Some(krate.unwrap_or(&first)), feature, out);
            }
            syn::UseTree::Name(n) => {
                if let Some(k) = krate {
                    out.push((k.to_string(), Some(n.ident.to_string()), feature.clone()));
                }
            }
            syn::UseTree::Rename(r) => {
                if let Some(k) = krate {
                    out.push((k.to_string(), Some(r.rename.to_string()), feature.clone()));
                }
            }
            syn::UseTree::Glob(_) => {
                if let Some(k) = krate {
                    out.push((k.to_string(), None, feature.clone()));
                }
            }
            syn::UseTree::Group(g) => g.items.iter().for_each(|t| walk(t, krate, feature, out)),
        }
    }
    for item in &file.items {
        let syn::Item::Mod(m) = item else { continue };
        if m.ident != "prelude" {
            continue;
        }
        let Some((_, items)) = &m.content else { continue };
        for it in items {
            let syn::Item::Use(u) = it else { continue };
            let feature = u.attrs.iter().find_map(cfg_feature);
            walk(&u.tree, None, &feature, &mut out);
        }
    }
    Ok(out)
}

/// The feature of a `#[cfg(feature = "…")]`.
fn cfg_feature(a: &syn::Attribute) -> Option<String> {
    if !a.path().is_ident("cfg") {
        return None;
    }
    let nv: syn::MetaNameValue = a.parse_args().ok()?;
    if !nv.path.is_ident("feature") {
        return None;
    }
    match nv.value {
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) => Some(s.value()),
        _ => None,
    }
}

/// What a name of the prelude means in a combination of the features.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Meaning {
    /// Nothing (or a placeholder): it can't be used.
    Absent,
    One(String),
    /// Several globs' (rustc's ambiguity where it is used).
    Ambiguous(BTreeSet<String>),
}

/// The prelude's names in one combination: `enabled` the features on.
fn meanings(
    table: &Table,
    uses: &[(String, Option<String>, Option<String>)],
    packages: &BTreeMap<&str, BTreeSet<&str>>,
    gated: &BTreeSet<String>,
    enabled: &BTreeSet<&str>,
) -> BTreeMap<String, Meaning> {
    let on = |f: &Option<String>| f.as_deref().is_none_or(|f| enabled.contains(f));
    let mut out: BTreeMap<String, Meaning> = BTreeMap::new();
    // (the globs' names, of the packages' names: those of a type's form, the prelude's being the crates' items)
    for (krate, name, feature) in uses {
        if name.is_some() || !on(feature) {
            continue;
        }
        for n in packages.get(krate.as_str()).into_iter().flatten() {
            if !n.starts_with(|c: char| c.is_ascii_uppercase()) || table.onlys.iter().any(|(o, k)| o == n && k != krate)
            {
                continue;
            }
            let m = out.entry(n.to_string()).or_insert(Meaning::Absent);
            *m = match std::mem::replace(m, Meaning::Absent) {
                Meaning::Absent => Meaning::One(krate.clone()),
                Meaning::One(k) if k == *krate => Meaning::One(k),
                Meaning::One(k) => Meaning::Ambiguous([k, krate.clone()].into()),
                Meaning::Ambiguous(mut s) => {
                    s.insert(krate.clone());
                    Meaning::Ambiguous(s)
                }
            };
        }
    }
    // (a name used explicitly wins over the globs)
    for (krate, name, feature) in uses {
        if let Some(n) = name
            && on(feature)
            && krate.starts_with("kompoz_")
        {
            out.insert(n.clone(), Meaning::One(krate.clone()));
        }
    }
    for p in &table.picks {
        let feature = table.library_of(&p.krate).and_then(|l| l.feature.clone());
        let gated_on = feature.as_deref().is_none_or(|f| enabled.contains(f) || !gated.contains(f));
        out.insert(p.name.clone(), if gated_on { Meaning::One(p.krate.clone()) } else { Meaning::Absent });
    }
    for n in table.nones.iter().chain(&table.by_imports) {
        out.insert(n.clone(), Meaning::Absent);
    }
    out
}

/// (stage 20) The public items of the libraries' Kotlin packages that Kotlin names bare and the umbrella's prelude
/// doesn't bring into scope ([`crate::reachable`]): types (`clipboard: ClipboardManager`, the type of
/// `LocalClipboardManager.current`), free functions (`Dialog(onDismissRequest = …) { … }`) and values: (Rust's name,
/// crate, the public module a path reaches it by — `window` for `Dialog`, defined in the private `window::dialog`),
/// the fragments' `outside` records, by which the generated Rust names them by their paths. `bare_types`: the public
/// types whose Kotlin name is Rust's; `free`: the free functions and values (each Rust's name, crate, the module it
/// is defined in). A name the table picks or says `none` of is the table's; an item no public module has isn't
/// reachable at all, and left out.
pub fn outside_prelude(
    root: &Path,
    packages: &BTreeSet<(String, String)>,
    bare_types: &BTreeSet<(String, String, String)>,
    free: &BTreeSet<(String, String, String)>,
) -> Result<BTreeSet<(String, String, String)>, String> {
    let table = Table::parse(&fs::read_to_string(root.join(TABLE)).map_err(|e| format!("{TABLE}: {e}"))?)?;
    let lib = fs::read_to_string(root.join(UMBRELLA_LIB)).map_err(|e| format!("{UMBRELLA_LIB}: {e}"))?;
    let in_scope = crate::reachable::prelude_names(root, &lib)?;
    let mut modules: BTreeMap<String, Vec<(String, BTreeSet<String>)>> = BTreeMap::new();
    let crates: BTreeSet<&String> = bare_types.iter().chain(free).map(|(_, k, _)| k).collect();
    for krate in crates {
        if table.library_of(krate).is_some() {
            modules.insert(krate.clone(), crate::reachable::public_modules(root, krate)?);
        }
    }
    Ok(outside_of(&table, &in_scope, packages, bare_types, free, &modules))
}

/// (stage 20) The modules of the items [`outside_prelude`] takes that the prelude does bring into scope: (Rust's name,
/// crate, the public module a path reaches it by — `FocusRequester`, `kompoz_ui`, `focus` —), the fragments' `module`
/// records, by which an import names such a name by its module path (`import dev.kompozr.ui.focus.FocusRequester`).
/// The generated Rust names them as the prelude does.
pub fn prelude_modules(
    root: &Path,
    packages: &BTreeSet<(String, String)>,
    bare_types: &BTreeSet<(String, String, String)>,
    free: &BTreeSet<(String, String, String)>,
) -> Result<BTreeSet<(String, String, String)>, String> {
    let table = Table::parse(&fs::read_to_string(root.join(TABLE)).map_err(|e| format!("{TABLE}: {e}"))?)?;
    let lib = fs::read_to_string(root.join(UMBRELLA_LIB)).map_err(|e| format!("{UMBRELLA_LIB}: {e}"))?;
    let in_scope = crate::reachable::prelude_names(root, &lib)?;
    let mut modules: BTreeMap<String, Vec<(String, BTreeSet<String>)>> = BTreeMap::new();
    let crates: BTreeSet<&String> = bare_types.iter().chain(free).map(|(_, k, _)| k).collect();
    for krate in crates {
        if table.library_of(krate).is_some() {
            modules.insert(krate.clone(), crate::reachable::public_modules(root, krate)?);
        }
    }
    let types = bare_types.iter().filter(|(name, krate, _)| packages.contains(&(name.clone(), krate.clone())));
    Ok(types
        .chain(free)
        .filter(|(name, krate, _)| table.library_of(krate).is_some() && in_scope.contains(name))
        .filter_map(|(name, krate, defined)| {
            let module = crate::reachable::public_module_of(name, defined, modules.get(krate)?)?;
            (!module.is_empty()).then(|| (name.clone(), krate.clone(), module.to_string()))
        })
        .collect())
}

fn outside_of(
    table: &Table,
    in_scope: &BTreeSet<String>,
    packages: &BTreeSet<(String, String)>,
    bare_types: &BTreeSet<(String, String, String)>,
    free: &BTreeSet<(String, String, String)>,
    modules: &BTreeMap<String, Vec<(String, BTreeSet<String>)>>,
) -> BTreeSet<(String, String, String)> {
    let types = bare_types.iter().filter(|(name, krate, _)| packages.contains(&(name.clone(), krate.clone())));
    types
        .chain(free)
        .filter(|(name, krate, _)| {
            table.library_of(krate).is_some()
                && !in_scope.contains(name)
                && !table.nones.contains(name)
                && !table.picks.iter().any(|p| &p.name == name)
        })
        .filter_map(|(name, krate, defined)| {
            let module = crate::reachable::public_module_of(name, defined, modules.get(krate)?)?;
            Some((name.clone(), krate.clone(), module.to_string()))
        })
        .collect()
}

/// The prelude's rules (see the module's docs).
fn check_prelude(
    table: &Table,
    lib: &str,
    packages: &BTreeSet<(String, String)>,
    feature_map: &BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    let features: BTreeSet<String> = feature_map.keys().cloned().collect();
    let features = &features;
    let uses = prelude_uses(lib)?;
    let mut by_crate: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut by_name: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (name, krate) in packages {
        by_crate.entry(krate).or_default().insert(name);
        by_name.entry(name).or_default().insert(krate);
    }
    let mut errors = Vec::new();
    // (the table's picks: of names several crates' packages have, the crate one of them)
    for p in &table.picks {
        let crates = by_name.get(p.name.as_str()).cloned().unwrap_or_default();
        if !crates.contains(p.krate.as_str()) {
            errors.push(format!("{TABLE}: `{}` isn't a name of {}'s package", p.name, p.krate));
        } else if crates.len() < 2 {
            errors.push(format!("{TABLE}: `{}` is only {}'s: no pick needed", p.name, p.krate));
        }
        if uses.iter().any(|(_, n, _)| n.as_deref() == Some(p.name.as_str())) {
            errors.push(format!("{UMBRELLA_LIB}: `{}` is the table's pick: no `use` of it by hand", p.name));
        }
    }
    for (n, k) in &table.onlys {
        if !by_name.get(n.as_str()).is_some_and(|c| c.len() > 1 && c.contains(k.as_str())) {
            errors.push(format!("{TABLE}: `only {n} {k}`: not a name of {k}'s package and another's"));
        }
    }
    let kinds = table.nones.iter().map(|n| (n, "none")).chain(table.by_imports.iter().map(|n| (n, "by-import")));
    for (n, kind) in kinds {
        if by_name.get(n.as_str()).is_none_or(|c| c.len() < 2) {
            errors.push(format!("{TABLE}: `{n}` isn't a name of several crates' packages: no `{kind}` needed"));
        }
        if uses.iter().any(|(_, u, _)| u.as_deref() == Some(n.as_str())) {
            errors.push(format!("{UMBRELLA_LIB}: `{n}` is the table's `{kind}`, but the prelude uses it"));
        }
    }
    // ((stage 20) every name of a type's form two crates' packages have is the table's: the item the prelude and the
    // Kotlin front end mean by it decided there, not left to the globs' order or to rustc — an icon's name aside,
    // `Icons.Filled.Badge` being a member, never bare)
    let decided = |n: &str| {
        table.picks.iter().any(|p| p.name == n)
            || table.nones.iter().any(|x| x == n)
            || table.onlys.iter().any(|(x, _)| x == n)
            || table.by_imports.iter().any(|x| x == n)
    };
    for (name, crates) in &by_name {
        let not_icons: Vec<&str> = crates.iter().copied().filter(|k| !k.starts_with("kompoz_material_icons")).collect();
        if name.starts_with(|c: char| c.is_ascii_uppercase()) && not_icons.len() > 1 && !decided(name) {
            errors.push(format!(
                "{TABLE}: `{name}` is a name of {}' packages: `pick` the item a Compose app's import means by it, or \
                 `by-import` where Compose has no default",
                not_icons.join(", ")
            ));
        }
    }
    // (a name several crates' packages have, taken by hand: the table's to pick)
    for (krate, name, _) in &uses {
        let Some(name) = name else { continue };
        let crates = by_name.get(name.as_str()).cloned().unwrap_or_default();
        if krate.starts_with("kompoz_")
            && name.starts_with(|c: char| c.is_ascii_uppercase())
            && crates.contains(krate.as_str())
            && crates.len() > 1
        {
            errors.push(format!(
                "{UMBRELLA_LIB}: the prelude takes `{name}` from {krate} by hand, but {} have it too: pick it in {TABLE}",
                crates.iter().filter(|k| **k != krate).copied().collect::<Vec<_>>().join(", ")
            ));
        }
    }
    // (a gated library's crate is under its feature)
    for (krate, _, feature) in &uses {
        if let Some(l) = table.library_of(krate)
            && let Some(f) = &l.feature
            && features.contains(f)
            && feature.as_ref() != Some(f)
        {
            errors.push(format!("{UMBRELLA_LIB}: the prelude's `use` of {krate} must be `#[cfg(feature = \"{f}\")]`"));
        }
    }
    // (enabling a feature only adds names: each key combination against all of them)
    let gated: Vec<&str> =
        table.libraries.iter().filter_map(|l| l.feature.as_deref()).filter(|f| features.contains(*f)).collect();
    let every: Vec<&str> = feature_map.keys().map(String::as_str).collect();
    let all = closure(feature_map, &every);
    let full = meanings(table, &uses, &by_crate, features, &all);
    // (a feature with those it enables: `material3-adaptive` has material3's names)
    let mut combinations: Vec<BTreeSet<&str>> = vec![BTreeSet::new()];
    combinations.extend(gated.iter().map(|f| closure(feature_map, &[f])));
    combinations.extend(KEY_COMBINATIONS.iter().map(|c| closure(feature_map, c)));
    for c in &combinations {
        for (name, m) in meanings(table, &uses, &by_crate, features, c) {
            let in_full = full.get(&name).cloned().unwrap_or(Meaning::Absent);
            if m != Meaning::Absent && m != in_full {
                errors.push(format!(
                    "the prelude's `{name}` is {m:?} with the features {c:?}, {in_full:?} with all of them: pick it in {TABLE}"
                ));
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE_TEXT: &str = "library core - kompoz_ui kompoz_foundation\n\
                              library material3 material3 kompoz_material3\n\
                              library media media kompoz_media_engine\n\
                              # a comment\n\
                              pick Surface kompoz_material3 Surface\n";

    fn packages(rows: &[(&str, &str)]) -> BTreeSet<(String, String)> {
        rows.iter().map(|(n, k)| (n.to_string(), k.to_string())).collect()
    }

    #[test]
    fn the_table_reads() {
        let t = Table::parse(TABLE_TEXT).unwrap();
        assert_eq!(t.libraries.len(), 3);
        assert_eq!(t.libraries[0].feature, None);
        assert_eq!(t.library_of("kompoz_media_engine").unwrap().name, "media");
        assert_eq!(
            t.picks[0],
            Pick { name: "Surface".into(), krate: "kompoz_material3".into(), path: "Surface".into() }
        );
        assert!(Table::parse("library a a x\nlibrary b b x\n").unwrap_err().contains("two libraries"));
        assert!(Table::parse("nonsense\n").is_err());
    }

    #[test]
    fn manifest_sections() {
        let m = "[package]\nname = \"kompoz\"\n[features]\n# x\ntest = [\"dep:kompoz-test\"]\nmedia = []\n\
                 [dependencies]\nkompoz-ui = { path = \"../kompoz-ui\" }\nsyn = \"1\"\n";
        assert_eq!(manifest_features(m), BTreeSet::from(["test".to_string(), "media".to_string()]));
        let features = "[features]\nfull = [\n    \"a\", \"b\",\n    \"c\",\n]\na = [\"dep:x\", \"b\"] # (a note)\nb = [\"x/y\"]\nc = []\n";
        let map = manifest_feature_map(features);
        assert_eq!(map["full"], ["a", "b", "c"]);
        assert_eq!(map["a"], ["dep:x", "b"]);
        assert_eq!(closure(&map, &["a"]), BTreeSet::from(["a", "b"]));
        assert_eq!(closure(&map, &["full"]).len(), 4);
        assert_eq!(manifest_crates(m), BTreeSet::from(["kompoz_ui".to_string()]));
    }

    #[test]
    fn picks_and_markers_follow_the_gates() {
        let t = Table::parse(TABLE_TEXT).unwrap();
        let none = |_: &Library| false;
        assert_eq!(render_picks(&t, &none).lines().last(), Some("pub use kompoz_material3::Surface;"));
        assert!(!render_markers(&t, &none).contains("macro_rules!"));
        let material = |l: &Library| l.name == "material3";
        let picks = render_picks(&t, &material);
        assert!(
            picks.contains("#[cfg(feature = \"material3\")]\n#[allow(deprecated)]\npub use kompoz_material3::Surface;")
        );
        assert!(picks.contains(
            "#[cfg(not(feature = \"material3\"))]\n#[allow(deprecated)]\npub use crate::__unavailable::Surface;"
        ));
        let markers = render_markers(&t, &material);
        assert!(markers.contains("macro_rules! __kompoz_feature_material3"));
        assert!(markers.contains("needs the `material3` library (feature `material3` of `kompoz`)"));
        assert!(markers.contains("pub struct Surface;"));
        let umbrella = render_umbrella(
            &t,
            &packages(&[("Surface", "kompoz_material3"), ("Other", "kompoz_x")]),
            &BTreeSet::new(),
            &material,
        );
        assert!(umbrella.contains("library\tkompoz_material3\tmaterial3\tmaterial3\t1\n"));
        assert!(umbrella.contains("library\tkompoz_ui\tcore\t-\t0\n"));
        assert!(umbrella.contains("pick\tSurface\tkompoz_material3\n"));
        assert!(umbrella.contains("catalog\tSurface\tkompoz_material3\n") && !umbrella.contains("Other"));
        assert!(!umbrella.contains("icon-"));
    }

    #[test]
    fn icon_themes_have_markers_and_a_table() {
        let t = Table::parse(&format!(
            "{TABLE_TEXT}library icons icons kompoz_material_icons_core\n\
             icon-theme Filled icons-filled core\nicon-theme TwoTone icons-twotone\n"
        ))
        .unwrap();
        assert_eq!(t.icon_themes[0], IconTheme { theme: "Filled".into(), feature: "icons-filled".into(), core: true });
        assert_eq!(t.icon_themes[1].snake(), "two_tone");
        assert!(Table::parse("icon-theme Filled icons-filled extra\n").is_err());
        let markers = render_markers(&t, &|_| true);
        assert!(markers.contains("macro_rules! __kompoz_feature_icons_twotone"));
        assert!(markers.contains("needs the `icons-twotone` library (feature `icons-twotone` of `kompoz`)"));
        let icons = BTreeSet::from([
            ("AutoMirrored.Filled".to_string(), "ArrowBack".to_string()),
            ("Filled".to_string(), "Add".to_string()),
        ]);
        let umbrella = render_umbrella(&t, &BTreeSet::new(), &icons, &|_| true);
        assert!(umbrella.contains("icon-theme\tFilled\ticons-filled\t1\nicon-theme\tTwoTone\ticons-twotone\t0\n"));
        assert!(umbrella.contains("icon-core\tAutoMirrored.Filled\tArrowBack\nicon-core\tFilled\tAdd\n"));
        // (the real table's core set: kompoz-material-icons-core's data)
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let real = Table::parse(&fs::read_to_string(root.join(TABLE)).unwrap()).unwrap();
        let core = icon_core(root, &real).unwrap();
        assert!(core.contains(&("Filled".to_string(), "Search".to_string())));
        assert!(core.contains(&("AutoMirrored.Filled".to_string(), "ArrowBack".to_string())));
        assert!(!core.iter().any(|(theme, _)| theme.contains("Outlined")));
    }

    #[test]
    fn the_types_outside_the_prelude() {
        let t = Table::parse(TABLE_TEXT).unwrap();
        let p = packages(&[
            ("ClipboardManager", "kompoz_ui"),
            ("Surface", "kompoz_material3"),
            ("Box", "kompoz_foundation"),
        ]);
        let bare = |l: &[(&str, &str, &str)]| -> BTreeSet<(String, String, String)> {
            l.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect()
        };
        let types = bare(&[
            ("ClipboardManager", "kompoz_ui", "platform"),
            ("Box", "kompoz_foundation", "layout"),
            ("Surface", "kompoz_material3", "surface"),
            ("Hidden", "kompoz_ui", "platform"),
        ]);
        let free = bare(&[
            ("Dialog", "kompoz_ui", "window::dialog"),
            ("remember_x", "kompoz_ui", "window::dialog"),
            ("Row", "kompoz_foundation", "layout"),
            ("unreached", "kompoz_ui", "private"),
        ]);
        let names = |l: &[&str]| -> BTreeSet<String> { l.iter().map(|n| n.to_string()).collect() };
        let modules = BTreeMap::from([
            (
                "kompoz_ui".to_string(),
                vec![
                    (String::new(), names(&["platform", "window"])),
                    ("platform".to_string(), names(&["ClipboardManager", "Hidden"])),
                    ("window".to_string(), names(&["Dialog", "remember_x"])),
                ],
            ),
            ("kompoz_foundation".to_string(), vec![("layout".to_string(), names(&["Box", "Row"]))]),
        ]);
        let in_scope = names(&["Box", "Row"]);
        // (in scope: none; picked: the table's; not of the package: none; a free function or value of a private module
        // by the public module re-exporting it; one no public module has: none)
        assert_eq!(
            outside_of(&t, &in_scope, &p, &types, &free, &modules),
            bare(&[
                ("ClipboardManager", "kompoz_ui", "platform"),
                ("Dialog", "kompoz_ui", "window"),
                ("remember_x", "kompoz_ui", "window"),
            ])
        );
    }

    #[test]
    fn the_prelude_check() {
        // (`Canvas` the prelude's foundation's glob's, the UI's by its import)
        let decided = format!("{TABLE_TEXT}by-import Canvas\n");
        let t = Table::parse(&decided).unwrap();
        let p = packages(&[
            ("Surface", "kompoz_material3"),
            ("Surface", "kompoz_foundation"),
            ("Box", "kompoz_foundation"),
            ("MediaItem", "kompoz_media_engine"),
            ("Canvas", "kompoz_ui"),
            ("Canvas", "kompoz_foundation"),
            ("Badge", "kompoz_material3"),
            ("Badge", "kompoz_material_icons_extended"),
        ]);
        let features = BTreeMap::from([("material3".to_string(), vec![]), ("media".to_string(), vec![])]);
        let good = "pub mod prelude {\n pub use kompoz_foundation::*;\n #[cfg(feature = \"material3\")] pub use kompoz_material3::*;\n \
                    #[cfg(feature = \"media\")] pub use kompoz_media_engine::*;\n pub use kompoz_ui::Canvas;\n}\n";
        // (`Canvas` by hand where foundation has one too)
        let e = check_prelude(&t, good, &p, &features).unwrap_err();
        assert!(e.contains("takes `Canvas` from kompoz_ui by hand"), "{e}");
        assert!(e.contains("`Canvas` is the table's `by-import`, but the prelude uses it"), "{e}");
        let good = good.replace(" pub use kompoz_ui::Canvas;\n", "");
        // (an icon's name beside another crate's, `Badge`, is no name to decide: `Icons.Filled.Badge` is a member)
        check_prelude(&t, &good, &p, &features).unwrap();
        // (a gated crate's glob without its feature)
        let bad = good.replace("#[cfg(feature = \"media\")] ", "");
        assert!(check_prelude(&t, &bad, &p, &features).unwrap_err().contains("must be `#[cfg(feature = \"media\")]`"));
        // (without the pick, `Surface` would be foundation's without material3, ambiguous with it)
        let unpicked = Table::parse(&decided.replace("pick Surface kompoz_material3 Surface\n", "")).unwrap();
        let e = check_prelude(&unpicked, &good, &p, &features).unwrap_err();
        assert!(e.contains("the prelude's `Surface` is One(\"kompoz_foundation\")"), "{e}");
        // (with nothing gated, every combination is the full one; the name is still undecided)
        let e = check_prelude(&unpicked, &good, &p, &BTreeMap::new()).unwrap_err();
        assert_eq!(
            e,
            "crates/core/kompoz/libraries.txt: `Surface` is a name of kompoz_foundation, kompoz_material3' packages: \
             `pick` the item a Compose app's import means by it, or `by-import` where Compose has no default"
        );
        // (a `none`: no prelude's item)
        let none = Table::parse(&format!("{TABLE_TEXT}none Canvas\n")).unwrap();
        check_prelude(&none, &good, &p, &features).unwrap();
        let none = Table::parse(&format!("{decided}none Box\n")).unwrap();
        assert!(check_prelude(&none, &good, &p, &features).unwrap_err().contains("no `none` needed"));
        let lone = Table::parse(&format!("{decided}by-import Box\n")).unwrap();
        assert!(check_prelude(&lone, &good, &p, &features).unwrap_err().contains("no `by-import` needed"));
        assert!(Table::parse(&format!("{decided}pick Canvas kompoz_ui draw::Canvas\n")).unwrap_err().contains("twice"));
    }
}
