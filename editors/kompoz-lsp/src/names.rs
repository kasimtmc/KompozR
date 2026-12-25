//! (stage 16 KE) KompozR's own names in the editor: the packages the Kotlin imports KompozR's names from (one per
//! crate under `dev.kompozr`: the crate's name without `kompoz-`, `-` becoming `.`, so `kompoz-material3` is
//! `dev.kompozr.material3`; stage 20: before, `plyg.kompozr`, whose imports still translate with a warning), the
//! annotations, and what the server does with them:
//!
//! - completion inserts the import of what it completes ([`Imports::insertion`]) in a `.kr` file, or in a `kompoz!`
//!   block that imports already (a block's names need none: it is the crate's Rust);
//! - (stage 20) a name several items have is completed once for each, its package shown, and the import that makes
//!   the name a candidate's own is written wherever it is chosen — which items a name can mean, in which order and
//!   which of them needs no import is the generator's answer ([`kompoz_kotlin::candidates`]), not a list kept here;
//!   the generator's error of such a name, and rustc's of a name it doesn't find, have those imports as quick fixes;
//! - an `import` line is completed package by package, then the package's names ([`import_completion`]);
//! - the generator's errors about Compose's names (`@Composable`, `import androidx.…`), whose messages name
//!   KompozR's (`` use `@Kompozable` ``), are quick fixes ([`suggestions`], [`replacement`]): the generator is the one
//!   authority on what Compose's names become, the server reads its answer rather than keeping a table of its own.
//!   So is the warning of an import of the old root (`import plyg.kompozr.…`, `` use `import dev.kompozr.…` ``).
//!
//! What a package has is the API index's crate of each item ([`Item::krate`]); Kotlin's own names, the kt shims
//! (`kompoz_runtime::kt`), are no package's (they are `kotlin.*`'s, `java.*`'s), but the state delegates'
//! `getValue`/`setValue`, which Kotlin imports as Compose's runtime's.

use kompoz_kotlin::index::{Item, Kind};

/// KompozR's root package.
pub const ROOT: &str = kompoz_kotlin::names::ROOT;

/// A crate's package: `kompoz_material3_adaptive` (or `kompoz-material3-adaptive`) → `dev.kompozr.material3.adaptive`,
/// `kompoz_motion` → `dev.kompozr.motion`; a library's that isn't KompozR's own the one its index fragment declares
/// (`example_charts` → `com.example.charts`): the generator's packages, [`kompoz_kotlin::names::package_of`].
pub fn package_of(krate: &str) -> String {
    kompoz_kotlin::names::package_of(krate)
}

/// An annotation the Kotlin syntax reads, and the package it is imported from (none: Kotlin's own, `kotlin.*`,
/// imported by every Kotlin file).
pub struct Annotation {
    pub name: &'static str,
    pub package: Option<&'static str>,
    pub doc: &'static str,
}

/// The annotations offered after `@`: KompozR's (Compose's, under KompozR's names: `Kompozable`, …) and Kotlin's the
/// generator reads. Not index items (an annotation is no Rust item): kept here, as the generator's own list is its
/// code.
pub const ANNOTATIONS: &[Annotation] = &[
    Annotation { name: "Kompozable", package: Some("dev.kompozr.runtime"), doc: "A function that emits UI." },
    Annotation {
        name: "ReadOnlyKompozable",
        package: Some("dev.kompozr.runtime"),
        doc: "A Kompozable function that only reads (it emits no UI).",
    },
    Annotation {
        name: "NonRestartableKompozable",
        package: Some("dev.kompozr.runtime"),
        doc: "A Kompozable function that doesn't restart on its own.",
    },
    Annotation {
        name: "DisallowKompozableCalls",
        package: Some("dev.kompozr.runtime"),
        doc: "A lambda parameter whose body may not call Kompozable functions.",
    },
    Annotation { name: "Stable", package: Some("dev.kompozr.runtime"), doc: "A type whose changes are observed." },
    Annotation { name: "Immutable", package: Some("dev.kompozr.runtime"), doc: "A type that never changes." },
    Annotation {
        name: "Preview",
        package: Some("dev.kompozr.preview"),
        doc: "A preview of a Kompozable function: drawn by the editor's preview pane.",
    },
    Annotation {
        name: "PreviewLightDark",
        package: Some("dev.kompozr.preview"),
        doc: "Two previews: the light theme's and the dark one's.",
    },
    Annotation { name: "Suppress", package: None, doc: "Kotlin's: a warning not reported." },
    Annotation { name: "Deprecated", package: None, doc: "Kotlin's: a declaration not to use any more." },
    Annotation {
        name: "Serializable",
        package: Some("kotlinx.serialization"),
        doc: "kotlinx.serialization's: a class saved and restored (serde).",
    },
    Annotation {
        name: "SerialName",
        package: Some("kotlinx.serialization"),
        doc: "kotlinx.serialization's: a class's or a property's name when saved.",
    },
    Annotation { name: "Parcelize", package: Some("kotlinx.parcelize"), doc: "Android's: a Parcelable class." },
];

/// Whether an API item is one of Kotlin's own names (a kt shim's: `listOf`, `String.trim`): no package's.
fn kotlin_own(i: &Item) -> bool {
    kompoz_kotlin::candidates::kotlin_own(i)
}

/// What an API item is imported as, `dev.kompozr.material3.Text`, when a name in scope is: a free function, value
/// or type of its crate's package — by the module under it where the crate has several items of the name
/// (`dev.kompozr.media.engine.streaming.Container`: the name's candidate, [`kompoz_kotlin::candidates`]). None for a
/// member (its type's), Kotlin's own.
pub fn import_of(i: &Item) -> Option<String> {
    if !kompoz_kotlin::candidates::bare_item(i) {
        return None;
    }
    let found = kompoz_kotlin::candidates::of(i.kotlin);
    Some(found.of_item(i).map_or_else(|| format!("{}.{}", package_of(i.krate), i.kotlin), |c| c.import(i.kotlin)))
}

/// What a member is imported as when Kotlin imports it: an extension's (a method of an extension trait,
/// `Modifier.padding` → `dev.kompozr.foundation.padding`), not a type's own member.
pub fn member_import_of(i: &Item) -> Option<String> {
    if i.kind != Kind::Method || i.via.is_empty() || kotlin_own(i) {
        return None;
    }
    let name = i.kotlin.rsplit('.').next().unwrap_or(i.kotlin);
    Some(format!("{}.{name}", kompoz_kotlin::names::import_package(i.krate, name)))
}

/// Every crate that has names in a package, once, in order.
fn crates() -> Vec<&'static str> {
    let mut all: Vec<&'static str> =
        kompoz_kotlin::index::ITEMS.iter().filter(|i| !kotlin_own(i)).map(|i| i.krate).collect();
    all.sort_unstable();
    all.dedup();
    all
}

// ---- A Kotlin text's imports -------------------------------------------------------------------------------------

/// An `import` line of a Kotlin text.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    /// The line's start and end (its `\n` not included), offsets into the text.
    pub start: usize,
    pub end: usize,
    /// `a.b.C` (no `.*`).
    pub path: String,
    pub star: bool,
    /// `as D`'s name.
    pub alias: Option<String>,
}

/// A Kotlin text's header: its `package` line, its `import` lines (before its first declaration).
#[derive(Clone, Debug, Default)]
pub struct Imports {
    pub list: Vec<Import>,
    /// The `package` line's end.
    pub package_end: Option<usize>,
}

impl Imports {
    /// The header of `text`: its lines up to the first that is neither blank, a comment, a file annotation, the
    /// package nor an import.
    pub fn read(text: &str) -> Imports {
        let mut out = Imports::default();
        let mut offset = 0;
        let mut in_comment = false;
        for line in text.split_inclusive('\n') {
            let start = offset;
            offset += line.len();
            let body = line.trim_end_matches(['\n', '\r']);
            let end = start + body.len();
            let t = body.trim();
            if in_comment {
                in_comment = !t.contains("*/");
                continue;
            }
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if t.starts_with("/*") {
                in_comment = !t.contains("*/");
                continue;
            }
            if t.starts_with("@file:") {
                continue;
            }
            if t.starts_with("package ") {
                out.package_end = Some(end);
                continue;
            }
            let Some(rest) = t.strip_prefix("import ") else { break };
            let rest = rest.split("//").next().unwrap_or(rest).trim().trim_end_matches(';').trim();
            let (path, alias) = match rest.split_once(" as ") {
                Some((p, a)) => (p.trim(), Some(a.trim().to_string())),
                None => (rest, None),
            };
            let (path, star) = match path.strip_suffix(".*") {
                Some(p) => (p, true),
                None => (path, false),
            };
            out.list.push(Import { start, end, path: path.to_string(), star, alias });
        }
        out
    }

    /// Whether `name` of `package` is in scope by an import, or another `name` is (an import of it would clash):
    /// no import to add then.
    pub fn has(&self, package: &str, name: &str) -> bool {
        self.list.iter().any(|i| {
            (i.star && i.path == package)
                || i.alias.as_deref() == Some(name)
                || (i.alias.is_none() && !i.star && i.path.rsplit('.').next() == Some(name))
        })
    }

    /// The import that makes `name` a name of the text: an explicit one of it (not a wildcard), by its last name or
    /// its alias.
    pub fn binding(&self, name: &str) -> Option<&Import> {
        self.list
            .iter()
            .find(|i| !i.star && i.alias.as_deref().or_else(|| i.path.rsplit('.').next()).is_some_and(|n| n == name))
    }

    /// Where `import {path}` goes in the text, and the text to insert there: among the imports in order, after the
    /// package line, else where `headless` says a text without either gets its first.
    pub fn insertion(&self, text: &str, path: &str, headless: Headless) -> Option<(usize, String)> {
        let line = format!("import {path}");
        if let Some(first) = self.list.first() {
            let first_line = &text[first.start..first.end];
            let indent = &first_line[..first_line.len() - first_line.trim_start().len()];
            // (before the first import ordered after it, else after the last)
            return Some(match self.list.iter().find(|i| i.path.as_str() > path) {
                Some(next) => (next.start, format!("{indent}{line}\n")),
                None => (self.list.last().map_or(0, |i| i.end), format!("\n{indent}{line}")),
            });
        }
        if let Some(end) = self.package_end {
            return Some((end, format!("\n\n{line}")));
        }
        match headless {
            Headless::None => None,
            Headless::File => {
                let next_blank = text.lines().next().is_none_or(|l| l.trim().is_empty());
                Some((0, if next_blank { format!("{line}\n") } else { format!("{line}\n\n") }))
            }
            Headless::Block => {
                // (a line of its own before the block's first, indented as it is)
                let mut start = 0;
                for l in text.split_inclusive('\n') {
                    if !l.trim().is_empty() {
                        let indent = &l[..l.len() - l.trim_start().len()];
                        return Some((start, format!("{indent}{line}\n\n")));
                    }
                    start += l.len();
                }
                Some((0, format!("{line}\n")))
            }
        }
    }
}

/// Where a text with neither a `package` line nor an import gets its first import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Headless {
    /// Nowhere: a `kompoz!` block's names need no import (it is the crate's Rust), one is added only where the
    /// block's author writes them.
    None,
    /// At the start: a `.kr` file's.
    File,
    /// Before the first line of a `kompoz!` block: an import the name needs to mean what was chosen.
    Block,
}

// ---- Completion of an import line --------------------------------------------------------------------------------

/// What an `import` line's completion offers: a package's next segment, or a name of a package (a type, a
/// function, a value: `kind`), or `*`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportItem {
    pub label: String,
    /// LSP's completion item kind.
    pub kind: i64,
    pub detail: String,
}

/// The completion of the `import` line at `k` (a Kotlin text's offset): none when `k` isn't in one's path. The
/// name being written is the text after the path's last `.`.
pub fn import_completion(text: &str, k: usize) -> Option<Vec<ImportItem>> {
    let k = crate::text::floor_char(text, k.min(text.len()));
    let line_start = text[..k].rfind('\n').map_or(0, |n| n + 1);
    let before = text[line_start..k].trim_start();
    let path = before.strip_prefix("import")?;
    if !path.starts_with([' ', '\t']) {
        return None;
    }
    let path = path.trim_start();
    if !path.chars().all(|c| c == '.' || kompoz_kotlin::lexer::ident_part(c)) {
        return None;
    }
    let qualifier = path.rsplit_once('.').map_or("", |(q, _)| q);
    let mut out: Vec<ImportItem> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |label: &str, kind: i64, detail: String| {
        if seen.insert(label.to_string()) {
            out.push(ImportItem { label: label.to_string(), kind, detail });
        }
    };
    const MODULE: i64 = 9;
    // (the packages' next segments: `dev`, `kompozr`, `material3`, …; a library's that isn't KompozR's own the
    // ones it declares, `com`, `example`, `charts`, `axis`)
    let index = kompoz_kotlin::index::index();
    let crates = crates();
    let mut packages: Vec<(String, &'static str, &'static str)> =
        crates.iter().map(|k| (package_of(k), *k, "")).collect();
    for &(package, krate, module) in
        index.kotlin_packages.iter().filter(|(_, k, m)| !m.is_empty() && crates.contains(k))
    {
        packages.push((package.to_string(), krate, module));
    }
    for (package, _, _) in &packages {
        let rest =
            if qualifier.is_empty() { Some(package.as_str()) } else { package.strip_prefix(&format!("{qualifier}.")) };
        if let Some(rest) = rest {
            let segment = rest.split('.').next().unwrap_or(rest);
            let whole = if qualifier.is_empty() { segment.to_string() } else { format!("{qualifier}.{segment}") };
            push(segment, MODULE, whole);
        }
    }
    // (a package's names: its crate's that are imported by it)
    if let Some((_, krate, _)) = packages.iter().find(|(package, _, _)| package == qualifier) {
        push("*", MODULE, format!("every name of {qualifier}"));
        for i in kompoz_kotlin::index::ITEMS.iter().filter(|i| i.krate == *krate) {
            let name = match (kompoz_kotlin::candidates::bare_item(i), member_import_of(i)) {
                (true, _) => i.kotlin,
                (false, Some(_)) => i.kotlin.rsplit('.').next().unwrap_or(i.kotlin),
                (false, None) => continue,
            };
            if !index.packages_of(name, krate).iter().any(|p| p == qualifier) {
                continue;
            }
            push(name, crate::kotlin::api_item_kind(i), crate::kotlin::item_signature(i));
        }
        for a in ANNOTATIONS.iter().filter(|a| a.package == Some(qualifier)) {
            push(a.name, 7, format!("annotation class {}", a.name));
        }
    }
    Some(out)
}

// ---- The generator's suggestions ---------------------------------------------------------------------------------

/// What a diagnostic's message suggests instead of what it is about: `` … use `@Kompozable` `` →
/// `["@Kompozable"]`; `` … use `import a.B` or `import c.B` `` → both.
pub fn suggestions(message: &str) -> Vec<String> {
    let first = message.lines().next().unwrap_or("");
    let Some((_, rest)) = first.rsplit_once(": use ") else { return Vec::new() };
    let mut out = Vec::new();
    let mut rest = rest;
    while let Some(open) = rest.strip_prefix('`') {
        let Some(close) = open.find('`') else { break };
        out.push(open[..close].to_string());
        rest = &open[close + 1..];
        match rest.strip_prefix(" or ") {
            Some(r) => rest = r,
            None => break,
        }
    }
    out
}

/// The text replacing `written` (what a diagnostic is about) by a suggestion: the suggestion as it is when it is
/// of the same form (`import …` for an import line, keeping its `as` alias), else without what `written` doesn't
/// have (`Kompozable` for `Composable`, whose `@` isn't in the stretch).
pub fn replacement(written: &str, suggestion: &str) -> String {
    let w = written.trim();
    if let Some(path) = suggestion.strip_prefix("import ") {
        if w.starts_with("import") {
            let alias = w.split_once(" as ").map(|(_, a)| a.trim());
            return match alias {
                Some(a) if !suggestion.contains(" as ") => format!("import {path} as {a}"),
                _ => suggestion.to_string(),
            };
        }
        return path.to_string();
    }
    match suggestion.strip_prefix('@') {
        Some(name) if !w.starts_with('@') => name.to_string(),
        _ => suggestion.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages() {
        assert_eq!(package_of("kompoz_material3"), "dev.kompozr.material3");
        assert_eq!(package_of("kompoz-graphics"), "dev.kompozr.graphics");
        assert_eq!(package_of("kompoz_material3_adaptive"), "dev.kompozr.material3.adaptive");
        assert_eq!(package_of("kompoz_motion"), "dev.kompozr.motion");
        let text = kompoz_kotlin::index::lookup("Text").iter().find(|i| i.krate == "kompoz_material3");
        assert_eq!(text.and_then(import_of).as_deref(), Some("dev.kompozr.material3.Text"));
        let list_of = kompoz_kotlin::index::lookup("listOf").first();
        assert_eq!(list_of.and_then(import_of), None, "Kotlin's own: no package");
        let padding = kompoz_kotlin::index::lookup("padding").iter().find(|i| i.krate == "kompoz_foundation");
        assert_eq!(padding.and_then(member_import_of).as_deref(), Some("dev.kompozr.foundation.padding"));
    }

    #[test]
    fn a_header() {
        let text = "package a.b\n\n// x\nimport dev.kompozr.material3.Text\nimport dev.kompozr.ui.*\nimport x.Y as Z\n\nfun f() {}\nimport no.Thing\n";
        let h = Imports::read(text);
        assert_eq!(h.list.len(), 3);
        assert_eq!(h.package_end, Some(11));
        assert!(h.has("dev.kompozr.material3", "Text"));
        assert!(h.has("dev.kompozr.ui", "Modifier"));
        assert!(h.has("other", "Z"));
        assert!(!h.has("dev.kompozr.foundation", "Column"));
        assert!(!h.has("no", "Thing"), "an import after a declaration isn't the header's");
        // (in order among them)
        let (at, line) = h.insertion(text, "dev.kompozr.foundation.Column", Headless::None).unwrap();
        assert_eq!(
            (at, line.as_str()),
            (text.find("import dev.kompozr.material3").unwrap(), "import dev.kompozr.foundation.Column\n")
        );
        let (at, line) = h.insertion(text, "z.Z", Headless::None).unwrap();
        assert_eq!((at, line.as_str()), (text.find("\n\nfun").unwrap(), "\nimport z.Z"));
        // (after the package; at the start of a file; none in a block without imports)
        let h = Imports::read("package a\n\nfun f() {}\n");
        assert_eq!(
            h.insertion("package a\n\nfun f() {}\n", "p.Q", Headless::File),
            Some((9, "\n\nimport p.Q".to_string()))
        );
        let h = Imports::read("fun f() {}\n");
        assert_eq!(h.insertion("fun f() {}\n", "p.Q", Headless::File), Some((0, "import p.Q\n\n".to_string())));
        assert_eq!(h.insertion("fun f() {}\n", "p.Q", Headless::None), None);
        // (a block without imports: one the name needs, on a line of its own before the block's first)
        assert_eq!(
            h.insertion("\n    fun f() {}\n", "p.Q", Headless::Block),
            Some((1, "    import p.Q\n\n".to_string()))
        );
        let bound = Imports::read("import a.B\nimport c.D as E\nimport f.*\n");
        assert_eq!(bound.binding("B").map(|i| i.path.as_str()), Some("a.B"));
        assert_eq!(bound.binding("E").map(|i| i.path.as_str()), Some("c.D"));
        assert!(bound.binding("D").is_none() && bound.binding("f").is_none());
        // (a kompoz! block's, indented)
        let block = "\n    import dev.kompozr.ui.Modifier\n\n    fun f() {}\n";
        let h = Imports::read(block);
        let (at, line) = h.insertion(block, "dev.kompozr.material3.Text", Headless::None).unwrap();
        assert_eq!((at, line.as_str()), (1, "    import dev.kompozr.material3.Text\n"));
        let (at, line) = h.insertion(block, "dev.kompozr.ui.unit.Dp", Headless::None).unwrap();
        assert_eq!((at, line.as_str()), (block.find("\n\n").unwrap(), "\n    import dev.kompozr.ui.unit.Dp"));
    }

    #[test]
    fn import_lines() {
        let labels = |text: &str| -> Vec<String> {
            import_completion(text, text.len()).unwrap_or_default().into_iter().map(|i| i.label).collect()
        };
        // (one root, `dev.kompozr`; the old one, deprecated, isn't offered)
        assert_eq!(labels("import "), ["dev"]);
        assert_eq!(labels("import pl"), ["dev"]);
        assert!(labels("import plyg.").is_empty());
        assert_eq!(labels("import dev."), ["kompozr"]);
        assert!(labels("import dev.kompozr.").contains(&"motion".to_string()));
        assert!(labels("import dev.kompozr.motion.").contains(&"SunThumb".to_string()));
        let packages = labels("fun f() {}\nimport dev.kompozr.");
        for p in ["material3", "foundation", "graphics", "runtime", "ui"] {
            assert!(packages.contains(&p.to_string()), "{p} in {packages:?}");
        }
        let names = labels("import dev.kompozr.material3.");
        assert!(names.contains(&"Text".to_string()) && names.contains(&"*".to_string()), "{names:?}");
        assert!(labels("import dev.kompozr.runtime.").contains(&"Kompozable".to_string()));
        assert!(labels("import dev.kompozr.foundation.").contains(&"padding".to_string()), "an extension");
        assert_eq!(import_completion("val important = 1", 15), None);
        assert_eq!(import_completion("fun f() { Text(", 15), None);
    }

    #[test]
    fn the_generators_suggestions() {
        assert_eq!(suggestions("`@Composable` is Compose's name: use `@Kompozable`"), ["@Kompozable"]);
        assert_eq!(
            suggestions(
                "`import androidx.compose.ui.Alignment` is Compose's package: use `import a.Alignment` or `import b.Alignment`"
            ),
            ["import a.Alignment", "import b.Alignment"]
        );
        assert!(suggestions("unexpected `}`: nothing to close").is_empty());
        assert_eq!(replacement("Composable", "@Kompozable"), "Kompozable");
        assert_eq!(replacement("@Composable", "@Kompozable"), "@Kompozable");
        assert_eq!(replacement("createComposeRule", "createKompozRule"), "createKompozRule");
        assert_eq!(
            replacement("import androidx.compose.runtime.*", "import dev.kompozr.runtime.*"),
            "import dev.kompozr.runtime.*"
        );
        assert_eq!(
            replacement("import androidx.compose.ui.graphics.Color as C", "import dev.kompozr.graphics.Color"),
            "import dev.kompozr.graphics.Color as C"
        );
        assert_eq!(
            replacement("androidx.compose.ui.Modifier", "import dev.kompozr.ui.Modifier"),
            "dev.kompozr.ui.Modifier"
        );
    }
}
