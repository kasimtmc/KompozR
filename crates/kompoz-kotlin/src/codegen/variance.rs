//! (stage 14 FINAL-T) Kotlin's declaration-site variance of the user's generic value types: an `Outcome<Dog>` is an
//! `Outcome<Animal>` when the class is `Outcome<out T>` (a sealed class of data cases, a data class), Kotlin's one
//! object seen as either. Rust's types are invariant: the value is mapped instead, each `T` in it made the wider
//! type (its own coercion: `Dog` → `Rc<dyn AnimalOpen>`, a case → its sealed class).
//!
//! | Kotlin | Rust |
//! |---|---|
//! | `data class Box<out T>(val item: T, val more: List<T>)` | `impl<T> Box<T> { fn __kz_out<U>(self, f0: &dyn Fn(T) -> U) -> Box<U> { Box { item: f0(self.item), more: self.more.into_iter().map(\|x\| f0(x)).collect(), … } } }` |
//! | `sealed class Outcome<out T> { data class Found<out T>(val value: T) : Outcome<T>(); object Missing : Outcome<Nothing>() }` | `impl<T> Outcome<T> { fn __kz_out<U>(self, f0) -> Outcome<U> { match self { Outcome::Found(c) => Outcome::Found(c.__kz_out(f0)), Outcome::Missing(c) => Outcome::Missing(c) } } }` |
//! | `val a: Outcome<Animal> = dogs()` | `dogs().__kz_out(&\|x: Dog\| -> Rc<dyn AnimalOpen> { Rc::new(x) })` |
//!
//! A type is mapped so when every property holding a type parameter's value is a `val` of a type the mapping
//! reaches (`T`, `T?`, `List<T>`, `Pair`s of them, another such class of them), its other state (a sealed class's
//! base part) holding none.
//!
//! (Stage 16 K4) Objects — an interface's, a plain class's — are Kotlin's one object, never copied: the value of the
//! other type arguments is an adapter of it. An interface of `out`/`in` parameters has `__Kz<I>As`, implementing the
//! interface (and those above it) by the object's members, a result mapped by the parameter's function (`out`), an
//! argument mapped back (`in`), its `==`, `toString()`, class (`__kz_class`) and casts (`__kz_object`) the object's. A
//! plain class has `__kz_as`, an object of its own class whose properties are views of the object's
//! (`kt::KtVal::view`/`KtVar::view`: read mapped, a `var` written through), its members running on it, its `==`,
//! `hashCode()` and default `toString()` the object's identity's (`__kz_id`). The adapter isn't the object: `===` of
//! the two is false, Kotlin's one difference.
//!
//! | Kotlin | Rust |
//! |---|---|
//! | `interface Source<out T> { fun next(): T }`, `val s: Source<Animal> = dogs` | `struct __KzSourceAs<A0, B0> { inner: Rc<dyn Source<A0>>, __kz_f0: Rc<dyn Fn(A0) -> B0> }`, `impl Source<B0> for __KzSourceAs<…> { fn next(&self) -> B0 { (self.__kz_f0)(self.inner.next()) } }`; `Rc::new(__KzSourceAs { inner: dogs, __kz_f0: Rc::new(\|x: Dog\| …) })` |
//! | `class Box<out T>(val item: T, var note: String)`, `val b: Box<Animal> = box` | `box.__kz_as(Rc::new(\|x: Dog\| …))`: a `Box<Rc<dyn AnimalOpen>>` whose `item` reads `box`'s mapped, whose `note` is `box`'s |
//!
//! Not adapted (rustc's error says where): an interface with a composable, generic or extension member or an API
//! supertype; a plain class with a base class, a delegation, a delegated property, an inner or local one.

use super::Gen;
use super::class::{ClassAst, Shape};
use super::hierarchy::Inherit;
use super::resolve::*;
use crate::ast::*;
use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{format_ident, quote, quote_spanned};
use std::collections::HashMap;

/// `ts` with the identifiers `from` named as `to` (a class's type parameters made the mapping's targets).
fn renamed(ts: TokenStream, names: &HashMap<String, proc_macro2::Ident>) -> TokenStream {
    ts.into_iter()
        .map(|t| match t {
            TokenTree::Ident(i) if names.contains_key(&i.to_string()) => {
                let mut n = names[&i.to_string()].clone();
                n.set_span(i.span());
                TokenTree::Ident(n)
            }
            TokenTree::Group(g) => {
                let mut n = proc_macro2::Group::new(g.delimiter(), renamed(g.stream(), names));
                n.set_span(g.span());
                TokenTree::Group(n)
            }
            t => t,
        })
        .collect()
}

/// Whether a Kotlin type names one of `params`.
fn mentions(t: &Type, params: &[String]) -> bool {
    match &t.kind {
        TypeKind::Named(segs) => segs.iter().any(|s| {
            (segs.len() == 1 && s.args.is_empty() && params.contains(&s.name.name))
                || s.args.iter().any(|a| matches!(a, TypeArg::Type { ty, .. } if mentions(ty, params)))
        }),
        TypeKind::Function(f) => {
            f.params.iter().any(|p| mentions(&p.ty, params))
                || mentions(&f.result, params)
                || f.receiver.as_ref().is_some_and(|r| mentions(r, params))
        }
        TypeKind::Error => false,
    }
}

impl Gen<'_, '_> {
    /// Whether the user's type `rust` has `__kz_out` (see the module's doc): a final data class or a sealed class
    /// (not an interface) of type parameters, its values copied with each mapped.
    pub(crate) fn out_mappable(&self, rust: &str) -> bool {
        self.out_mappable_in(rust, &mut Vec::new())
    }

    fn out_mappable_in(&self, rust: &str, seen: &mut Vec<String>) -> bool {
        if seen.iter().any(|s| s == rust) {
            return true;
        }
        seen.push(rust.to_string());
        let Some(d) = self.decl_of(rust) else { return false };
        let ClassAst::Class(c) = &d.ast else { return false };
        if c.type_params.is_empty() {
            return false;
        }
        // ((stage 16) a sealed class with a case of other arguments, a shared object: none mapped)
        if d.info.inherit == Inherit::Sealed
            && self.sealed_cases(rust).iter().any(|(_, k)| self.sealed_case_map(k, rust).is_none())
        {
            return false;
        }
        let params: Vec<String> = c.type_params.iter().map(|p| p.name.name.clone()).collect();
        // (a class of `out` parameters, or a case of a sealed one: what Kotlin's variance converts)
        let out = |k: &Class| k.type_params.iter().any(|p| p.variance == Some(Variance::Out));
        let of_out_sealed = self.superclass(&d).is_some_and(|s| match &s.kind {
            super::hierarchy::SuperKind::Class(r) => self.decl_of(r).is_some_and(
                |sd| matches!(&sd.ast, ClassAst::Class(k) if sd.info.inherit == Inherit::Sealed && out(k)),
            ),
            _ => false,
        });
        if !out(c) && !of_out_sealed {
            return false;
        }
        match (d.info.shape, d.info.inherit) {
            (Shape::Data, Inherit::Final) => {
                // (its state: the constructor's `val`s, a base part holding none of the parameters)
                let props_ok = c.primary_constructor.iter().flat_map(|p| &p.params).all(|cp| match cp.property {
                    Some(Mutability::Val) => cp.param.ty.as_ref().is_some_and(|t| self.out_type_ok(t, &params, seen)),
                    Some(Mutability::Var) => cp.param.ty.as_ref().is_some_and(|t| !mentions(t, &params)),
                    None => true,
                });
                let body_ok = !c.body.members.iter().any(|m| {
                    matches!(m, Member::Decl(Decl::Property(p)) if p.getter.is_none() || !matches!(p.init, PropertyInit::None))
                });
                let super_ok = self.superclass(&d).is_none_or(|s| match &s.kind {
                    super::hierarchy::SuperKind::Class(r) => !self.base_generic(r),
                    _ => false,
                });
                props_ok && body_ok && super_ok && c.supers.iter().all(|s| s.delegate.is_none())
            }
            (Shape::Data | Shape::Plain, Inherit::Sealed) => {
                if self.base_generic(rust) {
                    return false;
                }
                self.sealed_cases(rust).iter().all(|(_, case)| {
                    let Some(cd) = self.decl_of(case) else { return false };
                    let generic = matches!(&cd.ast, ClassAst::Class(k) if !k.type_params.is_empty());
                    let Some(m) = self.sealed_case_map(case, rust) else { return false };
                    if m.fixed.iter().any(Option::is_some) {
                        return false;
                    }
                    !generic || self.out_mappable_in(case, seen)
                })
            }
            _ => false,
        }
    }

    /// Whether a property's type is one the mapping reaches (see the module's doc).
    fn out_type_ok(&self, t: &Type, params: &[String], seen: &mut Vec<String>) -> bool {
        if !mentions(t, params) {
            return true;
        }
        let TypeKind::Named(segs) = &t.kind else { return false };
        let [seg] = segs.as_slice() else { return false };
        let args: Vec<&Type> = seg
            .args
            .iter()
            .filter_map(|a| match a {
                TypeArg::Type { ty, .. } => Some(ty),
                TypeArg::Star(_) => None,
            })
            .collect();
        if args.is_empty() {
            return params.contains(&seg.name.name);
        }
        match seg.name.name.as_str() {
            "List" | "Pair" => args.iter().all(|a| self.out_type_ok(a, params, seen)),
            n => {
                let Some(c) = self.user_class(n) else { return false };
                let rust = c.rust.clone();
                args.iter().all(|a| self.out_type_ok(a, params, seen)) && self.out_mappable_in(&rust, seen)
            }
        }
    }

    /// A value `v` of the Kotlin type `t` mapped: each type parameter's value by its function (`fs`, a `&dyn Fn`
    /// each).
    fn out_value(&mut self, t: &Type, v: TokenStream, fs: &HashMap<String, TokenStream>, span: Span) -> TokenStream {
        let params: Vec<String> = fs.keys().cloned().collect();
        if !mentions(t, &params) {
            return v;
        }
        let x = format_ident!("__kz_x", span = span);
        let inner = Type { nullable: false, ..t.clone() };
        let mapped = |me: &mut Self, v: TokenStream| -> TokenStream {
            let TypeKind::Named(segs) = &inner.kind else { return v };
            let seg = &segs[0];
            let args: Vec<Type> = seg
                .args
                .iter()
                .filter_map(|a| match a {
                    TypeArg::Type { ty, .. } => Some(ty.clone()),
                    TypeArg::Star(_) => None,
                })
                .collect();
            if args.is_empty() {
                let f = &fs[&seg.name.name];
                return quote_spanned!(span=> (#f)(#v));
            }
            match seg.name.name.as_str() {
                "List" => {
                    let e = me.out_value(&args[0], quote!(#x), fs, span);
                    quote_spanned!(span=> ::core::iter::Iterator::collect::<::std::vec::Vec<_>>(
                        ::core::iter::Iterator::map(::core::iter::IntoIterator::into_iter(#v), |#x| #e)))
                }
                "Pair" => {
                    let (a, b) = (format_ident!("__kz_a", span = span), format_ident!("__kz_b", span = span));
                    let ea = me.out_value(&args[0], quote!(#a), fs, span);
                    let eb = me.out_value(&args[1], quote!(#b), fs, span);
                    quote_spanned!(span=> { let (#a, #b) = #v; (#ea, #eb) })
                }
                _ => {
                    let closures: Vec<TokenStream> = args
                        .iter()
                        .map(|a| {
                            let e = me.out_value(a, quote!(#x), fs, span);
                            quote_spanned!(span=> &|#x| #e)
                        })
                        .collect();
                    quote_spanned!(span=> (#v).__kz_out(#(#closures),*))
                }
            }
        };
        if t.nullable {
            let e = mapped(self, quote!(#x));
            quote_spanned!(span=> ::core::option::Option::map(#v, |#x| #e))
        } else {
            mapped(self, v)
        }
    }

    /// The type parameters of a class, their mapping's targets (`__KzU0`…), the functions' names (`__kz_f0`…), and
    /// the method's generics and parameters.
    fn out_signature(
        &mut self,
        params: &[TypeParam],
        g_decl: &TokenStream,
        span: Span,
    ) -> (HashMap<String, TokenStream>, TokenStream, Vec<TokenStream>, Vec<proc_macro2::Ident>) {
        let mut targets = HashMap::new();
        let mut fs = HashMap::new();
        let mut fparams = Vec::new();
        let mut us = Vec::new();
        for (k, p) in params.iter().enumerate() {
            let u = format_ident!("__KzU{k}", span = span);
            let f = format_ident!("__kz_f{k}", span = span);
            let t = proc_macro2::Ident::new(&p.name.name, span);
            targets.insert(p.name.name.clone(), u.clone());
            fs.insert(p.name.name.clone(), quote!(#f));
            fparams.push(quote_spanned!(span=> #f: &dyn ::core::ops::Fn(#t) -> #u));
            us.push(u);
        }
        let g_u = renamed(g_decl.clone(), &targets);
        (fs, g_u, fparams, us)
    }

    /// A data class's `__kz_out` (see the module's doc); none for one that isn't mapped.
    pub(crate) fn out_method_data(
        &mut self,
        d: &super::class::ClassDecl,
        g_decl: &TokenStream,
        g_use: &TokenStream,
        span: Span,
    ) -> TokenStream {
        if !self.out_mappable(&d.info.rust) {
            return quote!();
        }
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let name = proc_macro2::Ident::new(&d.info.rust, span);
        let (fs, g_u, fparams, us) = self.out_signature(&c.type_params, g_decl, span);
        let mut fields = Vec::new();
        for cp in c.primary_constructor.iter().flat_map(|p| &p.params) {
            if cp.property.is_none() {
                continue;
            }
            let i = self.name_ident(&super::names::snake(&cp.param.name.name), cp.param.name.loc);
            let v = match &cp.param.ty {
                Some(t) if cp.property == Some(Mutability::Val) => self.out_value(t, quote!(self.#i), &fs, span),
                _ => quote_spanned!(span=> self.#i),
            };
            fields.push(quote_spanned!(span=> #i: #v));
        }
        if self.superclass(d).is_some() {
            fields.push(quote_spanned!(span=> __kz_super: self.__kz_super));
        }
        let allow = super::class::class_allow(span);
        quote_spanned! {span=>
            #allow
            impl #g_decl #name #g_use {
                #[doc(hidden)]
                pub fn __kz_out #g_u (self, #(#fparams),*) -> #name<#(#us),*> {
                    #name { #(#fields),* }
                }
            }
        }
    }

    /// A sealed class's `__kz_out` (see the module's doc): each case mapped (a case of none of the parameters as it
    /// is); none for one that isn't mapped.
    pub(crate) fn out_method_sealed(
        &mut self,
        d: &super::class::ClassDecl,
        cases: &[(String, String)],
        g_decl: &TokenStream,
        g_use: &TokenStream,
        phantom: &TokenStream,
        span: Span,
    ) -> TokenStream {
        if !self.out_mappable(&d.info.rust) {
            return quote!();
        }
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let name = proc_macro2::Ident::new(&d.info.rust, span);
        let (fs, g_u, fparams, us) = self.out_signature(&c.type_params, g_decl, span);
        let mut arms = Vec::new();
        for (v, case) in cases {
            let vi = proc_macro2::Ident::new(v, span);
            let Some(m) = self.sealed_case_map(case, &d.info.rust) else { continue };
            let arm = if m.case_args.is_empty() {
                quote_spanned!(span=> #name::#vi(c) => #name::#vi(c))
            } else {
                let given: Vec<TokenStream> = m
                    .case_args
                    .iter()
                    .map(|t| match t.simple_name().and_then(|n| fs.get(&n).cloned()) {
                        Some(f) => f,
                        None => quote_spanned!(span=> &|x| x),
                    })
                    .collect();
                quote_spanned!(span=> #name::#vi(c) => #name::#vi(c.__kz_out(#(#given),*)))
            };
            arms.push(arm);
        }
        // (the hidden variant of a parameter no case takes: never a value)
        let phantom = if phantom.is_empty() {
            quote!()
        } else {
            quote_spanned!(span=> #name::__KzOf(_, never) => match never {},)
        };
        let allow = super::class::class_allow(span);
        quote_spanned! {span=>
            #allow
            impl #g_decl #name #g_use {
                #[doc(hidden)]
                pub fn __kz_out #g_u (self, #(#fparams),*) -> #name<#(#us),*> {
                    match self { #(#arms,)* #phantom }
                }
            }
        }
    }

    /// Whether a value of `from` goes where `to` is by the class's variance: one user's mapped class of other type
    /// arguments, each the same or (an `out` parameter's) one coerced.
    pub(crate) fn out_coerces(&self, from: &Ty, to: &Ty) -> bool {
        let (Ty::Named(f, fa), Ty::Named(t, ta)) = (from.non_null(), to.non_null()) else { return false };
        let (fa, ta): (Vec<Ty>, Vec<Ty>) =
            (fa.iter().map(|t| self.dyn_norm(t)).collect(), ta.iter().map(|t| self.dyn_norm(t)).collect());
        if f != t || fa == ta || fa.len() != ta.len() || !self.out_mappable(&f) {
            return false;
        }
        let Some(d) = self.decl_of(&f) else { return false };
        let ClassAst::Class(c) = &d.ast else { return false };
        c.type_params.iter().zip(fa.iter().zip(ta.iter())).all(|(p, (a, b))| {
            a == b
                || (p.variance == Some(Variance::Out)
                    && *a != Ty::Unknown
                    && *b != Ty::Unknown
                    && (self.coerces(a, b) || self.out_coerces(a, b)))
        })
    }

    /// A type as Kotlin's types are the generator's: the shared object of the user's interface or open class
    /// (`Rc<dyn AnimalOpen>`, as the index's Rust texts have it) its trait's name (`AnimalOpen`).
    pub(crate) fn dyn_norm(&self, t: &Ty) -> Ty {
        match t {
            Ty::Named(n, a) if n == "Rc" => match a.as_slice() {
                // (the index's texts without spaces: `Rc<dynAnimalOpen>`)
                [Ty::Named(x, xa)]
                    if self.classes.classes.values().any(|c| {
                        c.is_dyn() && (c.value_rust() == *x || x.strip_prefix("dyn") == Some(&c.value_rust()))
                    }) =>
                {
                    Ty::Named(
                        x.strip_prefix("dyn").unwrap_or(x).to_string(),
                        xa.iter().map(|y| self.dyn_norm(y)).collect(),
                    )
                }
                _ => t.clone(),
            },
            Ty::Nullable(i) => Ty::Nullable(Box::new(self.dyn_norm(i))),
            Ty::Named(n, a) => Ty::Named(n.clone(), a.iter().map(|x| self.dyn_norm(x)).collect()),
            _ => t.clone(),
        }
    }

    /// A value of `from` where `to` is taken by the class's variance ([`out_coerces`](Self::out_coerces)).
    pub(crate) fn out_coerce(&mut self, v: TokenStream, from: &Ty, to: &Ty, span: Span) -> TokenStream {
        let (Ty::Named(_, fa), Ty::Named(_, ta)) = (from.non_null(), to.non_null()) else { return v };
        let (fa, ta): (Vec<Ty>, Vec<Ty>) =
            (fa.iter().map(|t| self.dyn_norm(t)).collect(), ta.iter().map(|t| self.dyn_norm(t)).collect());
        let x = format_ident!("__kz_x", span = span);
        let closures: Vec<TokenStream> = fa
            .iter()
            .zip(ta.iter())
            .map(|(a, b)| {
                let (at, bt) = (self.rust_of_ty(a, span), self.rust_of_ty(b, span));
                let e = if a == b {
                    quote!(#x)
                } else if self.out_coerces(a, b) {
                    self.out_coerce(quote!(#x), a, b, span)
                } else {
                    self.coerce(quote!(#x), a, b, span)
                };
                quote_spanned!(span=> &|#x: #at| -> #bt { #e })
            })
            .collect();
        let mapped = if from.is_nullable() {
            let y = format_ident!("__kz_y", span = span);
            quote_spanned!(span=> ::core::option::Option::map(#v, |#y| #y.__kz_out(#(#closures),*)))
        } else {
            quote_spanned!(span=> (#v).__kz_out(#(#closures),*))
        };
        if to.is_nullable() && !from.is_nullable() {
            quote_spanned!(span=> ::core::option::Option::Some(#mapped))
        } else {
            mapped
        }
    }
}

// ---- (stage 16 K4) the variance of interfaces: adapter objects ---------------------------------------------------

/// Which way a value is mapped by an adapter: from the object's type arguments to the adapter's (a result, `out`), or
/// back (a parameter, `in`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dir {
    New,
    Old,
}

/// A type parameter of an adapted interface: its variance and its function's local (`__kz_f0`).
type AdaptParams = HashMap<String, (Option<Variance>, proc_macro2::Ident)>;

impl Gen<'_, '_> {
    /// (stage 16 K4) Whether the user's interface `rust` has an adapter (`__Kz…As`): one of `out`/`in` type parameters
    /// whose members an adapter can forward — none composable or generic, no supertype of the API's.
    pub(crate) fn has_variance_adapter(&self, rust: &str) -> bool {
        let Some(d) = self.decl_of(rust) else { return false };
        let ClassAst::Class(c) = &d.ast else { return false };
        if d.info.shape != Shape::Interface
            || d.info.inherit == Inherit::Sealed
            || !c.type_params.iter().any(|p| p.variance.is_some())
        {
            return false;
        }
        let mut decls = vec![d.clone()];
        for a in self.ancestors(&d) {
            match &a.kind {
                super::hierarchy::SuperKind::Interface(r) => decls.extend(self.decl_of(r)),
                _ => return false,
            }
        }
        decls.iter().all(|d| {
            super::hierarchy::members_of_ast(&d.ast).iter().all(|m| match m {
                Member::Decl(Decl::Function(f)) => {
                    f.type_params.is_empty() && !f.is_kompozable() && f.receiver.is_none()
                }
                Member::Decl(Decl::Property(p)) => p.receiver.is_none(),
                _ => true,
            })
        })
    }

    /// The adapter of a user's interface of `out`/`in` type parameters (`interface Source<out T>`), what Kotlin's
    /// variance makes of one object (`val s: Source<Animal> = dogs`): `struct __KzSourceAs<A0, B0> { inner: Rc<dyn
    /// Source<A0>>, __kz_f0: Rc<dyn Fn(A0) -> B0> }` implementing `Source<B0>` (and the interfaces above it) by the
    /// object's own members, each result mapped by the parameter's function (an `in` parameter's maps each argument
    /// back); the object's `==`, `toString()`, class and casts its own. It isn't the object (`===` is false: the one
    /// difference from Kotlin's).
    pub(crate) fn variance_adapter(&mut self, d: &super::class::ClassDecl, span: Span) -> TokenStream {
        if !self.has_variance_adapter(&d.info.rust) {
            return quote!();
        }
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let kt = self.kt(span);
        let name = proc_macro2::Ident::new(&d.info.rust, span);
        let adapter = format_ident!("__Kz{}As", d.info.rust, span = span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let mut decl = Vec::new();
        let mut a_use = Vec::new();
        let mut b_use = Vec::new();
        let mut fields = Vec::new();
        let mut params: AdaptParams = HashMap::new();
        let mut b_types: HashMap<String, Type> = HashMap::new();
        for (k, p) in c.type_params.iter().enumerate() {
            let a = format_ident!("__KzA{k}", span = span);
            decl.push(quote_spanned!(span=> #a: ::core::clone::Clone + 'static));
            a_use.push(quote!(#a));
            let f = format_ident!("__kz_f{k}", span = span);
            match p.variance {
                Some(v) => {
                    let b = format_ident!("__KzB{k}", span = span);
                    decl.push(quote_spanned!(span=> #b: ::core::clone::Clone + 'static));
                    b_use.push(quote!(#b));
                    fields.push(match v {
                        Variance::Out => quote_spanned!(span=> pub #f: ::std::rc::Rc<dyn ::core::ops::Fn(#a) -> #b>),
                        Variance::In => quote_spanned!(span=> pub #f: ::std::rc::Rc<dyn ::core::ops::Fn(#b) -> #a>),
                    });
                    b_types.insert(p.name.name.clone(), super::hierarchy::named_type(&b.to_string(), c.loc));
                }
                None => {
                    b_use.push(quote!(#a));
                    b_types.insert(p.name.name.clone(), super::hierarchy::named_type(&a.to_string(), c.loc));
                }
            }
            params.insert(p.name.name.clone(), (p.variance, f));
        }
        let allow = super::class::class_allow(span);
        let mut impls = Vec::new();
        // (the interface and those above it: each trait's members forwarded, its type arguments the adapter's)
        let mut traits = vec![(d.clone(), c.type_params.iter().map(|p| named_type_of(p, c.loc)).collect::<Vec<_>>())];
        for a in self.ancestors(d) {
            if let super::hierarchy::SuperKind::Interface(r) = &a.kind
                && let Some(ad) = self.decl_of(r)
            {
                traits.push((ad, a.args.clone()));
            }
        }
        let locals: Vec<TokenStream> = params
            .values()
            .filter(|(v, _)| v.is_some())
            .map(|(_, f)| quote_spanned!(span=> let #f = ::core::clone::Clone::clone(&self.#f);))
            .collect();
        for (td, args) in traits {
            // (the trait's members' Kotlin types in the interface's own parameters, and as the adapter's arguments)
            let kbinds: HashMap<String, Type> = td.info.type_params.iter().cloned().zip(args.iter().cloned()).collect();
            let b_args: Vec<Type> = args.iter().map(|t| super::class::substitute(t, &b_types)).collect();
            let sigs = self.trait_sigs(&td, &b_args);
            let mut methods = Vec::new();
            for s in sigs.iter().filter(|s| s.role != super::hierarchy::Role::Hidden) {
                let Some((ptys, rty)) = kotlin_types_of(&td, s) else { continue };
                let m = proc_macro2::Ident::new(&s.rust, span);
                let mut ps = Vec::new();
                let mut given = Vec::new();
                for ((n, t), kt_ty) in s.params.iter().zip(ptys.iter()) {
                    ps.push(quote_spanned!(span=> #n: #t));
                    let kt_ty = super::class::substitute(kt_ty, &kbinds);
                    given.push(self.adapt_value(&kt_ty, quote!(#n), Dir::Old, &params, span));
                }
                let call = quote_spanned!(span=> self.inner.#m(#(#given),*));
                let rty = rty.map(|t| super::class::substitute(&t, &kbinds));
                let out = match (&s.ret, s.suspend) {
                    (Some(r), true) => {
                        let x = format_ident!("__kz_r", span = span);
                        let mapped = match &rty {
                            Some(t) => self.adapt_value(t, quote!(#x), Dir::New, &params, span),
                            None => quote!(#x),
                        };
                        let _ = r;
                        quote_spanned! {span=>
                            -> #kt::KtFuture<'_, #r> {
                                #(#locals)*
                                let __kz_fut = #call;
                                ::std::boxed::Box::pin(async move { let #x = __kz_fut.await; #mapped })
                            }
                        }
                    }
                    (None, true) => quote_spanned!(span=> -> #kt::KtFuture<'_, ()> { #(#locals)* #call }),
                    (Some(r), false) => {
                        let mapped = match &rty {
                            Some(t) => self.adapt_value(t, call.clone(), Dir::New, &params, span),
                            None => call.clone(),
                        };
                        quote_spanned!(span=> -> #r { #(#locals)* #mapped })
                    }
                    (None, false) => quote_spanned!(span=> { #(#locals)* #call }),
                };
                methods.push(quote_spanned!(span=> #[allow(unused_variables)] fn #m(&self, #(#ps),*) #out));
            }
            if self.is_root(&td) {
                methods.push(quote_spanned! {span=>
                    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool { self.inner.__kz_eq(other) }
                    fn __kz_write(&self, __kz_out: &mut ::std::string::String) { self.inner.__kz_write(__kz_out) }
                    fn __kz_cast(&self, to: ::core::any::TypeId)
                        -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> { self.inner.__kz_cast(to) }
                    fn __kz_object(&self) -> &dyn ::core::any::Any { self.inner.__kz_object() }
                    fn __kz_class(&self) -> #kt::KtRuntimeClass { self.inner.__kz_class() }
                });
            }
            let tr = proc_macro2::Ident::new(&td.info.rust, span);
            let targs: Vec<TokenStream> = b_args.iter().map(|t| self.type_arg(t)).collect();
            let targs = if targs.is_empty() { quote!() } else { quote!(<#(#targs),*>) };
            impls.push(quote_spanned! {span=>
                #allow
                impl<#(#decl),*> #tr #targs for #adapter<#(#a_use,)* #(#b_use),*> { #(#methods)* }
            });
        }
        // (the struct's parameters: each `A`, each variant one's `B`)
        let mut struct_params: Vec<TokenStream> = a_use.clone();
        for (k, p) in c.type_params.iter().enumerate() {
            if p.variance.is_some() {
                let b = format_ident!("__KzB{k}", span = span);
                struct_params.push(quote!(#b));
            }
        }
        let b_only: Vec<TokenStream> = struct_params[a_use.len()..].to_vec();
        let _ = b_only;
        let mut impl_params = a_use.clone();
        impl_params.extend(struct_params[a_use.len()..].iter().cloned());
        let _ = impl_params;
        quote_spanned! {span=>
            #allow
            #[doc(hidden)]
            #vis struct #adapter<#(#struct_params),*> {
                pub inner: ::std::rc::Rc<dyn #name<#(#a_use),*>>,
                #(#fields,)*
            }
            #(#impls)*
        }
    }

    /// A value of the Kotlin type `t` (in the adapted interface's parameters) mapped by an adapter, `dir`: each of the
    /// parameters' values by its function (`__kz_f0`), what holds them mapped through (a list, a pair, a nullable, a
    /// function's parameters and result, a data or sealed class of `out` parameters).
    fn adapt_value(&mut self, t: &Type, v: TokenStream, dir: Dir, params: &AdaptParams, span: Span) -> TokenStream {
        let names: Vec<String> = params.keys().cloned().collect();
        if !mentions(t, &names) {
            return v;
        }
        let x = format_ident!("__kz_x", span = span);
        if t.nullable {
            let inner = Type { nullable: false, ..t.clone() };
            let e = self.adapt_value(&inner, quote!(#x), dir, params, span);
            return quote_spanned!(span=> ::core::option::Option::map(#v, |#x| #e));
        }
        match &t.kind {
            TypeKind::Function(f) => {
                // (a function of the parameters: one calling it, its arguments mapped back, its result mapped)
                let back = if dir == Dir::New { Dir::Old } else { Dir::New };
                let xs: Vec<proc_macro2::Ident> =
                    (0..f.params.len()).map(|k| format_ident!("__kz_a{}", k, span = span)).collect();
                let given: Vec<TokenStream> = f
                    .params
                    .iter()
                    .zip(&xs)
                    .map(|(p, a)| self.adapt_value(&p.ty, quote!(#a), back, params, span))
                    .collect();
                let g = format_ident!("__kz_g", span = span);
                let r = self.adapt_value(&f.result, quote!(#g(#(#given),*)), dir, params, span);
                let locals: Vec<TokenStream> = params
                    .values()
                    .filter(|(v, _)| v.is_some())
                    .map(|(_, f)| quote_spanned!(span=> let #f = ::core::clone::Clone::clone(&#f);))
                    .collect();
                quote_spanned!(span=> { let #g = #v; #(#locals)* ::std::rc::Rc::new(move |#(#xs),*| #r) })
            }
            TypeKind::Named(segs) => {
                let seg = &segs[segs.len() - 1];
                let args: Vec<Type> = seg
                    .args
                    .iter()
                    .filter_map(|a| match a {
                        TypeArg::Type { ty, .. } => Some(ty.clone()),
                        TypeArg::Star(_) => None,
                    })
                    .collect();
                if args.is_empty() && segs.len() == 1 {
                    let Some((variance, f)) = params.get(&seg.name.name) else { return v };
                    return match (variance, dir) {
                        (Some(Variance::Out), Dir::New) | (Some(Variance::In), Dir::Old) => {
                            quote_spanned!(span=> #f(#v))
                        }
                        (None, _) => v,
                        _ => {
                            self.error(
                                t.loc,
                                format!(
                                    "`{}` is used where its variance doesn't allow it (Kotlin's error): an adapter can't map it",
                                    seg.name.name
                                ),
                            );
                            v
                        }
                    };
                }
                match seg.name.name.as_str() {
                    "List" | "ListView" | "Collection" | "Iterable" => {
                        let e = self.adapt_value(&args[0], quote!(#x), dir, params, span);
                        let kt = self.kt(span);
                        quote_spanned!(span=> ::core::convert::Into::into(
                            ::core::iter::Iterator::collect::<::std::vec::Vec<_>>(::core::iter::Iterator::map(
                                #kt::KtIterable::kt_iter(&#v), |#x| #e))))
                    }
                    "Pair" => {
                        let (a, b) = (format_ident!("__kz_p", span = span), format_ident!("__kz_q", span = span));
                        let ea = self.adapt_value(&args[0], quote!(#a), dir, params, span);
                        let eb = self.adapt_value(&args[1], quote!(#b), dir, params, span);
                        quote_spanned!(span=> { let (#a, #b) = #v; (#ea, #eb) })
                    }
                    n => {
                        let rust = self.user_class(n).map(|c| c.rust.clone());
                        match rust {
                            // (a value type of `out` parameters: copied, each mapped)
                            Some(r) if dir == Dir::New && self.out_mappable(&r) => {
                                let closures: Vec<TokenStream> = args
                                    .iter()
                                    .map(|a| {
                                        let e = self.adapt_value(a, quote!(#x), dir, params, span);
                                        quote_spanned!(span=> &|#x| #e)
                                    })
                                    .collect();
                                quote_spanned!(span=> (#v).__kz_out(#(#closures),*))
                            }
                            // (another adapted interface: an adapter of it)
                            Some(r) if self.has_variance_adapter(&r) => {
                                let d = self.decl_of(&r).expect("an interface");
                                let ClassAst::Class(c) = &d.ast else { return v };
                                let tps = c.type_params.clone();
                                let a = format_ident!("__Kz{}As", r, span = span);
                                let mut fields = Vec::new();
                                for (k, (p, arg)) in tps.iter().zip(args.iter()).enumerate() {
                                    let Some(pv) = p.variance else { continue };
                                    let fk = format_ident!("__kz_f{k}", span = span);
                                    // (`out`: the value's way; `in`: the other)
                                    let way = if pv == Variance::Out {
                                        dir
                                    } else if dir == Dir::New {
                                        Dir::Old
                                    } else {
                                        Dir::New
                                    };
                                    let e = self.adapt_value(arg, quote!(#x), way, params, span);
                                    fields.push(quote_spanned!(span=> #fk: ::std::rc::Rc::new(move |#x| #e)));
                                }
                                let locals: Vec<TokenStream> = params
                                    .values()
                                    .filter(|(v, _)| v.is_some())
                                    .map(|(_, f)| quote_spanned!(span=> let #f = ::core::clone::Clone::clone(&#f);))
                                    .collect();
                                quote_spanned!(span=> { #(#locals)* ::std::rc::Rc::new(#a { inner: #v, #(#fields),* }) })
                            }
                            _ => {
                                self.error(
                                    t.loc,
                                    format!(
                                        "a `{n}` of the interface's type parameters can't be mapped by its adapter"
                                    ),
                                );
                                v
                            }
                        }
                    }
                }
            }
            TypeKind::Error => v,
        }
    }

    /// Whether a value of the user's interface `from` goes where one of other type arguments `to` is, by the
    /// interface's variance (`Source<Dog>` as a `Source<Animal>`): through its adapter.
    pub(crate) fn adapter_coerces(&self, from: &Ty, to: &Ty) -> bool {
        let (Ty::Named(f, fa), Ty::Named(t, ta)) = (self.dyn_norm(&from.non_null()), self.dyn_norm(&to.non_null()))
        else {
            return false;
        };
        let (fa, ta): (Vec<Ty>, Vec<Ty>) =
            (fa.iter().map(|t| self.dyn_norm(t)).collect(), ta.iter().map(|t| self.dyn_norm(t)).collect());
        if f != t || fa == ta || fa.len() != ta.len() || !(self.has_variance_adapter(&f) || self.plain_adaptable(&f)) {
            return false;
        }
        let Some(d) = self.decl_of(&f) else { return false };
        let ClassAst::Class(c) = &d.ast else { return false };
        let wider = |me: &Self, a: &Ty, b: &Ty| {
            *a != Ty::Unknown
                && *b != Ty::Unknown
                && (me.coerces(a, b) || me.out_coerces(a, b) || me.adapter_coerces(a, b))
        };
        c.type_params.iter().zip(fa.iter().zip(ta.iter())).all(|(p, (a, b))| {
            a == b
                || (p.variance == Some(Variance::Out) && wider(self, a, b))
                || (p.variance == Some(Variance::In) && wider(self, b, a))
        })
    }

    /// Whether two (non-null) types are one interface of the user's (or open class) of other type arguments
    /// (`Source<Dog>`, `Source<Animal>`): Rust's two types, Kotlin's values compared through their trait.
    pub(crate) fn other_arguments_of_one_interface(&self, a: &Ty, b: &Ty) -> bool {
        if a.is_nullable() || b.is_nullable() {
            return false;
        }
        match (self.dyn_norm(a), self.dyn_norm(b)) {
            (Ty::Named(x, xa), Ty::Named(y, ya)) => {
                x == y && xa != ya && !xa.is_empty() && self.has_variance_adapter(&x)
            }
            _ => false,
        }
    }

    /// Whether a value of `from` goes where `to` is through an interface's adapter: one of the interface's own of other
    /// type arguments, or a class's value whose interface it is of other ones.
    pub(crate) fn variance_adapts(&self, from: &Ty, to: &Ty) -> bool {
        self.adapter_coerces(from, to)
            || self
                .own_interface_args(from, to)
                .is_some_and(|own| own != to.non_null() && self.adapter_coerces(&own, to))
    }

    /// A value of `from` where `to` is taken by the interface's variance ([`adapter_coerces`](Self::adapter_coerces)):
    /// its adapter.
    pub(crate) fn adapter_coerce(&mut self, v: TokenStream, from: &Ty, to: &Ty, span: Span) -> TokenStream {
        let (Ty::Named(n, fa), Ty::Named(_, ta)) = (self.dyn_norm(&from.non_null()), self.dyn_norm(&to.non_null()))
        else {
            return v;
        };
        let (fa, ta): (Vec<Ty>, Vec<Ty>) =
            (fa.iter().map(|t| self.dyn_norm(t)).collect(), ta.iter().map(|t| self.dyn_norm(t)).collect());
        let Some(d) = self.decl_of(&n) else { return v };
        let ClassAst::Class(c) = &d.ast else { return v };
        let tps = c.type_params.clone();
        let x = format_ident!("__kz_x", span = span);
        let mut fields = Vec::new();
        for (k, (p, (a, b))) in tps.iter().zip(fa.iter().zip(ta.iter())).enumerate() {
            let Some(variance) = p.variance else { continue };
            let fk = format_ident!("__kz_f{k}", span = span);
            let (from_t, to_t) = if variance == Variance::Out { (a, b) } else { (b, a) };
            let (ft, tt) = (self.rust_of_ty(from_t, span), self.rust_of_ty(to_t, span));
            let e = if from_t == to_t {
                quote!(#x)
            } else if self.out_coerces(from_t, to_t) {
                self.out_coerce(quote!(#x), from_t, to_t, span)
            } else {
                self.coerce(quote!(#x), from_t, to_t, span)
            };
            fields.push(quote_spanned!(span=> #fk: ::std::rc::Rc::new(|#x: #ft| -> #tt { #e })));
        }
        let adapter = format_ident!("__Kz{}As", n, span = span);
        let plain = self.plain_adaptable(&n);
        let made = |v: TokenStream| {
            if plain {
                // (a plain class's: an object of its own class, `__kz_as`, given the functions in order)
                let fs: Vec<TokenStream> = fields
                    .iter()
                    .map(|f| {
                        let mut it = f.clone().into_iter();
                        let _ = (it.next(), it.next());
                        it.collect()
                    })
                    .collect();
                quote_spanned!(span=> (#v).__kz_as(#(#fs),*))
            } else {
                quote_spanned!(span=> ::std::rc::Rc::new(#adapter { inner: #v, #(#fields),* }))
            }
        };
        let tt = self.rust_of_ty(&to.non_null(), span);
        let o = format_ident!("__kz_adapted", span = span);
        let mapped = if from.is_nullable() {
            let y = format_ident!("__kz_y", span = span);
            let m = made(quote!(#y));
            quote_spanned!(span=> ::core::option::Option::map(#v, |#y| { let #o: #tt = #m; #o }))
        } else {
            let m = made(v);
            quote_spanned!(span=> { let #o: #tt = #m; #o })
        };
        if to.is_nullable() && !from.is_nullable() {
            quote_spanned!(span=> ::core::option::Option::Some(#mapped))
        } else {
            mapped
        }
    }
}

/// A type parameter as a type (`T`).
fn named_type_of(p: &TypeParam, loc: crate::pos::Loc) -> Type {
    super::hierarchy::named_type(&p.name.name, loc)
}

/// The Kotlin types of a trait method's parameters and result (none: `Unit`), from the member it is of.
pub(crate) fn kotlin_types_of(
    d: &super::class::ClassDecl,
    s: &super::hierarchy::Sig,
) -> Option<(Vec<Type>, Option<Type>)> {
    use super::hierarchy::Role;
    for m in super::hierarchy::members_of_ast(&d.ast) {
        match m {
            Member::Decl(Decl::Function(f))
                if s.role == Role::Function && f.name.name == s.kotlin && f.params.len() == s.arity =>
            {
                let ps = f.params.iter().map(|p| p.ty.clone().unwrap_or_else(|| unit_type(p.loc))).collect();
                return Some((ps, f.result.clone()));
            }
            Member::Decl(Decl::Property(p)) => {
                let Binding::Name(n) = &p.binding else { continue };
                if n.name != s.kotlin {
                    continue;
                }
                let t = p.ty.clone().unwrap_or_else(|| unit_type(p.loc));
                return match s.role {
                    Role::Getter => Some((Vec::new(), Some(t))),
                    Role::Setter => Some((vec![t], None)),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    None
}

/// A type of none of the parameters (what a member without a written type is mapped as: as it is).
fn unit_type(loc: crate::pos::Loc) -> Type {
    super::hierarchy::named_type("Unit", loc)
}

// ---- (stage 16 K4) the variance of plain classes: adapter objects of their own class -------------------------------

impl Gen<'_, '_> {
    /// (stage 16 K4) Whether the user's plain class `rust` has `__kz_as` (an adapter of its variance, see
    /// [`plain_adapter_parts`](Self::plain_adapter_parts)): a final top-level one of `out`/`in` type parameters, its
    /// state its own properties' cells (no base class or API base, no delegation, no delegated property, not inner,
    /// not local).
    pub(crate) fn plain_adaptable(&self, rust: &str) -> bool {
        let Some(d) = self.decl_of(rust) else { return false };
        let ClassAst::Class(c) = &d.ast else { return false };
        d.info.shape == Shape::Plain
            && d.info.inherit == Inherit::Final
            && d.info.inner.is_none()
            && d.outer.is_none()
            && !self.classes.local_fn.contains_key(rust)
            && c.type_params.iter().any(|p| p.variance.is_some())
            && self.ancestors(&d).iter().all(|a| matches!(a.kind, super::hierarchy::SuperKind::Interface(_)))
            && c.supers.iter().all(|s| s.delegate.is_none() && s.constructor_args.is_none())
            && c.body.members.iter().all(|m| match m {
                Member::Decl(Decl::Property(p)) => !p.is_delegated(),
                _ => true,
            })
    }

    /// (stage 16 K4) What a plain class of `out`/`in` type parameters (`class Box<out T>(val item: T)`) has for
    /// Kotlin's variance of it (`val b: Box<Animal> = boxOfDog`): its identity (`__kz_id`, a field and its reader:
    /// the object an adapter is of, so `==` and `hashCode()` are the object's) and `__kz_as(f0, …)`, an object of the
    /// class of the other type arguments whose properties are views of this one's (`kt::KtVal::view`/`KtVar::view`:
    /// read mapped by the parameters' functions, a `var` written through), its members the class's own — running on
    /// the adapter, they read and change the object's state. It isn't the object (`===` is false).
    pub(crate) fn plain_adapter_parts(
        &mut self,
        d: &super::class::ClassDecl,
        empty: &[TokenStream],
        span: Span,
    ) -> Option<(TokenStream, TokenStream, TokenStream)> {
        if !self.plain_adaptable(&d.info.rust) {
            return None;
        }
        let ClassAst::Class(c) = &d.ast else { return None };
        let c = (**c).clone();
        let kt = self.kt(span);
        let name = proc_macro2::Ident::new(&d.info.rust, span);
        let fields_ty = format_ident!("__Kz{}", d.info.rust, span = span);
        let mut params: AdaptParams = HashMap::new();
        let mut generics = Vec::new();
        let mut fparams = Vec::new();
        let mut out_args = Vec::new();
        for (k, p) in c.type_params.iter().enumerate() {
            let t = proc_macro2::Ident::new(&p.name.name, span);
            let f = format_ident!("__kz_f{k}", span = span);
            match p.variance {
                Some(v) => {
                    let b = format_ident!("__KzB{k}", span = span);
                    generics.push(quote_spanned!(span=> #b: ::core::clone::Clone + 'static));
                    fparams.push(match v {
                        Variance::Out => quote_spanned!(span=> #f: ::std::rc::Rc<dyn ::core::ops::Fn(#t) -> #b>),
                        Variance::In => quote_spanned!(span=> #f: ::std::rc::Rc<dyn ::core::ops::Fn(#b) -> #t>),
                    });
                    out_args.push(quote!(#b));
                }
                None => out_args.push(quote!(#t)),
            }
            params.insert(p.name.name.clone(), (p.variance, f));
        }
        // (each stored property: its cell a view of the object's)
        let mut stored: Vec<(String, Option<Type>, bool)> = Vec::new();
        for cp in c.primary_constructor.iter().flat_map(|p| &p.params) {
            if let Some(m) = cp.property {
                stored.push((cp.param.name.name.clone(), cp.param.ty.clone(), m == Mutability::Var));
            }
        }
        for m in &c.body.members {
            if let Member::Decl(Decl::Property(p)) = m
                && p.receiver.is_none()
                && let Binding::Name(n) = &p.binding
                && !(matches!(p.init, PropertyInit::None) && p.getter.is_some())
            {
                stored.push((n.name.clone(), p.ty.clone(), p.is_var()));
            }
        }
        let clones: Vec<TokenStream> = params
            .values()
            .filter(|(v, _)| v.is_some())
            .map(|(_, f)| quote_spanned!(span=> let #f = ::core::clone::Clone::clone(&#f);))
            .collect();
        let o = format_ident!("__kz_o", span = span);
        let mut views = Vec::new();
        for (n, ty, var) in &stored {
            let i = self.name_ident(&super::names::snake(n), c.loc);
            let read = quote_spanned!(span=> #o.__kz_this.#i.get());
            let read = match ty {
                Some(t) => self.adapt_value(t, read, Dir::New, &params, span),
                None => read,
            };
            let view = if *var {
                let x = format_ident!("__kz_v", span = span);
                let back = match ty {
                    Some(t) => self.adapt_value(t, quote!(#x), Dir::Old, &params, span),
                    None => quote!(#x),
                };
                quote_spanned! {span=> {
                    let (__kz_r, __kz_w) = (::core::clone::Clone::clone(&#o), ::core::clone::Clone::clone(&#o));
                    let __kz_read = { #(#clones)* move || { let #o = &__kz_r; #read } };
                    let __kz_write = { #(#clones)* move |#x| { let #o = &__kz_w; #o.__kz_this.#i.set(#back) } };
                    #kt::KtVar::view(__kz_read, __kz_write)
                }}
            } else {
                quote_spanned! {span=> {
                    let #o = ::core::clone::Clone::clone(&#o);
                    #(#clones)*
                    #kt::KtVal::view(move || #read)
                }}
            };
            views.push(quote_spanned!(span=> __kz_s.#i = #view;));
        }
        let field = quote_spanned!(span=> #[doc(hidden)] pub __kz_id: ::core::cell::Cell<*const ()>);
        let empty_id = quote_spanned!(span=> __kz_id: ::core::cell::Cell::new(::core::ptr::null()));
        let methods = quote_spanned! {span=>
            /// (stage 16 K4) Who the object is: the object an adapter of its variance is of, else itself.
            #[doc(hidden)]
            pub fn __kz_id(&self) -> *const () {
                let p = self.__kz_this.__kz_id.get();
                if p.is_null() { ::std::rc::Rc::as_ptr(&self.__kz_this) as *const () } else { p }
            }
            #[doc(hidden)]
            #[allow(unused_variables)]
            pub fn __kz_as<#(#generics),*>(&self, #(#fparams),*) -> #name<#(#out_args),*> {
                let #o = ::core::clone::Clone::clone(self);
                #[allow(unused_mut)]
                let mut __kz_s = #fields_ty { #(#empty,)* #empty_id };
                #(#views)*
                __kz_s.__kz_id = ::core::cell::Cell::new(#o.__kz_id());
                #name { __kz_this: ::std::rc::Rc::new(__kz_s) }
            }
        };
        Some((field, empty_id, methods))
    }

    /// (stage 16 K4) Whether two (non-null) types are one adaptable plain class of other type arguments (Kotlin's one
    /// object, Rust's two types): compared by their identity.
    pub(crate) fn other_arguments_of_one_plain_class(&self, a: &Ty, b: &Ty) -> bool {
        if a.is_nullable() || b.is_nullable() {
            return false;
        }
        match (self.dyn_norm(a), self.dyn_norm(b)) {
            (Ty::Named(x, xa), Ty::Named(y, ya)) => {
                x == y
                    && xa != ya
                    && !xa.is_empty()
                    && self.plain_adaptable(&x)
                    && self
                        .decl_of(&x)
                        .is_some_and(|d| !self.overrides_equality(super::hierarchy::members_of_ast(&d.ast)).0)
            }
            _ => false,
        }
    }
}
