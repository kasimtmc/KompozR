//! Plain classes: a reference to an object of cells, its accessors, secondary constructors and the API base
//! classes it derives from.

use super::super::{expr, hierarchy, stmt};
use super::*;

impl Gen<'_, '_> {
    /// A body property's accessors (a data class's, a plain class's, an object's): its getter and setter, Kotlin's
    /// accessors' bodies where written. `place` holds its backing field (`self` of a data class's value,
    /// `self.__kz_this` of a plain class's object: `place.x` a cell), `field` its value, a setter's assignment to it
    /// written back; none for a property without one (its accessors computing it from the others).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn accessors_with_field(
        &mut self,
        p: &Property,
        i: &proc_macro2::Ident,
        t: &TokenStream,
        ty: &Ty,
        vis: &TokenStream,
        cx: &MemberCx,
        place: Option<&TokenStream>,
    ) -> TokenStream {
        let span = self.span(p.loc);
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let field_ident = Ident { name: "field".into(), backticked: false, loc: p.loc };
        let getter = match (p.getter.as_ref().and_then(|g| g.body.as_ref()), place) {
            (Some(body), _) => {
                self.fun = FnState {
                    kompozable: false,
                    nullable_result: ty.is_nullable(),
                    shared_result: None,
                    result: Some(ty.clone()),
                };
                self.enter_member(cx, "", true);
                let field = match place {
                    Some(place) => {
                        self.declare_at(&field_ident, "field".into(), LocalKind::Val, ty.clone());
                        quote_spanned!(span=> #[allow(unused_variables)] let field: #t = #place.#i.get();)
                    }
                    None => quote!(),
                };
                let b = match body {
                    FunctionBody::Block(b) => self.fn_block(b, false),
                    FunctionBody::Expr(e) => {
                        self.value_want(e, expr::Want { some: ty.is_nullable(), result: true, ..Default::default() })
                    }
                };
                let lets = self.member_lets(cx, span);
                quote_spanned! {span=>
                    #vis fn #i(&self) -> #t {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        #lets
                        #field
                        #rt::named_args!(#kz_types { #b })
                    }
                }
            }
            (None, Some(place)) => quote_spanned!(span=> #vis fn #i(&self) -> #t { #place.#i.get() }),
            (None, None) => {
                self.error(p.loc, "a property without a value needs a getter");
                return quote!();
            }
        };
        if !p.is_var() {
            return getter;
        }
        let set = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = span);
        let setter_vis = match p.setter.as_ref() {
            Some(s) if s.modifiers.visibility() != Visibility::Public => self.member_vis(&s.modifiers, s.loc),
            _ => vis.clone(),
        };
        let setter = match (p.setter.as_ref().and_then(|s| s.body.as_ref().map(|b| (s, b))), place) {
            (Some((s, body)), _) => {
                let pname = s.param.as_ref().map(|p| p.name.clone()).unwrap_or(Ident {
                    name: "value".into(),
                    backticked: false,
                    loc: p.loc,
                });
                self.fun = FnState::default();
                self.enter_member(cx, "", true);
                if place.is_some() {
                    self.declare_at(&field_ident, "field".into(), LocalKind::Var, ty.clone());
                }
                let pr = snake(&pname.name);
                self.declare_at(&pname, pr.clone(), LocalKind::Param, ty.clone());
                let b = match body {
                    FunctionBody::Block(b) => self.fn_block(b, true),
                    FunctionBody::Expr(e) => {
                        let s = self.stmt_expr(e);
                        quote!(#s;)
                    }
                };
                let lets = self.member_lets(cx, span);
                let pi = ident(&pr, span);
                let (read, write) = match place {
                    Some(place) => (
                        quote_spanned!(span=> #[allow(unused_mut, unused_assignments)] let mut field: #t = #place.#i.get();),
                        quote_spanned!(span=> #place.#i.set(field)),
                    ),
                    None => (quote!(), quote!()),
                };
                quote_spanned! {span=>
                    #setter_vis fn #set(&self, #pi: #t) {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        #lets
                        #read
                        #rt::named_args!(#kz_types { #b });
                        #write
                    }
                }
            }
            (None, Some(place)) => {
                quote_spanned!(span=> #setter_vis fn #set(&self, value: #t) { #place.#i.set(value) })
            }
            (None, None) => {
                self.error(p.loc, "a `var` without a value needs a setter");
                return quote!();
            }
        };
        quote!(#getter #setter)
    }

    /// A secondary constructor: `C::__kz_ctorN(…)`, the primary constructor (`: this(…)`) then its body run on the
    /// object.
    pub(super) fn secondary_ctor(
        &mut self,
        s: &SecondaryConstructor,
        cx: &MemberCx,
        class: &str,
        d: &ClassDecl,
    ) -> TokenStream {
        // ((stage 17 K7) its body gives the properties declared without a value theirs, as `init` blocks do)
        let outer = std::mem::replace(&mut self.control.initializing, true);
        let out = self.secondary_ctor_body(s, cx, class, d);
        self.control.initializing = outer;
        out
    }

    pub(super) fn secondary_ctor_body(
        &mut self,
        s: &SecondaryConstructor,
        cx: &MemberCx,
        class: &str,
        d: &ClassDecl,
    ) -> TokenStream {
        let span = self.span(s.loc);
        let n = match self.classes.decls.iter().find(|d| d.info.rust == cx.owner).map(|d| &d.ast) {
            Some(ClassAst::Class(k)) => {
                k.body.members.iter().position(|m| matches!(m, Member::Constructor(x) if x.loc == s.loc)).unwrap_or(0)
            }
            _ => 0,
        };
        // ((stage 16) of a class without a primary constructor: its superclass's constructor (`: super(…)`, else
        // `super()`) on the object made empty, then the class's initializers, then its body — Kotlin's order)
        let decl = Some(d.clone());
        let no_primary =
            matches!(decl.as_ref().map(|d| &d.ast), Some(ClassAst::Class(k)) if k.primary_constructor.is_none());
        let to_super = s.delegation.as_ref().is_some_and(|d| d.to_super);
        if to_super && !no_primary {
            self.error(
                s.loc,
                "a class with a primary constructor is made by it: delegate to `this(…)` (Kotlin's rule)",
            );
            return quote!();
        }
        let super_path = no_primary && s.delegation.as_ref().is_none_or(|d| d.to_super);
        let owner = proc_macro2::Ident::new(&cx.owner, span);
        let ctor = format_ident!("__kz_ctor{n}", span = span);
        let body_fn = format_ident!("__kz_ctor_body{n}", span = span);
        // (the delegation's arguments: the parameters in scope, no object yet)
        self.fun = FnState::default();
        self.enter_member(cx, class, false);
        let mut params = Vec::new();
        let mut converts = Vec::new();
        let mut names = Vec::new();
        for p in &s.params {
            let (tokens, convert) = self.param(p, false, false);
            params.push(tokens);
            converts.extend(convert);
            names.push(self.name_ident(&snake(&p.name.name), p.name.loc));
        }
        let primary = Expr {
            kind: ExprKind::Call {
                callee: Box::new(Expr {
                    kind: ExprKind::Name(Ident { name: class.to_string(), backticked: false, loc: s.loc }),
                    loc: s.loc,
                }),
                type_args: Vec::new(),
                args: s.delegation.as_ref().map(|d| d.args.clone()).unwrap_or_default(),
                trailing_lambda: None,
            },
            loc: s.loc,
        };
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let mut super_fn = quote!();
        let made = if super_path {
            // (the superclass's part made by a hidden method of the object, its parameters in scope)
            let super_name = format_ident!("__kz_super{n}", span = span);
            let value_params: Vec<TokenStream> = s
                .params
                .iter()
                .map(|p| {
                    let i = ident(&snake(&p.name.name), span);
                    let t = p.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
                    quote_spanned!(span=> #i: #t)
                })
                .collect();
            self.enter_member(cx, class, true);
            for p in &s.params {
                let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
            }
            self.classes.super_args = Some(s.delegation.as_ref().map(|d| d.args.clone()).unwrap_or_default());
            let init = match &decl {
                Some(d) => self.super_init(d, quote_spanned!(span=> self), hierarchy::Place::Plain, span),
                None => quote!(),
            };
            self.classes.super_args = None;
            let lets = self.member_lets(cx, span);
            super_fn = quote_spanned! {span=>
                #[doc(hidden)]
                #[allow(unused_variables)]
                fn #super_name(&self, #(#value_params),*) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #rt::named_args!(#kz_types { #init })
                }
            };
            quote_spanned! {span=>
                #owner::__kz_new_with(|__kz_o: &#owner| __kz_o.#super_name(#(::core::clone::Clone::clone(&#names)),*))
            }
        } else {
            self.value(&primary)
        };
        let body = match &s.body {
            Some(b) => {
                let value_params: Vec<TokenStream> = s
                    .params
                    .iter()
                    .map(|p| {
                        let i = ident(&snake(&p.name.name), span);
                        let t = p.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
                        quote_spanned!(span=> #i: #t)
                    })
                    .collect();
                self.enter_member(cx, class, true);
                for p in &s.params {
                    let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                    self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
                }
                let b = self.fn_block(b, true);
                let companion = self.companion_let(cx, span);
                quote_spanned! {span=>
                    #[doc(hidden)]
                    fn #body_fn(&self, #(#value_params),*) {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        #companion
                        #rt::named_args!(#kz_types { #b })
                    }
                }
            }
            None => quote!(),
        };
        let call_body =
            if s.body.is_some() { quote_spanned!(span=> __kz_this.#body_fn(#(#names),*);) } else { quote!() };
        let vis = self.member_vis(&s.modifiers, s.loc);
        quote_spanned! {span=>
            #[doc(hidden)]
            #vis fn #ctor(#(#params),*) -> #owner {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #(#converts)*
                let __kz_this: #owner = #rt::named_args!(#kz_types #made);
                #call_body
                __kz_this
            }
            #super_fn
            #body
        }
    }

    /// A plain class: a reference to an object of cells (see the module's doc); an inner one's object holds its
    /// outer one, a subclass's its base class's part.
    pub(crate) fn plain_class_decl(&mut self, d: &ClassDecl) -> TokenStream {
        use hierarchy::Place;
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let c = &**c;
        let info = &d.info;
        let span = self.span(c.loc);
        if !self.check_class(d, c) {
            return quote!();
        }
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let name = proc_macro2::Ident::new(&info.rust, self.span(c.name.loc));
        let fields_ty = format_ident!("__Kz{}", info.rust, span = span);
        let allow = class_allow(span);
        let route_attrs = self.plain_route_attrs(c, span);
        let (g_decl, g_use, g_struct) = self.class_generics(d, span);
        let cx = MemberCx {
            owner: info.rust.clone(),
            shape: Shape::Plain,
            companion: info.companion.clone(),
            outers: self.outers_of(info),
        };
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        self.fun = FnState::default();
        self.enter_member(&cx, &c.name.name, false);
        let mut ctor_params = Vec::new();
        let mut converts = Vec::new();
        let mut names = Vec::new();
        let mut value_params = Vec::new();
        for cp in &params {
            let (ts, convert) = self.param(&cp.param, false, false);
            ctor_params.push(ts);
            converts.extend(convert);
            converts.extend(self.closure_convert(&cp.param));
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            value_params.push(quote_spanned!(span=> #i: #t));
            names.push(i);
        }
        let mut fields = Vec::new();
        let mut empty = Vec::new();
        let mut getters = Vec::new();
        let mut init = Vec::new();
        // (an inner class's outer object: given to its constructor, held first)
        let outer = match &info.inner {
            Some(o) => {
                let oc = self.user_class_rust(o).cloned();
                let ot = proc_macro2::Ident::new(o, span);
                let og = oc.map(|oc| hierarchy::generic_use_names(&oc.type_params, span)).unwrap_or_default();
                fields.push(quote_spanned!(span=> #[doc(hidden)] pub __kz_outer: #ot #og));
                empty.push(quote_spanned!(span=> __kz_outer));
                getters.push(quote_spanned! {span=>
                    #[doc(hidden)]
                    pub fn __kz_outer(&self) -> #ot #og { ::core::clone::Clone::clone(&self.__kz_this.__kz_outer) }
                });
                Some(quote_spanned!(span=> __kz_outer: #ot #og))
            }
            None => None,
        };
        // (a subclass's base class's part)
        if let Some((f, e)) = self.super_field(d, Place::Plain, span) {
            fields.push(f);
            empty.push(e);
        }
        for (f, e) in self.delegate_fields(d, span) {
            fields.push(f);
            empty.push(e);
        }
        // ((stage 16 K3) a local class's captures, given where it is constructed)
        if let Some((f, e)) = self.env_field(&info.rust, false, span) {
            fields.push(f);
            empty.push(e);
        }
        // ((stage 16 K4) a class of `out`/`in` parameters: its identity, kept by an adapter of its variance)
        let adaptable = self.plain_adaptable(&info.rust);
        // ((stage 16 K5) an API interface Rust wants thread-safe among its supertypes (`Shape: Send + Sync`): its object
        // bound to the thread that made it, `kt::KtThreadBound` — see there why that and not thread-safe cells)
        let thread_bound = self.ancestors(d).iter().any(|a| match &a.kind {
            hierarchy::SuperKind::Api(t) => crate::index::thread_safe(t),
            hierarchy::SuperKind::Base(b) => crate::index::thread_safe(b.rust),
            _ => false,
        });
        if adaptable {
            fields.push(quote_spanned!(span=> #[doc(hidden)] pub __kz_id: ::core::cell::Cell<*const ()>));
            empty.push(quote_spanned!(span=> __kz_id: ::core::cell::Cell::new(::core::ptr::null())));
        }
        for cp in params.iter().filter(|cp| cp.property.is_some()) {
            let pspan = self.span(cp.param.loc);
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            let fvis = self.member_vis(&cp.param.modifiers, cp.param.loc);
            let var = cp.property == Some(Mutability::Var);
            fields.push(self.cell_field(&i, &t, var, pspan));
            empty.push(self.cell_empty(&i, var, pspan));
            getters.push(self.cell_accessors(&i, &t, var, &fvis, quote_spanned!(pspan=> self.__kz_this), pspan));
            // (a value the body's initializers read too: a clone of it held)
            let copied = cp.param.ty.as_ref().is_some_and(|t| self.copied(&self.ty_of(t)));
            let v = if copied {
                quote_spanned!(pspan=> #i)
            } else {
                quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i))
            };
            init.push(if var {
                quote_spanned!(pspan=> self.__kz_this.#i.set(#v);)
            } else {
                quote_spanned!(pspan=> self.__kz_this.#i.init(#v);)
            });
        }
        // The body in order: the base class's constructor, initializers and init blocks in `__kz_init`, the object
        // `self`.
        self.enter_member(&cx, &c.name.name, true);
        for cp in &params {
            let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            // ((stage 14 FINAL-T) a function's: the shared closure `__kz_init` is given, `value_params`)
            let ty = match ty {
                Ty::Fun(mut f) => {
                    f.shared = true;
                    Ty::Fun(f)
                }
                t => t,
            };
            self.declare_at(&cp.param.name, snake(&cp.param.name.name), LocalKind::Param, ty);
        }
        // ((stage 16) without a primary constructor, made by secondary ones: the superclass's part theirs)
        let by_secondaries =
            c.primary_constructor.is_none() && c.body.members.iter().any(|m| matches!(m, Member::Constructor(_)));
        let super_init =
            if by_secondaries { quote!() } else { self.super_init(d, quote_spanned!(span=> self), Place::Plain, span) };
        // ((stage 14 WPB) an exception class: the message and cause its base is given, first)
        let overrides_to_string =
            c.body.members.iter().any(
                |m| matches!(m, Member::Decl(Decl::Function(f)) if f.name.name == "toString" && f.params.is_empty()),
            );
        let exception = match self.exception_class_parts(c, &info.rust, overrides_to_string, span) {
            Some(x) => Some(x),
            // ((WPA-rest) one deriving from the user's open exception class: its base part has them)
            None => self.exception_chain_parts(d, &info.rust, overrides_to_string, span),
        };
        if let Some(x) = &exception
            && !x.field.is_empty()
        {
            fields.push(x.field.clone());
            empty.push(x.empty.clone());
            init.insert(0, x.init.clone());
            getters.push(x.members.clone());
        }
        let mut methods = Vec::new();
        let mut own_to_string = false;
        let members = c.body.members.clone();
        let mut body_init = Vec::new();
        for m in &members {
            match m {
                Member::Init(b) => {
                    // ((stage 14 WPB) the object being made: a kept lambda holds it weakly, `capture`)
                    self.control.in_init = true;
                    self.control.initializing = true;
                    let s = self.braced(b, stmt::Tail::Unit);
                    self.control.initializing = false;
                    self.control.in_init = false;
                    body_init.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) => {
                    self.control.in_init = true;
                    self.control.initializing = true;
                    let made = self.cell_property(p, &cx, quote_spanned!(span=> self.__kz_this));
                    self.control.initializing = false;
                    self.control.in_init = false;
                    if let Some((f, e, g, i)) = made {
                        fields.push(f);
                        empty.push(e);
                        getters.push(g);
                        body_init.extend(i);
                    }
                }
                // ((stage 18) an override given its base's struct, of a class's too: the trait's method's)
                Member::Decl(Decl::Function(f)) if self.handler_override(&d.info.rust, f) => {}
                Member::Decl(Decl::Function(f)) => {
                    own_to_string |= f.name.name == "toString" && f.params.is_empty();
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    methods.push(self.member_fn(f, &cx));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Constructor(s) => {
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    methods.push(self.secondary_ctor(s, &cx, &c.name.name, d));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
            }
        }
        methods.extend(self.inner_ctors(info));
        // ((stage 14 WPB) a property of no field of its own: none)
        fields.retain(|f| !f.is_empty());
        empty.retain(|f| !f.is_empty());
        // ((stage 14 FINAL-T) type parameters none of its fields holds — `class Strategy<T : Any> : SceneStrategy<T>`,
        // its `T` its interface's —: Rust's marker of them) ((stage 16 K5) by the fields as written, a property of no
        // type written its initializer's: `val tag = "h"` holds none)
        let unheld: Vec<proc_macro2::Ident> = c
            .type_params
            .iter()
            .map(|t| t.name.name.as_str())
            .filter(|n| !fields.iter().any(|f| names_ident(f, n)))
            .map(|n| proc_macro2::Ident::new(n, span))
            .collect();
        if !unheld.is_empty() {
            fields.push(quote_spanned!(span=> #[doc(hidden)] pub __kz_types: ::core::marker::PhantomData<fn() -> (#(#unheld,)*)>));
            empty.push(quote_spanned!(span=> __kz_types: ::core::marker::PhantomData));
        }
        let lets = self.member_lets(&cx, span);
        // (the object's state as it is held: its cells, made empty)
        let (handle, made_state) = if thread_bound {
            (
                quote_spanned!(span=> #kt::KtThreadBound<::std::rc::Rc<#fields_ty #g_use>>),
                quote_spanned!(span=> #kt::KtThreadBound::new(::std::rc::Rc::new(#fields_ty { #(#empty),* }))),
            )
        } else {
            (
                quote_spanned!(span=> ::std::rc::Rc<#fields_ty #g_use>),
                quote_spanned!(span=> ::std::rc::Rc::new(#fields_ty { #(#empty),* })),
            )
        };
        let companion_const = self.companion_const(info, span);
        let kt_name = &c.name.name;
        // ((stage 17 K9) one a base class's `toString()` override is inherited by (an exception class's too): that)
        let inherited_to_string =
            if overrides_to_string { None } else { self.inherited_any_member(d, "toString", 0, false, span) };
        let display = if let Some(h) = &inherited_to_string {
            quote_spanned!(span=> __kz_out.push_str(&#h(self));)
        } else if let Some(x) = &exception {
            x.display.clone()
        } else if own_to_string {
            quote_spanned!(span=> __kz_out.push_str(&self.to_string_kt());)
        } else {
            quote_spanned!(span=> __kz_out.push_str(&#kt::default_to_string(#kt_name, ::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())))
        };
        let new_params: Vec<TokenStream> = outer.iter().cloned().chain(value_params.iter().cloned()).collect();
        let impls = self.class_impls(d, Place::Plain, &g_decl, &g_use);
        // (a ViewModel's object made by its store's factory: Kotlin's constructor taking nothing)
        let default_new = if names.is_empty() && outer.is_none() && self.derives_from(d, "ViewModel") {
            quote_spanned! {span=>
                #[doc(hidden)]
                #vis fn __kz_new_default() -> #name #g_use { #name::__kz_new() }
            }
        } else {
            quote!()
        };
        let view_model = if self.derives_from(d, "ViewModel") {
            quote_spanned! {span=>
                #allow
                impl #g_decl ViewModelRef for #name #g_use {
                    type Model = #name #g_use;
                    fn from_rc(model: ::std::rc::Rc<#name #g_use>) -> #name #g_use {
                        ::core::clone::Clone::clone(&*model)
                    }
                }
            }
        } else {
            quote!()
        };
        // ((stage 16 K3) Kotlin's names of its class, said as an object is made)
        let named = self.class_named(d, span);
        // ((stage 16) a secondary constructor's object: made empty, its superclass's part made by `made`, then the
        // class's initializers)
        let new_with = if by_secondaries && outer.is_none() {
            quote_spanned! {span=>
                #[doc(hidden)]
                #vis fn __kz_new_with(made: impl ::core::ops::FnOnce(&#name #g_use)) -> #name #g_use {
                    #named
                    let __kz_this = #name { __kz_this: #made_state };
                    made(&__kz_this);
                    __kz_this.__kz_init();
                    __kz_this
                }
            }
        } else {
            quote!()
        };
        let ctor_fn = if outer.is_some() || by_secondaries {
            quote!()
        } else if let Some(v) = self.callbacks_class_value(&d.info.rust) {
            // ((stage 18) of a base of the second kind: the base's struct made of the object, `From`)
            let v = self.rust_of_ty(&v, span);
            quote_spanned! {span=>
                #allow
                #[#rt::named(type)]
                #vis fn #name #g_decl (#(#ctor_params),*) -> #v {
                    #(#converts)*
                    <#v as ::core::convert::From<#name #g_use>>::from(#name::__kz_new(#(#names),*))
                }
            }
        } else {
            quote_spanned! {span=>
                #allow
                #[#rt::named(type)]
                #vis fn #name #g_decl (#(#ctor_params),*) -> #name #g_use {
                    #(#converts)*
                    #name::__kz_new(#(#names),*)
                }
            }
        };
        let exception_impls = exception.map(|x| x.impls);
        // ((stage 14 WPB) `equals`/`hashCode` overridden: Kotlin's `==` and hash are theirs, else the identity's;
        // (stage 16 K4) an adaptable class's its object's, `__kz_id`)
        // ((stage 17 K9) or a base class's it inherits)
        let id = if adaptable {
            quote_spanned!(span=> self.__kz_id())
        } else {
            quote_spanned!(span=> ::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
        };
        let (eq_body, hash_body) = if adaptable {
            self.equality_bodies(
                d,
                &c.body.members,
                (
                    quote_spanned!(span=> self.__kz_id() == other.__kz_id()),
                    quote_spanned!(span=> ::core::ptr::hash(self.__kz_id(), state)),
                ),
                false,
                span,
            )
        } else {
            self.equality_bodies(
                d,
                &c.body.members,
                (
                    quote_spanned!(span=> ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)),
                    quote_spanned!(span=> ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)),
                ),
                false,
                span,
            )
        };
        // ((stage 17 K9) its `hashCode()`: the identity's its address's, as its `Hash` and default text are)
        let hash_code =
            self.hash_code_body(d, &c.body.members, quote_spanned!(span=> #kt::identity_hash_code(#id)), false, span);
        // ((stage 16 K4) `__kz_as`: the adapter of its variance, an object of its class viewing this one's state)
        let adapter_methods = if adaptable {
            let base: Vec<TokenStream> =
                empty.iter().filter(|e| !e.to_string().starts_with("__kz_id")).cloned().collect();
            self.plain_adapter_parts(d, &base, span).map(|(_, _, m)| m).unwrap_or_default()
        } else {
            quote!()
        };
        // ((stage 17 K9) Kotlin's `Any.toString()`: the class's name and its `hashCode()` in hex — its own, inherited
        // or the identity's)
        let display = if !own_to_string && inherited_to_string.is_none() && exception_impls.is_none() {
            quote_spanned!(span=> __kz_out.push_str(&#kt::default_to_string_of(#kt_name, #kt::KtHashCode::kt_hash_code(self))))
        } else {
            display
        };
        quote_spanned! {span=>
            #exception_impls

            #allow
            #[doc(hidden)]
            #vis struct #fields_ty #g_struct { #(#fields),* }

            #allow
            #[derive(::core::clone::Clone)]
            #route_attrs
            #vis struct #name #g_struct { #[doc(hidden)] pub __kz_this: #handle }

            #ctor_fn

            #allow
            impl #g_decl #name #g_use {
                #[doc(hidden)]
                #vis fn __kz_new(#(#new_params),*) -> #name #g_use {
                    #named
                    let __kz_this = #name { __kz_this: #made_state };
                    __kz_this.__kz_init(#(#names),*);
                    __kz_this
                }
                #new_with
                #default_new
                #[doc(hidden)]
                #[allow(unused_variables)]
                fn __kz_init(&self, #(#value_params),*) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #super_init
                    #(#init)*
                    #rt::named_args!(#kz_types { #(#body_init)* })
                }
                #(#getters)*
                #companion_const
                #adapter_methods
            }

            #allow
            #[#rt::named]
            impl #g_decl #name #g_use {
                #(#methods)*
            }

            #allow
            impl #g_decl ::core::cmp::PartialEq for #name #g_use {
                fn eq(&self, other: &Self) -> bool {
                    #eq_body
                }
            }
            #allow
            impl #g_decl ::core::cmp::Eq for #name #g_use {}
            #allow
            impl #g_decl ::core::hash::Hash for #name #g_use {
                fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
                    #hash_body
                }
            }
            #allow
            impl #g_decl #kt::KtHashCode for #name #g_use {
                fn kt_hash_code(&self) -> i32 {
                    #hash_code
                }
            }
            #allow
            impl #g_decl #kt::KtToString for #name #g_use {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #display
                }
            }
            #allow
            impl #g_decl ::core::fmt::Display for #name #g_use {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }
            #allow
            impl #g_decl ::core::fmt::Debug for #name #g_use {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }

            #impls
            #view_model
        }
    }

    /// Whether a class derives from a base class of the API (by its Kotlin name), directly or not.
    pub(crate) fn derives_from(&self, d: &ClassDecl, base: &str) -> bool {
        self.ancestors(d).iter().any(|a| matches!(&a.kind, hierarchy::SuperKind::Base(b) if b.kotlin == base))
    }

    pub(crate) fn cell_field(&self, i: &proc_macro2::Ident, t: &TokenStream, var: bool, span: Span) -> TokenStream {
        let kt = self.kt(span);
        if var { quote_spanned!(span=> #i: #kt::KtVar<#t>) } else { quote_spanned!(span=> #i: #kt::KtVal<#t>) }
    }

    pub(crate) fn cell_empty(&self, i: &proc_macro2::Ident, var: bool, span: Span) -> TokenStream {
        let kt = self.kt(span);
        if var { quote_spanned!(span=> #i: #kt::KtVar::new()) } else { quote_spanned!(span=> #i: #kt::KtVal::new()) }
    }

    /// A cell property's getter (and setter): `x()` reading `place.x`.
    pub(super) fn cell_accessors(
        &self,
        i: &proc_macro2::Ident,
        t: &TokenStream,
        var: bool,
        vis: &TokenStream,
        place: TokenStream,
        span: Span,
    ) -> TokenStream {
        let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = span);
        let get = quote_spanned!(span=> #vis fn #i(&self) -> #t { #place.#i.get() });
        if var { quote_spanned!(span=> #get #vis fn #setter(&self, value: #t) { #place.#i.set(value) }) } else { get }
    }

    /// A body property of a class or object held in a cell: its field, its empty cell, its accessors, and its
    /// initialization (in `__kz_init`); a getter-only one a method.
    pub(crate) fn cell_property(
        &mut self,
        p: &Property,
        cx: &MemberCx,
        place: TokenStream,
    ) -> Option<(TokenStream, TokenStream, TokenStream, Option<TokenStream>)> {
        let Binding::Name(n) = &p.binding else {
            self.destructuring_member(p.loc);
            return None;
        };
        let pspan = self.span(p.loc);
        if p.getter.is_some() && matches!(p.init, PropertyInit::None) && p.setter.is_none() {
            let m = self.getter_member(p, cx);
            return Some((quote!(), quote!(), m, None));
        }
        // ((stage 14 WPB) by a delegate, with accessors, `lateinit`: `property`)
        if p.is_delegated() || p.getter.is_some() || p.setter.is_some() || p.modifiers.has(ModifierKind::Lateinit) {
            return self.member_special_property(p, cx, place);
        }
        // ((stage 17 K7) one its class's initializers give its value: an empty cell they set — a `val`'s through a
        // hidden setter that initializes it, once)
        if let PropertyInit::None = &p.init
            && self.classes.deferred.contains(&(cx.owner.clone(), n.name.clone()))
            && let Some(ty) = &p.ty
        {
            let t = self.rust_type(ty, TypePos::Value);
            let i = self.name_ident(&snake(&n.name), n.loc);
            let fvis = self.member_vis(&p.modifiers, p.loc);
            let field = self.cell_field(&i, &t, p.is_var(), pspan);
            let empty = self.cell_empty(&i, p.is_var(), pspan);
            let mut acc = self.cell_accessors(&i, &t, p.is_var(), &fvis, place.clone(), pspan);
            if !p.is_var() {
                let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                acc.extend(quote_spanned!(pspan=>
                    #[doc(hidden)]
                    fn #setter(&self, value: #t) { #place.#i.init(value) }
                ));
            }
            return Some((field, empty, acc, None));
        }
        let PropertyInit::Value(init) = &p.init else {
            self.error(n.loc, format!("`{}` needs a value", n.name));
            return None;
        };
        let ty = match &p.ty {
            Some(t) => self.ty_of(t),
            None => self.peek_ty(init),
        };
        let t = match &p.ty {
            Some(t) => self.rust_type(t, TypePos::Value),
            None if !ty.is_vague() => self.rust_of_ty(&ty, pspan),
            None => {
                self.error(n.loc, format!("write `{}`'s type: KompozR can't tell its value's type", n.name));
                return None;
            }
        };
        let i = self.name_ident(&snake(&n.name), n.loc);
        let var = p.is_var();
        let v = if let Some(v) = self.lambda_property_value(p, init) {
            v
        } else if ty.is_nullable() {
            self.expecting(init, &ty, |g| g.value_want(init, expr::Want { some: true, ..Default::default() }))
        } else {
            self.expecting(init, &ty, |g| g.value(init))
        };
        // ((stage 14 LISTS) a mutable collection held by a read-only type's property, a list by a view's)
        // ((stage 17 K7) and a class's value by its interface's — `val m: Mapper = run { object : Mapper { … } }`, the
        // object a local class —, as an assignment's)
        let from = self.peek_ty(init);
        let v = if p.ty.is_some() && !ty.is_nullable() {
            self.coerce(v, &from, &ty, pspan)
        } else {
            match self.collection_coerce(v, &from, &ty, pspan) {
                Ok(v) | Err(v) => v,
            }
        };
        let fvis = self.member_vis(&p.modifiers, p.loc);
        let field = self.cell_field(&i, &t, var, pspan);
        let empty = self.cell_empty(&i, var, pspan);
        let acc = self.cell_accessors(&i, &t, var, &fvis, place.clone(), pspan);
        let set =
            if var { quote_spanned!(pspan=> #place.#i.set(#v);) } else { quote_spanned!(pspan=> #place.#i.init(#v);) };
        Some((field, empty, acc, Some(set)))
    }
}
