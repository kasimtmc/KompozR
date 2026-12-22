//! Interfaces: their traits, `fun interface`s and SAM conversions, and the `Rc<dyn I>` values of them.

use super::super::{class, expr, generics, respan};
use super::*;

impl Gen<'_, '_> {
    /// An interface: a trait (see the module's doc).
    pub(crate) fn interface_trait(&mut self, d: &ClassDecl) -> TokenStream {
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let info = d.info.clone();
        let span = self.span(c.loc);
        let kt = self.kt(span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let name = ident(&info.rust, self.span(c.name.loc));
        let allow = class::class_allow(span);
        let uses = generics::Uses::of_class(&c.body.members, &[], false);
        let g_decl = self.type_param_list(&c.type_params, &uses, false, span);
        let g_use = generic_use(&c.type_params, span);
        // (its provided methods' bounds: a where clause each, the trait's own parameters free)
        let bounds = self.type_param_bounds(&c.type_params, &uses, false, span);
        let saved_where = std::mem::replace(
            &mut self.classes.trait_where,
            if bounds.is_empty() { quote!() } else { quote_spanned!(span=> where #(#bounds),*) },
        );
        let mut supertraits = Vec::new();
        // ((stage 18) one of the API's generic fun interfaces, `CustomStyle<MyScope>`: its function the trait's own
        // (`refine::inherited_sams`), its values the API interface's too)
        let mut sam_bridges = Vec::new();
        for s in self.supers_of(d) {
            let a = Ancestor { kind: s.kind.clone(), args: type_args_of(&s.ty) };
            match &s.kind {
                SuperKind::Api(n) if crate::refine::API_SAMS.iter().any(|(t, _, _)| t == n) => {
                    sam_bridges.push((n.clone(), s.ty.clone()))
                }
                SuperKind::Interface(_) | SuperKind::Api(_) => supertraits.push(self.ancestor_trait(&a, false, span)),
                _ => self.error(s.loc, "an interface derives from interfaces only"),
            }
        }
        // ((stage 18) a style scope of the crate's, `interface MediaPlayerStyleScope : StyleScope`: lent as Rust lends
        // the style scope (`&dyn`, its implementations the node's build's), not a Kotlin object of its own)
        let lent = self.lent_scope_name(&info.kotlin);
        let root = self.is_root(d) && !lent;
        if root {
            supertraits.push(quote_spanned!(span=> #kt::KtObject));
        }
        let cx = MemberCx {
            owner: info.rust.clone(),
            shape: Shape::Interface,
            companion: info.companion.clone(),
            outers: Vec::new(),
        };
        let mut items = Vec::new();
        for m in &c.body.members {
            match m {
                Member::Decl(Decl::Function(f)) => items.extend(self.trait_function(f, &cx, &info.rust)),
                Member::Decl(Decl::Property(p)) => items.extend(self.trait_property(p, &cx, &info.rust)),
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Init(b) => self.error(b.loc, "an interface has no `init` blocks"),
                Member::Constructor(s) => self.error(s.loc, "an interface has no constructors"),
            }
        }
        if root {
            items.push(root_hidden(span, &self.kt(span)));
        }
        items.extend(shared_decl(&c.body.members, &info.rust, &g_use, span));
        self.classes.trait_where = saved_where;
        let companion = match &info.companion {
            Some(cc) => {
                let ci = ident(cc, span);
                quote_spanned! {span=>
                    #allow
                    impl #g_decl dyn #name #g_use {
                        #[allow(non_upper_case_globals)]
                        pub const Companion: #ci = #ci {};
                    }
                }
            }
            None => quote!(),
        };
        let fun = if info.fun_interface { self.fun_interface_impl(d, &g_decl, span) } else { quote!() };
        let bridges: Vec<TokenStream> = sam_bridges.iter().map(|(api, ty)| self.sam_bridge(d, api, ty, span)).collect();
        let (dyn_impls, adapter) = if lent {
            (self.lent_scope_by_style_scope(d, span), quote!())
        } else {
            // ((stage 16 K4) the adapter Kotlin's variance of it makes one object of other type arguments with)
            (self.dyn_impls(d, span), self.variance_adapter(d, span))
        };
        let ext = self.trait_ext(&info.rust, &c.type_params, &vis, span);
        quote_spanned! {span=>
            #allow
            #vis trait #name #g_use: #(#supertraits)+* { #(#items)* }
            #ext
            #companion
            #fun
            #(#bridges)*
            #dyn_impls
            #adapter
        }
    }

    /// (stage 18) A fun interface's values as the API's generic fun interface it derives from ([`crate::refine::
    /// API_SAMS`]): `impl CustomStyle<dyn MediaPlayerStyleScope + '_> for dyn MediaPlayerStyle`, its function the
    /// trait's (what `scope.apply(style)` runs).
    pub(super) fn sam_bridge(&mut self, d: &ClassDecl, api: &str, ty: &Type, span: Span) -> TokenStream {
        let Some((_, kotlin, index)) = crate::refine::API_SAMS.iter().find(|(t, _, _)| *t == api) else {
            return quote!();
        };
        let TypeKind::Named(segs) = &ty.kind else { return quote!() };
        let Some(TypeArg::Type { ty: scope, .. }) = segs.last().and_then(|l| l.args.get(*index)) else {
            return quote!();
        };
        if !self.lent_scope(scope) {
            return quote!();
        }
        let scope = self.rust_type(scope, TypePos::Value);
        let name = ident(&d.info.rust, span);
        let api = ident(api, span);
        let m = ident(&snake(kotlin), span);
        let allow = class::class_allow(span);
        quote_spanned! {span=>
            #allow
            impl<'s> #api<#scope + 's> for dyn #name {
                fn #m(&self, scope: &(#scope + 's)) {
                    #name::#m(self, scope)
                }
            }
        }
    }

    /// (stage 18) A style scope of the crate's made of the style scope (Kotlin's `object : StyleScope by this,
    /// MediaPlayerStyleScope {}`): `impl MediaPlayerStyleScope for StyleScopeRef<'_> {}`, when it has nothing of its own
    /// to give (every member with a body).
    pub(super) fn lent_scope_by_style_scope(&mut self, d: &ClassDecl, span: Span) -> TokenStream {
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let abstract_member = c.body.members.iter().any(|m| match m {
            Member::Decl(Decl::Function(f)) => f.body.is_none(),
            Member::Decl(Decl::Property(p)) => matches!(p.init, PropertyInit::None) && p.getter.is_none(),
            _ => false,
        });
        if abstract_member || !c.type_params.is_empty() {
            return quote!();
        }
        let name = ident(&d.info.rust, span);
        let allow = class::class_allow(span);
        let foundation = respan(self.cx.paths.foundation.clone(), span);
        quote_spanned! {span=>
            #allow
            impl #name for #foundation::style::StyleScopeRef<'_> {}
        }
    }

    /// `impl<F: Fn(A) -> R> F for F`: a fun interface's closures (a suspending function's give its future).
    pub(super) fn fun_interface_impl(&mut self, d: &ClassDecl, g_decl: &TokenStream, span: Span) -> TokenStream {
        let Some(sig) = self.trait_sigs(d, &[]).into_iter().find(|s| s.required && s.role == Role::Function) else {
            self.error(d.info_loc(), "a fun interface has one abstract function");
            return quote!();
        };
        let name = ident(&d.info.rust, span);
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let g_use = generic_use(&c.type_params, span);
        let inner: Vec<TokenStream> = g_decl_inner(&c.type_params, span);
        let tys: Vec<&TokenStream> = sig.params.iter().map(|(_, t)| t).collect();
        let names: Vec<&proc_macro2::Ident> = sig.params.iter().map(|(n, _)| n).collect();
        let m = ident(&sig.rust, span);
        let out = sig.ret.clone().unwrap_or_else(|| quote_spanned!(span=> ()));
        let kt = self.kt(span);
        let _ = g_decl;
        let allow = class::class_allow(span);
        if sig.suspend {
            quote_spanned! {span=>
                #allow
                impl<#(#inner,)* __KzF, __KzFut> #name #g_use for __KzF
                where
                    __KzF: ::core::ops::Fn(#(#tys),*) -> __KzFut + 'static,
                    __KzFut: ::core::future::Future<Output = #out> + 'static,
                {
                    fn #m(&self, #(#names: #tys),*) -> #kt::KtFuture<'_, #out> {
                        ::std::boxed::Box::pin(self(#(#names),*))
                    }
                }
            }
        } else {
            quote_spanned! {span=>
                #allow
                impl<#(#inner,)* __KzF: ::core::ops::Fn(#(#tys),*) -> #out + 'static> #name #g_use for __KzF {
                    fn #m(&self, #(#names: #tys),*) -> #out {
                        self(#(#names),*)
                    }
                }
            }
        }
    }

    /// What a user's trait object is to Kotlin: `==` and `toString()` of the object it holds, `is`/`as` (see the
    /// module's doc).
    pub(super) fn dyn_impls(&mut self, d: &ClassDecl, span: Span) -> TokenStream {
        let kt = self.kt(span);
        let Some(t) = d.info.members_trait() else { return quote!() };
        let name = ident(&t, span);
        let (tps, g_use) = match &d.ast {
            ClassAst::Class(c) => (c.type_params.clone(), generic_use(&c.type_params, span)),
            ClassAst::Object(_) => (Vec::new(), quote!()),
        };
        let inner = g_decl_inner(&tps, span);
        let g = if inner.is_empty() { quote!() } else { quote_spanned!(span=> <#(#inner),*>) };
        let root = self.root_path(d, None, span);
        let allow = class::class_allow(span);
        // ((stage 14 WPD) below an API trait that is `Debug` itself (`open class Home : NavKey`): Rust's already)
        let debug = if self
            .ancestors(d)
            .iter()
            .any(|a| matches!(&a.kind, SuperKind::Api(t) if API_DEBUG_TRAITS.contains(&t.as_str())))
        {
            quote!()
        } else {
            quote_spanned! {span=>
                #allow
                impl #g ::core::fmt::Debug for dyn #name #g_use {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        f.write_str(&#kt::KtToString::kt_to_string(self))
                    }
                }
            }
        };
        // ((stage 14 FINAL-T) a trait of the user's exception classes: its value a Kotlin exception, `e is
        // IllegalStateException`, `throw e`)
        let throwable = match self.exception_root(d) {
            Some((_, _, rt)) => {
                let rt = ident(&rt, span);
                quote_spanned! {span=>
                    #allow
                    impl #g #kt::KtThrowableObject for dyn #name #g_use {
                        fn kt_throwable(&self) -> #kt::Throwable {
                            #rt::__kz_throwable(self)
                        }
                    }
                }
            }
            None => quote!(),
        };
        quote_spanned! {span=>
            #throwable
            #allow
            impl #g ::core::cmp::PartialEq for dyn #name #g_use {
                fn eq(&self, other: &Self) -> bool {
                    #root::__kz_eq(self, #root::__kz_object(other))
                }
            }
            // ((stage 17 K10) its objects as keys — Rust's sets and maps of `Rc<dyn …>` —: Kotlin's `hashCode()` and
            // `equals`, the object's class's)
            #allow
            impl #g ::core::cmp::Eq for dyn #name #g_use {}
            #allow
            impl #g ::core::hash::Hash for dyn #name #g_use {
                fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
                    state.write_i32(#root::__kz_hash_code(self))
                }
            }
            #allow
            impl #g #kt::KtToString for dyn #name #g_use {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #root::__kz_write(self, __kz_out)
                }
            }
            // ((stage 17 K9) `hashCode()`: the object's class's)
            #allow
            impl #g #kt::KtHashCode for dyn #name #g_use {
                fn kt_hash_code(&self) -> i32 {
                    #root::__kz_hash_code(self)
                }
            }
            #allow
            impl #g ::core::fmt::Display for dyn #name #g_use {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }
            #debug
            #allow
            impl<#(#inner,)* __KzT: ::core::any::Any + ::core::clone::Clone> #kt::KtAs<__KzT> for dyn #name #g_use {
                fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
                    #kt::kt_dyn_as::<__KzT>(#root::__kz_object(self), || {
                        #root::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
                    })
                }
            }
        }
    }
}

impl Gen<'_, '_> {
    /// (stage 18) The lambda a parameter of a user's fun interface of no type parameters takes (its SAM conversion,
    /// `style: MediaPlayerStyle` given `{ borderWidth(2.dp) }`): its function's receiver (a style scope's, lent) and
    /// parameters, kept as the trait's object.
    pub(crate) fn user_sam_info(&mut self, name: &str) -> Option<LInfo> {
        let c = self.user_class(name)?.clone();
        if !c.fun_interface || !c.type_params.is_empty() {
            return None;
        }
        let d = self.decl_of(&c.rust)?;
        let ClassAst::Class(k) = &d.ast else { return None };
        let f = k.body.members.iter().find_map(|m| match m {
            Member::Decl(Decl::Function(f)) if f.body.is_none() => Some(f.clone()),
            _ => None,
        })?;
        let mut inputs = Vec::new();
        let mut receiver = None;
        if let Some(r) = &f.receiver {
            let rname = r.simple_name()?;
            if !self.lent_scope(r) {
                return None;
            }
            let rust = self.user_class(&rname).map_or(rname.clone(), |c| c.rust.clone());
            inputs.push(format!("&dyn {rust}"));
            receiver = Some(rust);
        }
        for p in &f.params {
            let t = p.ty.as_ref()?;
            inputs.push(self.quiet(|me| me.rust_type(t, TypePos::Value)).to_string());
        }
        let output = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => self.quiet(|me| me.rust_type(t, TypePos::Value)).to_string(),
            _ => "()".to_string(),
        };
        Some(LInfo {
            kind: index::LambdaKind::Fn,
            inputs,
            output,
            receiver,
            receiver_value: None,
            suspend: f.is_suspend(),
            boxed: false,
            stored: true,
            measure_policy: false,
            typed: true,
            twin: false,
            file_inline: false,
            snapshot_block: false,
            crossinline: None,
        })
    }

    /// `F { x -> … }` of a user's fun interface `F` (its type arguments those the call writes, `Mapper<Int> { … }`):
    /// the lambda as the closure its trait is implemented for, made the shared object (`Rc<dyn F>`).
    pub(crate) fn user_sam(&mut self, n: &Ident, l: &Lambda, loc: Loc) -> Option<expr::Out> {
        let c = self.user_class(&n.name)?.clone();
        if !c.fun_interface || self.is_local(&n.name) {
            return None;
        }
        let d = self.decl_of(&c.rust)?;
        let ClassAst::Class(k) = &d.ast else { return None };
        let f = k.body.members.iter().find_map(|m| match m {
            Member::Decl(Decl::Function(f)) if f.body.is_none() => Some(f.clone()),
            _ => None,
        })?;
        let span = self.span(loc);
        let targs: Vec<TokenStream> = self.call_type_args.last().cloned().unwrap_or_default();
        let tys: Vec<Ty> = self.call_type_tys.last().cloned().unwrap_or_default();
        // (a type parameter of the interface: the call's argument for it)
        let text_of = |me: &mut Self, t: &Type| -> String {
            if let Some(name) = t.simple_name()
                && let Some(k) = c.type_params.iter().position(|p| *p == name)
                && let Some(a) = targs.get(k)
            {
                return a.to_string();
            }
            me.quiet(|me| me.rust_type(t, TypePos::Value)).to_string()
        };
        let mut inputs = Vec::new();
        // ((stage 18) its function's receiver, a style scope's: the lambda's, lent — `fun MyScope.applyStyle()`'s
        // lambda takes `&dyn MyScope`, the scope's members its free names')
        let mut receiver = None;
        if let Some(r) = &f.receiver
            && self.lent_scope(r)
            && let Some(name) = r.simple_name()
        {
            let rust = self.user_class(&name).map_or(name.clone(), |c| c.rust.clone());
            inputs.push(format!("&dyn {rust}"));
            receiver = Some(rust);
        }
        for p in &f.params {
            let Some(t) = &p.ty else { continue };
            inputs.push(text_of(self, t));
        }
        let output = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => text_of(self, t),
            _ => "()".to_string(),
        };
        let info = LInfo {
            kind: index::LambdaKind::Fn,
            inputs,
            output,
            receiver,
            receiver_value: None,
            suspend: f.is_suspend(),
            boxed: false,
            stored: true,
            measure_policy: false,
            typed: true,
            twin: false,
            file_inline: false,
            snapshot_block: false,
            crossinline: None,
        };
        let closure = self.lambda_for(l, Some(&info), Some(&n.name), false);
        let t = ident(&c.rust, self.span(n.loc));
        let tr = if targs.is_empty() { quote_spanned!(span=> #t) } else { quote_spanned!(span=> #t<#(#targs),*>) };
        let o = self.fresh("f", span);
        Some(expr::Out::plain(
            quote_spanned!(span=> { let #o: ::std::rc::Rc<dyn #tr> = ::std::rc::Rc::new(#closure); #o }),
            Ty::Named(c.rust.clone(), tys),
        ))
    }
}
