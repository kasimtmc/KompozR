//! KompozR's macros: what Compose's compiler plugin does for `@Composable` functions.
//!
//! `#[kompozable]` on a function:
//! - gives each call its identity (the call site, `#[track_caller]`) and, for a function returning nothing, a
//!   restartable scope: it runs again on its own when a state it read changes, and is skipped when its parent runs
//!   with arguments equal to the last ones (as Compose's strong skipping compares them: by `==`, an `Rc` or `Arc`
//!   without one by instance, a closure by its identity as a memoized closure; with an argument that can't be
//!   compared it is restartable but never skipped). `#[kompozable(inline)]` (and a function returning a value)
//!   runs in its caller's scope, as Compose's inline composables (`Column`, `Row`) do;
//! - lets its parameters have defaults, `#[default(expr)]`, and be named at the call (`Text("x", style = s)`);
//! - rewrites its body: calls into the callees' builders, closures passed to calls into ones capturing clones of
//!   the locals they use, memoized by them (see `transform`). `#[kompozable(plain(name, …))]` leaves the calls of
//!   those names as written (methods of other types named as a `#[named]` one of the API index);
//! - (stage 18) takes Kotlin's lambda forms where a parameter takes a lambda (`content = { … }`, `on_click = count
//!   += 1`, `remember(mutable_state_of(0))`, `{ cups = it }`) and state variables (`let mut count =
//!   remember(mutable_state_of(0))`: `count` its value, `count += 1` a write, `state!(count)` the state; see
//!   `transform`).
//!
//! `#[named]` gives the same named and defaulted parameters to a plain function or to the methods of an impl block;
//! `#[named(trait Name)]` on an impl puts its methods into a trait implemented for the type, so a crate can add
//! them to a type of another (Compose's extension functions: foundation's `Modifier.padding`). A function keeps its
//! name for a plain call with the parameters it has without a default, callable anywhere (`TextStyle()`,
//! `RoundedCornerShape(8.dp())`); its builder is reached through a type of its name: a hidden `struct Name {}`, or
//! with `#[named(type)]` the type of that name it makes (`TextStyle`: an associated function of it), with
//! `#[named(dyn)]` the object of the trait of that name, for a function named as the trait it makes objects of
//! (Compose's `BottomAppBarState(…)` making a `BottomAppBarState`: `<dyn BottomAppBarState>::__kz_builder()`). A
//! `#[memoized]` parameter (of a function or a `#[named]` impl's method) is given to the body as a `Memoized`: the
//! value and its identity as a memoized closure (what `Layout` keeps its measure policy by, a composition local's
//! `provides_computed` its computation); a call of it goes through its builder, which gives that identity, whenever
//! its arguments fill the parameters (the API index marks such parameters). A `#[named]` method may take
//! `&'static self` (a `static`'s, as a composition local is).
//!
//! `kompozable_lambda!(|| …)` is a closure written as a `#[kompozable]` body (content given from plain code);
//! `kompozable_block!({ … })` an expression written as one, in place (in a method); `named_args!(…)` an expression
//! of plain code whose calls take named arguments (`named_args!(RoundedCornerShape(top_start = 4.dp()))`).
//!
//! `api_index` is the API index's format (shared with its writer, `cargo xtask kotlin-index`), `known` what the
//! macros read of it.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Ts;
use quote::{format_ident, quote};
use std::collections::HashSet;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit_mut::VisitMut;
use syn::*;

// (stage 16 SP: app_id!)
mod api_index;
mod app_icon;
mod app_id;
// (stage 20: app_updates!, the updater's configuration from the manifest)
mod app_updates;
mod builder;
mod known;
mod kotlin_properties;
// (stage 16 T1: #[preview], Compose's @Preview)
mod preview;
// (stage 13 WP-R: kompoz_resources!)
mod resources;
// (stage 13 WP1: #[derive(Saveable)])
mod route;
mod saveable;
// (stage 20: #[derive(Serializable)], kotlinx.serialization's @Serializable for kompoz-json)
mod serializable;
mod trailing;
mod transform;

use builder::{Param, Receiver, Spec, builder, fn_sugar, generics, take_params};
use known::Known;
use transform::{Transformer, is_pascal, pattern_names};

/// The runtime's path in the calling crate: through the umbrella crate (`::kompoz::runtime`) when it depends on
/// it, else `::kompoz_runtime` as it names it (both crates have `extern crate self as …`, for themselves).
fn runtime() -> Ts {
    use proc_macro_crate::{FoundCrate, crate_name};
    match crate_name("kompoz") {
        Ok(FoundCrate::Itself) => return quote!(::kompoz::runtime),
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            return quote!(::#i::runtime);
        }
        Err(_) => {}
    }
    match crate_name("kompoz-runtime") {
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            quote!(::#i)
        }
        Ok(FoundCrate::Itself) | Err(_) => quote!(::kompoz_runtime),
    }
}

/// `#[kompozable(…)]`'s options.
#[derive(Default)]
struct Options {
    inline: bool,
    /// The names whose calls the body leaves as written.
    plain: HashSet<String>,
    /// The `#[named(type)]` functions it calls that the API index doesn't list.
    types: Vec<known::TypeFn>,
}

impl syn::parse::Parse for Options {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let mut options = Options::default();
        for meta in Punctuated::<Meta, Token![,]>::parse_terminated(input)? {
            match &meta {
                Meta::Path(p) if p.is_ident("inline") => options.inline = true,
                Meta::List(l) if l.path.is_ident("plain") => {
                    let names = l.parse_args_with(Punctuated::<Ident, Token![,]>::parse_terminated)?;
                    options.plain.extend(names.iter().map(|n| n.to_string()));
                }
                Meta::List(l) if l.path.is_ident("types") => {
                    let types = l.parse_args_with(Punctuated::<known::TypeFn, Token![,]>::parse_terminated)?;
                    options.types.extend(types);
                }
                _ => {
                    return Err(Error::new(
                        meta.span(),
                        "kompoz: unknown option (`inline`; `plain(name, …)`: calls of those names left as written; `types(Name(rd), …)`: #[named(type)] functions the API index doesn't list, `r`/`d` a parameter without/with a default)",
                    ));
                }
            }
        }
        Ok(options)
    }
}

#[proc_macro_attribute]
pub fn kompozable(attr: TokenStream, item: TokenStream) -> TokenStream {
    let options = parse_macro_input!(attr as Options);
    let f = parse_macro_input!(item as ItemFn);
    expand_fn(f, Some(options), Host::Struct).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// Compose's `@Preview`: the function shown on its own with this configuration (kompoz-preview's docs say what it
/// takes and does). Repeatable. A parameter marked `#[preview_parameter(Provider, limit = n)]` (Compose's
/// `@PreviewParameter`) takes a provider's values, a preview each.
#[proc_macro_attribute]
pub fn preview(attr: TokenStream, item: TokenStream) -> TokenStream {
    preview::expand("preview", attr.into(), item.into()).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// Compose's `@PreviewLightDark`: a light and a dark preview.
#[proc_macro_attribute]
pub fn preview_light_dark(attr: TokenStream, item: TokenStream) -> TokenStream {
    preview::expand("preview_light_dark", attr.into(), item.into()).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// Compose's `@PreviewFontScale`: previews at font scales 85% to 200%.
#[proc_macro_attribute]
pub fn preview_font_scale(attr: TokenStream, item: TokenStream) -> TokenStream {
    preview::expand("preview_font_scale", attr.into(), item.into()).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// Compose's `@PreviewScreenSizes`: previews on a phone (both ways), a foldable, a tablet and a desktop.
#[proc_macro_attribute]
pub fn preview_screen_sizes(attr: TokenStream, item: TokenStream) -> TokenStream {
    preview::expand("preview_screen_sizes", attr.into(), item.into()).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// Compose's `@PreviewDynamicColors`: previews with the dynamic colors of four example wallpapers.
#[proc_macro_attribute]
pub fn preview_dynamic_colors(attr: TokenStream, item: TokenStream) -> TokenStream {
    preview::expand("preview_dynamic_colors", attr.into(), item.into()).unwrap_or_else(|e| e.to_compile_error()).into()
}

#[proc_macro_attribute]
pub fn named(attr: TokenStream, item: TokenStream) -> TokenStream {
    let option = if attr.is_empty() { None } else { Some(parse_macro_input!(attr as NamedOption)) };
    let out = match (parse_macro_input!(item as Item), option) {
        (Item::Fn(f), None) => expand_fn(f, None, Host::Struct),
        (Item::Fn(f), Some(NamedOption::Type)) => expand_fn(f, None, Host::OwnType),
        (Item::Fn(f), Some(NamedOption::Dyn)) => expand_fn(f, None, Host::TraitObject),
        (Item::Fn(f), Some(NamedOption::Trait(_))) => {
            Err(Error::new(f.sig.span(), "kompoz: #[named(trait …)] goes on an impl block"))
        }
        (Item::Impl(i), None) => expand_impl(i, None),
        (Item::Impl(i), Some(NamedOption::Trait(t))) => expand_impl(i, Some(t)),
        (Item::Impl(i), Some(NamedOption::Type)) => {
            Err(Error::new(i.self_ty.span(), "kompoz: #[named(type)] goes on a function"))
        }
        (Item::Impl(i), Some(NamedOption::Dyn)) => {
            Err(Error::new(i.self_ty.span(), "kompoz: #[named(dyn)] goes on a function"))
        }
        (other, _) => Err(Error::new(other.span(), "kompoz: #[named] goes on a function or an impl block")),
    };
    out.unwrap_or_else(|e| e.to_compile_error()).into()
}

/// `#[named(…)]`'s option.
enum NamedOption {
    /// `#[named(type)]` on a function: its builder is an associated function of the type of its name.
    Type,
    /// `#[named(dyn)]` on a function named as a trait (Compose's factory functions named as the interface they make:
    /// `BottomAppBarState(…)`, `TooltipState(…)`): its builder is an associated function of the trait's object,
    /// `<dyn Name>::__kz_builder()`, the type namespace being the trait's.
    Dyn,
    /// `#[named(trait Name)]` on an impl.
    Trait(ExtensionTrait),
}

impl syn::parse::Parse for NamedOption {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.peek(Token![type]) {
            input.parse::<Token![type]>()?;
            if !input.is_empty() {
                return Err(input.error("kompoz: #[named(type)] takes nothing else"));
            }
            return Ok(NamedOption::Type);
        }
        if input.peek(Token![dyn]) {
            input.parse::<Token![dyn]>()?;
            if !input.is_empty() {
                return Err(input.error("kompoz: #[named(dyn)] takes nothing else"));
            }
            return Ok(NamedOption::Dyn);
        }
        Ok(NamedOption::Trait(input.parse()?))
    }
}

/// `#[named(trait Name)]` (or `#[named(pub(crate) trait Name)]`): the impl's methods go into a trait of that name
/// (public unless told otherwise), implemented for the type — methods on a type of another crate (Compose's
/// extension functions: `Modifier.padding(…)` from foundation), callable with named arguments where the trait is
/// in scope.
struct ExtensionTrait {
    vis: Visibility,
    name: Ident,
}

impl syn::parse::Parse for ExtensionTrait {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let vis: Visibility = input.parse()?;
        let vis = if matches!(vis, Visibility::Inherited) { parse_quote!(pub) } else { vis };
        input.parse::<Token![trait]>()?;
        let name: Ident = input.parse()?;
        if !input.is_empty() {
            return Err(input.error("kompoz: #[named(trait Name)] takes a trait's name and nothing else"));
        }
        Ok(ExtensionTrait { vis, name })
    }
}

/// What the calls in an expression may call: the API index's items, those `types` names, and those defined in it.
fn known_in_expr(e: &Expr, types: &[known::TypeFn]) -> Result<Known> {
    let mut known = Known::for_crate()?;
    known.add_types(types);
    known.add_items_in_expr(e);
    Ok(known)
}

/// `named_args!`'s, `kompozable_block!`'s and `kompozable_lambda!`'s input: an expression, after `types(Name(rd), …),` naming the
/// `#[named(type)]` functions it calls that the API index doesn't list (what the Kotlin syntax writes for its classes).
struct TypedExpr {
    types: Vec<known::TypeFn>,
    expr: Expr,
}

impl syn::parse::Parse for TypedExpr {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let mut types = Vec::new();
        if input.peek(Ident) && input.peek2(token::Paren) {
            let fork = input.fork();
            let name: Ident = fork.parse()?;
            if name == "types" && known::parse_types(&fork).is_ok() && fork.peek(Token![,]) {
                input.parse::<Ident>()?;
                types = known::parse_types(input)?;
                input.parse::<Token![,]>()?;
            }
        }
        Ok(TypedExpr { types, expr: input.parse()? })
    }
}

/// `#[derive(KotlinProperties)]`: getters (and, `#[kotlin(set)]`, setters) of a struct's public fields, for the
/// Kotlin syntax's property reads and writes (see `kotlin_properties`).
#[proc_macro_derive(KotlinProperties, attributes(kotlin))]
pub fn kotlin_properties(item: TokenStream) -> TokenStream {
    kotlin_properties::derive(parse_macro_input!(item as DeriveInput)).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// `#[derive(Saveable)]`: a struct or enum written out as a `SavedValue` and read back (Kotlin's `@Serializable` for
/// savedstate's serialization; see `saveable`).
#[proc_macro_derive(Saveable, attributes(saveable))]
pub fn saveable(item: TokenStream) -> TokenStream {
    saveable::derive(parse_macro_input!(item as DeriveInput), runtime()).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// `#[derive(Serializable)]`: kotlinx.serialization's `@Serializable` for kompoz-json's typed JSON (`Json.encodeToString
/// (value)`, `Json.decodeFromString<T>(text)`; see `serializable`). Re-exported by kompoz-json.
#[proc_macro_derive(
    Serializable,
    attributes(
        serial_name,
        serial_names,
        json_names,
        transient,
        default_value,
        encode_default,
        json_class_discriminator,
        json_ignore_unknown_keys,
        default_deserializer,
        sealed,
        kotlin_floats
    )
)]
pub fn derive_serializable(item: TokenStream) -> TokenStream {
    serializable::derive(parse_macro_input!(item as DeriveInput)).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// (stage 20 K1) What the Kotlin syntax's `@Serializable` data class derives for kompoz-json where the umbrella crate
/// is built without it (its `__KotlinSerializable`, kompoz-json's `Serializable` with the `json` feature): nothing,
/// the attributes of [`Serializable`](derive_serializable) taken.
#[doc(hidden)]
#[proc_macro_derive(
    NoSerializable,
    attributes(
        serial_name,
        serial_names,
        json_names,
        transient,
        default_value,
        encode_default,
        json_class_discriminator,
        json_ignore_unknown_keys,
        default_deserializer,
        sealed,
        kotlin_floats
    )
)]
pub fn no_serializable(_item: TokenStream) -> TokenStream {
    TokenStream::new()
}

/// (stage 20 K1) What the Kotlin syntax's `@Serializable` class derives for a typed route where the umbrella crate is
/// built without navigation (its `__KotlinRoute` and `__KotlinRouteValue`, [`Route`](derive_route) and
/// [`RouteValue`](derive_route_value) with the `navigation` feature): nothing, the attribute `route` taken.
#[doc(hidden)]
#[proc_macro_derive(NoRoute, attributes(route))]
pub fn no_route(_item: TokenStream) -> TokenStream {
    TokenStream::new()
}

/// `#[derive(Route)]`: a typed navigation route (Compose's `@Serializable` route class or object; see `route`).
#[proc_macro_derive(Route, attributes(route))]
pub fn derive_route(item: TokenStream) -> TokenStream {
    route::derive_route(parse_macro_input!(item as DeriveInput)).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// `#[derive(RouteValue)]`: a type a typed route's field can have (an enum's entries by name; see `route`).
#[proc_macro_derive(RouteValue)]
pub fn derive_route_value(item: TokenStream) -> TokenStream {
    route::derive_route_value(parse_macro_input!(item as DeriveInput)).unwrap_or_else(|e| e.to_compile_error()).into()
}

/// A closure written as a `#[kompozable]` body: `set_content(kompozable_lambda!(move || App()))`.
#[proc_macro]
pub fn kompozable_lambda(item: TokenStream) -> TokenStream {
    let TypedExpr { types, expr: mut e } = parse_macro_input!(item as TypedExpr);
    let known = match known_in_expr(&e, &types) {
        Ok(k) => k,
        Err(err) => return err.to_compile_error().into(),
    };
    let mut t = Transformer::lambda(runtime(), known);
    t.transform_lambda(&mut e);
    quote!(#e).into()
}

/// An expression written as a `#[kompozable]` body, in place: composables called from a method of a type (that
/// isn't itself `#[kompozable]`), as `kompozable_block!({ LaunchedEffect(key, effect) })`.
#[proc_macro]
pub fn kompozable_block(item: TokenStream) -> TokenStream {
    let TypedExpr { types, expr: mut e } = parse_macro_input!(item as TypedExpr);
    let known = match known_in_expr(&e, &types) {
        Ok(k) => k,
        Err(err) => return err.to_compile_error().into(),
    };
    let mut t = Transformer::lambda(runtime(), known);
    t.visit_expr_mut(&mut e);
    quote!(#e).into()
}

/// An expression of plain code whose calls take named arguments (or more positional ones than the parameters
/// without a default): those calls go through their builders, nothing else is touched
/// (`named_args!(TextStyle(font_size = 14.sp()))`, `named_args!(color.copy(0.5))`).
#[proc_macro]
pub fn named_args(item: TokenStream) -> TokenStream {
    let TypedExpr { types, expr: mut e } = parse_macro_input!(item as TypedExpr);
    let known = match known_in_expr(&e, &types) {
        Ok(k) => k,
        Err(err) => return err.to_compile_error().into(),
    };
    let mut t = Transformer::plain(runtime(), known);
    t.visit_expr_mut(&mut e);
    quote!(#e).into()
}

/// The names of a signature's parameters (what its body sees).
fn param_names(sig: &Signature) -> Vec<String> {
    let mut names = Vec::new();
    for arg in &sig.inputs {
        match arg {
            FnArg::Typed(pt) => pattern_names(&pt.pat, &mut names),
            FnArg::Receiver(_) => names.push("self".into()),
        }
    }
    names
}

/// What a restartable composable keeps of a parameter: its value as given, an `impl Into<T>`'s `T`, an
/// `impl Fn`'s closure in an `Rc` (with its identity as a memoized closure).
enum Kept {
    Plain(Type),
    Into(Type),
    Closure(Type, ParenthesizedGenericArguments),
}

fn kept(p: &Param) -> Result<Kept> {
    let Some(bounds) = p.bounds() else { return Ok(Kept::Plain(p.ty.clone())) };
    if let Some(args) = fn_sugar(p) {
        let is_fn = bounds
            .iter()
            .any(|b| matches!(b, TypeParamBound::Trait(t) if t.path.segments.last().unwrap().ident == "Fn"));
        if !is_fn {
            return Err(Error::new(
                p.ty.span(),
                "kompoz: a restartable composable runs its closures again: take `impl Fn…` (or make it #[kompozable(inline)])",
            ));
        }
        let (inputs, output) = (&args.inputs, &args.output);
        return Ok(Kept::Closure(parse_quote!(::std::rc::Rc<dyn Fn(#inputs) #output>), args.clone()));
    }
    for b in bounds {
        if let TypeParamBound::Trait(t) = b {
            let seg = t.path.segments.last().unwrap();
            if seg.ident == "Into"
                && let PathArguments::AngleBracketed(a) = &seg.arguments
                && let Some(GenericArgument::Type(ty)) = a.args.first()
            {
                return Ok(Kept::Into(ty.clone()));
            }
        }
    }
    Err(Error::new(
        p.ty.span(),
        "kompoz: a restartable composable keeps its arguments: take a type, `impl Into<T>` or `impl Fn…` (or make it #[kompozable(inline)])",
    ))
}

/// How a kept argument of type `t` compares, `(&&&EqProbe::<t>::new()).__kz_eq()`.
fn eq_probe(rt: &Ts, t: &Type) -> Ts {
    quote!({
        #[allow(unused_imports)]
        use #rt::__private::{EqViaPartialEq as _, EqViaInstance as _, EqFallback as _};
        (&&&#rt::__private::EqProbe::<#t>::new()).__kz_eq()
    })
}

/// The body of a restartable composable: its arguments kept (as `kept` says), the body run in a scope of its own.
/// A closure is kept with its identity (`__kz_ids`), its parameter's name bound to a closure calling it and
/// `__kz_id_<name>` to the identity (what the body's memoized closures key a capture of it by).
fn restartable_body(rt: &Ts, params: &[Param], body: &Block) -> Result<Ts> {
    let mut converts = Vec::new();
    let mut types: Vec<Ts> = Vec::new();
    let mut eqs = Vec::new();
    let mut somes = Vec::new();
    let mut patterns = Vec::new();
    let mut rebinds = Vec::new();
    for (k, p) in params.iter().enumerate() {
        let (m, i) = (&p.mutability, &p.ident);
        let index = Index::from(k);
        match kept(p)? {
            Kept::Plain(t) => {
                let eq = eq_probe(rt, &t);
                eqs.push(quote!(#rt::__private::eq_by(#eq, &a.#index, &b.#index)));
                somes.push(quote!(#eq.is_some()));
                types.push(quote!(#t));
                patterns.push(quote!(#m #i));
            }
            Kept::Into(t) => {
                converts.push(quote!(let #i: #t = ::core::convert::Into::into(#i);));
                let eq = eq_probe(rt, &t);
                eqs.push(quote!(#rt::__private::eq_by(#eq, &a.#index, &b.#index)));
                somes.push(quote!(#eq.is_some()));
                types.push(quote!(#t));
                patterns.push(quote!(#m #i));
            }
            Kept::Closure(t, args) => {
                converts
                    .push(quote!(let #i: (#t, ::core::option::Option<u64>) = (::std::rc::Rc::new(#i), __kz_ids[#k]);));
                eqs.push(quote!(#rt::__private::same_id(a.#index.1, b.#index.1)));
                types.push(quote!((#t, ::core::option::Option<u64>)));
                let id = format_ident!("__kz_id_{}", i);
                patterns.push(quote!((#i, #id)));
                let names: Vec<Ident> = (0..args.inputs.len()).map(|k| format_ident!("__kz_a{k}")).collect();
                let tys = args.inputs.iter().map(|a| &a.ty);
                let out = &args.output;
                let rc = format_ident!("__kz_rc_{}", i.to_string().trim_start_matches("r#"));
                rebinds.push(quote! {
                    // (one `Rc` while its identity stays the same: Compose's memoized lambda is the same instance, so a
                    // `rememberUpdatedState` of it, or a node keeping it, sees no change when its caller runs again)
                    let #i = #rt::__private::Memoized::new(#i, #id).remember(|__kz_f| __kz_f);
                    #[allow(unused_variables)]
                    let #rc = ::core::clone::Clone::clone(&#i);
                    #[allow(unused_mut, unused_variables)]
                    let #m #i = {
                        let __kz_f = #i;
                        move |#(#names: #tys),*| #out { __kz_f(#(#names),*) }
                    };
                });
            }
        }
    }
    let idents = params.iter().map(|p| &p.ident);
    let stmts = &body.stmts;
    Ok(quote! {
        #(#converts)*
        let __kz_args: (#(#types,)*) = (#(#idents,)*);
        let __kz_equals: ::core::option::Option<fn(&(#(#types,)*), &(#(#types,)*)) -> bool> =
            if true #(&& #somes)* {
                ::core::option::Option::Some(|a: &(#(#types,)*), b: &(#(#types,)*)| true #(&& #eqs)*)
            } else {
                ::core::option::Option::None
            };
        #rt::__private::restartable(__kz_args, __kz_equals, move |__kz_args: &(#(#types,)*)| {
            #[allow(unused_variables, unused_mut)]
            let (#(#patterns,)*) = ::core::clone::Clone::clone(__kz_args);
            #(#rebinds)*
            #(#stmts)*
        });
    })
}

/// What hands out a plain function's builder: what its name is in the type namespace.
#[derive(Clone, Copy, PartialEq)]
enum Host {
    /// A hidden `struct Name {}` of its own (`#[named]`, and a `#[kompozable]` function that isn't a PascalCase
    /// composable).
    Struct,
    /// The type of that name it makes (`#[named(type)]`: `TextStyle`).
    OwnType,
    /// The object of the trait of that name (`#[named(dyn)]`: `dyn BottomAppBarState`).
    TraitObject,
}

/// `#[kompozable]` (`composable` holds its options) or `#[named]` (`None`; `host`: what its name is as a type) on a
/// function.
fn expand_fn(mut f: ItemFn, composable: Option<Options>, host: Host) -> Result<Ts> {
    let rt = runtime();
    let mut params = take_params(&mut f.sig)?;
    // ((stage 20) where a call's trailing closure goes: the last parameter taking one, else the last)
    let trailing = trailing::last_lambda(&f.sig, None);
    let output = f.sig.output.clone();
    let is_async = f.sig.asyncness.is_some();
    let returns_unit = matches!(output, ReturnType::Default);
    let restartable = composable.as_ref().is_some_and(|o| !o.inline) && returns_unit;
    if restartable && let Some(span) = params.iter().find_map(|p| p.memoized) {
        return Err(Error::new(
            span,
            "kompoz: #[memoized] is for a parameter of an inline composable or a #[named] function (a restartable composable keeps its closures by their identities already)",
        ));
    }
    // The parameters keeping the identity of a memoized closure given to them.
    let wants_id: Vec<bool> =
        params.iter().map(|p| p.memoized.is_some() || (restartable && fn_sugar(p).is_some())).collect();
    let pass_ids = wants_id.contains(&true);
    let n = params.len();
    if let Some(options) = &composable {
        let mut known = Known::for_crate()?;
        known.add_types(&options.types);
        known.add_items_in_block(&f.block);
        let kept_closures: HashSet<String> = if restartable {
            params.iter().filter(|p| fn_sugar(p).is_some()).map(|p| p.ident.to_string()).collect()
        } else {
            HashSet::new()
        };
        // (`Rc::new(on_click)` of a kept closure is the one `Rc` it is kept as, `__kz_rc_on_click`: see `Transformer`)
        let mut names = param_names(&f.sig);
        names.extend(kept_closures.iter().map(|k| format!("__kz_rc_{}", k.trim_start_matches("r#"))));
        let mut t = Transformer::new(rt.clone(), names, known, options.plain.clone(), kept_closures)
            .with_parameter_types(&f.sig);
        t.visit_block_mut(&mut f.block);
    }

    let vis = f.vis.clone();
    let name = f.sig.ident.clone();
    let prefix = format_ident!("__kz_{}_", name);
    let marker = format_ident!("__kz_{}_Marker", name);
    let new_fn = format_ident!("__kz_{}_new", name);
    let imp = format_ident!("__kz_impl_{}", name);

    // The function itself, under another name, its body wrapped as a composable's.
    // The docs go on what callers see; the function itself is hidden.
    let docs: Vec<Attribute> = f.attrs.iter().filter(|a| a.path().is_ident("doc")).cloned().collect();
    // (stage 20) `#[deprecated]` goes on what callers name — the composable's constant, the function, the builder
    // a call by name takes —, never on the hidden function: there it warned only the crate's own generated call,
    // and no user's (rustc warns at the use of a deprecated item, and a user never names the hidden one).
    let deprecated = deprecations(&f.attrs);
    let mut imp_fn = f.clone();
    imp_fn.sig.ident = imp.clone();
    imp_fn.attrs.retain(|a| !a.path().is_ident("doc") && !a.path().is_ident("deprecated"));
    if pass_ids {
        imp_fn.sig.inputs.push(parse_quote!(__kz_ids: [::core::option::Option<u64>; #n]));
    }
    // `#[memoized]` parameters, as the body gets them.
    let memoized = params.iter().enumerate().filter(|(_, p)| p.memoized.is_some()).map(|(k, p)| {
        let i = &p.ident;
        quote!(let #i = #rt::__private::memoized(#i, __kz_ids[#k]);)
    });
    let memoized: Vec<Ts> = memoized.collect();
    match &composable {
        Some(_) if restartable => {
            for (arg, p) in imp_fn.sig.inputs.iter_mut().zip(&params) {
                // Closures it keeps are kept for good.
                if fn_sugar(p).is_some()
                    && let FnArg::Typed(pt) = arg
                    && let Type::ImplTrait(it) = &mut *pt.ty
                    && !it.bounds.iter().any(|b| matches!(b, TypeParamBound::Lifetime(l) if l.ident == "static"))
                {
                    it.bounds.push(parse_quote!('static));
                }
            }
            for p in params.iter_mut() {
                if let Type::ImplTrait(it) = &mut p.ty
                    && fn_sugar_of(it)
                    && !it.bounds.iter().any(|b| matches!(b, TypeParamBound::Lifetime(l) if l.ident == "static"))
                {
                    it.bounds.push(parse_quote!('static));
                }
            }
            let body = restartable_body(&rt, &params, &f.block)?;
            imp_fn.block = parse_quote!({ #body });
        }
        Some(_) => {
            let block = &f.block;
            imp_fn.block = parse_quote!({ #rt::__private::group(|| { #(#memoized)* #block }) });
        }
        None if !memoized.is_empty() => {
            let block = &f.block;
            imp_fn.block = parse_quote!({ #(#memoized)* #block });
        }
        None => {}
    }

    let original: Vec<(Ident, Type, bool)> =
        params.iter().map(|p| (p.ident.clone(), p.ty.clone(), p.default.is_some())).collect();
    let gens = generics(&rt, &f.sig.generics, None, &mut params)?;
    let args: Vec<Ident> = (0..params.len()).map(|i| format_ident!("__a{i}")).collect();
    let ids = pass_ids.then(|| quote!(__kz_ids));
    let built = builder(Spec {
        rt: &rt,
        params: &params,
        generics: &gens,
        where_clause: f.sig.generics.where_clause.as_ref(),
        output: &output,
        call: quote!(#imp(#(#args,)* #ids)),
        recv: None,
        prefix: &prefix,
        vis: &vis,
        wants_id: &wants_id,
        trailing,
        // (a composable's marker names its builder's type in an associated type: no generics free there)
        free_ok: !(composable.is_some() && is_pascal(&name.to_string())),
        asyncness: is_async,
    })?;
    let (items, new_type, new_generics) = (built.items, built.new_type, built.new_generics);

    // A PascalCase composable is a constant of a marker type, which `Probe` turns into the builder; any other
    // function stays a function taking the parameters without a default, and a type of its name (a hidden struct,
    // or with `#[named(type)]` the one it makes) hands out the builder. A composable taking nothing it must be
    // given (and no generics) is content a composition can be given.
    let content = (composable.is_some()
        && returns_unit
        && f.sig.generics.params.is_empty()
        && params.iter().all(|p| p.default.is_some()))
    .then(|| {
        quote! {
            impl #rt::Content for #marker {
                fn compose(&self) {
                    #new_fn().__call()
                }
            }
        }
    });
    let pascal = is_pascal(&name.to_string());
    let entry = if composable.is_some() && pascal {
        quote! {
            #[doc(hidden)]
            #[allow(non_camel_case_types)]
            #[derive(Clone, Copy)]
            #vis struct #marker;
            #(#docs)*
            #(#deprecated)*
            #[allow(non_upper_case_globals)]
            #vis const #name: #marker = #marker;
            impl #rt::__private::Kompozable for #marker {
                type Builder = #new_type;
                fn __kz_new(self) -> Self::Builder { #new_fn() }
            }
            #content
        }
    } else {
        let req = original.iter().filter(|o| !o.2).map(|(i, t, _)| quote!(#i: #t));
        // (a default reading earlier parameters — Kotlin's `b: Int = a * 2` —, and the defaults it reads, made before
        // the call by the parameters' names, each lending it the earlier ones; the others in place)
        let hoisted = builder::hoisted_defaults(&params);
        let hoists = params.iter().enumerate().filter(|(k, _)| hoisted[*k]).map(|(k, p)| {
            let (i, d) = (&p.ident, p.default.as_ref().expect("a default"));
            let lets = builder::earlier_lets(&params, k, |e| {
                let n = &params[e].ident;
                quote!(#n)
            });
            quote!(let #i = { #lets #d };)
        });
        let hoists: Vec<Ts> = hoists.collect();
        let all = params.iter().enumerate().map(|(k, p)| match &p.default {
            Some(d) if !hoisted[k] => quote!(#d),
            _ => {
                let i = &p.ident;
                quote!(#i)
            }
        });
        let no_ids = pass_ids.then(|| quote!([::core::option::Option::None; #n]));
        let (gi, _, wc) = f.sig.generics.split_for_impl();
        let attrs = &docs;
        // (a generic type — `NavEntry<T>` made by `fn NavEntry<T>(…) -> NavEntry<T>` — or trait hands it out from one
        // of its instances, `NavEntry<()>`: `NavEntry::__kz_builder()` finds it, the builder's generics its own)
        let instance = |of_dyn: bool| {
            let type_args = type_args_in_output(&f.sig, of_dyn);
            let units = (0..type_args).map(|_| quote!(()));
            if type_args == 0 { quote!(#name) } else { quote!(#name<#(#units),*>) }
        };
        let ty = if host == Host::TraitObject {
            // (an inherent impl of the trait's object, which the trait's crate may write: `<dyn Name>::__kz_builder()`
            // reaches it where `Name::…` would be the trait's own items; its name stays the trait's)
            let instance = instance(true);
            quote! {
                impl dyn #instance {
                    #[doc(hidden)]
                    #(#deprecated)*
                    #vis fn __kz_builder #new_generics () -> #new_type { #new_fn() }
                }
            }
        } else if host == Host::OwnType {
            let instance = instance(false);
            quote! {
                impl #instance {
                    #[doc(hidden)]
                    #(#deprecated)*
                    #vis fn __kz_builder #new_generics () -> #new_type { #new_fn() }
                }
            }
        } else {
            quote! {
                #[allow(non_camel_case_types)]
                #[doc(hidden)]
                #(#deprecated)*
                #vis struct #name {}
                #[allow(deprecated)]
                impl #name {
                    pub fn __kz_builder #new_generics () -> #new_type { #new_fn() }
                }
            }
        };
        // ((stage 16) an `async fn`'s: async too, awaiting it; not `#[track_caller]`, which Rust's async fns aren't)
        let (track, async_kw, await_kw) = if is_async {
            (quote!(), quote!(async), quote!(.await))
        } else {
            (quote!(#[track_caller]), quote!(), quote!())
        };
        quote! {
            #ty
            #(#attrs)*
            #(#deprecated)*
            #track
            #[allow(non_snake_case, clippy::too_many_arguments)]
            #vis #async_kw fn #name #gi(#(#req),*) #output #wc { #(#hoists)* #imp(#(#all,)* #no_ids) #await_kw }
        }
    };
    let imp_track = if is_async { quote!() } else { quote!(#[track_caller]) };
    Ok(quote! {
        #[doc(hidden)]
        #[allow(non_snake_case, clippy::too_many_arguments)]
        #imp_track
        #imp_fn

        #entry

        #items
    })
}

/// How many type arguments a `#[named(dyn)]` function's trait takes, as its output names it (`Rc<dyn Source<T>>`:
/// one): what its callers write `<dyn Source<_>>::__kz_builder()` with.
pub(crate) fn trait_object_args(sig: &Signature) -> usize {
    type_args_in_output(sig, true)
}

/// How many type arguments the type of a function's name (with `of_dyn` its trait's object) has in its output.
fn type_args_in_output(sig: &Signature, of_dyn: bool) -> usize {
    match &sig.output {
        ReturnType::Type(_, t) => named_in(t, &sig.ident, of_dyn).map(|s| match &s.arguments {
            PathArguments::AngleBracketed(a) => a.args.iter().filter(|g| matches!(g, GenericArgument::Type(_))).count(),
            _ => 0,
        }),
        ReturnType::Default => None,
    }
    .unwrap_or(0)
}

/// The path segment naming `name` in a function's output: the type itself (`NavEntry<T>`), or with `of_dyn` the
/// trait of a trait object in it (`Rc<dyn SceneStrategy<T>>`, `Box<dyn Name>`, `&dyn Name`).
fn named_in<'t>(t: &'t Type, name: &Ident, of_dyn: bool) -> Option<&'t PathSegment> {
    match t {
        Type::Path(p) if !of_dyn => p.path.segments.last().filter(|s| s.ident == *name),
        Type::Path(p) => p.path.segments.iter().find_map(|s| match &s.arguments {
            PathArguments::AngleBracketed(a) => a.args.iter().find_map(|g| match g {
                GenericArgument::Type(t) => named_in(t, name, true),
                _ => None,
            }),
            _ => None,
        }),
        Type::TraitObject(o) if of_dyn => o.bounds.iter().find_map(|b| match b {
            TypeParamBound::Trait(t) => t.path.segments.last().filter(|s| s.ident == *name),
            _ => None,
        }),
        Type::Reference(r) => named_in(&r.elem, name, of_dyn),
        Type::Paren(p) => named_in(&p.elem, name, of_dyn),
        Type::Group(g) => named_in(&g.elem, name, of_dyn),
        _ => None,
    }
}

fn fn_sugar_of(it: &TypeImplTrait) -> bool {
    it.bounds.iter().any(|b| {
        matches!(b, TypeParamBound::Trait(t) if ["Fn", "FnMut", "FnOnce"].iter().any(|n| t.path.segments.last().unwrap().ident == n))
    })
}

/// `#[named]` on an impl block: each method with a defaulted parameter gets a builder (`__kz_name`) and keeps its
/// name for the parameters without a default. With `#[named(trait Name)]` the methods (and the builders' entry
/// points) go into a trait instead, implemented for the type: an extension of a type defined elsewhere.
fn expand_impl(mut imp: ItemImpl, ext: Option<ExtensionTrait>) -> Result<Ts> {
    let rt = runtime();
    let self_ty = (*imp.self_ty).clone();
    let ty_name = match &self_ty {
        Type::Path(p) => p.path.segments.last().unwrap().ident.clone(),
        // ((stage 18) a trait object, `dyn StyleScope + '_`: the Kotlin syntax's extension of a lent style scope —
        // its trait's name)
        Type::TraitObject(o) => match o.bounds.iter().find_map(|b| match b {
            TypeParamBound::Trait(t) => t.path.segments.last().map(|s| s.ident.clone()),
            _ => None,
        }) {
            Some(i) => i,
            None => return Err(Error::new(self_ty.span(), "kompoz: #[named] impl: a plain type")),
        },
        _ => return Err(Error::new(self_ty.span(), "kompoz: #[named] impl: a plain type")),
    };
    if let Some((path, _)) = &imp.trait_ {
        return Err(Error::new(path.span(), "kompoz: #[named] goes on an inherent impl (`impl Type { … }`)"));
    }
    // The builders' items are named by the trait as well: two crates may extend a type with methods of one name.
    let item_prefix = match &ext {
        Some(e) => format!("{}_{}", e.name, ty_name),
        None => ty_name.to_string(),
    };
    let (impl_gi, impl_tg, impl_wc) = imp.generics.split_for_impl();
    let impl_gi = quote!(#impl_gi);
    let impl_tg = quote!(#impl_tg);
    let impl_wc = quote!(#impl_wc);
    let mut kz_fns = Vec::new();
    let mut modules = Vec::new();
    let mut items = Vec::new();
    // The trait's declarations (with `#[named(trait …)]`).
    let mut decls: Vec<Ts> = Vec::new();
    for item in std::mem::take(&mut imp.items) {
        let ImplItem::Fn(mut m) = item else {
            if ext.is_some() {
                return Err(Error::new(item.span(), "kompoz: a #[named(trait …)] impl holds methods only"));
            }
            items.push(item);
            continue;
        };
        // (stage 20) The method's `#[cfg(…)]`s, on everything made for it (its builder, its entry point, a trait's
        // declarations): a method of an optional dependency's types (media's `open_file(PlatformFile)` with FileKit)
        let cfgs: Vec<Attribute> = m.attrs.iter().filter(|a| a.path().is_ident("cfg")).cloned().collect();
        let mut params = take_params(&mut m.sig)?;
        let trailing = trailing::last_lambda(&m.sig, Some(&imp.generics));
        // The parameters keeping the identity of a memoized closure given to them (its calls go through the builder,
        // which gives them that identity, even without a defaulted parameter).
        let wants_id: Vec<bool> = params.iter().map(|p| p.memoized.is_some()).collect();
        let pass_ids = wants_id.contains(&true);
        let n = params.len();
        // (an associated function without `self` is never a by-name method call's: it stays plain whatever the index
        // has of its name — WP1b: fab_segmented, `MenuDefaults::container_color()` beside a `container_color` method)
        let has_receiver = matches!(m.sig.inputs.first(), Some(FnArg::Receiver(_)));
        if params.iter().all(|p| p.default.is_none())
            && !pass_ids
            && (!has_receiver || !known::indexed_method(&m.sig.ident.to_string())?)
        {
            if ext.is_some() {
                m.vis = Visibility::Inherited;
                let docs = m.attrs.iter().filter(|a| a.path().is_ident("doc"));
                // (its `#[allow(…)]`s too: `async_fn_in_trait` of a suspending extension function)
                let allows = m.attrs.iter().filter(|a| a.path().is_ident("allow"));
                // (a trait's method is deprecated where it is declared: on the impl's it would be useless)
                let deprecated = deprecations(&m.attrs);
                let sig = declaration(&m.sig);
                decls.push(quote!(#(#cfgs)* #(#docs)* #(#allows)* #(#deprecated)* #sig;));
                m.attrs.retain(|a| !a.path().is_ident("deprecated"));
            }
            items.push(ImplItem::Fn(m));
            continue;
        }
        let recv = match m.sig.inputs.first() {
            Some(FnArg::Receiver(r)) => match &r.kind {
                ReceiverKind::Value => Receiver::Value(self_ty.clone()),
                ReceiverKind::Reference(_, None, mutability) => Receiver::Ref(self_ty.clone(), mutability.is_some()),
                ReceiverKind::Reference(_, Some(l), None) if l.ident == "static" => Receiver::Static(self_ty.clone()),
                _ => {
                    return Err(Error::new(
                        r.span(),
                        "kompoz: #[named] methods take `self`, `&self`, `&mut self` or `&'static self`",
                    ));
                }
            },
            _ => return Err(Error::new(m.sig.span(), "kompoz: #[named] in an impl is for methods (with `self`)")),
        };
        let name = m.sig.ident.clone();
        let imp_name = format_ident!("__kz_impl_{}", name);
        let kz_name = format_ident!("__kz_{}", name);
        let prefix = format_ident!("__kz_{}_{}_", item_prefix, name);
        let new_fn = format_ident!("__kz_{}_{}_new", item_prefix, name);
        let output = m.sig.output.clone();
        // A trait's methods have no visibility of their own: its builders are as visible as it is.
        let vis = match &ext {
            Some(e) => e.vis.clone(),
            None => m.vis.clone(),
        };
        let original: Vec<(Ident, Type, bool)> =
            params.iter().map(|p| (p.ident.clone(), p.ty.clone(), p.default.is_some())).collect();
        let mut gens = generics(&rt, &m.sig.generics, Some(&imp.generics), &mut params)?;
        let mut wc: WhereClause = imp.generics.where_clause.clone().unwrap_or_else(|| parse_quote!(where));
        if let Some(w) = &m.sig.generics.where_clause {
            wc.predicates.extend(w.predicates.iter().cloned());
        }
        let args: Vec<Ident> = (0..params.len()).map(|i| format_ident!("__a{i}")).collect();
        let ids = pass_ids.then(|| quote!(__kz_ids));
        // (stage 13 WP3) The method's own type parameters passed on by name: one no parameter fixes — navigation's
        // `kompozable_of::<T>(…)`, Kotlin's `composable<T> { … }` — isn't inferred.
        let method_types: Vec<&Ident> = m
            .sig
            .generics
            .params
            .iter()
            .filter_map(|g| match g {
                GenericParam::Type(t) => Some(&t.ident),
                _ => None,
            })
            .collect();
        let turbofish = (!method_types.is_empty()).then(|| quote!(::<#(#method_types),*>));
        // (through the trait by name: another trait in scope may have a method of the same name)
        let call = match &ext {
            Some(e) => {
                let t = &e.name;
                quote!(<#self_ty as #t #impl_tg>::#imp_name #turbofish(__self, #(#args,)* #ids))
            }
            None => quote!(__self.#imp_name #turbofish(#(#args,)* #ids)),
        };
        let built = builder(Spec {
            rt: &rt,
            params: &params,
            generics: &gens,
            where_clause: Some(&wc),
            output: &output,
            call,
            recv: Some(&recv),
            prefix: &prefix,
            vis: &vis,
            wants_id: &wants_id,
            trailing,
            free_ok: true,
            asyncness: m.sig.asyncness.is_some(),
        })?;
        gens.clear();
        let (b, new_type, new_generics) = (built.items, built.new_type, built.new_generics);
        modules.push(with_cfgs(b, &cfgs)?);
        let receiver = &m.sig.inputs[0];
        // (stage 20) `#[deprecated]` on what callers name: the plain method and the builder a call by name takes
        // (a trait's: on its declarations), never on the hidden method, which only the crate's own code calls
        let deprecated = deprecations(&m.attrs);
        let decl_sig = declaration(&m.sig);
        let decl_receiver = &decl_sig.inputs[0];
        if ext.is_some() {
            decls.push(quote! {
                #(#cfgs)*
                #[doc(hidden)]
                #(#deprecated)*
                fn #kz_name #new_generics (#decl_receiver) -> #new_type;
            });
            items.push(parse_quote! {
                #(#cfgs)*
                fn #kz_name #new_generics (#receiver) -> #new_type { #new_fn(self) }
            });
        } else {
            kz_fns.push(quote! {
                #(#cfgs)*
                #[doc(hidden)]
                #(#deprecated)*
                pub fn #kz_name #new_generics (#receiver) -> #new_type { #new_fn(self) }
            });
        }

        // The plain method: the parameters without a default, in order.
        let req: Vec<Ts> = original.iter().filter(|o| !o.2).map(|(i, t, _)| quote!(#i: #t)).collect();
        let defaults = params.iter().enumerate().filter_map(|(k, p)| {
            let i = &p.ident;
            p.default.as_ref().map(|d| {
                let mut d = d.clone();
                builder::SelfToRecv.visit_expr_mut(&mut d);
                // (one reading earlier parameters lent them by their names)
                if builder::earlier_in_default(&params, k).is_empty() {
                    quote!(let #i = #d;)
                } else {
                    let lets = builder::earlier_lets(&params, k, |e| {
                        let n = &params[e].ident;
                        quote!(#n)
                    });
                    quote!(let #i = { #lets #d };)
                }
            })
        });
        let all = params.iter().map(|p| &p.ident);
        let (mgi, _, mwc) = m.sig.generics.split_for_impl();
        let mut attrs = m.attrs.clone();
        if ext.is_some() {
            attrs.retain(|a| !a.path().is_ident("deprecated"));
        }
        let method_vis = if ext.is_some() { quote!() } else { quote!(#vis) };
        // (a plain call gives its closures no identity)
        let no_ids = pass_ids.then(|| quote!([::core::option::Option::None; #n]));
        let inner_call = match &ext {
            Some(e) => {
                let t = &e.name;
                quote!(<Self as #t #impl_tg>::#imp_name #turbofish(__self, #(#all,)* #no_ids))
            }
            None => quote!(__self.#imp_name #turbofish(#(#all,)* #no_ids)),
        };
        items.push(parse_quote! {
            #(#attrs)*
            #[track_caller]
            #method_vis fn #name #mgi(#receiver, #(#req),*) #output #mwc {
                let __self = self;
                #(#defaults)*
                #inner_call
            }
        });
        // (WP5: a method's `#[allow(…)]`s go on the trait's declarations too: `clippy::too_many_arguments` of a
        // composable method of many parameters)
        let allows: Vec<Attribute> = attrs.iter().filter(|a| a.path().is_ident("allow")).cloned().collect();
        if ext.is_some() {
            let docs = attrs.iter().filter(|a| a.path().is_ident("doc"));
            decls.push(quote!(
                #(#cfgs)* #(#docs)* #(#allows)* #(#deprecated)* fn #name #mgi(#decl_receiver, #(#req),*) #output #mwc;
            ));
        }
        m.sig.ident = imp_name;
        if pass_ids {
            // `#[memoized]` parameters, as the body gets them.
            m.sig.inputs.push(parse_quote!(__kz_ids: [::core::option::Option<u64>; #n]));
            let memoized = params.iter().enumerate().filter(|(_, p)| p.memoized.is_some()).map(|(k, p)| {
                let i = &p.ident;
                quote!(let #i = #rt::__private::memoized(#i, __kz_ids[#k]);)
            });
            let block = &m.block;
            m.block = parse_quote!({ #(#memoized)* #block });
        }
        m.attrs.retain(|a| !a.path().is_ident("doc") && !a.path().is_ident("deprecated"));
        m.attrs.push(parse_quote!(#[doc(hidden)]));
        if ext.is_some() {
            m.vis = Visibility::Inherited;
            let sig = declaration(&m.sig);
            decls.push(quote!(#(#cfgs)* #[doc(hidden)] #(#allows)* #sig;));
        } else {
            m.vis = parse_quote!(pub);
        }
        items.push(ImplItem::Fn(m));
    }
    imp.items = items;
    match ext {
        Some(ExtensionTrait { vis, name }) => {
            let docs = imp.attrs.iter().filter(|a| a.path().is_ident("doc"));
            let others = imp.attrs.iter().filter(|a| !a.path().is_ident("doc"));
            let items = &imp.items;
            Ok(quote! {
                #(#docs)*
                #vis trait #name #impl_gi #impl_wc { #(#decls)* }
                #(#others)*
                impl #impl_gi #name #impl_tg for #self_ty #impl_wc { #(#items)* }
                #(#modules)*
            })
        }
        None => Ok(quote! {
            #imp
            impl #impl_gi #self_ty #impl_wc { #(#kz_fns)* }
            #(#modules)*
        }),
    }
}

/// `items` (a builder's) each under `cfgs` (its method's `#[cfg(…)]`s; none: as they are).
fn with_cfgs(items: Ts, cfgs: &[Attribute]) -> Result<Ts> {
    if cfgs.is_empty() {
        return Ok(items);
    }
    let mut file: File = parse2(items)?;
    for item in &mut file.items {
        let attrs = match item {
            Item::Struct(i) => &mut i.attrs,
            Item::Fn(i) => &mut i.attrs,
            Item::Impl(i) => &mut i.attrs,
            Item::Enum(i) => &mut i.attrs,
            Item::Type(i) => &mut i.attrs,
            Item::Const(i) => &mut i.attrs,
            Item::Static(i) => &mut i.attrs,
            Item::Trait(i) => &mut i.attrs,
            Item::Mod(i) => &mut i.attrs,
            Item::Use(i) => &mut i.attrs,
            Item::Macro(i) => &mut i.attrs,
            other => return Err(Error::new(other.span(), "kompoz: a builder's item #[cfg] can't be put on")),
        };
        attrs.splice(0..0, cfgs.iter().cloned());
    }
    Ok(quote!(#file))
}

/// An item's `#[deprecated]` attributes, for the items callers name in its place.
fn deprecations(attrs: &[Attribute]) -> Vec<Attribute> {
    attrs.iter().filter(|a| a.path().is_ident("deprecated")).cloned().collect()
}

/// A method's signature as a trait declares it: its parameters plain names (no `mut`, which only a body has).
fn declaration(sig: &Signature) -> Signature {
    let mut sig = sig.clone();
    for arg in sig.inputs.iter_mut() {
        if let FnArg::Typed(pt) = arg
            && let Pat::Ident(pi) = &mut *pt.pat
        {
            pi.mutability = None;
        }
        if let FnArg::Receiver(r) = arg
            && matches!(r.kind, ReceiverKind::Value)
        {
            r.mutability = None;
        }
    }
    sig
}

/// A crate's `kompozResources/` directory as its `Res` (Compose Multiplatform's generated `Res` class, made at build
/// time as CMP's Gradle plugin makes it): `kompoz_resources!()` reads `kompozResources/` of the calling crate
/// (CMP's `composeResources/` under KompozR's name: a `composeResources/` folder without a `kompozResources/` beside
/// it, or named as `dir`, is a compile error naming the new folder);
/// `kompoz_resources!(dir = "tests/kompozResources", package = "com.example.generated.resources", name = Res,
/// public = true)` another directory, another package (the files' path in the resources, CMP's
/// `packageOfResClass`; `<crate>.generated.resources` by default), another name (`nameOfResClass`), a `pub` module
/// (`publicResClass`; `pub(crate)` by default). It makes a module: `Res::drawable::logo()` (a `DrawableResource`),
/// `Res::string::…`, `Res::array::…`, `Res::plurals::…`, `Res::font::…`, `Res::read_bytes(path)`,
/// `Res::get_uri(path)`, `Res::all_drawable_resources()` …; the files are embedded in the program (a file's change
/// rebuilds it; for a file added or removed to do so too, a build script with
/// `println!("cargo:rerun-if-changed=kompozResources");`).
#[proc_macro]
pub fn kompoz_resources(item: TokenStream) -> TokenStream {
    let options = parse_macro_input!(item as resources::Options);
    match resources::expand(options) {
        Ok(ts) => ts.into(),
        Err(message) => {
            let message = format!("kompoz: {message}");
            quote!(::core::compile_error!(#message);).into()
        }
    }
}

/// The crate's app id, a `&'static str` at build time: its Cargo.toml's `[package.metadata.kompoz]` `id` (reverse
/// DNS, `dev.kompozr.showcase`: what `cargo xtask package` names the app's packages for — the desktop entry and its
/// `StartupWMClass`, the Flatpak, the bundle's identifier), else the package's name. Given to the app
/// (`App::new(title).id(kompoz::app_id!())`), the desktop knows its windows by the same id as its packages (Wayland's
/// app_id, X11's WM_CLASS, Windows' AppUserModelID). A change of the manifest rebuilds the crate.
#[proc_macro]
pub fn app_id(item: TokenStream) -> TokenStream {
    if !item.is_empty() {
        return quote!(::core::compile_error!("kompoz: app_id!() takes nothing");).into();
    }
    match app_id::expand() {
        Ok(ts) => ts.into(),
        Err(message) => {
            let message = format!("kompoz: app_id!(): {message}");
            quote!(::core::compile_error!(#message);).into()
        }
    }
}

/// (stage 20) The app's update configuration at build time, the updater library's `AppUpdateConfig`: its
/// Cargo.toml's `[package.metadata.kompoz.updates]` — `github` (the repository of its releases, `owner/repo`),
/// `prereleases`, `public_key` (signify's Ed25519 key its releases' SHA256SUMS must be signed by) — with the
/// package's name (its release files' prefix) and version, and the app's name (`[package.metadata.kompoz] name`,
/// else the package's, capitalized); the rest the type's defaults. Given to the updater
/// (`AppUpdateManager::create(kompoz::app_updates!())`), the app updates itself from the releases its manifest names.
/// A manifest without `updates.github`, or with a value the standard refuses (kompoz-api-index's `manifest`: what
/// `kompoz check` says), fails the build. A change of the manifest rebuilds the crate.
#[proc_macro]
pub fn app_updates(item: TokenStream) -> TokenStream {
    if !item.is_empty() {
        return quote!(::core::compile_error!("kompoz: app_updates!() takes nothing");).into();
    }
    match app_updates::expand() {
        Ok(ts) => ts.into(),
        Err(message) => {
            let message = format!("kompoz: app_updates!(): {message}");
            quote!(::core::compile_error!(#message);).into()
        }
    }
}

/// (stage 20) The crate's app icon, a `&'static [u8]` at build time: one of the PNGs its Cargo.toml's
/// `[package.metadata.kompoz]` `icons` names — what `kompoz package` makes its packages' icons of; by default
/// `icons/*.png`, else `windows/icon-*.png` — embedded in the program: the smallest at least 128 pixels wide (a
/// notification's), else the biggest; empty where it declares none. Given to the app
/// (`App::new(title).id(kompoz::app_id!()).icon_bytes(kompoz::app_icon!())`), the running app has its packages' icon
/// from its start, before any window is drawn and with none (its notifications run from its build folder, started in
/// the background). Only an app that writes it embeds it. A change of the manifest or of the chosen file rebuilds the
/// crate.
#[proc_macro]
pub fn app_icon(item: TokenStream) -> TokenStream {
    if !item.is_empty() {
        return quote!(::core::compile_error!("kompoz: app_icon!() takes nothing");).into();
    }
    match app_icon::expand() {
        Ok(ts) => ts.into(),
        Err(message) => {
            let message = format!("kompoz: app_icon!(): {message}");
            quote!(::core::compile_error!(#message);).into()
        }
    }
}
