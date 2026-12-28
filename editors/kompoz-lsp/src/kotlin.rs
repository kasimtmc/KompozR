//! What the server answers inside the Kotlin, from what the generator knows of it (the regions' translations: their
//! [`Analysis`], their declarations, the module table's): hover, completion, definition, highlights, document
//! symbols, semantic tokens. rust-analyzer answers none of these there: its view of a `kompoz!` block is the macro's
//! expansion, not the Kotlin.

use crate::doc::{Doc, ModuleDecl};
use crate::json::Json;
use crate::names::{self, Headless, Imports};
use crate::skeleton::Shape;
use crate::tokens::{self, Names, SemanticToken};
use kompoz_kotlin::analysis::{Analysis, DeclKind, Declaration, LocalDecl, LocalKind, Target};
use kompoz_kotlin::candidates;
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

/// An API item's import, as a hover says it (`dev.kompozr.material3.Text`), or none (a member, Kotlin's own name).
fn import_of(i: &Item) -> Option<String> {
    names::import_of(i).or_else(|| names::member_import_of(i))
}

/// (stage 20) Which of an API item's samples its documentation shows ([`api_markdown`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Samples {
    /// None (signature help's).
    None,
    /// The item's own overload's — a resolved call's, a completion's of one overload —: the samples whose call of
    /// the name is that overload (all of them where none is told to be).
    Overload,
    /// Every overload's: a name no call resolves.
    All,
}

/// (stage 20) An API item's documentation as a hover, a completion and signature help show it, in Android Studio's
/// order: its Kotlin declaration (`signature`: a hover's), its description and its parameters' (its library's
/// `docs.txt`, read when first asked for: Kotlin's names, the Rust-only parts left out), its samples (`samples`: a
/// hover's and a completion's, Kotlin blocks, as Compose's `@sample`, each marked with its overload where the name
/// has several), its import, the type at the hover (`ty`), and last, after a rule, where it is in Rust.
pub fn api_markdown(i: &Item, signature: bool, samples: Samples, import: Option<String>, ty: Option<&str>) -> String {
    let mut parts = Vec::new();
    if signature {
        parts.push(fenced(&item_signature(i)));
    }
    let docs = index::docs_of(i);
    // (a class's constructor without a description of its own: the type's)
    let text = docs.map(|d| d.text.as_str()).filter(|t| !t.is_empty()).or_else(|| {
        (i.kind == Kind::Value && i.owner == i.rust).then(|| index::type_docs(i.krate, i.module, i.rust)).flatten()
    });
    if let Some(t) = text {
        parts.push(t.to_string());
    }
    if let Some(d) = docs.filter(|d| !d.params.is_empty()) {
        let list: Vec<String> = d.params.iter().map(|(k, t)| format!("- `{k}` — {t}")).collect();
        parts.push(format!("**Parameters**\n\n{}", list.join("\n")));
    }
    if let Some(shown) = docs
        .filter(|d| samples != Samples::None && !d.samples.is_empty())
        .map(|d| shown_samples(i, &d.samples, samples))
        .filter(|shown| !shown.is_empty())
    {
        let title = if shown.len() == 1 { "**Sample**" } else { "**Samples**" };
        let blocks: Vec<String> = shown
            .iter()
            .map(|(code, of)| match of {
                Some(o) => format!("For `{}`:\n\n{}", overload_mark(o), fenced(code)),
                None => fenced(code),
            })
            .collect();
        parts.push(format!("{title}\n\n{}", blocks.join("\n\n")));
    }
    if let Some(p) = import {
        parts.push(format!("`import {p}`"));
    }
    if let Some(t) = ty {
        parts.push(format!("Type: `{t}`"));
    }
    parts.push(format!("---\n\nRust: `{}`", item_path(i.krate, i.module, i.owner, i.rust)));
    parts.join("\n\n")
}

/// (stage 20) The overloads of an API item's name: the items of its Kotlin name, owner and kind (`Slider`'s value and
/// state ones).
fn overloads_of(i: &Item) -> Vec<&'static Item> {
    index::lookup(i.kotlin).iter().filter(|o| o.owner == i.owner && o.kind == i.kind && o.via == i.via).collect()
}

/// (stage 20) The samples of `i`'s documentation `samples` (name, code) a hover shows ([`Samples`]: the overload's own,
/// or every overload's), each with the overload its call of the name is where the name has several (none: one
/// overload, or a sample no call of which the front end resolves).
fn shown_samples<'a>(
    i: &Item,
    samples: &'a [(String, String)],
    which: Samples,
) -> Vec<(&'a str, Option<&'static Item>)> {
    let overloads = overloads_of(i);
    if overloads.len() < 2 {
        return samples.iter().map(|(_, code)| (code.as_str(), None)).collect();
    }
    let marked: Vec<(&str, Option<&'static Item>)> = samples
        .iter()
        .map(|(name, code)| {
            let of = sample_calls(i, name, code)
                .into_iter()
                .find_map(|t| overloads.iter().copied().find(|o| same_item(o, &t)));
            (code.as_str(), of)
        })
        .collect();
    if which == Samples::All {
        return marked;
    }
    // (the overload's own, and those whose overload isn't told: not another overload's)
    marked.into_iter().filter(|(_, of)| of.is_none_or(|o| same_item(o, &key_of(i)))).collect()
}

/// An API item's identity: (crate, module, owner, Rust name).
type ItemKey = (String, String, String, String);

fn key_of(i: &Item) -> ItemKey {
    (i.krate.to_string(), i.module.to_string(), i.owner.to_string(), i.rust.to_string())
}

fn same_item(i: &Item, k: &ItemKey) -> bool {
    i.krate == k.0 && i.module == k.1 && i.owner == k.2 && i.rust == k.3
}

/// (stage 20) The API items a sample's code calls by `i`'s Kotlin name, as the front end resolves them: the code
/// translated in a composable function, under a wildcard import of `i`'s package (the sample's file's own imports
/// aren't kept with it). Kept once worked out, by the sample's name.
fn sample_calls(i: &Item, name: &str, code: &str) -> Vec<ItemKey> {
    use std::sync::{Mutex, OnceLock};
    static FOUND: OnceLock<Mutex<HashMap<String, Vec<ItemKey>>>> = OnceLock::new();
    let key = format!("{}\t{}\t{name}", i.krate, i.kotlin);
    let found = FOUND.get_or_init(Default::default);
    if let Some(v) = found.lock().ok().and_then(|f| f.get(&key).cloned()) {
        return v;
    }
    let package = kompoz_kotlin::names::package_of(i.krate);
    let text = format!("import {package}.*\n\n@Kompozable\nfun KompozSample() {{\n{code}\n}}\n");
    let opts = kompoz_kotlin::Options { analyze: true, keyed_calls: true, ..Default::default() };
    let t = kompoz_kotlin::translate(&text, kompoz_kotlin::Pos::start(1, 1), &OneSpan::default(), &opts);
    let last = i.kotlin.rsplit('.').next().unwrap_or(i.kotlin);
    let calls: Vec<ItemKey> = t
        .analysis
        .map(|a| a.references)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| match r.target {
            Target::Api { kotlin, rust, krate, module, owner } if kotlin.rsplit('.').next() == Some(last) => {
                Some((krate, module, owner, rust))
            }
            _ => None,
        })
        .collect();
    if let Ok(mut f) = found.lock() {
        f.insert(key, calls.clone());
    }
    calls
}

/// (stage 20) An overload as a sample's mark names it: its name and the parameters a call must give, Kotlin's types
/// (`Slider(state: SliderState, …)`).
fn overload_mark(o: &Item) -> String {
    let this = crate::signature::owner_type(o);
    let given: Vec<String> = o
        .params
        .iter()
        .filter(|p| p.default == index::Default::None && !p.vararg && p.lambda.is_none())
        .map(|p| format!("{}: {}", p.kotlin, crate::signature::param_type_in(p, this, o.krate)))
        .collect();
    let more = o.params.len() > given.len();
    let rest = match (given.is_empty(), more) {
        (true, true) => "…".to_string(),
        (false, true) => format!("{}, …", given.join(", ")),
        _ => given.join(", "),
    };
    format!("{}({rest})", o.kotlin.rsplit('.').next().unwrap_or(o.kotlin))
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

fn declaration_markdown(d: &Declaration, file: Option<&Path>, ty: Option<&str>) -> String {
    let mut s = fenced(&d.detail);
    if let Some(t) = ty {
        s += &format!("\n\nType: `{t}`");
    }
    s += &format!("\n\n---\n\nRust: `{}`", d.rust);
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
        // (the type of what is hovered, where it is the reference's: not a local's, which its line says, nor
        // `Unit`, a composable's or a function's that gives nothing)
        let shown_ty = ty
            .filter(|t| {
                t.loc == r.loc || t.loc.start.offset <= r.loc.start.offset && r.loc.end.offset <= t.loc.end.offset
            })
            .filter(|t| !matches!(r.target, Target::Local(_)) && t.ty != "Unit")
            .map(|t| t.ty.as_str());
        let text = match &r.target {
            Target::Local(at) => {
                let l = a.locals.iter().find(|l| l.loc == *at)?;
                fenced(&local_line(l))
            }
            Target::Declaration(kotlin) => {
                match find_declaration_as(doc, kotlin, Some(called_at(doc.kotlin(region), r.loc.end.offset))) {
                    Some(Found::Here(_, d)) => declaration_markdown(d, None, shown_ty),
                    Some(Found::Module(m)) => declaration_markdown(&m.decl, Some(&m.file), shown_ty),
                    None => typed(fenced(kotlin), shown_ty),
                }
            }
            Target::Api { kotlin, rust, krate, module, owner } => match api_item(kotlin, rust, krate, module, owner) {
                Some(i) => api_markdown(i, true, Samples::Overload, import_of(i), shown_ty),
                None => {
                    let path = item_path(krate, module, owner, rust);
                    format!("{}\n\n---\n\nRust: `{path}`", typed(fenced(kotlin), shown_ty))
                }
            },
        };
        (text, r.loc)
    } else if let Some(local) = a.locals.iter().find(|l| l.loc.start.offset <= k && k <= l.loc.end.offset) {
        (fenced(&local_line(local)), local.loc)
    } else if let Some(d) = t.declarations.iter().find(|d| d.name.start.offset <= k && k <= d.name.end.offset) {
        (declaration_markdown(d, None, None), d.name)
    } else if let Some((found, loc)) = member_declaration(doc, region, k) {
        let text = match found {
            Found::Here(_, d) => declaration_markdown(d, None, None),
            Found::Module(m) => declaration_markdown(&m.decl, Some(&m.file), None),
        };
        (text, loc)
    } else if let Some((i, loc)) = unresolved_api_name(doc, region, k) {
        // ((stage 20) an API name no call resolves: its first overload's documentation, every overload's samples)
        (api_markdown(i, true, Samples::All, import_of(i), None), loc)
    } else {
        let ty = ty?;
        (fenced(&ty.ty), ty.loc)
    };
    Some(Json::object([
        ("contents", Json::object([("kind", "markdown".into()), ("value", text.into())])),
        ("range", doc.range(region, loc)),
    ]))
}

/// (stage 20) The API item a name at `k` no reference resolves is, where the name is a bare one of the API's
/// (written alone, not a member's: `Slider(` of no overload the arguments fit), and the name's stretch.
fn unresolved_api_name(doc: &Doc, region: usize, k: usize) -> Option<(&'static Item, Loc)> {
    let text = doc.kotlin(region);
    let k = crate::text::floor_char(text, k.min(text.len()));
    let is_part = |c: char| kompoz_kotlin::lexer::ident_part(c);
    let start = text[..k].char_indices().rev().take_while(|(_, c)| is_part(*c)).last().map_or(k, |(i, _)| i);
    let end = k + text[k..].char_indices().take_while(|(_, c)| is_part(*c)).last().map_or(0, |(i, c)| i + c.len_utf8());
    if start == end || text[..start].trim_end().ends_with('.') {
        return None;
    }
    let i = index::lookup(&text[start..end]).iter().find(|i| candidates::bare_item(i))?;
    let at = |offset| kompoz_kotlin::Pos { offset, line: 0, column: 0 };
    Some((i, Loc::new(at(start), at(end))))
}

/// `text` with the type line of a hover (`Type: …`) after it, where there is one.
fn typed(text: String, ty: Option<&str>) -> String {
    match ty {
        Some(t) => format!("{text}\n\nType: `{t}`"),
        None => text,
    }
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
///
/// And the imports that say which item a name is ([`import_actions`]): of the generator's error of a name several
/// items have, and of rustc's of a name it doesn't find (`rustc`: the shadow project's diagnostics of the document).
pub fn code_actions(doc: &Doc, range: &Json, only: &[String], rustc: &[Json]) -> Json {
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
    if wanted("quickfix") {
        for d in doc.kotlin_diagnostics().iter().chain(rustc) {
            let (a, b) = (offset(&d["range"]["start"]), offset(&d["range"]["end"]));
            if a <= to && from <= b {
                actions.extend(import_actions(doc, d, a, &edit));
            }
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

/// rustc's errors of a name it doesn't find: a type, a value or a function, a trait, a path's first name.
const NOT_FOUND: &[&str] = &["E0405", "E0412", "E0422", "E0425", "E0433"];

/// The quick fixes importing what a name can mean, one for each candidate of the libraries the package has
/// ([`candidates`], in its order): "Import dev.kompozr.ui.MediaInfo". Of the generator's error of a name several
/// items have (known by its text, [`candidates::Candidates::several`]: the same query asked again), and of rustc's of
/// a name it doesn't find that some package has (not the name's default: its import changes nothing). `at`: the
/// diagnostic's start in the document. The import goes where a completion's does ([`Importer`]); none where the text
/// imports the name already.
fn import_actions(doc: &Doc, d: &Json, at: usize, edit: &dyn Fn(Vec<Json>) -> Json) -> Vec<Json> {
    let Some((region, k)) = doc.region_at(at) else { return Vec::new() };
    let text = doc.kotlin(region);
    let k = crate::text::floor_char(text, k.min(text.len()));
    let end = text[k..].find(|c: char| !kompoz_kotlin::lexer::ident_part(c)).map_or(text.len(), |n| k + n);
    let name = &text[k..end];
    if name.is_empty() {
        return Vec::new();
    }
    let found = candidates::of(name);
    let message = d["message"].str();
    let several = d["source"].str() == "kompoz" && found.several().as_deref() == Some(message);
    let not_found = d["source"].str() == "rustc" && NOT_FOUND.contains(&d["code"].str());
    if !several && !not_found {
        return Vec::new();
    }
    let importer = Importer::new(doc, region);
    found
        .present()
        .filter(|c| several || !c.default)
        .filter_map(|c| {
            let import = c.import(name);
            let edits = importer.required(&import);
            (!edits.is_empty()).then(|| {
                Json::object([
                    ("title", format!("Import {import}").into()),
                    ("kind", "quickfix".into()),
                    ("diagnostics", Json::Array(vec![d.clone()])),
                    ("isPreferred", false.into()),
                    ("edit", edit(edits)),
                ])
            })
        })
        .collect()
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
    /// The editor shows an item's label details (LSP's `labelDetailsSupport`): a candidate's package is its
    /// `labelDetails.description`, a callable's parameters its `labelDetails.detail`; without, the start of its
    /// `detail`.
    pub label_details: bool,
    /// The editor takes snippets (`snippetSupport`): a call's skeleton with tab stops ([`crate::skeleton`]).
    pub snippets: bool,
    /// A callable's item writes its call's parentheses and braces here ([`crate::skeleton::calls_written`]).
    pub calls: bool,
    /// (stage 20) The editor runs [`PARAMETER_HINTS`]: a written call taking arguments opens signature help.
    pub parameter_hints: bool,
    /// The callables' shapes listed, of each name and package: one item for each.
    shapes: std::collections::HashSet<String>,
}

/// An item's rank: how it matches, whether it is a composable here or one that can't be called here, where it comes
/// from (`sort`: `0` locals and members, `1` the crate's Kotlin and the API's members, `2` the crate's Rust, `3` the
/// API of the libraries the package depends on, `4` keywords, `5` the API's other libraries, `6` the libraries not
/// there), then the label, then which of a name's candidates it is (the default first: [`candidates`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    hump: bool,
    context: u8,
    group: u8,
    other_case: bool,
    len: usize,
    label: String,
    nth: usize,
    /// Of a name's overloads, those without a trailing lambda after those with one.
    no_trailing: bool,
}

/// Where a candidate of a name is from, as its completion item shows it.
struct From<'a> {
    /// Its Kotlin package (`dev.kompozr.material3`).
    package: &'a str,
    /// What is said after it: `default` (the name alone means it), `imported`, the library it needs.
    mark: &'a str,
    /// Its place among the name's candidates.
    nth: usize,
}

/// The group of the items of libraries the package doesn't have ([`Rank`]'s `6`).
const ABSENT: u8 = 6;

impl Items {
    pub fn new(prefix: &str, composable_here: bool, deps: Option<Arc<std::collections::HashSet<String>>>) -> Items {
        Items {
            list: Vec::new(),
            seen: Default::default(),
            prefix: prefix.to_string(),
            composable_here,
            deps,
            composables: Default::default(),
            label_details: false,
            snippets: false,
            calls: false,
            parameter_hints: false,
            shapes: Default::default(),
        }
    }

    /// Adds an item (unless it doesn't match or is there already): it, for more of its fields. `sort`: its group
    /// (see [`Rank`]).
    fn add(&mut self, label: &str, kind: i64, detail: &str, doc: Option<String>, sort: &str) -> Option<&mut Json> {
        self.add_from(label, kind, detail, doc, sort, None)
    }

    /// [`Items::add`] of a callable whose call is `shape` (none: not called, as [`Items::add`]): one item for each
    /// shape of a name ([`Shape::key`]: the parameters a call must give), its parameters beside the label, its call
    /// written where [`Items::calls`] says so.
    fn add_call(
        &mut self,
        label: &str,
        kind: i64,
        detail: &str,
        doc: Option<String>,
        sort: &str,
        shape: Option<&Shape>,
    ) -> Option<&mut Json> {
        self.add_shaped(label, kind, detail, doc, sort, None, shape)
    }

    /// [`Items::add_from`] of a callable ([`Items::add_call`]).
    #[allow(clippy::too_many_arguments)]
    fn add_shaped(
        &mut self,
        label: &str,
        kind: i64,
        detail: &str,
        doc: Option<String>,
        sort: &str,
        from: Option<From>,
        shape: Option<&Shape>,
    ) -> Option<&mut Json> {
        let Some(shape) = shape else { return self.add_from(label, kind, detail, doc, sort, from) };
        crate::rank::matches(&self.prefix, label)?;
        let package = from.as_ref().map_or("", |f| f.package);
        if !self.shapes.insert(format!("{label}\u{0}{package}\u{0}{}", shape.key())) {
            return None;
        }
        let (label_details, snippets, calls, hints) =
            (self.label_details, self.snippets, self.calls, self.parameter_hints);
        self.add_from(label, kind, detail, doc, sort, from)?;
        let (item, rank) = self.list.last_mut()?;
        rank.no_trailing = !shape.trailing;
        if label_details {
            item.entry("labelDetails").set("detail", shape.label_detail());
        }
        if calls {
            if snippets {
                item.set("insertText", shape.snippet(label));
                item.set("insertTextFormat", 2);
            } else {
                item.set("insertText", shape.plain(label));
            }
            // ((stage 20) the call written, its parameters shown as Android Studio's parameter info shows them)
            if hints && shape.takes_arguments() {
                item.set(
                    "command",
                    Json::object([("title", "Parameter hints".into()), ("command", PARAMETER_HINTS.into())]),
                );
            }
        }
        Some(item)
    }

    /// [`Items::add`], of a candidate of a name (`from`): an item of its own beside the name's other candidates',
    /// its package shown.
    fn add_from(
        &mut self,
        label: &str,
        kind: i64,
        detail: &str,
        doc: Option<String>,
        sort: &str,
        from: Option<From>,
    ) -> Option<&mut Json> {
        if label.is_empty() {
            return None;
        }
        let m = crate::rank::matches(&self.prefix, label)?;
        let package = from.as_ref().map_or("", |f| f.package);
        if !self.seen.insert(format!("{label}\u{0}{detail}\u{0}{package}")) {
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
            nth: from.as_ref().map_or(0, |f| f.nth),
            no_trailing: false,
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
        if let Some(f) = from {
            let shown = if f.mark.is_empty() { f.package.to_string() } else { format!("{} · {}", f.package, f.mark) };
            if self.label_details {
                item.set("labelDetails", Json::object([("description", shown.into())]));
            } else if detail.is_empty() {
                item.set("detail", shown);
            } else {
                item.set("detail", format!("{shown} · {detail}"));
            }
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

/// The imports a completion or a quick fix adds, at one place for both: among the text's imports in order, each
/// once ([`Imports::insertion`]).
struct Importer<'a> {
    doc: &'a Doc,
    region: usize,
    header: Imports,
}

impl Importer<'_> {
    fn new(doc: &Doc, region: usize) -> Importer<'_> {
        Importer { doc, region, header: Imports::read(doc.kotlin(region)) }
    }

    /// The edits importing `paths` (`dev.kompozr.material3.Text`) as Kotlin's editors import what they complete,
    /// those not in scope already: in a `.kr` file, or a `kompoz!` block that imports already (a block's names need
    /// no import, it is the crate's Rust: one is added only where the block's author writes them). LSP `TextEdit`s.
    fn edits(&self, paths: &[String]) -> Vec<Json> {
        let mut needed: Vec<&str> = paths
            .iter()
            .map(String::as_str)
            .filter(|p| p.rsplit_once('.').is_some_and(|(package, name)| !self.header.has(package, name)))
            .collect();
        needed.sort_unstable();
        needed.dedup();
        let headless = if self.doc.lang == crate::doc::Lang::Kotlin { Headless::File } else { Headless::None };
        self.insert(&needed, headless)
    }

    /// The edits importing `path`, which its name needs to mean that item (a candidate of the name that isn't its
    /// default: [`candidates`]) — in a block without imports too; none where the text binds the name by an import
    /// already (this one, or another's: a second would clash).
    fn required(&self, path: &str) -> Vec<Json> {
        let name = path.rsplit('.').next().unwrap_or(path);
        if self.header.binding(name).is_some() {
            return Vec::new();
        }
        let headless = if self.doc.lang == crate::doc::Lang::Kotlin { Headless::File } else { Headless::Block };
        self.insert(&[path], headless)
    }

    fn insert(&self, paths: &[&str], headless: Headless) -> Vec<Json> {
        let text = self.doc.kotlin(self.region);
        // (no imports yet: the lines together, one block after the package or at the start)
        let groups: Vec<String> = if self.header.list.is_empty() && !paths.is_empty() {
            vec![paths.join("\nimport ")]
        } else {
            paths.iter().map(|p| p.to_string()).collect()
        };
        let pos = |offset| kompoz_kotlin::Pos { offset, line: 0, column: 0 };
        groups
            .iter()
            .filter_map(|path| self.header.insertion(text, path, headless))
            .map(|(at, insert)| {
                let range = self.doc.range(self.region, Loc::new(pos(at), pos(at)));
                Json::object([("range", range), ("newText", insert.into())])
            })
            .collect()
    }

    /// `item` with the edits importing `paths`, and them named in its documentation.
    fn add_to(&self, item: &mut Json, paths: &[String]) {
        self.set(item, self.edits(paths), paths);
    }

    /// `item` with the edits importing `path`, which its name needs ([`Importer::required`]).
    fn require(&self, item: &mut Json, path: &str) {
        self.set(item, self.required(path), &[path.to_string()]);
    }

    fn set(&self, item: &mut Json, edits: Vec<Json>, paths: &[String]) {
        if edits.is_empty() {
            return;
        }
        let said: Vec<String> = paths.iter().map(|p| format!("`import {p}`")).collect();
        note(item, &said.join("\n"));
        item.set("additionalTextEdits", Json::Array(edits));
    }
}

/// A completion item's documentation with `said` before it.
fn note(item: &mut Json, said: &str) {
    let doc = item["documentation"]["value"].str().to_string();
    let doc = if doc.is_empty() { said.to_string() } else { format!("{said}\n\n{doc}") };
    item.set("documentation", Json::object([("kind", "markdown".into()), ("value", doc.into())]));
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

/// What of a completion item the editor takes, from its capabilities (LSP's `completionItem`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemSupport {
    /// Snippets (`snippetSupport`).
    pub snippets: bool,
    /// An item's label details (`labelDetailsSupport`): where a candidate's package is shown.
    pub label_details: bool,
    /// (stage 20) The editor runs [`PARAMETER_HINTS`], said by its client ([`client_commands`]): a call's item
    /// carries it, opening signature help once the call is written, as Android Studio's parameter info.
    pub parameter_hints: bool,
}

/// (stage 20) The editor command that opens signature help where the cursor is: VS Code's own, and what the
/// JetBrains plugin and other clients that say they run it map to theirs. LSP has no request for it, and no
/// capability saying which commands an editor runs: a client says so itself ([`client_commands`]).
pub const PARAMETER_HINTS: &str = "editor.action.triggerParameterHints";

/// (stage 20) The editor commands a client says it runs: `initializationOptions.commands` (KompozR's editor
/// plugins'), or `capabilities.experimental.commands.commands` (rust-analyzer's convention, which other clients
/// fill already). A command no client said it runs isn't sent.
pub fn client_commands(init: &Json) -> Vec<String> {
    let lists =
        [&init["initializationOptions"]["commands"], &init["capabilities"]["experimental"]["commands"]["commands"]];
    lists.iter().flat_map(|l| l.array().iter().filter_map(|c| c.as_str().map(str::to_string))).collect()
}

impl ItemSupport {
    /// The editor's, from its `initialize` parameters.
    pub fn of(init: &Json) -> ItemSupport {
        let item = &init["capabilities"]["textDocument"]["completion"]["completionItem"];
        ItemSupport {
            snippets: item["snippetSupport"].as_bool() == Some(true),
            label_details: item["labelDetailsSupport"].as_bool() == Some(true),
            parameter_hints: client_commands(init).iter().any(|c| c == PARAMETER_HINTS),
        }
    }
}

/// The completion list at a document offset in the Kotlin (`support`: what of an item the editor takes).
pub fn completion(
    doc: &Doc,
    offset: usize,
    table: Option<Arc<ModuleTable>>,
    support: ItemSupport,
    deps: Option<Arc<std::collections::HashSet<String>>>,
) -> Json {
    let empty = Json::object([("isIncomplete", false.into()), ("items", Json::Array(Vec::new()))]);
    let Some((region, k)) = doc.region_at(offset) else { return empty };
    let text = doc.kotlin(region);
    let s = spot(text, k);
    let mut items = Items::new(&s.prefix, crate::rank::composable_context(doc, region, s.start), deps);
    items.label_details = support.label_details;
    items.snippets = support.snippets;
    items.parameter_hints = support.parameter_hints;
    items.calls = crate::skeleton::calls_written(text, s.start, crate::text::floor_char(text, k.min(text.len())));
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
            if support.snippets {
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
        &["dev.kompozr.runtime.Kompozable"],
    ),
    (
        "preview",
        "@Preview @Kompozable fun …Preview()",
        "@Preview\n@Kompozable\nfun ${1:Name}Preview() {\n\t$0\n}",
        &["dev.kompozr.preview.Preview", "dev.kompozr.runtime.Kompozable"],
    ),
    (
        "state",
        "var … by remember { mutableStateOf(…) }",
        "var ${1:name} by remember { mutableStateOf(${2:0}) }",
        &[
            "dev.kompozr.runtime.getValue",
            "dev.kompozr.runtime.mutableStateOf",
            "dev.kompozr.runtime.remember",
            "dev.kompozr.runtime.setValue",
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
            let shape = decl_shape(d);
            items.add_call(name, decl_item_kind(kind, true), &d.detail, decl_doc(d, *file), "0", shape.as_ref());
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
        let sort = items.api_sort(i.krate, "1");
        for (o, shape) in shaped(i) {
            let doc = Some(api_markdown(o, false, Samples::Overload, None, None));
            let item = items.add_call(label, api_item_kind(i), &item_signature(o), doc, sort, shape.as_ref());
            // (an extension, imported as Kotlin imports one: `Modifier.padding`'s `padding`)
            if let (Some(item), Some(import)) = (item, names::member_import_of(i)) {
                importer.add_to(item, &[import]);
            }
        }
    }
}

/// An API item with the shapes of its calls ([`Shape::all_of_item`]: an `OVERLOADED` function's overloads, each with
/// its own signature), or alone without one (what isn't called).
fn shaped(i: &'static Item) -> Vec<(&'static Item, Option<Shape>)> {
    let all = Shape::all_of_item(i);
    if all.is_empty() { vec![(i, None)] } else { all.into_iter().map(|(o, s)| (o, Some(s))).collect() }
}

/// The shape of a call of the crate's own declaration: a function's, from its header; none for the rest (a class's
/// name is written alone, as Kotlin's completion writes it).
fn decl_shape(d: &Declaration) -> Option<Shape> {
    matches!(d.kind, DeclKind::Function | DeclKind::Composable).then(|| Shape::of_header(&d.detail))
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
                let (kind, shape) = (decl_item_kind(d.kind, false), decl_shape(d));
                items.add_call(&d.kotlin, kind, &d.detail, decl_doc(d, None), "1", shape.as_ref());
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
                        let (kind, shape) = (decl_item_kind(m.kind, true), decl_shape(m));
                        items.add_call(name, kind, &m.detail, decl_doc(m, None), "0", shape.as_ref());
                    }
                }
            }
        }
    }
    for m in doc.module_decls.iter() {
        let private =
            m.decl.detail.split_whitespace().take_while(|w| *w != "fun" && *w != "val").any(|w| w == "private");
        if !m.decl.kotlin.contains('.') && !private && m.decl.kind != DeclKind::Constructor {
            items.add_call(
                &m.decl.kotlin,
                decl_item_kind(m.decl.kind, false),
                &m.decl.detail,
                decl_doc(&m.decl, Some(&m.file)),
                "1",
                decl_shape(&m.decl).as_ref(),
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
                let shape = if r.owner.is_empty() { Shape::of_rust(r) } else { None };
                items.add_call(&r.kotlin, kind, &path, None, "2", shape.as_ref());
            }
        }
    }
    // (Kotlin's own free functions and values, the kt shims': no package's)
    for i in index::ITEMS.iter().filter(|i| candidates::bare_form(i) && candidates::kotlin_own(i)) {
        let sort = items.api_sort(i.krate, "3");
        for (o, shape) in shaped(i) {
            let doc = Some(api_markdown(o, false, Samples::Overload, None, None));
            items.add_call(i.kotlin, api_item_kind(i), &item_signature(o), doc, sort, shape.as_ref());
        }
    }
    api_names(importer, items);
    for k in KEYWORDS {
        items.add(k, item_kind::KEYWORD, "", None, "4");
    }
}

/// The API's names written alone — free functions, values, types —, each candidate of a name an item of its own
/// with its package ([`candidates`]: the generator's own answer to which items a name can mean): the name's default
/// first, saying so where the name has others (it needs no import); the others with the imports that make the name
/// theirs; last those of the libraries the package doesn't have, each saying which it needs and adding no import
/// (the import would be an error until the library is added).
fn api_names(importer: &Importer, items: &mut Items) {
    for name in candidates::names() {
        if crate::rank::matches(&items.prefix, name).is_none() {
            continue;
        }
        let found = candidates::of(name);
        let shared = found.list.len() > 1;
        // (the text's own import of the name: its candidate is the name here, whatever the default)
        let bound = importer.header.binding(name).map(|i| i.path.clone());
        let class = name.starts_with(char::is_uppercase);
        let first = items.list.len();
        for (n, c) in found.list.iter().enumerate() {
            let (package, import) = (c.package(), c.import(name));
            if let Some(lib) = c.absent {
                let kind = if class { item_kind::CLASS } else { item_kind::FUNCTION };
                // (beside the label where the editor shows it there; else the detail's sentence says it)
                let mark = if items.label_details { format!("needs {}", lib.library) } else { String::new() };
                let from = From { package: &package, mark: &mark, nth: n + 1 };
                // (how to have it: the umbrella's feature, or — another library of the build — the dependency)
                let enable = index::needs_note(lib).map(|note| {
                    let mut said = note.chars();
                    said.next().map(|c| c.to_uppercase().chain(said).collect::<String>()).unwrap_or_default()
                });
                items.add_from(name, kind, &index::needs(name, lib), enable, "6", Some(from));
                continue;
            }
            let here = bound.as_deref() == Some(import.as_str());
            let mark = match (here, &bound) {
                (true, _) => "imported",
                (false, None) if c.default && shared => "default",
                _ => "",
            };
            let from = |nth| Some(From { package: &package, mark, nth: if here { 0 } else { nth } });
            let sort = items.api_sort(c.krate, "3");
            let own: Vec<&Item> = index::lookup(name).iter().filter(|i| candidates::bare_item(i) && c.has(i)).collect();
            let mut added = Vec::new();
            for i in &own {
                for (o, shape) in shaped(i) {
                    let signature = item_signature(o);
                    let kind = api_item_kind(i);
                    let doc = Some(api_markdown(o, false, Samples::Overload, None, None));
                    if items.add_shaped(name, kind, &signature, doc, sort, from(n + 1), shape.as_ref()).is_some() {
                        added.push(items.list.len() - 1);
                    }
                }
            }
            if own.is_empty() {
                // (a type the index has no item of: a trait, a class without a constructor)
                let path = item_path(c.krate, c.module, "", name);
                let kind = if class { item_kind::CLASS } else { item_kind::VALUE };
                if items.add_from(name, kind, &path, None, sort, from(n + 1)).is_some() {
                    added.push(items.list.len() - 1);
                }
            }
            for at in added {
                let item = &mut items.list[at].0;
                match (&bound, c.default) {
                    (Some(_), _) if here => {}
                    // (another's import makes the name its own in this text: no second import of the name)
                    (Some(other), _) => note(item, &format!("`{name}` is `{other}` in this file, by its import")),
                    (None, false) => importer.require(item, &import),
                    // (the default of a name with other candidates: no import, the list says so)
                    (None, true) if shared => {}
                    (None, true) => importer.add_to(item, std::slice::from_ref(&import)),
                }
            }
        }
        // (the name's candidates together, in their order: ranked as the best of them is)
        let present: Vec<usize> = (first..items.list.len()).filter(|&at| items.list[at].1.group != ABSENT).collect();
        let best = present.iter().map(|&at| (items.list[at].1.context, items.list[at].1.group)).min();
        if let Some((context, group)) = best {
            for at in present {
                (items.list[at].1.context, items.list[at].1.group) = (context, group);
            }
        }
    }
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
        let mut doc = Doc::new("file:///w/src/a.kr", text.to_string(), 1);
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
                     `import dev.kompozr.runtime.Kompozable`",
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
            a["edit"]["changes"]["file:///w/src/a.kr"].array().iter().map(|e| e["newText"].str().to_string()).collect()
        };
        let r = code_actions(&doc, &line(2), &[], &[]);
        assert_eq!(r[0]["title"].str(), "Use `@Kompozable`");
        assert_eq!(texts(&r[0]), ["Kompozable"]);
        assert_eq!(r[1]["title"].str(), "Use KompozR's names throughout the file");
        assert_eq!(texts(&r[1]), ["import dev.kompozr.runtime.Kompozable", "Kompozable"]);
        let r = code_actions(&doc, &line(0), &["quickfix".to_string()], &[]);
        assert_eq!(texts(&r[0]), ["import dev.kompozr.runtime.Kompozable"]);
        let r = code_actions(&doc, &line(3), &[], &[]);
        assert!(r.array().is_empty(), "no suggestion: no fix");
        let r = code_actions(&doc, &line(3), &["source.fixAll".to_string()], &[]);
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

    /// An index of a few libraries: `Image` the table's pick (foundation's; Coil's by its import; the icons' no
    /// candidate), `MediaInfo` and `Container` outside the prelude in several places (`by-import`), `AsyncImage`
    /// and vico's `Image` of libraries the package doesn't have.
    fn shared_names() -> &'static index::Index {
        let mut ix = index::Index::default();
        let fragments = [
            "crate\tkompoz_foundation\n\
             item\tImage\tImage\tFunction\timage\t\t\tNone\t()\tKOMPOZABLE|NAMED\npackage\tImage\n\
             item\tImage\tBitmapImage\tFunction\timage\t\t\tNone\t()\tKOMPOZABLE|NAMED\n\
             param\tbitmap\tbitmap\tImageBitmap\tnone\t\t0\n\
             item\tColumn\tColumn\tFunction\tlayout\t\t\tNone\t()\tKOMPOZABLE|NAMED\npackage\tColumn\n",
            "crate\tkompoz_coil\npackage\tImage\nmodule\tImage\trequest\n",
            "crate\tkompoz_material_icons_extended\npackage\tImage\n",
            "crate\tkompoz_ui\npackage\tMediaInfo\noutside\tMediaInfo\tmedia_query\n",
            "crate\tkompoz_media_engine\npackage\tMediaInfo\noutside\tMediaInfo\tengine\n\
             package\tContainer\noutside\tContainer\tstreaming\noutside\tContainer\tsoftware_video::demux\n",
        ];
        for f in fragments {
            ix.add(Box::leak(format!("kompoz-kotlin-index 1\n{f}").into_boxed_str()), false).unwrap();
        }
        ix.add(
            "kompoz-umbrella-index 1\ncrate\tkompoz\n\
             library\tkompoz_foundation\tcore\t-\t0\nlibrary\tkompoz_ui\tcore\t-\t0\n\
             library\tkompoz_coil\tcoil\tcoil\t1\nlibrary\tkompoz_media_engine\tmedia\tmedia\t1\n\
             library\tkompoz_material_icons_extended\ticons\ticons\t1\nlibrary\tkompoz_vico\tvico\tvico\t1\n\
             pick\tImage\tkompoz_foundation\n\
             catalog\tImage\tkompoz_coil\ncatalog\tImage\tkompoz_foundation\ncatalog\tImage\tkompoz_vico\n\
             catalog\tImage\tkompoz_material_icons_extended\ncatalog\tAsyncImage\tkompoz_vico\n\
             catalog\tMediaInfo\tkompoz_ui\ncatalog\tMediaInfo\tkompoz_media_engine\n",
            true,
        )
        .unwrap();
        ix.settle();
        Box::leak(Box::new(ix))
    }

    /// A `.kr` document of `text`, translated; the completion at the end of `needle` (`label_details`: the editor
    /// shows them).
    fn kr(text: &str) -> Doc {
        let mut doc = Doc::new("file:///w/src/a.kr", text.to_string(), 1);
        doc.manifest = Some(std::path::PathBuf::from("/w"));
        doc.translate(None);
        doc
    }

    fn complete(doc: &Doc, needle: &str, label_details: bool) -> Vec<Json> {
        let at = doc.text.find(needle).unwrap() + needle.len();
        let support = ItemSupport { snippets: false, label_details, parameter_hints: false };
        completion(doc, at, None, support, None)["items"].array().to_vec()
    }

    /// (an item as text: its label, what its label details say, the texts its choosing adds)
    fn shown(item: &Json) -> (String, String, Vec<String>) {
        let edits = item["additionalTextEdits"].array().iter().map(|e| e["newText"].str().to_string()).collect();
        (item["label"].str().to_string(), item["labelDetails"]["description"].str().to_string(), edits)
    }

    fn entry(label: &str, from: &str, edits: &[&str]) -> (String, String, Vec<String>) {
        (label.to_string(), from.to_string(), edits.iter().map(|e| e.to_string()).collect())
    }

    /// (stage 20) A name several items have: each candidate an item of its own with its package, as Android Studio
    /// lists classes of one name; choosing one adds the import that makes the name its own.
    #[test]
    fn completion_of_a_name_several_items_have() {
        index::with_index(shared_names(), || {
            // (outside the prelude, the table's `by-import`: every candidate with its import, none the default)
            let doc = kr("import dev.kompozr.foundation.Column\n\nfun a(info: MediaI) = 1\n");
            let got: Vec<_> = complete(&doc, "info: MediaI", true).iter().map(shown).collect();
            assert_eq!(
                got,
                [
                    entry("MediaInfo", "dev.kompozr.media.engine", &["\nimport dev.kompozr.media.engine.MediaInfo"]),
                    entry("MediaInfo", "dev.kompozr.ui", &["\nimport dev.kompozr.ui.MediaInfo"]),
                ]
            );
            // (two of one crate's modules: by the module)
            let doc = kr("fun a(c: Contai) = 1\n");
            let got: Vec<_> = complete(&doc, "Contai", true).iter().map(shown).collect();
            assert_eq!(
                got,
                [
                    entry(
                        "Container",
                        "dev.kompozr.media.engine.software_video.demux",
                        &["import dev.kompozr.media.engine.software_video.demux.Container\n\n"]
                    ),
                    entry(
                        "Container",
                        "dev.kompozr.media.engine.streaming",
                        &["import dev.kompozr.media.engine.streaming.Container\n\n"]
                    ),
                ]
            );
            // (the table's pick: first, said to be the default, no import; the other with its import; the library the
            // package doesn't have last, saying what it needs and importing nothing; the icon of the name isn't one)
            let doc = kr("import dev.kompozr.foundation.Column\n\n@Kompozable\nfun A() {\n    Imag\n}\n");
            let items = complete(&doc, "Imag", true);
            let got: Vec<_> = items.iter().map(shown).collect();
            assert_eq!(
                got,
                [
                    entry("Image", "dev.kompozr.foundation · default", &[]),
                    entry("Image", "dev.kompozr.foundation · default", &[]),
                    entry("Image", "dev.kompozr.coil", &["import dev.kompozr.coil.Image\n"]),
                    entry("Image", "dev.kompozr.vico · needs vico", &[]),
                ]
            );
            // (its overloads are items of their own, as before: each its signature)
            assert_eq!(items[0]["detail"].str(), "@Kompozable fun Image(bitmap: ImageBitmap)");
            assert_eq!(items[1]["detail"].str(), "@Kompozable fun Image()");
            assert_eq!(items[2]["detail"].str(), "kompoz_coil::Image");
            assert_eq!(items[3]["detail"].str(), "`Image` needs the `vico` library (feature `vico` of `kompoz`)");
            assert_eq!(items[2]["additionalTextEdits"][0]["range"]["start"]["line"].as_i64(), Some(0));
            // (a name one item has: imported as before, where the file imports — no mark, it has no other)
            let got: Vec<_> =
                complete(&kr("import a.B\n\nfun a() {\n    Colu\n}\n"), "Colu", true).iter().map(shown).collect();
            assert_eq!(got, [entry("Column", "dev.kompozr.foundation", &["\nimport dev.kompozr.foundation.Column"])]);
            // (a name only a library the package doesn't have has)
            let got: Vec<_> = complete(&kr("fun a() {\n    AsyncI\n}\n"), "AsyncI", true).iter().map(shown).collect();
            assert_eq!(got, [entry("AsyncImage", "dev.kompozr.vico · needs vico", &[])]);
        });
    }

    /// (stage 20) A candidate the file imports already is the name there: first, said to be imported, and no
    /// candidate adds a second import of the name.
    #[test]
    fn completion_of_a_name_imported_already() {
        index::with_index(shared_names(), || {
            let doc = kr("import dev.kompozr.coil.Image\n\n@Kompozable\nfun A() {\n    Imag\n}\n");
            let items = complete(&doc, "    Imag", true);
            let got: Vec<_> = items.iter().map(shown).collect();
            assert_eq!(
                got,
                [
                    entry("Image", "dev.kompozr.coil · imported", &[]),
                    entry("Image", "dev.kompozr.foundation", &[]),
                    entry("Image", "dev.kompozr.foundation", &[]),
                    entry("Image", "dev.kompozr.vico · needs vico", &[]),
                ]
            );
            let said = items[1]["documentation"]["value"].str();
            assert!(said.starts_with("`Image` is `dev.kompozr.coil.Image` in this file, by its import"), "{said}");
            let doc = kr("import dev.kompozr.ui.MediaInfo\n\nfun a(info: MediaI) = 1\n");
            let got: Vec<_> = complete(&doc, "info: MediaI", true).iter().map(shown).collect();
            assert_eq!(
                got,
                [
                    entry("MediaInfo", "dev.kompozr.ui · imported", &[]),
                    entry("MediaInfo", "dev.kompozr.media.engine", &[]),
                ]
            );
        });
    }

    /// (stage 20) An editor that doesn't show label details (no `labelDetailsSupport`): the package at the start of
    /// the item's detail, no label details.
    #[test]
    fn completion_for_an_editor_without_label_details() {
        index::with_index(shared_names(), || {
            let doc = kr("@Kompozable\nfun A() {\n    Imag\n}\n");
            let items = complete(&doc, "Imag", false);
            assert!(items.iter().all(|i| i["labelDetails"].is_null()), "{items:?}");
            let details: Vec<&str> = items.iter().map(|i| i["detail"].str()).collect();
            assert_eq!(
                details,
                [
                    "dev.kompozr.foundation · default · @Kompozable fun Image(bitmap: ImageBitmap)",
                    "dev.kompozr.foundation · default · @Kompozable fun Image()",
                    "dev.kompozr.coil · kompoz_coil::Image",
                    "dev.kompozr.vico · `Image` needs the `vico` library (feature `vico` of `kompoz`)",
                ]
            );
            assert_eq!(items[2]["additionalTextEdits"][0]["newText"].str(), "import dev.kompozr.coil.Image\n\n");
        });
        let with = Json::parse(
            r#"{"capabilities": {"textDocument": {"completion": {"completionItem":
            {"snippetSupport": true, "labelDetailsSupport": true}}}}}"#,
        )
        .unwrap();
        assert_eq!(ItemSupport::of(&with), ItemSupport { snippets: true, label_details: true, parameter_hints: false });
        assert_eq!(ItemSupport::of(&Json::new_object()), ItemSupport::default());
        let caps = |init: &Json| {
            crate::server::capabilities(init)["completionProvider"]["completionItem"]["labelDetailsSupport"].as_bool()
        };
        assert_eq!((caps(&with), caps(&Json::new_object())), (Some(true), Some(false)));
    }

    /// (stage 20) The generator's error of a name several items have, and rustc's of a name it doesn't find: one
    /// quick fix for each candidate, "Import dev.kompozr.x.Name", its import where a completion's goes — among the
    /// imports in order, or the first of a `kompoz!` block.
    #[test]
    fn quick_fixes_importing_the_item_meant() {
        fn line(n: i64) -> Json {
            Json::object([
                ("start", Json::object([("line", n.into()), ("character", 0.into())])),
                ("end", Json::object([("line", n.into()), ("character", 40.into())])),
            ])
        }
        fn fixes(doc: &Doc, n: i64, rustc: &[Json]) -> Vec<(String, String, i64)> {
            code_actions(doc, &line(n), &[], rustc)
                .array()
                .iter()
                .map(|a| {
                    assert_eq!((a["kind"].str(), a["diagnostics"].array().len()), ("quickfix", 1));
                    let edits = a["edit"]["changes"][doc.uri.as_str()].array();
                    assert_eq!(edits.len(), 1, "{a:?}");
                    let line = edits[0]["range"]["start"]["line"].as_i64().unwrap();
                    (a["title"].str().to_string(), edits[0]["newText"].str().to_string(), line)
                })
                .collect()
        }
        let fix = |title: &str, text: &str, line: i64| (title.to_string(), text.to_string(), line);
        index::with_index(shared_names(), || {
            let doc = kr("import dev.kompozr.foundation.Column\nimport dev.kompozr.runtime.remember\n\n\
                          fun a(info: MediaInfo) = 1\n");
            let errors = doc.kotlin_diagnostics();
            assert!(errors.iter().any(|d| d["message"].str().contains("more than one item")), "{errors:?}");
            assert_eq!(
                fixes(&doc, 3, &[]),
                [
                    fix("Import dev.kompozr.media.engine.MediaInfo", "import dev.kompozr.media.engine.MediaInfo\n", 1),
                    fix("Import dev.kompozr.ui.MediaInfo", "\nimport dev.kompozr.ui.MediaInfo", 1),
                ]
            );
            assert!(fixes(&doc, 0, &[]).is_empty(), "no error there");
            // (a `kompoz!` block without imports: its first line)
            let text = "fn main() {}\nkompoz! {\n    fun a(info: MediaInfo) = 1\n}\n";
            let mut block = Doc::new("file:///w/src/main.rs", text.to_string(), 1);
            block.manifest = Some(std::path::PathBuf::from("/w"));
            block.translate(None);
            assert_eq!(
                fixes(&block, 2, &[]),
                [
                    fix(
                        "Import dev.kompozr.media.engine.MediaInfo",
                        "    import dev.kompozr.media.engine.MediaInfo\n\n",
                        2
                    ),
                    fix("Import dev.kompozr.ui.MediaInfo", "    import dev.kompozr.ui.MediaInfo\n\n", 2),
                ]
            );
            // (rustc's "cannot find" of a name some package has: the candidates that aren't the name's default; not
            // another error's, not a name imported already)
            let doc = kr("@Kompozable\nfun A() {\n    Image()\n}\n");
            let rustc = |code: &str| {
                Json::object([
                    ("range", doc.lines.range(&doc.text, 26, 31)),
                    ("severity", 1.into()),
                    ("source", "rustc".into()),
                    ("code", code.into()),
                    ("message", "cannot find function `Image` in this scope".into()),
                ])
            };
            assert_eq!(&doc.text[26..31], "Image");
            assert_eq!(
                fixes(&doc, 2, &[rustc("E0425")]),
                [fix("Import dev.kompozr.coil.Image", "import dev.kompozr.coil.Image\n\n", 0)]
            );
            assert!(fixes(&doc, 2, &[rustc("E0308")]).is_empty());
            let imported = kr("import dev.kompozr.coil.Image\n\n@Kompozable\nfun A() {\n    Image()\n}\n");
            let d = Json::object([
                ("range", imported.lines.range(&imported.text, 57, 62)),
                ("source", "rustc".into()),
                ("code", "E0425".into()),
                ("message", "cannot find function `Image` in this scope".into()),
            ]);
            assert!(fixes(&imported, 4, &[d]).is_empty());
        });
    }

    /// (an item's call as text: its label, its parameters beside it, what it writes and whether as a snippet)
    fn call(item: &Json) -> (String, String, String, bool) {
        (
            item["label"].str().to_string(),
            item["labelDetails"]["detail"].str().to_string(),
            item["insertText"].str().to_string(),
            item["insertTextFormat"].as_i64() == Some(2),
        )
    }

    fn calls_in(doc: &Doc, needle: &str, support: ItemSupport, label: &str) -> Vec<(String, String, String, bool)> {
        let at = doc.text.find(needle).unwrap() + needle.len();
        let list = completion(doc, at, None, support, None);
        list["items"].array().iter().filter(|i| i["label"].str() == label).map(call).collect()
    }

    fn calls_at(text: &str, needle: &str, support: ItemSupport, label: &str) -> Vec<(String, String, String, bool)> {
        calls_in(&kr(text), needle, support, label)
    }

    /// (stage 20) Completing a callable writes its call's skeleton, as Android Studio's completion does: a trailing
    /// content lambda's braces, the parameters without a default as tab stops (named, in order), `()` where it takes
    /// nothing; each overload whose required parameters differ an item of its own, its parameters beside the label.
    #[test]
    fn completion_writes_a_calls_skeleton() {
        let both = ItemSupport { snippets: true, label_details: true, parameter_hints: false };
        let body = |line: &str| format!("@Kompozable\nfun A() {{\n    {line}\n}}\n");
        let entry = |label: &str, detail: &str, insert: &str, snippet: bool| {
            (label.to_string(), detail.to_string(), insert.to_string(), snippet)
        };
        assert_eq!(
            calls_at(&body("LazyCol"), "LazyCol", both, "LazyColumn"),
            [entry("LazyColumn", "(…) {…}", "LazyColumn { $0 }", true)]
        );
        // (material3's two `Button`s: Compose's overloads, the second with its `shapes`)
        assert_eq!(
            calls_at(&body("Butto"), "Butto", both, "Button"),
            [
                entry("Button", "(onClick: () -> Unit, …) {…}", "Button(onClick = { $1 }) { $0 }", true),
                entry(
                    "Button",
                    "(onClick: () -> Unit, shapes: ButtonShapes, …) {…}",
                    "Button(onClick = { $1 }, shapes = $2) { $0 }",
                    true
                ),
            ]
        );
        let texts = calls_at(&body("Tex"), "Tex", both, "Text");
        assert!(texts.contains(&entry("Text", "(text: String, …)", "Text(text = $1)$0", true)), "{texts:?}");
        // (no snippets: the parentheses and braces as plain text)
        let plain = ItemSupport { snippets: false, label_details: true, parameter_hints: false };
        assert_eq!(
            calls_at(&body("LazyCol"), "LazyCol", plain, "LazyColumn"),
            [entry("LazyColumn", "(…) {…}", "LazyColumn {}", false)]
        );
        assert_eq!(calls_at(&body("Butto"), "Butto", plain, "Button")[0].2, "Button() {}");
        // (nothing written where the call's parentheses or lambda are there already, nor in a type's place)
        assert_eq!(calls_at(&body("LazyCol { }"), "LazyCol", both, "LazyColumn")[0].2, "");
        assert_eq!(calls_at(&body("Butto(onClick = {})"), "Butto", both, "Button")[0].2, "");
        // (the crate's own functions: from their headers; a function without parameters `()`)
        let text = "@Kompozable\nfun Greeting(name: String, modifier: Modifier = Modifier) {}\n\
                    fun refresh() {}\n@Kompozable\nfun A() {\n    Greet\n    refr\n}\n";
        assert_eq!(
            calls_at(text, "    Greet", both, "Greeting"),
            [entry("Greeting", "(name: String, …)", "Greeting(name = $1)$0", true)]
        );
        assert_eq!(calls_at(text, "    refr", both, "refresh"), [entry("refresh", "()", "refresh()", true)]);
        // (a member: `Modifier.padding`'s overloads)
        let text = "@Kompozable\nfun A() {\n    Box(modifier = Modifier.padd)\n}\n";
        let pads = calls_at(text, "Modifier.padd", both, "padding");
        assert!(!pads.is_empty() && pads.iter().all(|(_, _, insert, _)| insert.starts_with("padding(")), "{pads:?}");
        // (the same in a `kompoz!` block)
        let text = "fn main() {}\nkompoz! {\n    @Kompozable\n    fun A() {\n        LazyCol\n    }\n}\n";
        let mut block = Doc::new("file:///w/src/main.rs", text.to_string(), 1);
        block.manifest = Some(std::path::PathBuf::from("/w"));
        block.translate(None);
        assert_eq!(
            calls_in(&block, "LazyCol", both, "LazyColumn"),
            [entry("LazyColumn", "(…) {…}", "LazyColumn { $0 }", true)]
        );
        // (a third party's items too: `com.example.charts`' `Badge` and `LineChart`, each with its required parameter)
        index::with_index(third_party(true), || {
            let doc = kr("import com.example.charts.LineChart\n\n@Kompozable\nfun A() {\n    LineCh\n}\n");
            assert_eq!(
                calls_in(&doc, "    LineCh", both, "LineChart")[0],
                entry("LineChart", "(points: FloatArray)", "LineChart(points = $1)$0", true)
            );
            let doc = kr("import a.B\n\n@Kompozable\nfun A() {\n    Badg\n}\n");
            let badges = calls_in(&doc, "    Badg", both, "Badge");
            assert!(badges.contains(&entry("Badge", "(count: Int)", "Badge(count = $1)$0", true)), "{badges:?}");
        });
    }

    /// (stage 20) An index with a library that isn't KompozR's own, example-charts (`present`: among the package's
    /// libraries; else one of the build the package doesn't depend on): its package `com.example.charts`, its module
    /// `axis` a package of its own; `Badge` Material 3's too (the prelude's), `LineChart` Vico's too (outside the
    /// prelude in both).
    fn third_party(present: bool) -> &'static index::Index {
        let charts = "kompoz-kotlin-index 1.1\ncrate\texample_charts\n\
             kotlin-package\tcom.example.charts\t\nkotlin-package\tcom.example.charts.axis\taxis\n\
             item\tAxisStyle\tAxisStyle\tFunction\taxis\t\t\tNone\tAxisStyle\tNAMED|REACHABLE\n\
             param\tticks\tticks\ti32\trust\t5\t0\n\
             item\tBadge\tBadge\tFunction\tchart\t\t\tNone\t()\tKOMPOZABLE|NAMED\n\
             param\tcount\tcount\ti32\tnone\t\t0\n\
             item\tLineChart\tLineChart\tFunction\tchart\t\t\tNone\t()\tKOMPOZABLE|NAMED\n\
             param\tpoints\tpoints\tVec<f32>\tnone\t\t0\n\
             package\tAxisStyle\npackage\tBadge\npackage\tLineChart\n\
             outside\tAxisStyle\taxis\noutside\tBadge\t\noutside\tLineChart\t\n";
        let mut ix = index::Index::default();
        ix.add_library(
            "kompoz-kotlin-index 1.1\ncrate\tkompoz_material3\n\
             item\tBadge\tBadge\tFunction\tbadge\t\t\tNone\t()\tKOMPOZABLE|NAMED\npackage\tBadge\n",
            "kompoz-material3",
        )
        .unwrap();
        ix.add_library(
            "kompoz-kotlin-index 1.1\ncrate\tkompoz_vico\npackage\tLineChart\noutside\tLineChart\tchart\n",
            "kompoz-vico",
        )
        .unwrap();
        ix.add_umbrella(
            "kompoz-umbrella-index 1\ncrate\tkompoz\n\
             library\tkompoz_material3\tmaterial3\tmaterial3\t1\nlibrary\tkompoz_vico\tvico\tvico\t1\n",
        )
        .unwrap();
        if present {
            ix.add_library(charts, "example-charts").unwrap();
            // ((stage 20) its documentation for the editors, as the library writes it by hand)
            let docs = "kompoz-docs-index 1.1\ncrate\texample_charts\n\
                 doc\tchart\t\tLineChart\tA line chart of `points`.\nparam\tpoints\tthe values charted, in order\n\
                 sample\tLineChartSample\tLineChart(points = listOf(1f, 2f))\n";
            let docs = kompoz_api_index::docs::read(docs, kompoz_api_index::docs::Mode::Strict).unwrap();
            ix.docs.push(index::CrateDocs::given("example_charts", docs));
        } else {
            ix.add_absent(charts, "example-charts").unwrap();
        }
        ix.settle();
        assert!(ix.errors.is_empty(), "{:?}", ix.errors);
        Box::leak(Box::new(ix))
    }

    /// (stage 20) A library's names that isn't KompozR's own, by the package its index fragment declares: completed
    /// with that package beside them and its import added, as KompozR's own are; a name KompozR has too is the
    /// prelude's by default, the library's by its import.
    #[test]
    fn completion_of_a_third_partys_names() {
        index::with_index(third_party(true), || {
            let got: Vec<_> =
                complete(&kr("import a.B\n\nfun a() {\n    AxisSt\n}\n"), "AxisSt", true).iter().map(shown).collect();
            assert_eq!(
                got,
                [entry("AxisStyle", "com.example.charts.axis", &["\nimport com.example.charts.axis.AxisStyle"])]
            );
            let items = complete(&kr("import a.B\n\n@Kompozable\nfun A() {\n    Badg\n}\n"), "Badg", true);
            let got: Vec<_> = items.iter().map(shown).collect();
            assert_eq!(
                got,
                [
                    entry("Badge", "dev.kompozr.material3 · default", &[]),
                    entry("Badge", "com.example.charts", &["\nimport com.example.charts.Badge"]),
                ]
            );
            assert_eq!(items[1]["detail"].str(), "@Kompozable fun Badge(count: Int)");
            assert!(items[1]["documentation"]["value"].str().contains("Rust: `example_charts::chart::Badge`"));
            // (outside the prelude in both: each with its import)
            let doc = kr("import a.B\n\n@Kompozable\nfun A() {\n    LineCh\n}\n");
            let got: Vec<_> = complete(&doc, "LineCh", true).iter().map(shown).collect();
            assert_eq!(
                got,
                [
                    entry("LineChart", "com.example.charts", &["\nimport com.example.charts.LineChart"]),
                    entry("LineChart", "dev.kompozr.vico", &["\nimport dev.kompozr.vico.LineChart"]),
                ]
            );
            // (an editor without label details: the package at the detail's start)
            let plain = complete(&doc, "LineCh", false);
            assert_eq!(plain[0]["detail"].str(), "com.example.charts · @Kompozable fun LineChart(points: FloatArray)");
            // (the file's import makes the name the library's)
            let doc = kr("import com.example.charts.Badge\n\n@Kompozable\nfun A() {\n    Badg\n}\n");
            let got: Vec<_> = complete(&doc, "    Badg", true).iter().map(shown).collect();
            assert_eq!(
                got,
                [entry("Badge", "com.example.charts · imported", &[]), entry("Badge", "dev.kompozr.material3", &[])]
            );
        });
        // (a library of the build the package doesn't depend on: what it needs, no import)
        index::with_index(third_party(false), || {
            let items = complete(&kr("fun a() {\n    AxisSt\n}\n"), "AxisSt", true);
            let got: Vec<_> = items.iter().map(shown).collect();
            assert_eq!(got, [entry("AxisStyle", "com.example.charts · needs example-charts", &[])]);
            assert_eq!(items[0]["detail"].str(), "`AxisStyle` needs the `example-charts` library");
            let how = items[0]["documentation"]["value"].str();
            assert!(how.starts_with("Add it to this crate's dependencies: `example-charts = …`"), "{how}");
        });
    }

    /// (stage 20) The import line's completion of a third party's packages, the hover of its item and the quick
    /// fixes importing it.
    #[test]
    fn a_third_partys_packages_imports_and_hover() {
        index::with_index(third_party(true), || {
            let labels = |text: &str| -> Vec<String> {
                names::import_completion(text, text.len()).unwrap_or_default().into_iter().map(|i| i.label).collect()
            };
            assert_eq!(labels("import "), ["com", "dev"]);
            assert_eq!(labels("import com."), ["example"]);
            assert_eq!(labels("import com.example."), ["charts"]);
            assert_eq!(labels("import com.example.charts."), ["axis", "*", "Badge", "LineChart"]);
            assert_eq!(labels("import com.example.charts.axis."), ["*", "AxisStyle"]);
            // (the hover: the item's signature, its import by the library's package, where it is in Rust)
            let doc =
                kr("import com.example.charts.LineChart\n\n@Kompozable\nfun A() {\n    LineChart(listOf(1f))\n}\n");
            assert!(doc.kotlin_diagnostics().is_empty(), "{:?}", doc.kotlin_diagnostics());
            let at = doc.text.find("    LineChart").unwrap() + 6;
            let said = hover(&doc, at).expect("a hover")["contents"]["value"].str().to_string();
            assert!(said.contains("@Kompozable fun LineChart(points: FloatArray)"), "{said}");
            assert!(said.contains("`import com.example.charts.LineChart`"), "{said}");
            assert!(said.contains("Rust: `example_charts::chart::LineChart`"), "{said}");
            // ((stage 20) its documentation, the library's `docs.txt`)
            assert!(
                said.contains("A line chart of `points`.\n\n**Parameters**\n\n- `points` — the values charted"),
                "{said}"
            );
            // ((stage 20) its sample, after the parameters, a Kotlin block)
            assert!(
                said.contains(
                    "in order\n\n**Sample**\n\n```kotlin\nLineChart(points = listOf(1f, 2f))\n```\n\n`import"
                ),
                "{said}"
            );
            // (the name alone, the library's and Vico's: the error's quick fixes import each)
            let doc = kr("import a.B\n\n@Kompozable\nfun A() {\n    LineChart(listOf(1f))\n}\n");
            let errors = doc.kotlin_diagnostics();
            assert!(errors.iter().any(|d| d["message"].str().contains("more than one item")), "{errors:?}");
            let line = Json::object([
                ("start", Json::object([("line", 4.into()), ("character", 0.into())])),
                ("end", Json::object([("line", 4.into()), ("character", 40.into())])),
            ]);
            let fixes: Vec<(String, String)> = code_actions(&doc, &line, &[], &[])
                .array()
                .iter()
                .map(|a| {
                    let edits = a["edit"]["changes"][doc.uri.as_str()].array();
                    (a["title"].str().to_string(), edits[0]["newText"].str().to_string())
                })
                .collect();
            assert_eq!(
                fixes,
                [
                    (
                        "Import com.example.charts.LineChart".to_string(),
                        "\nimport com.example.charts.LineChart".to_string()
                    ),
                    (
                        "Import dev.kompozr.vico.LineChart".to_string(),
                        "\nimport dev.kompozr.vico.LineChart".to_string()
                    ),
                ]
            );
        });
    }

    /// (stage 20) The hover of an API composable, as Android Studio's: its declaration with the defaults Kotlin's
    /// would have (`rememberLazyListState()`, `PaddingValues(0.dp)`), its description in Kotlin's names, its
    /// parameters', its import, and last, after a rule, where it is in Rust; no `Type: Unit` for a composable.
    #[test]
    fn hover_reads_as_android_studios() {
        let doc = kr("@Kompozable\nfun A() {\n    LazyColumn {\n    }\n}\n");
        let at = doc.text.find("LazyColumn").unwrap() + 3;
        let said = hover(&doc, at).expect("a hover")["contents"]["value"].str().to_string();
        for part in [
            "state: LazyListState = rememberLazyListState()",
            "contentPadding: PaddingValues = PaddingValues(0.dp)",
            "verticalArrangement: Arrangement.Vertical = if (!reverseLayout) Arrangement.Top else Arrangement.Bottom",
            "flingBehavior: FlingBehavior = ScrollableDefaults.flingBehavior()",
            "overscrollEffect: OverscrollEffect? = rememberOverscrollEffect()",
            "content: LazyListScope.() -> Unit)",
            // ((stage 20) Compose's names of the types, the Kotlin syntax's: not Rust's `HorizontalAlignment`)
            "horizontalAlignment: Alignment.Horizontal = Alignment.Start",
            "`contentPadding` pads the content",
            "(left out: `rememberOverscrollEffect()`; `null`: none)",
            "- `state` — (remembered by default) scrolls it and tells where it is",
        ] {
            assert!(said.contains(part), "{part}\n{said}");
        }
        for rust in
            ["content_padding", "Some(None)", "PaddingValues.new", "Type:", "LazyListState?", "HorizontalAlignment"]
        {
            assert!(!said.contains(rust), "{rust}\n{said}");
        }
        let order = [
            "```kotlin\n@Kompozable fun LazyColumn(",
            "A vertically scrolling list",
            "**Parameters**",
            // ((stage 20) its sample, as Compose's `@sample`: a function of kompoz-foundation's samples/*.kr)
            "**Sample**\n\n```kotlin\n",
            "`import dev.kompozr.foundation.LazyColumn`",
            "\n\n---\n\n",
        ]
        .map(|p| said.find(p).unwrap_or_else(|| panic!("{p}\n{said}")));
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}\n{said}");
        assert!(said.ends_with("\n\nRust: `kompoz_foundation::lazy::list::dsl::LazyColumn`"), "{said}");
        // (a function giving a value keeps its type's line)
        let doc = kr("@Kompozable\nfun A() {\n    val s = rememberLazyListState()\n}\n");
        let at = doc.text.find("rememberLazyListState").unwrap() + 3;
        let said = hover(&doc, at).expect("a hover")["contents"]["value"].str().to_string();
        assert!(said.contains("Type: `LazyListState`"), "{said}");
    }

    /// (stage 20) The samples of a name of several overloads: a resolved call's overload's own, each marked with its
    /// overload; every overload's on a name no call resolves.
    #[test]
    fn samples_of_the_overload_under_the_cursor() {
        let at = |doc: &Doc, needle: &str| doc.text.find(needle).unwrap() + 3;
        let samples = |said: &str| said.matches("```kotlin\n").count() - 1;
        // (the state-based `OutlinedTextField`'s: its two samples, marked)
        let doc = kr("@Kompozable\nfun A() {\n    OutlinedTextField(state = rememberTextFieldState())\n}\n");
        let said = hover(&doc, at(&doc, "OutlinedTextField")).expect("a hover")["contents"]["value"].str().to_string();
        assert!(said.contains("**Samples**"), "{said}");
        assert_eq!(said.matches("For `OutlinedTextField(state: TextFieldState, …)`:").count(), 2, "{said}");
        assert_eq!(samples(&said), 2, "{said}");
        // (the value-based one's: none of the state one's)
        let doc = kr("@Kompozable\nfun A() {\n    var t by remember { mutableStateOf(\"\") }\n    \
                      OutlinedTextField(value = t, onValueChange = { t = it })\n}\n");
        let said = hover(&doc, at(&doc, "OutlinedTextField")).expect("a hover")["contents"]["value"].str().to_string();
        assert!(said.contains("fun OutlinedTextField(value: String"), "{said}");
        assert!(!said.contains("**Sample"), "{said}");
        // (a name no call resolves: every overload's, marked)
        let doc = kr("@Kompozable\nfun A() {\n    OutlinedTextField(42)\n}\n");
        let said = hover(&doc, at(&doc, "OutlinedTextField")).expect("a hover")["contents"]["value"].str().to_string();
        assert_eq!(said.matches("For `OutlinedTextField(state: TextFieldState, …)`:").count(), 2, "{said}");
    }

    /// (stage 20) A completion's documentation of an API item: its description and its parameters', where it is in
    /// Rust last; a written call taking arguments opens signature help where the editor's client says it runs the
    /// command (`initializationOptions.commands`, or rust-analyzer's `experimental.commands`), never elsewhere.
    #[test]
    fn completion_documents_an_item_and_opens_its_parameters() {
        let doc = kr("@Kompozable\nfun A() {\n    LazyCol\n}\n");
        let at = doc.text.find("LazyCol").unwrap() + "LazyCol".len();
        let lazy = |support: ItemSupport| -> Json {
            let list = completion(&doc, at, None, support, None);
            list["items"].array().iter().find(|i| i["label"].str() == "LazyColumn").expect("LazyColumn").clone()
        };
        let support = ItemSupport { snippets: true, label_details: true, parameter_hints: true };
        let item = lazy(support);
        let said = item["documentation"]["value"].str();
        assert!(said.contains("A vertically scrolling list") && said.contains("- `contentPadding` — pads"), "{said}");
        assert!(!said.contains("fun LazyColumn("), "the signature is the item's detail: {said}");
        // ((stage 20) its sample is shown, after the parameters)
        assert!(said.contains("**Sample**\n\n```kotlin\n"), "{said}");
        assert!(said.ends_with("---\n\nRust: `kompoz_foundation::lazy::list::dsl::LazyColumn`"), "{said}");
        assert_eq!(item["command"]["command"].str(), PARAMETER_HINTS);
        assert!(lazy(ItemSupport { parameter_hints: false, ..support })["command"].is_null());
        for init in [
            r#"{"initializationOptions": {"commands": ["editor.action.triggerParameterHints"]}}"#,
            r#"{"capabilities": {"experimental": {"commands": {"commands": ["editor.action.triggerParameterHints"]}}}}"#,
        ] {
            assert!(ItemSupport::of(&Json::parse(init).unwrap()).parameter_hints, "{init}");
        }
        assert!(
            !ItemSupport::of(&Json::parse(r#"{"initializationOptions": {"commands": []}}"#).unwrap()).parameter_hints
        );
        // (a call whose parameters all have defaults, `Name(|)`: its parameters shown too)
        let doc = kr("@Kompozable\nfun A() {\n    val s = rememberLazyListSta\n}\n");
        let at = doc.text.find("rememberLazyListSta").unwrap() + "rememberLazyListSta".len();
        let list = completion(&doc, at, None, support, None);
        let item = list["items"].array().iter().find(|i| i["label"].str() == "rememberLazyListState").cloned();
        assert!(item.is_some_and(|i| i["insertText"].str() == "rememberLazyListState($0)" && !i["command"].is_null()));
        // (signature help in the trailing lambda's braces the hints open in: the call's, its lambda the parameter, each
        // parameter's description where the documentation has one)
        let doc = kr("@Kompozable\nfun A() {\n    LazyColumn {\n        \n    }\n}\n");
        let at = doc.text.find("LazyColumn {").unwrap() + "LazyColumn {\n        ".len();
        let help = crate::signature::signature_help(&doc, at).expect("signature help");
        let sig = &help["signatures"].array()[help["activeSignature"].int() as usize];
        assert!(sig["label"].str().starts_with("@Kompozable fun LazyColumn("), "{}", help.dump());
        assert_eq!(help["activeParameter"].int() as usize, sig["parameters"].array().len() - 1);
        let described = sig["parameters"].array().iter().filter(|p| !p["documentation"].is_null()).count();
        assert!(described >= 3, "{}", help.dump());
        assert!(sig["documentation"]["value"].str().contains("A vertically scrolling list"), "{}", help.dump());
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
        let mut doc = Doc::new("file:///w/src/a.kr", text.to_string(), 1);
        doc.translate(None);
        let here = |needle: &str| crate::rank::composable_context(&doc, 0, text.find(needle).unwrap());
        assert!(here("C\n"), "a composable's body");
        assert!(!here("A }"), "a callback");
        assert!(!here("D\n"), "a plain function's body");
        assert!(here("B }"), "a button's content");
    }
}
