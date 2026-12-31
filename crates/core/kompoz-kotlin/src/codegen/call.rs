//! Calls: what a call calls (a local function value, an implicit receiver's member, the file's function, the API
//! index's function, a method of a value, a type's associated function, a kt shim), which overload, and its
//! arguments: in place (positional), by name and with defaults through the callee's builder, a trailing lambda to
//! the last parameter, varargs as an array, nullables as `Some(…)`, references as `&…`, a missing Kotlin default
//! translated from the index's doc line.
//!
//! A call that names an argument or leaves a default out goes through the builder `#[kompozable]` (or
//! `named_args!`) makes: the generator writes `f(a, name = b)` and the macro rewrites it. A PascalCase call in a
//! composable body always goes through `Probe` (the macro's), whatever its arguments; so does a call of a callee with
//! a `#[memoized]` parameter (`LocalX.provides_computed(…)`), whose closure the macro memoizes.
//!
//! A method call on a value calls what the value's type has, as Kotlin does: its own methods (its extension traits',
//! what it derefs to, a shared value's — `Rc<dyn Measurable>` — what it holds), the kt shims' of its Kotlin type, a
//! member extension of an implicit receiver; the type inferred as far as Kotlin's own inference goes (see
//! [`Gen::peek_ty`]). On a value of a type the generator can't tell, the one kind of callee the name and arguments
//! fit is called (a method only one type has, a kt shim of one trait, a receiver's member extension); several kinds
//! are an error asking for the value's type ("write `x`'s type: …"), never one picked by how well the arguments fit
//! (`animateTo` is Animatable's, SeekableTransitionState's, DeferredTransitionState's…: a guess could call another
//! type's method of the name).

use super::expr::{AnyWrap, Out, OutKind, Want};
use super::names::{ident, is_pascal, snake};
use super::resolve::*;
use super::{Gen, respan};
use crate::ast::*;
use crate::index::{self, Kind, Receiver};
use crate::pos::Loc;
use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};

/// An argument of a call: positional, named, or the trailing lambda.
#[derive(Clone, Copy)]
struct ArgRef<'e> {
    name: Option<&'e Ident>,
    value: ArgValue<'e>,
    spread: bool,
    loc: Loc,
}

#[derive(Clone, Copy)]
enum ArgValue<'e> {
    Expr(&'e Expr),
    Lambda(&'e Lambda),
    /// A fun interface's SAM constructor (`TextFieldDecorator { innerTextField -> … }`, `expr`): given to a
    /// parameter taking a lambda, its lambda, as Kotlin's SAM conversion makes the one the other.
    Sam {
        expr: &'e Expr,
        lambda: &'e Lambda,
    },
}

impl ArgValue<'_> {
    fn is_lambda(&self) -> bool {
        matches!(
            self,
            ArgValue::Lambda(_) | ArgValue::Sam { .. } | ArgValue::Expr(Expr { kind: ExprKind::Lambda(_), .. })
        )
    }

    fn lambda(&self) -> Option<&Lambda> {
        match self {
            ArgValue::Lambda(l) | ArgValue::Sam { lambda: l, .. } => Some(l),
            ArgValue::Expr(Expr { kind: ExprKind::Lambda(l), .. }) => Some(l),
            ArgValue::Expr(Expr { kind: ExprKind::Annotated { expr, .. }, .. }) => match &expr.kind {
                ExprKind::Lambda(l) => Some(l),
                _ => None,
            },
            _ => None,
        }
    }
}

/// A kind of callee a method call on a value of a type KompozR can't tell may be ([`Gen::unknown_receiver_kinds`]):
/// what an error names it by, and the callee.
struct CalleeKind {
    label: String,
    callee: Candidate,
}

enum Candidate {
    /// One kt shim trait's member: called through it.
    Kt(Callee),
    /// A member of Kotlin's standard types several kt shim traits have, or Rust's own types too: as written.
    Std,
    /// A member extension of an implicit receiver.
    Scoped(ImplicitReceiver, Vec<&'static crate::index::Item>),
    /// A method of a type of the index.
    Owned(Callee),
}

/// (stage 16 K5) The methods kt's scope functions give every value (`KtScope`, by value): a member of the user's of
/// one of their names is called through its type.
const SCOPE_FUNCTIONS: &[&str] = &["let", "also", "apply", "run", "take_if", "take_unless"];

/// How the callee is reached.
#[derive(Clone)]
enum Target {
    /// A path call: `name(…)` (a PascalCase one goes through `Probe` in a composable body).
    Path(TokenStream, String),
    /// A method call on a receiver: `recv.name(…)`.
    Method(TokenStream),
    /// Through a trait by name, the receiver its first argument: `Trait::name(&recv, …)`.
    Ufcs(TokenStream, TokenStream),
    /// A method of an implicit receiver whose first argument is the value it extends: `scope.place(&p, …)`
    /// (Kotlin's member extension `p.place(…)` in a `PlacementScope`).
    MethodFirst(TokenStream, TokenStream),
}

/// The arguments mapped to the callee's parameters.
struct Mapping<'e> {
    /// For each parameter: the arguments given to it (several for a vararg, or keys gathered in a tuple).
    given: Vec<Vec<ArgRef<'e>>>,
    /// Whether the arguments were named, in the order written: (parameter index, named).
    order: Vec<(usize, bool, bool)>,
}

impl Gen<'_, '_> {
    pub(crate) fn call(
        &mut self,
        e: &Expr,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        trailing: Option<&Lambda>,
    ) -> Out {
        // (stage 14 WPA) `super.f(…)`: the base class's (or an interface's) body of `f`
        if let ExprKind::Member { receiver, name, .. } = &callee.kind
            && let ExprKind::Super { ty, label } = &receiver.kind
        {
            return self.super_call(ty.as_deref(), label.as_ref(), name, args, true, e.loc);
        }
        // ((stage 14 FINAL-T) `x.hashCode()` of a value whose class has no `hashCode()` of the user's: Kotlin's of
        // the standard types and the API's (`kt::KtHashCode`), a user's data class's or enum's its `Hash`)
        if let ExprKind::Member { receiver, name, safe: false } = &callee.kind
            && name.name == "hashCode"
            && args.is_empty()
            && trailing.is_none()
            && !matches!(receiver.kind, ExprKind::Super { .. })
        {
            let ty = self.peek_ty(receiver);
            let own = ty.non_null().owner().map(str::to_string).filter(|o| self.user_class_rust(o).is_some());
            // ((stage 17 K9) a user's class's: its `KtHashCode` — its override's, one a base class's it inherits, the
            // identity's —, through an open class's or interface's type the object's class's; a sealed class's value
            // (an enum of its cases, no `KtHashCode`) its `Hash`)
            let sealed = own.as_deref().is_some_and(|o| {
                self.user_class_rust(o).is_some_and(|c| c.inherit == super::hierarchy::Inherit::Sealed)
            });
            let span = self.span(e.loc);
            let kt = self.kt(span);
            let v = self.value(receiver);
            let ts = if sealed {
                quote_spanned!(span=> #kt::hash_code_of(&#v))
            } else {
                quote_spanned!(span=> #kt::KtHashCode::kt_hash_code(&#v))
            };
            return Out::plain(ts, Ty::Int);
        }
        // ((stage 15 closing) `x.equals(y)` of a value whose class has no `equals` of the user's: Kotlin's `x == y` —
        // its class's `equals`, what `==` calls (`metadata[KEY]?.equals(true)` of a value of `Any`, ListDetailNavDisplay))
        if let ExprKind::Member { receiver, name, safe: false } = &callee.kind
            && name.name == "equals"
            && let [arg] = args
            && arg.name.is_none()
            && !arg.spread
            && trailing.is_none()
            && !matches!(receiver.kind, ExprKind::Super { .. })
        {
            let ty = self.peek_ty(receiver);
            let own = ty.non_null().owner().map(str::to_string).filter(|o| self.user_class_rust(o).is_some());
            let overridden = own.as_deref().is_some_and(|o| {
                self.decl_of(o).is_some_and(|d| self.overrides_equality(super::hierarchy::members_of_ast(&d.ast)).0)
            });
            if !overridden {
                let eq = Expr {
                    kind: ExprKind::Binary {
                        op: BinaryOp::Eq,
                        lhs: Box::new((**receiver).clone()),
                        rhs: Box::new(arg.value.clone()),
                    },
                    loc: e.loc,
                };
                return self.expr(&eq);
            }
        }
        let span = self.span(e.loc);
        // ((stage 20) `appUpdates()`, `appId()`, `appIcon()`: the app crate's macros, `app_macros`)
        if let Some(row) = self.app_macro(callee, type_args, args, trailing) {
            let (ts, ty) = self.app_macro_call(row, span);
            return Out::plain(ts, ty);
        }
        // ((stage 14 WPB) `forEach`/`repeat` whose lambda jumps out of it: a loop, `jumps`)
        if let Some(ts) = self.lowered_call(callee, args, trailing, e.loc) {
            return Out::plain(ts, Ty::Unit);
        }
        // ((stage 14 WPB) a value of a user's type with `operator fun invoke`: `meter(10)`)
        if trailing.is_none()
            && (matches!(&callee.kind, ExprKind::Name(n) if self.is_local(&n.name))
                || !matches!(&callee.kind, ExprKind::Name(_) | ExprKind::Member { .. }))
            && let Some(o) = self.user_invoke(callee, args, e.loc)
        {
            return o;
        }
        let mut list: Vec<ArgRef> = args
            .iter()
            .map(|a| {
                let value = match self.sam_lambda(&a.value) {
                    Some(lambda) => ArgValue::Sam { expr: &a.value, lambda },
                    None => ArgValue::Expr(&a.value),
                };
                ArgRef { name: a.name.as_ref(), value, spread: a.spread, loc: a.loc }
            })
            .collect();
        if let Some(l) = trailing {
            list.push(ArgRef { name: None, value: ArgValue::Lambda(l), spread: false, loc: l.loc });
        }
        // ((stage 14 WPB) a spread, `*xs`, is a vararg's: `many_value`)
        // (`mutableStateOf<T>(…)`: the value's type, for `mutable_state_of!`)
        if let (ExprKind::Name(n), Some(TypeArg::Type { ty, .. })) = (&callee.kind, type_args.first())
            && n.name == "mutableStateOf"
        {
            let rust = self.rust_type(ty, super::types::TypePos::Value);
            self.state_value = Some((rust, self.ty_of(ty)));
        }
        let turbofish: Vec<TokenStream> = type_args
            .iter()
            .map(|a| match a {
                TypeArg::Type { ty, .. } => self.rust_type(ty, super::types::TypePos::Value),
                TypeArg::Star(_) => quote_spanned!(span=> _),
            })
            .collect();
        self.call_type_args.push(turbofish);
        let tys: Vec<Ty> = type_args
            .iter()
            .map(|a| match a {
                TypeArg::Type { ty, .. } => self.ty_of(ty),
                TypeArg::Star(_) => Ty::Unknown,
            })
            .collect();
        self.call_type_tys.push(tys);
        // ((stage 17 K10) `mapOf<Animal, Int>(Dog("k") to 1)`: its keys and values made what the type arguments say —
        // an open class's shared objects —, as a map literal's of a declared type are)
        if type_args.len() == 2
            && let Some(ts) = self.map_literal(e, &Ty::Unknown)
        {
            self.call_type_args.pop();
            self.call_type_tys.pop();
            let out = Out::plain(ts, self.peek_ty(e));
            return self.typed_call(out, callee, type_args, span);
        }
        let out = match &callee.kind {
            ExprKind::Name(n) => {
                let outer = self.callee_loc.replace(n.loc);
                let out = self.name_call(n, &list, e.loc);
                self.callee_loc = outer;
                out
            }
            ExprKind::Member { receiver, safe, name } => {
                let outer = self.callee_loc.replace(name.loc);
                let out = self.member_call(receiver, *safe, name, &list, e.loc);
                self.callee_loc = outer;
                out
            }
            _ => {
                // ((stage 20) a function value called where it is written — `{ files().size }()` —: what it gives
                // is its result's type, as a call of a local holding it is)
                let f = self.expr(callee);
                let ret = match f.ty.non_null() {
                    Ty::Fun(ft) if !ft.suspend => ft.ret,
                    _ => Ty::Unknown,
                };
                let f = f.ts;
                let vals: Vec<TokenStream> = list.iter().map(|a| self.loose_arg(a)).collect();
                Out::plain(quote_spanned!(span=> (#f)(#(#vals),*)), ret)
            }
        };
        self.call_type_args.pop();
        self.call_type_tys.pop();
        // (what a generic callee gives, told by its arguments — `remember { Animatable(0f) }`, `with(x) { … }`,
        // `x.run { … }` —: as inference reads the call)
        let out = if out.ty == Ty::Unknown { Out { ty: self.peek_ty(e), ..out } } else { out };
        if type_args.is_empty() {
            return out;
        }
        // (stage 14 WPA) a composable giving its type argument, `viewModel<VM>()`: that type, not the unit a
        // composable's call is taken for
        let out = match (&out.ty, self.peek_ty(e)) {
            (Ty::Unit, p) if p != Ty::Unit && p != Ty::Unknown => Out { ty: p, ..out },
            _ => out,
        };
        self.typed_call(out, callee, type_args, span)
    }

    /// Kotlin's operator `name` (`get`, `set`) of `receiver` called with `values` (`state[key] = value`): the API
    /// method of that name, as a member call.
    pub(crate) fn operator_call(&mut self, receiver: &Expr, name: &str, values: &[&Expr], loc: Loc) -> Out {
        let op = Ident { name: name.to_string(), loc, backticked: false };
        let args: Vec<ArgRef> =
            values.iter().map(|e| ArgRef { name: None, value: ArgValue::Expr(e), spread: false, loc: e.loc }).collect();
        // ((stage 20) a receiver binding looser than `.` in parentheses: `(1 + 2).join(3)` of `1 + 2 join 3`)
        let paren;
        let receiver = if super::operators::binds_loosely(receiver) {
            paren = Expr { kind: ExprKind::Paren(Box::new(receiver.clone())), loc: receiver.loc };
            &paren
        } else {
            receiver
        };
        let outer = self.callee_loc.replace(loc);
        let out = self.member_call(receiver, false, &op, &args, loc);
        self.callee_loc = outer;
        out
    }

    /// The lambda of a fun interface's SAM constructor (`TextFieldDecorator { … }`, `KeyboardActionHandler({ … })`):
    /// a call of the interface's name (none of the file's or a local's) with a lambda its only argument.
    fn sam_lambda<'e>(&self, e: &'e Expr) -> Option<&'e Lambda> {
        let ExprKind::Call { callee, type_args, args, trailing_lambda } = &e.kind else { return None };
        let ExprKind::Name(n) = &callee.kind else { return None };
        if !type_args.is_empty() || self.is_local(&n.name) || self.file.function(&n.name).is_some() {
            return None;
        }
        fun_interface(&n.name)?;
        match (args.as_slice(), trailing_lambda) {
            ([], Some(l)) => Some(l),
            ([a], None) if a.name.is_none() && !a.spread => match &a.value.kind {
                ExprKind::Lambda(l) => Some(l),
                _ => None,
            },
            _ => None,
        }
    }

    /// `listOf<String>()`: the type arguments of what makes a collection or a state as the value's type (a Rust
    /// function taking `impl Trait` can't take them in place).
    fn typed_call(&mut self, out: Out, callee: &Expr, type_args: &[TypeArg], span: Span) -> Out {
        let name = match &callee.kind {
            ExprKind::Name(n) => n.name.as_str(),
            ExprKind::Member { name, .. } => name.name.as_str(),
            _ => "",
        };
        // ((stage 20) a method's own type argument, `Json.decodeFromString<User>(text)`: its turbofish types the call —
        // a function of that name elsewhere, kompoz-webview's `decodeFromString<T>(json)`, isn't it)
        if matches!(callee.kind, ExprKind::Member { .. })
            && crate::index::lookup(name)
                .iter()
                .any(|i| i.kind == crate::index::Kind::Method && i.has(crate::index::flags::TURBOFISH))
        {
            return out;
        }
        let args: Vec<TokenStream> = type_args
            .iter()
            .map(|a| match a {
                TypeArg::Type { ty, .. } => self.rust_type(ty, super::types::TypePos::Value),
                TypeArg::Star(_) => quote_spanned!(span=> _),
            })
            .collect();
        let kt = self.kt(span);
        let a0 = args.first().cloned().unwrap_or_else(|| quote_spanned!(span=> _));
        let a1 = args.get(1).cloned().unwrap_or_else(|| quote_spanned!(span=> _));
        let ty = match name {
            "listOf" | "emptyList" | "listOfNotNull" => quote_spanned!(span=> ::std::vec::Vec<#a0>),
            "setOf" | "emptySet" => quote_spanned!(span=> #kt::KtSet<#a0>),
            "mapOf" | "emptyMap" => quote_spanned!(span=> #kt::KtMap<#a0, #a1>),
            // ((stage 14 LISTS) the shared mutable ones)
            "mutableListOf" | "arrayListOf" => quote_spanned!(span=> #kt::MutableList<#a0>),
            // ((stage 20) Java's `ArrayList<String>()`, `ArrayList<String>(16)`, `ArrayList<String>(names)`)
            "ArrayList" if !self.user_class_hides_api(name) => quote_spanned!(span=> #kt::MutableList<#a0>),
            // (and `HashSet<String>(names)`, `LinkedHashMap<String, Int>(16, 0.75f)`)
            "HashSet" | "LinkedHashSet" if !self.user_class_hides_api(name) => {
                quote_spanned!(span=> #kt::MutableSet<#a0>)
            }
            "HashMap" | "LinkedHashMap" if !self.user_class_hides_api(name) => {
                quote_spanned!(span=> #kt::MutableMap<#a0, #a1>)
            }
            "mutableSetOf" | "hashSetOf" | "linkedSetOf" => quote_spanned!(span=> #kt::MutableSet<#a0>),
            "mutableMapOf" | "hashMapOf" | "linkedMapOf" => quote_spanned!(span=> #kt::MutableMap<#a0, #a1>),

            "mutableStateOf" => quote_spanned!(span=> MutableState<#a0>),
            "mutableStateListOf" => quote_spanned!(span=> SnapshotStateList<#a0>),
            // (WP8) An API function of one type parameter its result names (`rememberListDetailPaneScaffoldNavigator<Int>()`:
            // `Rc<dyn ThreePaneScaffoldNavigator<T>>`): the result typed with the argument — a named builder call
            // takes no turbofish.
            // (not a class or function of the file's own, which its generics type)
            _ if self.user_class(name).is_some() || self.file.function(name).is_some() || self.is_local(name) => {
                return out;
            }
            _ => match generic_result_of(name, args.len()) {
                Some(ret) => {
                    let typed = substitute_type_param(&ret, &a0.to_string());
                    match typed.parse::<TokenStream>() {
                        Ok(t) => self.api_paths(t, span),
                        Err(_) => return out,
                    }
                }
                None => return out,
            },
        };
        let ts = out.ts;
        Out { ts: quote_spanned!(span=> ::core::convert::identity::<#ty>(#ts)), ty: out.ty, kind: out.kind }
    }

    // ---- `name(…)` ---------------------------------------------------------------------------------------------

    fn name_call(&mut self, n: &Ident, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        let nspan = self.span(n.loc);
        let kt = self.kt(span);
        // A local holding a function. (A local of another type, an implicit receiver having a method of that name, is
        // Kotlin's member call: `shape(shape)` in a style, the parameter `shape` given to the scope's `shape`.)
        // ((stage 16 K6) a member, an extension of the file's or a kt shim's (`filter { … }` in an extension of
        // `List<Task>` taking a `filter: Filter`): what Kotlin calls when the local can't be)
        let member_named = |me: &Self| {
            me.receivers.iter().any(|r| {
                members_of(&r.ty, &n.name).any(|i| i.kind == Kind::Method)
                    || me.receiver_extension(&n.name, r).is_some()
                    || {
                        let ty = receiver_kotlin_ty(r);
                        ty != Ty::Unknown && !kt_members(&n.name, ty.kt_traits()).is_empty()
                    }
            })
        };
        let not_invocable = |me: &Self| {
            me.scopes
                .iter()
                .rev()
                .find_map(|s| s.get(&n.name))
                .is_some_and(|l| !matches!(l.ty, Ty::Fun(_) | Ty::Unknown) && !l.kept_closure)
        };
        // ((stage 20) the app's struct of Kotlin's properties: Kotlin's data class constructor, a struct literal)
        if !self.is_local(&n.name)
            && self.user_class(&n.name).is_none()
            && self.file.function(&n.name).is_none()
            && let Some(rec) = super::resolve::record_of(&n.name)
        {
            return self.record_value(rec, None, args, loc);
        }
        if self.is_local(&n.name) && !(not_invocable(self) && member_named(self)) {
            let l = self.local(&n.name).expect("a local");
            let i = ident(&l.rust, nspan);
            let f = if l.kind == LocalKind::Delegated {
                quote_spanned!(span=> (#kt::KtDelegate::get_value(&#i)))
            } else {
                quote!(#i)
            };
            // ((stage 16 S) movable content, `val card = remember { movableContentOf { … } }`: Kotlin's composable
            // lambda, `card()`, is composed here by its `call`; `movableContentOf { p -> … }`'s with its argument)
            if matches!(&l.ty, Ty::Named(t, _) if t == "MovableContent" || t == "MovableContentOf") {
                let vals: Vec<TokenStream> = args.iter().map(|a| self.loose_arg(a)).collect();
                let arg = match vals.len() {
                    0 => quote!(),
                    1 => vals[0].clone(),
                    _ => quote_spanned!(span=> (#(#vals),*)),
                };
                return Out::plain(quote_spanned!(span=> #f.call(#arg)), Ty::Unit);
            }
            let (receiver, ret, params, suspend) = match &l.ty {
                Ty::Fun(ft) => (ft.receiver.clone(), ft.ret.clone(), ft.params.clone(), ft.suspend),
                _ => (None, Ty::Unknown, Vec::new(), false),
            };
            // ((stage 14 WPB) a local function's call naming its arguments or leaving defaults out: its parameters'
            // values in order, the defaults written here)
            // ((stage 16) or with a vararg: the arguments it takes gathered in a `Vec`, a spread's elements in their
            // place)
            if let Some(ps) = self.control.local_fns.get(&l.rust).cloned()
                && (args.iter().any(|a| a.name.is_some()) || args.len() < ps.len() || ps.iter().any(|p| p.is_vararg()))
            {
                let mut given: Vec<Vec<&ArgRef>> = vec![Vec::new(); ps.len()];
                let mut next = 0;
                for a in args {
                    let at = match a.name {
                        Some(an) => ps.iter().position(|p| p.name.name == an.name),
                        None => {
                            while next < ps.len() && !given[next].is_empty() && !ps[next].is_vararg() {
                                next += 1;
                            }
                            (next < ps.len()).then_some(next)
                        }
                    };
                    match at {
                        Some(k) if a.spread && !ps[k].is_vararg() => {
                            self.error(a.loc, "a spread (`*xs`) is a `vararg` parameter's argument")
                        }
                        Some(k) if !given[k].is_empty() && !ps[k].is_vararg() => {
                            self.error(a.loc, format!("`{}` is given twice", ps[k].name.name))
                        }
                        Some(k) => given[k].push(a),
                        None => self.error(a.loc, format!("`{}` takes no argument like this", n.name)),
                    }
                }
                let mut vals = Vec::new();
                for (k, p) in ps.iter().enumerate() {
                    if p.is_vararg() {
                        let v = self.fresh("va", span);
                        let mut steps = Vec::new();
                        for a in &given[k] {
                            match a.value {
                                ArgValue::Expr(e) if a.spread => {
                                    let xs = self.value(e);
                                    steps.push(quote_spanned!(span=> ::core::iter::Extend::extend(&mut #v, #kt::KtIterable::kt_iter(&#xs));));
                                }
                                // (a `String` element takes a `String`: a literal made one)
                                ArgValue::Expr(e) if p.ty.as_ref().is_some_and(|t| self.ty_of(t) == Ty::String) => {
                                    let x = self.value_want(e, Want { str_ok: false, ..Want::default() });
                                    steps.push(quote_spanned!(span=> #v.push(#x);));
                                }
                                _ => {
                                    let x = self.with_label(&n.name, |me| me.loose_arg(a));
                                    steps.push(quote_spanned!(span=> #v.push(#x);));
                                }
                            }
                        }
                        vals.push(quote_spanned!(span=> { let mut #v = ::std::vec::Vec::new(); #(#steps)* #v }));
                        continue;
                    }
                    match (given[k].first().copied(), &p.default) {
                        // (a `String` parameter takes a `String`: a literal made one)
                        (Some(ArgRef { value: ArgValue::Expr(e), .. }), _) if params.get(k) == Some(&Ty::String) => {
                            vals.push(self.value_want(e, Want { str_ok: false, ..Want::default() }))
                        }
                        (Some(a), _) => {
                            let to = params.get(k).cloned();
                            vals.push(self.with_label(&n.name, |me| me.int_arg(a, to.as_ref())))
                        }
                        (None, Some(d)) => vals.push(self.value(d)),
                        (None, None) => self.error(loc, format!("`{}` needs `{}`", n.name, p.name.name)),
                    }
                }
                let call = quote_spanned!(span=> #f(#(#vals),*));
                if suspend {
                    let a = self.awaited(Some(&n.name), loc);
                    return Out::plain(quote_spanned!(span=> #call #a), ret);
                }
                return Out::plain(call, ret);
            }
            let mut vals = Vec::new();
            // ((stage 20) its receiver given as its first argument, `f(c)` for `f: C.() -> R`: lent as the closure takes
            // it, `&mut` — `&` for a style scope —, of a copy of the value, Kotlin's reference to the object)
            let mut args = args;
            if let Some(r) = &receiver
                && args.len() == params.len() + 1
                && let Some(ArgRef { value: ArgValue::Expr(first), name: None, .. }) = args.first()
            {
                let v = self.value(first);
                vals.push(if self.lent_scope_name(r) {
                    quote_spanned!(span=> &#v)
                } else {
                    quote_spanned!(span=> &mut #v)
                });
                args = &args[1..];
            } else if let Some(r) = receiver {
                // (its receiver: the implicit one of that type, or the innermost)
                let label = self.receivers.iter().rev().find(|x| x.ty == r).and_then(|x| x.labels.first().cloned());
                if let Some(x) = self.receiver(label.as_deref()) {
                    let xi = crate::codegen::names::ident(&x.rust, span);
                    vals.push(quote!(#xi));
                }
            }
            // (a `String` parameter takes a `String`: a literal made one; a number parameter Kotlin's number)
            for (k, a) in args.iter().enumerate() {
                vals.push(match (a.value, params.get(k)) {
                    // ((stage 14 WPD) another text, a `CharSequence` parameter given an AnnotatedString (or a value of a
                    // type not told): its `String`)
                    (ArgValue::Expr(e), Some(Ty::String)) if !a.value.is_lambda() && other_text(&self.peek_ty(e)) => {
                        let v = self.value(e);
                        quote_spanned!(span=> ::core::convert::Into::<::std::string::String>::into(#v))
                    }
                    (ArgValue::Expr(e), Some(Ty::String)) if !a.value.is_lambda() => self.value_want(
                        e,
                        Want {
                            str_ok: false,
                            any: None,
                            some: false,
                            shared: None,
                            result: false,
                            to: None,
                            to_ty: None,
                        },
                    ),
                    (ArgValue::Expr(e), Some(to)) if to.is_number() && !a.value.is_lambda() => {
                        let from = self.peek_ty(e);
                        let o = self.expr(e);
                        let literal = o.kind == OutKind::IntLit;
                        let v = self.finish(o, Want::default(), e.loc);
                        self.kotlin_number(v, &from, to, literal, span)
                    }
                    // (an interface's value — `navigateTo: (NavKey) -> Unit` given `Dashboard()` —: the shared trait
                    // object Rust holds it as)
                    (ArgValue::Expr(_), Some(Ty::Named(t, targs))) if targs.is_empty() && trait_object(t).is_some() => {
                        let ptr = trait_object(t).expect("a trait");
                        let v = self.loose_arg(a);
                        self.shared_value(v, a, Some(&format!("{ptr}<dyn {t}>")), span)
                    }
                    // ((stage 20) a lambda given to a parameter of a function type — `label("ad") { "-$it" }` of a
                    // `(String, (Int) -> String) -> Unit` —: its parameters typed as the function type's, kept (a
                    // closure's parameter holds it), shared: a closure's parameter of a function type is an `Rc<dyn Fn…>`)
                    (_, Some(Ty::Fun(ft))) if a.value.is_lambda() && ft.receiver.is_none() => {
                        let info = LInfo {
                            kind: index::LambdaKind::Fn,
                            inputs: ft.params.iter().map(|p| self.rust_of_ty(p, span).to_string()).collect(),
                            output: if ft.ret == Ty::Unit {
                                "()".to_string()
                            } else {
                                self.rust_of_ty(&ft.ret, span).to_string()
                            },
                            receiver: None,
                            receiver_value: None,
                            suspend: ft.suspend,
                            boxed: false,
                            stored: true,
                            measure_policy: false,
                            typed: true,
                            twin: false,
                            file_inline: false,
                            snapshot_block: false,
                            crossinline: None,
                        };
                        let l = a.value.lambda().expect("a lambda");
                        let label = n.name.clone();
                        let closure = self.lambda_for(l, Some(&info), Some(&label), false);
                        quote_spanned!(span=> ::std::rc::Rc::new(#closure))
                    }
                    // (its lambda labeled with its name: `return@f`)
                    _ => self.with_label(&n.name, |me| me.loose_arg(a)),
                });
            }
            // (a value of a suspending function type: its call suspends)
            if suspend {
                if !self.in_async {
                    self.error(
                        loc,
                        format!(
                            "`{}` suspends: call it from a coroutine (`LaunchedEffect`, `launch`, a `suspend fun`)",
                            n.name
                        ),
                    );
                }
                let a = self.awaited(Some(&n.name), loc);
                return Out::plain(quote_spanned!(span=> #f(#(#vals),*) #a), ret);
            }
            return Out::plain(quote_spanned!(span=> #f(#(#vals),*)), ret);
        }
        // Special forms.
        if let Some(out) = self.special_call(n, args, loc) {
            return out;
        }
        // (stage 14 WPA) A user's fun interface's SAM constructor: `Check { it.isNotEmpty() }`.
        if let [a] = args
            && a.name.is_none()
            && let Some(l) = a.value.lambda()
            && let Some(out) = self.user_sam(n, l, loc)
        {
            return out;
        }
        // (stage 14 WPB) A standard exception class's constructor.
        if crate::codegen::exceptions::standard_exception(&n.name)
            && args.iter().all(|a| matches!(a.value, ArgValue::Expr(_)) && !a.spread)
        {
            let given: Vec<Arg> = args
                .iter()
                .filter_map(|a| match a.value {
                    ArgValue::Expr(e) => {
                        Some(Arg { name: a.name.cloned(), spread: false, value: e.clone(), loc: a.loc })
                    }
                    _ => None,
                })
                .collect();
            if let Some(out) = self.exception_constructor(n, &given, loc) {
                return out;
            }
        }
        // A member of an implicit receiver (`drawCircle(…)` in a DrawScope lambda), or an extension function of the
        // file for it (`framed()` in another extension of `Modifier`).
        let found = self.receivers.iter().rev().find_map(|r| {
            let items: Vec<&'static crate::index::Item> =
                nearest_methods(members_of(&r.ty, &n.name).filter(|i| i.kind == Kind::Method).collect());
            if !items.is_empty() {
                return Some((r.clone(), Some(items), None));
            }
            self.receiver_extension(&n.name, r).map(|f| (r.clone(), None, Some(f.callee())))
        });
        // A kt shim's member of an implicit receiver (`uppercase()` in an extension of `String`).
        if found.is_none()
            && let Some((r, items)) = self.receivers.iter().rev().find_map(|r| {
                let ty = receiver_kotlin_ty(r);
                let items = kt_members(&n.name, ty.kt_traits());
                (!items.is_empty() && ty != Ty::Unknown).then(|| (r.clone(), items))
            })
        {
            let r = self.use_receiver(&r);
            let ri = crate::codegen::names::ident(&r.rust, span);
            let ty = receiver_kotlin_ty(&r);
            let recv = Out { ts: quote!(#ri), ty, kind: if r.owned() { OutKind::Local } else { OutKind::Plain } };
            let _ = items;
            return self.method_on(recv, None, n, args, loc);
        }
        if let Some((r, items, file)) = found {
            // (Kotlin's member extension of it whose extension receiver is another implicit receiver: Painter's
            // `DrawScope.draw(size)` in `with(painter) { … }` inside a DrawScope lambda; where no member fits the
            // arguments as they are)
            if let Some(items) = &items
                && self.choose_among(items, args, true).is_none()
                && let Some((x, rest)) = self.implicit_extension(&r, items, args)
            {
                let r = self.use_receiver(&r);
                let ri = crate::codegen::names::ident(&r.rust, span);
                let first = self.extension_receiver_arg(&x, &rest.params[0].ty, span);
                let rest = Callee { params: rest.params[1..].to_vec(), ..rest };
                return self.emit(&rest, Target::MethodFirst(quote!(#ri), first), args, loc, &n.name);
            }
            let r = self.use_receiver(&r);
            let ri = crate::codegen::names::ident(&r.rust, span);
            let recv_ts = if r.owned() { quote_spanned!(span=> #ri.clone()) } else { quote!(#ri) };
            let callee = match (items, file) {
                (Some(items), _) => self.choose(&items, args, loc),
                (None, Some(f)) => Some(f),
                _ => None,
            };
            if let Some(c) = callee {
                // ((stage 17 K11) one of a Rust name another member of the receiver's has: through its own type)
                if c.item.is_some_and(|i| i.receiver == Receiver::Ref)
                    && let Some(t) = c.item.and_then(|i| self.shadowed_owner(&r.ty, i))
                {
                    let t = ident(&t, span);
                    let recv = self.ufcs_receiver(quote!(#ri), &r.value, r.by_ref || r.by_mut, span);
                    return self.emit(&c, Target::Ufcs(quote!(#t), recv), args, loc, &n.name);
                }
                let recv = match c.item.map(|i| i.receiver) {
                    Some(Receiver::Value) | None => recv_ts,
                    _ => quote!(#ri),
                };
                return self.emit(&c, Target::Method(recv), args, loc, &n.name);
            }
        }
        // The file's own function (one of its overloads, as Kotlin chooses); ((stage 14 WPD) of a name that is a
        // class's too, the class's constructor where the arguments are for none of them)
        let class_ctor = self.class_beside_fn(&n.name) && {
            let named: Vec<&str> = args.iter().filter_map(|a| a.name.map(|x| x.name.as_str())).collect();
            let positional: Vec<Option<&Expr>> = args
                .iter()
                .filter(|a| a.name.is_none())
                .map(|a| match a.value {
                    ArgValue::Expr(e) if !a.spread => Some(e),
                    _ => None,
                })
                .collect();
            !self.fits_file_fn(&n.name, &named, &positional, args.len())
        };
        if self.file.function(&n.name).is_some() && !class_ctor {
            let candidates: Vec<FileFn> =
                self.file.functions[&n.name].iter().filter(|f| f.receiver.is_none()).cloned().collect();
            let c = match self.choose_file_fn(&candidates, args) {
                Some(f) => f.callee(),
                None if candidates.len() > 1 => {
                    self.error(loc, format!("no `{}` takes {} argument(s) like these", n.name, args.len()));
                    return Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown);
                }
                None => candidates[0].callee(),
            };
            let path = ident(&c.rust, nspan);
            return self.emit(&c, Target::Path(quote!(#path), c.rust.clone()), args, loc, &n.name);
        }
        // An extension of the layout scope it is in (`RowScope.AnimatedVisibility(…)` in a Row's content): Kotlin's
        // implicit receiver the Rust content closure doesn't take.
        if let Some(scope) = self.layout_scopes.last() {
            let items: Vec<&'static crate::index::Item> = free_functions(&format!("{scope}.{}", n.name)).collect();
            if !items.is_empty()
                && let Some(c) = self.choose(&items, args, loc)
            {
                let name = match c.item {
                    Some(item) => self.item_path(item, nspan),
                    None => {
                        let i = ident(&c.rust, nspan);
                        quote!(#i)
                    }
                };
                return self.emit(&c, Target::Path(name, c.rust.clone()), args, loc, &n.name);
            }
        }
        // The index's functions (and overloaded constructors: `Color(…)`); a fun interface's SAM constructor before its
        // other functions of that name, which take no lambda (`Style { … }` beside `Style(style1, style2)`).
        let sam =
            matches!(args, [a] if a.name.is_none() && a.value.lambda().is_some()) && fun_interface(&n.name).is_some();
        // ((stage 20) of a name several crates have, the one's the file's name means: its import's, else the
        // prelude's)
        let mut items: Vec<&'static crate::index::Item> = self.in_scope(&n.name, free_functions(&n.name).collect());
        // ((stage 16) a nested class's constructor by its own name only where Kotlin sees that name: `Stroke(…)`
        // outside `RatingStyle` is the API's, not `RatingStyle.Stroke`'s; ((stage 20) and where Kotlin's name means the
        // user's class, the API's of that name hidden: `Slot(2.5)` in the class nesting `Slot`, not kompoz-runtime's
        // `linked::Slot`)
        let own_class = self.user_class_hides_api(&n.name);
        items.retain(|i| {
            if !i.krate.is_empty() {
                return !own_class;
            }
            self.classes
                .classes
                .get(i.rust)
                .is_none_or(|c| !c.kotlin.contains('.') || c.kotlin == n.name || self.nested_seen(c))
        });
        if !items.is_empty() && !sam && items.iter().any(|i| i.has(crate::index::flags::OVERLOADED)) {
            return self.overloaded(&n.name, items[0], args, loc);
        }
        // (Kotlin's constructors of a type: its associated functions of that Kotlin name — `PaddingValues(all)` is
        // `PaddingValues::all`, `PaddingValues(horizontal = 8.dp)` is `PaddingValues::hv`, `MutableInteractionSource()`
        // is `MutableInteractionSource::new` —, with the functions named after it, or alone where the arguments fit
        // one, else as written)
        let functions = !items.is_empty();
        if !sam {
            items.extend(constructor_overloads(&n.name).filter(|i| !own_class || i.krate.is_empty()));
        }
        let chosen = if functions { None } else { self.choose_quiet(&items, args) };
        if !items.is_empty() && !sam && (functions || chosen.is_some()) {
            let c = match chosen {
                Some(c) => Some(c),
                None => self.choose(&items, args, loc),
            };
            if let Some(c) = c {
                let item = c.item.expect("an index item");
                let name = ident(&c.rust, nspan);
                let path = if item.krate == "kompoz_runtime" && item.module.starts_with("kt") {
                    // ((stage 14 WPD) a kt type's constructor: `kt::SimpleDateFormat::with_locale`)
                    if item.owner.is_empty() {
                        quote_spanned!(span=> #kt::#name)
                    } else {
                        let owner = ident(item.owner, nspan);
                        quote_spanned!(span=> #kt::#owner::#name)
                    }
                } else if !item.owner.is_empty() {
                    // ((stage 20) a type the prelude doesn't bring into scope by its path)
                    let owner = self.crate_qualified(item.owner, item.krate, nspan).unwrap_or_else(|| {
                        let o = ident(item.owner, nspan);
                        quote!(#o)
                    });
                    quote_spanned!(span=> #owner::#name)
                } else {
                    // ((stage 20) a function the prelude doesn't bring into scope by its path)
                    self.item_path(item, nspan)
                };
                return self.emit(&c, Target::Path(path, c.rust.clone()), args, loc, &n.name);
            }
            return Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown);
        }
        // A fun interface's SAM constructor (`TextFieldDecorator { innerTextField -> … }`) as a value: its lambda made
        // the trait's object as the API holds it (`Rc<dyn TextFieldDecorator>`: Kotlin's value of the interface).
        if let Some(fi) = fun_interface(&n.name)
            && let [a] = args
            && a.name.is_none()
            && let Some(l) = a.value.lambda()
        {
            let mut info = Callee::from_item(fi).params.remove(0).lambda.expect("a fun interface's lambda");
            // (kept, as a trait object is: capturing clones; its parameters typed for Rust to find the blanket impl)
            (info.stored, info.typed) = (true, true);
            let closure = self.lambda_for(l, Some(&info), Some(&n.name), false);
            let t = ident(&n.name, nspan);
            let ptr = if trait_object(&n.name) == Some("Arc") { "Arc" } else { "Rc" };
            let (ty, made) = if ptr == "Arc" {
                (
                    quote_spanned!(span=> ::std::sync::Arc<dyn #t>),
                    quote_spanned!(span=> ::std::sync::Arc::new(#closure)),
                )
            } else {
                (quote_spanned!(span=> ::std::rc::Rc<dyn #t>), quote_spanned!(span=> ::std::rc::Rc::new(#closure)))
            };
            let f = self.fresh("f", span);
            return Out::plain(
                quote_spanned!(span=> { let #f: #ty = #made; #f }),
                Ty::from_rust(&format!("{ptr}<dyn {}>", n.name)),
            );
        }
        // A type's constructor or a function the index doesn't know (Rust's own, another file's): as written, its
        // arguments as given — a string literal to a PascalCase one (a composable of another file, a constructor) as
        // Kotlin's `String`, which its parameters take (`impl Into<String>`, a defaulted one's `String`).
        let pascal = is_pascal(&n.name);
        let rust = if pascal { n.name.clone() } else { snake(&n.name) };
        let name = self.name_ident(&rust, n.loc);
        let mut vals = Vec::new();
        for a in args {
            let v = match a.value {
                ArgValue::Expr(e) if pascal && !a.value.is_lambda() => self.value_want(
                    e,
                    Want { str_ok: false, any: None, some: false, shared: None, result: false, to: None, to_ty: None },
                ),
                _ => self.with_label(&n.name, |me| me.loose_arg(a)),
            };
            vals.push(match a.name {
                Some(an) => {
                    let ai = ident(&snake(&an.name), self.span(an.loc));
                    quote_spanned!(span=> #ai = #v)
                }
                None => v,
            });
        }
        let ty = if is_pascal(&n.name) { Ty::named(&n.name) } else { Ty::Unknown };
        Out::plain(quote_spanned!(span=> #name(#(#vals),*)), ty)
    }

    /// Calls that are written otherwise than the index says: `remember(k) { … }` (keyed), `x.toString()`.
    fn special_call(&mut self, n: &Ident, args: &[ArgRef], loc: Loc) -> Option<Out> {
        let span = self.span(loc);
        if n.name == "rememberUpdatedState" {
            return Some(self.remember_updated_state(n, args, loc));
        }
        if n.name == "mutableStateOf" && !self.is_local(&n.name) && self.file.function(&n.name).is_none() {
            return Some(self.mutable_state_of(n, args, loc));
        }
        if n.name == "retain" && !self.is_local(&n.name) && self.file.function(&n.name).is_none() {
            return self.retain_observer(n, args, loc);
        }
        let keyed = match n.name.as_str() {
            "remember" => "rememberKeyed",
            "rememberSaveable" => "rememberSaveableKeyed",
            _ => return None,
        };
        let keys: Vec<&ArgRef> = args.iter().filter(|a| !a.value.is_lambda() && a.name.is_none()).collect();
        if keys.is_empty() {
            return None;
        }
        let items: Vec<&'static crate::index::Item> = free_functions(keyed).collect();
        let item = *items.first()?;
        let c = Callee::from_item(item);
        let name = ident(item.rust, self.span(n.loc));
        let keys_ts = self.keys_tuple(&keys, span);
        let lambda = args.iter().find(|a| a.value.is_lambda());
        let init = match lambda {
            Some(a) => self.arg_value(a, Some(&c.params[1]), false),
            None => {
                self.error(loc, format!("`{}` takes its value as a lambda", n.name));
                quote!()
            }
        };
        let ret = lambda.and_then(|a| a.value.lambda()).map(|l| self.peek_block(&l.body)).unwrap_or(Ty::Unknown);
        let ts = self.identified(quote_spanned!(span=> #name(#keys_ts, #init)), loc, true);
        Some(Out::plain(ts, ret))
    }

    /// (stage 20) `retain { … }` (and `retain(keys) { … }`) of a value that is a `RetainObserver` (a class of the
    /// text implementing it, or an API type that does): the runtime's `retain_observer` (`retain_observer_keyed`),
    /// which tells it of its retention as Compose's `retain` does; the value given back the retained one's clone (a
    /// class's object: the same object). None for another value: the index's `retain`.
    fn retain_observer(&mut self, n: &Ident, args: &[ArgRef], loc: Loc) -> Option<Out> {
        let span = self.span(loc);
        let lambda = args.iter().find(|a| a.value.is_lambda())?;
        let ret = self.peek_block(&lambda.value.lambda()?.body);
        let observer = match &ret {
            Ty::Named(t, _) => match self.user_class(t).map(|c| c.rust.clone()) {
                Some(rust) => self.decl_of(&rust).is_some_and(|d| {
                    self.ancestors(&d)
                        .iter()
                        .any(|a| matches!(&a.kind, super::hierarchy::SuperKind::Api(r) if r == "RetainObserver"))
                }),
                None => crate::index::api_subtype(t, "RetainObserver"),
            },
            _ => false,
        };
        if !observer {
            return None;
        }
        let keys: Vec<&ArgRef> = args.iter().filter(|a| !a.value.is_lambda() && a.name.is_none()).collect();
        let kotlin = if keys.is_empty() { "retainObserver" } else { "retainObserverKeyed" };
        let item = *free_functions(kotlin).collect::<Vec<_>>().first()?;
        let c = Callee::from_item(item);
        let name = ident(item.rust, self.span(n.loc));
        let init = self.arg_value(lambda, c.params.last(), false);
        let call = if keys.is_empty() {
            quote_spanned!(span=> #name(#init))
        } else {
            let keys_ts = self.keys_tuple(&keys, span);
            quote_spanned!(span=> #name(#keys_ts, #init))
        };
        let ts = self.identified(quote_spanned!(span=> ::core::clone::Clone::clone(&*#call)), loc, true);
        Some(Out::plain(ts, ret))
    }

    /// `rememberUpdatedState(newValue)`: the runtime's `remember_updated_state!` (a macro: Kotlin's `==` of the
    /// value — its type's `==`, an `Rc`'s instance, or never — read where the type is known), a `State<T>`.
    fn remember_updated_state(&mut self, n: &Ident, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        let value = args.iter().find(|a| a.name.is_none_or(|an| an.name == "newValue"));
        let Some(value) = value.filter(|_| args.len() == 1) else {
            self.error(loc, format!("`{}` takes one value (`newValue`)", n.name));
            return Out::plain(quote!(), Ty::Unknown);
        };
        let ty = match value.value {
            ArgValue::Expr(e) => self.peek_ty(e),
            _ => Ty::Unknown,
        };
        let v = self.loose_arg(value);
        let rt = self.rt().clone();
        let ts = self.identified(quote_spanned!(span=> #rt::remember_updated_state!(#v)), loc, true);
        Out::plain(ts, Ty::Named("State".into(), vec![ty]))
    }

    /// `mutableStateOf(value)` / `mutableStateOf(value, policy)`: the runtime's `mutable_state_of!` (Compose's state of
    /// any value: a thread-safe one of a `Send + Sync` value, else one confined to the composition's thread), the
    /// value written as of the type it is to have when that is known ([`Gen::state_value`]), as the macro reads it.
    fn mutable_state_of(&mut self, n: &Ident, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        let hint = self.state_value.take();
        let value = args.iter().find(|a| a.name.is_none_or(|an| an.name == "value"));
        let policy = args
            .iter()
            .find(|a| a.name.is_some_and(|an| an.name == "policy"))
            .or_else(|| args.iter().filter(|a| a.name.is_none()).nth(1));
        let Some(value) = value.filter(|_| (1..=2).contains(&args.len())) else {
            self.error(loc, format!("`{}` takes a value (`value`) and maybe a policy (`policy`)", n.name));
            return Out::plain(quote!(), Ty::Unknown);
        };
        let peeked = match value.value {
            ArgValue::Expr(e) => self.peek_ty(e),
            _ => Ty::Unknown,
        };
        // (written as for a generic `value: T`: a string literal an owned `String`, as the function took it)
        let param = PInfo {
            kotlin: "value".into(),
            rust: "value".into(),
            ty: "T".into(),
            default: PDefault::None,
            vararg: false,
            lambda: None,
            option: OptionForm::No,
        };
        let v = self.arg_value(value, Some(&param), false);
        let (v, ty) = match hint {
            Some((rust, ty)) => {
                // (a case of a sealed class, a class's value of an interface: the state's type's, stage 14 WPA)
                let v = self.coerce(v, &peeked, &ty, span);
                (quote_spanned!(span=> ::core::convert::identity::<#rust>(#v)), ty)
            }
            None => (v, peeked),
        };
        let rt = self.rt().clone();
        let ts = match policy {
            Some(p) => {
                let p = self.loose_arg(p);
                quote_spanned!(span=> #rt::mutable_state_of!(#v, #p))
            }
            None => quote_spanned!(span=> #rt::mutable_state_of!(#v)),
        };
        Out::plain(ts, Ty::Named("MutableState".into(), vec![ty]))
    }

    /// Keys given as several arguments: one tuple (`LaunchedEffect(a, b)` → `(a, b)`), `Unit` → `()`.
    fn keys_tuple(&mut self, keys: &[&ArgRef], span: Span) -> TokenStream {
        let vals: Vec<TokenStream> = keys.iter().map(|a| self.loose_arg(a)).collect();
        if vals.len() == 1 { vals.into_iter().next().unwrap() } else { quote_spanned!(span=> (#(#vals,)*)) }
    }

    /// `Color(…)`: Kotlin's overloads of a constructor taken as one argument, or as a tuple of several.
    fn overloaded(&mut self, kotlin: &str, f: &'static crate::index::Item, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        let given: Vec<(Option<&str>, Ty)> = args
            .iter()
            .map(|a| {
                let ty = match a.value {
                    ArgValue::Expr(e) => self.peek_ty(e),
                    _ => Ty::Unknown,
                };
                (a.name.map(|n| n.name.as_str()), ty)
            })
            .collect();
        let chosen = super::expr::choose_overload(kotlin, f, &given);
        let ret = super::expr::overload_ret(f, chosen, &given);
        let Some(o) = chosen else {
            self.error(loc, format!("no `{kotlin}` takes these arguments"));
            return Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown);
        };
        let mut vals: Vec<Option<TokenStream>> = vec![None; o.params.len()];
        for (k, a) in args.iter().enumerate() {
            let at = match a.name {
                Some(n) => o.params.iter().position(|p| p.answers_to(&n.name)).unwrap_or(k),
                None => k,
            };
            let p = &o.params[at];
            let v = match a.value {
                ArgValue::Expr(e) if Ty::from_rust(p.ty).is_float() && int_literal(e).is_some() => {
                    let neg = matches!(e.kind, ExprKind::Prefix { op: PrefixOp::Minus, .. });
                    let n = self.number(int_literal(e).unwrap(), e.loc, true).ts;
                    if neg { quote_spanned!(span=> -#n) } else { n }
                }
                _ => self.loose_arg(a),
            };
            // ((stage 20) an integer of another integer type than the overload's parameter — `TextRange(start, end)`
            // of `usize`s, its `Int`s —: converted as `int_convert` does)
            let v = match a.value {
                ArgValue::Expr(e) if !matches!(&e.kind, ExprKind::Number(n) if n.kind == NumberKind::Int) => {
                    let from = self.peek_ty(e);
                    match self.int_convert(v.clone(), &from, &Ty::from_rust(p.ty), span) {
                        Some(c) => c,
                        None => v,
                    }
                }
                _ => v,
            };
            let v = if p.ty.starts_with('&') { quote_spanned!(span=> &#v) } else { v };
            vals[at] = Some(v);
        }
        let vals: Vec<TokenStream> =
            vals.into_iter().map(|v| v.unwrap_or_else(|| quote_spanned!(span=> ::core::unreachable!()))).collect();
        // ((stage 20) a kt shim's by its path, as its other functions are: Java's `ArrayList(…)`, `kt::ArrayList`)
        let name = if f.krate == "kompoz_runtime" && f.module.starts_with("kt") {
            let kt = self.kt(span);
            let i = ident(f.rust, span);
            quote_spanned!(span=> #kt::#i)
        } else {
            self.item_path(f, span)
        };
        let arg = if vals.len() == 1 { vals[0].clone() } else { quote_spanned!(span=> (#(#vals),*)) };
        Out::plain(quote_spanned!(span=> #name(#arg)), ret)
    }

    // ---- `recv.name(…)` ----------------------------------------------------------------------------------------

    fn member_call(&mut self, receiver: &Expr, safe: bool, name: &Ident, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        let nspan = self.span(name.loc);
        let kt = self.kt(span);
        // ((stage 20) a local of a receiver function type called on a value, `c.f()` for `f: C.() -> R`: Kotlin's
        // `f(c)`, the value its receiver)
        if !safe
            && self.is_local(&name.name)
            && self.qualifier(receiver).is_none()
            && self
                .scopes
                .iter()
                .rev()
                .find_map(|s| s.get(&name.name))
                .is_some_and(|l| matches!(&l.ty, Ty::Fun(f) if f.receiver.is_some()))
        {
            let recv = ArgRef { name: None, spread: false, value: ArgValue::Expr(receiver), loc: receiver.loc };
            let all: Vec<ArgRef> = std::iter::once(recv).chain(args.iter().cloned()).collect();
            return self.name_call(name, &all, loc);
        }
        // (a nested class's constructor: `Catalog.Entry(…)`, the constructor of Kotlin's qualified name — an object's
        // too, before its members: `NavBackStackSerializerSamples.Home("abc")`)
        let whole = Expr {
            kind: ExprKind::Member { receiver: Box::new(receiver.clone()), safe, name: name.clone() },
            loc: name.loc,
        };
        if !safe
            && let Some(c) = self.user_type_expr(&whole)
            && matches!(c.shape, super::class::Shape::Data | super::class::Shape::Plain)
        {
            let n = Ident { name: c.kotlin.clone(), backticked: false, loc: name.loc };
            return self.name_call(&n, args, loc);
        }
        // (a user's object's or companion's member: a method of the object's value)
        if !safe && let Some((v, rust)) = self.user_object_value(receiver, &name.name, self.span(receiver.loc)) {
            return self.method_on(Out::plain(v, Ty::named(&rust)), Some(receiver), name, args, loc);
        }
        // ((stage 18 E) a nested fun interface's SAM constructor: `ColumnCartesianLayer.StackKeyProvider { … }`)
        if !safe
            && let [a] = args
            && a.value.is_lambda()
            && is_pascal(&name.name)
            && let Some(t) = self.qualifier(&whole).filter(|t| fun_interface(t).is_some())
        {
            return self.name_call(&Ident { name: t, backticked: false, loc: name.loc }, args, loc);
        }
        // `Type.f(…)`, `Object.f(…)`, `Modifier.padding(…)`.
        if let Some(q) = self.qualifier(receiver) {
            let qi = self.name_ident(&q, receiver.loc);
            let qspan = self.span(receiver.loc);
            // (a Kotlin object whose members are methods of a unit struct of its name: `PagerDefaults.flingBehavior(…)`
            // is `PagerDefaults.fling_behavior(…)`, the struct its own value)
            let object_member = lookup(&name.name).iter().any(|i| i.kind == Kind::Method && i.owner == q);
            if is_value_object(&q) || object_member {
                let recv = Out::plain(quote_spanned!(qspan=> #qi), Ty::named(&q));
                return self.method_on(recv, Some(receiver), name, args, loc);
            }
            // (an interface's companion function, the trait object's own: `TextAutoSize.StepBased(…)` is
            // `<dyn TextAutoSize>::step_based(…)`)
            let (items, companion) = associated_functions(&q, &name.name);
            // ((stage 17 K8) a type of another crate than the one its name means here: by its path)
            let qi: TokenStream = match items.first() {
                Some(i) if items.iter().all(|j| j.krate == i.krate) => {
                    self.crate_qualified(&q, i.krate, qspan).unwrap_or_else(|| quote!(#qi))
                }
                _ => quote!(#qi),
            };
            let owner = if companion { quote_spanned!(qspan=> <dyn #qi>) } else { quote_spanned!(qspan=> #qi) };
            // ((stage 14 WPD) a free function Kotlin names qualified, a companion's of an interface of associated
            // types: `DeepLinkMatcher.mimeTypeFilter(…)`, `mime_type_filter(…)`)
            // ((stage 18 E) a nested type's by its Kotlin name, before the type's own: `LineCartesianLayer.LineFill.
            // single(…)`, `single_line_fill(…)`; `BaseAxis.Size.Auto(max = …)`, not the enum's entry)
            let (free, nested) = qualified_functions(&q, &name.name);
            let made = nested_constructors(&q, &name.name);
            if items.is_empty()
                && let Some(c) = (!made.is_empty()).then(|| self.choose(&made, args, loc)).flatten()
            {
                let t = ident(c.item.expect("an index item").owner, nspan);
                let m = ident(&c.rust, nspan);
                return self.emit(
                    &c,
                    Target::Path(quote_spanned!(span=> #t::#m), c.rust.clone()),
                    args,
                    loc,
                    &name.name,
                );
            }
            if (items.is_empty() || nested)
                && let Some(c) = (!free.is_empty()).then(|| self.choose(&free, args, loc)).flatten()
            {
                // ((stage 20) by its path where the prelude doesn't bring it into scope:
                // `AnimatedImageVector.animatedVectorResource(…)`, `::kompoz::animation_graphics::res::…`)
                let m = match c.item {
                    Some(i) => self.item_path(i, nspan),
                    None => {
                        let m = ident(&c.rust, nspan);
                        quote!(#m)
                    }
                };
                return self.emit(&c, Target::Path(quote_spanned!(span=> #m), c.rust.clone()), args, loc, &name.name);
            }
            if let Some(c) = (!items.is_empty()).then(|| self.choose(&items, args, loc)).flatten() {
                let m = ident(&c.rust, nspan);
                return self.emit(
                    &c,
                    Target::Path(quote_spanned!(span=> #owner::#m), c.rust.clone()),
                    args,
                    loc,
                    &name.name,
                );
            }
            // ((updater) an API enum's variant holding values, `Frame.Text("hi")`: made by the enum's path, its values
            // given as a call's arguments are)
            let rust_q = crate::index::rust_type(&q).unwrap_or(&q).to_string();
            let variants: Vec<&'static crate::index::Item> = lookup(&name.name)
                .iter()
                .filter(|i| i.kind == Kind::Variant && i.owner == rust_q && !i.params.is_empty())
                .collect();
            if items.is_empty()
                && let Some(c) = (!variants.is_empty()).then(|| self.choose_quiet(&variants, args)).flatten()
                && let Some(item) = c.item
            {
                let e = self.variant_owner(item, qspan);
                let m = ident(item.rust, nspan);
                return self.emit(
                    &c,
                    Target::Path(quote_spanned!(span=> #e::#m), c.rust.clone()),
                    args,
                    loc,
                    &name.name,
                );
            }
            let m = self.name_ident(&snake(&name.name), name.loc);
            let vals: Vec<TokenStream> =
                args.iter().map(|a| self.with_label(&name.name, |me| me.loose_arg(a))).collect();
            return Out::plain(quote_spanned!(span=> #qi::#m(#(#vals),*)), Ty::Unknown);
        }
        // ((stage 17 K7) `n.plus(1)`, `x.times(2f)`, `n.unaryMinus()` of a number: Kotlin's operator functions of
        // its type, the operators — promoted as theirs are)
        if !safe
            && self.peek_ty(receiver).is_number()
            && self.file.extension(&name.name, None).is_none()
            && let Some(op) = number_operator_of(receiver, name, args)
        {
            return self.expr(&op);
        }
        let recv = self.expr(receiver);
        let recv = int_receiver(receiver, recv, span);
        // (WP8) A receiver whose expression gives no type, typed as inference reads it (`listOf(4, 5).forEachIndexed
        // { i, x -> … }`: a list's, not another type's method of that name)
        let recv = if recv.ty == Ty::Unknown { Out { ty: self.peek_ty(receiver), ..recv } } else { recv };
        if safe {
            let it = self.fresh("it", span);
            let inner_ty = recv.ty.non_null();
            let value = self.safe_receiver(recv, receiver);
            // ((stage 15 closing) `a?.equals(b)`: `a?.let { it == b }`, Kotlin's `==` as `call`'s `equals` is)
            if name.name == "equals"
                && let [arg] = args
                && arg.name.is_none()
                && !arg.spread
                && let ArgValue::Expr(value_expr) = arg.value
                && inner_ty.owner().is_none_or(|o| self.user_class_rust(o).is_none())
            {
                self.push_scope();
                self.declare(&it.to_string(), it.to_string(), LocalKind::Val, inner_ty.clone());
                let at = Ident { name: it.to_string(), backticked: false, loc: receiver.loc };
                let eq = Expr {
                    kind: ExprKind::Binary {
                        op: BinaryOp::Eq,
                        lhs: Box::new(Expr { kind: ExprKind::Name(at), loc: receiver.loc }),
                        rhs: Box::new(value_expr.clone()),
                    },
                    loc,
                };
                let ts = self.expr(&eq).ts;
                self.pop_scope();
                return Out::plain(quote_spanned!(span=> #kt::safe!(#value, |#it| #ts)), Ty::Bool.nullable());
            }
            // ((stage 17 K7) `n?.plus(1)` of a number: `n?.let { it + 1 }`, the operator Kotlin's function is)
            if inner_ty.is_number()
                && self.file.extension(&name.name, None).is_none()
                && let Some(op) =
                    number_operator(&Ident { name: it.to_string(), backticked: false, loc: receiver.loc }, name, args)
            {
                self.push_scope();
                self.declare(&it.to_string(), it.to_string(), LocalKind::Val, inner_ty.clone());
                let o = self.expr(&op);
                self.pop_scope();
                let (ts, ty) = (o.ts, o.ty.nullable());
                return Out::plain(quote_spanned!(span=> #kt::safe!(#value, |#it| #ts)), ty);
            }
            let inner_recv = Out { ts: quote!(#it), ty: inner_ty.clone(), kind: OutKind::Plain };
            let awaits = self.awaits;
            // ((stage 18) a local receiver is smart-cast in the call's own arguments, as Kotlin's is:
            // `image?.encodeJpeg(f(image.gainmap()))` reads the image the call is made on)
            let cast = match &receiver.kind {
                ExprKind::Name(n) if self.narrowable(&n.name) && inner_ty != Ty::Unknown => Some(n.name.clone()),
                _ => None,
            };
            if let Some(n) = &cast {
                self.push_scope();
                self.declare(n, it.to_string(), LocalKind::Val, inner_ty.clone());
            }
            let inner = self.method_on(inner_recv, Some(receiver), name, args, loc);
            if cast.is_some() {
                self.pop_scope();
            }
            // ((stage 20) a member lending its value — `entry?.clipMetadata()`'s `&ClipMetadata` —: owned, as the
            // closure's value outlives its parameter)
            // (another of Rust's integer types, `itemCount()`'s `usize`, kept as it is: a `?:` default, a declared
            // type or a result converts it where it meets Kotlin's `Int`, checked, as `int_convert` does)
            let inner = inner.owned(span);
            let ts = inner.ts;
            // (a suspending call: Kotlin's safe call is no function, it suspends with the coroutine)
            if self.in_async && self.awaits > awaits {
                let a = self.awaited(None, loc);
                return Out::plain(
                    quote_spanned!(span=> #kt::flatten!(#kt::safe_async(#value, async |#it| #ts) #a)),
                    inner.ty.nullable(),
                );
            }
            return Out::plain(quote_spanned!(span=> #kt::safe!(#value, |#it| #ts)), inner.ty.nullable());
        }
        self.method_on(recv, Some(receiver), name, args, loc)
    }

    /// `lhs name rhs` (an infix call) as a call of a member: the left side's type's own (`entity using easing`, one
    /// of its overloads by the argument), or a member extension of an implicit receiver (`1.3f at 100` in a
    /// `keyframes { }` block: the config's `at(value, timeStamp)`); `None` when neither has one of that name.
    pub(crate) fn infix_member(&mut self, name: &Ident, lhs: &Expr, rhs: &Expr, loc: Loc) -> Option<Out> {
        let lhs_ty = self.peek_ty(lhs);
        let own = lhs_ty.owner().is_some_and(|o| members_of(o, &name.name).any(|i| i.kind == Kind::Method));
        let extension = self
            .receivers
            .iter()
            .any(|r| members_of(&r.ty, &name.name).any(|i| i.kind == Kind::Method && i.params.len() == 2));
        if !own && !extension {
            return None;
        }
        let recv = self.expr(lhs);
        Some(self.infix_call(recv, lhs, name, rhs, loc))
    }

    /// `lhs name rhs` as a method call of `name` on `recv` (`lhs` written).
    pub(crate) fn infix_call(&mut self, mut recv: Out, lhs: &Expr, name: &Ident, rhs: &Expr, loc: Loc) -> Out {
        if super::operators::binds_loosely(lhs) {
            let ts = recv.ts;
            recv.ts = quote!((#ts));
        }
        let arg = ArgRef { name: None, value: ArgValue::Expr(rhs), spread: false, loc: rhs.loc };
        self.method_on(recv, Some(lhs), name, &[arg], loc)
    }

    /// A method call on a value written as `recv` (the expression `recv_expr`, where it is one written: what an
    /// error asking for its type names).
    fn method_on(&mut self, recv: Out, recv_expr: Option<&Expr>, name: &Ident, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        let kt = self.kt(span);
        // `x.toString()`: Kotlin's text of it.
        if name.name == "toString" && args.is_empty() {
            let r = recv.ts;
            return Out::plain(quote_spanned!(span=> #kt::to_string(&#r)), Ty::String);
        }
        // ((stage 20) the app's struct of Kotlin's properties: Kotlin's data class `copy`, a clone of it changed)
        if name.name == "copy"
            && !recv.ty.is_nullable()
            && let Some(rec) = recv.ty.owner().and_then(super::resolve::record_of)
            && members_of(rec.rust, "copy").next().is_none()
        {
            return self.record_value(rec, Some(recv), args, loc);
        }
        // ((stage 14 WPB) a local extension function, `fun Int.twice()` in a block: its closure, the receiver first)
        let owner_text = match recv.ty.non_null() {
            Ty::Int => Some("i32".to_string()),
            Ty::Float => Some("f32".to_string()),
            Ty::Long => Some("Long".to_string()),
            Ty::Double => Some("Double".to_string()),
            Ty::Bool => Some("Boolean".to_string()),
            Ty::Char => Some("Char".to_string()),
            t => t.owner().map(str::to_string),
        };
        if let Some(owner) = owner_text
            && self.control.local_exts.iter().any(|(k, o)| *k == name.name && *o == owner)
            && let Some(l) = self.local(&name.name)
        {
            let f = ident(&l.rust, span);
            let (ret, suspend, params) = match &l.ty {
                Ty::Fun(ft) => (ft.ret.clone(), ft.suspend, ft.params.clone()),
                _ => (Ty::Unknown, false, Vec::new()),
            };
            let r = self.finish(recv, Want::default(), loc);
            // ((stage 14 WPD) a `String`/`CharSequence` parameter given an AnnotatedString (or a value of a type not
            // told): its `String`; the closure's receiver its first parameter)
            let first = params.len().saturating_sub(args.len());
            let vals: Vec<TokenStream> = args
                .iter()
                .enumerate()
                .map(|(k, a)| match a.value {
                    ArgValue::Expr(e)
                        if params.get(first + k) == Some(&Ty::String)
                            && !a.value.is_lambda()
                            && other_text(&self.peek_ty(e)) =>
                    {
                        let v = self.value(e);
                        quote_spanned!(span=> ::core::convert::Into::<::std::string::String>::into(#v))
                    }
                    _ => self.int_arg(a, params.get(first + k)),
                })
                .collect();
            let call = quote_spanned!(span=> #f(#r #(, #vals)*));
            if suspend {
                let a = self.awaited(Some(&name.name), loc);
                return Out::plain(quote_spanned!(span=> #call #a), ret);
            }
            return Out::plain(call, ret);
        }
        // ((stage 14 WPD) a function-typed property of the user's class called as Kotlin calls it —
        // `callback.preparePop()` of `class SampleCallbackHelper(val preparePop: () -> Unit, …)` —: its value's call)
        // ((stage 20) or a public field of the API's struct, `action.execute()`: the field's)
        if let Some(owner) = recv.ty.non_null().owner().map(str::to_string)
            && (self.user_class_rust(&owner).is_some()
                || members_of(&owner, &name.name).any(|i| i.has(crate::index::flags::FIELD)))
            && !members_of(&owner, &name.name).any(|i| i.kind == Kind::Method)
            && let Some(p) = members_of(&owner, &name.name).find(|i| i.kind == Kind::Property)
            && let Some(ft) = match Ty::from_rust(&plain_type_text(p.ret).replace("dyn", "dyn ")) {
                Ty::Fun(ft) => Some(ft),
                Ty::Named(n, a) if (n == "Rc" || n == "Arc") && a.len() == 1 => match &a[0] {
                    Ty::Fun(ft) => Some(ft.clone()),
                    _ => None,
                },
                _ => None,
            }
        {
            let getter = ident(p.rust, span);
            let r = recv.ts;
            let vals: Vec<TokenStream> = args.iter().map(|a| self.loose_arg(a)).collect();
            let call = if p.has(crate::index::flags::FIELD) {
                quote_spanned!(span=> ((#r).#getter)(#(#vals),*))
            } else {
                quote_spanned!(span=> (#r.#getter())(#(#vals),*))
            };
            if ft.suspend {
                let a = self.awaited(Some(&name.name), loc);
                return Out::plain(quote_spanned!(span=> #call #a), ft.ret.clone());
            }
            return Out::plain(call, ft.ret.clone());
        }
        // ((stage 14 WPB) `f.invoke(x)` of a function value (`onClick?.invoke()`): its call)
        // ((stage 17 K11) a shared one too, a function-typed property's value: `button.onClick.invoke()`)
        if name.name == "invoke"
            && let Some(ft) = match recv.ty.non_null() {
                Ty::Fun(ft) => Some(ft),
                Ty::Named(n, a) if (n == "Rc" || n == "Arc") && a.len() == 1 => match &a[0] {
                    Ty::Fun(ft) => Some(ft.clone()),
                    _ => None,
                },
                _ => None,
            }
        {
            let r = recv.ts;
            let vals: Vec<TokenStream> = args.iter().map(|a| self.loose_arg(a)).collect();
            let call = quote_spanned!(span=> (#r)(#(#vals),*));
            if ft.suspend {
                let a = self.awaited(Some("invoke"), loc);
                return Out::plain(quote_spanned!(span=> #call #a), ft.ret.clone());
            }
            return Out::plain(call, ft.ret.clone());
        }
        // ((stage 14 LISTS) a mutable collection's (a view's) call of an extension of its read-only kind, `fun
        // List<String>.filteredBy` of a `MutableList<String>`: on what it holds now, the read-only value the
        // extension takes)
        let recv = match recv.ty.read_only() {
            Some(ro)
                if recv.ty.owner().is_none_or(|o| self.file.extension(&name.name, Some(o)).is_none())
                    && read_only_names(&ro).iter().any(|n| self.file.extension(&name.name, Some(n)).is_some()) =>
            {
                let span = self.span(loc);
                let from = recv.ty.clone();
                match self.collection_coerce(recv.ts, &from, &ro, span) {
                    Ok(ts) | Err(ts) => Out::plain(ts, ro),
                }
            }
            _ => recv,
        };
        let owner = recv.ty.owner().map(str::to_string);
        // (a Kotlin collection's extensions by the Kotlin type they extend: `fun List<String>.filteredBy`)
        let ext_owner = owner.clone().or_else(|| {
            let names = read_only_names(&recv.ty);
            names.iter().find(|n| self.file.extension(&name.name, Some(n)).is_some()).map(|n| n.to_string())
        });
        // An extension function of the file.
        if let Some(f) = self.file.extension(&name.name, ext_owner.as_deref()).cloned()
            && (ext_owner.is_some() || self.file.extension(&name.name, None).is_some())
        {
            // ((stage 17 K11) of several of the name for the receiver's type — overloads, `fun String.twice(n: Int)`
            // and `fun String.twice(s: String)` —: the one the arguments are for)
            let candidates: Vec<FileFn> = self
                .file
                .functions
                .get(&name.name)
                .map(|fs| {
                    fs.iter()
                        .filter(|g| !g.property && g.receiver.is_some() && g.receiver == f.receiver)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let f = if candidates.len() > 1 { self.choose_file_fn(&candidates, args).cloned().unwrap_or(f) } else { f };
            // (a text's literal given to a `String`'s extension: the `String` its trait is implemented for)
            let recv = if recv.kind == OutKind::StrLit && f.receiver.as_deref() == Some("String") {
                let span = self.span(loc);
                let ts = recv.ts;
                Out::plain(quote_spanned!(span=> ::std::string::String::from(#ts)), Ty::String)
            } else {
                recv
            };
            let r = self.finish_recv(recv, Receiver::Value, loc);
            return self.emit(&f.callee(), Target::Method(r), args, loc, &name.name);
        }
        // ((stage 16) an extension of the nullable type, `String?.orBlank()`, of a value that isn't null: given as
        // one that may be, as Kotlin passes it)
        if let Some(o) = &owner
            && let Some(f) = self.file.extension(&name.name, Some(&format!("{o}?"))).cloned()
        {
            let span = self.span(loc);
            let t = self.rust_of_ty(&recv.ty, span);
            let r = self.finish_recv(recv, Receiver::Value, loc);
            let r = quote_spanned!(span=> ::core::option::Option::<#t>::Some(::core::convert::Into::into(#r)));
            return self.emit(&f.callee(), Target::Method(r), args, loc, &name.name);
        }
        // ((stage 17 K12) an extension of a supertype of the user's — `fun Sized.thrice()` of a `Box2`, `fun
        // Base.g()` of a `Sub` —, the type having no member of the name: the value as that type, as Kotlin passes it)
        if let Some(o) = &owner
            && members_of(o, &name.name).next().is_none()
            && let Some((sup, f)) = self.user_supertypes(&recv.ty).into_iter().find_map(|s| {
                let o = s.owner()?.to_string();
                self.file.extension(&name.name, Some(&o)).cloned().map(|f| (s, f))
            })
        {
            let span = self.span(loc);
            let from = recv.ty.clone();
            let r = self.finish_recv(recv, Receiver::Value, loc);
            let r = self.as_supertype(r, &from, &sup, span);
            return self.emit(&f.callee(), Target::Method(r), args, loc, &name.name);
        }
        // The type's own methods (a generic one's lambdas take its type argument: `state.update { it… }`).
        if let Some(o) = &owner {
            // ((stage 17 K11) a supertype's method the type's own overrides under another Rust name: the type's own)
            let items: Vec<&'static crate::index::Item> =
                nearest_methods(members_of(o, &name.name).filter(|i| i.kind == Kind::Method).collect());
            // (a member the arguments don't fit beside a kt shim's of the name: the shim's — `s.substring(0, 2)`
            // beside `CharSequence.substring(range: TextRange)`; else the applicable overloads first, as for any call
            // — `showSnackbar("…")` isn't `showSnackbar(visuals)`)
            let shims = !kt_members(&name.name, recv.ty.kt_traits()).is_empty();
            let chosen = if shims {
                self.choose_among(&items, args, true)
            } else if !items.is_empty() {
                self.choose(&items, args, loc)
            } else {
                None
            };
            if let Some(c) = chosen {
                let kind = c.item.map_or(Receiver::Ref, |i| i.receiver);
                let hint = match recv.ty.through_shared() {
                    Ty::Named(_, a) if a.len() == 1 => Some((a[0].clone(), recv.ty.through_shared().clone())),
                    // ((stage 16 K5) a user's class of several: its arguments, which its members' types name)
                    Ty::Named(n, a) if !a.is_empty() && self.user_class_rust(n).is_some() => {
                        Some((Ty::Unknown, recv.ty.through_shared().clone()))
                    }
                    // ((stage 17 K10) a generic type of several of the kt shims', `MutableMap<K, V>`: its arguments by
                    // its parameters' names, its key's and value's parameters given what it holds)
                    Ty::Named(n, a) if crate::index::generics(n).is_some_and(|g| g.len() == a.len()) => {
                        Some((Ty::Unknown, recv.ty.through_shared().clone()))
                    }
                    _ => None,
                };
                let owner_arg = hint.as_ref().map(|(a, _)| a.clone()).filter(|a| *a != Ty::Unknown);
                // ((stage 20) a method changing a local's object in place, `processor.apply(commands)`: noted (a kept
                // lambda doing it shares the local); a shared one changed through its cell, the method through its
                // type — `&mut T` by value would be every value's scope function first)
                if kind == Receiver::RefMut
                    && let Some(Expr { kind: ExprKind::Name(n), .. }) = recv_expr
                    && let Some(l) = self.scopes.iter().rev().find_map(|s| s.get(&n.name)).cloned()
                {
                    self.note_changed_in_place(&l);
                    if l.kind == LocalKind::Delegated
                        && l.at.is_some_and(|at| self.is_shared_var(at))
                        && self.user_class_rust(o).is_none()
                    {
                        let span = self.span(loc);
                        let cell = ident(&l.rust, span);
                        let t = ident(o, span);
                        let saved = std::mem::replace(&mut self.elem_hint, hint);
                        let saved_owner = std::mem::replace(&mut self.owner_arg, owner_arg);
                        let target = Target::Ufcs(quote!(#t), quote_spanned!(span=> __kz_v));
                        let out = self.emit(&c, target, args, loc, &name.name);
                        self.elem_hint = saved;
                        self.owner_arg = saved_owner;
                        let call = out.ts;
                        return Out { ts: quote_spanned!(span=> #cell.with_mut(|__kz_v| #call)), ..out };
                    }
                }
                // ((stage 16 K5) a member of the user's class named as one of Kotlin's scope functions — an interface's
                // `fun run(times: Int, f: …)` —: Kotlin's member before the extension, so called through its type,
                // which Rust's method call wouldn't (`KtScope::run` of every value, by value, comes first))
                let ufcs = (kind == Receiver::Ref
                    && !recv.ty.is_nullable()
                    && (self.user_class_rust(o).is_some() || self.user_class_of_open(o).is_some())
                    && SCOPE_FUNCTIONS.contains(&snake(&name.name).as_str()))
                .then(|| {
                    let span = self.span(loc);
                    // (a value of an interface's or open class's trait: its shared object, the trait object lent)
                    let dyn_trait = self.user_class_rust(o).is_some_and(|u| u.is_dyn() && u.value_rust() == *o)
                        || self.user_class_of_open(o).is_some_and(|u| u.is_dyn());
                    (ident(o, span), dyn_trait || recv.ty != *recv.ty.through_shared())
                });
                // ((stage 17 K11) one of a Rust name another member of the value's has — its base's function `tag()`
                // beside its own property `tag` —: through its own type too)
                let shadowed = (kind == Receiver::Ref && !recv.ty.is_nullable())
                    .then(|| c.item.and_then(|i| self.shadowed_owner(o, i)))
                    .flatten();
                // (an API type's method named as one of the scope functions — EditProcessor's `apply(commands)` —:
                // Kotlin's member before the extension, so through its type too, by the reference it takes)
                let api_ufcs = (ufcs.is_none()
                    && matches!(kind, Receiver::Ref | Receiver::RefMut)
                    && !recv.ty.is_nullable()
                    && self.user_class_rust(o).is_none()
                    && c.item.is_some_and(|i| i.owner == o.as_str())
                    && SCOPE_FUNCTIONS.contains(&snake(&name.name).as_str()))
                .then(|| ident(o, self.span(loc)));
                let recv_ty = recv.ty.clone();
                let r = self.finish_recv(recv, kind, loc);
                let target = match (ufcs, shadowed) {
                    _ if let Some(t) = api_ufcs => {
                        let r = if kind == Receiver::RefMut { quote!(&mut #r) } else { quote!(&#r) };
                        Target::Ufcs(quote!(#t), r)
                    }
                    (Some((t, true)), _) => Target::Ufcs(quote!(#t), quote!(&*#r)),
                    (Some((t, false)), _) => Target::Ufcs(quote!(#t), quote!(&#r)),
                    (None, Some(t)) => {
                        let span = self.span(loc);
                        let t = ident(&t, span);
                        Target::Ufcs(quote!(#t), self.ufcs_receiver(r, &recv_ty, false, span))
                    }
                    (None, None) => Target::Method(r),
                };
                let saved = std::mem::replace(&mut self.elem_hint, hint);
                let saved_owner = std::mem::replace(&mut self.owner_arg, owner_arg);
                let out = self.emit(&c, target, args, loc, &name.name);
                self.elem_hint = saved;
                self.owner_arg = saved_owner;
                // ((stage 20) a value the member lends, `&ClipMetadata`: owned where it outlives the receiver)
                return match c.item {
                    Some(i) if !c.suspend => out.of_member(i.ret),
                    _ => out,
                };
            }
        }
        // A value of a known type: a kt shim's member through its trait, or a member extension of an implicit
        // receiver; else a method the index doesn't know of the type (Rust's own, a trait's), as written.
        if recv.ty != Ty::Unknown {
            let kt_items = kt_members(&name.name, recv.ty.kt_traits());
            if !kt_items.is_empty()
                && let Some(c) = self.choose_quiet(&kt_items, args)
            {
                return self.kt_call(recv, c, args, loc, name);
            }
            // (a Kotlin map's member its kt traits don't have: `KtMap`'s own — `getOrPut` —, its parameters known)
            if let Ty::Map(..) = &recv.ty {
                let items: Vec<&'static crate::index::Item> =
                    members_of("KtMap", &name.name).filter(|i| i.kind == Kind::Method).collect();
                if !items.is_empty()
                    && let Some(c) = self.choose_quiet(&items, args)
                {
                    let kind = c.item.map_or(Receiver::Ref, |i| i.receiver);
                    let r = self.finish_recv(recv, kind, loc);
                    return self.emit(&c, Target::Method(r), args, loc, &name.name);
                }
            }
            if let Some((r, items)) = self.scoped_member(&recv.ty, &name.name) {
                return self.scoped_call(recv, &r, &items, args, loc, name);
            }
            // ((stage 20) `launch { }`/`async { }` on a value of a type without it — an `ApplicationScope` —: that error,
            // its lambda still the coroutine Kotlin's builder runs, so its suspending calls aren't errors of their own)
            if matches!(name.name.as_str(), "launch" | "async")
                && let Some(l) = args.last().and_then(|a| a.value.lambda())
            {
                let t = super::record::kotlin_ty(&recv.ty);
                self.error(
                    loc,
                    format!(
                        "`{}` isn't `{t}`'s: launch a coroutine on a `CoroutineScope` (`rememberCoroutineScope()`, \
                         `LaunchedEffect`'s)",
                        name.name
                    ),
                );
                let _ = self.lambda_coroutine(l, Some(&name.name));
                return Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown);
            }
            return self.as_written(recv, name, args, loc);
        }
        // A value of a type KompozR can't tell: the one kind of callee its name and arguments fit, never one picked
        // among several (Kotlin knows the type: a guess could call another type's method of that name).
        let kinds = self.unknown_receiver_kinds(&name.name, args);
        match <[_; 1]>::try_from(kinds) {
            Ok([kind]) => match kind.callee {
                Candidate::Kt(c) => self.kt_call(recv, c, args, loc, name),
                Candidate::Scoped(r, items) => self.scoped_call(recv, &r, &items, args, loc, name),
                Candidate::Owned(c) => {
                    let kind = c.item.map_or(Receiver::Ref, |i| i.receiver);
                    let r = self.finish_recv(recv, kind, loc);
                    self.emit(&c, Target::Method(r), args, loc, &name.name)
                }
                // (a member of Kotlin's standard types: Rust finds it on the value's own type, the kt shims' traits
                // in scope)
                Candidate::Std => self.as_written(recv, name, args, loc),
            },
            Err(kinds) if kinds.is_empty() => self.as_written(recv, name, args, loc),
            Err(kinds) => {
                let owners: Vec<String> = kinds.into_iter().map(|k| k.label).collect();
                let message = self.unknown_receiver_message(recv_expr, &name.name, owners);
                self.error(loc, message);
                Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown)
            }
        }
    }

    /// The kinds of callee a method call of `name` with `args` on a value of a type KompozR can't tell may be, each
    /// of them fitting the arguments: a kt shim's member (Kotlin's standard types: one trait's, called through it; or
    /// several traits', or a name Rust's own types have too, which Rust's call finds), a member extension of the
    /// innermost implicit receiver having one, and each type of the index having a method of it (its own, its
    /// extension traits', what it derefs to: one kind).
    fn unknown_receiver_kinds(&self, name: &str, args: &[ArgRef]) -> Vec<CalleeKind> {
        let mut kinds = Vec::new();
        let kt_items = kt_members(name, &[]);
        if !kt_items.is_empty() {
            let one_trait = kt_items.iter().all(|i| i.via == kt_items[0].via);
            if one_trait && !ambiguous_member(name) {
                if let Some(c) = self.choose_among(&kt_items, args, true) {
                    kinds.push(CalleeKind {
                        label: format!("`{}`", kt_type_name(kt_items[0].via)),
                        callee: Candidate::Kt(c),
                    });
                }
            } else if self.choose_among(&kt_items, args, true).is_some() {
                kinds.push(CalleeKind { label: "Kotlin's standard types".to_string(), callee: Candidate::Std });
            }
        }
        let scoped = self.scoped_member(&Ty::Unknown, name);
        let scope_ty = scoped.as_ref().map(|(r, _)| r.ty.clone());
        if let Some((r, items)) = scoped
            && items.iter().any(|i| {
                let c = Callee::from_item(i);
                self.fit_detail(&Callee { params: c.params[1..].to_vec(), ..c }, args).is_some_and(|(_, m)| !m)
            })
        {
            let label = format!("`{}`'s member extension", r.ty);
            kinds.push(CalleeKind { label, callee: Candidate::Scoped(r, items) });
        }
        // (the index's methods of the name by the type they are members of: a type and its extension traits are one,
        // and so are a type and what it derefs to)
        let mut owners: Vec<(String, Vec<&'static crate::index::Item>)> = Vec::new();
        for i in lookup(name).iter().filter(|i| i.kind == Kind::Method && !i.via.starts_with("Kt")) {
            let owner = if i.owner.is_empty() { i.via } else { i.owner };
            if scope_ty.as_deref().is_some_and(|s| crate::index::deref_chain(s).contains(&owner)) {
                continue;
            }
            match owners.iter_mut().find(|(o, _)| {
                o == owner
                    || crate::index::deref_chain(o).contains(&owner)
                    || crate::index::deref_chain(owner).contains(&o.as_str())
                    || (i.owner.is_empty() && i.via.starts_with(o.as_str()))
            }) {
                Some((_, items)) => items.push(i),
                None => owners.push((owner.to_string(), vec![i])),
            }
        }
        for (owner, items) in owners {
            if let Some(c) = self.choose_among(&items, args, true) {
                kinds.push(CalleeKind { label: format!("`{owner}`"), callee: Candidate::Owned(c) });
            }
        }
        kinds
    }

    /// The innermost implicit receiver with a member extension `name` (a method whose first parameter is the value
    /// it extends: `placeable.place(x, y)` in a PlacementScope; a generic one, `1.3f at 100` in a `keyframes { }`
    /// block, the config's `at(value: T, …)`, extends any value) that a value of type `ty` (unknown: any) may take,
    /// unless the value's own type has a member of that name.
    fn scoped_member(&self, ty: &Ty, name: &str) -> Option<(ImplicitReceiver, Vec<&'static crate::index::Item>)> {
        self.receivers.iter().rev().find_map(|r| {
            let items: Vec<&'static crate::index::Item> =
                members_of(&r.ty, name).filter(|i| i.kind == Kind::Method && !i.params.is_empty()).collect();
            let fits = items.iter().any(|i| {
                let first = Ty::from_rust(i.params[0].ty);
                *ty == Ty::Unknown
                    || first == *ty
                    || first.is_float() && ty.is_number()
                    || first == Ty::Unknown && is_type_parameter(i.params[0].ty)
                    || first.owner().is_some() && first.owner() == ty.owner()
                    // ((stage 16) a member extension of the nullable type, of a value that isn't null)
                    || first.is_nullable() && first.non_null() == *ty
            });
            (fits && owner_has_no(ty, name)).then(|| (r.clone(), items))
        })
    }

    /// Kotlin's two implicit receivers of a member extension called by its name alone (`draw(size)` in `with(painter)
    /// { … }` inside a DrawScope lambda: Painter's `fun DrawScope.draw(size, …)`, the dispatch receiver `r`, the
    /// extension receiver the innermost other implicit receiver of its type): the item of `items` (`r`'s members of
    /// the name) whose first parameter is the scope an implicit receiver other than `r` is (its type or what it
    /// derefs to: a `ContentDrawScope` is a `DrawScope`), the arguments fitting the others; with that receiver.
    fn implicit_extension(
        &self,
        r: &ImplicitReceiver,
        items: &[&'static crate::index::Item],
        args: &[ArgRef],
    ) -> Option<(ImplicitReceiver, Callee)> {
        self.receivers.iter().rev().filter(|x| x.rust != r.rust).find_map(|x| {
            let chain = crate::index::deref_chain(&x.ty);
            let mut best: Option<(i32, Callee)> = None;
            for item in items.iter().filter(|i| {
                i.params.first().is_some_and(|p| {
                    p.ty.trim_start().starts_with('&')
                        && Ty::from_rust(p.ty).owner().is_some_and(|o| chain.contains(&o))
                })
            }) {
                let c = Callee::from_item(item);
                let rest = Callee { params: c.params[1..].to_vec(), ..c.clone() };
                let Some((score, mismatched)) = self.fit_detail(&rest, args) else { continue };
                if !mismatched && best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, c));
                }
            }
            best.map(|(_, c)| (x.clone(), c))
        })
    }

    /// The implicit receiver `x` given as a member extension's extension receiver, a parameter of Rust type `ty`
    /// (`&mut DrawScope<'_>`, `&Density`): lent again as that takes it.
    fn extension_receiver_arg(&mut self, x: &ImplicitReceiver, ty: &str, span: Span) -> TokenStream {
        let x = self.use_receiver(x);
        let xi = crate::codegen::names::ident(&x.rust, span);
        let held = x.by_mut || x.by_ref;
        match (plain_type_text(ty).starts_with("&mut"), held) {
            (true, true) => quote_spanned!(span=> &mut *#xi),
            (true, false) => quote_spanned!(span=> &mut #xi),
            (false, true) => quote_spanned!(span=> &*#xi),
            (false, false) => quote_spanned!(span=> &#xi),
        }
    }

    /// A kt shim's member `c` called on `recv` through its trait.
    fn kt_call(&mut self, recv: Out, c: Callee, args: &[ArgRef], loc: Loc, name: &Ident) -> Out {
        let span = self.span(loc);
        let nspan = self.span(name.loc);
        let kt = self.kt(span);
        let item = c.item.expect("an index item");
        let t = proc_macro2::Ident::new(item.via, nspan);
        let elem = recv.ty.element();
        let recv_ty = recv.ty.clone();
        let r = match (item.receiver, recv.kind) {
            (Receiver::Value, _) => {
                let v = self.finish(recv, Want::default(), loc);
                quote!(#v)
            }
            // (a `&mut` held: reborrowed)
            (Receiver::RefMut, OutKind::RefMut) => {
                let ts = recv.ts;
                quote_spanned!(span=> &mut *#ts)
            }
            (_, OutKind::RefMut) => {
                let ts = recv.ts;
                quote_spanned!(span=> &*#ts)
            }
            (Receiver::RefMut, _) => {
                let ts = recv.ts;
                quote_spanned!(span=> &mut #ts)
            }
            _ => {
                let ts = recv.ts;
                quote_spanned!(span=> &#ts)
            }
        };
        let mut c = c;
        c.ret = kt_ret(&c.ret, item.ret, &elem, &recv_ty);
        // (`apply { … }`, `run { … }`: Kotlin's `T.() -> R`, the receiver's value lent as `&mut Self`, is a receiver
        // lambda of the receiver's type)
        receiver_of_self(&mut c, &recv_ty, "&mut Self");
        // ((stage 14 LISTS) the outer call's hint restored after: a kt call in a lambda of a generic type's method —
        // `contentKey = { it.last() }` of `transition.AnimatedContent(…)` — leaves its later lambdas their types)
        let outer = self.elem_hint.replace((elem, recv_ty));
        let out = self.emit(&c, Target::Ufcs(quote_spanned!(span=> #kt::#t), r), args, loc, &name.name);
        self.elem_hint = outer;
        out
    }

    /// A member extension of the implicit receiver `r` (one of `items`) called on `recv`: `r.name(&recv, …)`.
    fn scoped_call(
        &mut self,
        recv: Out,
        r: &ImplicitReceiver,
        items: &[&'static crate::index::Item],
        args: &[ArgRef],
        loc: Loc,
        name: &Ident,
    ) -> Out {
        let span = self.span(loc);
        let r = &self.use_receiver(r);
        // (WP8: the overload the arguments fit — `Modifier.preferredWidth(0.5f)` is the proportion's, beside
        // `preferredWidth(200.dp)` —, the receiver's parameter aside)
        let item = self.choose_scoped(items, args);
        let first = item.params[0].ty;
        let first_param_ref = first.starts_with('&');
        // ((stage 16 K5) a string literal extended where a `String` is lent — a user's member extension `fun
        // String.tagged()` called on `"x"` —: an owned one)
        let owned_str =
            recv.kind == OutKind::StrLit && Ty::from_rust(first.trim_start_matches('&').trim()) == Ty::String;
        let rv = if owned_str {
            let v = recv.ts;
            quote_spanned!(span=> ::std::string::String::from(#v))
        } else {
            recv.ts
        };
        // (Kotlin's `Int.toDp()` and `Float.toDp()` are one Rust method taking a float: the number given as one)
        let rv = if matches!(first, "f32" | "f64") && !recv.ty.is_float() {
            let t = proc_macro2::Ident::new(first, span);
            quote_spanned!(span=> (#rv as #t))
        } else {
            rv
        };
        // ((stage 16) a value that isn't null given to an extension of its nullable type: as one that may be)
        let first_ty = Ty::from_rust(first.trim_start_matches('&').trim());
        let rv = if first_ty.is_nullable() && !recv.ty.is_nullable() && recv.ty != Ty::Unknown {
            let t = self.rust_of_ty(&first_ty.non_null(), span);
            quote_spanned!(span=> ::core::option::Option::<#t>::Some(::core::convert::Into::into(#rv)))
        } else {
            rv
        };
        let rv = if first_param_ref { quote_spanned!(span=> &#rv) } else { rv };
        let ri = crate::codegen::names::ident(&r.rust, span);
        let rest = scoped_rest(item);
        self.emit(&rest, Target::MethodFirst(quote!(#ri), rv), args, loc, &name.name)
    }

    /// The member extension of `items` (an implicit receiver's, their first parameter the extended value) the
    /// arguments fit best, as `choose_quiet` picks among callees: the applicable ones first; the first when none
    /// fits (what `emit` then reports).
    fn choose_scoped(&self, items: &[&'static crate::index::Item], args: &[ArgRef]) -> &'static crate::index::Item {
        let best = |strict: bool| {
            let mut best: Option<(i32, &'static crate::index::Item)> = None;
            for item in items {
                let Some((score, mismatched)) = self.fit_detail(&scoped_rest(item), args) else { continue };
                if (strict && mismatched) || best.is_some_and(|(s, _)| score <= s) {
                    continue;
                }
                best = Some((score, item));
            }
            best.map(|(_, i)| i)
        };
        best(true).or_else(|| best(false)).unwrap_or(items[0])
    }

    /// `recv.name(…)` as written: a method the index doesn't know (or a kt shim's Rust finds by its name: Kotlin's
    /// standard types' member of several traits), its arguments as given, its lambdas labeled with its name
    /// (`return@forEach`). A lambda that suspends (in a coroutine) goes to the suspending twin when every kt shim of the
    /// name has one (`x.for_each_async(async |it| …).await`).
    fn as_written(&mut self, recv: Out, name: &Ident, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        // (Kotlin's `copy` gives a value of its receiver's type — a data class's, CornerBasedShape's covariant one —:
        // typed so where the index doesn't know the method, as a macro's `copy` of a shape kind)
        let copied = (name.name == "copy").then(|| recv.ty.clone()).filter(|t| matches!(t, Ty::Named(..)));
        let r = recv.ts;
        let m = self.name_ident(&snake(&name.name), name.loc);
        let twin = kt_twin(&name.name);
        let outer_inline = std::mem::replace(&mut self.inline_async, false);
        let plain_before = self.plain_twin_lambdas.len();
        let mut vals = self.written_args(args, name, twin.is_some(), span);
        let suspends = std::mem::replace(&mut self.inline_async, outer_inline);
        // (the twin takes each of its lambdas as an async closure: written again so, as `emit_bound` does)
        let lambdas: Vec<Loc> = args.iter().filter_map(|a| a.value.lambda()).map(|l| l.loc).collect();
        let plain_own = self.plain_twin_lambdas[plain_before..].iter().any(|l| lambdas.contains(l));
        self.plain_twin_lambdas.truncate(plain_before);
        if suspends && twin.is_some() && plain_own {
            let forced = self.force_async.len();
            self.force_async.extend(lambdas);
            vals = self.quiet(|me| {
                let outer = std::mem::replace(&mut me.inline_async, false);
                let vals = me.written_args(args, name, true, span);
                me.inline_async = outer;
                vals
            });
            self.force_async.truncate(forced);
        }
        if suspends && let Some(t) = twin {
            let m = ident(&t, self.span(name.loc));
            let a = self.awaited(None, loc);
            return Out::plain(quote_spanned!(span=> #r.#m(#(#vals),*) #a), Ty::Unknown);
        }
        Out::plain(quote_spanned!(span=> #r.#m(#(#vals),*)), copied.unwrap_or(Ty::Unknown))
    }

    /// The arguments of a call [`as_written`](Self::as_written), its lambdas run in place (`twin`: by a callee with a
    /// suspending twin).
    fn written_args(&mut self, args: &[ArgRef], name: &Ident, twin: bool, span: Span) -> Vec<TokenStream> {
        let mut vals = Vec::new();
        for a in args {
            let v = self.with_label(&name.name, |me| match a.value {
                ArgValue::Lambda(l) | ArgValue::Expr(Expr { kind: ExprKind::Lambda(l), .. }) => {
                    me.lambda_in_place(l, Some(&name.name), twin, false)
                }
                _ => me.loose_arg(a),
            });
            vals.push(match a.name {
                Some(an) => {
                    let ai = ident(&snake(&an.name), self.span(an.loc));
                    quote_spanned!(span=> #ai = #v)
                }
                None => v,
            });
        }
        vals
    }

    /// A receiver for a method taking it as `kind`: a clone of a local taken by value.
    fn finish_recv(&self, recv: Out, kind: Receiver, loc: Loc) -> TokenStream {
        match (kind, recv.kind) {
            (Receiver::Value, OutKind::Local | OutKind::RefMut) => self.finish(recv, Want::default(), loc),
            _ => recv.ts,
        }
    }

    // ---- Choosing an overload ----------------------------------------------------------------------------------

    /// The item of `items` the arguments fit (an error saying so when none does).
    fn choose(&mut self, items: &[&'static crate::index::Item], args: &[ArgRef], loc: Loc) -> Option<Callee> {
        match self.choose_quiet(items, args) {
            Some(c) => Some(c),
            None => {
                let name = items.first().map(|i| i.kotlin).unwrap_or("it");
                let names: Vec<String> = args.iter().filter_map(|a| a.name.map(|n| format!("`{}`", n.name))).collect();
                let detail = if names.is_empty() { String::new() } else { format!(" (named: {})", names.join(", ")) };
                self.error(loc, format!("no `{name}` takes {} argument(s) like these{detail}", args.len()));
                None
            }
        }
    }

    fn choose_quiet(&self, items: &[&'static crate::index::Item], args: &[ArgRef]) -> Option<Callee> {
        // (one whose arguments are all of types that may fit first, however many parameters each has, as Kotlin's
        // resolution takes only the applicable overloads — `showSnackbar("…")` isn't `showSnackbar(visuals)`,
        // `SliderDefaults.Track(rangeSliderState)` is the range track, not the deprecated `Track(sliderPositions)` of
        // fewer parameters —; else the best of all, what is known of types being partial)
        // (stage 13 WP2) A call with type arguments is of an overload taking them as its turbofish when one fits
        // (`navDeepLink<Member>("…")`, not `navDeepLink { … }`); one without, of another.
        let typed = self.call_type_args.last().is_some_and(|t| !t.is_empty());
        let preferred: Vec<&'static crate::index::Item> =
            items.iter().copied().filter(|i| i.has(crate::index::flags::TURBOFISH) == typed).collect();
        if !preferred.is_empty() && preferred.len() < items.len() {
            let found =
                self.choose_among(&preferred, args, true).or_else(|| self.choose_among(&preferred, args, false));
            if found.is_some() {
                return found;
            }
        }
        self.choose_among(items, args, true).or_else(|| self.choose_among(items, args, false))
    }

    /// (stage 14 WPB) The overload of the file's function the arguments are for, as Kotlin resolves it (see
    /// `overloads`): the applicable ones (none of their arguments of a type known not to fit), the most specific (the
    /// most arguments of their parameters' own types), then the one leaving no parameter to its default, then the
    /// first declared. One candidate: it (the call's errors are its own).
    fn choose_file_fn<'f>(&self, candidates: &'f [FileFn], args: &[ArgRef]) -> Option<&'f FileFn> {
        if candidates.len() == 1 {
            return candidates.first();
        }
        let mut best: Option<((i32, i32, i32), &FileFn)> = None;
        for f in candidates {
            let c = f.callee();
            let Some((score, mismatched)) = self.fit_detail(&c, args) else { continue };
            if mismatched {
                continue;
            }
            let Ok(m) = self.map_args(&c, args) else { continue };
            let mut exact = 0;
            let mut defaults = 0;
            for (k, p) in c.params.iter().enumerate() {
                if m.given[k].is_empty() {
                    defaults += 1;
                }
                for a in &m.given[k] {
                    if let ArgValue::Expr(e) = a.value {
                        let given = self.peek_ty(e);
                        let want = if p.vararg { Ty::from_rust(&element_ty(&p.ty)) } else { p.ty() };
                        if given != Ty::Unknown && given == want {
                            exact += 1;
                        }
                    }
                }
            }
            let key = (exact, -defaults, score);
            if best.as_ref().is_none_or(|(k, _)| key > *k) {
                best = Some((key, f));
            }
        }
        best.map(|(_, f)| f)
    }

    /// The item of `items` the arguments fit best (`strict`: of those none of whose arguments is of a type known not
    /// to fit its parameter).
    fn choose_among(&self, items: &[&'static crate::index::Item], args: &[ArgRef], strict: bool) -> Option<Callee> {
        let mut best: Option<(i32, Callee)> = None;
        for item in items {
            let c = Callee::from_item(item);
            let Some((score, mismatched)) = self.fit_detail(&c, args) else { continue };
            if strict && mismatched {
                continue;
            }
            // (as well as the best so far, its arguments' types not telling them apart: the overload whose Rust name
            // is its Kotlin name's — `width(Dp)` over `width(intrinsicSize)`'s `width_intrinsic` —, the rest being
            // its variants named for what they take)
            let primary = |c: &Callee| c.item.is_some_and(|i| i.rust == super::names::snake(i.kotlin));
            if best.as_ref().is_none_or(|(s, b)| score > *s || (score == *s && primary(&c) && !primary(b))) {
                best = Some((score, c));
            }
        }
        best.map(|(_, c)| c)
    }

    /// How well arguments fit a callee (none: they don't), and whether an argument is of a type known not to fit its
    /// parameter (which counts against it: what is known of types is partial).
    fn fit_detail(&self, c: &Callee, args: &[ArgRef]) -> Option<(i32, bool)> {
        // (the named arguments of the builder it gives: `detectTapGestures(onTap = { … })`)
        let (args, links) = split_chain(c, args)?;
        if !links.is_empty() && c.params.is_empty() {
            return Some((0, false));
        }
        let args = args.as_slice();
        let m = self.map_args(c, args).ok()?;
        let mut score = 0;
        let mut mismatched = false;
        for (k, p) in c.params.iter().enumerate() {
            let given = &m.given[k];
            if given.is_empty() {
                // (a vararg given nothing is an empty array)
                if p.default == PDefault::None && !p.vararg {
                    return None;
                }
                score -= 1;
                continue;
            }
            for a in given {
                let lambda_param = p.lambda.is_some()
                    || p.ty.contains("Fn(")
                    || p.ty.contains("Fn<")
                    || p.ty.trim_start().starts_with("fn(");
                if a.value.is_lambda() != lambda_param && !p.vararg {
                    // (a lambda to a non-function parameter, or the reverse: a function value is one, and any value
                    // can be a fun interface's — `easing = LinearEasing` to an `impl Easing`)
                    // ((stage 14 WPD) an `impl FnOnce(…)`/`FnMut(…)` isn't one: `navigate(route, builder)` isn't
                    // `navigate(route, navOptions)`)
                    let fun_interface = p.lambda.is_some()
                        && !["Fn(", "FnMut(", "FnOnce(", "Fn<"].iter().any(|f| p.ty.contains(f))
                        && !p.ty.trim_start().starts_with("fn(");
                    // (WP5: `null` to a nullable slot — `sheetDragHandle = null`)
                    // (`null` to a nullable function type's parameter: `onClick = null`; a shared closure is a
                    // function value too — `amplitude = WavyProgressIndicatorDefaults.indicatorAmplitude`, an
                    // `Rc<dyn Fn(f32) -> f32>`, is a `Ty::Fun` marked shared, passed as it is)
                    let value_fits = matches!(a.value, ArgValue::Expr(e)
                        if fun_interface
                            || lambda_if(e)
                            || matches!(self.peek_ty(e), Ty::Unknown | Ty::Fun(_))
                            || (matches!(e.kind, ExprKind::Null) && p.ty.trim_start().starts_with("Option<")));
                    // (a lambda to a parameter of a type a SAM constructor makes: `then { … }` taking an
                    // InputTransformation)
                    let sam = a.value.is_lambda() && sam_constructor(&p.ty).is_some();
                    if (a.value.is_lambda() || !value_fits) && !sam {
                        return None;
                    }
                }
                // ((stage 18 E) a number isn't a collection, nor a collection a number: a chart's `series(1, 2)`
                // beside `series(x, y)`)
                if let ArgValue::Expr(e) = a.value
                    && p.ty.trim_start().starts_with("impl IntoIterator<")
                {
                    let ty = self.peek_ty(e).non_null();
                    let not_values = if !p.vararg {
                        ty.is_number() || matches!(e.kind, ExprKind::Null)
                    } else {
                        !a.spread && matches!(ty, Ty::List(_) | Ty::Set(_))
                    };
                    if not_values {
                        score -= 5;
                        mismatched = true;
                    }
                }
                // (a type that doesn't fit counts against it: what is known of types is partial; one that is the
                // parameter's own type fits best — Kotlin's most specific overload: `rememberTransition` of a
                // `DeferredTransitionState`)
                if let ArgValue::Expr(e) = a.value
                    && !takes_any(&p.ty)
                {
                    let ty = self.peek_ty(e);
                    // ((stage 14 WPB) a vararg of the file's function, `Vec<T>`, takes `T`s, a spread `*xs` its
                    // elements)
                    let own_vararg = p.vararg && p.ty.trim_start().starts_with("Vec<");
                    let ty = if a.spread { ty.element() } else { ty };
                    let p = &if own_vararg { PInfo { ty: element_ty(&p.ty), ..p.clone() } } else { p.clone() };
                    // (a value of a type of its own to a shared trait object's parameter: the type may implement the
                    // trait — `rememberVectorPainter(…)`, a VectorPainter, to `Icon(painter: Painter)` —, which the
                    // index doesn't say; a parameter of the value's own type still fits better)
                    let may_implement = matches!(ty, Ty::Named(_, _)) && super::expr::Shared::of_rust(&p.ty).is_some();
                    // (WP5: a string isn't a shared trait object — `showSnackbar(message)` beside
                    // `showSnackbar(visuals: SnackbarVisuals)`)
                    let string_to_shared = ty == Ty::String && super::expr::Shared::of_rust(&p.ty).is_some();
                    // (stage 13 WP3) An object or a constructor call of a class not known here (`Start`,
                    // `Detail(id = 7)`: an app's own @Serializable route) isn't a string — `NavHost(nav,
                    // startDestination = Start)` is the typed overload, not the route string's
                    // — nor a value of a concrete type of the API (`NavHost(nav, Profile, …)` isn't the
                    // `graph: NavGraph` overload); a trait object's it may be (an app's `object : Shape`)
                    let object_to_string = ty == Ty::Unknown
                        && object_like(e)
                        && (p.ty() == Ty::String
                            || (matches!(p.ty(), Ty::Named(_, _)) && super::expr::Shared::of_rust(&p.ty).is_none()));
                    if (!compatible(&ty, &p.ty()) || string_to_shared || object_to_string) && !may_implement {
                        score -= 5;
                        mismatched = true;
                    } else if matches!((&ty, &p.ty()), (Ty::Named(x, _), Ty::Named(y, _)) if x == y)
                        // ((stage 14 LISTS) a text to a text's parameter, beside a trait's — `metadata[name]`, the
                        // name's `get(key: String)` beside a typed key's)
                        || ty == Ty::String && p.ty() == Ty::String
                        // ((stage 20, Konrul's) a number to a parameter of its own type, beside one of another
                        // number type: `Color(argb)` of a `Long` is `Color(color: Long)`, not `Color(color: Int)`
                        // with the value checked into an `Int` it doesn't fit)
                        || ty.is_number() && ty == p.ty()
                    {
                        score += 1;
                    }
                }
                if let (Some(l), Some(info)) = (a.value.lambda(), &p.lambda) {
                    let n = l.params.as_ref().map_or(usize::MAX, |ps| ps.len());
                    if n != usize::MAX && n != info.arity() {
                        return None;
                    }
                }
            }
            score += 2;
        }
        Some((score - c.params.len() as i32, mismatched))
    }

    /// Which parameter each argument goes to.
    fn map_args<'e>(&self, c: &Callee, args: &[ArgRef<'e>]) -> Result<Mapping<'e>, String> {
        let n = c.params.len();
        let mut given: Vec<Vec<ArgRef>> = vec![Vec::new(); n];
        let mut order = Vec::new();
        let mut next = 0;
        let last = args.len().checked_sub(1);
        for (k, a) in args.iter().enumerate() {
            let trailing = matches!(a.value, ArgValue::Lambda(_)) && Some(k) == last;
            let at = if let Some(name) = a.name {
                c.params
                    .iter()
                    .position(|p| p.answers_to(&name.name))
                    .ok_or_else(|| format!("no parameter `{}`", name.name))?
            } else if trailing {
                n.checked_sub(1).ok_or("no parameter for the lambda")?
            } else {
                // (keys gathered: `LaunchedEffect(a, b) { }`)
                if next < n && is_keys(&c.params[next]) && !given[next].is_empty() {
                    given[next].push(*a);
                    continue;
                }
                while next < n && !given[next].is_empty() && !c.params[next].vararg {
                    next += 1;
                }
                if next >= n {
                    return Err("too many arguments".into());
                }
                let at = next;
                if !c.params[at].vararg && !is_keys(&c.params[at]) {
                    next += 1;
                }
                at
            };
            if !given[at].is_empty() && !c.params[at].vararg && !is_keys(&c.params[at]) {
                return Err(format!("`{}` given twice", c.params[at].kotlin));
            }
            given[at].push(*a);
            order.push((at, a.name.is_some(), trailing));
        }
        Ok(Mapping { given, order })
    }

    // ---- Writing the call --------------------------------------------------------------------------------------

    /// The call of `c` through `target` with `args` (a generic one's element type `T` bound from the collection it is
    /// given, for its lambdas: [`Gen::type_arg`]).
    fn emit(&mut self, c: &Callee, target: Target, args: &[ArgRef], loc: Loc, kotlin: &str) -> Out {
        // (for the analysis: what the callee's name is)
        let at = self.callee_loc.unwrap_or(loc);
        match c.item {
            Some(item) => self.record_item(at, item),
            None => self.record_ref(at, crate::analysis::Target::Declaration(kotlin.to_string())),
        }
        if c.kompozable {
            self.control.kompozable_calls += 1;
        }
        // (`with(x) { … }`: Kotlin's `T.() -> R`, `x` lent as `&mut T`, is a receiver lambda of `x`'s type)
        let with;
        let c = match (c.item, args.first()) {
            (Some(i), Some(ArgRef { value: ArgValue::Expr(first), .. }))
                if i.krate == "kompoz_runtime" && i.module.starts_with("kt") && i.rust == "with" =>
            {
                let mut w = c.clone();
                receiver_of_self(&mut w, &self.peek_ty(first), "&mut T");
                with = w;
                &with
            }
            _ => c,
        };
        // ((stage 20) a lambda whose receiver is an associated type of a type parameter another argument is given —
        // `install(HttpTimeout) { requestTimeoutMillis = … }`'s `&mut P::Config` —: a receiver lambda of that type's)
        let assoc;
        let c = match self.assoc_receivers(c, args) {
            Some(a) => {
                assoc = a;
                &assoc
            }
            None => c,
        };
        let mapped = self.map_args(c, args).ok();
        // (Kotlin's overload taking its lambdas `crossinline`: they have no suspending twin)
        let crossinline;
        let c = match mapped.as_ref().and_then(|m| self.crossinline_overload(c, m, kotlin)) {
            Some(o) => {
                crossinline = o;
                &crossinline
            }
            None => c,
        };
        let bound = mapped.and_then(|m| {
            self.collection_type_arg(c, &m)
                .map(|t| ("T".to_string(), t))
                .or_else(|| self.direct_type_arg(c, &m))
                .or_else(|| self.held_type_arg(c, &m))
        });
        // ((stage 14 FINAL) the type the call is to have: its result `T`, `Saver<T>` — its lambdas' parameters of it
        // written with it, Rust inferring it only from the arguments after them)
        let from_expected = bound.is_none();
        let bound = bound.or_else(|| self.expected_type_arg(c, loc));
        let from_expected = from_expected && bound.is_some();
        // (a reified type argument a lambda's parameter is of — `entry<Profile> { key -> … }`, its `K` —: the lambda's
        // parameter typed by it)
        let bound = bound.or_else(|| {
            let [t] = self.call_type_tys.last()?.as_slice() else { return None };
            if *t == Ty::Unknown {
                return None;
            }
            let lambda_inputs = c.params.iter().filter_map(|p| p.lambda.as_ref()).flat_map(|l| l.inputs.iter());
            let names: Vec<String> =
                lambda_inputs.map(|i| i.trim().to_string()).filter(|i| is_type_parameter(i)).collect();
            match names.as_slice() {
                [n, rest @ ..] if rest.iter().all(|r| r == n) => Some((n.clone(), t.clone())),
                _ => None,
            }
        });
        let (name, bound) = match bound {
            Some((name, t)) => (name, Some(t)),
            None => ("T".to_string(), None),
        };
        let saved_name = std::mem::replace(&mut self.type_param, name);
        let saved = std::mem::replace(&mut self.type_arg, bound);
        let saved_written = std::mem::replace(&mut self.type_arg_written, from_expected);
        let saved_scope = std::mem::replace(&mut self.layout_scope_callee, layout_scope_of(c));
        let out = self.emit_bound(c, target, args, loc, kotlin);
        self.type_arg_written = saved_written;
        self.type_arg = saved;
        self.type_param = saved_name;
        self.layout_scope_callee = saved_scope;
        out
    }

    /// (stage 20) `c` with its lambdas whose receiver is an associated type of one of its type parameters (`configure:
    /// impl FnOnce(&mut P::Config)`) received by that type, where the argument given to the type parameter's
    /// parameter (`plugin: P`) is of a type the index knows the associated type of (the `assoc-type` record:
    /// `HttpTimeout`'s `HttpClientPlugin::Config`, `HttpTimeoutConfig`): Ktor's `install(HttpTimeout) {
    /// requestTimeoutMillis = … }`. None where it has none.
    fn assoc_receivers(&self, c: &Callee, args: &[ArgRef]) -> Option<Callee> {
        let item = c.item?;
        fn assoc_of(input: &str) -> Option<(&str, &str)> {
            let t = input.trim().strip_prefix("&mut")?.trim();
            let (param, name) = t.split_once("::")?;
            (is_type_parameter(param) && !name.contains(['<', ':'])).then_some((param, name.trim()))
        }
        if !c
            .params
            .iter()
            .filter_map(|p| p.lambda.as_ref())
            .any(|l| l.inputs.first().is_some_and(|i| assoc_of(i).is_some()))
        {
            return None;
        }
        let m = self.map_args(c, args).ok()?;
        let bounds = index::fn_bounds(item);
        let mut out = c.clone();
        let mut changed = false;
        for p in out.params.iter_mut() {
            let Some(l) = p.lambda.as_mut() else { continue };
            let Some((param, name)) =
                l.inputs.first().and_then(|i| assoc_of(i)).map(|(a, b)| (a.to_string(), b.to_string()))
            else {
                continue;
            };
            let (param, name) = (param.as_str(), name.as_str());
            // (the type given to the parameter of type `P`, and the trait bounding `P`)
            let Some(k) = c.params.iter().position(|q| q.ty.trim() == param) else { continue };
            let [ArgRef { value: ArgValue::Expr(e), .. }] = m.given[k].as_slice() else { continue };
            // (its type's, or — a unit struct named as a value, Ktor's plugin object `HttpTimeout` — the type it names)
            let owner = match (self.peek_ty(e).owner(), &e.kind) {
                (Some(o), _) => o.to_string(),
                (None, ExprKind::Name(n)) if is_pascal(&n.name) && !self.is_local(&n.name) => {
                    index::rust_type(&n.name).unwrap_or(&n.name).to_string()
                }
                _ => continue,
            };
            let trait_ = bounds
                .iter()
                .find(|(t, _)| *t == param)
                .map(|(_, b)| b.split('+').next().unwrap_or("").trim().rsplit("::").next().unwrap_or("").trim())
                .unwrap_or("");
            let Some(target) = index::assoc_type(&owner, trait_, name) else { continue };
            l.inputs[0] = format!("&mut {target}");
            l.receiver = Some(target.to_string());
            l.receiver_value = Some(Ty::named(target));
            changed = true;
        }
        changed.then_some(out)
    }

    /// `c` as Kotlin's overload a call is (mapped as `m`) when that one takes its lambdas `crossinline`: an argument's
    /// type, known, is one only the function takes where its suspending twin takes fewer ([`index::TwinBound`]:
    /// `withStyle(ParagraphStyle)`, `with_style_async` taking a `SpanStyle`), so its lambdas have no twin, a suspending
    /// call in one an error saying so, as Kotlin's. (An argument of a type not known goes to the twin: its bound
    /// tells, rustc's error.)
    fn crossinline_overload(&self, c: &Callee, m: &Mapping, kotlin: &str) -> Option<Callee> {
        let item = c.item.filter(|i| i.has(index::flags::ASYNC_TWIN))?;
        let mut given = Vec::new();
        let mut suspending = vec![Vec::new()];
        for b in index::twin_bounds(item) {
            let k = c.params.iter().position(|p| p.rust == b.param)?;
            let [ArgRef { value: ArgValue::Expr(e), .. }] = m.given[k].as_slice() else { continue };
            let ty = self.peek_ty(e);
            let Some(name) = ty.owner().filter(|n| b.crossinline.contains(n)) else { continue };
            given.push(index::kotlin_type(name).to_string());
            // (each overload whose lambda may suspend: the twin's types where the call gives these)
            suspending = suspending
                .iter()
                .flat_map(|s| {
                    b.suspending.iter().map(move |t| {
                        let mut s = s.clone();
                        s.push(index::kotlin_type(t).to_string());
                        s
                    })
                })
                .collect();
        }
        if given.is_empty() {
            return None;
        }
        let overload = Crossinline {
            overload: format!("{kotlin}({})", given.join(", ")),
            suspending: suspending.iter().map(|s| format!("{kotlin}({})", s.join(", "))).collect(),
        };
        let mut c = c.clone();
        for l in c.params.iter_mut().filter_map(|p| p.lambda.as_mut()).filter(|l| l.twin) {
            l.twin = false;
            l.crossinline = Some(overload.clone());
        }
        Some(c)
    }

    /// A generic callee's type parameter given as a value (`AnimatedContent(targetState: S, …)`), and the type of the
    /// argument given to it, known: what its lambdas' `&S` are, written out where a closure made a trait object
    /// can't take it from where it goes (`contentKey = { … }`).
    fn direct_type_arg(&self, c: &Callee, m: &Mapping) -> Option<(String, Ty)> {
        c.params.iter().enumerate().find_map(|(k, p)| {
            let t = p.ty.trim();
            if !is_type_parameter(t) || m.given[k].len() != 1 {
                return None;
            }
            match m.given[k][0].value {
                ArgValue::Expr(e) => Some((t.to_string(), self.peek_ty(e))).filter(|(_, ty)| *ty != Ty::Unknown),
                ArgValue::Lambda(_) | ArgValue::Sam { .. } => None,
            }
        })
    }

    /// (stage 16 K3) A generic callee's type parameter a parameter's type holds (`state: ChipTextFieldState<T>`), and
    /// the type of the argument given to it, of that type and known (`ChipTextFieldState<TagChip>`): what its lambdas'
    /// parameters of `T` are (`chipLeadingIcon = { chip -> chip.tint }`), as Kotlin infers `T` from the argument.
    fn held_type_arg(&self, c: &Callee, m: &Mapping) -> Option<(String, Ty)> {
        c.params.iter().enumerate().find_map(|(k, p)| {
            let t = plain_type_text(&p.ty);
            let t = t.trim().trim_start_matches("impl ").trim_start_matches('&').trim();
            let (outer, inner) = t.strip_suffix('>')?.split_once('<')?;
            let inner = inner.trim();
            if !is_type_parameter(inner) || m.given[k].len() != 1 {
                return None;
            }
            let ArgValue::Expr(e) = m.given[k][0].value else { return None };
            match self.peek_ty(e) {
                Ty::Named(n, a)
                    if n == outer.trim().rsplit("::").next().unwrap_or("") && a.len() == 1 && !a[0].is_vague() =>
                {
                    Some((inner.to_string(), a[0].clone()))
                }
                _ => None,
            }
        })
    }

    /// A generic callee's type parameter its result is (`T`) or holds (`Saver<T>`), bound by the type the call at
    /// `loc` is to have ([`Gen::expected`]: taken by the first call there whose result fits it).
    fn expected_type_arg(&mut self, c: &Callee, loc: Loc) -> Option<(String, Ty)> {
        let (at, want) = self.expected.clone()?;
        if loc.start.offset < at.start.offset || loc.end.offset > at.end.offset || want.is_vague() {
            return None;
        }
        let ret = plain_type_text(c.item?.ret);
        let ret = ret.trim();
        let bound = if is_type_parameter(ret) {
            Some((ret.to_string(), want))
        } else {
            let (outer, inner) = ret.strip_suffix('>')?.split_once('<')?;
            match &want {
                Ty::Named(n, a) if n == outer.trim() && is_type_parameter(inner) && a.len() == 1 => {
                    Some((inner.trim().to_string(), a[0].clone()))
                }
                _ => None,
            }
        };
        if bound.is_some() {
            self.expected = None;
        }
        bound
    }

    /// The element type of the collection a generic callee's `T` comes from (`items: impl LazyListItems<T>`, `Vec<T>`,
    /// `&[T]`, `impl IntoIterator<Item = T>`), as the argument given to it is known.
    fn collection_type_arg(&self, c: &Callee, m: &Mapping) -> Option<Ty> {
        c.params.iter().enumerate().find_map(|(k, p)| {
            let t = plain_type_text(&p.ty);
            let collection_of_t =
                t.contains("<T>") || t.contains("=T>") || t.starts_with("&[T]") || t.starts_with("[T]");
            if !collection_of_t || m.given[k].len() != 1 {
                return None;
            }
            match m.given[k][0].value {
                ArgValue::Expr(e) => Some(self.peek_ty(e).element()).filter(|t| *t != Ty::Unknown),
                ArgValue::Lambda(_) | ArgValue::Sam { .. } => None,
            }
        })
    }

    fn emit_bound(&mut self, c: &Callee, target: Target, args: &[ArgRef], loc: Loc, kotlin: &str) -> Out {
        let span = self.span(loc);
        if let Some((own, links)) = split_chain(c, args)
            && !links.is_empty()
        {
            return self.chain_call(c, target, &own, &links, loc, kotlin);
        }
        let m = match self.map_args(c, args) {
            Ok(m) => m,
            Err(e) => {
                self.error(loc, format!("`{kotlin}`: {e}"));
                return Out::plain(quote_spanned!(span=> ::core::unreachable!()), Ty::Unknown);
            }
        };
        // Through the builder unless the call gives what its plain form takes (the parameters without a default, in
        // order, none named out of order).
        let required: Vec<usize> = (0..c.params.len()).filter(|k| c.params[*k].default == PDefault::None).collect();
        let given_set: Vec<usize> = (0..c.params.len()).filter(|k| !m.given[*k].is_empty()).collect();
        let in_order = m.order.windows(2).all(|w| w[0].0 < w[1].0);
        let pascal_path = matches!(&target, Target::Path(_, name) if is_pascal(name));
        let builder = c.builder && !(given_set == required && in_order);
        let missing_kotlin =
            c.params.iter().enumerate().any(|(k, p)| m.given[k].is_empty() && matches!(p.default, PDefault::Kotlin(_)));
        // (a callee with a `#[memoized]` parameter: `#[kompozable]` rewrites its calls whatever their arguments,
        // memoizing the closure — `LocalX providesComputed { … }` —, so it captures for it)
        let memoized = c.item.is_some_and(|i| i.has(crate::index::flags::MEMOIZED));
        let rewritten = (builder && !(missing_kotlin && !c.builder))
            || (pascal_path && self.fun.kompozable)
            || (memoized && self.fun.kompozable);
        let transform_wraps = rewritten && self.fun.kompozable;
        let call_label = kotlin.to_string();
        // (whether a lambda given to it suspends: told by the lambdas written below)
        let outer_inline = std::mem::replace(&mut self.inline_async, false);
        let plain_before = self.plain_twin_lambdas.len();
        let mut vals = self.call_args(c, args, &m, builder, pascal_path, transform_wraps, &call_label, loc, kotlin);
        // (a lambda in it suspends: Kotlin's inline function's, whose suspending twin takes it, awaited)
        let twin = std::mem::replace(&mut self.inline_async, outer_inline);
        // (the twin takes each of its lambdas as an async closure: one of its own that doesn't suspend too — Kotlin's
        // `withTransform({ … }) { delay(1) }` —, written again so; what the first writing reported stands)
        let lambdas: Vec<Loc> = args.iter().filter_map(|a| a.value.lambda()).map(|l| l.loc).collect();
        let plain_own = self.plain_twin_lambdas[plain_before..].iter().any(|l| lambdas.contains(l));
        self.plain_twin_lambdas.truncate(plain_before);
        if twin && plain_own {
            let forced = self.force_async.len();
            self.force_async.extend(lambdas);
            vals = self.quiet(|me| {
                let outer = std::mem::replace(&mut me.inline_async, false);
                let vals = me.call_args(c, args, &m, builder, pascal_path, transform_wraps, &call_label, loc, kotlin);
                me.inline_async = outer;
                vals
            });
            self.force_async.truncate(forced);
        }
        // A method of a scope taken `&mut` whose arguments read the scope (`drawRect(…, size = Size(size.width, …))`):
        // the arguments first, in order (as Kotlin evaluates them), then the call, which borrows the scope.
        // (and so for a scope lent `&mut` as a member extension's extension receiver: `painter.draw(&mut *scope,
        // scope.size(), …)`)
        let mut hoisted = TokenStream::new();
        let scope_mut = c.item.is_some_and(|i| i.receiver == Receiver::RefMut);
        let lent_mut = match &target {
            Target::Method(r) | Target::MethodFirst(r, _) if scope_mut => Some(r.to_string()),
            Target::MethodFirst(_, first) if first.to_string().starts_with("& mut") => {
                first.clone().into_iter().last().map(|t| t.to_string())
            }
            _ => None,
        };
        if let Some(recv) = lent_mut {
            let reads = |v: &TokenStream| v.clone().into_iter().any(|t| mentions(&t, &recv));
            // (a closure — a lambda default filled in, `popUpTo<T>()`'s `{}` — reads nothing until called: hoisted, it
            // would lose the higher-ranked type its parameter takes)
            let closure = |v: &TokenStream| v.to_string().trim_start().starts_with('|');
            if vals.iter().any(|(_, v, lambda)| !lambda && !closure(v) && reads(v)) {
                for (_, v, lambda) in vals.iter_mut() {
                    if *lambda || closure(v) {
                        continue;
                    }
                    let t = self.fresh("a", span);
                    hoisted.extend(quote_spanned!(span=> let #t = #v;));
                    *v = quote!(#t);
                }
            }
        }
        // ((stage 20) Kotlin's block of the builder the call gives, the last parameter's when given: `.apply(block)` on
        // the call's value, before it is awaited — Ktor's `client.get(url) { header(…) }`)
        let applied = match c.params.last() {
            Some(p) if p.default == PDefault::Applied && m.given.last().is_some_and(|g| !g.is_empty()) => {
                let (_, block, _) = vals.pop().expect("the block's value, written last");
                let name = ident(&p.rust, span);
                quote_spanned!(span=> .#name(#block))
            }
            _ => quote!(),
        };
        let vals: Vec<TokenStream> = vals
            .into_iter()
            .map(|(n, v, _)| match n {
                Some(n) => quote_spanned!(span=> #n = #v),
                None => v,
            })
            .collect();
        let await_ = if twin {
            self.awaited(None, loc)
        } else if c.suspend {
            if !self.in_async {
                self.error(
                    loc,
                    format!(
                        "`{kotlin}` suspends: call it from a coroutine (`LaunchedEffect`, `launch`, a `suspend fun`)"
                    ),
                );
            }
            self.awaited(Some(kotlin), loc)
        } else {
            quote!()
        };
        // (the suspending twin: `<name>_async`, beside it)
        let rust = if twin { format!("{}_async", c.rust) } else { c.rust.clone() };
        // (a callee taking its type arguments only as a turbofish: `to_route::<Detail>()`; a builder's method call too, the
        // macros passing a method's to its builder's entry — `kompozable_of::<Start>(deep_links = …) { … }`)
        let fish = match self.call_type_args.last() {
            Some(t)
                if !t.is_empty()
                    && (!c.builder || matches!(target, Target::Method(_)))
                    && c.item.is_some_and(|i| i.has(crate::index::flags::TURBOFISH)) =>
            {
                quote_spanned!(span=> ::<#(#t),*>)
            }
            _ => quote!(),
        };
        let await_ = quote!(#applied #await_);
        let ts = match target {
            Target::Path(p, _) => {
                let p = if twin { renamed_last(p, &rust) } else { p };
                quote_spanned!(span=> #p #fish(#(#vals),*) #await_)
            }
            Target::Method(r) => {
                // (a plain method of a name another type's `#[named]` method has — Canvas's `drawRect(rect, paint)`
                // beside DrawScope's —: raw, which the macros leave as it is, not taking it for that one's builder)
                let name = match c.item {
                    Some(i) if !c.builder && !i.has(crate::index::flags::NAMED) && named_method(&rust) => {
                        proc_macro2::Ident::new_raw(&rust, span)
                    }
                    _ => ident(&rust, span),
                };
                quote_spanned!(span=> #r.#name #fish(#(#vals),*) #await_)
            }
            Target::Ufcs(t, r) => {
                let name = ident(&rust, span);
                quote_spanned!(span=> #t::#name #fish(#r #(, #vals)*) #await_)
            }
            Target::MethodFirst(r, first) => {
                let name = ident(&rust, span);
                quote_spanned!(span=> #r.#name #fish(#first #(, #vals)*) #await_)
            }
        };
        // ((stage 20) a `Result` of a Kotlin exception: its value, the error thrown — Ktor's `body<T>()` —, the call's
        // type its value's already, `Callee::ret`)
        let ts = match c.item {
            Some(i) if throws(&Ty::from_rust(call_ret(i))) => {
                let kt = self.kt(span);
                quote_spanned!(span=> #kt::or_throw(#ts))
            }
            _ => ts,
        };
        let ts = if hoisted.is_empty() { ts } else { quote_spanned!(span=> { #hoisted #ts }) };
        let ts = self.identified(ts, loc, keeps_state(c));
        let ret = if c.kompozable && c.ret == Ty::Unknown { Ty::Unit } else { c.ret.clone() };
        Out::plain(ts, ret)
    }

    /// The arguments of a call of `c` (mapped as `m`), each as its name when named, its value, and whether it is a
    /// lambda: in the order written through the builder (`builder`), else each parameter's in order, its default
    /// where the call leaves it out.
    #[allow(clippy::too_many_arguments)]
    fn call_args(
        &mut self,
        c: &Callee,
        args: &[ArgRef],
        m: &Mapping,
        builder: bool,
        pascal_path: bool,
        transform_wraps: bool,
        call_label: &str,
        loc: Loc,
        kotlin: &str,
    ) -> Vec<(Option<proc_macro2::Ident>, TokenStream, bool)> {
        // Each argument: its name when named, its value, whether it is a lambda.
        let mut vals: Vec<(Option<proc_macro2::Ident>, TokenStream, bool)> = Vec::new();
        let span = self.span(loc);
        // ((stage 16 K4) a back stack of `NavKey`s where the call's `T` is `Any`: seen as one of `Any`)
        let widened = self.back_stack_of_any(c, m);
        let widen = |at: usize, v: TokenStream| -> TokenStream {
            if widened == Some(at) { quote_spanned!(span=> nav_keys_as_any(#v)) } else { v }
        };
        if builder && c.builder {
            for (k, p) in c.params.iter().enumerate() {
                if m.given[k].is_empty() && p.default == PDefault::None && !p.vararg {
                    self.error(loc, format!("`{kotlin}` needs `{}`", p.kotlin));
                }
            }
            // In the order written; named ones by their Rust names (a positional one after a named one too: the
            // builder counts positions among the positional ones).
            let mut named_any = false;
            for (written, a) in args.iter().enumerate() {
                let (at, named, _) = m.order[written.min(m.order.len() - 1)];
                let p = &c.params[at];
                if m.given[at].len() > 1 && m.given[at][0].loc != a.loc {
                    continue;
                }
                let v = if m.given[at].len() > 1 {
                    let all: Vec<&ArgRef> = m.given[at].iter().collect();
                    self.with_label(call_label, |me| me.many_value(&all, p, span))
                } else {
                    self.with_label(call_label, |me| me.arg_value(a, Some(p), transform_wraps))
                };
                let v = widen(at, v);
                let lambda = a.value.is_lambda();
                let last_param = at + 1 == c.params.len();
                let position_ok = !named && !named_any && at == written && !(lambda && !last_param);
                let future = lambda && p.lambda.as_ref().is_some_and(|l| l.kind == crate::index::LambdaKind::Future);
                if position_ok && !future {
                    vals.push((None, v, lambda));
                } else {
                    vals.push((Some(ident(&p.rust, self.span(a.loc))), v, lambda));
                    named_any = true;
                }
            }
            // (make sure the macro rewrites it: a lowercase call needs a named argument)
            if !named_any
                && !pascal_path
                && let Some(last) = vals.last_mut()
            {
                let at = m.order.last().map(|o| o.0).unwrap_or(0);
                last.0 = Some(ident(&c.params[at].rust, span));
            }
        } else {
            // (the parameter of the last value written: a lambda there for a parameter before the last is named, as
            // the macro rewriting the call takes a last unnamed closure for the last parameter — Kotlin's trailing
            // lambda —: `InputChip(selected, onClick, label = { … })` leaving the rest to their defaults)
            let mut last_written = None;
            // (WP8: a parameter left to the builder's default before one written: the macro rewriting the call counts
            // positions among all the parameters, so what comes after is named —
            // `NavigationSuiteScaffoldLayout(navigationSuite = bar, navigationSuiteType = t, content = body)` past its
            // defaulted `state`, `content` a lambda value rather than one written there)
            let mut skipped_builder_default = false;
            for (k, p) in c.params.iter().enumerate() {
                if m.given[k].is_empty() {
                    match &p.default {
                        PDefault::Kotlin(text) => vals.push((None, self.kotlin_default(text, p, loc), false)),
                        PDefault::Builder => skipped_builder_default = true,
                        // ((stage 20) Kotlin's block of the builder the call gives, not given: nothing)
                        PDefault::Applied => {}
                        PDefault::None if p.vararg => vals.push((None, self.many_value(&[], p, span), false)),
                        PDefault::None => {
                            self.error(loc, format!("`{kotlin}` needs `{}`", p.kotlin));
                        }
                    }
                    continue;
                }
                let v = if m.given[k].len() > 1 || p.vararg || is_keys(p) && m.given[k].len() != 1 {
                    let all: Vec<&ArgRef> = m.given[k].iter().collect();
                    self.with_label(call_label, |me| me.many_value(&all, p, span))
                } else {
                    let a = m.given[k][0];
                    self.with_label(call_label, |me| me.arg_value(&a, Some(p), transform_wraps))
                };
                let v = widen(k, v);
                let lambda = m.given[k].iter().any(|a| a.value.is_lambda());
                // (a lambda written for the last parameter is the macro's trailing closure as it is)
                let trailing = lambda && k + 1 == c.params.len();
                let name = (transform_wraps && c.builder && skipped_builder_default && !trailing)
                    .then(|| ident(&p.rust, span));
                vals.push((name, v, lambda));
                last_written = Some(k);
            }
            // ((stage 14 LISTS) a method's too: the macro rewrites one whose receiver's type it can't tell by its name
            // — `item(…)` of a NavigationSuiteScope in a `forEach` lambda, LazyListScope's taking fewer —, its last
            // closure then the last parameter's)
            let method = c.item.is_some_and(|i| i.kind == Kind::Method);
            if (transform_wraps || method)
                && c.builder
                && let (Some(k), Some(last)) = (last_written, vals.last_mut())
                && last.2
                && k + 1 < c.params.len()
            {
                last.0 = Some(ident(&c.params[k].rust, span));
            }
        }
        vals
    }

    /// (stage 16 K4) The parameter of a back stack (`backStack: List<T>`, Rust's `impl BackStackList<T>`) given a list of
    /// `NavKey`s where the call's other arguments make its `T` Kotlin's `Any` — `NavDisplay(backStack, sceneStrategies =
    /// listOf(AnimatedBottomSheetSceneStrategy()))`, the strategy a `SceneStrategy<Any>`: Kotlin infers `T = Any`, its
    /// `List<NavKey>` a `List<Any>` by `List<out E>`'s covariance —: the back stack is given seen as one of `Any`
    /// (navigation3's `nav_keys_as_any`, the same back stack).
    fn back_stack_of_any(&mut self, c: &Callee, m: &Mapping) -> Option<usize> {
        let at = c.params.iter().position(|p| plain_type_text(&p.ty).contains("BackStackList<T>"))?;
        let ArgValue::Expr(e) = m.given.get(at)?.first()?.value else { return None };
        let elem = self.peek_ty(e).element();
        let nav_key = |t: &Ty| match t {
            Ty::Named(n, a) if n == "Rc" => {
                matches!(a.as_slice(), [Ty::Named(k, _)] if k.trim_start_matches("dyn") == "NavKey")
            }
            Ty::Named(n, _) => n == "NavKey",
            _ => false,
        };
        if !nav_key(&elem) {
            return None;
        }
        for (k, p) in c.params.iter().enumerate() {
            if k == at {
                continue;
            }
            // (the traits of `T` its type has: `Vec<Rc<dyn SceneStrategy<T>>>`)
            let text = plain_type_text(&p.ty);
            let traits: Vec<String> = text
                .split("dyn")
                .skip(1)
                .filter_map(|s| {
                    let name: String = s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    s[name.len()..].starts_with("<T>").then_some(name)
                })
                .collect();
            if traits.is_empty() {
                continue;
            }
            for a in &m.given[k] {
                let ArgValue::Expr(e) = a.value else { continue };
                let t = self.peek_ty(e);
                let t = match &t {
                    Ty::List(x) => (**x).clone(),
                    t => match t.element() {
                        Ty::Unknown => t.clone(),
                        e => e,
                    },
                };
                if traits.iter().any(|tr| self.of_api_trait_of_any(&t, tr)) {
                    return Some(at);
                }
            }
        }
        None
    }

    /// Whether a value of `t` is one of the API's trait `tr` of Kotlin's `Any` (`SceneStrategy<Any>`): its trait object,
    /// or a class of the user's implementing it so.
    fn of_api_trait_of_any(&self, t: &Ty, tr: &str) -> bool {
        match t.non_null() {
            Ty::Named(n, a) if n == "Rc" => matches!(a.as_slice(), [Ty::Named(k, x)]
                if k.trim_start_matches("dyn") == tr && x.first().is_some_and(super::hierarchy::is_any)),
            Ty::Named(n, _) => self.decl_of(&n).is_some_and(|d| {
                self.ancestors(&d).iter().any(|a| {
                    matches!(&a.kind, super::hierarchy::SuperKind::Api(x) if x == tr)
                        && a.args.first().and_then(|t| t.simple_name()).as_deref() == Some("Any")
                })
            }),
            _ => false,
        }
    }

    /// A call of what gives a builder of the rest of its arguments by name (`detectTapGestures(onTap = { … })` →
    /// `detect_tap_gestures().on_tap(…)`, `detectDragGestures(onDragStart = { … }, onDrag = { … })` →
    /// `detect_drag_gestures(…).on_drag_start(…)`, awaited in a coroutine: Kotlin's suspending detectors): the call
    /// with its own arguments (`own`), then the builder's methods with theirs (`links`).
    fn chain_call(
        &mut self,
        c: &Callee,
        target: Target,
        own: &[ArgRef],
        links: &[(ArgRef, &'static crate::index::Item)],
        loc: Loc,
        kotlin: &str,
    ) -> Out {
        let span = self.span(loc);
        let name = ident(&c.rust, span);
        let mut ts = match target {
            _ if !c.params.is_empty() => self.emit(c, target, own, loc, kotlin).ts,
            Target::Path(p, _) => quote_spanned!(span=> #p()),
            Target::Method(r) => quote_spanned!(span=> #r.#name()),
            Target::Ufcs(t, r) => quote_spanned!(span=> #t::#name(#r)),
            Target::MethodFirst(r, first) => quote_spanned!(span=> #r.#name(#first)),
        };
        for &(a, m) in links {
            let p = Callee::from_item(m).params.remove(0);
            let label = a.name.map(|n| n.name.clone()).unwrap_or_default();
            let v = self.with_label(&label, |me| me.arg_value(&a, Some(&p), false));
            let mi = ident(m.rust, self.span(a.loc));
            ts = quote_spanned!(span=> #ts.#mi(#v));
        }
        if self.in_async {
            let a = self.awaited(Some(kotlin), loc);
            ts = quote_spanned!(span=> #ts #a);
        }
        Out::plain(ts, Ty::Unit)
    }

    /// Writes `f` with the call's name as the label its lambdas have (`return@forEach`, `this@Canvas`).
    fn with_label<T>(&mut self, label: &str, f: impl FnOnce(&mut Self) -> T) -> T {
        self.call_labels.push(label.to_string());
        let out = f(self);
        self.call_labels.pop();
        out
    }

    /// `v` (argument `a`'s value) as the shared trait object `shared` names, if it is one of a concrete type.
    fn shared_value(&mut self, v: TokenStream, a: &ArgRef, shared: Option<&str>, span: Span) -> TokenStream {
        let Some(shared) = shared else { return v };
        let concrete = match a.value {
            ArgValue::Expr(e) => match self.peek_ty(e) {
                Ty::Named(n, _) => !matches!(n.as_str(), "Arc" | "Rc" | "Box") && trait_object(&n).is_none(),
                // (of a type the index doesn't know — a Kotlin class's Rust twin —: an object's name or a
                // constructor's call, `Home`, `Detail(42)`, is one of its values)
                Ty::Unknown => match &e.kind {
                    ExprKind::Name(n) => is_pascal(&n.name),
                    ExprKind::Call { callee, .. } => matches!(&callee.kind, ExprKind::Name(n) if is_pascal(&n.name)),
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        };
        if !concrete {
            return v;
        }
        let Some(ty) = self.written_type(shared, span) else { return v };
        // (made a shared pointer already — a parameter of the trait's object given it —: only coerced)
        let text: String = v.to_string().split_whitespace().collect();
        if text.starts_with("::std::rc::Rc::new(") || text.starts_with("::std::sync::Arc::new(") {
            let f = self.fresh("shared", span);
            return quote_spanned!(span=> { let #f: #ty = #v; #f });
        }
        let made = if plain_type_text(shared).starts_with("Arc") {
            quote_spanned!(span=> ::std::sync::Arc::new(#v))
        } else {
            quote_spanned!(span=> ::std::rc::Rc::new(#v))
        };
        let f = self.fresh("shared", span);
        quote_spanned!(span=> { let #f: #ty = #made; #f })
    }

    /// (stage 19) A vararg's element of Kotlin's `Any` or `Any?` (an app's Rust function's `vararg args: Any?`, a
    /// `Vec<Option<Rc<dyn KtObject>>>`) given a value of a type of its own (`1`, `"iki"`, `null`, a class's): its
    /// shared object (in `Some` for `Any?`), as a Kotlin function's `Any?` parameter takes it. None for another.
    fn any_element(&mut self, a: &ArgRef, el: &PInfo, span: Span) -> Option<TokenStream> {
        let ArgValue::Expr(e) = a.value else { return None };
        let to = el.ty();
        if a.spread || !super::hierarchy::is_any(&to.non_null()) {
            return None;
        }
        if matches!(e.kind, ExprKind::Null) {
            return to.is_nullable().then(|| quote_spanned!(span=> ::core::option::Option::None));
        }
        let from = self.peek_ty(e);
        if from == Ty::Unknown || !self.coerces(&from, &to) {
            return None;
        }
        let v = self.value(e);
        Some(self.coerce(v, &from, &to, span))
    }

    /// (stage 20) The app's struct of Kotlin's properties `rec` as Kotlin's data class: built (`base` none) — a struct
    /// literal of the fields given, named or in order, the rest the struct's `Default`'s (none: an error naming what is
    /// missing) — or `base` copied with the fields given changed (`copy`).
    fn record_value(&mut self, rec: &'static crate::index::Item, base: Option<Out>, args: &[ArgRef], loc: Loc) -> Out {
        let span = self.span(loc);
        let ps: Vec<PInfo> = rec.params.iter().map(super::resolve::param_of_item).collect();
        let mut given: Vec<Option<TokenStream>> = vec![None; ps.len()];
        let mut next = 0;
        for a in args {
            let at = match a.name {
                Some(an) => match ps.iter().position(|p| p.kotlin == an.name) {
                    Some(k) => k,
                    None => {
                        self.error(a.loc, format!("`{}` has no property `{}`", rec.kotlin, an.name));
                        continue;
                    }
                },
                None => {
                    next += 1;
                    if next > ps.len() {
                        self.error(a.loc, format!("`{}` has {} properties", rec.kotlin, ps.len()));
                        continue;
                    }
                    next - 1
                }
            };
            if given[at].is_some() {
                self.error(a.loc, format!("`{}` is given twice", ps[at].kotlin));
                continue;
            }
            given[at] = Some(self.arg_value(a, Some(&ps[at]), false));
        }
        let ty = Ty::named(rec.rust);
        let fields: Vec<(proc_macro2::Ident, TokenStream)> =
            given.iter().zip(&ps).filter_map(|(v, p)| v.as_ref().map(|v| (ident(&p.rust, span), v.clone()))).collect();
        if let Some(b) = base {
            let r = self.finish(b, Want::default(), loc);
            let c = self.fresh("copy", span);
            let sets = fields.iter().map(|(f, v)| quote_spanned!(span=> #c.#f = #v;));
            return Out::plain(
                quote_spanned!(span=> { let mut #c = ::core::clone::Clone::clone(&#r); #(#sets)* #c }),
                ty,
            );
        }
        let missing: Vec<String> = ps
            .iter()
            .zip(&given)
            .filter(|(p, v)| v.is_none() && p.default == PDefault::None)
            .map(|(p, _)| format!("`{}`", p.kotlin))
            .collect();
        if !missing.is_empty() {
            self.error(
                loc,
                format!(
                    "`{}` needs {} (its struct has no `Default` to take the properties left out from)",
                    rec.kotlin,
                    missing.join(", ")
                ),
            );
        }
        let t = ident(rec.rust, span);
        let mut parts: Vec<TokenStream> = fields.iter().map(|(f, v)| quote_spanned!(span=> #f: #v)).collect();
        if given.iter().any(Option::is_none) && missing.is_empty() {
            parts.push(quote_spanned!(span=> ..::core::default::Default::default()));
        }
        Out::plain(quote_spanned!(span=> #t { #(#parts),* }), ty)
    }

    /// Several arguments to one parameter: a vararg's array (`[a, b]`, `&[a, b]` for a slice), keys' tuple.
    fn many_value(&mut self, all: &[&ArgRef], p: &PInfo, span: Span) -> TokenStream {
        if is_keys(p) {
            return self.keys_tuple(all, span);
        }
        let p = &PInfo { ty: without_lifetimes(&p.ty), ..p.clone() };
        let el = PInfo { ty: element_ty(&p.ty), vararg: false, ..p.clone() };
        // ((stage 20) none given to a vararg of an iterable of a known type: an empty list of that type —
        // `FileKitType.File()`, its `impl IntoIterator<Item = impl Into<String>>` an empty `Vec<String>` —, not `[]`
        // of an element type Rust can't infer)
        if all.is_empty() && p.vararg && p.ty.trim_start().starts_with("impl IntoIterator") {
            let el = el.ty.replace(' ', "");
            let known = el.strip_prefix("implInto<").and_then(|r| r.strip_suffix('>')).unwrap_or(&el);
            // (not of a type parameter, `(K, V)`'s: what the call's context infers)
            let generic = known.split(|c: char| !c.is_alphanumeric()).any(|w| {
                !w.is_empty() && w.len() <= 2 && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            });
            if !generic
                && !known.starts_with("impl")
                && let Some(t) = self.written_type(known, span)
            {
                return quote_spanned!(span=> ::std::vec::Vec::<#t>::new());
            }
        }
        // ((stage 19) an array given a vararg by name, `parts = arrayOf("p", "q")`: Kotlin spreads it, as `*` would)
        // ((stage 20) a list given to a vararg Rust takes as any iterable, `FileKitType.File(listOf<String>())`, by
        // name or not: its elements, the list as it is — Rust's iterable is what Kotlin's spread makes)
        let iterable = p.ty.trim_start().starts_with("impl IntoIterator");
        if let [a] = all
            && p.vararg
            && iterable
            && !a.spread
            && matches!(a.value, ArgValue::Expr(e) if self.peek_ty(e).is_list_like())
        {
            return self.many_value(&[&ArgRef { spread: true, ..**a }], p, span);
        }
        if let [a] = all
            && p.vararg
            && a.name.is_some()
            && !a.spread
            && matches!(a.value, ArgValue::Expr(e) if self.peek_ty(e).is_list_like())
        {
            return self.many_value(&[&ArgRef { spread: true, ..**a }], p, span);
        }
        // ((stage 14 WPB) a spread among them, `*more`: its elements in its place, the arguments in their order)
        if all.iter().any(|a| a.spread) {
            let v = self.fresh("va", span);
            let mut steps = Vec::new();
            for a in all {
                if a.spread
                    && let ArgValue::Expr(e) = a.value
                {
                    let xs = self.value(e);
                    steps.push(quote_spanned!(span=> ::core::iter::Extend::extend(&mut #v, #xs);));
                } else {
                    let x = self.arg_value(a, Some(&el), false);
                    steps.push(quote_spanned!(span=> #v.push(#x);));
                }
            }
            let made = quote_spanned!(span=> { let mut #v = ::std::vec::Vec::new(); #(#steps)* #v });
            return if p.ty.trim_start().starts_with("&[") { quote_spanned!(span=> &#made) } else { made };
        }
        // ((stage 14 WPB) the file's own function's vararg: a `Vec`)
        if p.vararg && p.ty.trim_start().starts_with("Vec<") {
            // ((stage 18 E) each made the API's shared trait object where it takes those)
            let shared = shared_object(&el.ty);
            let vals: Vec<TokenStream> = all
                .iter()
                .map(|a| {
                    if let Some(v) = self.any_element(a, &el, span) {
                        return v;
                    }
                    let v = self.arg_value(a, Some(&el), false);
                    self.shared_value(v, a, shared.as_deref(), span)
                })
                .collect();
            return quote_spanned!(span=> ::std::vec![#(#vals),*]);
        }
        // (a collection's elements of one type as Kotlin infers it: `listOf(null, Icons.Outlined.Info)` a list of
        // `ImageVector?`, its value given in `Some`; a list of lists too, and a declared type told — `val icons:
        // List<List<ImageVector?>> = listOf(listOf(null, null), listOf(a, b))`)
        let collection = matches!(
            self.call_labels.last().map(String::as_str),
            Some(
                "listOf"
                    | "mutableListOf"
                    | "arrayListOf"
                    | "arrayOf"
                    | "setOf"
                    | "mutableSetOf"
                    | "hashSetOf"
                    | "linkedSetOf"
            )
        );
        let expected = self.expected_elem.take();
        // (Kotlin's values of an interface — a vararg's `NavKey`s, a list's `SceneStrategy`s —: each concrete one made the
        // shared trait object Rust holds them as)
        let shared = if collection { self.shared_elem.take() } else { shared_object(&el.ty) };
        // ((stage 14 WPD) a generic vararg given values of several of the user's classes: of the API interface they
        // share, its shared trait object — Kotlin's `T` inferred as their common supertype; a list's too, `listOf(parent,
        // article)`)
        let shared = shared.or_else(|| {
            let generic = el.ty.trim().len() == 1 && el.ty.trim().chars().all(|c| c.is_ascii_uppercase());
            if !generic {
                return None;
            }
            let tys: Vec<Ty> = all
                .iter()
                .filter_map(|a| match a.value {
                    ArgValue::Expr(e) => Some(self.peek_ty(e)),
                    _ => None,
                })
                .collect();
            // ((stage 14 FINAL-T) the user's interface they all are first, the nearest: `listOf(Home, User)`)
            let t = self.common_user_interface(&tys).or_else(|| self.common_api_interface(&tys))?;
            Some(match trait_object(&t) {
                Some("Arc") => format!("Arc<dyn {t}>"),
                _ => format!("Rc<dyn {t}>"),
            })
        });
        if !collection {
            let vals: Vec<TokenStream> = all
                .iter()
                .map(|a| {
                    if let Some(v) = self.any_element(a, &el, span) {
                        return v;
                    }
                    let v = self.arg_value(a, Some(&el), false);
                    self.shared_value(v, a, shared.as_deref(), span)
                })
                .collect();
            return if p.ty.trim_start().starts_with("&[") {
                quote_spanned!(span=> &[#(#vals),*])
            } else {
                quote_spanned!(span=> [#(#vals),*])
            };
        }
        let exprs: Vec<Option<&Expr>> = all
            .iter()
            .map(|a| match a.value {
                ArgValue::Expr(e) => Some(e),
                _ => None,
            })
            .collect();
        // (the type written, `listOf<Screen>(…)`; else the elements' — several cases of a sealed class are
        // values of it, stage 14 WPA)
        let written = self.call_type_tys.last().filter(|t| t.len() == 1).map(|t| t[0].clone());
        let unified = expected.or(written).unwrap_or_else(|| {
            let tys: Vec<Ty> = exprs.iter().flatten().map(|e| self.peek_ty(e)).collect();
            // ((stage 14 FINAL-T) else the user's interface they all are, `listOf(Home, User)`: `SampleTabKey`)
            let interface = || self.common_user_interface(&tys).map(|t| Ty::named(&t));
            // ((stage 17 K12) else the nearest type of the user's they all are, an open class's: `listOf(Dog(…),
            // Cow(…))` a `List<Animal>`, Kotlin's common supertype)
            let open = || self.common_supertype(&tys).map(|t| Ty::named(&t));
            self.common_sealed(&tys)
                .or_else(interface)
                .or_else(open)
                .unwrap_or_else(|| self.elements_ty(exprs.iter().flatten().copied()))
        });
        // ((stage 14 WPB) exceptions of the user's classes among Kotlin's: Kotlin's `Throwable`)
        let unified = if self.user_exception(&unified)
            && exprs.iter().flatten().any(|e| matches!(self.peek_ty(e), Ty::Named(n, _) if n == "Throwable"))
        {
            Ty::named("Throwable")
        } else {
            unified
        };
        let mut vals = Vec::new();
        for (a, e) in all.iter().zip(&exprs) {
            let literal = if let (Some(e), Ty::List(inner) | Ty::Set(inner)) = (e, &unified)
                && list_of_call(e).is_some()
            {
                self.expected_elem = Some((**inner).clone());
                true
            } else {
                false
            };
            let v = self.arg_value(a, Some(&el), false);
            self.expected_elem = None;
            let given = e.map(|e| {
                if matches!(e.kind, ExprKind::Null) { Ty::Nullable(Box::new(Ty::Unknown)) } else { self.peek_ty(e) }
            });
            // ((stage 17 K12) a nested literal told its elements' type: of it already)
            let given = given.map(|t| if literal { super::covariance::with_element_of(&t, &unified) } else { t });
            // ((stage 14 FINAL-T) made the shared object by the coercion: not again)
            let coerced = given.as_ref().is_some_and(|t| self.coerces(t, &unified));
            let v = match given {
                // ((stage 17 K12) a value of the user's among nullable ones of a type it is, `listOf(Dog(…), null)` a
                // `List<Animal?>`: made it, in `Some`)
                Some(t)
                    if unified.is_nullable() && !t.is_nullable() && t != Ty::Unknown && self.coerces(&t, &unified) =>
                {
                    self.coerce(v, &t, &unified, span)
                }
                Some(t) if unified.is_nullable() && !t.is_nullable() && t != Ty::Unknown => {
                    quote_spanned!(span=> ::core::option::Option::Some(#v))
                }
                // (a nested subclass's value among its sealed class's: converted to it)
                Some(Ty::Named(t, _))
                    if matches!(&unified, Ty::Named(u, _) if nested_in(&t, u))
                        && !self.coerces(&Ty::named(&t), &unified) =>
                {
                    let Ty::Named(u, _) = &unified else { unreachable!() };
                    let u = ident(u, span);
                    quote_spanned!(span=> ::core::convert::Into::<#u>::into(#v))
                }
                // (a case of a sealed class, a class's value among an interface's: the enum's, the shared object)
                Some(t) if self.coerces(&t, &unified) => self.coerce(v, &t, &unified, span),
                // ((stage 14 WPB) a user's exception among Kotlin's exceptions)
                Some(t) => self.as_throwable(v, &t, &unified, span),
                _ => v,
            };
            let v = if coerced { v } else { self.shared_value(v, a, shared.as_deref(), span) };
            vals.push(v);
        }
        if p.ty.trim_start().starts_with("&[") {
            quote_spanned!(span=> &[#(#vals),*])
        } else {
            quote_spanned!(span=> [#(#vals),*])
        }
    }

    /// An argument's value for a parameter `p` (none known: as it is).
    fn arg_value(&mut self, a: &ArgRef, p: Option<&PInfo>, transform_wraps: bool) -> TokenStream {
        // ((stage 14 FINAL) a call given to a parameter of the bound type parameter, `saver: Saver<T>`: of that type,
        // for its own generic result)
        if let (ArgValue::Expr(e @ Expr { kind: ExprKind::Call { .. }, .. }), Some(p)) = (&a.value, p)
            && self.type_arg.as_ref().is_some_and(|t| !t.is_vague())
            && p.lambda.is_none()
            && plain_type_text(&p.ty).split(|c: char| !c.is_alphanumeric()).any(|w| w == self.type_param)
        {
            let span = self.span(e.loc);
            let bound = self.bind_type_arg(&plain_type_text(&p.ty), span);
            self.expected = Some((e.loc, Ty::from_rust(&bound)));
        }
        let span = self.span(a.loc);
        let Some(p) = p else { return self.loose_arg(a) };
        // ((stage 18 E) a lambda giving a `CharSequence?` or a `Number` (`title = { "kg" }`, `splitY = { 5 }`): what
        // it gives made Rust's type of it)
        if let Some(l) = a.value.lambda()
            && let Some(to) = converted_result(&p.ty)
            && let Some(info) = &p.lambda
            && !matches!(
                l.body.stmts.as_slice(),
                [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Null, .. }), .. }]
            )
        {
            let mut info = info.clone();
            info.typed = true;
            let closure = self.lambda_for(l, Some(&info), None, false);
            let t = ident(to, span);
            return if to == "AnnotatedString" {
                quote_spanned!(span=> { let f = #closure; move |s: &ExtraStore| f(s).map(#t::from) })
            } else {
                quote_spanned!(span=> { let f = #closure; move |s: &ExtraStore| #t::from(f(s)) })
            };
        }
        // ((stage 18) a shared one giving a `CharSequence`, a decoration's `label = { "average" }`: its text made an
        // AnnotatedString)
        if let Some(l) = a.value.lambda()
            && p.ty.replace(' ', "") == "Option<Rc<dynFn(&ExtraStore)->AnnotatedString>>"
            && let Some(info) = &p.lambda
        {
            let mut info = info.clone();
            info.typed = true;
            info.output = "_".to_string();
            let closure = self.lambda_for(l, Some(&info), None, false);
            let f = self.fresh("f", span);
            return quote_spanned! {span=>
                ::core::option::Option::Some({
                    let #f = #closure;
                    let shared: ::std::rc::Rc<dyn ::core::ops::Fn(&ExtraStore) -> AnnotatedString> =
                        ::std::rc::Rc::new(move |s: &ExtraStore| AnnotatedString::from(#f(s)));
                    shared
                })
            };
        }
        // ((stage 18 E) a chart's series as a list literal of numbers of any types: each made the series' value)
        if let ArgValue::Expr(e) = &a.value
            && self.call_labels.last().is_some_and(|l| l == "series")
            && ["impl IntoIterator<Item = X>", "impl IntoIterator<Item = Y>"].contains(&p.ty.trim())
            && let Some(values) = list_of_call(e)
            && !values.is_empty()
            && values.iter().all(|v| !v.spread)
        {
            let el = PInfo { ty: "SeriesValue".into(), vararg: false, ..p.clone() };
            let mut made = Vec::new();
            for v in values {
                let v = ArgRef { name: None, value: ArgValue::Expr(&v.value), spread: false, loc: v.value.loc };
                made.push(self.arg_value(&v, Some(&el), false));
            }
            return quote_spanned!(span=> [#(#made),*]);
        }
        // ((stage 18 E) Kotlin's `Number` of a chart's series: any number, `null` a gap)
        if let ArgValue::Expr(e) = &a.value
            && p.ty.trim() == "SeriesValue"
        {
            let t = ident("SeriesValue", span);
            if matches!(e.kind, ExprKind::Null) {
                return quote_spanned!(span=> #t::Gap);
            }
            let v = self.value(e);
            return quote_spanned!(span=> #t::from(#v));
        }
        // ((stage 16 K6) a lambda or a function reference given where the API takes what a composition composes,
        // Rust's `impl Content` — `rule.setContent { Likes() }`, `setContent(::Likes)` —: Kotlin's `@Composable () ->
        // Unit`, its body written as a composable's (`kompozable_lambda!`), wherever the call is)
        if is_content_param(&p.ty)
            && (a.value.lambda().is_some()
                || matches!(a.value, ArgValue::Expr(Expr { kind: ExprKind::CallableRef { .. }, .. })))
        {
            let p = PInfo { ty: "impl Fn() + 'static".into(), ..p.clone() };
            let v = self.arg_value(a, Some(&p), false);
            let rt = super::respan(self.rt().clone(), span);
            let kz_types = self.types_arg(span);
            return quote_spanned!(span=> #rt::kompozable_lambda!(#kz_types #v));
        }
        // ((stage 17 K10) a collection's element, key or value parameter (`T`, `K`, `Self::Item`, `Self::K`, …) where
        // it holds an open class's or interface's shared objects, given a value of a class of it — `set.add(Dog("a"))`,
        // `map[Animal("k")]` —: its shared object; (stage 18) where it holds an API interface's values, given an API
        // class's — `effects.add(Crop(…))` —: Rust's conversion)
        if let ArgValue::Expr(e) = &a.value
            && let Some(to) = self.held_param_ty(&p.ty)
            && matches!(to.non_null(), Ty::Named(ref n, _) if self.user_dyn_trait(n)
                || (self.user_class_rust(n).is_none() && crate::index::api_interface_of_conversions(n)))
        {
            let from = self.peek_ty(e);
            if self.coerces(&from, &to) {
                let v = self.value(e);
                let v = self.coerce(v, &from, &to, span);
                return if p.ty.trim_start().starts_with('&') { quote_spanned!(span=> &#v) } else { v };
            }
        }
        // ((stage 17 K12) a collection, a pair, a function of narrower elements than the parameter's — a `List<Dog>`
        // where a `List<Animal>` is taken —: mapped, Kotlin's covariance (`covariance`))
        if let ArgValue::Expr(e) = &a.value
            && !matches!(e.kind, ExprKind::Lambda(_) | ExprKind::CallableRef { .. })
        {
            let to = match p.ty() {
                Ty::Named(n, a) if n == "implInto" && a.len() == 1 => a[0].clone(),
                t => t,
            };
            // (a collection literal: its elements of the parameter's element type, Kotlin's inference from the
            // expected type — `animals(listOf(Dog(…), Cow(…)))` —, the list itself then given as any is)
            let owned = {
                let t = plain_type_text(&p.ty);
                ["impl", "Vec<", "ListView<", "KtSet<", "SetView<"].iter().any(|k| t.starts_with(k))
            };
            if owned && self.takes_coerced_elements(&to) && self.expect_elements(e, &to) {
                let v = self.value(e);
                self.expected_elem = None;
                return v;
            }
            // (a map literal: its keys and values of the parameter's, `animals(mapOf("a" to Dog(…), "b" to Cow(…)))`)
            let map_param = {
                let t = plain_type_text(&p.ty);
                ["impl", "KtMap<", "MapView<"].iter().any(|k| t.starts_with(k))
            };
            if map_param && let Some(ts) = self.map_literal(e, &self.dyn_norm(&to)) {
                return ts;
            }
            // (a function parameter: the function type its closure's inputs and output are)
            let to = match &p.lambda {
                Some(l) if l.receiver.is_none() && !l.suspend => {
                    let shared = {
                        let t = plain_type_text(&p.ty);
                        t.starts_with("Rc<dynFn") || t.starts_with("Rc<dyn::core::ops::Fn")
                    };
                    Ty::Fun(Box::new(FunTy {
                        params: l.inputs.iter().map(|i| self.dyn_norm(&Ty::from_rust(i))).collect(),
                        ret: self.dyn_norm(&Ty::from_rust(&l.output)),
                        receiver: None,
                        suspend: false,
                        shared,
                    }))
                }
                _ => to,
            };
            let from = self.peek_ty(e);
            if self.covariant(&from, &to) {
                let v = self.value(e);
                return self.covariant_coerce(v, &from, &to, span);
            }
        }
        // ((stage 14 M3NODE) a parameter of the receiver's type parameter, a shared trait object there —
        // `LocalIndication provides NoIndication`, `T` an `Rc<dyn Indication>` —, given a value of a class of the
        // user's: its shared object)
        if let ArgValue::Expr(e) = &a.value
            && is_type_parameter(p.ty.trim())
            && let Some(to) = self.owner_arg.clone()
            && super::hierarchy::api_shared(&to).is_some()
        {
            let from = self.peek_ty(e);
            if self.coerces(&from, &to) {
                let v = self.value(e);
                return self.coerce(v, &from, &to, span);
            }
        }
        // ((stage 14 WPB) a callable reference given a function's parameter: its parameters' types tell which overload)
        if let ArgValue::Expr(Expr { kind: ExprKind::CallableRef { .. }, .. }) = a.value
            && let Some(l) = &p.lambda
        {
            let tys = l.inputs.iter().skip(usize::from(l.receiver.is_some())).map(|t| Ty::from_rust(t)).collect();
            let outer = self.control.expected_fn.replace(tys);
            let v = self.loose_arg(a);
            self.control.expected_fn = outer;
            return v;
        }
        // (a nullable parameter whose default isn't null — `overscrollEffect: OverscrollEffect? =
        // rememberOverscrollEffect()` — is Rust's `Option<Option<T>>`, the outer `None` its default: what is given,
        // `null` too, in `Some`)
        if let Some(inner) = p.ty.trim().strip_prefix("Option<").and_then(|r| r.strip_suffix('>'))
            && inner.trim_start().starts_with("Option<")
        {
            let ip = PInfo { ty: inner.trim().to_string(), option: OptionForm::Option, ..p.clone() };
            let v = self.arg_value(a, Some(&ip), transform_wraps);
            return quote_spanned!(span=> ::core::option::Option::Some(#v));
        }
        // (stage 13 WP3) A class reference to navigation's route class (`startDestination = NestedWithArg::class`,
        // `route = Graph::class`): the route's `RouteClass::of::<T>()`, not a ViewModel's KClass
        if let ArgValue::Expr(Expr { kind: ExprKind::CallableRef { receiver: Some(r), name }, .. }) = a.value
            && name.name == "class"
            && let ExprKind::Name(n) = &r.kind
            && (p.ty.contains("RouteClass") || p.ty.contains("IntoStartDestination"))
        {
            let t = ident(&n.name, span);
            let made = quote_spanned!(span=> RouteClass::of::<#t>());
            return if plain_type_text(&p.ty).starts_with("Option<") {
                quote_spanned!(span=> ::core::option::Option::Some(#made))
            } else {
                made
            };
        }
        // ((stage 14 WPD) A class reference to a serializers module's class (`polymorphic(NavKey::class)`,
        // `subclass(Home::class)`): savedstate's `SerialClass::<T>::of()`, an interface's its trait object's
        // (a nested class's too: `subclass(NavBackStackSamples.Home::class)`)
        if let ArgValue::Expr(Expr { kind: ExprKind::CallableRef { receiver: Some(r), name }, .. }) = a.value
            && name.name == "class"
            && p.ty.contains("SerialClass")
            && let Some(kotlin) = dotted(r)
        {
            let rust = self.user_class(&kotlin).map_or(kotlin.clone(), |c| c.rust.clone());
            let t = ident(&rust, span);
            // (an open class's: its own struct, `subclass(Home::class)` registering it)
            let dyn_ = trait_object(&rust).is_some()
                || self.user_class(&kotlin).is_some_and(|c| c.is_dyn() && c.shape == super::class::Shape::Interface);
            return if dyn_ {
                quote_spanned!(span=> SerialClass::<dyn #t>::of())
            } else {
                quote_spanned!(span=> SerialClass::<#t>::of())
            };
        }
        // (one value to a slice: an array of it, unless it is a list already — `floatArrayOf(8f, 6f)`)
        // ((stage 20) a shared list or its view too, `List<String>` a parameter of the file's function: a `ListView`)
        let a_list = matches!(a.value, ArgValue::Expr(e) if self.peek_ty(e).is_list_like());
        if p.vararg || (without_lifetimes(&p.ty).trim_start().starts_with("&[") && !a.value.is_lambda() && !a_list) {
            return self.many_value(&[a], p, span);
        }
        if is_keys(p) {
            return self.keys_tuple(&[a], span);
        }
        // (a SAM constructor to what takes no lambda: the interface's value it makes)
        if let ArgValue::Sam { expr, .. } = a.value
            && p.lambda.is_none()
        {
            return self.arg_value(&ArgRef { value: ArgValue::Expr(expr), ..*a }, Some(p), transform_wraps);
        }
        // (a lambda to a parameter of a type of Kotlin's `fun interface` that KompozR makes with a SAM constructor
        // function — `InputTransformation.maxLength(10).then { … }`, `input_transformation(…)` —: Kotlin's SAM
        // conversion, the lambda given to it)
        if let Some(l) = a.value.lambda()
            && p.lambda.is_none()
            && let Some(f) = sam_constructor(&p.ty)
        {
            let label = self.call_labels.last().cloned();
            // (kept, its parameters typed: the constructor's generic closure tells Rust nothing more)
            let info = Callee::from_item(f).params.remove(0).lambda.map(|mut i| {
                (i.stored, i.typed) = (true, true);
                i
            });
            let closure = self.lambda_for(l, info.as_ref(), label.as_deref(), transform_wraps);
            let name = self.item_path(f, span);
            let made = quote_spanned!(span=> #name(#closure));
            return if plain_type_text(&p.ty).starts_with("Option<") {
                quote_spanned!(span=> ::core::option::Option::Some(#made))
            } else {
                made
            };
        }
        if let Some(l) = a.value.lambda() {
            let label = self.call_labels.last().cloned();
            // (a Row's, a Column's, a Box's content: in its layout scope; a floating toolbar's side content too —
            // its FAB's lambda before its content not; a top app bar's actions)
            let scope = match p.rust.as_str() {
                "content" | "leading_content" | "trailing_content" | "actions" => self.layout_scope_callee.take(),
                _ => None,
            };
            if let Some(s) = scope {
                self.layout_scopes.push(s);
            }
            let closure = self.lambda_for(l, p.lambda.as_ref(), label.as_deref(), transform_wraps);
            if scope.is_some() {
                self.layout_scopes.pop();
                self.layout_scope_callee = scope;
            }
            let t = plain_type_text(&p.ty);
            // (a shared or boxed closure, `Rc<dyn Fn()>` — `Callback` —, in an `Option` or not)
            let (some, owned) = match t.strip_prefix("Option<") {
                Some(inner) => (true, inner),
                None => (false, t.as_str()),
            };
            let made = if owned.starts_with("Rc<dyn") {
                Some(quote_spanned!(span=> ::std::rc::Rc::new(#closure)))
            } else if owned.starts_with("Arc<dyn") {
                Some(quote_spanned!(span=> ::std::sync::Arc::new(#closure)))
            } else if owned.starts_with("Box<dyn") {
                Some(quote_spanned!(span=> ::std::boxed::Box::new(#closure)))
            } else {
                None
            };
            if let Some(made) = made {
                // (made the trait object its parameter takes, which a builder's generic setter wouldn't coerce it to)
                let ty = p.ty.trim();
                let ty = ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')).unwrap_or(ty);
                let made = match self.written_type(&self.bind_type_arg(ty, span), span) {
                    Some(t) => {
                        let f = self.fresh("f", span);
                        quote_spanned!(span=> { let #f: #t = #made; #f })
                    }
                    None => made,
                };
                return if some { quote_spanned!(span=> ::core::option::Option::Some(#made)) } else { made };
            }
            return if t.starts_with("Option<&") {
                quote_spanned!(span=> ::core::option::Option::Some(&#closure))
            } else if t.starts_with("Option<") {
                quote_spanned!(span=> ::core::option::Option::Some(#closure))
            } else if t.starts_with('&') {
                quote_spanned!(span=> &#closure)
            } else {
                closure
            };
        }
        let ArgValue::Expr(e) = a.value else { unreachable!() };
        // (a kept closure parameter passed on through a rewritten call: as it is, the macro shares it with its identity;
        // (WP7: search/tooltips) not in a kept closure that moved its capture in — `navigationIcon = {
        // IconButton(onClick = onMenu) { … } }`, a shared slot —, where it is the capture's, cloned as a kept closure
        // is where it is a value)
        // (WP8) to a shared closure's parameter, `Option<Rc<dyn Fn()>>` — `RadioButton(selected, onClick = onClick)`
        // —, made one below, as any function value is)
        let shared_param = {
            let t = plain_type_text(&p.ty);
            let t = t.strip_prefix("Option<").unwrap_or(&t).to_string();
            t.starts_with("Rc<dynFn") || t.starts_with("Arc<dynFn")
        };
        if transform_wraps
            && !shared_param
            && let ExprKind::Name(n) = &e.kind
            && self
                .scopes
                .iter()
                .rev()
                .find_map(|s| s.get(&n.name))
                .is_some_and(|l| l.kept_closure && !self.frames.iter().any(|f| f.kept && l.depth < f.boundary))
        {
            return self.expr(e).ts;
        }
        let pty = p.ty();
        // ((WPA-rest) Kotlin's `Any?` given a value of a type of its own (`"abc"`, `3`): its shared object, in `Some`)
        let any_opt = match &pty {
            Ty::Named(n, a) if n == "implInto" && a.len() == 1 => a[0].clone(),
            t => t.clone(),
        };
        if any_opt.is_nullable() && super::hierarchy::is_any(&any_opt.non_null()) {
            let arg_ty = self.peek_ty(e);
            let pty = any_opt;
            if !arg_ty.is_nullable() && self.coerces(&arg_ty, &pty) {
                let v = self.value(e);
                return self.coerce(v, &arg_ty, &pty, span);
            }
        }
        if pty.is_float()
            && let Some(n) = int_literal(e)
        {
            let neg = matches!(e.kind, ExprKind::Prefix { op: PrefixOp::Minus, .. });
            let v = self.number(n, e.loc, true).ts;
            return if neg { quote_spanned!(span=> -#v) } else { v };
        }
        // (a nullable slot given `x?.let { name -> { … } }`: the value mapped to the lambda it makes, as the slot takes
        // a lambda given alone — `supportingText = text?.let { t -> { Text(t) } }`)
        if p.lambda.is_some()
            && let Some((recv, let_lambda, inner)) = safe_let_lambda(e)
        {
            let r = self.value(recv);
            let elem = self.peek_ty(recv).non_null();
            let name = match let_lambda.params.as_ref().and_then(|ps| ps.first()) {
                Some(LambdaParam { binding: Binding::Name(n), .. }) => n.name.clone(),
                _ => "it".to_string(),
            };
            let t = plain_type_text(&p.ty);
            let owned = p.ty.trim().strip_prefix("Option<").and_then(|r| r.strip_suffix('>'));
            let ip = PInfo { ty: owned.unwrap_or(p.ty.trim()).to_string(), option: OptionForm::No, ..p.clone() };
            self.push_scope();
            let rust = snake(&name);
            let x = self.name_ident(&rust, let_lambda.loc);
            self.declare(&name, rust, LocalKind::LambdaParam, elem);
            let a = ArgRef { name: None, value: ArgValue::Lambda(inner), spread: false, loc: inner.loc };
            let v = self.arg_value(&a, Some(&ip), transform_wraps);
            self.pop_scope();
            let mapped = quote_spanned!(span=> ::core::option::Option::map(#r, |#x| #v));
            return if t.starts_with("Option<") {
                mapped
            } else {
                self.error(e.loc, format!("`{}` takes a lambda, not `null`: give it one", p.kotlin));
                mapped
            };
        }
        // (a lambda parameter, a nullable slot's — `leadingIcon = if (selected) { { Icon(…) } } else null` —, given an
        // `if` whose branches are lambdas or `null`: each branch the argument it is, as a lambda or `null` given
        // alone would be)
        if p.lambda.is_some()
            && let ExprKind::If { condition, then, otherwise: Some(otherwise) } = &e.kind
            && (lambda_branch(then).is_some() || lambda_branch(otherwise).is_some())
        {
            self.push_scope();
            let c = self.condition(condition);
            let a = self.branch_arg(then, p, transform_wraps);
            let c = super::stmt::unused_narrowings(c, &a);
            self.pop_scope();
            let b = match otherwise.stmts.as_slice() {
                [Stmt { kind: StmtKind::Expr(inner), .. }] if !otherwise.braced => {
                    self.value_for_lambda_param(inner, p, transform_wraps)
                }
                _ => self.branch_arg(otherwise, p, transform_wraps),
            };
            return quote_spanned!(span=> if #c { #a } else { #b });
        }
        // (Kotlin's `Any` — a key, a content type —: the value made the Rust type holding it, in `Some` for an optional
        // one; each branch of an `if`/`when`)
        if let Some(w) = AnyWrap::of_rust(&p.ty) {
            return self.value_want(
                e,
                Want { str_ok: false, any: Some(w), some: false, shared: None, result: false, to: None, to_ty: None },
            );
        }
        // (a Kotlin `IntRange` — a progression here — to a parameter Rust holds as a `RangeInclusive`, a date
        // picker's `yearRange = 2000..2030`: its ends)
        if matches!(pty, Ty::ClosedRange(_)) && matches!(self.peek_ty(e), Ty::Range(_)) {
            let kt = self.kt(span);
            let v = self.value(e);
            return quote_spanned!(span=> #kt::to_closed_range(#v));
        }
        // (WP7: search/tooltips) A nullable parameter given an `if`/`when` of a `null` branch and others
        // (`scrollBehavior = if (pinned) null else scrollBehavior`): each other branch in `Some`, unless nullable.
        if plain_type_text(&p.ty).starts_with("Option<")
            && matches!(&e.kind, ExprKind::If { otherwise: Some(_), .. } | ExprKind::When(_))
            && self.peek_ty(e).is_nullable()
        {
            return self.value_want(
                e,
                Want {
                    str_ok: p.takes_str(),
                    any: None,
                    some: true,
                    shared: None,
                    result: false,
                    to: None,
                    to_ty: None,
                },
            );
        }
        // (a list of an interface's values given `listOf(…)`: its elements held as the trait objects)
        if list_of_call(e).is_some() {
            let t = plain_type_text(&p.ty);
            let t = t.strip_prefix("Option<").unwrap_or(&t);
            if let Some(elem) = t.strip_prefix("Vec<").and_then(|r| r.strip_suffix('>'))
                && shared_object(elem).is_some()
            {
                let elem = p.ty.trim();
                let elem = elem.strip_prefix("Option<").and_then(|r| r.strip_suffix('>')).unwrap_or(elem);
                let elem = elem.trim().strip_prefix("Vec<").and_then(|r| r.strip_suffix('>')).unwrap_or(elem);
                self.shared_elem = Some(elem.trim().to_string());
            }
        }
        // ((stage 14 LISTS) `mapOf(…)` of `Any` values: each made one)
        let target = if p.option == OptionForm::Option { pty.non_null() } else { pty.clone() };
        let o = match self.map_literal(e, &target) {
            Some(ts) => Out::plain(ts, target),
            None => self.expr(e),
        };
        self.shared_elem = None;
        // (a `&mut` held — a receiver lambda's `this` lent mutably — given to a `&mut` parameter: reborrowed,
        // `drawStopIndicator(drawScope = this, …)`)
        if o.kind == OutKind::RefMut && plain_type_text(&p.ty).starts_with("&mut") {
            let ts = o.ts;
            return quote_spanned!(span=> &mut *#ts);
        }
        let nullable_arg = o.kind == OutKind::Null || o.ty.is_nullable();
        let o_kind = o.kind;
        let place = (o.kind == OutKind::Local).then(|| o.ts.clone());
        let arg_ty = o.ty.clone();
        let v = self.finish(
            o,
            Want { str_ok: p.takes_str(), any: None, some: false, shared: None, result: false, to: None, to_ty: None },
            e.loc,
        );
        // ((stage 20) a number of another type than the parameter's: converted, the parameter's nullable type's value
        // where a value that isn't null is given)
        let number_to = if arg_ty.is_nullable() { pty.clone() } else { pty.non_null() };
        let v = self.kotlin_number(v, &arg_ty, &number_to, o_kind == OutKind::IntLit, span);
        // ((stage 14 LISTS) a mutable collection where its read-only kind is taken, a state list where a `MutableList`
        // is, a list where a `List` that may be mutable is: `collections`)
        let to = if p.option == OptionForm::Option && !arg_ty.is_nullable() { pty.non_null() } else { pty.clone() };
        let v = match self.collection_coerce(v, &arg_ty, &to, span) {
            Ok(made) | Err(made) => made,
        };
        let t = plain_type_text(&p.ty);
        let t = t.as_str();
        // (a value of another type than the parameter's, which converts from it: Kotlin's subtype, a Rust `From` —
        // a `Stroke` given as a `DrawStyle`; a type converts to itself, so a wrong guess of the argument's type costs
        // nothing)
        let inner = t.strip_prefix("Option<").and_then(|r| r.strip_suffix('>'));
        let target = inner.unwrap_or(t);
        // (of plain types both: a generic one's arguments aren't known here, `Arrangement<A>`)
        let plain = |x: &Ty| matches!(x, Ty::Named(_, a) if a.is_empty());
        let converts = |a: &Ty, b: &Ty| plain(a) && plain(b) && a != b && plain_path(target) && !takes_any(target);
        let target_ts: TokenStream = respan(target.parse().unwrap_or_default(), span);
        let v = match (&arg_ty.non_null(), Ty::from_rust(target)) {
            // (in an `Option`, named: a builder's setter takes anything `Into<Option<T>>`; (stage 18) an API class's
            // value as its API interface too, where the place's type isn't told — a default value's, `Holder(effect:
            // Effect = Presentation…)`)
            (a, b)
                if converts(a, &b)
                    && (inner.is_some()
                        || matches!((a, &b), (Ty::Named(f, _), Ty::Named(t, _)) if self.api_converts(f, t))) =>
            {
                let ty: TokenStream = respan(target.parse().expect("a type's path"), span);
                quote_spanned!(span=> ::core::convert::Into::<#ty>::into(#v))
            }
            (a, b) if converts(a, &b) => quote_spanned!(span=> ::core::convert::Into::into(#v)),
            // (a string where the API takes a type of its own made from one — compose-sonner's `id = "yükleme"`, Kotlin's
            // `Any` there, a `ToastId` here —: converted)
            (Ty::String, Ty::Named(n, a))
                if a.is_empty() && inner.is_none() && plain_path(target) && !takes_any(target) && n != "String" =>
            {
                quote_spanned!(span=> ::core::convert::Into::<#target_ts>::into(#v))
            }
            // (a `MutableState<T>` where a `State<T>` is taken: Kotlin's subtype, `PositionLines(where, placed)`)
            (Ty::Named(a, _), Ty::Named(b, _)) if a == "MutableState" && b == "State" => {
                quote_spanned!(span=> ::core::convert::Into::into(#v))
            }
            _ => v,
        };
        // (a shared trait object of another trait, `Rc<dyn TargetedFlingBehavior>` given as an `Rc<dyn FlingBehavior>`:
        // Kotlin's subinterface value, upcast where its type is written, which a builder's generic setter wouldn't do)
        let v = match (&arg_ty, Ty::from_rust(target)) {
            (Ty::Named(ptr, a), Ty::Named(want, b))
                if matches!(ptr.as_str(), "Rc" | "Arc") && *ptr == want && !a.is_empty() && *a != b =>
            {
                let raw = p.ty.trim();
                let raw = raw.strip_prefix("Option<").and_then(|r| r.strip_suffix('>')).unwrap_or(raw);
                match self.written_type(raw, span) {
                    Some(ty) => {
                        let f = self.fresh("f", span);
                        quote_spanned!(span=> { let #f: #ty = #v; #f })
                    }
                    None => v,
                }
            }
            _ => v,
        };
        // (a Kotlin map, `mapOf("kalp" to InlineTextContent(…))`, given where the API takes a Rust `HashMap` — Text's
        // `inlineContent` —: its entries collected into one)
        let unaliased = index::alias(target).unwrap_or(target);
        if matches!(arg_ty.non_null(), Ty::Map(..))
            && !nullable_arg
            && (unaliased.starts_with("HashMap<") || unaliased.starts_with("std::collections::HashMap<"))
        {
            let made = quote_spanned!(span=> ::core::iter::Iterator::collect::<::std::collections::HashMap<_, _>>(
                ::core::iter::IntoIterator::into_iter(#v)));
            return if inner.is_some() { quote_spanned!(span=> ::core::option::Option::Some(#made)) } else { made };
        }
        // (an API value given where an interface it is in Kotlin is taken, which its `as_<interface>` gives —
        // `viewModel<VM>(entry)`, a `NavBackStackEntry` as the `Rc<dyn ViewModelStoreOwner>`: Kotlin's supertype)
        let wanted = plain_type_text(target);
        let wanted_trait = wanted
            .strip_prefix("Rc<dyn")
            .and_then(|r| r.strip_suffix('>'))
            .filter(|w| shared_object(target).is_some() && w.chars().all(|c| c.is_alphanumeric() || c == '_'));
        let v = match (&arg_ty, wanted_trait) {
            (Ty::Named(name, a), Some(want))
                if a.is_empty()
                    && !nullable_arg
                    && !matches!(name.as_str(), "Arc" | "Rc")
                    && trait_object(name).is_none() =>
            {
                match members_of(name, &format!("as{want}"))
                    .find(|i| i.kind == Kind::Method && i.params.is_empty() && plain_type_text(i.ret) == wanted)
                {
                    Some(item) => {
                        let m = ident(item.rust, span);
                        let made = quote_spanned!(span=> (#v).#m());
                        // (the trait object already: nothing below wraps it again)
                        return if inner.is_some() {
                            quote_spanned!(span=> ::core::option::Option::Some(#made))
                        } else {
                            made
                        };
                    }
                    None => v,
                }
            }
            _ => v,
        };
        // (a shared trait object in an `Option`, `placementSpec: Option<Arc<dyn FiniteAnimationSpec<IntOffset>>>`,
        // given a value of its own type, `tween(200)`: `Arc::new` of it, made the trait object where its type is
        // written, which a builder's generic setter wouldn't do)
        let v = match &arg_ty {
            Ty::Named(name, _)
                if inner.is_some()
                    && !nullable_arg
                    && !matches!(name.as_str(), "Arc" | "Rc")
                    && trait_object(name).is_none()
                    && (target.starts_with("Arc<dyn") || target.starts_with("Rc<dyn")) =>
            {
                let raw = p.ty.trim();
                let raw = raw.strip_prefix("Option<").and_then(|r| r.strip_suffix('>')).unwrap_or(raw);
                let made = if target.starts_with("Arc<dyn") {
                    quote_spanned!(span=> ::std::sync::Arc::new(#v))
                } else {
                    quote_spanned!(span=> ::std::rc::Rc::new(#v))
                };
                match self.written_type(raw, span) {
                    Some(ty) => {
                        let f = self.fresh("f", span);
                        quote_spanned!(span=> { let #f: #ty = #made; #f })
                    }
                    None => made,
                }
            }
            _ => v,
        };
        // (a function value, `onCheckedChange = onStateChange` — a state's setter of `val (state, onStateChange) =
        // remember { … }` —, given to a shared closure's parameter, `Option<Rc<dyn Fn(bool)>>`: `Rc::new` of it, made
        // the trait object where its type is written)
        let v = match &arg_ty {
            // (a shared closure is given as it is: `positionalThreshold = threshold`, an `Rc<dyn Fn(f32) -> f32>`)
            Ty::Fun(f) if !f.shared && !nullable_arg && target.starts_with("Rc<dynFn") => {
                let raw = p.ty.trim();
                let raw = raw.strip_prefix("Option<").and_then(|r| r.strip_suffix('>')).unwrap_or(raw);
                let made = quote_spanned!(span=> ::std::rc::Rc::new(#v));
                match self.written_type(raw, span) {
                    Some(ty) => {
                        let f = self.fresh("f", span);
                        quote_spanned!(span=> { let #f: #ty = #made; #f })
                    }
                    None => made,
                }
            }
            // ((stage 14 WPD) a shared closure given a closure's parameter, `Button(onClick = onClick)` of an
            // `onClick: (() -> Unit)?` smart-cast: a closure calling it)
            Ty::Fun(f) if f.shared && !nullable_arg && p.ty.trim_start().starts_with("impl") && p.ty.contains("Fn") => {
                let held = self.fresh("f", span);
                let args: Vec<proc_macro2::Ident> =
                    (0..f.params.len()).map(|k| quote::format_ident!("__a{k}", span = span)).collect();
                // ((stage 14 FINAL-T) a clone: the value may be a closure's capture, `onBack` in a kept lambda)
                quote_spanned!(span=> { let #held = ::core::clone::Clone::clone(&#v); move |#(#args),*| #held(#(#args),*) })
            }
            _ => v,
        };
        // (a nullable parameter taking a reference, `colorFilter: Option<&ColorFilter>`: a value lent, a nullable one
        // as a reference to what it holds; `null` is `None`)
        if p.option == OptionForm::Option && inner.is_some_and(|i| i.starts_with('&')) && o_kind != OutKind::Null {
            return if nullable_arg {
                // (a local lent in place, not a clone of it: a temporary wouldn't outlive the call's hoisted arguments)
                let v = place.unwrap_or(v);
                quote_spanned!(span=> ::core::option::Option::as_ref(&#v))
            } else if inner.is_some_and(|i| i.starts_with("&[")) {
                // (a list to a nullable slice, `colorStops: Option<&[f32]>`: its slice, as a slice parameter takes one below)
                quote_spanned!(span=> ::core::option::Option::Some(&(#v)[..]))
            } else {
                quote_spanned!(span=> ::core::option::Option::Some(&#v))
            };
        }
        if p.option == OptionForm::Option && !nullable_arg {
            return quote_spanned!(span=> ::core::option::Option::Some(#v));
        }
        // ((stage 14 FINAL-T) a generic sealed class given one of its cases (`Outcome.Missing` where an
        // `Outcome<Animal>` is taken), a class of `out` parameters one of other arguments (`Outcome<Dog>`): made it)
        let generic_target = match &pty {
            Ty::Named(n, a) if n == "implInto" && a.len() == 1 => a[0].clone(),
            t => t.clone(),
        };
        if !nullable_arg
            && matches!(generic_target.non_null(), Ty::Named(ref n, ref a) if !a.is_empty()
                && self.user_class_rust(n).is_some_and(|c| c.inherit == super::hierarchy::Inherit::Sealed || c.shape == super::class::Shape::Data))
            && self.coerces(&arg_ty, &generic_target)
        {
            return self.coerce(v, &arg_ty, &generic_target, span);
        }
        // ((stage 18) an API class's value where its API interface is taken, a generic one's too — a
        // `MutableList<Effect>`'s `add(Crop(…))`: Rust's conversion)
        if matches!((arg_ty.non_null(), generic_target.non_null()), (Ty::Named(f, _), Ty::Named(t, _))
            if self.api_converts(&f, &t))
        {
            return self.coerce(v, &arg_ty, &generic_target, span);
        }
        // (stage 14 WPA) Kotlin's `Any` given a value of a type of its own (`"a"`, `1`, `Note(…)`): its shared object;
        // ((stage 16 K4) a read-only `Map.Entry` given a mutable map's entry: its pair)
        // ((stage 16 K4) an interface's value of other type arguments, by its variance: its adapter)
        let declared = self.dyn_norm(&pty);
        if self.variance_adapts(&arg_ty, &declared) {
            return self.coerce(v, &arg_ty, &declared, span);
        }
        if (super::hierarchy::is_any(&pty.non_null()) || matches!(pty.non_null(), Ty::Pair(..)))
            && self.coerces(&arg_ty, &pty)
        {
            return self.coerce(v, &arg_ty, &pty, span);
        }
        // (a shared trait object, `shape: Arc<dyn Shape>`, given a value of its own type, `RoundedCornerShape(16.dp)`:
        // Kotlin's interface value is the Rust side's `Arc::new` of it; a value of the interface's type is one already)
        if let Ty::Named(name, _) = &arg_ty
            && !matches!(name.as_str(), "Arc" | "Rc")
            && trait_object(name).is_none()
        {
            if t.starts_with("Arc<dyn") {
                return quote_spanned!(span=> ::std::sync::Arc::new(#v));
            }
            if t.starts_with("Rc<dyn") {
                // ((stage 18) made the trait object where its type is written: a call of positional arguments,
                // `LegendItem(icon, labelComponent, "Sales")`, goes through a generic builder that wouldn't coerce it)
                // (not for an app's own class: its value may be shared already, a navigation key)
                let made = quote_spanned!(span=> ::std::rc::Rc::new(#v));
                if self.user_class_rust(name).is_some() {
                    return made;
                }
                return match self.written_type(p.ty.trim(), span) {
                    Some(ty) => quote_spanned!(span=> (#made as #ty)),
                    None => made,
                };
            }
        }
        // (lent whole: `&(0.3 + 0.27 * i)`, a vararg's `Any?` of `"%.1f".format(…)`, not `&0.3 + …`)
        if t.starts_with("&mut") {
            let v = super::cast_operand(v);
            return quote_spanned!(span=> &mut #v);
        }
        // (a list to a slice, `colors: &[Color]`: its slice, `&list[..]`, not `&list` — a call through `Positional`
        // (Kotlin's defaults, overloads) doesn't coerce `&Vec<T>` to `&[T]`)
        if t.starts_with("&[") {
            // ((stage 20) a local itself lent, not a clone of it: a lambda's `&[T]` parameter, `processor.apply(commands)`)
            if let ExprKind::Name(n) = &e.kind
                && let Some(l) = self.scopes.iter().rev().find_map(|s| s.get(&n.name))
                && matches!(l.kind, LocalKind::Val | LocalKind::Var | LocalKind::LambdaParam)
                && !l.mut_ref
                && l.lent_ref.is_none()
                // ((stage 20) not a shared list or its view: its elements as they are, `v`'s `to_vec()`)
                && !matches!(&l.ty, Ty::Named(n, _) if matches!(n.as_str(), "MutableList" | "ListView" | "SnapshotStateList"))
            {
                let i = ident(&l.rust, span);
                return quote_spanned!(span=> &(#i)[..]);
            }
            return quote_spanned!(span=> &(#v)[..]);
        }
        if t.starts_with('&') && !t.starts_with("&str") && !t.starts_with("&'static str") {
            let v = super::cast_operand(v);
            return quote_spanned!(span=> &#v);
        }
        // (a `&str` given a Kotlin `String` value that isn't a literal — a variable, a template's `format!` —: lent,
        // the `&String` coercing; (WP8) a value of a type not known too — a generic lambda's parameter,
        // `AnimatedContent(route) { r -> holder.SaveableStateProvider(r) { … } }` —, a `&&str` coercing as well)
        let literal =
            matches!(&e.kind, ExprKind::String(s) if s.parts.iter().all(|p| matches!(p, StringPart::Text { .. })));
        if t == "&str" && matches!(arg_ty.non_null(), Ty::String | Ty::Unknown) && !literal && o_kind != OutKind::StrLit
        {
            return quote_spanned!(span=> &#v);
        }
        v
    }

    /// A number `v` of the type `from` given where one of the type `to` is taken: an integer of another integer type
    /// converted as `int_convert` does (a `usize` to an `Int` parameter checked, an `Int` to a `u64` one or a `u32`
    /// to a `Long` one through `as`; an `Int` literal, `literal`, as it is: Rust types it the parameter's, and
    /// says so when it doesn't fit); another of Rust's integers where a `Float` or a `Double` is, made one.
    fn kotlin_number(&self, v: TokenStream, from: &Ty, to: &Ty, literal: bool, span: Span) -> TokenStream {
        if int_conversion(from, to).is_some() {
            if literal && *from == Ty::Int {
                return v;
            }
            return self.int_convert(v, from, to, span).expect("integers");
        }
        if matches!(from, Ty::OtherInt(_)) && to.is_float() {
            let t = self.rust_of_ty(to, span);
            let v = super::cast_operand(v);
            return quote_spanned!(span=> (#v as #t));
        }
        v
    }

    /// A branch of an `if` given to a lambda parameter `p`: its statements, then its last expression as the argument
    /// (a lambda, `null`, or another `if` of them).
    fn branch_arg(&mut self, block: &Block, p: &PInfo, transform_wraps: bool) -> TokenStream {
        let span = self.span(block.loc);
        let Some((last, before)) = block.stmts.split_last() else {
            return quote_spanned!(span=> ::core::option::Option::None);
        };
        self.push_scope();
        let mut stmts = TokenStream::new();
        for s in before {
            stmts.extend(self.stmt(s));
        }
        let v = match &last.kind {
            StmtKind::Expr(e) => self.value_for_lambda_param(e, p, transform_wraps),
            _ => {
                stmts.extend(self.stmt(last));
                quote_spanned!(span=> ::core::option::Option::None)
            }
        };
        self.pop_scope();
        quote_spanned!(span=> #stmts #v)
    }

    /// An expression given to a lambda parameter `p`, as an argument.
    fn value_for_lambda_param(&mut self, e: &Expr, p: &PInfo, transform_wraps: bool) -> TokenStream {
        let a = ArgRef { name: None, value: ArgValue::Expr(e), spread: false, loc: e.loc };
        self.arg_value(&a, Some(p), transform_wraps)
    }

    /// An expression's value for a parameter `p` (a default's).
    pub(crate) fn value_for(&mut self, e: &Expr, p: Option<&PInfo>) -> TokenStream {
        let a = ArgRef { name: None, value: ArgValue::Expr(e), spread: false, loc: e.loc };
        self.arg_value(&a, p, false)
    }

    /// An argument whose parameter isn't known: as it is (a lambda borrowing).
    /// (stage 20) An argument given to a parameter of the type `to` (a local function's, a local extension's): as
    /// `loose_arg` gives it, an integer of another integer type converted as `int_convert` does (an `Int` literal as
    /// it is).
    fn int_arg(&mut self, a: &ArgRef, to: Option<&Ty>) -> TokenStream {
        let v = self.loose_arg(a);
        match (a.value, to) {
            (ArgValue::Expr(e), Some(to)) if !matches!(&e.kind, ExprKind::Number(n) if n.kind == NumberKind::Int) => {
                let from = self.peek_ty(e);
                match self.int_convert(v.clone(), &from, to, self.span(a.loc)) {
                    Some(c) => c,
                    None => v,
                }
            }
            _ => v,
        }
    }

    fn loose_arg(&mut self, a: &ArgRef) -> TokenStream {
        match a.value {
            ArgValue::Lambda(l) => {
                let label = self.call_labels.last().cloned();
                self.lambda_for(l, None, label.as_deref(), false)
            }
            ArgValue::Sam { expr, .. } => self.value_want(
                expr,
                Want { str_ok: true, any: None, some: false, shared: None, result: false, to: None, to_ty: None },
            ),
            ArgValue::Expr(e) => match &e.kind {
                ExprKind::Lambda(l) => self.lambda_for(l, None, None, false),
                _ => self.value_want(
                    e,
                    Want { str_ok: true, any: None, some: false, shared: None, result: false, to: None, to_ty: None },
                ),
            },
        }
    }

    /// A parameter's Kotlin default (the index's doc line's), translated where the call leaves it out.
    fn kotlin_default(&mut self, text: &str, p: &PInfo, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        let mut diags = crate::diag::Diagnostics::default();
        let source = format!("fun __kz_default() = {text}");
        let tokens = crate::lexer::lex(&source, crate::pos::Pos::start(1, 1), &mut diags);
        let file = crate::parser::parse(&tokens, &mut diags);
        let expr = file.decls.first().and_then(|d| match d {
            Decl::Function(f) => match &f.body {
                Some(FunctionBody::Expr(e)) => Some(e.clone()),
                _ => None,
            },
            _ => None,
        });
        let Some(expr) = expr.filter(|_| !diags.has_errors()) else {
            self.error(loc, format!("the default of `{}` (`{text}`) isn't Kotlin KompozR reads: give it", p.kotlin));
            return quote!();
        };
        // (its positions are the default's own text's: its tokens get the call's span)
        let spans = crate::pos::OneSpan(span);
        let cx = super::Context {
            spans: &spans,
            paths: self.cx.paths,
            keyed_calls: false,
            module: None,
            call_file: None,
            call_line: None,
            analyze: false,
            tokens: &[],
        };
        let mut inner_diags = crate::diag::Diagnostics::default();
        let mut g = Gen::new(&cx, &mut inner_diags);
        g.scopes = vec![Default::default()];
        g.fun = self.fun.clone();
        let a = ArgRef { name: None, value: ArgValue::Expr(&expr), spread: false, loc: expr.loc };
        let v = g.arg_value(&a, Some(p), false);
        for d in inner_diags.list {
            self.error(loc, format!("in the default of `{}`: {}", p.kotlin, d.message));
        }
        respan(v, span)
    }
}

/// A call's arguments split: those its parameters take, and the named ones its result's builder takes as its methods
/// of one parameter (`detectDragGestures(onDragStart = …)`: `DetectDragGestures::on_drag_start`); none when a named
/// argument is neither's.
fn split_chain<'e>(
    c: &Callee,
    args: &[ArgRef<'e>],
) -> Option<(Vec<ArgRef<'e>>, Vec<(ArgRef<'e>, &'static crate::index::Item)>)> {
    let mut own = Vec::new();
    let mut links = Vec::new();
    let owner = c.ret.owner();
    for a in args {
        match (a.name, owner) {
            (Some(n), Some(owner)) if !c.params.iter().any(|p| p.answers_to(&n.name)) => {
                let m = members_of(owner, &n.name).find(|i| i.params.len() == 1)?;
                links.push((*a, m));
            }
            _ => own.push(*a),
        }
    }
    Some((own, links))
}

/// Whether a type's text is a plain path (`DrawStyle`, `kt::KtSet`): no generics, references or bounds.
fn plain_path(t: &str) -> bool {
    !t.is_empty()
        && t.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')
        && t.starts_with(|c: char| c.is_alphabetic())
        && !matches!(t, "Self" | "T" | "R" | "K" | "V")
}

/// Whether a token is, or holds, the identifier `name`.
fn mentions(t: &proc_macro2::TokenTree, name: &str) -> bool {
    match t {
        proc_macro2::TokenTree::Ident(i) => *i == name,
        proc_macro2::TokenTree::Group(g) => g.stream().into_iter().any(|t| mentions(&t, name)),
        _ => false,
    }
}

/// Whether a call keeps something in the composition (and so needs an identity of its own): a composable, a
/// `remember…`, the state readers that remember (`collectAsState`, `produceState`).
fn keeps_state(c: &Callee) -> bool {
    c.kompozable
        || c.rust.starts_with("remember")
        || matches!(c.rust.as_str(), "collect_as_state" | "produce_state" | "produce_state_without_keys")
}

/// Whether a parameter takes keys (`keys: K`): several arguments are one tuple.
fn is_keys(p: &PInfo) -> bool {
    matches!(p.rust.as_str(), "keys" | "inputs" | "key1") && p.ty.len() <= 2
}

/// A type's text without its lifetimes (`&'a [&'a dyn KtToString]` → `&[&dyn KtToString]`): a slice's form, what
/// its elements are.
fn without_lifetimes(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' && chars.peek().is_some_and(|n| n.is_alphabetic() || *n == '_') {
            while chars.peek().is_some_and(|n| n.is_alphanumeric() || *n == '_') {
                chars.next();
            }
            if chars.peek() == Some(&' ') {
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// The element type of a vararg's or slice's type (`&[ProvidedValue]` → `ProvidedValue`).
fn element_ty(t: &str) -> String {
    let t = t.trim();
    // (a vararg taken as `Vec<T>` or `impl IntoIterator<Item = T>`)
    for (open, close) in [("Vec<", ">"), ("impl IntoIterator<Item = ", ">"), ("impl IntoIterator<Item=", ">")] {
        if let Some(inner) = t.strip_prefix(open).and_then(|r| r.strip_suffix(close)) {
            return inner.trim().to_string();
        }
    }
    let inner = t.trim_start_matches('&').trim_start_matches('[');
    inner.split(';').next().unwrap_or(inner).trim_end_matches(']').trim().to_string()
}

/// Whether a parameter's type is a trait's (`impl DelayTime`, `impl Into<Brush>`): what it takes isn't told here.
fn takes_any(t: &str) -> bool {
    let t = plain_type_text(t);
    // (a type parameter: `T`, `R`, `T2` — not a short type's name, `Dp`)
    let type_parameter =
        !t.is_empty() && t.len() <= 2 && t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    (t.starts_with("impl") && !t.starts_with("implInto<String>") && !t.starts_with("implFn")) || type_parameter
}

/// Whether `e` reads as an object or a class's instance by Kotlin's naming: a capitalized name (`Start`) or a call
/// of one (`Detail(7)`).
fn object_like(e: &Expr) -> bool {
    let capitalized = |e: &Expr| matches!(&e.kind, ExprKind::Name(n) if n.name.starts_with(|c: char| c.is_uppercase()));
    match &e.kind {
        ExprKind::Call { callee, .. } => capitalized(callee),
        _ => capitalized(e),
    }
}

/// Whether an argument of type `a` may go to a parameter of type `p` (as far as is known).
fn compatible(a: &Ty, p: &Ty) -> bool {
    match (a, p) {
        (Ty::Unknown, _) | (_, Ty::Unknown) => true,
        (Ty::Nullable(_), Ty::Nullable(_)) => true,
        (a, Ty::Nullable(p)) => compatible(a, p),
        // ((stage 14 LISTS) a collection where another kind of Kotlin's it is is taken: `collections`)
        (a, p) if super::collections::converts(a, p) => true,
        (Ty::Int | Ty::Long | Ty::OtherInt(_), p) => p.is_number(),
        (Ty::Float | Ty::Double, p) => p.is_float(),
        (Ty::Named(x, _), Ty::Named(y, _)) => x == y,
        (Ty::Named(_, _), p) => matches!(p, Ty::Named(_, _) | Ty::Fun(_)),
        (Ty::String, p) => matches!(p, Ty::String | Ty::Named(_, _)),
        (Ty::Bool, p) => *p == Ty::Bool,
        (Ty::List(_), p) => matches!(p, Ty::List(_) | Ty::Named(_, _)),
        _ => true,
    }
}

/// A member's receiver as Kotlin types it: an Int literal's (`(-3).sign`) Kotlin's Int, which Rust's literal isn't
/// until told.
pub(crate) fn int_receiver(receiver: &Expr, recv: Out, span: Span) -> Out {
    let inner = match &receiver.kind {
        ExprKind::Paren(inner) => inner,
        _ => receiver,
    };
    if int_literal(inner).is_none() {
        return recv;
    }
    let ts = recv.ts;
    Out { ts: quote_spanned!(span=> (#ts as i32)), ..recv }
}

/// An integer literal (`2`, `-2`).
fn int_literal(e: &Expr) -> Option<&Number> {
    match &e.kind {
        ExprKind::Number(n) if n.kind == NumberKind::Int && n.radix == 10 => Some(n),
        ExprKind::Prefix { op: PrefixOp::Minus, operand } => int_literal(operand),
        _ => None,
    }
}

impl Gen<'_, '_> {
    /// (stage 17 K10) The type a parameter of a generic collection's method takes as its receiver holds it: its
    /// element's (`T`, `Self::Item`), key's or value's (`K`/`Self::K`, `V`/`Self::V`), by the receiver's type
    /// arguments (`elem_hint`); none for another parameter or a receiver not known.
    fn held_param_ty(&self, text: &str) -> Option<Ty> {
        let bare = text.trim();
        let bare = bare.strip_prefix('&').unwrap_or(bare).trim();
        let (elem, recv) = self.elem_hint.as_ref()?;
        let (key, value) = match recv.read_only().unwrap_or_else(|| recv.clone()) {
            Ty::Map(k, v) => (Some(*k), Some(*v)),
            Ty::Named(_, a) if a.len() == 2 => (Some(a[0].clone()), Some(a[1].clone())),
            _ => (None, None),
        };
        let t = match bare {
            "Self::Item" | "T" if *elem != Ty::Unknown => elem.clone(),
            "Self::K" | "K" => key?,
            "Self::V" | "V" => value?,
            _ => return None,
        };
        Some(self.dyn_norm(&t))
    }
}

/// What a kt shim's method gives, its `Self::Item`s made the receiver's element type.
fn kt_ret(c: &Ty, text: &str, elem: &Ty, recv: &Ty) -> Ty {
    match text {
        "Self::Item" | "T" => elem.clone(),
        "Option<Self::Item>" | "Option<T>" => elem.clone().nullable(),
        "Vec<Self::Item>" | "Vec<T>" => Ty::List(Box::new(elem.clone())),
        // ((stage 14 LISTS) a new shared mutable collection of them: `toMutableList()`, `toMutableSet()`,
        // `toMutableMap()`)
        "MutableList<Self::Item>" | "MutableList<T>" | "MutableSet<Self::Item>" | "MutableSet<T>" => {
            Ty::Named(text.split('<').next().unwrap_or_default().to_string(), vec![elem.clone()])
        }
        "MutableMap<Self::K, Self::V>" => match recv.read_only().unwrap_or_else(|| recv.clone()) {
            Ty::Map(k, v) => Ty::Named("MutableMap".into(), vec![*k, *v]),
            _ => c.clone(),
        },
        "Self" => recv.clone(),

        // (WP1b: fab_segmented — a pair's parts: `pair.first`, `pair.component1()`)
        "Self::A" | "Self::B" => super::expr::pair_part(recv, text),
        t if t.starts_with("Vec<IndexedValue<") => {
            Ty::List(Box::new(Ty::Named("IndexedValue".into(), vec![elem.clone()])))
        }
        _ => c.clone(),
    }
}

/// The Rust name of the suspending twin of the kt shims' method `kotlin` taking a lambda, when each of them (of every
/// trait, and the kt types' own: `KtMap::get_or_put`) has one of one name (`forEach`: `for_each_async`): what a method
/// call of it Rust finds by its name calls where its lambda suspends.
fn kt_twin(kotlin: &str) -> Option<String> {
    let items: Vec<&'static crate::index::Item> = lookup(kotlin)
        .iter()
        .filter(|i| {
            i.krate == "kompoz_runtime"
                && i.module.starts_with("kt")
                && i.kind == Kind::Method
                && i.params.iter().any(|p| p.lambda.is_some())
        })
        .collect();
    let first = items.first()?;
    items
        .iter()
        .all(|i| i.has(crate::index::flags::ASYNC_TWIN) && i.rust == first.rust)
        .then(|| format!("{}_async", first.rust))
}

/// The Kotlin names of a read-only collection type an extension of the file may extend (`fun List<String>.f`,
/// `fun Collection<T>.g`): Rust's value of it is the extension's receiver.
fn read_only_names(t: &Ty) -> &'static [&'static str] {
    match t {
        Ty::List(_) => &["List", "Collection", "Iterable"],
        Ty::Set(_) => &["Set", "Collection", "Iterable"],
        Ty::Map(..) => &["Map"],
        _ => &[],
    }
}

/// An implicit receiver's type as Kotlin's standard members see it: its value's type when that is a Kotlin
/// collection (`this` of `fun List<String>.f()`), else its Rust type's.
impl Gen<'_, '_> {
    /// The file's extension function `name` of the implicit receiver `r`'s type: by its type's name, (stage 17 K12)
    /// or its value's (an open class's objects' trait's, a collection's Kotlin kind, a nullable type's `X?`).
    pub(crate) fn receiver_extension(&self, name: &str, r: &ImplicitReceiver) -> Option<&FileFn> {
        if let Some(f) = self.file.extension(name, Some(&r.ty)) {
            return Some(f);
        }
        let v = receiver_kotlin_ty(r);
        if let Ty::Nullable(inner) = &v {
            return inner.owner().and_then(|o| self.file.extension(name, Some(&format!("{o}?"))));
        }
        Self::extension_owners(&v)
            .into_iter()
            .chain(r.value.owner().map(str::to_string))
            .find_map(|o| self.file.extension(name, Some(&o)))
    }
}

pub(crate) fn receiver_kotlin_ty(r: &ImplicitReceiver) -> Ty {
    receiver_view(&r.ty, &r.value)
}

/// [`receiver_kotlin_ty`] of an implicit receiver whose type's name is `owner` and value's type `value`.
pub(crate) fn receiver_view(owner: &str, value: &Ty) -> Ty {
    // ((stage 14 LISTS) kt's shared mutable ones too: their Kotlin type is theirs)
    if value.mutable_collection().is_some() {
        return value.clone();
    }
    match value {
        v @ (Ty::List(_) | Ty::Set(_) | Ty::Map(..)) => v.clone(),
        // ((stage 17 K12) a nullable one, `this` of `fun String?.f()`: the nullable's members, `isNullOrEmpty()`)
        v @ Ty::Nullable(_) => v.clone(),
        _ => Ty::from_rust(owner),
    }
}

/// `path` with its last name `name` (a function's suspending twin: `kt::with` → `kt::with_async`).
fn renamed_last(path: TokenStream, name: &str) -> TokenStream {
    use proc_macro2::TokenTree;
    let mut all: Vec<TokenTree> = path.into_iter().collect();
    if let Some(TokenTree::Ident(i)) = all.iter_mut().rev().find(|t| matches!(t, TokenTree::Ident(_))) {
        *i = ident(name, i.span());
    }
    all.into_iter().collect()
}

/// Kotlin members a Rust type the generator meets may have a method of its own named so: called through the kt
/// shims' trait only when the receiver's type is known.
fn ambiguous_member(name: &str) -> bool {
    matches!(
        name,
        "first"
            | "last"
            | "get"
            | "contains"
            | "remove"
            | "split"
            | "replace"
            | "trim"
            | "find"
            | "repeat"
            | "map"
            | "filter"
            | "forEach"
            | "isEmpty"
            | "size"
            | "count"
            | "sum"
            | "any"
            | "all"
            | "joinToString"
            | "take"
            | "drop"
            | "reversed"
            | "sorted"
            | "max"
            | "min"
            | "add"
            | "indexOf"
            | "lines"
            | "startsWith"
            | "endsWith"
            | "length"
            | "toInt"
            | "toFloat"
    )
}

/// A scope function's lambda lent the value as `lent` (`&mut Self`, `&mut T`) made a receiver lambda of `ty`'s type
/// (Kotlin's `T.() -> R` of `apply`, `run`, `with`), the type known.
fn receiver_of_self(c: &mut Callee, ty: &Ty, lent: &str) {
    let Some(owner) = ty.owner().map(str::to_string) else { return };
    for p in c.params.iter_mut() {
        if let Some(l) = p.lambda.as_mut()
            && l.receiver.is_none()
            && l.inputs.first().is_some_and(|i| i.trim() == lent)
        {
            l.receiver = Some(owner.clone());
            l.receiver_value = Some(ty.clone());
        }
    }
}

/// The layout scope (Kotlin's receiver marked `@LayoutScopeMarker`) a foundation layout's `content` lambda has in
/// Kotlin, which its Rust closure doesn't take: a Row's (and FlowRow's) `RowScope`, a Column's `ColumnScope`, a Box's
/// `BoxScope` (it hides the outer ones, as the marker's DSL rule does: `Row { Box { AnimatedVisibility(…) } }` is the
/// plain one).
pub(crate) fn layout_scope_of(c: &Callee) -> Option<&'static str> {
    let item = c.item?;
    if !item.owner.is_empty() {
        return None;
    }
    match (item.krate, item.rust) {
        ("kompoz_foundation", "Row" | "FlowRow") => Some("RowScope"),
        ("kompoz_foundation", "Column" | "FlowColumn") => Some("ColumnScope"),
        ("kompoz_foundation", "Box" | "BoxWithConstraints") => Some("BoxScope"),
        // (WP4b: bar) Material's components whose `content` is a layout scope's lambda in Kotlin (their Rust closure
        // takes none): a NavigationBar's `RowScope` (`RowScope.NavigationBarItem` inside).
        ("kompoz_material3", "NavigationBar") => Some("RowScope"),
        // (WP4a: toolbar) a floating toolbar's content and its leading and trailing content: a horizontal one's
        // `RowScope`, a vertical one's `ColumnScope` (`RowScope.AnimatedVisibility` inside).
        ("kompoz_material3", "HorizontalFloatingToolbar" | "HorizontalFloatingToolbarWithFab") => Some("RowScope"),
        ("kompoz_material3", "VerticalFloatingToolbar" | "VerticalFloatingToolbarWithFab") => Some("ColumnScope"),
        // (WP4a: top app bars) a top app bar's actions: Kotlin's `actions: @Composable RowScope.() -> Unit`.
        (
            "kompoz_material3",
            "TopAppBar"
            | "TopAppBarWithSubtitle"
            | "CenterAlignedTopAppBar"
            | "MediumTopAppBar"
            | "MediumFlexibleTopAppBar"
            | "LargeTopAppBar"
            | "LargeFlexibleTopAppBar"
            | "TwoRowsTopAppBar",
        ) => Some("RowScope"),
        // (WP4a: bottom app bars) a bottom app bar's actions or content, a flexible one's content: Kotlin's
        // `@Composable RowScope.() -> Unit` (its floating action button's lambda takes none).
        ("kompoz_material3", "BottomAppBar" | "BottomAppBarWithContent" | "FlexibleBottomAppBar") => Some("RowScope"),
        // (WP7: search/tooltips) the search bars' `content: @Composable ColumnScope.() -> Unit`, AppBarWithSearch's
        // `actions: @Composable (RowScope.() -> Unit)?` (`AnimatedVisibility` in them is the scope's).
        (
            "kompoz_material3",
            "SearchBarWithContent"
            | "DockedSearchBar"
            | "StringSearchBar"
            | "StringDockedSearchBar"
            | "ExpandedFullScreenSearchBar"
            | "ExpandedFullScreenContainedSearchBar"
            | "ExpandedDockedSearchBar"
            | "ExpandedDockedSearchBarWithGap",
        ) => Some("ColumnScope"),
        ("kompoz_material3", "AppBarWithSearch") => Some("RowScope"),
        _ => None,
    }
}

/// The Kotlin type a kt shim trait's members are of (`KtStr`: `String`'s).
fn kt_type_name(via: &str) -> &str {
    match via {
        "KtStr" => "String",
        "KtNullableStr" => "String?",
        "KtList" | "KtListOfLists" | "KtListOfNullable" => "List",
        "KtMutableList" => "MutableList",
        "KtMapExt" => "Map",
        "KtChar" => "Char",
        "KtFloat" => "Float",
        "KtNumber" => "Int",
        "KtPair" | "KtComponents" => "Pair",
        "KtComponent3" | "KtTriple" => "Triple",
        "KtResult" => "Result",
        "KtClosedRange" => "ClosedRange",
        "KtScope" => "Any",
        other => other,
    }
}

impl Gen<'_, '_> {
    /// The error of a method call `name` on a value (`recv`) of a type KompozR can't tell, which types `owners` have
    /// a method of that name fitting its arguments: Kotlin's own knowledge of the type asked for, where it is written
    /// (a local's declaration, a lambda's parameter; a value of another expression held in a local first).
    pub(crate) fn unknown_receiver_message(&self, recv: Option<&Expr>, name: &str, mut owners: Vec<String>) -> String {
        owners.sort();
        owners.dedup();
        let which = match owners.as_slice() {
            [a] => format!("{a} has one"),
            [a, b] => format!("{a} and {b} have one"),
            _ => format!("{} and {} have one", owners[..owners.len() - 1].join(", "), owners[owners.len() - 1]),
        };
        let tell = format!("KompozR can't tell which `{name}` it calls ({which})");
        let local = |n: &str| self.scopes.iter().rev().find_map(|s| s.get(n)).map(|l| l.kind.clone());
        match recv.map(|e| &e.kind) {
            Some(ExprKind::Name(n)) if n.name == "it" && local("it") == Some(LocalKind::LambdaParam) => {
                format!("name the lambda's parameter and write its type: {tell} (`{{ x: Type -> x.{name}(…) }}`)")
            }
            Some(ExprKind::Name(n)) => match local(&n.name) {
                Some(LocalKind::LambdaParam) => {
                    format!("write `{0}`'s type: {tell} (`{{ {0}: Type -> … }}`)", n.name)
                }
                Some(LocalKind::Delegated) => format!("write `{0}`'s type: {tell} (`val {0}: Type by …`)", n.name),
                Some(LocalKind::Val | LocalKind::Var) => {
                    format!("write `{0}`'s type: {tell} (`val {0}: Type = …`)", n.name)
                }
                Some(LocalKind::Param) => format!("{tell}: `{}`'s declared type doesn't tell it", n.name),
                // (a value the generator doesn't see declared: another file's)
                _ => format!("{tell}: `{}` is declared where KompozR can't see its type", n.name),
            },
            _ => format!(
                "write the type of the value `{name}` is called on: {tell} (a `val x: Type = …` of it, then \
                 `x.{name}(…)`)"
            ),
        }
    }
}

/// Whether a value of type `t` has no method `name` of its own (a member extension of a scope may be meant).
fn owner_has_no(t: &Ty, name: &str) -> bool {
    t.owner().is_none_or(|o| members_of(o, name).next().is_none())
}

/// Whether a parameter's Rust type is a type parameter (`T`): what a generic member extension extends.
pub(crate) fn is_type_parameter(ty: &str) -> bool {
    let t = ty.trim();
    t.len() == 1 && t.chars().all(|c| c.is_ascii_uppercase())
}

/// The lambda a block ends in, if it ends in one (a branch of an `if` given to a lambda parameter).
fn lambda_branch(block: &Block) -> Option<&Lambda> {
    match block.stmts.last().map(|s| &s.kind) {
        Some(StmtKind::Expr(Expr { kind: ExprKind::Lambda(l), .. })) => Some(l),
        Some(StmtKind::Expr(e)) => safe_let_lambda(e).map(|(_, _, inner)| inner),
        _ => None,
    }
}

/// The SAM constructor of a parameter type (`InputTransformation`, in an `Option` or not): a free function of the
/// type's name taking one lambda and giving the type (`input_transformation`, Kotlin's `InputTransformation { … }`).
fn sam_constructor(ty: &str) -> Option<&'static crate::index::Item> {
    let t = plain_type_text(ty);
    let t = t.strip_prefix("Option<").and_then(|r| r.strip_suffix('>')).unwrap_or(&t).to_string();
    if !plain_path(&t) {
        return None;
    }
    let name = t.rsplit("::").next()?;
    free_functions(name).find(|f| {
        f.params.len() == 1 && f.params[0].lambda.is_some() && plain_type_text(f.ret).rsplit("::").next() == Some(name)
    })
}

/// A member extension's callee without its first parameter (the value it extends, given as the receiver).
fn scoped_rest(item: &'static crate::index::Item) -> Callee {
    let c = Callee::from_item(item);
    Callee { params: c.params[1..].to_vec(), ..c }
}

/// The arguments of `listOf(…)` (or another of Kotlin's collection makers whose elements' type is inferred).
pub(crate) fn list_of_call(e: &Expr) -> Option<&[Arg]> {
    let ExprKind::Call { callee, type_args, args, trailing_lambda: None } = &e.kind else { return None };
    let ExprKind::Name(n) = &callee.kind else { return None };
    let maker = matches!(
        n.name.as_str(),
        "listOf" | "mutableListOf" | "arrayListOf" | "arrayOf" | "setOf" | "mutableSetOf" | "hashSetOf" | "linkedSetOf"
    );
    (maker && type_args.is_empty()).then_some(args.as_slice())
}

/// The shared trait object a Rust type's text is (`Rc<dyn NavKey>`, `Arc<dyn Shape>`): its text, spaces as written.
fn shared_object(ty: &str) -> Option<String> {
    let t = plain_type_text(ty);
    let shared = t.starts_with("Rc<dyn") || t.starts_with("Arc<dyn");
    let closure = t.contains("dynFn") || t.contains("dyn::core::ops::Fn");
    (shared && !closure).then(|| ty.trim().to_string())
}

/// Two elements' types as one (Kotlin's common supertype, as far as lists of values go): nullable if either is,
/// a list of lists' elements unified.
pub(crate) fn merge_elements(a: Ty, b: Ty) -> Ty {
    match (a, b) {
        (Ty::Unknown, b) => b,
        (a, Ty::Unknown) => a,
        (Ty::Nullable(x), Ty::Nullable(y)) => Ty::Nullable(Box::new(merge_elements(*x, *y))),
        (Ty::Nullable(x), y) | (y, Ty::Nullable(x)) => Ty::Nullable(Box::new(merge_elements(*x, y))),
        (Ty::List(x), Ty::List(y)) => Ty::List(Box::new(merge_elements(*x, *y))),
        (Ty::Set(x), Ty::Set(y)) => Ty::Set(Box::new(merge_elements(*x, *y))),
        // (WP8: a sealed class's value beside its nested subclass's — `PaneExpansionAnchor.Proportion(0f)` and
        // `PaneExpansionAnchor.Offset.fromStart(240.dp)` —: the sealed class)
        (Ty::Named(x, _), b @ Ty::Named(..)) if matches!(&b, Ty::Named(y, _) if nested_in(&x, y)) => b,
        (a, _) => a,
    }
}

/// Whether the Rust type `inner` is a type Kotlin nests in `outer` (`PaneExpansionAnchorOffset`, Kotlin's
/// `PaneExpansionAnchor.Offset`, in `PaneExpansionAnchor`): a subclass of the sealed class it is in, which Rust
/// converts to it (`From`).
/// A type's name as an expression writes it (`Home`, `NavBackStackSamples.Home`).
fn dotted(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Name(n) => Some(n.name.clone()),
        ExprKind::Member { receiver, safe: false, name } => Some(format!("{}.{}", dotted(receiver)?, name.name)),
        _ => None,
    }
}

pub(crate) fn nested_in(inner: &str, outer: &str) -> bool {
    inner != outer
        && crate::index::kotlin_type(inner)
            .strip_prefix(crate::index::kotlin_type(outer))
            .is_some_and(|rest| rest.starts_with('.'))
}

/// `x?.let { name -> { … } }`: a lambda made of a nullable value, or `null` (a nullable slot's argument —
/// `supportingText = text?.let { t -> { Text(t) } }`): the value, the `let` lambda (its one parameter, named or
/// `it`) and the lambda it gives.
fn safe_let_lambda(e: &Expr) -> Option<(&Expr, &Lambda, &Lambda)> {
    let ExprKind::Call { callee, type_args, args, trailing_lambda: Some(l) } = &e.kind else { return None };
    let ExprKind::Member { receiver, safe: true, name } = &callee.kind else { return None };
    if name.name != "let" || !type_args.is_empty() || !args.is_empty() {
        return None;
    }
    if l.params.as_ref().is_some_and(|ps| ps.len() != 1 || !matches!(ps[0].binding, Binding::Name(_))) {
        return None;
    }
    match l.body.stmts.as_slice() {
        [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Lambda(inner), .. }), .. }] => Some((receiver, l, inner)),
        _ => None,
    }
}

/// Whether an expression is an `if` with an `else` whose branches end in lambdas (or `null`, or such an `if`): what a
/// lambda parameter takes as lambdas given alone.
fn lambda_if(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::If { then, otherwise: Some(otherwise), .. } => {
            lambda_branch(then).is_some() || lambda_branch(otherwise).is_some()
        }
        ExprKind::Paren(inner) => lambda_if(inner),
        _ => false,
    }
}

/// (WP8) The result type of the API function `kotlin` when it has one type parameter `T` its result names
/// (`Rc<dyn ThreePaneScaffoldNavigator<T>>`) and the call gives one type argument: what the argument types.
fn generic_result_of(kotlin: &str, type_args: usize) -> Option<String> {
    if type_args != 1 {
        return None;
    }
    let mut results = crate::index::lookup(kotlin).iter().filter(|i| {
        // (only the result tells its type parameter, and it has no other: the parameters don't name it)
        i.kind == crate::index::Kind::Function
                && i.owner.is_empty()
                && names_type_param(i.ret)
                && !i.ret.starts_with("impl ")
                // (a shared trait object of it, or it — `viewModel<T>()`, `decodeFromSavedState<T>(…)` —, or a type of
                // it — (stage 20) `spring<Float>(…)`'s `SpringSpec<T>`, whose `T` only a defaulted parameter names —:
                // what Rust can't infer the parameter of from its use)
                && !i.params.iter().any(|p| p.default == crate::index::Default::None && names_type_param(p.ty))
                && !i.ret.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| {
                    w.len() == 1 && w != "T" && w.chars().all(|c| c.is_ascii_uppercase())
                })
    });
    let ret = results.next()?.ret;
    // (every overload of that name giving the same: an unambiguous result)
    results.all(|i| i.ret == ret).then(|| ret.to_string())
}

/// Whether a Rust type names the generic parameter `T` (as a whole word).
fn names_type_param(ty: &str) -> bool {
    ty.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == "T")
}

/// `ty` with the word `T` replaced by `arg`.
fn substitute_type_param(ty: &str, arg: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    for c in ty.chars().chain(std::iter::once('\0')) {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        // (the std pointers named as the generated code reaches them)
        out.push_str(match word.as_str() {
            "T" => arg,
            "Rc" => "::std::rc::Rc",
            "Arc" => "::std::sync::Arc",
            w => w,
        });
        word.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

/// Whether some type of the API has a `#[named]` method of Rust name `rust` with a defaulted parameter (one the macros
/// may rewrite into its builder, the macros' index's).
fn named_method(rust: &str) -> bool {
    crate::index::ITEMS.iter().any(|i| {
        i.rust == rust
            && i.kind == crate::index::Kind::Method
            && i.has(crate::index::flags::NAMED)
            && i.params.iter().any(|p| matches!(p.default, crate::index::Default::Rust(_)))
    })
}

/// Whether a value given a local function's `String` (Kotlin's `String` or `CharSequence`) parameter is a text of
/// another type (an AnnotatedString), or of a type not told: given as `Into<String>` makes it.
fn other_text(t: &Ty) -> bool {
    matches!(t, Ty::Unknown) || matches!(t, Ty::Named(n, _) if n == "AnnotatedString")
}

/// (stage 16 K6) Whether a parameter's Rust type is what a composition composes, `impl Content` (`+ 'static`).
fn is_content_param(ty: &str) -> bool {
    let t: String = ty.split_whitespace().collect();
    t == "implContent" || t.starts_with("implContent+")
}

/// (stage 17 K7) The operator a number's operator function called by name is (`n.plus(1)` → `n + 1`,
/// `n.unaryMinus()` → `-n`), on the local `it` (a safe call's value).
fn number_operator(it: &Ident, name: &Ident, args: &[ArgRef]) -> Option<Expr> {
    let receiver = Expr { kind: ExprKind::Name(it.clone()), loc: it.loc };
    number_operator_of(&receiver, name, args)
}

/// [`number_operator`] of the receiver `receiver`.
fn number_operator_of(receiver: &Expr, name: &Ident, args: &[ArgRef]) -> Option<Expr> {
    let loc = Loc { start: receiver.loc.start, end: name.loc.end };
    let op = match name.name.as_str() {
        "plus" => BinaryOp::Add,
        "minus" => BinaryOp::Sub,
        "times" => BinaryOp::Mul,
        "div" => BinaryOp::Div,
        "rem" => BinaryOp::Rem,
        "unaryMinus" | "unaryPlus" if args.is_empty() => {
            let op = if name.name == "unaryMinus" { PrefixOp::Minus } else { PrefixOp::Plus };
            let operand = Box::new(Expr { kind: ExprKind::Paren(Box::new(receiver.clone())), loc: receiver.loc });
            return Some(Expr { kind: ExprKind::Prefix { op, operand }, loc });
        }
        _ => return None,
    };
    let [ArgRef { name: None, spread: false, value: ArgValue::Expr(value), .. }] = args else { return None };
    Some(Expr {
        kind: ExprKind::Paren(Box::new(Expr {
            kind: ExprKind::Binary {
                op,
                lhs: Box::new(Expr { kind: ExprKind::Paren(Box::new(receiver.clone())), loc: receiver.loc }),
                rhs: Box::new((*value).clone()),
            },
            loc,
        })),
        loc,
    })
}

/// (stage 18 E) What a lambda parameter's result is made, of Kotlin's type of it: a `CharSequence?`'s text, a
/// `Number`'s value (the charts' lambdas of an `ExtraStore`).
fn converted_result(ty: &str) -> Option<&'static str> {
    let ty = ty.replace(' ', "");
    if !ty.starts_with("implFn(&ExtraStore)->") {
        None
    } else if ty.contains("->Option<AnnotatedString>") {
        Some("AnnotatedString")
    } else {
        ty.contains("->SeriesValue").then_some("SeriesValue")
    }
}

#[cfg(test)]
mod generic_result_tests {
    use super::{names_type_param, substitute_type_param};

    #[test]
    fn a_result_naming_its_type_parameter_is_typed_by_the_argument() {
        assert!(names_type_param("Rc<dyn ThreePaneScaffoldNavigator<T>>"));
        assert!(!names_type_param("Rc<dyn TooltipState>"));
        assert_eq!(
            substitute_type_param("Rc<dyn ThreePaneScaffoldNavigator<T>>", "i32"),
            "::std::rc::Rc<dyn ThreePaneScaffoldNavigator<i32>>"
        );
    }
}
