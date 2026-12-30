//! Statements: locals (`val`, `var`, `by` delegates, destructuring), assignments, loops, jumps, and the blocks of
//! `if`/`when` (as statements and as values).

use super::expr::{Out, OutKind, Want};
use super::names::{ident, snake};
use super::resolve::*;
use super::{Gen, LoopCx};
use crate::ast::*;
use crate::pos::Loc;
use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};

/// What a block's last statement is.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Tail {
    /// A statement: the block gives nothing.
    Unit,
    /// The block's value (an `if`/`when` branch, a lambda's body).
    Value(Want),
    /// A function's value.
    Return,
}

impl Tail {
    fn want(self, fun: &super::FnState) -> Want {
        match self {
            Tail::Value(w) => w,
            Tail::Return => {
                Want { some: fun.nullable_result, shared: fun.shared_result, result: true, ..Want::default() }
            }
            Tail::Unit => Want::default(),
        }
    }
}

impl Gen<'_, '_> {
    /// A block's statements in a scope of their own (without its braces).
    pub(crate) fn block_inner(&mut self, b: &Block, tail: Tail) -> TokenStream {
        self.push_scope();
        let ts = self.stmts(&b.stmts, tail);
        self.pop_scope();
        ts
    }

    /// A block with its braces, at its position.
    pub(crate) fn braced(&mut self, b: &Block, tail: Tail) -> TokenStream {
        let span = self.span(b.loc);
        let inner = self.in_range(b.loc, |g| g.block_inner(b, tail));
        quote_spanned!(span=> { #inner })
    }

    pub(crate) fn stmts(&mut self, stmts: &[Stmt], tail: Tail) -> TokenStream {
        // ((stage 16) the local classes it declares, by their Kotlin names, here)
        let _locals = self.enter_block_locals(stmts);
        let mut out = TokenStream::new();
        for (k, s) in stmts.iter().enumerate() {
            let last = k + 1 == stmts.len();
            if !last && let Some(ts) = self.exit_cast(s) {
                out.extend(ts);
                continue;
            }
            if !last && let Some(ts) = self.exit_null(s, &stmts[k + 1..]) {
                out.extend(ts);
                continue;
            }
            if !last && let Some(narrowed) = self.assigned_non_null(s, &stmts[k + 1..]) {
                out.extend(self.stmt(&narrowed));
                continue;
            }
            match (&s.kind, last, tail) {
                (StmtKind::Expr(e), true, Tail::Value(_) | Tail::Return) if gives_value(e) => {
                    out.extend(self.value_want(e, tail.want(&self.fun)));
                }
                _ => out.extend(self.stmt(s)),
            }
        }
        out
    }

    /// (stage 15 closing) `val x: T?` without a value, each of its assignments in the statements after it (`rest`, in
    /// their branches) a value that isn't null: Kotlin's smart cast after a definite assignment — `x` is a `T` where it
    /// is read (`leftEntry.Content()` of ListDetailNavDisplaySample) —, so the declaration of a `T` (Rust's `let x:
    /// T;`, its assignments plain values). None where it isn't one.
    fn assigned_non_null(&self, s: &Stmt, rest: &[Stmt]) -> Option<Stmt> {
        let StmtKind::Decl(Decl::Property(p)) = &s.kind else { return None };
        let (Binding::Name(n), false, Some(t), PropertyInit::None) = (&p.binding, p.is_var(), &p.ty, &p.init) else {
            return None;
        };
        if !t.nullable || p.modifiers.has(ModifierKind::Lateinit) {
            return None;
        }
        fn assigned<'e>(stmts: &'e [Stmt], name: &str, out: &mut Vec<&'e Expr>) {
            for s in stmts {
                match &s.kind {
                    StmtKind::Assign { target, op: AssignOp::Assign, value } => {
                        if matches!(&target.kind, ExprKind::Name(t) if t.name == name) {
                            out.push(value);
                        }
                    }
                    StmtKind::Expr(e) => match &e.kind {
                        ExprKind::If { then, otherwise, .. } => {
                            assigned(&then.stmts, name, out);
                            if let Some(o) = otherwise {
                                assigned(&o.stmts, name, out);
                            }
                        }
                        ExprKind::When(w) => {
                            for b in &w.branches {
                                assigned(&b.body.stmts, name, out);
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        let mut values = Vec::new();
        assigned(rest, &n.name, &mut values);
        let non_null = |e: &Expr| {
            let ty = self.peek_ty(e);
            !matches!(e.kind, ExprKind::Null) && !ty.is_nullable() && !ty.is_vague()
        };
        if values.is_empty() || !values.iter().all(|v| non_null(v)) {
            return None;
        }
        // (asked of null after — `x?.f()`, `x ?: y`, `x == null` —: kept nullable, as those read it)
        let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Name(m) if m.name == n.name);
        let mut asked = false;
        let rest_block = Block { stmts: rest.to_vec(), braced: false, loc: s.loc };
        super::generics::walk_block(&rest_block, &mut |e| match &e.kind {
            ExprKind::Member { receiver, safe: true, .. } if is_it(receiver) => asked = true,
            ExprKind::Binary { op: BinaryOp::Elvis, lhs, .. } if is_it(lhs) => asked = true,
            ExprKind::Binary { op: BinaryOp::Eq | BinaryOp::NotEq, lhs, rhs }
                if (is_it(lhs) && matches!(rhs.kind, ExprKind::Null))
                    || (is_it(rhs) && matches!(lhs.kind, ExprKind::Null)) =>
            {
                asked = true
            }
            _ => {}
        });
        if asked {
            return None;
        }
        let mut narrowed = p.clone();
        narrowed.ty = Some(Type { nullable: false, ..t.clone() });
        Some(Stmt { kind: StmtKind::Decl(Decl::Property(narrowed)), loc: s.loc })
    }

    /// (stage 14 FINAL-T) `if (x !is T) return …` (a jump out, no `else`) on a local: Kotlin's smart cast of `x` to
    /// `T` in the statements after it — `x` bound again, the jump taken when it isn't one.
    fn exit_cast(&mut self, s: &Stmt) -> Option<TokenStream> {
        let StmtKind::Expr(e) = &s.kind else { return None };
        let ExprKind::If { condition, then, otherwise: None } = &e.kind else { return None };
        let ExprKind::Is { expr, negated: true, ty } = &condition.kind else { return None };
        let ExprKind::Name(n) = &expr.kind else { return None };
        if !self.is_local(&n.name) {
            return None;
        }
        let jumps = |b: &Block| {
            matches!(b.stmts.last().map(|x| &x.kind), Some(StmtKind::Expr(j))
                if matches!(j.kind, ExprKind::Return { .. } | ExprKind::Throw(_) | ExprKind::Break { .. } | ExprKind::Continue { .. }))
        };
        if !jumps(then) {
            return None;
        }
        let span = self.span(s.loc);
        let rust = self.local(&n.name).map(|l| l.rust).unwrap_or_else(|| snake(&n.name));
        let i = ident(&rust, self.span(n.loc));
        let lty = self.local(&n.name).map(|l| l.ty).unwrap_or(Ty::Unknown);
        let (tty, _) = self.cast_target(ty, &lty, span);
        let cast = self.cast_expr(expr, true, &Type { nullable: false, ..(**ty).clone() }, condition.loc).ts;
        let exit = self.braced(then, Tail::Unit);
        let at = self.local(&n.name).and_then(|l| l.at);
        self.declare(&n.name, rust, LocalKind::Val, tty);
        self.set_local_at(&n.name, at);
        let variant = self.api_variant(ty);
        self.set_local_variant(&n.name, variant);
        Some(quote_spanned! {span=>
            let #i = match #cast {
                ::core::option::Option::Some(__kz_cast) => __kz_cast,
                ::core::option::Option::None => #exit,
            };
        })
    }

    /// (stage 20) A local's value where it is narrowed: a clone of it, a `Copy` one itself (a clone of it is clippy's
    /// `clone_on_copy`).
    fn narrowed_value(i: &proc_macro2::Ident, ty: &Ty, span: proc_macro2::Span) -> TokenStream {
        if ty.is_copy() { quote_spanned!(span=> #i) } else { quote_spanned!(span=> #i.clone()) }
    }

    /// (stage 20) `if (x == null) return …` (a jump out, no `else`; `x` a `val` or a parameter): Kotlin's smart cast of
    /// `x` to non-null in the statements after it (`rest`) — `x` bound again to the value `Some` holds, the jump taken
    /// when there is none. None where the statements after it don't read `x`.
    fn exit_null(&mut self, s: &Stmt, rest: &[Stmt]) -> Option<TokenStream> {
        let StmtKind::Expr(e) = &s.kind else { return None };
        let ExprKind::If { condition, then, otherwise: None } = &e.kind else { return None };
        let ExprKind::Binary { op: BinaryOp::Eq, lhs, rhs } = &condition.kind else { return None };
        let n = match (&lhs.kind, &rhs.kind) {
            (ExprKind::Name(n), ExprKind::Null) | (ExprKind::Null, ExprKind::Name(n)) => n,
            _ => return None,
        };
        let jumps = matches!(then.stmts.last().map(|x| &x.kind), Some(StmtKind::Expr(j))
            if matches!(j.kind, ExprKind::Return { .. } | ExprKind::Throw(_) | ExprKind::Break { .. } | ExprKind::Continue { .. }));
        let val = self
            .scopes
            .iter()
            .rev()
            .find_map(|sc| sc.get(&n.name))
            .is_some_and(|l| matches!(l.kind, LocalKind::Val | LocalKind::Param | LocalKind::LambdaParam));
        if !jumps || !val || !self.narrowable(&n.name) {
            return None;
        }
        let mut read = false;
        let rest_block = Block { stmts: rest.to_vec(), braced: false, loc: s.loc };
        super::generics::walk_block(&rest_block, &mut |x| {
            if matches!(&x.kind, ExprKind::Name(m) if m.name == n.name) {
                read = true;
            }
        });
        if !read {
            return None;
        }
        let span = self.span(s.loc);
        let l = self.local(&n.name)?;
        let i = ident(&l.rust, self.span(n.loc));
        let exit = self.braced(then, Tail::Unit);
        self.narrow(&n.name, l.ty.non_null());
        let held = Self::narrowed_value(&i, &l.ty, span);
        Some(quote_spanned! {span=>
            let #i = match #held {
                ::core::option::Option::Some(__kz_value) => __kz_value,
                ::core::option::Option::None => #exit,
            };
        })
    }

    pub(crate) fn stmt(&mut self, s: &Stmt) -> TokenStream {
        let span = self.span(s.loc);
        match &s.kind {
            StmtKind::Decl(Decl::Property(p)) => self.local_property(p),
            // ((stage 14 WPB) a closure: `capture`)
            StmtKind::Decl(Decl::Function(f)) => self.local_function(f),
            StmtKind::Decl(Decl::Failed { .. }) => quote!(),
            // ((stage 14 WPD) a function's local class: written beside it, `find_locals`; one it refused, its error)
            // ((stage 16 K3) what it uses of the scopes here recorded: its constructions give it, `class::captures`)
            StmtKind::Decl(d @ (Decl::Class(_) | Decl::Object(_))) if self.is_hoisted_local(d.loc()) => {
                self.record_class_captures(d);
                quote!()
            }
            // ((stage 16) Kotlin's UNSUPPORTED: "Local type aliases are not supported"; a local class or object every
            // block may have is hoisted, `class::find_locals`)
            StmtKind::Decl(Decl::TypeAlias(a)) => {
                self.error(a.loc, "a type alias can't be local (Kotlin's rule): declare it at the top level");
                quote!()
            }
            // (every local class is found, `stmt::local_decls`: one that isn't is the generator's own fault)
            StmtKind::Decl(d) => {
                let _ = span;
                self.error(d.loc(), "KompozR didn't find this local class where it hoists them (a bug: report it)");
                quote!()
            }
            StmtKind::Assign { target, op, value } => self.assign(target, *op, value, s.loc),
            StmtKind::For { label, binding, ty, iterable, body } => {
                self.for_loop(label.as_ref(), binding, ty.as_ref(), iterable, body, s.loc)
            }
            StmtKind::While { label, condition, body } => {
                let c = self.value(condition);
                let cx = LoopCx { label: label.as_ref().map(|l| l.name.clone()), ..Default::default() };
                let named = cx.named.clone();
                self.loops.push(cx);
                let b = self.braced(body, Tail::Unit);
                self.loops.pop();
                let l = self.loop_label(label.as_ref(), &named, span);
                quote_spanned!(span=> #l while #c #b)
            }
            StmtKind::DoWhile { label, body, condition } => self.do_while(label.as_ref(), body, condition, s.loc),
            StmtKind::Expr(e) => {
                let t = self.stmt_expr(e);
                if block_like(e) { t } else { quote_spanned!(span=> #t;) }
            }
        }
    }

    /// `'label:` for a loop's label.
    fn label(&self, label: Option<&Ident>) -> TokenStream {
        match label {
            Some(l) => {
                let lt = super::lifetime(&snake(&l.name), self.span(l.loc));
                quote!(#lt:)
            }
            None => quote!(),
        }
    }

    /// An expression as a statement: `x++` an increment, `if`/`when` without values, a call.
    pub(crate) fn stmt_expr(&mut self, e: &Expr) -> TokenStream {
        match &e.kind {
            ExprKind::Postfix { op: PostfixOp::Inc, operand } | ExprKind::Prefix { op: PrefixOp::Inc, operand } => {
                self.step_stmt(operand, true, e.loc)
            }
            ExprKind::Postfix { op: PostfixOp::Dec, operand } | ExprKind::Prefix { op: PrefixOp::Dec, operand } => {
                self.step_stmt(operand, false, e.loc)
            }
            ExprKind::If { condition, then, otherwise } => {
                self.if_expr(condition, then, otherwise.as_ref(), Tail::Unit, e.loc).ts
            }
            ExprKind::When(w) => self.when(w, Tail::Unit, e.loc).ts,
            ExprKind::Try(t) => self.try_expr(t, Tail::Unit, e.loc).ts,
            ExprKind::Return { .. } | ExprKind::Break { .. } | ExprKind::Continue { .. } => self.jump(e),
            ExprKind::Paren(x) => self.stmt_expr(x),
            ExprKind::Annotated { expr, .. } => self.stmt_expr(expr),
            _ => self.expr(e).ts,
        }
    }

    /// `x++`/`x--` (and `++x`, `--x`) as a statement.
    fn step_stmt(&mut self, operand: &Expr, inc: bool, loc: Loc) -> TokenStream {
        // ((stage 16) `(x)++`: the place inside; `a?.b++`: nothing where `a` is null)
        if let ExprKind::Paren(inner) = &operand.kind {
            return self.step_stmt(inner, inc, loc);
        }
        if let Some(ts) = self.safe_target(operand, loc, |g, t| g.step_stmt(t, inc, loc)) {
            return ts;
        }
        // ((stage 14 WPB) an operator function of the user)
        if let Some(ts) = self.user_step_stmt(operand, inc, loc) {
            return ts;
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        let f = if inc { quote_spanned!(span=> inc) } else { quote_spanned!(span=> dec) };
        match &operand.kind {
            ExprKind::Name(n) => {
                let Some(l) = self.local(&n.name) else {
                    if let Some((r, setter)) = self.receiver_setter(&n.name) {
                        let ri = crate::codegen::names::ident(&r.rust, span);
                        let read = self.expr(operand).ts;
                        return quote_spanned!(span=> #ri.#setter(#kt::KtInc::#f(#read)));
                    }
                    // ((stage 14 WPB) a top-level `var`)
                    if let Some(o) = self.file_var_step(n, inc, None, loc) {
                        return o.ts;
                    }
                    // ((stage 16) anything else assignment reaches — or its error: a `val`, a name not seen —, read,
                    // stepped and set as Kotlin's `x = x.inc()`)
                    let o = self.step_value(operand, inc, true, loc).ts;
                    return quote_spanned!(span=> #o;);
                };
                let i = ident(&l.rust, self.span(n.loc));
                if l.kind == LocalKind::Delegated {
                    let g = if inc { quote_spanned!(span=> post_inc) } else { quote_spanned!(span=> post_dec) };
                    return quote_spanned!(span=> #kt::#g(&#i));
                }
                self.note_assigned(&l);
                if l.ty.is_number() {
                    if inc { quote_spanned!(span=> #i += 1) } else { quote_spanned!(span=> #i -= 1) }
                } else {
                    quote_spanned!(span=> #i = #kt::KtInc::#f(#i))
                }
            }
            ExprKind::Member { receiver, safe: false, name } => {
                // ((updater) a field of the API's object a block is lent: stepped in place)
                if let Some((place, _)) = self.field_place(operand) {
                    return quote_spanned!(span=> #place = #kt::KtInc::#f(#place));
                }
                let r = self.expr(receiver).ts;
                let setter = ident(&format!("set_{}", snake(&name.name)), self.span(name.loc));
                let getter = ident(&snake(&name.name), self.span(name.loc));
                quote_spanned!(span=> { let __kz_o = &#r; __kz_o.#setter(#kt::KtInc::#f(__kz_o.#getter())) })
            }
            // `a[i]++`: Kotlin's `a.set(i, a.get(i).inc())`, the index evaluated once (a list's, a state list's; a
            // map's `get` is nullable, its `m[k]++` no Kotlin)
            ExprKind::Index { receiver, indices }
                if indices.len() == 1
                    && !matches!(self.peek_ty(receiver), Ty::Map(..) | Ty::String)
                    && !matches!(self.peek_ty(receiver), Ty::Named(n, _) if n == "MutableMap" || n == "SnapshotStateMap")
                    && !super::expr::keyed_operator(&self.peek_ty(receiver), "get") =>
            {
                let ty = self.peek_ty(receiver);
                let r = self.expr(receiver).ts;
                let index = self.value(&indices[0]);
                let index = if matches!(&ty, Ty::Named(n, _) if n == "SnapshotStateList") {
                    index
                } else {
                    self.int_index(index, &indices[0], span)
                };
                let i = self.fresh("i", span);
                let v = self.fresh("v", span);
                let set = match ty {
                    // (a state list: its own `set`, taking `&self` and a `usize`)
                    Ty::Named(n, _) if n == "SnapshotStateList" => quote_spanned!(span=> #r.set((#i) as usize, #v)),
                    // ((stage 14 LISTS) kt's shared list: its own `set`, taking `&self`)
                    Ty::Named(n, _) if n == "MutableList" => quote_spanned!(span=> #r.set(#i, #v)),
                    _ => quote_spanned!(span=> #kt::KtMutableList::set(&mut #r, #i, #v)),
                };
                quote_spanned!(span=> {
                    let #i = #index;
                    let #v = #kt::KtInc::#f(#kt::KtList::get(&#r, #i));
                    #set;
                })
            }
            // ((stage 16) `a[k]++` of a type with operators `get` and `set` taking a key: `a.set(k, a.get(k).inc())`,
            // the key evaluated once)
            ExprKind::Index { receiver, indices }
                if indices.len() == 1
                    && !matches!(self.peek_ty(receiver), Ty::Named(n, _) if n == "MutableMap" || n == "SnapshotStateMap")
                    && super::expr::keyed_operator(&self.peek_ty(receiver), "get")
                    && super::expr::keyed_operator(&self.peek_ty(receiver), "set") =>
            {
                let key_ty = self.peek_ty(&indices[0]);
                let key = self.value(&indices[0]);
                let el = self.peek_ty(operand);
                self.push_scope();
                let (k, v) = (self.fresh("k", span).to_string(), self.fresh("v", span).to_string());
                self.declare(&k, k.clone(), LocalKind::Val, key_ty);
                self.declare(&v, v.clone(), LocalKind::Val, el);
                let name =
                    |n: &str| Expr { kind: ExprKind::Name(Ident { name: n.into(), backticked: false, loc }), loc };
                let (kn, vn) = (name(&k), name(&v));
                let read = self.operator_call(receiver, "get", &[&kn], loc).ts;
                let set = self.operator_call(receiver, "set", &[&kn, &vn], loc).ts;
                self.pop_scope();
                let (ki, vi) = (ident(&k, span), ident(&v, span));
                quote_spanned!(span=> { let #ki = #key; let #vi = #kt::KtInc::#f(#read); #set; })
            }
            // ((stage 16) what Kotlin can't increment: a map's or a string's element (`m[k]++`: `get` gives a
            // nullable, a string has no `set`), no place — `f()++`, `1++` (VARIABLE_EXPECTED))
            ExprKind::Index { receiver, .. } => {
                let what = if self.peek_ty(receiver) == Ty::String {
                    "a string's character: a `String` can't be changed"
                } else {
                    "a map's value: `m[k]` may be null (`m[k] = (m[k] ?: 0) + 1`)"
                };
                self.error(loc, format!("`++`/`--` can't change {what} (Kotlin's rule)"));
                quote!()
            }
            _ => {
                self.error(loc, "`++`/`--` needs a variable, a property or an element (Kotlin's rule)");
                quote!()
            }
        }
    }

    /// (updater) A public field of the API's struct as a place written in the value itself: a field of a receiver
    /// lent mutably (`maxRetries = 3` in `install(HttpRequestRetry) { }`, `this.method`), or of such a field
    /// (`url.encodedPath` in a request's block) — the API's object the block is given, as Kotlin's receiver is, so a
    /// write reaches it. Its Rust place and type; none for anything else (a local's value is a copy: written, it
    /// would reach no one sharing it, [`Self::assign`]'s error).
    pub(crate) fn field_place(&mut self, e: &Expr) -> Option<(TokenStream, Ty)> {
        // (a field beside methods of its name taking arguments — a request's `url` and `url(…)` —; one a getter
        // shadows isn't among the members)
        let field_of = |owner: &str, kotlin: &str| {
            let mut members = members_of(owner, kotlin);
            members.find(|i| i.has(crate::index::flags::FIELD))
        };
        let span = self.span(e.loc);
        match &e.kind {
            ExprKind::Name(n) if self.local(&n.name).is_none() => {
                let r = self.receivers.iter().rev().find(|r| members_of(&r.ty, &n.name).next().is_some())?.clone();
                let item = field_of(&r.ty, &n.name).filter(|_| r.by_mut)?;
                let r = self.use_receiver(&r);
                let ri = super::names::ident(&r.rust, span);
                let f = ident(item.rust, self.span(n.loc));
                Some((quote_spanned!(span=> #ri.#f), Ty::from_rust(item.ret)))
            }
            ExprKind::Member { receiver, safe: false, name } => {
                let (place, ty) = match &receiver.kind {
                    ExprKind::This { label } => {
                        let r = self.receiver(label.as_ref().map(|l| l.name.as_str())).filter(|r| r.by_mut)?;
                        let ri = super::names::ident(&r.rust, span);
                        (quote_spanned!(span=> (*#ri)), r.value.clone())
                    }
                    _ => self.field_place(receiver)?,
                };
                let item = field_of(ty.owner()?, &name.name)?;
                let f = ident(item.rust, self.span(name.loc));
                Some((quote_spanned!(span=> #place.#f), Ty::from_rust(item.ret)))
            }
            _ => None,
        }
    }

    /// The setter of an implicit receiver's property `kotlin` (`scaleX = 2f` in `graphicsLayer { }`).
    fn receiver_setter(&mut self, kotlin: &str) -> Option<(ImplicitReceiver, proc_macro2::Ident)> {
        let setter = format!("set_{}", snake(kotlin));
        // (a trait's setter too: a scope lent as a trait object, `alpha = 0.5f` in a MutableTransform's block)
        let mut chars = kotlin.chars();
        let kotlin_setter =
            chars.next().map(|c| format!("set{}{}", c.to_uppercase(), chars.as_str())).unwrap_or_default();
        let r = self.receivers.iter().rev().find(|r| {
            crate::index::ITEMS.iter().any(|i| i.owner == r.ty && i.rust == setter)
                || members_of(&r.ty, kotlin).any(|i| i.has(crate::index::flags::SETTER))
                || members_of(&r.ty, &kotlin_setter).any(|i| i.rust == setter && i.params.len() == 1)
        })?;
        let r = r.clone();
        let r = self.use_receiver(&r);
        let span = proc_macro2::Span::call_site();
        Some((r, ident(&setter, span)))
    }

    /// (stage 16) A place reached through a safe call — `a?.b`, `a?.b.c`, `a?.f().b`, `a?.b[i]` —, written by
    /// `write` on the place with its outermost `?.` made a plain `.` on `a`'s value (bound once, lent: a data class's
    /// own `var` is set, not a copy's): `if let Some(a) = &a { … }`, Kotlin's assignment of a safe call doing nothing
    /// where `a` is null. None where the place has no `?.`.
    pub(crate) fn safe_target(
        &mut self,
        target: &Expr,
        loc: Loc,
        write: impl FnOnce(&mut Self, &Expr) -> TokenStream,
    ) -> Option<TokenStream> {
        let (receiver, b, place) = self.split_safe(target, loc)?;
        let span = self.span(loc);
        let rty = self.peek_ty(&receiver);
        let v = self.expr(&receiver).ts;
        let bi = ident(&b, span);
        self.push_scope();
        self.declare(&b, b.clone(), LocalKind::Val, rty.non_null());
        let inner = write(self, &place);
        self.pop_scope();
        Some(if rty.is_nullable() {
            quote_spanned!(span=> if let ::core::option::Option::Some(#bi) = &#v { #inner })
        } else {
            // (`?.` on a value that can't be null: Kotlin's warning, a plain call)
            quote_spanned!(span=> { let #bi = &#v; #inner })
        })
    }

    /// (stage 16) [`Gen::safe_target`] as a value (`val old = a?.b++`): `write`'s value where `a` isn't null, else
    /// null.
    pub(crate) fn safe_value(
        &mut self,
        target: &Expr,
        loc: Loc,
        write: impl FnOnce(&mut Self, &Expr) -> Out,
    ) -> Option<Out> {
        let (receiver, b, place) = self.split_safe(target, loc)?;
        let span = self.span(loc);
        let rty = self.peek_ty(&receiver);
        let v = self.expr(&receiver).ts;
        let bi = ident(&b, span);
        self.push_scope();
        self.declare(&b, b.clone(), LocalKind::Val, rty.non_null());
        let inner = write(self, &place);
        self.pop_scope();
        let ts = inner.ts;
        Some(if rty.is_nullable() {
            Out::plain(
                quote_spanned!(span=> match &#v {
                    ::core::option::Option::Some(#bi) => ::core::option::Option::Some(#ts),
                    ::core::option::Option::None => ::core::option::Option::None,
                }),
                Ty::Nullable(Box::new(inner.ty)),
            )
        } else {
            Out::plain(quote_spanned!(span=> { let #bi = &#v; #ts }), inner.ty)
        })
    }

    /// `target` with its outermost `?.` (along its receivers) made a plain `.` on a fresh local: that `?.`'s receiver,
    /// the local's name, the place.
    pub(crate) fn split_safe(&mut self, target: &Expr, loc: Loc) -> Option<(Expr, String, Expr)> {
        fn find(e: &mut Expr, b: &str) -> Option<Expr> {
            match &mut e.kind {
                ExprKind::Member { receiver, safe, .. } if *safe => {
                    *safe = false;
                    let local = Expr {
                        kind: ExprKind::Name(Ident { name: b.to_string(), backticked: false, loc: receiver.loc }),
                        loc: receiver.loc,
                    };
                    Some(std::mem::replace(&mut **receiver, local))
                }
                ExprKind::Member { receiver, .. } | ExprKind::Index { receiver, .. } => find(receiver, b),
                ExprKind::Call { callee, .. } => find(callee, b),
                ExprKind::Paren(x) => find(x, b),
                _ => None,
            }
        }
        // (found first under a placeholder: no fresh name is taken for a place without `?.`)
        let mut place = target.clone();
        let receiver = find(&mut place, "__kz_safe")?;
        let b = self.fresh("safe", self.span(loc)).to_string();
        let mut place = target.clone();
        find(&mut place, &b);
        Some((receiver, b, place))
    }

    // ---- Locals ------------------------------------------------------------------------------------------------

    fn local_property(&mut self, p: &Property) -> TokenStream {
        let decl = self.local_property_decl(p);
        // Kotlin's `@Suppress("UNUSED_VARIABLE")` (or `"unused"`) on a local: Rust's unused-variable lint is kept quiet
        // for it too (by a use of it), as Kotlin's compiler is.
        if let Binding::Name(n) = &p.binding
            && suppresses_unused(&p.annotations)
        {
            let span = self.span(p.loc);
            let i = self.name_ident(&snake(&n.name), n.loc);
            return quote_spanned!(span=> #decl let _ = &#i;);
        }
        decl
    }

    fn local_property_decl(&mut self, p: &Property) -> TokenStream {
        let span = self.span(p.loc);
        // ((stage 16) what Kotlin's compiler refuses of a local: LOCAL_EXTENSION_PROPERTY, LOCAL_VARIABLE_WITH_GETTER,
        // LOCAL_VARIABLE_WITH_SETTER)
        if let Some(r) = &p.receiver {
            self.error(
                r.loc,
                "a local variable can't be an extension property (Kotlin's rule): declare it at the top level, or \
                 write a local function",
            );
            return quote!();
        }
        if let Some(a) = p.getter.as_ref().or(p.setter.as_ref()) {
            let which = if p.getter.is_some() { "getter" } else { "setter" };
            self.error(
                a.loc,
                format!("a local variable can't have a {which} (Kotlin's rule): write a local function instead"),
            );
            return quote!();
        }
        // ((stage 14 FINAL-T) `lateinit var x: T`: a `kt::KtLateinit` cell, its clones the one variable — a lambda's
        // or an object's capture of it too)
        if p.modifiers.has(ModifierKind::Lateinit) {
            let (Binding::Name(n), true, Some(t), PropertyInit::None) = (&p.binding, p.is_var(), &p.ty, &p.init) else {
                self.error(p.loc, "a `lateinit` local is a `var` with its type and no value");
                return quote!();
            };
            let kt = self.kt(span);
            let rt = self.rust_type(t, super::types::TypePos::Value);
            let ty = self.ty_of(t);
            let rust = snake(&n.name);
            let i = self.name_ident(&rust, n.loc);
            let lit = proc_macro2::Literal::string(&n.name);
            self.declare_at(n, rust, LocalKind::Delegated, ty);
            self.record_mutable(true);
            return quote_spanned!(span=> let #i: #kt::KtLateinit<#rt> = #kt::KtLateinit::new(#lit););
        }
        let mutable = p.is_var();
        match (&p.binding, &p.init) {
            (Binding::Destructure(entries), PropertyInit::Value(init)) => {
                let v = self.value(init);
                let ty = self.peek_ty(init);
                let d = self.fresh("d", span);
                let mut out = quote_spanned!(span=> let #d = #v;);
                for (k, entry) in entries.iter().enumerate() {
                    if entry.name.name == "_" {
                        continue;
                    }
                    let rust = snake(&entry.name.name);
                    let i = self.name_ident(&rust, entry.name.loc);
                    let c = ident(&format!("component{}", k + 1), span);
                    let ety = match (&ty, k) {
                        (Ty::Pair(a, _), 0) => (**a).clone(),
                        (Ty::Pair(_, b), 1) => (**b).clone(),
                        (Ty::Named(n, a), k) if n == "MutableEntry" && k < 2 => {
                            a.get(k).cloned().unwrap_or(Ty::Unknown)
                        }
                        // (a state's value and its setter: `val (checked, onCheckedChange) = remember { … }`)
                        (Ty::Named(n, a), 0) if n == "MutableState" && a.len() == 1 => a[0].clone(),
                        (Ty::Named(n, a), 1) if n == "MutableState" && a.len() == 1 => Ty::Fun(Box::new(FunTy {
                            params: vec![a[0].clone()],
                            ret: Ty::Unit,
                            receiver: None,
                            suspend: false,
                            shared: false,
                        })),
                        _ => entry.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown),
                    };
                    let m = if mutable { quote_spanned!(span=> mut) } else { quote!() };
                    out.extend(quote_spanned!(span=> let #m #i = #d.#c();));
                    // (a state's setter is a cloneable closure, not a `Copy` one: cloned when used as a value —
                    // `onExpandedChange = setExpanded` and `{ setExpanded(false) }` both)
                    let setter = k == 1 && matches!(&ty, Ty::Named(n, _) if n == "MutableState");
                    self.declare_at(&entry.name, rust, if mutable { LocalKind::Var } else { LocalKind::Val }, ety);
                    if setter && let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(&entry.name.name)) {
                        l.shared_closure = true;
                    }
                }
                out
            }
            // ((stage 16) Kotlin's INITIALIZER_REQUIRED_FOR_DESTRUCTURING_DECLARATION; nor can one be delegated)
            (Binding::Destructure(_), init) => {
                let msg = if matches!(init, PropertyInit::Delegate(_)) {
                    "a destructuring declaration can't be delegated (Kotlin's rule): `val (a, b) = value`"
                } else {
                    "a destructuring declaration needs its value (Kotlin's rule): `val (a, b) = value`"
                };
                self.error(p.loc, msg);
                quote!()
            }
            (Binding::Name(n), PropertyInit::Delegate(d)) => {
                // (a declared type is what a `mutableStateOf` it is delegated to holds: `mutable_state_of!` reads it)
                let hint =
                    p.ty.as_ref()
                        .filter(|t| !matches!(self.ty_of(t), Ty::Fun(_)))
                        .map(|t| (self.rust_type(t, super::types::TypePos::Value), self.ty_of(t)));
                let outer = std::mem::replace(&mut self.state_value, hint);
                let v = self.value(d);
                self.state_value = outer;
                // (its declared type what the delegate holds: `var checkedIndex: Int? by remember { mutableStateOf(null)
                // }`, Rust told it where `null` alone can't; a declared function type isn't one Rust can name: the
                // delegate's own)
                let declared = p.ty.as_ref().filter(|t| !matches!(self.ty_of(t), Ty::Fun(_)));
                let (ty, v) = match declared {
                    Some(t) => {
                        let kt = self.kt(span);
                        let rt = self.rust_type(t, super::types::TypePos::Value);
                        (self.ty_of(t), quote_spanned!(span=> #kt::delegate_of::<#rt, _>(#v)))
                    }
                    None => (self.delegate_ty(d), v),
                };
                let rust = snake(&n.name);
                let i = self.name_ident(&rust, n.loc);
                self.declare_at(n, rust, LocalKind::Delegated, ty);
                self.record_mutable(mutable);
                quote_spanned!(span=> let #i = #v;)
            }
            (Binding::Name(n), init) => {
                // ((stage 14 LISTS) a `List<T>` holding a mutable list: a view of that list, `collections`)
                let viewed = self.list_view_type(p.ty.as_ref(), init);
                let declared = viewed.as_ref().or(p.ty.as_ref()).map(|t| (self.ty_of(t), t));
                let rust = snake(&n.name);
                let i = self.name_ident(&rust, n.loc);
                // (a collection held by a `val` is still changed through it: Kotlin's lists are objects; so is a value
                // of a type changed in place — `val path = Path()`, then `path.lineTo(…)`: a `&mut self` method)
                let value_ty = declared.as_ref().map(|d| d.0.clone()).unwrap_or_else(|| match init {
                    PropertyInit::Value(e) => self.peek_ty(e),
                    _ => Ty::Unknown,
                });
                let collection = matches!(value_ty, Ty::List(_) | Ty::Set(_) | Ty::Map(_, _))
                    || matches!(&value_ty, Ty::Named(n, _) if super::resolve::changed_in_place(n));
                let m = if mutable || collection { quote_spanned!(span=> mut) } else { quote!() };
                let declared_rt = match &declared {
                    Some((ty, t)) if !matches!(ty, Ty::Fun(_)) => Some(self.rust_type(t, super::types::TypePos::Value)),
                    _ => None,
                };
                let annot = match &declared_rt {
                    Some(rt) => quote_spanned!(span=> : #rt),
                    None => quote!(),
                };
                // (a drawing object lent mutably held by the `val`: a `&mut` itself, reborrowed where given on)
                let mut lent_mut = false;
                // ((stage 17 K12) a collection literal of the declared element type: of the declared type already)
                let mut literal_typed = false;
                let (value, ty) = match init {
                    PropertyInit::Value(e) => {
                        // (a lambda given a function type: its parameters (and receiver) of that type's, as Kotlin
                        // types them — `val stop: (Animatable<Float, AnimationVector1D>) -> Unit = { it.stop() }`)
                        let declared_fn = p.ty.as_ref().map(|t| self.unaliased(t));
                        let o =
                            match (&e.kind, declared_fn.as_ref().and_then(|t| t.as_function().filter(|_| !t.nullable)))
                            {
                                (ExprKind::Lambda(l), Some(f)) => {
                                    let mut info = self.lambda_info(f, true);
                                    info.typed = true;
                                    Out::plain(self.lambda(l, Some(&info), None), Ty::Unknown)
                                }
                                _ => {
                                    // (a list of a declared type: its elements told it — `val icons: List<ImageVector?> =
                                    // listOf(null, null)`)
                                    // ((stage 17 K12) a view's, a nullable one's too: `expect_elements`)
                                    if let Some((d, _)) = &declared {
                                        let d = d.clone();
                                        literal_typed = self.expect_elements(e, &d);
                                    }
                                    // ((stage 14 WPB) a callable reference: the declared function type's parameters
                                    // tell which overload it names)
                                    let expected = match &declared {
                                        Some((Ty::Fun(f), _)) => Some(f.params.clone()),
                                        _ => None,
                                    };
                                    let outer = std::mem::replace(&mut self.control.expected_fn, expected);
                                    // ((stage 17 K11) `KProperty1<T, V>` or `KFunction1<T, R>`: which of a property
                                    // and a function of one name)
                                    let ref_kind = p.ty.as_ref().and_then(super::types::reflect_kind).map(|(k, _)| k);
                                    let outer_ref = std::mem::replace(&mut self.control.expected_ref, ref_kind);
                                    // ((stage 14 FINAL) a generic call's result bound by the declared type)
                                    // ((stage 14 LISTS) `mapOf(…)` of `Any` values: each made one)
                                    let literal = declared.as_ref().and_then(|(d, _)| {
                                        let d = d.clone();
                                        self.map_literal(e, &d).map(|ts| Out::plain(ts, d))
                                    });
                                    // ((stage 17 K12) an `if`/`when`/`try` of collections of the user's values:
                                    // each branch's value of the declared type — a literal's elements told it)
                                    let branches = matches!(
                                        &e.kind,
                                        ExprKind::If { otherwise: Some(_), .. } | ExprKind::When(_) | ExprKind::Try(_)
                                    );
                                    let branched = match &declared {
                                        Some((d, _)) if branches && self.takes_coerced_elements(d) => {
                                            let d = d.clone();
                                            let i = self.want_ty(d.clone());
                                            let want = Want { to_ty: Some(i), ..Want::default() };
                                            Some(Out::plain(self.value_want(e, want), d))
                                        }
                                        _ => None,
                                    };
                                    let o = match (&declared, literal) {
                                        _ if branched.is_some() => branched.expect("a branched value"),
                                        (_, Some(o)) => o,
                                        (Some((d, _)), None) => self.expecting(e, &d.clone(), |g| g.expr(e)),
                                        (None, None) => self.expr(e),
                                    };
                                    self.control.expected_fn = outer;
                                    self.control.expected_ref = outer_ref;
                                    self.expected_elem = None;
                                    o
                                }
                            };
                        // (a shared closure kept under a declared function type is still one: `val t: (Float) ->
                        // Float = SwipeToDismissBoxDefaults.positionalThreshold`)
                        let ty = match (&declared, &o.ty) {
                            (Some((Ty::Fun(d), _)), Ty::Fun(f)) if f.shared => {
                                let mut d = d.clone();
                                d.shared = true;
                                Ty::Fun(d)
                            }
                            (Some((t, _)), _) => t.clone(),
                            (None, _) => o.ty.clone(),
                        };
                        let wrap = matches!(&declared, Some((Ty::Nullable(_), _)))
                            && o.kind != OutKind::Null
                            && !o.ty.is_nullable()
                            && o.ty != Ty::Unknown;
                        let value_ty = match &declared {
                            Some((d, _)) if literal_typed => super::covariance::with_element_of(&o.ty, d),
                            _ => o.ty.clone(),
                        };
                        lent_mut = o.kind == OutKind::RefMut
                            && matches!(&value_ty, Ty::Named(n, _) if super::types::lent_mut_type(n));
                        let v = self.finish(o, Want::default(), e.loc);
                        // ((stage 20) an integer of another integer type than the declared one — `val n: Int =
                        // text.length` of a `usize`, `val id: Long = prompt.requestId` of a `u64` —: converted as
                        // `int_convert` does, never cut silently; an `Int` literal is of the declared type as it is)
                        let v = match &declared {
                            Some((d, _)) if !matches!(&e.kind, ExprKind::Number(n) if n.kind == NumberKind::Int) => {
                                self.int_convert(v.clone(), &value_ty, &d.non_null(), span).unwrap_or(v)
                            }
                            _ => v,
                        };
                        // ((stage 14 WPA) a case of a sealed class, a class's value of an interface or of `Any`: the
                        // declared type's — `val r: Outcome<Int> = Outcome.Failure("x")`)
                        // (an interface's or open class's shared object: `as_declared`'s `Rc::new`)
                        // ((stage 14 LISTS) a mutable collection of a read-only type, a list of a view: `collections`)
                        // ((stage 17 K12) a collection, a pair, a function of narrower elements: `covariance`)
                        if let Some((d, _)) = &declared
                            && ((!matches!(d, Ty::Fun(_))
                                && (super::hierarchy::is_any(&d.non_null())
                                    || self.sealed_of(&d.non_null()).is_some()
                                    // ((stage 18) an API class's value of its API interface: `val e: Effect = Crop(…)`)
                                    || matches!((value_ty.non_null(), d.non_null()), (Ty::Named(f, _), Ty::Named(t, _))
                                        if self.api_converts(&f, &t))
                                    || self.collection_coerces(&value_ty, d)
                                    || self.variance_adapts(&value_ty, d)))
                                || self.covariant(&value_ty, d))
                            && self.coerces(&value_ty, d)
                        {
                            let v = self.coerce(v, &value_ty, d, span);
                            (quote_spanned!(span=> = #v), ty)
                        } else {
                            let v = match &declared_rt {
                                Some(rt) => self.as_declared(v, &value_ty, rt, span),
                                None => v,
                            };
                            let v = if wrap { quote_spanned!(span=> ::core::option::Option::Some(#v)) } else { v };
                            (quote_spanned!(span=> = #v), ty)
                        }
                    }
                    PropertyInit::None => {
                        if declared.is_none() {
                            self.error(n.loc, format!("`{}` needs a type or a value", n.name));
                        }
                        (quote!(), declared.as_ref().map(|d| d.0.clone()).unwrap_or(Ty::Unknown))
                    }
                    PropertyInit::Delegate(_) => unreachable!(),
                };
                // (a shared closure an API gave, an `Rc`: cloned when used as a value; (WP4a: scaffold) so is a lambda
                // kept in a `val`, a closure moving its captures in — Kotlin's function value, given to several
                // parameters: `val onRefresh: () -> Unit = { … }` an action's `onClick` and the box's `onRefresh`)
                // ((stage 20) an annotated one too, `val bar = @Kompozable { … }`: its type is told now, a function's)
                let lambda_value =
                    matches!(init, PropertyInit::Value(e) if matches!(unwrapped(e).kind, ExprKind::Lambda(_)));
                let shared_closure = matches!(&ty, Ty::Fun(f) if f.shared) || lambda_value;
                let deferred = !mutable && matches!(init, PropertyInit::None);
                // ((stage 14 WPB) a `var` a kept lambda or a local function assigns: a shared cell, `capture`; (stage
                // 20) a `val` whose object one changes in place too)
                if self.is_shared_var(n.loc) && !value.is_empty() {
                    let kt = self.kt(span);
                    let v: TokenStream = value.into_iter().skip(1).collect();
                    let cell = match &declared_rt {
                        Some(rt) => quote_spanned!(span=> #kt::Ref::<#rt>::new(#v)),
                        None => quote_spanned!(span=> #kt::Ref::new(#v)),
                    };
                    self.declare_at(n, rust, LocalKind::Delegated, ty);
                    return quote_spanned!(span=> let #i = #cell;);
                }
                self.declare_at(n, rust, if mutable { LocalKind::Var } else { LocalKind::Val }, ty);
                if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(&n.name)) {
                    l.shared_closure = shared_closure;
                    l.deferred = deferred;
                    l.mut_ref = lent_mut;
                }
                // (a `&mut` held is changed through without being `mut` itself; a declared type is the value's)
                let (m, annot) = if lent_mut { (quote!(), quote!()) } else { (m, annot) };
                quote_spanned!(span=> let #m #i #annot #value;)
            }
        }
    }

    /// What a delegate's reads give (`remember { mutableStateOf(0) }` → an `Int`).
    pub(crate) fn delegate_ty(&self, d: &Expr) -> Ty {
        match &d.kind {
            ExprKind::Call { callee, args, trailing_lambda, type_args } => {
                let name = match &callee.kind {
                    ExprKind::Name(n) => n.name.as_str(),
                    ExprKind::Member { name, .. } => name.name.as_str(),
                    _ => "",
                };
                // (a state's type argument where written: `mutableStateOf<Animatable<Dp, …>?>(null)`)
                if let Some(crate::ast::TypeArg::Type { ty: t, .. }) =
                    type_args.first().filter(|_| matches!(name, "mutableStateOf" | "mutableStateListOf"))
                {
                    return self.ty_of(t);
                }
                // ((stage 15 closing) a saved state's and a lazy value's: what their block gives — their other
                // arguments are a key, a serializer, a thread safety mode, not the value: `saved(key = "k") { … }`)
                if matches!(name, "saved" | "lazy")
                    && let Some(l) = trailing_lambda.as_deref().or_else(|| {
                        args.iter().find_map(|a| match &a.value.kind {
                            ExprKind::Lambda(l) if a.name.as_ref().is_none_or(|n| n.name == "init") => Some(l),
                            _ => None,
                        })
                    })
                {
                    return self.peek_block(&l.body);
                }
                match name {
                    "mutableStateOf"
                    | "mutableIntStateOf"
                    | "mutableFloatStateOf"
                    | "mutableLongStateOf"
                    | "mutableDoubleStateOf"
                    | "derivedStateOf"
                    | "lazy"
                    // ((stage 14 WPB) a saved state's delegate: what its block gives)
                    | "saved"
                    | "rememberUpdatedState"
                    | "mutableStateListOf" => {
                        if let Some(a) = args.first() {
                            return self.peek_ty(&a.value);
                        }
                        if let Some(l) = trailing_lambda {
                            return self.peek_block(&l.body);
                        }
                        Ty::Unknown
                    }
                    // ((stage 14 FINAL) a saved state's: `handle.saveable { mutableStateOf(true) }`)
                    "remember" | "rememberSaveable" | "saveable" => match trailing_lambda {
                        Some(l) => match l.body.stmts.last() {
                            Some(Stmt { kind: StmtKind::Expr(e), .. }) => self.delegate_ty(e),
                            _ => Ty::Unknown,
                        },
                        None => Ty::Unknown,
                    },
                    // (any other call giving a state — `animateFloatAsState(…)`, `transition.animateDp { … }`,
                    // `rememberInfiniteTransition().animateFloat(…)` —: what the state holds)
                    _ => state_value_ty(&self.peek_ty(d)),
                }
            }
            _ => state_value_ty(&self.peek_ty(d)),
        }
    }

    // ---- Assignments -------------------------------------------------------------------------------------------

    /// (stage 17 K7) The value of a compound assignment (`x += v`) to a place of the number type `place`: an integer
    /// literal to a float place a float literal, a number of a narrower type made the place's (Kotlin's `Long += Int`,
    /// `Float -= Int`, the operator's result the place's type).
    fn compound_value(&mut self, value: &Expr, place: &Ty) -> TokenStream {
        if place.is_float()
            && let Some(n) = int_lit(value)
        {
            return self.number(n, value.loc, true).ts;
        }
        let v = self.value(value);
        let from = self.peek_ty(value);
        // ((stage 20) an integer of another integer type, `total += part.size` of a `usize`: converted as
        // `int_convert` does, checked where not every value fits)
        if int_lit(value).is_none()
            && from != *place
            && let Some(ts) = self.int_convert(v.clone(), &from, place, self.span(value.loc))
        {
            return ts;
        }
        if int_lit(value).is_none() && super::expr::wider_number(place, &from).as_ref() == Some(place) {
            let span = self.span(value.loc);
            let t = self.rust_of_ty(place, span);
            let v = super::cast_operand(v);
            return quote_spanned!(span=> (#v as #t));
        }
        v
    }

    pub(crate) fn assign(&mut self, target: &Expr, op: AssignOp, value: &Expr, loc: Loc) -> TokenStream {
        // ((stage 16) `(x) = v`: Kotlin's parenthesized assignable expression is the place inside)
        if let ExprKind::Paren(inner) = &target.kind {
            return self.assign(inner, op, value, loc);
        }
        // ((stage 16) `a?.b = v`, `a?.b += v`, `a?.b[i] = v`: nothing — `v` not evaluated — where `a` is null)
        if let Some(ts) = self.safe_target(target, loc, |g, t| g.assign(t, op, value, loc)) {
            let span = self.span(loc);
            return quote_spanned!(span=> #ts;);
        }
        // ((stage 14 WPB) an operator function of the user: `a += b`, `a[i] = v`)
        if let Some(ts) = self.user_assign(target, op, value, loc) {
            return ts;
        }
        // ((stage 14 LISTS) `+=`/`-=` of a shared mutable collection: Kotlin's `plusAssign`/`minusAssign`, changing it)
        if let Some(ts) = self.collection_assign(target, op, value, loc) {
            return ts;
        }
        // ((stage 20) `+=`/`-=` of a read-only collection's `var`: Kotlin's `a = a + b`, a new collection)
        if let Some(bop) = super::operators::compound(op).filter(|b| matches!(b, BinaryOp::Add | BinaryOp::Sub))
            && matches!(self.peek_ty(target), Ty::List(_) | Ty::Set(_) | Ty::Map(..))
        {
            let sum = Expr {
                kind: ExprKind::Binary { op: bop, lhs: Box::new(target.clone()), rhs: Box::new(value.clone()) },
                loc,
            };
            return self.assign(target, AssignOp::Assign, &sum, loc);
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        // `target op value` as the new value (`x + v`), its read written by `read`.
        let combined = |me: &mut Self, read: TokenStream, read_ty: &Ty| -> TokenStream {
            let v = if op == AssignOp::Assign
                && read_ty.is_float()
                && let Some(n) = int_lit(value)
            {
                me.number(n, value.loc, true).ts
            } else if op == AssignOp::Assign && read_ty.is_nullable() {
                // (a value to a nullable place: in `Some` unless it is nullable itself)
                me.value_want(value, Want { some: true, ..Want::default() })
            } else if op == AssignOp::Assign {
                me.value(value)
            } else {
                me.compound_value(value, read_ty)
            };
            match op {
                // (a case of a sealed class, a class's value of an interface: the place's type's, stage 14 WPA)
                // (a `String` place given an API's text, `&str` — `line = processor.apply(commands).text` —: owned;
                // `String::from` of a `String` is itself)
                AssignOp::Assign
                    if *read_ty == Ty::String
                        && (matches!(value.kind, ExprKind::Member { .. })
                            || matches!(&value.kind, ExprKind::Call { callee, .. }
                                if matches!(callee.kind, ExprKind::Member { .. }))) =>
                {
                    let from = me.peek_ty(value);
                    let v = me.coerce(v, &from, read_ty, span);
                    quote_spanned!(span=> ::std::string::String::from(#v))
                }
                // ((updater) an integer of another integer type than the place's — `maxFrameSize = 1L shl 20` of a
                // `u64` —: converted as `int_convert` does, checked where not every value fits; an `Int` literal is of
                // the place's type as it is)
                AssignOp::Assign
                    if int_lit(value).is_none()
                        && !read_ty.is_nullable()
                        && me.peek_ty(value) != *read_ty
                        && int_conversion(&me.peek_ty(value), read_ty).is_some() =>
                {
                    let from = me.peek_ty(value);
                    me.int_convert(v.clone(), &from, read_ty, span).unwrap_or(v)
                }
                AssignOp::Assign => {
                    let from = me.peek_ty(value);
                    me.coerce(v, &from, read_ty, span)
                }
                AssignOp::Add if read_ty.is_string() || me.peek_ty(value).is_string() && !read_ty.is_number() => {
                    let piece = me.expr(value).ts;
                    quote_spanned!(span=> #kt::template!(#read, #piece))
                }
                AssignOp::Add => quote_spanned!(span=> #read + #v),
                AssignOp::Sub => quote_spanned!(span=> #read - #v),
                AssignOp::Mul => quote_spanned!(span=> #read * #v),
                AssignOp::Div => quote_spanned!(span=> #read / #v),
                AssignOp::Rem => quote_spanned!(span=> #read % #v),
            }
        };
        match &target.kind {
            ExprKind::Name(n) => {
                if let Some(l) = self.local(&n.name) {
                    let i = ident(&l.rust, self.span(n.loc));
                    match l.kind {
                        LocalKind::Delegated => {
                            let read = quote_spanned!(span=> #kt::KtDelegate::get_value(&#i));
                            let v = combined(self, read, &l.ty);
                            return quote_spanned!(span=> #kt::KtMutableDelegate::set_value(&#i, #v););
                        }
                        // (a `val` declared without a value takes its one value here: rustc checks it is given once,
                        // as Kotlin does)
                        LocalKind::Val if l.deferred && op == AssignOp::Assign => {}
                        LocalKind::Val | LocalKind::Param | LocalKind::LambdaParam => {
                            self.error(target.loc, format!("`{}` is a `val`: it can't be assigned", n.name));
                            return quote!();
                        }
                        // ((stage 14 WPB) assigned from a kept lambda: shared, `capture`)
                        LocalKind::Var => self.note_assigned(&l),
                    }
                    if op == AssignOp::Assign || l.ty.is_string() {
                        let v = combined(self, quote!(#i), &l.ty);
                        return quote_spanned!(span=> #i = #v;);
                    }
                    let v = self.compound_value(value, &l.ty);
                    return match op {
                        AssignOp::Add => quote_spanned!(span=> #i += #v;),
                        AssignOp::Sub => quote_spanned!(span=> #i -= #v;),
                        AssignOp::Mul => quote_spanned!(span=> #i *= #v;),
                        AssignOp::Div => quote_spanned!(span=> #i /= #v;),
                        _ => quote_spanned!(span=> #i %= #v;),
                    };
                }
                // ((stage 17 K7) a `val` declared without a value: given it by its class's initializers only)
                if !self.control.initializing
                    && self
                        .receivers
                        .iter()
                        .any(|r| self.classes.deferred_vals.contains(&(r.ty.clone(), n.name.clone())))
                {
                    self.error(
                        target.loc,
                        format!(
                            "`{}` is a `val`: it is given its value in its class's initializers only (Kotlin's rule)",
                            n.name
                        ),
                    );
                    return quote!();
                }
                if let Some((r, setter)) = self.receiver_setter(&n.name) {
                    let ri = crate::codegen::names::ident(&r.rust, span);
                    let setter = proc_macro2::Ident::new(&setter.to_string(), self.span(n.loc));
                    let read_ty = self.peek_ty(target);
                    let read = if op == AssignOp::Assign { quote!() } else { self.expr(target).ts };
                    let v = combined(self, read, &read_ty);
                    return quote_spanned!(span=> #ri.#setter(#v););
                }
                // ((updater) a field of the API's object a block is lent, `maxRetries = 3`: set in place)
                if let Some((place, ty)) = self.field_place(target) {
                    let v = combined(self, place.clone(), &ty);
                    return quote_spanned!(span=> #place = #v;);
                }
                // ((stage 14 WPB) a top-level `var`)
                if let Some(ts) = self.file_var_assign(n, op, value, loc) {
                    return ts;
                }
                if self.file.vals.contains_key(&n.name) {
                    self.error(target.loc, format!("`{}` is a `val`: it can't be assigned", n.name));
                    return quote!();
                }
                self.error(target.loc, format!("`{}` isn't a local or a property here", n.name));
                quote!()
            }
            ExprKind::Member { receiver, name, .. } => {
                // ((stage 17 K7) `this.x = …` of a `val` declared without a value: in its class's initializers only)
                if let Some(owner) = self.peek_ty(receiver).owner()
                    && self.classes.deferred_vals.contains(&(owner.to_string(), name.name.clone()))
                    && (!self.control.initializing || !matches!(receiver.kind, ExprKind::This { .. }))
                {
                    self.error(
                        target.loc,
                        format!(
                            "`{}` is a `val`: it is given its value in its class's initializers only (Kotlin's rule)",
                            name.name
                        ),
                    );
                    return quote!();
                }
                // ((updater) a field of the API's object a block is lent, `this.url.encodedPath = "/a"`: set in place)
                if let Some((place, ty)) = self.field_place(target) {
                    let v = combined(self, place.clone(), &ty);
                    return quote_spanned!(span=> #place = #v;);
                }
                // ((stage 20) a public field of the API's struct elsewhere: read only — the struct is a value, copied
                // where Kotlin shares an object, a write of its field reaching no one)
                if let Some(owner) = self.peek_ty(receiver).owner()
                    && members_of(owner, &name.name).any(|i| i.has(crate::index::flags::FIELD))
                {
                    self.error(
                        name.loc,
                        format!(
                            "`{}` is a field of `{owner}`, a Rust value copied where Kotlin shares an object: it is read, \
                             not written (make a new `{owner}` with the value)",
                            name.name
                        ),
                    );
                    return quote!();
                }
                let setter = ident(&format!("set_{}", snake(&name.name)), self.span(name.loc));
                let read_ty = self.peek_ty(target);
                // (a property of an API type taking a function — `state.onValueChange = { … }`, a nullable callback
                // `Option<Rc<dyn Fn(f32)>>` —: its setter called as a call is, the lambda made what it takes)
                let kotlin_setter = format!("set{}{}", name.name[..1].to_uppercase(), &name.name[1..]);
                let takes_function = self.peek_ty(receiver).owner().is_some_and(|o| {
                    members_of(o, &kotlin_setter).any(|i| i.params.len() == 1 && i.params[0].lambda.is_some())
                });
                // ((stage 18) a property of an API object Rust has as a type's associated functions —
                // `KompozFoundationFlags.isInheritedTextStyleEnabled = true` —: its setter called on the type)
                let static_setter = matches!(&receiver.kind, ExprKind::Name(n)
                if !self.is_local(&n.name)
                    && lookup(&kotlin_setter).iter().any(|i| {
                        i.owner == n.name.as_str()
                            && i.kind == crate::index::Kind::Function
                            && i.receiver == crate::index::Receiver::None
                            && i.params.len() == 1
                    }));
                if op == AssignOp::Assign && (takes_function || static_setter) {
                    let call = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(Expr {
                                kind: ExprKind::Member {
                                    receiver: Box::new(receiver.as_ref().clone()),
                                    safe: false,
                                    name: Ident { name: kotlin_setter, backticked: false, loc: name.loc },
                                },
                                loc: target.loc,
                            }),
                            type_args: Vec::new(),
                            args: vec![Arg { name: None, spread: false, value: value.clone(), loc: value.loc }],
                            trailing_lambda: None,
                        },
                        loc,
                    };
                    let c = self.expr(&call).ts;
                    return quote_spanned!(span=> #c;);
                }
                let recv = self.expr(receiver);
                if op == AssignOp::Assign {
                    let r = recv.ts;
                    // (a value that isn't null to a nullable property — `where.value = it` of a
                    // `MutableState<LayoutCoordinates?>` —: Kotlin's `T` to its `T?`)
                    let value_ty = self.peek_ty(value);
                    let v = self.value(value);
                    let v = if read_ty.is_nullable()
                        && !value_ty.is_nullable()
                        && value_ty != Ty::Unknown
                        && !matches!(value.kind, ExprKind::Null)
                    {
                        quote_spanned!(span=> ::core::option::Option::Some(#v))
                    } else {
                        // ((stage 17 K7) and a value of another type it is — a mutable list to a `List` property, a
                        // class's object to its interface's —, as `x = v` makes it)
                        self.coerce(v, &value_ty, &read_ty, span)
                    };
                    return quote_spanned!(span=> #r.#setter(#v););
                }
                let o = self.fresh("o", span);
                let r = recv.ts;
                let read = self.property_read(Out::plain(quote!(#o), recv.ty), name, target.loc).ts;
                let v = combined(self, read, &read_ty);
                quote_spanned!(span=> { let #o = &#r; #o.#setter(#v); })
            }
            // (Kotlin's `operator fun set` of an API type taking a key: its `set` — `state[key] = value` of a
            // MutableStyleState)
            ExprKind::Index { receiver, indices }
                if op == AssignOp::Assign && super::expr::keyed_operator(&self.peek_ty(receiver), "set") =>
            {
                let mut values: Vec<&Expr> = indices.iter().collect();
                values.push(value);
                let call = self.operator_call(receiver, "set", &values, target.loc).ts;
                quote_spanned!(span=> #call;)
            }
            ExprKind::Index { receiver, indices } => {
                let ty = self.peek_ty(receiver);
                let r = self.expr(receiver).ts;
                // ((stage 17 K10) a map's key of a class where it holds its open class's shared objects: that object)
                let key = self.map_key_ty(&ty);
                let idx: Vec<TokenStream> = indices.iter().map(|i| self.held_value(i, key.clone())).collect();
                // ((stage 20) a list's index of another of Rust's integer types: Kotlin's `Int`, `int_index`)
                let idx: Vec<TokenStream> = if key.is_none()
                    && !matches!(&ty, Ty::Named(n, _) if n == "SnapshotStateList" || n == "SnapshotStateMap")
                {
                    idx.into_iter().zip(indices).map(|(a, i)| self.int_index(a, i, span)).collect()
                } else {
                    idx
                };
                let read_ty = ty.element();
                let read = if op == AssignOp::Assign { quote!() } else { self.expr(target).ts };
                let v = combined(self, read, &read_ty);
                match ty {
                    Ty::Map(_, _) => quote_spanned!(span=> #r.set(#(#idx,)* #v);),
                    // (a state list: its own `set`, taking `&self` and a `usize`)
                    Ty::Named(n, _) if n == "SnapshotStateList" => {
                        quote_spanned!(span=> #r.set(#((#idx) as usize,)* #v);)
                    }
                    // ((stage 14 FINAL) a state map: its own `put`, taking `&self`)
                    Ty::Named(n, _) if n == "SnapshotStateMap" => quote_spanned!(span=> #r.put(#(#idx,)* #v);),
                    // ((stage 14 LISTS) kt's shared list or map: its own `set`, taking `&self`)
                    Ty::Named(n, _) if n == "MutableList" || n == "MutableMap" => {
                        quote_spanned!(span=> #r.set(#(#idx,)* #v);)
                    }
                    _ => quote_spanned!(span=> #kt::KtMutableList::set(&mut #r, #(#idx,)* #v);),
                }
            }
            // ((stage 16) Kotlin's VARIABLE_EXPECTED: `this = …`, `f() = …`, `x!! = …` are no places)
            _ => {
                self.error(
                    target.loc,
                    "this can't be assigned (Kotlin's rule): a variable, a property or an element (`a[i]`) can",
                );
                quote!()
            }
        }
    }

    // ---- Loops -------------------------------------------------------------------------------------------------

    fn for_loop(
        &mut self,
        label: Option<&Ident>,
        binding: &Binding,
        ty: Option<&Type>,
        iterable: &Expr,
        body: &Block,
        loc: Loc,
    ) -> TokenStream {
        let span = self.span(loc);
        let kt = self.kt(span);
        let l = self.label(label);
        let it_ty = self.peek_ty(iterable);
        // ((stage 14 WPD) a channel's elements, suspending for each until it is closed: Kotlin's ChannelIterator)
        if let Ty::Named(n, args) = &it_ty
            && n == "Channel"
            && self.in_async
            && let Binding::Name(name) = binding
        {
            let ch = self.expr(iterable).ts;
            let elem = ty.map(|t| self.ty_of(t)).or_else(|| args.first().cloned()).unwrap_or(Ty::Unknown);
            self.push_scope();
            let rust = snake(&name.name);
            let i = self.name_ident(&rust, name.loc);
            self.declare_at(name, rust, LocalKind::Val, elem);
            let cx = LoopCx { label: label.map(|l| l.name.clone()), ..Default::default() };
            let named = cx.named.clone();
            self.loops.push(cx);
            let b = self.block_inner(body, Tail::Unit);
            self.loops.pop();
            self.pop_scope();
            let l = if l.is_empty() { self.loop_label(None, &named, span) } else { l };
            let c = self.fresh("channel", span);
            return quote_spanned! {span=>
                let #c = ::core::clone::Clone::clone(&#ch);
                #l while let ::core::option::Option::Some(#i) = #c.receive().await { #b }
            };
        }
        let is_range = matches!(it_ty, Ty::Range(_))
            || matches!(&iterable.kind, ExprKind::Infix { name, .. } if matches!(name.name.as_str(), "until" | "downTo" | "step"))
            || matches!(&iterable.kind, ExprKind::Binary { op: BinaryOp::RangeTo | BinaryOp::RangeUntil, .. });
        let iter = if is_range {
            self.value(iterable)
        } else if it_ty == Ty::String {
            // (a text's characters: Kotlin's `for (c in text)` over a CharSequence)
            let o = self.expr(iterable).ts;
            quote_spanned!(span=> ::core::primitive::str::chars(&#o).collect::<::std::vec::Vec<char>>())
        } else if matches!(&it_ty, Ty::Named(n, _) if n == "MutableMap" || n == "SnapshotStateMap") {
            // ((stage 16 K4) a mutable map's entries, Kotlin's `MutableEntry`s of it)
            let o = self.expr(iterable).ts;
            quote_spanned!(span=> (#o).entry_list())
        } else if matches!(&it_ty, Ty::Map(..)) || matches!(&it_ty, Ty::Named(n, _) if n == "MapView") {
            // ((stage 16 K3) a map's entries, pairs)
            let o = self.expr(iterable).ts;
            quote_spanned!(span=> #kt::KtMapExt::entries(&#o))
        } else {
            let o = self.expr(iterable).ts;
            quote_spanned!(span=> #kt::KtIterable::kt_iter(&#o))
        };
        let elem = match ty {
            Some(t) => self.ty_of(t),
            None => it_ty.element(),
        };
        self.push_scope();
        let (pat, unpack) = match binding {
            Binding::Name(n) => {
                let rust = snake(&n.name);
                let i = self.name_ident(&rust, n.loc);
                self.declare_at(n, rust, LocalKind::Val, elem);
                (quote!(#i), quote!())
            }
            Binding::Destructure(entries) => {
                let d = self.fresh("d", span);
                let mut unpack = TokenStream::new();
                for (k, e) in entries.iter().enumerate() {
                    if e.name.name == "_" {
                        continue;
                    }
                    let rust = snake(&e.name.name);
                    let i = self.name_ident(&rust, e.name.loc);
                    let c = ident(&format!("component{}", k + 1), span);
                    unpack.extend(quote_spanned!(span=> let #i = #d.#c();));
                    let ety = match (&elem, k) {
                        (Ty::Pair(a, _), 0) => (**a).clone(),
                        (Ty::Pair(_, b), 1) => (**b).clone(),
                        (Ty::Named(n, args), 1) if n == "IndexedValue" => args.first().cloned().unwrap_or(Ty::Unknown),
                        (Ty::Named(n, _), 0) if n == "IndexedValue" => Ty::Int,
                        _ => Ty::Unknown,
                    };
                    self.declare_at(&e.name, rust, LocalKind::Val, ety);
                }
                (quote!(#d), unpack)
            }
        };
        let cx = LoopCx { label: label.map(|l| l.name.clone()), ..Default::default() };
        let named = cx.named.clone();
        self.loops.push(cx);
        let b = self.block_inner(body, Tail::Unit);
        self.loops.pop();
        self.pop_scope();
        let l = if l.is_empty() { self.loop_label(None, &named, span) } else { l };
        quote_spanned!(span=> #l for #pat in #iter { #unpack #b })
    }

    /// A loop's label: Kotlin's, or the one a jump from a lambda written as a loop inside gave it (`jumps`).
    pub(crate) fn loop_label(
        &self,
        label: Option<&Ident>,
        named: &std::rc::Rc<std::cell::RefCell<Option<String>>>,
        span: proc_macro2::Span,
    ) -> TokenStream {
        match (label, named.borrow().as_ref()) {
            (Some(_), _) => self.label(label),
            (None, Some(n)) => {
                let lt = super::lifetime(n, span);
                quote!(#lt:)
            }
            (None, None) => quote!(),
        }
    }

    /// `do { body } while (condition)`: `loop { body; if !condition { break } }` (the body's locals seen by the
    /// condition, as Kotlin's are); with a `continue` in it, the body is a labeled block it leaves.
    fn do_while(&mut self, label: Option<&Ident>, body: &Block, condition: &Expr, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        let has_continue = continues(&body.stmts);
        let body_label = has_continue.then(|| self.counter_label());
        let cx = LoopCx { label: label.map(|l| l.name.clone()), body_label: body_label.clone(), ..Default::default() };
        let named = cx.named.clone();
        self.loops.push(cx);
        self.push_scope();
        let b = self.stmts(&body.stmts, Tail::Unit);
        self.loops.pop();
        let l = self.loop_label(label, &named, span);
        let c = self.value(condition);
        self.pop_scope();
        match body_label {
            Some(bl) => {
                let lt = super::lifetime(&bl, span);
                quote_spanned!(span=> #l loop { #lt: { #b } if !(#c) { break; } })
            }
            None => quote_spanned!(span=> #l loop { #b if !(#c) { break; } }),
        }
    }

    fn counter_label(&mut self) -> String {
        let i = self.fresh("body", proc_macro2::Span::call_site());
        i.to_string()
    }

    /// `return`, `break`, `continue` (labeled or not).
    pub(crate) fn jump(&mut self, e: &Expr) -> TokenStream {
        let span = self.span(e.loc);
        match &e.kind {
            ExprKind::Return { label, value } => {
                // ((stage 14 WPB) `return@forEach` of a lambda written as a loop: its next turn, `jumps`)
                if let Some(l) = label
                    && let Some(t) = self.lowered_loop(&l.name)
                {
                    if value.is_some() {
                        self.error(e.loc, format!("`return@{}` gives nothing (its lambda gives `Unit`)", l.name));
                    }
                    return self.loop_jump_tokens(t, false, None, span);
                }
                // (the lambda it returns from: the function, depth 0, or the one labeled)
                let depth = match label {
                    None => 0,
                    Some(l) => match self.lambdas.iter().rposition(|c| c.labels.contains(&l.name)) {
                        Some(j) => j + 1,
                        None => {
                            self.error(e.loc, format!("no lambda labeled `{}` around it", l.name));
                            return quote_spanned!(span=> ::core::unreachable!());
                        }
                    },
                };
                if depth < self.lambdas.len() {
                    // ((stage 14 WPB) out of an inline lambda written as a loop: `jumps`)
                    self.control.escaped = true;
                    // ((stage 14 FINAL) out of any inline function's lambda: `jumps`)
                    let want = match depth {
                        0 => Want {
                            some: self.fun.nullable_result,
                            shared: self.fun.shared_result,
                            result: true,
                            ..Want::default()
                        },
                        d => self.lambdas[d - 1].result,
                    };
                    let v = value.as_ref().map(|v| self.value_want(v, want));
                    return match self.leave_return(depth, v, e.loc) {
                        Some(ts) => ts,
                        None => self.no_inline_call(e.loc, "`return`"),
                    };
                }
                match value {
                    Some(v) => {
                        let want = match self.lambdas.last() {
                            Some(l) => l.result,
                            None => Want {
                                some: self.fun.nullable_result,
                                shared: self.fun.shared_result,
                                result: true,
                                ..Want::default()
                            },
                        };
                        // ((stage 14 FINAL) a nullable local `var` returned where the result isn't: Kotlin's smart cast
                        // of it after a non-null value was assigned (`navigator = remember…(); return navigator`),
                        // which its compiler proved)
                        let smart_cast = self.lambdas.is_empty()
                            && !self.fun.nullable_result
                            && self
                                .fun
                                .result
                                .as_ref()
                                .is_some_and(|r| !r.is_nullable() && *r != Ty::Unit && !r.is_vague())
                            && matches!(&v.kind, ExprKind::Name(n)
                                if self.local(&n.name).is_some_and(|l| l.ty.is_nullable() && matches!(l.kind, LocalKind::Var | LocalKind::Delegated)));
                        let v = self.value_want(v, want);
                        let v = if smart_cast {
                            let kt = self.kt(span);
                            quote_spanned!(span=> #kt::not_null(#v))
                        } else {
                            v
                        };
                        self.return_tokens(Some(v), span)
                    }
                    None => self.return_tokens(None, span),
                }
            }
            ExprKind::Break { label } | ExprKind::Continue { label } => {
                let is_break = matches!(e.kind, ExprKind::Break { .. });
                let inside = self.lambdas.last().map_or(0, |l| l.loops);
                // ((stage 14 WPB) not a lambda's loop: Kotlin's loop around it)
                let target = match label {
                    None => self.loops.iter().rposition(|x| x.lowered.is_none()),
                    Some(l) => self.loops.iter().rposition(|x| x.label.as_deref() == Some(l.name.as_str())),
                };
                let Some(t) = target.filter(|t| *t >= inside) else {
                    if let Some(t) = target {
                        self.control.escaped = true;
                        // ((stage 14 FINAL) out of an inline function's lambda: `jumps`)
                        return match self.leave_loop(t, is_break, label.as_ref(), e.loc) {
                            Some(ts) => ts,
                            None => self.no_inline_call(e.loc, if is_break { "`break`" } else { "`continue`" }),
                        };
                    }
                    return match label {
                        Some(l) => {
                            self.error(e.loc, format!("no loop labeled `{}` around it", l.name));
                            quote!()
                        }
                        // ((stage 16) Kotlin's BREAK_OR_CONTINUE_OUTSIDE_A_LOOP: a lambda's body isn't the loop's)
                        None => {
                            let what = if is_break { "`break`" } else { "`continue`" };
                            self.error(
                                e.loc,
                                format!(
                                    "{what} is only allowed inside a loop (Kotlin's rule){}",
                                    if self.lambdas.is_empty() { "" } else { ": no loop around this lambda" }
                                ),
                            );
                            quote_spanned!(span=> ::core::unreachable!())
                        }
                    };
                };
                // (out of a `try` body's closure too: see `exceptions`)
                self.loop_jump_tokens(t, is_break, label.as_ref(), span)
            }
            _ => unreachable!(),
        }
    }

    /// (stage 16) A jump out of a lambda no call around it runs in place (each lambda given to a call, an operator or
    /// an infix function lands its jumps there, `jumps`): Kotlin's NOT_ALLOWED / BREAK_OR_CONTINUE_JUMPS_ACROSS_FUNCTION
    /// _BOUNDARY.
    fn no_inline_call(&mut self, loc: Loc, what: &str) -> TokenStream {
        self.error(
            loc,
            format!(
                "{what} isn't allowed here: no inline function's call around it runs this lambda (Kotlin jumps out of \
                 an inline function's lambda only)"
            ),
        );
        let span = self.span(loc);
        quote_spanned!(span=> ::core::unreachable!())
    }

    // ---- if / when ---------------------------------------------------------------------------------------------

    /// `if (condition) then else otherwise`: a smart cast for `x != null` (`x == null`) on a local makes it
    /// `if let Some(x) = x.clone()`.
    pub(crate) fn if_expr(
        &mut self,
        condition: &Expr,
        then: &Block,
        otherwise: Option<&Block>,
        tail: Tail,
        loc: Loc,
    ) -> Out {
        let span = self.span(loc);
        let (ty, tail, shared) = if matches!(tail, Tail::Unit) {
            (Ty::Unit, tail, None)
        } else {
            let a = self.peek_block(then);
            match otherwise {
                Some(o) => {
                    let tys = [a, self.peek_block(o)];
                    self.joined(&tys, tail)
                }
                None => (Ty::Unit, tail, None),
            }
        };
        let tail = if otherwise.is_none() { Tail::Unit } else { tail };
        // (x == null) with an else: the else branch is the narrowed one
        if let ExprKind::Binary { op: BinaryOp::Eq, lhs, rhs } = &condition.kind
            && matches!(rhs.kind, ExprKind::Null)
            && let ExprKind::Name(n) = &lhs.kind
            && let Some(o) = otherwise
            && self.narrowable(&n.name)
        {
            let l = self.local(&n.name).expect("a local");
            let i = ident(&l.rust, self.span(n.loc));
            let a = self.braced(then, tail);
            self.push_scope();
            self.narrow(&n.name, l.ty.non_null());
            let b = self.braced(o, tail);
            self.pop_scope();
            let held = Self::narrowed_value(&i, &l.ty, span);
            let narrowed = quote_spanned!(span=> let ::core::option::Option::Some(#i) = #held);
            let c = unused_narrowings(narrowed, &b);
            let ts = quote_spanned!(span=> if #c #b else #a);
            return Out::plain(self.held_shared(ts, shared, span), ty);
        }
        // ((WPA-rest) `if (x !is T || c) a else b`: `if (x is T && !c) b else a`, `x` a `T` in `b` as Kotlin's smart
        // cast makes it)
        if let Some(o) = otherwise
            && let Some(positive) = negated_is_condition(condition)
        {
            return self.if_expr(&positive, o, Some(then), tail, loc);
        }
        self.push_scope();
        // (a receiver smart-cast by the condition (`this is T`): the then branch's)
        let receivers = self.receivers.len();
        let c = self.condition(condition);
        let a = self.braced(then, tail);
        self.receivers.truncate(receivers);
        let c = unused_narrowings(c, &a);
        self.pop_scope();
        let ts = match otherwise {
            Some(o) => {
                let b = match o.stmts.as_slice() {
                    [Stmt { kind: StmtKind::Expr(e @ Expr { kind: ExprKind::If { .. }, .. }), .. }] if !o.braced => {
                        let ExprKind::If { condition, then, otherwise } = &e.kind else { unreachable!() };
                        self.if_expr(condition, then, otherwise.as_ref(), tail, e.loc).ts
                    }
                    _ => self.braced(o, tail),
                };
                quote_spanned!(span=> if #c #a else #b)
            }
            None => quote_spanned!(span=> if #c #a),
        };
        Out::plain(self.held_shared(ts, shared, span), ty)
    }

    /// The type `if`/`when` branches of `tys` give together, as Kotlin's common supertype, and the tail their values
    /// are given to: a `null` branch beside a value of a type makes it nullable (the values given in `Some`); a
    /// shared trait object's branch (`Arc<dyn Shape>`) beside values of types of their own (`RoundedCornerShape`)
    /// makes it the shared trait object's type (those values made one: `Arc::new`), the trait named for the value
    /// held ([`Gen::held_shared`]). Otherwise the first type known.
    pub(crate) fn joined(&self, tys: &[Ty], tail: Tail) -> (Ty, Tail, Option<(super::expr::Shared, String)>) {
        let first = tys.iter().find(|t| **t != Ty::Unknown).cloned().unwrap_or(Ty::Unknown);
        let Tail::Value(mut want) = tail else { return (first, tail, None) };
        let is_null = |t: &Ty| matches!(t, Ty::Nullable(x) if **x == Ty::Unknown);
        if tys.iter().any(is_null)
            && let Some(value) = tys.iter().find(|t| !is_null(t) && **t != Ty::Unknown && !t.is_nullable())
        {
            want.some = true;
            return (value.clone().nullable(), Tail::Value(want), None);
        }
        // (`Arc<dyn Shape>` is `Arc` of `Shape` here; a bare trait's name is one too)
        let shared = tys.iter().find_map(|t| match t {
            Ty::Named(p, args) if matches!(p.as_str(), "Arc" | "Rc") && args.len() == 1 => match &args[0] {
                Ty::Named(n, a) if a.is_empty() && trait_object(n).is_some() => {
                    Some((n.clone(), p.as_str(), t.clone()))
                }
                _ => None,
            },
            Ty::Named(n, args) if args.is_empty() => trait_object(n).map(|p| (n.clone(), p, t.clone())),
            _ => None,
        });
        let concrete = |t: &Ty| matches!(t, Ty::Named(n, _) if !matches!(n.as_str(), "Arc" | "Rc" | "Box") && trait_object(n).is_none());
        if let Some((name, ptr, held)) = shared
            && tys.iter().any(concrete)
            && want.shared.is_none()
        {
            let ptr = if ptr == "Arc" { super::expr::Shared::Arc } else { super::expr::Shared::Rc };
            want.shared = Some(ptr);
            return (held, Tail::Value(want), Some((ptr, name)));
        }
        // ((stage 16 K6) values of different types of the user's — `Filter.All`, `Filter.Search(…)` —: the type they
        // all are, each branch's value made one)
        if !want.result
            && want.to.is_none()
            && want.to_ty.is_none()
            && let Some(common) = self.common_supertype(tys)
        {
            want.to = Some(crate::index::overlay::intern(&common));
            return (Ty::named(&common), Tail::Value(want), None);
        }
        (first, Tail::Value(want), None)
    }

    /// (stage 16 K6) The nearest type of the user's that every one of `tys` (known ones; at least two different
    /// types of the user's) is — a sealed class or interface, an interface, an open or abstract class —, as Kotlin
    /// types an `if`/`when` of them (none where they are one type, or some isn't the user's); (stage 18) or the API
    /// interface API classes all are ([`common_api_conversion`](Self::common_api_conversion)).
    pub(crate) fn common_supertype(&self, tys: &[Ty]) -> Option<String> {
        // ((stage 18) the API's classes' API interface Rust has as conversions: `Effect`)
        if let Some(t) = self.common_api_conversion(tys) {
            return Some(t);
        }
        let names: Vec<&str> = tys
            .iter()
            .filter(|t| **t != Ty::Unknown)
            .map(|t| match t {
                Ty::Named(n, _) if self.user_class_rust(n).is_some() => Some(n.as_str()),
                _ => None,
            })
            .collect::<Option<Vec<&str>>>()?;
        let first = *names.first()?;
        if names.iter().all(|n| *n == first) {
            return None;
        }
        let supers_of = |n: &str| -> Vec<String> {
            let Some(d) = self.decl_of(n) else { return Vec::new() };
            let mut out = vec![n.to_string()];
            for a in self.ancestors(&d) {
                // (an open class's values are its trait's)
                if let super::hierarchy::SuperKind::Interface(r) | super::hierarchy::SuperKind::Class(r) = &a.kind {
                    out.push(self.user_class_rust(r).map_or_else(|| r.clone(), |c| c.value_rust()));
                }
            }
            out
        };
        let all: Vec<Vec<String>> = names.iter().map(|n| supers_of(n)).collect();
        all[0].iter().find(|c| all.iter().all(|s| s.contains(c)) && self.takes_coerced(&Ty::named(c))).cloned()
    }

    /// `ts` held as the shared trait object `shared` names (a typed binding: the branches' `Arc::new(…)` coerce to it).
    pub(crate) fn held_shared(
        &mut self,
        ts: TokenStream,
        shared: Option<(super::expr::Shared, String)>,
        span: proc_macro2::Span,
    ) -> TokenStream {
        let Some((ptr, name)) = shared else { return ts };
        let f = self.fresh("shared", span);
        let tr = proc_macro2::Ident::new(&name, span);
        let held = match ptr {
            super::expr::Shared::Arc => quote_spanned!(span=> ::std::sync::Arc<dyn #tr>),
            super::expr::Shared::Rc => quote_spanned!(span=> ::std::rc::Rc<dyn #tr>),
        };
        quote_spanned!(span=> { let #f: #held = #ts; #f })
    }

    /// Whether a name is a local whose null check smart-casts it.
    pub(crate) fn narrowable(&self, name: &str) -> bool {
        self.scopes.iter().rev().find_map(|s| s.get(name)).is_some_and(|l| {
            matches!(l.kind, LocalKind::Val | LocalKind::Param | LocalKind::LambdaParam | LocalKind::Var)
                && (l.ty.is_nullable() || l.ty == Ty::Unknown)
        })
    }

    /// An `if`'s condition: `x != null` conjuncts on locals made `let Some(x) = x.clone()` (narrowing `x` in the
    /// scope the caller opened for the then branch).
    pub(crate) fn condition(&mut self, c: &Expr) -> TokenStream {
        let span = self.span(c.loc);
        match &c.kind {
            ExprKind::Binary { op: BinaryOp::And, lhs, rhs } if has_null_check(c) => {
                let a = self.condition(lhs);
                let b = self.condition(rhs);
                quote_spanned!(span=> #a && #b)
            }
            ExprKind::Binary { op: BinaryOp::NotEq, lhs, rhs }
                if matches!(rhs.kind, ExprKind::Null)
                    && matches!(&lhs.kind, ExprKind::Name(n) if self.narrowable(&n.name)) =>
            {
                let ExprKind::Name(n) = &lhs.kind else { unreachable!() };
                let l = self.local(&n.name).expect("a local");
                let i = ident(&l.rust, self.span(n.loc));
                self.narrow(&n.name, l.ty.non_null());
                let held = Self::narrowed_value(&i, &l.ty, span);
                quote_spanned!(span=> let ::core::option::Option::Some(#i) = #held)
            }
            // (`x is T` on a local: Kotlin's smart cast, `x` a `T` in the then branch)
            ExprKind::Is { expr, negated: false, ty } if matches!(&expr.kind, ExprKind::Name(n) if self.is_local(&n.name)) =>
            {
                let ExprKind::Name(n) = &expr.kind else { unreachable!() };
                let rust = self.local(&n.name).map(|l| l.rust).unwrap_or_else(|| snake(&n.name));
                let i = ident(&rust, self.span(n.loc));
                // ((WPA-rest) the safe cast's, `x as? T`: of a value of `Any?` too — `other is Money` in `equals`)
                let lty = self.local(&n.name).map(|l| l.ty).unwrap_or(Ty::Unknown);
                let (tty, _) = self.cast_target(ty, &lty, span);
                let cast = self.cast_expr(expr, true, &Type { nullable: false, ..(**ty).clone() }, c.loc).ts;
                // (the same local, of the type the check gives it: where it was declared stays)
                let at = self.local(&n.name).and_then(|l| l.at);
                self.declare(&n.name, rust, LocalKind::Val, tty);
                self.set_local_at(&n.name, at);
                let variant = self.api_variant(ty);
                self.set_local_variant(&n.name, variant);
                quote_spanned!(span=> let ::core::option::Option::Some(#i) = #cast)
            }
            // ((stage 14 WPA) `this is T`: the receiver's smart cast)
            ExprKind::Is { expr, negated: false, ty } if matches!(&expr.kind, ExprKind::This { .. }) => {
                let ExprKind::This { label } = &expr.kind else { unreachable!() };
                match self.smart_this(label.as_ref(), ty, span) {
                    Some(ts) => ts,
                    None => self.value(c),
                }
            }
            _ => {
                // ((stage 14 WPD) an object's value in it, `currentTab == Home` (`Home {}`): parenthesized, a
                // braced struct being no `if`'s condition as it is)
                let v = self.value(c);
                let braced = v.clone().into_iter().any(
                    |t| matches!(t, proc_macro2::TokenTree::Group(g) if g.delimiter() == proc_macro2::Delimiter::Brace),
                );
                if braced { quote_spanned!(span=> (#v)) } else { v }
            }
        }
    }

    /// `when`: an `if` chain on the subject (bound once).
    pub(crate) fn when(&mut self, w: &When, tail: Tail, loc: Loc) -> Out {
        // ((stage 17 P1) without a subject and with a smart cast in a condition, `when { x is T -> x.y … }`: its `if` chain)
        if let Some(Expr { kind: ExprKind::If { condition, then, otherwise }, .. }) = smart_when(w) {
            return self.if_expr(&condition, &then, otherwise.as_ref(), tail, loc);
        }
        // (of a sealed class's value: a `match` of its cases)
        if let Some(out) = self.sealed_when(w, tail, loc) {
            return out;
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        let (ty, tail, shared) = if matches!(tail, Tail::Unit) {
            (Ty::Unit, tail, None)
        } else {
            let tys: Vec<Ty> = w.branches.iter().map(|b| self.peek_block(&b.body)).collect();
            self.joined(&tys, tail)
        };
        self.push_scope();
        let mut prelude = TokenStream::new();
        let subject = match &w.subject {
            Some(s) => {
                let v = self.value(&s.expr);
                let sty = self.peek_ty(&s.expr);
                let i = match &s.binding {
                    Some((n, _)) => {
                        let rust = snake(&n.name);
                        let i = self.name_ident(&rust, n.loc);
                        self.declare_at(n, rust, LocalKind::Val, sty.clone());
                        i
                    }
                    None => self.fresh("w", span),
                };
                prelude.extend(quote_spanned!(span=> let #i = #v;));
                Some((i, sty))
            }
            None => None,
        };
        // (the subject's local, rebound as its type in a branch of one `is`: Kotlin's smart cast)
        let subject_local: Option<String> = match &w.subject {
            Some(s) => match (&s.binding, &s.expr.kind) {
                (Some((n, _)), _) => Some(n.name.clone()),
                (None, ExprKind::Name(n)) if self.is_local(&n.name) => Some(n.name.clone()),
                _ => None,
            },
            None => None,
        };
        // ((stage 14 WPA) `when (this)` in an interface's or open class's member: the object's class, the receiver
        // smart-cast in a branch of one `is`)
        let this_in_trait = match w.subject.as_deref() {
            Some(WhenSubject { binding: None, expr: Expr { kind: ExprKind::This { label }, .. } }) => {
                let r = self.receivers.iter().rev().find(|r| match label {
                    Some(l) => r.labels.contains(&l.name),
                    None => true,
                });
                r.is_some_and(|r| self.receiver_in_trait(r)).then(|| label.clone())
            }
            _ => None,
        };
        if this_in_trait.is_some()
            && let Some((i, _)) = &subject
        {
            prelude = quote_spanned!(span=> #[allow(unused_variables)] let #i = self;);
        }
        let mut chain = TokenStream::new();
        let mut has_else = false;
        for (k, b) in w.branches.iter().enumerate() {
            if let (Some(label), [WhenCondition::Is { negated: false, ty, .. }], None) =
                (&this_in_trait, b.conditions.as_slice(), &b.guard)
            {
                self.push_scope();
                let receivers = self.receivers.len();
                let c = self.smart_this(label.as_ref(), ty, span).unwrap_or_else(|| quote!(false));
                let body = self.braced(&b.body, tail);
                self.receivers.truncate(receivers);
                self.pop_scope();
                let kw = if k == 0 { quote_spanned!(span=> if) } else { quote_spanned!(span=> else if) };
                chain.extend(quote_spanned!(span=> #kw #c #body));
                continue;
            }
            let smart = match (b.conditions.as_slice(), &subject, &subject_local, &b.guard) {
                ([WhenCondition::Is { negated: false, ty, .. }], Some((s, _)), Some(name), None) => {
                    Some((ty.clone(), s.clone(), name.clone()))
                }
                _ => None,
            };
            if let Some((ty, s, name)) = smart {
                let sty = subject.as_ref().map(|(_, t)| t.clone()).unwrap_or(Ty::Unknown);
                let s = self.cast_operand_of(quote!(#s), &sty, span);
                // ((stage 16 K5) an API interface's object: of the user's class by its object's)
                let s = self.api_object_operand(&s, &sty, &ty, span).unwrap_or(s);
                let at = self.local(&name).and_then(|l| l.at);
                self.push_scope();
                let (tty, target) = self.cast_target(&ty, &sty, span);
                let rust = snake(&name);
                let i = ident(&rust, span);
                self.declare(&name, rust, LocalKind::Val, tty);
                self.set_local_at(&name, at);
                let variant = self.api_variant(&ty);
                self.set_local_variant(&name, variant);
                let body = self.braced(&b.body, tail);
                self.pop_scope();
                let kw = if k == 0 { quote_spanned!(span=> if) } else { quote_spanned!(span=> else if) };
                // ((stage 14 WPD) a branch not reading the subject: `_`)
                // ((stage 16 K6) a case the API has as an enum's variant: the subject itself when it is that one)
                let matched = match self.api_variant_pattern(&ty, span) {
                    Some(p) if body.to_string().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| i == w) => {
                        quote_spanned!(span=> let #i @ #p = ::core::clone::Clone::clone(&#s))
                    }
                    Some(p) => quote_spanned!(span=> let #p = &#s),
                    None => {
                        quote_spanned!(span=> let ::core::option::Option::Some(#i) = #kt::KtAs::<#target>::kt_as_safe(&#s))
                    }
                };
                let c = unused_narrowings(matched, &body);
                chain.extend(quote_spanned! {span=>
                    #kw #c #body
                });
                continue;
            }
            // ((stage 20) `else` after a `null ->` branch of the subject's local: Kotlin's smart cast of it to non-null)
            let null_before = w.branches[..k].iter().any(|p| {
                p.guard.is_none()
                    && p.conditions
                        .iter()
                        .any(|c| matches!(c, WhenCondition::Expr(e) if matches!(e.kind, ExprKind::Null)))
            });
            if b.is_else()
                && k > 0
                && null_before
                && let Some(name) = subject_local.as_ref().filter(|n| self.narrowable(n))
                && let Some(l) = self.local(name)
            {
                self.push_scope();
                self.narrow(name, l.ty.non_null());
                let body = self.braced(&b.body, tail);
                self.pop_scope();
                let i = ident(&l.rust, span);
                let reads = body.to_string().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| i == w);
                has_else = true;
                let held = Self::narrowed_value(&i, &l.ty, span);
                chain.extend(if reads {
                    quote_spanned! {span=>
                        else {
                            let #i = match #held {
                                ::core::option::Option::Some(__kz_value) => __kz_value,
                                ::core::option::Option::None => ::core::unreachable!(),
                            };
                            #body
                        }
                    }
                } else {
                    quote_spanned!(span=> else #body)
                });
                break;
            }
            let body = self.braced(&b.body, tail);
            if b.is_else() {
                has_else = true;
                if k == 0 {
                    chain.extend(quote!(#body));
                } else {
                    chain.extend(quote_spanned!(span=> else #body));
                }
                break;
            }
            let mut conds = Vec::new();
            for c in &b.conditions {
                // ((stage 14 WPA) `when (this)` in a trait's member: its object's class; an object's case by its
                // class)
                if this_in_trait.is_some() {
                    let t = match c {
                        WhenCondition::Is { negated, ty, .. } => Some((*negated, ty.clone())),
                        WhenCondition::Expr(e) => {
                            let t = self.peek_ty(e);
                            match &t {
                                Ty::Named(n, _)
                                    if self
                                        .user_class_rust(n)
                                        .is_some_and(|c| c.shape == super::class::Shape::Object) =>
                                {
                                    Some((false, super::hierarchy::named_type(n, e.loc)))
                                }
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    if let Some((negated, ty)) = t {
                        let r = self.receivers.last().map(|r| r.value.clone()).unwrap_or(Ty::Unknown);
                        let (_, target) = self.cast_target(&ty, &r, span);
                        let t = quote_spanned!(span=> #kt::kt_as_this::<#target, _>(self).is_some());
                        conds.push(if negated { quote_spanned!(span=> !#t) } else { t });
                        continue;
                    }
                }
                conds.push(match (c, &subject) {
                    (WhenCondition::Expr(e), Some((s, sty))) => {
                        let v = if sty.is_float()
                            && let Some(n) = int_lit(e)
                        {
                            self.number(n, e.loc, true).ts
                        } else {
                            self.value_want(
                                e,
                                Want {
                                    str_ok: true,
                                    any: None,
                                    some: false,
                                    shared: None,
                                    result: false,
                                    to: None,
                                    to_ty: None,
                                },
                            )
                        };
                        // (an object's value, `O {}`, in parentheses: an `if`'s condition can't end in a struct's)
                        let braced = matches!(v.clone().into_iter().last(),
                            Some(proc_macro2::TokenTree::Group(g)) if g.delimiter() == proc_macro2::Delimiter::Brace);
                        if braced { quote_spanned!(span=> #s == (#v)) } else { quote_spanned!(span=> #s == #v) }
                    }
                    (WhenCondition::Expr(e), None) => self.value(e),
                    (WhenCondition::In { negated, range, .. }, Some((s, _))) => {
                        let r = self.expr(range).ts;
                        let t = quote_spanned!(span=> #kt::is_in(&#s, &#r));
                        if *negated { quote_spanned!(span=> !#t) } else { t }
                    }
                    (WhenCondition::In { loc, .. }, None) => {
                        self.error(*loc, "`in` in a `when` without a subject");
                        quote!(false)
                    }
                    // ((stage 20) a case the API has as an enum's variant, of a subject that isn't a local —
                    // `when (state.value) { is AppUpdateState.Available -> … }` —: the variant, as `x is T` has it)
                    (WhenCondition::Is { negated, ty, .. }, Some((s, sty))) if self.api_variant(ty).is_some() => {
                        let pattern = self.api_variant_pattern(ty, span).expect("an API enum's variant");
                        let pattern = if sty.is_nullable() {
                            quote_spanned!(span=> ::core::option::Option::Some(#pattern))
                        } else {
                            pattern
                        };
                        let t = quote_spanned!(span=> ::core::matches!(&#s, #pattern));
                        if *negated { quote_spanned!(span=> !#t) } else { t }
                    }
                    (WhenCondition::Is { negated, ty, .. }, Some((s, sty))) => {
                        let (_, target) = self.cast_target(ty, sty, span);
                        let s = self.cast_operand_of(quote!(#s), sty, span);
                        let s = self.api_object_operand(&s, sty, ty, span).unwrap_or(s);
                        let t = quote_spanned!(span=> #kt::kt_is::<#target, _>(&#s));
                        if *negated { quote_spanned!(span=> !#t) } else { t }
                    }
                    (WhenCondition::Is { loc, .. }, None) => {
                        self.error(*loc, "`is` in a `when` without a subject");
                        quote!(false)
                    }
                });
            }
            if let Some(g) = &b.guard {
                let g = self.value(g);
                let any = quote_spanned!(span=> (#(#conds)||*));
                conds = vec![quote_spanned!(span=> #any && #g)];
            }
            let kw = if k == 0 { quote_spanned!(span=> if) } else { quote_spanned!(span=> else if) };
            chain.extend(quote_spanned!(span=> #kw #(#conds)||* #body));
        }
        if !has_else && !matches!(tail, Tail::Unit) {
            chain.extend(quote_spanned!(span=> else { ::core::unreachable!("no `when` branch matched") }));
        }
        self.pop_scope();
        let ts = if prelude.is_empty() { chain } else { quote_spanned!(span=> { #prelude #chain }) };
        Out::plain(self.held_shared(ts, shared, span), ty)
    }
}

/// Whether the annotations hold `@Suppress("UNUSED_VARIABLE")` or `@Suppress("unused")` (any of its names).
fn suppresses_unused(annotations: &[Annotation]) -> bool {
    annotations.iter().filter(|a| a.name.last().name == "Suppress").flat_map(|a| a.args.iter().flatten()).any(|arg| {
        matches!(&arg.value.kind, ExprKind::String(s)
            if matches!(s.parts.as_slice(), [StringPart::Text { text, .. }] if text == "UNUSED_VARIABLE" || text == "unused"))
    })
}

/// Whether an expression statement is written as a block (no `;` after it).
fn block_like(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::If { .. } | ExprKind::When(_) => true,
        ExprKind::Annotated { expr, .. } | ExprKind::Paren(expr) => block_like(expr),
        _ => false,
    }
}

/// Whether an expression statement gives a value as a block's last one (an assignment-like one, a loop, an `if`
/// without `else` don't).
fn gives_value(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::If { otherwise: None, .. } => false,
        ExprKind::Return { .. } | ExprKind::Break { .. } | ExprKind::Continue { .. } | ExprKind::Throw(_) => false,
        ExprKind::Annotated { expr, .. } => gives_value(expr),
        _ => true,
    }
}

fn int_lit(e: &Expr) -> Option<&Number> {
    match &e.kind {
        ExprKind::Number(n) if n.kind == NumberKind::Int && n.radix == 10 => Some(n),
        _ => None,
    }
}

/// A `when` without a subject as the `if` chain it is (none of one `else` alone), where one of its conditions
/// smart-casts a name in its branch or in the ones after it: `x is T`, `x != null`, `x !is T`, `x == null`.
fn smart_when(w: &When) -> Option<Expr> {
    let casts = |c: &WhenCondition| {
        let WhenCondition::Expr(e) = c else { return false };
        let is_null = matches!(&e.kind, ExprKind::Binary { op: BinaryOp::Eq, lhs, rhs }
            if matches!(rhs.kind, ExprKind::Null) && matches!(lhs.kind, ExprKind::Name(_)));
        is_null || has_null_check(e) || negated_is_condition(e).is_some()
    };
    // (`a, b -> …` is either: it casts nothing)
    if w.subject.is_some() || !w.branches.iter().any(|b| matches!(b.conditions.as_slice(), [c] if casts(c))) {
        return None;
    }
    let mut chain: Option<Block> = None;
    for b in w.branches.iter().rev() {
        if b.is_else() {
            chain = Some(b.body.clone());
            continue;
        }
        let mut condition: Option<Expr> = None;
        for c in &b.conditions {
            let WhenCondition::Expr(e) = c else { return None };
            condition = Some(match condition {
                Some(lhs) => Expr {
                    loc: e.loc,
                    kind: ExprKind::Binary { op: BinaryOp::Or, lhs: Box::new(lhs), rhs: Box::new(e.clone()) },
                },
                None => e.clone(),
            });
        }
        let kind = ExprKind::If { condition: Box::new(condition?), then: b.body.clone(), otherwise: chain.take() };
        let stmt = Stmt { kind: StmtKind::Expr(Expr { kind, loc: b.loc }), loc: b.loc };
        chain = Some(Block { stmts: vec![stmt], braced: false, loc: b.loc });
    }
    match chain?.stmts.pop()?.kind {
        StmtKind::Expr(e) => Some(e),
        _ => None,
    }
}

/// `x !is T` (on a local or `this`) or `x !is T || c`, as its negation `x is T` / `x is T && !c`.
fn negated_is_condition(c: &Expr) -> Option<Expr> {
    let local_is = |e: &Expr| matches!(&e.kind, ExprKind::Is { negated: true, expr, .. } if matches!(&expr.kind, ExprKind::Name(_) | ExprKind::This { .. }));
    let positive = |e: &Expr| match &e.kind {
        ExprKind::Is { expr, ty, .. } => {
            Expr { kind: ExprKind::Is { expr: expr.clone(), negated: false, ty: ty.clone() }, loc: e.loc }
        }
        _ => e.clone(),
    };
    match &c.kind {
        _ if local_is(c) => Some(positive(c)),
        ExprKind::Binary { op: BinaryOp::Or, lhs, rhs } if local_is(lhs) => {
            let not = Expr {
                kind: ExprKind::Prefix {
                    op: PrefixOp::Not,
                    operand: Box::new(Expr { kind: ExprKind::Paren(rhs.clone()), loc: rhs.loc }),
                },
                loc: rhs.loc,
            };
            Some(Expr {
                kind: ExprKind::Binary { op: BinaryOp::And, lhs: Box::new(positive(lhs)), rhs: Box::new(not) },
                loc: c.loc,
            })
        }
        _ => None,
    }
}

/// Whether a condition has a `x != null` or a `x is T` among its `&&`-ed parts.
pub(crate) fn has_null_check(c: &Expr) -> bool {
    match &c.kind {
        ExprKind::Binary { op: BinaryOp::And, lhs, rhs } => has_null_check(lhs) || has_null_check(rhs),
        ExprKind::Binary { op: BinaryOp::NotEq, lhs, rhs } => {
            matches!(rhs.kind, ExprKind::Null) && matches!(lhs.kind, ExprKind::Name(_))
        }
        ExprKind::Is { expr, negated: false, .. } => matches!(expr.kind, ExprKind::Name(_) | ExprKind::This { .. }),
        _ => false,
    }
}

/// Whether statements have a `continue` for the loop they are the body of (not one of a loop inside them).
fn continues(stmts: &[Stmt]) -> bool {
    fn in_expr(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Continue { label: None } => true,
            ExprKind::If { then, otherwise, .. } => {
                continues(&then.stmts) || otherwise.as_ref().is_some_and(|o| continues(&o.stmts))
            }
            ExprKind::When(w) => w.branches.iter().any(|b| continues(&b.body.stmts)),
            ExprKind::Binary { lhs, rhs, .. } => in_expr(lhs) || in_expr(rhs),
            ExprKind::Paren(x) | ExprKind::Annotated { expr: x, .. } => in_expr(x),
            _ => false,
        }
    }
    stmts.iter().any(|s| match &s.kind {
        StmtKind::Expr(e) => in_expr(e),
        _ => false,
    })
}

/// What a state of type `t` holds (`State<f32>` → `Float`), as a delegate reads it; unknown for anything else.
fn state_value_ty(t: &Ty) -> Ty {
    match t {
        Ty::Named(n, a)
            if a.len() == 1 && matches!(n.as_str(), "State" | "MutableState" | "DerivedState" | "AnimationState") =>
        {
            a[0].clone()
        }
        _ => Ty::Unknown,
    }
}

/// A condition's null checks narrowed for a branch that doesn't read the narrowed value (`if (x != null) "a" else
/// "b"`): `x.is_some()` instead of `let Some(x) = x.clone()`, which would bind a value nothing uses.
pub(crate) fn unused_narrowings(condition: TokenStream, branch: &TokenStream) -> TokenStream {
    use proc_macro2::TokenTree;
    fn mentions(ts: &TokenStream, name: &str) -> bool {
        ts.clone().into_iter().any(|t| match t {
            TokenTree::Ident(i) => i == name,
            TokenTree::Group(g) => mentions(&g.stream(), name),
            _ => false,
        })
    }
    let tokens: Vec<TokenTree> = condition.into_iter().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < tokens.len() {
        // `let :: core :: option :: Option :: Some (x) = x . clone ()`: 19 tokens (each `::` two puncts); ((stage 20) of
        // a `Copy` value, `= x`: 16)
        let narrowing = matches!(&tokens[k], TokenTree::Ident(i) if i == "let")
            && tokens.len() >= k + 16
            && matches!(&tokens[k + 12], TokenTree::Ident(i) if i == "Some")
            && matches!(&tokens[k + 13], TokenTree::Group(_))
            && matches!(&tokens[k + 14], TokenTree::Punct(p) if p.as_char() == '=');
        // ((stage 17 P1) what comes after it in the condition reads it too: `x is T && x.y > 1`)
        let and = |i: &usize| matches!(tokens.get(*i..*i + 2), Some([TokenTree::Punct(a), TokenTree::Punct(b)]) if a.as_char() == '&' && b.as_char() == '&');
        let rest: TokenStream = if narrowing {
            (k + 14..tokens.len()).find(and).map(|i| tokens[i..].iter().cloned().collect()).unwrap_or_default()
        } else {
            TokenStream::new()
        };
        let read = |x: &proc_macro2::Ident| mentions(branch, &x.to_string()) || mentions(&rest, &x.to_string());
        // ((stage 14 WPD) its value the same local's clone: not a smart cast's `KtAs::<T>::kt_as_safe(&x)`)
        if narrowing
            && let TokenTree::Group(g) = &tokens[k + 13]
            && let [TokenTree::Ident(x)] = g.stream().into_iter().collect::<Vec<_>>().as_slice()
            && matches!(&tokens[k + 15], TokenTree::Ident(v) if v == x)
            && !read(x)
        {
            let cloned = matches!(tokens.get(k + 17), Some(TokenTree::Ident(c)) if c == "clone");
            let copied =
                !cloned && tokens.get(k + 16).is_none_or(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == '&'));
            if cloned || copied {
                let span = x.span();
                out.extend(quote_spanned!(span=> #x.is_some()));
                k += if cloned { 19 } else { 16 };
                continue;
            }
        }
        // ((stage 14 WPD) a smart cast whose value the branch doesn't read, `if (i is Press) open = true`: its `_`)
        if narrowing
            && let TokenTree::Group(g) = &tokens[k + 13]
            && let [TokenTree::Ident(x)] = g.stream().into_iter().collect::<Vec<_>>().as_slice()
            && !read(x)
        {
            out.extend(tokens[k..k + 13].iter().cloned());
            let mut under = proc_macro2::Group::new(g.delimiter(), quote_spanned!(x.span()=> _));
            under.set_span(g.span());
            out.push(TokenTree::Group(under));
            k += 14;
            continue;
        }
        out.push(tokens[k].clone());
        k += 1;
    }
    out.into_iter().collect()
}

/// (stage 16) The local class, object and type alias declarations of a function's body, in any block of it (a loop's,
/// a lambda's, an `if`'s, a local or anonymous function's), not those of the classes they declare.
pub(crate) fn body_local_decls(b: Option<&FunctionBody>) -> Vec<Decl> {
    let mut out = Vec::new();
    match b {
        Some(FunctionBody::Block(b)) => local_decls(b, &mut out),
        Some(FunctionBody::Expr(e)) => expr_local_decls(e, &mut out),
        None => {}
    }
    out
}

/// [`body_local_decls`] of a block.
pub(crate) fn local_decls(b: &Block, out: &mut Vec<Decl>) {
    stmt_local_decls(b, out);
    super::generics::walk_block(b, &mut |e| expr_blocks(e, out));
}

/// [`body_local_decls`] of an expression.
pub(crate) fn expr_local_decls(e: &Expr, out: &mut Vec<Decl>) {
    super::generics::walk_expr(e, &mut |e| expr_blocks(e, out));
}

/// The declarations of the blocks `e` itself has (its own expressions are walked by the walker calling this).
fn expr_blocks(e: &Expr, out: &mut Vec<Decl>) {
    match &e.kind {
        ExprKind::Lambda(l) => stmt_local_decls(&l.body, out),
        // (a trailing lambda is no expression the walker gives)
        ExprKind::Call { trailing_lambda: Some(l), .. } => stmt_local_decls(&l.body, out),
        ExprKind::If { then, otherwise, .. } => {
            stmt_local_decls(then, out);
            if let Some(o) = otherwise {
                stmt_local_decls(o, out);
            }
        }
        ExprKind::When(w) => {
            for b in &w.branches {
                stmt_local_decls(&b.body, out);
            }
        }
        ExprKind::Try(t) => {
            stmt_local_decls(&t.body, out);
            for c in &t.catches {
                stmt_local_decls(&c.body, out);
            }
            if let Some(f) = &t.finally {
                stmt_local_decls(f, out);
            }
        }
        // (the walker doesn't go into an anonymous function's body, nor an object expression's members)
        ExprKind::AnonymousFunction(f) => out.extend(body_local_decls(f.body.as_ref())),
        ExprKind::Object { body, .. } => {
            for m in &body.members {
                match m {
                    Member::Decl(Decl::Function(f)) => out.extend(body_local_decls(f.body.as_ref())),
                    Member::Decl(Decl::Property(p)) => {
                        for a in [&p.getter, &p.setter].into_iter().flatten() {
                            out.extend(body_local_decls(a.body.as_ref()));
                        }
                        if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                            expr_local_decls(e, out);
                        }
                    }
                    Member::Init(b) => local_decls(b, out),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// The declarations of a block's statements, and of the blocks its statements have (loops', local functions'):
/// those of its expressions' blocks are `expr_blocks`'.
fn stmt_local_decls(b: &Block, out: &mut Vec<Decl>) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Decl(d @ (Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_))) => out.push(d.clone()),
            StmtKind::Decl(Decl::Function(f)) => {
                if let Some(FunctionBody::Block(b)) = &f.body {
                    stmt_local_decls(b, out);
                }
            }
            StmtKind::For { body, .. } | StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } => {
                stmt_local_decls(body, out)
            }
            _ => {}
        }
    }
}

/// `e` without the parentheses and annotations around it.
fn unwrapped(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Paren(x) | ExprKind::Annotated { expr: x, .. } => unwrapped(x),
        _ => e,
    }
}
