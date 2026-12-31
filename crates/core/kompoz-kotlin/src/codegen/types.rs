//! Kotlin's types as Rust's: `Int` → `i32`, `String?` → `Option<String>`, `List<T>` → `Vec<T>`, a parameter's
//! `String` → `impl Into<String>`, a function type → `impl Fn(…) -> R + 'static`; and the generator's own view of a
//! type ([`Ty`]).

use super::resolve::{FunTy, IntConversion, IntTy, LInfo, Ty, int_conversion};
use super::{Gen, last_segment, respan};
use crate::ast::*;
use crate::index::LambdaKind;
use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};

/// Where a type is written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypePos {
    /// A parameter: `String` → `impl Into<String>`, `T?` → `impl Into<Option<T>>`, a function → `impl Fn…`.
    Param,
    /// A parameter with a default: its type itself (the builder's default is a value of it), a function → `impl Fn…`.
    DefaultedParam,
    /// A function's result: a function type → `impl Fn…`.
    Return,
    /// Anything else.
    Value,
}

/// Receivers Rust's API doesn't pass (its content lambdas take none: `Row { … }`): a function type with one of them
/// has no receiver parameter.
const IMPLICIT_SCOPES: &[&str] = &[
    "RowScope",
    "ColumnScope",
    "BoxScope",
    "LazyItemScope",
    "FlowRowScope",
    "FlowColumnScope",
    "BoxWithConstraintsScope",
];

/// The UI's drawing objects Kotlin holds by reference and Rust lends mutably (`&mut DrawScope<'_>`: not `Clone`, a
/// borrow of what is drawn into): a parameter or an extension's receiver of one of them is a `&mut` held, given on
/// reborrowed (`with(scope)`, `scope.ring()`, `paint(scope)`), as a receiver lambda's `this` of theirs is. (The name,
/// how many lifetimes it has.) The charts' contexts (stage 18 E) are the prelude's, with two.
const LENT_MUT_TYPES: &[(&str, usize)] = &[
    ("DrawScope", 1),
    ("ContentDrawScope", 1),
    ("Canvas", 1),
    ("DrawTransform", 0),
    ("DrawingContext", 2),
    ("CartesianDrawingContext", 2),
];

/// Whether `name` is one of [`LENT_MUT_TYPES`].
pub(crate) fn lent_mut_type(name: &str) -> bool {
    LENT_MUT_TYPES.iter().any(|(n, _)| *n == name)
}

/// What `impl Into<T>` converts to (`T`), for a parameter's conversion in a body.
pub(crate) fn into_target(rust: &TokenStream) -> Option<TokenStream> {
    let text = rust.to_string().replace(' ', "");
    if !text.starts_with("implInto<") && !text.starts_with("impl::core::convert::Into<") {
        return None;
    }
    let mut it = rust.clone().into_iter().skip_while(|t| t.to_string() != "<");
    it.next();
    let inner: Vec<proc_macro2::TokenTree> = it.collect();
    // (without the closing `>`)
    let n = inner.len().saturating_sub(1);
    Some(inner.into_iter().take(n).collect())
}

/// (stage 17 K11) What a callable reference is expected to name: a property (`KProperty1<T, V>`) or a function
/// (`KFunction1<T, R>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefKind {
    Property,
    Function,
}

/// (updater) The user's nested class a one-segment type names where it is written, by Kotlin's scopes
/// ([`TypeSegment::nested`]): its qualified name, which the generator reads in place of the name as written.
pub(crate) fn one_segment_name(segs: &[TypeSegment]) -> Option<&str> {
    match segs {
        [s] => s.nested.as_deref(),
        _ => None,
    }
}

/// (stage 17 K11) Kotlin's reflection type of a callable reference's value — `KProperty0<V>`, `KProperty1<T, V>`,
/// `KMutableProperty1<T, V>`, `KFunction2<T, A, R>` —: what it names, and its parameter count (receivers and
/// parameters before the last type argument).
pub(crate) fn reflect_kind(t: &Type) -> Option<(RefKind, usize)> {
    let TypeKind::Named(segs) = &t.kind else { return None };
    let [seg] = segs.as_slice() else { return None };
    let name = seg.name.name.as_str();
    let (kind, n) = if let Some(n) = name.strip_prefix("KMutableProperty").or_else(|| name.strip_prefix("KProperty")) {
        (RefKind::Property, n)
    } else {
        (RefKind::Function, name.strip_prefix("KFunction")?)
    };
    let n: usize = n.parse().ok()?;
    if kind == RefKind::Property && n > 2 {
        return None;
    }
    (seg.args.len() == n + 1).then_some((kind, n))
}

/// (stage 17 K11) A reflection type ([`reflect_kind`]) as the function type its values are here (`KProperty1<T, V>`
/// is `(T) -> V`, `KFunction2<T, A, R>` `(T, A) -> R`: what calling it does, as Kotlin's `invoke`).
pub(crate) fn reflect_fn_type(t: &Type) -> Option<Type> {
    let (_, n) = reflect_kind(t)?;
    let TypeKind::Named(segs) = &t.kind else { return None };
    let tys: Vec<Type> = segs[0]
        .args
        .iter()
        .map(|a| match a {
            TypeArg::Type { ty, .. } => ty.clone(),
            TypeArg::Star(loc) => Type { kind: TypeKind::Error, nullable: false, annotations: Vec::new(), loc: *loc },
        })
        .collect();
    let params = tys[..n].iter().map(|ty| FunctionTypeParam { name: None, ty: ty.clone() }).collect();
    Some(Type {
        kind: TypeKind::Function(FunctionType {
            suspend: false,
            receiver: None,
            params,
            result: Box::new(tys[n].clone()),
        }),
        nullable: t.nullable,
        annotations: Vec::new(),
        loc: t.loc,
    })
}

impl Gen<'_, '_> {
    /// What a Kotlin type is to the generator.
    pub(crate) fn ty_of(&self, t: &Type) -> Ty {
        // (a type alias is the type it names)
        if let Some(expanded) = self.expand_alias(t) {
            return self.ty_of(&expanded);
        }
        let base = match &t.kind {
            TypeKind::Named(segs)
                if segs.len() > 1
                    && let Some(rust) = crate::index::rust_type(&scoped_path(segs)) =>
            {
                // ((stage 16 K5) of its type arguments: a user's generic nested or inner class, `Outer.Inner<Animal>`)
                let args = segs
                    .last()
                    .map(|l| {
                        l.args
                            .iter()
                            .map(|a| match a {
                                TypeArg::Type { ty, .. } => self.ty_of(ty),
                                TypeArg::Star(_) => Ty::Unknown,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Ty::Named(rust.to_string(), args)
            }
            TypeKind::Named(segs) => {
                let last = segs.last().expect("a type has a name");
                let args: Vec<Ty> = last
                    .args
                    .iter()
                    .map(|a| match a {
                        TypeArg::Type { ty, .. } => self.ty_of(ty),
                        TypeArg::Star(_) => Ty::Unknown,
                    })
                    .collect();
                let first = || args.first().cloned().unwrap_or(Ty::Unknown);
                // ((updater) a nested class's own name where it is written: that class, `Catalog.Entry`)
                match one_segment_name(segs).unwrap_or(&last.name.name) {
                    "Int" => Ty::Int,
                    "Long" => Ty::Long,
                    "Float" => Ty::Float,
                    "Double" => Ty::Double,
                    "Boolean" => Ty::Bool,
                    "Char" => Ty::Char,
                    "String" | "CharSequence" => Ty::String,
                    "Unit" => Ty::Unit,
                    "Any" if args.is_empty() => Ty::Named("Rc".into(), vec![Ty::named("KtObject")]),
                    "Short" => Ty::OtherInt(IntTy::I16),
                    "Byte" => Ty::OtherInt(IntTy::I8),
                    "UInt" => Ty::OtherInt(IntTy::U32),
                    "ULong" => Ty::OtherInt(IntTy::U64),
                    "UShort" => Ty::OtherInt(IntTy::U16),
                    "UByte" => Ty::OtherInt(IntTy::U8),
                    "List" | "Collection" | "Iterable" | "Array" => Ty::List(Box::new(first())),
                    // ((stage 14 LISTS) Kotlin's mutable collections: kt's shared ones, Kotlin's references)
                    "MutableList" | "ArrayList" => Ty::Named("MutableList".into(), vec![first()]),
                    "MutableSet" | "HashSet" | "LinkedHashSet" => Ty::Named("MutableSet".into(), vec![first()]),
                    "MutableMap" | "HashMap" | "LinkedHashMap" => {
                        Ty::Named("MutableMap".into(), vec![first(), args.get(1).cloned().unwrap_or(Ty::Unknown)])
                    }
                    // ((stage 14 LISTS) a `List` that may be a `MutableList`: see `kt::ListView`)
                    "ListView" if self.user_class("ListView").is_none() => Ty::Named("ListView".into(), vec![first()]),
                    // ((stage 16 K3) a read-only `Set`/`Map` as Kotlin holds one, the caller's object: `kt::SetView`,
                    // `kt::MapView`; Kotlin's `MutableCollection`/`MutableIterable` its mutable list)
                    "SetView" if self.user_class("SetView").is_none() => Ty::Named("SetView".into(), vec![first()]),
                    "MapView" if self.user_class("MapView").is_none() => {
                        Ty::Named("MapView".into(), vec![first(), args.get(1).cloned().unwrap_or(Ty::Unknown)])
                    }
                    "MutableCollection" | "MutableIterable" => Ty::Named("MutableList".into(), vec![first()]),
                    "IntArray" => Ty::List(Box::new(Ty::Int)),
                    // ((stage 16) a file's bytes, FileKit's: Rust's `Vec<u8>`)
                    "ByteArray" => Ty::List(Box::new(Ty::OtherInt(IntTy::U8))),
                    "FloatArray" => Ty::List(Box::new(Ty::Float)),
                    // ((stage 20) 16-bit samples, an AudioTrack's: Rust's `Vec<i16>`)
                    "ShortArray" => Ty::List(Box::new(Ty::OtherInt(IntTy::I16))),
                    "Set" => Ty::Set(Box::new(first())),
                    "Map" => Ty::Map(Box::new(first()), Box::new(args.get(1).cloned().unwrap_or(Ty::Unknown))),
                    "Pair" => Ty::Pair(Box::new(first()), Box::new(args.get(1).cloned().unwrap_or(Ty::Unknown))),
                    // ((stage 16) a read-only map's entry: what its iteration gives, a pair (`key`, `value`))
                    "Entry" if segs.len() > 1 && segs[0].name.name == "Map" => {
                        Ty::Pair(Box::new(first()), Box::new(args.get(1).cloned().unwrap_or(Ty::Unknown)))
                    }
                    // ((stage 16 K4) a mutable map's: `kt::MutableEntry`, its `setValue` the map's)
                    "MutableEntry" if segs.len() > 1 && segs[0].name.name == "MutableMap" => {
                        Ty::Named("MutableEntry".into(), vec![first(), args.get(1).cloned().unwrap_or(Ty::Unknown)])
                    }
                    "IntRange" => Ty::Range(Box::new(Ty::Int)),
                    "ClosedFloatingPointRange" | "ClosedRange" => Ty::ClosedRange(Box::new(first())),
                    // (stage 14 WPB) Kotlin's exception classes: one Rust type, the class the object's
                    name if self.exception_type(name) => Ty::named("Throwable"),
                    // (a user's type by its Rust name: a nested one named alone inside its class; an open or
                    // abstract class's values its trait's objects)
                    name if self.type_user_class(name).is_some() => {
                        Ty::Named(self.type_user_class(name).map(|c| c.value_rust()).unwrap_or_default(), args)
                    }
                    // ((stage 16 K3) an API's open class as a value's type, `ChipTextFieldState<Chip>`: its own part's
                    // type, a plain one's)
                    name if args.is_empty() && crate::index::base_value_type(name).is_some() => {
                        Ty::named(crate::index::base_value_type(name).unwrap_or_default())
                    }
                    // (an alias of the API's or of the crate's Rust: what it names, for its members)
                    name if args.is_empty() && crate::index::alias(name).is_some() => {
                        Ty::from_rust(crate::index::alias(name).unwrap_or_default())
                    }
                    name => Ty::Named(name.to_string(), args),
                }
            }
            TypeKind::Function(f) => Ty::Fun(Box::new(FunTy {
                params: f.params.iter().map(|p| self.ty_of(&p.ty)).collect(),
                ret: self.ty_of(&f.result),
                receiver: f.receiver.as_ref().and_then(|r| receiver_name(r)),
                suspend: f.suspend,
                shared: false,
            })),
            TypeKind::Error => Ty::Unknown,
        };
        if t.nullable { base.nullable() } else { base }
    }

    /// A Kotlin type as Rust's, at `pos`.
    pub(crate) fn rust_type(&mut self, t: &Type, pos: TypePos) -> TokenStream {
        // (a type alias is the type it names: written as that, in the position's form)
        if let Some(expanded) = self.expand_alias(t) {
            let mut expanded = expanded;
            expanded.loc = t.loc;
            return self.rust_type(&expanded, pos);
        }
        let span = self.span(t.loc);
        if let TypeKind::Function(f) = &t.kind {
            let mut inputs = Vec::new();
            if let Some(r) = &f.receiver
                && receiver_name(r).is_some()
            {
                let rt = self.rust_type(r, TypePos::Value);
                // ((stage 18) a style scope: lent, `&dyn MediaPlayerStyleScope`)
                inputs.push(if self.lent_scope(r) {
                    quote_spanned!(span=> &#rt)
                } else {
                    quote_spanned!(span=> &mut #rt)
                });
            }
            for p in &f.params {
                let i = self.rust_type(&p.ty, TypePos::Value);
                // (a drawing object, lent mutably: `(DrawScope) -> Unit` takes a `&mut DrawScope<'_>`)
                inputs.push(if self.lent_mut(&p.ty) {
                    quote_spanned!(span=> &mut #i)
                } else if self.lent_scope(&p.ty) {
                    quote_spanned!(span=> &#i)
                } else {
                    i
                });
            }
            let unit = self.ty_of(&f.result) == Ty::Unit;
            // ((stage 14 WPB) `suspend (A) -> R`: a function giving a future — a parameter's `impl AsyncFn(A) -> R`,
            // a value's shared closure giving a boxed one; `((A) -> R)?`: `Option` of the shared closure)
            if f.suspend {
                let r = if unit { quote_spanned!(span=> ()) } else { self.rust_type(&f.result, TypePos::Value) };
                let shared = quote_spanned!(span=> ::std::rc::Rc<dyn ::core::ops::Fn(#(#inputs),*)
                    -> ::std::pin::Pin<::std::boxed::Box<dyn ::std::future::Future<Output = #r>>>>);
                return match (t.nullable, pos) {
                    (true, _) => quote_spanned!(span=> ::core::option::Option<#shared>),
                    (false, TypePos::Param | TypePos::DefaultedParam | TypePos::Return) => {
                        let output = if unit { quote!() } else { quote_spanned!(span=> -> #r) };
                        quote_spanned!(span=> impl ::core::ops::AsyncFn(#(#inputs),*) #output + 'static)
                    }
                    (false, TypePos::Value) => shared,
                };
            }
            let output = if unit {
                quote!()
            } else {
                let r = self.rust_type(&f.result, TypePos::Value);
                quote_spanned!(span=> -> #r)
            };
            if t.nullable {
                return quote_spanned!(span=> ::core::option::Option<::std::rc::Rc<dyn ::core::ops::Fn(#(#inputs),*) #output>>);
            }
            return match pos {
                TypePos::Param | TypePos::DefaultedParam | TypePos::Return => {
                    quote_spanned!(span=> impl ::core::ops::Fn(#(#inputs),*) #output + 'static)
                }
                TypePos::Value => {
                    quote_spanned!(span=> ::std::rc::Rc<dyn ::core::ops::Fn(#(#inputs),*) #output>)
                }
            };
        }
        let base = match &t.kind {
            TypeKind::Named(segs) => self.named_type(segs, t.loc),
            TypeKind::Function(_) => unreachable!(),
            TypeKind::Error => quote_spanned!(span=> _),
        };
        let is_string = self.ty_of(t) == Ty::String;
        // ((stage 16 K3) a read-only collection's view: given any collection converting to it — a `Vec` (a Rust
        // caller's), a mutable one, the view)
        // (not of a type parameter's elements, `List<T>`: Rust infers `T` from the view's type, not through `Into`)
        let generic_arg = |a: &TypeArg| match a {
            TypeArg::Type { ty, .. } => ty.simple_name().is_some_and(|n| {
                let mut c = n.chars();
                c.next().is_some_and(|f| f.is_ascii_uppercase()) && c.all(|x| x.is_ascii_digit())
            }),
            TypeArg::Star(_) => true,
        };
        let is_view = matches!(self.ty_of(t), Ty::Named(ref n, _) if matches!(n.as_str(), "ListView" | "SetView" | "MapView"))
            && !matches!(&t.kind, TypeKind::Named(segs) if segs.iter().flat_map(|s| &s.args).any(generic_arg));
        // (a drawing object's parameter: a `&mut` of it, lent by the caller)
        if !t.nullable && matches!(pos, TypePos::Param | TypePos::DefaultedParam) && self.lent_mut(t) {
            return quote_spanned!(span=> &mut #base);
        }
        // ((stage 18) a style scope's parameter: lent, `&dyn StyleScope`)
        if !t.nullable && matches!(pos, TypePos::Param | TypePos::DefaultedParam) && self.lent_scope(t) {
            return quote_spanned!(span=> &#base);
        }
        match (t.nullable, pos) {
            (true, TypePos::Param) => quote_spanned!(span=> impl ::core::convert::Into<::core::option::Option<#base>>),
            (true, _) => quote_spanned!(span=> ::core::option::Option<#base>),
            (false, TypePos::Param) if is_string || is_view => quote_spanned!(span=> impl ::core::convert::Into<#base>),
            _ => base,
        }
    }

    /// (stage 18) Whether `t` is a style scope, which Rust lends ([`lent_scope_name`](Self::lent_scope_name)).
    pub(crate) fn lent_scope(&self, t: &Type) -> bool {
        match &t.kind {
            TypeKind::Named(segs) => {
                segs.len() == 1
                    && segs[0].args.is_empty()
                    && self.lent_scope_name(one_segment_name(segs).unwrap_or(&segs[0].name.name))
            }
            _ => false,
        }
    }

    /// (stage 18) Whether Kotlin's type `name` is a style scope: the API's (`StyleScope`, a `CustomStyleScope`, the
    /// scopes a style scope is made of), or a crate's interface extending one (`interface MediaPlayerStyleScope :
    /// StyleScope`). Rust lends one for as long as a style runs (`&dyn StyleScope`, a scope of the node's build):
    /// its values are `dyn` ones, a parameter's `&dyn MediaPlayerStyleScope`.
    pub(crate) fn lent_scope_name(&self, name: &str) -> bool {
        let lent_api = |n: &str| {
            n == "CustomStyleScope"
                || crate::index::deref_chain(n).contains(&"CustomStyleScope")
                || (n != "Density" && crate::index::deref_chain("StyleScope").contains(&n))
        };
        match self.user_class(name) {
            Some(c) => {
                c.shape == super::class::Shape::Interface
                    && crate::index::deref_chain(&c.rust).iter().any(|n| *n != c.rust && lent_api(n))
            }
            None => super::resolve::trait_object(name).is_some() && lent_api(name),
        }
    }

    /// Whether `t` is one of the drawing objects Rust lends mutably ([`LENT_MUT_TYPES`]), not a user's class of
    /// that name.
    pub(crate) fn lent_mut(&self, t: &Type) -> bool {
        match &t.kind {
            TypeKind::Named(segs) => {
                segs.len() == 1
                    && segs[0].args.is_empty()
                    && lent_mut_type(&segs[0].name.name)
                    && self.user_class(one_segment_name(segs).unwrap_or(&segs[0].name.name)).is_none()
            }
            _ => false,
        }
    }

    fn named_type(&mut self, segs: &[TypeSegment], loc: Loc) -> TokenStream {
        let span = self.span(loc);
        if segs.len() > 1 && !segs[..segs.len() - 1].iter().all(|s| s.name.name.starts_with(char::is_lowercase)) {
            // (a nested type Rust names otherwise, by its doc line: `Arrangement.Vertical` → `VerticalArrangement`)
            let kotlin = scoped_path(segs);
            // ((stage 16) Kotlin's map entry: what a read-only map's iteration gives, `(K, V)` (its `key`/`value` the
            // kt shims'); (K4) a mutable map's `kt::MutableEntry<K, V>`)
            if matches!(kotlin.as_str(), "Map.Entry" | "MutableMap.MutableEntry")
                && let [TypeArg::Type { ty: k, .. }, TypeArg::Type { ty: v, .. }] = segs[segs.len() - 1].args.as_slice()
            {
                let (k, v) = (self.rust_type(k, TypePos::Value), self.rust_type(v, TypePos::Value));
                if kotlin == "MutableMap.MutableEntry" {
                    let kt = self.kt(span);
                    return quote_spanned!(span=> #kt::MutableEntry<#k, #v>);
                }
                return quote_spanned!(span=> (#k, #v));
            }
            if let Some(rust) = crate::index::rust_type(&kotlin)
                && segs[..segs.len() - 1].iter().all(|s| s.args.is_empty())
            {
                // ((stage 20) by its path where the prelude doesn't bring it into scope: `TextFieldBuffer.ChangeList`;
                // its crate's where the prelude has another's of the Rust name, `UiMediaScope.Posture`)
                let i = match self.outside_path(rust, crate::index::type_crate(&kotlin), span) {
                    Some(p) => p,
                    None => {
                        let i = proc_macro2::Ident::new(rust, span);
                        quote!(#i)
                    }
                };
                // ((stage 14 WPD) its arguments the last segment's: `DeepLinkMatcher.MatchResult<ImageKey>`)
                let last = &segs[segs.len() - 1];
                if !last.args.is_empty() {
                    let mut args = Vec::new();
                    for a in &last.args {
                        match a {
                            TypeArg::Type { ty, .. } => args.push(self.rust_type(ty, TypePos::Value)),
                            TypeArg::Star(l) => args.push(self.star_projection(*l)),
                        }
                    }
                    return quote_spanned!(span=> #i<#(#args),*>);
                }
                // ((WPA-rest) an API interface's: its shared trait object, `ViewModelProvider.Factory`)
                if self.user_class(rust).is_none() {
                    match super::resolve::trait_object(rust) {
                        Some("Arc") => return quote_spanned!(span=> ::std::sync::Arc<dyn #i>),
                        Some(_) => return quote_spanned!(span=> ::std::rc::Rc<dyn #i>),
                        None => {}
                    }
                }
                return quote_spanned!(span=> #i);
            }
            // (a user's nested type: its Rust name; its arguments the last segment's)
            if let Some(c) = self.user_class(&kotlin).cloned() {
                let last = segs.last().expect("a type has a name");
                let mut args = Vec::new();
                for a in &last.args {
                    match a {
                        TypeArg::Type { ty, .. } => args.push(self.rust_type(ty, TypePos::Value)),
                        TypeArg::Star(l) => args.push(self.star_projection(*l)),
                    }
                }
                return self.user_type_tokens(&c, args, span);
            }
            // (the API's nested types are Rust's types in a module of the outer's name: `PressInteraction.Press` is
            // `PressInteraction::Press`)
            // ((stage 16) with type arguments, `Outer<A>.Inner<B>`: the inner type's, the outer's first — a Rust type
            // nested in a generic one has the outer's parameters as its own)
            if segs.iter().all(|s| super::names::valid(&s.name.name)) {
                let path: Vec<proc_macro2::Ident> =
                    segs.iter().map(|s| proc_macro2::Ident::new(&s.name.name, self.span(s.name.loc))).collect();
                let mut args = Vec::new();
                for a in segs.iter().flat_map(|s| &s.args) {
                    match a {
                        TypeArg::Type { ty, .. } => args.push(self.rust_type(ty, TypePos::Value)),
                        TypeArg::Star(l) => args.push(self.star_projection(*l)),
                    }
                }
                if args.is_empty() {
                    return quote_spanned!(span=> #(#path)::*);
                }
                return quote_spanned!(span=> #(#path)::*<#(#args),*>);
            }
            let bad = segs.iter().find(|s| !super::names::valid(&s.name.name)).expect("an invalid segment");
            let name = bad.name.name.clone();
            let i = self.name_ident(&name, bad.name.loc);
            return quote!(#i);
        }
        let last = segs.last().expect("a type has a name");
        let mut args = Vec::new();
        for a in &last.args {
            match a {
                // ((stage 14 WPA) `Outcome<Nothing>`: kt's type of no value, `!` being unstable there)
                TypeArg::Type { ty, .. } if super::hierarchy::is_nothing(ty) => {
                    let kt = self.kt(span);
                    args.push(quote_spanned!(span=> #kt::KtNothing))
                }
                TypeArg::Type { ty, .. } => args.push(self.rust_type(ty, TypePos::Value)),
                TypeArg::Star(l) => args.push(self.star_projection(*l)),
            }
        }
        let a = |k: usize| args.get(k).cloned().unwrap_or_else(|| quote_spanned!(span=> _));
        let kt = self.kt(span);
        // ((updater) a nested class's own name where it is written: that class, `Catalog.Entry`)
        let name = one_segment_name(segs).unwrap_or(&last.name.name);
        // (the UI's drawing objects, by their paths: the prelude has their module, not their names; a user's class of
        // one of their names is its own)
        if let Some((_, lifetimes)) = LENT_MUT_TYPES.iter().find(|(n, _)| *n == name)
            && args.is_empty()
            && self.user_class(name).is_none()
        {
            let ui = respan(self.cx.paths.ui.clone(), span);
            let i = self.name_ident(name, last.name.loc);
            return match lifetimes {
                0 => quote_spanned!(span=> #ui::draw::#i),
                1 => quote_spanned!(span=> #ui::draw::#i<'_>),
                _ => quote_spanned!(span=> #i<'_, '_>),
            };
        }
        match name {
            "Int" => quote_spanned!(span=> i32),
            "Long" => quote_spanned!(span=> i64),
            "Short" => quote_spanned!(span=> i16),
            "Byte" => quote_spanned!(span=> i8),
            "UInt" => quote_spanned!(span=> u32),
            "ULong" => quote_spanned!(span=> u64),
            "UShort" => quote_spanned!(span=> u16),
            "UByte" => quote_spanned!(span=> u8),
            "Float" => quote_spanned!(span=> f32),
            "Double" => quote_spanned!(span=> f64),
            "Boolean" => quote_spanned!(span=> bool),
            "Char" => quote_spanned!(span=> char),
            "Unit" => quote_spanned!(span=> ()),
            // (Kotlin's `CharSequence` too: a text, which KompozR's APIs take and give as `String`s)
            "String" | "CharSequence" => quote_spanned!(span=> ::std::string::String),
            "Nothing" => quote_spanned!(span=> !),
            // (Kotlin's `Any`: a value whose class can be asked, shared — stage 14 WPA)
            "Any" => quote_spanned!(span=> ::std::rc::Rc<dyn #kt::KtObject>),
            "List" | "Collection" | "Iterable" | "Array" => {
                let t = a(0);
                quote_spanned!(span=> ::std::vec::Vec<#t>)
            }
            // ((stage 14 LISTS) Kotlin's mutable collections: kt's shared ones)
            "MutableList" | "ArrayList" => {
                let t = a(0);
                quote_spanned!(span=> #kt::MutableList<#t>)
            }
            "MutableSet" | "HashSet" | "LinkedHashSet" => {
                let t = a(0);
                quote_spanned!(span=> #kt::MutableSet<#t>)
            }
            "MutableMap" | "HashMap" | "LinkedHashMap" => {
                let (k, v) = (a(0), a(1));
                quote_spanned!(span=> #kt::MutableMap<#k, #v>)
            }
            "ListView" if self.user_class("ListView").is_none() => {
                let t = a(0);
                quote_spanned!(span=> #kt::ListView<#t>)
            }
            "SetView" if self.user_class("SetView").is_none() => {
                let t = a(0);
                quote_spanned!(span=> #kt::SetView<#t>)
            }
            "MapView" if self.user_class("MapView").is_none() => {
                let (k, v) = (a(0), a(1));
                quote_spanned!(span=> #kt::MapView<#k, #v>)
            }
            "MutableCollection" | "MutableIterable" => {
                let t = a(0);
                quote_spanned!(span=> #kt::MutableList<#t>)
            }
            "IntArray" => quote_spanned!(span=> ::std::vec::Vec<i32>),
            "ByteArray" => quote_spanned!(span=> ::std::vec::Vec<u8>),
            "LongArray" => quote_spanned!(span=> ::std::vec::Vec<i64>),
            "ShortArray" => quote_spanned!(span=> ::std::vec::Vec<i16>),
            "FloatArray" => quote_spanned!(span=> ::std::vec::Vec<f32>),
            "DoubleArray" => quote_spanned!(span=> ::std::vec::Vec<f64>),
            "BooleanArray" => quote_spanned!(span=> ::std::vec::Vec<bool>),
            "CharArray" => quote_spanned!(span=> ::std::vec::Vec<char>),
            "Set" => {
                let t = a(0);
                quote_spanned!(span=> #kt::KtSet<#t>)
            }
            "Map" => {
                let (k, v) = (a(0), a(1));
                quote_spanned!(span=> #kt::KtMap<#k, #v>)
            }
            "Pair" => {
                let (x, y) = (a(0), a(1));
                quote_spanned!(span=> (#x, #y))
            }
            "Triple" => {
                let (x, y, z) = (a(0), a(1), a(2));
                quote_spanned!(span=> (#x, #y, #z))
            }
            "IntRange" => quote_spanned!(span=> #kt::KtProgression<i32>),
            "ClosedFloatingPointRange" | "ClosedRange" => {
                let t = a(0);
                quote_spanned!(span=> ::core::ops::RangeInclusive<#t>)
            }
            // (stage 14 WPB) Kotlin's exception classes: kt's Throwable (the class is the object's)
            _ if self.exception_type(name) => quote_spanned!(span=> #kt::Throwable),
            // ((stage 16 K3) an API's open class as a value's type: its own part's, `Chip` a `ChipImpl`)
            _ if args.is_empty()
                && self.type_user_class(name).is_none()
                && crate::index::base_value_type(name).is_some() =>
            {
                let i = proc_macro2::Ident::new(crate::index::base_value_type(name).unwrap_or_default(), span);
                quote_spanned!(span=> #i)
            }
            // ((stage 18) a style scope, the API's or the crate's: its `dyn` value, lent where it is used)
            _ if args.is_empty() && self.lent_scope_name(name) => {
                let i = match self.type_user_class(name) {
                    Some(c) => proc_macro2::Ident::new(&c.rust, span),
                    None => self.name_ident(name, last.name.loc),
                };
                quote_spanned!(span=> dyn #i)
            }
            // (a user's type by its Rust name: a nested one named alone inside its class; ((stage 16 K3) before the
            // API's of its name — a local class `Shape`, the file's own declaration, is what Kotlin sees)
            _ if self.type_user_class(name).is_some() => {
                let c = self.type_user_class(name).cloned().expect("a user's type");
                self.user_type_tokens(&c, args, span)
            }
            // (an interface the API has as a trait: its object shared, as Kotlin's references are — `shape: Shape` is
            // an `Arc<dyn Shape>`, as the API's own shapes are; `AnimationSpec<Float>` an `Arc<dyn AnimationSpec<f32>>`)
            _ if super::resolve::trait_object(name).is_some() => {
                let i = match self.outside_path(name, None, span) {
                    Some(p) => p,
                    None => {
                        let i = self.name_ident(name, last.name.loc);
                        quote!(#i)
                    }
                };
                let g = if args.is_empty() { quote!() } else { quote_spanned!(span=> <#(#args),*>) };
                match super::resolve::trait_object(name) {
                    Some("Arc") => quote_spanned!(span=> ::std::sync::Arc<dyn #i #g>),
                    _ => quote_spanned!(span=> ::std::rc::Rc<dyn #i #g>),
                }
            }
            // ((WPA-rest) a base of the second kind whose struct isn't generic, `NavType<Point>`: the struct, its value
            // type the object's own)
            _ if crate::index::base(name).is_some_and(|b| {
                !b.value.is_empty() && crate::index::generics(b.value).is_none_or(|g| g.is_empty())
            }) =>
            {
                let i = self.name_ident(name, last.name.loc);
                quote_spanned!(span=> #i)
            }
            _ => {
                // ((stage 20) an API type the prelude doesn't bring into scope, `ClipboardManager`: by its path)
                let i = match self.outside_path(name, None, span) {
                    Some(p) => p,
                    None => {
                        let i = self.name_ident(name, last.name.loc);
                        quote!(#i)
                    }
                };
                if args.is_empty() { quote_spanned!(span=> #i) } else { quote_spanned!(span=> #i<#(#args),*>) }
            }
        }
    }

    /// A user's type as Rust's, its arguments given: an interface's or an open class's values its trait's shared
    /// objects (`Rc<dyn Titled>`, `Rc<dyn PlateOpen>`), the others their type (`Crate<i32>`).
    fn user_type_tokens(&self, c: &super::class::UserClass, args: Vec<TokenStream>, span: Span) -> TokenStream {
        let args = lifted_args(c, args, span);
        let i = proc_macro2::Ident::new(&c.value_rust(), span);
        let g = if args.is_empty() { quote!() } else { quote_spanned!(span=> <#(#args),*>) };
        if c.is_dyn() { quote_spanned!(span=> ::std::rc::Rc<dyn #i #g>) } else { quote_spanned!(span=> #i #g) }
    }

    /// (stage 20) A value `v` of the integer type `from` as one of the integer type `to`, as [`int_conversion`] says:
    /// as it is, through Rust's `as` where every value or every bit is kept, else checked (`kt::exact`, Kotlin's
    /// `ArithmeticException` for a value that doesn't fit); none if either isn't an integer type.
    pub(crate) fn int_convert(&self, v: TokenStream, from: &Ty, to: &Ty, span: Span) -> Option<TokenStream> {
        let t = self.rust_of_ty(to, span);
        Some(match int_conversion(from, to)? {
            IntConversion::Same => v,
            IntConversion::Exact => {
                let v = super::cast_operand(v);
                quote_spanned!(span=> (#v as #t))
            }
            IntConversion::Checked => {
                let kt = self.kt(span);
                quote_spanned!(span=> #kt::exact::<#t, _>(#v))
            }
        })
    }

    /// A type the generator inferred, as Rust's (for a function's result it wasn't written for).
    pub(crate) fn rust_of_ty(&self, ty: &Ty, span: Span) -> TokenStream {
        let kt = self.kt(span);
        match ty {
            Ty::Unit => quote_spanned!(span=> ()),
            Ty::Int => quote_spanned!(span=> i32),
            Ty::Long => quote_spanned!(span=> i64),
            Ty::OtherInt(i) => {
                let i = proc_macro2::Ident::new(i.rust(), span);
                quote_spanned!(span=> #i)
            }
            Ty::Float => quote_spanned!(span=> f32),
            Ty::Double => quote_spanned!(span=> f64),
            Ty::Bool => quote_spanned!(span=> bool),
            Ty::Char => quote_spanned!(span=> char),
            Ty::String => quote_spanned!(span=> ::std::string::String),
            Ty::Nullable(t) => {
                let t = self.rust_of_ty(t, span);
                quote_spanned!(span=> ::core::option::Option<#t>)
            }
            Ty::List(t) => {
                let t = self.rust_of_ty(t, span);
                quote_spanned!(span=> ::std::vec::Vec<#t>)
            }
            Ty::Set(t) => {
                let t = self.rust_of_ty(t, span);
                quote_spanned!(span=> #kt::KtSet<#t>)
            }
            Ty::Map(k, v) => {
                let (k, v) = (self.rust_of_ty(k, span), self.rust_of_ty(v, span));
                quote_spanned!(span=> #kt::KtMap<#k, #v>)
            }
            // ((stage 14 LISTS) kt's shared mutable collections, a `List` that may be one: their kt paths)
            Ty::Named(n, args)
                if matches!(
                    n.as_str(),
                    "MutableList" | "MutableSet" | "MutableMap" | "ListView" | "SetView" | "MapView"
                ) =>
            {
                let i = proc_macro2::Ident::new(n, span);
                let a = args.iter().map(|t| self.rust_of_ty(t, span));
                quote_spanned!(span=> #kt::#i<#(#a),*>)
            }
            Ty::Range(t) => {
                let t = self.rust_of_ty(t, span);
                quote_spanned!(span=> #kt::KtProgression<#t>)
            }
            Ty::ClosedRange(t) => {
                let t = self.rust_of_ty(t, span);
                quote_spanned!(span=> ::core::ops::RangeInclusive<#t>)
            }
            // ((stage 18) Kotlin's `Pair`: a tuple, as `to` makes one)
            Ty::Pair(a, b) => {
                let (a, b) = (self.rust_of_ty(a, span), self.rust_of_ty(b, span));
                quote_spanned!(span=> (#a, #b))
            }
            // (a shared or boxed trait object: `Rc<dyn Style>`, the pointer's path written out)
            Ty::Named(n, args)
                if matches!(n.as_str(), "Rc" | "Arc" | "Box")
                    && matches!(args.as_slice(), [Ty::Named(t, _)] if super::resolve::trait_object(t).is_some()) =>
            {
                let inner = match &args[0] {
                    Ty::Named(t, a) => {
                        let i = self.outside_path(t, None, span).unwrap_or_else(|| {
                            let i = proc_macro2::Ident::new(t, span);
                            quote_spanned!(span=> #i)
                        });
                        // ((stage 14 FINAL-T) a generic trait's arguments not known: Rust's inference, `Scene<_>`)
                        let n = crate::index::generics(t).map_or(0, |g| g.len());
                        if n > 0 && (a.is_empty() || a.contains(&Ty::Unknown)) {
                            let us = (0..n).map(|_| quote_spanned!(span=> _));
                            quote_spanned!(span=> #i<#(#us),*>)
                        } else if a.is_empty() || a.contains(&Ty::Unknown) {
                            quote_spanned!(span=> #i)
                        } else {
                            let a = a.iter().map(|t| self.rust_of_ty(t, span));
                            quote_spanned!(span=> #i<#(#a),*>)
                        }
                    }
                    _ => unreachable!(),
                };
                match n.as_str() {
                    "Rc" => quote_spanned!(span=> ::std::rc::Rc<dyn #inner>),
                    "Arc" => quote_spanned!(span=> ::std::sync::Arc<dyn #inner>),
                    _ => quote_spanned!(span=> ::std::boxed::Box<dyn #inner>),
                }
            }
            // (stage 14 WPB) Kotlin's exceptions: kt's Throwable
            Ty::Named(n, args) if n == "Throwable" && args.is_empty() => quote_spanned!(span=> #kt::Throwable),
            // ((stage 16 K6) a local class's type parameters of its function: those named here, `LocalHolder<T>`)
            Ty::Named(n, args) if self.user_class_rust(n).is_some_and(|c| !c.lifted.is_empty() && !c.is_dyn()) => {
                let c = self.user_class_rust(n).cloned().expect("a user's class");
                let i = proc_macro2::Ident::new(n, span);
                let a = lifted_args(&c, args.iter().map(|t| self.rust_of_ty(t, span)).collect(), span);
                quote_spanned!(span=> #i<#(#a),*>)
            }
            Ty::Named(n, args) => {
                // ((stage 20) an API type the prelude doesn't bring into scope, `Kept<ClipboardManager>`: by its path)
                let i = self.outside_path(n, None, span).unwrap_or_else(|| {
                    let i = proc_macro2::Ident::new(n, span);
                    quote_spanned!(span=> #i)
                });
                let t = if args.is_empty() || args.contains(&Ty::Unknown) {
                    quote_spanned!(span=> #i)
                } else {
                    let a = args.iter().map(|t| self.rust_of_ty(t, span));
                    quote_spanned!(span=> #i<#(#a),*>)
                };
                // (a user's interface or open class: its values' shared trait object)
                if self.classes.classes.values().any(|c| c.is_dyn() && c.value_rust() == *n) {
                    quote_spanned!(span=> ::std::rc::Rc<dyn #t>)
                } else {
                    t
                }
            }
            _ => quote_spanned!(span=> _),
        }
    }

    /// What a lambda given to a parameter of function type `f` becomes (`stored`: the function keeps it).
    pub(crate) fn lambda_info(&mut self, f: &FunctionType, stored: bool) -> LInfo {
        let mut inputs = Vec::new();
        let mut receiver = f.receiver.as_ref().and_then(|r| receiver_name(r));
        if let Some(r) = &f.receiver
            && self.lent_scope(r)
            && let Some(name) = &receiver
        {
            // ((stage 18) a style scope's: lent, `&dyn MyScope`, by its Rust name)
            let rust = self.user_class(name).map_or(name.clone(), |c| c.rust.clone());
            inputs.push(format!("&dyn {rust}"));
            receiver = Some(rust);
        } else if let Some(r) = &receiver {
            inputs.push(format!("&mut {r}"));
        }
        for p in &f.params {
            inputs.push(self.rust_type(&p.ty, TypePos::Value).to_string());
        }
        let output = if self.ty_of(&f.result) == Ty::Unit {
            "()".to_string()
        } else {
            self.rust_type(&f.result, TypePos::Value).to_string()
        };
        LInfo {
            kind: LambdaKind::Fn,
            inputs,
            output,
            receiver,
            receiver_value: None,
            suspend: f.suspend,
            boxed: false,
            stored,
            measure_policy: false,
            typed: false,
            twin: false,
            file_inline: !stored,
            snapshot_block: false,
            crossinline: None,
        }
    }
}

/// (stage 16 K6) A user's type's arguments as Rust's, a local class's lifted type parameters (`UserClass::lifted`) first
/// where they aren't given — the function's own, of the same names —, its own ones Rust's inference where none are.
pub(crate) fn lifted_args(c: &super::class::UserClass, args: Vec<TokenStream>, span: Span) -> Vec<TokenStream> {
    if c.lifted.is_empty() || args.len() >= c.type_params.len() {
        return args;
    }
    let mut out: Vec<TokenStream> = c
        .lifted
        .iter()
        .map(|n| {
            let i = proc_macro2::Ident::new(n, span);
            quote_spanned!(span=> #i)
        })
        .collect();
    let own = c.type_params.len() - c.lifted.len();
    if args.len() == own {
        out.extend(args);
    } else {
        out.extend((0..own).map(|_| quote_spanned!(span=> _)));
    }
    out
}

/// A function type's receiver as the Rust side passes it: its name, none for a scope Rust doesn't pass.
fn receiver_name(r: &Type) -> Option<String> {
    let n = r.simple_name()?;
    let n = last_segment(&n).to_string();
    (!IMPLICIT_SCOPES.contains(&n.as_str())).then_some(n)
}

use crate::pos::Loc;
