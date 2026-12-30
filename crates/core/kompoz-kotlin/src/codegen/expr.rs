//! Expressions: names, literals, templates, operators, members, `if`/`when` as values, null handling.
//!
//! An expression is written as it is (`Out`), then made a value where one is taken (`finish`): a local read
//! again is cloned (Kotlin's values are shared references; Rust's move), a string literal is made a `String`
//! (Kotlin's one string type) unless what takes it takes a `&str` too, `null` is `None`.

use super::names::{ident, is_pascal, snake, value_name};
use super::resolve::*;
use super::stmt::Tail;

use super::{Gen, respan};
use crate::ast::*;
use crate::index::{self, Kind};
use proc_macro2::{Literal, Span, TokenStream};
use quote::{quote, quote_spanned};

/// What an expression was written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutKind {
    Plain,
    /// A local (or `this`) that isn't copied by Rust: a clone of it where a value is taken.
    Local,
    /// A string literal (`&'static str`).
    StrLit,
    /// `null`.
    Null,
    /// An integer literal (which a float operand next to it makes a float one).
    IntLit,
    /// A local holding a `&mut` (see `Local::mut_ref`).
    RefMut,
    /// (stage 20) A member's value it lends, `&T` (`entry.clipMetadata()`'s `&ClipMetadata`): used where it is, owned
    /// where it outlives what lends it (see [`Out::owned`]).
    Lent,
    /// (stage 20) A member's value it lends if it has one, `Option<&T>` (`entry.getItemAt(0)`).
    LentOption,
}

pub(crate) struct Out {
    pub ts: TokenStream,
    pub ty: Ty,
    pub kind: OutKind,
}

impl Out {
    pub fn plain(ts: TokenStream, ty: Ty) -> Out {
        Out { ts, ty, kind: OutKind::Plain }
    }

    /// (stage 20) A member's value of the Rust type `ret` (its index text): [`OutKind::Lent`] where the member lends
    /// a value (`&T`, not a `&mut`, a trait object's or a type parameter's), [`OutKind::LentOption`] where it lends
    /// one if it has one (`Option<&T>`), else as it is.
    pub fn of_member(self, ret: &str) -> Out {
        let t = super::resolve::plain_type_text(ret);
        let lent = |t: &str| {
            let to = t.trim_start_matches('&').trim_start_matches("'static").trim_start_matches('[');
            t.starts_with('&')
                && !t.starts_with("&mut")
                && !t.contains("dyn")
                && !t.contains("impl")
                && !super::call::is_type_parameter(to.trim_end_matches(']'))
        };
        let kind = if self.kind != OutKind::Plain {
            self.kind
        } else if lent(&t) {
            OutKind::Lent
        } else if t.strip_prefix("Option<").and_then(|o| o.strip_suffix('>')).is_some_and(lent) {
            OutKind::LentOption
        } else {
            OutKind::Plain
        };
        Out { kind, ..self }
    }

    /// (stage 20) The value owned where it is lent ([`OutKind::Lent`], [`OutKind::LentOption`]): what outlives the
    /// value lending it — a `?.`'s closure's result, a function's or a lambda's, a property's — (Kotlin's values are
    /// shared: a copy is the same value to Kotlin); any other as it is.
    pub fn owned(self, span: Span) -> Out {
        let ts = self.ts;
        let ts = match self.kind {
            OutKind::Lent => quote_spanned!(span=> ::std::borrow::ToOwned::to_owned(#ts)),
            OutKind::LentOption => {
                quote_spanned!(span=> ::core::option::Option::map(#ts, ::std::borrow::ToOwned::to_owned))
            }
            _ => return Out { ts, ..self },
        };
        Out { ts, ty: self.ty, kind: OutKind::Plain }
    }
}

/// (stage 20) How the two sides of `a ?: b` become one type, Kotlin's (their nearest common supertype, as far as the
/// front end models it; nullable where `b` is): see [`Gen::elvis_join`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ElvisJoin {
    /// `a`'s type (`b`'s where `a`'s isn't told): `b` is taken as one already, or Rust's inference makes it one (an
    /// empty collection, a text).
    Same,
    /// Integers of two types: both made the wider (`b`'s type, the wider).
    Wider(Ty, Ty),
    /// `b` is a collection (of the type told) taken as `a`'s kind: `files ?: mutableListOf()`.
    RightAsLeft(Ty),
    /// `a` is a collection taken as `b`'s kind, the type told: `edited ?: listOf()`.
    LeftAsRight(Ty),
    /// Values of two of the user's classes sharing an API interface (its name): each made its shared object.
    Shared(String),
}

/// What the place an expression's value goes to takes.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Want {
    /// A `&'static str` is taken as it is (`impl Into<String>`, `&str`).
    pub str_ok: bool,
    /// Kotlin's `Any` as the Rust API holds it (a lazy list's key, a slot's id): the value made one.
    pub any: Option<AnyWrap>,
    /// The place is an `Option` (a lambda's result of Kotlin's `T?`: `dragAndDropSource { … }`'s data): a value of a
    /// type known not to be nullable given in `Some`.
    pub some: bool,
    /// The place holds a shared trait object (a lambda's result of Kotlin's interface type: a transition spec's
    /// `Arc<dyn FiniteAnimationSpec<T>>`): a value of a type of its own (`tween(…)`, `snap()`) made one, as a
    /// parameter of that type takes it.
    pub shared: Option<Shared>,
    /// (stage 14 WPA) It is the function's result (see `FnState::result`): a value of a sealed class's case, or of a
    /// class where an interface, an open class or `Any` is the result, made one.
    pub result: bool,
    /// (stage 16 K6) The branches of an `if`/`when` whose values are of different types of the user's go to the type
    /// they all are (its Rust name: Kotlin's least upper bound, `Filter` of `Filter.All` and `Filter.Search`): each
    /// value made one, as [`result`](Self::result)'s are.
    pub to: Option<&'static str>,
    /// (stage 17 K12) The place's type where it is a collection of the user's values (a declared `val`'s, a typed
    /// lambda's result: `val l: List<Animal> = if (…) listOf(Dog(…)) else listOf(Cow(…))`), an index of
    /// [`Gen::want_ty`]'s: each branch's value made one, a collection literal's elements told its element type.
    pub to_ty: Option<usize>,
}

/// The pointer a shared trait object is held in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shared {
    Arc,
    Rc,
}

impl Shared {
    /// The pointer of a Rust type's text (`Arc<dyn …>`, `Rc<dyn …>`), if it is a shared trait object.
    pub(crate) fn of_rust(text: &str) -> Option<Shared> {
        let t = super::resolve::plain_type_text(text);
        if t.starts_with("Arc<dyn") {
            Some(Shared::Arc)
        } else if t.starts_with("Rc<dyn") {
            Some(Shared::Rc)
        } else {
            None
        }
    }
}

/// A Rust type holding a value of any type, Kotlin's `Any` (a key compared by its value): `LazyKey::new(v)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnyKind {
    /// A lazy layout's item key (`key = { it.id }`): kompoz-foundation's `LazyKey`.
    LazyKey,
    /// A subcomposition's slot id or a lazy item's content type: kompoz-ui's `SlotKey`.
    SlotKey,
}

/// How a value goes to a place of Kotlin's `Any`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AnyWrap {
    pub kind: AnyKind,
    /// The place is an `Option` (Kotlin's `Any?`, a lambda's result): a value is given in `Some`, a nullable one
    /// mapped, `null` as `None`.
    pub optional: bool,
}

impl AnyWrap {
    /// The wrap a Rust type (an index's text) of Kotlin's `Any` takes: `LazyKey`, `Option<SlotKey>`; none for others.
    pub(crate) fn of_rust(text: &str) -> Option<AnyWrap> {
        let t = super::resolve::plain_type_text(text);
        let (optional, inner) = match t.strip_prefix("Option<").and_then(|r| r.strip_suffix('>')) {
            Some(inner) => (true, inner.to_string()),
            None => (false, t),
        };
        let kind = match inner.rsplit("::").next().unwrap_or("") {
            "LazyKey" => AnyKind::LazyKey,
            "SlotKey" => AnyKind::SlotKey,
            _ => return None,
        };
        Some(AnyWrap { kind, optional })
    }

    fn type_name(self) -> &'static str {
        match self.kind {
            AnyKind::LazyKey => "LazyKey",
            AnyKind::SlotKey => "SlotKey",
        }
    }
}

impl Gen<'_, '_> {
    /// An expression made a value (see the module's doc).
    pub(crate) fn value(&mut self, e: &Expr) -> TokenStream {
        let out = self.expr(e);
        self.finish(out, Want::default(), e.loc)
    }

    pub(crate) fn value_want(&mut self, e: &Expr, want: Want) -> TokenStream {
        // (Kotlin's `Any` from an `if`/`when` with branches of their own types — `if (it == 0) null else "satır"` —:
        // each branch made it; a nullable result too — `if (…) content else content.consume { … }` —: each branch
        // in `Some` unless it is nullable already)
        if want.any.is_some() || want.some || want.shared.is_some() {
            match &e.kind {
                ExprKind::If { condition, then, otherwise: Some(o) } => {
                    return self.if_expr(condition, then, Some(o), Tail::Value(want), e.loc).ts;
                }
                ExprKind::When(w) if w.branches.iter().any(|b| b.is_else()) => {
                    return self.when(w, Tail::Value(want), e.loc).ts;
                }
                ExprKind::Paren(inner) => return self.value_want(inner, want),
                _ => {}
            }
        }
        // (stage 14 WPB) A `try`'s value: its body's and its catches' each what the place takes.
        if let ExprKind::Try(t) = &e.kind {
            return self.try_expr(t, Tail::Value(want), e.loc).ts;
        }
        // ((stage 14 WPA) the function's result of a sealed class, an interface, an open class or `Any`: a value of
        // a type of its own made one, each branch's — `fun load(): Outcome<Int> = if (…) Success(1) else Failure("")`)
        let target = match (want.to, want.to_ty) {
            (Some(t), _) => Some(Ty::named(t)),
            (None, Some(i)) => self.control.want_tys.get(i).cloned(),
            (None, None) if want.result => self.fun.result.clone(),
            (None, None) => None,
        };
        // ((stage 20) an integer of another integer type than the result's — `fun id(): Long = prompt.requestId` of a
        // `u64`, `fun lines(): Int = layout.lineCount` of a `usize` —: converted as `int_convert` does, never cut
        // silently; an `Int` literal is of the result's type as it is)
        if let Some(to) = target.as_ref().map(Ty::non_null)
            && !matches!(&e.kind, ExprKind::Number(n) if n.kind == NumberKind::Int)
            && let from = self.peek_ty(e)
            && from != to
            && int_conversion(&from, &to).is_some()
        {
            let out = self.expr(e);
            let from = out.ty.clone();
            let v = self.finish(out, Want { some: false, ..want }, e.loc);
            let span = self.span(e.loc);
            let v = match self.int_convert(v.clone(), &from, &to, span) {
                Some(c) => c,
                None => v,
            };
            return if want.some { quote_spanned!(span=> ::core::option::Option::Some(#v)) } else { v };
        }
        // ((stage 20) a `MutableState<T>` where a `State<T>` is to be — the function's result, `return mutableStateOf(x)`
        // —: Kotlin's subtype, converted)
        let to_state = matches!(&target, Some(Ty::Named(t, _)) if t == "State");
        if let Some(to) = target
            && self.takes_coerced(&to)
        {
            match &e.kind {
                ExprKind::If { condition, then, otherwise: Some(o) } => {
                    return self.if_expr(condition, then, Some(o), Tail::Value(want), e.loc).ts;
                }
                ExprKind::When(w) => return self.when(w, Tail::Value(want), e.loc).ts,
                ExprKind::Paren(inner) => return self.value_want(inner, want),
                _ => {}
            }
            // ((stage 14 LISTS) `mapOf(…)` of `Any` values: each made one)
            if let Some(ts) = self.map_literal(e, &to) {
                return ts;
            }
            // ((stage 17 K12) a list or set literal: its elements of the result's element type, `covariance`)
            let literal = self.takes_coerced_elements(&to) && self.expect_elements(e, &to);
            let mut out = self.expr(e).owned(self.span(e.loc));
            if literal {
                self.expected_elem = None;
                out.ty = super::covariance::with_element_of(&out.ty, &to);
            }
            let from = out.ty.clone();
            if self.coerces(&from, &to) {
                // (made the shared object by the coercion alone)
                let v = self.finish(out, Want { some: false, shared: None, ..want }, e.loc);
                let span = self.span(e.loc);
                return self.coerce(v, &from, &to, span);
            }
            return self.finish(out, want, e.loc);
        }
        // ((stage 20) a value a member lends, `entry.clipMetadata()`: owned, as the place keeps it — a function's or a
        // lambda's result, a property's value —, past what lends it)
        let out = self.expr(e).owned(self.span(e.loc));
        if to_state && matches!(&out.ty, Ty::Named(m, _) if m == "MutableState") {
            let span = self.span(e.loc);
            let v = self.finish(out, want, e.loc);
            return quote_spanned!(span=> ::core::convert::Into::into(#v));
        }
        self.finish(out, want, e.loc)
    }

    pub(crate) fn finish(&self, out: Out, want: Want, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        let ts = out.ts;
        let kind = out.kind;
        let ts = match kind {
            OutKind::Local => quote_spanned!(span=> #ts.clone()),
            // (a drawing object lent mutably isn't `Clone`: Kotlin's reference to it is the `&mut` reborrowed)
            OutKind::RefMut if matches!(&out.ty, Ty::Named(n, _) if super::types::lent_mut_type(n)) => {
                quote_spanned!(span=> (&mut *#ts))
            }
            OutKind::RefMut => quote_spanned!(span=> (*#ts).clone()),
            OutKind::StrLit if !want.str_ok || want.any.is_some() => {
                quote_spanned!(span=> ::std::string::String::from(#ts))
            }
            _ => ts,
        };
        // (a value of its own type where a shared trait object goes: made one)
        let ts = match (want.shared, &out.ty) {
            (Some(ptr), Ty::Named(name, _))
                if !matches!(name.as_str(), "Arc" | "Rc") && super::resolve::trait_object(name).is_none() =>
            {
                match ptr {
                    Shared::Arc => quote_spanned!(span=> ::std::sync::Arc::new(#ts)),
                    Shared::Rc => quote_spanned!(span=> ::std::rc::Rc::new(#ts)),
                }
            }
            _ => ts,
        };
        match want.any {
            Some(w) => self.any_value(ts, &out.ty, kind, w, span),
            None if want.some
                && kind != OutKind::Null
                && !out.ty.is_nullable()
                && out.ty != Ty::Unknown
                && out.ty != Ty::Unit =>
            {
                quote_spanned!(span=> ::core::option::Option::Some(#ts))
            }
            None => ts,
        }
    }

    /// The receiver of a safe call (`a?.f()`) as a nullable: one of a type known not to be (Kotlin allows `?.` on it —
    /// a composition local KompozR holds non-null where Compose's is nullable: `LocalSoftwareKeyboardController.current?.hide()`)
    /// given in `Some`, the call's value still nullable as Kotlin types it.
    pub(crate) fn safe_receiver(&self, recv: Out, receiver: &Expr) -> TokenStream {
        let span = self.span(receiver.loc);
        let known = self.known_non_null(receiver, &recv);
        let value = self.finish(recv, Want::default(), receiver.loc);
        if known { quote_spanned!(span=> ::core::option::Option::Some(#value)) } else { value }
    }

    /// (stage 20) Whether the value of `e` (written as `o`) is known not to be null: a local smart-cast to non-null
    /// (`if (x != null)`, `if (x == null) return`: the value `Some` held, whatever its type is known to be), or a value
    /// of a type known that isn't nullable. Kotlin's `!!`, `?:` and `?.` on it are no-ops (its warnings).
    pub(crate) fn known_non_null(&self, e: &Expr, o: &Out) -> bool {
        let narrowed = match &e.kind {
            ExprKind::Name(n) => self.scopes.iter().rev().find_map(|s| s.get(&n.name)).is_some_and(|l| l.narrowed),
            ExprKind::Paren(inner) => return self.known_non_null(inner, o),
            // (an elvis's value is its right operand's where the left is null, whose type the value's doesn't tell:
            // `track.label ?: track.language ?: track.id`, the right nullable)
            ExprKind::Binary { op: BinaryOp::Elvis, .. } => return false,
            _ => false,
        };
        narrowed || (!o.ty.is_nullable() && o.ty != Ty::Unknown && o.kind != OutKind::Null)
    }

    /// (stage 20) A Kotlin warning (not in a pass written again: once).
    /// (stage 20) An error at `loc`, once (a pass written again doesn't repeat it).
    pub(crate) fn error_once(&mut self, loc: Loc, message: impl Into<String>) {
        let message = message.into();
        if !self.diags.list.iter().any(|d| d.loc == loc && d.message == message) {
            self.error(loc, message);
        }
    }

    pub(crate) fn warning(&mut self, loc: Loc, message: impl Into<String>) {
        if self.quiet_depth == 0 {
            let message = message.into();
            if !self.diags.list.iter().any(|d| d.loc == loc && d.message == message) {
                self.diags.warning(loc, message);
            }
        }
    }

    /// (stage 20) Kotlin's name of a type known, for a message (`IncomingCall`), or none.
    fn shown_ty(t: &Ty) -> String {
        let name = match t {
            Ty::Int => "Int",
            Ty::Long => "Long",
            Ty::Float => "Float",
            Ty::Double => "Double",
            Ty::Bool => "Boolean",
            Ty::Char => "Char",
            Ty::String => "String",
            Ty::Named(n, _) => n.as_str(),
            _ => return String::new(),
        };
        format!(" of type `{name}`")
    }

    /// A value made Kotlin's `Any` as the Rust API holds it (see [`AnyWrap`]): `LazyKey::new(v)`, in `Some` for an
    /// optional place; a nullable value mapped, `null` left `None`; a value of the type already as it is.
    fn any_value(&self, ts: TokenStream, ty: &Ty, kind: OutKind, w: AnyWrap, span: Span) -> TokenStream {
        if kind == OutKind::Null {
            return ts;
        }
        let name = w.type_name();
        let already = |t: &Ty| matches!(t, Ty::Named(n, _) if n == name);
        let path = match w.kind {
            AnyKind::LazyKey => {
                let f = respan(self.cx.paths.foundation.clone(), span);
                quote_spanned!(span=> #f::lazy::layout::LazyKey)
            }
            AnyKind::SlotKey => {
                let ui = respan(self.cx.paths.ui.clone(), span);
                quote_spanned!(span=> #ui::layout::SlotKey)
            }
        };
        match ty {
            Ty::Nullable(inner) if already(inner) => ts,
            Ty::Nullable(_) => quote_spanned!(span=> ::core::option::Option::map(#ts, #path::new)),
            t if already(t) => {
                if w.optional {
                    quote_spanned!(span=> ::core::option::Option::Some(#ts))
                } else {
                    ts
                }
            }
            _ => {
                let v = quote_spanned!(span=> #path::new(#ts));
                if w.optional { quote_spanned!(span=> ::core::option::Option::Some(#v)) } else { v }
            }
        }
    }

    /// An expression as written.
    pub(crate) fn expr(&mut self, e: &Expr) -> Out {
        let out = self.expr_untold(e);
        // (for the analysis: the types of names, member reads, calls)
        if matches!(e.kind, ExprKind::Name(_) | ExprKind::Member { .. } | ExprKind::Call { .. } | ExprKind::This { .. })
        {
            self.record_type(e.loc, &out.ty);
        }
        out
    }

    fn expr_untold(&mut self, e: &Expr) -> Out {
        if let Some(qualified) = self.imported_member(e) {
            return self.expr(&qualified);
        }
        let span = self.span(e.loc);
        match &e.kind {
            ExprKind::Name(n) => self.name(n, e.loc),
            ExprKind::Number(n) => self.number(n, e.loc, false),
            ExprKind::String(s) => self.string(s, e.loc),
            ExprKind::Char(c) => {
                let mut l = Literal::character(*c);
                l.set_span(span);
                Out::plain(quote!(#l), Ty::Char)
            }
            ExprKind::Bool(b) => {
                let ts = if *b { quote_spanned!(span=> true) } else { quote_spanned!(span=> false) };
                Out::plain(ts, Ty::Bool)
            }
            ExprKind::Null => Out {
                ts: quote_spanned!(span=> ::core::option::Option::None),
                ty: Ty::Nullable(Box::new(Ty::Unknown)),
                kind: OutKind::Null,
            },
            ExprKind::This { label } => match self.receiver(label.as_ref().map(|l| l.name.as_str())) {
                Some(r) => {
                    let i = crate::codegen::names::ident(&r.rust, span);
                    let ty = r.value.clone();
                    // (`self`, or a receiver lent by reference — `this@LookaheadScope` of an `&Rc<dyn LookaheadScope>`
                    // —: a clone where a value is taken, as Kotlin's reference is)
                    // (one lent mutably: a `&mut` held, reborrowed where one is taken)
                    let kind = if r.by_mut {
                        OutKind::RefMut
                    } else if (r.rust == "self" || r.by_ref) && !ty.is_copy() {
                        OutKind::Local
                    } else {
                        OutKind::Plain
                    };
                    Out { ts: quote!(#i), ty, kind }
                }
                None => {
                    self.error(
                        e.loc,
                        "`this` here has nothing to be (no extension function or receiver lambda around it)",
                    );
                    Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown)
                }
            },
            // ((stage 16) `super.member` and `super.f()` are a member's of the base, `super_call`; `super` alone —
            // `val s = super`, `super?.f()` — is Kotlin's SUPER_IS_NOT_AN_EXPRESSION)
            ExprKind::Super { .. } => {
                self.error(
                    e.loc,
                    "`super` is not an expression (Kotlin's rule): it is only written before a member, \
                     `super.name` or `super.f()` (`super<Base>.f()`)",
                );
                Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown)
            }
            ExprKind::Call { callee, type_args, args, trailing_lambda } => {
                // ((stage 14 FINAL) one taking a lambda: where a jump out of it lands, `jumps`)
                // ((stage 16) an annotated or parenthesized lambda too: `run(@Suppress("x") { … })`)
                let takes_lambda = trailing_lambda.is_some() || args.iter().any(|a| lambda_operand(&a.value));
                // ((stage 16 K3) a local class using its function's locals: given them, `class::captures`)
                let capturing = match &callee.kind {
                    ExprKind::Name(n) if !self.is_local(&n.name) => {
                        match self.user_class(&n.name).map(|c| c.rust.clone()) {
                            Some(rust) => self.capturing_lets(&rust, e.loc),
                            None => None,
                        }
                    }
                    _ => None,
                };
                // ((stage 16 K3) a generic class's constructor of its type argument given (`Box<Animal>(dog)`) or
                // told by the type wanted (`val x: Keeping<Animal> = Keeping.Value(Dog())`): what is given as its
                // type parameter's value made that type, as the receiver's type argument is)
                let bound = self.constructor_type_arg(e, callee, type_args);
                let outer_owner_arg = match bound {
                    Some(t) => Some(self.owner_arg.replace(t)),
                    None => None,
                };
                let mut o = if takes_lambda {
                    self.leaving_call(e.loc, |g| g.call(e, callee, type_args, args, trailing_lambda.as_deref()))
                } else {
                    self.call(e, callee, type_args, args, trailing_lambda.as_deref())
                };
                if let Some(outer) = outer_owner_arg {
                    self.owner_arg = outer;
                }
                if let Some(lets) = capturing {
                    let ts = &o.ts;
                    o.ts = quote_spanned!(span=> { #lets #ts });
                }
                // ((stage 16 K5) a generic class's constructor of its type arguments written, `Holder<Int, String>(4)`:
                // an object of those, its type parameters no argument tells (one only a `val`'s type names) too)
                if let Some(t) = self.written_constructor_ty(callee, type_args) {
                    let rt = self.rust_of_ty(&t, span);
                    let ts = &o.ts;
                    o.ts = quote_spanned!(span=> { let __kz_made: #rt = #ts; __kz_made });
                    o.ty = t;
                }
                // (what the call's own reading of its type leaves unknown, the expression's may tell)
                if o.ty.is_vague() {
                    let p = self.peek_ty(e);
                    if p != Ty::Unknown {
                        o.ty = p;
                    }
                }
                // ((stage 14 WPD) a factory's `create(T::class, …)` (Kotlin's `<T : ViewModel> create(modelClass:
                // Class<T>, …): T`): the ViewModel the app's class `T`)
                if matches!(&o.ty, Ty::Named(rc, a) if rc == "Rc" && matches!(a.as_slice(), [Ty::Named(v, _)] if v == "ViewModel"))
                    && matches!(&callee.kind, ExprKind::Member { .. })
                    && let Some(first) = args.iter().find(|a| a.name.is_none())
                    && let Some(class) = class_literal(&first.value)
                    && let Some(c) = self.user_class(&class.name)
                {
                    let span = self.span(e.loc);
                    let kt = self.kt(span);
                    let rust = c.rust.clone();
                    let t = ident(&rust, span);
                    let v = o.ts;
                    o = Out::plain(quote_spanned!(span=> #kt::KtAs::<#t>::kt_as(&*#v)), Ty::named(&rust));
                }
                o
            }
            // ((stage 14 FINAL-T) `super.metadata`: a property of the base (an API interface's default getter too))
            ExprKind::Member { receiver, safe: false, name } if matches!(receiver.kind, ExprKind::Super { .. }) => {
                let ExprKind::Super { ty, label } = &receiver.kind else { unreachable!() };
                self.super_call(ty.as_deref(), label.as_ref(), name, &[], false, e.loc)
            }
            ExprKind::Member { receiver, safe, name } => self.member(receiver, *safe, name, e.loc),
            ExprKind::Index { receiver, indices } => self.index(receiver, indices, e.loc),
            // (stage 13 WP1) A class reference `Type::class` (a ViewModel's, what a factory is given): the API's
            // `KClass::of::<Type>()` (kotlin.reflect's KClass of a ViewModel).
            ExprKind::CallableRef { receiver: Some(r), name } if name.name == "class" => self.class_literal(r, e.loc),
            // ((stage 14 WPB) the lambda calling it: `capture`)
            ExprKind::CallableRef { receiver, name } => self.callable_ref(receiver.as_deref(), name, e.loc),
            ExprKind::Lambda(l) => {
                let ts = self.lambda(l, None, None);
                let ty = self.lambda_value_ty(l, Some(self.lambda_took_it));
                Out::plain(ts, ty)
            }
            ExprKind::AnonymousFunction(f) => self.anonymous_function(f),
            // ((stage 18) a style scope of the crate's made of the style scope: `StyleScopeRef(this)`)
            ExprKind::Object { supers, body } if let Some((by, scope)) = self.style_scope_by(supers, body) => {
                let span = self.span(e.loc);
                let foundation = respan(self.cx.paths.foundation.clone(), span);
                // (the lent scope itself, not a copy of its reference)
                let v = self.expr(by).ts;
                Out::plain(quote_spanned!(span=> #foundation::style::StyleScopeRef(#v)), Ty::named(&scope))
            }
            ExprKind::Object { supers, body } => {
                let ty = self.object_expr_ty(supers, e.loc);
                Out::plain(self.object_expr_value(supers, body, e.loc), ty)
            }
            ExprKind::Prefix { op, operand } => self.prefix(*op, operand, e.loc),
            ExprKind::Postfix { op, operand } => self.postfix(*op, operand, e.loc),
            // ((stage 16) an operator or infix function given a lambda — `x then { if (…) return }` of an `inline infix
            // fun` —: where a jump out of it lands, as a call's, `jumps`)
            ExprKind::Binary { op, lhs, rhs } if lambda_operand(lhs) || lambda_operand(rhs) => {
                self.leaving_call(e.loc, |g| g.binary(*op, lhs, rhs, e.loc))
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, e.loc),
            ExprKind::Infix { name, lhs, rhs } if lambda_operand(lhs) || lambda_operand(rhs) => {
                self.leaving_call(e.loc, |g| g.infix(name, lhs, rhs, e.loc))
            }
            ExprKind::Infix { name, lhs, rhs } => self.infix(name, lhs, rhs, e.loc),
            ExprKind::Is { expr: inner, negated, ty } => self.is_check(inner, *negated, ty, e.loc),
            ExprKind::As { expr: inner, safe, ty } => self.cast_expr(inner, *safe, ty, e.loc),
            ExprKind::If { condition, then, otherwise } => {
                self.if_expr(condition, then, otherwise.as_ref(), Tail::Value(Want::default()), e.loc)
            }
            ExprKind::When(w) => self.when(w, Tail::Value(Want::default()), e.loc),
            ExprKind::Try(t) => self.try_expr(t, Tail::Value(Want::default()), e.loc),
            ExprKind::Paren(inner) => {
                let o = self.expr(inner);
                let ts = o.ts;
                Out { ts: quote_spanned!(span=> (#ts)), ty: o.ty, kind: o.kind }
            }
            ExprKind::Return { .. } | ExprKind::Break { .. } | ExprKind::Continue { .. } => {
                Out::plain(self.jump(e), Ty::Unknown)
            }
            ExprKind::Throw(v) => self.throw_expr(v, e.loc),
            ExprKind::Annotated { expr, .. } => self.expr(expr),
            // (the parser said what is wrong)
            ExprKind::Error => Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown),
        }
    }

    /// `a === b`: the same object — two shared values (`Rc`, `Arc`) by their pointers, a user's class (a reference
    /// already: its `==` is its identity unless `equals` is overridden), an object or an enum entry by `==`; `null`
    /// on a side as `==` does. A data class's value has no identity of its own here (its copies are Rust's values):
    /// an error.
    fn identical(&mut self, same: bool, lhs: &Expr, rhs: &Expr, loc: Loc) -> Out {
        // ((stage 14 LISTS) of shared mutable collections: the same object)
        if let Some(ts) = self.collection_identical(same, lhs, rhs, loc) {
            return Out::plain(ts, Ty::Bool);
        }
        let span = self.span(loc);
        let (at, bt) = (self.peek_ty(lhs).non_null(), self.peek_ty(rhs).non_null());
        // ((stage 16 K4) two objects of one interface of other type arguments — one seen through its variance's
        // adapter —: the same object only when they are one allocation, the adapter never the object it adapts)
        if self.other_arguments_of_one_plain_class(&at, &bt) {
            let (a, b) = (self.expr(lhs).ts, self.expr(rhs).ts);
            let ts = quote_spanned!(span=> ::std::rc::Rc::as_ptr(&#a.__kz_this) as *const () == ::std::rc::Rc::as_ptr(&#b.__kz_this) as *const ());
            return Out::plain(if same { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
        }
        if self.other_arguments_of_one_interface(&at, &bt) {
            let (a, b) = (self.expr(lhs).ts, self.expr(rhs).ts);
            let ts =
                quote_spanned!(span=> ::core::ptr::addr_eq(::std::rc::Rc::as_ptr(&#a), ::std::rc::Rc::as_ptr(&#b)));
            return Out::plain(if same { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
        }
        let pointer = |t: &Ty| match t {
            Ty::Named(n, a) if matches!(n.as_str(), "Rc" | "Arc") && a.len() == 1 => Some(n.clone()),
            _ => None,
        };
        if let (Some(p), Some(_)) = (pointer(&at), pointer(&bt))
            && !matches!(lhs.kind, ExprKind::Null)
            && !matches!(rhs.kind, ExprKind::Null)
        {
            let (a, b) = (self.expr(lhs).ts, self.expr(rhs).ts);
            let ptr =
                if p == "Arc" { quote_spanned!(span=> ::std::sync::Arc) } else { quote_spanned!(span=> ::std::rc::Rc) };
            let ts = quote_spanned!(span=> #ptr::ptr_eq(&#a, &#b));
            return Out::plain(if same { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
        }
        // ((stage 14 FINAL-T) a plain class's object and a value of `Any`/`Any?`, `this === other` in `equals`: the
        // same object — its shared state's —, never its `equals`)
        let any = |t: &Ty| super::hierarchy::is_any(t);
        let plain = |t: &Ty| {
            t.owner().and_then(|o| self.user_class_rust(o)).is_some_and(|c| {
                c.shape == super::class::Shape::Plain && !c.is_dyn() && c.inherit == super::hierarchy::Inherit::Final
            })
        };
        if any(&at) != any(&bt) && (plain(&at) || plain(&bt)) {
            let (vt, o_nullable) = if any(&at) {
                (bt.clone(), self.peek_ty(lhs).is_nullable())
            } else {
                (at.clone(), self.peek_ty(rhs).is_nullable())
            };
            let (v, o) = if any(&at) { (self.value(rhs), self.value(lhs)) } else { (self.value(lhs), self.value(rhs)) };
            let kt = self.kt(span);
            let t = self.rust_of_ty(&vt, span);
            let o = if o_nullable {
                quote_spanned!(span=> ::core::option::Option::as_deref(&#o))
            } else {
                quote_spanned!(span=> ::core::option::Option::Some(&*#o))
            };
            let ts = quote_spanned!(span=> #kt::kt_same_as(&#v, #o, |x: &#t| ::std::rc::Rc::as_ptr(&x.__kz_this) as *const ()));
            return Out::plain(if same { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
        }
        let data = |t: &Ty| {
            t.owner().and_then(|o| self.user_class_rust(o)).is_some_and(|c| c.shape == super::class::Shape::Data)
        };
        if data(&at) || data(&bt) {
            self.error(loc, "`===` of a data class's values: they have no identity of their own in KompozR (compare them with `==`)");
            return Out::plain(quote_spanned!(span=> false), Ty::Bool);
        }
        let op = if same { BinaryOp::Eq } else { BinaryOp::NotEq };
        self.binary(op, lhs, rhs, loc)
    }

    /// `x is T`: kt's `kt_is` (a cast through `KtAs` that succeeds); `!is` its negation.
    fn is_check(&mut self, inner: &Expr, negated: bool, ty: &Type, loc: Loc) -> Out {
        // (stage 14 WPB) Of a standard exception class: the exception's class.
        if let Some(out) = self.exception_is(inner, negated, ty, loc) {
            return out;
        }
        // ((stage 14 LISTS) a list asked whether it is a `MutableList`: `collections`)
        if let Some(out) = self.collection_cast(inner, false, true, ty, loc) {
            let ts = out.ts;
            return Out::plain(if negated { quote!(!#ts) } else { ts }, Ty::Bool);
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        // ((stage 16 K6) a case of a sealed type the API has as an enum's variant, `is DragData.Text`: the variant)
        if let Some(pattern) = self.api_variant_pattern(ty, span) {
            let o = self.expr(inner);
            let v = o.ts;
            let pattern = if o.ty.is_nullable() {
                quote_spanned!(span=> ::core::option::Option::Some(#pattern))
            } else {
                pattern
            };
            let ts = quote_spanned!(span=> ::core::matches!(&#v, #pattern));
            return Out::plain(if negated { quote_spanned!(span=> !#ts) } else { ts }, Ty::Bool);
        }
        // ((stage 14 WPA) `this is T` in an interface's or open class's member: the object's class)
        if let ExprKind::This { label } = &inner.kind
            && let Some(r) = self.receivers.iter().rev().find(|r| match label {
                Some(l) => r.labels.contains(&l.name),
                None => true,
            })
            && self.receiver_in_trait(r)
        {
            let r = r.clone();
            let (_, target) = self.cast_target(ty, &r.value, span);
            let ts = quote_spanned!(span=> #kt::kt_as_this::<#target, _>(self).is_some());
            return Out::plain(if negated { quote_spanned!(span=> !#ts) } else { ts }, Ty::Bool);
        }
        let o = self.expr(inner);
        let nullable_dyn =
            o.ty.is_nullable() && self.cast_operand_of(quote!(x), &o.ty.non_null(), span).to_string() != "x";
        let operand = self.cast_operand_of(o.ts, &o.ty, span);
        let (_, target) = self.cast_target(ty, &o.ty, span);
        // ((stage 16 K5) an API interface's object asked whether it is of the user's class: the object's class)
        let ts = if let Some(object) = self.api_object_operand(&operand, &o.ty, ty, span) {
            quote_spanned!(span=> #kt::kt_is::<#target, _>(&#object))
        // ((stage 14 WPB) a nullable shared object, `Any?`: what it holds, null being none)
        } else if nullable_dyn {
            let v = self.fresh("o", span);
            quote_spanned!(span=> ::core::option::Option::is_some_and(::core::option::Option::as_ref(&#operand),
                |#v| #kt::kt_is::<#target, _>(&**#v)))
        } else {
            quote_spanned!(span=> #kt::kt_is::<#target, _>(&#operand))
        };
        Out::plain(if negated { quote_spanned!(span=> !#ts) } else { ts }, Ty::Bool)
    }

    /// (stage 16 K6) The pattern of an API enum's variant a Kotlin type names — a case of a sealed type the API has as
    /// an enum (`DragData.Text`: `DragData::Text { .. }`, whatever the variant holds) —; none for another type.
    pub(crate) fn api_variant_pattern(&self, ty: &Type, span: proc_macro2::Span) -> Option<TokenStream> {
        let item = self.api_variant(ty)?;
        let (e, v) = (self.variant_owner(item, span), ident(item.rust, span));
        Some(quote_spanned!(span=> #e::#v { .. }))
    }

    /// (updater) The enum an API variant `item` is of, as the generated Rust names it: by its path where the
    /// prelude doesn't bring it into scope (kompoz-http's `Frame`, `::kompoz::http::websocket::frame::Frame`) or the
    /// name is another crate's there.
    pub(crate) fn variant_owner(&self, item: &crate::index::Item, span: proc_macro2::Span) -> TokenStream {
        self.crate_qualified(item.owner, item.krate, span).unwrap_or_else(|| {
            let e = ident(item.owner, span);
            quote!(#e)
        })
    }

    /// (stage 20) A value smart-cast to an API enum's variant (a local narrowed by `is`, see
    /// [`Gen::api_variant_pattern`]): its field `name` by its Kotlin name (`command.text` of an
    /// `EditCommand.CommitText`), the variant's field bound by a `match` and cloned, of the field's type.
    pub(crate) fn variant_field(&mut self, receiver: &Expr, name: &Ident, loc: Loc) -> Option<Out> {
        let ExprKind::Name(n) = &receiver.kind else { return None };
        let local = self.local(&n.name)?;
        let item = local.variant?;
        let p = item.params.iter().find(|p| p.kotlin == name.name)?;
        let span = self.span(loc);
        let (e, v) = (self.variant_owner(item, span), ident(item.rust, span));
        let f = ident(p.rust, span);
        let value = ident(&local.rust, span);
        let ts = quote_spanned!(span=> match &#value {
            #e::#v { #f, .. } => ::core::clone::Clone::clone(#f),
            _ => ::core::unreachable!(),
        });
        Some(Out::plain(ts, Ty::from_rust(p.ty)))
    }

    /// (stage 20) The API enum's variant a Kotlin type names (see [`Gen::api_variant_pattern`]).
    pub(crate) fn api_variant(&self, ty: &Type) -> Option<&'static crate::index::Item> {
        let TypeKind::Named(segs) = &ty.kind else { return None };
        let [outer @ .., last] = segs.as_slice() else { return None };
        if outer.is_empty() {
            return None;
        }
        let kotlin: Vec<&str> = outer.iter().map(|s| s.name.name.as_str()).collect();
        let kotlin = kotlin.join(".");
        // (a case the API has a type of its own for, which its variant holds — `FileKitPickerState.Completed`, a
        // `FileKitPickerStateCompleted` —: that type's cast)
        let case = format!("{kotlin}.{}", last.name.name);
        if self.user_class(&kotlin).is_some()
            || self.user_class(&case).is_some()
            || crate::index::rust_type(&case).is_some()
        {
            return None;
        }
        let owner = crate::index::rust_type(&kotlin)
            .map(str::to_string)
            .unwrap_or_else(|| super::last_segment(&kotlin).to_string());
        lookup(&last.name.name).iter().find(|i| i.kind == Kind::Variant && i.owner == owner)
    }

    /// `x as T` / `x as? T`: through kt's `KtAs` (a value of `T` itself, or a shared trait object's crate saying which
    /// concrete types its objects can be — an `Arc<dyn Shape>` as a `RoundedCornerShape`); `as T` a ClassCastException
    /// when it isn't one, `as? T` null then. A nullable target (`as T?`) is the safe cast's.
    pub(crate) fn cast_expr(&mut self, inner: &Expr, safe: bool, ty: &Type, loc: Loc) -> Out {
        if let Some(out) = self.exception_cast(inner, safe, ty, loc) {
            return out;
        }
        // ((stage 14 LISTS) a list cast to a `MutableList`: `collections`)
        if let Some(out) = self.collection_cast(inner, safe, false, ty, loc) {
            return out;
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        // ((stage 16 K6) to a case of a sealed type the API has as an enum's variant, `as? DragData.Text`: the value
        // itself when it is that variant (its members are the enum's), as Kotlin's smart cast keeps the object)
        if let Some(pattern) = self.api_variant_pattern(ty, span) {
            let o = self.expr(inner);
            let base = o.ty.non_null();
            let v = self.fresh("v", span);
            let ts = o.ts;
            let held = if o.ty.is_nullable() {
                quote_spanned!(span=> ::core::option::Option::Some(#v @ #pattern))
            } else {
                quote_spanned!(span=> #v @ #pattern)
            };
            let found = quote_spanned!(span=> match ::core::clone::Clone::clone(&#ts) {
                #held => ::core::option::Option::Some(#v),
                _ => ::core::option::Option::None,
            });
            return if safe || ty.nullable {
                Out::plain(found, base.nullable())
            } else {
                Out::plain(quote_spanned!(span=> #kt::not_null(#found)), base)
            };
        }
        // ((stage 14 WPA) `this as T` in an interface's or open class's member: the object's class)
        if let ExprKind::This { label } = &inner.kind
            && let Some(r) = self.receivers.iter().rev().find(|r| match label {
                Some(l) => r.labels.contains(&l.name),
                None => true,
            })
            && self.receiver_in_trait(r)
        {
            let r = r.clone();
            let (base, target) = self.cast_target(ty, &r.value, span);
            let ts = quote_spanned!(span=> #kt::kt_as_this::<#target, _>(self));
            return if safe || ty.nullable {
                Out::plain(ts, base.nullable())
            } else {
                Out::plain(quote_spanned!(span=> #kt::not_null(#ts)), base)
            };
        }
        let o = self.expr(inner);
        let target_ty = Type { nullable: false, ..ty.clone() };
        // ((stage 14 WPD) an API trait object cast to another API trait its objects may implement, which the first's
        // `as_<other>` tells — `owner as? HasDefaultViewModelProviderFactory` of a `ViewModelStoreOwner?`)
        if let Some(tn) = target_ty.simple_name()
            && self.user_class(&tn).is_none()
            && let Some(from) = o.ty.non_null().owner().map(str::to_string)
            && let Some(item) = members_of(&from, &format!("as{tn}"))
                .find(|i| i.kind == Kind::Method && i.params.is_empty() && i.ret.starts_with("Option<"))
        {
            let m = ident(item.rust, span);
            let v = self.fresh("o", span);
            let r = o.ts;
            let ts = if o.ty.is_nullable() {
                quote_spanned!(span=> ::core::option::Option::and_then(::core::option::Option::as_ref(&#r),
                    |#v| #v.#m()))
            } else {
                quote_spanned!(span=> #r.#m())
            };
            let base = Ty::named(&tn);
            return if safe || ty.nullable {
                Out::plain(ts, base.nullable())
            } else {
                Out::plain(quote_spanned!(span=> #kt::not_null(#ts)), base)
            };
        }
        // ((stage 14 FINAL-T) an API interface's shared object cast to the user's interface, `(it as SampleKey)` of
        // a `NavKey`: the user's class it holds (each of the text's implementing it tried), as the interface's)
        if !o.ty.is_nullable()
            && let Some((tr, classes)) = self.api_dyn_to_user_trait(&o.ty, &target_ty)
        {
            let r = o.ts;
            let t = proc_macro2::Ident::new(&tr, span);
            let v = self.fresh("o", span);
            let tries = classes.iter().map(|c| {
                let c = proc_macro2::Ident::new(c, span);
                quote_spanned! {span=>
                    if let ::core::option::Option::Some(x) = #kt::KtAs::<#c>::kt_as_safe(&**#v) {
                        return ::core::option::Option::Some(::std::rc::Rc::new(x) as ::std::rc::Rc<dyn #t>);
                    }
                }
            });
            let ts = quote_spanned! {span=>
                (|| -> ::core::option::Option<::std::rc::Rc<dyn #t>> {
                    let #v = &#r;
                    #(#tries)*
                    ::core::option::Option::None
                })()
            };
            let base = Ty::named(&tr);
            return if safe || ty.nullable {
                Out::plain(ts, base.nullable())
            } else {
                Out::plain(quote_spanned!(span=> #kt::not_null(#ts)), base)
            };
        }
        let operand = self.cast_operand_of(o.ts, &o.ty, span);
        let (base, target) = self.cast_target(ty, &o.ty, span);
        // ((stage 16 K5) an object of an API interface whose objects tell their class (`Arc<dyn Shape>`) cast to the
        // user's class: the object, by its class)
        if let Some(object) = self.api_object_operand(&operand, &o.ty, &target_ty, span) {
            return if safe || ty.nullable {
                Out::plain(quote_spanned!(span=> #kt::KtAs::<#target>::kt_as_safe(&#object)), base.nullable())
            } else {
                // (not one: Kotlin's ClassCastException)
                Out::plain(quote_spanned!(span=> #kt::KtAs::<#target>::kt_as(&#object)), base)
            };
        }
        // ((stage 14 WPD) an API interface's shared object cast to the user's class implementing it — `data.visuals
        // as? MyVisuals` —: the trait object it holds, which its crate casts)
        let operand =
            if self.api_dyn_to_class(&o.ty, &target_ty) { quote_spanned!(span=> (*#operand)) } else { operand };
        // ((stage 14 WPB) a nullable shared object, `Any?` (`equals(other: Any?)`'s): what it holds, if it holds one)
        if o.ty.is_nullable() && self.cast_operand_of(quote!(x), &o.ty.non_null(), span).to_string() != "x" {
            let v = self.fresh("o", span);
            let ts = quote_spanned!(span=> ::core::option::Option::and_then(::core::option::Option::as_ref(&#operand),
                |#v| #kt::KtAs::<#target>::kt_as_safe(&**#v)));
            return if safe || ty.nullable {
                Out::plain(ts, base.nullable())
            } else {
                Out::plain(quote_spanned!(span=> #kt::not_null(#ts)), base)
            };
        }
        if safe || ty.nullable {
            let ts = quote_spanned!(span=> #kt::KtAs::<#target>::kt_as_safe(&#operand));
            Out::plain(ts, base.nullable())
        } else {
            let ts = quote_spanned!(span=> #kt::KtAs::<#target>::kt_as(&#operand));
            Out::plain(ts, base)
        }
    }

    // ---- Names -------------------------------------------------------------------------------------------------

    fn name(&mut self, n: &Ident, loc: Loc) -> Out {
        let span = self.span(loc);
        let kt = self.kt(span);
        if let Some(l) = self.local(&n.name) {
            if let Some(at) = l.at {
                self.record_ref(n.loc, crate::analysis::Target::Local(at));
            }
            let i = ident(&l.rust, span);
            if l.kind == LocalKind::Delegated {
                return Out::plain(quote_spanned!(span=> #kt::KtDelegate::get_value(&#i)), l.ty);
            }
            let copied = l.ty.is_copy() || (matches!(l.ty, Ty::Fun(_)) && !l.kept_closure && !l.shared_closure);
            let kind = if l.mut_ref {
                OutKind::RefMut
            } else if copied {
                OutKind::Plain
            } else {
                OutKind::Local
            };
            return Out { ts: quote!(#i), ty: l.ty, kind };
        }
        // A member of an implicit receiver (a property: its getter).
        if let Some((recv, item)) = self.receiver_member(&n.name, |i| i.params.is_empty()) {
            let r = crate::codegen::names::ident(&recv.rust, span);
            let m = ident(item.rust, span);
            let ty = owner_arg_ret(&recv.value, item.ret);
            // ((updater) a public field of the API's struct, `incoming` in a WebSocket's block, `oldTokens` in
            // `refreshTokens { }`: the field itself, a clone of it, as `x.field` is read)
            if item.has(crate::index::flags::FIELD) {
                return Out::plain(quote_spanned!(span=> ::core::clone::Clone::clone(&#r.#m)), ty);
            }
            // ((stage 18) `density` in a scope that is a Density, a DrawScope's: Kotlin's Float)
            if let Some(own) = density_shadowing(&recv.ty, item) {
                let g = ident(own.rust, span);
                return Out::plain(quote_spanned!(span=> #r.#g().density), Ty::Float);
            }
            // ((stage 17 K11) a property of a Rust name a function of the receiver's has too: through its type)
            if item.receiver == crate::index::Receiver::Ref
                && let Some(t) = self.shadowed_owner(&recv.ty, item)
            {
                let t = ident(&t, span);
                let a = self.ufcs_receiver(quote!(#r), &recv.value, recv.by_ref || recv.by_mut, span);
                return Out::plain(quote_spanned!(span=> #t::#m(#a)), ty);
            }
            return Out::plain(quote_spanned!(span=> #r.#m()), ty);
        }
        // ((stage 18) a member extension property of an implicit receiver whose receiver is another implicit one —
        // `lookaheadScopeCoordinates` of a LookaheadScope, read where a PlacementScope is `this` too (Compose's
        // `PlacementScope.lookaheadScopeCoordinates` in a LookaheadScope): the nearer receiver's member given the other)
        if let Some(ts) = self.member_extension_property(&n.name, span) {
            return ts;
        }
        // (stage 14 WPA) an entry of the enum class whose member this is (`LOW` in `Rank`'s body): `Rank::LOW`
        if let Some((owner, ty)) = self.receivers.iter().rev().find_map(|r| {
            lookup(&n.name)
                .iter()
                .find(|i| i.kind == Kind::Variant && i.owner == r.ty.as_str() && i.krate.is_empty())
                .map(|i| (r.ty.clone(), Ty::from_rust(i.ret)))
        }) {
            let o = ident(&owner, span);
            let v = self.name_ident(&n.name, n.loc);
            return Out::plain(quote_spanned!(span=> #o::#v), ty);
        }
        // ((stage 17 K12) a Kotlin standard member of an implicit receiver — `length` in `val String.twin get() =
        // length`, `size` of a list's —, or the file's extension property of it: `this.name`, Kotlin's order putting
        // the receiver's members before the top level's)
        if let Some((r, ty)) = self.implicit_this_for(&n.name, false) {
            let recv = self.implicit_this_out(&r, ty, span);
            return self.property_read(recv, n, loc);
        }
        if let Some(v) = self.file.vals.get(&n.name).cloned() {
            self.record_ref(n.loc, crate::analysis::Target::Declaration(n.name.clone()));
            let i = ident(&v.rust, span);
            return match v.form {
                ValForm::Const | ValForm::Static => Out::plain(quote!(#i), v.ty),
                ValForm::StrConst => Out { ts: quote!(#i), ty: Ty::String, kind: OutKind::StrLit },
                ValForm::ThreadLocal => Out::plain(quote_spanned!(span=> #i.with(::core::clone::Clone::clone)), v.ty),
                // ((stage 14 WPB) a top-level `var` or delegated property: through its delegate)
                ValForm::Shared { .. } => {
                    Out::plain(quote_spanned!(span=> #i.with(|__kz_d| #kt::KtDelegate::get_value(__kz_d))), v.ty)
                }
                // ((stage 14 WPB) a property with accessors: its getter)
                ValForm::Accessors { .. } => Out::plain(quote_spanned!(span=> #i()), v.ty),
            };
        }
        if n.name == "Unit" {
            return Out::plain(quote_spanned!(span=> ()), Ty::Unit);
        }
        // (a user's object, or a class's companion: its value)
        if let Some((ts, ty)) = self.user_name_value(&n.name, span) {
            if let Some(c) = self.user_class(&n.name) {
                let kotlin = c.kotlin.clone();
                self.record_ref(n.loc, crate::analysis::Target::Declaration(kotlin));
            }
            return Out::plain(ts, ty);
        }
        // kotlin.math's constants (`PI`).
        if let Some(item) = lookup(&n.name)
            .iter()
            .find(|i| i.kind == Kind::Value && i.krate == "kompoz_runtime" && i.module.starts_with("kt"))
        {
            let i = ident(item.rust, span);
            return Out::plain(quote_spanned!(span=> #kt::#i), Ty::from_rust(item.ret));
        }
        let value = lookup(&n.name).iter().find(|i| i.kind == Kind::Value && i.owner.is_empty());
        // ((stage 18 E) a property Rust has as a function, `vicoTheme`)
        if let Some(item) = top_level_getter(&n.name).filter(|_| value.is_none()) {
            let i = self.item_path(item, span);
            return Out::plain(quote_spanned!(span=> #i()), Ty::from_rust(item.ret));
        }
        let i = self.name_ident(&value_name(&n.name), loc);
        match value {
            // (the API's value objects and constants: `Modifier`, `LocalDensity`, `RectangleShape`; (stage 20) one the
            // prelude doesn't bring into scope by its path; a text constant, `&'static str`, Kotlin's `String` taken as
            // a literal is — made one where a `String` goes)
            Some(item) if item.ret == "&'static str" || item.ret == "&str" => {
                Out { ts: self.item_path(item, span), ty: Ty::String, kind: OutKind::StrLit }
            }
            Some(item) => Out::plain(self.item_path(item, span), Ty::from_rust(item.ret)),
            // A value whose declaration isn't seen here: a top-level `val` of another `kompoz!` or `.kr` file (a
            // thread-local), or Rust's own; read as Kotlin reads it. ((stage 20) a function's name, or a class's
            // without a companion object, isn't one: Kotlin's error, `unused`)
            None => {
                if let Some(message) = self.bare_name_error(&n.name) {
                    self.error_once(n.loc, message);
                }
                // ((stage 20) an API type's value — a unit struct, Ktor's plugin object `HttpTimeout` — the prelude
                // doesn't bring into scope: by its path)
                if let Some(r) = crate::index::rust_type(&n.name)
                    && let Some(path) = self.outside_path(r, None, span)
                {
                    return Out::plain(path, Ty::named(r));
                }
                Out::plain(quote_spanned!(span=> #kt::top_level!(#i)), Ty::Unknown)
            }
        }
    }

    /// (stage 18) A member extension property `kotlin` of an implicit receiver, its extension receiver another
    /// implicit one: the index's member of the nearest receiver taking one parameter, of a type another receiver is
    /// (nearest first), called with that receiver. Kotlin's `PlacementScope.lookaheadScopeCoordinates`, a member of
    /// `LookaheadScope`.
    pub(crate) fn member_extension_property(&mut self, kotlin: &str, span: Span) -> Option<Out> {
        let owner_of = |ty: &str| {
            let t = ty.trim().trim_start_matches('&').trim();
            let t = t.strip_prefix("mut ").unwrap_or(t).trim();
            let t = t.strip_prefix("dyn ").unwrap_or(t).trim();
            let t = t.split('<').next().unwrap_or(t);
            t.rsplit("::").next().unwrap_or(t).to_string()
        };
        let receivers = self.receivers.clone();
        // (of the receivers' members, an interface's first — called on the scope object it is (`Rc<dyn
        // LookaheadScope>` derefs to it), given the other receiver lent —, the nearest receiver's first)
        let mut found: Option<(usize, usize, &index::Item)> = None;
        for (k, a) in receivers.iter().enumerate().rev() {
            for item in members_read(&a.ty, kotlin).filter(|i| i.params.len() == 1 && i.params[0].lambda.is_none()) {
                let wanted = owner_of(item.params[0].ty);
                let Some(j) = (0..receivers.len())
                    .rev()
                    .find(|&j| j != k && index::deref_chain(&receivers[j].ty).contains(&wanted.as_str()))
                else {
                    continue;
                };
                let better = match found {
                    None => true,
                    Some((_, _, it)) => !item.via.is_empty() && it.via.is_empty(),
                };
                if better {
                    found = Some((k, j, item));
                }
            }
        }
        let (k, j, item) = found?;
        let a = self.use_receiver(&receivers[k]);
        let b = self.use_receiver(&receivers[j]);
        let (ai, bi) = (ident(&a.rust, span), ident(&b.rust, span));
        let m = ident(item.rust, span);
        Some(Out::plain(quote_spanned!(span=> #ai.#m(&#bi)), Ty::from_rust(item.ret)))
    }

    /// The innermost implicit receiver with a member `kotlin` (that `accept` takes), and the member.
    pub(crate) fn receiver_member(
        &mut self,
        kotlin: &str,
        accept: impl Fn(&crate::index::Item) -> bool,
    ) -> Option<(ImplicitReceiver, &'static crate::index::Item)> {
        let found = self
            .receivers
            .iter()
            .rev()
            .find_map(|r| members_read(&r.ty, kotlin).find(|i| accept(i)).map(|i| (r.clone(), i)))?;
        // (a use: captured from a lambda)
        let used = self.use_receiver(&found.0);
        Some((used, found.1))
    }

    /// (stage 17 K12) The innermost implicit receiver of a Kotlin type with a standard member `name` (the kt shims':
    /// a `String`'s `length`, a list's `size`, a nullable text's `isNullOrEmpty()`; a property where `!call`), or a
    /// file's extension of that name for its type (`twin` in another extension of `String`): the `this` a name alone
    /// means there. A scope's type (`RowScope`) has its own members, the index's, which come first.
    pub(crate) fn implicit_this_for(&self, name: &str, call: bool) -> Option<(ImplicitReceiver, Ty)> {
        self.receivers.iter().rev().find_map(|r| {
            // (its value's type — an open class's objects', which its extensions are found by —, or its Kotlin type)
            [r.value.clone(), super::call::receiver_kotlin_ty(r)]
                .into_iter()
                .find(|v| self.kotlin_member_of(v, name, call))
                .map(|v| (r.clone(), v))
        })
    }

    /// (stage 17 K12) Whether a value of `v`, an implicit receiver's, has `name` as a Kotlin standard member or the
    /// file's extension (see [`Gen::implicit_this_for`]).
    pub(crate) fn kotlin_member_of(&self, v: &Ty, name: &str, call: bool) -> bool {
        if *v == Ty::Unknown {
            return false;
        }
        // (the standard members of Kotlin's own types; not the scope functions every value has, `let`, `apply`, which
        // the call's own resolution reaches)
        let standard =
            kt_members(name, v.kt_traits()).iter().any(|i| i.via != "KtScope" && (call || i.params.is_empty()));
        standard
            || if call {
                Self::extension_owners(v).iter().any(|o| self.file.extension(name, Some(o)).is_some())
            } else {
                self.file_extension_property_ty(v, name).is_some()
            }
    }

    /// (stage 17 K12) The implicit receiver `r` as a value of type `ty` (`self`, `__kz_recv`, a lambda's scope).
    pub(crate) fn implicit_this_out(&mut self, r: &ImplicitReceiver, ty: Ty, span: Span) -> Out {
        let r = self.use_receiver(r);
        let ri = crate::codegen::names::ident(&r.rust, span);
        Out { ts: quote!(#ri), ty, kind: if r.owned() { OutKind::Local } else { OutKind::Plain } }
    }

    // ---- Literals ----------------------------------------------------------------------------------------------

    /// A number as Kotlin types it: an `Int` unsuffixed (Rust infers it, `i32` by default), `1L` → `1_i64`, `1f` →
    /// `1_f32`, `1.5` a `f64`; `as_float`: an `Int` literal written as a float (`2` next to a `Float`).
    pub(crate) fn number(&mut self, n: &Number, loc: Loc, as_float: bool) -> Out {
        let span = self.span(loc);
        let digits = n.digits();
        let prefix = match n.radix {
            16 => "0x",
            2 => "0b",
            _ => "",
        };
        let (text, ty) = match n.kind {
            NumberKind::Int => {
                let fits = u64::from_str_radix(&digits, n.radix).is_ok_and(|v| v <= i32::MAX as u64);
                if as_float && n.radix == 10 {
                    (format!("{digits}.0"), Ty::Float)
                } else if fits {
                    (format!("{prefix}{digits}"), Ty::Int)
                } else {
                    (format!("{prefix}{digits}_i64"), Ty::Long)
                }
            }
            NumberKind::Long => (format!("{prefix}{digits}_i64"), Ty::Long),
            // (Kotlin's `u` literal a `UInt`, a `ULong` when it doesn't fit, as Kotlin's)
            NumberKind::UInt if u32::from_str_radix(&digits, n.radix).is_ok() => {
                (format!("{prefix}{digits}_u32"), Ty::OtherInt(IntTy::U32))
            }
            NumberKind::UInt | NumberKind::ULong => (format!("{prefix}{digits}_u64"), Ty::OtherInt(IntTy::U64)),
            NumberKind::Float => {
                let d = if digits.starts_with('.') { format!("0{digits}") } else { digits.clone() };
                (format!("{d}_f32"), Ty::Float)
            }
            NumberKind::Double => {
                let d = if digits.starts_with('.') { format!("0{digits}") } else { digits.clone() };
                let d = if d.contains(['.', 'e', 'E']) { d } else { format!("{d}.0") };
                (d, Ty::Double)
            }
        };
        let ts: TokenStream = match text.parse() {
            Ok(ts) => respan(ts, span),
            Err(_) => {
                self.error(loc, format!("`{}` isn't a number Rust can write", n.text));
                quote_spanned!(span=> 0)
            }
        };
        let kind = if n.kind == NumberKind::Int && !as_float { OutKind::IntLit } else { OutKind::Plain };
        Out { ts, ty, kind }
    }

    fn string(&mut self, s: &StringLit, loc: Loc) -> Out {
        let span = self.span(loc);
        if s.parts.iter().all(|p| matches!(p, StringPart::Text { .. })) {
            let text: String = s
                .parts
                .iter()
                .map(|p| match p {
                    StringPart::Text { text, .. } => text.as_str(),
                    StringPart::Expr { .. } => "",
                })
                .collect();
            let mut l = Literal::string(&text);
            l.set_span(span);
            return Out { ts: quote!(#l), ty: Ty::String, kind: OutKind::StrLit };
        }
        let mut pieces = Vec::new();
        for p in &s.parts {
            match p {
                StringPart::Text { text, loc } => {
                    let mut l = Literal::string(text);
                    l.set_span(self.span(*loc));
                    pieces.push(quote!(#l));
                }
                StringPart::Expr { expr, .. } => pieces.push(self.expr(expr).ts),
            }
        }
        let kt = self.kt(span);
        Out::plain(quote_spanned!(span=> #kt::template!(#(#pieces),*)), Ty::String)
    }

    // ---- Members -----------------------------------------------------------------------------------------------

    /// Whether `e` names a type or an object (a PascalCase name that isn't a value here), and its name.
    pub(crate) fn qualifier(&self, e: &Expr) -> Option<String> {
        // (a nested object the file imports: `Absolute` of `import …Arrangement.Absolute`)
        if let Some(qualified) = self.imported_member(e) {
            return self.qualifier(&qualified);
        }
        match &e.kind {
            ExprKind::Name(n)
                if is_pascal(&n.name)
                    && !is_kt_constant(&n.name)
                    && !self.is_local(&n.name)
                    && !self.file.vals.contains_key(&n.name)
                    && !self.receivers.iter().any(|r| members_of(&r.ty, &n.name).next().is_some()) =>
            {
                Some(self.user_class(&n.name).map_or_else(|| n.name.clone(), |c| c.rust.clone()))
            }
            ExprKind::Member { receiver, safe: false, name } if name.name == "Companion" => self.qualifier(receiver),
            // (a nested object Rust names as a type of its own: `Arrangement.Absolute` → `AbsoluteArrangement`;
            // (stage 19) Android's lowercase one too, `Manifest.permission` → `ManifestPermission`, where the index
            // has it)
            ExprKind::Member { receiver, safe: false, name }
                if is_pascal(&name.name) || self.lowercase_nested(receiver, &name.name) =>
            {
                if let Some(c) = self.user_type_expr(e) {
                    return Some(c.rust);
                }
                // ((stage 18 E) in one that is none itself too: `Axis.Position.Vertical`)
                self.qualifier(receiver)
                    .and_then(|outer| crate::index::rust_type(&format!("{outer}.{}", name.name)))
                    .or_else(|| crate::index::rust_type(&self.nested_name(e)?))
                    .map(str::to_string)
            }
            _ => None,
        }
    }

    /// (stage 19) Whether `receiver.name` is a nested object of a lowercase name the index has as a type
    /// (`Manifest.permission`).
    fn lowercase_nested(&self, receiver: &Expr, name: &str) -> bool {
        name.starts_with(|c: char| c.is_ascii_lowercase())
            && self
                .qualifier(receiver)
                .is_some_and(|outer| crate::index::rust_type(&format!("{outer}.{name}")).is_some())
    }

    /// `A.B.C`'s text, the outermost a type's name.
    fn nested_name(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Name(_) => self.qualifier(e),
            ExprKind::Member { receiver, safe: false, name } if is_pascal(&name.name) => {
                Some(format!("{}.{}", self.nested_name(receiver)?, name.name))
            }
            _ => None,
        }
    }

    /// The path of a Material icon theme `e` names (`Icons.Filled`, `Icons.AutoMirrored.Outlined`, `Icons.Default`):
    /// `Icons` being none of the file's, its locals' or receivers' names.
    pub(crate) fn icon_theme(&self, e: &Expr) -> Option<Vec<String>> {
        const THEMES: [&str; 6] = ["Filled", "Outlined", "Rounded", "Sharp", "TwoTone", "Default"];
        let ExprKind::Member { receiver, safe: false, name: theme } = &e.kind else { return None };
        if !THEMES.contains(&theme.name.as_str()) {
            return None;
        }
        let mut path = match &receiver.kind {
            ExprKind::Name(n) if n.name == "Icons" => vec![n.name.clone()],
            ExprKind::Member { receiver: icons, safe: false, name: mirrored } if mirrored.name == "AutoMirrored" => {
                match &icons.kind {
                    ExprKind::Name(n) if n.name == "Icons" => vec![n.name.clone(), mirrored.name.clone()],
                    _ => return None,
                }
            }
            _ => return None,
        };
        let icons_is_ours = !self.is_local("Icons")
            && !self.file.vals.contains_key("Icons")
            && !self.receivers.iter().any(|r| members_of(&r.ty, "Icons").next().is_some());
        if !icons_is_ours {
            return None;
        }
        path.push(theme.name.clone());
        Some(path)
    }

    /// Whether `name` (`Res`, Android's `R`) is the generated resources' module here: none of the file's, its
    /// locals' or receivers' names.
    fn is_res(&self, name: &str) -> bool {
        (name == "Res" || name == "R")
            && !self.is_local(name)
            && !self.file.vals.contains_key(name)
            && !self.receivers.iter().any(|r| members_of(&r.ty, name).next().is_some())
    }

    /// The resource class of the accessors of `receiver` (`Res.drawable`, `R.string`): `DrawableResource`,
    /// `StringResource`, `StringArrayResource` (`array`), `PluralStringResource` (`plurals`), `FontResource`.
    pub(crate) fn resource_class(&self, receiver: &Expr) -> Option<&'static str> {
        let ExprKind::Member { receiver: res, safe: false, name: kind } = &receiver.kind else { return None };
        let ExprKind::Name(res) = &res.kind else { return None };
        if !self.is_res(&res.name) {
            return None;
        }
        Some(match kind.name.as_str() {
            "drawable" => "DrawableResource",
            "string" => "StringResource",
            "array" => "StringArrayResource",
            "plurals" => "PluralStringResource",
            "font" => "FontResource",
            _ => return None,
        })
    }

    /// A generated resource accessor `e` is: `Res.drawable.logo` (Compose Multiplatform's, the resource class it
    /// gives: `Res::drawable::logo()`) or Android's `R.drawable.logo` (its id, an `Int`: `Res::id::drawable::logo()`)
    /// — the crate's `Res` (`kompoz_resources!`) either way —; `Res.allDrawableResources` …
    /// (`Res::all_drawable_resources()`, a map by name).
    pub(crate) fn resource_accessor(&mut self, e: &Expr) -> Option<Out> {
        let ExprKind::Member { receiver, safe: false, name } = &e.kind else { return None };
        let span = self.span(e.loc);
        if let ExprKind::Name(res) = &receiver.kind
            && res.name == "Res"
            && self.is_res(&res.name)
            && let Some(class) = name.name.strip_prefix("all").and_then(|n| n.strip_suffix('s'))
            && class.ends_with("Resource")
        {
            let mut lower = String::new();
            for (i, c) in class.chars().enumerate() {
                if c.is_ascii_uppercase() {
                    if i > 0 {
                        lower.push('_');
                    }
                    lower.push(c.to_ascii_lowercase());
                } else {
                    lower.push(c);
                }
            }
            let f = self.name_ident(&format!("all_{lower}s"), name.loc);
            return Some(Out::plain(quote_spanned!(span=> Res::#f().clone()), Ty::Unknown));
        }
        let class = self.resource_class(receiver)?;
        let ExprKind::Member { name: kind, .. } = &receiver.kind else { return None };
        let m = self.name_ident(&kind.name, kind.loc);
        let f = self.name_ident(&name.name.replace('-', "_"), name.loc);
        // ((stage 15 closing) Android's `R.drawable.logo` is its id, an `Int` (`@DrawableRes`), what `painterResource(id)`
        // takes; Compose Multiplatform's `Res.drawable.logo` its resource object)
        if android_r(receiver) {
            return Some(Out::plain(quote_spanned!(span=> Res::id::#m::#f()), Ty::Int));
        }
        Some(Out::plain(quote_spanned!(span=> Res::#m::#f()), Ty::named(class)))
    }

    /// `a.b` read: a type's constant or entry (`Color.Red` → `Color::Red`), an object's member, a value's property
    /// (`size.width` → `size.width()`), a kt shim's (`s.length` → `KtStr::length(&s)`); `a?.b` through `safe!`.
    fn member(&mut self, receiver: &Expr, safe: bool, name: &Ident, loc: Loc) -> Out {
        let span = self.span(loc);
        // A generated resource (`Res.drawable.logo`, Android's `R.string.title`): the crate's `Res`'s accessor.
        if !safe {
            let e =
                Expr { kind: ExprKind::Member { receiver: Box::new(receiver.clone()), safe, name: name.clone() }, loc };
            if let Some(out) = self.resource_accessor(&e) {
                return out;
            }
            // (stage 14 WPA) a user's object nested in a class, as a value: `LoadState.Loading`
            if let Some(c) = self.user_type_expr(&e)
                && c.shape == super::class::Shape::Object
            {
                let rust = c.rust.clone();
                return Out::plain(self.object_value(&rust, self.span(name.loc)), Ty::named(&rust));
            }
        }
        // A Material icon (`Icons.Filled.Add`, `Icons.AutoMirrored.Filled.ArrowBack`): the icons crates' function of
        // its theme's module (`Icons::Filled::Add()`), not an item of the index (thousands of them, and more as
        // icon sets join `Icons`' themes).
        if !safe && let Some(theme) = self.icon_theme(receiver) {
            let path = theme.iter().chain([&name.name]).map(|n| self.name_ident(n, name.loc)).collect::<Vec<_>>();
            return Out::plain(quote_spanned!(span=> #(#path)::*()), Ty::named("ImageVector"));
        }
        // ((stage 18) an object of a base of the second kind: a member of the base's — `Silent.defaultValue` of an
        // `object Silent : StyleStateKey<Boolean>(false)` — the struct's, the object's value)
        if !safe
            && let ExprKind::Name(n) = &receiver.kind
            && !self.is_local(&n.name)
            && let Some(c) = self.user_class(&n.name).filter(|c| c.shape == super::class::Shape::Object)
            && self.callbacks_base_of(&c.rust.clone()).is_some()
            && members_of(&c.rust.clone(), &name.name).next().is_none()
            && let Some((v, ty)) = self.user_name_value(&n.name, self.span(receiver.loc))
        {
            return self.property_read(Out::plain(v, ty), name, loc);
        }
        // (a user's object, or a companion's member: a member of the object's value)
        if !safe && let Some((v, rust)) = self.user_object_value(receiver, &name.name, self.span(receiver.loc)) {
            if name.name == "Companion" {
                return Out::plain(v, Ty::named(&rust));
            }
            return self.property_read(Out::plain(v, Ty::named(&rust)), name, loc);
        }
        if let Some(q) = self.qualifier(receiver) {
            return self.qualified(&q, receiver, name, loc);
        }
        // `16.dp`, `1.5f.sp`
        if let ExprKind::Number(_) = &receiver.kind
            && matches!(name.name.as_str(), "dp" | "sp" | "em")
        {
            let n = self.expr(receiver).ts;
            let m = ident(&name.name, self.span(name.loc));
            let ty = Ty::named(if name.name == "dp" { "Dp" } else { "TextUnit" });
            return Out::plain(quote_spanned!(span=> #n.#m()), ty);
        }
        // ((stage 20) a local smart-cast to an API enum's variant: its field)
        if !safe && let Some(out) = self.variant_field(receiver, name, loc) {
            return out;
        }
        let recv = self.expr(receiver);
        let recv = super::call::int_receiver(receiver, recv, span);
        if safe {
            let it = self.fresh("it", span);
            let inner_ty = recv.ty.non_null();
            let value = self.safe_receiver(recv, receiver);
            let read = self.property_read(Out::plain(quote!(#it), inner_ty), name, loc);
            let kt = self.kt(span);
            // (a text the value lends, `clipboard.getText()?.text` — an `&str` of it —: Kotlin's `String`, owned, as
            // the closure's value outlives its parameter; (stage 20) another value it lends owned too)
            let ty = read.ty.clone().nullable();
            let ts = if read.ty == Ty::String {
                let ts = read.ts;
                quote_spanned!(span=> ::std::borrow::ToOwned::to_owned(::core::convert::AsRef::<str>::as_ref(&#ts)))
            } else {
                read.owned(span).ts
            };
            return Out::plain(quote_spanned!(span=> #kt::safe!(#value, |#it| #ts)), ty);
        }
        self.property_read(recv, name, loc)
    }

    /// `recv.name` read, `recv` written.
    pub(crate) fn property_read(&mut self, recv: Out, name: &Ident, loc: Loc) -> Out {
        // ((stage 14 WPB) the file's own extension property: its getter)
        let recv = match self.file_extension_property_read(recv, name, loc) {
            Ok(out) => return out,
            Err(recv) => recv,
        };
        let span = self.span(loc);
        let mspan = self.span(name.loc);
        // (kt shims' members: through their trait, by the receiver's type)
        let traits = recv.ty.kt_traits();
        let candidates: Vec<_> = kt_members(&name.name, traits).into_iter().filter(|i| i.params.is_empty()).collect();
        let pick = if recv.ty == Ty::Unknown {
            let all: Vec<_> = kt_members(&name.name, &[]).into_iter().filter(|i| i.params.is_empty()).collect();
            let same_trait = all.first().is_some_and(|f| all.iter().all(|i| i.via == f.via));
            if same_trait && recv_has_no_member(&name.name) { all.first().copied() } else { None }
        } else {
            candidates.first().copied()
        };
        if let Some(item) = pick
            && recv.ty.owner().is_none_or(|o| members_of(o, &name.name).next().is_none())
        {
            self.record_item(name.loc, item);
            let kt = self.kt(span);
            let t = proc_macro2::Ident::new(item.via, mspan);
            let m = ident(item.rust, mspan);
            let arg = match (item.receiver, recv.kind) {
                (crate::index::Receiver::Value, _) => self.finish(recv, Want::default(), loc),
                // (a `&mut` held: reborrowed)
                (crate::index::Receiver::RefMut, OutKind::RefMut) => {
                    let r = recv.ts;
                    quote_spanned!(span=> &mut *#r)
                }
                (_, OutKind::RefMut) => {
                    let r = recv.ts;
                    quote_spanned!(span=> &*#r)
                }
                (crate::index::Receiver::RefMut, _) => {
                    let r = recv.ts;
                    quote_spanned!(span=> &mut #r)
                }
                _ => {
                    let r = recv.ts;
                    quote_spanned!(span=> &#r)
                }
            };
            return Out::plain(quote_spanned!(span=> #kt::#t::#m(#arg)), Ty::from_rust(item.ret));
        }
        // A member extension property of an implicit receiver (`LocalX.currentValue` in a `providesComputed { }`), the
        // value's type having no member of that name.
        if recv.ty.owner().map_or(recv.ty != Ty::Unknown, |o| members_of(o, &name.name).next().is_none())
            && let Some((r, item)) = self.extension_property(&recv.ty, &name.name)
        {
            return self.extension_property_read(recv, &r, item, loc);
        }
        let found = recv.ty.owner().and_then(|o| members_read(o, &name.name).find(|i| i.params.is_empty()));
        // ((WPA-rest) for the analysis: the property read, the crate's own class's declaration or the API's item)
        if let Some(item) = found {
            self.record_item(name.loc, item);
        }
        let (rust, ty, by_value) = match found {
            Some(item) => (
                item.rust.to_string(),
                owner_arg_ret(&recv.ty, item.ret),
                item.receiver == crate::index::Receiver::Value,
            ),
            None => (snake(&name.name), Ty::Unknown, false),
        };
        // ((stage 20) a public field of the API's struct, Kotlin's property: the field itself, a clone of it)
        if let Some(item) = found
            && item.has(crate::index::flags::FIELD)
        {
            let r = recv.ts;
            let m = ident(item.rust, mspan);
            return Out::plain(quote_spanned!(span=> ::core::clone::Clone::clone(&(#r).#m)), ty);
        }
        let r = if by_value && recv.kind == OutKind::Local {
            let ts = recv.ts;
            quote_spanned!(span=> ::core::clone::Clone::clone(&#ts))
        } else {
            recv.ts
        };
        let m = ident(&rust, mspan);
        // ((stage 18) a scope's `density` where the scope is a Density, a DrawScope's: Kotlin's Float)
        if let Some(own) = found.and_then(|i| density_shadowing(recv.ty.owner().unwrap_or_default(), i)) {
            let g = ident(own.rust, mspan);
            return Out::plain(quote_spanned!(span=> #r.#g().density), Ty::Float);
        }
        // ((stage 20) another of Rust's integer types — a `TextRange`'s `start`, a buffer's `length`, a struct's `u64`
        // — read as that type, every bit kept: converted where it meets another number, see `int_convert`)
        // ((stage 14 WPD) a property Rust lends of a generic holder's values (`key: &T`, `backStack: &[K]`): Kotlin's
        // value of it, owned)
        if let Some(item) = found
            && let Some(lent) = item.ret.trim().strip_prefix('&')
            && super::call::is_type_parameter(lent.trim_start_matches('[').trim_end_matches(']').trim())
        {
            return Out::plain(quote_spanned!(span=> ::std::borrow::ToOwned::to_owned(#r.#m())), ty);
        }
        // ((stage 16 K5) a text Rust lends where Kotlin's is a `String?` — a class's `simpleName`, an URI's `query`
        // (`Option<&str>`) —: Kotlin's, owned, in every place a `String?` goes)
        if let Some(item) = found
            && matches!(item.ret.trim(), "Option<&'static str>" | "Option<&str>")
        {
            return Out::plain(
                quote_spanned!(span=> ::core::option::Option::map(#r.#m(), ::std::string::String::from)),
                ty,
            );
        }
        // ((stage 17 K11) a property of a Rust name a function of the value's has too — an open class's `tag` beside
        // its base's `tag()` —: through its type)
        if let Some(item) = found
            && item.receiver == crate::index::Receiver::Ref
            && !recv.ty.is_nullable()
            && let Some(o) = recv.ty.owner()
            && let Some(t) = self.shadowed_owner(o, item)
        {
            let t = ident(&t, span);
            let a = self.ufcs_receiver(r, &recv.ty, recv.kind == OutKind::RefMut, span);
            return Out::plain(quote_spanned!(span=> #t::#m(#a)), ty).of_member(found.map_or("", |i| i.ret));
        }
        Out::plain(quote_spanned!(span=> #r.#m()), ty).of_member(found.map_or("", |i| i.ret))
    }

    /// A member extension property `item` of the implicit receiver `r` read of `recv`: `r.item(&recv)`.
    fn extension_property_read(&mut self, recv: Out, r: &ImplicitReceiver, item: &index::Item, loc: Loc) -> Out {
        let span = self.span(loc);
        let ri = crate::codegen::names::ident(&r.rust, span);
        let m = ident(item.rust, span);
        let ty = owner_arg_ret(&recv.ty, item.ret);
        let arg = if item.params[0].ty.trim_start().starts_with('&') {
            let v = recv.ts;
            quote_spanned!(span=> &#v)
        } else {
            self.finish(recv, Want::default(), loc)
        };
        Out::plain(quote_spanned!(span=> #ri.#m(#arg)), ty)
    }

    /// `Q.name` where `Q` is a type or an object.
    fn qualified(&mut self, q: &str, qe: &Expr, name: &Ident, loc: Loc) -> Out {
        let span = self.span(loc);
        let qspan = self.span(qe.loc);
        if name.name == "Companion" {
            let i = self.name_ident(q, qe.loc);
            return Out::plain(quote!(#i), Ty::named(q));
        }
        if let Some((ts, ty)) = number_constant(q, &name.name, span) {
            return Out::plain(ts, ty);
        }
        // ((stage 14 WPD) another value of a number type's companion: its Rust type's associated one —
        // `Float.VectorConverter` → `f32::VectorConverter`)
        if let Some(t) = number_type(q, span)
            && is_pascal(&name.name)
        {
            let mi = self.name_ident(&name.name, name.loc);
            return Out::plain(quote_spanned!(span=> #t::#mi), Ty::Unknown);
        }
        let qi = self.name_ident(q, qe.loc);
        // ((stage 20) an API type the prelude doesn't bring into scope, by its path: `HttpHeaders.Accept`)
        let qi = self.outside_path(q, None, qspan).unwrap_or_else(|| quote_spanned!(qspan=> #qi));
        // A value object's member: a method (`LocalDensity.current`).
        if is_value_object(q) {
            // ((stage 20) one the prelude doesn't bring into scope by its path: `LocalInspectionMode.current`)
            let qi = match lookup(q).iter().find(|i| i.kind == Kind::Value && i.owner.is_empty()) {
                Some(v) => self.item_path(v, qspan),
                None => qi,
            };
            let mut value_ty = Ty::Unknown;
            let m = members_of(q, &name.name).next().or_else(|| {
                lookup(q).iter().find(|i| i.kind == Kind::Value).and_then(|v| {
                    value_ty = Ty::from_rust(v.ret);
                    value_ty.owner().and_then(|o| members_of(o, &name.name).next())
                })
            });
            // (a member extension property of a receiver: `LocalDensity.currentValue` in a `providesComputed { }`)
            if m.is_none()
                && let Some((r, item)) = self.extension_property(&value_ty, &name.name)
            {
                return self.extension_property_read(Out::plain(qi, value_ty), &r, item, loc);
            }
            let rust = m.map(|i| i.rust.to_string()).unwrap_or_else(|| snake(&name.name));
            // (a generic value's member giving its type argument — `LocalClipboard.current`, a
            // `KompozitionLocal<Clipboard>`'s `T` — is of that type: its methods are known)
            let ty = match (m, &value_ty) {
                (Some(i), Ty::Named(_, a)) if a.len() == 1 && super::call::is_type_parameter(i.ret) => a[0].clone(),
                _ => m.map(|i| Ty::from_rust(i.ret)).unwrap_or(Ty::Unknown),
            };
            let mi = ident(&rust, self.span(name.loc));
            return Out::plain(quote_spanned!(span=> #qi.#mi()), ty);
        }
        let assoc = associated(q, &name.name);
        if let Some(item) = assoc.iter().find(|i| matches!(i.kind, Kind::Constant | Kind::Variant | Kind::Value)) {
            let mi = ident(item.rust, self.span(name.loc));
            // ((stage 17 K8) a type of another crate than the one its name means here — the player's
            // `RepeatMode.ALL`, the prelude's `RepeatMode` the animations' —: by its path)
            let aliased = !item.owner.is_empty() && item.owner != q;
            let qi = if aliased && item.krate == "kompoz_runtime" && item.module.starts_with("kt") {
                // ((stage 20) a Java type's constant through an alias of its type, `kt::`'s: `DateFormat.SHORT`
                // (`SimpleDateFormat`'s), by its owner's path)
                let kt = self.kt(qspan);
                let owner = ident(item.owner, qspan);
                quote_spanned!(span=> #kt::#owner)
            } else {
                self.crate_qualified(q, item.krate, qspan).unwrap_or(qi)
            };
            // ((stage 19) a text constant, `Manifest.permission.CAMERA`'s `&'static str`: Kotlin's `String`, taken
            // as a literal is — made one where a `String` goes)
            if item.ret == "&'static str" || item.ret == "&str" {
                return Out { ts: quote_spanned!(span=> #qi::#mi), ty: Ty::String, kind: OutKind::StrLit };
            }
            return Out::plain(quote_spanned!(span=> #qi::#mi), Ty::from_rust(item.ret));
        }
        if let Some(item) = assoc.iter().find(|i| i.kind == Kind::Function && i.params.is_empty()) {
            let qi = self.crate_qualified(q, item.krate, qspan).unwrap_or(qi);
            let mi = ident(item.rust, self.span(name.loc));
            // (one lent, `MaterialShapes.Heart`'s `&'static RoundedPolygon`: Kotlin's value is the object, Rust's a
            // clone of it)
            if let Some(owned) = item.ret.strip_prefix("&'static ").or_else(|| item.ret.strip_prefix('&')) {
                return Out::plain(quote_spanned!(span=> #qi::#mi().clone()), Ty::from_rust(owned));
            }
            return Out::plain(quote_spanned!(span=> #qi::#mi()), Ty::from_rust(item.ret));
        }
        // ((stage 18 E) an interface's companion value, a constant of the trait object's — `ColumnCartesianLayer.
        // StackKeyProvider.Stacked` —: the interface's shared object)
        if let Some(ptr) = trait_object(q)
            && let Some(item) =
                lookup(&name.name).iter().find(|i| i.kind == Kind::Constant && i.owner.strip_prefix("dyn ") == Some(q))
        {
            let mi = ident(item.rust, self.span(name.loc));
            let ptr_path = if ptr == "Arc" {
                quote_spanned!(span=> ::std::sync::Arc)
            } else {
                quote_spanned!(span=> ::std::rc::Rc)
            };
            return Out::plain(
                quote_spanned!(span=> { let shared: #ptr_path<dyn #qi> = #ptr_path::new(<dyn #qi>::#mi); shared }),
                Ty::from_rust(&format!("{ptr}<dyn {q}>")),
            );
        }
        // ((stage 17 K8) an interface's companion constant Rust keeps free, `VideoPlayerState.MAX_PLAYBACK_SPEED`
        // (a trait's constant would make it no object): the free one, a doc line naming it so)
        if let Some(item) =
            lookup(&format!("{q}.{}", name.name)).iter().find(|i| i.owner.is_empty() && i.kind == Kind::Value)
        {
            let mi = ident(item.rust, self.span(name.loc));
            return Out::plain(quote_spanned!(span=> #mi), Ty::from_rust(item.ret));
        }
        // (WP4a: bottom app bars) a Kotlin object's property that is a method of a unit struct of its name, the struct
        // its own value: `BottomAppBarDefaults.bottomAppBarFabColor` is `BottomAppBarDefaults.bottom_app_bar_fab_color()`,
        // as the call `PagerDefaults.flingBehavior(…)` is `PagerDefaults.fling_behavior(…)`
        if let Some(item) = lookup(&name.name).iter().find(|i| {
            i.owner == q
                && i.kind == Kind::Method
                && i.params.is_empty()
                && matches!(i.receiver, crate::index::Receiver::Ref | crate::index::Receiver::Value)
        }) {
            let mi = ident(item.rust, self.span(name.loc));
            return Out::plain(quote_spanned!(span=> #qi.#mi()), Ty::from_rust(item.ret));
        }
        // (stage 13 WP-E) a nested object Rust names as a type of its own, read as a value: the unit struct is its
        // value (`NavigationEventInfo.None` → `NavigationEventInfoNone`; the outer one a trait, `Outer::None` isn't
        // Rust)
        if is_pascal(&name.name)
            && let Some(rust) = crate::index::rust_type(&format!("{q}.{}", name.name))
        {
            let ri = self.name_ident(rust, name.loc);
            // ((stage 20) one the prelude doesn't bring into scope by its path: `ContentType.Application`)
            let ri = self.outside_path(rust, None, span).unwrap_or_else(|| quote!(#ri));
            return Out::plain(quote_spanned!(span=> #ri), Ty::named(rust));
        }
        if is_pascal(&name.name) || name.name.chars().all(|c| !c.is_lowercase()) {
            let mi = self.name_ident(&name.name, name.loc);
            Out::plain(quote_spanned!(span=> #qi::#mi), Ty::named(q))
        } else if !index::ITEMS.iter().any(|i| i.owner == q) {
            // (a property of what the API has no type of: a top-level `val` of another file — `LocalSpacing.current` —
            // or Rust's, read where it is, as `top_level!` reads it)
            let mi = self.name_ident(&snake(&name.name), name.loc);
            let kt = self.kt(span);
            let v = proc_macro2::Ident::new("__kz_v", span);
            Out::plain(quote_spanned!(span=> #kt::top_level_with!(#qi, |#v| #v.#mi())), Ty::Unknown)
        } else {
            let mi = self.name_ident(&snake(&name.name), name.loc);
            Out::plain(quote_spanned!(span=> #qi::#mi()), Ty::Unknown)
        }
    }

    /// Whether a name is none the generator sees declared: no local, receiver's member, top-level `val` of the file,
    /// or the API's value (another file's `val`, Rust's own).
    pub(crate) fn unseen(&self, name: &str) -> bool {
        !self.is_local(name)
            && !self.receivers.iter().any(|r| members_of(&r.ty, name).next().is_some())
            && !self.file.vals.contains_key(name)
            && name != "Unit"
            && !lookup(name).iter().any(|i| i.kind == Kind::Value && i.owner.is_empty())
    }

    /// `a[i]`: Kotlin's `get` (a list's element, a map's value).
    fn index(&mut self, receiver: &Expr, indices: &[Expr], loc: Loc) -> Out {
        // ((stage 14 WPB) an operator function of the user)
        if let Some(o) = self.user_index(receiver, indices, loc) {
            return o;
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        // (Kotlin's `operator fun get` of an API type taking a key: its `get` — `state[key]` of a StyleState)
        let recv_ty = self.peek_ty(receiver);
        if keyed_operator(&recv_ty, "get") {
            let values: Vec<&Expr> = indices.iter().collect();
            let out = self.operator_call(receiver, "get", &values, loc);
            // ((stage 14 WPD) its type bound by the key's: `extras[DEFAULT_ARGS_KEY]` a `SavedState?`)
            let bound = self.keyed_get_ty(&recv_ty, indices);
            return if out.ty.is_vague() && !bound.is_vague() { Out { ty: bound, ..out } } else { out };
        }
        let recv = self.expr(receiver);
        let r = recv.ts;
        // ((stage 17 K10) a map's key of a class where it holds its open class's shared objects: that object)
        let key = self.map_key_ty(&recv.ty);
        let args: Vec<TokenStream> = indices.iter().map(|i| self.held_value(i, key.clone())).collect();
        // ((stage 20) a list's or a text's index of another of Rust's integer types — `items[state.index]` of a
        // `usize` —: Kotlin's `Int` index, checked as `int_convert` does)
        let args: Vec<TokenStream> = if key.is_none() {
            args.into_iter().zip(indices).map(|(a, i)| self.int_index(a, i, span)).collect()
        } else {
            args
        };
        match &recv.ty {
            Ty::Map(_, v) => {
                let v = (**v).clone();
                Out::plain(quote_spanned!(span=> #kt::KtMapExt::get(&#r, #(#args),*)), v.nullable())
            }
            Ty::String => Out::plain(quote_spanned!(span=> #kt::KtStr::get(&#r, #(#args),*)), Ty::Char),
            // ((stage 14 LISTS) kt's shared list or map, a `List` that may be mutable: their own `get`)
            Ty::Named(n, a) if (n == "MutableMap" || n == "MapView") && a.len() == 2 => {
                let v = a[1].clone();
                Out::plain(quote_spanned!(span=> #r.get(#(#args),*)), v.nullable())
            }
            t @ Ty::Named(n, _) if n == "MutableList" || n == "ListView" => {
                let el = t.element();
                Out::plain(quote_spanned!(span=> #r.get(#(#args),*)), el)
            }
            t => {
                let el = t.element();
                Out::plain(quote_spanned!(span=> #kt::KtList::get(&#r, #(#args),*)), el)
            }
        }
    }

    /// (stage 20) A list's or a text's index `a` (written as `e`) as Kotlin's `Int` its `get` and `set` take: one of
    /// another of Rust's integer types (`items[state.index]` of a `usize`) converted as `int_convert` does, checked.
    pub(crate) fn int_index(&mut self, a: TokenStream, e: &Expr, span: Span) -> TokenStream {
        let from = self.peek_ty(e);
        if !matches!(from, Ty::OtherInt(_)) {
            return a;
        }
        match self.int_convert(a.clone(), &from, &Ty::Int, span) {
            Some(ts) => ts,
            None => a,
        }
    }

    /// (stage 17 K10) The key type of a map's value (`Map<K, V>`, `MutableMap<K, V>`, …), none for another.
    pub(crate) fn map_key_ty(&self, t: &Ty) -> Option<Ty> {
        let t = t.non_null();
        match t.read_only().unwrap_or_else(|| t.clone()) {
            Ty::Map(k, _) => Some(*k),
            Ty::Named(n, a) if a.len() == 2 && matches!(n.as_str(), "MutableMap" | "MapView" | "SnapshotStateMap") => {
                Some(a[0].clone())
            }
            _ => None,
        }
    }

    /// (stage 17 K10) `e`'s value where a collection holds values of type `held` (its element, a map's key): a
    /// value of a class there made the shared object of the open class or interface the collection holds
    /// (`Animal("x") in set`, `map[Dog("k")]`); as it is otherwise.
    pub(crate) fn held_value(&mut self, e: &Expr, held: Option<Ty>) -> TokenStream {
        let held = held.map(|t| self.dyn_norm(&t));
        let from = self.peek_ty(e);
        match held {
            Some(to)
                if matches!(to.non_null(), Ty::Named(ref n, _) if self.user_dyn_trait(n))
                    && self.coerces(&from, &to) =>
            {
                let span = self.span(e.loc);
                let v = self.value(e);
                self.coerce(v, &from, &to, span)
            }
            _ => self.value(e),
        }
    }

    // ---- Operators ---------------------------------------------------------------------------------------------

    fn prefix(&mut self, op: PrefixOp, operand: &Expr, loc: Loc) -> Out {
        if let Some(o) = self.user_prefix(op, operand, loc) {
            return o;
        }
        let span = self.span(loc);
        match op {
            PrefixOp::Minus => {
                let o = self.expr(operand);
                let kind = if o.kind == OutKind::IntLit { OutKind::IntLit } else { OutKind::Plain };
                let ts = o.ts;
                Out { ts: quote_spanned!(span=> -#ts), ty: o.ty, kind }
            }
            PrefixOp::Plus => self.expr(operand),
            PrefixOp::Not => {
                let v = self.value(operand);
                Out::plain(quote_spanned!(span=> !#v), Ty::Bool)
            }
            PrefixOp::Inc | PrefixOp::Dec => self.step_expr(operand, op == PrefixOp::Inc, true, loc),
        }
    }

    fn postfix(&mut self, op: PostfixOp, operand: &Expr, loc: Loc) -> Out {
        let span = self.span(loc);
        match op {
            PostfixOp::NotNull => {
                let o = self.expr(operand);
                // ((stage 20) on a value known not to be null — smart-cast, `if (c != null) Card(c!!)` —: the value
                // itself, with Kotlin's warning)
                if self.known_non_null(operand, &o) {
                    self.warning(
                        loc,
                        format!("unnecessary non-null assertion (!!) on a non-null receiver{}", Self::shown_ty(&o.ty)),
                    );
                    return o;
                }
                let ty = o.ty.non_null();
                let v = self.finish(o, Want::default(), operand.loc);
                let kt = self.kt(span);
                Out::plain(quote_spanned!(span=> #kt::not_null(#v)), ty)
            }
            PostfixOp::Inc | PostfixOp::Dec => self.step_expr(operand, op == PostfixOp::Inc, false, loc),
        }
    }

    /// A class literal, `r::class` (kotlin.reflect's KClass): of a type — a ViewModel's what a factory makes
    /// (`KClass::of`), another type's (`KClass::of_type`: a user's class that isn't one, Kotlin's standard types) —, or
    /// (stage 16) of a value, Kotlin's `x::class`/`this::class`: its runtime class (`KClass::of_value`; an object held
    /// by one of the user's interfaces or open classes, or by one of the API's, its own class's).
    fn class_literal(&mut self, r: &Expr, loc: Loc) -> Out {
        let span = self.span(loc);
        let kclass = Ty::Named("KClass".into(), Vec::new());
        // (a type: a name — not a local's — or a nested one's path)
        let type_name = match &r.kind {
            ExprKind::Name(n) if n.name.chars().next().is_some_and(char::is_uppercase) && !self.is_local(&n.name) => {
                Some(n.clone())
            }
            _ => None,
        };
        let user = self.user_type_expr(r);
        if type_name.is_some() || user.is_some() {
            let (t, view_model) = match &user {
                Some(c) => (ident(&c.rust, span), self.is_view_model(&c.rust)),
                None => {
                    let n = type_name.expect("a type's name");
                    let standard = matches!(
                        n.name.as_str(),
                        "Int"
                            | "Long"
                            | "Short"
                            | "Byte"
                            | "Float"
                            | "Double"
                            | "Boolean"
                            | "Char"
                            | "String"
                            | "Unit"
                            | "Any"
                    );
                    let t = if standard {
                        let written = Type {
                            kind: TypeKind::Named(vec![TypeSegment { name: n.clone(), args: Vec::new() }]),
                            nullable: false,
                            annotations: Vec::new(),
                            loc: n.loc,
                        };
                        self.rust_type(&written, super::types::TypePos::Value)
                    } else {
                        let i = ident(&n.name, self.span(n.loc));
                        quote!(#i)
                    };
                    if standard {
                        return Out::plain(quote_spanned!(span=> KClass::of_type::<#t>()), kclass);
                    }
                    // ((stage 16 K5) a type of the API's: its class, a ViewModel's as a factory is given it)
                    if let Some(ts) = self.api_class_literal(&n.name, span) {
                        return Out::plain(ts, kclass);
                    }
                    // (a reified type parameter: a ViewModel's, as a factory is given)
                    return Out::plain(quote_spanned!(span=> KClass::of::<#t>()), kclass);
                }
            };
            // ((stage 16 K3) a class of the file's: Kotlin's names)
            let named = match &user {
                Some(c) => {
                    let (s, q) = self.kotlin_class_names(&c.rust, &c.kotlin);
                    let opt = |v: Option<String>| match v {
                        Some(v) => quote_spanned!(span=> ::core::option::Option::Some(#v)),
                        None => quote_spanned!(span=> ::core::option::Option::None),
                    };
                    let (s, q) = (opt(s), opt(q));
                    quote_spanned!(span=> .named(#s, #q))
                }
                None => quote!(),
            };
            return if view_model {
                Out::plain(quote_spanned!(span=> KClass::of::<#t>() #named), kclass)
            } else {
                Out::plain(quote_spanned!(span=> KClass::of_type::<#t>() #named), kclass)
            };
        }
        // ((stage 16 K5) a nested type of the API's, `Modifier.Node::class`: its class)
        if let Some(path) = self.api_type_path(r)
            && let Some(ts) = self.api_class_literal(&path, span)
        {
            return Out::plain(ts, kclass);
        }
        // A value: lent (no copy made), an object of the user's interface or open class through its trait object.
        let ty = self.peek_ty(r);
        let o = self.expr(r);
        let v = o.ts;
        // (a value of the user's interface or open class: its `Rc<dyn …>`, whose object's class is asked)
        // (and Kotlin's `Any`, an `Rc<dyn KtObject>`; (stage 16 K4) an API interface's object, `Arc<dyn Shape>`)
        let shared_user = ty.owner().and_then(|o| self.user_class_rust(o)).is_some_and(|c| c.is_dyn())
            || ty.owner() == Some("KtObject")
            || api_class_of(&ty);
        // ((stage 16 K4) an object of the user's interface or open class: the class it says it is of — an adapter of
        // an interface's variance its object's)
        if !matches!(r.kind, ExprKind::This { .. })
            && !ty.is_nullable()
            && ty.owner().and_then(|o| self.user_class_rust(o)).is_some_and(|c| c.is_dyn())
        {
            return Out::plain(quote_spanned!(span=> { KClass::of_runtime_class((#v).__kz_class()) }), kclass);
        }
        let lent = if matches!(r.kind, ExprKind::This { .. }) && v.to_string() == "self" {
            quote_spanned!(span=> #v)
        } else if shared_user {
            quote_spanned!(span=> &*#v)
        } else {
            quote_spanned!(span=> &#v)
        };
        // (the libraries' types Kotlin names otherwise: their names, registered by each library by linking, the
        // runtime finds itself — `kt::KtRenamed`)
        Out::plain(quote_spanned!(span=> { KClass::of_value(#lent) }), kclass)
    }

    /// (stage 16 K3) The type argument of a call of a generic class's constructor of one type parameter: written
    /// (`Box<Animal>(dog)`), or told by the type the call is to have — the class's, or its superclass's of that
    /// parameter (`val x: Keeping<Animal> = Keeping.Value(Dog())`, `class Value<out T> : Keeping<T>()`).
    fn constructor_type_arg(&self, e: &Expr, callee: &Expr, type_args: &[TypeArg]) -> Option<Ty> {
        // (a value of the user's interface or open class: its shared object, as the class holds it)
        let shared = |t: Ty| match &t {
            Ty::Named(n, _) if self.user_class_rust(n).is_some_and(|u| u.is_dyn()) => Ty::Named("Rc".into(), vec![t]),
            _ => t,
        };
        self.constructor_type_arg_of(e, callee, type_args).map(shared)
    }

    /// (stage 16 K5) The type of a call of a final generic class's constructor of its type arguments written
    /// (`Holder<Int, String>(4)`: `Holder<Int, String>`).
    pub(crate) fn written_constructor_ty(&self, callee: &Expr, type_args: &[TypeArg]) -> Option<Ty> {
        let c = self.user_type_expr(callee)?;
        // ((stage 16 K6) a local class of a generic function: an object of the function's type parameters, which no
        // argument may tell — the class's own those written)
        if !c.lifted.is_empty()
            && !c.is_dyn()
            && matches!(c.shape, super::class::Shape::Data | super::class::Shape::Plain)
            && (type_args.is_empty() || type_args.len() + c.lifted.len() == c.type_params.len())
        {
            let mut args: Vec<Ty> = c.lifted.iter().map(|n| Ty::named(n)).collect();
            for a in type_args {
                let TypeArg::Type { ty, .. } = a else { return None };
                args.push(self.ty_of(ty));
            }
            if args.len() < c.type_params.len() {
                args.resize(c.type_params.len(), Ty::Unknown);
            }
            return Some(Ty::Named(c.rust.clone(), args));
        }
        if c.is_dyn()
            || !matches!(c.shape, super::class::Shape::Data | super::class::Shape::Plain)
            || type_args.is_empty()
            || c.type_params.len() != type_args.len()
        {
            return None;
        }
        let mut args = Vec::new();
        for a in type_args {
            let TypeArg::Type { ty, .. } = a else { return None };
            let t = self.ty_of(ty);
            if t.is_vague() {
                return None;
            }
            // (a value of the user's interface or open class: its shared object, as the class holds it)
            args.push(match &t {
                Ty::Named(n, _) if self.user_class_rust(n).is_some_and(|u| u.is_dyn()) => {
                    Ty::Named("Rc".into(), vec![t])
                }
                _ => t,
            });
        }
        Some(Ty::Named(c.rust.clone(), args))
    }

    fn constructor_type_arg_of(&self, e: &Expr, callee: &Expr, type_args: &[TypeArg]) -> Option<Ty> {
        let c = self.user_type_expr(callee)?;
        if c.type_params.len() != 1 {
            return None;
        }
        if let [TypeArg::Type { ty, .. }] = type_args {
            let t = self.ty_of(ty);
            return (!t.is_vague()).then_some(t);
        }
        let (at, want) = self.expected.clone()?;
        if at != e.loc {
            return None;
        }
        let Ty::Named(n, a) = &want else { return None };
        let [arg] = a.as_slice() else { return None };
        if *n == c.value_rust() || *n == c.rust {
            return Some(arg.clone());
        }
        let d = self.decl_of(&c.rust)?;
        let s = self.superclass(&d)?;
        let super::hierarchy::SuperKind::Class(r) = &s.kind else { return None };
        let sc = self.user_class_rust(r)?;
        let own = &c.type_params[0];
        let passes = matches!(super::hierarchy::type_args_of(&s.ty).as_slice(),
            [Type { kind: TypeKind::Named(segs), .. }] if segs.len() == 1 && segs[0].name.name == *own);
        (passes && (*n == sc.value_rust() || *n == sc.rust)).then(|| arg.clone())
    }

    /// (stage 16 K5) A nested type of the API named as a value's path (`Modifier.Node`, `FileKitPickerState.Completed`):
    /// its Kotlin name, when the API has a type of that name.
    fn api_type_path(&self, e: &Expr) -> Option<String> {
        fn path(g: &Gen, e: &Expr) -> Option<String> {
            match &e.kind {
                ExprKind::Name(n) if n.name.starts_with(char::is_uppercase) && !g.is_local(&n.name) => {
                    Some(n.name.clone())
                }
                ExprKind::Member { receiver, safe: false, name } if name.name.starts_with(char::is_uppercase) => {
                    Some(format!("{}.{}", path(g, receiver)?, name.name))
                }
                _ => None,
            }
        }
        let p = path(self, e)?;
        (p.contains('.') && index::rust_type(&p).is_some()).then_some(p)
    }

    /// (stage 16 K5) `Type::class` of a type of the API's (Kotlin's name `kotlin`: `Shape`, `RoundedCornerShape`,
    /// `LayoutDirection`, `Modifier.Node`): a ViewModel's what a factory makes (`KClass::of`), another's its type's
    /// (`KClass::of_type`) — an interface's its trait's (`dyn Shape`), a generic type's of no particular arguments
    /// (`kt::KtNothing`'s) —, its simple name Kotlin's where Rust names it otherwise. None for a name the API has no
    /// type of (a reified type parameter).
    fn api_class_literal(&self, kotlin: &str, span: proc_macro2::Span) -> Option<TokenStream> {
        let rust = index::rust_type(kotlin).unwrap_or_else(|| kotlin.rsplit('.').next().unwrap_or(kotlin));
        // (a type the API names: one with members, supertypes or type parameters, or one its functions give or take —
        // `RoundedCornerShape`, which the API makes by functions of its name)
        let names = |ty: &str| {
            ty.match_indices(rust).any(|(at, _)| {
                let word = |c: char| c.is_alphanumeric() || c == '_';
                !ty[..at].ends_with(word) && !ty[at + rust.len()..].starts_with(word)
            })
        };
        let known = index::ITEMS.iter().any(|i| i.owner == rust || i.via == rust)
            || index::DEREFS.iter().any(|(f, _)| *f == rust)
            || index::TYPES.iter().any(|(_, r)| *r == rust)
            || index::generics(rust).is_some()
            || index::ITEMS.iter().any(|i| names(i.ret) || i.params.iter().any(|p| names(p.ty)));
        if !known || self.user_class_rust(rust).is_some() {
            return None;
        }
        let chain = index::deref_chain(rust);
        let is_trait = chain.contains(&"KtClassOf")
            || trait_object(rust).is_some()
            || index::ITEMS.iter().any(|i| i.via == rust && i.owner.is_empty() && i.kind == Kind::Method);
        let i = ident(rust, span);
        let kt = self.kt(span);
        let args = match index::generics(rust) {
            Some(ps) if !ps.is_empty() => {
                let nothing = ps.iter().map(|_| quote_spanned!(span=> #kt::KtNothing));
                quote_spanned!(span=> <#(#nothing),*>)
            }
            _ => quote!(),
        };
        let t = if is_trait { quote_spanned!(span=> dyn #i #args) } else { quote_spanned!(span=> #i #args) };
        let class = if !is_trait && chain.contains(&"ViewModel") {
            quote_spanned!(span=> KClass::of::<#t>())
        } else {
            quote_spanned!(span=> KClass::of_type::<#t>())
        };
        let simple = kotlin.rsplit('.').next().unwrap_or(kotlin);
        Some(if simple != rust { quote_spanned!(span=> #class.kotlin_simple_name(#simple)) } else { class })
    }

    /// (stage 16) Whether the user's class `rust` is a ViewModel (`ViewModel` among its ancestors).
    fn is_view_model(&self, rust: &str) -> bool {
        let Some(d) = self.decl_of(rust) else { return false };
        self.ancestors(&d).iter().any(|a| {
            matches!(&a.kind, super::hierarchy::SuperKind::Base(b) if b.kotlin == "ViewModel" || b.kotlin == "AndroidViewModel")
        })
    }

    /// `++x`, `x++` (`pre`), `--x`, `x--` as values.
    fn step_expr(&mut self, operand: &Expr, inc: bool, pre: bool, loc: Loc) -> Out {
        // ((stage 16) `(x)++`: the place inside; `a?.b++`: null where `a` is)
        if let ExprKind::Paren(inner) = &operand.kind {
            return self.step_expr(inner, inc, pre, loc);
        }
        if let Some(o) = self.safe_value(operand, loc, |g, t| g.step_expr(t, inc, pre, loc)) {
            return o;
        }
        if let Some(o) = self.user_step_expr(operand, inc, pre, loc) {
            return o;
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        // ((stage 14 WPB) of a top-level `var`, of a property: read, then set, as Kotlin's)
        let ExprKind::Name(n) = &operand.kind else {
            return self.step_value(operand, inc, pre, loc);
        };
        if !self.is_local(&n.name)
            && let Some(o) = self.file_var_step(n, inc, Some(pre), loc)
        {
            return o;
        }
        let Some(l) = self.local(&n.name) else {
            return self.step_value(operand, inc, pre, loc);
        };
        let i = ident(&l.rust, self.span(n.loc));
        if l.kind == LocalKind::Delegated {
            let f = match (inc, pre) {
                (true, true) => quote_spanned!(span=> pre_inc),
                (true, false) => quote_spanned!(span=> post_inc),
                (false, true) => quote_spanned!(span=> pre_dec),
                (false, false) => quote_spanned!(span=> post_dec),
            };
            return Out::plain(quote_spanned!(span=> #kt::#f(&#i)), l.ty);
        }
        self.note_assigned(&l);
        let step =
            if inc { quote_spanned!(span=> #kt::KtInc::inc(#i)) } else { quote_spanned!(span=> #kt::KtInc::dec(#i)) };
        let v = self.fresh("v", span);
        let ts = if pre {
            quote_spanned!(span=> { #i = #step; #i })
        } else {
            // (the new value read, as Kotlin's variable is whether the code reads it again or not)
            quote_spanned!(span=> { let #v = #i; #i = #step; let _ = &#i; #v })
        };
        Out::plain(ts, l.ty)
    }

    fn binary(&mut self, op: BinaryOp, lhs: &Expr, rhs: &Expr, loc: Loc) -> Out {
        // ((stage 14 WPB) an operator function of the user)
        if let Some(o) = self.user_binary(op, lhs, rhs, loc) {
            return o;
        }
        let span = self.span(loc);
        let kt = self.kt(span);
        match op {
            // ((WPA-rest) Kotlin's smart cast in a chain: `other is Money && other.cents == cents` (`x != null && …`
            // too), `x !is T || …` — what the left side tells of a local (or of `this`) is so on the right)
            BinaryOp::And if super::stmt::has_null_check(lhs) => {
                self.push_scope();
                let receivers = self.receivers.len();
                let c = self.condition(lhs);
                let b = self.value(rhs);
                let c = super::stmt::unused_narrowings(c, &b);
                self.receivers.truncate(receivers);
                self.pop_scope();
                Out::plain(quote_spanned!(span=> (if #c { #b } else { false })), Ty::Bool)
            }
            BinaryOp::Or
                if matches!(&lhs.kind, ExprKind::Is { negated: true, expr, .. }
                    if matches!(&expr.kind, ExprKind::Name(_) | ExprKind::This { .. })) =>
            {
                let ExprKind::Is { expr, ty, .. } = &lhs.kind else { unreachable!() };
                let positive =
                    Expr { kind: ExprKind::Is { expr: expr.clone(), negated: false, ty: ty.clone() }, loc: lhs.loc };
                self.push_scope();
                let receivers = self.receivers.len();
                let c = self.condition(&positive);
                let b = self.value(rhs);
                let c = super::stmt::unused_narrowings(c, &b);
                self.receivers.truncate(receivers);
                self.pop_scope();
                Out::plain(quote_spanned!(span=> (if #c { #b } else { true })), Ty::Bool)
            }
            BinaryOp::Or | BinaryOp::And => {
                let (a, b) = (self.value(lhs), self.value(rhs));
                let ts =
                    if op == BinaryOp::Or { quote_spanned!(span=> #a || #b) } else { quote_spanned!(span=> #a && #b) };
                Out::plain(ts, Ty::Bool)
            }
            BinaryOp::Eq | BinaryOp::NotEq => {
                let eq = op == BinaryOp::Eq;
                let null_side = match (&lhs.kind, &rhs.kind) {
                    (_, ExprKind::Null) => Some(lhs),
                    (ExprKind::Null, _) => Some(rhs),
                    _ => None,
                };
                if let Some(side) = null_side {
                    let v = self.expr(side).ts;
                    let ts = if eq { quote_spanned!(span=> #v.is_none()) } else { quote_spanned!(span=> #v.is_some()) };
                    return Out::plain(ts, Ty::Bool);
                }
                let (a, b) = self.typed_operands(lhs, rhs, false);
                // (a value compared with a nullable one, `index == checkedIndex` of an `Int?`: Kotlin's equality of
                // the two (below, `eq_nullable`); (WP8) a safe call is nullable whatever it reads — `index ==
                // selectedItem?.index` of a type the index doesn't know —)
                let (lhs_safe, rhs_safe) = (safe_access(lhs), safe_access(rhs));
                let (at, bt) = (a.ty.clone(), b.ty.clone());
                // ((stage 16 K4) two objects of one interface of other type arguments, one seen through its
                // variance's adapter: the first's `equals` of the second's object)
                if self.other_arguments_of_one_plain_class(&at, &bt) {
                    let (x, y) = (a.ts, b.ts);
                    let ts = quote_spanned!(span=> #x.__kz_id() == #y.__kz_id());
                    return Out::plain(if eq { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
                }
                if self.other_arguments_of_one_interface(&at, &bt) {
                    let (x, y) = (a.ts, b.ts);
                    let ts = quote_spanned!(span=> (*#x).__kz_eq((*#y).__kz_object()));
                    return Out::plain(if eq { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
                }
                // ((stage 17 K10) objects of two classes of one base, `Dog("x") == Animal("x")`: both its shared
                // objects, whose `==` is the left one's `equals` (its class's own or inherited) of the right one)
                if let Some(common) = self.common_open_ty(&at, &bt) {
                    let (a_ts, b_ts) = (&a.ts, &b.ts);
                    let x = self.coerce(quote_spanned!(span=> ::core::clone::Clone::clone(&#a_ts)), &at, &common, span);
                    let y = self.coerce(quote_spanned!(span=> ::core::clone::Clone::clone(&#b_ts)), &bt, &common, span);
                    let ts = quote_spanned!(span=> (#x == #y));
                    return Out::plain(if eq { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
                }
                // ((stage 14 FINAL-T) a value compared with one of `Any`/`Any?`, `Money(5) == m`: Kotlin's `equals`
                // of the value's class — the other a value of it equal to it —, null equal to null)
                let any = |t: &Ty| super::hierarchy::is_any(&t.non_null());
                if any(&at) != any(&bt) && at != Ty::Unknown && bt != Ty::Unknown {
                    let value_is_this = matches!((if any(&at) { rhs } else { lhs }).kind, ExprKind::This { .. });
                    let ((v, vt), (o, ot)) = if any(&at) { ((b.ts, bt), (a.ts, at)) } else { ((a.ts, at), (b.ts, bt)) };
                    // ((stage 14 M3NODE) `other === this`: the object lent, `self`)
                    let v = if value_is_this && v.to_string() == "self" {
                        quote_spanned!(span=> ::core::option::Option::Some(#v))
                    } else if vt.is_nullable() {
                        quote_spanned!(span=> ::core::option::Option::as_ref(&#v))
                    } else {
                        quote_spanned!(span=> ::core::option::Option::Some(&#v))
                    };
                    let o = if ot.is_nullable() {
                        quote_spanned!(span=> ::core::option::Option::as_deref(&#o))
                    } else {
                        quote_spanned!(span=> ::core::option::Option::Some(&*#o))
                    };
                    let ts = quote_spanned!(span=> #kt::eq_object(#v, #o));
                    return Out::plain(if eq { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
                }
                // (stage 13 WP3) A nullable value compared with one of another type (`navController.
                // currentBackStackEntry == LocalLifecycleOwner.current`: Kotlin's `equals`, the entry an owner): the
                // types' own equality, through the nullable one's value
                let other_named = |nullable: &Ty, other: &Ty| match (nullable, other) {
                    (Ty::Nullable(inner), Ty::Named(y, _)) => matches!(&**inner, Ty::Named(x, _) if x != y),
                    _ => false,
                };
                if other_named(&at, &bt) || other_named(&bt, &at) {
                    let (n, o) = if at.is_nullable() { (a.ts, b.ts) } else { (b.ts, a.ts) };
                    let ts = quote_spanned!(span=> #kt::eq_nullable(&#n, &#o));
                    return Out::plain(if eq { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
                }
                // ((stage 17 K8) the value lent, not moved into a `Some`: `opt == x` leaves `x` usable, as Kotlin
                // does — the nullable one's value compared with it, null unequal)
                let wrapped = |ty: &Ty, other: &Ty, other_safe: bool| {
                    (other.is_nullable() || other_safe) && !ty.is_nullable() && *ty != Ty::Unknown
                };
                if wrapped(&at, &bt, rhs_safe) || wrapped(&bt, &at, lhs_safe) {
                    let (n, o) = if wrapped(&at, &bt, rhs_safe) { (b.ts, a.ts) } else { (a.ts, b.ts) };
                    let ts = quote_spanned!(span=> #kt::eq_nullable(&#n, &#o));
                    return Out::plain(if eq { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool);
                }
                let (a, b) = (a.ts, b.ts);
                let ts = if eq { quote_spanned!(span=> #a == #b) } else { quote_spanned!(span=> #a != #b) };
                Out::plain(ts, Ty::Bool)
            }
            BinaryOp::Identical | BinaryOp::NotIdentical => self.identical(op == BinaryOp::Identical, lhs, rhs, loc),
            BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge => {
                let (a, b) = self.operands(lhs, rhs);
                let ts = match op {
                    BinaryOp::Lt => quote_spanned!(span=> #a < #b),
                    BinaryOp::Gt => quote_spanned!(span=> #a > #b),
                    BinaryOp::Le => quote_spanned!(span=> #a <= #b),
                    _ => quote_spanned!(span=> #a >= #b),
                };
                Out::plain(ts, Ty::Bool)
            }
            BinaryOp::In | BinaryOp::NotIn => {
                // ((stage 17 K10) a value of a class in a collection of its open class's or interface's shared
                // objects (`Animal("x") in set`, a map's keys): its shared object)
                let rt = self.peek_ty(rhs);
                let held = self.map_key_ty(&rt).unwrap_or_else(|| rt.non_null().element());
                let a = self.held_value(lhs, Some(held));
                let b = self.expr(rhs).ts;
                let ts = quote_spanned!(span=> #kt::is_in(&#a, &#b));
                Out::plain(if op == BinaryOp::In { ts } else { quote_spanned!(span=> !#ts) }, Ty::Bool)
            }
            BinaryOp::Elvis => self.elvis(lhs, rhs, loc),
            // (a `Float` or `Double` `a..b`: Kotlin's `ClosedFloatingPointRange`, no progression — Rust's
            // `RangeInclusive`, what the API takes)
            BinaryOp::RangeTo if self.peek_ty(lhs).is_float() || self.peek_ty(rhs).is_float() => {
                let (a, b) = self.numeric_operands(lhs, rhs);
                let ty = Ty::ClosedRange(Box::new(if a.ty.is_float() { a.ty.clone() } else { b.ty.clone() }));
                let (a, b) = (a.ts, b.ts);
                Out::plain(quote_spanned!(span=> ::core::ops::RangeInclusive::new(#a, #b)), ty)
            }
            BinaryOp::RangeTo | BinaryOp::RangeUntil => {
                let (a, b) = self.numeric_operands(lhs, rhs);
                let ty = Ty::Range(Box::new(a.ty.clone()));
                let (a, b) = (a.ts, b.ts);
                let ts = if op == BinaryOp::RangeTo {
                    quote_spanned!(span=> #kt::range_to(#a, #b))
                } else {
                    quote_spanned!(span=> #kt::until(#a, #b))
                };
                Out::plain(ts, ty)
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                // (a list plus a string is the list with it, `events.value + line`: Kotlin's `List.plus(element)`)
                let lhs_collection =
                    matches!(self.peek_ty(lhs).read_only().unwrap_or(self.peek_ty(lhs)), Ty::List(_) | Ty::Set(_));
                if op == BinaryOp::Add
                    && !lhs_collection
                    && (self.peek_ty(lhs).is_string() || self.peek_ty(rhs).is_string())
                {
                    // String concatenation: Kotlin's `toString()` of what is added.
                    let mut pieces = Vec::new();
                    self.concat_pieces(lhs, &mut pieces);
                    self.concat_pieces(rhs, &mut pieces);
                    return Out::plain(quote_spanned!(span=> #kt::template!(#(#pieces),*)), Ty::String);
                }
                // A list plus or minus an element or a collection (Kotlin's `plus`/`minus` operators of
                // `Collection`: `served + order`), a new list.
                // ((stage 14 LISTS) a mutable one's or a view's: a new read-only list too)
                let lhs_ty = self.peek_ty(lhs);
                let lhs_ty = match lhs_ty.read_only() {
                    Some(l @ Ty::List(_)) => l,
                    _ => lhs_ty,
                };
                if matches!(op, BinaryOp::Add | BinaryOp::Sub)
                    && let ty @ Ty::List(_) = lhs_ty
                {
                    let a = self.expr(lhs).ts;
                    let rhs_ty = self.peek_ty(rhs);
                    let many = matches!(rhs_ty.read_only().unwrap_or(rhs_ty), Ty::List(_) | Ty::Set(_) | Ty::Range(_));
                    // ((stage 16 K6) an element by value: a local's clone — the lambda using it may be called again,
                    // `_items.update { it + item }` —, a string literal a `String`)
                    let b = if many { self.expr(rhs).ts } else { self.value(rhs) };
                    let ts = match (op, many) {
                        (BinaryOp::Add, true) => quote_spanned!(span=> #kt::KtList::plus(&#a, &#b)),
                        (BinaryOp::Add, false) => quote_spanned!(span=> #kt::KtList::plus_element(&#a, #b)),
                        (_, true) => quote_spanned!(span=> #kt::KtList::minus(&#a, &#b)),
                        _ => quote_spanned!(span=> #kt::KtList::minus_element(&#a, #b)),
                    };
                    return Out::plain(ts, ty);
                }
                // ((stage 20) a set plus or minus an element or a collection: a new read-only set, Kotlin's
                // `Set.plus`/`Set.minus`)
                let set_ty = lhs_ty.read_only().unwrap_or_else(|| lhs_ty.clone());
                if matches!(op, BinaryOp::Add | BinaryOp::Sub)
                    && let ty @ Ty::Set(_) = set_ty
                {
                    let a = self.expr(lhs).ts;
                    let rhs_ty = self.peek_ty(rhs);
                    let many = matches!(rhs_ty.read_only().unwrap_or(rhs_ty), Ty::List(_) | Ty::Set(_) | Ty::Range(_));
                    let b = if many { self.expr(rhs).ts } else { self.value(rhs) };
                    let ts = match (op, many) {
                        (BinaryOp::Add, true) => quote_spanned!(span=> #kt::KtSetExt::set_plus(&#a, &#b)),
                        (BinaryOp::Add, false) => quote_spanned!(span=> #kt::KtSetExt::set_plus_element(&#a, #b)),
                        (_, true) => quote_spanned!(span=> #kt::KtSetExt::set_minus(&#a, &#b)),
                        _ => quote_spanned!(span=> #kt::KtSetExt::set_minus_element(&#a, #b)),
                    };
                    return Out::plain(ts, ty);
                }
                // A map plus a pair (`likes + (item to n)`), a map or pairs, minus a key or keys: a new read-only map
                // (Kotlin's `Map.plus`, `Map.minus`).
                let map_ty = lhs_ty.read_only().unwrap_or(lhs_ty);
                if matches!(op, BinaryOp::Add | BinaryOp::Sub)
                    && let Ty::Map(k, v) = map_ty
                {
                    let a = self.expr(lhs).ts;
                    let rhs_ty = self.peek_ty(rhs);
                    let rhs_ty = rhs_ty.read_only().unwrap_or(rhs_ty);
                    // (a collection on the right is pairs or keys, unless it is a key itself: a map of lists' keys)
                    let many = matches!(rhs_ty, Ty::List(_) | Ty::Set(_)) && rhs_ty != *k;
                    let b = self.expr(rhs).ts;
                    let ts = match (op, &rhs_ty) {
                        (BinaryOp::Add, Ty::Map(..)) => quote_spanned!(span=> #kt::KtMapExt::plus_map(&#a, &#b)),
                        (BinaryOp::Add, _) if many => quote_spanned!(span=> #kt::KtMapExt::plus_pairs(&#a, &#b)),
                        (BinaryOp::Add, _) => quote_spanned!(span=> #kt::KtMapExt::plus(&#a, #b)),
                        _ if many => quote_spanned!(span=> #kt::KtMapExt::minus_keys(&#a, &#b)),
                        _ => quote_spanned!(span=> #kt::KtMapExt::minus(&#a, #b)),
                    };
                    return Out::plain(ts, Ty::Map(k, v));
                }
                let (a, b) = self.numeric_operands(lhs, rhs);
                // ((stage 20) a literal and another of Rust's integers, `1 + id`: of the other's type)
                let ty = if a.ty == Ty::Unknown
                    || (b.ty.is_float() && !a.ty.is_float())
                    || (a.kind == OutKind::IntLit && matches!(b.ty, Ty::OtherInt(_)))
                {
                    b.ty.clone()
                } else {
                    a.ty.clone()
                };
                let wrap = self.control.wrapping && matches!(ty, Ty::Int | Ty::Long);
                // ((stage 17 K9) a literal on the left, `100 + super.hashCode()`: of its type, a method of an
                // integer of no type yet being one Rust can't call)
                let a = if wrap && a.kind == OutKind::IntLit {
                    let at = a.ts;
                    if ty == Ty::Long {
                        quote_spanned!(span=> (#at as i64))
                    } else {
                        quote_spanned!(span=> (#at as i32))
                    }
                } else {
                    a.ts
                };
                let b = b.ts;
                let ts = match op {
                    BinaryOp::Add if wrap => quote_spanned!(span=> (#a).wrapping_add(#b)),
                    BinaryOp::Sub if wrap => quote_spanned!(span=> (#a).wrapping_sub(#b)),
                    BinaryOp::Mul if wrap => quote_spanned!(span=> (#a).wrapping_mul(#b)),
                    BinaryOp::Add => quote_spanned!(span=> #a + #b),
                    BinaryOp::Sub => quote_spanned!(span=> #a - #b),
                    BinaryOp::Mul => quote_spanned!(span=> #a * #b),
                    BinaryOp::Div => quote_spanned!(span=> #a / #b),
                    _ => quote_spanned!(span=> #a % #b),
                };
                Out::plain(ts, ty)
            }
        }
    }

    /// The pieces of a string concatenation (`a + b + c` flattened while it is one).
    fn concat_pieces(&mut self, e: &Expr, out: &mut Vec<TokenStream>) {
        if let ExprKind::Binary { op: BinaryOp::Add, lhs, rhs } = &e.kind
            && (self.peek_ty(lhs).is_string() || self.peek_ty(rhs).is_string())
        {
            self.concat_pieces(lhs, out);
            self.concat_pieces(rhs, out);
            return;
        }
        out.push(self.expr(e).ts);
    }

    /// Two operands compared: as written (Rust's `==` and `<` borrow), a string literal as it is, numbers of two
    /// types made one (Kotlin compares an `Int` with a `Long`).
    fn operands(&mut self, lhs: &Expr, rhs: &Expr) -> (TokenStream, TokenStream) {
        let (a, b) = self.typed_operands(lhs, rhs, false);
        (a.ts, b.ts)
    }

    /// Two operands of arithmetic, as Kotlin's numbers mix: an integer literal next to a float made a float literal,
    /// an operand of a narrower number type converted to the wider (`Int` + `Float` is a `Float`).
    fn numeric_operands(&mut self, lhs: &Expr, rhs: &Expr) -> (Out, Out) {
        self.typed_operands(lhs, rhs, true)
    }

    fn typed_operands(&mut self, lhs: &Expr, rhs: &Expr, values: bool) -> (Out, Out) {
        let lt = self.peek_ty(lhs);
        let rt = self.peek_ty(rhs);
        // ((stage 20) two integers of other types compared — a `usize` with an `Int`, a `ULong` with a `Long` —: as
        // `i128`, which holds both, no value cut; a literal not negative is of the other's type as it is)
        let literal = |e: &Expr| matches!(&e.kind, ExprKind::Number(n) if n.kind == NumberKind::Int);
        let wider = if !values && (matches!(lt, Ty::OtherInt(_)) || matches!(rt, Ty::OtherInt(_))) {
            compared_ints(&lt, &rt).filter(|_| !literal(lhs) && !literal(rhs))
        } else {
            wider_number(&lt, &rt)
        };
        let a = self.operand(lhs, rt.is_float(), values, &lt, wider.as_ref());
        let b = self.operand(rhs, lt.is_float(), values, &rt, wider.as_ref());
        (a, b)
    }

    fn operand(&mut self, e: &Expr, float: bool, value: bool, ty: &Ty, wider: Option<&Ty>) -> Out {
        let span = self.span(e.loc);
        if float && let Some(n) = int_literal(e) {
            let neg = matches!(e.kind, ExprKind::Prefix { op: PrefixOp::Minus, .. });
            let o = self.number(n, e.loc, true);
            if neg {
                let ts = o.ts;
                return Out::plain(quote_spanned!(span=> -#ts), o.ty);
            }
            return o;
        }
        let o = self.expr(e);
        let ty_out = o.ty.clone();
        let kind = o.kind;
        let ts = match kind {
            OutKind::StrLit | OutKind::IntLit => return o,
            OutKind::Local if !value => o.ts,
            _ => self.finish(
                o,
                Want { str_ok: true, any: None, some: false, shared: None, result: false, to: None, to_ty: None },
                e.loc,
            ),
        };
        match wider {
            // ((stage 20) an integer of another integer type: as `int_convert` makes it, checked where not every value
            // fits — a `usize` in an `Int`'s arithmetic)
            Some(w) if w != ty && int_conversion(ty, w).is_some() => {
                Out::plain(self.int_convert(ts, ty, w, span).expect("integers"), w.clone())
            }
            Some(w) if w != ty && ty.is_number() => {
                let t = self.rust_of_ty(w, span);
                // (the operand parenthesized: `label.size.width / 2` converted whole, as Kotlin's Int division then
                // widening is)
                let ts = super::cast_operand(ts);
                Out::plain(quote_spanned!(span=> (#ts as #t)), w.clone())
            }
            _ => Out { ts, ty: ty_out, kind: OutKind::Plain },
        }
    }

    /// `a ?: b`: `elvis(a, || b)`; a `match` when `b` never gives a value (`return`, `break`, `error(…)`).
    fn elvis(&mut self, lhs: &Expr, rhs: &Expr, loc: Loc) -> Out {
        let span = self.span(loc);
        let kt = self.kt(span);
        let a = self.expr(lhs);
        // ((stage 20) a left operand known not to be null — smart-cast —: itself, with Kotlin's warning)
        if self.known_non_null(lhs, &a) {
            self.warning(
                loc,
                format!(
                    "elvis operator (?:) always returns the left operand of a non-nullable value{}",
                    Self::shown_ty(&a.ty)
                ),
            );
            return a;
        }
        let (ty, join) = self.elvis_join(&a.ty, rhs);
        let left = a.ty.non_null();
        let a = self.finish(a, Want::default(), lhs.loc);
        if diverges(rhs) {
            let b = self.stmt_expr(rhs);
            let v = self.fresh("v", span);
            return Out::plain(
                quote_spanned!(span=> match #a { ::core::option::Option::Some(#v) => #v, ::core::option::Option::None => #b }),
                ty,
            );
        }
        // ((stage 14 WPD) values of two of the user's classes sharing an API interface — `matcher.match(request)?.key
        // ?: HomeKey`, Kotlin's type their common supertype `NavKey` —: each made its shared trait object)
        if let (ElvisJoin::Shared(t), Ty::Named(x, _)) = (&join, &left) {
            let (xi, ti) = (ident(x, span), ident(t, span));
            let ptr = match trait_object(t) {
                Some("Arc") => quote_spanned!(span=> ::std::sync::Arc),
                _ => quote_spanned!(span=> ::std::rc::Rc),
            };
            let b = self.value(rhs);
            let v = self.fresh("v", span);
            return Out::plain(
                quote_spanned! {span=>
                    match #a {
                        ::core::option::Option::Some(#v) => #ptr::new(::core::clone::Clone::clone(
                            ::core::borrow::Borrow::<#xi>::borrow(&#v),
                        )) as #ptr<dyn #ti>,
                        ::core::option::Option::None => #ptr::new(#b) as #ptr<dyn #ti>,
                    }
                },
                ty,
            );
        }
        let awaits = self.awaits;
        // ((stage 20) the other side written where a value of the left side's type is taken, as Kotlin infers it: a
        // collection literal's elements told that type's, a generic call's result bound by it — `files ?: listOf()`,
        // `?: emptyList()`)
        let b = if left == Ty::Unknown || left.is_vague() {
            self.value(rhs)
        } else {
            self.expect_elements(rhs, &left);
            let b = self.expecting(rhs, &left.clone(), |g| g.value(rhs));
            self.expected_elem = None;
            b
        };
        // ((stage 20 K1) a `Long` literal beside an integer Rust has of another type — Ktor's `contentLength ?: 1L`, a
        // `u64` —: of that type, as an `Int` literal is)
        let b = match (&rhs.kind, &left) {
            (ExprKind::Number(n), Ty::OtherInt(_)) if n.kind == NumberKind::Long => {
                match u64::from_str_radix(&n.digits(), n.radix) {
                    Ok(v) => {
                        let mut lit = proc_macro2::Literal::u64_unsuffixed(v);
                        lit.set_span(span);
                        quote!(#lit)
                    }
                    Err(_) => b,
                }
            }
            _ => b,
        };
        let (a, b) = match &join {
            // ((stage 20) integers of two types — `prompt?.count ?: -1` of a `usize` and an `Int` —: both of the type
            // their arithmetic is, as `int_convert` makes them (a literal not negative is of the other's type as it is))
            ElvisJoin::Wider(right, w) => {
                let v = self.fresh("v", span);
                let to_w = self.int_convert(quote!(#v), &left, w, span).expect("integers");
                let b = self.int_convert(b, right, w, span).expect("integers");
                (quote_spanned!(span=> ::core::option::Option::map(#a, |#v| #to_w)), b)
            }
            // ((stage 20) collections of two kinds, one a kind the other is taken as — `files ?: mutableListOf()` a
            // `List`, `edited ?: listOf()` of a `MutableList` a `List` too —: the mutable one's snapshot (or view), as
            // where a value of the read-only type is declared)
            ElvisJoin::RightAsLeft(right) => {
                let b = self.collection_coerce(b, right, &left, span).unwrap_or_else(|b| b);
                (a, b)
            }
            ElvisJoin::LeftAsRight(to) => {
                let v = self.fresh("v", span);
                let made = self.collection_coerce(quote!(#v), &left, to, span).unwrap_or_else(|v| v);
                (quote_spanned!(span=> ::core::option::Option::map(#a, |#v| #made)), b)
            }
            ElvisJoin::Same | ElvisJoin::Shared(_) => (a, b),
        };
        // (`b` suspends: Kotlin's `?:` is no function, it suspends with the coroutine)
        if self.in_async && self.awaits > awaits {
            let at = self.awaited(None, loc);
            return Out::plain(quote_spanned!(span=> #kt::elvis_async(#a, async || #b) #at), ty);
        }
        Out::plain(quote_spanned!(span=> #kt::elvis(#a, || #b)), ty)
    }

    fn infix(&mut self, name: &Ident, lhs: &Expr, rhs: &Expr, loc: Loc) -> Out {
        let span = self.span(loc);
        let kt = self.kt(span);
        match name.name.as_str() {
            "until" | "downTo" => {
                let (a, b) = self.numeric_operands(lhs, rhs);
                let ty = Ty::Range(Box::new(a.ty.clone()));
                let (a, b) = (a.ts, b.ts);
                let f =
                    if name.name == "until" { quote_spanned!(span=> until) } else { quote_spanned!(span=> down_to) };
                Out::plain(quote_spanned!(span=> #kt::#f(#a, #b)), ty)
            }
            "step" => {
                let a = self.expr(lhs);
                let ty = a.ty.clone();
                let a = a.ts;
                let b = self.expr(rhs);
                let b = if b.kind == OutKind::IntLit {
                    b.ts
                } else {
                    let ts = b.ts;
                    quote_spanned!(span=> ::core::convert::Into::<i64>::into(#ts))
                };
                Out::plain(quote_spanned!(span=> #kt::step(#a, #b)), ty)
            }
            "to" => {
                let a = self.value(lhs);
                let b = self.value(rhs);
                let ty = Ty::Pair(Box::new(self.peek_ty(lhs)), Box::new(self.peek_ty(rhs)));
                Out::plain(quote_spanned!(span=> #kt::to(#a, #b)), ty)
            }
            "and" | "or" | "xor" | "shl" | "shr" | "ushr" => {
                let ty = self.peek_ty(lhs);
                let (a, b) = (self.value(lhs), self.value(rhs));
                let ts = match name.name.as_str() {
                    "and" => quote_spanned!(span=> (#a & #b)),
                    "or" => quote_spanned!(span=> (#a | #b)),
                    "xor" => quote_spanned!(span=> (#a ^ #b)),
                    "shl" => quote_spanned!(span=> (#a << #b)),
                    "shr" => quote_spanned!(span=> (#a >> #b)),
                    // (an unsigned shift: through the unsigned type as wide — a `Long`'s 64 bits, not 32 —; an
                    // unsigned type's own `>>`)
                    _ => match &ty {
                        Ty::Long => quote_spanned!(span=> ((#a as u64 >> #b) as i64)),
                        Ty::OtherInt(IntTy::I8) => quote_spanned!(span=> ((#a as u8 >> #b) as i8)),
                        Ty::OtherInt(IntTy::I16) => quote_spanned!(span=> ((#a as u16 >> #b) as i16)),
                        Ty::OtherInt(IntTy::Isize) => quote_spanned!(span=> ((#a as usize >> #b) as isize)),
                        Ty::OtherInt(IntTy::I128) => quote_spanned!(span=> ((#a as u128 >> #b) as i128)),
                        Ty::OtherInt(_) => quote_spanned!(span=> (#a >> #b)),
                        _ => quote_spanned!(span=> ((#a as u32 >> #b) as i32)),
                    },
                };
                Out::plain(ts, ty)
            }
            other => {
                // ((stage 14 WPB) an infix extension function of the file, called as a method)
                let lhs_ty = self.peek_ty(lhs);
                if self.file.extension(other, lhs_ty.owner()).is_some() {
                    return self.operator_call(lhs, other, &[rhs], loc);
                }
                // A member of the left side's type or a member extension of an implicit receiver, as a call is.
                if let Some(out) = self.infix_member(name, lhs, rhs, loc) {
                    return out;
                }
                // An infix member of the index on a value of a type KompozR can't tell (`LocalX provides v`, `LocalX` a
                // `val` of another file).
                let items: Vec<&'static index::Item> =
                    lookup(other).iter().filter(|i| i.kind == Kind::Method && i.params.len() == 1).collect();
                // ((stage 16) any other: Kotlin's infix call is the call `lhs.name(rhs)` — a local extension
                // function's, a generic one's, one of another file —, which finds its function or says it finds none)
                let Some(item) = items.first().copied() else {
                    let call = super::operators::method_call(lhs, other, &[rhs], loc);
                    return self.expr(&call);
                };
                // (a name whose declaration isn't seen, in place: a static of another file, `LocalSpacing provides …`)
                let recv = match &lhs.kind {
                    ExprKind::Name(n) if self.unseen(&n.name) => {
                        let i = self.name_ident(&value_name(&n.name), n.loc);
                        Out::plain(quote!(#i), Ty::Unknown)
                    }
                    _ => {
                        let o = self.expr(lhs);
                        Out { ty: Ty::Unknown, ..o }
                    }
                };
                if items.iter().any(|i| i.rust != item.rust) {
                    // (members of several Rust names: the one kind of callee it and its argument fit, as a method
                    // call's)
                    return self.infix_call(recv, lhs, name, rhs, loc);
                }
                // (all of one Rust name: written as each of them is, its argument as it is — Rust finds the method on
                // the value's type —, what it gives theirs where they agree)
                let b = self.value(rhs);
                let a = recv.ts;
                let a = if super::operators::binds_loosely(lhs) { quote!((#a)) } else { a };
                let m = ident(item.rust, self.span(name.loc));
                let ret = if items.iter().all(|i| i.ret == item.ret) { Ty::from_rust(item.ret) } else { Ty::Unknown };
                Out::plain(quote_spanned!(span=> #a.#m(#b)), ret)
            }
        }
    }

    // ---- Inference without writing -----------------------------------------------------------------------------

    /// What an expression's type is, as far as can be told without writing it (no capture recorded): Kotlin's
    /// inference as the index tells the callees — a generic callee's result told by its arguments and by what its
    /// lambdas give (`remember { … }`, `with(x) { … }`, `x.let { … }`), a lambda looked into with its receiver (the
    /// scope's type, or the value a scope function lends) and its parameters' types known, a block's own locals, a
    /// member extension of a receiver (`LocalX.currentValue`, `1.3f at 100`), a shared value's members.
    pub(crate) fn peek_ty(&self, e: &Expr) -> Ty {
        if let Some(qualified) = self.imported_member(e) {
            return self.peek_ty(&qualified);
        }
        // (stage 14 WPA) a user's object nested in a class, as a value: `LoadState.Loading`
        if let ExprKind::Member { safe: false, .. } = &e.kind
            && let Some(c) = self.user_type_expr(e)
            && c.shape == super::class::Shape::Object
        {
            return Ty::named(&c.rust);
        }
        // ((stage 20) a call that is the app crate's macro, `appUpdates()`: `app_macros`' type)
        if let Some(ty) = self.app_macro_ty(e) {
            return ty;
        }
        // ((stage 14 WPD) a `@Serializable` class's companion `serializer()`: its `Saver`)
        if let ExprKind::Call { callee, args, trailing_lambda: None, .. } = &e.kind
            && args.is_empty()
            && let ExprKind::Member { receiver, safe: false, name } = &callee.kind
            && name.name == "serializer"
            && let Some(c) = self.user_type_expr(receiver)
        {
            return Ty::Named("Saver".into(), vec![Ty::named(&c.rust)]);
        }
        match &e.kind {
            ExprKind::Number(n) => match n.kind {
                NumberKind::Int => Ty::Int,
                NumberKind::Long => Ty::Long,
                NumberKind::Float => Ty::Float,
                NumberKind::Double => Ty::Double,
                NumberKind::UInt if u32::from_str_radix(&n.digits(), n.radix).is_ok() => Ty::OtherInt(IntTy::U32),
                _ => Ty::OtherInt(IntTy::U64),
            },
            ExprKind::String(_) => Ty::String,
            ExprKind::Char(_) => Ty::Char,
            ExprKind::Bool(_) | ExprKind::Is { .. } => Ty::Bool,
            ExprKind::As { safe, ty, .. } => {
                let base = self.ty_of(&Type { nullable: false, ..(**ty).clone() });
                if *safe || ty.nullable { base.nullable() } else { base }
            }
            ExprKind::Null => Ty::Nullable(Box::new(Ty::Unknown)),
            ExprKind::Name(n) => {
                if let Some(t) = self.peeked_local(&n.name) {
                    return t;
                }
                // ((stage 17 K12) a standard member of an implicit receiver, the file's extension property of it: as
                // `name` writes it, before the top level's)
                if let Some(v) = self.implicit_this_ty(&n.name, false)
                    && !self.receiver_values().iter().any(|(r, _)| members_read(r, &n.name).next().is_some())
                {
                    return self
                        .file_extension_property_ty(&v, &n.name)
                        .unwrap_or_else(|| self.member_ty(&v, &n.name, false));
                }
                if let Some(v) = self.file.vals.get(&n.name) {
                    return v.ty.clone();
                }
                if let Some(t) = self.receiver_values().iter().find_map(|(r, value)| {
                    members_read(r, &n.name).find(|i| i.params.is_empty()).map(|i| owner_arg_ret(value, i.ret))
                }) {
                    return t;
                }
                // (an entry of the enum class whose member this is: `RIGHT` in `Turn`'s body)
                if let Some(t) = self.receiver_values().iter().find_map(|(r, _)| {
                    lookup(&n.name)
                        .iter()
                        .find(|i| i.kind == Kind::Variant && i.owner == r.as_str())
                        .map(|i| Ty::from_rust(i.ret))
                }) {
                    return t;
                }
                if let Some((_, ty)) = self.user_name_value(&n.name, proc_macro2::Span::call_site()) {
                    return ty;
                }
                lookup(&n.name)
                    .iter()
                    .find(|i| i.kind == Kind::Value && i.owner.is_empty())
                    .or_else(|| top_level_getter(&n.name))
                    .map(|i| Ty::from_rust(i.ret))
                    .unwrap_or(Ty::Unknown)
            }
            ExprKind::This { label } => {
                let r = match label {
                    None => self.receiver_values().into_iter().next().map(|r| r.1),
                    Some(l) => {
                        self.receivers.iter().rev().find(|r| r.labels.contains(&l.name)).map(|r| r.value.clone())
                    }
                };
                r.unwrap_or(Ty::Unknown)
            }
            ExprKind::Paren(x) | ExprKind::Annotated { expr: x, .. } => self.peek_ty(x),
            ExprKind::Prefix { op: PrefixOp::Not, .. } => Ty::Bool,
            ExprKind::Prefix { operand, .. } => self.peek_ty(operand),
            ExprKind::Postfix { op: PostfixOp::NotNull, operand } => self.peek_ty(operand).non_null(),
            ExprKind::Postfix { operand, .. } => self.peek_ty(operand),
            ExprKind::Binary { op, lhs, rhs } => match op {
                BinaryOp::Or
                | BinaryOp::And
                | BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::Identical
                | BinaryOp::NotIdentical
                | BinaryOp::Lt
                | BinaryOp::Gt
                | BinaryOp::Le
                | BinaryOp::Ge
                | BinaryOp::In
                | BinaryOp::NotIn => Ty::Bool,
                BinaryOp::Elvis => self.elvis_join(&self.peek_ty(lhs), rhs).0,
                BinaryOp::RangeTo if self.peek_ty(lhs).is_float() || self.peek_ty(rhs).is_float() => {
                    let a = self.peek_ty(lhs);
                    Ty::ClosedRange(Box::new(if a.is_float() { a } else { self.peek_ty(rhs) }))
                }
                BinaryOp::RangeTo | BinaryOp::RangeUntil => {
                    let a = self.peek_ty(lhs);
                    // ((stage 14 WPB) a user's operator function: what it gives)
                    match super::operators::binary_operator(*op).and_then(|f| self.operator_ret(&a, f)) {
                        Some(t) => t,
                        None => Ty::Range(Box::new(a)),
                    }
                }
                _ => {
                    let a = self.peek_ty(lhs);
                    if let Some(t) = super::operators::binary_operator(*op).and_then(|f| self.operator_ret(&a, f)) {
                        return t;
                    }
                    let b = self.peek_ty(rhs);
                    if *op == BinaryOp::Add && (a.is_string() || b.is_string()) {
                        Ty::String
                    // (an integer and a float: the float; a value of another type and a number, its operator's —
                    // `size / 2f` a `Size`, `16.dp * 2f` a `Dp`)
                    } else if a == Ty::Unknown || (b.is_float() && a.is_number() && !a.is_float()) {
                        b
                    } else {
                        a
                    }
                }
            },
            ExprKind::Infix { name, lhs, rhs } => match name.name.as_str() {
                "until" | "downTo" | "step" => {
                    let t = self.peek_ty(lhs);
                    if matches!(t, Ty::Range(_)) { t } else { Ty::Range(Box::new(t)) }
                }
                "to" => Ty::Pair(Box::new(self.peek_ty(lhs)), Box::new(self.peek_ty(rhs))),
                "and" | "or" | "xor" | "shl" | "shr" | "ushr" => self.peek_ty(lhs),
                // (an infix member: the left side's type's, or a member extension of a receiver — `1.3f at 100` in a
                // `keyframes { }` block, the config's `at(value: T, …)` —; the file's own infix extension)
                other => {
                    let l = self.peek_ty(lhs).non_null();
                    if let Some(i) = self.method_of(&l, other) {
                        return owner_arg_ret(&l, i.ret);
                    }
                    if let Some(f) = self.file.extension(other, l.owner()) {
                        return f.ret.clone();
                    }
                    self.receiver_tys()
                        .iter()
                        .find_map(|r| {
                            members_of(r, other).find(|i| {
                                i.kind == Kind::Method && i.params.len() == 2 && {
                                    let first = Ty::from_rust(i.params[0].ty);
                                    super::call::is_type_parameter(i.params[0].ty)
                                        || first.owner().is_some() && first.owner() == l.owner()
                                        || first.is_float() && l.is_number()
                                        || first == l
                                }
                            })
                        })
                        .map(|i| Ty::from_rust(i.ret))
                        .unwrap_or(Ty::Unknown)
                }
            },
            ExprKind::If { then, otherwise, .. } => match otherwise {
                Some(o) => {
                    self.joined(&[self.peek_block(then), self.peek_block(o)], super::stmt::Tail::Value(Want::default()))
                        .0
                }
                None => Ty::Unit,
            },
            ExprKind::When(w) => {
                let tys: Vec<Ty> = w.branches.iter().map(|b| self.peek_block(&b.body)).collect();
                self.joined(&tys, super::stmt::Tail::Value(Want::default())).0
            }
            ExprKind::Try(t) => {
                let mut tys = vec![self.peek_block(&t.body)];
                tys.extend(t.catches.iter().map(|c| self.peek_catch(c)));
                self.joined(&tys, super::stmt::Tail::Value(Want::default())).0
            }
            ExprKind::Member { receiver, safe, name } => {
                // (a number's, or a numeric value's — `height.dp` of a local `Float` —: what Overloads go by,
                // `width(height.dp)` beside `width(IntrinsicSize)`)
                if matches!(&receiver.kind, ExprKind::Number(_)) || (!*safe && self.peek_ty(receiver).is_number()) {
                    match name.name.as_str() {
                        "dp" => return Ty::named("Dp"),
                        "sp" | "em" => return Ty::named("TextUnit"),
                        _ => {}
                    }
                }
                if !*safe && self.icon_theme(receiver).is_some() {
                    return Ty::named("ImageVector");
                }
                if !*safe && let Some(class) = self.resource_class(receiver) {
                    // (Android's `R.drawable.x`: its id, an `Int`)
                    return if android_r(receiver) { Ty::Int } else { Ty::named(class) };
                }
                if !*safe && let Some(rust) = self.user_object_ty(receiver, &name.name) {
                    return if name.name == "Companion" {
                        Ty::named(&rust)
                    } else {
                        self.member_ty(&Ty::named(&rust), &name.name, false)
                    };
                }
                if let Some(q) = self.qualifier(receiver) {
                    if name.name == "Companion" {
                        return Ty::named(&q);
                    }
                    // ((stage 17 K7) `Int.MAX_VALUE`: an `Int`, as its value is)
                    if let Some((_, ty)) = number_constant(&q, &name.name, proc_macro2::Span::call_site()) {
                        return ty;
                    }
                    if is_value_object(&q) {
                        if let Some(i) = members_read(&q, &name.name).next() {
                            return Ty::from_rust(i.ret);
                        }
                        // (a member of its type, its type's arguments bound: `LocalDensity.current` is a `Density`; a
                        // member extension property of a receiver: `LocalX.currentValue`)
                        let value = value_object_ty(&q);
                        let t = self.member_ty(&value, &name.name, false);
                        if t != Ty::Unknown {
                            return t;
                        }
                        return self.peek_extension_property(&value, &name.name);
                    }
                    return associated(&q, &name.name).first().map(|i| Ty::from_rust(i.ret)).unwrap_or(Ty::named(&q));
                }
                let r = self.peek_ty(receiver).non_null();
                let t = self.member_ty(&r, &name.name, false);
                let t = if t == Ty::Unknown { self.peek_extension_property(&r, &name.name) } else { t };
                if *safe { t.nullable() } else { t }
            }
            ExprKind::Call { callee, type_args, args, trailing_lambda } => {
                self.peek_call(callee, type_args, args, trailing_lambda.as_deref())
            }
            ExprKind::Index { receiver, indices } => match self.peek_ty(receiver) {
                Ty::Map(_, v) => v.nullable(),
                Ty::Named(n, a) if n == "MutableMap" && a.len() == 2 => a[1].clone().nullable(),
                // ((stage 14 WPB) a user's `operator fun get`)
                t if self.has_operator(&t, "get") => self.operator_ret(&t, "get").unwrap_or(Ty::Unknown),
                // ((stage 14 WPD) an API type's keyed `get`, its result bound by the key's type — `extras[KEY]` of
                // CreationExtras, a `CreationExtrasKey<SavedState>`'s `SavedState?`)
                t if keyed_operator(&t, "get") => self.keyed_get_ty(&t, indices),
                t => t.element(),
            },
            ExprKind::Object { supers, .. } => self.object_expr_ty(supers, e.loc),
            _ => Ty::Unknown,
        }
    }

    /// The type of a lambda written as a value (not given to a parameter, whose type tells it more): a function of
    /// its parameters where each is typed — (WP7: search/tooltips) `val field = @Composable { tag: String -> … }`, a
    /// call of the local holding it gives its `String` a `String` — or where it takes none ((stage 20) `val copied = {
    /// clip.entry()?.files() ?: listOf() }`), giving what its body does as far as that tells ((stage 17 K7)
    /// `make(5).map { … }` of `val make = { k: Int -> object : Mapper { … } }` a `Mapper`'s method): what a call of
    /// it is, as Kotlin types `copied()`. Unknown for one whose parameters aren't typed (`{ a, b -> … }`, one taking
    /// `it`: `took_it` where it has been written, else as its body tells).
    pub(crate) fn lambda_value_ty(&self, l: &Lambda, took_it: Option<bool>) -> Ty {
        let params: Option<Vec<Ty>> = match &l.params {
            Some(ps) => ps.iter().map(|p| p.ty.as_ref().map(|t| self.ty_of(t))).collect(),
            None => (!took_it.unwrap_or_else(|| names_it(&l.body))).then(Vec::new),
        };
        let Some(params) = params else { return Ty::Unknown };
        let ret = match self.peek_lambda(l, None, None) {
            Ty::Unit => Ty::Unknown,
            t => t,
        };
        Ty::Fun(Box::new(super::resolve::FunTy { params, ret, receiver: None, suspend: false, shared: false }))
    }

    /// (stage 20) What `a ?: b` is, `lhs` the type of `a`: see [`ElvisJoin`]. The one place Kotlin's rule for it is
    /// written: what is written ([`elvis`](Self::elvis)) and what inference sees ([`peek_ty`](Self::peek_ty)) agree.
    pub(crate) fn elvis_join(&self, lhs: &Ty, rhs: &Expr) -> (Ty, ElvisJoin) {
        let a = lhs.non_null();
        if diverges(rhs) {
            return (a, ElvisJoin::Same);
        }
        let b = self.peek_ty(rhs);
        let nullable = b.is_nullable();
        let b = b.non_null();
        let (value, join) = if a == Ty::Unknown {
            // (the left side's type not told: the other's, as far as that tells)
            (b, ElvisJoin::Same)
        } else if let (Ty::Named(_, _), Ty::Named(y, _)) = (&a, &b)
            && let Some(t) = self.common_api_interface(&[a.clone(), Ty::named(y)])
        {
            let ptr = if trait_object(&t) == Some("Arc") { "Arc" } else { "Rc" };
            (Ty::Named(ptr.into(), vec![Ty::named(&t)]), ElvisJoin::Shared(t))
        } else if !nullable
            && !matches!(&rhs.kind, ExprKind::Number(n) if n.kind == NumberKind::Int)
            && let Some(w) = wider_number(&a, &b)
            && int_conversion(&a, &w).is_some()
            && int_conversion(&b, &w).is_some()
        {
            (w.clone(), ElvisJoin::Wider(b, w))
        } else if !nullable && self.collection_coerces(&b, &a) {
            (a.clone(), ElvisJoin::RightAsLeft(b))
        } else if !nullable && self.collection_coerces(&a, &b) {
            let to = fill_unknown(b, &a.element());
            (to.clone(), ElvisJoin::LeftAsRight(to))
        } else {
            (a, ElvisJoin::Same)
        };
        (if nullable { value.nullable() } else { value }, join)
    }

    /// The type of a block's value (its last expression), the locals it declares before it known as far as their
    /// values tell (`remember { val a = Animatable(0f); a }`).
    /// What an API type's keyed `get` (`recv[indices]`) gives, its type parameters bound by the keys' types.
    fn keyed_get_ty(&self, recv: &Ty, indices: &[Expr]) -> Ty {
        let Some(item) = self.method_of(recv, "get") else { return Ty::Unknown };
        let args: Vec<Arg> =
            indices.iter().map(|i| Arg { name: None, spread: false, value: i.clone(), loc: i.loc }).collect();
        self.method_ret(recv, item, &args, None)
    }

    /// The type a collection's elements have together (`listOf(null, x)`'s `X?`): see [`super::call::merge_elements`].
    pub(crate) fn elements_ty<'e>(&self, elements: impl Iterator<Item = &'e Expr>) -> Ty {
        let tys: Vec<Ty> = elements
            .map(|e| match &e.kind {
                ExprKind::Null => Ty::Nullable(Box::new(Ty::Unknown)),
                _ => self.peek_ty(e),
            })
            .collect();
        // ((stage 14 FINAL-T) values of several of the user's classes of one sealed class or interface: it,
        // `listOf(Home, User)`'s `SampleTabKey`)
        if let Some(t) = self.common_sealed(&tys) {
            return t;
        }
        if let Some(t) = self.common_user_interface(&tys) {
            return Ty::named(&t);
        }
        // ((stage 17 K12) the nearest of the user's types they all are, an open class's: `listOf(Dog(…), Cow(…))`)
        if let Some(t) = self.common_supertype(&tys) {
            return Ty::named(&t);
        }
        tys.into_iter().fold(Ty::Unknown, super::call::merge_elements)
    }

    pub(crate) fn peek_block(&self, b: &Block) -> Ty {
        let Some(Stmt { kind: StmtKind::Expr(e), .. }) = b.stmts.last() else { return Ty::Unit };
        if b.stmts.len() == 1 {
            return self.peek_ty(e);
        }
        self.peek_scopes.borrow_mut().push(std::collections::HashMap::new());
        for s in &b.stmts[..b.stmts.len() - 1] {
            let StmtKind::Decl(Decl::Property(p)) = &s.kind else { continue };
            let Binding::Name(n) = &p.binding else { continue };
            let ty = match (&p.ty, &p.init) {
                (Some(t), _) => self.ty_of(t),
                (None, PropertyInit::Value(v)) => self.peek_ty(v),
                (None, PropertyInit::Delegate(d)) => self.delegate_ty(d),
                (None, PropertyInit::None) => Ty::Unknown,
            };
            self.peek_scopes.borrow_mut().last_mut().expect("its scope").insert(n.name.clone(), ty);
        }
        let t = self.peek_ty(e);
        self.peek_scopes.borrow_mut().pop();
        t
    }

    /// The type of a local of the name as inference sees it: one a block it looks into declares, else one in scope.
    fn peeked_local(&self, name: &str) -> Option<Ty> {
        if let Some(t) = self.peek_scopes.borrow().iter().rev().find_map(|s| s.get(name)) {
            return Some(t.clone());
        }
        self.scopes.iter().rev().find_map(|s| s.get(name)).map(|l| l.ty.clone())
    }

    /// The Rust types of the implicit receivers, innermost first: those of the lambdas inference looks into, then
    /// those of the lambdas and extension functions being written.
    pub(crate) fn receiver_tys(&self) -> Vec<String> {
        let mut out: Vec<String> = self.peek_receivers.borrow().iter().rev().map(|r| r.0.clone()).collect();
        out.extend(self.receivers.iter().rev().map(|r| r.ty.clone()));
        out
    }

    /// The implicit receivers' types with their type arguments where known, in [`receiver_tys`](Self::receiver_tys)'
    /// order (each with its Rust type's name): what their members' `T` is.
    /// A name the file imports as a member of a class or object (`Bottom` of `import …Direction.Companion.Bottom`),
    /// or a call of one (`exitAlwaysScrollBehavior(…)`), qualified as Kotlin reads it (`Direction.Bottom`): unless a
    /// local or an implicit receiver's member of that name is nearer (Kotlin's order: locals, the implicit receivers'
    /// members, then the explicit imports).
    pub(crate) fn imported_member(&self, e: &Expr) -> Option<Expr> {
        let (n, call) = match &e.kind {
            ExprKind::Name(n) => (n, None),
            ExprKind::Call { callee, type_args, args, trailing_lambda } => match &callee.kind {
                ExprKind::Name(n) => (n, Some((type_args, args, trailing_lambda))),
                _ => return None,
            },
            _ => return None,
        };
        let (qualifier, member) = self.file.imports.get(&n.name)?;
        if self.is_local(&n.name)
            || self.peeked_local(&n.name).is_some()
            || self.receiver_values().iter().any(|(r, _)| members_of(r, &n.name).next().is_some())
        {
            return None;
        }
        let at = |kind: ExprKind| Expr { kind, loc: n.loc };
        let mut receiver = at(ExprKind::Name(Ident { loc: n.loc, ..qualifier[0].clone() }));
        for s in &qualifier[1..] {
            let name = Ident { loc: n.loc, ..s.clone() };
            receiver = at(ExprKind::Member { receiver: Box::new(receiver), safe: false, name });
        }
        let name = Ident { loc: n.loc, ..member.clone() };
        let qualified = at(ExprKind::Member { receiver: Box::new(receiver), safe: false, name });
        Some(match call {
            None => qualified,
            Some((type_args, args, trailing_lambda)) => Expr {
                kind: ExprKind::Call {
                    callee: Box::new(qualified),
                    type_args: type_args.clone(),
                    args: args.clone(),
                    trailing_lambda: trailing_lambda.clone(),
                },
                loc: e.loc,
            },
        })
    }

    pub(crate) fn receiver_values(&self) -> Vec<(String, Ty)> {
        let mut out: Vec<(String, Ty)> = self.peek_receivers.borrow().iter().rev().cloned().collect();
        out.extend(self.receivers.iter().rev().map(|r| (r.ty.clone(), r.value.clone())));
        out
    }

    /// What `lambda` given to a parameter taking `info` gives, its receiver (a scope's type, or the value the call is
    /// made on where it is lent it: `apply`, `run`, `with`) and its parameters (`it`, the names it gives them) known to
    /// inference as the index's types tell. `lent` is that value's type and the name of the type parameter the
    /// callee lends it as (`Self` for a method of it — its `Self::Item`s its elements —, `T` for `with(x) { }`).
    pub(crate) fn peek_lambda(&self, lambda: &Lambda, info: Option<&index::Lambda>, lent: Option<(&Ty, &str)>) -> Ty {
        let mut binds = TypeBinds::new();
        if let Some((ty, name)) = lent {
            if name == "Self" {
                binds = lent_binds(ty);
            } else {
                binds.insert(name.to_string(), ty.clone());
            }
        }
        self.peek_lambda_bound(lambda, info, &binds, lent.map(|l| l.1))
    }

    /// [`peek_lambda`](Self::peek_lambda) with the callee's type parameters `binds` tells (its parameters' types
    /// read with them: `fold(0f) { acc, x -> … }`'s `acc` a `Float`); `lent` names the one a `&mut` of which is
    /// Kotlin's receiver (`T.() -> R`).
    fn peek_lambda_bound(
        &self,
        lambda: &Lambda,
        info: Option<&index::Lambda>,
        binds: &TypeBinds,
        lent: Option<&str>,
    ) -> Ty {
        let mut inputs: Vec<Ty> = Vec::new();
        let mut receiver = None;
        if let Some(info) = info {
            let bare = |t: &str| {
                let t = t.trim();
                t.strip_prefix("&mut ").or_else(|| t.strip_prefix('&')).unwrap_or(t).trim().to_string()
            };
            let mut rest = info.inputs.iter();
            if !info.receiver.is_empty() {
                receiver = Some((info.receiver.to_string(), Ty::from_rust(info.receiver)));
                rest.next();
            } else if let Some(first) = info.inputs.first()
                && first.trim().starts_with("&mut")
                && let Some(name) = lent
                && bare(first) == name
                && let Some(ty) = binds.get(name)
            {
                // (Kotlin's `T.() -> R` of a scope function, the value lent as `&mut Self` / `&mut T`)
                receiver = ty.owner().map(|o| (o.to_string(), ty.clone()));
                rest.next();
            }
            for t in rest {
                inputs.push(Ty::from_rust_bound(t, binds));
            }
        }
        let mut scope = std::collections::HashMap::new();
        match &lambda.params {
            Some(ps) => {
                for (k, p) in ps.iter().enumerate() {
                    if let Binding::Name(n) = &p.binding {
                        let ty = p.ty.as_ref().map(|t| self.ty_of(t)).or_else(|| inputs.get(k).cloned());
                        scope.insert(n.name.clone(), ty.unwrap_or(Ty::Unknown));
                    }
                }
            }
            None => {
                if let [only] = inputs.as_slice() {
                    scope.insert("it".to_string(), only.clone());
                }
            }
        }
        self.peek_scopes.borrow_mut().push(scope);
        let pushed = receiver.is_some();
        if let Some(r) = receiver {
            self.peek_receivers.borrow_mut().push(r);
        }
        let t = self.peek_block(&lambda.body);
        if pushed {
            self.peek_receivers.borrow_mut().pop();
        }
        self.peek_scopes.borrow_mut().pop();
        t
    }

    /// What a generic method `item` called on a value of type `recv` gives: its result with its type parameters bound
    /// by inference — the value's (`Self`, a kt shim's `Self::Item`, a generic type's arguments), then its arguments'
    /// (`fold`'s `initial: R`), then what its lambdas give (`map`'s `R`, `let`'s).
    fn method_ret(&self, recv: &Ty, item: &index::Item, args: &[Arg], trailing: Option<&Lambda>) -> Ty {
        let mut binds = lent_binds(recv);
        if let Ty::Named(n, a) = recv.through_shared()
            && let Some(ps) = index::generics(n).filter(|ps| ps.len() == a.len())
        {
            for (p, t) in ps.iter().zip(a) {
                binds.insert(p.to_string(), t.clone());
            }
        }
        // (a kt shim's `T` of a collection: its element)
        if item.krate == "kompoz_runtime" && item.module.starts_with("kt") && !binds.contains_key("T") {
            binds.insert("T".to_string(), recv.element());
        }
        self.bound_ret(item, binds, args, trailing, Some("Self"))
    }

    /// What a generic callee `item` gives, its type parameters `binds` tells bound further by its arguments (values
    /// first: what its lambdas' parameters are may be told by them) and by what its lambdas give, each looked into
    /// with the parameters bound so far; `lent` names the type parameter a `&mut` of which is a lambda's receiver.
    fn bound_ret(
        &self,
        item: &index::Item,
        mut binds: TypeBinds,
        args: &[Arg],
        trailing: Option<&Lambda>,
        lent: Option<&str>,
    ) -> Ty {
        let n = item.params.len();
        let given = |k: usize| -> Option<GivenArg<'_>> {
            let p = &item.params[k];
            if let Some(a) = args.iter().find(|a| a.name.as_ref().is_some_and(|x| p.answers_to(&x.name))) {
                return Some(GivenArg::of(&a.value));
            }
            if let Some(a) = args.iter().filter(|a| a.name.is_none()).nth(k) {
                return Some(GivenArg::of(&a.value));
            }
            trailing.filter(|_| k + 1 == n).map(GivenArg::Lambda)
        };
        for (k, p) in item.params.iter().enumerate() {
            if let (None, Some(GivenArg::Value(e))) = (p.lambda, given(k)) {
                bind_type_params(p.ty, &self.peek_ty(e), &mut binds);
            }
        }
        for (k, p) in item.params.iter().enumerate() {
            if let (Some(info), Some(GivenArg::Lambda(l))) = (p.lambda, given(k)) {
                let gives = self.peek_lambda_bound(l, Some(&info), &binds, lent);
                if gives != Ty::Unit {
                    bind_type_params(info.output, &gives, &mut binds);
                }
                // ((stage 14 WPD) a flow builder's `T`, its collector's: what its lambda emits — `flow { emit(n) }`)
                if info.receiver == "FlowCollector"
                    && let [input] = info.inputs
                {
                    let emitted = self.emitted_ty(l);
                    if emitted != Ty::Unknown {
                        bind_type_params(input, &Ty::Named("FlowCollector".into(), vec![emitted]), &mut binds);
                    }
                }
            }
        }
        // ((stage 20) Kotlin's value of the call: an awaited type's output, a Kotlin exception's `Result` its value)
        super::resolve::unthrown(Ty::from_rust_bound(super::resolve::call_ret(item), &binds))
    }

    /// The type of what a flow builder's lambda emits (`emit(x)` in it, its locals known to inference), if told.
    fn emitted_ty(&self, lambda: &Lambda) -> Ty {
        let mut emitted = Vec::new();
        super::generics::walk_block(&lambda.body, &mut |e| {
            if let ExprKind::Call { callee, args, trailing_lambda: None, .. } = &e.kind
                && matches!(&callee.kind, ExprKind::Name(n) if n.name == "emit")
                && let [a] = args.as_slice()
            {
                emitted.push(a.value.clone());
            }
        });
        let mut scope = std::collections::HashMap::new();
        for s in &lambda.body.stmts {
            if let StmtKind::Decl(Decl::Property(p)) = &s.kind
                && let Binding::Name(n) = &p.binding
            {
                let ty = match (&p.ty, &p.init) {
                    (Some(t), _) => self.ty_of(t),
                    (None, PropertyInit::Value(v)) => self.peek_ty(v),
                    _ => Ty::Unknown,
                };
                scope.insert(n.name.clone(), ty);
            }
        }
        self.peek_scopes.borrow_mut().push(scope);
        let t = emitted.iter().map(|e| self.peek_ty(e)).find(|t| *t != Ty::Unknown).unwrap_or(Ty::Unknown);
        self.peek_scopes.borrow_mut().pop();
        t
    }

    /// The method `name` a value of type `recv` has, as the index tells: its type's own (or its extension traits',
    /// what it derefs to), else a kt shim's of its Kotlin type.
    fn method_of(&self, recv: &Ty, name: &str) -> Option<&'static index::Item> {
        if let Some(o) = recv.owner()
            && let Some(i) = members_of(o, name).find(|i| i.kind == Kind::Method)
        {
            return Some(i);
        }
        kt_members(name, recv.kt_traits()).into_iter().next()
    }

    /// A member extension property of an implicit receiver (Kotlin's `val T.name` declared in a scope:
    /// `LocalX.currentValue` in a `CompositionLocalAccessorScope`) that a value of type `recv` has, as inference sees
    /// the receivers: its type.
    fn peek_extension_property(&self, recv: &Ty, name: &str) -> Ty {
        // ((stage 14 WPB) the file's own extension property)
        if let Some(t) = self.file_extension_property_ty(recv, name) {
            return t;
        }
        self.receiver_tys()
            .iter()
            .find_map(|r| extension_member(r, recv, name, 1))
            .map(|i| owner_arg_ret(recv, i.ret))
            .unwrap_or(Ty::Unknown)
    }

    /// The innermost implicit receiver (written) with a member extension property `name` that a value of type `recv`
    /// has, and the property's getter.
    pub(crate) fn extension_property(
        &mut self,
        recv: &Ty,
        name: &str,
    ) -> Option<(ImplicitReceiver, &'static index::Item)> {
        let found =
            self.receivers.iter().rev().find_map(|r| extension_member(&r.ty, recv, name, 1).map(|i| (r.clone(), i)))?;
        // (a use: captured from a lambda)
        let used = self.use_receiver(&found.0);
        Some((used, found.1))
    }

    /// The type of a member `name` of a value of type `recv` (`call`: a method called).
    pub(crate) fn member_ty(&self, recv: &Ty, name: &str, call: bool) -> Ty {
        // ((stage 17 K7) a property read: the type's property of the name before a method of it — `density.density`
        // a `Float`, not `DensityArgs::density(self) -> Density` of the type)
        let property = (!call)
            .then(|| recv.owner().and_then(|o| members_of(o, name).find(|i| i.kind == Kind::Property)))
            .flatten();
        if let Some(o) = recv.owner()
            && let Some(i) = property.or_else(|| members_called(o, name).find(|i| call || i.params.is_empty()))
        {
            // ((stage 20) Kotlin's: an awaited builder's output, a thrown exception's `Result` its value)
            return super::resolve::unthrown(owner_arg_ret(recv, super::resolve::call_ret(i)));
        }
        if let Some(f) = self.file.extension_of_kind(name, recv.owner(), !call) {
            return f.ret.clone();
        }
        // ((stage 17 K12) a supertype's of the user's: `Box2(1).thrice()` of `fun Sized.thrice()`)
        if recv.owner().is_some()
            && let Some(f) = self.user_supertypes(recv).iter().find_map(|s| {
                let o = s.owner()?;
                self.file.extension_of_kind(name, Some(o), !call).filter(|f| f.receiver.as_deref() == Some(o))
            })
        {
            return f.ret.clone();
        }
        let kt = kt_members(name, recv.kt_traits());
        let ret = kt.first().map(|i| i.ret).unwrap_or("");
        let elem = recv.element();
        match ret {
            "Self::Item" | "T" => elem,
            "Option<Self::Item>" | "Option<T>" => elem.nullable(),
            "Vec<Self::Item>" | "Vec<T>" => Ty::List(Box::new(elem)),
            // ((stage 14 LISTS) a new shared mutable collection of them)
            "MutableList<Self::Item>" | "MutableList<T>" | "MutableSet<Self::Item>" | "MutableSet<T>" => {
                Ty::Named(ret.split('<').next().unwrap_or_default().to_string(), vec![elem])
            }
            "MutableMap<Self::K, Self::V>" => match recv.read_only().unwrap_or_else(|| recv.clone()) {
                Ty::Map(k, v) => Ty::Named("MutableMap".into(), vec![*k, *v]),
                _ => Ty::Unknown,
            },
            "Self" => recv.clone(),
            // (WP1b: fab_segmented — a pair's parts, `KtPair`'s `Self::A`/`Self::B`: `item.first` of a
            // `listOf(Icons.Filled.X to "…")` an ImageVector, which picks `Icon`'s overload)
            "Self::A" | "Self::B" => pair_part(recv, ret),
            // ((stage 16 K3) a map's entry, a pair: `entry.key`, `entry.value` (`KtMapEntry`))
            "Self::K" | "Self::V" if matches!(recv, Ty::Pair(..)) => {
                pair_part(recv, if ret == "Self::K" { "Self::A" } else { "Self::B" })
            }
            "" => Ty::Unknown,
            r if r.starts_with("Vec<R>") => Ty::List(Box::new(Ty::Unknown)),
            r => Ty::from_rust(r),
        }
    }

    fn peek_call(&self, callee: &Expr, type_args: &[TypeArg], args: &[Arg], trailing: Option<&Lambda>) -> Ty {
        // (a user's object's or companion's member function; a nested class's constructor, `Catalog.Entry(…)`)
        if let ExprKind::Member { receiver, safe: false, name } = &callee.kind {
            // (the nested class first: an object's `NavBackStackSerializerSamples.Home("abc")`)
            if let Some(c) = self.user_type_expr(callee)
                && matches!(c.shape, super::class::Shape::Data | super::class::Shape::Plain)
            {
                // ((stage 20) a generic one's of its type arguments: written — `Holder.Slot<Int>(1)` —, else told by
                // its constructor's arguments as its own name's call tells them — `Holder.Slot(1)` a `HolderSlot<Int>`)
                if c.type_params.is_empty() {
                    return Ty::named(&c.rust);
                }
                if let Some(t) = self.written_constructor_ty(callee, type_args) {
                    return t;
                }
                let n_args = args.len() + usize::from(trailing.is_some());
                let ctors: Vec<&'static index::Item> =
                    free_functions(&name.name).filter(|i| i.krate.is_empty() && i.rust == c.rust).collect();
                let ctor = ctors
                    .iter()
                    .find(|i| i.params.len() == n_args)
                    .or_else(|| ctors.iter().find(|i| i.params.len() >= n_args && i.required() <= n_args));
                return match ctor {
                    Some(i) => self.generic_ret(i, type_args, args, trailing),
                    None => Ty::named(&c.rust),
                };
            }
            if let Some(rust) = self.user_object_ty(receiver, &name.name) {
                return self.member_ty(&Ty::named(&rust), &name.name, true);
            }
        }
        match &callee.kind {
            // ((stage 16) `this(x)` of an extension of a function type: its result)
            ExprKind::This { .. } => match self.peek_ty(callee) {
                Ty::Fun(f) => f.ret,
                _ => Ty::Unknown,
            },
            ExprKind::Name(n) => {
                if let Some(l) = self.scopes.iter().rev().find_map(|s| s.get(&n.name)) {
                    return match &l.ty {
                        Ty::Fun(f) => f.ret.clone(),
                        _ => Ty::Unknown,
                    };
                }
                let class_ctor = self.class_beside_fn(&n.name) && {
                    let named: Vec<&str> =
                        args.iter().filter_map(|a| a.name.as_ref().map(|x| x.name.as_str())).collect();
                    let positional: Vec<Option<&Expr>> =
                        args.iter().filter(|a| a.name.is_none()).map(|a| (!a.spread).then_some(&a.value)).collect();
                    !self.fits_file_fn(&n.name, &named, &positional, args.len() + usize::from(trailing.is_some()))
                };
                if class_ctor && let Some(c) = self.user_class(&n.name) {
                    if let Some(v) = self.callbacks_class_value(&c.rust.clone()) {
                        return v;
                    }
                    return self.written_constructor_ty(callee, type_args).unwrap_or_else(|| Ty::named(&c.rust));
                }
                if self.file.function(&n.name).is_some() {
                    // ((stage 14 WPB) the overload the arguments are for)
                    return self.peek_file_fn(&n.name, args, trailing).map(|f| f.ret.clone()).unwrap_or(Ty::Unknown);
                }
                if self.exception_type(&n.name) {
                    return Ty::named("Throwable");
                }
                if let Some(t) = self.receiver_values().iter().find_map(|(r, value)| {
                    members_called(r, &n.name).next().map(|i| {
                        // ((updater) its value where it throws, as the call on the receiver written: `typed<T>(event)`'s
                        // `TypedServerSentEvent<T>`, not its `Result`)
                        let t = super::resolve::unthrown(owner_arg_ret(value, super::resolve::call_ret(i)));
                        // ((stage 14 M3NODE) a generic method's own type parameter, told by its arguments:
                        // `currentValueOf(LocalContentColor)` a `Color`)
                        if t.is_vague() || matches!(&t, Ty::Named(n, a) if a.is_empty() && n.len() == 1) {
                            let g = self.generic_ret(i, type_args, args, trailing);
                            if g != Ty::Unknown && !g.is_vague() {
                                return g;
                            }
                        }
                        t
                    })
                }) {
                    return t;
                }
                // ((stage 17 K12) a standard member of an implicit receiver (`uppercase()` in an extension of
                // `String`), the file's extension function of it: `this.name(…)`)
                if let Some(v) = self.implicit_this_ty(&n.name, true) {
                    return self.peek_method_call(v, &n.name, type_args, args, trailing);
                }
                match n.name.as_str() {
                    // ((stage 17 K12) a set's of its elements' type, as a list's)
                    "setOf" | "mutableSetOf" | "hashSetOf" | "linkedSetOf" if type_args.is_empty() => {
                        let elem = self.elements_ty(args.iter().map(|a| &a.value));
                        return if n.name == "setOf" {
                            Ty::Set(Box::new(elem))
                        } else {
                            Ty::Named("MutableSet".into(), vec![elem])
                        };
                    }
                    // ((stage 20) Java's `ArrayList`'s constructors: of its type argument where written, else of the
                    // collection it copies — `ArrayList(names)` a `MutableList<String>` —, an empty one's or one of a
                    // capacity's told where it is used)
                    "ArrayList" if !self.user_class_hides_api("ArrayList") => {
                        let elem = match (type_args, args) {
                            ([TypeArg::Type { ty, .. }], _) => self.ty_of(ty),
                            ([], [a]) if a.name.is_none() && !a.spread => self.peek_ty(&a.value).non_null().element(),
                            _ => Ty::Unknown,
                        };
                        return Ty::Named("MutableList".into(), vec![elem]);
                    }
                    // ((stage 20) Java's `HashSet`'s and `LinkedHashSet`'s: as `ArrayList`'s)
                    "HashSet" | "LinkedHashSet" if !self.user_class_hides_api(&n.name) => {
                        let elem = match (type_args, args) {
                            ([TypeArg::Type { ty, .. }], _) => self.ty_of(ty),
                            ([], [a]) if a.name.is_none() && !a.spread => self.peek_ty(&a.value).non_null().element(),
                            _ => Ty::Unknown,
                        };
                        return Ty::Named("MutableSet".into(), vec![elem]);
                    }
                    // (`HashMap`'s and `LinkedHashMap`'s: of their type arguments, else of the map they copy)
                    "HashMap" | "LinkedHashMap" if !self.user_class_hides_api(&n.name) => {
                        let (k, v) = match (type_args, args) {
                            ([TypeArg::Type { ty: k, .. }, TypeArg::Type { ty: v, .. }], _) => {
                                (self.ty_of(k), self.ty_of(v))
                            }
                            ([], [a]) if a.name.is_none() && !a.spread => {
                                let t = self.peek_ty(&a.value).non_null();
                                match t.read_only().unwrap_or(t) {
                                    Ty::Map(k, v) => (*k, *v),
                                    Ty::Named(m, kv) if m == "SnapshotStateMap" && kv.len() == 2 => {
                                        (kv[0].clone(), kv[1].clone())
                                    }
                                    _ => (Ty::Unknown, Ty::Unknown),
                                }
                            }
                            _ => (Ty::Unknown, Ty::Unknown),
                        };
                        return Ty::Named("MutableMap".into(), vec![k, v]);
                    }
                    "listOf" | "arrayOf" | "mutableListOf" | "arrayListOf" => {
                        // ((stage 14 FINAL-T) its type argument where written: `listOf<Screen>(…)`)
                        let elem = if let [TypeArg::Type { ty, .. }] = type_args {
                            self.ty_of(ty)
                        } else {
                            self.elements_ty(args.iter().map(|a| &a.value))
                        };
                        // ((stage 14 LISTS) a mutable one: kt's shared list)
                        return if matches!(n.name.as_str(), "listOf" | "arrayOf") {
                            Ty::List(Box::new(elem))
                        } else {
                            Ty::Named("MutableList".into(), vec![elem])
                        };
                    }
                    "mutableStateOf" => {
                        // (its type argument where written: `mutableStateOf<Animatable<Dp, …>?>(null)`)
                        let t = match type_args.first() {
                            Some(crate::ast::TypeArg::Type { ty, .. }) => self.ty_of(ty),
                            Some(crate::ast::TypeArg::Star(_)) => Ty::Unknown,
                            None => args.first().map(|a| self.peek_ty(&a.value)).unwrap_or(Ty::Unknown),
                        };
                        return Ty::Named("MutableState".into(), vec![t]);
                    }
                    "rememberUpdatedState" => {
                        let t = args.first().map(|a| self.peek_ty(&a.value)).unwrap_or(Ty::Unknown);
                        return Ty::Named("State".into(), vec![t]);
                    }
                    _ => {}
                }
                // ((stage 17 K7) a set's or a map's maker with its type arguments written: `mapOf<Int, Int>()` a
                // property's value, typed as `typed_call` types the call)
                let written: Vec<Ty> = type_args
                    .iter()
                    .map(|a| match a {
                        TypeArg::Type { ty, .. } => self.ty_of(ty),
                        TypeArg::Star(_) => Ty::Unknown,
                    })
                    .collect();
                match (n.name.as_str(), written.as_slice()) {
                    ("setOf" | "emptySet", [e]) => return Ty::Set(Box::new(e.clone())),
                    ("mutableSetOf" | "hashSetOf" | "linkedSetOf", [e]) => {
                        return Ty::Named("MutableSet".into(), vec![e.clone()]);
                    }
                    ("mapOf" | "emptyMap", [k, v]) => return Ty::Map(Box::new(k.clone()), Box::new(v.clone())),
                    ("mutableMapOf" | "hashMapOf" | "linkedMapOf", [k, v]) => {
                        return Ty::Named("MutableMap".into(), vec![k.clone(), v.clone()]);
                    }
                    ("emptyList" | "listOfNotNull", [e]) => return Ty::List(Box::new(e.clone())),
                    _ => {}
                }
                let n_args = args.len() + usize::from(trailing.is_some());
                // ((stage 20) the user's class of the name where Kotlin's name means it — `Slot(2.5)` in the class
                // that nests `Slot` — hides the API's functions and constructors of that name: kompoz-runtime's
                // `linked::Slot` isn't what it makes)
                let own_class = self.user_class_hides_api(&n.name);
                let seen = |i: &&crate::index::Item| !own_class || i.krate.is_empty();
                let named = |i: &&crate::index::Item| {
                    seen(i)
                        && args
                            .iter()
                            .filter_map(|a| a.name.as_ref())
                            .all(|a| i.params.iter().any(|p| p.answers_to(&a.name)))
                };
                // (a type's constructor: its result, generic or not — `StyleStateKey(false)` a
                // `StyleStateKey<Boolean>`; before a function of that name the arguments are too few for — `Path()`,
                // not the vector `Path(pathData, …)`)
                // ((stage 14 WPD) or one of defaults left out: `UriDeepLinkMatcher(uriPattern, serializer)`)
                let constructor = || {
                    constructor_overloads(&n.name).find(|i| i.params.len() == n_args && named(i)).or_else(|| {
                        constructor_overloads(&n.name)
                            .find(|i| i.params.len() > n_args && i.required() <= n_args && named(i))
                    })
                };
                // ((stage 17 K7) given a trailing lambda, one whose last parameter takes it first: Kotlin's `run { … }`,
                // not a Rust `run(tests)` of the crate's that the module table has)
                let takes_trailing = |i: &&crate::index::Item| {
                    trailing.is_some()
                        && i.params.len() == n_args
                        && i.params.last().is_some_and(|p| p.lambda.is_some())
                        && named(i)
                };
                free_functions(&n.name)
                    .find(takes_trailing)
                    .or_else(|| {
                        free_functions(&n.name).find(|i| i.params.len() >= n_args && i.required() <= n_args && named(i))
                    })
                    .or_else(constructor)
                    .or_else(|| free_functions(&n.name).find(|i| i.params.len() >= n_args && named(i)))
                    .or_else(|| free_functions(&n.name).find(named))
                    .or_else(|| free_functions(&n.name).find(seen))
                    // (a generic type's `new`, Kotlin's constructor of it: `MutableStateFlow(listOf(…))`)
                    .or_else(|| {
                        lookup("new").iter().find(|i| {
                            i.kind == Kind::Function
                                && i.owner == n.name.as_str()
                                && i.params.len() == n_args
                                && seen(i)
                        })
                    })
                    .map(|i| self.generic_ret(i, type_args, args, trailing))
                    // ((stage 18 E) a fun interface's SAM constructor: its shared object, `CartesianValueFormatter { … }`)
                    .or_else(|| {
                        let sam = trailing.is_some() && args.is_empty() && fun_interface(&n.name).is_some();
                        let ptr = trait_object(&n.name).filter(|_| sam)?;
                        Some(Ty::from_rust(&format!("{ptr}<dyn {}>", n.name)))
                    })
                    .unwrap_or_else(|| if is_pascal(&n.name) { Ty::named(&n.name) } else { Ty::Unknown })
            }
            ExprKind::Member { receiver, safe, name } => {
                if let Some(q) = self.qualifier(receiver) {
                    // (a Kotlin object whose members are a unit struct's methods too: `IconButtonDefaults.mediumContainerSize(…)`)
                    let object_member = lookup(&name.name).iter().any(|i| i.kind == Kind::Method && i.owner == q);
                    if is_value_object(&q) || q == "Modifier" || object_member {
                        let ret = lookup(&name.name)
                            .iter()
                            .find(|i| i.owner == q && i.kind == Kind::Method)
                            .map(|i| Ty::from_rust(i.ret));
                        if let Some(r) = ret {
                            return r;
                        }
                        if let Some(f) = self.file.extension(&name.name, Some(&q)) {
                            return f.ret.clone();
                        }
                        // (a member extension of a receiver: `Modifier.animateEnterExit()` in a `with(scope) { }`)
                        let value = if q == "Modifier" { Ty::named("Modifier") } else { value_object_ty(&q) };
                        return self
                            .receiver_tys()
                            .iter()
                            .find_map(|r| extension_member(r, &value, &name.name, usize::MAX))
                            .map(|i| owner_arg_ret(&value, i.ret))
                            .unwrap_or(Ty::Unknown);
                    }
                    // (or an interface's companion function's)
                    let own = associated(&q, &name.name);
                    let items = if own.is_empty() { associated_functions(&q, &name.name).0 } else { own };
                    // ((stage 18 E) a nested type's function, its constructor: `ExtraStore.Key<Double>()`)
                    let (free, nested) = qualified_functions(&q, &name.name);
                    // ((stage 20) of overloads, the one its named arguments' types fit — `FileKit.openFilePicker(mode =
                    // FileKitMode.Multiple())` the one taking a `FileKitModeMultiple`, giving a list —, else the first)
                    let fits = |i: &&'static crate::index::Item| {
                        args.iter().all(|a| {
                            let Some(an) = &a.name else { return true };
                            let Some(p) = i.params.iter().find(|p| p.kotlin == an.name) else { return false };
                            match self.peek_ty(&a.value).non_null() {
                                Ty::Named(t, _) if p.ty.trim().chars().all(|c| c.is_alphanumeric() || c == '_') => {
                                    p.ty.trim() == t
                                }
                                _ => true,
                            }
                        })
                    };
                    let free = free
                        .iter()
                        .copied()
                        .find(fits)
                        .or(free.first().copied())
                        .filter(|_| nested || items.is_empty());
                    let made = || nested_constructors(&q, &name.name).first().copied();
                    if let Some(i) = free.or_else(|| items.is_empty().then(made).flatten()) {
                        return self.generic_ret(i, type_args, args, trailing);
                    }
                    let item = items.iter().copied().find(fits).or(items.first().copied());
                    return item.map(|i| Ty::from_rust(i.ret)).unwrap_or(Ty::Unknown);
                }
                let r = self.peek_ty(receiver).non_null();
                let t = self.peek_method_call(r, &name.name, type_args, args, trailing);
                if *safe { t.nullable() } else { t }
            }
            // ((stage 20) a function value called where it is written — `{ files().size }()`, `(pick)(x)` —: its result)
            _ => {
                let mut value = callee;
                while let ExprKind::Paren(x) | ExprKind::Annotated { expr: x, .. } = &value.kind {
                    value = x;
                }
                let f = match &value.kind {
                    ExprKind::Lambda(l) => self.lambda_value_ty(l, None),
                    _ => self.peek_ty(value).non_null(),
                };
                match f {
                    Ty::Fun(f) => f.ret,
                    _ => Ty::Unknown,
                }
            }
        }
    }

    /// What `r.name(args)` gives, a value of `r` its receiver (see [`Gen::peek_call`]).
    fn peek_method_call(
        &self,
        r: Ty,
        name: &str,
        type_args: &[TypeArg],
        args: &[Arg],
        trailing: Option<&Lambda>,
    ) -> Ty {
        let mut t = self.member_ty(&r, name, true);
        // (a generic method: what its type parameters are told by the value it is called on, its arguments and what
        // its lambdas give — `x.let { … }`, `x.run { … }`, `xs.map { it.toFloat() }`, `xs.fold(0f) { … }`)
        if (t == Ty::Unknown || t.is_vague())
            && let Some(item) = self.method_of(&r, name)
        {
            let bound = self.method_ret(&r, item, args, trailing);
            if bound != Ty::Unknown && (t == Ty::Unknown || !bound.is_vague()) {
                t = bound;
            }
        }
        // ((stage 14 WPD) a method giving its type parameter, written: `entry.toRoute<NestedWithArg>()`)
        if (t == Ty::Unknown || t.is_vague())
            && let [TypeArg::Type { ty, .. }] = type_args
            && let Some(item) = self.method_of(&r, name)
            && item.ret.len() == 1
            && item.ret.starts_with(|c: char| c.is_ascii_uppercase())
        {
            t = self.ty_of(ty);
        }
        if t == Ty::Unknown {
            // (a member extension of a receiver: `placeable.place(…)`'s, `x.animateEnterExit()`)
            t = self
                .receiver_tys()
                .iter()
                .find_map(|rt| extension_member(rt, &r, name, usize::MAX))
                .map(|i| owner_arg_ret(&r, i.ret))
                .unwrap_or(Ty::Unknown);
        }
        // (Kotlin's `copy` gives its receiver's type: see `as_written`)
        if t == Ty::Unknown && name == "copy" && matches!(r, Ty::Named(..)) {
            t = r;
        }
        t
    }

    /// (stage 17 K12) The Kotlin type of the innermost implicit receiver (a peeked lambda's too) with the standard
    /// member or the file's extension `name` ([`Gen::kotlin_member_of`]).
    fn implicit_this_ty(&self, name: &str, call: bool) -> Option<Ty> {
        self.receiver_values()
            .iter()
            .flat_map(|(o, v)| [v.clone(), super::call::receiver_view(o, v)])
            .find(|v| self.kotlin_member_of(v, name, call))
    }
}

impl Gen<'_, '_> {
    /// What a function of the index gives: its result's type parameter (one) told by the type argument written
    /// (`compositionLocalOf<Account> { … }`), else by the argument that has that type (`mutableStateOf(1)`) or the
    /// lambda that gives it (`remember { mutableStateListOf("a") }`, `staticCompositionLocalOf { Spacing() }`).
    pub(crate) fn generic_ret(
        &self,
        item: &crate::index::Item,
        type_args: &[TypeArg],
        args: &[Arg],
        trailing: Option<&Lambda>,
    ) -> Ty {
        // (a generic type's constructor giving `Self`, `MutableStateFlow::new(value: T)`: the type of its parameters,
        // `MutableStateFlow<T>`, bound by the arguments)
        let own;
        let item = match index::generics(item.owner) {
            Some(ps) if item.ret.trim() == "Self" && !item.owner.is_empty() => {
                own =
                    index::Item { ret: index::overlay::intern(&format!("{}<{}>", item.owner, ps.join(", "))), ..*item };
                &own
            }
            _ => item,
        };
        // ((updater) Kotlin's value of a call throwing a Kotlin exception, its `Result`'s value: `typed<Price>(event)`'s
        // `TypedServerSentEvent<Price>`)
        let t = super::resolve::unthrown(self.generic_ret_of_one(item, type_args, args, trailing));
        // (one of several type parameters, or one told by a part of an argument's type — `checkNotNull(x)`'s `T` of a
        // `T?` —: each bound as a method's are)
        if (t == Ty::Unknown || t.is_vague()) && !item.has(crate::index::flags::OVERLOADED) && type_args.is_empty() {
            let bound = self.bound_ret(item, TypeBinds::new(), args, trailing, None);
            if bound != Ty::Unknown && (t == Ty::Unknown || !bound.is_vague()) {
                return bound;
            }
        }
        t
    }

    /// [`generic_ret`](Self::generic_ret) of a callee whose result names one type parameter.
    fn generic_ret_of_one(
        &self,
        item: &crate::index::Item,
        type_args: &[TypeArg],
        args: &[Arg],
        trailing: Option<&Lambda>,
    ) -> Ty {
        // (an overloaded constructor: what the overload its arguments take gives — `Animatable(0f)` an
        // `Animatable<Float, AnimationVector1D>`)
        if item.has(crate::index::flags::OVERLOADED) {
            let mut given: Vec<(Option<&str>, Ty)> =
                args.iter().map(|a| (a.name.as_ref().map(|n| n.name.as_str()), self.peek_ty(&a.value))).collect();
            if trailing.is_some() {
                given.push((None, Ty::Unknown));
            }
            return overload_ret(item, choose_overload(item.kotlin, item, &given), &given);
        }
        let ret = Ty::from_rust(item.ret);
        let generics: Vec<&str> = item
            .ret
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|w| w.len() == 1 && w.starts_with(|c: char| c.is_ascii_uppercase()))
            .collect();
        let Some(g) = generics.first().copied().filter(|g| generics.iter().all(|x| x == g)) else {
            // ((stage 15 closing) of several type parameters: bound by the arguments and lambdas — `a to b`'s `A` and
            // `B` —, a map of pairs' `K` and `V` by its first pair, `mapOf(KEY to value)`)
            if generics.is_empty() || !type_args.is_empty() {
                return ret;
            }
            let mut binds = TypeBinds::new();
            if let [p] = item.params
                && p.vararg
                && let Some(Ty::Pair(k, v)) = args.iter().find(|a| a.name.is_none()).map(|a| self.peek_ty(&a.value))
            {
                binds.insert("K".to_string(), *k);
                binds.insert("V".to_string(), *v);
            }
            return self.bound_ret(item, binds, args, trailing, None);
        };
        let told = match type_args {
            [TypeArg::Type { ty, .. }] => self.ty_of(ty),
            _ => {
                // (the parameter of type `g`, or of a lambda giving one; its argument by name, else by place, a trailing
                // lambda the last)
                let gives = |p: &crate::index::Param| {
                    let ty = p.ty.trim();
                    ty == g
                        // (a vararg of it: `mutableStateListOf(Todo(…), …)`'s `impl IntoIterator<Item = T>`)
                        || p.vararg && {
                            let t = ty.replace(' ', "");
                            t.ends_with(&format!("={g}>")) || t == format!("&[{g}]") || t == format!("[{g}]")
                        }
                        || p.lambda.is_some_and(|l| l.output.trim() == g)
                        || ty
                            .strip_prefix("fn()")
                            .is_some_and(|r| r.trim().strip_prefix("->").map(str::trim) == Some(g))
                };
                let Some(k) = item.params.iter().position(gives) else {
                    // (a parameter of a generic type of it, `impl Into<TransitionState<S>>`: the type argument of the
                    // argument given, a `MutableTransitionState<Int>`'s `Int`)
                    let of_it = format!("<{g}>");
                    let told = item.params.iter().enumerate().find_map(|(k, p)| {
                        if !p.ty.replace(' ', "").contains(&of_it) || p.lambda.is_some() {
                            return None;
                        }
                        let by_name = args.iter().find(|a| a.name.as_ref().is_some_and(|n| p.answers_to(&n.name)));
                        let by_place = args.iter().filter(|a| a.name.is_none()).nth(k);
                        match by_name.or(by_place).map(|a| self.peek_ty(&a.value)) {
                            Some(Ty::Named(_, a)) if a.len() == 1 && a[0] != Ty::Unknown => Some(a[0].clone()),
                            _ => None,
                        }
                    });
                    return match told {
                        Some(t) => fill_unknown(ret, &t),
                        None => ret,
                    };
                };
                let last = k + 1 == item.params.len();
                let by_name = args.iter().find(|a| a.name.as_ref().is_some_and(|n| item.params[k].answers_to(&n.name)));
                let by_place = args.iter().filter(|a| a.name.is_none()).nth(k);
                // (`with(x) { … }`: its lambda's receiver is `x`'s type)
                let with_ty = (item.krate == "kompoz_runtime" && item.module.starts_with("kt") && item.rust == "with")
                    .then(|| args.first().map(|a| self.peek_ty(&a.value)))
                    .flatten();
                let info = item.params[k].lambda;
                let value = match (by_name.or(by_place), trailing) {
                    (Some(a), _) => match &a.value.kind {
                        ExprKind::Lambda(l) => self.peek_lambda(l, info.as_ref(), with_ty.as_ref().map(|t| (t, "T"))),
                        _ if item.params[k].ty.trim() == g || item.params[k].vararg => self.peek_ty(&a.value),
                        _ => Ty::Unknown,
                    },
                    (None, Some(l)) if last => self.peek_lambda(l, info.as_ref(), with_ty.as_ref().map(|t| (t, "T"))),
                    _ => Ty::Unknown,
                };
                if value == Ty::Unit { Ty::Unknown } else { value }
            }
        };
        if told == Ty::Unknown { ret } else { fill_unknown(ret, &told) }
    }
}

/// Whether the receiver of a resource accessor (`R.drawable`) is Android's `R` (its ids), not Compose Multiplatform's
/// `Res`.
fn android_r(receiver: &Expr) -> bool {
    matches!(&receiver.kind, ExprKind::Member { receiver: r, .. } if matches!(&r.kind, ExprKind::Name(n) if n.name == "R"))
}

/// Whether `e` is a safe call or read (`a?.b`, `a?.f()`), nullable whatever it gives.
fn safe_access(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Member { safe, .. } => *safe,
        ExprKind::Call { callee, .. } => matches!(callee.kind, ExprKind::Member { safe: true, .. }),
        ExprKind::Paren(inner) => safe_access(inner),
        _ => false,
    }
}

/// The overload of `f` (Kotlin's overloads of a constructor taken as one argument, `Color(…)`) that arguments of these
/// names and types take.
pub(crate) fn choose_overload(
    kotlin: &str,
    f: &index::Item,
    args: &[(Option<&str>, Ty)],
) -> Option<&'static index::Item> {
    let overloads: Vec<&'static index::Item> = lookup(kotlin)
        .iter()
        .filter(|i| {
            i.kind == Kind::Overload && f.params.first().is_some_and(|p| i.via == p.ty.trim_start_matches("impl "))
        })
        .collect();
    let overloads = if overloads.is_empty() {
        lookup(kotlin).iter().filter(|i| i.kind == Kind::Overload).collect()
    } else {
        overloads
    };
    let any_float = args.iter().any(|a| a.1.is_float());
    // (`exact`: an argument of a type known is one of the parameter's — a `Float` isn't a `Color`)
    let takes = |o: &&'static index::Item, exact: bool| {
        o.params.len() == args.len()
            && args.iter().zip(o.params).all(|((name, given), p)| {
                name.is_none_or(|n| p.answers_to(n))
                    && match Ty::from_rust(p.ty) {
                        Ty::Float => any_float,
                        // (an integer of any type: converted where it isn't the parameter's — an offset's `usize`
                        // is Kotlin's Int there, `TextRange(0, 3)`)
                        // ((stage 20) and, exactly, of a number or of a type not known: a map isn't a capacity —
                        // `HashMap(ages)` the `(original: Map)` one, not `(initialCapacity: Int)`)
                        Ty::Int | Ty::Long | Ty::OtherInt(_) => {
                            !any_float && (!exact || given.is_number() || *given == Ty::Unknown)
                        }
                        Ty::Named(n, _) if exact => *given == Ty::Unknown || given.owner() == Some(n.as_str()),
                        _ => true,
                    }
            })
    };
    // ((stage 20, Konrul's) of those that take them, the one whose parameters are the most arguments' own number
    // types, as Kotlin chooses — `Color(argb)` of a `Long` is `Color(color: Long)`, of a `ULong` `Color(value:
    // ULong)`: the first one, `Color(color: Int)`, had the value checked into an `Int` it doesn't fit —, the first
    // declared of equals)
    let own = |o: &&'static index::Item| {
        args.iter().zip(o.params).filter(|((_, given), p)| given.is_number() && *given == Ty::from_rust(p.ty)).count()
    };
    // ((stage 20) first the one whose number parameters each take its own argument's kind — `HashMap(16, 0.75f)` the
    // `(initialCapacity: Int, loadFactor: Float)` one —, numbers of both kinds given; then as above)
    let typed = |o: &&'static index::Item| {
        any_float
            && o.params.len() == args.len()
            && args.iter().zip(o.params).all(|((name, given), p)| {
                name.is_none_or(|n| p.answers_to(n))
                    && match Ty::from_rust(p.ty) {
                        t if t.is_float() => *given == t || *given == Ty::Unknown,
                        t if t.is_number() => (given.is_number() && !given.is_float()) || *given == Ty::Unknown,
                        Ty::Named(n, _) => *given == Ty::Unknown || given.owner() == Some(n.as_str()),
                        _ => true,
                    }
            })
    };
    if let Some(o) = overloads.iter().find(|o| typed(o)) {
        return Some(o);
    }
    let best = |exact: bool| {
        let mut best: Option<(usize, &'static index::Item)> = None;
        for o in overloads.iter().filter(|o| takes(o, exact)) {
            let n = own(o);
            if best.is_none_or(|(most, _)| n > most) {
                best = Some((n, o));
            }
        }
        best.map(|(_, o)| o)
    };
    best(true).or_else(|| best(false))
}

/// What an overloaded constructor `f` gives through `chosen`: that overload's impl's associated type, its type
/// parameters the ones its arguments tell (`Animatable(Offset.Zero, Offset.VectorConverter)`); an associated type the
/// index doesn't know (`A::Animatable`) is the type of that name.
pub(crate) fn overload_ret(f: &index::Item, chosen: Option<&index::Item>, args: &[(Option<&str>, Ty)]) -> Ty {
    let ret = chosen.map_or(f.ret, |o| o.ret);
    if let Some((of, assoc)) = ret.rsplit_once("::")
        && of.len() == 1
        && assoc.chars().next().is_some_and(char::is_uppercase)
    {
        return Ty::named(assoc);
    }
    let Some(o) = chosen else { return Ty::from_rust(ret) };
    let mut binds = TypeBinds::new();
    for (k, (name, ty)) in args.iter().enumerate() {
        let at = name.and_then(|n| o.params.iter().position(|p| p.answers_to(n))).unwrap_or(k);
        if let Some(p) = o.params.get(at) {
            bind_type_params(p.ty, ty, &mut binds);
        }
    }
    Ty::from_rust_bound(ret, &binds)
}

/// An argument as inference reads it: a lambda, or a value.
enum GivenArg<'e> {
    Lambda(&'e Lambda),
    Value(&'e Expr),
}

impl<'e> GivenArg<'e> {
    fn of(e: &'e Expr) -> GivenArg<'e> {
        match &e.kind {
            ExprKind::Lambda(l) => GivenArg::Lambda(l),
            _ => GivenArg::Value(e),
        }
    }
}

/// The part of a pair (`recv`) a kt shim's `KtPair` result names (`Self::A`: its first, `Self::B`: its second);
/// unknown for what isn't a pair. (WP1b: fab_segmented)
pub(crate) fn pair_part(recv: &Ty, ret: &str) -> Ty {
    match (recv, ret) {
        (Ty::Pair(a, _), "Self::A") => (**a).clone(),
        (Ty::Pair(_, b), "Self::B") => (**b).clone(),
        _ => Ty::Unknown,
    }
}

/// What a value of type `ty` lent to a method of it (`Self`) tells of the method's type parameters: `Self`, and a
/// collection's `Self::Item` (its element), a map's `Self::K` and `Self::V`.
fn lent_binds(ty: &Ty) -> TypeBinds {
    let mut binds = TypeBinds::new();
    binds.insert("Self".to_string(), ty.clone());
    binds.insert("Self::Item".to_string(), ty.element());
    if let Ty::Map(k, v) = ty.read_only().unwrap_or_else(|| ty.clone()) {
        binds.insert("Self::K".to_string(), (*k).clone());
        binds.insert("Self::V".to_string(), (*v).clone());
    }
    binds
}

/// Whether a lambda's body names `it` itself, not in a lambda inside it (whose own `it` that is, as far as the text
/// tells).
fn names_it(body: &Block) -> bool {
    let mut inner: Vec<Loc> = Vec::new();
    let mut its: Vec<Loc> = Vec::new();
    super::generics::walk_block(body, &mut |e| match &e.kind {
        ExprKind::Lambda(l) => inner.push(l.loc),
        ExprKind::Call { trailing_lambda: Some(l), .. } => inner.push(l.loc),
        ExprKind::Name(n) if n.name == "it" => its.push(e.loc),
        _ => {}
    });
    its.iter().any(|at| !inner.iter().any(|l| l.start <= at.start && at.end <= l.end))
}

/// `t` with what it leaves unknown made `with`.
fn fill_unknown(t: Ty, with: &Ty) -> Ty {
    let fill = |b: Box<Ty>| Box::new(fill_unknown(*b, with));
    match t {
        Ty::Unknown => with.clone(),
        Ty::Nullable(x) => Ty::Nullable(fill(x)),
        Ty::List(x) => Ty::List(fill(x)),
        Ty::Set(x) => Ty::Set(fill(x)),
        Ty::Range(x) => Ty::Range(fill(x)),
        Ty::ClosedRange(x) => Ty::ClosedRange(fill(x)),
        Ty::Map(k, v) => Ty::Map(fill(k), fill(v)),
        Ty::Pair(a, b) => Ty::Pair(fill(a), fill(b)),
        Ty::Named(n, args) => Ty::Named(n, args.into_iter().map(|a| fill_unknown(a, with)).collect()),
        other => other,
    }
}

/// The wider of two known number types, when they differ (Kotlin's arithmetic gives it).
pub(crate) fn wider_number(a: &Ty, b: &Ty) -> Option<Ty> {
    // ((stage 20) another of Rust's integers: a `Byte`, a `Short`, their unsigned kinds and the API's `usize` and
    // `isize` `Int`s are Kotlin's `Int` in its arithmetic (`length - 1` an `Int`, -1 for an empty text, as
    // Kotlin's), a `Long` next to a `Long`; two of them, the one that holds the other's values; `UInt`, `ULong`,
    // `i128` and `u128` don't mix with `Int` and `Long`, as in Kotlin (a literal next to one is of its type))
    if let (Ty::OtherInt(x), Ty::OtherInt(y)) = (a, b) {
        if x == y {
            return None;
        }
        return match (int_conversion(a, b), int_conversion(b, a)) {
            (Some(IntConversion::Exact), _) => Some(b.clone()),
            (_, Some(IntConversion::Exact)) => Some(a.clone()),
            _ => None,
        };
    }
    let as_int = |t: &Ty| match t {
        Ty::OtherInt(IntTy::I8 | IntTy::I16 | IntTy::U8 | IntTy::U16 | IntTy::Usize | IntTy::Isize) => Some(Ty::Int),
        Ty::OtherInt(_) => None,
        t => Some(t.clone()),
    };
    if let (Ty::OtherInt(_), Ty::Int | Ty::Long) | (Ty::Int | Ty::Long, Ty::OtherInt(_)) = (a, b) {
        let (a2, b2) = (as_int(a)?, as_int(b)?);
        return Some(if a2 == Ty::Long || b2 == Ty::Long { Ty::Long } else { Ty::Int });
    }
    let rank = |t: &Ty| match t {
        Ty::Int | Ty::OtherInt(_) => Some(1),
        Ty::Long => Some(2),
        Ty::Float => Some(3),
        Ty::Double => Some(4),
        _ => None,
    };
    let (ra, rb) = (rank(a)?, rank(b)?);
    if ra == rb {
        return None;
    }
    // (a Long and a Float make a Float, as Kotlin's)
    Some(if ra > rb { a.clone() } else { b.clone() })
}

/// (stage 20) The type two integers of different types are compared as, one of them another of Rust's integer types
/// (a `usize` and an `Int`, a `ULong` and a `Long`): `i128`, which holds the values of both (none for an `i128` or
/// a `u128`, compared as they are, or for what isn't an integer).
fn compared_ints(a: &Ty, b: &Ty) -> Option<Ty> {
    let wide = |t: &Ty| matches!(t, Ty::OtherInt(IntTy::I128 | IntTy::U128));
    (a != b && int_conversion(a, b).is_some() && !wide(a) && !wide(b)).then_some(Ty::OtherInt(IntTy::I128))
}

/// The integer literal an expression is (`2`, `-2`).
fn int_literal(e: &Expr) -> Option<&Number> {
    match &e.kind {
        ExprKind::Number(n) if n.kind == NumberKind::Int && n.radix == 10 => Some(n),
        ExprKind::Prefix { op: PrefixOp::Minus, operand } => int_literal(operand),
        _ => None,
    }
}

/// Whether an expression never gives a value (what `?:` can't take as a value).
pub(crate) fn diverges(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Return { .. } | ExprKind::Break { .. } | ExprKind::Continue { .. } | ExprKind::Throw(_) => true,
        ExprKind::Call { callee, .. } => {
            matches!(&callee.kind, ExprKind::Name(n) if matches!(n.name.as_str(), "error" | "TODO"))
        }
        ExprKind::Paren(x) => diverges(x),
        _ => false,
    }
}

/// Whether a kt shim member's name is one no Rust type the generator meets has a member of (it can be called
/// through its trait without knowing the receiver's type).
fn recv_has_no_member(name: &str) -> bool {
    !matches!(name, "size" | "first" | "last" | "isEmpty" | "value" | "keys" | "values" | "length")
}

/// The Rust type of a Kotlin number type named as a value's qualifier (`Float` → `f32`).
fn number_type(q: &str, span: Span) -> Option<TokenStream> {
    Some(match q {
        "Int" => quote_spanned!(span=> i32),
        "Long" => quote_spanned!(span=> i64),
        "Float" => quote_spanned!(span=> f32),
        "Double" => quote_spanned!(span=> f64),
        _ => return None,
    })
}

/// Kotlin's number types' constants (`Int.MAX_VALUE` → `i32::MAX`).
fn number_constant(q: &str, name: &str, span: Span) -> Option<(TokenStream, Ty)> {
    let (t, ty) = match q {
        "Int" => (quote_spanned!(span=> i32), Ty::Int),
        "Long" => (quote_spanned!(span=> i64), Ty::Long),
        "Float" => (quote_spanned!(span=> f32), Ty::Float),
        "Double" => (quote_spanned!(span=> f64), Ty::Double),
        _ => return None,
    };
    let c = match name {
        "MAX_VALUE" => quote_spanned!(span=> MAX),
        // (Kotlin's least positive value: the least subnormal one)
        "MIN_VALUE" if ty.is_float() => return Some((quote_spanned!(span=> #t::from_bits(1)), ty)),
        "MIN_VALUE" => quote_spanned!(span=> MIN),
        "POSITIVE_INFINITY" => quote_spanned!(span=> INFINITY),
        "NEGATIVE_INFINITY" => quote_spanned!(span=> NEG_INFINITY),
        "NaN" => quote_spanned!(span=> NAN),
        _ => return None,
    };
    Some((quote_spanned!(span=> #t::#c), ty))
}

use crate::pos::Loc;

/// A value object's type (`LocalDensity`'s `KompozitionLocal<Density>`).
fn value_object_ty(q: &str) -> Ty {
    lookup(q)
        .iter()
        .find(|i| i.kind == Kind::Value && i.owner.is_empty())
        .map(|v| Ty::from_rust(v.ret))
        .unwrap_or(Ty::Unknown)
}

/// A member extension of a receiver of Rust type `receiver` (a method taking the value it extends first) for a value
/// of type `recv` (known: the method's first parameter of its type), of `params` parameters with that value (a
/// property's: 1; any: `usize::MAX`).
fn extension_member(receiver: &str, recv: &Ty, name: &str, params: usize) -> Option<&'static index::Item> {
    let owner = recv.owner();
    members_of(receiver, name).find(|i| {
        i.kind == Kind::Method
            && !i.params.is_empty()
            && (params == usize::MAX || i.params.len() == params)
            && match owner {
                Some(o) => Ty::from_rust(i.params[0].ty).owner() == Some(o),
                // ((stage 16 K5) of one of Kotlin's own types — a user's interface's `val Int.nth: T` —: that type)
                None => *recv != Ty::Unknown && Ty::from_rust(i.params[0].ty.trim().trim_start_matches('&')) == *recv,
            }
    })
}

/// What a member of a value of a generic type gives (`State<Float>`'s `value`, a `T`; `Animatable<Float, …>`'s
/// `lowerBound`, a `T?`): its type with the type's parameters the value's type arguments ([`index::GENERICS`]); a type
/// of one type argument whose parameter the index doesn't name: that argument for a bare type parameter.
pub(crate) fn owner_arg_ret(recv: &Ty, ret: &str) -> Ty {
    match recv.through_shared() {
        Ty::Named(n, a) if !a.is_empty() => {
            let bound = match index::generics(n).filter(|ps| ps.len() == a.len()) {
                Some(ps) => {
                    let mut binds: TypeBinds = ps.iter().zip(a).map(|(p, t)| (p.to_string(), t.clone())).collect();
                    binds.insert("Self".to_string(), recv.through_shared().clone());
                    Ty::from_rust_bound(ret, &binds)
                }
                None => Ty::from_rust(ret),
            };
            if bound == Ty::Unknown && a.len() == 1 && super::call::is_type_parameter(ret) {
                a[0].clone()
            } else {
                bound
            }
        }
        _ => Ty::from_rust(ret),
    }
}

/// Whether a value of type `ty` has Kotlin's operator `name` (`get`, `set`) as an API method taking a key, not a
/// position (an integer: a list's, which the kt shims give).
pub(crate) fn keyed_operator(ty: &Ty, name: &str) -> bool {
    let Some(owner) = ty.owner() else { return false };
    members_of(owner, name).any(|i| {
        i.kind == Kind::Method
            && i.params.first().is_some_and(|p| {
                let t = p.ty.trim_start_matches('&').trim();
                !matches!(t, "usize" | "isize" | "i32" | "i64" | "u32" | "u64" | "Int" | "Long")
            })
    })
}

/// Whether `name` is one of kotlin.math's constants (`PI`, `E`): a value, not a type to qualify a member with.
fn is_kt_constant(name: &str) -> bool {
    lookup(name).iter().any(|i| i.kind == Kind::Value && i.krate == "kompoz_runtime" && i.module.starts_with("kt"))
}

/// The class a class literal names: `X::class`, `X::class.java`.
fn class_literal(e: &Expr) -> Option<&Ident> {
    match &e.kind {
        ExprKind::CallableRef { receiver: Some(r), name } if name.name == "class" => match &r.kind {
            ExprKind::Name(n) => Some(n),
            _ => None,
        },
        ExprKind::Member { receiver, safe: false, name } if name.name == "java" => class_literal(receiver),
        _ => None,
    }
}

/// (stage 16) Whether `e` is a lambda given as it is written: annotated (`@Suppress("x") { … }`) or parenthesized
/// (`({ … })`) too — Kotlin's inlined lambda argument either way.
pub(crate) fn lambda_operand(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lambda(_) => true,
        ExprKind::Annotated { expr, .. } | ExprKind::Paren(expr) => lambda_operand(expr),
        _ => false,
    }
}

/// (stage 16 K4) Whether a value of type `ty` is an object held as one of the API's traits that tell their objects'
/// classes (`Arc<dyn Shape>`, `Box<dyn ModifierNode>`: a trait whose supertraits reach `kt::KtClassOf`): its
/// `::class` is asked of the object (`&*v`), not of what holds it.
pub(crate) fn api_class_of(ty: &Ty) -> bool {
    // (typed as its holder, or as the interface itself — Kotlin's type of a local, a parameter —, which the API's
    // trait is held as; not a type implementing it, whose supertypes reach it too)
    let held = super::hierarchy::api_shared(ty).or_else(|| super::hierarchy::api_boxed(ty)).or_else(|| match ty {
        Ty::Named(n, _) if trait_object(n).is_some() && !index::overlay::is_interface(n) => Some(n.clone()),
        _ => None,
    });
    held.is_some_and(|t| index::deref_chain(&t).contains(&"KtClassOf"))
}

/// (stage 18 E) The API's top-level property of that name Rust has as a function without parameters, `vicoTheme`: a
/// camel-case name read without a call, the API having nothing else of it.
fn top_level_getter(name: &str) -> Option<&'static crate::index::Item> {
    match lookup(name) {
        [i] if i.kind == Kind::Function && i.owner.is_empty() && i.params.is_empty() && !is_pascal(name) => Some(i),
        _ => None,
    }
}

impl Gen<'_, '_> {
    /// (stage 18) `object : StyleScope by this, MediaPlayerStyleScope {}` — a style scope of the crate's made of the
    /// style scope, nothing of its own —: the style scope it delegates to, and the crate's scope's Rust name (the
    /// last written), its value `StyleScopeRef(this)` (which the crate's scope is implemented for, `hierarchy`).
    pub(crate) fn style_scope_by<'e>(&self, supers: &'e [SuperType], body: &ClassBody) -> Option<(&'e Expr, String)> {
        if !body.members.is_empty() {
            return None;
        }
        let mut by = None;
        let mut scope = None;
        for s in supers {
            let name = s.ty.simple_name()?;
            match &s.delegate {
                Some(d) if name == "StyleScope" && self.user_class(&name).is_none() => by = Some(d),
                None if self.lent_scope(&s.ty) && self.user_class(&name).is_some() => {
                    scope = self.user_class(&name).map(|c| c.rust.clone())
                }
                _ => return None,
            }
        }
        Some((by?, scope?))
    }
}
