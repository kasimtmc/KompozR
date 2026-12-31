//! Data classes: their struct, constructor, accessors, `copy`, `componentN`, `==` and `toString()`.

use super::super::{expr, hierarchy, stmt};
use super::*;

impl Gen<'_, '_> {
    /// A data class (see the module's doc): its body's stored and delegated properties made with the value, its
    /// base class's part shared by its copies; `==` and `toString()` of its constructor's properties only.
    pub(super) fn data_class(&mut self, d: &ClassDecl) -> TokenStream {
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
        let allow = class_allow(span);
        let mut route = self.route_derive(&c.annotations, span);
        // ((stage 14 WPD) a property of its own serializer, `@Serializable(with = ProductSerializer::class) val
        // product: Product`, or of a type a route's argument can't be (a class of the crate's, `val name: Name` — a
        // navigation key's: a deep link's arguments —, (stage 20) an enum class, a map, a set, a `var`): saved, no typed
        // route of it — a route's arguments are numbers, `Boolean`, `Char`, `String`, `UUID`, lists of them, nullable ones)
        let mut typed_route = !route.is_empty();
        // ((stage 20) or of a base class: its part isn't a route's argument either)
        let has_base = self.superclass(d).is_some();
        if typed_route
            && (has_base
                || c.primary_constructor.iter().flat_map(|p| &p.params).any(|p| {
                    custom_serializer(&p.param)
                        || p.property == Some(Mutability::Var)
                        || !p.param.ty.as_ref().is_some_and(|t| self.route_argument_type(t))
                }))
        {
            route = quote_spanned!(span=> #[derive(#rt::Saveable)]);
            typed_route = false;
        }
        let (g_decl, g_use, g_struct) = self.class_generics(d, span);
        let cx = MemberCx {
            owner: info.rust.clone(),
            shape: Shape::Data,
            companion: info.companion.clone(),
            outers: self.outers_of(info),
        };
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        // The constructor's parameters (a plain function's: `impl Into<String>`, defaults).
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
        // Fields: the constructor's properties, then the body's stored properties.
        let mut fields = Vec::new();
        let mut field_values = Vec::new();
        let mut getters = Vec::new();
        let mut to_string = Vec::new();
        let mut components = Vec::new();
        let mut copy_params = Vec::new();
        let mut route_attrs = Vec::new();
        let mut compared = Vec::new();
        let mut kinds = Vec::new();
        // (a base class's constructor reads the parameters after the value is made: the fields clones of them)
        let has_super = self.superclass(d).is_some();
        for (k, cp) in params.iter().enumerate() {
            let Some(m) = cp.property else {
                continue;
            };
            let pspan = self.span(cp.param.loc);
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            // (a `Copy` value read as it is: a clone of it is clippy's `clone_on_copy`)
            let read = if cp.param.ty.as_ref().is_some_and(|t| self.copied(&self.ty_of(t))) {
                quote_spanned!(pspan=> self.#i)
            } else {
                quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#i))
            };
            let fvis = self.member_vis(&cp.param.modifiers, cp.param.loc);
            let route_default = match (&cp.param.default, route.is_empty()) {
                (Some(d), false) => {
                    let saved = std::mem::take(&mut self.scopes);
                    self.scopes = vec![HashMap::new()];
                    // ((stage 14 WPD) a nullable property's: an `Option` — `val userId: String? = "no value given"`)
                    let nullable = cp.param.ty.as_ref().is_some_and(|t| t.nullable);
                    let v = self.value_want(d, expr::Want { some: nullable, ..Default::default() });
                    self.scopes = saved;
                    // ((stage 20) a `var`'s field is its cell)
                    let v = if cp.property == Some(Mutability::Var) {
                        quote_spanned!(pspan=> #kt::KtShared::new(#v))
                    } else {
                        v
                    };
                    // (kotlinx's too: a key the JSON lacks keeps the value, `processParams<T>`'s; (stage 20) a
                    // `@Transient` one isn't saved, as kotlinx doesn't write it)
                    let routed = if typed_route { quote_spanned!(pspan=> #[route(default = #v)]) } else { quote!() };
                    if cp.param.annotations.iter().any(|a| a.name.last().name == "Transient") {
                        quote_spanned!(pspan=> #routed #[saveable(skip, default = #v)])
                    } else {
                        quote_spanned!(pspan=> #routed #[saveable(default = #v)])
                    }
                }
                _ => quote!(),
            };
            // (saved under its Kotlin name, as kotlinx writes it: `userId`)
            let kotlin_name = &cp.param.name.name;
            let route_default = if !route.is_empty() && snake(kotlin_name) != *kotlin_name {
                quote_spanned!(pspan=> #route_default #[saveable(name = #kotlin_name)])
            } else {
                route_default
            };
            route_attrs.push(route_default.clone());
            compared.push(i.clone());
            let kind = cp.param.ty.as_ref().map_or(FieldKind::Compared, |t| {
                self.data_field_kind(&self.ty_of(t), &info.type_params, &mut vec![info.rust.clone()])
            });
            kinds.push(kind);
            // ((stage 20) a `Copy` value given as it is: a clone of it is clippy's `clone_on_copy`)
            let copied = cp.param.ty.as_ref().is_some_and(|t| self.copied(&self.ty_of(t)));
            let given = if has_super && !copied {
                quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i))
            } else {
                quote!(#i)
            };
            if m == Mutability::Var {
                fields.push(quote_spanned!(pspan=> #route_default #fvis #i: #kt::KtShared<#t>));
                field_values.push(quote_spanned!(pspan=> #i: #kt::KtShared::new(#given)));
                let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                getters.push(quote_spanned! {pspan=>
                    #fvis fn #i(&self) -> #t { self.#i.get() }
                    #fvis fn #setter(&self, value: #t) { self.#i.set(value) }
                });
                copy_params.push(quote_spanned!(pspan=> #[default(self.#i.get())] #i: #t));
            } else {
                fields.push(quote_spanned!(pspan=> #route_default #fvis #i: #t));
                field_values.push(if has_super {
                    quote_spanned!(pspan=> #i: #given)
                } else {
                    quote_spanned!(pspan=> #i)
                });
                getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { #read }));
                copy_params.push(quote_spanned!(pspan=> #[default(#read)] #i: #t));
            }
            let label = format!("{}{}=", if to_string.is_empty() { "" } else { ", " }, cp.param.name.name);
            to_string.push(
                quote_spanned!(pspan=> __kz_out.push_str(#label); (&#kt::KtProbe(&self.#i)).kt_write_probe(__kz_out);),
            );
            let comp = format_ident!("component{}", k + 1, span = pspan);
            components.push(quote_spanned!(pspan=> #fvis fn #comp(&self) -> #t { self.#i() }));
        }
        // (its base class's part: shared by the copies, made anew by `copy()`)
        let mut own_fields = false;
        if let Some((f, e)) = self.super_parts(d, Place::Data, span) {
            // ((stage 20) not saved: made empty where the value is restored)
            let skip = if route.is_empty() { quote!() } else { quote_spanned!(span=> #[saveable(skip, default = #e)]) };
            fields.push(quote_spanned!(span=> #skip #f));
            field_values.push(quote_spanned!(span=> __kz_super: #e));
            own_fields = true;
        }
        for (f, e) in self.delegate_fields(d, span) {
            fields.push(f);
            field_values.push(e);
            own_fields = true;
        }
        // ((stage 16 K3) a local class's captures, not part of its value)
        let env_field = self.env_field(&info.rust, true, span);
        if let Some((f, e)) = &env_field {
            fields.push(f.clone());
            field_values.push(e.clone());
        }
        // The body: stored properties computed as the value is made (the constructor's parameters in scope), init
        // blocks run then, member functions.
        self.enter_member(&cx, &c.name.name, false);
        for cp in &params {
            let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            self.declare_at(&cp.param.name, snake(&cp.param.name.name), LocalKind::Param, ty);
        }
        let super_init = self.super_init(d, quote_spanned!(span=> &__kz_v), Place::Data, span);
        // (with a base class, Kotlin's order: the value made first — its body's properties empty cells —, the base's
        // initializer run on it, then the body's initializers and init blocks in order)
        let after_super = !super_init.is_empty();
        // (then the value its initializers see: the base's members theirs, as `this`'s)
        if after_super {
            let params: Vec<Ty> =
                index::generics(&info.rust).unwrap_or_default().iter().map(|p| Ty::named(p)).collect();
            self.receivers.push(ImplicitReceiver {
                rust: "__kz_v".into(),
                ty: info.rust.clone(),
                value: Ty::Named(info.rust.clone(), params),
                labels: vec![c.name.name.clone()],
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
        }
        let mut made = Vec::new();
        let mut methods = Vec::new();
        let mut own_to_string = false;
        for m in &c.body.members {
            match m {
                Member::Init(b) => {
                    // ((stage 17 K8) its initializers: where a `val` declared without a value is given it)
                    let outer = std::mem::replace(&mut self.control.initializing, true);
                    let s = self.braced(b, stmt::Tail::Unit);
                    self.control.initializing = outer;
                    made.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) => {
                    let Binding::Name(n) = &p.binding else {
                        self.destructuring_member(p.loc);
                        continue;
                    };
                    if p.getter.is_some() && matches!(p.init, PropertyInit::None) {
                        methods.push(self.getter_member(p, &cx));
                        continue;
                    }
                    let celled = after_super || p.is_var() || p.getter.is_some() || p.setter.is_some();
                    let kt_path = kt.clone();
                    let pspan = self.span(p.loc);
                    let i = self.name_ident(&snake(&n.name), n.loc);
                    let fvis = self.member_vis(&p.modifiers, p.loc);
                    // ((stage 17 K8) with a base class, the value made first: an empty cell of it, which the
                    // initializers set through `__kz_v` — a `val`'s by a hidden setter initializing it, once)
                    if after_super
                        && Self::deferred_property(p)
                        && let Some(pt) = &p.ty
                    {
                        let t = self.rust_type(pt, TypePos::Value);
                        let cell = if p.is_var() {
                            quote_spanned!(pspan=> #kt::KtVar)
                        } else {
                            quote_spanned!(pspan=> #kt::KtVal)
                        };
                        fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#cell<#t>>));
                        field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(#cell::new())));
                        own_fields = true;
                        let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                        getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { self.#i.get() }));
                        getters.push(if p.is_var() {
                            quote_spanned!(pspan=> #fvis fn #setter(&self, value: #t) { self.#i.set(value) })
                        } else {
                            quote_spanned!(pspan=> #[doc(hidden)] fn #setter(&self, value: #t) { self.#i.init(value) })
                        });
                        continue;
                    }
                    // ((stage 17 K7) one declared without a value, which the `init` blocks give it: a local of the
                    // constructor they assign (rustc checks it is given before it is read, as Kotlin does), then the
                    // value's field — a `var`'s a cell, as any `var`'s)
                    if !after_super
                        && Self::deferred_property(p)
                        && let Some(pt) = &p.ty
                    {
                        let ty = self.ty_of(pt);
                        let t = self.rust_type(pt, TypePos::Value);
                        if p.is_var() {
                            made.push(quote_spanned!(pspan=> let mut #i: #t;));
                            self.declare_at(n, snake(&n.name), LocalKind::Var, ty.clone());
                            let v = if self.copied(&ty) {
                                quote_spanned!(pspan=> #i)
                            } else {
                                quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i))
                            };
                            field_values.push(quote_spanned!(pspan=> #i: {
                                let c = #kt::KtVar::new();
                                c.set(#v);
                                ::std::rc::Rc::new(c)
                            }));
                            fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#kt::KtVar<#t>>));
                            own_fields = true;
                            let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                            getters.push(self.accessors_with_field(p, &i, &t, &ty, &fvis, &cx, Some(&quote!(self))));
                            (self.scopes, self.receivers) = saved;
                        } else {
                            made.push(quote_spanned!(pspan=> let #i: #t;));
                            self.declare_at(n, snake(&n.name), LocalKind::Val, ty.clone());
                            if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(&n.name)) {
                                l.deferred = true;
                            }
                            fields.push(quote_spanned!(pspan=> #fvis #i: #t));
                            field_values.push(quote_spanned!(pspan=> #i));
                            own_fields = true;
                            let read = if self.copied(&ty) {
                                quote_spanned!(pspan=> self.#i)
                            } else {
                                quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#i))
                            };
                            getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { #read }));
                        }
                        continue;
                    }
                    if celled && !p.is_delegated() {
                        // (a `var`, one with accessors, or one made after the base's initializer: a cell of the value,
                        // shared by its copies, `copy()` making it anew)
                        let PropertyInit::Value(init) = &p.init else {
                            self.error(n.loc, format!("`{}` needs a value", n.name));
                            continue;
                        };
                        let ty = match &p.ty {
                            Some(t) => self.ty_of(t),
                            None => self.peek_ty(init),
                        };
                        let t = match &p.ty {
                            Some(t) => self.rust_type(t, TypePos::Value),
                            None if !ty.is_vague() => self.rust_of_ty(&ty, pspan),
                            None => {
                                self.error(
                                    n.loc,
                                    format!("write `{}`'s type: KompozR can't tell its value's type", n.name),
                                );
                                continue;
                            }
                        };
                        let cell = if p.is_var() {
                            quote_spanned!(pspan=> #kt::KtVar)
                        } else {
                            quote_spanned!(pspan=> #kt::KtVal)
                        };
                        let put = if p.is_var() { quote_spanned!(pspan=> set) } else { quote_spanned!(pspan=> init) };
                        let v = self.expecting(init, &ty, |g| g.value(init));
                        let held = if self.copied(&ty) {
                            quote_spanned!(pspan=> #i)
                        } else {
                            quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i))
                        };
                        if after_super {
                            made.push(quote_spanned!(pspan=> let #i: #t = #v; __kz_v.#i.#put(#held);));
                            field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(#cell::new())));
                        } else {
                            made.push(quote_spanned!(pspan=> let #i: #t = #v;));
                            field_values.push(quote_spanned!(pspan=> #i: {
                                let c = #cell::new();
                                c.#put(#held);
                                ::std::rc::Rc::new(c)
                            }));
                        }
                        self.declare_at(n, snake(&n.name), LocalKind::Val, ty.clone());
                        fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#cell<#t>>));
                        own_fields = true;
                        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                        getters.push(self.accessors_with_field(p, &i, &t, &ty, &fvis, &cx, Some(&quote!(self))));
                        (self.scopes, self.receivers) = saved;
                        continue;
                    }
                    // ((stage 14 FINAL-T) a `val` whose initializer reads the object, `super.metadata + more` (Kotlin's
                    // `this` while it is made, the properties above it set): its value made of the object, once, when
                    // first read — the object's whole value then, what the properties above give it alike)
                    if let PropertyInit::Value(init) = &p.init
                        && !p.is_var()
                        && !after_super
                        && reads_object(init)
                    {
                        let Some(pt) = &p.ty else {
                            self.error(n.loc, format!("write `{}`'s type (its value reads the object)", n.name));
                            continue;
                        };
                        let t = self.rust_type(pt, TypePos::Value);
                        let made_name = format!("__kz_make_{}", snake(&n.name));
                        let f = Function {
                            annotations: Vec::new(),
                            modifiers: Modifiers { list: vec![Modifier { kind: ModifierKind::Private, loc: p.loc }] },
                            type_params: Vec::new(),
                            receiver: None,
                            name: Ident { name: made_name.clone(), backticked: false, loc: n.loc },
                            params: Vec::new(),
                            result: Some(pt.clone()),
                            constraints: Vec::new(),
                            body: Some(FunctionBody::Expr(init.clone())),
                            loc: p.loc,
                        };
                        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                        methods.push(self.member_fn(&f, &cx));
                        (self.scopes, self.receivers) = saved;
                        let make = proc_macro2::Ident::new(&made_name, pspan);
                        fields.push(
                            quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<::std::cell::OnceCell<#t>>),
                        );
                        field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(::std::cell::OnceCell::new())));
                        getters.push(quote_spanned!(pspan=>
                            #fvis fn #i(&self) -> #t {
                                ::core::clone::Clone::clone(self.#i.get_or_init(|| self.#make()))
                            }
                        ));
                        own_fields = true;
                        continue;
                    }
                    // (a delegated one, `val label by lazy { … }`: the delegate kept, its value read through it)
                    // ((stage 14 WPB) the delegate held as a plain class's is, `property`: a shared `KtDelegate` (a
                    // `var`'s `KtMutableDelegate`) of the property's type, whatever the delegate's own type is)
                    if let PropertyInit::Delegate(e) = &p.init {
                        let vty = match &p.ty {
                            Some(t) => self.ty_of(t),
                            None => self.delegate_ty(e),
                        };
                        let vt = match &p.ty {
                            Some(t) => self.rust_type(t, TypePos::Value),
                            None if !vty.is_vague() => self.rust_of_ty(&vty, pspan),
                            None => {
                                self.error(n.loc, format!("write `{}`'s type", n.name));
                                continue;
                            }
                        };
                        let dt = if p.is_var() {
                            quote_spanned!(pspan=> ::std::rc::Rc<dyn #kt_path::KtMutableDelegate<Value = #vt>>)
                        } else {
                            quote_spanned!(pspan=> ::std::rc::Rc<dyn #kt_path::KtDelegate<Value = #vt>>)
                        };
                        let class = info.kotlin.clone();
                        let made_delegate = self.keyed_delegate_value(e, &n.name, Some(&class));
                        let v =
                            quote_spanned!(pspan=> ::std::rc::Rc::new(#kt_path::delegate_of::<#vt, _>(#made_delegate)));
                        if p.is_var() {
                            let set = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                            let read = if after_super {
                                quote_spanned!(pspan=> self.#i.get_ref())
                            } else {
                                quote_spanned!(pspan=> &self.#i)
                            };
                            getters.push(quote_spanned!(pspan=>
                                #fvis fn #set(&self, value: #vt) { #kt::KtMutableDelegate::set_value(#read, value) }
                            ));
                        }
                        if after_super {
                            made.push(quote_spanned!(pspan=> __kz_v.#i.init(#v);));
                            fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#kt::KtVal<#dt>>));
                            field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(#kt::KtVal::new())));
                            getters.push(quote_spanned!(pspan=>
                                #fvis fn #i(&self) -> #vt { #kt::KtDelegate::get_value(self.#i.get_ref()) }
                            ));
                        } else {
                            made.push(quote_spanned!(pspan=> let #i: #dt = #v;));
                            fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: #dt));
                            field_values.push(quote_spanned!(pspan=> #i));
                            getters.push(
                                quote_spanned!(pspan=> #fvis fn #i(&self) -> #vt { #kt::KtDelegate::get_value(&self.#i) }),
                            );
                        }
                        own_fields = true;
                        continue;
                    }
                    let PropertyInit::Value(init) = &p.init else {
                        self.error(n.loc, format!("`{}` needs a value", n.name));
                        continue;
                    };
                    let ty = match &p.ty {
                        Some(t) => self.ty_of(t),
                        None => self.peek_ty(init),
                    };
                    let t = match &p.ty {
                        Some(t) => self.rust_type(t, TypePos::Value),
                        None if !ty.is_vague() => self.rust_of_ty(&ty, pspan),
                        None => {
                            self.error(
                                n.loc,
                                format!("write `{}`'s type: KompozR can't tell its value's type", n.name),
                            );
                            continue;
                        }
                    };
                    let v = match self.lambda_property_value(p, init) {
                        Some(v) => v,
                        None => self.expecting(init, &ty, |g| g.value(init)),
                    };
                    made.push(quote_spanned!(pspan=> let #i: #t = #v;));
                    self.declare_at(n, snake(&n.name), LocalKind::Val, ty.clone());
                    fields.push(quote_spanned!(pspan=> #fvis #i: #t));
                    field_values.push(quote_spanned!(pspan=> #i));
                    own_fields = true;
                    let read = if self.copied(&ty) {
                        quote_spanned!(pspan=> self.#i)
                    } else {
                        quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#i))
                    };
                    getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { #read }));
                }
                Member::Decl(Decl::Function(f)) => {
                    own_to_string |= f.name.name == "toString" && f.params.is_empty();
                    let saved = std::mem::take(&mut self.scopes);
                    methods.push(self.member_fn(f, &cx));
                    self.scopes = saved;
                }
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Constructor(s) => {
                    methods.push(self.secondary_ctor(s, &cx, &c.name.name, d));
                }
            }
        }
        methods.extend(self.inner_ctors(info));
        let kt_name = &c.name.name;
        // ((stage 17 K9) a base class's `final override fun toString()`: Kotlin generates none then, that one is it)
        let inherited_to_string =
            if own_to_string { None } else { self.inherited_any_member(d, "toString", 0, true, span) };
        let display = if own_to_string {
            quote_spanned!(span=> __kz_out.push_str(&self.to_string_kt());)
        } else if let Some(h) = inherited_to_string {
            quote_spanned!(span=> __kz_out.push_str(&#h(self));)
        } else {
            let open = format!("{kt_name}(");
            quote_spanned!(span=> __kz_out.push_str(#open); #(#to_string)* __kz_out.push(')');)
        };
        let companion_const = self.companion_const(info, span);
        let new_body = if super_init.is_empty() {
            quote_spanned!(span=> #(#made)* #name { #(#field_values),* })
        } else {
            quote_spanned!(span=> let __kz_v = #name { #(#field_values),* }; #super_init #(#made)* __kz_v)
        };
        let impls = self.class_impls(d, Place::Data, &g_decl, &g_use);
        // (Kotlin's `equals` of a data class: its constructor's properties)
        // ((stage 14 WPB) `equals`/`hashCode` overridden: theirs)
        // ((stage 14 FINAL-T) a `Float`/`Double` property by its bits, Kotlin's `Float.compare`; hashed — Kotlin's
        // `hashCode()` of the properties — when every property's type hashes, `Eq` then too)
        let bits = kinds.contains(&FieldKind::Bits) || kinds.contains(&FieldKind::Any);
        let compares = compared.iter().zip(&kinds).map(|(i, k)| match k {
            FieldKind::Bits => quote_spanned!(span=> #kt::KtBits::kt_bits(&self.#i) == #kt::KtBits::kt_bits(&other.#i)),
            FieldKind::Any => quote_spanned!(span=> #kt::eq_any(&self.#i, &other.#i)),
            _ => quote_spanned!(span=> self.#i == other.#i),
        });
        let hashes = !kinds.contains(&FieldKind::Compared) && !kinds.contains(&FieldKind::Any);
        let structural_hash = if hashes {
            let each = compared.iter().zip(&kinds).map(|(i, k)| match k {
                FieldKind::Bits => {
                    quote_spanned!(span=> ::core::hash::Hash::hash(&#kt::KtBits::kt_bits(&self.#i), state);)
                }
                _ => quote_spanned!(span=> ::core::hash::Hash::hash(&self.#i, state);),
            });
            quote_spanned!(span=> #(#each)*)
        } else {
            quote!()
        };
        let (eq_body, hash_body) = self.equality_bodies(
            d,
            &c.body.members,
            (quote_spanned!(span=> true #(&& #compares)*), structural_hash),
            true,
            span,
        );
        // (the class's type parameters `Hash`/`Eq` where its value is)
        let bound = |tr: TokenStream| -> TokenStream {
            let ps: Vec<proc_macro2::Ident> =
                info.type_params.iter().map(|p| proc_macro2::Ident::new(p, span)).collect();
            if ps.is_empty() { quote!() } else { quote_spanned!(span=> where #(#ps: #tr),*) }
        };
        let hash = if hash_body.is_empty() {
            quote!()
        } else {
            let wh = bound(quote_spanned!(span=> ::core::hash::Hash));
            let eq_wh = bound(quote_spanned!(span=> ::core::cmp::Eq));
            quote_spanned! {span=>
                #allow
                impl #g_decl ::core::hash::Hash for #name #g_use #wh {
                    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
                        #hash_body
                    }
                }
                #allow
                impl #g_decl ::core::cmp::Eq for #name #g_use #eq_wh {}
            }
        };
        // ((stage 17 K9) its `hashCode()`, `kt::KtHashCode`: its override's, a base class's `final` one, its `Hash`'s
        // (of its properties), else (a property Rust's `Hash` hasn't) its text's — equal values, equal texts —)
        let own_hash = self.overrides_equality(&c.body.members).1
            || self.inherited_any_member(d, "hashCode", 0, true, span).is_some();
        let kt_hash = if own_hash {
            let body = self.hash_code_body(d, &c.body.members, quote!(), true, span);
            quote_spanned! {span=>
                #allow
                impl #g_decl #kt::KtHashCode for #name #g_use {
                    fn kt_hash_code(&self) -> i32 { #body }
                }
            }
        } else if !hash_body.is_empty() && info.type_params.is_empty() {
            quote_spanned! {span=>
                #allow
                impl #g_decl #kt::KtHashCode for #name #g_use {
                    fn kt_hash_code(&self) -> i32 { #kt::hash_code_of(self) }
                }
            }
        } else {
            // (a generic one's too: its `Hash` asks its type arguments' (`T: Hash`), what a trait it implements
            // (`__kz_hash_code`) and Kotlin's `T` don't)
            quote_spanned! {span=>
                #allow
                impl #g_decl #kt::KtHashCode for #name #g_use {
                    fn kt_hash_code(&self) -> i32 {
                        #kt::KtHashCode::kt_hash_code(&#kt::KtToString::kt_to_string(self))
                    }
                }
            }
        };
        let overrides_eq = self.overrides_equality(&c.body.members).0
            || self.inherited_any_member(d, "equals", 1, true, span).is_some();
        let (derive_eq, eq) = if own_fields || overrides_eq || bits {
            (
                quote!(),
                quote_spanned! {span=>
                    #allow
                    impl #g_decl ::core::cmp::PartialEq for #name #g_use {
                        fn eq(&self, other: &Self) -> bool {
                            #eq_body
                        }
                    }
                    #hash
                },
            )
        } else {
            (quote_spanned!(span=> , ::core::cmp::PartialEq), hash)
        };
        let serializer = self.serializer_fn(&route, &vis, quote!(#allow impl #g_decl #name #g_use), span);
        let data_env = self.data_env_lets(&info.rust, span);
        let data_named = self.class_named(d, span);
        // ((stage 16 K3) a copy of a local class's value: its captures)
        let copy_env = if env_field.is_some() {
            quote_spanned!(span=> let __kz_capturing = #kt::capturing(::core::clone::Clone::clone(&self.__kz_env.0));)
        } else {
            quote!()
        };
        // ((stage 14 FINAL-T) `out` type parameters: `variance`)
        let out_method = self.out_method_data(d, &g_decl, &g_use, span);
        quote_spanned! {span=>
            #allow
            #[derive(::core::clone::Clone #derive_eq)]
            #route
            #vis struct #name #g_struct { #(#fields),* }

            #serializer
            #out_method

            #allow
            #[#rt::named(type)]
            #vis fn #name #g_decl (#(#ctor_params),*) -> #name #g_use {
                #(#converts)*
                #name::__kz_new(#(#names),*)
            }

            #allow
            impl #g_decl #name #g_use {
                #[doc(hidden)]
                #vis fn __kz_new(#(#value_params),*) -> #name #g_use {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #data_named
                    #data_env
                    #rt::named_args!(#kz_types { #new_body })
                }
                #(#getters)*
                #(#components)*
                #companion_const
            }

            #allow
            #[#rt::named]
            impl #g_decl #name #g_use {
                #vis fn copy(&self, #(#copy_params),*) -> #name #g_use {
                    #copy_env
                    #name::__kz_new(#(#names),*)
                }
                #(#methods)*
            }

            #eq
            #kt_hash

            #allow
            impl #g_decl #kt::KtToString for #name #g_use {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #[allow(unused_imports)]
                    use #kt::{KtViaDisplay as _, KtViaToString as _};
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
        }
    }
}
