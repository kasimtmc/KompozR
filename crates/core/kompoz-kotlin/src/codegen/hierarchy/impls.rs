//! What a class implements of its hierarchy: its traits' impls, the casts its object answers, its base
//! class's items and the API's overrides.

use super::super::{class, object_expr, variance};
use super::*;

impl Gen<'_, '_> {
    /// The traits a concrete class implements (each supertype above it), what it overrides through its own
    /// members, the hidden methods answering `==`, `toString()` and casts; for a ViewModel its constructor and
    /// handle.
    pub(crate) fn class_impls(
        &mut self,
        d: &ClassDecl,
        place: Place,
        g_decl: &TokenStream,
        g_use: &TokenStream,
    ) -> TokenStream {
        let span = self.span(d.info_loc());
        let kt = self.kt(span);
        let name = ident(&d.info.rust, span);
        let allow = class::class_allow(span);
        let ancestors = self.ancestors(d);
        if ancestors.is_empty() {
            return quote!();
        }
        // (a supertype's `Nothing` argument, `Outcome<Nothing>` of a generic sealed class's case: any type, a type
        // parameter of the impl's own — Kotlin's `out T` makes the case each `Outcome<T>`)
        let (ancestors, nothings) = nothing_params(ancestors, d.info_loc());
        let chain = self.class_chain(d);
        // (`I by value`: the interfaces each delegated one is, and its field)
        let mut delegated: Vec<(SuperKind, TokenStream)> = Vec::new();
        for (k, s) in written_supers(&d.ast).iter().enumerate() {
            if s.delegate.is_none() {
                continue;
            }
            let Some(SuperKind::Interface(r)) = s.ty.simple_name().and_then(|n| self.super_kind(&n)) else { continue };
            let f = format_ident!("__kz_by{k}", span = span);
            let path = match place {
                Place::Data => quote_spanned!(span=> self.#f),
                Place::Object => quote_spanned!(span=> Self::__kz_state().#f),
                _ => quote_spanned!(span=> self.__kz_this.#f),
            };
            delegated.push((SuperKind::Interface(r.clone()), path.clone()));
            if let Some(sd) = self.decl_of(&r) {
                for a in self.ancestors(&sd) {
                    delegated.push((a.kind, path.clone()));
                }
            }
        }
        let own_members = members_of_ast(&d.ast).to_vec();
        let own_ctor: Vec<ConstructorParam> = match &d.ast {
            ClassAst::Class(c) => c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect(),
            ClassAst::Object(_) => Vec::new(),
        };
        let this = |me: &Self| -> TokenStream {
            let _ = me;
            if place == Place::Enum { quote_spanned!(span=> *self) } else { quote_spanned!(span=> self) }
        };
        let casts = self.casts(d, &ancestors, span);
        let casts = if casts.is_empty() { quote_spanned!(span=> let _ = to;) } else { casts };
        let mut out = TokenStream::new();
        for a in &ancestors {
            // ((stage 18) the API's generic fun interface a crate's fun interface derives from, `CustomStyle<S>`: its
            // function the crate's interface's, its values the API's through that (`sam_bridge`))
            if matches!(&a.kind, SuperKind::Api(t) if crate::refine::API_SAMS.iter().any(|(n, _, _)| n == t)) {
                continue;
            }
            let tr = self.ancestor_trait(a, false, span);
            let mut items = Vec::new();
            match &a.kind {
                SuperKind::Interface(_) | SuperKind::Class(_) => {
                    let Some(ad) = self.ancestor_decl(a) else { continue };
                    // (the base class's part the object holds: at its depth below the class)
                    if let SuperKind::Class(r) = &a.kind
                        && ad.info.shape != Shape::Interface
                        && let Some(depth) = std::iter::once(d.clone()).chain(chain.clone()).position(|x| {
                            self.superclass(&x).is_some_and(|s| matches!(&s.kind, SuperKind::Class(c) if c == r))
                        })
                    {
                        let acc = ident(&format!("__kz_{}", type_snake(r)), span);
                        let base = ident(&format!("{r}Base"), span);
                        let bargs: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
                        let bg = if bargs.is_empty() || !self.base_generic(r) {
                            quote!()
                        } else {
                            quote_spanned!(span=> <#(#bargs),*>)
                        };
                        let path = base_path(place, depth, span);
                        items.push(quote_spanned!(span=> fn #acc(&self) -> &#base #bg { #path }));
                    }
                    let sigs = self.trait_sigs(&ad, &a.args);
                    for s in &sigs {
                        if matches!(s.role, Role::Hidden) {
                            continue;
                        }
                        // (who overrides it: the class itself, else a class between, by its hidden body)
                        let mut by: Option<TokenStream> = None;
                        if overrides(&own_members, &own_ctor, s) {
                            let m = ident(&self.overrider_rust(&d.info.rust, &own_members, s), span);
                            // ((stage 16 K4) a function's value: the trait's method has the shared closure, the
                            // class's method takes a closure — one calling it)
                            let kotlin = variance::kotlin_types_of(&ad, s).map(|(ps, _)| ps).unwrap_or_default();
                            let names: Vec<TokenStream> = s
                                .params
                                .iter()
                                .enumerate()
                                .map(|(k, (n, _))| match kotlin.get(k).map(|t| (&t.kind, t.nullable)) {
                                    Some((TypeKind::Function(ft), false)) => {
                                        let xs: Vec<proc_macro2::Ident> = (0..ft.params.len())
                                            .map(|k| format_ident!("__kz_a{}", k, span = span))
                                            .collect();
                                        quote_spanned!(span=> move |#(#xs),*| #n(#(#xs),*))
                                    }
                                    _ => quote_spanned!(span=> #n),
                                })
                                .collect();
                            let recv = this(self);
                            by = Some(if s.suspend {
                                quote_spanned!(span=> ::std::boxed::Box::pin(#name::#m(#recv, #(#names),*)))
                            } else {
                                quote_spanned!(span=> #name::#m(#recv, #(#names),*))
                            });
                        } else {
                            for (k, b) in chain.iter().enumerate() {
                                if b.info.rust == ad.info.rust {
                                    break;
                                }
                                let (bm, bc) = (
                                    members_of_ast(&b.ast).to_vec(),
                                    match &b.ast {
                                        ClassAst::Class(c) => {
                                            c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect()
                                        }
                                        ClassAst::Object(_) => Vec::new(),
                                    },
                                );
                                if overrides(&bm, &bc, s) {
                                    let bt = b.info.members_trait().unwrap_or_default();
                                    let h = ident(
                                        &Self::hidden_name(&bt, &self.overrider_rust(&b.info.rust, &bm, s)),
                                        span,
                                    );
                                    let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                                    let anc = self
                                        .ancestors(d)
                                        .into_iter()
                                        .find(|x| x.kind == SuperKind::Class(b.info.rust.clone()));
                                    let path = match anc {
                                        Some(x) => self.ancestor_trait(&x, true, span),
                                        None => ident(&bt, span).into_token_stream(),
                                    };
                                    by = Some(quote_spanned!(span=> #path::#h(self, #(#names),*)));
                                    let _ = k;
                                    break;
                                }
                            }
                        }
                        // (else the delegate of `I by value`, where the interface is one)
                        if by.is_none()
                            && let Some((_, path)) = delegated.iter().find(|(k, _)| *k == a.kind)
                        {
                            let m = ident(&s.rust, span);
                            let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                            let trp = self.ancestor_trait(a, true, span);
                            by = Some(quote_spanned!(span=> #trp::#m(&*#path, #(#names),*)));
                        }
                        if let Some(body) = by {
                            items.push(sig_with_body(s, body, span, &kt));
                        }
                    }
                    // ((stage 14 FINAL-T) the user's exception class's trait: the exception the class's value is)
                    if let ClassAst::Class(k) = &ad.ast
                        && ad.info.inherit != Inherit::Final
                        && self.exception_super(k).is_some()
                        && place != Place::Enum
                    {
                        items.push(quote_spanned! {span=>
                            fn __kz_throwable(&self) -> #kt::Throwable {
                                #kt::KtThrowable::to_throwable(self)
                            }
                        });
                    }
                    // ((stage 16) a trait with a composable body: the object as its shared value)
                    if has_composable_body(members_of_ast(&ad.ast)) {
                        let t = ad.info.members_trait().unwrap_or_else(|| ad.info.rust.clone());
                        let shared = format_ident!("__kz_shared_{}", type_snake(&t), span = span);
                        items.push(quote_spanned! {span=>
                            fn #shared(&self) -> ::std::rc::Rc<dyn #tr> {
                                ::std::rc::Rc::new(::core::clone::Clone::clone(self))
                            }
                        });
                    }
                    // (each root trait's hidden methods: the class's answers, the same in each)
                    if self.is_root(&ad) {
                        // ((stage 17 K10) `==` through the base's trait: the class's `equals` (its own or a base
                        // class's) given the other object as `Any`, whatever its class — `Dog("x") == Animal("x")`,
                        // Kotlin's `equals` of the left one —; else equal to its own class's equal values only)
                        let same = quote_spanned!(span=> other.downcast_ref::<Self>().is_some_and(|o| o == self));
                        let eq = match self.equals_call(
                            d,
                            quote_spanned!(span=> ::core::option::Option::Some(__kz_other)),
                            span,
                        ) {
                            Some(call) if place != Place::Enum => quote_spanned! {span=>
                                match #kt::kt_object_rc(other) {
                                    ::core::option::Option::Some(__kz_other) => #call,
                                    ::core::option::Option::None => #same,
                                }
                            },
                            _ => same,
                        };
                        items.push(quote_spanned! {span=>
                            fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
                                #eq
                            }
                            fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
                                #kt::KtToString::kt_write(self, __kz_out)
                            }
                            fn __kz_hash_code(&self) -> i32 {
                                #kt::KtHashCode::kt_hash_code(self)
                            }
                            fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
                                #casts
                                ::core::option::Option::None
                            }
                        });
                    }
                }
                // ((WPA-rest) of the second kind, `object WrappedUUIDNavType : NavType<WrappedUUID>(…)`: `callbacks`)
                SuperKind::Base(b) if !b.value.is_empty() => {
                    let (its, from) = self.callbacks_class_items(d, *b, &a.args, place, span);
                    items.extend(its);
                    out.extend(from);
                }
                SuperKind::Base(b) => {
                    items.extend(self.base_items(d, *b, place, &chain, &own_members, span));
                    // ((stage 14 M3NODE) a class of `Modifier.Node`: the node a modifier's chain holds of it too —
                    // attached and detached through its base's part, the capabilities of the interfaces it lists)
                    if b.rust == "ModifierNodeBase" && place != Place::Enum {
                        let ui = respan(self.cx.paths.ui.clone(), span);
                        let implemented: Vec<&str> = ancestors
                            .iter()
                            .filter_map(|x| match &x.kind {
                                SuperKind::Api(n) => Some(n.as_str()),
                                _ => None,
                            })
                            .flat_map(object_expr::api_chain)
                            .collect();
                        let caps =
                            object_expr::self_accessors("ModifierNode", &implemented, &self.outside_paths(), span);
                        out.extend(quote_spanned! {span=>
                            #allow
                            impl #g_decl #ui::ModifierNode for #name #g_use {
                                fn on_attach(&mut self, cx: &#ui::NodeCx) { #ui::modifier::attach_node_base(self, cx) }
                                fn on_detach(&mut self, cx: &#ui::NodeCx) { #ui::modifier::detach_node_base(self, cx) }
                                fn on_reset(&mut self) { #ui::ModifierNodeBase::on_reset(self) }
                                fn should_auto_invalidate(&self) -> bool {
                                    #ui::ModifierNodeBase::should_auto_invalidate(self)
                                }
                                #(#caps)*
                            }
                        });
                    }
                }
                SuperKind::Api(t) => {
                    items.extend(self.api_overrides(d, t, &a.args, place, &own_members, span));
                    // ((stage 14 FINAL-T) an API interface's supertraits the index has methods of, `OverlayScene` →
                    // `Scene`: each implemented too, the class's overrides of it; one asking for the object as the
                    // interface (`as_overlay_scene(self: Rc<Self>)`) given it)
                    let g_impl = with_params(g_decl, &nothings[&ancestor_key(a)], span);
                    let as_self = format!("as_{}", type_snake(t));
                    let implemented: Vec<&str> = ancestors
                        .iter()
                        .filter_map(|x| match &x.kind {
                            SuperKind::Api(n) => Some(n.as_str()),
                            _ => None,
                        })
                        .flat_map(object_expr::api_chain)
                        .collect();
                    for st in object_expr::api_chain(t).into_iter().skip(1) {
                        if object_expr::blanket_supertrait(st)
                            || ancestors.iter().any(|x| matches!(&x.kind, SuperKind::Api(n) if n == st))
                        {
                            continue;
                        }
                        let n = index::generics(st).map_or(0, |g| g.len());
                        let sa = Ancestor {
                            kind: SuperKind::Api(st.to_string()),
                            args: a.args.iter().take(n).cloned().collect(),
                        };
                        let str_ = self.ancestor_trait(&sa, false, span);
                        let mut its = self.api_overrides(d, st, &sa.args, place, &own_members, span);
                        its.extend(object_expr::self_accessors(st, &implemented, &self.outside_paths(), span));
                        if let Some(item) = index::ITEMS
                            .iter()
                            .find(|i| i.via == st && i.rust == as_self && i.receiver == index::Receiver::Value)
                        {
                            let m = ident(item.rust, span);
                            let targs: Vec<TokenStream> = a.args.iter().map(|x| self.type_arg(x)).collect();
                            let binds: HashMap<String, TokenStream> = index::generics(st)
                                .unwrap_or_default()
                                .iter()
                                .map(|p| p.to_string())
                                .zip(targs)
                                .collect();
                            let r = self.api_substituted(item.ret, &binds, span);
                            its.push(quote_spanned! {span=>
                                fn #m(self: ::std::rc::Rc<Self>) -> #r { ::core::option::Option::Some(self) }
                            });
                        }
                        out.extend(quote_spanned! {span=>
                            #allow
                            impl #g_impl #str_ for #name #g_use { #(#its)* }
                        });
                    }
                }
            }
            let g_impl = with_params(g_decl, &nothings[&ancestor_key(a)], span);
            out.extend(quote_spanned! {span=>
                #allow
                impl #g_impl #tr for #name #g_use { #(#items)* }
            });
        }
        // (`==` of the class's value with a value of an interface it is: `shelf == EmptyShelf`)
        for a in &ancestors {
            let dynamic = match &a.kind {
                SuperKind::Interface(_) => true,
                SuperKind::Class(r) => self.user_class_rust(r).is_some_and(|c| c.is_dyn()),
                _ => false,
            };
            if !dynamic {
                continue;
            }
            let tr = self.ancestor_trait(a, false, span);
            let root = match self.ancestor_decl(a) {
                Some(ad) => self.root_path(&ad, Some(&a.args), span),
                None => continue,
            };
            out.extend(quote_spanned! {span=>
                #allow
                impl #g_decl ::core::cmp::PartialEq<#name #g_use> for ::std::rc::Rc<dyn #tr> {
                    fn eq(&self, other: &#name #g_use) -> bool {
                        #root::__kz_eq(&**self, other)
                    }
                }
                #allow
                impl #g_decl ::core::cmp::PartialEq<::std::rc::Rc<dyn #tr>> for #name #g_use {
                    fn eq(&self, other: &::std::rc::Rc<dyn #tr>) -> bool {
                        #root::__kz_eq(&**other, self)
                    }
                }
                // (`x as I` of the class's value: its shared object)
                #allow
                impl #g_decl #kt::KtAs<::std::rc::Rc<dyn #tr>> for #name #g_use {
                    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn #tr>> {
                        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
                    }
                }
            });
        }
        out
    }

    /// The casts a class's object answers (`__kz_cast`): each interface and open class trait it is, as the shared
    /// object; each sealed class it is a case of, as its value.
    pub(super) fn casts(&mut self, d: &ClassDecl, ancestors: &[Ancestor], span: Span) -> TokenStream {
        let mut out = TokenStream::new();
        for a in ancestors {
            match &a.kind {
                SuperKind::Interface(_) => {}
                SuperKind::Class(r) if self.user_class_rust(r).is_some_and(|c| c.is_dyn()) => {}
                SuperKind::Class(r) if self.user_class_rust(r).is_some_and(|c| c.inherit == Inherit::Sealed) => {
                    // (a generic one's of the arguments the case gives it; none where it is any (`Nothing`))
                    if a.args.iter().any(|t| t.simple_name().is_some_and(|n| n.starts_with("__KzN"))) {
                        continue;
                    }
                    let i = ident(r, span);
                    let targs: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
                    let s = if targs.is_empty() {
                        quote_spanned!(span=> #i)
                    } else {
                        quote_spanned!(span=> #i<#(#targs),*>)
                    };
                    out.extend(quote_spanned! {span=>
                        if to == ::core::any::TypeId::of::<#s>() {
                            return ::core::option::Option::Some(::std::boxed::Box::new(<#s as ::core::convert::From<Self>>::from(::core::clone::Clone::clone(self))));
                        }
                    });
                    continue;
                }
                _ => continue,
            }
            let tr = self.ancestor_trait(a, false, span);
            out.extend(quote_spanned! {span=>
                if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn #tr>>() {
                    let o: ::std::rc::Rc<dyn #tr> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
                    return ::core::option::Option::Some(::std::boxed::Box::new(o));
                }
            });
        }
        // ((stage 17 K10) Kotlin's `Any`, its shared object: what an `equals(other: Any?)` is given of it when it is
        // seen as `&dyn Any` — the right side of `==` through a base's trait (`kt::kt_object_rc`))
        let kt = self.kt(span);
        out.extend(quote_spanned! {span=>
            if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn #kt::KtObject>>() {
                let o: ::std::rc::Rc<dyn #kt::KtObject> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
                return ::core::option::Option::Some(::std::boxed::Box::new(o));
            }
        });
        let _ = d;
        out
    }

    /// A base class of the API's (or the crate's Rust) implemented: its state's accessor, what the class overrides,
    /// and, for a ViewModel, Kotlin's reflective constructor.
    pub(super) fn base_items(
        &mut self,
        d: &ClassDecl,
        b: index::Base,
        place: Place,
        chain: &[ClassDecl],
        own: &[Member],
        span: Span,
    ) -> Vec<TokenStream> {
        let mut out = Vec::new();
        // (the state: at the bottom of the chain of base parts)
        if let Some((acc, state)) = base_state(b) {
            if place == Place::Enum {
                self.error(d.info_loc(), format!("an enum class can't derive from `{}`", b.kotlin));
            }
            let depth = chain.len();
            let path = base_path(place, depth, span);
            let a = ident(acc, span);
            let s: TokenStream = respan(state.parse().unwrap_or_else(|_| quote!(_)), span);
            out.push(quote_spanned!(span=> fn #a(&self) -> &#s { (#path).get_ref() }));
        }
        // (what the class and those between override of the trait's methods: by Kotlin's names)
        let mut classes: Vec<(ClassDecl, bool)> = vec![(d.clone(), true)];
        classes.extend(chain.iter().map(|c| (c.clone(), false)));
        let mut done: Vec<String> = Vec::new();
        for (c, own_class) in &classes {
            let members = if *own_class { own.to_vec() } else { members_of_ast(&c.ast).to_vec() };
            for m in &members {
                let Member::Decl(Decl::Function(f)) = m else { continue };
                if !is_override(&f.modifiers) || done.contains(&f.name.name) {
                    continue;
                }
                let Some(item) = index::lookup(&f.name.name)
                    .iter()
                    .find(|i| i.via == b.rust && i.kind == index::Kind::Method && i.params.len() == f.params.len())
                else {
                    continue;
                };
                done.push(f.name.name.clone());
                let body = if *own_class {
                    let n = ident(&d.info.rust, span);
                    let m = ident(&self.member_fn_rust(&d.info.rust, f), span);
                    let names: Vec<proc_macro2::Ident> =
                        f.params.iter().map(|p| ident(&snake(&p.name.name), span)).collect();
                    quote_spanned!(span=> #n::#m(self, #(#names),*))
                } else {
                    let bt = c.info.members_trait().unwrap_or_default();
                    let h = ident(&Self::hidden_name(&bt, &self.member_fn_rust(&c.info.rust, f)), span);
                    let t = ident(&bt, span);
                    let names: Vec<proc_macro2::Ident> =
                        f.params.iter().map(|p| ident(&snake(&p.name.name), span)).collect();
                    quote_spanned!(span=> #t::#h(self, #(#names),*))
                };
                out.push(api_method(item, body, &self.outside_paths(), span));
            }
        }
        // (a ViewModel: Kotlin's reflective constructor a factory calls — none, or a SavedStateHandle —)
        if b.kotlin == "ViewModel" && place != Place::Enum && self.is_concrete(d) {
            let params: Vec<Param> = match &d.ast {
                ClassAst::Class(c) => {
                    c.primary_constructor.iter().flat_map(|p| p.params.iter().map(|cp| cp.param.clone())).collect()
                }
                ClassAst::Object(_) => Vec::new(),
            };
            let required: Vec<&Param> = params.iter().filter(|p| p.default.is_none()).collect();
            let name = ident(&d.info.rust, span);
            let made = match required.as_slice() {
                [] if place != Place::Object => Some(quote_spanned!(span=> #name::__kz_new_default())),
                [p] if p.ty.as_ref().and_then(|t| t.simple_name()).is_some_and(|n| n == "SavedStateHandle")
                    && params.len() == 1 =>
                {
                    Some(quote_spanned!(span=> #name::__kz_new(extras.create_saved_state_handle())))
                }
                _ => None,
            };
            if let Some(made) = made {
                out.push(quote_spanned! {span=>
                    fn new_instance(extras: &CreationExtras) -> ::core::option::Option<Self> {
                        let _ = extras;
                        ::core::option::Option::Some(#made)
                    }
                });
            }
        }
        out
    }

    /// Whether a declaration is a class one makes objects of (not an open class's members, not an interface).
    pub(crate) fn is_concrete(&self, d: &ClassDecl) -> bool {
        d.info.shape != Shape::Interface && matches!(d.info.inherit, Inherit::Final)
    }

    /// What a class overrides of an API interface's methods.
    pub(super) fn api_overrides(
        &mut self,
        d: &ClassDecl,
        t: &str,
        args: &[Type],
        place: Place,
        own: &[Member],
        span: Span,
    ) -> Vec<TokenStream> {
        let mut out = Vec::new();
        // ((stage 14 FINAL-T) the trait's type parameters its arguments, `SceneStrategy<NavKey>`'s `T` in its
        // methods' signatures)
        let targs: Vec<TokenStream> = args.iter().map(|x| self.type_arg(x)).collect();
        let binds: HashMap<String, TokenStream> =
            index::generics(t).unwrap_or_default().iter().map(|p| p.to_string()).zip(targs).collect();
        let paths = self.outside_paths();
        let api_method =
            |item: &index::Item, body: TokenStream, span: Span| api_method_bound(item, body, &binds, &paths, span);
        let name = ident(&d.info.rust, span);
        // ((stage 14 WPD) an overriding property — `override val distanceFraction get() = …`, a constructor's
        // `override val message: String` —: the trait's method its getter; a nullable one Kotlin narrows, `override
        // val actionLabel: String` of a `String?`, the getter's value in `Some`)
        let ctor_props: Vec<(&Ident, Option<&Type>)> = match &d.ast {
            ClassAst::Class(k) => k
                .primary_constructor
                .iter()
                .flat_map(|p| &p.params)
                .filter(|cp| cp.property.is_some() && is_override(&cp.param.modifiers))
                .map(|cp| (&cp.param.name, cp.param.ty.as_ref()))
                .collect(),
            ClassAst::Object(_) => Vec::new(),
        };
        let body_props = own.iter().filter_map(|m| match m {
            Member::Decl(Decl::Property(p)) if is_override(&p.modifiers) => match &p.binding {
                Binding::Name(n) => Some((n, p.ty.as_ref())),
                Binding::Destructure(_) => None,
            },
            _ => None,
        });
        for (n, ty) in ctor_props.into_iter().chain(body_props) {
            let Some(item) = index::lookup(&n.name)
                .iter()
                .find(|i| i.via == t && i.kind == index::Kind::Method && i.params.is_empty())
            else {
                continue;
            };
            let g = ident(&snake(&n.name), span);
            let recv = if place == Place::Enum { quote_spanned!(span=> *self) } else { quote_spanned!(span=> self) };
            let mut v = quote_spanned!(span=> #name::#g(#recv));
            if item.ret.trim_start().starts_with("Option<") && ty.is_some_and(|t| !t.nullable) {
                v = quote_spanned!(span=> ::core::option::Option::Some(#v));
            }
            // ((stage 14 FINAL-T) a property of a function type the API has as a method giving nothing, `override
            // val content: @Composable () -> Unit = { … }` of a `Scene`: the method calls it)
            if item.ret.trim() == "()" && ty.is_some_and(|t| matches!(t.kind, TypeKind::Function(_))) {
                v = quote_spanned!(span=> (#v)());
            }
            out.push(api_method(item, v, span));
        }
        for m in own {
            let Member::Decl(Decl::Function(f)) = m else { continue };
            if !is_override(&f.modifiers) {
                continue;
            }
            // ((stage 14 WPD) a member extension's receiver the trait method's first parameter:
            // `SceneStrategyScope<T>.calculateScene(entries)`, `calculate_scene(&self, scope, entries)`)
            let ext = usize::from(f.receiver.is_some());
            let Some(item) = index::lookup(&f.name.name)
                .iter()
                .find(|i| i.via == t && i.kind == index::Kind::Method && i.params.len() == f.params.len() + ext)
            else {
                continue;
            };
            let m = ident(&snake(&f.name.name), span);
            let recv = if place == Place::Enum { quote_spanned!(span=> *self) } else { quote_spanned!(span=> self) };
            let names: Vec<TokenStream> = item.params[..ext]
                .iter()
                .map(|p| ident(p.rust, span).into_token_stream())
                .chain(f.params.iter().zip(&item.params[ext..]).map(|(p, ip)| lent_value_arg(p, ip, span)))
                .collect();
            // ((stage 14 WPD) a suspending one the API's trait boxes, `LocalFuture<'static, T>`: the class's async
            // function run on a clone of the object, Kotlin's reference to it)
            if f.is_suspend() && item.ret.trim_start().starts_with("LocalFuture") {
                let (this, obj) = if place == Place::Enum {
                    (quote_spanned!(span=> *self), quote_spanned!(span=> __kz_obj))
                } else {
                    (quote_spanned!(span=> ::core::clone::Clone::clone(self)), quote_spanned!(span=> &__kz_obj))
                };
                out.push(api_method(
                    item,
                    quote_spanned!(span=> {
                        let __kz_obj = #this;
                        ::std::boxed::Box::pin(async move { #name::#m(#obj, #(#names),*).await })
                    }),
                    span,
                ));
                continue;
            }
            // ((stage 15 closing) a nullable result the override gives as a value, Kotlin's covariant return —
            // `override fun createFromParcel(source: Parcel) = NavItemData(source)` of a `Parcelable.Creator<
            // NavItemData?>` —: in `Some` (a nullable one as it is))
            let ret = item.ret.trim();
            let bound = binds.get(ret).map(|t| t.to_string().replace(' ', "")).unwrap_or_else(|| ret.replace(' ', ""));
            let call = quote_spanned!(span=> #name::#m(#recv, #(#names),*));
            let call = if bound.starts_with("Option<") || bound.starts_with("::core::option::Option<") {
                quote_spanned!(span=> ::core::convert::Into::into(#call))
            } else if ret.replace(' ', "").starts_with("Vec<Option<") {
                // ((stage 16 K3) Kotlin's `Array<T?>` of a nullable `T`: `kt::KtNullArray`)
                let kt = self.kt(span);
                quote_spanned!(span=> #kt::KtNullArray::kt_null_array(#call))
            } else {
                call
            };
            out.push(api_method(item, call, span));
        }
        // ((stage 15 closing) `@Parcelize class P(…) : Parcelable`: kotlin-parcelize's `writeToParcel`, the
        // constructor's properties written in their order (their saved values), no special contents)
        if t == "Parcelable"
            && let ClassAst::Class(c) = &d.ast
            && class::parcelized(c)
            && !own.iter().any(|m| matches!(m, Member::Decl(Decl::Function(f)) if is_override(&f.modifiers)))
        {
            let rt = respan(self.rt().clone(), span);
            let getters: Vec<proc_macro2::Ident> = c
                .primary_constructor
                .iter()
                .flat_map(|p| p.params.iter())
                .map(|p| ident(&snake(&p.param.name.name), span))
                .collect();
            out.push(quote_spanned!(span=> fn describe_contents(&self) -> i32 { 0 }));
            out.push(quote_spanned! {span=>
                fn write_to_parcel(&self, dest: #rt::kt::Parcel, flags: i32) {
                    let _ = flags;
                    #(dest.write_value(#rt::Saveable::save(&self.#getters()));)*
                }
            });
        }
        out
    }
}
