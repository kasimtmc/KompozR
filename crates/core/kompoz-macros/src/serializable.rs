//! `#[derive(Serializable)]`: kotlinx.serialization's `@Serializable` for kompoz-json's typed JSON — what the
//! serialization plugin generates for a class (its `serializer()`), as kompoz-json's `Serializable` trait:
//!
//! - a struct with named fields (a class): an object of its properties in their order; a newtype struct (a value
//!   class): its field's value; a unit struct (an object): `{}`;
//! - an enum of unit variants only (an enum class): its entry's serial name;
//! - any other enum, or one marked `#[sealed]` (a sealed class): an object, the class discriminator first (the
//!   format's `classDiscriminator`, or `#[json_class_discriminator("…")]`) holding the variant's serial name, then
//!   its properties; a variant `V(Inner)` has `Inner`'s properties.
//!
//! The attributes are kotlinx's annotations:
//! - `#[serial_name("…")]` (`@SerialName`) on a field, a variant or the type: its serial name (a field's key, a
//!   variant's discriminator value or entry name, the type's name in errors); `#[json_names("…", …)]`
//!   (`@JsonNames`) on a field or an entry: other names it is read by too;
//! - `#[transient]` (`@Transient`) on a field: neither written nor read (its default value);
//! - `#[default_value]` / `#[default_value(expr)]` on a field: its default value (Kotlin's `val x: Int = expr`;
//!   bare: `Default::default()`): what it reads as where the input doesn't have it, and, the format's
//!   `encodeDefaults` off, a value equal to it isn't written; on a struct: every field's default is its own in
//!   `Self::default()`;
//! - `#[encode_default]` / `#[encode_default(always)]` / `#[encode_default(never)]` (`@EncodeDefault(Mode)`) on a
//!   field with a default: written whatever the format's `encodeDefaults` / never where it is the default;
//! - `#[json_class_discriminator("…")]` (`@JsonClassDiscriminator`) on a sealed enum: its discriminator's key;
//! - `#[json_ignore_unknown_keys]` (`@JsonIgnoreUnknownKeys`) on a type: its unknown keys are skipped whatever the
//!   format says.
//!
//! And KompozR's own, where kotlinx has a module's setting or a strategy instead:
//! - `#[serial_names("snake_case")]` on a type: its variants' (an enum's) or fields' (a struct's) serial names made
//!   from their Rust names by a rule — `lowercase`, `UPPERCASE`, `PascalCase`, `camelCase`, `snake_case`,
//!   `SCREAMING_SNAKE_CASE`, `kebab-case`, `SCREAMING-KEBAB-CASE` (serde's `rename_all`'s rules, kotlinx's
//!   `JsonNamingStrategy` for one type); `#[serial_name]` overrides it;
//! - `#[default_deserializer]` on a variant: what an unknown subclass (or a missing discriminator) or entry reads as
//!   (kotlinx's `polymorphicDefaultDeserializer` of a module; serde's `#[serde(other)]`); unknown keys are skipped
//!   in it;
//! - `#[sealed]` on an enum of unit variants: a sealed class of objects (`{"type":"ack"}`), not an enum class;
//! - `#[kotlin_floats]` on a type: the floats of its value written as Kotlin writes them (`1.0E16`, `1.0E-5`), as
//!   kotlinx on the JVM does — what the Kotlin syntax's `@Serializable` classes derive.
//!
//! A field's type is `Serializable`; a generic parameter is bound by it; a field with a default is `PartialEq`.

use proc_macro2::TokenStream as Ts;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::*;

/// kompoz-json's path in the calling crate: the crate as it depends on it, or through the umbrella crate
/// (`::kompoz::json`); itself `::kompoz_json` (its `extern crate self`).
fn json_path() -> Ts {
    use proc_macro_crate::{FoundCrate, crate_name};
    match crate_name("kompoz-json") {
        Ok(FoundCrate::Itself) => return quote!(::kompoz_json),
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            return quote!(::#i);
        }
        Err(_) => {}
    }
    match crate_name("kompoz") {
        Ok(FoundCrate::Name(n)) => {
            let i = format_ident!("{n}");
            quote!(::#i::json)
        }
        Ok(FoundCrate::Itself) | Err(_) => quote!(::kompoz::json),
    }
}

/// A name rule of `#[serial_names("…")]` (serde's `RenameRule`).
#[derive(Clone, Copy, PartialEq)]
enum Rule {
    Lower,
    Upper,
    Pascal,
    Camel,
    Snake,
    ScreamingSnake,
    Kebab,
    ScreamingKebab,
}

impl Rule {
    fn parse(s: &LitStr) -> Result<Rule> {
        Ok(match s.value().as_str() {
            "lowercase" => Rule::Lower,
            "UPPERCASE" => Rule::Upper,
            "PascalCase" => Rule::Pascal,
            "camelCase" => Rule::Camel,
            "snake_case" => Rule::Snake,
            "SCREAMING_SNAKE_CASE" => Rule::ScreamingSnake,
            "kebab-case" => Rule::Kebab,
            "SCREAMING-KEBAB-CASE" => Rule::ScreamingKebab,
            _ => {
                return Err(Error::new(
                    s.span(),
                    "kompoz: `#[serial_names(\"…\")]` takes lowercase, UPPERCASE, PascalCase, camelCase, snake_case, SCREAMING_SNAKE_CASE, kebab-case or SCREAMING-KEBAB-CASE",
                ));
            }
        })
    }

    /// A variant's name (PascalCase) under the rule, as serde's `apply_to_variant`.
    fn variant(self, v: &str) -> String {
        match self {
            Rule::Pascal => v.to_string(),
            Rule::Lower => v.to_ascii_lowercase(),
            Rule::Upper => v.to_ascii_uppercase(),
            Rule::Camel => {
                let mut c = v.chars();
                c.next().map(|f| f.to_ascii_lowercase().to_string() + c.as_str()).unwrap_or_default()
            }
            Rule::Snake => {
                let mut snake = String::new();
                for (i, ch) in v.char_indices() {
                    if i > 0 && ch.is_uppercase() {
                        snake.push('_');
                    }
                    snake.push(ch.to_ascii_lowercase());
                }
                snake
            }
            Rule::ScreamingSnake => Rule::Snake.variant(v).to_ascii_uppercase(),
            Rule::Kebab => Rule::Snake.variant(v).replace('_', "-"),
            Rule::ScreamingKebab => Rule::ScreamingSnake.variant(v).replace('_', "-"),
        }
    }

    /// A field's name (snake_case) under the rule, as serde's `apply_to_field`.
    fn field(self, f: &str) -> String {
        match self {
            Rule::Lower | Rule::Snake => f.to_string(),
            Rule::Upper | Rule::ScreamingSnake => f.to_ascii_uppercase(),
            Rule::Pascal => {
                let mut pascal = String::new();
                let mut capitalize = true;
                for ch in f.chars() {
                    if ch == '_' {
                        capitalize = true;
                    } else if capitalize {
                        pascal.push(ch.to_ascii_uppercase());
                        capitalize = false;
                    } else {
                        pascal.push(ch);
                    }
                }
                pascal
            }
            Rule::Camel => {
                let pascal = Rule::Pascal.field(f);
                let mut c = pascal.chars();
                c.next().map(|f| f.to_ascii_lowercase().to_string() + c.as_str()).unwrap_or_default()
            }
            Rule::Kebab => f.replace('_', "-"),
            Rule::ScreamingKebab => Rule::ScreamingSnake.field(f).replace('_', "-"),
        }
    }
}

/// `#[encode_default(…)]`'s mode.
#[derive(Clone, Copy)]
enum Mode {
    Always,
    Never,
}

/// The attributes of a field, a variant or the type.
#[derive(Default)]
struct Attrs {
    serial_name: Option<String>,
    json_names: Vec<String>,
    transient: bool,
    /// `#[default_value]` (none inside) or `#[default_value(expr)]`.
    default: Option<Option<Expr>>,
    encode_default: Option<Mode>,
    serial_names: Option<Rule>,
    discriminator: Option<String>,
    ignore_unknown_keys: bool,
    default_deserializer: bool,
    sealed: bool,
    kotlin_floats: bool,
}

/// Where an attribute is: what it may be.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Struct,
    Enum,
    Variant,
    Field,
}

fn attrs(list: &[Attribute], place: Place) -> Result<Attrs> {
    let mut a = Attrs::default();
    let wrong = |attr: &Attribute, what: &str| Err(Error::new(attr.span(), format!("kompoz: {what}")));
    for attr in list {
        let Some(name) = attr.path().get_ident().map(ToString::to_string) else { continue };
        match name.as_str() {
            "serial_name" => {
                let s: LitStr = attr.parse_args()?;
                a.serial_name = Some(s.value());
            }
            "json_names" if matches!(place, Place::Field | Place::Variant) => {
                let names = attr.parse_args_with(punctuated::Punctuated::<LitStr, Token![,]>::parse_terminated)?;
                a.json_names.extend(names.iter().map(LitStr::value));
            }
            "transient" if place == Place::Field => {
                attr.meta.require_path_only()?;
                a.transient = true;
            }
            "default_value" if matches!(place, Place::Field | Place::Struct) => {
                a.default = Some(match &attr.meta {
                    Meta::Path(_) => None,
                    _ if place == Place::Struct => {
                        return wrong(
                            attr,
                            "`#[default_value]` on a struct takes no value (each field's is Self::default()'s)",
                        );
                    }
                    _ => Some(attr.parse_args()?),
                });
            }
            "encode_default" if place == Place::Field => {
                a.encode_default = Some(match &attr.meta {
                    Meta::Path(_) => Mode::Always,
                    _ => {
                        let mode: Ident = attr.parse_args()?;
                        match mode.to_string().as_str() {
                            "always" | "ALWAYS" => Mode::Always,
                            "never" | "NEVER" => Mode::Never,
                            _ => return wrong(attr, "`#[encode_default(…)]` takes `always` or `never`"),
                        }
                    }
                });
            }
            "serial_names" if matches!(place, Place::Struct | Place::Enum) => {
                a.serial_names = Some(Rule::parse(&attr.parse_args()?)?);
            }
            "json_class_discriminator" if place == Place::Enum => {
                let s: LitStr = attr.parse_args()?;
                a.discriminator = Some(s.value());
            }
            "json_ignore_unknown_keys" if matches!(place, Place::Struct | Place::Enum) => {
                attr.meta.require_path_only()?;
                a.ignore_unknown_keys = true;
            }
            "default_deserializer" if place == Place::Variant => {
                attr.meta.require_path_only()?;
                a.default_deserializer = true;
            }
            "sealed" if place == Place::Enum => {
                attr.meta.require_path_only()?;
                a.sealed = true;
            }
            "kotlin_floats" if matches!(place, Place::Struct | Place::Enum) => {
                attr.meta.require_path_only()?;
                a.kotlin_floats = true;
            }
            "json_names"
            | "transient"
            | "default_value"
            | "encode_default"
            | "serial_names"
            | "json_class_discriminator"
            | "json_ignore_unknown_keys"
            | "default_deserializer"
            | "sealed"
            | "kotlin_floats" => {
                let place = match place {
                    Place::Struct => "a struct",
                    Place::Enum => "an enum",
                    Place::Variant => "a variant",
                    Place::Field => "a field",
                };
                return wrong(attr, &format!("`#[{name}]` isn't for {place} (see kompoz-json's `Serializable`)"));
            }
            _ => {}
        }
    }
    if a.encode_default.is_some() && a.default.is_none() {
        return Err(Error::new(
            list.iter()
                .find(|x| x.path().is_ident("encode_default"))
                .map_or_else(proc_macro2::Span::call_site, |x| x.span()),
            "kompoz: `#[encode_default]` is for a field with a default value (`#[default_value]`)",
        ));
    }
    Ok(a)
}

/// The code of a class's fields: how they are written (onto `__s`, a `StructureEncoder`, each by `access`), how they
/// are read (from `__s`, a `StructureDecoder`), and the keys it knows.
struct FieldsCode {
    encode: Vec<Ts>,
    /// `let __fN: Ty = …;` reads, in order.
    decode: Vec<Ts>,
    /// The value built from the reads: `{ a: __f0, … }` or `(__f0, …)`.
    build: Ts,
    known: Vec<String>,
    /// Types that must be `PartialEq` (fields with defaults).
    compared: Vec<Type>,
}

/// `fields`' code; `access(i, ident)` gives a field's value by reference; `container_default`: the struct's
/// `#[default_value]`.
fn fields_code(
    json: &Ts,
    fields: &Fields,
    rule: Option<Rule>,
    container_default: bool,
    access: impl Fn(usize, &Member) -> Ts,
) -> Result<FieldsCode> {
    let mut code =
        FieldsCode { encode: Vec::new(), decode: Vec::new(), build: quote!(), known: Vec::new(), compared: Vec::new() };
    let mut parts = Vec::new();
    for (i, f) in fields.iter().enumerate() {
        let a = attrs(&f.attrs, Place::Field)?;
        let ty = &f.ty;
        let member = match &f.ident {
            Some(id) => Member::Named(id.clone()),
            None => Member::Unnamed(Index::from(i)),
        };
        let rust_name = match &f.ident {
            Some(id) => id.to_string().trim_start_matches("r#").to_string(),
            None => i.to_string(),
        };
        let key = a.serial_name.clone().unwrap_or_else(|| rule.map_or(rust_name.clone(), |r| r.field(&rust_name)));
        let value = access(i, &member);
        let local = format_ident!("__f{i}");
        let default: Option<Ts> = match &a.default {
            Some(Some(e)) => Some(quote!(#e)),
            Some(None) => Some(quote!(<#ty as ::core::default::Default>::default())),
            None if container_default => Some(quote!(<Self as ::core::default::Default>::default().#member)),
            None => None,
        };
        let alternatives = &a.json_names;
        if a.transient {
            let default = default.unwrap_or_else(|| quote!(<#ty as ::core::default::Default>::default()));
            code.decode.push(quote!(let #local: #ty = #default;));
        } else {
            code.known.push(key.clone());
            code.known.extend(alternatives.iter().cloned());
            match &default {
                Some(default) => {
                    let mode = match a.encode_default {
                        None => quote!(::core::option::Option::None),
                        Some(Mode::Always) => {
                            quote!(::core::option::Option::Some(#json::__private::EncodeDefault::Always))
                        }
                        Some(Mode::Never) => {
                            quote!(::core::option::Option::Some(#json::__private::EncodeDefault::Never))
                        }
                    };
                    code.compared.push(ty.clone());
                    code.encode.push(quote!(__s.property_with_default(__encoder, #key, #value, #mode, || #default)?;));
                    code.decode
                        .push(quote!(let #local: #ty = __s.property_or(__decoder, #key, &[#(#alternatives),*], || #default)?;));
                }
                None => {
                    code.encode.push(quote!(__s.property(__encoder, #key, #value)?;));
                    code.decode.push(quote!(let #local: #ty = __s.property(__decoder, #key, &[#(#alternatives),*])?;));
                }
            }
        }
        parts.push(match &f.ident {
            Some(id) => quote!(#id: #local),
            None => quote!(#local),
        });
    }
    code.build = match fields {
        Fields::Named(_) => quote!({ #(#parts),* }),
        Fields::Unnamed(_) => quote!(( #(#parts),* )),
        Fields::Unit => quote!(),
    };
    Ok(code)
}

pub(crate) fn derive(input: DeriveInput) -> Result<Ts> {
    let json = json_path();
    let name = &input.ident;
    let place = match &input.data {
        Data::Struct(_) => Place::Struct,
        Data::Enum(_) => Place::Enum,
        Data::Union(u) => {
            return Err(Error::new(
                u.union_token.span(),
                "kompoz: `#[derive(Serializable)]` is for a struct or an enum",
            ));
        }
    };
    let top = attrs(&input.attrs, place)?;
    let serial_name = top.serial_name.clone().unwrap_or_else(|| name.to_string());
    let body = match &input.data {
        Data::Struct(s) => struct_code(&json, &serial_name, &top, &s.fields)?,
        Data::Enum(e) => enum_code(&json, &serial_name, &top, e)?,
        Data::Union(_) => unreachable!("refused above"),
    };
    let mut generics = input.generics.clone();
    {
        let where_clause = generics.make_where_clause();
        for p in input.generics.type_params() {
            let id = &p.ident;
            where_clause.predicates.push(parse_quote!(#id: #json::Serializable));
        }
        for ty in &body.compared {
            where_clause.predicates.push(parse_quote!(#ty: ::core::cmp::PartialEq));
        }
    }
    let (impl_g, ty_g, where_g) = generics.split_for_impl();
    let Body { serialize, deserialize, extra, .. } = body;
    // (`#[kotlin_floats]`: its value's floats as Kotlin writes them, a Kotlin-syntax type's)
    let serialize = if top.kotlin_floats {
        quote!(#json::__private::kotlin_floats(__encoder, |__encoder| { #serialize }))
    } else {
        serialize
    };
    Ok(quote! {
        #[automatically_derived]
        impl #impl_g #json::Serializable for #name #ty_g #where_g {
            #extra
            #[allow(unused_variables, unused_mut, clippy::needless_question_mark)]
            fn serialize(
                &self,
                __encoder: &mut #json::JsonEncoder<'_>,
            ) -> ::core::result::Result<#json::__private::JsonElement, #json::SerializationException> {
                #serialize
            }
            #[allow(unused_variables, clippy::needless_question_mark)]
            fn deserialize(
                __decoder: &mut #json::JsonDecoder<'_>,
                __element: &#json::__private::JsonElement,
            ) -> ::core::result::Result<Self, #json::SerializationException> {
                #deserialize
            }
        }
    })
}

/// The trait's methods' bodies, and its other items (`IS_NULLABLE`, `coerces`).
struct Body {
    serialize: Ts,
    deserialize: Ts,
    extra: Ts,
    compared: Vec<Type>,
}

fn struct_code(json: &Ts, serial_name: &str, top: &Attrs, fields: &Fields) -> Result<Body> {
    let ignore = top.ignore_unknown_keys;
    if let Fields::Unnamed(u) = fields {
        if u.unnamed.len() != 1 {
            return Err(Error::new(
                u.span(),
                "kompoz: a `#[derive(Serializable)]` tuple struct has one field (a value class: written as its field)",
            ));
        }
        let ty = &u.unnamed[0].ty;
        return Ok(Body {
            serialize: quote!(__encoder.encode(&self.0)),
            deserialize: quote!(::core::result::Result::Ok(Self(__decoder.decode::<#ty>(__element)?))),
            extra: quote! {
                const IS_NULLABLE: bool = <#ty as #json::Serializable>::IS_NULLABLE;
                fn coerces(__decoder: &#json::JsonDecoder<'_>, __element: &#json::__private::JsonElement) -> bool {
                    <#ty as #json::Serializable>::coerces(__decoder, __element)
                }
            },
            compared: Vec::new(),
        });
    }
    let code = fields_code(json, fields, top.serial_names, top.default.is_some(), |_, m| quote!(&self.#m))?;
    let FieldsCode { encode, decode, build, known, compared } = code;
    Ok(Body {
        serialize: quote! {
            let mut __s = #json::__private::StructureEncoder::new();
            #(#encode)*
            ::core::result::Result::Ok(__s.end())
        },
        deserialize: quote! {
            let __s = #json::__private::begin_structure(__decoder, __element, #serial_name)?;
            __s.check_unknown_keys(__decoder, &[#(#known),*], #ignore)?;
            #(#decode)*
            ::core::result::Result::Ok(Self #build)
        },
        extra: quote!(),
        compared,
    })
}

fn enum_code(json: &Ts, base: &str, top: &Attrs, e: &DataEnum) -> Result<Body> {
    let mut variants = Vec::new();
    for v in &e.variants {
        let a = attrs(&v.attrs, Place::Variant)?;
        let name = a
            .serial_name
            .clone()
            .unwrap_or_else(|| top.serial_names.map_or(v.ident.to_string(), |r| r.variant(&v.ident.to_string())));
        variants.push((v, a, name));
    }
    let defaults: Vec<usize> =
        variants.iter().enumerate().filter(|(_, (_, a, _))| a.default_deserializer).map(|(i, _)| i).collect();
    if defaults.len() > 1 {
        return Err(Error::new(
            variants[defaults[1]].0.span(),
            "kompoz: one variant at most is the `#[default_deserializer]`",
        ));
    }
    let default_index = match defaults.first() {
        Some(i) => quote!(::core::option::Option::Some(#i)),
        None => quote!(::core::option::Option::None),
    };
    let all_unit = e.variants.iter().all(|v| matches!(v.fields, Fields::Unit));
    if all_unit && !top.sealed {
        // (an enum class: its entry's name)
        if top.discriminator.is_some() {
            return Err(Error::new(
                e.enum_token.span(),
                "kompoz: `#[json_class_discriminator]` is for a sealed enum (one with fields, or `#[sealed]`)",
            ));
        }
        let names: Vec<Ts> = variants
            .iter()
            .map(|(_, a, n)| {
                let alternatives = &a.json_names;
                quote!((#n, &[#(#alternatives),*]))
            })
            .collect();
        let encode = variants.iter().map(|(v, _, n)| {
            let id = &v.ident;
            quote!(Self::#id => ::core::result::Result::Ok(#json::__private::string(#n)),)
        });
        let decode = variants.iter().enumerate().map(|(i, (v, _, _))| {
            let id = &v.ident;
            quote!(#i => ::core::result::Result::Ok(Self::#id),)
        });
        return Ok(Body {
            serialize: quote!(match self { #(#encode)* }),
            deserialize: quote! {
                const __NAMES: &[(&str, &[&str])] = &[#(#names),*];
                match #json::__private::decode_enum(__decoder, __element, #base, __NAMES, #default_index)? {
                    #(#decode)*
                    _ => ::core::unreachable!("an entry's index"),
                }
            },
            extra: quote! {
                fn coerces(__decoder: &#json::JsonDecoder<'_>, __element: &#json::__private::JsonElement) -> bool {
                    #json::__private::enum_coerces(__decoder, __element, &[#(#names),*])
                }
            },
            compared: Vec::new(),
        });
    }
    // (a sealed class: its subclass's object, the discriminator first)
    let key = match &top.discriminator {
        Some(k) => quote!(::core::option::Option::Some(#k)),
        None => quote!(::core::option::Option::None),
    };
    let mut encode = Vec::new();
    let mut decode = Vec::new();
    let mut compared = Vec::new();
    for (i, (v, a, name)) in variants.iter().enumerate() {
        let id = &v.ident;
        let ignore = top.ignore_unknown_keys || a.default_deserializer;
        match &v.fields {
            Fields::Unnamed(u) if u.unnamed.len() == 1 => {
                let ty = &u.unnamed[0].ty;
                encode.push(quote! {
                    Self::#id(__f0) => {
                        let mut __s = #json::__private::StructureEncoder::polymorphic(__encoder, #key, #base, #name);
                        let __inner = __encoder.encode(__f0)?;
                        __s.flatten(__encoder, __inner, #name)?;
                        ::core::result::Result::Ok(__s.end())
                    }
                });
                decode.push(quote! {
                    #i => {
                        let __inner = __decoder.decode::<#ty>(__element);
                        #json::__private::end_polymorphic(__decoder);
                        ::core::result::Result::Ok(Self::#id(__inner?))
                    }
                });
            }
            Fields::Unnamed(u) => {
                return Err(Error::new(
                    u.span(),
                    "kompoz: a sealed enum's variant has named fields, or one field whose type is a class (`V(Inner)`: Inner's properties)",
                ));
            }
            fields => {
                let bindings: Vec<Ts> = fields
                    .iter()
                    .enumerate()
                    .map(|(j, f)| {
                        let local = format_ident!("__b{j}");
                        let fid = f.ident.as_ref().expect("a named field");
                        quote!(#fid: #local)
                    })
                    .collect();
                let code = fields_code(json, fields, None, false, |j, _| {
                    let local = format_ident!("__b{j}");
                    quote!(#local)
                })?;
                let FieldsCode { encode: fe, decode: fd, build, known, compared: c } = code;
                compared.extend(c);
                let pattern = match fields {
                    Fields::Named(_) => quote!(Self::#id { #(#bindings),* }),
                    _ => quote!(Self::#id),
                };
                encode.push(quote! {
                    #pattern => {
                        let mut __s = #json::__private::StructureEncoder::polymorphic(__encoder, #key, #base, #name);
                        #(#fe)*
                        ::core::result::Result::Ok(__s.end())
                    }
                });
                decode.push(quote! {
                    #i => {
                        let __s = #json::__private::begin_structure(__decoder, __element, #name)?;
                        __s.check_unknown_keys(__decoder, &[#(#known),*], #ignore)?;
                        #(#fd)*
                        ::core::result::Result::Ok(Self::#id #build)
                    }
                });
            }
        }
    }
    let names = variants.iter().map(|(_, _, n)| n);
    Ok(Body {
        serialize: quote!(match self { #(#encode)* }),
        deserialize: quote! {
            match #json::__private::begin_polymorphic(__decoder, __element, #base, #key, &[#(#names),*], #default_index)? {
                #(#decode)*
                _ => ::core::unreachable!("a subclass's index"),
            }
        },
        extra: quote!(),
        compared,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(s: &str) -> Rule {
        Rule::parse(&LitStr::new(s, proc_macro2::Span::call_site())).expect(s)
    }

    #[test]
    fn the_name_rules_are_serdes() {
        for (r, variant, field) in [
            ("lowercase", "fileofferresponse", "transfer_id"),
            ("UPPERCASE", "FILEOFFERRESPONSE", "TRANSFER_ID"),
            ("PascalCase", "FileOfferResponse", "TransferId"),
            ("camelCase", "fileOfferResponse", "transferId"),
            ("snake_case", "file_offer_response", "transfer_id"),
            ("SCREAMING_SNAKE_CASE", "FILE_OFFER_RESPONSE", "TRANSFER_ID"),
            ("kebab-case", "file-offer-response", "transfer-id"),
            ("SCREAMING-KEBAB-CASE", "FILE-OFFER-RESPONSE", "TRANSFER-ID"),
        ] {
            assert_eq!(rule(r).variant("FileOfferResponse"), variant, "{r}");
            assert_eq!(rule(r).field("transfer_id"), field, "{r}");
        }
        assert!(Rule::parse(&LitStr::new("Title Case", proc_macro2::Span::call_site())).is_err());
    }

    fn error(input: DeriveInput) -> String {
        derive(input).expect_err("refused").to_string()
    }

    #[test]
    fn an_attribute_out_of_its_place_and_a_shape_without_json_are_errors() {
        let e = error(parse_quote! {
            struct S {
                #[default_deserializer]
                a: u8,
            }
        });
        assert!(e.contains("isn't for"), "{e}");
        let e = error(parse_quote! {
            enum E {
                A(u8, u8),
            }
        });
        assert!(e.contains("sealed enum's variant"), "{e}");
        let e = error(parse_quote! {
            struct T(u8, u8);
        });
        assert!(e.contains("tuple struct has one field"), "{e}");
        let e = error(parse_quote! {
            #[serial_names("Title Case")]
            enum E {
                A,
            }
        });
        assert!(e.contains("serial_names"), "{e}");
    }

    #[test]
    fn a_well_formed_type_derives() {
        let code = derive(parse_quote! {
            #[serial_names("snake_case")]
            enum Message {
                PairRequest,
                Hello { name: String, #[default_value] #[encode_default(never)] quiet: bool },
                #[default_deserializer]
                Unknown,
            }
        })
        .expect("derives")
        .to_string();
        assert!(code.contains("\"pair_request\"") && code.contains("\"hello\""), "{code}");
    }
}
