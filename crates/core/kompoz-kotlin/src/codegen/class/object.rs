//! Object declarations and companions: `struct O {}`, its members as methods, its state the thread's.

use super::super::{hierarchy, stmt};
use super::*;

impl Gen<'_, '_> {
    /// An object declaration (or a companion): `struct O {}` and its members as methods, its state the thread's
    /// (made at its first use and kept: `&'static`), a base class's part in it.
    pub(super) fn object(&mut self, o: &Object, d: &ClassDecl) -> TokenStream {
        use hierarchy::Place;
        let info = &d.info;
        let span = self.span(o.loc);
        for m in &o.modifiers.list {
            match m.kind {
                ModifierKind::Public
                | ModifierKind::Private
                | ModifierKind::Internal
                | ModifierKind::Data
                | ModifierKind::Companion
                // ((stage 16) `actual`: as written; `final`: what an object is anyway)
                | ModifierKind::Actual
                | ModifierKind::Final => {}
                // ((stage 16) a nested object's `protected`: the crate's, as a nested class's)
                ModifierKind::Protected if d.outer.is_some() => {}
                _ => not_applicable(self, m, if d.outer.is_some() { "a nested object" } else { "a top-level object" }),
            }
        }
        if self.supers_of(d).len() < o.supers.len() {
            for s in &o.supers {
                if s.ty.simple_name().is_none_or(|n| self.super_kind(&n).is_none()) {
                    self.error(
                        s.loc,
                        format!(
                            "`{}` isn't a class or interface KompozR knows",
                            s.ty.simple_name().unwrap_or_default()
                        ),
                    );
                }
            }
            return quote!();
        }
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        // ((stage 15 closing) a companion as visible as its class: a private class's `companion object CREATOR`)
        let outer_modifiers = match d.outer.as_ref().and_then(|r| self.decl_of(r)).map(|o| o.ast) {
            Some(ClassAst::Class(c)) if o.is_companion() && o.modifiers.visibility() == Visibility::Public => {
                Some(c.modifiers.clone())
            }
            _ => None,
        };
        let vis = self.class_vis(outer_modifiers.as_ref().unwrap_or(&o.modifiers), o.loc);
        let name = proc_macro2::Ident::new(&info.rust, self.span(o.name.as_ref().map_or(o.loc, |n| n.loc)));
        let fields_ty = format_ident!("__Kz{}", info.rust, span = span);
        let allow = class_allow(span);
        let route = self.route_derive(&o.annotations, span);
        let cx = MemberCx { owner: info.rust.clone(), shape: Shape::Object, companion: None, outers: Vec::new() };
        self.fun = FnState::default();
        self.enter_member(&cx, &info.rust, true);
        let place = quote_spanned!(span=> Self::__kz_state());
        let mut fields = Vec::new();
        let mut empty = Vec::new();
        let mut getters = Vec::new();
        let mut init = Vec::new();
        let mut methods = Vec::new();
        let mut own_to_string = false;
        if let Some((f, e)) = self.super_field(d, Place::Object, span) {
            fields.push(f);
            empty.push(e);
        }
        for (f, e) in self.delegate_fields(d, span) {
            fields.push(f);
            empty.push(e);
        }
        init.push(self.super_init(d, quote_spanned!(span=> self), Place::Object, span));
        for m in &o.body.members {
            match m {
                Member::Init(b) => {
                    self.control.initializing = true;
                    let s = self.braced(b, stmt::Tail::Unit);
                    self.control.initializing = false;
                    init.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) => {
                    self.control.initializing = true;
                    let made = self.cell_property(p, &cx, place.clone());
                    self.control.initializing = false;
                    if let Some((f, e, g, i)) = made {
                        fields.push(f);
                        empty.push(e);
                        getters.push(g);
                        init.extend(i);
                    }
                }
                // ((stage 14 FINAL-T) an override given its base's struct: the trait's method's, `callbacks`)
                Member::Decl(Decl::Function(f)) if self.handler_override(&d.info.rust, f) => {}
                Member::Decl(Decl::Function(f)) => {
                    own_to_string |= f.name.name == "toString" && f.params.is_empty();
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    methods.push(self.member_fn(f, &cx));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Constructor(s) => {
                    self.error(s.loc, "an object has no constructors");
                }
            }
        }
        let fields: Vec<TokenStream> = fields.into_iter().filter(|f| !f.is_empty()).collect();
        let empty: Vec<TokenStream> = empty.into_iter().filter(|f| !f.is_empty()).collect();
        let shown = if info.shape == Shape::Companion {
            format!("{}$Companion", info.kotlin.rsplit_once('.').map_or("", |(o, _)| o))
        } else {
            info.kotlin.clone()
        };
        // ((stage 17 K9) a base class's `toString()` override: an object's, a data object's when it is `final`)
        let inherited_to_string =
            if own_to_string { None } else { self.inherited_any_member(d, "toString", 0, o.is_data(), span) };
        let display = if own_to_string {
            quote_spanned!(span=> __kz_out.push_str(&self.to_string_kt());)
        } else if let Some(h) = inherited_to_string {
            quote_spanned!(span=> __kz_out.push_str(&#h(self));)
        } else if o.is_data() {
            // (a data object's text: its own name)
            let own = shown.rsplit('.').next().unwrap_or(&shown).to_string();
            quote_spanned!(span=> __kz_out.push_str(#own);)
        } else {
            quote_spanned!(span=> __kz_out.push_str(&#kt::default_to_string_of(#shown, #kt::KtHashCode::kt_hash_code(self)));)
        };
        // ((stage 17 K9) its `hashCode()`: its override's, a base class's (a data object's of a `final` one), else the
        // identity's, its state's address)
        let hash_code = self.hash_code_body(
            d,
            &o.body.members,
            quote_spanned!(span=> #kt::identity_hash_code(Self::__kz_state() as *const #fields_ty as *const ())),
            o.is_data(),
            span,
        );
        let impls = self.class_impls(d, Place::Object, &quote!(), &quote!());
        let serializer = self.serializer_fn(&route, &vis, quote!(#allow impl #name), span);
        // ((stage 16 K5) read back from a saved state or a route as Kotlin's one object, first referenced so)
        let route = if route.is_empty() {
            route
        } else {
            quote_spanned!(span=> #route #[saveable(object = #name::__kz_object())] #[route(object = #name::__kz_object())])
        };
        // ((stage 16 K3) Kotlin's names of its class, said as its state is made; (stage 16 K5) made at the object's
        // first reference, `__kz_object()`: what the Kotlin syntax writes for its name, `object_value`)
        let object_named = self.class_named(d, span);
        quote_spanned! {span=>
            #allow
            #[doc(hidden)]
            #vis struct #fields_ty { #(#fields),* }

            #allow
            #[derive(::core::clone::Clone, ::core::marker::Copy, ::core::cmp::PartialEq, ::core::cmp::Eq, ::core::hash::Hash)]
            #route
            #vis struct #name {}

            #serializer

            #allow
            impl ::core::default::Default for #name {
                fn default() -> Self {
                    #name::__kz_object()
                }
            }

            #allow
            impl #name {
                #[doc(hidden)]
                #vis fn __kz_object() -> #name {
                    let _ = Self::__kz_state();
                    #name {}
                }
                #[doc(hidden)]
                fn __kz_state() -> &'static #fields_ty {
                    #kt::thread_local! {
                        static __KZ_STATE: #kt::KtSingleton<#fields_ty> = const { #kt::KtSingleton::new() };
                    }
                    __KZ_STATE.with(|s| s.get(|| #fields_ty { #(#empty),* }, |_| #name {}.__kz_init()))
                }
                #[doc(hidden)]
                fn __kz_init(&self) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #object_named
                    #rt::named_args!(#kz_types { #(#init)* })
                }
                #(#getters)*
            }

            #allow
            #[#rt::named]
            impl #name {
                #(#methods)*
            }

            #allow
            impl #kt::KtHashCode for #name {
                fn kt_hash_code(&self) -> i32 {
                    #hash_code
                }
            }
            #allow
            impl #kt::KtToString for #name {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #display
                }
            }
            #allow
            impl ::core::fmt::Display for #name {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }
            #allow
            impl ::core::fmt::Debug for #name {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }

            #impls
        }
    }
}
