//! (stage 20) Where a call's trailing closure goes: Kotlin's trailing lambda is given to a parameter of a function
//! type, so a last unnamed closure (or async block) of a rewritten call goes to the last parameter when that may
//! take one — an `impl Trait` or a generic parameter: a closure type, or a fun interface's (`Layout`'s
//! `measure_policy: impl MeasurePolicy`), which only the crate's traits tell —, else to the last parameter taking
//! one as it is written — `impl Fn…`, `impl AsyncFn…`, a generic `F: Fn…`, `impl Future` — (`DropdownMenuItem(||
//! Text("a"), || pick())`: `on_click`, the parameters after it, `modifier` …, taking none), else to the last
//! parameter.
//!
//! Shared by kompoz-macros (the builders' `__last`, the calls a body's own items get) and `cargo xtask kotlin-index`
//! (the API index's `:<position>`, what the macros know of other crates' functions) by `#[path]`: syn only.

use syn::{FnArg, GenericParam, Generics, Signature, Type, TypeParamBound, WherePredicate};

/// The position (the receiver not counted) of the parameter of `sig` a trailing closure goes to (see the module):
/// the last one when it may take a closure, else the last taking a closure or a future as it is written; `outer`
/// the impl's generics around a method; none where no parameter takes one.
pub fn last_lambda(sig: &Signature, outer: Option<&Generics>) -> Option<usize> {
    let all = || [Some(&sig.generics), outer].into_iter().flatten();
    let generic: Vec<String> = all().flat_map(|g| g.type_params().map(|t| t.ident.to_string())).collect();
    let lambda_generics: Vec<String> = all()
        .flat_map(|g| {
            let params = g.params.iter().filter_map(|p| match p {
                GenericParam::Type(t) if lambda_bounds(t.bounds.iter()) => Some(t.ident.to_string()),
                _ => None,
            });
            let wheres = g.where_clause.iter().flat_map(|w| &w.predicates).filter_map(|p| match p {
                WherePredicate::Type(t) if lambda_bounds(t.bounds.iter()) => match &t.bounded_ty {
                    Type::Path(tp) if tp.qself.is_none() => tp.path.get_ident().map(|i| i.to_string()),
                    _ => None,
                },
                _ => None,
            });
            params.chain(wheres).collect::<Vec<_>>()
        })
        .collect();
    let types: Vec<&Type> = sig
        .inputs
        .iter()
        .filter_map(|a| match a {
            FnArg::Typed(pt) => Some(&*pt.ty),
            FnArg::Receiver(_) => None,
        })
        .collect();
    if types.last().is_some_and(|ty| open(ty, &generic)) {
        return Some(types.len() - 1);
    }
    types.iter().rposition(|ty| takes_lambda(ty, &lambda_generics))
}

/// Whether a parameter's type may be a closure's: an `impl Trait` or a generic parameter, whatever its bounds, or a
/// function pointer (a closure capturing nothing coerces to it).
fn open(ty: &Type, generic: &[String]) -> bool {
    match ty {
        Type::ImplTrait(_) | Type::FnPtr(_) => true,
        Type::Paren(p) => open(&p.elem, generic),
        Type::Path(tp) if tp.qself.is_none() => tp.path.get_ident().is_some_and(|i| generic.iter().any(|g| i == g)),
        _ => false,
    }
}

/// Whether a parameter's type takes a closure or a future as it is written: an `impl` of one of the function
/// traits or `Future`, a generic parameter bound by one (`lambda_generics`), a function pointer.
fn takes_lambda(ty: &Type, lambda_generics: &[String]) -> bool {
    match ty {
        Type::ImplTrait(it) => lambda_bounds(it.bounds.iter()),
        Type::FnPtr(_) => true,
        Type::Paren(p) => takes_lambda(&p.elem, lambda_generics),
        Type::Path(tp) if tp.qself.is_none() => {
            tp.path.get_ident().is_some_and(|i| lambda_generics.iter().any(|g| i == g))
        }
        _ => false,
    }
}

/// Whether bounds name a function trait or `Future`.
fn lambda_bounds<'a>(mut bounds: impl Iterator<Item = &'a TypeParamBound>) -> bool {
    bounds.any(|b| match b {
        TypeParamBound::Trait(t) => t.path.segments.last().is_some_and(|s| {
            ["Fn", "FnMut", "FnOnce", "AsyncFn", "AsyncFnMut", "AsyncFnOnce", "Future"].iter().any(|n| s.ident == n)
        }),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last(sig: &str) -> Option<usize> {
        let f: syn::ItemFn = syn::parse_str(&format!("{sig} {{}}")).unwrap();
        last_lambda(&f.sig, None)
    }

    #[test]
    fn the_last_parameter_taking_a_closure() {
        assert_eq!(last("fn Button(on_click: impl Fn(), modifier: Modifier, content: impl Fn())"), Some(2));
        assert_eq!(last("fn Item(text: impl Fn(), on_click: impl Fn() + 'static, modifier: Modifier)"), Some(1));
        assert_eq!(last("fn Effect(key: u32, block: impl Future<Output = ()>)"), Some(1));
        assert_eq!(last("fn Items<F: FnMut(usize)>(n: usize, f: F, m: Modifier)"), Some(1));
        assert_eq!(last("fn Items<F>(f: F, n: usize) where F: Fn(usize)"), Some(0));
        assert_eq!(last("fn Pick(on: Option<Rc<dyn Fn()>>, n: usize)"), None);
        assert_eq!(last("fn Plain(a: i32)"), None);
        assert_eq!(last("fn Labelled(text: impl Into<String>, on: impl Fn(), m: Modifier)"), Some(1));
        // (a last parameter that may take a closure: a fun interface's, `Layout`'s measure policy)
        assert_eq!(last("fn Layout(content: impl Fn(), modifier: Modifier, policy: impl MeasurePolicy)"), Some(2));
        assert_eq!(last("fn Held<T>(f: impl Fn(), value: T)"), Some(1));
        assert_eq!(last("fn Mapped(f: impl Fn(), g: fn(i32) -> i32, n: i32)"), Some(1));
        let imp: syn::ItemImpl = syn::parse_str("impl<B: Fn()> S<B> { fn m(&self, b: B, n: u8) {} }").unwrap();
        let syn::ImplItem::Fn(m) = &imp.items[0] else { unreachable!() };
        assert_eq!(last_lambda(&m.sig, Some(&imp.generics)), Some(0));
    }
}
