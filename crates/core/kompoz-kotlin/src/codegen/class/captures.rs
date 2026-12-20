//! (stage 16 K3) What a local class — or an object expression made one — uses of the function around it: Kotlin's
//! local class sees its function's locals (a `val`'s value, a `var` itself: what one changes the other sees), as a
//! lambda does.
//!
//! The class is hoisted beside its function (`class::find_locals`), so it can't see the function's locals. Where it is
//! declared, the generator records what it uses of the scopes there (`Capture`s, typed as the locals are) — a `var`
//! made shared (`kt::Ref`, `capture`'s mechanism: the function is written again with it shared) —, and writes beside
//! the class a struct of them (`__KzEnv<Class>`). Each construction of the class gives the values where it is written
//! (`{ let _g = kt::capturing(__KzEnvC { … }); C(…) }`): the class's constructor — its own, a secondary one, a
//! subclass's base part — reads them (`kt::captured()`) into a hidden field, so neither its parameters nor its
//! callers' named arguments change. Its members' bodies start with the captures as locals (`member_lets`), seen by
//! Kotlin's names (`enter_member`): a `var`'s `Ref`, a delegated local's delegate (`Rc<dyn KtDelegate>`), a local
//! function's shared closure, a value's clone.
//!
//! A local class constructing another local class, or deriving from one, uses what that one uses too (it gives it at
//! the construction). A name the class declares itself (a constructor parameter, a property, a function) is its own,
//! as Kotlin resolves it.

use super::rewrite::{body_exprs_mut, expr_mut};
use super::{ClassAst, Shape};
use crate::ast::*;
use crate::codegen::Gen;
use crate::codegen::names::snake;
use crate::codegen::resolve::{Local, LocalKind, Ty};
use crate::pos::Loc;
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote_spanned};
use std::collections::HashSet;

/// One local of the function a local class uses.
#[derive(Clone, Debug)]
pub(crate) struct Capture {
    /// Its Kotlin name.
    pub kotlin: String,
    /// Its field in the class's captures (`cap_<snake_case>`); a member's local of it is `__kz_<field>`.
    pub field: String,
    /// Its value's type (a delegated local's: the value's, not the delegate's).
    pub ty: Ty,
    pub kind: CaptureKind,
    /// A shared `var`'s declaration (what reads and writes of it go through: `Gen::is_shared_var`).
    pub at: Option<Loc>,
    /// A local function's parameters (its calls' defaults and named arguments).
    pub params: Option<Vec<Param>>,
    /// An implicit receiver's Rust type name and labels (`this@Holder` of a member function the class is in).
    pub receiver: Option<(String, Vec<String>)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CaptureKind {
    /// A `val`, a parameter: its value (a clone, Kotlin's reference to the same object).
    Value,
    /// A `var`: the shared cell (`kt::Ref<T>`).
    Ref,
    /// A delegated local (`by remember { … }`, `by lazy { … }`): its delegate, shared (`Rc<dyn KtDelegate>`, a
    /// `KtMutableDelegate` where the class assigns it).
    Delegate { mutable: bool },
    /// A local function: its shared closure.
    Function,
    /// An implicit receiver around it (the object of the member function it is in, an extension's receiver): its
    /// value — the class's members see its members, as Kotlin's local class does (`this@Holder`).
    Receiver,
}

/// What a class-like body uses: the names written in it (its members', its header's), and those it assigns.
pub(crate) struct Used {
    pub names: Vec<String>,
    pub assigned: HashSet<String>,
    /// The type names it mentions as supertypes (a local class it derives from).
    pub supers: Vec<String>,
    /// The labels of `this@L` it writes.
    pub this_labels: Vec<String>,
}

/// The names `body` (with its constructor's `params` and `supers`) uses and assigns; `own`: those it declares.
pub(crate) fn used_names(body: &ClassBody, params: &[Param], supers: &[SuperType]) -> (Used, HashSet<String>) {
    let mut names: Vec<String> = Vec::new();
    let mut assigned = HashSet::new();
    let push = |n: &str, names: &mut Vec<String>| {
        if !names.iter().any(|x| x == n) {
            names.push(n.to_string());
        }
    };
    let on_expr = |e: &mut Expr, names: &mut Vec<String>, assigned: &mut HashSet<String>| match &e.kind {
        ExprKind::Name(n) | ExprKind::CallableRef { receiver: None, name: n } => push(&n.name, names),
        ExprKind::Prefix { op: PrefixOp::Inc | PrefixOp::Dec, operand }
        | ExprKind::Postfix { op: PostfixOp::Inc | PostfixOp::Dec, operand } => {
            if let ExprKind::Name(n) = &operand.kind {
                assigned.insert(n.name.clone());
            }
        }
        ExprKind::Lambda(l) => assigned_in(&l.body, assigned),
        ExprKind::AnonymousFunction(g) => {
            if let Some(FunctionBody::Block(b)) = &g.body {
                assigned_in(b, assigned)
            }
        }
        ExprKind::If { then, otherwise, .. } => {
            assigned_in(then, assigned);
            if let Some(o) = otherwise {
                assigned_in(o, assigned);
            }
        }
        ExprKind::When(w) => {
            for b in &w.branches {
                assigned_in(&b.body, assigned);
            }
        }
        ExprKind::Try(t) => {
            assigned_in(&t.body, assigned);
            for c in &t.catches {
                assigned_in(&c.body, assigned);
            }
            if let Some(f) = &t.finally {
                assigned_in(f, assigned);
            }
        }
        _ => {}
    };
    let mut this_labels = Vec::new();
    let mut b = body.clone();
    body_exprs_mut(&mut b, &mut |e| {
        if let ExprKind::This { label: Some(l) } = &e.kind {
            this_labels.push(l.name.clone());
        }
        on_expr(e, &mut names, &mut assigned)
    });
    for p in params {
        if let Some(d) = &p.default {
            expr_mut(&mut d.clone(), &mut |e| on_expr(e, &mut names, &mut assigned));
        }
    }
    let mut super_names = Vec::new();
    for s in supers {
        for a in s.constructor_args.iter().flatten() {
            expr_mut(&mut a.value.clone(), &mut |e| on_expr(e, &mut names, &mut assigned));
        }
        if let Some(d) = &s.delegate {
            expr_mut(&mut d.clone(), &mut |e| on_expr(e, &mut names, &mut assigned));
        }
        if let Some(n) = s.ty.simple_name() {
            super_names.push(n);
        }
    }
    // (the members' own blocks: their statements' assignments)
    members_assigned(body, &mut assigned);
    // What it declares itself.
    let mut own: HashSet<String> = params.iter().map(|p| p.name.name.clone()).collect();
    for m in &body.members {
        match m {
            Member::Decl(Decl::Property(p)) => {
                if let Binding::Name(n) = &p.binding {
                    own.insert(n.name.clone());
                }
            }
            Member::Decl(Decl::Function(f)) => {
                own.insert(f.name.name.clone());
            }
            _ => {}
        }
    }
    (Used { names, assigned, supers: super_names, this_labels }, own)
}

/// The names assigned (`x = …`, `x += …`) by the statements of a body's members' blocks.
fn members_assigned(body: &ClassBody, out: &mut HashSet<String>) {
    let fn_body = |b: &Option<FunctionBody>, out: &mut HashSet<String>| {
        if let Some(FunctionBody::Block(b)) = b {
            assigned_in(b, out);
        }
    };
    for m in &body.members {
        match m {
            Member::Decl(Decl::Function(f)) => fn_body(&f.body, out),
            Member::Decl(Decl::Property(p)) => {
                for a in [&p.getter, &p.setter].into_iter().flatten() {
                    fn_body(&a.body, out);
                }
            }
            Member::Decl(Decl::Class(c)) => members_assigned(&c.body, out),
            Member::Decl(Decl::Object(o)) => members_assigned(&o.body, out),
            Member::Init(b) => assigned_in(b, out),
            Member::Constructor(c) => {
                if let Some(b) = &c.body {
                    assigned_in(b, out);
                }
            }
            _ => {}
        }
    }
}

/// The names a block's statements (and its loops' and local declarations') assign.
fn assigned_in(b: &Block, out: &mut HashSet<String>) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Assign { target, .. } => {
                if let ExprKind::Name(n) = &target.kind {
                    out.insert(n.name.clone());
                }
            }
            StmtKind::For { body, .. } | StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } => {
                assigned_in(body, out)
            }
            StmtKind::Decl(Decl::Function(f)) => {
                if let Some(FunctionBody::Block(b)) = &f.body {
                    assigned_in(b, out);
                }
            }
            StmtKind::Decl(Decl::Class(c)) => members_assigned(&c.body, out),
            StmtKind::Decl(Decl::Object(o)) => members_assigned(&o.body, out),
            _ => {}
        }
    }
}

impl Gen<'_, '_> {
    /// At a local class's declaration (a statement), what it captures of the scopes there, recorded.
    pub(crate) fn record_class_captures(&mut self, d: &Decl) {
        let loc = d.loc();
        let found: Option<String> = self
            .classes
            .decls
            .iter()
            .find(|c| c.own && super::class_loc(&c.ast) == loc && self.classes.local_fn.contains_key(&c.info.rust))
            .map(|c| c.info.rust.clone());
        let Some(rust) = found else { return };
        let (body, params, supers): (&ClassBody, Vec<Param>, &[SuperType]) = match d {
            Decl::Class(c) => (
                &c.body,
                c.primary_constructor.iter().flat_map(|p| p.params.iter().map(|cp| cp.param.clone())).collect(),
                &c.supers,
            ),
            Decl::Object(o) => (&o.body, Vec::new(), &o.supers),
            _ => return,
        };
        let (used, own) = used_names(body, &params, supers);
        self.record_captures(&rust, used, own, loc);
    }

    /// At an object expression made a local class (`rust`), what it captures of the scopes there, recorded.
    pub(crate) fn record_object_captures(&mut self, rust: &str, supers: &[SuperType], body: &ClassBody, loc: Loc) {
        let (used, own) = used_names(body, &[], supers);
        self.record_captures(rust, used, own, loc);
    }

    fn record_captures(&mut self, rust: &str, used: Used, own: HashSet<String>, loc: Loc) {
        let mut names = used.names.clone();
        // (what the local classes it constructs or derives from use: given where it constructs them)
        let mut extra = Vec::new();
        for n in used.names.iter().chain(&used.supers) {
            if self.is_local(n) {
                continue;
            }
            if let Some(c) = self.user_class(super::super::last_segment(n)).map(|c| c.rust.clone())
                && c != rust
                && let Some(caps) = self.classes.captures.get(&c)
            {
                extra.extend(caps.iter().map(|c| c.kotlin.clone()));
            }
        }
        for e in extra {
            if !names.contains(&e) {
                names.push(e);
            }
        }
        let mut caps = Vec::new();
        for n in names {
            if own.contains(&n) || n == "this" {
                continue;
            }
            let Some(l) = self.scopes.iter().rev().find_map(|s| s.get(&n)).cloned() else { continue };
            // (used from here: a lambda around the declaration captures it too)
            let _ = self.local(&n);
            let cap = self.capture_of(&n, &l, used.assigned.contains(&n));
            if self.is_vague_capture(&cap) {
                self.error(
                    loc,
                    format!(
                        "this local class uses `{n}` of the function around it, whose type isn't known here: write it \
                         (`val {n}: T = …`)"
                    ),
                );
            }
            caps.push(cap);
        }
        // (the implicit receivers around it whose members it uses (or `this@L`): seen in it — those that can be held:
        // not lent, not the unsized `self` of a trait's provided method, not a companion's)
        let receivers = self.receivers.clone();
        let unresolved: Vec<&String> = used
            .names
            .iter()
            .filter(|n| !own.contains(*n) && self.scopes.iter().all(|s| !s.contains_key(*n)))
            .collect();
        for (k, r) in receivers.iter().enumerate() {
            if r.by_ref || r.by_mut || self.receiver_in_trait(r) || r.rust == "__kz_companion" || r.value.is_vague() {
                continue;
            }
            let labeled = used.this_labels.iter().any(|l| r.labels.contains(l));
            if !labeled && !unresolved.iter().any(|n| self.receiver_has_member(r, n)) {
                continue;
            }
            let _ = self.use_receiver(r);
            caps.push(Capture {
                kotlin: format!("this@{}", r.labels.join("@")),
                field: format!("cap_this{k}"),
                ty: r.value.clone(),
                kind: CaptureKind::Receiver,
                at: None,
                params: None,
                receiver: Some((r.ty.clone(), r.labels.clone())),
            });
        }
        if caps.is_empty() {
            self.classes.captures.remove(rust);
        } else {
            self.classes.captures.insert(rust.to_string(), caps);
        }
    }

    /// Whether a member named `n` (Kotlin's name) is the receiver's — its class's or an ancestor's, the API's
    /// type's.
    fn receiver_has_member(&self, r: &crate::codegen::resolve::ImplicitReceiver, n: &str) -> bool {
        let mut owners = vec![r.ty.clone()];
        if let Some(d) = self.decl_of(&r.ty).or_else(|| {
            self.classes.decls.iter().find(|d| d.info.members_trait().as_deref() == Some(r.ty.as_str())).cloned()
        }) {
            owners.push(d.info.rust.clone());
            owners.extend(d.info.members_trait());
            for a in self.ancestors(&d) {
                use crate::codegen::hierarchy::SuperKind;
                match a.kind {
                    SuperKind::Interface(t) | SuperKind::Api(t) => owners.push(t),
                    SuperKind::Class(c) => {
                        owners.extend(self.classes.classes.get(&c).and_then(|c| c.members_trait()));
                        owners.push(c);
                    }
                    SuperKind::Base(b) => owners.push(b.rust.to_string()),
                }
            }
        }
        crate::index::lookup(n).iter().any(|i| owners.iter().any(|o| i.owner == o.as_str() || i.via == o.as_str()))
    }

    fn capture_of(&mut self, n: &str, l: &Local, assigned: bool) -> Capture {
        let field = format!("cap_{}", snake(n).trim_start_matches("r#"));
        let mut c = Capture {
            kotlin: n.to_string(),
            field,
            ty: l.ty.clone(),
            kind: CaptureKind::Value,
            at: l.at,
            params: None,
            receiver: None,
        };
        match l.kind {
            // (a `var` not shared yet: the declaration is written again with it shared, `Gen::shared_pass`)
            LocalKind::Var => {
                if let Some(at) = l.at {
                    let k = crate::codegen::capture::var_key(at);
                    self.control.assigned_vars.insert(k);
                    self.control.captured_vars.insert(k);
                }
                c.kind = CaptureKind::Ref;
            }
            LocalKind::Delegated if l.at.is_some_and(|a| self.is_shared_var(a)) => c.kind = CaptureKind::Ref,
            LocalKind::Delegated => c.kind = CaptureKind::Delegate { mutable: assigned },
            _ if l.shared_closure && matches!(l.ty, Ty::Fun(_)) => {
                c.kind = CaptureKind::Function;
                c.params = self.control.local_fns.get(&l.rust).cloned();
            }
            // ((stage 18) a restartable composable's closure parameter, kept with its identity: shared as a local
            // function is, its clone given in an `Rc` where the class is made)
            _ if l.kept_closure && matches!(l.ty, Ty::Fun(_)) => c.kind = CaptureKind::Function,
            _ => {}
        }
        c
    }

    fn is_vague_capture(&self, c: &Capture) -> bool {
        match &c.ty {
            Ty::Fun(f) => f.params.iter().any(Ty::is_vague) || f.ret.is_vague(),
            t => t.is_vague(),
        }
    }

    /// The captures of the class whose members `owner` (a class's Rust name, or its members' trait) are, with the
    /// class: none for a class that captures nothing.
    pub(crate) fn captures_of(&self, owner: &str) -> Option<(super::UserClass, Vec<Capture>)> {
        let c =
            self.classes.classes.get(owner).cloned().or_else(|| {
                self.classes.classes.values().find(|c| c.members_trait().as_deref() == Some(owner)).cloned()
            })?;
        let caps = self.classes.captures.get(&c.rust)?.clone();
        Some((c, caps))
    }

    /// Where the captures of an object of `c` are, from the object `this` (Rust's text).
    fn env_path(&self, c: &super::UserClass, this: &str) -> String {
        use crate::codegen::hierarchy::Inherit;
        match (c.shape, c.inherit) {
            (_, Inherit::Open | Inherit::Abstract | Inherit::Sealed) => {
                format!("{this}.__kz_{}().__kz_env", crate::codegen::hierarchy::type_snake(&c.rust))
            }
            (Shape::Data, _) => format!("{this}.__kz_env.0"),
            _ => format!("{this}.__kz_this.__kz_env"),
        }
    }

    /// The type of a capture's field.
    fn capture_field_ty(&self, c: &Capture, span: Span) -> TokenStream {
        let kt = self.kt(span);
        let t = self.rust_of_ty(&c.ty, span);
        match c.kind {
            CaptureKind::Value | CaptureKind::Receiver => t,
            CaptureKind::Ref => quote_spanned!(span=> #kt::Ref<#t>),
            CaptureKind::Delegate { mutable: true } => {
                quote_spanned!(span=> ::std::rc::Rc<dyn #kt::KtMutableDelegate<Value = #t>>)
            }
            CaptureKind::Delegate { mutable: false } => {
                quote_spanned!(span=> ::std::rc::Rc<dyn #kt::KtDelegate<Value = #t>>)
            }
            CaptureKind::Function => match &c.ty {
                Ty::Fun(f) => {
                    let ps = f.params.iter().map(|p| self.rust_of_ty(p, span));
                    let r = if f.ret == Ty::Unit {
                        quote_spanned!(span=>)
                    } else {
                        let r = self.rust_of_ty(&f.ret, span);
                        quote_spanned!(span=> -> #r)
                    };
                    quote_spanned!(span=> ::std::rc::Rc<dyn ::core::ops::Fn(#(#ps),*) #r>)
                }
                _ => t,
            },
        }
    }

    /// ((stage 16 K6) The type parameters a local class lifted from its function (`UserClass::lifted`), which its
    /// captures' types may name: its captures' struct's too.
    fn env_lifted(&self, rust: &str, span: Span) -> Vec<proc_macro2::Ident> {
        self.user_class_rust(rust)
            .map(|c| c.lifted.iter().map(|n| proc_macro2::Ident::new(n, span)).collect())
            .unwrap_or_default()
    }

    /// The type of a local class's captures' struct (`__KzEnv<Class>`, `<T>` of what it lifted).
    fn env_type(&self, rust: &str, span: Span) -> TokenStream {
        let name = format_ident!("__KzEnv{}", rust, span = span);
        let lifted = self.env_lifted(rust, span);
        if lifted.is_empty() { quote_spanned!(span=> #name) } else { quote_spanned!(span=> #name<#(#lifted),*>) }
    }

    /// The struct of a local class's captures (`__KzEnv<Class>`), written beside it.
    pub(crate) fn env_struct(&self, rust: &str, span: Span) -> TokenStream {
        let Some(caps) = self.classes.captures.get(rust) else { return TokenStream::new() };
        let name = format_ident!("__KzEnv{}", rust, span = span);
        let mut fields: Vec<TokenStream> = caps
            .iter()
            .map(|c| {
                let f = format_ident!("{}", c.field, span = span);
                let t = self.capture_field_ty(c, span);
                quote_spanned!(span=> pub #f: #t)
            })
            .collect();
        let lifted = self.env_lifted(rust, span);
        let generics = if lifted.is_empty() {
            TokenStream::new()
        } else {
            fields.push(quote_spanned!(span=> pub __kz_types: ::core::marker::PhantomData<fn() -> (#(#lifted,)*)>));
            quote_spanned!(span=> <#(#lifted),*>)
        };
        let allow = super::class_allow(span);
        quote_spanned! {span=>
            #allow
            #[doc(hidden)]
            #[derive(::core::clone::Clone)]
            pub struct #name #generics { #(#fields),* }
        }
    }

    /// The hidden field holding a local class's captures (its type, its value as the object is made), for a class
    /// that has them; `data`: a data class's (not part of its value: `kt::Captured`).
    pub(crate) fn env_field(&self, rust: &str, data: bool, span: Span) -> Option<(TokenStream, TokenStream)> {
        self.classes.captures.get(rust)?;
        let kt = self.kt(span);
        let name = self.env_type(rust, span);
        Some(if data {
            // (read once by the constructor, `data_env_lets`: its initializers use them before the value is made)
            (
                quote_spanned!(span=> #[doc(hidden)] pub __kz_env: #kt::Captured<#name>),
                quote_spanned!(span=> __kz_env: #kt::Captured(::core::clone::Clone::clone(&__kz_env))),
            )
        } else {
            (
                quote_spanned!(span=> #[doc(hidden)] pub __kz_env: #name),
                quote_spanned!(span=> __kz_env: #kt::captured::<#name>()),
            )
        })
    }

    /// What a data class's constructor starts with: its captures read (`__kz_env`), and as the locals its
    /// initializers and init blocks see — they run before the value is made.
    pub(crate) fn data_env_lets(&self, rust: &str, span: Span) -> TokenStream {
        let Some(caps) = self.classes.captures.get(rust) else { return TokenStream::new() };
        let kt = self.kt(span);
        let name = self.env_type(rust, span);
        let each = caps.iter().map(|c| {
            let v = format_ident!("__kz_{}", c.field, span = span);
            let f = format_ident!("{}", c.field, span = span);
            quote_spanned!(span=> #[allow(unused_variables)] let #v = ::core::clone::Clone::clone(&__kz_env.#f);)
        });
        quote_spanned!(span=> let __kz_env = #kt::captured::<#name>(); #(#each)*)
    }

    /// What a construction of the local class `rust` starts with: its captures (and its local superclasses'), given
    /// from the scopes here (`kt::capturing`); none for a class that captures nothing.
    pub(crate) fn capturing_lets(&mut self, rust: &str, loc: Loc) -> Option<TokenStream> {
        let span = self.span(loc);
        let kt = self.kt(span);
        let mut chain = vec![rust.to_string()];
        let mut cur = rust.to_string();
        while let Some(s) = self.local_superclass(&cur) {
            chain.push(s.clone());
            cur = s;
        }
        let mut out = TokenStream::new();
        for (k, class) in chain.iter().enumerate() {
            let Some(caps) = self.classes.captures.get(class).cloned() else { continue };
            let name = format_ident!("__KzEnv{}", class, span = span);
            let mut fields = Vec::new();
            for c in &caps {
                let f = format_ident!("{}", c.field, span = span);
                if let Some((_, labels)) = &c.receiver {
                    let found = self.receivers.iter().rev().find(|r| r.labels == *labels).cloned();
                    let Some(r) = found else {
                        self.error(loc, format!("this local class uses `{}`, which isn't seen here", c.kotlin));
                        continue;
                    };
                    let r = self.use_receiver(&r);
                    let v = proc_macro2::Ident::new(&r.rust, span);
                    fields.push(quote_spanned!(span=> #f: #v.clone()));
                    continue;
                }
                let Some(l) = self.local(&c.kotlin) else {
                    self.error(
                        loc,
                        format!(
                            "this local class uses `{}` of the function it is declared in, which isn't seen here",
                            c.kotlin
                        ),
                    );
                    continue;
                };
                let v = proc_macro2::Ident::new(&l.rust, span);
                let value = match c.kind {
                    CaptureKind::Value => self.value(&Expr {
                        kind: ExprKind::Name(Ident { name: c.kotlin.clone(), backticked: false, loc }),
                        loc,
                    }),
                    CaptureKind::Function if l.kept_closure && !l.shared_closure => {
                        quote_spanned!(span=> ::std::rc::Rc::new(::core::clone::Clone::clone(&#v)))
                    }
                    CaptureKind::Ref | CaptureKind::Function | CaptureKind::Receiver => {
                        quote_spanned!(span=> ::core::clone::Clone::clone(&#v))
                    }
                    CaptureKind::Delegate { .. } => {
                        quote_spanned!(span=> ::std::rc::Rc::new(::core::clone::Clone::clone(&#v)))
                    }
                };
                fields.push(quote_spanned!(span=> #f: #value));
            }
            // ((stage 16 K6) of a class lifting its function's type parameters: those, named alike here)
            let lifted = self.env_lifted(class, span);
            let name = if lifted.is_empty() {
                quote_spanned!(span=> #name)
            } else {
                fields.push(quote_spanned!(span=> __kz_types: ::core::marker::PhantomData));
                quote_spanned!(span=> #name::<#(#lifted),*>)
            };
            let g = format_ident!("__kz_capturing{}", k, span = span);
            out.extend(quote_spanned!(span=> let #g = #kt::capturing(#name { #(#fields),* });));
        }
        (!out.is_empty()).then_some(out)
    }

    /// The local class a local class derives from, if any (its Rust name).
    fn local_superclass(&self, rust: &str) -> Option<String> {
        let d = self.classes.decls.iter().find(|d| d.info.rust == rust)?;
        let ClassAst::Class(c) = &d.ast else { return None };
        let _locals = self.enter_locals_of(rust);
        c.supers.iter().filter(|s| s.constructor_args.is_some()).find_map(|s| {
            let n = s.ty.simple_name()?;
            let u = self.user_class(super::super::last_segment(&n))?;
            self.classes.local_fn.contains_key(&u.rust).then(|| u.rust.clone())
        })
    }

    /// The captures of the class whose members `owner` are (and of the classes an inner class is in) as locals of a
    /// member's body: declared by their Kotlin names (`enter_member`).
    pub(crate) fn declare_captures(&mut self, owner: &str, outers: &[super::Outer]) {
        let mut all: Vec<Capture> = Vec::new();
        if let Some((_, caps)) = self.captures_of(owner) {
            all.extend(caps);
        }
        for o in outers {
            if let Some((_, caps)) = self.captures_of(&o.ty) {
                let new: Vec<Capture> = caps.into_iter().filter(|c| !all_has(&all, &c.kotlin)).collect();
                all.extend(new);
            }
        }
        fn all_has(all: &[Capture], n: &str) -> bool {
            all.iter().any(|c| c.kotlin == n)
        }
        for c in all {
            let rust = format!("__kz_{}", c.field);
            // (a receiver: outside the class's own, `this` its object)
            if let Some((ty, labels)) = &c.receiver {
                self.receivers.insert(
                    0,
                    crate::codegen::resolve::ImplicitReceiver {
                        rust,
                        ty: ty.clone(),
                        value: c.ty.clone(),
                        labels: labels.clone(),
                        depth: 0,
                        by_ref: false,
                        by_mut: false,
                        owned_used: Default::default(),
                    },
                );
                continue;
            }
            let (kind, at) = match c.kind {
                CaptureKind::Value | CaptureKind::Function | CaptureKind::Receiver => (LocalKind::Val, None),
                CaptureKind::Ref => (LocalKind::Delegated, c.at),
                CaptureKind::Delegate { .. } => (LocalKind::Delegated, None),
            };
            self.declare(&c.kotlin, rust.clone(), kind, c.ty.clone());
            if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(&c.kotlin)) {
                l.at = at;
                l.shared_closure = c.kind == CaptureKind::Function;
            }
            if let Some(ps) = c.params {
                self.control.local_fns.insert(rust, ps);
            }
        }
    }

    /// The `let`s of a member's body declaring the captures (see `declare_captures`): clones of the object's.
    pub(crate) fn capture_lets(&self, owner: &str, outers: &[super::Outer], span: Span) -> TokenStream {
        let mut out = TokenStream::new();
        let mut seen: Vec<String> = Vec::new();
        let mut from = Vec::new();
        if let Some((c, caps)) = self.captures_of(owner) {
            from.push((self.env_path(&c, "self"), caps));
        }
        for o in outers {
            if let Some((c, caps)) = self.captures_of(&o.ty) {
                from.push((self.env_path(&c, &o.var), caps));
            }
        }
        for (path, caps) in from {
            let path: TokenStream = crate::codegen::respan(path.parse().expect("a path"), span);
            for c in caps {
                if seen.contains(&c.kotlin) {
                    continue;
                }
                seen.push(c.kotlin.clone());
                let v = format_ident!("__kz_{}", c.field, span = span);
                let f = format_ident!("{}", c.field, span = span);
                out.extend(quote_spanned! {span=>
                    #[allow(unused_variables)]
                    let #v = ::core::clone::Clone::clone(&#path.#f);
                });
            }
        }
        out
    }
}
