//! (stage 16 T1) `@Preview` (Compose's ui-tooling-preview) on a composable: kompoz-preview's `#[preview(…)]`, its
//! arguments Kotlin's constant expressions worked out here — literals, `Configuration.UI_MODE_*` (and their `or`),
//! `Devices.*`, `Wallpapers.*` —, and Compose's multipreview annotations
//! (`@PreviewLightDark`, `@PreviewFontScale`, `@PreviewScreenSizes`, `@PreviewDynamicColors`) as kompoz-preview's
//! attributes of the same meaning. An argument that isn't such a constant is an error at it. On a function that
//! can't be a preview (generic, returning a value, a parameter without a default) the annotations are taken as
//! Kotlin's compiler takes them: an IDE couldn't show it either.
//!
//! (stage 17) A parameter annotated `@PreviewParameter(Provider::class, limit = n)` (Compose's: its values a
//! provider's, a preview for each) is the one parameter a preview may take without a default: kompoz-preview's
//! `#[preview_parameter(Provider, limit = n, constructor = …)]` on it, the constructor what Kotlin's `Provider()`
//! is (a user's class: its constructor function; an object: the object; the API's providers: `Default`).

use super::Gen;
use super::class::Shape;
use super::names::ident;
use crate::ast::{Annotation, Expr, ExprKind, Function, NumberKind, Param, StringPart};
use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};

/// A constant of `@Preview`'s arguments, worked out.
enum Value {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

/// `Configuration.UI_MODE_*`, `Devices.*`, `Wallpapers.*` by name.
fn named_constant(name: &str) -> Option<Value> {
    let int = |v: i64| Some(Value::Int(v));
    match name {
        "UI_MODE_TYPE_MASK" => int(0x0f),
        "UI_MODE_TYPE_UNDEFINED" => int(0),
        "UI_MODE_TYPE_NORMAL" => int(1),
        "UI_MODE_TYPE_DESK" => int(2),
        "UI_MODE_TYPE_CAR" => int(3),
        "UI_MODE_TYPE_TELEVISION" => int(4),
        "UI_MODE_TYPE_APPLIANCE" => int(5),
        "UI_MODE_TYPE_WATCH" => int(6),
        "UI_MODE_TYPE_VR_HEADSET" => int(7),
        "UI_MODE_NIGHT_MASK" => int(0x30),
        "UI_MODE_NIGHT_UNDEFINED" => int(0),
        "UI_MODE_NIGHT_NO" => int(0x10),
        "UI_MODE_NIGHT_YES" => int(0x20),
        "NONE" => int(-1),
        "RED_DOMINATED_EXAMPLE" => int(0),
        "GREEN_DOMINATED_EXAMPLE" => int(1),
        "BLUE_DOMINATED_EXAMPLE" => int(2),
        "YELLOW_DOMINATED_EXAMPLE" => int(3),
        _ => device(name).map(|d| Value::Str(d.to_string())),
    }
}

/// Compose's `Devices` constants (kompoz-preview's `Devices` has the same).
fn device(name: &str) -> Option<&'static str> {
    Some(match name {
        "DEFAULT" => "",
        "NEXUS_7" => "id:Nexus 7",
        "NEXUS_7_2013" => "id:Nexus 7 2013",
        "NEXUS_5" => "id:Nexus 5",
        "NEXUS_6" => "id:Nexus 6",
        "NEXUS_9" => "id:Nexus 9",
        "NEXUS_10" => "name:Nexus 10",
        "NEXUS_5X" => "id:Nexus 5X",
        "NEXUS_6P" => "id:Nexus 6P",
        "PIXEL_C" => "id:pixel_c",
        "PIXEL" => "id:pixel",
        "PIXEL_XL" => "id:pixel_xl",
        "PIXEL_2" => "id:pixel_2",
        "PIXEL_2_XL" => "id:pixel_2_xl",
        "PIXEL_3" => "id:pixel_3",
        "PIXEL_3_XL" => "id:pixel_3_xl",
        "PIXEL_3A" => "id:pixel_3a",
        "PIXEL_3A_XL" => "id:pixel_3a_xl",
        "PIXEL_4" => "id:pixel_4",
        "PIXEL_4_XL" => "id:pixel_4_xl",
        "PIXEL_5" => "id:pixel_5",
        "PIXEL_6" => "id:pixel_6",
        "PIXEL_6_PRO" => "id:pixel_6_pro",
        "PIXEL_7" => "id:pixel_7",
        "PIXEL_7_PRO" => "id:pixel_7_pro",
        "PIXEL_FOLD" => "id:pixel_fold",
        "PIXEL_TABLET" => "id:pixel_tablet",
        "AUTOMOTIVE_1024p" => "id:automotive_1024p_landscape",
        "WEAR_OS_LARGE_ROUND" => "id:wearos_large_round",
        "WEAR_OS_SMALL_ROUND" => "id:wearos_small_round",
        "WEAR_OS_SQUARE" => "id:wearos_square",
        "WEAR_OS_RECT" => "id:wearos_rect",
        "TV_720p" => "id:tv_720p",
        "TV_1080p" => "id:tv_1080p",
        "TV_4K" => "id:tv_4k",
        "PHONE" => "spec:width=411dp,height=891dp",
        "FOLDABLE" => "spec:width=673dp,height=841dp",
        "TABLET" => "spec:width=1280dp,height=800dp,dpi=240",
        "DESKTOP" => "spec:width=1920dp,height=1080dp,dpi=160",
        _ => return None,
    })
}

/// A Kotlin constant expression's value (none: not one this knows).
fn value(e: &Expr) -> Option<Value> {
    match &e.kind {
        ExprKind::Number(n) => {
            let digits: String = n.text.chars().filter(|c| *c != '_').collect();
            let digits = digits.trim_end_matches(['L', 'l', 'u', 'U', 'f', 'F']);
            match n.kind {
                NumberKind::Float | NumberKind::Double => digits.parse().ok().map(Value::Float),
                _ => {
                    let body = digits.trim_start_matches("0x").trim_start_matches("0X");
                    let body = body.trim_start_matches("0b").trim_start_matches("0B");
                    i64::from_str_radix(if n.radix == 10 { digits } else { body }, n.radix).ok().map(Value::Int)
                }
            }
        }
        ExprKind::String(s) => {
            let mut text = String::new();
            for part in &s.parts {
                match part {
                    StringPart::Text { text: t, .. } => text.push_str(t),
                    StringPart::Expr { .. } => return None,
                }
            }
            Some(Value::Str(text))
        }
        ExprKind::Bool(b) => Some(Value::Bool(*b)),
        ExprKind::Paren(inner) => value(inner),
        ExprKind::Name(n) => named_constant(&n.name),
        ExprKind::Member { receiver, name, .. } => match &receiver.kind {
            ExprKind::Name(owner) if ["Configuration", "Devices", "Wallpapers"].contains(&owner.name.as_str()) => {
                named_constant(&name.name)
            }
            ExprKind::Member { .. } => named_constant(&name.name),
            _ => None,
        },
        ExprKind::Infix { name, lhs, rhs } if ["or", "and", "xor"].contains(&name.name.as_str()) => {
            match (value(lhs)?, value(rhs)?) {
                (Value::Int(a), Value::Int(b)) => Some(Value::Int(match name.name.as_str() {
                    "or" => a | b,
                    "and" => a & b,
                    _ => a ^ b,
                })),
                _ => None,
            }
        }
        ExprKind::Prefix { op: crate::ast::PrefixOp::Minus, operand } => match value(operand)? {
            Value::Int(i) => Some(Value::Int(-i)),
            Value::Float(f) => Some(Value::Float(-f)),
            _ => None,
        },
        _ => None,
    }
}

/// `@Preview`'s parameters (Kotlin's names) and kompoz-preview's.
const PARAMETERS: &[(&str, &str)] = &[
    ("name", "name"),
    ("group", "group"),
    ("apiLevel", "api_level"),
    ("widthDp", "width_dp"),
    ("heightDp", "height_dp"),
    ("locale", "locale"),
    ("fontScale", "font_scale"),
    ("showSystemUi", "show_system_ui"),
    ("showBackground", "show_background"),
    ("backgroundColor", "background_color"),
    ("uiMode", "ui_mode"),
    ("device", "device"),
    ("wallpaper", "wallpaper"),
];

/// The preview annotations ([`Gen::preview_attrs`]' names).
const PREVIEWS: &[&str] =
    &["Preview", "PreviewLightDark", "PreviewFontScale", "PreviewScreenSizes", "PreviewDynamicColors"];

/// Whether `a` is Compose's `@PreviewParameter`.
fn is_preview_parameter(a: &Annotation) -> bool {
    a.name.last().name == "PreviewParameter"
}

/// Whether a composable `f` (returning nothing: `unit`) can be a preview: no type parameters, and its parameters all
/// have defaults but one `@PreviewParameter`'s at most (Compose's: Android Studio shows no other).
pub(crate) fn previewable(f: &Function, kompozable: bool, unit: bool) -> bool {
    kompozable
        && unit
        && f.type_params.is_empty()
        && f.params.iter().all(|p| p.default.is_some() || p.annotations.iter().any(is_preview_parameter))
        && f.params.iter().filter(|p| p.annotations.iter().any(is_preview_parameter)).count() <= 1
}

impl Gen<'_, '_> {
    /// (stage 17) kompoz-preview's `#[preview_parameter(…)]` of a previewable function's parameter `p` annotated
    /// `@PreviewParameter` (none: it isn't, or the function is no preview — Kotlin's compiler takes the annotation
    /// then, unused).
    pub(crate) fn preview_parameter_attr(&mut self, f: &Function, p: &Param, previewable: bool) -> TokenStream {
        let Some(a) = p.annotations.iter().find(|a| is_preview_parameter(a)) else { return quote!() };
        if !previewable || !f.annotations.iter().any(|a| PREVIEWS.contains(&a.name.last().name.as_str())) {
            return quote!();
        }
        let span = self.span(a.loc);
        let mut provider = None;
        let mut limit = None;
        for (i, arg) in a.args.iter().flatten().enumerate() {
            // (by position: Compose's order)
            let kotlin = match &arg.name {
                Some(n) => n.name.as_str(),
                None => ["provider", "limit"].get(i).copied().unwrap_or_default(),
            };
            match kotlin {
                "provider" => provider = Some(&arg.value),
                "limit" => limit = Some(&arg.value),
                other => self
                    .error(arg.loc, format!("`{other}` isn't one of @PreviewParameter's parameters (provider, limit)")),
            }
        }
        // (`Provider::class`: the provider's class, made as Kotlin's `Provider()` makes one)
        let class = provider.and_then(|e| match &e.kind {
            ExprKind::CallableRef { receiver: Some(r), name } if name.name == "class" => match &r.kind {
                ExprKind::Name(n) => Some(n.clone()),
                _ => None,
            },
            _ => None,
        });
        let Some(class) = class else {
            self.error(a.loc, "@PreviewParameter's provider: a class, `Provider::class`");
            return quote!();
        };
        let (ty, constructor) = match self.user_class(&class.name).map(|c| (c.rust.clone(), c.shape)) {
            Some((rust, Shape::Object)) => {
                let made = self.user_name_value(&class.name, span).map(|(v, _)| v);
                (ident(&rust, span), made)
            }
            Some((rust, _)) => {
                let i = ident(&rust, span);
                (i.clone(), Some(quote_spanned!(span=> #i())))
            }
            None => (ident(&class.name, span), None),
        };
        let constructor = constructor.map(|c| quote_spanned!(span=> , constructor = #c));
        let limit = match limit.map(|e| (e, value(e))) {
            None => quote!(),
            Some((_, Some(Value::Int(n)))) => {
                let l = proc_macro2::Literal::i32_unsuffixed(n.clamp(0, i32::MAX as i64) as i32);
                quote_spanned!(span=> , limit = #l)
            }
            Some((e, _)) => {
                self.error(e.loc, "@PreviewParameter's `limit`: a constant (an integer literal)");
                quote!()
            }
        };
        quote_spanned!(span=> #[preview_parameter(#ty #limit #constructor)])
    }

    /// The `#[preview…]` attributes of a function's preview annotations (none: it has none).
    pub(crate) fn preview_attrs(&mut self, annotations: &[Annotation], span: Span) -> TokenStream {
        let p = self.cx.paths.preview.clone();
        let mut out = TokenStream::new();
        for a in annotations {
            let attr = match a.name.last().name.as_str() {
                "Preview" => {
                    let mut args = Vec::new();
                    for (i, arg) in a.args.iter().flatten().enumerate() {
                        let kotlin = match &arg.name {
                            Some(n) => n.name.clone(),
                            // (by position: Compose's order)
                            None => PARAMETERS.get(i).map(|p| p.0.to_string()).unwrap_or_default(),
                        };
                        let Some(&(_, rust)) = PARAMETERS.iter().find(|p| p.0 == kotlin) else {
                            self.error(arg.loc, format!("`{kotlin}` isn't one of @Preview's parameters"));
                            continue;
                        };
                        let key = proc_macro2::Ident::new(rust, span);
                        let v = match value(&arg.value) {
                            Some(Value::Str(s)) => quote!(#s),
                            Some(Value::Int(i)) if rust == "font_scale" => {
                                let f = proc_macro2::Literal::f32_unsuffixed(i as f32);
                                quote!(#f)
                            }
                            Some(Value::Int(i)) if rust == "background_color" => {
                                let l = proc_macro2::Literal::i64_unsuffixed(i);
                                quote!(#l)
                            }
                            Some(Value::Int(i)) => {
                                let l = proc_macro2::Literal::i32_unsuffixed(i as i32);
                                quote!(#l)
                            }
                            Some(Value::Float(f)) => {
                                let l = proc_macro2::Literal::f32_unsuffixed(f as f32);
                                quote!(#l)
                            }
                            Some(Value::Bool(b)) => quote!(#b),
                            None => {
                                self.error(
                                    arg.value.loc,
                                    format!("@Preview's `{kotlin}`: a constant (a literal, Configuration.UI_MODE_*, Devices.*, Wallpapers.*)"),
                                );
                                continue;
                            }
                        };
                        args.push(quote_spanned!(span=> #key = #v));
                    }
                    if args.is_empty() {
                        quote_spanned!(span=> #[#p::preview])
                    } else {
                        quote_spanned!(span=> #[#p::preview(#(#args),*)])
                    }
                }
                "PreviewLightDark" => quote_spanned!(span=> #[#p::preview_light_dark]),
                "PreviewFontScale" => quote_spanned!(span=> #[#p::preview_font_scale]),
                "PreviewScreenSizes" => quote_spanned!(span=> #[#p::preview_screen_sizes]),
                "PreviewDynamicColors" => quote_spanned!(span=> #[#p::preview_dynamic_colors]),
                _ => continue,
            };
            out.extend(attr);
        }
        out
    }
}
