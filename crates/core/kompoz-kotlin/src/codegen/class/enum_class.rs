//! Enum classes: the Rust enum, its entries' arguments and bodies as `match` arms, its member functions.

use super::super::{expr, hierarchy};
use super::*;

impl Gen<'_, '_> {
    /// An enum class (see the module's doc): its entries' bodies are arms of its members' `match`es (an entry's
    /// override; the class's own member for the others), its interfaces implemented through them; its state, where
    /// it has some, a table of the entries' objects (`enum_state`).
    pub(super) fn enum_class(&mut self, c: &Class, d: &ClassDecl) -> TokenStream {
        use hierarchy::Place;
        let info = &d.info;
        let span = self.span(c.loc);
        for m in &c.modifiers.list {
            match m.kind {
                ModifierKind::Public | ModifierKind::Private | ModifierKind::Internal | ModifierKind::Actual => {}
                // (a nested one's: the class's and its subclasses' — the crate's here)
                ModifierKind::Protected if d.outer.is_some() => {}
                // (an `expect` declaration: the `actual` one, another source set's, is the enum)
                ModifierKind::Expect => return quote!(),
                ModifierKind::Protected => {
                    self.error(m.loc, "`protected` isn't allowed on a top-level enum class (Kotlin's rule)");
                }
                _ => {
                    self.error(m.loc, format!("`{}` isn't allowed on an enum class (Kotlin's rule)", m.kind.keyword()));
                }
            }
        }
        for s in &c.supers {
            match s.ty.simple_name().and_then(|n| self.super_kind(&n)) {
                Some(hierarchy::SuperKind::Interface(_) | hierarchy::SuperKind::Api(_)) => {}
                Some(_) => {
                    self.error(
                        s.loc,
                        "an enum class can't extend a class (Kotlin's rule): it implements interfaces only",
                    );
                    return quote!();
                }
                None => {
                    self.error(
                        s.loc,
                        format!("`{}` isn't an interface KompozR knows", s.ty.simple_name().unwrap_or_default()),
                    );
                    return quote!();
                }
            }
        }
        // (the entries' own members under their hidden names)
        let c = &enum_state::renamed_entries(c);
        let stateful = enum_state::needs_state(c);
        let overridden = enum_state::overridden_stored(c);
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let name = proc_macro2::Ident::new(&info.rust, self.span(c.name.loc));
        let allow = class_allow(span);
        let cx = MemberCx {
            owner: info.rust.clone(),
            shape: Shape::Enum,
            companion: info.companion.clone(),
            outers: Vec::new(),
        };
        let kt_name = &c.name.name;
        let mut variants = Vec::new();
        let mut names = Vec::new();
        let mut parse = Vec::new();
        // ((stage 20) kompoz-json's typed JSON: every enum class's, an entry its name or `@SerialName`)
        let (json, mut json_entries) = self.json_enum_attrs(d, span).unwrap_or_default();
        let mut declared = Vec::new();
        for e in &c.enum_entries {
            let v = self.name_ident(&e.name.name, e.name.loc);
            let text = &e.name.name;
            let named = json_entries.remove(&e.name.name);
            declared.push(quote!(#named #v));
            variants.push(quote!(#v));
            names.push(quote_spanned!(span=> #name::#v => #text));
            parse.push(quote_spanned!(span=> #text => #name::#v));
        }
        // (what the entries' bodies override, by member name and whether a function's — (stage 17 K11) `val tone`
        // and `fun tone()` apart —: (entry, its member); an overriding `var`'s setters)
        let mut entry_fns: HashMap<(String, bool), Vec<(Ident, Function)>> = HashMap::new();
        let mut entry_setters: HashMap<String, Vec<(Ident, String)>> = HashMap::new();
        let mut entry_strings: Vec<(Ident, Function)> = Vec::new();
        let mut entry_own: Vec<Function> = Vec::new();
        let named_expr =
            |name: String, loc: Loc| Expr { kind: ExprKind::Name(Ident { name, backticked: false, loc }), loc };
        for e in &c.enum_entries {
            let Some(b) = &e.body else { continue };
            for m in &b.members {
                match m {
                    Member::Decl(Decl::Function(f)) if f.name.name == "toString" && f.params.is_empty() => {
                        entry_strings.push((e.name.clone(), (**f).clone()));
                    }
                    Member::Decl(Decl::Function(f)) if hierarchy::is_override(&f.modifiers) => {
                        entry_fns.entry((f.name.name.clone(), true)).or_default().push((e.name.clone(), (**f).clone()));
                    }
                    Member::Decl(Decl::Property(p)) if hierarchy::is_override(&p.modifiers) => {
                        let Binding::Name(n) = &p.binding else {
                            self.error(
                                p.loc,
                                "a destructuring declaration is for local variables only (Kotlin's rule)",
                            );
                            continue;
                        };
                        let result = p.ty.clone().or_else(|| self.enum_property_type(c, &n.name));
                        let body = if enum_state::getter_only(p) {
                            p.getter.as_ref().and_then(|g| g.body.clone())
                        } else if enum_state::abstract_property(p) {
                            self.error(n.loc, format!("`{}` needs a value", n.name));
                            continue;
                        } else {
                            // (its value the entry's state's, `enum_state`)
                            let hidden = entry_own_name(&e.name.name, &n.name);
                            if p.is_var() {
                                entry_setters.entry(n.name.clone()).or_default().push((e.name.clone(), hidden.clone()));
                            }
                            Some(FunctionBody::Expr(named_expr(hidden, p.loc)))
                        };
                        let f = Function {
                            annotations: Vec::new(),
                            modifiers: p.modifiers.clone(),
                            type_params: Vec::new(),
                            receiver: None,
                            name: n.clone(),
                            params: Vec::new(),
                            result,
                            constraints: Vec::new(),
                            body,
                            loc: p.loc,
                        };
                        entry_fns.entry((n.name.clone(), false)).or_default().push((e.name.clone(), f));
                    }
                    // (an entry's own function: a method of the enum only its body calls, `__kz_<entry>_<name>`)
                    Member::Decl(Decl::Function(f)) => entry_own.push((**f).clone()),
                    // (an entry's own computed property: a method too; a stored one the entry's state's)
                    Member::Decl(Decl::Property(p)) if enum_state::getter_only(p) => {
                        let (Binding::Name(n), Some(g)) = (&p.binding, &p.getter) else { continue };
                        entry_own.push(Function {
                            annotations: Vec::new(),
                            modifiers: p.modifiers.clone(),
                            type_params: Vec::new(),
                            receiver: None,
                            name: n.clone(),
                            params: Vec::new(),
                            result: p.ty.clone().or_else(|| g.ty.clone()),
                            constraints: Vec::new(),
                            body: g.body.clone(),
                            loc: p.loc,
                        });
                    }
                    Member::Decl(Decl::Property(p)) => {
                        if !matches!(p.binding, Binding::Name(_)) {
                            self.error(
                                p.loc,
                                "a destructuring declaration is for local variables only (Kotlin's rule)",
                            );
                        } else if enum_state::abstract_property(p) {
                            self.error(p.loc, "an enum entry's own property needs a value (Kotlin's rule)");
                        }
                    }
                    Member::Init(_) | Member::Decl(Decl::Failed { .. }) => {}
                    Member::Constructor(s) => {
                        self.error(s.loc, "an enum entry has no constructors (Kotlin's rule)");
                    }
                    Member::Decl(d) => {
                        self.error(
                            d.loc(),
                            "an enum entry's body declares no classes, objects or type aliases (Kotlin's rule)",
                        );
                    }
                }
            }
        }
        // The constructor's properties: their cells in the entries' state (`enum_state`), else a getter matching
        // the entries' arguments (or the parameter's default).
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        let state = if stateful { Some(self.enum_state(c, d, &cx, &overridden)) } else { None };
        self.fun = FnState::default();
        self.enter_member(&cx, &c.name.name, false);
        let mut getters = Vec::new();
        let mut methods = Vec::new();
        if let Some(s) = &state {
            getters.extend(s.accessors.iter().cloned());
        }
        for (k, cp) in params.iter().enumerate() {
            if cp.property.is_none() {
                continue;
            }
            if overridden.contains(&cp.param.name.name) {
                // (overridden: the entries' `match`, the class's value its hidden property)
                let f = Function {
                    annotations: Vec::new(),
                    modifiers: cp.param.modifiers.clone(),
                    type_params: Vec::new(),
                    receiver: None,
                    name: cp.param.name.clone(),
                    params: Vec::new(),
                    result: cp.param.ty.clone(),
                    constraints: Vec::new(),
                    body: Some(FunctionBody::Expr(named_expr(
                        enum_state::super_name(&cp.param.name.name),
                        cp.param.loc,
                    ))),
                    loc: cp.param.loc,
                };
                let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                let overrides = entry_fns.remove(&(cp.param.name.name.clone(), false)).unwrap_or_default();
                methods.push(self.enum_member(c, &f, &overrides, &cx));
                (self.scopes, self.receivers) = saved;
                continue;
            }
            if stateful {
                continue;
            }
            let pspan = self.span(cp.param.loc);
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            let pty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            let fvis = self.member_vis(&cp.param.modifiers, cp.param.loc);
            let mut arms = Vec::new();
            for e in &c.enum_entries {
                let v = self.name_ident(&e.name.name, e.name.loc);
                let arg = e
                    .args
                    .iter()
                    .find(|a| a.name.as_ref().is_some_and(|n| n.name == cp.param.name.name))
                    .or_else(|| e.args.iter().take_while(|a| a.name.is_none()).nth(k))
                    .map(|a| a.value.clone())
                    .or_else(|| cp.param.default.clone());
                let value = match arg {
                    Some(a) => {
                        let want = expr::Want { some: pty.is_nullable(), ..Default::default() };
                        let v = self.value_want(&a, want);
                        if pty == Ty::String { quote_spanned!(pspan=> ::std::string::String::from(#v)) } else { v }
                    }
                    None => {
                        self.error(e.loc, format!("`{}` gives no `{}`", e.name.name, cp.param.name.name));
                        quote_spanned!(pspan=> ::core::unreachable!())
                    }
                };
                arms.push(quote_spanned!(pspan=> #name::#v => #value));
            }
            getters.push(quote_spanned! {pspan=>
                #fvis fn #i(self) -> #t {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #rt::named_args!(#kz_types match self { #(#arms),* })
                }
            });
        }
        for m in &c.body.members {
            match m {
                Member::Decl(Decl::Function(f)) => {
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    let overrides = entry_fns.remove(&(f.name.name.clone(), true)).unwrap_or_default();
                    methods.push(self.enum_member(c, f, &overrides, &cx));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Decl(Decl::Property(p)) => {
                    let Binding::Name(n) = &p.binding else {
                        self.error(p.loc, "a destructuring declaration is for local variables only (Kotlin's rule)");
                        continue;
                    };
                    // (a computed property: its getter, the entries' overrides arms of it; an abstract one's the
                    // entries' alone; a stored one the state's, overridden its hidden property the class's arm)
                    let body = if enum_state::getter_only(p) {
                        p.getter.as_ref().and_then(|g| g.body.clone())
                    } else if enum_state::abstract_property(p) {
                        if !p.modifiers.has(ModifierKind::Abstract) {
                            self.error(n.loc, format!("`{}` needs a value (or `abstract`)", n.name));
                            continue;
                        }
                        None
                    } else if overridden.contains(&n.name) {
                        Some(FunctionBody::Expr(named_expr(enum_state::super_name(&n.name), p.loc)))
                    } else {
                        continue;
                    };
                    let f = Function {
                        annotations: Vec::new(),
                        modifiers: p.modifiers.clone(),
                        type_params: Vec::new(),
                        receiver: None,
                        name: n.clone(),
                        params: Vec::new(),
                        result: p.ty.clone().or_else(|| p.getter.as_ref().and_then(|g| g.ty.clone())),
                        constraints: Vec::new(),
                        body,
                        loc: p.loc,
                    };
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    let overrides = entry_fns.remove(&(n.name.clone(), false)).unwrap_or_default();
                    methods.push(self.enum_member(c, &f, &overrides, &cx));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                // (its diagnostics are given; `init` blocks and secondary constructors are the state's)
                Member::Decl(Decl::Failed { .. }) | Member::Init(_) | Member::Constructor(_) => {}
            }
        }
        // (an overridden `var`'s setter: the entry's cell, else the class's)
        let mut setter_names: Vec<&String> = entry_setters.keys().collect();
        setter_names.sort();
        for n in setter_names {
            let setters = &entry_setters[n];
            let Some(ty) = self.enum_property_type(c, n) else { continue };
            let t = self.rust_type(&ty, TypePos::Value);
            let set = format_ident!("set_{}", snake(n), span = span);
            let base = format_ident!("set_{}", enum_state::super_name(n), span = span);
            let arms = setters.iter().map(|(e, hidden)| {
                let v = ident(&e.name, span);
                let s = format_ident!("set_{}", hidden, span = span);
                quote_spanned!(span=> #name::#v => self.#s(value))
            });
            getters.push(quote_spanned! {span=>
                pub fn #set(self, value: #t) {
                    #[allow(unreachable_patterns)]
                    match self { #(#arms,)* _ => self.#base(value) }
                }
            });
        }
        for ((n, _), fs) in entry_fns {
            if let Some((_, f)) = fs.first() {
                self.error(f.name.loc, format!("`{n}` overrides none of the enum class's members"));
            }
        }
        methods.extend(self.inner_ctors(info));
        for f in &entry_own {
            let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
            methods.push(self.member_fn(f, &cx));
            (self.scopes, self.receivers) = saved;
        }
        // (Kotlin's `toString()`: an entry's own, else its name)
        let mut text_arms = Vec::new();
        for (e, f) in &entry_strings {
            let v = self.name_ident(&e.name, e.loc);
            self.fun = FnState::default();
            self.enter_member(&cx, &f.name.name, true);
            let body = match &f.body {
                Some(FunctionBody::Block(b)) => self.fn_block(b, false),
                Some(FunctionBody::Expr(x)) => self.value(x),
                None => quote!(),
            };
            text_arms.push(quote_spanned!(span=> #name::#v => {
                #[allow(unused_imports)]
                use #kt::ext::*;
                let s: ::std::string::String = #rt::named_args!(#kz_types { #body });
                __kz_out.push_str(&s)
            }));
        }
        let companion_const = self.companion_const(info, span);
        // (a stateful enum's state made at its first use: Kotlin's enum class initialized)
        let (state_items, touch) = match state {
            Some(s) => (s.items, s.touch),
            None => (quote!(), quote!()),
        };
        let missing = format!("No enum constant {kt_name}.");
        let entries = variants.iter().map(|v| quote_spanned!(span=> #name::#v));
        let entries2 = entries.clone();
        let impls = self.class_impls(d, Place::Enum, &quote!(), &quote!());
        let text = if text_arms.is_empty() {
            quote_spanned!(span=> __kz_out.push_str(&self.name());)
        } else {
            quote_spanned! {span=>
                #[allow(unreachable_patterns)]
                match self {
                    #(#text_arms,)*
                    _ => __kz_out.push_str(&self.name()),
                }
            }
        };
        let display = if text_arms.is_empty() {
            quote_spanned!(span=> f.write_str(&self.name()))
        } else {
            quote_spanned!(span=> f.write_str(&#kt::KtToString::kt_to_string(self)))
        };
        quote_spanned! {span=>
            #allow
            #[derive(::core::clone::Clone, ::core::marker::Copy, ::core::cmp::PartialEq, ::core::cmp::Eq, ::core::hash::Hash, ::core::cmp::PartialOrd, ::core::cmp::Ord, ::core::fmt::Debug)]
            #json
            // ((stage 20) its entries named as Kotlin's, `ON_HOLD`)
            #[allow(non_camel_case_types)]
            #vis enum #name { #(#declared),* }

            #allow
            impl #name {
                /// The entry's name (Kotlin's `name`).
                #vis fn name(self) -> ::std::string::String {
                    #touch
                    ::std::string::String::from(match self { #(#names),* })
                }
                /// Its place among the entries (Kotlin's `ordinal`).
                #vis fn ordinal(self) -> i32 {
                    #touch
                    self as i32
                }
                /// The entries in order (Kotlin's `entries`).
                #vis fn entries() -> ::std::vec::Vec<#name> {
                    #touch
                    ::std::vec![#(#entries),*]
                }
                /// The entries in order (Kotlin's `values()`).
                #vis fn values() -> ::std::vec::Vec<#name> {
                    #touch
                    ::std::vec![#(#entries2),*]
                }
                /// The entry of a name (Kotlin's `valueOf`: an IllegalArgumentException for another name).
                #[track_caller]
                #vis fn value_of(value: impl ::core::convert::Into<::std::string::String>) -> #name {
                    #touch
                    let value: ::std::string::String = value.into();
                    match value.as_str() {
                        #(#parse,)*
                        _ => #kt::panic_kt("IllegalArgumentException", &::std::format!("{}{}", #missing, value)),
                    }
                }
                #(#getters)*
                #companion_const
            }

            #allow
            #[#rt::named]
            impl #name {
                #(#methods)*
            }

            // ((stage 17 K9) its `hashCode()`, Kotlin's final one of an entry: its `Hash`'s)
            #allow
            impl #kt::KtHashCode for #name {
                fn kt_hash_code(&self) -> i32 {
                    #kt::hash_code_of(self)
                }
            }
            #allow
            impl #kt::KtToString for #name {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #text
                }
            }
            #allow
            impl ::core::fmt::Display for #name {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    #display
                }
            }

            // ((stage 14 WPD) Kotlin's enums are Serializable: saved by their names, as a Bundle keeps one —
            // `rememberSaveable { mutableStateOf(Choice.A) }`)
            #allow
            impl #rt::Saveable for #name {
                fn save(&self) -> #rt::SavedValue {
                    #rt::SavedValue::String(self.name())
                }
                fn restore(saved: &#rt::SavedValue) -> ::core::option::Option<Self> {
                    let name = saved.as_str()?;
                    Self::entries().into_iter().find(|e| e.name() == name)
                }
            }

            #impls
            #state_items
        }
    }

    /// An enum class's member function: its body, or, where entries override it, a `match` of the entries (each
    /// overriding one's body, its parameters named its own way bound to the class's; the class's body for the
    /// others, an abstract one's none).
    pub(super) fn enum_member(
        &mut self,
        c: &Class,
        f: &Function,
        overrides: &[(Ident, Function)],
        cx: &MemberCx,
    ) -> TokenStream {
        if overrides.is_empty() && f.body.is_some() {
            return self.member_fn(f, cx);
        }
        let span = self.span(f.loc);
        let name = proc_macro2::Ident::new(&cx.owner, span);
        // (the class's signature; an abstract function's result type from its declaration, else from an override)
        let mut sig = f.clone();
        if sig.result.is_none() && sig.body.is_none() {
            sig.result = overrides.iter().find_map(|(_, o)| o.result.clone());
        }
        let mut arms = Vec::new();
        for (e, o) in overrides {
            let v = self.name_ident(&e.name, e.loc);
            let mut body_fn = o.clone();
            // (its parameters bound to the class's names)
            let binds: Vec<TokenStream> = o
                .params
                .iter()
                .zip(&f.params)
                .filter(|(a, b)| a.name.name != b.name.name)
                .map(|(a, b)| {
                    let ai = ident(&snake(&a.name.name), span);
                    let bi = ident(&snake(&b.name.name), span);
                    quote_spanned!(span=> let #ai = #bi;)
                })
                .collect();
            body_fn.params = o.params.clone();
            arms.push((v, binds, body_fn));
        }
        let mut written = Vec::new();
        let ret_text = self.member_ret_text(&sig, cx);
        let ret_ty = Ty::from_rust(&ret_text);
        let unit = ret_ty == Ty::Unit;
        for (v, binds, o) in &arms {
            self.fun = FnState {
                kompozable: false,
                nullable_result: ret_ty.is_nullable(),
                shared_result: None,
                result: Some(ret_ty.clone()),
            };
            self.enter_member(cx, &f.name.name, true);
            for p in &o.params {
                let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
            }
            let body = self.enum_arm_body(o, unit, &ret_ty);
            written.push(quote_spanned!(span=> #name::#v => { #(#binds)* #body }));
        }
        let default = match &f.body {
            Some(_) => {
                self.fun = FnState {
                    kompozable: false,
                    nullable_result: ret_ty.is_nullable(),
                    shared_result: None,
                    result: Some(ret_ty.clone()),
                };
                self.enter_member(cx, &f.name.name, true);
                for p in &f.params {
                    let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                    self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
                }
                let body = self.enum_arm_body(f, unit, &ret_ty);
                quote_spanned!(span=> _ => { #body })
            }
            None => {
                let missing: Vec<&EnumEntry> =
                    c.enum_entries.iter().filter(|e| !overrides.iter().any(|(n, _)| n.name == e.name.name)).collect();
                if let Some(e) = missing.first() {
                    self.error(e.name.loc, format!("`{}` doesn't implement `{}`", e.name.name, f.name.name));
                }
                quote_spanned!(span=> _ => ::core::unreachable!())
            }
        };
        // (the function itself: the class's parameters and result, a `match` of the entries for its body)
        // (its body for its result's type: the class's, else an entry's)
        let typing = sig.body.clone().or_else(|| overrides.first().and_then(|(_, o)| o.body.clone()));
        let synth = Function {
            body: typing.or_else(|| Some(FunctionBody::Block(Block { stmts: Vec::new(), braced: true, loc: f.loc }))),
            ..sig
        };
        let arms_ts = quote_spanned!(span=> #[allow(unreachable_patterns)] match self { #(#written,)* #default });
        self.member_fn_with(&synth, cx, Some(arms_ts))
    }

    /// An enum arm's body: a function's block or expression, as its result.
    pub(super) fn enum_arm_body(&mut self, f: &Function, unit: bool, ret: &Ty) -> TokenStream {
        let kt = self.kt(self.span(f.loc));
        let rt = respan(self.rt().clone(), self.span(f.loc));
        let kz_types = self.types_arg(self.span(f.loc));
        let body = match &f.body {
            Some(FunctionBody::Block(b)) => self.fn_block(b, unit),
            Some(FunctionBody::Expr(e)) if unit => {
                let s = self.stmt_expr(e);
                quote!(#s;)
            }
            Some(FunctionBody::Expr(e)) => {
                let want = expr::Want { some: ret.is_nullable(), result: true, ..Default::default() };
                self.value_want(e, want)
            }
            None => quote!(),
        };
        quote! {
            #[allow(unused_imports)]
            use #kt::ext::*;
            #rt::named_args!(#kz_types { #body })
        }
    }
}
