//! Kotlin's object expressions implementing one interface: `object : NestedScrollConnection { override fun
//! onPreScroll(…) = … }`, the interface the user's (a trait of the text or the module, generic too: `object :
//! Source<Int> { … }`) or the API's (a trait of the index); its `override val`s values it holds, made with it (stage
//! 14 WPA).
//!
//! ```text
//! object : Filter { override fun keep(e: Entry) = e.ok }
//!   →  { struct __KzObject<F0> { m0: F0 }
//!        impl<F0: Fn(Entry) -> bool> Filter for __KzObject<F0> { fn keep(&self, e: Entry) -> bool { (self.m0)(e) } }
//!        let o: Rc<dyn Filter> = Rc::new(__KzObject { m0: { let x = x.clone(); move |e: Entry| -> bool { … } } });
//!        o }
//! ```
//!
//! Each overriding function is a closure kept by the object, capturing clones of the locals it uses (Kotlin's
//! object holds what its functions use); the object's value is the interface's shared trait object, as Kotlin's
//! references to it are. The interface's other functions keep their defaults (a trait's provided methods).
//!
//! (stage 16) An object's state — its own properties, its `init` blocks, its stored overrides that aren't a value
//! it holds (`override var count = start`, delegated, `lateinit`) — is a block of locals before it, made in the
//! members' order (an `init` block in `run { … }`, the object's own functions declared before the first one calling
//! them), its closures sharing them (a `var` they assign a `kt::Ref`, the function's captured `var`s alike: Kotlin's
//! one object); an override computed by accessors (written, or reading and writing such a local) closures of the
//! object; a suspending function of the user's interface a closure giving the boxed future (`kt::KtFuture`); a
//! composable one a composable closure. One with a generic function (Rust's closures can't be generic) is a local
//! class (`class::find_locals`), given the function's parameters and typed `val`s it uses by its constructor. An
//! object expression of a sealed type, or of a final class, is Kotlin's error.

use super::Gen;
use super::names::{ident, snake};
use super::resolve::*;
use super::types::TypePos;
use crate::ast::*;
use crate::pos::Loc;
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

/// A function of the interface: its Rust name, its parameters' and result's Rust types.
struct Signature {
    rust: String,
    params: Vec<TokenStream>,
    ret: Option<TokenStream>,
    /// (WPA-rest) The trait it is of (an API interface's supertrait's: `OverlayScene`'s `Scene`); empty: the
    /// interface's own.
    via: String,
}

/// The API traits an API interface's object implements: itself and its supertraits the index has methods of
/// (`OverlayScene` → `Scene`), nearest first.
pub(crate) fn api_chain(iface: &str) -> Vec<&str> {
    crate::index::deref_chain(iface)
        .into_iter()
        // ((stage 16 K4) kt's traits every value has — `KtObject` a supertrait of `NavKey` —: not the class's to
        // implement)
        .filter(|t| !matches!(*t, "KtObject" | "KtClassOf"))
        .filter(|t| {
            *t == iface
                || crate::index::ITEMS
                    .iter()
                    .any(|i| i.via == *t && i.owner.is_empty() && i.kind == crate::index::Kind::Method)
        })
        .collect()
}

/// (stage 14 M3NODE) A trait's methods asking for the object as another trait it is (`Indication.as_node_factory(&self)
/// -> Option<&dyn IndicationNodeFactory>`, `ModifierNode.as_draw(&mut self) -> Option<&mut dyn DrawModifierNode>`:
/// Kotlin's `is IndicationNodeFactory` of the object), for those of `implemented` (the API traits the object is):
/// each given the object.
pub(crate) fn self_accessors(
    tr: &str,
    implemented: &[&str],
    paths: &super::OutsidePaths,
    span: Span,
) -> Vec<TokenStream> {
    let mut out = Vec::new();
    for i in crate::index::ITEMS
        .iter()
        .filter(|i| i.via == tr && i.owner.is_empty() && i.kind == crate::index::Kind::Method && i.params.is_empty())
    {
        let (mutable, rest) = match i.ret.trim().strip_prefix("Option<") {
            Some(r) => match r.trim_start().strip_prefix("&mut dyn ") {
                Some(r) => (true, r),
                None => match r.trim_start().strip_prefix("&dyn ") {
                    Some(r) => (false, r),
                    None => continue,
                },
            },
            None => continue,
        };
        let path = rest.trim_end().trim_end_matches('>').trim();
        let name = path.rsplit("::").next().unwrap_or(path);
        if path.contains('<') || !implemented.contains(&name) {
            continue;
        }
        let want = if mutable { crate::index::Receiver::RefMut } else { crate::index::Receiver::Ref };
        if i.receiver != want {
            continue;
        }
        let m = ident(i.rust, span);
        // ((stage 20) a trait the prelude doesn't have by its path: `DrawModifierNode`)
        let t = paths.path(name, span).unwrap_or_else(|| {
            let t = ident(name, span);
            quote!(#t)
        });
        out.push(if mutable {
            quote_spanned!(span=> fn #m(&mut self) -> ::core::option::Option<&mut dyn #t> { ::core::option::Option::Some(self) })
        } else {
            quote_spanned!(span=> fn #m(&self) -> ::core::option::Option<&dyn #t> { ::core::option::Option::Some(self) })
        });
    }
    out
}

/// (stage 14 M3NODE) The API's comparing supertraits every `PartialEq` type has by a blanket impl (an object's
/// equality its own `PartialEq`): never implemented by a class.
pub(crate) fn blanket_supertrait(tr: &str) -> bool {
    matches!(tr, "DynEq" | "ShapeEq" | "IndicationEq")
}

impl Gen<'_, '_> {
    /// The interface an object expression implements: its Rust name, whether it is the user's.
    fn object_interface(&self, supers: &[SuperType]) -> Option<(String, bool)> {
        let [s] = supers else { return None };
        if s.constructor_args.is_some() || s.delegate.is_some() {
            return None;
        }
        let name = s.ty.simple_name()?;
        if let Some(c) = self.user_class(&name) {
            return (c.shape == super::class::Shape::Interface && c.inherit != super::hierarchy::Inherit::Sealed)
                .then(|| (c.rust.clone(), true));
        }
        // (a nested interface Rust names otherwise: `ViewModelProvider.Factory`)
        let last = crate::index::rust_type(&name).unwrap_or_else(|| super::last_segment(&name)).to_string();
        let is_trait = crate::index::ITEMS
            .iter()
            .any(|i| i.via == last && i.owner.is_empty() && i.kind == crate::index::Kind::Method);
        is_trait.then_some((last, false))
    }

    /// An object expression's type: the interface's shared object (one made a local class, `find_locals`: the
    /// class).
    pub(crate) fn object_expr_ty(&self, supers: &[SuperType], loc: Loc) -> Ty {
        if let Some(rust) = self.local_object(loc) {
            return Ty::named(&rust);
        }
        match self.object_interface(supers) {
            Some((t, _)) => {
                let ptr = trait_object(&t).unwrap_or("Rc");
                let args: Vec<Ty> = Self::object_type_args(supers).iter().map(|a| self.ty_of(a)).collect();
                Ty::Named(ptr.to_string(), vec![Ty::Named(t, args)])
            }
            // ((WPA-rest) one of a base of the second kind: the base's struct)
            None if let [s] = supers
                && let Some(super::hierarchy::SuperKind::Base(b)) =
                    s.ty.simple_name().and_then(|n| self.super_kind(&n))
                && !b.value.is_empty() =>
            {
                self.callbacks_value_ty(b, &Self::object_type_args(supers))
            }
            // (one extending a class: the class's shared object)
            None => match self.object_class_trait(supers) {
                Some((t, args)) => {
                    let ptr = trait_object(&t).unwrap_or("Rc");
                    let args: Vec<Ty> = args.iter().map(|a| self.ty_of(a)).collect();
                    Ty::Named(ptr.to_string(), vec![Ty::Named(t, args)])
                }
                None => Ty::Unknown,
            },
        }
    }

    /// The interface's function a member overrides: its signature (the user's interface's from its declaration, the
    /// API's from the index).
    fn interface_fn(&mut self, iface: &str, user: bool, f: &Function, span: Span) -> Option<Signature> {
        if user {
            let decl = self.classes.decls.iter().find(|d| d.info.rust == iface).cloned()?;
            let super::class::ClassAst::Class(c) = &decl.ast else { return None };
            // ((stage 14 WPB) of the interface's overloads of the name, the one of the same parameters' types)
            let same = |g: &Function| {
                g.name.name == f.name.name
                    && super::overloads::mangled("", &g.params) == super::overloads::mangled("", &f.params)
            };
            let m = c
                .body
                .members
                .iter()
                .find_map(|m| match m {
                    Member::Decl(Decl::Function(g)) if same(g) => Some(g.clone()),
                    _ => None,
                })
                .or_else(|| {
                    c.body.members.iter().find_map(|m| match m {
                        Member::Decl(Decl::Function(g))
                            if g.name.name == f.name.name && g.params.len() == f.params.len() =>
                        {
                            Some(g.clone())
                        }
                        _ => None,
                    })
                })?;
            let rust = self.member_fn_rust(&decl.info.rust, &m);
            // (a generic interface's type parameters: the expression's arguments)
            let binds: std::collections::HashMap<String, Type> =
                decl.info.type_params.iter().cloned().zip(self.classes.object_args.clone()).collect();
            let mut params = Vec::new();
            for p in &m.params {
                params.push(self.rust_type(&super::class::substitute(p.ty.as_ref()?, &binds), TypePos::Value));
            }
            let ret = m
                .result
                .as_ref()
                .map(|t| super::class::substitute(t, &binds))
                .filter(|t| self.ty_of(t) != Ty::Unit)
                .map(|t| self.rust_type(&t, TypePos::Value));
            return Some(Signature { rust, params, ret, via: String::new() });
        }
        let chain = api_chain(iface);
        let item = crate::index::lookup(&f.name.name).iter().find(|i| {
            chain.contains(&i.via) && i.kind == crate::index::Kind::Method && i.params.len() == f.params.len()
        })?;
        let parse = |t: &str| -> TokenStream {
            let ts: TokenStream = t.parse().unwrap_or_else(|_| quote!(_));
            super::respan(ts, span)
        };
        let _ = parse;
        // (the trait's type parameters the expression's arguments)
        let targs: Vec<TokenStream> =
            self.classes.object_args.clone().iter().map(|t| self.rust_type(t, TypePos::Value)).collect();
        let binds: std::collections::HashMap<String, TokenStream> =
            crate::index::generics(item.via).unwrap_or_default().iter().map(|p| p.to_string()).zip(targs).collect();
        let params = item.params.iter().map(|p| self.api_substituted(p.ty, &binds, span)).collect();
        let ret = (item.ret.trim() != "()").then(|| self.api_substituted(item.ret, &binds, span));
        Some(Signature { rust: item.rust.to_string(), params, ret, via: item.via.to_string() })
    }

    /// (stage 14 FINAL-T) An object expression with members of its own (not overrides: `lateinit var sheetState`,
    /// `var n = start`, `fun bump()`) that isn't a local class (it uses the function's locals, `class::find_locals`):
    /// its own members the locals of a block around it, declared in their order before it, its overrides' closures
    /// sharing them (a `var` they assign a `kt::Ref`, a `lateinit var` a `kt::KtLateinit`: Kotlin's one object's
    /// state). What isn't seen through the object's value (its supertype's) is the object's alone, as these are.
    pub(crate) fn object_expr_value(&mut self, supers: &[SuperType], body: &ClassBody, loc: Loc) -> TokenStream {
        if self.local_object(loc).is_some() {
            return self.object_expr(supers, body, loc);
        }
        let own = |m: &Member| match m {
            Member::Decl(Decl::Property(p)) => !super::hierarchy::is_override(&p.modifiers),
            Member::Decl(Decl::Function(f)) => !super::hierarchy::is_override(&f.modifiers),
            _ => false,
        };
        // (an override another member calls, `parseValue(it)` in `get`: Kotlin's `this.parseValue(it)`, the object's
        // own function — a local function the override and its callers call)
        let overrides: Vec<&Function> = body
            .members
            .iter()
            .filter_map(|m| match m {
                Member::Decl(Decl::Function(f))
                    if super::hierarchy::is_override(&f.modifiers)
                        && f.type_params.is_empty()
                        && f.receiver.is_none()
                        && !f.is_kompozable() =>
                {
                    Some(&**f)
                }
                _ => None,
            })
            .collect();
        let calls_of = |m: &Member| -> Vec<String> {
            let mut out = Vec::new();
            let mut see = |e: &Expr| {
                if let ExprKind::Call { callee, .. } = &e.kind
                    && let ExprKind::Name(n) = &callee.kind
                {
                    out.push(n.name.clone());
                }
            };
            match m {
                Member::Decl(Decl::Function(f)) => super::generics::walk_body(f.body.as_ref(), &mut see),
                Member::Decl(Decl::Property(p)) => {
                    if let PropertyInit::Value(v) = &p.init {
                        super::generics::walk_body(Some(&FunctionBody::Expr(v.clone())), &mut see);
                    }
                }
                _ => {}
            }
            out
        };
        let called: Vec<String> = overrides
            .iter()
            .filter(|f| {
                body.members.iter().any(|m| {
                    !matches!(m, Member::Decl(Decl::Function(g)) if std::ptr::eq(&**g, **f))
                        && calls_of(m).contains(&f.name.name)
                })
            })
            .map(|f| f.name.name.clone())
            .collect();
        // ((stage 16) its `init` blocks and its stored overrides that aren't a value it holds — a `var`, a delegated
        // or `lateinit` one —: the object's state, made in their order with its own properties)
        // ((stage 17 K11) a value override its functions read, `override val name = "anon"` of `fun name() = "named "
        // + name`: the object's state too, which their closures share — they can't read the object's field)
        let mut read: Vec<String> = Vec::new();
        for m in &body.members {
            let mut see = |e: &Expr| {
                if let ExprKind::Name(n) = &e.kind {
                    read.push(n.name.clone());
                }
            };
            match m {
                Member::Decl(Decl::Function(f)) => super::generics::walk_body(f.body.as_ref(), &mut see),
                Member::Decl(Decl::Property(p)) => {
                    for a in p.getter.iter().chain(p.setter.iter()) {
                        super::generics::walk_body(a.body.as_ref(), &mut see);
                    }
                }
                _ => {}
            }
        }
        let stateful = |m: &Member| match m {
            Member::Init(_) => true,
            Member::Decl(Decl::Property(p)) => {
                super::hierarchy::is_override(&p.modifiers)
                    && stored_override(p)
                    && (!value_override(p) || matches!(&p.binding, Binding::Name(n) if read.contains(&n.name)))
            }
            _ => false,
        };
        let has_state = body.members.iter().any(stateful);
        if !body.members.iter().any(own) && called.is_empty() && !has_state {
            return self.object_expr(supers, body, loc);
        }
        let span = self.span(loc);
        let mut props = Vec::new();
        let mut funs: Vec<Function> = Vec::new();
        let mut members = Vec::new();
        // (where the first `init` block calling the object's own functions is: they are declared before it)
        let mut fns_at: Option<usize> = None;
        for m in &body.members {
            match m {
                Member::Decl(Decl::Property(_)) if own(m) => {
                    if let Member::Decl(d) = m {
                        props.push(Stmt { kind: StmtKind::Decl(d.clone()), loc: d.loc() });
                    }
                }
                // ((stage 16) an `init` block: run where it is among the properties' initializers)
                Member::Init(b) => {
                    let own_fns: Vec<&str> = body
                        .members
                        .iter()
                        .filter_map(|m| match m {
                            Member::Decl(Decl::Function(f)) => Some(f.name.name.as_str()),
                            _ => None,
                        })
                        .collect();
                    let mut calls = false;
                    super::generics::walk_block(b, &mut |e| {
                        if let ExprKind::Call { callee, .. } = &e.kind
                            && let ExprKind::Name(n) = &callee.kind
                        {
                            calls |= own_fns.contains(&n.name.as_str());
                        }
                    });
                    if calls && fns_at.is_none() {
                        fns_at = Some(props.len());
                    }
                    props.push(Stmt { kind: StmtKind::Expr(run_block(b)), loc: b.loc });
                }
                // ((stage 16) a stored override (in an object with state, or one holding no plain value): a local
                // of its name made in its place, the override its accessors reading and writing it)
                Member::Decl(Decl::Property(p))
                    if super::hierarchy::is_override(&p.modifiers)
                        && stored_override(p)
                        && (has_state || !value_override(p)) =>
                {
                    let Binding::Name(n) = &p.binding else { continue };
                    let mut local = (**p).clone();
                    local.modifiers.list.retain(|x| x.kind != ModifierKind::Override);
                    // (the type the overridden property has, where the override doesn't write one)
                    if local.ty.is_none() && local.is_delegated() {
                        self.error(n.loc, format!("write `{}`'s type (a delegated override)", n.name));
                    }
                    props.push(Stmt { kind: StmtKind::Decl(Decl::Property(Box::new(local))), loc: p.loc });
                    members.push(Member::Decl(Decl::Property(Box::new(local_accessors(p, n)))));
                }
                Member::Decl(Decl::Function(f)) if own(m) => funs.push((**f).clone()),
                Member::Decl(Decl::Function(f)) if called.contains(&f.name.name) => {
                    // (the override: a call of the local function of its body)
                    let mut local = (**f).clone();
                    local.modifiers.list.retain(|x| x.kind != ModifierKind::Override);
                    funs.push(local);
                    let mut over = (**f).clone();
                    let call = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(Expr { kind: ExprKind::Name(f.name.clone()), loc: f.name.loc }),
                            type_args: Vec::new(),
                            args: f
                                .params
                                .iter()
                                .map(|p| Arg {
                                    name: None,
                                    spread: false,
                                    value: Expr { kind: ExprKind::Name(p.name.clone()), loc: p.name.loc },
                                    loc: p.name.loc,
                                })
                                .collect(),
                            trailing_lambda: None,
                        },
                        loc: f.loc,
                    };
                    over.body = Some(FunctionBody::Expr(call));
                    members.push(Member::Decl(Decl::Function(Box::new(over))));
                }
                m => members.push(m.clone()),
            }
        }
        // (the functions in the order they call each other: a callee before its callers)
        let names: Vec<String> = funs.iter().map(|f| f.name.name.clone()).collect();
        let mut ordered: Vec<Function> = Vec::new();
        let mut left = funs;
        while !left.is_empty() {
            let at = left
                .iter()
                .position(|f| {
                    let m = Member::Decl(Decl::Function(Box::new(f.clone())));
                    calls_of(&m).iter().all(|c| *c == f.name.name || !left.iter().any(|g| g.name.name == *c))
                })
                .unwrap_or(0);
            ordered.push(left.remove(at));
        }
        let _ = names;
        let mut stmts = props;
        let fns: Vec<Stmt> = ordered
            .into_iter()
            .map(|f| {
                let loc = f.loc;
                Stmt { kind: StmtKind::Decl(Decl::Function(Box::new(f))), loc }
            })
            .collect();
        // ((stage 16) before the first `init` block calling them; else after the properties)
        let at = fns_at.unwrap_or(stmts.len());
        stmts.splice(at..at, fns);
        let rest = ClassBody { members, loc: body.loc };
        self.push_scope();
        let lets = self.stmts(&stmts, super::stmt::Tail::Unit);
        let object = self.object_expr(supers, &rest, loc);
        self.pop_scope();
        quote_spanned!(span=> { #lets #object })
    }

    /// `object : I { … }` (see the module's doc).
    pub(crate) fn object_expr(&mut self, supers: &[SuperType], body: &ClassBody, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        // ((stage 14 WPD) one with members of its own: its local class's object, `find_locals`)
        if let Some(rust) = self.local_object(loc) {
            let class = proc_macro2::Ident::new(&rust, span);
            // ((stage 16 K3) what it uses of the locals around it, given where it is made: `class::captures`)
            self.record_object_captures(&rust, supers, body, loc);
            // ((stage 16 K6) of the type parameters it lifted from its function: an object of those)
            let made = match self.user_class_rust(&rust).filter(|c| !c.lifted.is_empty()).cloned() {
                Some(c) => {
                    let args = super::types::lifted_args(&c, Vec::new(), span);
                    quote_spanned!(span=> { let __kz_made: #class<#(#args),*> = #class(); __kz_made })
                }
                None => quote_spanned!(span=> #class()),
            };
            return match self.capturing_lets(&rust, loc) {
                Some(lets) => quote_spanned!(span=> { #lets #made }),
                None => made,
            };
        }
        let Some((iface, user)) = self.object_interface(supers) else {
            return self.object_expr_class(supers, body, loc);
        };
        let saved_args = std::mem::replace(&mut self.classes.object_args, Self::object_type_args(supers));
        // ((stage 14 WPD) an interface the API shares between threads, `Arc<dyn Shape>`: its functions too)
        let arc = trait_object(&iface) == Some("Arc");
        let threads = if arc { quote!(+ ::core::marker::Send + ::core::marker::Sync) } else { quote!() };
        let targs: Vec<TokenStream> =
            self.classes.object_args.clone().iter().map(|t| self.rust_type(t, TypePos::Value)).collect();
        let mut fields = Vec::new();
        let mut generics = Vec::new();
        let mut bounds = Vec::new();
        let mut methods = Vec::new();
        let mut values = Vec::new();
        for m in &body.members {
            let f = match m {
                Member::Decl(Decl::Function(f)) => f,
                // (an `override val`: its value made with the object, held by it)
                Member::Decl(Decl::Property(p)) if !p.is_var() && matches!(p.init, PropertyInit::Value(_)) => {
                    let (Binding::Name(n), PropertyInit::Value(init)) = (&p.binding, &p.init) else { continue };
                    let pspan = self.span(p.loc);
                    let k = fields.len();
                    let field = format_ident!("p{k}", span = pspan);
                    let rust = self.name_ident(&snake(&n.name), n.loc);
                    // ((WPA-rest) a property the API has as a method giving nothing, `override val content:
                    // @Composable () -> Unit = { … }` of a `Scene`: the lambda kept, the method calling it)
                    let via = if user { String::new() } else { self.object_property_via(&iface, &n.name) };
                    if !user
                        && let ExprKind::Lambda(l) = &init.kind
                        && self.object_property_ty(&iface, user, &n.name, pspan).is_some_and(|t| t.to_string() == "()")
                    {
                        // (its body a function's of no parameters, composable as its declared type says)
                        let f = Function {
                            annotations: p.ty.as_ref().map(|t| t.annotations.clone()).unwrap_or_default(),
                            modifiers: Modifiers::default(),
                            type_params: Vec::new(),
                            receiver: None,
                            name: n.clone(),
                            params: Vec::new(),
                            result: None,
                            constraints: Vec::new(),
                            body: Some(FunctionBody::Block(l.body.clone())),
                            loc: l.loc,
                        };
                        let closure = self.object_fn_closure_with(&f, &[], None, &[], None);
                        fields.push(quote_spanned!(pspan=> #field: ::std::rc::Rc<dyn ::core::ops::Fn()>));
                        methods.push((via, quote_spanned!(pspan=> fn #rust(&self) { (self.#field)() })));
                        values.push(quote_spanned!(pspan=> #field: ::std::rc::Rc::new(#closure)));
                        continue;
                    }
                    let ty = match &p.ty {
                        Some(t) => Some(self.rust_type(t, TypePos::Value)),
                        None => self.object_property_ty(&iface, user, &n.name, pspan),
                    };
                    let Some(ty) = ty else {
                        self.error(n.loc, format!("`{}` overrides no property of `{iface}`", n.name));
                        continue;
                    };
                    let v = self.value_want(init, super::expr::Want { str_ok: false, ..Default::default() });
                    // ((stage 16 K3) a view of a collection where the API's property holds a value: its elements)
                    let (from, to) = (self.peek_ty(init), Ty::from_rust(&ty.to_string()));
                    let v = if self.collection_coerces(&from, &to) {
                        self.collection_coerce(v, &from, &to, pspan).unwrap_or_else(|v| v)
                    } else {
                        v
                    };
                    fields.push(quote_spanned!(pspan=> #field: #ty));
                    methods.push((
                        via,
                        quote_spanned!(pspan=> fn #rust(&self) -> #ty { ::core::clone::Clone::clone(&self.#field) }),
                    ));
                    values.push(quote_spanned!(pspan=> #field: #v));
                    continue;
                }
                // ((stage 16) an override computed by its accessors — `override val size get() = items.size`, and a
                // stored one the object's state made a local of, `object_expr_value`, its accessors reading and
                // writing it —: closures of the object, as its functions are)
                Member::Decl(Decl::Property(p)) if p.getter.as_ref().is_some_and(|g| g.body.is_some()) => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let pspan = self.span(p.loc);
                    let ty = match &p.ty {
                        Some(t) => Some(self.rust_type(t, TypePos::Value)),
                        None => self.object_property_ty(&iface, user, &n.name, pspan),
                    };
                    let Some(ty) = ty else {
                        self.error(n.loc, format!("`{}` overrides no property of `{iface}`", n.name));
                        continue;
                    };
                    let via = if user { String::new() } else { self.object_property_via(&iface, &n.name) };
                    let rust = snake(&n.name);
                    // (a setter where the interface's property has one: a `val` overridden by a `var` is read only
                    // through the interface)
                    let settable = self.object_property_settable(&iface, user, &n.name);
                    for (k, (f, param)) in accessor_functions(p, n).into_iter().enumerate() {
                        if param.is_some() && !settable {
                            continue;
                        }
                        let fspan = self.span(f.loc);
                        let field = format_ident!("m{}", fields.len(), span = fspan);
                        let g = format_ident!("F{}", fields.len(), span = fspan);
                        let (ps, names, ret, m) = match &param {
                            None => (Vec::new(), Vec::new(), Some(ty.clone()), ident(&rust, fspan)),
                            Some(v) => (
                                vec![ty.clone()],
                                vec![self.name_ident(&snake(&v.name.name), v.name.loc)],
                                None,
                                format_ident!("set_{}", rust.trim_start_matches("r#"), span = fspan),
                            ),
                        };
                        let r = ret.as_ref().map(|r| quote_spanned!(fspan=> -> #r));
                        fields.push(quote_spanned!(fspan=> #field: #g));
                        generics.push(quote!(#g));
                        bounds.push(quote_spanned!(fspan=> #g: ::core::ops::Fn(#(#ps),*) #r #threads + 'static));
                        methods.push((
                            via.clone(),
                            quote_spanned!(fspan=> fn #m(&self, #(#names: #ps),*) #r { (self.#field)(#(#names),*) }),
                        ));
                        let closure = self.object_fn_closure_with(&f, &ps, ret.as_ref(), &names, None);
                        values.push(quote_spanned!(fspan=> #field: #closure));
                        let _ = k;
                    }
                    continue;
                }
                // (its diagnostics are given)
                Member::Decl(Decl::Failed { .. }) => continue,
                Member::Decl(Decl::Property(p)) => {
                    // (a stored `var`, a delegated or `lateinit` one: the state `object_expr_value` makes locals)
                    self.error(
                        p.loc,
                        "this property of an object expression is the object's state: written so it is one",
                    );
                    continue;
                }
                Member::Decl(d) => {
                    self.error(d.loc(), object_declaration_error(d));
                    continue;
                }
                // (run where the object is made: `object_expr_value` writes its state and `init` blocks first)
                Member::Init(_) => continue,
                Member::Constructor(c) => {
                    self.error(c.loc, "an object has no constructors");
                    continue;
                }
            };
            let fspan = self.span(f.loc);
            // ((WPA-rest) a generic override of the API's method that isn't (`ViewModelProvider.Factory`'s `fun <T :
            // ViewModel> create(modelClass: KClass<T>, …): T`): its type parameters their bounds, `x as T` the value)
            // ((stage 16) a user's interface's generic function: the object a local class, `find_locals`, which
            // gets here no more)
            let erased;
            let f = if !f.type_params.is_empty() {
                if user {
                    self.error(f.loc, generic_override_error(f));
                    continue;
                }
                erased = erase_type_params(f);
                &erased
            } else {
                f
            };
            let Some(mut sig) = self.interface_fn(&iface, user, f, fspan) else {
                self.error(f.name.loc, format!("`{}` overrides no function of `{iface}`", f.name.name));
                continue;
            };
            // ((stage 16) a user's interface's suspending function: its trait's method gives the boxed future
            // (`kt::KtFuture`), the closure one that borrows nothing)
            let mut method_ret = None;
            if f.is_suspend() && user {
                let kt = self.kt(fspan);
                let out = sig.ret.clone().unwrap_or_else(|| quote_spanned!(fspan=> ()));
                method_ret = Some(quote_spanned!(fspan=> #kt::KtFuture<'_, #out>));
                sig.ret = Some(quote_spanned!(fspan=> #kt::KtFuture<'static, #out>));
            }
            // ((WPA-rest) a suspending one: of a method giving a boxed future (`OverlayScene.onRemove`))
            if f.is_suspend() && sig.ret.as_ref().is_none_or(|r| future_output(&r.to_string()).is_none()) {
                self.error(
                    f.loc,
                    format!(
                        "`{}` is `suspend` and the function it overrides isn't (Kotlin's rule: an override is suspending as its function is)",
                        f.name.name
                    ),
                );
                continue;
            }
            let k = methods.len();
            let field = format_ident!("m{k}", span = fspan);
            let g = format_ident!("F{k}", span = fspan);
            let ps = &sig.params;
            let ret = sig.ret.as_ref().map(|r| quote_spanned!(fspan=> -> #r));
            let method_ret = method_ret.map(|r| quote_spanned!(fspan=> -> #r)).or_else(|| ret.clone());
            let names: Vec<proc_macro2::Ident> =
                f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
            let rust = ident(&sig.rust, fspan);
            fields.push(quote_spanned!(fspan=> #field: #g));
            generics.push(quote!(#g));
            bounds.push(quote_spanned!(fspan=> #g: ::core::ops::Fn(#(#ps),*) #ret #threads + 'static));
            methods.push((
                sig.via.clone(),
                quote_spanned! {fspan=>
                    fn #rust(&self, #(#names: #ps),*) #method_ret { (self.#field)(#(#names),*) }
                },
            ));
            let closure = self.object_fn_closure(f, &sig, &names);
            values.push(quote_spanned!(fspan=> #field: #closure));
        }
        self.classes.object_args = saved_args;
        // ((stage 16 K6) in a generic function: its type parameters the struct's too, which its types and closures
        // name (an item can't use its function's, E0401), held by a marker)
        if !self.outer_generics.is_empty() {
            let names: Vec<proc_macro2::Ident> =
                self.outer_generics.iter().map(|(n, _)| proc_macro2::Ident::new(n, span)).collect();
            let outer: Vec<TokenStream> = self.outer_generics.iter().map(|(_, b)| b.clone()).collect();
            fields.push(quote_spanned!(span=> __kz_types: ::core::marker::PhantomData<fn() -> (#(#names,)*)>));
            // (named: an object using none of them still is of the function's)
            values.push(quote_spanned!(span=> __kz_types: ::core::marker::PhantomData::<fn() -> (#(#names,)*)>));
            generics.splice(0..0, names.iter().map(|n| quote!(#n)));
            bounds.splice(0..0, outer);
        }
        // ((stage 20) an API interface the prelude doesn't bring into scope by its path: `LazyLayoutItemProvider`)
        let ti = (!user).then(|| self.outside_trait(&iface, span)).flatten().unwrap_or_else(|| {
            let i = proc_macro2::Ident::new(&iface, span);
            quote!(#i)
        });
        let t = if targs.is_empty() { quote_spanned!(span=> #ti) } else { quote_spanned!(span=> #ti<#(#targs),*>) };
        let ptr = if arc { quote_spanned!(span=> ::std::sync::Arc) } else { quote_spanned!(span=> ::std::rc::Rc) };
        // ((WPA-rest) an API interface's supertraits the index has methods of (`OverlayScene` → `Scene`): each
        // implemented, what the object overrides of it; one asking for the object as the interface
        // (`as_overlay_scene(self: Rc<Self>)`) given it)
        let mut impls = TokenStream::new();
        let own: Vec<TokenStream> =
            methods.iter().filter(|(v, _)| v.is_empty() || *v == iface).map(|(_, m)| m.clone()).collect();
        let chain: Vec<&str> = if user { vec![iface.as_str()] } else { api_chain(&iface) };
        let as_self = format!("as_{}", super::hierarchy::type_snake(&iface));
        for tr in chain.iter().skip(1) {
            let mut its: Vec<TokenStream> = methods.iter().filter(|(v, _)| v == tr).map(|(_, m)| m.clone()).collect();
            if let Some(item) = crate::index::ITEMS
                .iter()
                .find(|i| i.via == *tr && i.rust == as_self && i.receiver == crate::index::Receiver::Value)
            {
                let m = ident(item.rust, span);
                let binds: std::collections::HashMap<String, TokenStream> = crate::index::generics(tr)
                    .unwrap_or_default()
                    .iter()
                    .map(|p| p.to_string())
                    .zip(targs.iter().cloned())
                    .collect();
                let r = self.api_substituted(item.ret, &binds, span);
                its.push(quote_spanned! {span=>
                    fn #m(self: ::std::rc::Rc<Self>) -> #r { ::core::option::Option::Some(self) }
                });
            }
            // (the comparing supertraits every `PartialEq` type has by a blanket impl: the object's, below)
            if blanket_supertrait(tr) {
                continue;
            }
            its.extend(self_accessors(tr, &chain, &self.outside_paths(), span));
            let n = crate::index::generics(tr).map_or(0, |g| g.len());
            let ta: Vec<&TokenStream> = targs.iter().take(n).collect();
            // ((stage 20) a trait the prelude doesn't bring into scope by its path: `LazyLayoutItemProvider`)
            let tri = self.outside_trait(tr, span).unwrap_or_else(|| {
                let i = proc_macro2::Ident::new(tr, span);
                quote!(#i)
            });
            let trt = if ta.is_empty() { quote_spanned!(span=> #tri) } else { quote_spanned!(span=> #tri<#(#ta),*>) };
            impls.extend(quote_spanned!(span=> impl<#(#bounds),*> #trt for __KzObject<#(#generics),*> { #(#its)* }));
        }
        // (Kotlin's `Any` members an API interface may ask for — a `Scene`'s (`DynEq`, `Debug`), a `Shape`'s —: equal as
        // the same object only, shown as an object)
        impls.extend(quote_spanned! {span=>
            impl<#(#generics),*> ::core::cmp::PartialEq for __KzObject<#(#generics),*> {
                fn eq(&self, other: &Self) -> bool { ::core::ptr::eq(self, other) }
            }
            impl<#(#generics),*> ::core::fmt::Debug for __KzObject<#(#generics),*> {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    ::core::write!(f, "<object>@{:p}", self)
                }
            }
        });
        let o = self.fresh("object", span);
        quote_spanned! {span=>
            {
                #[allow(non_camel_case_types)]
                struct __KzObject<#(#generics),*> { #(#fields),* }
                impl<#(#bounds),*> #t for __KzObject<#(#generics),*> { #(#own)* }
                #impls
                let #o: #ptr<dyn #t> = #ptr::new(__KzObject { #(#values),* });
                #o
            }
        }
    }

    /// The API trait of an interface's chain whose property (a method taking nothing) `name` is.
    fn object_property_via(&self, iface: &str, name: &str) -> String {
        let chain = api_chain(iface);
        crate::index::lookup(name)
            .iter()
            .find(|i| chain.contains(&i.via) && i.kind == crate::index::Kind::Method && i.params.is_empty())
            .map(|i| i.via.to_string())
            .unwrap_or_default()
    }

    /// The type arguments of an object expression's supertype (`Source<Int>`'s).
    fn object_type_args(supers: &[SuperType]) -> Vec<Type> {
        let [s] = supers else { return Vec::new() };
        match &s.ty.kind {
            TypeKind::Named(segs) => segs
                .last()
                .map(|seg| {
                    seg.args
                        .iter()
                        .filter_map(|a| match a {
                            TypeArg::Type { ty, .. } => Some(ty.clone()),
                            TypeArg::Star(_) => None,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The type of an interface's property an object expression's `override val` gives (the user's interface's
    /// declaration, the API's index).
    fn object_property_ty(&mut self, iface: &str, user: bool, name: &str, span: Span) -> Option<TokenStream> {
        if user {
            let decl = self.classes.decls.iter().find(|d| d.info.rust == iface).cloned()?;
            let super::class::ClassAst::Class(c) = &decl.ast else { return None };
            let binds: std::collections::HashMap<String, Type> =
                decl.info.type_params.iter().cloned().zip(self.classes.object_args.clone()).collect();
            let t = c.body.members.iter().find_map(|m| match m {
                Member::Decl(Decl::Property(p)) if matches!(&p.binding, Binding::Name(n) if n.name == name) => {
                    p.ty.clone()
                }
                _ => None,
            })?;
            return Some(self.rust_type(&super::class::substitute(&t, &binds), TypePos::Value));
        }
        let chain = api_chain(iface);
        let item = crate::index::lookup(name)
            .iter()
            .find(|i| chain.contains(&i.via) && i.kind == crate::index::Kind::Method && i.params.is_empty())?;
        let targs: Vec<TokenStream> =
            self.classes.object_args.clone().iter().map(|t| self.rust_type(t, TypePos::Value)).collect();
        let binds: std::collections::HashMap<String, TokenStream> =
            crate::index::generics(item.via).unwrap_or_default().iter().map(|p| p.to_string()).zip(targs).collect();
        Some(self.api_substituted(item.ret, &binds, span))
    }

    /// (stage 16) Whether an interface's property has a setter (a user's `var`; the API's `set_x` method).
    fn object_property_settable(&self, iface: &str, user: bool, name: &str) -> bool {
        if user {
            let Some(decl) = self.classes.decls.iter().find(|d| d.info.rust == iface) else { return false };
            let super::class::ClassAst::Class(c) = &decl.ast else { return false };
            return c.body.members.iter().any(|m| {
                matches!(m, Member::Decl(Decl::Property(p))
                    if p.is_var() && matches!(&p.binding, Binding::Name(n) if n.name == name))
            });
        }
        let chain = api_chain(iface);
        let setter = format!("set_{}", snake(name));
        crate::index::ITEMS
            .iter()
            .any(|i| chain.contains(&i.via) && i.rust == setter && i.kind == crate::index::Kind::Method)
    }

    /// An overriding function as the closure the object keeps: a function's body in a closure taking its
    /// parameters, the outer locals it uses cloned into it.
    fn object_fn_closure(&mut self, f: &Function, sig: &Signature, names: &[proc_macro2::Ident]) -> TokenStream {
        self.object_fn_closure_with(f, &sig.params, sig.ret.as_ref(), names, None)
    }

    /// An overriding function as a closure (see [`object_fn_closure`](Self::object_fn_closure)); `receiver`: it takes
    /// the object first (`__kz_this: &Ty`), the implicit receiver of its body, a value of the trait (its Rust name).
    pub(crate) fn object_fn_closure_with(
        &mut self,
        f: &Function,
        params: &[TokenStream],
        ret: Option<&TokenStream>,
        names: &[proc_macro2::Ident],
        receiver: Option<(&TokenStream, &str)>,
    ) -> TokenStream {
        let sig = Signature { rust: String::new(), params: params.to_vec(), ret: ret.cloned(), via: String::new() };
        let span = self.span(f.loc);
        // ((WPA-rest) a suspending one: its body a coroutine, the boxed future the closure gives — `KtFuture`, or
        // the API's `Pin<Box<dyn Future<Output = R>>>` —, its value its output)
        let suspend = f.is_suspend();
        let output = sig.ret.as_ref().and_then(|r| future_output(&r.to_string()));
        // (a function of its own inside the expression: its scope on top of the outer ones, what it uses of them
        // recorded as a lambda's captures are)
        let saved_fun = self.fun.clone();
        let saved_lambdas = std::mem::take(&mut self.lambdas);
        let saved_loops = std::mem::take(&mut self.loops);
        let saved_async = self.in_async;
        let saved_leaves = std::mem::take(&mut self.control.leaves);
        let ret_ty = match (&output, suspend) {
            (Some(o), true) => Ty::from_rust(o),
            _ => sig.ret.as_ref().map_or(Ty::Unit, |r| Ty::from_rust(&r.to_string())),
        };
        self.fun = super::FnState {
            kompozable: false,
            nullable_result: ret_ty.is_nullable(),
            shared_result: None,
            result: Some(ret_ty.clone()),
        };
        self.in_async = suspend;
        let boundary = self.scopes.len();
        self.frames.push(CaptureFrame { boundary, used: Vec::new(), kept: true, copies: false });
        self.push_scope();
        let pushed = receiver.is_some();
        if let Some((_, tr)) = receiver {
            self.receivers.push(ImplicitReceiver {
                rust: "__kz_this".into(),
                ty: tr.to_string(),
                value: Ty::named(tr),
                labels: Vec::new(),
                depth: self.scopes.len(),
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
        }
        for (p, t) in f.params.iter().zip(&sig.params) {
            let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or_else(|| Ty::from_rust(&t.to_string()));
            self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
        }
        let unit = ret_ty == Ty::Unit;
        let body = match &f.body {
            Some(FunctionBody::Block(b)) => self.fn_block(b, unit),
            Some(FunctionBody::Expr(e)) if unit => {
                let s = self.stmt_expr(e);
                quote!(#s;)
            }
            Some(FunctionBody::Expr(e)) => {
                let want = super::expr::Want { some: ret_ty.is_nullable(), result: true, ..Default::default() };
                self.value_want(e, want)
            }
            None => {
                self.error(f.name.loc, "a function here needs a body");
                quote!()
            }
        };
        self.pop_scope();
        if pushed {
            self.receivers.pop();
        }
        let frame = self.frames.pop().expect("its frame");
        self.fun = saved_fun;
        self.lambdas = saved_lambdas;
        self.loops = saved_loops;
        self.in_async = saved_async;
        self.control.leaves = saved_leaves;
        let clones: Vec<TokenStream> = frame
            .used
            .iter()
            .filter(|n| *n != "self" && *n != "__kz_this")
            .map(|n| {
                let i = ident(n, span);
                quote_spanned!(span=> let #i = ::core::clone::Clone::clone(&#i);)
            })
            .collect();
        // ((stage 16 K6) one using the object of the member it is made in — `object : Box<T> { override fun get() =
        // item }` in a class's method —: it holds it, as a kept lambda does (Kotlin's object holds `this@Shelf`))
        // (`outer_clones` before the closure, `clones` again in each call of a suspending one's)
        let mut outer_clones = clones.clone();
        let mut clones = clones;
        let body = if frame.used.iter().any(|u| u == "self") && self.receivers.iter().any(|r| r.rust == "self") {
            let (outer, prelude) = self.self_capture(span);
            outer_clones.insert(0, outer);
            clones.insert(
                0,
                if prelude.is_empty() {
                    quote_spanned!(span=> let __kz_self = ::core::clone::Clone::clone(&__kz_self);)
                } else {
                    quote_spanned!(span=> let __kz_weak_self = ::core::clone::Clone::clone(&__kz_weak_self);)
                },
            );
            let body = super::capture::renamed_self(body);
            quote_spanned!(span=> #prelude #body)
        } else {
            body
        };
        let ps = &sig.params;
        let ret = sig.ret.as_ref().map(|r| quote_spanned!(span=> -> #r));
        let kt = self.kt(span);
        let rt = super::respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let this = receiver.map(|(t, _)| quote_spanned!(span=> __kz_this: &#t,));
        if suspend {
            // (a future borrowing the object, `KtFuture<'_, R>`: the closure's result told by the function it is given to)
            let borrowing = sig.ret.as_ref().is_some_and(|r| r.to_string().replace("'static", "").contains('\''));
            let ret = if borrowing { None } else { ret };
            // ((stage 18) a future of its own, `'static`, given the struct the object is (a `StyleStateKey`'s
            // `processInteraction`): it holds a clone of it, Kotlin's `this`)
            if !borrowing && this.is_some() {
                clones.insert(0, quote_spanned!(span=> let __kz_this = ::core::clone::Clone::clone(__kz_this);));
            }
            return quote_spanned! {span=>
                {
                    #(#outer_clones)*
                    move |#this #(#names: #ps),*| #ret {
                        #(#clones)*
                        ::std::boxed::Box::pin(async move {
                            #[allow(unused_imports)]
                            use #kt::ext::*;
                            let _ = (#(&#names,)*);
                            #rt::named_args!(#kz_types { #body })
                        })
                    }
                }
            };
        }
        // ((WPA-rest) a composable one, a `Scene`'s `content`: its body's calls composable ones)
        if f.is_kompozable() {
            return quote_spanned! {span=>
                {
                    #(#outer_clones)*
                    move |#this #(#names: #ps),*| #ret {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        let _ = (#(&#names,)*);
                        #rt::kompozable_block!(#kz_types { #body })
                    }
                }
            };
        }
        quote_spanned! {span=>
            {
                #(#outer_clones)*
                move |#this #(#names: #ps),*| #ret {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    // (an override's parameters it doesn't use: Kotlin says nothing of them)
                    let _ = (#(&#names,)*);
                    #rt::named_args!(#kz_types { #body })
                }
            }
        }
    }
}

/// The output of a boxed future's type, as its text is (`KtFuture<'_, R>`, `Pin<Box<dyn Future<Output = R>>>`): `R`.
pub(crate) fn future_output(text: &str) -> Option<String> {
    let t = text.replace(' ', "");
    if let Some(at) = t.find("KtFuture<") {
        let rest = &t[at + "KtFuture<".len()..];
        let rest = rest.strip_suffix('>')?;
        return Some(rest.split_once(',').map(|(_, r)| r.to_string()).unwrap_or_else(|| "()".into()));
    }
    let at = t.find("Output=")?;
    let rest = &t[at + "Output=".len()..];
    // (up to the `>` closing `Future<`)
    let mut depth = 0i32;
    let mut end = rest.len();
    for (k, c) in rest.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if depth == 0 => {
                end = k;
                break;
            }
            '>' => depth -= 1,
            ',' | '+' if depth == 0 => {
                end = k;
                break;
            }
            _ => {}
        }
    }
    Some(rest[..end].to_string())
}

/// A generic function with its type parameters erased: each its bound (`Any` without one) in its parameters' and
/// result's types, `x as T` / `x as? T` (Kotlin's unchecked casts) the value itself in its body's `return`s and its
/// expression body.
fn erase_type_params(f: &Function) -> Function {
    let binds: std::collections::HashMap<String, Type> = f
        .type_params
        .iter()
        .map(|t| {
            let bound = t.bound.clone().unwrap_or_else(|| super::hierarchy::named_type("Any", t.loc));
            (t.name.name.clone(), bound)
        })
        .collect();
    let names: Vec<String> = binds.keys().cloned().collect();
    let uncast = |e: &Expr| -> Expr {
        match &e.kind {
            ExprKind::As { expr, ty, .. } if ty.simple_name().is_some_and(|n| names.contains(&n)) => (**expr).clone(),
            _ => e.clone(),
        }
    };
    let mut g = f.clone();
    g.type_params.clear();
    for p in &mut g.params {
        if let Some(t) = &p.ty {
            p.ty = Some(super::class::substitute(t, &binds));
        }
    }
    g.result = g.result.as_ref().map(|t| super::class::substitute(t, &binds));
    g.body = match &f.body {
        Some(FunctionBody::Expr(e)) => Some(FunctionBody::Expr(uncast(e))),
        Some(FunctionBody::Block(b)) => {
            let mut b = b.clone();
            for s in &mut b.stmts {
                let e = match &mut s.kind {
                    StmtKind::Expr(e) => e,
                    _ => continue,
                };
                // (`@Suppress("UNCHECKED_CAST") return x as T` too)
                let e = match &mut e.kind {
                    ExprKind::Annotated { expr, .. } => &mut **expr,
                    _ => e,
                };
                if let ExprKind::Return { value: Some(v), .. } = &mut e.kind {
                    **v = uncast(v);
                }
            }
            Some(FunctionBody::Block(b))
        }
        None => None,
    };
    g
}

/// (stage 16) A property's accessors as functions of the object: its getter (taking nothing), its setter (taking the
/// value, its parameter's name), each with its body.
pub(crate) fn accessor_functions(p: &Property, n: &Ident) -> Vec<(Function, Option<Param>)> {
    let mut out = Vec::new();
    let function = |body: Option<FunctionBody>, params: Vec<Param>, result: Option<Type>, loc| Function {
        annotations: Vec::new(),
        modifiers: Modifiers::default(),
        type_params: Vec::new(),
        receiver: None,
        name: n.clone(),
        params,
        result,
        constraints: Vec::new(),
        body,
        loc,
    };
    if let Some(g) = &p.getter {
        let result = p.ty.clone().or_else(|| g.ty.clone());
        out.push((function(g.body.clone(), Vec::new(), result, p.loc), None));
    }
    if let Some(s) = &p.setter
        && s.body.is_some()
    {
        let mut param = s.param.clone().unwrap_or_else(|| Param {
            annotations: Vec::new(),
            modifiers: Modifiers::default(),
            name: Ident { name: "value".into(), backticked: false, loc: s.loc },
            ty: None,
            default: None,
            read_by_default: false,
            loc: s.loc,
        });
        if param.ty.is_none() {
            param.ty = p.ty.clone();
        }
        out.push((function(s.body.clone(), vec![param.clone()], None, s.loc), Some(param)));
    }
    out
}

/// (stage 16) A property overriding with a value of its own: an initializer, a delegate, `lateinit`.
pub(crate) fn stored_override(p: &Property) -> bool {
    !matches!(p.init, PropertyInit::None) || p.modifiers.has(ModifierKind::Lateinit)
}

/// (stage 16) An `override val x = v` without accessors: a value the object holds.
pub(crate) fn value_override(p: &Property) -> bool {
    !p.is_var() && matches!(p.init, PropertyInit::Value(_)) && p.getter.is_none() && p.setter.is_none()
}

/// (stage 16) `run { … }` of an `init` block: its statements in a scope of their own, run there.
fn run_block(b: &Block) -> Expr {
    Expr {
        kind: ExprKind::Call {
            callee: Box::new(Expr {
                kind: ExprKind::Name(Ident { name: "run".into(), backticked: false, loc: b.loc }),
                loc: b.loc,
            }),
            type_args: Vec::new(),
            args: Vec::new(),
            trailing_lambda: Some(Box::new(Lambda {
                label: None,
                params: Some(Vec::new()),
                body: b.clone(),
                loc: b.loc,
            })),
        },
        loc: b.loc,
    }
}

/// (stage 16) A stored override made a local of its name (`object_expr_value`): the override itself its accessors
/// reading it (and writing it, a `var`'s), the local's own accessors where it has some.
fn local_accessors(p: &Property, n: &Ident) -> Property {
    let name = Expr { kind: ExprKind::Name(n.clone()), loc: n.loc };
    let mut q = p.clone();
    q.init = PropertyInit::None;
    q.modifiers.list.retain(|m| m.kind != ModifierKind::Lateinit);
    q.getter = Some(Accessor {
        annotations: Vec::new(),
        modifiers: Modifiers::default(),
        param: None,
        ty: None,
        body: Some(FunctionBody::Expr(name.clone())),
        loc: p.loc,
    });
    q.setter = p.is_var().then(|| {
        let value = Ident { name: "value".into(), backticked: false, loc: p.loc };
        Accessor {
            annotations: Vec::new(),
            modifiers: Modifiers::default(),
            param: Some(Param {
                annotations: Vec::new(),
                modifiers: Modifiers::default(),
                name: value.clone(),
                ty: p.ty.clone(),
                default: None,
                read_by_default: false,
                loc: p.loc,
            }),
            ty: None,
            body: Some(FunctionBody::Block(Block {
                stmts: vec![Stmt {
                    kind: StmtKind::Assign {
                        target: name,
                        op: AssignOp::Assign,
                        value: Expr { kind: ExprKind::Name(value), loc: p.loc },
                    },
                    loc: p.loc,
                }],
                braced: true,
                loc: p.loc,
            })),
            loc: p.loc,
        }
    });
    q
}

/// (stage 16) What Kotlin says of a declaration in an object expression's body.
pub(crate) fn object_declaration_error(d: &Decl) -> String {
    match d {
        Decl::TypeAlias(_) => "a type alias is declared at the top level only (Kotlin's rule)".into(),
        Decl::Object(_) => "an object declaration isn't allowed in an object expression (Kotlin's rule)".into(),
        Decl::Class(c) if c.is_inner() => "an object expression's inner class: declare the class in the file, outside \
                                           the object (KompozR's object expressions hold their own members only)"
            .into(),
        _ => "a nested class isn't allowed in an object expression (Kotlin's rule): only an `inner` one".into(),
    }
}

/// (stage 16) Why a generic function of an object expression of the user's interface that uses the function's locals
/// isn't the object's.
pub(crate) fn generic_override_error(f: &Function) -> String {
    format!(
        "`{}` is generic: its object expression is a class of its own, given the function's locals it uses — \
         parameters and `val`s with their types written (Rust's closures can't be generic; a `var` Kotlin's object \
         would share, a local function, an untyped `val` can't be given to it; or the object isn't in a top-level \
         function)",
        f.name.name
    )
}
