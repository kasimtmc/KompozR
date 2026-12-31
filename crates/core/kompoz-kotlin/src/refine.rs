//! (stage 14 FINAL) Declared types the Rust side needs narrower than Kotlin writes them, settled on the syntax tree
//! before it is translated.
//!
//! A property declared `MutableList<T>` (or `MutableMap<K, V>`) whose value is a snapshot state list (map) —
//! `mutableStateListOf()`, `….toMutableStateList()`, or a call whose lambda gives one (`handle.saveable(…) {
//! mutableStateListOf() }`, `remember { mutableStateMapOf() }`) — is that state list in Kotlin (Compose's
//! `SnapshotStateList<T>` is a `MutableList<T>`: the property holds the one object, which its users change); Rust
//! has no subtype to hold it as, so its declared type becomes `SnapshotStateList<T>` (`SnapshotStateMap<K, V>`), the
//! type arguments as written.
//!
//! (updater) The names of nested classes in the classes' signatures are bound where they are written, by Kotlin's
//! scopes ([`nested_names`]): what a signature names is the same wherever the generator reads it.

use crate::ast::*;
use std::collections::{HashMap, HashSet};

/// (stage 18) The API's generic `fun interface`s whose one abstract function has the type parameter as its receiver
/// (Compose's `fun interface CustomStyle<ScopeT> { fun ScopeT.applyStyle() }`): (the interface, its function, the
/// type parameter's index). A crate's `fun interface MyStyle : CustomStyle<MyScope>` has that function as its own,
/// `fun MyScope.applyStyle()` ([`inherited_sams`]).
pub(crate) const API_SAMS: &[(&str, &str, usize)] = &[("CustomStyle", "applyStyle", 0)];

/// (stage 18) A `fun interface` of the crate's deriving from one of [`API_SAMS`] without an abstract function of
/// its own: the API interface's, its receiver the type argument given (`fun interface MediaPlayerStyle :
/// CustomStyle<MediaPlayerStyleScope>` declares `fun MediaPlayerStyleScope.applyStyle()`), what its lambdas and the
/// classes implementing it give.
pub(crate) fn inherited_sams(file: &mut File) {
    for d in &mut file.decls {
        inherited_sam(d);
    }
}

fn inherited_sam(d: &mut Decl) {
    let Decl::Class(c) = d else { return };
    for m in &mut c.body.members {
        if let Member::Decl(d) = m {
            inherited_sam(d);
        }
    }
    if c.kind != ClassKind::FunInterface {
        return;
    }
    let own = c.body.members.iter().any(|m| matches!(m, Member::Decl(Decl::Function(f)) if f.body.is_none()));
    if own {
        return;
    }
    let found = c.supers.iter().find_map(|s| {
        let TypeKind::Named(segs) = &s.ty.kind else { return None };
        let last = segs.last()?;
        let (_, name, index) = API_SAMS.iter().find(|(t, _, _)| *t == last.name.name)?;
        let TypeArg::Type { ty, .. } = last.args.get(*index)? else { return None };
        Some((ty.clone(), *name, s.loc))
    });
    let Some((receiver, name, loc)) = found else { return };
    c.body.members.push(Member::Decl(Decl::Function(Box::new(Function {
        annotations: Vec::new(),
        modifiers: Modifiers::default(),
        type_params: Vec::new(),
        receiver: Some(receiver),
        name: Ident { name: name.to_string(), backticked: false, loc },
        params: Vec::new(),
        result: None,
        constraints: Vec::new(),
        body: None,
        loc,
    }))));
}

/// The file's declarations' types settled (see the module's doc).
pub(crate) fn state_collections(file: &mut File) {
    let mut own = std::collections::HashSet::new();
    own_member_names(&file.decls, &mut own);
    for d in &mut file.decls {
        decl(d, &own, true);
    }
}

fn decl(d: &mut Decl, own: &std::collections::HashSet<String>, top: bool) {
    match d {
        Decl::Function(f) => {
            views(f, own);
            default_reads(f.params.iter_mut());
            if let Some(b) = &mut f.body {
                body(b, own);
            }
        }
        Decl::Property(p) => property(p, top),
        Decl::Class(c) => {
            if let Some(pc) = &mut c.primary_constructor {
                default_reads(pc.params.iter_mut().map(|cp| &mut cp.param));
            }
            property_views(c);
            members(&mut c.body.members, own)
        }
        Decl::Object(o) => members(&mut o.body.members, own),
        Decl::TypeAlias(_) | Decl::Failed { .. } => {}
    }
}

fn members(ms: &mut [Member], own: &std::collections::HashSet<String>) {
    for m in ms {
        match m {
            Member::Decl(d) => decl(d, own, false),
            Member::Init(b) => block(b, own),
            Member::Constructor(c) => default_reads(c.params.iter_mut()),
        }
    }
}

fn body(b: &mut FunctionBody, own: &std::collections::HashSet<String>) {
    if let FunctionBody::Block(b) = b {
        block(b, own);
    }
}

fn block(b: &mut Block, own: &std::collections::HashSet<String>) {
    for s in &mut b.stmts {
        if let StmtKind::Decl(d) = &mut s.kind {
            decl(d, own, false);
        }
    }
}

fn property(p: &mut Property, top: bool) {
    let (PropertyInit::Value(e) | PropertyInit::Delegate(e)) = &p.init else { return };
    // ((stage 16 K3) a top-level `val x: List<T>` (`Set`, `Map`) of a mutable one: Kotlin's one object, its view)
    if top
        && !p.is_delegated()
        && p.ty.as_ref().is_some_and(|t| !t.nullable)
        && mutable_collection_value(e)
        && let Some(t) = &mut p.ty
    {
        view_type(t);
        return;
    }
    let Some(state) = state_collection(e) else { return };
    let Some(Type { kind: TypeKind::Named(segs), nullable: false, .. }) = &mut p.ty else { return };
    let [seg] = segs.as_mut_slice() else { return };
    let to = match (seg.name.name.as_str(), state) {
        ("MutableList", "SnapshotStateList") | ("MutableMap", "SnapshotStateMap") => state,
        _ => return,
    };
    seg.name.name = to.to_string();
}

/// (stage 14 LISTS) The parameters a later one's default reads, marked ([`Param::read_by_default`]): Kotlin's `fun f(a:
/// Int, b: Int = a * 2)` — the default sees the parameters before it, by their names.
fn default_reads<'p>(params: impl Iterator<Item = &'p mut Param>) {
    let mut params: Vec<&mut Param> = params.collect();
    for i in 0..params.len() {
        let Some(d) = params[i].default.clone() else { continue };
        let mut names = Vec::new();
        crate::codegen::walk_expr(&d, &mut |e: &Expr| {
            if let ExprKind::Name(n) = &e.kind {
                names.push(n.name.clone());
            }
        });
        for p in params[..i].iter_mut() {
            if names.contains(&p.name.name) {
                p.read_by_default = true;
            }
        }
    }
}

/// (stage 16 K3) The file's own functions' parameters and results declared Kotlin's read-only collections —
/// `List<T>` (`Collection<T>`, `Iterable<T>`), `Set<T>`, `Map<K, V>` — are references to the caller's object in
/// Kotlin, never copies: a mutable one given is seen changing (`is MutableList` true of it, changed through `as
/// MutableList`), one kept past the call too. KompozR's read-only collections are values (`Vec`, `KtSet`, `KtMap`),
/// so these declared types become views — `ListView<T>`, `SetView<T>`, `MapView<K, V>` (`kt::ListView`, …: the
/// caller's read-only collection, shared, or the mutable one itself) —, the type arguments as written. Not a vararg's,
/// nor an `external` function's, nor an override of another's than the file's (the API's methods take values).
fn views(f: &mut Function, own_members: &std::collections::HashSet<String>) {
    let overrides = f.modifiers.has(ModifierKind::Override);
    if f.modifiers.has(ModifierKind::External) || (overrides && !own_members.contains(&f.name.name)) {
        return;
    }
    for p in &mut f.params {
        if p.is_vararg() {
            continue;
        }
        if let Some(t) = &mut p.ty {
            view_type(t);
        }
    }
    // (a result: where it may be an object the caller then sees changing — a name, a property, `this` returned —;
    // one the function makes, `xs.filter { … }`, `listOf(…)`, is its own value)
    // (not an abstract, open or overriding one's: its overrides' results are the same type, whatever they return)
    let virtual_ =
        overrides || f.body.is_none() || f.modifiers.has(ModifierKind::Open) || f.modifiers.has(ModifierKind::Abstract);
    if !virtual_
        && returns_object(f)
        && let Some(t) = &mut f.result
    {
        view_type(t);
    }
}

/// Whether a function returns an object it holds (a name, a property, `this`), not only values it makes.
fn returns_object(f: &Function) -> bool {
    fn held(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Name(_) | ExprKind::This { .. } => true,
            ExprKind::Member { .. } => true,
            ExprKind::Paren(inner) => held(inner),
            ExprKind::If { then, otherwise, .. } => last_held(then) || otherwise.as_ref().is_some_and(last_held),
            _ => false,
        }
    }
    fn last_held(b: &Block) -> bool {
        matches!(b.stmts.last(), Some(Stmt { kind: StmtKind::Expr(e), .. }) if held(e))
    }
    match &f.body {
        Some(FunctionBody::Expr(e)) => held(e),
        Some(FunctionBody::Block(b)) => {
            let mut found = false;
            crate::codegen::walk_block(b, &mut |x: &Expr| {
                if let ExprKind::Return { value: Some(v), label: None } = &x.kind {
                    found |= held(v);
                }
            });
            found
        }
        None => false,
    }
}

/// `t` (a read-only collection's type, see [`views`]) made its view's.
fn view_type(t: &mut Type) {
    let TypeKind::Named(segs) = &mut t.kind else { return };
    let [seg] = segs.as_mut_slice() else { return };
    let to = match (seg.name.name.as_str(), seg.args.len()) {
        ("List" | "Collection" | "Iterable", 1) => "ListView",
        ("Set", 1) => "SetView",
        ("Map", 2) => "MapView",
        _ => return,
    };
    seg.name.name = to.to_string();
}

/// The names of the functions the file's classes, objects and interfaces declare (not overriding): what an override
/// of the file's own overrides.
fn own_member_names(decls: &[Decl], out: &mut std::collections::HashSet<String>) {
    for d in decls {
        let members = match d {
            Decl::Class(c) => &c.body.members,
            Decl::Object(o) => &o.body.members,
            _ => continue,
        };
        for m in members {
            match m {
                Member::Decl(Decl::Function(f)) if !f.modifiers.has(ModifierKind::Override) => {
                    out.insert(f.name.name.clone());
                }
                Member::Decl(d @ (Decl::Class(_) | Decl::Object(_))) => own_member_names(std::slice::from_ref(d), out),
                _ => {}
            }
        }
    }
}

/// (stage 14 LISTS) A class's property declared `List<T>` (`Collection<T>`, `Iterable<T>`) holding a mutable list —
/// `val items: List<T> = _items` of a `private val _items = mutableListOf<T>()`, a constructor's `MutableList`
/// parameter, a `mutableListOf(…)`/`mutableStateListOf(…)`/`toMutableList()` — is that one object in Kotlin, its
/// readers seeing it change: its declared type becomes `ListView<T>` (`kt::ListView`, the list itself), the type
/// argument as written. (A local's is settled where its value's type is known: the generator's `list_view_type`.)
fn property_views(c: &mut Class) {
    let mut mutable: Vec<String> = Vec::new();
    if let Some(pc) = &c.primary_constructor {
        for cp in &pc.params {
            if cp.param.ty.as_ref().is_some_and(|t| !t.nullable && mutable_list_type(t)) {
                mutable.push(cp.param.name.name.clone());
            }
        }
    }
    // (a property's own: declared one, or made by its value; in order, a later one reading an earlier)
    for m in &c.body.members {
        if let Member::Decl(Decl::Property(p)) = m
            && let Binding::Name(n) = &p.binding
        {
            let declared = p.ty.as_ref().is_some_and(|t| !t.nullable && mutable_list_type(t));
            let made = p.ty.is_none() && matches!(&p.init, PropertyInit::Value(e) if mutable_list_value(e, &mutable));
            if declared || made {
                mutable.push(n.name.clone());
            }
        }
    }
    for m in &mut c.body.members {
        if let Member::Decl(Decl::Property(p)) = m
            && p.getter.is_none()
            && let PropertyInit::Value(e) = &p.init
            && mutable_list_value(e, &mutable)
            && let Some(Type { kind: TypeKind::Named(segs), nullable: false, .. }) = &mut p.ty
            && let [seg] = segs.as_mut_slice()
            && matches!(seg.name.name.as_str(), "List" | "Collection" | "Iterable")
        {
            seg.name.name = "ListView".to_string();
        }
    }
}

/// Whether a declared type is a mutable list's (`MutableList`, `ArrayList`, a state list).
fn mutable_list_type(t: &Type) -> bool {
    matches!(&t.kind, TypeKind::Named(segs) if segs.len() == 1
        && matches!(segs[0].name.name.as_str(), "MutableList" | "ArrayList" | "SnapshotStateList"))
}

/// Whether an expression's value is a mutable list, as written: one of `mutable` (the class's), or a call making one
/// (a lambda's last expression for `remember { … }`).
fn mutable_list_value(e: &Expr, mutable: &[String]) -> bool {
    match &e.kind {
        ExprKind::Name(n) => mutable.contains(&n.name),
        ExprKind::Paren(inner) => mutable_list_value(inner, mutable),
        ExprKind::Call { callee, trailing_lambda, .. } => {
            let name = match &callee.kind {
                ExprKind::Name(n) => n.name.as_str(),
                ExprKind::Member { name, .. } => name.name.as_str(),
                _ => return false,
            };
            match name {
                "mutableListOf" | "arrayListOf" | "ArrayList" | "MutableList" | "mutableStateListOf"
                | "toMutableList" | "toMutableStateList" => true,
                _ => match trailing_lambda.as_deref().and_then(|l| l.body.stmts.last()) {
                    Some(Stmt { kind: StmtKind::Expr(last), .. }) => mutable_list_value(last, mutable),
                    _ => false,
                },
            }
        }
        _ => false,
    }
}

/// (stage 16 K3) Whether an expression's value is a mutable collection, as written: a name (a top-level one's value
/// another of the file's), a call making one.
fn mutable_collection_value(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(_) => true,
        ExprKind::Paren(inner) => mutable_collection_value(inner),
        ExprKind::Call { callee, .. } => {
            let name = match &callee.kind {
                ExprKind::Name(n) => n.name.as_str(),
                ExprKind::Member { name, .. } => name.name.as_str(),
                _ => return false,
            };
            matches!(
                name,
                "mutableListOf"
                    | "arrayListOf"
                    | "ArrayList"
                    | "MutableList"
                    | "mutableStateListOf"
                    | "toMutableList"
                    | "toMutableStateList"
                    | "mutableSetOf"
                    | "hashSetOf"
                    | "linkedSetOf"
                    | "toMutableSet"
                    | "mutableMapOf"
                    | "hashMapOf"
                    | "linkedMapOf"
                    | "toMutableMap"
            )
        }
        _ => false,
    }
}

/// The state collection an expression's value is (its class's name), as written.
fn state_collection(e: &Expr) -> Option<&'static str> {
    let ExprKind::Call { callee, trailing_lambda, .. } = &e.kind else { return None };
    let name = match &callee.kind {
        ExprKind::Name(n) => n.name.as_str(),
        ExprKind::Member { name, .. } => name.name.as_str(),
        _ => return None,
    };
    match name {
        "mutableStateListOf" | "toMutableStateList" => Some("SnapshotStateList"),
        "mutableStateMapOf" | "toMutableStateMap" => Some("SnapshotStateMap"),
        // (what a lambda the call runs gives: `remember { … }`, `handle.saveable(…) { … }`)
        _ => match trailing_lambda.as_deref()?.body.stmts.last()? {
            Stmt { kind: StmtKind::Expr(last), .. } => state_collection(last),
            _ => None,
        },
    }
}

// ---- Nested classes' names, by Kotlin's scopes ------------------------------------------------------------------

/// (updater) The names of the file's nested classes in its classes' signatures, bound where they are written
/// ([`TypeSegment::nested`]): in a class's body (its members' parameters, results, receivers, properties' types,
/// type parameters' bounds), its primary constructor and its supertypes' arguments, a one-segment name (or a path's
/// first) is, innermost first, a type parameter of the member or of a class around it, a class nested in the class
/// (or in one of its supertypes the file declares), then one nested in each class around it — before the file's
/// top-level names and every import (an explicit one, a library's or the prelude's: `interface Filter { fun
/// keep(e: Entry) }` in `class Catalog { data class Entry … }` takes a `Catalog.Entry` though kompoz-archive's index
/// has an `Entry`). A signature is read wherever the generator is (an object expression's override, a subclass's
/// method elsewhere in the file), so its names are bound by where they are written, not by where they are read.
/// Supertypes are read in the class header's scope (the classes around it, not its own nested ones); bodies'
/// statements are the generator's, which writes them in their class's scope (`Gen::class_scope`).
pub(crate) fn nested_names(file: &mut File) {
    let mut classes = HashMap::new();
    for d in &file.decls {
        scope_of(d, None, &mut classes);
    }
    let scopes = Scopes { classes };
    for d in &mut file.decls {
        if let Decl::Class(_) | Decl::Object(_) = d {
            scopes.bind_decl(d, &mut Vec::new(), &[]);
        }
    }
}

/// What a class's scope has, by its qualified Kotlin name (`Catalog.Entry`).
struct ClassScope {
    /// The names of the classes, interfaces and objects nested in it (its companion's too).
    nested: HashSet<String>,
    type_params: Vec<String>,
    /// Its supertypes' paths, as written.
    supers: Vec<Vec<String>>,
}

/// The name a class-like declaration has in its outer one (an unnamed companion's `Companion`), its type
/// parameters, supertypes and body.
fn class_parts(d: &Decl) -> Option<(String, &[TypeParam], &[SuperType], &ClassBody)> {
    match d {
        // (an annotation class is no type the generator writes)
        Decl::Class(c) if c.kind == ClassKind::Annotation => None,
        Decl::Class(c) => Some((c.name.name.clone(), &c.type_params, &c.supers, &c.body)),
        Decl::Object(o) => match (&o.name, o.is_companion()) {
            (Some(n), _) => Some((n.name.clone(), &[], &o.supers, &o.body)),
            (None, true) => Some(("Companion".to_string(), &[], &o.supers, &o.body)),
            (None, false) => None,
        },
        _ => None,
    }
}

fn scope_of(d: &Decl, outer: Option<&str>, out: &mut HashMap<String, ClassScope>) {
    let Some((name, type_params, supers, body)) = class_parts(d) else { return };
    let q = outer.map_or_else(|| name.clone(), |o| format!("{o}.{name}"));
    let nested = body.members.iter().filter_map(|m| match m {
        Member::Decl(d) => class_parts(d).map(|(n, ..)| n),
        _ => None,
    });
    let path = |t: &Type| match &t.kind {
        TypeKind::Named(segs) => segs.iter().map(|s| s.name.name.clone()).collect(),
        _ => Vec::new(),
    };
    let scope = ClassScope {
        nested: nested.collect(),
        type_params: type_params.iter().map(|t| t.name.name.clone()).collect(),
        supers: supers.iter().map(|s| path(&s.ty)).collect(),
    };
    out.insert(q.clone(), scope);
    for m in &body.members {
        if let Member::Decl(inner) = m {
            scope_of(inner, Some(&q), out);
        }
    }
}

/// The file's classes' scopes, by their qualified names.
struct Scopes {
    classes: HashMap<String, ClassScope>,
}

impl Scopes {
    /// The nested class `name` is in the classes `chain` (outermost first) with the type parameters `own` (a
    /// member's), in Kotlin's order: `own`, then each class from the innermost outward — its type parameters, its
    /// nested classes, its supertypes'. None: not a nested class there (a top-level name, an import's, a type
    /// parameter).
    fn resolve(&self, name: &str, chain: &[String], own: &[String]) -> Option<String> {
        if own.iter().any(|t| t == name) {
            return None;
        }
        for (k, q) in chain.iter().enumerate().rev() {
            let Some(c) = self.classes.get(q) else { continue };
            if c.type_params.iter().any(|t| t == name) {
                return None;
            }
            if c.nested.contains(name) {
                return Some(format!("{q}.{name}"));
            }
            if let Some(found) = self.in_supers(q, &chain[..k], name, &mut Vec::new()) {
                return Some(found);
            }
        }
        None
    }

    /// The class `name` nested in a supertype the file declares of the class `q` (or in one of theirs, upward),
    /// `q`'s supertypes read in `header` (the classes around it).
    fn in_supers(&self, q: &str, header: &[String], name: &str, seen: &mut Vec<String>) -> Option<String> {
        for path in &self.classes.get(q)?.supers {
            let Some(s) = self.class_path(path, header) else { continue };
            if seen.contains(&s) {
                continue;
            }
            seen.push(s.clone());
            if self.classes.get(&s).is_some_and(|c| c.nested.contains(name)) {
                return Some(format!("{s}.{name}"));
            }
            let around = s.rsplit_once('.').map(|(o, _)| chain_of(o)).unwrap_or_default();
            if let Some(found) = self.in_supers(&s, &around, name, seen) {
                return Some(found);
            }
        }
        None
    }

    /// The file's class a path written in the classes `chain` names: its qualified name.
    fn class_path(&self, path: &[String], chain: &[String]) -> Option<String> {
        let (first, rest) = path.split_first()?;
        let head = (0..=chain.len())
            .rev()
            .map(|k| if k == 0 { first.clone() } else { format!("{}.{first}", chain[k - 1]) })
            .find(|q| self.classes.contains_key(q))?;
        let q = rest.iter().fold(head, |q, s| format!("{q}.{s}"));
        self.classes.contains_key(&q).then_some(q)
    }

    fn bind_decl(&self, d: &mut Decl, chain: &mut Vec<String>, own: &[String]) {
        let with = |own: &[String], tps: &[TypeParam]| -> Vec<String> {
            own.iter().cloned().chain(tps.iter().map(|t| t.name.name.clone())).collect()
        };
        match d {
            Decl::Class(c) => {
                for s in &mut c.supers {
                    self.bind_type(&mut s.ty, chain, own);
                }
                chain.push(qualified(chain, &c.name.name));
                self.bind_bounds(&mut c.type_params, &mut c.constraints, chain, own);
                for p in c.primary_constructor.iter_mut().flat_map(|pc| &mut pc.params) {
                    self.bind_param(&mut p.param, chain, own);
                }
                for b in c.enum_entries.iter_mut().filter_map(|e| e.body.as_mut()) {
                    self.bind_members(&mut b.members, chain, own);
                }
                self.bind_members(&mut c.body.members, chain, own);
                chain.pop();
            }
            Decl::Object(o) => {
                let Some(name) =
                    o.name.as_ref().map(|n| n.name.clone()).or(o.is_companion().then(|| "Companion".into()))
                else {
                    return;
                };
                for s in &mut o.supers {
                    self.bind_type(&mut s.ty, chain, own);
                }
                chain.push(qualified(chain, &name));
                self.bind_members(&mut o.body.members, chain, own);
                chain.pop();
            }
            Decl::Function(f) => {
                let own = with(own, &f.type_params);
                self.bind_bounds(&mut f.type_params, &mut f.constraints, chain, &own);
                for t in f.receiver.iter_mut().chain(f.result.iter_mut()) {
                    self.bind_type(t, chain, &own);
                }
                for p in &mut f.params {
                    self.bind_param(p, chain, &own);
                }
            }
            Decl::Property(p) => {
                let own = with(own, &p.type_params);
                self.bind_bounds(&mut p.type_params, &mut p.constraints, chain, &own);
                for t in p.receiver.iter_mut().chain(p.ty.iter_mut()) {
                    self.bind_type(t, chain, &own);
                }
                for a in p.getter.iter_mut().chain(p.setter.iter_mut()) {
                    if let Some(t) = &mut a.ty {
                        self.bind_type(t, chain, &own);
                    }
                    if let Some(prm) = &mut a.param {
                        self.bind_param(prm, chain, &own);
                    }
                }
            }
            Decl::TypeAlias(a) => {
                let own = with(own, &a.type_params);
                self.bind_type(&mut a.ty, chain, &own);
            }
            Decl::Failed { .. } => {}
        }
    }

    fn bind_bounds(&self, tps: &mut [TypeParam], cs: &mut [TypeConstraint], chain: &[String], own: &[String]) {
        for b in tps.iter_mut().filter_map(|t| t.bound.as_mut()) {
            self.bind_type(b, chain, own);
        }
        for c in cs {
            self.bind_type(&mut c.bound, chain, own);
        }
    }

    fn bind_members(&self, members: &mut [Member], chain: &mut Vec<String>, own: &[String]) {
        for m in members {
            match m {
                Member::Decl(d) => self.bind_decl(d, chain, own),
                Member::Constructor(c) => {
                    for p in &mut c.params {
                        self.bind_param(p, chain, own);
                    }
                }
                Member::Init(_) => {}
            }
        }
    }

    fn bind_param(&self, p: &mut Param, chain: &[String], own: &[String]) {
        if let Some(t) = &mut p.ty {
            self.bind_type(t, chain, own);
        }
    }

    fn bind_type(&self, t: &mut Type, chain: &[String], own: &[String]) {
        match &mut t.kind {
            TypeKind::Named(segs) => {
                if let Some(first) = segs.first_mut() {
                    first.nested = self.resolve(&first.name.name, chain, own);
                }
                for a in segs.iter_mut().flat_map(|s| &mut s.args) {
                    if let TypeArg::Type { ty, .. } = a {
                        self.bind_type(ty, chain, own);
                    }
                }
            }
            TypeKind::Function(f) => {
                for t in f.receiver.iter_mut().map(|r| &mut **r).chain(f.params.iter_mut().map(|p| &mut p.ty)) {
                    self.bind_type(t, chain, own);
                }
                self.bind_type(&mut f.result, chain, own);
            }
            TypeKind::Error => {}
        }
    }
}

/// The qualified name of the class `name` in the classes `chain` (the innermost last).
fn qualified(chain: &[String], name: &str) -> String {
    chain.last().map_or_else(|| name.to_string(), |o| format!("{o}.{name}"))
}

/// A qualified name's classes, outermost first, the named one last (`A.B.C`: `A`, `A.B`, `A.B.C`).
fn chain_of(q: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in q.split('.') {
        let next = out.last().map_or_else(|| s.to_string(), |l| format!("{l}.{s}"));
        out.push(next);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Diagnostics;
    use crate::pos::Pos;

    /// The named types of `text`'s signatures (and of its functions' local declarations), in order, each as written
    /// and as bound (`Entry=Catalog.Entry`; `Int` where nothing is bound).
    fn bound(text: &str) -> Vec<String> {
        let mut diags = Diagnostics::default();
        let tokens = crate::lexer::lex(text, Pos::start(1, 1), &mut diags);
        let mut file = crate::parser::parse(&tokens, &mut diags);
        assert!(diags.list.is_empty(), "{:?}", diags.list);
        nested_names(&mut file);
        let mut out = Vec::new();
        for d in &file.decls {
            decl_types(d, &mut out);
        }
        out
    }

    fn decl_types(d: &Decl, out: &mut Vec<String>) {
        match d {
            Decl::Class(c) => {
                c.supers.iter().for_each(|s| type_names(&s.ty, out));
                for p in c.primary_constructor.iter().flat_map(|pc| &pc.params) {
                    p.param.ty.iter().for_each(|t| type_names(t, out));
                }
                members(&c.body.members, out);
            }
            Decl::Object(o) => {
                o.supers.iter().for_each(|s| type_names(&s.ty, out));
                members(&o.body.members, out);
            }
            Decl::Function(f) => {
                f.receiver.iter().for_each(|t| type_names(t, out));
                f.params.iter().flat_map(|p| &p.ty).for_each(|t| type_names(t, out));
                f.result.iter().for_each(|t| type_names(t, out));
                if let Some(FunctionBody::Block(b)) = &f.body {
                    for s in &b.stmts {
                        if let StmtKind::Decl(d) = &s.kind {
                            decl_types(d, out);
                        }
                    }
                }
            }
            Decl::Property(p) => p.ty.iter().for_each(|t| type_names(t, out)),
            Decl::TypeAlias(a) => type_names(&a.ty, out),
            Decl::Failed { .. } => {}
        }
    }

    fn members(ms: &[Member], out: &mut Vec<String>) {
        for m in ms {
            if let Member::Decl(d) = m {
                decl_types(d, out);
            }
        }
    }

    fn type_names(t: &Type, out: &mut Vec<String>) {
        match &t.kind {
            TypeKind::Named(segs) => {
                let written = segs.iter().map(|s| s.name.name.as_str()).collect::<Vec<_>>().join(".");
                out.push(match &segs[0].nested {
                    Some(q) => format!("{written}={q}"),
                    None => written,
                });
                for a in segs.iter().flat_map(|s| &s.args) {
                    if let TypeArg::Type { ty, .. } = a {
                        type_names(ty, out);
                    }
                }
            }
            TypeKind::Function(f) => {
                f.params.iter().for_each(|p| type_names(&p.ty, out));
                type_names(&f.result, out);
            }
            TypeKind::Error => {}
        }
    }

    #[test]
    fn a_nested_class_is_its_name_in_its_outer_class() {
        // (an interface's members, a nested class's constructor and members, the class's own function and
        // property: `Catalog.Entry`; outside the class the name as written — an import's, a library's)
        let text = "class Catalog {
            data class Entry(val title: String)
            interface Filter { fun keep(e: Entry): Boolean; val first: Entry? }
            class Shelf(val entries: List<Entry>) { fun top(): Entry = entries[0]; var last: (Entry) -> Unit = {} }
            fun named(e: Entry): String = e.title
            val sample: Entry = Entry(\"a\")
        }
        fun outside(e: Entry): Catalog.Entry = Catalog.Entry(\"b\")";
        let e = "Entry=Catalog.Entry";
        assert_eq!(
            bound(text),
            ["String", e, "Boolean", e, "List", e, e, e, "Unit", e, "String", e, "Entry", "Catalog.Entry"]
        );
    }

    #[test]
    fn the_innermost_class_s_nested_name_first() {
        // (`Rack`'s `Entry` in it and in what it nests, `Catalog`'s in `Catalog`; a path's first segment too)
        let text = "class Catalog {
            data class Entry(val n: Int)
            class Rack {
                data class Entry(val s: String) { class Part }
                fun make(): Entry = Entry(\"x\")
                interface Maker { fun part(): Entry.Part }
            }
            fun first(): Entry = Entry(1)
        }";
        assert_eq!(
            bound(text),
            ["Int", "String", "Entry=Catalog.Rack.Entry", "Entry.Part=Catalog.Rack.Entry", "Entry=Catalog.Entry"]
        );
    }

    #[test]
    fn type_parameters_and_bodies_are_not_nested_names() {
        // (a member's or a class's type parameter of the name hides the nested class; a function body's local
        // declarations are the generator's, in its class's scope: not bound here)
        let text = "class Catalog {
            data class Entry(val n: Int)
            fun <Entry> same(e: Entry): Entry = e
            class Box<Entry>(val e: Entry)
            fun local() { val x: Entry = Entry(1) }
        }";
        assert_eq!(bound(text), ["Int", "Entry", "Entry", "Entry", "Entry"]);
    }

    #[test]
    fn a_supertype_s_nested_classes_are_seen() {
        // (in a subclass the file declares: its supertype's nested class, before its outer class's; the supertype
        // itself read where the class is declared — `Base` its outer's)
        let text = "class Outer {
            class Entry
            abstract class Base { class Entry; abstract fun make(): Entry }
            class Sub : Base() { override fun make(): Entry = TODO() }
        }
        class Top : Outer.Base() { override fun make(): Entry = TODO() }";
        let e = "Entry=Outer.Base.Entry";
        assert_eq!(bound(text), [e, "Base=Outer.Base", e, "Outer.Base", e]);
    }
}
