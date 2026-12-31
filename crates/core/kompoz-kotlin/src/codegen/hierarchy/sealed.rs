//! Sealed classes and interfaces: the enum of their cases, the cases' types and values.

use super::super::{class, generics};
use super::*;

impl Gen<'_, '_> {
    /// A sealed class's (or interface's) enum of its cases (see the module's doc).
    pub(super) fn sealed_enum(&mut self, d: &ClassDecl) -> TokenStream {
        let info = d.info.clone();
        let span = self.span(d.info_loc());
        let kt = self.kt(span);
        let vis = match &d.ast {
            ClassAst::Class(c) => self.class_vis(&c.modifiers, c.loc),
            ClassAst::Object(o) => self.class_vis(&o.modifiers, o.loc),
        };
        let name = ident(&info.rust, span);
        let allow = class::class_allow(span);
        let cases = self.sealed_cases(&info.rust);
        // (a generic one's (`sealed class Outcome<out T>`): its type parameters the enum's, bounded by what its
        // cases need of the arguments they take (`Success<T>`'s `data` shown, compared); each case's type the enum's
        // arguments it takes, a case of a `Nothing` argument one type in every `Outcome<T>`)
        let tps: Vec<TypeParam> = match &d.ast {
            ClassAst::Class(c) => c.type_params.clone(),
            ClassAst::Object(_) => Vec::new(),
        };
        let pnames: Vec<String> = tps.iter().map(|p| p.name.name.clone()).collect();
        let maps: Vec<Option<CaseMap>> = cases.iter().map(|(_, c)| self.sealed_case_map(c, &info.rust)).collect();
        let uses = self.sealed_uses(&info.rust);
        let bounds = self.type_param_bounds(&tps, &uses, false, span);
        let g_decl = if bounds.is_empty() { quote!() } else { quote_spanned!(span=> <#(#bounds),*>) };
        let g_use = generic_use(&tps, span);
        let mut used: Vec<String> = Vec::new();
        let mut variants = Vec::new();
        let mut impls = Vec::new();
        let mut writes = Vec::new();
        // ((stage 16) the cases of other type arguments, `Many<T> : Outcome<List<T>>`, `Extra<T, U> : Outcome<T>`: held
        // as the sealed class's shared objects (`Rc<dyn OutcomeOpen<X>>`), `is`/`as` their class by a downcast)
        let mut dyn_cases: Vec<String> = Vec::new();
        // ((stage 20) kompoz-json's typed JSON: a `@Serializable` one's, each case under its serial name)
        let (json, mut json_cases) = self.json_enum_attrs(d, span).unwrap_or_default();
        for ((v, case), m) in cases.iter().zip(&maps) {
            let vi = ident(v, span);
            let Some(m) = m else {
                let Some(cd) = self.decl_of(case) else { continue };
                let Some(anc) = self.ancestors(&cd).into_iter().find(|a| a.kind == SuperKind::Class(info.rust.clone()))
                else {
                    continue;
                };
                let Some(open) = info.members_trait() else { continue };
                let open = ident(&open, span);
                let (cg_decl, cg_use, _) = self.class_generics(&cd, span);
                let ci_name = ident(case, span);
                let ci = quote_spanned!(span=> #ci_name #cg_use);
                // (the enum's arguments the case gives: as written, a `Nothing` any — a parameter of the impl)
                let mut extra = Vec::new();
                let mut target = Vec::new();
                for (k, p) in tps.iter().enumerate() {
                    match anc.args.get(k) {
                        Some(t) if !is_nothing(t) => target.push(self.rust_type(t, TypePos::Value)),
                        _ => {
                            let fresh = format_ident!("__KzS{k}", span = span);
                            let b = bounds[k].to_string().replacen(&p.name.name, &fresh.to_string(), 1);
                            extra.push(respan(b.parse().unwrap_or_else(|_| quote!(#fresh)), span));
                            target.push(quote_spanned!(span=> #fresh));
                        }
                    }
                }
                let extra = if extra.is_empty() { quote!() } else { quote_spanned!(span=> <#(#extra),*>) };
                let decl = class::merge_generics(&cg_decl, &extra, span);
                let target = quote_spanned!(span=> #name<#(#target),*>);
                used.extend(pnames.iter().cloned());
                variants.push(quote_spanned!(span=> #vi(::std::rc::Rc<dyn #open #g_use>)));
                writes.push(quote_spanned!(span=> #name::#vi(v) => #kt::KtToString::kt_write(&**v, __kz_out)));
                impls.push(quote_spanned! {span=>
                    #allow
                    impl #decl ::core::convert::From<#ci> for #target {
                        fn from(value: #ci) -> #target { #name::#vi(::std::rc::Rc::new(value)) }
                    }
                    #allow
                    impl #decl #kt::KtAs<#ci> for #target {
                        fn kt_as_safe(&self) -> ::core::option::Option<#ci> {
                            match self {
                                #name::#vi(v) => #kt::KtObject::as_any(&**v).downcast_ref::<#ci>().cloned(),
                                #[allow(unreachable_patterns)]
                                _ => ::core::option::Option::None,
                            }
                        }
                    }
                    #allow
                    impl #decl ::core::cmp::PartialEq<#ci> for #target {
                        fn eq(&self, other: &#ci) -> bool {
                            #[allow(unreachable_patterns)]
                            match self {
                                #name::#vi(v) => #kt::KtObject::as_any(&**v).downcast_ref::<#ci>().is_some_and(|c| c == other),
                                _ => false,
                            }
                        }
                    }
                    #allow
                    impl #decl ::core::cmp::PartialEq<#target> for #ci {
                        fn eq(&self, other: &#target) -> bool { other == self }
                    }
                });
                dyn_cases.push(v.clone());
                continue;
            };
            for t in &m.case_args {
                if let Some(n) = t.simple_name() {
                    used.push(n);
                }
            }
            let ci = {
                let i = ident(case, span);
                let a: Vec<TokenStream> = m.case_args.iter().map(|t| self.rust_type(t, TypePos::Value)).collect();
                if a.is_empty() { quote_spanned!(span=> #i) } else { quote_spanned!(span=> #i<#(#a),*>) }
            };
            // (its `From`: into the enum of the arguments it fixes, any for the others)
            let (from_decl, from_target) = if tps.is_empty() {
                (quote!(), quote_spanned!(span=> #name))
            } else {
                let mut decl = Vec::new();
                let mut target = Vec::new();
                for (k, p) in tps.iter().enumerate() {
                    match &m.fixed[k] {
                        Some(t) => target.push(self.rust_type(t, TypePos::Value)),
                        None => {
                            decl.push(bounds[k].clone());
                            let i = ident(&p.name.name, span);
                            target.push(quote_spanned!(span=> #i));
                        }
                    }
                }
                let decl = if decl.is_empty() { quote!() } else { quote_spanned!(span=> <#(#decl),*>) };
                (decl, quote_spanned!(span=> #name<#(#target),*>))
            };
            let named = json_cases.remove(v);
            variants.push(quote_spanned!(span=> #named #vi(#ci)));
            writes.push(quote_spanned!(span=> #name::#vi(v) => #kt::KtToString::kt_write(v, __kz_out)));
            impls.push(quote_spanned! {span=>
                #allow
                impl #from_decl ::core::convert::From<#ci> for #from_target {
                    fn from(value: #ci) -> #from_target { #name::#vi(value) }
                }
                #allow
                impl #g_decl #kt::KtAs<#ci> for #name #g_use {
                    fn kt_as_safe(&self) -> ::core::option::Option<#ci> {
                        match self {
                            #name::#vi(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
                            #[allow(unreachable_patterns)]
                            _ => ::core::option::Option::None,
                        }
                    }
                }
                #allow
                impl #g_decl ::core::cmp::PartialEq<#ci> for #name #g_use {
                    fn eq(&self, other: &#ci) -> bool {
                        #[allow(unreachable_patterns)]
                        match self { #name::#vi(v) => v == other, _ => false }
                    }
                }
                #allow
                impl #g_decl ::core::cmp::PartialEq<#name #g_use> for #ci {
                    fn eq(&self, other: &#name #g_use) -> bool { other == self }
                }
            });
        }
        let cases: Vec<(String, String)> =
            cases.into_iter().zip(&maps).filter(|(_, m)| m.is_some()).map(|(c, _)| c).collect();
        // (a type parameter no case takes: a variant holding none (`Infallible`), the parameter its own)
        let unused: Vec<proc_macro2::Ident> =
            pnames.iter().filter(|p| !used.contains(p)).map(|p| ident(p, span)).collect();
        let phantom = if unused.is_empty() {
            quote!()
        } else {
            variants.push(quote_spanned! {span=>
                #[doc(hidden)]
                __KzOf(::core::marker::PhantomData<(#(#unused,)*)>, ::core::convert::Infallible)
            });
            quote_spanned!(span=> #name::__KzOf(_, never) => match *never {},)
        };
        // ((stage 14 FINAL-T) one of no cases: its value none, Rust's empty `match` of it)
        let scrut = if cases.is_empty() && phantom.is_empty() { quote!(*self) } else { quote!(self) };
        // (its members and interfaces: through the case it holds)
        let mut delegations = TokenStream::new();
        let own_args: Vec<Type> = pnames.iter().map(|p| named_type(p, Loc::default())).collect();
        let mut traits: Vec<Ancestor> = vec![Ancestor { kind: SuperKind::Class(info.rust.clone()), args: own_args }];
        traits.extend(self.ancestors(d));
        for a in &traits {
            // ((stage 14 WPD) an API marker interface, one of no members (`sealed class SealedKey : NavKey`): the
            // enum's too)
            if let SuperKind::Api(t) = &a.kind
                && tps.is_empty()
                && !index::ITEMS.iter().any(|i| i.via == t.as_str() && i.kind == index::Kind::Method)
            {
                let tr = self.ancestor_trait(a, false, span);
                delegations.extend(quote_spanned! {span=>
                    #allow
                    impl #tr for #name {}
                });
                continue;
            }
            let Some(ad) = self.ancestor_decl(a) else { continue };
            let tr = self.ancestor_trait(a, false, span);
            let trp = self.ancestor_trait(a, true, span);
            let mut items = Vec::new();
            let mut sigs = self.trait_sigs(&ad, &a.args);
            if self.is_root(&ad) {
                sigs.extend(root_sigs());
            }
            for s in &sigs {
                let m = ident(&s.rust, span);
                let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                let arms = cases
                    .iter()
                    .map(|(v, _)| {
                        let vi = ident(v, span);
                        quote_spanned!(span=> #name::#vi(v) => #trp::#m(v, #(#names),*))
                    })
                    // ((stage 16) a shared object's: what it holds)
                    .chain(dyn_cases.iter().map(|v| {
                        let vi = ident(v, span);
                        quote_spanned!(span=> #name::#vi(v) => #trp::#m(&**v, #(#names),*))
                    }))
                    .collect::<Vec<_>>();
                let dyn_vs: Vec<proc_macro2::Ident> = dyn_cases.iter().map(|v| ident(v, span)).collect();
                let ps = s.params.iter().map(|(n, t)| quote_spanned!(span=> #n: #t));
                let ret = match (&s.ret, s.suspend) {
                    (Some(r), true) => quote_spanned!(span=> -> #kt::KtFuture<'_, #r>),
                    (None, true) => quote_spanned!(span=> -> #kt::KtFuture<'_, ()>),
                    (Some(r), false) => quote_spanned!(span=> -> #r),
                    (None, false) => quote!(),
                };
                let ret = if s.rust.starts_with("__kz_") && s.rust == format!("__kz_{}", type_snake(&ad.info.rust)) {
                    let b = ident(&format!("{}Base", ad.info.rust), span);
                    // ((stage 14 FINAL-T) one holding its type parameters' values: of the enum's arguments)
                    let bg = if self.base_generic(&ad.info.rust) {
                        let a: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
                        quote_spanned!(span=> <#(#a),*>)
                    } else {
                        quote!()
                    };
                    quote_spanned!(span=> -> &#b #bg)
                } else if s.rust == "__kz_eq" {
                    quote_spanned!(span=> -> bool)
                } else if s.rust == "__kz_cast" {
                    quote_spanned!(span=> -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>>)
                } else {
                    ret
                };
                let ps = match s.rust.as_str() {
                    "__kz_eq" => quote_spanned!(span=> other: &dyn ::core::any::Any),
                    "__kz_write" => quote_spanned!(span=> __kz_out: &mut ::std::string::String),
                    "__kz_cast" => quote_spanned!(span=> to: ::core::any::TypeId),
                    _ => quote_spanned!(span=> #(#ps),*),
                };
                let vs = ident_list(&cases, span);
                let body = match s.rust.as_str() {
                    "__kz_eq" => quote_spanned!(span=> other.downcast_ref::<Self>().is_some_and(|o| o == self)
                    || match #scrut {
                        #(#name::#vs(v) => #trp::__kz_eq(v, other),)*
                        #(#name::#dyn_vs(v) => #trp::__kz_eq(&**v, other),)*
                        #phantom
                    }),
                    "__kz_write" => quote_spanned!(span=> #kt::KtToString::kt_write(self, __kz_out)),
                    "__kz_cast" => quote_spanned! {span=>
                        let _ = &to;
                        match #scrut {
                            #(#name::#vs(v) => #trp::__kz_cast(v, to),)*
                            #(#name::#dyn_vs(v) => #trp::__kz_cast(&**v, to),)*
                            #phantom
                        }
                    },
                    _ => quote_spanned!(span=> match #scrut { #(#arms,)* #phantom }),
                };
                items.push(quote_spanned!(span=> fn #m(&self, #ps) #ret { #body }));
            }
            if ad.info.rust == info.rust && info.shape != Shape::Interface {
                // (its initializer: never called on the enum, its cases' objects are made by their constructors)
                let init = ident(&format!("__kz_{}_init", type_snake(&info.rust)), span);
                let params = self.init_param_types(&ad);
                items.push(quote_spanned!(span=> fn #init(&self, #(_: #params),*) {}));
            }
            // ((stage 14 FINAL-T) an exception class's trait: the case's exception)
            if let ClassAst::Class(k) = &ad.ast
                && ad.info.inherit != Inherit::Final
                && self.exception_super(k).is_some()
            {
                let vs = ident_list(&cases, span);
                items.push(quote_spanned! {span=>
                    fn __kz_throwable(&self) -> #kt::Throwable {
                        #[allow(unreachable_patterns)]
                        match #scrut {
                            #(#name::#vs(v) => #kt::KtThrowable::to_throwable(v),)*
                            #phantom
                            _ => ::core::unreachable!("a sealed class's value is one of its cases"),
                        }
                    }
                });
            }
            delegations.extend(quote_spanned! {span=>
                #allow
                impl #g_decl #tr for #name #g_use { #(#items)* }
            });
        }
        let companion = match &info.companion {
            Some(cc) => {
                let ci = ident(cc, span);
                quote_spanned! {span=>
                    #allow
                    impl #g_decl #name #g_use {
                        #[allow(non_upper_case_globals)]
                        pub const Companion: #ci = #ci {};
                    }
                }
            }
            None => quote!(),
        };
        let none = if cases.is_empty() { quote_spanned!(span=> _ => {}) } else { quote!() };
        // ((stage 14 FINAL-T) a sealed exception class, `sealed class Problem(…) : IllegalStateException(…)`: its
        // value a Kotlin exception (`throw`, `e is IllegalStateException`), caught as it (`catch (e: Problem)`: the
        // case the exception's object is))
        if let ClassAst::Class(k) = &d.ast
            && self.exception_super(k).is_some()
        {
            let tn = ident(&info.members_trait().unwrap_or_default(), span);
            let vs = ident_list(&cases, span);
            let cis: Vec<TokenStream> = cases.iter().map(|(_, c)| ident(c, span).into_token_stream()).collect();
            impls.push(quote_spanned! {span=>
                #allow
                impl #g_decl #kt::KtThrowable for #name #g_use {
                    fn to_throwable(&self) -> #kt::Throwable {
                        #tn::__kz_throwable(self)
                    }
                }
                #allow
                impl #g_decl ::core::convert::From<#name #g_use> for #kt::Throwable {
                    fn from(e: #name #g_use) -> #kt::Throwable {
                        #kt::KtThrowable::to_throwable(&e)
                    }
                }
                #allow
                impl #g_decl #kt::KtAs<#name #g_use> for #kt::Throwable {
                    fn kt_as_safe(&self) -> ::core::option::Option<#name #g_use> {
                        #(
                            if let ::core::option::Option::Some(v) = self.downcast::<#cis>() {
                                return ::core::option::Option::Some(#name::#vs(v));
                            }
                        )*
                        ::core::option::Option::None
                    }
                }
            });
        }
        // ((stage 14 FINAL-T) `out` type parameters: `variance`)
        impls.push(self.out_method_sealed(d, &cases, &g_decl, &g_use, &phantom, span));
        // (a generic one's `==` bounded as its cases' are: a derive's would only ask `T: PartialEq`)
        let (derive, eq) = if tps.is_empty() {
            (quote_spanned!(span=> #[derive(::core::clone::Clone, ::core::cmp::PartialEq)]), quote!())
        } else {
            let mut vs = ident_list(&cases, span);
            vs.extend(dyn_cases.iter().map(|v| ident(v, span)));
            (
                quote_spanned!(span=> #[derive(::core::clone::Clone)]),
                quote_spanned! {span=>
                    #allow
                    impl #g_decl ::core::cmp::PartialEq for #name #g_use {
                        fn eq(&self, other: &Self) -> bool {
                            #[allow(unreachable_patterns)]
                            match (self, other) {
                                #((#name::#vs(a), #name::#vs(b)) => a == b,)*
                                _ => false,
                            }
                        }
                    }
                },
            )
        };
        quote_spanned! {span=>
            #allow
            #derive
            #json
            #vis enum #name #g_use { #(#variants),* }
            #eq
            #(#impls)*
            #allow
            impl #g_decl #kt::KtToString for #name #g_use {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    match #scrut { #(#writes,)* #phantom #none }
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
            #delegations
            #companion
        }
    }

    /// The Rust types of an open class's initializer's parameters (its constructor's).
    pub(super) fn init_param_types(&mut self, d: &ClassDecl) -> Vec<TokenStream> {
        match &d.ast {
            ClassAst::Class(c) => c
                .primary_constructor
                .iter()
                .flat_map(|p| p.params.iter())
                .map(|cp| cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default())
                .collect(),
            ClassAst::Object(_) => Vec::new(),
        }
    }

    /// A sealed class's cases: (the enum's variant, the case's Rust type), in declaration order.
    pub(crate) fn sealed_cases(&self, rust: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for d in self.classes.decls.clone() {
            if d.info.rust == rust || d.info.shape == Shape::Companion {
                continue;
            }
            let is_case = self.supers_of(&d).iter().any(|s| match &s.kind {
                SuperKind::Class(r) => r == rust,
                _ => false,
            });
            if is_case {
                let v = d.info.kotlin.rsplit('.').next().unwrap_or(&d.info.kotlin).to_string();
                if !out.iter().any(|(x, _)| *x == v) {
                    out.push((v, d.info.rust.clone()));
                }
            }
        }
        out
    }

    /// How a case of a generic sealed class takes the class's type arguments (see [`CaseMap`]); none where the
    /// case's own type parameters aren't arguments of it as they are (`Pair<A> : S<List<A>>`).
    pub(crate) fn sealed_case_map(&self, case: &str, sealed: &str) -> Option<CaseMap> {
        let cd = self.decl_of(case)?;
        let sd = self.decl_of(sealed)?;
        let a = self.ancestors(&cd).into_iter().find(|a| a.kind == SuperKind::Class(sealed.to_string()))?;
        let cq: Vec<&str> = cd.info.type_params.iter().map(String::as_str).collect();
        let mut map: HashMap<String, Type> = HashMap::new();
        let mut fixed = vec![None; sd.info.type_params.len()];
        for (i, p) in sd.info.type_params.iter().enumerate() {
            let arg = a.args.get(i)?;
            if is_nothing(arg) {
                continue;
            }
            if let Some(n) = arg.simple_name().filter(|n| cq.contains(&n.as_str()) && !arg.nullable) {
                map.insert(n, named_type(p, arg.loc));
                continue;
            }
            if type_mentions(arg, &cq) {
                return None;
            }
            fixed[i] = Some(arg.clone());
        }
        let case_args = cq.iter().map(|q| map.get(*q).cloned()).collect::<Option<Vec<Type>>>()?;
        Some(CaseMap { case_args, fixed })
    }

    /// (stage 16) A case held as the sealed class's shared object (`Many<T> : Outcome<List<T>>`) as a value of the
    /// sealed type `sty` has it: its type parameters what the sealed type's arguments give them (`Many<Int>` of an
    /// `Outcome<List<Int>>`, Kotlin's inference of the smart cast), any other Rust's to infer.
    pub(crate) fn dyn_case_ty(&self, case: &str, sealed: &str, sty: &Ty) -> Ty {
        let Some(cd) = self.decl_of(case) else { return Ty::named(case) };
        let Some(a) = self.ancestors(&cd).into_iter().find(|a| a.kind == SuperKind::Class(sealed.to_string())) else {
            return Ty::named(case);
        };
        let actual: Vec<Ty> = match sty.non_null() {
            Ty::Named(_, args) => args,
            _ => Vec::new(),
        };
        let params = cd.info.type_params.clone();
        let mut binds: HashMap<String, Ty> = HashMap::new();
        fn unify(pat: &Type, actual: &Ty, params: &[String], binds: &mut HashMap<String, Ty>) {
            if let Some(n) = pat.simple_name().filter(|n| params.contains(n))
                && matches!(&pat.kind, TypeKind::Named(s) if s.iter().all(|x| x.args.is_empty()))
            {
                binds.entry(n).or_insert_with(|| actual.non_null());
                return;
            }
            let TypeKind::Named(segs) = &pat.kind else { return };
            let pargs: Vec<&Type> = segs
                .last()
                .map(|s| {
                    s.args
                        .iter()
                        .filter_map(|a| match a {
                            TypeArg::Type { ty, .. } => Some(ty),
                            TypeArg::Star(_) => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let aargs: Vec<Ty> = match actual.non_null() {
                Ty::List(e) | Ty::Set(e) => vec![*e],
                Ty::Map(k, v) => vec![*k, *v],
                Ty::Named(_, args) => args,
                _ => Vec::new(),
            };
            for (p, x) in pargs.iter().zip(&aargs) {
                unify(p, x, params, binds);
            }
        }
        for (p, x) in a.args.iter().zip(&actual) {
            unify(p, x, &params, &mut binds);
        }
        Ty::Named(case.to_string(), params.iter().map(|p| binds.get(p).cloned().unwrap_or(Ty::Unknown)).collect())
    }

    /// What a generic sealed class's values need of its type parameters: its members' uses and its cases' of the
    /// arguments they take (`Success<T>`'s `data` shown and compared: a data class's).
    pub(crate) fn sealed_uses(&self, sealed: &str) -> generics::Uses {
        let mut uses = self.own_class_uses(sealed).map(|(_, u)| u).unwrap_or_default();
        let pnames = self.decl_of(sealed).map(|d| d.info.type_params).unwrap_or_default();
        for (_, case) in self.sealed_cases(sealed) {
            let (Some(m), Some((cps, cu))) = (self.sealed_case_map(&case, sealed), self.own_class_uses(&case)) else {
                continue;
            };
            for (q, t) in cps.iter().zip(&m.case_args) {
                let Some(p) = t.simple_name().filter(|p| pnames.contains(p)) else { continue };
                let all = cu.all && !cu.indirect.contains(q);
                if all || cu.shown.contains(q) {
                    uses.shown.push(p.clone());
                }
                if all || cu.compared.contains(q) {
                    uses.compared.push(p.clone());
                }
                for (_, tr) in cu.api.iter().filter(|(n, _)| n == q) {
                    if !uses.api.iter().any(|(n, b)| *n == p && b == tr) {
                        uses.api.push((p.clone(), tr.clone()));
                    }
                }
            }
        }
        uses
    }

    /// A case's type as a value of the sealed type `sealed` holds it (`is Outcome.Success` of an `Outcome<Int>`:
    /// `Outcome.Success<Int>`); as it is otherwise.
    pub(crate) fn case_ty_in(&self, case: &Ty, sealed: &Ty) -> Ty {
        let (Ty::Named(c, cargs), Ty::Named(s, sargs)) = (case, sealed.non_null()) else { return case.clone() };
        if sargs.is_empty() || !cargs.is_empty() {
            return case.clone();
        }
        let Some(m) = self.sealed_case_map(c, &s) else { return case.clone() };
        let Some(sd) = self.decl_of(&s) else { return case.clone() };
        let args: Vec<Ty> = m
            .case_args
            .iter()
            .map(|t| {
                let n = t.simple_name().unwrap_or_default();
                sd.info
                    .type_params
                    .iter()
                    .position(|p| *p == n)
                    .and_then(|k| sargs.get(k).cloned())
                    .unwrap_or(Ty::Unknown)
            })
            .collect();
        Ty::Named(c.clone(), args)
    }

    /// The sealed class's type a value's type is (`Outcome<Int>`), or whose members' trait it is (`OutcomeOpen<T>`:
    /// `this` in a sealed class's member).
    pub(crate) fn sealed_value_of(&self, ty: &Ty) -> Option<Ty> {
        let Ty::Named(n, a) = ty.non_null() else { return None };
        if let Some(c) = self.user_class_rust(&n)
            && c.inherit == Inherit::Sealed
            && c.shape != Shape::Companion
        {
            return Some(Ty::Named(n, a));
        }
        let c = self
            .classes
            .classes
            .values()
            .find(|c| c.inherit == Inherit::Sealed && c.members_trait().as_deref() == Some(n.as_str()))?;
        Some(Ty::Named(c.rust.clone(), a))
    }
}
