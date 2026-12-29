//! `Parcelable` and `@Serializable` classes: their `Saveable` impls, typed navigation routes and `serializer()`.

use super::super::hierarchy;
use super::*;

/// `@SerialName("…")`'s name, of a class's or a property's annotations.
pub(super) fn serial_name(annotations: &[Annotation]) -> Option<String> {
    annotations.iter().filter(|a| a.name.last().name == "SerialName").find_map(|a| match a.args.as_deref() {
        Some([arg]) => match &arg.value.kind {
            ExprKind::String(lit) => match lit.parts.as_slice() {
                [StringPart::Text { text, .. }] => Some(text.clone()),
                [] => Some(String::new()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

impl Gen<'_, '_> {
    /// ((stage 15 closing) A class implementing android.os's `Parcelable`: `Saveable` as Android keeps it in a
    /// `Bundle` — what it writes into a parcel (`writeToParcel`), read back by its companion `CREATOR`'s
    /// `createFromParcel` (a `Parcelable.Creator<P?>`'s null: not restored); a `@Parcelize` one's (kotlin-parcelize's,
    /// no `CREATOR` written) by its constructor, given its properties' values in their order.)
    pub(super) fn parcelable_class(&mut self, d: &ClassDecl) -> TokenStream {
        use hierarchy::Inherit;
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        if !matches!(d.info.shape, Shape::Data | Shape::Plain) || d.info.inherit != Inherit::Final {
            return quote!();
        }
        let named = |t: &Type, n: &str| t.simple_name().is_some_and(|s| s == n);
        if !c.supers.iter().any(|s| named(&s.ty, "Parcelable")) {
            return quote!();
        }
        let span = self.span(c.loc);
        let rt = respan(self.rt().clone(), span);
        let kt = self.kt(span);
        let allow = class_allow(span);
        let name = ident(&d.info.rust, span);
        let restore = if parcelized(c) {
            let mut values = Vec::new();
            for p in c.primary_constructor.iter().flat_map(|p| p.params.iter()) {
                let Some(ty) = &p.param.ty else { return quote!() };
                // ((stage 16) kotlin-parcelize's error: it writes the constructor's properties)
                if p.property.is_none() {
                    self.error(
                        p.param.loc,
                        "a `@Parcelize` class's constructor parameter must be a `val` or `var` (kotlin-parcelize's rule)",
                    );
                    return quote!();
                }
                let t = self.rust_type(ty, TypePos::Value);
                values.push(quote_spanned!(span=> <#t as #rt::Saveable>::restore(&__kz_parcel.read_value())?));
            }
            quote_spanned! {span=>
                let __kz_parcel = #kt::Parcel::of_saved_value(__kz_saved)?;
                ::core::option::Option::Some(#name::__kz_new(#(#values),*))
            }
        } else {
            // (the companion `CREATOR : Parcelable.Creator<P>` (or `<P?>`) the class's own)
            let creator_of = |supers: &[SuperType]| {
                supers.iter().find_map(|s| {
                    let TypeKind::Named(segs) = &s.ty.kind else { return None };
                    (segs.last().is_some_and(|l| l.name.name == "Creator")).then(|| segs.last().cloned()).flatten()
                })
            };
            let companion = c.companion();
            let creator = companion.and_then(|o| creator_of(&o.supers));
            // ((stage 16) Java's form, a companion's `@JvmField val CREATOR = object : Parcelable.Creator<P> { … }`:
            // that object's)
            let creator_property = companion.and_then(|o| {
                o.body.members.iter().find_map(|m| match m {
                    Member::Decl(Decl::Property(p)) => match (&p.binding, &p.init) {
                        (Binding::Name(n), PropertyInit::Value(e)) if n.name == "CREATOR" => {
                            let made = match &e.kind {
                                ExprKind::Object { supers, .. } => creator_of(supers),
                                _ => None,
                            };
                            let typed = p.ty.as_ref().and_then(|t| match &t.kind {
                                TypeKind::Named(segs) if segs.last().is_some_and(|l| l.name.name == "Creator") => {
                                    segs.last().cloned()
                                }
                                _ => None,
                            });
                            Some((n.clone(), typed.or(made)))
                        }
                        _ => None,
                    },
                    _ => None,
                })
            });
            match (creator, creator_property) {
                (Some(creator), _) => {
                    let nullable = matches!(creator.args.first(), Some(TypeArg::Type { ty, .. }) if ty.nullable);
                    let flatten = if nullable { quote_spanned!(span=> .flatten()) } else { quote!() };
                    quote_spanned! {span=>
                        #kt::restore_parcelable(__kz_saved, |__kz_parcel| {
                            #kt::ParcelableCreator::create_from_parcel(&#name::Companion, __kz_parcel)
                        })#flatten
                    }
                }
                (None, Some((n, creator))) => {
                    let nullable = creator
                        .as_ref()
                        .is_some_and(|c| matches!(c.args.first(), Some(TypeArg::Type { ty, .. }) if ty.nullable));
                    let flatten = if nullable { quote_spanned!(span=> .flatten()) } else { quote!() };
                    let getter = ident(&snake(&n.name), span);
                    quote_spanned! {span=>
                        #kt::restore_parcelable(__kz_saved, |__kz_parcel| {
                            #kt::ParcelableCreator::create_from_parcel(&*#name::Companion.#getter(), __kz_parcel)
                        })#flatten
                    }
                }
                // ((stage 16) no `CREATOR`: Kotlin compiles it, Android's unparceling throws — so does its restore)
                (None, None) => {
                    let message = format!(
                        "Parcelable protocol requires a Parcelable.Creator object called CREATOR on class {}",
                        d.info.kotlin
                    );
                    quote_spanned! {span=>
                        let _ = __kz_saved;
                        #kt::panic_kt("BadParcelableException", #message)
                    }
                }
            }
        };
        quote_spanned! {span=>
            #allow
            impl #rt::Saveable for #name {
                fn save(&self) -> #rt::SavedValue {
                    #kt::save_parcelable(self)
                }
                #[allow(unused_variables, clippy::question_mark)]
                fn restore(__kz_saved: &#rt::SavedValue) -> ::core::option::Option<Self> {
                    #restore
                }
            }
        }
    }

    /// ((stage 14 WPD) A `@Serializable` plain class (final or open: Kotlin's reference, not a data class's derive)
    /// or sealed class: `Saveable` as kotlinx serializes it — a class a map of its constructor's properties by their
    /// Kotlin names (read back through its constructor: every one of them a property, each given), a sealed class
    /// its case's name under `"type"` and the case's value under `"value"` —, and its companion `serializer()`.)
    pub(super) fn serializable_class(&mut self, d: &ClassDecl) -> TokenStream {
        use hierarchy::Inherit;
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let c = (**c).clone();
        if !c.annotations.iter().any(|a| a.name.last().name == "Serializable") {
            return quote!();
        }
        let span = self.span(c.loc);
        let rt = respan(self.rt().clone(), span);
        let allow = class_allow(span);
        let name = ident(&d.info.rust, span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let (save, restore, descriptor) = match (d.info.shape, d.info.inherit) {
            (Shape::Plain, Inherit::Final | Inherit::Open) if c.type_params.is_empty() => {
                let params: Vec<ConstructorParam> =
                    c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
                let (mut saves, mut restores, mut elements) = (Vec::new(), Vec::new(), Vec::new());
                for p in &params {
                    let Some(ty) = &p.param.ty else { return quote!() };
                    // ((stage 16) kotlinx.serialization's error: it serializes the constructor's properties)
                    if p.property.is_none() {
                        self.error(
                            p.param.loc,
                            "a `@Serializable` class's constructor parameter must be a `val` or `var` \
                             (kotlinx.serialization's rule)",
                        );
                        return quote!();
                    }
                    let key = p.param.name.name.clone();
                    let getter = ident(&snake(&key), span);
                    let t = self.rust_type(ty, TypePos::Value);
                    // ((stage 14 FINAL) `@Serializable(with = UUIDSerializer::class) val uuid: UUID`: written and
                    // read by that serializer)
                    match self.serializer_with(&p.param.annotations, span) {
                        Some(sv) => {
                            saves.push(
                                quote_spanned!(span=> (#key, #rt::IntoSaver::into_saver(#sv).save(&self.#getter()))),
                            );
                            restores.push(
                                quote_spanned!(span=> #rt::IntoSaver::<#t>::into_saver(#sv).restore(__kz_map.get(#key)?)?),
                            );
                        }
                        None => {
                            saves.push(quote_spanned!(span=> (#key, #rt::Saveable::save(&self.#getter()))));
                            restores.push(quote_spanned!(span=> <#t as #rt::Saveable>::restore(__kz_map.get(#key)?)?));
                        }
                    }
                    elements.push(quote_spanned!(span=> #rt::SerialElement::of::<#t>(#key, false)));
                }
                (
                    quote_spanned!(span=> #rt::SavedValue::map::<&str>([#(#saves),*])),
                    quote_spanned!(span=> let __kz_map = __kz_saved.as_map()?; ::core::option::Option::Some(#name(#(#restores),*))),
                    quote_spanned!(span=> #rt::SerialDescriptor::class(::core::any::type_name::<Self>(), ::std::vec![#(#elements),*])),
                )
            }
            (_, Inherit::Sealed) if c.type_params.is_empty() && d.info.shape != Shape::Interface => {
                let cases = self.sealed_cases(&d.info.rust);
                let vs: Vec<proc_macro2::Ident> = cases.iter().map(|(v, _)| ident(v, span)).collect();
                let names: Vec<String> = cases.iter().map(|(v, _)| v.clone()).collect();
                let tys: Vec<proc_macro2::Ident> = cases.iter().map(|(_, r)| ident(r, span)).collect();
                (
                    quote_spanned! {span=>
                        match self {
                            #(#name::#vs(v) => #rt::SavedValue::map::<&str>([
                                ("type", #rt::SavedValue::from(#names)),
                                ("value", #rt::Saveable::save(v)),
                            ]),)*
                        }
                    },
                    quote_spanned! {span=>
                        let __kz_value = __kz_saved.get("value");
                        match __kz_saved.get("type").as_str()? {
                            #(#names => <#tys as #rt::Saveable>::restore(__kz_value).map(#name::#vs),)*
                            _ => ::core::option::Option::None,
                        }
                    },
                    quote_spanned!(span=> #rt::SerialDescriptor::new(::core::any::type_name::<Self>(), #rt::SerialKind::Contextual)),
                )
            }
            _ => return quote!(),
        };
        quote_spanned! {span=>
            #allow
            impl #rt::Saveable for #name {
                fn descriptor() -> #rt::SerialDescriptor {
                    #descriptor
                }
                fn save(&self) -> #rt::SavedValue {
                    #save
                }
                #[allow(unused_variables, clippy::question_mark)]
                fn restore(__kz_saved: &#rt::SavedValue) -> ::core::option::Option<Self> {
                    #restore
                }
            }
            #allow
            impl #name {
                #[allow(dead_code)]
                #vis fn serializer() -> #rt::Saver<Self> {
                    #rt::serializer::<Self>()
                }
            }
        }
    }

    /// (stage 14 FINAL) The serializer `@Serializable(with = S::class)` among `annotations` names, as a value: the
    /// object `S` (its base's struct where it is one's, `KSerializer<T>`), a class's `S()`; none for another.
    pub(super) fn serializer_with(&mut self, annotations: &[Annotation], span: Span) -> Option<TokenStream> {
        let a = annotations.iter().find(|a| a.name.last().name == "Serializable")?;
        let with = a.args.as_deref()?.iter().find(|x| x.name.as_ref().is_some_and(|n| n.name == "with"))?;
        let ExprKind::CallableRef { receiver: Some(r), name } = &with.value.kind else { return None };
        let ExprKind::Name(n) = &r.kind else { return None };
        if name.name != "class" {
            return None;
        }
        let c = self.user_class(&n.name)?.clone();
        match c.shape {
            Shape::Object => self.user_name_value(&n.name, span).map(|(v, _)| v),
            Shape::Plain => {
                let i = ident(&c.rust, span);
                Some(quote_spanned!(span=> #i()))
            }
            _ => None,
        }
    }

    /// ((stage 14 FINAL) A `@Serializable` plain class: a typed route of its constructor's properties and a route's
    /// value — navigation-compose's `@Serializable class User(val id: WrappedUUID)`, a route whose argument's NavType
    /// is the typeMap's, `@Serializable class WrappedUUID(…)` —: `#[derive(Route, RouteValue)]` with
    /// `#[route(class(…))]` (only a route's value where a property has a serializer of its own).)
    pub(super) fn plain_route_attrs(&mut self, c: &Class, span: Span) -> TokenStream {
        if !c.annotations.iter().any(|a| a.name.last().name == "Serializable") || !c.type_params.is_empty() {
            return quote!();
        }
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        if params.iter().any(|p| p.property.is_none() || p.param.ty.is_none()) {
            return quote!();
        }
        if params.iter().any(|p| custom_serializer(&p.param)) {
            let (_, value) = self.route_derives(span);
            return quote_spanned!(span=> #[derive(#value)]);
        }
        let fields: Vec<TokenStream> = params
            .iter()
            .map(|p| {
                let n = proc_macro2::Ident::new(&p.param.name.name, span);
                let t = self.rust_type(p.param.ty.as_ref().expect("its type"), TypePos::Value);
                quote_spanned!(span=> #n: #t)
            })
            .collect();
        // (`@SerialName("…")`: the route's name, as a data class's)
        let named = self.route_derive(&c.annotations, span).into_iter().skip(2).collect::<TokenStream>();
        let (route, value) = self.route_derives(span);
        quote_spanned!(span=> #[derive(#route, #value)] #named #[route(class(#(#fields),*))])
    }

    /// The derives `Route` and `RouteValue`: (stage 20 K1) the umbrella crate's `__KotlinRoute` and `__KotlinRouteValue`
    /// — kompoz-navigation's with the `navigation` feature, nothing without it (a `@Serializable` class of an app
    /// without navigation, Ktor's `body<Release>()`'s) —, the prelude's outside it.
    fn route_derives(&self, span: Span) -> (TokenStream, TokenStream) {
        match self.cx.paths.umbrella.as_ref() {
            Some(u) => {
                let u = respan(u.clone(), span);
                (quote_spanned!(span=> #u::__KotlinRoute), quote_spanned!(span=> #u::__KotlinRouteValue))
            }
            None => (quote_spanned!(span=> Route), quote_spanned!(span=> RouteValue)),
        }
    }

    /// `#[derive(Route, Saveable)]` for `@Serializable`.
    pub(super) fn route_derive(&self, annotations: &[Annotation], span: Span) -> TokenStream {
        if annotations.iter().any(|a| a.name.last().name == "Serializable") {
            // ((stage 14 WPD) `@SerialName("login")`: the route's name)
            let serial_name = serial_name(annotations);
            // (and saved as kotlinx serializes it: `#[derive(Saveable)]`, what a back stack's keys, `rememberSerializable`
            // and `encodeToSavedState` take)
            let rt = respan(self.rt().clone(), span);
            let (route, _) = self.route_derives(span);
            match serial_name {
                Some(n) => quote_spanned!(span=> #[derive(#route, #rt::Saveable)] #[route(name = #n)]),
                None => quote_spanned!(span=> #[derive(#route, #rt::Saveable)]),
            }
        } else {
            quote!()
        }
    }

    /// ((stage 14 WPD) A `@Serializable` class's companion `serializer()` (kotlinx's generated one: `Home.serializer()`):
    /// its `Saver`, `serializer::<Self>()`; nothing for another class (`route` empty).)
    pub(super) fn serializer_fn(
        &self,
        route: &TokenStream,
        vis: &TokenStream,
        header: TokenStream,
        span: Span,
    ) -> TokenStream {
        if route.is_empty() {
            return quote!();
        }
        let rt = respan(self.rt().clone(), span);
        quote_spanned! {span=>
            #header {
                #[allow(dead_code)]
                #vis fn serializer() -> #rt::Saver<Self> {
                    #rt::serializer::<Self>()
                }
            }
        }
    }

    /// (stage 20 K1) kompoz-json's `#[derive(Serializable)]` of a data class [`Self::json_derivable`] (none: another
    /// class, or Rust outside the umbrella crate), its `@SerialName` the type's: the umbrella's
    /// `__KotlinSerializable`, the derive with the `json` feature, nothing without it (its attributes taken).
    pub(super) fn json_derive(&self, c: &Class, span: Span) -> TokenStream {
        let Some(umbrella) = self.cx.paths.umbrella.as_ref().filter(|_| self.json_derivable(c)) else {
            return quote!();
        };
        let umbrella = respan(umbrella.clone(), span);
        let named = serial_name(&c.annotations).map(|n| quote_spanned!(span=> #[serial_name(#n)]));
        quote_spanned!(span=> #[derive(#umbrella::__KotlinSerializable)] #named)
    }

    /// (stage 20 K1) Whether a `@Serializable` data class is kompoz-json's typed JSON too, `#[derive(Serializable)]`
    /// (Ktor's `response.body<Release>()`, `setBody(value)`, `Json.encodeToString(value)`): one whose value is its
    /// constructor's `val`s alone (no `var` — a shared cell —, no stored property of its body, no base class), each
    /// of a type kompoz-json writes — a number, `Boolean`, `Char`, `String`, a list of them, another such class, one
    /// of them nullable —, none with a serializer of its own (`@Serializable(with = …)`). Another class keeps what
    /// `@Serializable` gives it otherwise (a route, `Saveable`): rustc names what `body<T>()` lacks.
    pub(super) fn json_derivable(&self, c: &Class) -> bool {
        self.json_class(c, &mut Vec::new())
    }

    fn json_class(&self, c: &Class, seen: &mut Vec<String>) -> bool {
        if !c.annotations.iter().any(|a| a.name.last().name == "Serializable")
            || !c.is_data()
            || !c.type_params.is_empty()
            || c.supers.iter().any(|s| s.constructor_args.is_some() || s.delegate.is_some())
            || seen.contains(&c.name.name)
        {
            return false;
        }
        let stored = c.body.members.iter().any(|m| match m {
            Member::Decl(Decl::Property(p)) => !(p.getter.is_some() && matches!(p.init, PropertyInit::None)),
            _ => false,
        });
        if stored {
            return false;
        }
        seen.push(c.name.name.clone());
        let ok = c.primary_constructor.iter().flat_map(|p| &p.params).all(|p| {
            p.property == Some(Mutability::Val)
                && !super::custom_serializer(&p.param)
                && p.param.ty.as_ref().is_some_and(|t| self.json_type(t, seen))
        });
        seen.pop();
        ok
    }

    /// A type kompoz-json writes, of [`Self::json_derivable`]'s.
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
        let user = self.classes.decls.iter().find(|d| d.info.kotlin == name);
        match (name.as_str(), args.as_slice(), user) {
            (_, _, Some(d)) => match &d.ast {
                ClassAst::Class(c) => args.is_empty() && self.json_class(c, seen),
                ClassAst::Object(_) => false,
            },
            ("Int" | "Long" | "Short" | "Byte" | "Float" | "Double" | "Boolean" | "Char" | "String", [], _) => true,
            ("IntArray" | "LongArray" | "ByteArray", [], _) => true,
            ("List" | "Collection" | "Iterable" | "Array", [a], _) => self.json_type(a, seen),
            _ => false,
        }
    }
}
