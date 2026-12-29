//! (stage 20 WP-IDX) The names of libraries the crate doesn't have, and of libraries a feature of the umbrella
//! gates.
//!
//! The index is the fragments of the libraries the crate depends on (see [`crate::index`]): a name of another of
//! the umbrella's libraries is in its catalog only, and its use is an error saying what to add —
//! "`VideoPlayerSurface` needs the `media` library (feature `media` of `kompoz`)" — where rustc would say only that
//! the name isn't found. Which dependencies there are is cargo's resolve with every feature on; whether a feature is
//! on is rustc's to know: a name only gated libraries have is used beside a call of the umbrella's marker of its
//! feature (`::kompoz::__kompoz_feature_media!("VideoPlayerSurface");`), nothing where the feature is on, the same
//! error where it is off.
//!
//! Material's icons are a table, not items of the index: an icon of a theme a feature of its own has
//! (`Icons.Outlined.Search`, `icons-outlined`; `Icons.Filled.Alarm`, `icons-filled`, where the core set's filled
//! icons are the `icons` library's) is used beside the theme feature's marker
//! (`::kompoz::__kompoz_feature_icons_outlined!("Icons.Outlined.Search");`), from the umbrella's `icon-theme` and
//! `icon-core` records.
//!
//! (stage 20 gap 13) A bare name of a type's form more than one of KompozR's items outside the prelude has, none
//! picked by the umbrella's table and none imported, is an error listing the imports that say which ([`several`]):
//! "`MediaInfo` is more than one item's name in KompozR: import the one meant, `import dev.kompozr.media.engine.
//! MediaInfo` or `import dev.kompozr.ui.MediaInfo`".
//!
//! What is read: the names of the text as written (not a member's after `.`, not an import's: those are the
//! imports' check), each once, that the text and its crate don't declare.

use crate::ast::{
    Arg, Binding, Block, ClassBody, Decl, Expr, ExprKind, File, Function, FunctionBody, LambdaParam, Member, Param,
    PropertyInit, StmtKind, StringPart, SuperType, TypeParam, WhenCondition,
};
use crate::diag::{Diagnostic, Diagnostics};
use crate::lexer::{StringPiece, Token, TokenKind};
use crate::pos::{Loc, SpanMap};
use proc_macro2::{Ident, TokenStream};
use quote::quote_spanned;
use std::collections::BTreeSet;

/// The errors of the names of libraries the crate hasn't; the markers of the names of gated libraries (through the
/// umbrella `umbrella`: none without it, rustc's error then).
pub(crate) fn check(
    file: &File,
    tokens: &[Token],
    declared: &dyn Fn(&str) -> bool,
    umbrella: Option<&TokenStream>,
    spans: &dyn SpanMap,
    diags: &mut Diagnostics,
) -> TokenStream {
    let mut own = BTreeSet::new();
    bound_in_file(file, &mut own);
    declared_in(tokens, &mut own);
    let mut seen = BTreeSet::new();
    let mut markers = TokenStream::new();
    // (the gated names' markers: written once every name is read, a name a library the text uses has as a member
    // left out — see below)
    let mut gated: Vec<(String, Loc, &'static str)> = Vec::new();
    let mut uses = Vec::new();
    names_in(tokens, &mut uses);
    let wildcards = crate::candidates::Wildcards::of(&file.imports);
    for (name, loc) in uses {
        if own.contains(name.as_str()) || declared(&name) || !seen.insert(name.clone()) {
            continue;
        }
        // (a name only absent libraries' packages have is theirs, though the index knows it otherwise: `Text`, a
        // variant of the core's — `KeyboardType.Text` — and Material 3's composable)
        // (an icon's name is never used bare — `Icons.Filled.List`, a member —: a bare `List` is Kotlin's)
        let icon = |library: &str| library == "icons" && name != "Icons";
        // (a name Kotlin imports by default — `Unit`, `Map` — is Kotlin's as written, though a library has an item
        // of that name: kompoz-media-engine's `Unit` and `Map` are reached through their package's import only)
        let kotlins = KOTLIN_DEFAULT_NAMES.binary_search(&name.as_str()).is_ok();
        let absent = crate::index::absent_library(&name).filter(|l| !icon(l.library) && !kotlins);
        if absent.is_none()
            && !kotlins
            && let Some(message) = several(&name, file, &wildcards)
        {
            diags.push(Diagnostic::error(loc, message));
            continue;
        }
        if crate::names::known(&name) && absent.is_none() {
            let feature = crate::index::gated_feature(&name).filter(|f| !(f.starts_with("icons") && name != "Icons"));
            if let Some(feature) = feature {
                gated.push((name.clone(), loc, feature));
            }
        } else if let Some(lib) = absent {
            let mut d = Diagnostic::error(loc, crate::index::needs(&name, lib));
            if let Some(note) = crate::index::needs_note(lib) {
                d = d.note(note, None);
            }
            diags.push(d);
        }
    }
    // ((stage 20 K1) a gated name another library the text uses has as a member is that one's, on an implicit
    // receiver — `install(HttpTimeout) { … }` kompoz-http's, the text using `HttpClient` —: no marker of its own)
    let used: BTreeSet<&str> = gated.iter().map(|(_, _, f)| *f).collect();
    if let Some(umbrella) = umbrella {
        for (name, loc, feature) in &gated {
            if crate::index::gated_member_features(name).iter().any(|f| f != feature && used.contains(f)) {
                continue;
            }
            let span = spans.span_of(*loc);
            let marker = Ident::new(&format!("__kompoz_feature_{}", feature.replace('-', "_")), span);
            let umbrella = crate::codegen::respan(umbrella.clone(), span);
            markers.extend(quote_spanned!(span=> #umbrella::#marker!(#name);));
        }
    }
    // (a Material icon: its theme's feature's marker — `Icons.Outlined.Search`, `icons-outlined`'s —, the `icons`
    // library's for the core set's filled icons; not where the text or the crate has an `Icons` of its own)
    if let Some(umbrella) = umbrella
        && !own.contains("Icons")
        && !declared("Icons")
    {
        let mut icons = Vec::new();
        icons_in(tokens, &mut icons);
        let mut seen = BTreeSet::new();
        for (theme, name, loc) in icons {
            let Some(feature) = crate::index::icon_feature(&theme, &name) else { continue };
            let written = format!("Icons.{theme}.{name}");
            if !seen.insert(written.clone()) {
                continue;
            }
            let span = spans.span_of(loc);
            let marker = Ident::new(&format!("__kompoz_feature_{}", feature.replace('-', "_")), span);
            let umbrella = crate::codegen::respan(umbrella.clone(), span);
            markers.extend(quote_spanned!(span=> #umbrella::#marker!(#written);));
        }
    }
    markers
}

/// (stage 20 gap 13) The error of a bare name of a type's form that more than one of KompozR's items outside the
/// prelude has, none the prelude's pick and none the file's import: Compose has no default for it (the umbrella's
/// table, crates/core/kompoz/libraries.txt, says `by-import`), the imports that say which are the error's —
/// "`MediaInfo` is more than one item's name in KompozR: import the one meant, `import dev.kompozr.media.engine.
/// MediaInfo` or `import dev.kompozr.ui.MediaInfo`" —, where rustc would say only that it isn't found. A member's name
/// is never one (`with(TextFieldDefaults) { Container(…) }`: the receiver's), nor a name one item has; one of the
/// types' constructors (media-engine's `MediaInfo(…)`, its `new`) leaves the type's name as it is. (stage 20 K2) A
/// wildcard import may say which too ([`crate::candidates::Candidates::by_wildcard`]).
fn several(name: &str, file: &File, wildcards: &crate::candidates::Wildcards) -> Option<String> {
    if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    let imported =
        |i: &crate::ast::Import| !i.star && i.alias.as_ref().or(i.path.segments.last()).is_some_and(|n| n.name == name);
    let member = |i: &crate::index::Item| !i.owner.is_empty() && i.owner != name;
    if file.imports.iter().any(imported) || crate::index::lookup(name).iter().any(member) {
        return None;
    }
    // (the candidates and their order: [`crate::candidates`], the language server's too; (stage 20 K2) one a
    // wildcard import names, `import io.ktor.client.statement.*` or `import dev.kompozr.media.engine.*`, is meant)
    let candidates = crate::candidates::of(name);
    if candidates.by_wildcard(wildcards).is_some() {
        return None;
    }
    candidates.several()
}

/// The names Kotlin imports into every file (`kotlin.*`, `kotlin.collections.*`, `kotlin.ranges.*`, …) that a
/// text uses bare as Kotlin's own; sorted for the search.
const KOTLIN_DEFAULT_NAMES: &[&str] = &[
    "Annotation",
    "Any",
    "Array",
    "ArrayList",
    "Boolean",
    "Byte",
    "Char",
    "CharRange",
    "CharSequence",
    "Collection",
    "Comparable",
    "Comparator",
    "Deprecated",
    "Double",
    "Enum",
    "Error",
    "Exception",
    "Float",
    "Function",
    "HashMap",
    "HashSet",
    "IllegalArgumentException",
    "IllegalStateException",
    "Int",
    "IntRange",
    "Iterable",
    "Iterator",
    "Lazy",
    "LinkedHashMap",
    "LinkedHashSet",
    "List",
    "Long",
    "LongRange",
    "Map",
    "MutableCollection",
    "MutableIterable",
    "MutableList",
    "MutableMap",
    "MutableSet",
    "Nothing",
    "Number",
    "Pair",
    "Regex",
    "Result",
    "Sequence",
    "Set",
    "Short",
    "String",
    "Suppress",
    "Throwable",
    "Triple",
    "UByte",
    "UInt",
    "ULong",
    "UShort",
    "Unit",
];

/// The Material icons the text names: `Icons.<theme>.<name>` and `Icons.AutoMirrored.<theme>.<name>` — (theme as
/// written after `Icons.`, name, where from `Icons` to the name) —, `Icons` not a member's (`x.Icons`), not in an
/// `import` or `package` line; a string template's too.
fn icons_in(tokens: &[Token], out: &mut Vec<(String, String, Loc)>) {
    const THEMES: &[&str] = &["Filled", "Outlined", "Rounded", "Sharp", "TwoTone", "Default"];
    let mut header = false;
    let dot = |k: usize| tokens.get(k).is_some_and(|t| t.is_op("."));
    let word = |k: usize| tokens.get(k).filter(|t| t.kind == (TokenKind::Ident { backticked: false }));
    for k in 0..tokens.len() {
        let t = &tokens[k];
        if k == 0 || tokens[k - 1].kind == TokenKind::Newline {
            header = t.is_word("import") || t.is_word("package");
        }
        if header {
            continue;
        }
        if let TokenKind::String { pieces, .. } = &t.kind {
            for p in pieces {
                if let StringPiece::Expr { tokens, .. } = p {
                    icons_in(tokens, out);
                }
            }
            continue;
        }
        let member = k > 0 && [".", "?.", "::"].iter().any(|op| tokens[k - 1].is_op(op));
        if !t.is_word("Icons") || member || !dot(k + 1) {
            continue;
        }
        let (theme, at) = match word(k + 2) {
            Some(m) if m.text == "AutoMirrored" && dot(k + 3) => match word(k + 4) {
                Some(th) if THEMES.contains(&th.text.as_str()) => (format!("AutoMirrored.{}", th.text), k + 5),
                _ => continue,
            },
            Some(th) if THEMES.contains(&th.text.as_str()) => (th.text.clone(), k + 3),
            _ => continue,
        };
        if let (true, Some(name)) = (dot(at), word(at + 1)) {
            out.push((theme, name.text.clone(), t.loc.to(name.loc)));
        }
    }
}

/// Every name the file binds, wherever it binds it (its syntax tree): declarations at any depth (functions, properties
/// and locals, classes, objects, type aliases, enum entries), type parameters, parameters (functions', constructors',
/// setters', anonymous functions'), lambdas' parameters (typed or not, destructured), loop variables (destructured
/// too), `catch` parameters, a `when`'s subject `val`, imports' aliases.
pub(crate) fn bound_in_file(file: &File, out: &mut BTreeSet<String>) {
    for i in &file.imports {
        if let Some(a) = &i.alias {
            out.insert(a.name.clone());
        }
    }
    for d in &file.decls {
        bound_in_decl(d, out);
    }
}

fn bound_in_decl(d: &Decl, out: &mut BTreeSet<String>) {
    match d {
        Decl::Function(g) => bound_in_function(g, out),
        Decl::Property(p) => {
            bound_in_binding(&p.binding, out);
            type_params(&p.type_params, out);
            if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                bound_in_expr(e, out);
            }
            for a in [&p.getter, &p.setter].into_iter().flatten() {
                if let Some(param) = &a.param {
                    bound_in_param(param, out);
                }
                bound_in_body(a.body.as_ref(), out);
            }
        }
        Decl::Class(c) => {
            out.insert(c.name.name.clone());
            type_params(&c.type_params, out);
            if let Some(pc) = &c.primary_constructor {
                for cp in &pc.params {
                    bound_in_param(&cp.param, out);
                }
            }
            bound_in_supers(&c.supers, out);
            for e in &c.enum_entries {
                out.insert(e.name.name.clone());
                bound_in_args(&e.args, out);
                if let Some(b) = &e.body {
                    bound_in_class_body(b, out);
                }
            }
            bound_in_class_body(&c.body, out);
        }
        Decl::Object(o) => {
            if let Some(n) = &o.name {
                out.insert(n.name.clone());
            }
            bound_in_supers(&o.supers, out);
            bound_in_class_body(&o.body, out);
        }
        Decl::TypeAlias(t) => {
            out.insert(t.name.name.clone());
            type_params(&t.type_params, out);
        }
        Decl::Failed { name, .. } => {
            if let Some(n) = name {
                out.insert(n.name.clone());
            }
        }
    }
}

fn bound_in_function(g: &Function, out: &mut BTreeSet<String>) {
    if !g.name.name.is_empty() {
        out.insert(g.name.name.clone());
    }
    type_params(&g.type_params, out);
    for p in &g.params {
        bound_in_param(p, out);
    }
    bound_in_body(g.body.as_ref(), out);
}

fn type_params(params: &[TypeParam], out: &mut BTreeSet<String>) {
    out.extend(params.iter().map(|t| t.name.name.clone()));
}

fn bound_in_param(p: &Param, out: &mut BTreeSet<String>) {
    out.insert(p.name.name.clone());
    if let Some(e) = &p.default {
        bound_in_expr(e, out);
    }
}

fn bound_in_binding(b: &Binding, out: &mut BTreeSet<String>) {
    match b {
        Binding::Name(n) => {
            out.insert(n.name.clone());
        }
        Binding::Destructure(entries) => out.extend(entries.iter().map(|e| e.name.name.clone())),
    }
}

fn bound_in_supers(supers: &[SuperType], out: &mut BTreeSet<String>) {
    for s in supers {
        if let Some(args) = &s.constructor_args {
            bound_in_args(args, out);
        }
        if let Some(e) = &s.delegate {
            bound_in_expr(e, out);
        }
    }
}

fn bound_in_args(args: &[Arg], out: &mut BTreeSet<String>) {
    for a in args {
        bound_in_expr(&a.value, out);
    }
}

fn bound_in_class_body(b: &ClassBody, out: &mut BTreeSet<String>) {
    for m in &b.members {
        match m {
            Member::Decl(d) => bound_in_decl(d, out),
            Member::Init(b) => bound_in_block(b, out),
            Member::Constructor(c) => {
                for p in &c.params {
                    bound_in_param(p, out);
                }
                if let Some(d) = &c.delegation {
                    bound_in_args(&d.args, out);
                }
                if let Some(b) = &c.body {
                    bound_in_block(b, out);
                }
            }
        }
    }
}

fn bound_in_body(b: Option<&FunctionBody>, out: &mut BTreeSet<String>) {
    match b {
        Some(FunctionBody::Block(b)) => bound_in_block(b, out),
        Some(FunctionBody::Expr(e)) => bound_in_expr(e, out),
        None => {}
    }
}

fn bound_in_block(b: &Block, out: &mut BTreeSet<String>) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Decl(d) => bound_in_decl(d, out),
            StmtKind::Assign { target, value, .. } => {
                bound_in_expr(target, out);
                bound_in_expr(value, out);
            }
            StmtKind::For { binding, iterable, body, .. } => {
                bound_in_binding(binding, out);
                bound_in_expr(iterable, out);
                bound_in_block(body, out);
            }
            StmtKind::While { condition, body, .. } | StmtKind::DoWhile { body, condition, .. } => {
                bound_in_expr(condition, out);
                bound_in_block(body, out);
            }
            StmtKind::Expr(e) => bound_in_expr(e, out),
        }
    }
}

fn bound_in_lambda(params: Option<&Vec<LambdaParam>>, body: &Block, out: &mut BTreeSet<String>) {
    for p in params.into_iter().flatten() {
        bound_in_binding(&p.binding, out);
    }
    bound_in_block(body, out);
}

fn bound_in_expr(e: &Expr, out: &mut BTreeSet<String>) {
    match &e.kind {
        ExprKind::String(s) => {
            for p in &s.parts {
                if let StringPart::Expr { expr, .. } = p {
                    bound_in_expr(expr, out);
                }
            }
        }
        ExprKind::Call { callee, args, trailing_lambda, .. } => {
            bound_in_expr(callee, out);
            bound_in_args(args, out);
            if let Some(l) = trailing_lambda {
                bound_in_lambda(l.params.as_ref(), &l.body, out);
            }
        }
        ExprKind::Member { receiver, .. } => bound_in_expr(receiver, out),
        ExprKind::CallableRef { receiver: Some(r), .. } => bound_in_expr(r, out),
        ExprKind::Index { receiver, indices } => {
            bound_in_expr(receiver, out);
            for i in indices {
                bound_in_expr(i, out);
            }
        }
        ExprKind::Lambda(l) => bound_in_lambda(l.params.as_ref(), &l.body, out),
        ExprKind::AnonymousFunction(g) => bound_in_function(g, out),
        ExprKind::Object { supers, body } => {
            bound_in_supers(supers, out);
            bound_in_class_body(body, out);
        }
        ExprKind::Prefix { operand, .. } | ExprKind::Postfix { operand, .. } => bound_in_expr(operand, out),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Infix { lhs, rhs, .. } => {
            bound_in_expr(lhs, out);
            bound_in_expr(rhs, out);
        }
        ExprKind::Is { expr, .. } | ExprKind::As { expr, .. } | ExprKind::Paren(expr) => bound_in_expr(expr, out),
        ExprKind::Annotated { expr, .. } => bound_in_expr(expr, out),
        ExprKind::If { condition, then, otherwise } => {
            bound_in_expr(condition, out);
            bound_in_block(then, out);
            if let Some(o) = otherwise {
                bound_in_block(o, out);
            }
        }
        ExprKind::When(w) => {
            if let Some(s) = &w.subject {
                if let Some((n, _)) = &s.binding {
                    out.insert(n.name.clone());
                }
                bound_in_expr(&s.expr, out);
            }
            for b in &w.branches {
                for c in &b.conditions {
                    match c {
                        WhenCondition::Expr(x) | WhenCondition::In { range: x, .. } => bound_in_expr(x, out),
                        WhenCondition::Is { .. } => {}
                    }
                }
                if let Some(g) = &b.guard {
                    bound_in_expr(g, out);
                }
                bound_in_block(&b.body, out);
            }
        }
        ExprKind::Try(t) => {
            bound_in_block(&t.body, out);
            for c in &t.catches {
                out.insert(c.name.name.clone());
                bound_in_block(&c.body, out);
            }
            if let Some(b) = &t.finally {
                bound_in_block(b, out);
            }
        }
        ExprKind::Return { value: Some(v), .. } | ExprKind::Throw(v) => bound_in_expr(v, out),
        ExprKind::Name(_)
        | ExprKind::Number(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Null
        | ExprKind::This { .. }
        | ExprKind::Super { .. }
        | ExprKind::CallableRef { receiver: None, .. }
        | ExprKind::Return { value: None, .. }
        | ExprKind::Break { .. }
        | ExprKind::Continue { .. }
        | ExprKind::Error => {}
    }
}

/// The names the text declares, read from its tokens (where the syntax tree has none: a declaration the parser gave
/// up on): functions, values, classes, parameters (`x: T`), lambdas' parameters (`x ->`, `{ x: T ->`), loop
/// variables (`for (x in …)`), destructurings' names.
fn declared_in(tokens: &[Token], out: &mut BTreeSet<String>) {
    const DECLARING: &[&str] = &["fun", "val", "var", "class", "object", "interface", "typealias"];
    for k in 0..tokens.len() {
        let t = &tokens[k];
        if !t.is_ident() {
            continue;
        }
        let after_keyword = k > 0 && DECLARING.iter().any(|w| tokens[k - 1].is_word(w));
        // (`(x: T`, `, x: T`, a lambda's first `{ x: T`)
        let param = tokens.get(k + 1).is_some_and(|n| n.is_op(":"))
            && k > 0
            && (tokens[k - 1].is_op("(")
                || tokens[k - 1].is_op(",")
                || tokens[k - 1].is_op("{")
                || tokens[k - 1].kind == TokenKind::Newline);
        // (a loop's variable: `for (x in …)`)
        let looped = tokens.get(k + 1).is_some_and(|n| n.is_word("in"))
            && k > 1
            && tokens[k - 1].is_op("(")
            && tokens[k - 2].is_word("for");
        let lambda_param = tokens.get(k + 1).is_some_and(|n| n.is_op("->") || n.is_op(","));
        // (a destructuring's last name: `val (first, second) = …`, `{ (key, value) -> … }`)
        let destructured = tokens.get(k + 1).is_some_and(|n| n.is_op(")"))
            && k > 0
            && tokens[k - 1].is_op(",")
            && tokens.get(k + 2).is_some_and(|n| n.is_op("=") || n.is_op("->") || n.is_op(":") || n.is_word("in"));
        if after_keyword || param || looped || lambda_param || destructured {
            out.insert(t.text.clone());
        }
    }
}

/// The names the text uses: not a member's (after `.`, `?.`, `::`), not in an `import` or `package` line; a string
/// template's too.
pub(crate) fn names_in(tokens: &[Token], out: &mut Vec<(String, Loc)>) {
    let mut header = false;
    for k in 0..tokens.len() {
        let t = &tokens[k];
        if k == 0 || tokens[k - 1].kind == TokenKind::Newline {
            header = t.is_word("import") || t.is_word("package");
        }
        if header {
            continue;
        }
        if let TokenKind::String { pieces, .. } = &t.kind {
            for p in pieces {
                if let StringPiece::Expr { tokens, .. } = p {
                    names_in(tokens, out);
                }
            }
            continue;
        }
        if t.kind != (TokenKind::Ident { backticked: false }) {
            continue;
        }
        let member = k > 0 && [".", "?.", "::"].iter().any(|op| tokens[k - 1].is_op(op));
        // (a named argument's label, `containerColor = …`: the callee's parameter, not a name in scope)
        let label = tokens.get(k + 1).is_some_and(|n| n.is_op("="))
            && k > 0
            && (tokens[k - 1].is_op("(") || tokens[k - 1].is_op(",") || tokens[k - 1].kind == TokenKind::Newline);
        // (Kotlin's own infix functions: `10 downTo 0 step 2`, `a to b`)
        const INFIX: &[&str] =
            &["step", "until", "downTo", "to", "and", "or", "xor", "shl", "shr", "ushr", "rangeTo", "rangeUntil"];
        let infix = INFIX.contains(&t.text.as_str()) && k > 0 && !tokens[k - 1].is_op("(") && !tokens[k - 1].is_op(",");
        // (Kotlin's own names: a property accessor's backing `field` — the tray library has a function `field` —, a
        // lambda's `it`)
        let kotlins = matches!(t.text.as_str(), "field" | "it");
        // ((stage 20 K1) a library's sample marker, `@Sample(…)`: no library's `Sample` — the media engine's —)
        let sample = t.text == "Sample" && k > 0 && tokens[k - 1].is_op("@");
        if !member && !label && !infix && !kotlins && !sample {
            out.push((t.text.clone(), t.loc));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::index::{Index, Library};

    /// An index of two libraries' fragments, and the umbrella's table: `ui`'s crate is there, the `media`
    /// library's isn't, `extras` is gated.
    fn index() -> Index {
        let mut ix = Index::default();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_ui\n\
             item\tModifier\tModifier\tValue\t\t\t\tNone\tModifier\tREACHABLE\npackage\tModifier\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_extras\n\
             item\tSparkle\tSparkle\tFunction\t\t\t\tNone\t()\tKOMPOZABLE|REACHABLE\npackage\tSparkle\n\
             item\tfield\tfield\tFunction\t\t\t\tNone\t()\tREACHABLE\npackage\tfield\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-umbrella-index 1\ncrate\tkompoz\n\
             library\tkompoz_ui\tcore\t-\t0\nlibrary\tkompoz_media_player\tmedia\tmedia\t0\n\
             library\tkompoz_extras\textras\textras\t1\nlibrary\tkompoz_material_icons_core\ticons\ticons\t1\n\
             catalog\tModifier\tkompoz_ui\ncatalog\tVideoPlayerSurface\tkompoz_media_player\ncatalog\tSparkle\tkompoz_extras\n\
             catalog\tUnit\tkompoz_media_player\ncatalog\tMap\tkompoz_media_player\n\
             catalog\ti\tkompoz_media_player\ncatalog\te\tkompoz_media_player\ncatalog\tk\tkompoz_media_player\n\
             catalog\tv\tkompoz_media_player\ncatalog\tvalue\tkompoz_media_player\ncatalog\tT\tkompoz_media_player\n\
             icon-theme\tFilled\ticons-filled\t1\nicon-theme\tOutlined\ticons-outlined\t0\n\
             icon-core\tAutoMirrored.Filled\tArrowBack\nicon-core\tFilled\tAdd\n",
            true,
        )
        .unwrap();
        ix.settle();
        ix
    }

    #[test]
    fn a_fragment_reads() {
        let ix = index();
        assert_eq!(ix.crates, ["kompoz_extras", "kompoz_ui"]);
        assert_eq!(ix.items.len(), 3);
        assert_eq!(ix.items[0].kotlin, "Modifier");
        assert_eq!(ix.items[1].flags, crate::index::flags::KOMPOZABLE | crate::index::flags::REACHABLE);
        assert_eq!(
            ix.libraries[2],
            Library { krate: "kompoz_media_player", library: "media", feature: "media", gated: false }
        );
        let mut bad = Index::default();
        // (a newer format: refused; a newer minor's new kind of record: left out, the rest read)
        let newer = bad.add("kompoz-kotlin-index 2\ncrate\tkompoz_x\n", false).unwrap_err();
        assert!(newer.contains("is newer than"), "{newer}");
        assert!(bad.add("kompoz-kotlin-index 1\ncrate\tkompoz_x\nitem\tA\n", false).unwrap_err().contains("line 3"));
        let unknown = bad.add("kompoz-kotlin-index 1\ncrate\tkompoz_x\nwhat\tA\n", false).unwrap_err();
        assert!(unknown.contains("line 3") && unknown.contains("`what`"), "{unknown}");
        assert!(bad.crates.is_empty() && bad.items.is_empty());
        bad.add("kompoz-kotlin-index 1.9\ncrate\tkompoz_x\nwhat\tA\npackage\tA\n", false).unwrap();
        assert_eq!((bad.crates.as_slice(), bad.packages.as_slice()), (&["kompoz_x"][..], &[("A", "kompoz_x")][..]));
    }

    fn translate(text: &str, umbrella: bool) -> crate::Translation {
        let ix: &'static Index = Box::leak(Box::new(index()));
        let mut opts = crate::Options::default();
        if umbrella {
            opts.paths = crate::Paths::umbrella(&proc_macro2::Ident::new("kompoz", proc_macro2::Span::call_site()));
        }
        crate::index::with_index(ix, || {
            crate::translate(text, crate::Pos::start(1, 1), &crate::OneSpan::default(), &opts)
        })
    }

    fn messages(t: &crate::Translation) -> Vec<String> {
        t.diagnostics.iter().map(|d| format!("{}:{}: {}", d.loc.start.line, d.loc.start.column, d.message)).collect()
    }

    #[test]
    fn a_name_of_a_library_the_crate_hasnt() {
        let t = translate("@Kompozable fun A() {\n    VideoPlayerSurface()\n    VideoPlayerSurface()\n}", false);
        assert_eq!(
            messages(&t),
            ["2:5: `VideoPlayerSurface` needs the `media` library (feature `media` of `kompoz`)"],
            "once, at its first use"
        );
        assert!(t.diagnostics[0].notes.iter().any(|n| n.message.contains("features = [\"media\"]")));
        // (the crate's own `VideoPlayerSurface`, a parameter, a member of that name: not the library's)
        let own =
            translate("@Kompozable fun VideoPlayerSurface() {}\n@Kompozable fun B() { VideoPlayerSurface() }", false);
        assert!(!messages(&own).iter().any(|m| m.contains("needs")), "{:?}", messages(&own));
        let param = translate("fun c(VideoPlayerSurface: Int) = VideoPlayerSurface + 1", false);
        assert!(!messages(&param).iter().any(|m| m.contains("needs")), "{:?}", messages(&param));
        let member = translate("fun d(x: Modifier) = x.VideoPlayerSurface", false);
        assert!(!messages(&member).iter().any(|m| m.contains("needs")), "{:?}", messages(&member));
    }

    /// (stage 20 gap 13) A bare name more than one item outside the prelude has, with no Compose default (the
    /// umbrella's `by-import` names): the error lists the imports that say which; an import, a member's name, a
    /// name one item has or the prelude's pick is no error.
    #[test]
    fn a_name_of_several_items_says_which_imports() {
        let mut ix = Index::default();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_ui\n\
             package\tMediaInfo\noutside\tMediaInfo\tmedia_query\npackage\tLonely\noutside\tLonely\tplatform\n\
             package\tAlignment\nmodule\tAlignment\talignment\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_media_engine\n\
             item\tMediaInfo\tnew\tFunction\tengine\tMediaInfo\t\tNone\tMediaInfo\tREACHABLE\n\
             package\tMediaInfo\noutside\tMediaInfo\tengine\npackage\tPcmFormat\noutside\tPcmFormat\texport\n\
             outside\tPcmFormat\tsoftware_video::sound\npackage\tContainer\noutside\tContainer\tstreaming\n\
             outside\tContainer\tsoftware_video::demux\npackage\tAlignment\noutside\tAlignment\tlayout\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_material3\n\
             item\tContainer\tContainer\tMethod\ttext_field_defaults\tTextFieldDefaults\t\tRef\t()\tNAMED\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-umbrella-index 1\ncrate\tkompoz\n\
             library\tkompoz_ui\tcore\t-\t0\nlibrary\tkompoz_media_engine\tmedia\tmedia\t0\n\
             library\tkompoz_material3\tmaterial3\tmaterial3\t0\npick\tAlignment\tkompoz_ui\n",
            true,
        )
        .unwrap();
        ix.settle();
        let ix: &'static Index = Box::leak(Box::new(ix));
        let several = |text: &str| {
            let t = crate::index::with_index(ix, || {
                crate::translate(text, crate::Pos::start(1, 1), &crate::OneSpan::default(), &crate::Options::default())
            });
            messages(&t).into_iter().filter(|m| m.contains("more than one item")).collect::<Vec<_>>()
        };
        assert_eq!(
            several("fun a(info: MediaInfo) = 1\nfun b(info: MediaInfo) = 2"),
            ["1:13: `MediaInfo` is more than one item's name in KompozR: import the one meant, \
                 `import dev.kompozr.media.engine.MediaInfo` or `import dev.kompozr.ui.MediaInfo`"],
            "once, at its first use"
        );
        // (two of one crate's modules: by the module)
        assert_eq!(
            several("fun a(f: PcmFormat) = 1"),
            ["1:10: `PcmFormat` is more than one item's name in KompozR: import the one meant, \
                 `import dev.kompozr.media.engine.export.PcmFormat` or \
                 `import dev.kompozr.media.engine.software_video.sound.PcmFormat`"]
        );
        for text in [
            "import dev.kompozr.ui.MediaInfo\nfun a(info: MediaInfo) = 1",
            "import dev.kompozr.media.engine.MediaInfo as Info\nfun a(info: MediaInfo) = 1",
            "fun a(f: Lonely) = 1",
            "fun a(a: Alignment) = 1",
            "fun a() = with(TextFieldDefaults) { Container() }",
            "class MediaInfo\nfun a(info: MediaInfo) = 1",
        ] {
            let found = several(text);
            if text.contains(" as Info") {
                // (the alias is the file's name for it: `MediaInfo` itself stays undecided)
                assert_eq!(found.len(), 1, "{text}: {found:?}");
            } else {
                assert!(found.is_empty(), "{text}: {found:?}");
            }
        }
    }

    /// (Konrul, 0.4.0: `LaunchedEffect(Unit)` said "`Unit` needs the `media` library": kompoz-media-engine has a
    /// `Unit` of its own) A name Kotlin imports by default is Kotlin's.
    #[test]
    fn kotlins_own_names_are_never_an_absent_librarys() {
        let t = translate(
            "@Kompozable fun A() {\n    LaunchedEffect(Unit) {}\n    val m: Map<String, Int> = mapOf()\n}",
            false,
        );
        assert!(!messages(&t).iter().any(|m| m.contains("needs")), "{:?}", messages(&t));
        assert!(super::KOTLIN_DEFAULT_NAMES.is_sorted(), "sorted for the binary search");
    }

    /// (Konrul, stage 20: `for (i in 0 until 6) { … }` said "`i` needs the `media` library", and so did a typed
    /// lambda's parameter, `{ e: DragAndDropEvent -> … }`: the media libraries have functions `i` and `e`) Every name
    /// the text binds is its own, wherever it binds it.
    #[test]
    fn every_bound_name_is_the_texts() {
        for text in [
            "@Kompozable fun A() {\n    var flash = false\n    for (i in 0 until 6) { flash = !flash }\n}",
            "fun a() { for (i: Int in 0..2) { println(i) } }",
            "fun a(m: Map<String, Int>) { for ((k, v) in m) { println(k + v) } }",
            "val f = { e: String -> e.isNotEmpty() }",
            "val f = { e: String, i: Int -> e.length + i }",
            "val f: (String) -> Boolean = { e -> e.isEmpty() }",
            "val f = { (k, v): Pair<Int, Int> -> k + v }",
            "fun a(xs: List<Pair<Int, Int>>) = xs.map { (k, v) -> k + v }",
            "fun a() = try { 1 } catch (e: Exception) { e.hashCode() }",
            "fun a(x: Any) = when (val v = x) { is Int -> v; else -> 0 }",
            "fun a() { val (k, v) = Pair(1, 2); println(k + v) }",
            "fun <T> a(x: T): T = x\nfun b() = a(1)",
            "var n: Int = 0\n    set(value) { field = value + 1 }",
            "enum class E { k, v }\nfun f() = listOf(E.k, E.v)",
            "fun a() { fun i() = 1; println(i()) }",
            "fun a() = object { fun e() = 2 }.e()",
            "val f = fun(e: Int): Int { return e }",
            "fun a(i: Int = listOf(1).map { e -> e }.size) = i",
            "class C(val e: Int) {\n    constructor(v: String) : this(v.length) { println(v) }\n}",
        ] {
            let t = translate(text, false);
            assert!(!messages(&t).iter().any(|m| m.contains("needs")), "{text}: {:?}", messages(&t));
        }
        // (a name the text doesn't bind still is the library's)
        let t = translate("fun a() { for (j in 0..2) { println(i) } }", false);
        assert_eq!(messages(&t), ["1:37: `i` needs the `media` library (feature `media` of `kompoz`)"]);
    }

    #[test]
    fn an_import_of_a_library_the_crate_hasnt() {
        let t = translate("import dev.kompozr.media.player.VideoPlayerSurface\nfun a() {}", false);
        assert_eq!(
            messages(&t),
            [
                "1:1: `import dev.kompozr.media.player.VideoPlayerSurface`: `dev.kompozr.media.player` needs the `media` \
              library (feature `media` of `kompoz`)"
            ]
        );
        // ((stage 20) the old root's import: its warning names the library's package, then the same error)
        let t = translate("import plyg.kompozr.media.player.VideoPlayerSurface\nfun a() {}", false);
        assert_eq!(
            messages(&t),
            [
                "1:1: `plyg.kompozr.media.player` is now `dev.kompozr.media.player` (`plyg.kompozr` imports are \
                 deprecated and removed in a later release): use `import dev.kompozr.media.player.VideoPlayerSurface`",
                "1:1: `import dev.kompozr.media.player.VideoPlayerSurface`: `dev.kompozr.media.player` needs the `media` \
              library (feature `media` of `kompoz`)"
            ]
        );
    }

    #[test]
    fn a_gated_librarys_name_calls_its_marker() {
        let t = translate("@Kompozable fun A() {\n    Sparkle()\n    Sparkle()\n}", true);
        let text = t.tokens.to_string();
        assert_eq!(text.matches("__kompoz_feature_extras").count(), 1, "{text}");
        assert!(text.contains(":: kompoz :: __kompoz_feature_extras ! (\"Sparkle\") ;"), "{text}");
        // (not without the umbrella: rustc says what is missing)
        assert!(!translate("@Kompozable fun A() { Sparkle() }", false).tokens.to_string().contains("__kompoz_feature"));
        // (a core name: none)
        assert!(!translate("val m = Modifier", true).tokens.to_string().contains("__kompoz_feature"));
    }

    fn markers(text: &str) -> Vec<String> {
        let out = translate(text, true).tokens.to_string();
        out.split(';')
            .filter(|s| s.contains("__kompoz_feature_icons"))
            .map(|s| s.trim().replace(":: kompoz :: ", "").replace(" ! ", "!"))
            .collect()
    }

    #[test]
    fn an_icon_of_a_themes_feature_calls_its_marker() {
        assert_eq!(
            markers(
                "val a = Icons.Outlined.Search\nval b = Icons.Outlined.Search\nval c = Icons.AutoMirrored.Outlined.Send"
            ),
            [
                "__kompoz_feature_icons_outlined!(\"Icons.Outlined.Search\")",
                "__kompoz_feature_icons_outlined!(\"Icons.AutoMirrored.Outlined.Send\")"
            ],
            "once a name"
        );
        // (the core set's filled icons are the `icons` library's; the rest `icons-filled`'s, `Default` is `Filled`)
        assert_eq!(
            markers(
                "val a = Icons.Filled.Add\nval b = Icons.AutoMirrored.Filled.ArrowBack\nval c = Icons.Default.Alarm\n\
                 val d = \"${Icons.Filled.Alarm}\""
            ),
            [
                "__kompoz_feature_icons!(\"Icons.Filled.Add\")",
                "__kompoz_feature_icons!(\"Icons.AutoMirrored.Filled.ArrowBack\")",
                "__kompoz_feature_icons_filled!(\"Icons.Default.Alarm\")",
                "__kompoz_feature_icons_filled!(\"Icons.Filled.Alarm\")"
            ]
        );
        // (a theme the table hasn't: none)
        assert!(markers("val a = Icons.Rounded.Search").is_empty());
    }

    #[test]
    fn names_that_only_look_like_icons_call_no_marker() {
        // (Kotlin's `List`, a core icon's name too; a member `Icons`; the file's own `Icons`; an import)
        for text in [
            "val l = List(3) { it }\nval m = listOf(Search)",
            "fun f(x: Holder) = x.Icons.Outlined.Search",
            "object Icons { object Outlined { val Search = 1 } }\nval s = Icons.Outlined.Search",
            "import androidx.compose.material.icons.outlined.Search\nfun f() {}",
        ] {
            assert!(markers(text).is_empty(), "{text}: {:?}", markers(text));
        }
        // (Kotlin's backing `field`, a gated library's catalog name too: no marker)
        let field = translate("var n: Int = 0\n    set(value) { field = value }\nval s = Sparkle", true);
        assert!(!field.tokens.to_string().contains("\"field\""), "{}", field.tokens);
        // (no umbrella: no marker, rustc's error)
        assert!(!translate("val a = Icons.Outlined.Search", false).tokens.to_string().contains("__kompoz_feature"));
    }
}
