//! (stage 14 FINAL) Declared types the Rust side needs narrower than Kotlin writes them, settled on the syntax tree
//! before it is translated.
//!
//! A property declared `MutableList<T>` (or `MutableMap<K, V>`) whose value is a snapshot state list (map) —
//! `mutableStateListOf()`, `….toMutableStateList()`, or a call whose lambda gives one (`handle.saveable(…) {
//! mutableStateListOf() }`, `remember { mutableStateMapOf() }`) — is that state list in Kotlin (Compose's
//! `SnapshotStateList<T>` is a `MutableList<T>`: the property holds the one object, which its users change); Rust
//! has no subtype to hold it as, so its declared type becomes `SnapshotStateList<T>` (`SnapshotStateMap<K, V>`), the
//! type arguments as written.

use crate::ast::*;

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
