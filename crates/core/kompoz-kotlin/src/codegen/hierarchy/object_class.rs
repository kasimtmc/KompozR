//! Object expressions extending classes or interfaces: the class each one becomes and its overrides.

use super::super::{class, expr, object_expr};
use super::*;

impl Gen<'_, '_> {
    /// The trait an object expression extending a class (or several types) is a value of: its class's (`BOpen`, an
    /// API base's), else its first interface's.
    pub(crate) fn object_class_trait(&self, supers: &[SuperType]) -> Option<(String, Vec<Type>)> {
        let mut first = None;
        for s in supers {
            let kind = s.ty.simple_name().and_then(|n| self.super_kind(&n))?;
            let args = type_args_of(&s.ty);
            let t = match &kind {
                SuperKind::Class(r) => {
                    let c = self.user_class_rust(r)?;
                    if c.inherit == Inherit::Sealed {
                        return None;
                    }
                    return Some((c.members_trait()?, args));
                }
                SuperKind::Base(b) => return Some((b.rust.to_string(), args)),
                SuperKind::Interface(r) => r.clone(),
                SuperKind::Api(t) => t.clone(),
            };
            first.get_or_insert((t, args));
        }
        first
    }

    /// `object : Base(args), I { … }`: a struct of its own holding the base class's part (a user's open or abstract
    /// class's `BBase`, an API base's state), its overrides as closures of the object (`__kz_this`, their
    /// receiver), its `override val`s' values; each supertype's trait implemented, the base's initializer run on the
    /// object made; its value the class's shared object (`Rc<dyn BOpen>`, `Rc<dyn ViewModel>`).
    pub(crate) fn object_expr_class(&mut self, supers: &[SuperType], body: &ClassBody, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        for s in supers {
            if s.ty.simple_name().and_then(|n| self.super_kind(&n)).is_none() {
                return self.error_ts(
                    s.loc,
                    &format!("`{}` isn't a class or interface KompozR knows", s.ty.simple_name().unwrap_or_default()),
                );
            }
            // ((stage 16) `I by value`: as a class's, an interface of the crate's Kotlin)
            if s.delegate.is_some()
                && !matches!(s.ty.simple_name().and_then(|n| self.super_kind(&n)), Some(SuperKind::Interface(_)))
            {
                return self.error_ts(s.loc, "only an interface is implemented by delegation (`I by value`)");
            }
        }
        // ((WPA-rest) a base of the second kind, `NavigationEventHandler`, `NavType`: its struct made with the
        // object's callbacks, `callbacks`)
        if let [s] = supers
            && let Some(SuperKind::Base(b)) = s.ty.simple_name().and_then(|n| self.super_kind(&n))
            && !b.value.is_empty()
        {
            return self.object_expr_callbacks(b, s, body, loc);
        }
        let Some((main, main_args)) = self.object_class_trait(supers) else {
            // (Kotlin's rules: a sealed class's or interface's subclasses are its declared ones, never local or
            // anonymous; a final class has none)
            for s in supers {
                if let Some(SuperKind::Class(r) | SuperKind::Interface(r)) =
                    s.ty.simple_name().and_then(|n| self.super_kind(&n))
                    && let Some(c) = self.user_class_rust(&r)
                {
                    let name = s.ty.simple_name().unwrap_or_default();
                    if c.inherit == Inherit::Sealed {
                        return self.error_ts(
                            s.loc,
                            &format!("an object expression can't extend the sealed `{name}` (Kotlin's rule: a sealed type's subclasses are declared, not local or anonymous)"),
                        );
                    }
                    if c.members_trait().is_none() {
                        return self
                            .error_ts(s.loc, &format!("`{name}` is final: it can't be extended (Kotlin's rule)"));
                    }
                }
            }
            return self.error_ts(loc, "an object expression extends a class or interface KompozR knows");
        };
        let d = ClassDecl {
            info: class::UserClass {
                kotlin: "<object>".into(),
                rust: "__KzObject".into(),
                shape: Shape::Object,
                companion: None,
                inherit: Inherit::Final,
                type_params: Vec::new(),
                inner: None,
                fun_interface: false,
                open: "__KzObjectOpen".into(),
                lifted: Vec::new(),
            },
            ast: ClassAst::Object(Box::new(Object {
                annotations: Vec::new(),
                modifiers: Modifiers::default(),
                name: None,
                supers: supers.to_vec(),
                body: body.clone(),
                loc,
            })),
            outer: None,
            own: true,
        };
        let obj = ident("__KzObject", span);
        let mut fields = Vec::new();
        let mut values = Vec::new();
        if let Some((f, e)) = self.super_field(&d, Place::Plain, span) {
            fields.push(f);
            values.push(e);
        }
        let init = self.super_init(&d, quote_spanned!(span=> &__kz_o), Place::Data, span);
        // ((stage 16) `I by value`: the delegate held (`__kz_by0`), what the object doesn't override of the
        // interface (and of the interfaces above it) its)
        let mut delegated: Vec<(SuperKind, TokenStream)> = Vec::new();
        for (k, s) in supers.iter().enumerate() {
            let Some(e) = &s.delegate else { continue };
            let Some(SuperKind::Interface(r)) = s.ty.simple_name().and_then(|n| self.super_kind(&n)) else { continue };
            let f = format_ident!("__kz_by{k}", span = span);
            let ty = self.ty_of(&s.ty);
            let t = self.rust_type(&s.ty, TypePos::Value);
            let from = self.peek_ty(e);
            let v = self.value(e);
            let v = self.coerce(v, &from, &ty, span);
            fields.push(quote_spanned!(span=> #f: #t));
            values.push(quote_spanned!(span=> #f: #v));
            let path = quote_spanned!(span=> self.#f);
            delegated.push((SuperKind::Interface(r.clone()), path.clone()));
            if let Some(sd) = self.decl_of(&r) {
                for a in self.ancestors(&sd) {
                    delegated.push((a.kind, path.clone()));
                }
            }
        }
        let ancestors = self.ancestors(&d);
        let chain = self.class_chain(&d);
        // (the class trait the overrides' bodies see the object as: its members theirs)
        let recv_trait = main.clone();
        let main_path = self.ancestor_trait_named(&main, &main_args, span);
        // (each own member: the closure or value it is, by Kotlin's name)
        // ((stage 17 K11) a property's getter told from a function of its name: `true`)
        let mut overrides: Vec<(String, usize, TokenStream, bool)> = Vec::new();
        // (an `override var`'s setter's body, by Kotlin's name; the higher-ranked closures' functions)
        let mut setters: Vec<(String, TokenStream)> = Vec::new();
        let mut helpers: Vec<TokenStream> = Vec::new();
        let mut k = 0;
        for m in &body.members {
            match m {
                Member::Decl(Decl::Function(f)) if f.receiver.is_none() && f.type_params.is_empty() => {
                    let Some((params, ret)) = self.object_override_sig(&ancestors, &f.name.name, f.params.len(), false)
                    else {
                        self.error(
                            f.name.loc,
                            format!("`{}` overrides no function of the object's supertypes", f.name.name),
                        );
                        continue;
                    };
                    let fspan = self.span(f.loc);
                    let names: Vec<proc_macro2::Ident> =
                        f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
                    let field = format_ident!("m{k}", span = fspan);
                    k += 1;
                    // ((WPA-rest) a suspending one: the boxed future borrowing the object (`KtFuture<'_, R>`), its
                    // closure made higher-ranked by a function of the block's own)
                    let ret = if f.is_suspend() {
                        let kt = self.kt(fspan);
                        let r = ret.clone().unwrap_or_else(|| quote_spanned!(fspan=> ()));
                        Some(quote_spanned!(fspan=> #kt::KtFuture<'_, #r>))
                    } else {
                        ret
                    };
                    let r = ret.as_ref().map(|r| quote_spanned!(fspan=> -> #r));
                    fields.push(
                        quote_spanned!(fspan=> #field: ::std::rc::Rc<dyn ::core::ops::Fn(&#obj, #(#params),*) #r>),
                    );
                    let closure = self.object_fn_closure_with(
                        f,
                        &params,
                        ret.as_ref(),
                        &names,
                        Some((&quote!(#obj), &recv_trait)),
                    );
                    if f.is_suspend() {
                        let kt = self.kt(fspan);
                        let out = ret
                            .as_ref()
                            .and_then(|r| object_expr::future_output(&r.to_string()))
                            .and_then(|o| o.parse::<TokenStream>().ok())
                            .unwrap_or_else(|| quote!(()));
                        let hr = format_ident!("__kz_hr{k}", span = fspan);
                        helpers.push(quote_spanned! {fspan=>
                            fn #hr<F: for<'a> ::core::ops::Fn(&'a #obj, #(#params),*) -> #kt::KtFuture<'a, #out>>(f: F) -> F { f }
                        });
                        values.push(quote_spanned!(fspan=> #field: ::std::rc::Rc::new(#hr(#closure))));
                    } else {
                        values.push(quote_spanned!(fspan=> #field: ::std::rc::Rc::new(#closure)));
                    }
                    overrides.push((
                        f.name.name.clone(),
                        f.params.len(),
                        quote_spanned!(fspan=> (self.#field)(self, #(#names),*)),
                        false,
                    ));
                }
                // ((WPA-rest) an `override var`: a cell of the object's, its setter's too)
                Member::Decl(Decl::Property(p))
                    if p.is_var()
                        && matches!(p.init, PropertyInit::Value(_))
                        && p.getter.is_none()
                        && p.setter.is_none() =>
                {
                    let (Binding::Name(n), PropertyInit::Value(v)) = (&p.binding, &p.init) else { continue };
                    let Some((_, Some(t))) = self.object_override_sig(&ancestors, &n.name, 0, true) else {
                        self.error(n.loc, format!("`{}` overrides no property of the object's supertypes", n.name));
                        continue;
                    };
                    let pspan = self.span(p.loc);
                    let field = format_ident!("p{k}", span = pspan);
                    k += 1;
                    let val = self.value_want(v, expr::Want { str_ok: false, ..Default::default() });
                    fields.push(quote_spanned!(pspan=> #field: ::std::cell::RefCell<#t>));
                    values.push(quote_spanned!(pspan=> #field: ::std::cell::RefCell::new(#val)));
                    overrides.push((
                        n.name.clone(),
                        0,
                        quote_spanned!(pspan=> ::core::clone::Clone::clone(&*self.#field.borrow())),
                        true,
                    ));
                    setters.push((n.name.clone(), quote_spanned!(pspan=> *self.#field.borrow_mut() = value)));
                }
                Member::Decl(Decl::Property(p)) if !p.is_var() && matches!(p.init, PropertyInit::Value(_)) => {
                    let (Binding::Name(n), PropertyInit::Value(v)) = (&p.binding, &p.init) else { continue };
                    let Some((_, Some(t))) = self.object_override_sig(&ancestors, &n.name, 0, true) else {
                        self.error(n.loc, format!("`{}` overrides no property of the object's supertypes", n.name));
                        continue;
                    };
                    let pspan = self.span(p.loc);
                    let field = format_ident!("p{k}", span = pspan);
                    k += 1;
                    let val = self.value_want(v, expr::Want { str_ok: false, ..Default::default() });
                    fields.push(quote_spanned!(pspan=> #field: #t));
                    values.push(quote_spanned!(pspan=> #field: #val));
                    overrides.push((
                        n.name.clone(),
                        0,
                        quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#field)),
                        true,
                    ));
                }
                // ((stage 16) an override computed by its accessors (a stored one the object's state made a local
                // of, `object_expr_value`, read and written by them): closures of the object, a getter's and a
                // setter's)
                Member::Decl(Decl::Property(p)) if p.getter.as_ref().is_some_and(|g| g.body.is_some()) => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let ty = match &p.ty {
                        Some(t) => Some(self.rust_type(t, TypePos::Value)),
                        None => self.object_override_sig(&ancestors, &n.name, 0, true).and_then(|(_, t)| t),
                    };
                    let Some(t) = ty else {
                        self.error(n.loc, format!("`{}` overrides no property of the object's supertypes", n.name));
                        continue;
                    };
                    // (a setter where a supertype's property has one)
                    let settable = ancestors.iter().any(|a| {
                        self.ancestor_decl(a).is_some_and(|ad| {
                            self.quiet(|me| me.trait_sigs(&ad, &a.args))
                                .iter()
                                .any(|s| s.kotlin == n.name && s.role == Role::Setter)
                        })
                    });
                    for (f, param) in object_expr::accessor_functions(p, n) {
                        if param.is_some() && !settable {
                            continue;
                        }
                        let fspan = self.span(f.loc);
                        let field = format_ident!("m{k}", span = fspan);
                        k += 1;
                        let (ps, names, ret) = match &param {
                            None => (Vec::new(), Vec::new(), Some(t.clone())),
                            Some(v) => (vec![t.clone()], vec![self.name_ident(&snake(&v.name.name), v.name.loc)], None),
                        };
                        let r = ret.as_ref().map(|r| quote_spanned!(fspan=> -> #r));
                        fields.push(
                            quote_spanned!(fspan=> #field: ::std::rc::Rc<dyn ::core::ops::Fn(&#obj, #(#ps),*) #r>),
                        );
                        let closure = self.object_fn_closure_with(
                            &f,
                            &ps,
                            ret.as_ref(),
                            &names,
                            Some((&quote!(#obj), &recv_trait)),
                        );
                        values.push(quote_spanned!(fspan=> #field: ::std::rc::Rc::new(#closure)));
                        match &param {
                            None => {
                                overrides.push((n.name.clone(), 0, quote_spanned!(fspan=> (self.#field)(self)), true))
                            }
                            Some(_) => {
                                setters.push((n.name.clone(), quote_spanned!(fspan=> (self.#field)(self, value))))
                            }
                        }
                    }
                }
                // (its diagnostics are given)
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Decl(Decl::Function(f)) if !f.type_params.is_empty() => {
                    self.error(f.loc, object_expr::generic_override_error(f));
                }
                Member::Decl(Decl::Function(f)) => {
                    // (a member extension, `override fun ContentDrawScope.draw()`: a class's member, `class.rs`)
                    self.error(
                        f.loc,
                        format!(
                            "`{}` is a member extension of an object expression: declare the object as a class (a class's member extensions are translated)",
                            f.name.name
                        ),
                    );
                }
                Member::Decl(Decl::Property(p)) => {
                    self.error(
                        p.loc,
                        "this property of an object expression is the object's state: written so it is one",
                    );
                }
                Member::Decl(d) => self.error(d.loc(), object_expr::object_declaration_error(d)),
                // (run where the object is made: `object_expr_value` writes its state and `init` blocks first)
                Member::Init(_) => {}
                Member::Constructor(c) => self.error(c.loc, "an object has no constructors"),
            }
        }
        // The traits: each supertype's, what the object overrides routed to its closures.
        let kt = self.kt(span);
        let mut impls = TokenStream::new();
        for a in &ancestors {
            let tr = self.ancestor_trait(a, false, span);
            let mut items = Vec::new();
            match &a.kind {
                SuperKind::Interface(_) | SuperKind::Class(_) => {
                    let Some(ad) = self.ancestor_decl(a) else { continue };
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
                        let path = base_path(Place::Local, depth, span);
                        items.push(quote_spanned!(span=> fn #acc(&self) -> &#base #bg { #path }));
                    }
                    for s in self.trait_sigs(&ad, &a.args) {
                        if s.role == Role::Hidden {
                            continue;
                        }
                        let own = overrides.iter().find(|(n, ar, _, property)| {
                            *n == s.kotlin
                                && match s.role {
                                    Role::Function => *ar == s.arity && !*property,
                                    Role::Getter => *property,
                                    _ => false,
                                }
                        });
                        let setter = setters.iter().find(|(n, _)| *n == s.kotlin && s.role == Role::Setter);
                        let body = match (own, setter) {
                            (_, Some((_, b))) => {
                                let v = s.params.first().map(|(n, _)| n.clone());
                                Some(match v {
                                    Some(v) if v != "value" => quote_spanned!(span=> { let value = #v; #b; }),
                                    _ => quote_spanned!(span=> #b;),
                                })
                            }
                            (Some((_, _, b, _)), _) if s.suspend => Some(b.clone()),
                            (Some((_, _, b, _)), _) => Some(b.clone()),
                            (None, None) => None,
                        };
                        let body = match body {
                            Some(b) => Some(b),
                            None => chain.iter().take_while(|b| b.info.rust != ad.info.rust).find_map(|b| {
                                let bc: Vec<ConstructorParam> = match &b.ast {
                                    ClassAst::Class(c) => {
                                        c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect()
                                    }
                                    ClassAst::Object(_) => Vec::new(),
                                };
                                let bm = members_of_ast(&b.ast);
                                crate::codegen::hierarchy::overrides(bm, &bc, &s).then(|| {
                                    let bt = b.info.members_trait().unwrap_or_default();
                                    let h = ident(
                                        &Self::hidden_name(&bt, &self.overrider_rust(&b.info.rust, bm, &s)),
                                        span,
                                    );
                                    let t = ident(&bt, span);
                                    let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                                    quote_spanned!(span=> #t::#h(self, #(#names),*))
                                })
                            }),
                        };
                        // ((stage 16) else the delegate of `I by value`, where the interface is one)
                        let body = match body {
                            None if s.required || delegated.iter().any(|(k, _)| *k == a.kind) => {
                                match delegated.iter().find(|(k, _)| *k == a.kind) {
                                    Some((_, path)) => {
                                        let m = ident(&s.rust, span);
                                        let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                                        let trp = self.ancestor_trait(a, true, span);
                                        Some(quote_spanned!(span=> #trp::#m(&*#path, #(#names),*)))
                                    }
                                    None => None,
                                }
                            }
                            b => b,
                        };
                        if let Some(b) = body {
                            items.push(sig_with_body(&s, b, span, &kt));
                        }
                    }
                }
                SuperKind::Base(b) => {
                    if let Some((acc, state)) = base_state(*b) {
                        let depth = chain.len();
                        let path = base_path(Place::Local, depth, span);
                        let a = ident(acc, span);
                        let s: TokenStream = respan(state.parse().unwrap_or_else(|_| quote!(_)), span);
                        items.push(quote_spanned!(span=> fn #a(&self) -> &#s { (#path).get_ref() }));
                    }
                    items.extend(self.object_api_overrides(b.rust, &overrides, span));
                }
                SuperKind::Api(t) => {
                    let t = t.clone();
                    items.extend(self.object_api_overrides(&t, &overrides, span));
                }
            }
            impls.extend(quote_spanned!(span=> #[allow(non_snake_case, clippy::all)] impl #tr for #obj { #(#items)* }));
        }
        let ptr = if trait_object(&main) == Some("Arc") {
            quote_spanned!(span=> ::std::sync::Arc)
        } else {
            quote_spanned!(span=> ::std::rc::Rc)
        };
        let o = self.fresh("object", span);
        quote_spanned! {span=>
            {
                #[allow(non_camel_case_types, clippy::type_complexity)]
                struct #obj { #(#fields),* }
                #(#helpers)*
                #impls
                let __kz_o = #obj { #(#values),* };
                #init
                let #o: #ptr<dyn #main_path> = #ptr::new(__kz_o);
                #o
            }
        }
    }

    /// A trait's path by its Rust name and type arguments (`PlateOpen`, `Feed<i32>`).
    pub(super) fn ancestor_trait_named(&mut self, t: &str, args: &[Type], span: Span) -> TokenStream {
        let i = self.outside_trait(t, span).unwrap_or_else(|| {
            let i = ident(t, span);
            quote!(#i)
        });
        let a: Vec<TokenStream> = args.iter().map(|x| self.type_arg(x)).collect();
        if a.is_empty() { quote_spanned!(span=> #i) } else { quote_spanned!(span=> #i<#(#a),*>) }
    }

    /// The signature (Rust's parameter types and result) of the member of an object's supertypes its member named
    /// `name` overrides: a user's trait's (by its declaration), an API trait's (by the index).
    pub(super) fn object_override_sig(
        &mut self,
        ancestors: &[Ancestor],
        name: &str,
        arity: usize,
        property: bool,
    ) -> Option<(Vec<TokenStream>, Option<TokenStream>)> {
        for a in ancestors {
            match &a.kind {
                SuperKind::Interface(_) | SuperKind::Class(_) => {
                    let Some(ad) = self.ancestor_decl(a) else { continue };
                    let found = self.trait_sigs(&ad, &a.args).into_iter().find(|s| {
                        s.kotlin == name
                            && if property {
                                s.role == Role::Getter
                            } else {
                                s.role == Role::Function && s.arity == arity
                            }
                    });
                    if let Some(s) = found {
                        return Some((s.params.into_iter().map(|(_, t)| t).collect(), s.ret));
                    }
                }
                SuperKind::Base(b) => {
                    if let Some(x) = api_sig(b.rust, name, arity, a.kind.clone(), &self.outside_paths()) {
                        return Some(x);
                    }
                }
                SuperKind::Api(t) => {
                    if let Some(x) = api_sig(t, name, arity, a.kind.clone(), &self.outside_paths()) {
                        return Some(x);
                    }
                }
            }
        }
        None
    }

    /// An API trait's methods an object's members override, routed to them.
    pub(super) fn object_api_overrides(
        &mut self,
        t: &str,
        overrides: &[(String, usize, TokenStream, bool)],
        span: Span,
    ) -> Vec<TokenStream> {
        let mut out = Vec::new();
        let paths = self.outside_paths();
        for (name, arity, body, _) in overrides {
            let Some(item) = index::lookup(name)
                .iter()
                .find(|i| i.via == t && i.kind == index::Kind::Method && i.params.len() == *arity)
            else {
                continue;
            };
            out.push(api_method(item, body.clone(), &paths, span));
        }
        out
    }
}
