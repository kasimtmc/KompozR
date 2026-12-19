//! A class's members: their scope (`self`, the companion, outer objects), types, functions (composable ones
//! too), getters and the companion's constants.

use super::super::{expr, hierarchy, last_segment, object_expr, resolve, tailrec, this_name};
use super::*;

impl Gen<'_, '_> {
    /// Opens a member's scope: its receivers (the value `self`, the companion in scope, an inner class's outer
    /// objects), as `MemberCx` says.
    pub(crate) fn enter_member(&mut self, cx: &MemberCx, label: &str, with_self: bool) {
        self.scopes = vec![HashMap::new()];
        self.receivers.clear();
        self.frames.clear();
        self.loops.clear();
        self.lambdas.clear();
        for o in cx.outers.iter().rev() {
            self.receivers.push(ImplicitReceiver {
                rust: o.var.clone(),
                ty: o.ty.clone(),
                value: o.value.clone(),
                labels: vec![o.label.clone()],
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
        }
        if let Some(c) = &cx.companion {
            self.receivers.push(ImplicitReceiver {
                rust: "__kz_companion".into(),
                ty: c.clone(),
                value: Ty::named(c),
                labels: vec!["Companion".into()],
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
        }
        if with_self {
            // (a generic class's value of its own type parameters: what its members' `T` is inside it)
            let params: Vec<Ty> = index::generics(&cx.owner).unwrap_or_default().iter().map(|p| Ty::named(p)).collect();
            let value = Ty::Named(cx.owner.clone(), params);
            // ((stage 14 M3NODE) labeled with the class's name too: `this@Node` in a member extension, whose own
            // `this` is its receiver)
            let mut labels = vec![label.to_string()];
            if let Some(c) = self.user_class_rust(&cx.owner) {
                let k = c.kotlin.rsplit('.').next().unwrap_or(&c.kotlin).to_string();
                if k != label {
                    labels.push(k);
                }
            }
            self.receivers.push(ImplicitReceiver {
                rust: "self".into(),
                ty: cx.owner.clone(),
                value: value.clone(),
                labels,
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
            self.declare("this", "self".into(), LocalKind::Param, value);
        }
        // ((stage 16 K3) a local class's captures of its function's locals: `captures`)
        self.declare_captures(&cx.owner, &cx.outers);
    }

    /// (stage 14 M3NODE) The result type of the API's method a member function overrides, where it is a boxed trait
    /// object (`Box<dyn ModifierNode>` of `IndicationNodeFactory.create`): Rust's text.
    pub(crate) fn api_boxed_result(&mut self, cx: &MemberCx, f: &Function) -> Option<String> {
        if !hierarchy::is_override(&f.modifiers) {
            return None;
        }
        let d = self.decl_of(&cx.owner)?;
        let ext = usize::from(f.receiver.is_some());
        for a in self.ancestors(&d) {
            let t = match &a.kind {
                hierarchy::SuperKind::Api(t) => t.clone(),
                hierarchy::SuperKind::Base(b) => b.rust.to_string(),
                _ => continue,
            };
            for tr in object_expr::api_chain(&t) {
                let found = index::lookup(&f.name.name)
                    .iter()
                    .find(|i| i.via == tr && i.kind == index::Kind::Method && i.params.len() == f.params.len() + ext);
                if let Some(i) = found {
                    let r = i.ret.trim();
                    return (r.starts_with("Box<dyn ") && !r.contains("Fn")).then(|| r.to_string());
                }
            }
        }
        None
    }

    /// A member function's result type as the index's text.
    pub(crate) fn member_ret_text(&mut self, f: &Function, cx: &MemberCx) -> String {
        if let Some(t) = &f.result {
            return self.quiet(|g| g.rust_type(t, TypePos::Return)).to_string();
        }
        match &f.body {
            Some(FunctionBody::Expr(e)) => {
                let ty = self.member_expr_ty(f, e, cx);
                // (an override's: the overridden member's, where its expression doesn't tell — `override fun next()
                // = value` of a `T`)
                if (ty.is_vague() || matches!(&ty, Ty::Named(n, a) if a.is_empty() && n.len() == 1))
                    && hierarchy::is_override(&f.modifiers)
                    && let Some(t) = self.overridden_result(&cx.owner, f)
                {
                    return t;
                }
                if ty == Ty::Unit { "()".into() } else { self.rust_of_ty(&ty, Span::call_site()).to_string() }
            }
            _ => "()".into(),
        }
    }

    /// The type of a member function's expression body, its parameters and receivers in scope.
    pub(super) fn member_expr_ty(&mut self, f: &Function, e: &Expr, cx: &MemberCx) -> Ty {
        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
        self.enter_member(cx, &f.name.name, true);
        for p in &f.params {
            let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
        }
        let t = self.peek_ty(e);
        (self.scopes, self.receivers) = saved;
        t
    }

    /// A member property's type: written, or its initializer's (the class's other members and the constructor's
    /// parameters in scope).
    pub(crate) fn member_property_ty(&mut self, p: &Property, cx: &MemberCx) -> Ty {
        if let Some(t) = &p.ty {
            return self.ty_of(t);
        }
        let e = match (&p.init, &p.getter) {
            // ((stage 14 WPB) a getter's expression before an initializer: the property's value is the getter's)
            (_, Some(Accessor { body: Some(FunctionBody::Expr(e)), .. })) => e,
            (PropertyInit::Value(e), _) => e,
            (PropertyInit::Delegate(e), _) => e,
            _ => return Ty::Unknown,
        };
        let delegated = p.is_delegated() && p.getter.is_none();
        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
        self.enter_member(cx, "", true);
        if let Some(c) = self.classes.decls.iter().find(|d| d.info.rust == cx.owner).cloned()
            && let ClassAst::Class(k) = &c.ast
            && let Some(pc) = &k.primary_constructor
        {
            for cp in &pc.params {
                let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                self.declare_at(&cp.param.name, snake(&cp.param.name.name), LocalKind::Param, ty);
            }
        }
        let t = if delegated { self.delegate_ty(e) } else { self.peek_ty(e) };
        (self.scopes, self.receivers) = saved;
        t
    }

    /// `pub const Companion: CCompanion = CCompanion {};` of a class with a companion (Kotlin's `C.Companion`).
    pub(super) fn companion_const(&self, info: &UserClass, span: Span) -> TokenStream {
        match &info.companion {
            Some(c) => {
                let ci = proc_macro2::Ident::new(c, span);
                quote_spanned!(span=> #[allow(non_upper_case_globals)] pub const Companion: #ci = #ci {};)
            }
            None => quote!(),
        }
    }

    /// (stage 16) `val (a, b) = …` as a class's member: Kotlin's destructuring declarations are local ones only.
    pub(crate) fn destructuring_member(&mut self, loc: Loc) -> TokenStream {
        self.error(loc, "a destructuring declaration is a local one only, not a member (Kotlin's rule)");
        quote!()
    }

    /// A member's visibility: `pub`, `pub(crate)`, private (Kotlin's `private` member: the class's, Rust's module's).
    pub(super) fn member_vis(&mut self, m: &Modifiers, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        match m.visibility() {
            Visibility::Public => quote_spanned!(span=> pub),
            Visibility::Internal => quote_spanned!(span=> pub(crate)),
            Visibility::Private => quote!(),
            // (Kotlin's `protected`: the class's and its subclasses' — the crate's here, where they are)
            Visibility::Protected => {
                let _ = loc;
                quote_spanned!(span=> pub(crate))
            }
        }
    }

    /// A property with only a getter (`val big get() = total > 100`): a method.
    pub(super) fn getter_member(&mut self, p: &Property, cx: &MemberCx) -> TokenStream {
        let Binding::Name(n) = &p.binding else { return quote!() };
        let Some(g) = &p.getter else { return quote!() };
        let Some(body) = &g.body else {
            // ((stage 16) `val x: Int get` (an annotated default getter) with nothing to give: Kotlin's error)
            self.error(
                n.loc,
                format!("`{}` must be initialized, have a getter's body or be abstract (Kotlin's rule)", n.name),
            );
            return quote!();
        };
        let f = Function {
            annotations: Vec::new(),
            modifiers: p.modifiers.clone(),
            type_params: Vec::new(),
            receiver: None,
            name: n.clone(),
            params: Vec::new(),
            result: p.ty.clone().or_else(|| g.ty.clone()),
            constraints: Vec::new(),
            body: Some(body.clone()),
            loc: p.loc,
        };
        let saved = std::mem::take(&mut self.scopes);
        let out = self.member_fn(&f, cx);
        self.scopes = saved;
        out
    }

    /// A member function: a method of the type (`&self`; an enum's `self`), translated as a function is.
    pub(crate) fn member_fn(&mut self, f: &Function, cx: &MemberCx) -> TokenStream {
        // ((stage 14 FINAL-T) `hashCode()`'s arithmetic Kotlin's, wrapping)
        let hash = f.name.name == "hashCode" && f.params.is_empty();
        let saved = std::mem::replace(&mut self.control.wrapping, hash);
        let out = self.member_fn_with(f, cx, None);
        self.control.wrapping = saved;
        out
    }

    /// A composable member function, `@Composable fun Content()` of a class: a hidden composable of the object (a
    /// clone of its handle, or its value) and the parameters, restartable as a composable function is, beside the
    /// class; the method `Content(…)` calls it (`state.Content()` in a composable).
    pub(super) fn composable_member(&mut self, f: &Function, cx: &MemberCx) -> TokenStream {
        // ((stage 16) of an interface or an open class: the trait's method, `composable_virtual`)
        if cx.shape == Shape::Interface || self.user_class_rust(&cx.owner).is_none() {
            return self.composable_virtual(f, cx, &cx.owner).into_iter().collect();
        }
        self.composable_parts(f, cx, None).1
    }

    /// (stage 16) A composable member of a trait (an interface's, an open class's `XOpen`), `@Composable fun
    /// Content()`: an abstract one the trait's `#[track_caller]` method, one with a body a hidden composable of the
    /// object as Kotlin's virtual call has it — the trait's shared object (`Rc<dyn X>`, from `__kz_shared_x`, which
    /// every class implementing the trait gives) — called by the trait's hidden method (what overrides and
    /// `super` reach) and the method calling that. Not restartable on its own, as Compose's open composables aren't.
    pub(crate) fn composable_virtual(&mut self, f: &Function, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
        let span = self.span(f.loc);
        let caller = quote_spanned!(span=> #[track_caller]);
        let rust = self.member_fn_rust(&cx.owner, f);
        if f.body.is_none() {
            let decl = self.trait_fn(f, cx, &rust, false);
            return vec![quote!(#caller #decl)];
        }
        let (hidden, _, method_sig) = self.composable_parts(f, cx, Some(owner));
        let Some((params, ret, names)) = method_sig else { return Vec::new() };
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let shared = format_ident!("__kz_shared_{}", hierarchy::type_snake(owner), span = span);
        let hidden_m = ident(&Self::hidden_name(owner, &rust), span);
        let i = self.name_ident(&rust, f.name.loc);
        // ((stage 16 K5) a generic trait's: its parameters' bounds, which the hidden composable has)
        let wc = self.classes.trait_where.clone();
        let mut out = vec![quote_spanned! {span=>
            #[doc(hidden)]
            #caller
            fn #hidden_m(&self, #(#params),*) #ret #wc {
                let __kz_receiver = self.#shared();
                #rt::kompozable_block!(#kz_types { #hidden(__kz_receiver, #(#names = #names),*) })
            }
        }];
        if !hierarchy::is_override(&f.modifiers) {
            out.push(
                quote_spanned!(span=> #caller fn #i(&self, #(#params),*) #ret #wc { self.#hidden_m(#(#names),*) }),
            );
        }
        out
    }

    /// A composable member's hidden composable (beside the class, `side_items`) and the method calling it; of a
    /// trait (`virtual_of`), the hidden composable takes the trait's shared object and, instead of the method, its
    /// trait signature's parameters, result and parameter names are given.
    #[allow(clippy::type_complexity)]
    pub(super) fn composable_parts(
        &mut self,
        f: &Function,
        cx: &MemberCx,
        virtual_of: Option<&str>,
    ) -> (proc_macro2::Ident, TokenStream, Option<(Vec<TokenStream>, TokenStream, Vec<proc_macro2::Ident>)>) {
        let span = self.span(f.loc);
        // ((stage 16) of a generic class, or generic itself: the hidden composable has the class's type parameters,
        // then its own; the method its own)
        let decl = match virtual_of {
            Some(t) => self.classes.decls.iter().find(|d| d.info.members_trait().as_deref() == Some(t)).cloned(),
            None => self.decl_of(&cx.owner),
        };
        let (class_generics, owner_args) = match &decl {
            Some(d) => {
                let (g, u, _) = self.class_generics(d, span);
                (g, u)
            }
            None => (quote!(), quote!()),
        };
        self.collect_stars();
        let fn_generics = self.fn_generics(f, span);
        let hidden_generics = merge_generics(&class_generics, &fn_generics, span);
        let inline = f.modifiers.has(ModifierKind::Inline) || virtual_of.is_some();
        let unit = f.result.as_ref().is_none_or(|t| self.ty_of(t) == Ty::Unit);
        let restartable = !inline && unit;
        self.fun = FnState { kompozable: true, nullable_result: false, shared_result: None, result: None };
        self.enter_member(cx, &f.name.name, true);
        // (the object: the hidden function's first parameter)
        if let Some(r) = self.receivers.iter_mut().rev().find(|r| r.rust == "self") {
            r.rust = "__kz_this".into();
        }
        let this_ty = self.receivers.iter().rev().find(|r| r.rust == "__kz_this").map(|r| r.value.clone());
        self.declare("this", "__kz_this".into(), LocalKind::Param, this_ty.unwrap_or(Ty::named(&cx.owner)));
        self.in_async = false;
        self.inline_async = false;
        let mut params = Vec::new();
        let mut converts = Vec::new();
        for p in &f.params {
            let (tokens, convert) = self.param(p, restartable, inline);
            params.push(tokens);
            converts.extend(convert);
        }
        let ret = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => {
                let rt = self.rust_type(t, TypePos::Return);
                quote_spanned!(span=> -> #rt)
            }
            _ => quote!(),
        };
        let body = match &f.body {
            Some(FunctionBody::Block(b)) => self.fn_block(b, unit),
            Some(FunctionBody::Expr(e)) if unit => {
                let s = self.stmt_expr(e);
                quote!(#s;)
            }
            // ((stage 16) one giving a value, `fun label(): String = stringResource(…)`: its value)
            Some(FunctionBody::Expr(e)) => {
                let nullable = f.result.as_ref().is_some_and(|t| t.nullable);
                self.value_want(e, expr::Want { some: nullable, result: true, ..Default::default() })
            }
            None => {
                self.error(f.name.loc, "a function here needs a body");
                quote!()
            }
        };
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let lets = self.member_lets(cx, span).to_string().replace("self.", "__kz_this.");
        let lets: TokenStream = respan(lets.parse().unwrap_or_default(), span);
        let owner_ident = proc_macro2::Ident::new(&cx.owner, span);
        // (a trait's: its shared object, as Kotlin's values of it are)
        let owner = match virtual_of {
            Some(t) => {
                let t = proc_macro2::Ident::new(t, span);
                quote_spanned!(span=> ::std::rc::Rc<dyn #t #owner_args>)
            }
            None => quote_spanned!(span=> #owner_ident #owner_args),
        };
        let hidden = format_ident!("__kz_member_{}_{}", cx.owner, f.name.name, span = span);
        // ((stage 14 LISTS) a camelCase one — `fun toLayoutType(): NavigationSuiteType` of an enum — snake_case, as its
        // calls write it; a PascalCase one as written)
        let rust_name =
            if f.name.name.starts_with(char::is_uppercase) { f.name.name.clone() } else { snake(&f.name.name) };
        let name = self.name_ident(&rust_name, f.name.loc);
        let names: Vec<proc_macro2::Ident> =
            f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
        let vis = self.member_vis(&f.modifiers, f.loc);
        let attr = self.kompozable_attr(inline || !unit, span);
        let allow = allow_attr(span);
        let (recv, this) = if cx.shape == Shape::Enum {
            (quote_spanned!(span=> self), quote_spanned!(span=> self))
        } else {
            (quote_spanned!(span=> &self), quote_spanned!(span=> ::core::clone::Clone::clone(self)))
        };
        self.classes.side_items.extend(quote_spanned! {span=>
            #allow
            #attr
            #[doc(hidden)]
            #vis fn #hidden #hidden_generics (__kz_this: #owner, #(#params),*) #ret {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #lets
                #(#converts)*
                #body
            }
        });
        let mparams: Vec<TokenStream> = f
            .params
            .iter()
            .map(|p| {
                let saved = std::mem::take(&mut self.scopes);
                self.scopes = vec![HashMap::new()];
                let (t, _) = self.param(p, false, false);
                self.scopes = saved;
                t
            })
            .collect();
        if virtual_of.is_some() {
            let (tparams, tret) = self.trait_signature(f, cx);
            let ps: Vec<TokenStream> = tparams.iter().map(|(n, t)| quote_spanned!(span=> #n: #t)).collect();
            return (hidden, quote!(), Some((ps, tret, names)));
        }
        let method = quote_spanned! {span=>
            #[track_caller]
            #vis fn #name #fn_generics (#recv, #(#mparams),*) #ret {
                let __kz_receiver = #this;
                #rt::kompozable_block!(#kz_types { #hidden(__kz_receiver, #(#names = #names),*) })
            }
        };
        (hidden, method, None)
    }

    /// The modifiers a member function may have (a class's, an interface's, an open class's); the others are
    /// Kotlin's errors.
    pub(crate) fn check_member_fn_modifiers(&mut self, f: &Function) {
        for m in &f.modifiers.list {
            match m.kind {
                ModifierKind::Public
                | ModifierKind::Private
                | ModifierKind::Internal
                | ModifierKind::Suspend
                | ModifierKind::Inline
                | ModifierKind::Final
                | ModifierKind::Open
                | ModifierKind::Abstract
                | ModifierKind::Override
                // ((stage 14 WPB) see `operators`)
                | ModifierKind::Operator
                | ModifierKind::Infix
                // ((stage 16) `protected`: `member_vis`; `actual`: as written; `tailrec`: a loop, `tailrec`)
                | ModifierKind::Protected
                | ModifierKind::Actual
                | ModifierKind::Tailrec => {}
                ModifierKind::External => self.error(
                    m.loc,
                    "an `external` member function has no body KompozR can call (a JNI method's): a Rust function of \
                     the module is a top-level `external fun`",
                ),
                _ => not_applicable(self, m, "a member function"),
            }
        }
    }

    /// [`member_fn`](Self::member_fn), its body `given` where there is one (an enum class's `match` of its entries).
    pub(crate) fn member_fn_with(&mut self, f: &Function, cx: &MemberCx, given: Option<TokenStream>) -> TokenStream {
        let span = self.span(f.loc);
        // ((stage 16) its tail calls of itself a loop, `tailrec`)
        if f.modifiers.has(ModifierKind::Tailrec) {
            return self.member_fn_with(&tailrec::rewrite(f), cx, given);
        }
        self.check_member_fn_modifiers(f);
        if f.is_kompozable() {
            return self.composable_member(f, cx);
        }
        // ((stage 14 WPD) a member extension, `override fun SceneStrategyScope<T>.calculateScene(…)`: its receiver an
        // API type's value lent (`&SceneStrategyScope<T>`), the parameter `__kz_ext` before the others, the innermost
        // implicit receiver of its body)
        // ((stage 16) of the crate's class or a nullable type too: its value lent, `&Point`, `&Option<String>`)
        let ext = f.receiver.clone();
        // ((stage 16) a nullable one's `this`, smart-cast as a local: `this_name`)
        let nullable_ext = ext.as_ref().is_some_and(|r| r.nullable);
        let renamed;
        let f = if nullable_ext {
            renamed = this_name::renamed(f);
            &renamed
        } else {
            f
        };
        let suspend = f.is_suspend();
        // ((stage 14 M3NODE) an override of the API's method giving a boxed trait object Kotlin writes as an interface
        // its class is — `override fun create(…): DelegatableNode = Node(…)` of an `IndicationNodeFactory`, Rust's
        // `Box<dyn ModifierNode>` —: the API's type, the value boxed)
        let api_boxed = self.api_boxed_result(cx, f);
        let ret_text = api_boxed.clone().unwrap_or_else(|| self.member_ret_text(f, cx));
        let ret_ty = Ty::from_rust(&ret_text);
        let unit = ret_ty == Ty::Unit;
        self.fun = FnState {
            kompozable: false,
            nullable_result: ret_ty.is_nullable(),
            shared_result: None,
            result: Some(ret_ty.clone()),
        };
        self.enter_member(cx, &f.name.name, true);
        self.in_async = suspend;
        self.inline_async = false;
        self.collect_stars();
        let mut params = Vec::new();
        let mut converts = Vec::new();
        // ((stage 14 FINAL-T) the receiver lent, used by a lambda kept past the call — an object expression's
        // closures: a clone of it, `__kz___kz_ext`, `use_receiver`)
        let ext_owned: std::rc::Rc<std::cell::Cell<bool>> = Default::default();
        if let Some(r) = &ext {
            let rust_ty = self.rust_type(r, TypePos::Value);
            let name = r.simple_name().map(|n| owner_name(last_segment(&n))).unwrap_or_default();
            self.receivers.push(resolve::ImplicitReceiver {
                rust: "__kz_ext".into(),
                ty: name,
                value: self.ty_of(r),
                labels: vec![f.name.name.clone()],
                depth: 0,
                by_ref: true,
                by_mut: false,
                owned_used: ext_owned.clone(),
            });
            if nullable_ext {
                self.declare("this", "__kz_ext".into(), LocalKind::Param, self.ty_of(r));
            }
            let i = proc_macro2::Ident::new("__kz_ext", span);
            // ((stage 14 M3NODE) a drawing object Rust lends mutably, `override fun ContentDrawScope.draw()` of a
            // `DrawModifierNode`: `&mut`, as the trait's method takes it)
            if self.lent_mut(r) {
                if let Some(x) = self.receivers.last_mut() {
                    x.by_mut = true;
                }
                params.push(quote_spanned!(span=> #i: &mut #rust_ty));
            } else {
                params.push(quote_spanned!(span=> #i: &#rust_ty));
            }
        }
        for p in &f.params {
            let (tokens, convert) = self.param(p, false, false);
            params.push(tokens);
            converts.extend(convert);
        }
        let generics = self.fn_generics(f, span);
        let ret = match &f.result {
            _ if api_boxed.is_some() => {
                let rt: TokenStream = respan(ret_text.parse().unwrap_or_default(), span);
                quote_spanned!(span=> -> #rt)
            }
            Some(t) if self.ty_of(t) != Ty::Unit => {
                let rt = self.rust_type(t, TypePos::Return);
                quote_spanned!(span=> -> #rt)
            }
            Some(_) => quote!(),
            None => match &f.body {
                Some(FunctionBody::Expr(e)) if !unit => {
                    // (a generic type of the class's own type parameters, `Duo<B, A>`: as inference wrote it)
                    let written: Option<TokenStream> =
                        (!ret_text.contains('_') && ret_text != "()").then(|| ret_text.parse().ok()).flatten();
                    if ret_ty.is_vague()
                        && let Some(t) = written
                    {
                        let s = self.span(e.loc);
                        let t = respan(t, s);
                        quote_spanned!(s=> -> #t)
                    } else if ret_ty.is_vague() {
                        self.error(
                            f.name.loc,
                            format!(
                                "write `{}`'s return type: its expression's type isn't one KompozR can tell (`fun {}(…): Type = …`)",
                                f.name.name, f.name.name
                            ),
                        );
                        quote!()
                    } else {
                        let s = self.span(e.loc);
                        let t = self.rust_of_ty(&ret_ty, s);
                        quote_spanned!(s=> -> #t)
                    }
                }
                _ => quote!(),
            },
        };
        // ((stage 16 K6) its class's type parameters and its own, which an object expression in its body takes)
        let saved_generics = std::mem::take(&mut self.outer_generics);
        let owner = self.decl_of(&cx.owner).or_else(|| {
            self.classes.decls.iter().find(|d| d.info.members_trait().as_deref() == Some(cx.owner.as_str())).cloned()
        });
        if let Some(d) = owner {
            self.outer_generics = self.quiet(|g| g.class_type_params(&d, true, span));
        }
        if !f.type_params.is_empty() {
            let bounded = self.quiet(|g| g.fn_type_params(f, span));
            self.outer_generics.extend(f.type_params.iter().map(|p| p.name.name.clone()).zip(bounded));
        }
        let body = match (&f.body, given) {
            (_, Some(g)) => g,
            (Some(FunctionBody::Block(b)), None) => self.fn_block(b, unit),
            (Some(FunctionBody::Expr(e)), None) => {
                if unit {
                    let s = self.stmt_expr(e);
                    quote!(#s;)
                } else {
                    let want = expr::Want { some: ret_ty.is_nullable(), result: true, ..Default::default() };
                    self.value_want(e, want)
                }
            }
            (None, None) => {
                self.error(f.name.loc, "a function here needs a body");
                quote!()
            }
        };
        self.outer_generics = saved_generics;
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let companion = self.member_lets(cx, span);
        let vis = self.member_vis(&f.modifiers, f.loc);
        // ((stage 14 WPB) `toString` as `to_string_kt`; one of several overloads mangled)
        let rust_name = self.member_fn_rust(&cx.owner, f);
        self.record_rust_name(f.name.loc, &rust_name);
        let name = self.name_ident(&rust_name, f.name.loc);
        let recv = cx.receiver(span);
        let asyncness = if suspend { quote_spanned!(span=> async) } else { quote!() };
        // ((WPA-rest) an override's parameters it doesn't use: Kotlin says nothing of them)
        let unused = if hierarchy::is_override(&f.modifiers) && !f.params.is_empty() {
            let names = f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc));
            quote_spanned!(span=> let _ = (#(&#names,)*);)
        } else {
            quote!()
        };
        let owned = if ext_owned.get() {
            quote_spanned!(span=> let __kz___kz_ext = ::core::clone::Clone::clone(__kz_ext);)
        } else {
            quote!()
        };
        quote_spanned! {span=>
            #vis #asyncness fn #name #generics (#recv, #(#params),*) #ret {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #companion
                #(#converts)*
                #unused
                #owned
                #rt::named_args!(#kz_types { #body })
            }
        }
    }

    /// `let __kz_companion = CCompanion {};` where a companion's members are in scope.
    pub(super) fn companion_let(&self, cx: &MemberCx, span: Span) -> TokenStream {
        match &cx.companion {
            Some(c) => {
                let ci = proc_macro2::Ident::new(c, span);
                quote_spanned!(span=> #[allow(unused_variables)] let __kz_companion = #ci {};)
            }
            None => quote!(),
        }
    }

    /// What a member's body starts with: the companion's value, an inner class's outer objects, a local class's
    /// captures.
    pub(crate) fn member_lets(&self, cx: &MemberCx, span: Span) -> TokenStream {
        let mut out = self.companion_let(cx, span);
        for o in &cx.outers {
            let v = proc_macro2::Ident::new(&o.var, span);
            let from: TokenStream = respan(o.from.parse().expect("a path"), span);
            out.extend(quote_spanned!(span=> #[allow(unused_variables)] let #v = #from;));
        }
        out.extend(self.capture_lets(&cx.owner, &cx.outers, span));
        out
    }

    /// The outer objects an inner class's members see (none for another class).
    pub(crate) fn outers_of(&self, info: &UserClass) -> Vec<Outer> {
        let mut out = Vec::new();
        let mut cur = info.clone();
        let mut from = "self.__kz_outer()".to_string();
        while let Some(o) = cur.inner.clone() {
            let Some(oc) = self.user_class_rust(&o).cloned() else { break };
            let var = if out.is_empty() { "__kz_outer".to_string() } else { format!("__kz_outer{}", out.len() + 1) };
            let label = oc.kotlin.rsplit('.').next().unwrap_or(&oc.kotlin).to_string();
            let args: Vec<Ty> = oc.type_params.iter().map(|t| Ty::named(t)).collect();
            out.push(Outer {
                var: var.clone(),
                from: from.clone(),
                ty: oc.rust.clone(),
                value: Ty::Named(oc.rust.clone(), args),
                label,
            });
            from = format!("{var}.__kz_outer()");
            cur = oc;
        }
        out
    }
}
