//! A trait's members: their hidden bodies, signatures, generic dispatch and forwarding, and the signatures a
//! class's trait has.

use super::super::{class, expr, tailrec, this_name};
use super::*;

impl Gen<'_, '_> {
    /// The hidden name of a trait's member's body (`__kz_plate_describe`).
    pub(crate) fn hidden_name(trait_owner: &str, rust: &str) -> String {
        format!("__kz_{}_{}", type_snake(trait_owner), rust.trim_start_matches("r#"))
    }

    /// A trait's function: required (abstract), or its body a hidden method and the function calling it (an
    /// override of a supertype's: the hidden method alone, what the supertype's impls call).
    pub(super) fn trait_function(&mut self, f: &Function, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
        // ((stage 16) `tailrec`: a loop; the modifiers a member may have, as a class's)
        if f.modifiers.has(ModifierKind::Tailrec) {
            return self.trait_function(&tailrec::rewrite(f), cx, owner);
        }
        self.check_member_fn_modifiers(f);
        // (a generic one with a body: a method of the trait's extension trait, implemented for every value of it —
        // its objects too, `dyn I` —, which a trait object's own methods can't be)
        // ((stage 14 FINAL-T) Kotlin's virtual call of it: the object's class's override when the object is of a
        // class of the text overriding it — `generic_dispatch` —; an abstract one's body that alone)
        if !f.type_params.is_empty() {
            // ((stage 16 K3) an open class's (or an interface's) override of a supertype's generic function: its body
            // a hidden method of its extension trait, which the supertype's dispatch calls for the objects whose
            // nearest override it is, `generic_dispatch`)
            if is_override(&f.modifiers) {
                // ((stage 17 K11) its Rust name beside a property of its name: `size_t`)
                let hidden = Self::hidden_name(owner, &self.member_fn_rust(&cx.owner, f));
                let m = self.trait_fn(f, cx, &hidden, true);
                self.classes.trait_ext.push(m);
                return Vec::new();
            }
            // ((stage 17 K11) its body alone besides, under its hidden name: what a subclass's `super.f(x)` calls, past
            // the dispatch to the overrides)
            if f.body.is_some() {
                let rust = self.member_fn_rust(&cx.owner, f);
                let hidden = Self::hidden_name(owner, &rust);
                let m = self.trait_fn(f, cx, &hidden, true);
                self.classes.trait_ext.push(m);
            }
            let dispatch = self.generic_dispatch(owner, f);
            // ((stage 16 K5) an interface of a variance adapter: its erased form, which an adapter answers, asked
            // first — `variance::erased_generic`)
            let erased = self.erased_generic(owner, f, cx);
            let dispatch = match &erased {
                Some((_, ask)) => quote!(#ask #dispatch),
                None => dispatch,
            };
            let f = &if f.body.is_none() {
                let mut g = f.clone();
                let msg = format!("abstract function {} called on an object that doesn't override it", f.name.name);
                let todo = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(Expr {
                            kind: ExprKind::Name(Ident { name: "TODO".into(), backticked: false, loc: f.loc }),
                            loc: f.loc,
                        }),
                        type_args: Vec::new(),
                        args: vec![Arg {
                            name: None,
                            spread: false,
                            value: Expr {
                                kind: ExprKind::String(StringLit {
                                    parts: vec![StringPart::Text { text: msg, loc: f.loc }],
                                    raw: false,
                                }),
                                loc: f.loc,
                            },
                            loc: f.loc,
                        }],
                        trailing_lambda: None,
                    },
                    loc: f.loc,
                };
                // ((stage 16 K3) a composable one's (it gives nothing): a statement)
                g.body = Some(if f.is_kompozable() {
                    FunctionBody::Block(Block {
                        stmts: vec![Stmt { kind: StmtKind::Expr(todo), loc: f.loc }],
                        braced: true,
                        loc: f.loc,
                    })
                } else {
                    FunctionBody::Expr(todo)
                });
                g
            } else {
                f.clone()
            };
            let saved = std::mem::replace(&mut self.classes.dispatch, dispatch);
            let rust = self.member_fn_rust(&cx.owner, f);
            self.record_rust_name(f.name.loc, &rust);
            let m = self.trait_fn(f, cx, &rust, true);
            self.classes.dispatch = saved;
            self.classes.trait_ext.push(m);
            return erased.map(|(decl, _)| decl).into_iter().collect();
        }
        // ((stage 16) a composable one: `class::composable_virtual`)
        if f.is_kompozable() {
            return self.composable_virtual(f, cx, owner);
        }
        let rust = self.member_fn_rust(&cx.owner, f);
        self.record_rust_name(f.name.loc, &rust);
        let Some(body) = &f.body else {
            return vec![self.trait_fn(f, cx, &rust, false)];
        };
        let _ = body;
        let hidden = Self::hidden_name(owner, &rust);
        let mut out = vec![self.trait_fn(f, cx, &hidden, true)];
        if !is_override(&f.modifiers) {
            out.push(self.trait_forward(f, cx, &rust, &hidden));
        }
        out
    }

    /// (stage 14 FINAL-T) The start of a generic function's body of a trait's extension trait (`fun <T> wrap(x: T)`
    /// of `open class Box`, or of an interface): Kotlin's virtual call, the object's class's override — each class
    /// of the text (not generic) deriving from the trait's class and overriding the function (an object expression
    /// with one is such a class, `class::find_locals`) tried by the object's class (`as_any`), its own method
    /// called; else the body that follows (the class's own, or none of an abstract one's).
    pub(crate) fn generic_dispatch(&mut self, owner: &str, f: &Function) -> TokenStream {
        let span = self.span(f.loc);
        let kt = self.kt(span);
        if f.is_suspend() {
            return quote!();
        }
        let Some(od) = self.classes.decls.iter().find(|d| d.info.members_trait().as_deref() == Some(owner)).cloned()
        else {
            return quote!();
        };
        let rust = self.member_fn_rust_cased(owner, f);
        let names: Vec<proc_macro2::Ident> =
            f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
        // ((stage 16 K3) a function's value: the trait's method has the shared closure, the class's method takes a
        // closure — one calling it)
        let args: Vec<TokenStream> = f
            .params
            .iter()
            .zip(&names)
            .map(|(p, n)| match p.ty.as_ref().map(|t| &t.kind) {
                Some(TypeKind::Function(ft)) if !p.ty.as_ref().is_some_and(|t| t.nullable) => {
                    let xs: Vec<proc_macro2::Ident> =
                        (0..ft.params.len()).map(|k| format_ident!("__kz_a{}", k, span = span)).collect();
                    quote_spanned!(span=> { let __kz_f = ::core::clone::Clone::clone(&#n); move |#(#xs),*| __kz_f(#(#xs),*) })
                }
                _ => quote_spanned!(span=> #n),
            })
            .collect();
        let tps: Vec<proc_macro2::Ident> = f.type_params.iter().map(|t| ident(&t.name.name, span)).collect();
        // ((stage 16 K5) a generic trait's (`Shelf<T>`): the class's object is of its one implementation, `Shelf<Dog>`,
        // so its `T` is `Dog` there — each value given and the result as that type, `kt_same_type`)
        let trait_params: Vec<&str> = od.info.type_params.iter().map(String::as_str).collect();
        let args: Vec<TokenStream> = if od.info.type_params.is_empty() {
            args
        } else {
            f.params
                .iter()
                .zip(&names)
                .zip(args)
                .map(|((p, n), a)| match p.ty.as_ref().map(|t| &t.kind) {
                    _ if !p.ty.as_ref().is_some_and(|t| type_mentions(t, &trait_params)) => a,
                    Some(TypeKind::Function(ft)) if !p.ty.as_ref().is_some_and(|t| t.nullable) => {
                        let xs: Vec<proc_macro2::Ident> =
                            (0..ft.params.len()).map(|k| format_ident!("__kz_a{}", k, span = span)).collect();
                        quote_spanned!(span=> {
                            let __kz_f = ::core::clone::Clone::clone(&#n);
                            move |#(#xs),*| #kt::kt_same_type(__kz_f(#(#kt::kt_same_type(#xs)),*))
                        })
                    }
                    _ => quote_spanned!(span=> #kt::kt_same_type(#a)),
                })
                .collect()
        };
        let same = |call: TokenStream| {
            if f.result.as_ref().is_some_and(|t| type_mentions(t, &trait_params)) {
                quote_spanned!(span=> #kt::kt_same_type(#call))
            } else {
                call
            }
        };
        let mut out = TokenStream::new();
        let overrides = |d: &ClassDecl| {
            members_of_ast(&d.ast).iter().any(|m| {
                matches!(m, Member::Decl(Decl::Function(g))
                    if is_override(&g.modifiers) && g.name.name == f.name.name && g.params.len() == f.params.len()
                        && g.type_params.len() == f.type_params.len())
            })
        };
        for d in self.classes.decls.clone() {
            // (a class whose objects are of its own Rust type: a final one, an open one's own objects)
            if !d.own || !d.info.type_params.is_empty() || d.info.rust == od.info.rust {
                continue;
            }
            if !matches!(d.info.shape, Shape::Data | Shape::Plain | Shape::Object)
                || !matches!(d.info.inherit, Inherit::Final | Inherit::Open)
            {
                continue;
            }
            let derives = self.ancestors(&d).iter().any(|a| match &a.kind {
                SuperKind::Class(r) | SuperKind::Interface(r) => *r == od.info.rust,
                _ => false,
            });
            if !derives {
                continue;
            }
            // ((stage 16 K3) the override nearest it: its own, or an open class's between it and the trait's class
            // — `open class Middle : Wrapper { override fun <T> wrap(…) }`, `class Leaf : Middle()` —, that class's
            // body a method of its extension trait, `trait_function`)
            let mut at = Some(d.clone());
            let mut found = None;
            while let Some(c) = at {
                if c.info.rust == od.info.rust {
                    break;
                }
                if overrides(&c) {
                    found = Some(c);
                    break;
                }
                at = self.superclass(&c).and_then(|s| match s.kind {
                    SuperKind::Class(r) => self.decl_of(&r),
                    _ => None,
                });
            }
            let Some(c) = found else { continue };
            let k = ident(&d.info.rust, span);
            let call = match c.info.members_trait() {
                Some(t) if c.info.inherit != Inherit::Final => {
                    let ext = format_ident!("{t}Ext", span = span);
                    let h = ident(&Self::hidden_name(&t, &rust), span);
                    quote_spanned!(span=> #ext::#h::<#(#tps),*>(__kz_o, #(#args),*))
                }
                _ => {
                    // ((stage 17 K11) the override's own Rust name in its class: `wide_t` beside a property `wide`)
                    let own = members_of_ast(&c.ast).iter().find_map(|m| match m {
                        Member::Decl(Decl::Function(g))
                            if is_override(&g.modifiers)
                                && g.name.name == f.name.name
                                && g.params.len() == f.params.len()
                                && g.type_params.len() == f.type_params.len() =>
                        {
                            Some(self.member_fn_rust_cased(&c.info.rust, g))
                        }
                        _ => None,
                    });
                    let m = ident(own.as_deref().unwrap_or(&rust), span);
                    quote_spanned!(span=> #k::#m::<#(#tps),*>(__kz_o, #(#args),*))
                }
            };
            let call = same(call);
            out.extend(quote_spanned! {span=>
                if let ::core::option::Option::Some(__kz_o) = #kt::KtObject::as_any(self).downcast_ref::<#k>() {
                    return #call;
                }
            });
        }
        out
    }

    /// `fn f(&self, a: A) -> R { self.__kz_b_f(a) }`.
    pub(super) fn trait_forward(&mut self, f: &Function, cx: &MemberCx, rust: &str, hidden: &str) -> TokenStream {
        let span = self.span(f.loc);
        let (params, ret) = self.trait_signature(f, cx);
        let names: Vec<proc_macro2::Ident> = params.iter().map(|(n, _)| n.clone()).collect();
        let ps = params.iter().map(|(n, t)| quote_spanned!(span=> #n: #t));
        let i = ident(rust, self.span(f.name.loc));
        let h = ident(hidden, span);
        let wc = self.classes.trait_where.clone();
        quote_spanned!(span=> fn #i(&self, #(#ps),*) #ret #wc { self.#h(#(#names),*) })
    }

    /// A trait method's parameters (value types) and result (`-> R`, a suspending one's `-> kt::KtFuture<'_, R>`).
    pub(crate) fn trait_signature(
        &mut self,
        f: &Function,
        cx: &MemberCx,
    ) -> (Vec<(proc_macro2::Ident, TokenStream)>, TokenStream) {
        let span = self.span(f.loc);
        let mut params = Vec::new();
        // ((stage 16) a member extension's: the value it extends first, lent — `__kz_ext: &i32` —, as a class's is)
        if let Some(r) = &f.receiver {
            let t = self.rust_type(r, TypePos::Value);
            let t = if self.lent_mut(r) { quote_spanned!(span=> &mut #t) } else { quote_spanned!(span=> &#t) };
            params.push((ident("__kz_ext", span), t));
        }
        for p in &f.params {
            let n = self.name_ident(&snake(&p.name.name), p.name.loc);
            let t = match &p.ty {
                Some(t) => self.rust_type(t, TypePos::Value),
                None => quote_spanned!(span=> _),
            };
            params.push((n, t));
        }
        let ret_text = self.member_ret_text(f, cx);
        let unit = Ty::from_rust(&ret_text) == Ty::Unit;
        let out = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => Some(self.rust_type(t, TypePos::Value)),
            Some(_) => None,
            None if !unit => {
                let ty = Ty::from_rust(&ret_text);
                let written: Option<TokenStream> = (!ret_text.contains('_')).then(|| ret_text.parse().ok()).flatten();
                if ty.is_vague()
                    && let Some(t) = written
                {
                    Some(respan(t, span))
                } else if ty.is_vague() {
                    self.error(
                        f.name.loc,
                        format!(
                            "write `{}`'s return type: its expression's type isn't one KompozR can tell",
                            f.name.name
                        ),
                    );
                    None
                } else {
                    Some(self.rust_of_ty(&ty, span))
                }
            }
            None => None,
        };
        let kt = self.kt(span);
        let ret = match (f.is_suspend(), out) {
            (true, Some(o)) => quote_spanned!(span=> -> #kt::KtFuture<'_, #o>),
            (true, None) => quote_spanned!(span=> -> #kt::KtFuture<'_, ()>),
            (false, Some(o)) => quote_spanned!(span=> -> #o),
            (false, None) => quote!(),
        };
        (params, ret)
    }

    /// A trait's function as Rust's: `fn name(&self, …) -> R;` without a body, else with its body translated (the
    /// trait's value `self`, its other members in scope).
    pub(crate) fn trait_fn(&mut self, f: &Function, cx: &MemberCx, rust: &str, with_body: bool) -> TokenStream {
        let span = self.span(f.loc);
        let (params, ret) = self.trait_signature(f, cx);
        let generics = if f.type_params.is_empty() { quote!() } else { self.fn_generics(f, span) };
        let i = ident(rust, if with_body { span } else { self.span(f.name.loc) });
        let ps: Vec<TokenStream> = params.iter().map(|(n, t)| quote_spanned!(span=> #n: #t)).collect();
        if !with_body {
            return quote_spanned!(span=> fn #i #generics (&self, #(#ps),*) #ret;);
        }
        let ret_text = self.member_ret_text(f, cx);
        let ret_ty = Ty::from_rust(&ret_text);
        let unit = ret_ty == Ty::Unit;
        let suspend = f.is_suspend();
        // ((stage 16 K3) a generic composable of an interface or open class (a method of its extension trait, see
        // `trait_function`): its body composes, through the caller's place (`#[track_caller]`)
        let composable = f.is_kompozable();
        self.fun = FnState {
            kompozable: composable,
            nullable_result: ret_ty.is_nullable(),
            shared_result: None,
            result: Some(ret_ty.clone()),
        };
        self.enter_member(cx, &f.name.name, true);
        self.in_async = suspend;
        self.inline_async = false;
        // ((stage 16) a member extension's value: the innermost implicit receiver, `this`)
        let renamed;
        let f = match &f.receiver {
            Some(r) => {
                let lent_mut = self.lent_mut(r);
                self.receivers.push(ImplicitReceiver {
                    rust: "__kz_ext".into(),
                    ty: r.simple_name().map(|n| owner_name(last_segment(&n))).unwrap_or_default(),
                    value: self.ty_of(r),
                    labels: vec![f.name.name.clone()],
                    depth: 0,
                    by_ref: true,
                    by_mut: lent_mut,
                    owned_used: Default::default(),
                });
                if r.nullable {
                    self.declare("this", "__kz_ext".into(), LocalKind::Param, self.ty_of(r));
                    renamed = this_name::renamed(f);
                    &renamed
                } else {
                    f
                }
            }
            None => f,
        };
        for p in &f.params {
            let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            // ((stage 16 K3) a function's: the trait's method takes the shared closure, `trait_signature`)
            let shared = matches!(ty, Ty::Fun(_));
            let ty = match ty {
                Ty::Fun(mut f) => {
                    f.shared = true;
                    Ty::Fun(f)
                }
                t => t,
            };
            self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
            if shared && let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(&p.name.name)) {
                l.shared_closure = true;
            }
        }
        let body = match &f.body {
            Some(FunctionBody::Block(b)) => self.fn_block(b, unit),
            Some(FunctionBody::Expr(e)) if unit => {
                let s = self.stmt_expr(e);
                quote!(#s;)
            }
            Some(FunctionBody::Expr(e)) => {
                let want = expr::Want { some: ret_ty.is_nullable(), result: true, ..Default::default() };
                self.value_want(e, want)
            }
            None => quote!(),
        };
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let lets = self.member_lets(cx, span);
        let dispatch = std::mem::take(&mut self.classes.dispatch);
        if composable {
            // (the object's own override called before the body composes: a jump out of its group would leave it
            // open)
            let wc = self.classes.trait_where.clone();
            return quote_spanned! {span=>
                #[track_caller]
                fn #i #generics (&self, #(#ps),*) #ret #wc {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #dispatch
                    #rt::kompozable_block!({ #lets #rt::named_args!(#kz_types { #body }) })
                }
            };
        }
        let inner = quote_spanned! {span=>
            #[allow(unused_imports)]
            use #kt::ext::*;
            #dispatch
            #lets
            #rt::named_args!(#kz_types { #body })
        };
        let wc = self.classes.trait_where.clone();
        if suspend {
            quote_spanned!(span=> fn #i #generics (&self, #(#ps),*) #ret #wc { ::std::boxed::Box::pin(async move { #inner }) })
        } else {
            quote_spanned!(span=> fn #i #generics (&self, #(#ps),*) #ret #wc { #inner })
        }
    }

    /// A trait's property: an abstract one's getter (and setter) required, a getter's body as a function's.
    pub(super) fn trait_property(&mut self, p: &Property, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
        let Binding::Name(n) = &p.binding else {
            return vec![self.destructuring_member(p.loc)];
        };
        // ((stage 16) a member extension property: its accessors' functions, `class::ext_property`)
        if p.receiver.is_some() {
            let Some((_, g, s)) = class::ext_property::accessors(p) else { return Vec::new() };
            let mut out = self.trait_function(&g, cx, owner);
            if let Some(s) = s {
                out.extend(self.trait_function(&s, cx, owner));
            }
            return out;
        }
        let pspan = self.span(p.loc);
        let rust = snake(&n.name);
        if let Some(g) = &p.getter
            && g.body.is_some()
            && matches!(p.init, PropertyInit::None)
        {
            let f = getter_function(p, n, g);
            let mut out = self.trait_function(&f, cx, owner);
            // ((stage 16) a `var`'s setter: its body the trait's too — an interface has no field to set, Kotlin's
            // rule, so it has one)
            if p.is_var() {
                match p.setter.as_ref().and_then(|s| s.body.clone().map(|b| (s, b))) {
                    Some((s, body)) => {
                        let mut param = s.param.clone().unwrap_or(Param {
                            annotations: Vec::new(),
                            modifiers: Modifiers::default(),
                            name: Ident { name: "value".into(), backticked: false, loc: s.loc },
                            ty: None,
                            default: None,
                            read_by_default: false,
                            loc: s.loc,
                        });
                        param.ty = param.ty.or_else(|| p.ty.clone()).or_else(|| g.ty.clone());
                        let set = Function {
                            annotations: Vec::new(),
                            modifiers: p.modifiers.clone(),
                            type_params: Vec::new(),
                            receiver: None,
                            name: Ident { name: format!("set_{rust}"), backticked: false, loc: s.loc },
                            params: vec![param],
                            result: None,
                            constraints: Vec::new(),
                            body: Some(body),
                            loc: s.loc,
                        };
                        out.extend(self.trait_function(&set, cx, owner));
                    }
                    None => self.error(
                        p.loc,
                        format!(
                            "`{}` needs a setter with a body: an interface's property has no backing field (Kotlin's rule)",
                            n.name
                        ),
                    ),
                }
            }
            return out;
        }
        if !matches!(p.init, PropertyInit::None) || p.getter.is_some() || p.setter.is_some() {
            return vec![self.error_ts(
                p.loc,
                "an interface's property has no value of its own (an abstract one, or one with a getter)",
            )];
        }
        let Some(t) = &p.ty else {
            return vec![self.error_ts(n.loc, &format!("write `{}`'s type", n.name))];
        };
        let i = self.name_ident(&rust, n.loc);
        let t = self.rust_type(t, TypePos::Value);
        let mut out = vec![quote_spanned!(pspan=> fn #i(&self) -> #t;)];
        if p.is_var() {
            let s = format_ident!("set_{}", rust.trim_start_matches("r#"), span = pspan);
            out.push(quote_spanned!(pspan=> fn #s(&self, value: #t);));
        }
        out
    }

    /// An error, as tokens where some are written.
    pub(super) fn error_ts(&mut self, loc: Loc, message: &str) -> TokenStream {
        self.error(loc, message.to_string());
        quote!()
    }

    /// The methods of a user's trait (its own, not its supertraits'), as a class implementing it writes them: the
    /// trait's type parameters bound to `args`.
    pub(crate) fn trait_sigs(&mut self, d: &ClassDecl, args: &[Type]) -> Vec<Sig> {
        let tps: Vec<String> = d.info.type_params.clone();
        let binds: HashMap<String, Type> = tps.iter().cloned().zip(args.iter().cloned()).collect();
        let owner = d.info.members_trait().unwrap_or_else(|| d.info.rust.clone());
        let cx = MemberCx {
            owner: owner.clone(),
            shape: d.info.shape,
            companion: d.info.companion.clone(),
            outers: Vec::new(),
        };
        let mut out = Vec::new();
        let span = Span::call_site();
        let sig_of = |me: &mut Self, f: &Function, rust: &str, kotlin: &str, role: Role, required: bool| {
            let mut g = f.clone();
            for p in &mut g.params {
                if let Some(t) = &p.ty {
                    p.ty = Some(substitute(t, &binds));
                }
            }
            g.result = g.result.map(|t| substitute(&t, &binds));
            // (the result itself: a suspending one's future is the signature's)
            g.modifiers.list.retain(|m| m.kind != ModifierKind::Suspend);
            let (params, ret) = me.quiet(|me| me.trait_signature(&g, &cx));
            let ret = if ret.is_empty() {
                None
            } else {
                // (`-> R` without the arrow)
                Some(ret.into_iter().skip(2).collect::<TokenStream>())
            };
            Sig {
                kotlin: kotlin.to_string(),
                rust: rust.to_string(),
                params,
                ret,
                suspend: f.is_suspend(),
                role,
                arity: f.params.len(),
                required,
                composable: f.is_kompozable(),
            }
        };
        if d.info.shape != Shape::Interface {
            out.push(Sig {
                kotlin: String::new(),
                rust: format!("__kz_{}", type_snake(&d.info.rust)),
                params: Vec::new(),
                ret: None,
                suspend: false,
                role: Role::Hidden,
                arity: 0,
                required: true,
                composable: false,
            });
        }
        let ctor: Vec<ConstructorParam> = match &d.ast {
            ClassAst::Class(c) => c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect(),
            ClassAst::Object(_) => Vec::new(),
        };
        for cp in ctor.iter().filter(|cp| cp.property.is_some()) {
            let Some(t) = &cp.param.ty else { continue };
            let t = substitute(t, &binds);
            let rust = snake(&cp.param.name.name);
            let tt = self.quiet(|me| me.rust_type(&t, TypePos::Value));
            let name = if is_override(&cp.param.modifiers) { Self::hidden_name(&owner, &rust) } else { rust.clone() };
            out.push(Sig {
                kotlin: cp.param.name.name.clone(),
                rust: name,
                params: Vec::new(),
                ret: Some(tt.clone()),
                suspend: false,
                role: if is_override(&cp.param.modifiers) { Role::Hidden } else { Role::Getter },
                arity: 0,
                required: false,
                composable: false,
            });
            if cp.property == Some(Mutability::Var) {
                out.push(Sig {
                    kotlin: cp.param.name.name.clone(),
                    rust: format!("set_{}", rust.trim_start_matches("r#")),
                    params: vec![(ident("value", span), tt)],
                    ret: None,
                    suspend: false,
                    role: Role::Setter,
                    arity: 1,
                    required: false,
                    composable: false,
                });
            }
        }
        let members = members_of_ast(&d.ast).to_vec();
        for m in &members {
            match m {
                Member::Decl(Decl::Function(f)) if f.type_params.is_empty() => {
                    let rust = self.member_fn_rust(&d.info.rust, f);
                    if f.body.is_none() {
                        out.push(sig_of(self, f, &rust, &f.name.name, Role::Function, true));
                    } else {
                        let hidden = Self::hidden_name(&owner, &rust);
                        out.push(sig_of(self, f, &hidden, &f.name.name, Role::Hidden, false));
                        if !is_override(&f.modifiers) {
                            out.push(sig_of(self, f, &rust, &f.name.name, Role::Function, false));
                        }
                    }
                }
                Member::Decl(Decl::Property(p)) if p.receiver.is_none() => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let rust = snake(&n.name);
                    let getter_only =
                        p.getter.as_ref().is_some_and(|g| g.body.is_some()) && matches!(p.init, PropertyInit::None);
                    // ((stage 17 K7) not one its initializers give its value)
                    let deferred = self.classes.deferred.contains(&(owner.clone(), n.name.clone()));
                    let abstract_ = !deferred && matches!(p.init, PropertyInit::None) && p.getter.is_none();
                    let ty = p.ty.as_ref().map(|t| substitute(t, &binds));
                    let tt = match &ty {
                        Some(t) => self.quiet(|me| me.rust_type(t, TypePos::Value)),
                        None => {
                            let pty = self.quiet(|me| me.member_property_ty(p, &cx));
                            self.rust_of_ty(&pty, span)
                        }
                    };
                    let overridden = is_override(&p.modifiers);
                    let (name, role) = if overridden || getter_only && !abstract_ {
                        if overridden {
                            (Self::hidden_name(&owner, &rust), Role::Hidden)
                        } else {
                            (rust.clone(), Role::Getter)
                        }
                    } else {
                        (rust.clone(), Role::Getter)
                    };
                    out.push(Sig {
                        kotlin: n.name.clone(),
                        rust: name,
                        params: Vec::new(),
                        ret: Some(tt.clone()),
                        suspend: false,
                        role,
                        arity: 0,
                        required: abstract_,
                        composable: false,
                    });
                    if getter_only && !overridden {
                        out.push(Sig {
                            kotlin: n.name.clone(),
                            rust: Self::hidden_name(&owner, &rust),
                            params: Vec::new(),
                            ret: Some(tt.clone()),
                            suspend: false,
                            role: Role::Hidden,
                            arity: 0,
                            required: false,
                            composable: false,
                        });
                    }
                    if p.is_var() {
                        out.push(Sig {
                            kotlin: n.name.clone(),
                            rust: format!("set_{}", rust.trim_start_matches("r#")),
                            params: vec![(ident("value", span), tt)],
                            ret: None,
                            suspend: false,
                            role: Role::Setter,
                            arity: 1,
                            required: abstract_,
                            composable: false,
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }
}
