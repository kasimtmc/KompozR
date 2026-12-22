//! `#[preview(…)]` (Compose's `@Preview`) and Compose's multipreview annotations (`#[preview_light_dark]`,
//! `#[preview_font_scale]`, `#[preview_screen_sizes]`, `#[preview_dynamic_colors]`): the function kept as it is, and
//! for each preview an entry of kompoz-preview's in the program's previews' section (kompoz-preview's `registry`).
//!
//! The first of a function's preview attributes takes them all (the others removed from it), so its previews are
//! numbered in their order (`index`: what tells two previews of a function apart). The entry's content composes the
//! previewed function as content (`Content::compose`: a `#[kompozable]` taking nothing it must be given is content,
//! as a plain `fn()` is), so the attribute may be written before or after `#[kompozable]`.
//!
//! A parameter marked `#[preview_parameter(Provider, limit = n)]` (Compose's `@PreviewParameter`; the attribute taken
//! off it here) is given a provider's values: the entry says how to count and name them, and its content composes
//! the function with the value at the index it is given (a plain call, `Name(value)`: the function's other
//! parameters have defaults, as Compose's must).

use proc_macro2::{Span, TokenStream as Ts};
use quote::{format_ident, quote, quote_spanned};
use std::sync::atomic::{AtomicUsize, Ordering};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::*;

/// kompoz-preview's path in the calling crate: through the umbrella crate when it depends on it.
fn preview_crate() -> Ts {
    use proc_macro_crate::{FoundCrate, crate_name};
    match crate_name("kompoz") {
        Ok(FoundCrate::Itself) => return quote!(::kompoz::preview),
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            return quote!(::#i::preview);
        }
        Err(_) => {}
    }
    match crate_name("kompoz-preview") {
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            quote!(::#i)
        }
        Ok(FoundCrate::Itself) | Err(_) => quote!(::kompoz_preview),
    }
}

/// The preview attributes, by their names (the last segment of their paths).
const KINDS: &[&str] =
    &["preview", "preview_light_dark", "preview_font_scale", "preview_screen_sizes", "preview_dynamic_colors"];

/// One preview's parameters, as given (each an expression, of its field's type).
#[derive(Default, Clone)]
struct Params {
    fields: Vec<(&'static str, Expr)>,
}

impl Params {
    fn set(&mut self, field: &'static str, value: Expr) {
        self.fields.retain(|(f, _)| *f != field);
        self.fields.push((field, value));
    }
    fn get(&self, field: &str) -> Option<&Expr> {
        self.fields.iter().find(|(f, _)| *f == field).map(|(_, e)| e)
    }
}

/// `@Preview`'s parameters: their names (snake case; Compose's camel case taken too) and types.
const FIELDS: &[(&str, &str, &str)] = &[
    ("name", "name", "str"),
    ("group", "group", "str"),
    ("api_level", "apiLevel", "i32"),
    ("width_dp", "widthDp", "i32"),
    ("height_dp", "heightDp", "i32"),
    ("locale", "locale", "str"),
    ("font_scale", "fontScale", "f32"),
    ("show_system_ui", "showSystemUi", "bool"),
    ("show_background", "showBackground", "bool"),
    ("background_color", "backgroundColor", "i64"),
    ("ui_mode", "uiMode", "i32"),
    ("device", "device", "str"),
    ("wallpaper", "wallpaper", "i32"),
];

fn parse_params(tokens: Ts) -> Result<Params> {
    let mut params = Params::default();
    let pairs = Punctuated::<MetaNameValue, Token![,]>::parse_terminated.parse2(tokens)?;
    for pair in pairs {
        let key = pair.path.get_ident().map(|i| i.to_string()).unwrap_or_default();
        let Some(&(field, _, kind)) = FIELDS.iter().find(|(s, c, _)| *s == key || *c == key) else {
            let names: Vec<&str> = FIELDS.iter().map(|f| f.0).collect();
            return Err(Error::new(
                pair.path.span(),
                format!("kompoz: not a preview's parameter (Compose's @Preview's: {})", names.join(", ")),
            ));
        };
        let mut value = pair.value;
        // (an integer where a float goes: `font_scale = 2`)
        if kind == "f32"
            && let Expr::Lit(ExprLit { lit: Lit::Int(i), .. }) = &value
        {
            let f = LitFloat::new(&format!("{}.0", i.base10_digits()), i.span());
            value = parse_quote!(#f);
        }
        params.set(field, value);
    }
    Ok(params)
}

/// What a multipreview stands for (Compose's annotation classes of the same names, ui-tooling-preview 1.7).
fn multipreview(kind: &str) -> Vec<Params> {
    let one = |pairs: &[(&'static str, Expr)]| {
        let mut p = Params::default();
        for (f, e) in pairs {
            p.set(f, e.clone());
        }
        p
    };
    let s = |t: &str| -> Expr { parse_quote!(#t) };
    match kind {
        "preview_light_dark" => vec![
            one(&[("name", s("Light"))]),
            // (UI_MODE_NIGHT_YES | UI_MODE_TYPE_NORMAL)
            one(&[("name", s("Dark")), ("ui_mode", parse_quote!(0x21))]),
        ],
        "preview_font_scale" => [
            ("85%", "0.85"),
            ("100%", "1.0"),
            ("115%", "1.15"),
            ("130%", "1.3"),
            ("150%", "1.5"),
            ("180%", "1.8"),
            ("200%", "2.0"),
        ]
        .iter()
        .map(|(name, scale)| {
            let scale = LitFloat::new(scale, Span::call_site());
            one(&[("name", s(name)), ("font_scale", parse_quote!(#scale))])
        })
        .collect(),
        "preview_screen_sizes" => [
            ("Phone", "spec:width=411dp,height=891dp"),
            ("Phone - Landscape", "spec:width = 411dp, height = 891dp, orientation = landscape, dpi = 420"),
            ("Unfolded Foldable", "spec:width=673dp,height=841dp"),
            ("Tablet", "spec:width=1280dp,height=800dp,dpi=240"),
            ("Desktop", "spec:width=1920dp,height=1080dp,dpi=160"),
        ]
        .iter()
        .map(|(name, device)| one(&[("name", s(name)), ("device", s(device)), ("show_system_ui", parse_quote!(true))]))
        .collect(),
        "preview_dynamic_colors" => [("Red", 0), ("Blue", 2), ("Green", 1), ("Yellow", 3)]
            .iter()
            .map(|(name, wallpaper)| {
                let w = LitInt::new(&wallpaper.to_string(), Span::call_site());
                one(&[("name", s(name)), ("wallpaper", parse_quote!(#w))])
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The previews of one attribute: `kind`'s, with `args`.
fn previews_of(kind: &str, args: Ts) -> Result<Vec<Params>> {
    if kind == "preview" {
        return Ok(vec![parse_params(args)?]);
    }
    if !args.is_empty() {
        return Err(Error::new(args.span(), format!("kompoz: #[{kind}] takes no arguments")));
    }
    Ok(multipreview(kind))
}

/// Which preview attribute `attr` is, if one.
fn kind_of(attr: &Attribute) -> Option<&'static str> {
    let last = attr.path().segments.last()?.ident.to_string();
    KINDS.iter().copied().find(|k| *k == last)
}

/// Unique export names on the web, within the crate (the macro's process compiles one crate).
static EXPORTS: AtomicUsize = AtomicUsize::new(0);

/// A parameter's `#[preview_parameter(Provider, limit = n)]` (Compose's `@PreviewParameter(provider, limit)`).
struct ParameterAttr {
    /// The provider's type (Compose's `KClass`).
    provider: Type,
    /// What makes one: `Default` (Compose's constructor of no arguments), or `constructor = expr` (the Kotlin
    /// syntax's: its class's constructor called, whatever Rust it is).
    constructor: Option<Expr>,
    limit: Option<Expr>,
}

impl syn::parse::Parse for ParameterAttr {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let mut provider = None;
        let mut constructor = None;
        let mut limit = None;
        let mut first = true;
        while !input.is_empty() {
            // (Compose's order: the provider first, by position or `provider = …`)
            if input.peek(Ident) && input.peek2(Token![=]) && !input.peek2(Token![==]) {
                let key: Ident = input.parse()?;
                input.parse::<Token![=]>()?;
                match key.to_string().as_str() {
                    "provider" => provider = Some(input.parse::<Type>()?),
                    "limit" => limit = Some(input.parse::<Expr>()?),
                    "constructor" => constructor = Some(input.parse::<Expr>()?),
                    _ => {
                        return Err(Error::new(
                            key.span(),
                            "kompoz: not a preview parameter's argument (Compose's @PreviewParameter's: provider, limit; and constructor = expr)",
                        ));
                    }
                }
            } else if first {
                provider = Some(input.parse::<Type>()?);
            } else {
                return Err(Error::new(input.span(), "kompoz: #[preview_parameter(Provider, limit = n)]"));
            }
            first = false;
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        let provider = provider.ok_or_else(|| {
            Error::new(
                input.span(),
                "kompoz: #[preview_parameter(Provider)]: the provider's type (Compose's `provider`)",
            )
        })?;
        Ok(ParameterAttr { provider, constructor, limit })
    }
}

/// A preview's parameter of a provider's values: its name, type and attribute.
struct ProvidedParameter {
    name: Ident,
    ty: Type,
    attr: ParameterAttr,
    span: Span,
}

/// Takes the `#[preview_parameter]` attributes off the parameters: the one parameter they mark (Compose takes one: a
/// preview is a value of one provider's; Android Studio refuses a function of two).
fn take_parameter(f: &mut ItemFn) -> Result<Option<ProvidedParameter>> {
    let mut found: Option<ProvidedParameter> = None;
    for arg in f.sig.inputs.iter_mut() {
        let FnArg::Typed(pt) = arg else { continue };
        let mut kept = Vec::new();
        for a in std::mem::take(&mut pt.attrs) {
            if a.path().segments.last().is_none_or(|s| s.ident != "preview_parameter") {
                kept.push(a);
                continue;
            }
            let attr: ParameterAttr = a.parse_args()?;
            let Pat::Ident(pi) = &*pt.pat else {
                return Err(Error::new(pt.pat.span(), "kompoz: a preview's parameter is a plain name (no pattern)"));
            };
            if found.is_some() {
                return Err(Error::new(
                    a.span(),
                    "kompoz: a preview takes one #[preview_parameter] (Compose's @PreviewParameter: one per function)",
                ));
            }
            // (the values' type: the parameter's; for an `impl Trait` one — the Kotlin syntax's `String` is an
            // `impl Into<String>` — the provider's, inferred from its one `PreviewParameterProvider<T>`)
            let ty = match &*pt.ty {
                Type::ImplTrait(_) => parse_quote!(_),
                t => t.clone(),
            };
            found = Some(ProvidedParameter { name: pi.ident.clone(), ty, attr, span: a.span() });
        }
        pt.attrs = kept;
    }
    Ok(found)
}

pub fn expand(kind: &str, args: Ts, item: Ts) -> Result<Ts> {
    let mut f: ItemFn = parse2(item)?;
    let parameter = take_parameter(&mut f)?;
    let mut all = previews_of(kind, args)?;
    let mut kept = Vec::new();
    for attr in std::mem::take(&mut f.attrs) {
        match kind_of(&attr) {
            Some(other) => {
                let args = match &attr.meta {
                    Meta::Path(_) => Ts::new(),
                    Meta::List(l) => l.tokens.clone(),
                    Meta::NameValue(nv) => {
                        return Err(Error::new(nv.span(), "kompoz: #[preview(…)], not #[preview = …]"));
                    }
                };
                all.extend(previews_of(other, args)?);
            }
            None => kept.push(attr),
        }
    }
    f.attrs = kept;
    check(&f)?;

    let p = preview_crate();
    // (After `#[kompozable]`, the attribute is on the function it keeps under another name, `__kz_impl_Name`, beside
    // what callers call, `Name`: the preview is `Name`'s.)
    let ident = match f.sig.ident.to_string().strip_prefix("__kz_impl_") {
        Some(name) => Ident::new(name, f.sig.ident.span()),
        None => f.sig.ident.clone(),
    };
    let span = ident.span();
    let function = ident.to_string();
    let crate_name = std::env::var("CARGO_CRATE_NAME").unwrap_or_default();
    // (The provider's values are code, known when the program runs: the entry says how to count and name them, and
    // its content takes the index of the one it composes the function with. The provider is made anew for each:
    // Compose's tooling makes one from its class wherever it needs one, and a value lives in the composition that
    // shows it.)
    let (parameter_field, content) = match &parameter {
        None => (
            quote_spanned!(span=> ::core::option::Option::None),
            quote_spanned! {span=>
                {
                    fn __kz_preview(_: i32) {
                        #p::__private::Content::compose(&#ident)
                    }
                    __kz_preview
                }
            },
        ),
        Some(ProvidedParameter { name, ty, attr, span: attr_span }) => {
            let provider = &attr.provider;
            let make = match &attr.constructor {
                Some(e) => quote_spanned!(*attr_span=> #e),
                None => quote_spanned!(*attr_span=> <#provider as ::core::default::Default>::default()),
            };
            let limit = attr.limit.as_ref().map(|e| quote!(#e)).unwrap_or(quote!(i32::MAX));
            let parameter_name = name.to_string();
            let provider_name = quote!(#provider).to_string().replace(' ', "");
            let trait_ = quote_spanned!(*attr_span=> #p::__private::PreviewParameterProvider::<#ty>);
            (
                quote_spanned! {span=>
                    ::core::option::Option::Some(&#p::PreviewParameter {
                        name: #parameter_name,
                        provider: #provider_name,
                        limit: #limit,
                        count: {
                            fn __kz_count() -> i32 {
                                let __kz_provider: #provider = #make;
                                #trait_::count(&__kz_provider)
                            }
                            __kz_count
                        },
                        display_name: {
                            fn __kz_display_name(__kz_index: i32) -> ::core::option::Option<::std::string::String> {
                                let __kz_provider: #provider = #make;
                                #trait_::get_display_name(&__kz_provider, __kz_index)
                            }
                            __kz_display_name
                        },
                    })
                },
                quote_spanned! {span=>
                    {
                        fn __kz_preview(__kz_index: i32) {
                            let __kz_provider: #provider = #make;
                            let __kz_value: #ty = #p::__private::value::<#ty>(&__kz_provider, __kz_index, #function);
                            // (a composable's call from plain code: through its builder, as in a composable's
                            // body; a plain function's as written)
                            #p::__private::kompozable_block!({ #ident(__kz_value) })
                        }
                        __kz_preview
                    }
                },
            )
        }
    };
    let entries = all.iter().enumerate().map(|(index, params)| {
        let index = index as u32;
        let field = |name: &str, default: Ts| params.get(name).map(|e| quote!(#e)).unwrap_or(default);
        let name = field("name", quote!(""));
        let group = field("group", quote!(""));
        let api_level = field("api_level", quote!(-1));
        let width_dp = field("width_dp", quote!(-1));
        let height_dp = field("height_dp", quote!(-1));
        let locale = field("locale", quote!(""));
        let font_scale = field("font_scale", quote!(1.0));
        let show_system_ui = field("show_system_ui", quote!(false));
        let show_background = field("show_background", quote!(false));
        let background_color = field("background_color", quote!(0));
        let ui_mode = field("ui_mode", quote!(0));
        let device = field("device", quote!(""));
        let wallpaper = field("wallpaper", quote!(-1));
        let export = format!("kompoz_preview${crate_name}${function}${}", EXPORTS.fetch_add(1, Ordering::Relaxed));
        quote_spanned! {span=>
            #p::__preview_slot!(
                &#p::PreviewEntry {
                    function: #function,
                    module: ::core::module_path!(),
                    file: ::core::file!(),
                    line: ::core::line!(),
                    index: #index,
                    name: #name,
                    group: #group,
                    api_level: #api_level,
                    width_dp: #width_dp,
                    height_dp: #height_dp,
                    locale: #locale,
                    font_scale: #font_scale,
                    show_system_ui: #show_system_ui,
                    show_background: #show_background,
                    background_color: #background_color,
                    ui_mode: #ui_mode,
                    device: #device,
                    wallpaper: #wallpaper,
                    parameter: #parameter_field,
                    content: #content,
                },
                #export
            );
        }
    });
    Ok(quote! {
        #f
        #(#entries)*
    })
}

/// A preview is a free function its entry can call with no arguments (Compose's: no parameters, or defaults for
/// all of them), not generic.
fn check(f: &ItemFn) -> Result<()> {
    if !f.sig.generics.params.is_empty() {
        return Err(Error::new(f.sig.generics.span(), "kompoz: a preview can't be generic (Compose's @Preview)"));
    }
    if f.sig.asyncness.is_some() {
        return Err(Error::new(f.sig.asyncness.span(), "kompoz: a preview is a composable, not an async fn"));
    }
    // (Parameters: a `#[kompozable]` whose parameters all have defaults is content; one without a default is rustc's
    // error, that the function isn't `Content`, on its name.)
    if let Some(FnArg::Receiver(r)) = f.sig.inputs.first() {
        return Err(Error::new(r.span(), "kompoz: a preview is a free function (no `self`)"));
    }
    Ok(())
}
