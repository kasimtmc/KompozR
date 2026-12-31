//! (stage 20) kotlinx.serialization's `@Serializable` classes as kompoz-json's typed JSON (`Json.encodeToString(value)`,
//! `Json.decodeFromString<T>(text)`, Ktor's `body<T>()`): which of the user's classes kotlinx writes as JSON, and how.
//!
//! - a data class, a plain final class, a value class: through a hidden class of its constructor's properties
//!   (`__KzUserJson`, `#[derive(Serializable)]`: each property under its Kotlin name or `@SerialName`, its default
//!   value Kotlin's, `@Transient` left out, `@EncodeDefault`, `@JsonNames`), read back by the class's constructor
//!   (so a value read is made as Kotlin's are: its `init` blocks run, its class known to `is` and `::class`);
//! - an object (`object`, `data object`): `{}`, read back as the object;
//! - an enum class (every one: kotlinx writes them without `@Serializable` too): the derive on its enum, an entry
//!   its name or `@SerialName`;
//! - a sealed class or interface: the derive on its enum of cases — the class discriminator (`"type"`, its
//!   `@JsonClassDiscriminator`) holding the case's serial name, then the case's properties;
//! - each type's serial name kotlinx's: its `@SerialName`, else its qualified name (`Shape.Circle`,
//!   `com.example.Shape.Circle`); its floats written as Kotlin writes them (`1.0E16`: `#[kotlin_floats]`).
//!
//! What kotlinx writes that these don't take keeps no JSON (rustc names what `encodeToString` lacks): a property
//! of the class's body with a backing field (but `@Transient` ones), a base class holding state, a generic class, a
//! property of its own serializer (`@Serializable(with = …)`) or `@Contextual`, a local class, an open or abstract
//! class. Everything is in the umbrella crate's `__kotlin_json!` (nothing without the `json` feature).

use super::super::expr;
use super::*;

/// Whether `annotations` have `@name`.
fn annotated(annotations: &[Annotation], name: &str) -> bool {
    annotations.iter().any(|a| a.name.last().name == name)
}

/// The string arguments of `@name(…)` among `annotations` (`@JsonNames("a", "b")`).
fn string_args(annotations: &[Annotation], name: &str) -> Vec<String> {
    let Some(a) = annotations.iter().find(|a| a.name.last().name == name) else { return Vec::new() };
    a.args
        .iter()
        .flatten()
        .filter_map(|arg| match &arg.value.kind {
            ExprKind::String(lit) => match lit.parts.as_slice() {
                [StringPart::Text { text, .. }] => Some(text.clone()),
                [] => Some(String::new()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// `@EncodeDefault`'s mode among `annotations` (bare: `ALWAYS`).
fn encode_default(annotations: &[Annotation]) -> Option<&'static str> {
    let a = annotations.iter().find(|a| a.name.last().name == "EncodeDefault")?;
    let mode = a.args.as_deref().and_then(|args| args.first()).map(|arg| match &arg.value.kind {
        ExprKind::Member { name, .. } => name.name.clone(),
        ExprKind::Name(n) => n.name.clone(),
        _ => String::new(),
    });
    Some(match mode.as_deref() {
        Some("NEVER") => "never",
        _ => "always",
    })
}

/// Whether a body's member is a property kotlinx writes: one with a backing field, not `@Transient` (a computed
/// one, `val x get() = …`, and a delegated one, `by lazy`, have none).
fn stored(m: &Member) -> bool {
    match m {
        Member::Decl(Decl::Property(p)) => {
            !(p.getter.is_some() && matches!(p.init, PropertyInit::None))
                && !p.is_delegated()
                && !annotated(&p.annotations, "Transient")
        }
        _ => false,
    }
}

impl Gen<'_, '_> {
    /// Whether kotlinx writes the user's class `d` as JSON, as this module does (see its doc).
    pub(crate) fn json_class(&self, d: &ClassDecl) -> bool {
        self.json_decl(d, &mut Vec::new())
    }

    fn json_decl(&self, d: &ClassDecl, seen: &mut Vec<String>) -> bool {
        // (a type that holds itself, `data class Node(val children: List<Node>)`: as it is found to be)
        if seen.contains(&d.info.rust) {
            return true;
        }
        seen.push(d.info.rust.clone());
        let ok = self.json_decl_of(d, seen);
        seen.pop();
        ok
    }

    fn json_decl_of(&self, d: &ClassDecl, seen: &mut Vec<String>) -> bool {
        use super::super::hierarchy::Inherit;
        // (a local class: Kotlin's qualified name null — no serial name kotlinx would give it)
        if self.kotlin_class_names(&d.info.rust, &d.info.kotlin).1.is_none() {
            return false;
        }
        match &d.ast {
            ClassAst::Object(o) => {
                !o.is_companion() && annotated(&o.annotations, "Serializable") && self.stateless_base(d)
            }
            ClassAst::Class(c) => match (d.info.shape, d.info.inherit) {
                (Shape::Enum, _) => true,
                (Shape::Data | Shape::Plain, Inherit::Final) => {
                    annotated(&c.annotations, "Serializable")
                        && c.type_params.is_empty()
                        && d.info.inner.is_none()
                        && !c.body.members.iter().any(stored)
                        && c.supers.iter().all(|s| s.delegate.is_none())
                        && self.stateless_base(d)
                        && c.primary_constructor.iter().flat_map(|p| &p.params).all(|p| {
                            p.property.is_some()
                                && !super::custom_serializer(&p.param)
                                && !annotated(&p.param.annotations, "Contextual")
                                && (annotated(&p.param.annotations, "Transient")
                                    || p.param.ty.as_ref().is_some_and(|t| self.json_type(t, seen)))
                        })
                }
                (_, Inherit::Sealed) => {
                    annotated(&c.annotations, "Serializable")
                        && c.type_params.is_empty()
                        && c.primary_constructor.as_ref().is_none_or(|p| p.params.is_empty())
                        && !c.body.members.iter().any(stored)
                        && self.stateless_base(d)
                        && {
                            let cases = self.sealed_cases(&d.info.rust);
                            !cases.is_empty()
                                && cases.iter().all(|(_, r)| {
                                    self.decl_of(r).is_some_and(|cd| {
                                        let final_case = match &cd.ast {
                                            ClassAst::Object(_) => true,
                                            ClassAst::Class(_) => cd.info.inherit == Inherit::Final,
                                        };
                                        final_case && self.json_decl(&cd, seen)
                                    })
                                })
                        }
                }
                _ => false,
            },
        }
    }

    /// Whether `d`'s base class (if it has one of the user's) holds nothing kotlinx would write: no constructor
    /// parameters, no stored properties, no `init` blocks, its own base so too; an API's base class isn't.
    fn stateless_base(&self, d: &ClassDecl) -> bool {
        use super::super::hierarchy::SuperKind;
        let Some(s) = self.superclass(d) else { return true };
        let SuperKind::Class(r) = &s.kind else { return false };
        let Some(b) = self.decl_of(r) else { return false };
        let ClassAst::Class(c) = &b.ast else { return false };
        c.primary_constructor.as_ref().is_none_or(|p| p.params.is_empty())
            && !c.body.members.iter().any(|m| matches!(m, Member::Init(_)) || stored(m))
            && self.stateless_base(&b)
    }

    /// A type kotlinx writes, of [`Self::json_class`]'s: a number, `Boolean`, `Char`, `String`, a list, set or map
    /// of them, a JSON element, one of the user's classes it writes, one of them nullable.
    fn json_type(&self, t: &Type, seen: &mut Vec<String>) -> bool {
        let TypeKind::Named(segs) = &t.kind else { return false };
        if !t.annotations.is_empty() {
            return false;
        }
        let name = segs.iter().map(|s| s.name.name.as_str()).collect::<Vec<_>>().join(".");
        let args: Vec<&Type> = segs
            .iter()
            .flat_map(|s| &s.args)
            .filter_map(|a| match a {
                TypeArg::Type { ty, .. } => Some(ty),
                TypeArg::Star(_) => None,
            })
            .collect();
        if let Some(u) = self.user_class(&name) {
            let rust = u.rust.clone();
            return args.is_empty() && self.decl_of(&rust).is_some_and(|d| self.json_decl(&d, seen));
        }
        match (name.as_str(), args.as_slice()) {
            (
                "Int" | "Long" | "Short" | "Byte" | "UInt" | "ULong" | "UShort" | "UByte" | "Float" | "Double"
                | "Boolean" | "Char" | "String",
                [],
            ) => true,
            ("IntArray" | "LongArray" | "ByteArray", []) => true,
            ("JsonElement" | "JsonObject" | "JsonArray" | "JsonPrimitive", []) => true,
            (
                "List" | "Collection" | "Iterable" | "Array" | "MutableList" | "ArrayList" | "Set" | "MutableSet"
                | "HashSet" | "LinkedHashSet",
                [a],
            ) => self.json_type(a, seen),
            ("Map" | "MutableMap" | "HashMap" | "LinkedHashMap", [k, v]) => {
                self.json_type(k, seen) && self.json_type(v, seen)
            }
            _ => false,
        }
    }

    /// The serial name kotlinx gives the user's class `rust`: its `@SerialName`, else its qualified name.
    fn json_serial_name(&self, rust: &str, kotlin: &str, annotations: &[Annotation]) -> String {
        super::serial::serial_name(annotations)
            .or_else(|| self.kotlin_class_names(rust, kotlin).1)
            .unwrap_or_else(|| kotlin.to_string())
    }

    /// The umbrella crate's path where the class is written as JSON ([`Self::json_class`]); none elsewhere (Rust
    /// outside the umbrella crate has no `__kotlin_json!`).
    fn json_umbrella(&self, d: &ClassDecl, span: Span) -> Option<TokenStream> {
        let u = self.cx.paths.umbrella.as_ref()?;
        self.json_class(d).then(|| respan(u.clone(), span))
    }

    /// (An enum class, a sealed class or interface.) The derive on its enum and the enum's attributes, and each
    /// entry's or case's (by the variant's Rust name), where it is written as JSON; none elsewhere.
    pub(crate) fn json_enum_attrs(
        &self,
        d: &ClassDecl,
        span: Span,
    ) -> Option<(TokenStream, HashMap<String, TokenStream>)> {
        let u = self.json_umbrella(d, span)?;
        let ClassAst::Class(c) = &d.ast else { return None };
        let name = self.json_serial_name(&d.info.rust, &d.info.kotlin, &c.annotations);
        let mut variants = HashMap::new();
        let mut attrs = quote_spanned!(span=> #[derive(#u::__KotlinSerializable)] #[serial_name(#name)]);
        if d.info.shape == Shape::Enum {
            for e in &c.enum_entries {
                if let Some(n) = super::serial::serial_name(&e.annotations) {
                    variants.insert(e.name.name.clone(), quote_spanned!(span=> #[serial_name(#n)]));
                }
            }
        } else {
            for (v, r) in self.sealed_cases(&d.info.rust) {
                let Some(cd) = self.decl_of(&r) else { continue };
                let annotations = match &cd.ast {
                    ClassAst::Class(k) => k.annotations.clone(),
                    ClassAst::Object(o) => o.annotations.clone(),
                };
                let n = self.json_serial_name(&cd.info.rust, &cd.info.kotlin, &annotations);
                variants.insert(v, quote_spanned!(span=> #[serial_name(#n)]));
            }
            if let Some(k) = string_args(&c.annotations, "JsonClassDiscriminator").first() {
                attrs.extend(quote_spanned!(span=> #[json_class_discriminator(#k)]));
            }
        }
        if annotated(&c.annotations, "JsonIgnoreUnknownKeys") {
            attrs.extend(quote_spanned!(span=> #[json_ignore_unknown_keys]));
        }
        Some((attrs, variants))
    }

    /// (A data class, a plain final class, a value class, an object.) Its `Serializable` through its hidden class of
    /// what kotlinx writes (see the module's doc), in the umbrella's `__kotlin_json!`; nothing for another.
    pub(super) fn json_impl(&mut self, d: &ClassDecl) -> TokenStream {
        let span = self.span(class_loc(&d.ast));
        let Some(u) = self.json_umbrella(d, span) else { return quote!() };
        let name = ident(&d.info.rust, span);
        let surrogate = format_ident!("__Kz{}Json", d.info.rust, span = span);
        let allow = class_allow(span);
        let json = quote_spanned!(span=> #u::json);
        let (annotations, decl, build) = match &d.ast {
            ClassAst::Object(o) => (
                o.annotations.clone(),
                quote_spanned!(span=> struct #surrogate {}),
                (quote_spanned!(span=> #surrogate {}), quote_spanned!(span=> #name::__kz_object())),
            ),
            ClassAst::Class(c)
                if matches!(d.info.shape, Shape::Data | Shape::Plain)
                    && d.info.inherit == super::super::hierarchy::Inherit::Final =>
            {
                let c = (**c).clone();
                let params: Vec<ConstructorParam> =
                    c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
                let mut fields = Vec::new();
                let mut tys = Vec::new();
                let mut values = Vec::new();
                let mut args = Vec::new();
                for (k, cp) in params.iter().enumerate() {
                    let p = &cp.param;
                    let Some(ty) = &p.ty else { return quote!() };
                    let pspan = self.span(p.loc);
                    let t = self.rust_type(ty, TypePos::Value);
                    let getter = ident(&snake(&p.name.name), pspan);
                    // (its default value, as the constructor's: an `Option`'s a nullable property's)
                    let default = p.default.as_ref().map(|e| {
                        let saved = std::mem::take(&mut self.scopes);
                        self.scopes = vec![HashMap::new()];
                        let v = self.value_want(e, expr::Want { some: ty.nullable, ..Default::default() });
                        self.scopes = saved;
                        v
                    });
                    if annotated(&p.annotations, "Transient") {
                        // (kotlinx's rule: what isn't read takes its default)
                        let Some(v) = default else {
                            self.error(
                                p.loc,
                                "a `@Transient` property needs a default value (kotlinx.serialization's rule)",
                            );
                            return quote!();
                        };
                        args.push(v);
                        continue;
                    }
                    let field = format_ident!("__kz_{k}", span = pspan);
                    let key = super::serial::serial_name(&p.annotations).unwrap_or_else(|| p.name.name.clone());
                    let mut attrs = quote_spanned!(pspan=> #[serial_name(#key)]);
                    if let Some(v) = &default {
                        attrs.extend(quote_spanned!(pspan=> #[default_value(#v)]));
                        if let Some(mode) = encode_default(&p.annotations) {
                            let mode = proc_macro2::Ident::new(mode, pspan);
                            attrs.extend(quote_spanned!(pspan=> #[encode_default(#mode)]));
                        }
                    }
                    let alternatives = string_args(&p.annotations, "JsonNames");
                    if !alternatives.is_empty() {
                        attrs.extend(quote_spanned!(pspan=> #[json_names(#(#alternatives),*)]));
                    }
                    fields.push(quote_spanned!(pspan=> #attrs #field: #t));
                    tys.push(t);
                    values.push(quote_spanned!(pspan=> #field: self.#getter()));
                    args.push(quote_spanned!(pspan=> __kz_v.#field));
                }
                let made = quote_spanned!(span=> #name::__kz_new(#(#args),*));
                if c.is_value() {
                    // (a value class: its one property's value)
                    let Some(ty) = tys.first() else { return quote!() };
                    let getter = params.first().map(|p| ident(&snake(&p.param.name.name), span));
                    (
                        c.annotations.clone(),
                        quote_spanned!(span=> struct #surrogate(#ty);),
                        (
                            quote_spanned!(span=> #surrogate(self.#getter())),
                            quote_spanned!(span=> #name::__kz_new(__kz_v.0)),
                        ),
                    )
                } else {
                    (
                        c.annotations.clone(),
                        quote_spanned!(span=> struct #surrogate { #(#fields),* }),
                        (quote_spanned!(span=> #surrogate { #(#values),* }), made),
                    )
                }
            }
            _ => return quote!(),
        };
        let serial_name = self.json_serial_name(&d.info.rust, &d.info.kotlin, &annotations);
        let ignore = if annotated(&annotations, "JsonIgnoreUnknownKeys") {
            quote_spanned!(span=> #[json_ignore_unknown_keys])
        } else {
            quote!()
        };
        let (written, read) = build;
        quote_spanned! {span=>
            #u::__kotlin_json! {
                #[doc(hidden)]
                #[allow(non_camel_case_types, dead_code)]
                #[derive(#json::Serializable)]
                #[serial_name(#serial_name)]
                #[kotlin_floats]
                #ignore
                #decl

                #allow
                impl #json::Serializable for #name {
                    const IS_NULLABLE: bool = <#surrogate as #json::Serializable>::IS_NULLABLE;
                    fn serialize(
                        &self,
                        __kz_encoder: &mut #json::JsonEncoder<'_>,
                    ) -> ::core::result::Result<#json::JsonElement, #json::SerializationException> {
                        #json::Serializable::serialize(&#written, __kz_encoder)
                    }
                    #[allow(unused_variables)]
                    fn deserialize(
                        __kz_decoder: &mut #json::JsonDecoder<'_>,
                        __kz_element: &#json::JsonElement,
                    ) -> ::core::result::Result<Self, #json::SerializationException> {
                        let __kz_v = <#surrogate as #json::Serializable>::deserialize(__kz_decoder, __kz_element)?;
                        ::core::result::Result::Ok(#read)
                    }
                    fn coerces(__kz_decoder: &#json::JsonDecoder<'_>, __kz_element: &#json::JsonElement) -> bool {
                        <#surrogate as #json::Serializable>::coerces(__kz_decoder, __kz_element)
                    }
                }
            }
        }
    }
}
