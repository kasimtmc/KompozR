//! (stage 17 K12) The covariance of Kotlin's own generic types: a `List<Dog>` is a `List<Animal>` (`List<out E>`), as
//! are `Set<out E>`, `Map<K, out V>`'s values, `Collection`/`Iterable` (lists here; (stage 20) a set given as one,
//! `Set<Dog>` as `Iterable<Animal>` or `Iterable<Dog>`, its elements in a list), `Pair<out A, out B>`, a nullable
//! of one, a function type's result (`() -> Dog` an `() -> Animal`) and its parameters the other way (`(Animal) ->
//! Unit` a `(Dog) -> Unit`), each nested in the others (`List<List<Dog>>`). Rust's types are invariant: where the
//! wider type is taken, the value is mapped — each element made the wider type by its own coercion ([`Gen::coerce`]:
//! `Dog` → `Rc<dyn AnimalOpen>`, a class's value → its interface's object, anything → `Any`'s), a function wrapped.
//!
//! | Kotlin | Rust |
//! |---|---|
//! | `names(dogs)`, `names(xs: List<Animal>)` | `names(dogs.into_iter().map(\|x\| -> Rc<dyn AnimalOpen> { … }).collect::<Vec<_>>())` |
//! | `val m: Map<String, Animal> = dogsByName` | `… .into_iter().map(\|(k, v)\| (k, …)).collect::<KtMap<_, _>>()` |
//! | `make(dogMaker)`, `make(f: () -> Animal)` | `{ let f = dog_maker; move \|\| -> Rc<dyn AnimalOpen> { … f() … } }` |
//!
//! Kotlin's object is the same list seen as the wider type; the mapped one is a new list of the same elements (the
//! elements' objects are shared, as a class's value coerced is): `===` of the two is false, and a mutable list given as
//! a `List<Animal>` is read when given (Kotlin's `List` of it is live) — as a mutable one given as its read-only kind
//! is already (`collections`). A `MutableList<E>` is invariant in Kotlin too: nothing is mapped into one.
//!
//! The user's own generic classes and interfaces have their declaration-site variance mapped by `variance`.

use super::Gen;
use super::resolve::{FunTy, Ty};
use crate::ast::Expr;
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote_spanned};

/// Kotlin's covariant collection kinds a Rust type is one of (its Kotlin kind, its element type(s)).
#[derive(Clone, Debug, PartialEq)]
enum Shape {
    List(Ty),
    Set(Ty),
    Map(Ty, Ty),
}

/// What a value of `t` is as one of Kotlin's read-only collections (a mutable one, a view, a state list too), and
/// whether its elements are read by a snapshot (`to_vec`, `to_set`, `to_map`) rather than taken.
fn shape(t: &Ty) -> Option<(Shape, Option<&'static str>)> {
    match t {
        Ty::List(e) => Some((Shape::List((**e).clone()), None)),
        Ty::Set(e) => Some((Shape::Set((**e).clone()), None)),
        Ty::Map(k, v) => Some((Shape::Map((**k).clone(), (**v).clone()), None)),
        Ty::Named(n, a) => match (n.as_str(), a.as_slice()) {
            // (kt's read-only set and map by their Rust names, as a call's result may be typed)
            ("KtSet", [e]) => Some((Shape::Set(e.clone()), None)),
            ("KtMap", [k, v]) => Some((Shape::Map(k.clone(), v.clone()), None)),
            ("MutableList" | "ListView" | "SnapshotStateList", [e]) => Some((Shape::List(e.clone()), Some("to_vec"))),
            ("MutableSet" | "SetView", [e]) => Some((Shape::Set(e.clone()), Some("to_set"))),
            ("MutableMap" | "MapView" | "SnapshotStateMap", [k, v]) => {
                Some((Shape::Map(k.clone(), v.clone()), Some("to_map")))
            }
            _ => None,
        },
        _ => None,
    }
}

/// The read-only collection kind a place of `t` takes (a view of one: `ListView` — what a function's `List`
/// parameter is —, `SetView`, `MapView`), with its element type(s).
fn target(t: &Ty) -> Option<(Shape, Option<&'static str>)> {
    match t {
        Ty::List(_) | Ty::Set(_) | Ty::Map(..) => shape(t),
        Ty::Named(n, a) => match (n.as_str(), a.as_slice()) {
            ("ListView", [e]) => Some((Shape::List(e.clone()), Some("ListView"))),
            ("SetView", [e]) => Some((Shape::Set(e.clone()), Some("SetView"))),
            ("MapView", [k, v]) => Some((Shape::Map(k.clone(), v.clone()), Some("MapView"))),
            _ => None,
        },
        _ => None,
    }
}

/// The element type of a flow of any kind (`Flow<T>`, a `StateFlow<T>`, a `SharedFlow<T>`, their mutable ones): each
/// a `Flow<out T>` in Kotlin.
fn flow_element(t: &Ty) -> Option<Ty> {
    match t {
        Ty::Named(n, a) if a.len() == 1 => {
            matches!(n.as_str(), "Flow" | "StateFlow" | "MutableStateFlow" | "SharedFlow" | "MutableSharedFlow")
                .then(|| a[0].clone())
        }
        _ => None,
    }
}

/// The element type of a place taking a `Flow<T>`. (A `StateFlow<T>` of a wider `T` isn't made of a narrower one: its
/// value is read at any time by any thread, which a mapped view of another's would need to be `Send` for — see
/// stage16-followups.)
fn flow_target(t: &Ty) -> Option<Ty> {
    match t {
        Ty::Named(n, a) if n == "Flow" && a.len() == 1 => Some(a[0].clone()),
        _ => None,
    }
}

/// The element type of a list or set a literal may be written for: a read-only one, a view, a mutable one (Kotlin's
/// `mutableListOf(…)` is told its type argument as `listOf(…)` is).
fn literal_element(t: &Ty) -> Option<Ty> {
    match target(&t.non_null()) {
        Some((Shape::List(x) | Shape::Set(x), _)) => Some(x),
        _ => match t.non_null() {
            Ty::Named(n, a) if a.len() == 1 && matches!(n.as_str(), "MutableList" | "MutableSet") => Some(a[0].clone()),
            _ => None,
        },
    }
}

/// A collection `t` (a list, a set, of any kind) of the element type `of`'s (a list or set too) has: what a literal
/// told its elements' type by `of` ([`Gen::expect_elements`]) gives.
pub(crate) fn with_element_of(t: &Ty, of: &Ty) -> Ty {
    let Some(elem) = literal_element(of) else { return t.clone() };
    match t {
        Ty::List(_) => Ty::List(Box::new(elem)),
        Ty::Set(_) => Ty::Set(Box::new(elem)),
        Ty::Named(n, a) if a.len() == 1 => Ty::Named(n.clone(), vec![elem]),
        t => t.clone(),
    }
}

impl Gen<'_, '_> {
    /// A place's type for a [`Want`](super::expr::Want)'s `to_ty`.
    pub(crate) fn want_ty(&mut self, t: Ty) -> usize {
        self.control.want_tys.push(t);
        self.control.want_tys.len() - 1
    }

    /// A collection literal (`listOf(…)`, `setOf(…)`, `arrayOf(…)`, `mutableListOf(…)`, …) written where a list or
    /// set of `to`'s element type is taken (a declared type, a parameter's, a function's result): its elements told
    /// that type, as Kotlin infers the literal's type argument from the expected type — `listOf(Dog(…), Cow(…))` a
    /// `List<Animal>`, `listOf(1, "a")` a `List<Any>` —, each made it by its coercion (`call`'s `expected_elem`).
    /// Whether it is one.
    pub(crate) fn expect_elements(&mut self, e: &Expr, to: &Ty) -> bool {
        if super::call::list_of_call(e).is_none() {
            return false;
        }
        let Some(elem) = literal_element(to).map(|x| self.dyn_norm(&x)) else { return false };
        if elem == Ty::Unknown || elem.is_vague() {
            return false;
        }
        self.expected_elem = Some(elem);
        true
    }

    /// Whether `to` is a list or set (a mutable one too) whose elements are made of other values (the user's
    /// interface or open class, a sealed class, `Any`: [`Gen::takes_coerced`]; lists of them): what a literal given
    /// there is told its element type by.
    pub(crate) fn takes_coerced_elements(&self, to: &Ty) -> bool {
        match literal_element(to).map(|x| self.dyn_norm(&x)) {
            Some(x) if literal_element(&x).is_some() => self.takes_coerced_elements(&x),
            Some(x) => !matches!(x.non_null(), Ty::Map(..) | Ty::Pair(..)) && self.takes_coerced(&x),
            None => false,
        }
    }

    /// Whether a value of `from` goes where `to` is taken by Kotlin's covariance of its own generic types, an element
    /// (a value, a result) of it made the wider type (see the module's doc).
    pub(crate) fn covariant(&self, from: &Ty, to: &Ty) -> bool {
        match (from, to) {
            (Ty::Nullable(f), Ty::Nullable(t)) => self.covariant(f, t),
            (f, Ty::Nullable(t)) => self.covariant(f, t),
            (Ty::Pair(fa, fb), Ty::Pair(ta, tb)) => {
                (self.part_coerces(fa, ta) || fa == ta || self.same(fa, ta))
                    && (self.part_coerces(fb, tb) || fb == tb || self.same(fb, tb))
                    && (self.part_coerces(fa, ta) || self.part_coerces(fb, tb))
            }
            (Ty::Fun(f), Ty::Fun(t)) => self.fun_covariant(f, t),
            _ if flow_element(from).is_some() && flow_target(to).is_some() => {
                self.part_coerces(&flow_element(from).expect("a flow"), &flow_target(to).expect("a flow"))
            }
            _ => match (shape(from), target(to)) {
                (Some((Shape::List(a), _)), Some((Shape::List(b), _)))
                | (Some((Shape::Set(a), _)), Some((Shape::Set(b), _))) => self.part_coerces(&a, &b),
                // ((stage 20) a set where an `Iterable` or a `Collection` is taken — a list here, a view of one —:
                // its elements in a list, made the wider type if they aren't it, as Kotlin's `Set<out E>` is a
                // `Collection<E>`)
                (Some((Shape::Set(a), _)), Some((Shape::List(b), Some(_)))) => {
                    self.part_coerces(&a, &b) || (a != Ty::Unknown && self.same(&a, &b))
                }
                (Some((Shape::Map(ka, a), _)), Some((Shape::Map(kb, b), _))) => {
                    (ka == kb || self.same(&ka, &kb)) && self.part_coerces(&a, &b)
                }
                _ => false,
            },
        }
    }

    /// Whether an element of `a` is mapped to `b` (a coercion of its own, or a covariance nested).
    fn part_coerces(&self, a: &Ty, b: &Ty) -> bool {
        let (a, b) = (self.dyn_norm(a), self.dyn_norm(b));
        if a == b || a == Ty::Unknown || b == Ty::Unknown || b.is_vague() {
            return false;
        }
        self.covariant(&a, &b) || self.coerces(&a, &b)
    }

    /// Two types Rust writes alike (the user's shared objects as `Rc<dyn …>` or by name).
    fn same(&self, a: &Ty, b: &Ty) -> bool {
        self.dyn_norm(a) == self.dyn_norm(b)
    }

    /// A function type's covariance: its result's (made the wider type), its parameters' contravariance (a value
    /// of the narrower type given to the function as its own type), one of them at least; its receiver and
    /// suspension alike.
    fn fun_covariant(&self, f: &FunTy, t: &FunTy) -> bool {
        if f.params.len() != t.params.len() || f.suspend != t.suspend || f.receiver.is_some() || t.receiver.is_some() {
            return false;
        }
        let ret = self.part_coerces(&f.ret, &t.ret);
        let ret_ok = ret || self.same(&f.ret, &t.ret);
        let params: Vec<bool> = f.params.iter().zip(&t.params).map(|(fp, tp)| self.part_coerces(tp, fp)).collect();
        let params_ok = f.params.iter().zip(&t.params).zip(&params).all(|((fp, tp), c)| *c || self.same(fp, tp));
        ret_ok && params_ok && (ret || params.iter().any(|c| *c))
    }

    /// A value of `from` where `to` is taken by covariance ([`Gen::covariant`]): mapped.
    pub(crate) fn covariant_coerce(&mut self, v: TokenStream, from: &Ty, to: &Ty, span: Span) -> TokenStream {
        match (from, to) {
            (Ty::Nullable(f), Ty::Nullable(t)) => {
                let x = self.fresh("x", span);
                let inner = self.covariant_coerce(quote_spanned!(span=> #x), f, t, span);
                return quote_spanned!(span=> ::core::option::Option::map(#v, |#x| #inner));
            }
            (f, Ty::Nullable(t)) => {
                let inner = self.covariant_coerce(v, f, t, span);
                return quote_spanned!(span=> ::core::option::Option::Some(#inner));
            }
            (Ty::Pair(fa, fb), Ty::Pair(ta, tb)) => {
                let (a, b) = (self.fresh("a", span), self.fresh("b", span));
                let ma = self.part_coerce(quote_spanned!(span=> #a), fa, ta, span);
                let mb = self.part_coerce(quote_spanned!(span=> #b), fb, tb, span);
                return quote_spanned!(span=> { let (#a, #b) = #v; (#ma, #mb) });
            }
            (Ty::Fun(f), Ty::Fun(t)) => return self.fun_coerce(v, f, t, span),
            _ => {}
        }
        // (a flow, a state or shared flow as one: its values mapped as they come, the flow collected still)
        if let (Some(a), Some(b)) = (flow_element(from), flow_target(to)) {
            let x = self.fresh("x", span);
            let m = self.part_coerce(quote_spanned!(span=> #x), &a, &b, span);
            let co = super::respan(self.cx.paths.coroutines.clone(), span);
            return quote_spanned!(span=> #co::Flow::map(&#co::AsFlow::as_flow(&#v), move |#x| #m));
        }
        let (Some((from_shape, snapshot)), Some((to_shape, view))) = (shape(from), target(to)) else { return v };
        let kt = self.kt(span);
        let elements = match snapshot {
            Some(m) => {
                let m = format_ident!("{}", m, span = span);
                let v = super::cast_operand(v);
                quote_spanned!(span=> #v.#m())
            }
            None => v,
        };
        let x = self.fresh("x", span);
        match (from_shape, to_shape) {
            (Shape::List(a) | Shape::Set(a), Shape::List(b)) => {
                let m = self.part_coerce(quote_spanned!(span=> #x), &a, &b, span);
                let list = quote_spanned!(span=> ::core::iter::Iterator::collect::<::std::vec::Vec<_>>(
                    ::core::iter::Iterator::map(::core::iter::IntoIterator::into_iter(#elements), |#x| #m)));
                match view {
                    Some(_) => quote_spanned!(span=> #kt::ListView::from(#list)),
                    None => list,
                }
            }
            (Shape::Set(a), Shape::Set(b)) => {
                let m = self.part_coerce(quote_spanned!(span=> #x), &a, &b, span);
                let set = quote_spanned!(span=> ::core::iter::Iterator::collect::<#kt::KtSet<_>>(
                    ::core::iter::Iterator::map(::core::iter::IntoIterator::into_iter(#elements), |#x| #m)));
                match view {
                    Some(_) => quote_spanned!(span=> #kt::SetView::from(#set)),
                    None => set,
                }
            }
            (Shape::Map(_, a), Shape::Map(_, b)) => {
                let k = self.fresh("k", span);
                let m = self.part_coerce(quote_spanned!(span=> #x), &a, &b, span);
                let map = quote_spanned!(span=> ::core::iter::Iterator::collect::<#kt::KtMap<_, _>>(
                    ::core::iter::Iterator::map(::core::iter::IntoIterator::into_iter(#elements),
                        |(#k, #x)| (#k, #m))));
                match view {
                    Some(_) => quote_spanned!(span=> #kt::MapView::from(#map)),
                    None => map,
                }
            }
            _ => elements,
        }
    }

    /// An element `v` of `a` as `b`: nested covariance, else its coercion; as it is where neither applies.
    fn part_coerce(&mut self, v: TokenStream, a: &Ty, b: &Ty, span: Span) -> TokenStream {
        let (na, nb) = (self.dyn_norm(a), self.dyn_norm(b));
        if na == nb {
            return v;
        }
        if self.covariant(&na, &nb) {
            return self.covariant_coerce(v, &na, &nb, span);
        }
        if self.coerces(&na, &nb) {
            return self.coerce(v, &na, &nb, span);
        }
        v
    }

    /// A function of `f` as one of `t`: a closure calling it, each argument (of `t`'s parameter type, the narrower)
    /// made the type `f`'s parameter takes, its result made `t`'s. Shared (`Rc<dyn Fn>`) where `t`'s is.
    fn fun_coerce(&mut self, v: TokenStream, f: &FunTy, t: &FunTy, span: Span) -> TokenStream {
        let inner = self.fresh("f", span);
        let names: Vec<proc_macro2::Ident> =
            (0..t.params.len()).map(|i| format_ident!("__kz_p{i}", span = span)).collect();
        let mut args = Vec::new();
        let mut typed = Vec::new();
        for ((n, tp), fp) in names.iter().zip(&t.params).zip(&f.params) {
            let tt = self.rust_of_ty(tp, span);
            typed.push(quote_spanned!(span=> #n: #tt));
            args.push(self.part_coerce(quote_spanned!(span=> #n), tp, fp, span));
        }
        let call = quote_spanned!(span=> #inner(#(#args),*));
        let r = self.fresh("r", span);
        let m = self.part_coerce(quote_spanned!(span=> #r), &f.ret, &t.ret, span);
        let ret = quote_spanned!(span=> { let #r = #call; #m });
        let rt = self.rust_of_ty(&t.ret, span);
        let closure = quote_spanned!(span=> move |#(#typed),*| -> #rt #ret);
        if t.shared {
            let tt = self.rust_of_ty(&Ty::Fun(Box::new(t.clone())), span);
            quote_spanned!(span=> { let #inner = #v; let __kz_shared: #tt = ::std::rc::Rc::new(#closure); __kz_shared })
        } else {
            quote_spanned!(span=> { let #inner = #v; #closure })
        }
    }
}
