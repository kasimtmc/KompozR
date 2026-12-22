//! What the server answers inside the Kotlin, from what the generator knows of it (the regions' translations: their
//! [`Analysis`], their declarations, the module table's): hover, completion, definition, highlights, document
//! symbols, semantic tokens. rust-analyzer answers none of these there: its view of a `kompoz!` block is the macro's
//! expansion, not the Kotlin.

use crate::doc::{Doc, ModuleDecl};
use crate::json::Json;
use crate::names::{self, Imports};
use crate::tokens::{self, Names, SemanticToken};
use kompoz_kotlin::analysis::{Analysis, DeclKind, Declaration, LocalDecl, LocalKind, Target};
use kompoz_kotlin::index::{self, Item, Kind};
use kompoz_kotlin::module::ModuleTable;
use kompoz_kotlin::{Loc, OneSpan};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The kinds of every declaration a document's Kotlin can name: its regions' and the module table's.
/// ((stage 17 K11) a class's property and function of one name, `val label` and `fun label()`: the property's kind
/// under the name, the function's under `name()` too — what a call of the name is)
pub fn declaration_kinds(doc: &Doc) -> HashMap<String, DeclKind> {
    let mut out = HashMap::new();
    let mut put = |d: &Declaration| {
        let function = matches!(d.kind, DeclKind::Function | DeclKind::Composable);
        if function {
            out.insert(format!("{}()", d.kotlin), d.kind);
        }
        if !(function && out.get(&d.kotlin) == Some(&DeclKind::Property)) {
            out.insert(d.kotlin.clone(), d.kind);
        }
    };
    for m in doc.module_decls.iter() {
        put(&m.decl);
    }
    for t in &doc.translated {
        for d in &t.declarations {
            put(d);
        }
    }
    out
}

/// (stage 17 K11) Whether the name ending at `end` of a region's Kotlin `text` is called (`(` or a trailing lambda's
/// `{` after it): what tells a class's function from its property of the name.
pub fn called_at(text: &str, end: usize) -> bool {
    let rest = text.get(end..).unwrap_or("").trim_start_matches([' ', '\t']);
    rest.starts_with('(') || rest.starts_with('{')
}

/// The Kotlin's semantic tokens, in the document's positions (a token over lines split, one a line).
pub fn semantic_tokens(doc: &Doc) -> Vec<SemanticToken> {
    let kinds = declaration_kinds(doc);
    let mut out = Vec::new();
    for (i, _) in doc.regions.iter().enumerate() {
        let names = Names { analysis: doc.translated.get(i).map(|t| &t.analysis), declarations: &kinds };
        let text = doc.kotlin(i);
        for t in tokens::kotlin_tokens(text, &names) {
            let (ty, modifiers) = tokens::legend_of(&t);
            let mut from = t.from;
            while from < t.to {
                let end = text[from..t.to].find('\n').map_or(t.to, |n| from + n);
                if end > from {
                    let a = doc.doc_offset(i, from);
                    let mut b = doc.doc_offset(i, end);
                    if b > a && doc.text.as_bytes().get(b - 1) == Some(&b'\r') {
                        b -= 1;
                    }
                    let (line, start) = doc.lines.position(&doc.text, a);
                    let (_, stop) = doc.lines.position(&doc.text, b);
                    if stop > start {
                        out.push(SemanticToken {
                            line: line as u32,
                            start: start as u32,
                            length: (stop - start) as u32,
                            ty,
                            modifiers,
                        });
                    }
                }
                from = end + 1;
            }
        }
    }
    out
}

// ---- Describing what a name is ---------------------------------------------------------------------------------

fn fenced(code: &str) -> String {
    format!("```kotlin\n{code}\n```")
}

/// A local's line: `val shown: String`.
fn local_line(l: &LocalDecl) -> String {
    let keyword = match l.kind {
        LocalKind::Var => "var ",
        LocalKind::Val => "val ",
        LocalKind::Param | LocalKind::LambdaParam => "",
    };
    if l.ty.is_empty() { format!("{keyword}{}", l.name) } else { format!("{keyword}{}: {}", l.name, l.ty) }
}

/// An API item as Kotlin declares it, Kotlin's types and defaults ([`crate::signature`]).
pub fn item_signature(i: &Item) -> String {
    crate::signature::item_signature(i)
}

/// An API item's import as a hover's line (`import plyg.kompozr.material3.Text`), or nothing (a member, Kotlin's
/// own name).
fn import_line(i: &Item) -> String {
    names::import_of(i).or_else(|| names::member_import_of(i)).map(|p| format!("\n\n`import {p}`")).unwrap_or_default()
}

/// Where an API item is in Rust: `kompoz_foundation::layout::padding::Modifier::padding`.
pub fn item_path(krate: &str, module: &str, owner: &str, rust: &str) -> String {
    let mut parts: Vec<&str> = vec![krate];
    if !module.is_empty() {
        parts.push(module);
    }
    if !owner.is_empty() && owner != rust {
        parts.push(owner);
    }
    parts.push(rust);
    parts.join("::")
}

/// The API item a reference names.
pub fn api_item(kotlin: &str, rust: &str, krate: &str, module: &str, owner: &str) -> Option<&'static Item> {
    index::lookup(kotlin)
        .iter()
        .find(|i| i.rust == rust && i.krate == krate && i.module == module && i.owner == owner)
        .or_else(|| index::by_rust(rust).find(|i| i.krate == krate && i.module == module && i.owner == owner))
}

/// A declaration of the document or of the module table, by Kotlin's qualified name: (the region it's in, or the
/// module table's file), the declaration.
pub enum Found<'a> {
    Here(usize, &'a Declaration),
    Module(&'a ModuleDecl),
}

pub fn find_declaration<'a>(doc: &'a Doc, kotlin: &str) -> Option<Found<'a>> {
    find_declaration_as(doc, kotlin, None)
}

/// [`find_declaration`], of a class's property and function of one name (stage 17 K11) the function's where `call`
/// says the name is called, the property's where it says it is read.
pub fn find_declaration_as<'a>(doc: &'a Doc, kotlin: &str, call: Option<bool>) -> Option<Found<'a>> {
    // (a property where a read is meant, a function where a call is; any other declaration as it is)
    let fits = |d: &Declaration| match (call, d.kind) {
        (Some(c), DeclKind::Function | DeclKind::Composable) => c,
        (Some(c), DeclKind::Property) => !c,
        _ => true,
    };
    for (i, t) in doc.translated.iter().enumerate() {
        let mut named = t.declarations.iter().filter(|d| d.kotlin == kotlin);
        if let Some(first) = named.next() {
            let d = if fits(first) { first } else { named.find(|d| fits(d)).unwrap_or(first) };
            return Some(Found::Here(i, d));
        }
    }
    let here = doc.path.as_deref().map(crate::workspace::key);
    let mut named = doc
        .module_decls
        .iter()
        .filter(|m| here.as_ref() != Some(&crate::workspace::key(&m.file)))
        .filter(|m| m.decl.kotlin == kotlin);
    let first = named.next()?;
    Some(Found::Module(if fits(&first.decl) { first } else { named.find(|m| fits(&m.decl)).unwrap_or(first) }))
}

fn declaration_markdown(d: &Declaration, file: Option<&Path>) -> String {
    let mut s = fenced(&d.detail);
    s += &format!("\n\nRust: `{}`", d.rust);
    if let Some(f) = file.and_then(|f| f.file_name()) {
        s += &format!(" · {}", f.to_string_lossy());
    }
    s
}

/// The hover at a document offset in the Kotlin (none where the generator knows nothing there).
pub fn hover(doc: &Doc, offset: usize) -> Option<Json> {
    let (region, k) = doc.region_at(offset)?;
    let t = doc.translated.get(region)?;
    let a = &t.analysis;
    let ty = a.type_at(k);
    let (text, loc): (String, Loc) = if let Some(r) = a.reference_at(k) {
        let text = match &r.target {
            Target::Local(at) => {
                let l = a.locals.iter().find(|l| l.loc == *at)?;
                fenced(&local_line(l))
            }
            Target::Declaration(kotlin) => {
                match find_declaration_as(doc, kotlin, Some(called_at(doc.kotlin(region), r.loc.end.offset))) {
                    Some(Found::Here(_, d)) => declaration_markdown(d, None),
                    Some(Found::Module(m)) => declaration_markdown(&m.decl, Some(&m.file)),
                    None => fenced(kotlin),
                }
            }
            Target::Api { kotlin, rust, krate, module, owner } => {
                let path = item_path(krate, module, owner, rust);
                match api_item(kotlin, rust, krate, module, owner) {
                    Some(i) => format!("{}{}\n\nRust: `{path}`", fenced(&item_signature(i)), import_line(i)),
                    None => format!("{}\n\nRust: `{path}`", fenced(kotlin)),
                }
            }
        };
        let text = match ty {
            Some(t)
                if t.loc == r.loc
                    || t.loc.start.offset <= r.loc.start.offset && r.loc.end.offset <= t.loc.end.offset =>
            {
                if matches!(r.target, Target::Local(_)) { text } else { format!("{text}\n\nType: `{}`", t.ty) }
            }
            _ => text,
        };
        (text, r.loc)
    } else if let Some(local) = a.locals.iter().find(|l| l.loc.start.offset <= k && k <= l.loc.end.offset) {
        (fenced(&local_line(local)), local.loc)
    } else if let Some(d) = t.declarations.iter().find(|d| d.name.start.offset <= k && k <= d.name.end.offset) {
        (declaration_markdown(d, None), d.name)
    } else if let Some((found, loc)) = member_declaration(doc, region, k) {
        let text = match found {
            Found::Here(_, d) => declaration_markdown(d, None),
            Found::Module(m) => declaration_markdown(&m.decl, Some(&m.file)),
        };
        (text, loc)
    } else {
        let ty = ty?;
        (fenced(&ty.ty), ty.loc)
    };
    Some(Json::object([
        ("contents", Json::object([("kind", "markdown".into()), ("value", text.into())])),
        ("range", doc.range(region, loc)),
    ]))
}

/// The crate's declaration a member name at `k` (`receiver.name`) is of, by the receiver's type, and the name's
/// stretch: what a member read of the crate's own classes is (the generator records no reference there).
fn member_declaration(doc: &Doc, region: usize, k: usize) -> Option<(Found<'_>, Loc)> {
    let text = doc.kotlin(region);
    let k = crate::text::floor_char(text, k.min(text.len()));
    let is_part = |c: char| kompoz_kotlin::lexer::ident_part(c);
    let start = text[..k].char_indices().rev().take_while(|(_, c)| is_part(*c)).last().map_or(k, |(i, _)| i);
    let end = k + text[k..].char_indices().take_while(|(_, c)| is_part(*c)).last().map_or(0, |(i, c)| i + c.len_utf8());
    if start == end {
        return None;
    }
    let before = &text[..start];
    let receiver_end = before.strip_suffix("?.").or_else(|| before.strip_suffix('.'))?.trim_end().len();
    let a = &doc.translated.get(region)?.analysis;
    let ty = receiver_type(a, None, text, receiver_end)?;
    let member = format!("{}.{}", type_base(&ty), &text[start..end]);
    let found = find_declaration_as(doc, &member, Some(called_at(text, end)))?;
    let at = |offset| kompoz_kotlin::Pos { offset, line: 0, column: 0 };
    Some((found, Loc::new(at(start), at(end))))
}

// ---- Definition ------------------------------------------------------------------------------------------------

/// Where a name in the Kotlin is declared.
pub enum Definition {
    /// A place: an LSP `Location`.
    Location(Json),
    /// A Rust item (an API item, or one of the crate's): found by rust-analyzer's workspace symbols, of its name,
    /// its URI holding `place` (its crate's directory: `/kompoz-ui/`; the package's URI).
    Api {
        rust: String,
        place: String,
        module: String,
        owner: String,
    },
    None,
}

/// An LSP location of a Kotlin stretch in a file the module table read (its text: an open document's, else the
/// file's): the stretch's lines and columns are the file's.
pub fn file_location(path: &Path, loc: Loc, text: &str) -> Json {
    let lines = crate::text::Lines::new(text);
    let offset = |p: kompoz_kotlin::Pos| {
        let start = lines.start((p.line as usize).saturating_sub(1), text);
        let mut o = start;
        for (n, (i, _)) in text[start..].char_indices().enumerate() {
            o = start + i;
            if n + 1 >= p.column as usize {
                return o;
            }
        }
        o.max(text.len())
    };
    let (from, to) = (offset(loc.start), offset(loc.end));
    Json::object([("uri", crate::doc::path_to_uri(path).into()), ("range", lines.range(text, from, to.max(from)))])
}

pub fn definition(
    doc: &Doc,
    offset: usize,
    rust_items: &[kompoz_kotlin::module::RustItem],
    text_of: &dyn Fn(&Path) -> Option<String>,
) -> Definition {
    let Some((region, k)) = doc.region_at(offset) else { return Definition::None };
    let Some(t) = doc.translated.get(region) else { return Definition::None };
    let here = |region: usize, loc: Loc| {
        Definition::Location(Json::object([("uri", doc.uri.clone().into()), ("range", doc.range(region, loc))]))
    };
    let Some(r) = t.analysis.reference_at(k) else {
        if let Some((found, _)) = member_declaration(doc, region, k) {
            return match found {
                Found::Here(i, d) => here(i, d.name),
                Found::Module(m) => match text_of(&m.file) {
                    Some(text) => Definition::Location(file_location(&m.file, m.decl.name, &text)),
                    None => Definition::None,
                },
            };
        }
        // (a declaration's own name: itself)
        return match t.declarations.iter().find(|d| d.name.start.offset <= k && k <= d.name.end.offset) {
            Some(d) => here(region, d.name),
            None => Definition::None,
        };
    };
    match &r.target {
        Target::Local(at) => here(region, *at),
        Target::Declaration(kotlin) => {
            match find_declaration_as(doc, kotlin, Some(called_at(doc.kotlin(region), r.loc.end.offset))) {
                Some(Found::Here(i, d)) => here(i, d.name),
                Some(Found::Module(m)) => match text_of(&m.file) {
                    Some(text) => Definition::Location(file_location(&m.file, m.decl.name, &text)),
                    None => Definition::None,
                },
                None => {
                    // (the crate's own Rust item, as the module table has it)
                    let (owner, name) = match kotlin.rsplit_once('.') {
                        Some((o, n)) => (o, n),
                        None => ("", kotlin.as_str()),
                    };
                    match rust_items.iter().find(|r| r.kotlin == name && (owner.is_empty() || r.owner == owner)) {
                        Some(r) => Definition::Api {
                            rust: r.rust.clone(),
                            place: doc
                                .manifest
                                .as_deref()
                                .map(|m| crate::doc::path_to_uri(m) + "/")
                                .unwrap_or_default(),
                            module: r.module.clone(),
                            owner: r.owner.clone(),
                        },
                        None => Definition::None,
                    }
                }
            }
        }
        Target::Api { rust, krate, module, owner, .. } => Definition::Api {
            rust: rust.clone(),
            place: format!("/{}/", krate.replace('_', "-")),
            module: module.clone(),
            owner: owner.clone(),
        },
    }
}

/// Of rust-analyzer's workspace symbols, a Rust item's: its name, its URI holding `place` (see
/// [`Definition::Api`]), its owner the container when it has one, the module's file preferred.
pub fn pick_symbol(symbols: &Json, rust: &str, place: &str, module: &str, owner: &str) -> Option<Json> {
    let last_module = module.rsplit("::").next().unwrap_or("");
    let mut best: Option<(i32, Json)> = None;
    for s in symbols.array() {
        if s["name"].str() != rust {
            continue;
        }
        let uri = s["location"]["uri"].str();
        let mut score = 0;
        if uri.contains(place) {
            score += 4;
        }
        if !owner.is_empty() && s["containerName"].str() == owner {
            score += 2;
        }
        if !last_module.is_empty()
            && (uri.contains(&format!("/{last_module}.rs")) || uri.contains(&format!("/{last_module}/")))
        {
            score += 1;
        }
        if best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, s["location"].clone()));
        }
    }
    best.filter(|(s, _)| *s >= 4).map(|(_, l)| l)
}

// ---- Highlights ------------------------------------------------------------------------------------------------

/// The uses of what the name at `offset` refers to, in its region (and its declaration there).
pub fn highlights(doc: &Doc, offset: usize) -> Json {
    let Some((region, k)) = doc.region_at(offset) else { return Json::Array(Vec::new()) };
    let Some(t) = doc.translated.get(region) else { return Json::Array(Vec::new()) };
    let a = &t.analysis;
    let text = doc.kotlin(region);
    let function = |d: &Declaration| matches!(d.kind, DeclKind::Function | DeclKind::Composable);
    // ((stage 17 K11) whether the name is a call: a class's function, not its property of the name)
    let (target, call) = match a.reference_at(k) {
        Some(r) => (r.target.clone(), called_at(text, r.loc.end.offset)),
        None => match a.locals.iter().find(|l| l.loc.start.offset <= k && k <= l.loc.end.offset) {
            Some(l) => (Target::Local(l.loc), false),
            None => match t.declarations.iter().find(|d| d.name.start.offset <= k && k <= d.name.end.offset) {
                Some(d) => (Target::Declaration(d.kotlin.clone()), function(d)),
                None => return Json::Array(Vec::new()),
            },
        },
    };
    // (both of the name declared: the uses of the one meant)
    let twins = match &target {
        Target::Declaration(kotlin) => {
            let named: Vec<&Declaration> = t.declarations.iter().filter(|d| d.kotlin == *kotlin).collect();
            named.iter().any(|d| function(d)) && named.iter().any(|d| d.kind == DeclKind::Property)
        }
        _ => false,
    };
    let mut locs: Vec<Loc> = a
        .references
        .iter()
        .filter(|r| r.target == target && (!twins || called_at(text, r.loc.end.offset) == call))
        .map(|r| r.loc)
        .collect();
    match &target {
        Target::Local(at) => locs.push(*at),
        Target::Declaration(kotlin) => {
            locs.extend(
                t.declarations
                    .iter()
                    .filter(|d| d.kotlin == *kotlin && (!twins || function(d) == call))
                    .map(|d| d.name),
            );
        }
        Target::Api { .. } => {}
    }
    locs.sort_by_key(|l| l.start.offset);
    locs.dedup();
    Json::Array(locs.into_iter().map(|l| Json::object([("range", doc.range(region, l)), ("kind", 1.into())])).collect())
}

// ---- Document symbols ------------------------------------------------------------------------------------------

fn symbol_kind(k: DeclKind, member: bool) -> i64 {
    match k {
        DeclKind::Function | DeclKind::Composable if member => 6,
        DeclKind::Function | DeclKind::Composable => 12,
        DeclKind::Property if member => 7,
        DeclKind::Property => 13,
        DeclKind::Class | DeclKind::DataClass => 5,
        DeclKind::Object | DeclKind::Companion => 19,
        DeclKind::Enum => 10,
        DeclKind::EnumEntry => 22,
        DeclKind::Interface => 11,
        DeclKind::TypeAlias => 26,
        DeclKind::Constructor => 9,
    }
}

/// The Kotlin's declarations as LSP's document symbols: nested (`DocumentSymbol`s), or flat with their containers
/// (`SymbolInformation`s).
pub fn symbols(doc: &Doc, hierarchical: bool) -> Vec<Json> {
    let mut out = Vec::new();
    for (i, t) in doc.translated.iter().enumerate() {
        // (the declarations by their place: a class's constructor properties among its members)
        let mut decls: Vec<&Declaration> = t.declarations.iter().collect();
        decls.sort_by_key(|d| (d.range.start.offset, std::cmp::Reverse(d.range.end.offset)));
        if hierarchical {
            let mut roots: Vec<(String, Json)> = Vec::new();
            for d in decls {
                let (parent, name) = match d.kotlin.rsplit_once('.') {
                    Some((p, n)) => (Some(p), n),
                    None => (None, d.kotlin.as_str()),
                };
                let sym = Json::object([
                    ("name", name.into()),
                    ("detail", d.detail.clone().into()),
                    ("kind", symbol_kind(d.kind, parent.is_some()).into()),
                    ("range", doc.range(i, d.range)),
                    ("selectionRange", doc.range(i, d.name)),
                    ("children", Json::Array(Vec::new())),
                ]);
                match parent.and_then(|p| find_symbol(&mut roots, p)) {
                    Some(p) => p.entry("children").push(sym),
                    None => roots.push((d.kotlin.clone(), sym)),
                }
            }
            out.extend(roots.into_iter().map(|(_, s)| s));
        } else {
            for d in decls {
                let (parent, name) = match d.kotlin.rsplit_once('.') {
                    Some((p, n)) => (Some(p), n),
                    None => (None, d.kotlin.as_str()),
                };
                let mut sym = Json::object([
                    ("name", name.into()),
                    ("kind", symbol_kind(d.kind, parent.is_some()).into()),
                    ("location", Json::object([("uri", doc.uri.clone().into()), ("range", doc.range(i, d.range))])),
                ]);
                if let Some(p) = parent {
                    sym.set("containerName", p);
                }
                out.push(sym);
            }
        }
    }
    out
}

/// The symbol of qualified name `kotlin` among `roots` and their children (whose names are their last segment).
fn find_symbol<'a>(roots: &'a mut [(String, Json)], kotlin: &str) -> Option<&'a mut Json> {
    let (root, rest) = match kotlin.split_once('.') {
        Some((r, rest)) => (r, Some(rest)),
        None => (kotlin, None),
    };
    let sym = &mut roots.iter_mut().rev().find(|(k, _)| k == root)?.1;
    let Some(rest) = rest else { return Some(sym) };
    let mut at = sym;
    for part in rest.split('.') {
        let children = at.get_mut("children")?.array_mut()?;
        at = children.iter_mut().rev().find(|c| c["name"].str() == part)?;
    }
    Some(at)
}

// ---- Code actions ----------------------------------------------------------------------------------------------

/// The quick fixes of the generator's errors that name what to write instead (Compose's names, `@Composable`,
/// `import androidx.…`, whose messages say `` use `@Kompozable` ``: [`names::suggestions`]) in an LSP range of the
/// document: one for each suggestion; one fixing every such error of the file when there are several; the file's
/// as `source.fixAll` when `only` asks for it (an editor's fixes on save). `only`: LSP's `context.only`, the kinds
/// wanted (none: all).
pub fn code_actions(doc: &Doc, range: &Json, only: &[String]) -> Json {
    let wanted = |kind: &str| only.is_empty() || only.iter().any(|o| kind == o || kind.starts_with(&format!("{o}.")));
    let offset = |p: &Json| doc.lines.offset_of(&doc.text, p);
    let (from, to) = (offset(&range["start"]), offset(&range["end"]));
    let edit = |edits: Vec<Json>| Json::object([("changes", Json::object([(doc.uri.as_str(), Json::Array(edits))]))]);
    let mut actions = Vec::new();
    // (every fixable error of the file: its edit, of its one suggestion when it has one)
    let mut whole: Vec<(Json, Json)> = Vec::new();
    let mut here = 0;
    for d in doc.kotlin_diagnostics() {
        let suggested = names::suggestions(d["message"].str());
        if suggested.is_empty() {
            continue;
        }
        let (a, b) = (offset(&d["range"]["start"]), offset(&d["range"]["end"]));
        let written = doc.text.get(a..b).unwrap_or("");
        let text_edit =
            |s: &str| Json::object([("range", d["range"].clone()), ("newText", names::replacement(written, s).into())]);
        if suggested.len() == 1 {
            whole.push((d.clone(), text_edit(&suggested[0])));
        }
        if !(a <= to && from <= b) || !wanted("quickfix") {
            continue;
        }
        here += 1;
        for s in &suggested {
            actions.push(Json::object([
                ("title", format!("Use `{s}`").into()),
                ("kind", "quickfix".into()),
                ("diagnostics", Json::Array(vec![d.clone()])),
                ("isPreferred", (suggested.len() == 1).into()),
                ("edit", edit(vec![text_edit(s)])),
            ]));
        }
    }
    let all = |kind: &str| {
        let mut seen = std::collections::HashSet::new();
        let fixes: Vec<&(Json, Json)> = whole.iter().filter(|(_, e)| seen.insert(e["range"].dump())).collect();
        Json::object([
            ("title", "Use KompozR's names throughout the file".into()),
            ("kind", kind.into()),
            ("diagnostics", Json::Array(fixes.iter().map(|(d, _)| d.clone()).collect())),
            ("edit", edit(fixes.iter().map(|(_, e)| e.clone()).collect())),
        ])
    };
    if here > 0 && whole.len() > 1 {
        actions.push(all("quickfix"));
    }
    if !whole.is_empty() && !only.is_empty() && wanted("source.fixAll.kompoz") {
        actions.push(all("source.fixAll.kompoz"));
    }
    Json::Array(actions)
}

// ---- Completion ------------------------------------------------------------------------------------------------

/// LSP's completion item kinds.
mod item_kind {
    pub const METHOD: i64 = 2;
    pub const FUNCTION: i64 = 3;
    pub const CONSTRUCTOR: i64 = 4;
    pub const VARIABLE: i64 = 6;
    pub const CLASS: i64 = 7;
    pub const INTERFACE: i64 = 8;
    pub const PROPERTY: i64 = 10;
    pub const VALUE: i64 = 12;
    pub const ENUM: i64 = 13;
    pub const KEYWORD: i64 = 14;
    pub const ENUM_MEMBER: i64 = 20;
    pub const CONSTANT: i64 = 21;
}

fn decl_item_kind(k: DeclKind, member: bool) -> i64 {
    match k {
        DeclKind::Function | DeclKind::Composable if member => item_kind::METHOD,
        DeclKind::Function | DeclKind::Composable => item_kind::FUNCTION,
        DeclKind::Property if member => item_kind::PROPERTY,
        DeclKind::Property => item_kind::VARIABLE,
        DeclKind::Class | DeclKind::DataClass | DeclKind::Object | DeclKind::Companion | DeclKind::TypeAlias => {
            item_kind::CLASS
        }
        DeclKind::Enum => item_kind::ENUM,
        DeclKind::EnumEntry => item_kind::ENUM_MEMBER,
        DeclKind::Interface => item_kind::INTERFACE,
        DeclKind::Constructor => item_kind::CONSTRUCTOR,
    }
}

/// An API item's LSP completion item kind.
pub fn api_item_kind(i: &Item) -> i64 {
    match i.kind {
        Kind::Function | Kind::Overload => item_kind::FUNCTION,
        Kind::Method => item_kind::METHOD,
        Kind::Property => item_kind::PROPERTY,
        Kind::Value if !i.owner.is_empty() && i.owner == i.rust => item_kind::CLASS,
        Kind::Value => item_kind::VALUE,
        Kind::Constant => item_kind::CONSTANT,
        Kind::Variant => item_kind::ENUM_MEMBER,
        Kind::FunInterface => item_kind::INTERFACE,
    }
}

const KEYWORDS: &[&str] = &[
    "fun",
    "val",
    "var",
    "if",
    "else",
    "when",
    "for",
    "while",
    "do",
    "return",
    "break",
    "continue",
    "in",
    "is",
    "as",
    "null",
    "true",
    "false",
    "this",
    "object",
    "class",
    "data",
    "enum",
    "sealed",
    "interface",
    "private",
    "internal",
    "override",
    "open",
    "abstract",
    "companion",
    "typealias",
    "try",
    "catch",
    "finally",
    "throw",
    "by",
    "suspend",
    "inline",
    "const",
    "lateinit",
];

/// A completion list being made: every matching item with its rank ([`crate::rank`]), the best given.
pub struct Items {
    list: Vec<(Json, Rank)>,
    seen: std::collections::HashSet<String>,
    prefix: String,
    /// A composable can be called where the list is asked for.
    composable_here: bool,
    /// The crates the document's package depends on (none: not known, every crate of the index the same).
    deps: Option<Arc<std::collections::HashSet<String>>>,
    /// The document's own composables' names.
    composables: std::collections::HashSet<String>,
}

/// An item's rank: how it matches, whether it is a composable here or one that can't be called here, where it comes
/// from (`sort`: `0` locals and members, `1` the crate's Kotlin and the API's members, `2` the crate's Rust, `3` the
/// API of the libraries the package depends on, `4` keywords, `5` the API's other libraries, `6` the libraries not
/// there), then the label.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    hump: bool,
    context: u8,
    group: u8,
    other_case: bool,
    len: usize,
    label: String,
}

impl Items {
    pub fn new(prefix: &str, composable_here: bool, deps: Option<Arc<std::collections::HashSet<String>>>) -> Items {
        Items {
            list: Vec::new(),
            seen: Default::default(),
            prefix: prefix.to_string(),
            composable_here,
            deps,
            composables: Default::default(),
        }
    }

    /// Adds an item (unless it doesn't match or is there already): it, for more of its fields. `sort`: its group
    /// (see [`Rank`]).
    fn add(&mut self, label: &str, kind: i64, detail: &str, doc: Option<String>, sort: &str) -> Option<&mut Json> {
        if label.is_empty() {
            return None;
        }
        let m = crate::rank::matches(&self.prefix, label)?;
        if !self.seen.insert(format!("{label}\u{0}{detail}")) {
            return None;
        }
        let composable =
            detail.contains("@Kompozable") || detail.contains("@Composable") || self.composables.contains(label);
        let context = match (composable, self.composable_here) {
            (true, true) => 0,
            (false, _) => 1,
            // (a composable where none can be called: last of its kind)
            (true, false) => 2,
        };
        let rank = Rank {
            hump: m == crate::rank::Match::Hump,
            context,
            group: sort.parse().unwrap_or(9),
            other_case: m != crate::rank::Match::Exact,
            len: label.len(),
            label: label.to_string(),
        };
        let mut item = Json::object([
            ("label", label.into()),
            ("kind", kind.into()),
            ("detail", detail.into()),
            ("data", Json::object([("kompoz", true.into())])),
        ]);
        if let Some(d) = doc {
            item.set("documentation", Json::object([("kind", "markdown".into()), ("value", d.into())]));
        }
        self.list.push((item, rank));
        self.list.last_mut().map(|(i, _)| i)
    }

    /// The group of an API item of `krate` (`sort` its own): after the libraries the package depends on where it
    /// doesn't.
    fn api_sort<'s>(&self, krate: &str, sort: &'s str) -> &'s str {
        match &self.deps {
            Some(d) if !d.contains(krate) => "5",
            _ => sort,
        }
    }

    /// The names of the libraries the package doesn't have (the umbrella's catalog), each saying which it needs.
    fn absent_libraries(&mut self) {
        for (name, _) in index::index().catalog.iter() {
            if crate::rank::matches(&self.prefix, name).is_none() {
                continue;
            }
            if let Some(lib) = index::absent_library(name) {
                let kind = if name.starts_with(char::is_uppercase) { item_kind::CLASS } else { item_kind::FUNCTION };
                self.add(name, kind, &index::needs(name, lib), None, "6");
            }
        }
    }

    /// The list: its best [`crate::rank::MOST`] items in order, `isIncomplete` where more matched.
    pub fn finish(mut self) -> Json {
        self.list.sort_by(|a, b| a.1.cmp(&b.1));
        let incomplete = self.list.len() > crate::rank::MOST;
        self.list.truncate(crate::rank::MOST);
        let items = self
            .list
            .into_iter()
            .enumerate()
            .map(|(n, (mut item, _))| {
                item.set("sortText", format!("{n:04}"));
                item
            })
            .collect();
        Json::object([("isIncomplete", incomplete.into()), ("items", Json::Array(items))])
    }
}

/// The imports a completion adds: in a `.kt` file, or a `kompoz!` block that imports already (a block's names need
/// no import, it is the crate's Rust: one is added only where the block's author writes them).
struct Importer<'a> {
    doc: &'a Doc,
    region: usize,
    header: Imports,
}

impl Importer<'_> {
    fn new(doc: &Doc, region: usize) -> Importer<'_> {
        Importer { doc, region, header: Imports::read(doc.kotlin(region)) }
    }

    /// The edits importing `paths` (`plyg.kompozr.material3.Text`), those not in scope already: LSP `TextEdit`s.
    fn edits(&self, paths: &[String]) -> Vec<Json> {
        let text = self.doc.kotlin(self.region);
        let at_start = self.doc.lang == crate::doc::Lang::Kotlin;
        let mut needed: Vec<&str> = paths
            .iter()
            .map(String::as_str)
            .filter(|p| p.rsplit_once('.').is_some_and(|(package, name)| !self.header.has(package, name)))
            .collect();
        needed.sort_unstable();
        needed.dedup();
        // (no imports yet: the lines together, one block after the package or at the start)
        let groups: Vec<String> = if self.header.list.is_empty() && !needed.is_empty() {
            vec![needed.join("\nimport ")]
        } else {
            needed.iter().map(|p| p.to_string()).collect()
        };
        let pos = |offset| kompoz_kotlin::Pos { offset, line: 0, column: 0 };
        groups
            .iter()
            .filter_map(|path| self.header.insertion(text, path, at_start))
            .map(|(at, insert)| {
                let range = self.doc.range(self.region, Loc::new(pos(at), pos(at)));
                Json::object([("range", range), ("newText", insert.into())])
            })
            .collect()
    }

    /// `item` with the edits importing `paths`, and them named in its documentation.
    fn add_to(&self, item: &mut Json, paths: &[String]) {
        let edits = self.edits(paths);
        if edits.is_empty() {
            return;
        }
        let said: Vec<String> = paths.iter().map(|p| format!("`import {p}`")).collect();
        let doc = item["documentation"]["value"].str().to_string();
        let doc = if doc.is_empty() { said.join("\n") } else { format!("{}\n\n{doc}", said.join("\n")) };
        item.set("documentation", Json::object([("kind", "markdown".into()), ("value", doc.into())]));
        item.set("additionalTextEdits", Json::Array(edits));
    }
}

/// What the completion at a place is of: the name being written, and the receiver's end before a `.` (a member).
struct Spot {
    /// Where the name being written starts (the Kotlin offset), and it.
    start: usize,
    prefix: String,
    /// A member after `receiver.` (or `receiver?.`): the receiver's end.
    receiver_end: Option<usize>,
}

fn spot(text: &str, k: usize) -> Spot {
    let k = crate::text::floor_char(text, k.min(text.len()));
    let start = text[..k]
        .char_indices()
        .rev()
        .take_while(|(_, c)| kompoz_kotlin::lexer::ident_part(*c))
        .last()
        .map_or(k, |(i, _)| i);
    let before = &text[..start];
    let receiver_end = if let Some(b) = before.strip_suffix("?.") {
        Some(b.trim_end().len())
    } else if let Some(b) = before.strip_suffix('.') {
        // (`1..` isn't a member)
        (!b.ends_with('.')).then(|| b.trim_end().len())
    } else {
        None
    };
    Spot { start, prefix: text[start..k].to_string(), receiver_end }
}

/// The analysis of a region's text as it would read with the completion's spot settled: the name being written
/// taken out (a member's `.` too, the receiver left), so that the text parses as it did before the typing began.
fn settled(doc: &Doc, region: usize, spot: &Spot, k: usize, table: Option<Arc<ModuleTable>>) -> Analysis {
    let text = doc.kotlin(region);
    let k = crate::text::floor_char(text, k.min(text.len()));
    let (from, filler) = match spot.receiver_end {
        Some(end) => (end, ""),
        None => (spot.start, "__kompoz_completion"),
    };
    let mut changed = String::with_capacity(text.len() + filler.len());
    changed.push_str(&text[..from]);
    changed.push_str(filler);
    changed.push_str(&text[k..]);
    let t =
        kompoz_kotlin::translate(&changed, doc.regions[region].base, &OneSpan::default(), &doc.options(table, region));
    t.analysis.unwrap_or_default()
}

/// The Kotlin name of a type's base (`List<Int>?` → `List`).
fn type_base(ty: &str) -> &str {
    let t = ty.trim().trim_end_matches('?').trim_start_matches('(');
    t.split(['<', '?', ' ']).next().unwrap_or(t)
}

/// The extension traits of `kompoz_runtime::kt` whose methods are a Kotlin type's members.
fn kt_traits(base: &str) -> &'static [&'static str] {
    match base {
        "String" | "CharSequence" => &["KtStr", "KtNullableStr", "KtToRegex", "KtToString", "KtScope"],
        "List" | "MutableList" | "Iterable" | "Collection" | "Array" | "Sequence" | "Set" | "MutableSet" => &[
            "KtList",
            "KtMutableList",
            "KtIterable",
            "KtSum",
            "KtShuffle",
            "KtListOfLists",
            "KtListOfNullable",
            "KtToString",
            "KtScope",
        ],
        "Map" | "MutableMap" => &["KtMapExt", "KtMapLike", "KtToString", "KtScope"],
        "Int" | "Long" | "Short" | "Byte" => &["KtNumber", "KtAbs", "KtInc", "KtRangeBound", "KtToString", "KtScope"],
        "Float" | "Double" => &["KtNumber", "KtFloat", "KtAbs", "KtRangeBound", "KtToString", "KtScope"],
        "Char" => &["KtChar", "KtToString", "KtScope"],
        "Pair" => &["KtPair", "KtToString", "KtScope"],
        "Triple" => &["KtTriple", "KtToString", "KtScope"],
        "IntRange" | "ClosedRange" | "IntProgression" => &["KtClosedRange", "KtStep", "KtList", "KtScope"],
        _ => &["KtScope", "KtToString"],
    }
}

/// The completion list at a document offset in the Kotlin (`snippets`: the editor takes snippets, LSP's
/// `snippetSupport`).
pub fn completion(
    doc: &Doc,
    offset: usize,
    table: Option<Arc<ModuleTable>>,
    snippets: bool,
    deps: Option<Arc<std::collections::HashSet<String>>>,
) -> Json {
    let empty = Json::object([("isIncomplete", false.into()), ("items", Json::Array(Vec::new()))]);
    let Some((region, k)) = doc.region_at(offset) else { return empty };
    let text = doc.kotlin(region);
    let s = spot(text, k);
    let mut items = Items::new(&s.prefix, crate::rank::composable_context(doc, region, s.start), deps);
    for t in &doc.translated {
        items
            .composables
            .extend(t.declarations.iter().filter(|d| d.kind == DeclKind::Composable).map(|d| d.kotlin.clone()));
    }
    items
        .composables
        .extend(doc.module_decls.iter().filter(|m| m.decl.kind == DeclKind::Composable).map(|m| m.decl.kotlin.clone()));
    // (an import line's path: KompozR's packages, then a package's names)
    if let Some(list) = names::import_completion(text, k) {
        for i in list {
            items.add(&i.label, i.kind, &i.detail, None, "0");
        }
        return items.finish();
    }
    let importer = Importer::new(doc, region);
    // (after `@`: the annotations)
    if s.receiver_end.is_none() && text[..s.start].ends_with('@') {
        annotations(doc, &importer, &mut items);
        return items.finish();
    }
    let a = settled(doc, region, &s, k, table.clone());
    let current = doc.translated.get(region).map(|t| &t.analysis);
    match s.receiver_end {
        Some(end) => members(doc, &a, current, text, end, &importer, &mut items),
        None => {
            if snippets {
                snippet_items(&importer, &mut items);
            }
            names(doc, region, &a, current, s.start, table.as_deref(), &importer, &mut items)
        }
    }
    items.finish()
}

/// The annotations after `@`: KompozR's and Kotlin's the generator reads ([`names::ANNOTATIONS`]), with their
/// imports, and the annotation classes the Kotlin declares.
fn annotations(doc: &Doc, importer: &Importer, items: &mut Items) {
    for a in names::ANNOTATIONS {
        let detail = format!("annotation class {}", a.name);
        let Some(item) = items.add(a.name, item_kind::CLASS, &detail, Some(a.doc.to_string()), "0") else { continue };
        if let Some(p) = a.package {
            importer.add_to(item, &[format!("{p}.{}", a.name)]);
        }
    }
    for t in &doc.translated {
        for d in &t.declarations {
            if d.detail.contains("annotation class") && !d.kotlin.contains('.') {
                items.add(&d.kotlin, item_kind::CLASS, &d.detail, None, "1");
            }
        }
    }
}

/// Snippets of KompozR's Kotlin: a Kompozable function, a preview of one; their annotations imported.
const SNIPPETS: &[(&str, &str, &str, &[&str])] = &[
    (
        "kompozable",
        "@Kompozable fun …",
        "@Kompozable\nfun ${1:Name}(${2}) {\n\t$0\n}",
        &["plyg.kompozr.runtime.Kompozable"],
    ),
    (
        "preview",
        "@Preview @Kompozable fun …Preview()",
        "@Preview\n@Kompozable\nfun ${1:Name}Preview() {\n\t$0\n}",
        &["plyg.kompozr.preview.Preview", "plyg.kompozr.runtime.Kompozable"],
    ),
    (
        "state",
        "var … by remember { mutableStateOf(…) }",
        "var ${1:name} by remember { mutableStateOf(${2:0}) }",
        &[
            "plyg.kompozr.runtime.getValue",
            "plyg.kompozr.runtime.mutableStateOf",
            "plyg.kompozr.runtime.remember",
            "plyg.kompozr.runtime.setValue",
        ],
    ),
];

fn snippet_items(importer: &Importer, items: &mut Items) {
    const SNIPPET: i64 = 15;
    for (label, detail, body, imports) in SNIPPETS {
        let Some(item) = items.add(label, SNIPPET, detail, None, "0") else { continue };
        item.set("insertText", *body);
        item.set("insertTextFormat", 2);
        let paths: Vec<String> = imports.iter().map(|p| p.to_string()).collect();
        importer.add_to(item, &paths);
    }
}

/// The receiver's type at its end: the widest expression ending there the generator typed, else what the name just
/// before is (a local's type, a class or object named).
fn receiver_type(a: &Analysis, current: Option<&Analysis>, text: &str, end: usize) -> Option<String> {
    for an in [Some(a), current].into_iter().flatten() {
        if let Some(t) =
            an.types.iter().filter(|t| t.loc.end.offset == end).max_by_key(|t| t.loc.end.offset - t.loc.start.offset)
        {
            return Some(t.ty.clone());
        }
    }
    let name_start = text[..end]
        .char_indices()
        .rev()
        .take_while(|(_, c)| kompoz_kotlin::lexer::ident_part(*c))
        .last()
        .map(|(i, _)| i)?;
    let name = &text[name_start..end];
    for an in [Some(a), current].into_iter().flatten() {
        if let Some(l) = an.locals_at(name_start).into_iter().find(|l| l.name == name)
            && !l.ty.is_empty()
        {
            return Some(l.ty.clone());
        }
    }
    name.chars().next().filter(|c| c.is_uppercase()).map(|_| name.to_string())
}

fn members(
    doc: &Doc,
    a: &Analysis,
    current: Option<&Analysis>,
    text: &str,
    end: usize,
    importer: &Importer,
    items: &mut Items,
) {
    let Some(ty) = receiver_type(a, current, text, end) else { return };
    let base = type_base(&ty).to_string();
    let kinds = declaration_kinds(doc);
    // (the crate's own: a class's members, an object's, an enum's entries)
    let prefix = format!("{base}.");
    let mut own: Vec<(&Declaration, Option<&Path>)> = Vec::new();
    for t in &doc.translated {
        own.extend(t.declarations.iter().map(|d| (d, None)));
    }
    own.extend(doc.module_decls.iter().map(|m| (&m.decl, Some(m.file.as_path()))));
    for (d, file) in &own {
        if let Some(name) = d.kotlin.strip_prefix(&prefix)
            && !name.contains('.')
            && d.kind != DeclKind::Constructor
        {
            // ((stage 17 K11) a function beside a property of its name: each its own kind)
            let key = match d.kind {
                DeclKind::Function | DeclKind::Composable => format!("{}()", d.kotlin),
                _ => d.kotlin.clone(),
            };
            let kind = kinds.get(&key).copied().unwrap_or(d.kind);
            items.add(name, decl_item_kind(kind, true), &d.detail, decl_doc(d, *file), "0");
        }
    }
    // (the API's: the type's members and what it derefs to, the kt shims' extension members)
    let owner = index::rust_type(&base).unwrap_or(&base).to_string();
    let chain = index::deref_chain(&owner);
    let traits = kt_traits(&base);
    for i in index::ITEMS {
        let member = (chain.contains(&i.owner) && !i.owner.is_empty())
            || (i.owner.is_empty() && i.kind == Kind::Method && traits.contains(&i.via));
        if !member || i.kind == Kind::Overload {
            continue;
        }
        let label = i.kotlin.rsplit('.').next().unwrap_or(i.kotlin);
        let path = item_path(i.krate, i.module, i.owner, i.rust);
        let sort = items.api_sort(i.krate, "1");
        let item = items.add(label, api_item_kind(i), &item_signature(i), Some(format!("Rust: `{path}`")), sort);
        // (an extension, imported as Kotlin imports one: `Modifier.padding`'s `padding`)
        if let (Some(item), Some(import)) = (item, names::member_import_of(i)) {
            importer.add_to(item, &[import]);
        }
    }
}

/// (stage 17 K11) A completion item's documentation of the crate's own declaration: the file it is in (another
/// source's), the Rust it becomes as the generator names it (`label_0`, `describe_int`).
fn decl_doc(d: &Declaration, file: Option<&Path>) -> Option<String> {
    let rust = (!d.rust.is_empty()).then(|| format!("Rust: `{}`", d.rust));
    let file = file.and_then(|f| f.file_name()).map(|f| f.to_string_lossy().into_owned());
    match (file, rust) {
        (Some(f), Some(r)) => Some(format!("{f}\n\n{r}")),
        (f, r) => f.or(r),
    }
}

#[allow(clippy::too_many_arguments)]
fn names(
    doc: &Doc,
    region: usize,
    a: &Analysis,
    current: Option<&Analysis>,
    at: usize,
    table: Option<&ModuleTable>,
    importer: &Importer,
    items: &mut Items,
) {
    // (the locals that can be named here, innermost first)
    let mut locals = a.locals_at(at);
    if locals.is_empty()
        && let Some(c) = current
    {
        locals = c.locals_at(at);
    }
    for l in locals {
        items.add(&l.name, item_kind::VARIABLE, &local_line(l), None, "0");
    }
    // (the text's declarations and the module table's: top-level ones, and the members of the class the place is in)
    for t in &doc.translated {
        for d in &t.declarations {
            if !d.kotlin.contains('.') && d.kind != DeclKind::Constructor {
                items.add(&d.kotlin, decl_item_kind(d.kind, false), &d.detail, decl_doc(d, None), "1");
            }
        }
        for d in &t.declarations {
            let inside = d.range.start.offset <= at && at <= d.range.end.offset;
            if inside
                && matches!(d.kind, DeclKind::Class | DeclKind::DataClass | DeclKind::Object | DeclKind::Companion)
            {
                let prefix = format!("{}.", d.kotlin);
                for m in &t.declarations {
                    if let Some(name) = m.kotlin.strip_prefix(&prefix)
                        && !name.contains('.')
                        && m.kind != DeclKind::Constructor
                    {
                        items.add(name, decl_item_kind(m.kind, true), &m.detail, decl_doc(m, None), "0");
                    }
                }
            }
        }
    }
    for m in doc.module_decls.iter() {
        let private =
            m.decl.detail.split_whitespace().take_while(|w| *w != "fun" && *w != "val").any(|w| w == "private");
        if !m.decl.kotlin.contains('.') && !private && m.decl.kind != DeclKind::Constructor {
            items.add(
                &m.decl.kotlin,
                decl_item_kind(m.decl.kind, false),
                &m.decl.detail,
                decl_doc(&m.decl, Some(&m.file)),
                "1",
            );
        }
    }
    // (the crate's Rust items, as the API index's; (stage 17 K10) and the private functions of the Rust module the
    // Kotlin is translated in, as the generator sees them)
    if let Some(t) = table {
        let (call_file, call_line) = doc.call_site(Some(t), region);
        for r in t.rust.iter().chain(t.private_seen(call_file.as_deref(), call_line)) {
            if r.owner.is_empty() || r.owner == r.rust {
                let kind = match r.kind {
                    Kind::Function => item_kind::FUNCTION,
                    Kind::Value if r.owner == r.rust => item_kind::CLASS,
                    _ => item_kind::VALUE,
                };
                let path = if r.module.is_empty() {
                    format!("crate::{}", r.rust)
                } else {
                    format!("crate::{}::{}", r.module, r.rust)
                };
                items.add(&r.kotlin, kind, &path, None, "2");
            }
        }
    }
    // (the API's free functions, values and types)
    for i in index::ITEMS {
        let free = i.owner.is_empty() && matches!(i.kind, Kind::Function | Kind::Value | Kind::FunInterface);
        let ty = i.kind == Kind::Value && !i.owner.is_empty() && i.owner == i.rust;
        if !(free || ty) || i.kotlin.contains('.') {
            continue;
        }
        let path = item_path(i.krate, i.module, i.owner, i.rust);
        let sort = items.api_sort(i.krate, "3");
        let item = items.add(i.kotlin, api_item_kind(i), &item_signature(i), Some(format!("Rust: `{path}`")), sort);
        if let (Some(item), Some(import)) = (item, names::import_of(i)) {
            importer.add_to(item, &[import]);
        }
    }
    for k in KEYWORDS {
        items.add(k, item_kind::KEYWORD, "", None, "4");
    }
    items.absent_libraries();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots() {
        let s = spot("val x = note.ti", 15);
        assert_eq!((s.start, s.prefix.as_str(), s.receiver_end), (13, "ti", Some(12)));
        let s = spot("a?.", 3);
        assert_eq!((s.prefix.as_str(), s.receiver_end), ("", Some(1)));
        let s = spot("foo(Te", 6);
        assert_eq!((s.start, s.prefix.as_str(), s.receiver_end), (4, "Te", None));
        assert_eq!(spot("1..", 3).receiver_end, None);
        assert_eq!(type_base("List<Note>?"), "List");
    }

    #[test]
    fn snippets_import_what_kompozr_has() {
        for (label, _, _, imports) in SNIPPETS {
            for p in *imports {
                let (package, name) = p.rsplit_once('.').unwrap();
                let api = index::lookup(name).iter().any(|i| {
                    names::import_of(i).as_deref() == Some(p) || names::member_import_of(i).as_deref() == Some(p)
                });
                let annotation = names::ANNOTATIONS.iter().any(|a| a.name == name && a.package == Some(package));
                assert!(api || annotation, "{label}: {p}");
            }
        }
    }

    /// The quick fixes of the generator's errors in the form its messages have (KN's: `… use `X``).
    #[test]
    fn quick_fixes_of_the_generators_suggestions() {
        let text = "import androidx.compose.runtime.Composable\n\n@Composable\nfun A() {}\n";
        let mut doc = Doc::new("file:///w/src/a.kt", text.to_string(), 1);
        doc.manifest = Some(std::path::PathBuf::from("/w"));
        let at = |offset| kompoz_kotlin::Pos { offset, line: 0, column: 0 };
        let loc = |needle: &str, skip: usize| {
            let a = text.find(needle).unwrap() + skip;
            Loc::new(at(a), at(text.find(needle).unwrap() + needle.len()))
        };
        let error = kompoz_kotlin::Diagnostic::error;
        doc.translated = vec![crate::doc::Translated {
            diagnostics: vec![
                error(
                    loc("import androidx.compose.runtime.Composable", 0),
                    "`import androidx.compose.runtime.Composable` is Compose's package: use \
                     `import plyg.kompozr.runtime.Kompozable`",
                ),
                error(loc("@Composable", 1), "`@Composable` is Compose's name: use `@Kompozable`"),
                error(loc("fun A", 0), "something else"),
            ],
            ..Default::default()
        }];
        let line = |n: i64| {
            Json::object([
                ("start", Json::object([("line", n.into()), ("character", 0.into())])),
                ("end", Json::object([("line", n.into()), ("character", 1.into())])),
            ])
        };
        let texts = |a: &Json| -> Vec<String> {
            a["edit"]["changes"]["file:///w/src/a.kt"].array().iter().map(|e| e["newText"].str().to_string()).collect()
        };
        let r = code_actions(&doc, &line(2), &[]);
        assert_eq!(r[0]["title"].str(), "Use `@Kompozable`");
        assert_eq!(texts(&r[0]), ["Kompozable"]);
        assert_eq!(r[1]["title"].str(), "Use KompozR's names throughout the file");
        assert_eq!(texts(&r[1]), ["import plyg.kompozr.runtime.Kompozable", "Kompozable"]);
        let r = code_actions(&doc, &line(0), &["quickfix".to_string()]);
        assert_eq!(texts(&r[0]), ["import plyg.kompozr.runtime.Kompozable"]);
        let r = code_actions(&doc, &line(3), &[]);
        assert!(r.array().is_empty(), "no suggestion: no fix");
        let r = code_actions(&doc, &line(3), &["source.fixAll".to_string()]);
        assert_eq!((r.array().len(), r[0]["kind"].str()), (1, "source.fixAll.kompoz"));
        assert_eq!(texts(&r[0]).len(), 2);
    }

    #[test]
    fn an_api_items_symbol() {
        let at = |uri: &str, container: &str| {
            Json::object([
                ("name", "padding".into()),
                ("containerName", container.into()),
                ("location", Json::object([("uri", uri.into())])),
            ])
        };
        let symbols = Json::Array(vec![
            at("file:///w/crates/core/kompoz-ui/src/x.rs", "Modifier"),
            at("file:///w/crates/core/kompoz-foundation/src/other.rs", "Other"),
            at("file:///w/crates/core/kompoz-foundation/src/layout/padding.rs", "Modifier"),
        ]);
        let got = pick_symbol(&symbols, "padding", "/kompoz-foundation/", "layout::padding", "Modifier").unwrap();
        assert_eq!(got["uri"].str(), "file:///w/crates/core/kompoz-foundation/src/layout/padding.rs");
        assert!(pick_symbol(&symbols, "padding", "/kompoz-text/", "", "").is_none());
    }

    fn labels(list: &Json) -> Vec<String> {
        list["items"].array().iter().map(|i| i["label"].str().to_string()).collect()
    }

    /// (stage 20) Ranked: prefix matches before hump matches, composables first where they can be called (last where
    /// they can't), then locals, the crate's own, the libraries the package depends on, the others.
    #[test]
    fn completion_ranked_by_relevance() {
        let deps: Arc<std::collections::HashSet<String>> = Arc::new(["kompoz_foundation".to_string()].into());
        let fill = |items: &mut Items| {
            items.add("fooItem", item_kind::FUNCTION, "fun fooItem()", None, "3");
            let sort = items.api_sort("kompoz_animation", "3");
            items.add("fillAnimated", item_kind::FUNCTION, "fun fillAnimated()", None, sort);
            let sort = items.api_sort("kompoz_foundation", "3");
            items.add("fillMaxSize", item_kind::METHOD, "fun Modifier.fillMaxSize(fraction: Float = 1f)", None, sort);
            items.add("FilledButton", item_kind::FUNCTION, "@Kompozable fun FilledButton()", None, "3");
            items.add("first", item_kind::VARIABLE, "val first: Int", None, "0");
            items.add("nothing", item_kind::VARIABLE, "val nothing: Int", None, "0");
        };
        let mut items = Items::new("fi", true, Some(deps.clone()));
        fill(&mut items);
        let list = items.finish();
        assert_eq!(labels(&list), ["FilledButton", "first", "fillMaxSize", "fillAnimated", "fooItem"]);
        assert_eq!(list["isIncomplete"].as_bool(), Some(false));
        assert_eq!(list["items"][0]["sortText"].str(), "0000");
        // (outside a composable: the composable last of the prefix matches)
        let mut items = Items::new("fi", false, Some(deps));
        fill(&mut items);
        assert_eq!(labels(&items.finish()), ["first", "fillMaxSize", "fillAnimated", "FilledButton", "fooItem"]);
        // (humps: `fMS`)
        let mut items = Items::new("fMS", false, None);
        fill(&mut items);
        assert_eq!(labels(&items.finish()), ["fillMaxSize"]);
    }

    /// (stage 20) The list cut to its best, `isIncomplete` saying more matched.
    #[test]
    fn completion_cut_with_is_incomplete() {
        let mut items = Items::new("", false, None);
        for n in 0..crate::rank::MOST + 20 {
            items.add(&format!("name{n:03}"), item_kind::VARIABLE, "", None, "0");
        }
        let list = items.finish();
        assert_eq!(list["items"].array().len(), crate::rank::MOST);
        assert_eq!(list["isIncomplete"].as_bool(), Some(true));
        assert_eq!(list["items"][0]["label"].str(), "name000");
    }

    /// (stage 20) Composables first inside a composable's body and its content lambdas, not in a callback's.
    #[test]
    fn composable_contexts() {
        let text = "@Kompozable\nfun Screen() {\n    Column {\n        Button(onClick = { A }) { B }\n    }\n    C\n}\n\
                    fun plain() {\n    D\n}\n";
        let mut doc = Doc::new("file:///w/src/a.kt", text.to_string(), 1);
        doc.translate(None);
        let here = |needle: &str| crate::rank::composable_context(&doc, 0, text.find(needle).unwrap());
        assert!(here("C\n"), "a composable's body");
        assert!(!here("A }"), "a callback");
        assert!(!here("D\n"), "a plain function's body");
        assert!(here("B }"), "a button's content");
    }
}
