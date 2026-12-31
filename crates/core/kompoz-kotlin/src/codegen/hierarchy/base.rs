//! A class's base class part: its field, the super constructor's call, open classes' secondary constructors
//! and `super.f()` calls.

use super::super::{expr, stmt};
use super::*;

impl Gen<'_, '_> {
    /// The field of the base class's part a class holds (`__kz_super: BBase`), what it is made empty with, and the
    /// super constructor's call that fills it (the class's object `this`, its constructor's parameters in scope).
    pub(crate) fn super_field(
        &mut self,
        d: &ClassDecl,
        place: Place,
        span: Span,
    ) -> Option<(TokenStream, TokenStream)> {
        let (field, empty) = self.super_parts(d, place, span)?;
        Some((field, quote_spanned!(span=> __kz_super: #empty)))
    }

    /// The field of the base class's part a class holds and the value it is made empty with (see
    /// [`Self::super_field`]).
    pub(crate) fn super_parts(
        &mut self,
        d: &ClassDecl,
        place: Place,
        span: Span,
    ) -> Option<(TokenStream, TokenStream)> {
        let s = self.superclass(d)?;
        let kt = self.kt(span);
        match &s.kind {
            SuperKind::Class(r) => {
                let c = self.user_class_rust(r)?.clone();
                if c.shape == Shape::Interface {
                    return None;
                }
                let base = ident(&format!("{r}Base"), span);
                let args: Vec<TokenStream> = type_args_of(&s.ty).iter().map(|t| self.type_arg(t)).collect();
                let g = if args.is_empty() || !self.base_generic(r) {
                    quote!()
                } else {
                    quote_spanned!(span=> <#(#args),*>)
                };
                Some(if place == Place::Data {
                    (
                        quote_spanned!(span=> #[doc(hidden)] pub __kz_super: ::std::rc::Rc<#base #g>),
                        quote_spanned!(span=> ::std::rc::Rc::new(#base::__kz_empty())),
                    )
                } else {
                    (
                        quote_spanned!(span=> #[doc(hidden)] pub __kz_super: #base #g),
                        quote_spanned!(span=> #base::__kz_empty()),
                    )
                })
            }
            SuperKind::Base(b) => {
                let (_, state) = base_state(*b)?;
                let st: TokenStream = respan(state.parse().unwrap_or_else(|_| quote!(_)), span);
                Some(if place == Place::Data {
                    (
                        quote_spanned!(span=> #[doc(hidden)] pub __kz_super: ::std::rc::Rc<#kt::KtVal<#st>>),
                        quote_spanned!(span=> ::std::rc::Rc::new(#kt::KtVal::new())),
                    )
                } else {
                    (
                        quote_spanned!(span=> #[doc(hidden)] pub __kz_super: #kt::KtVal<#st>),
                        quote_spanned!(span=> #kt::KtVal::new()),
                    )
                })
            }
            _ => None,
        }
    }

    /// The super constructor's call, first in a class's initializer: `BOpen::__kz_b_init(this, args)`, or the API
    /// base's state made (`ViewModelImpl::new(args)`). `this` is the object (`self`, `&__kz_v`); the class's
    /// constructor's parameters are in scope.
    pub(crate) fn super_init(&mut self, d: &ClassDecl, this: TokenStream, place: Place, span: Span) -> TokenStream {
        let given = self.classes.super_args.take();
        let Some(mut s) = self.superclass(d) else { return quote!() };
        // ((stage 16) a secondary constructor's `: super(…)`: its arguments)
        if given.is_some() {
            s.args = given;
        }
        let args = s.args.clone().unwrap_or_default();
        match &s.kind {
            SuperKind::Class(r) => {
                let Some(sd) = self.decl_of(r) else { return quote!() };
                if sd.info.shape == Shape::Interface {
                    return quote!();
                }
                if s.args.is_none() && sd.info.inherit != Inherit::Sealed {
                    self.error(s.loc, format!("call `{}`'s constructor: `{}()`", sd.info.kotlin, sd.info.kotlin));
                }
                let params: Vec<Param> = match &sd.ast {
                    ClassAst::Class(c) => {
                        c.primary_constructor.iter().flat_map(|p| p.params.iter().map(|cp| cp.param.clone())).collect()
                    }
                    ClassAst::Object(_) => Vec::new(),
                };
                let binds: HashMap<String, Type> =
                    sd.info.type_params.iter().cloned().zip(type_args_of(&s.ty)).collect();
                // ((stage 16) one made by its secondary constructors: the maker of the one the arguments are for,
                // `open_secondaries`)
                if let ClassAst::Class(sc) = &sd.ast
                    && made_by_secondaries(sc)
                {
                    let chosen = sc.body.members.iter().enumerate().find_map(|(n, m)| match m {
                        Member::Constructor(c)
                            if args.len() <= c.params.len()
                                && args.len() >= c.params.iter().filter(|p| p.default.is_none()).count()
                                && args.iter().zip(&c.params).all(|(a, p)| {
                                    let given = self.peek_ty(&a.value);
                                    let taken = p.ty.as_ref().map(|t| self.ty_of(&substitute(t, &binds)));
                                    match taken {
                                        Some(t) if a.name.is_none() && given != Ty::Unknown && t != Ty::Unknown => {
                                            given.non_null() == t.non_null()
                                                || !(given.is_number() || given == Ty::String)
                                        }
                                        _ => true,
                                    }
                                }) =>
                        {
                            Some((n, c.clone()))
                        }
                        _ => None,
                    });
                    let Some((n, c)) = chosen else {
                        self.error(s.loc, format!("no constructor of `{}` takes these arguments", sd.info.kotlin));
                        return quote!();
                    };
                    let values = self.super_args(&c.params, &args, &binds, s.loc);
                    let a = Ancestor { kind: s.kind.clone(), args: type_args_of(&s.ty) };
                    let tr = self.ancestor_trait(&a, true, span);
                    let make = ident(&format!("__kz_{}_make{n}", type_snake(r)), span);
                    return quote_spanned!(span=> #tr::#make(#this, #(#values),*););
                }
                // (a secondary constructor the arguments are of, when the primary one's parameters aren't: its
                // parameters bound to them, the primary one called with its delegation's arguments)
                let required = params.iter().filter(|p| p.default.is_none()).count();
                // ((WPA-rest) Kotlin's overload by the arguments' types too: `Labeled(n)` of an `Int` the secondary
                // `constructor(n: Int)`, not the primary `(text: String)`)
                let typed = |me: &Self, ps: &[Param]| {
                    args.iter().zip(ps).all(|(a, p)| {
                        let (given, taken) =
                            (me.peek_ty(&a.value), p.ty.as_ref().map(|t| me.ty_of(&substitute(t, &binds))));
                        match taken {
                            Some(t) if a.name.is_none() && given != Ty::Unknown && t != Ty::Unknown => {
                                given.non_null() == t.non_null() || !(given.is_number() || given == Ty::String)
                            }
                            _ => true,
                        }
                    })
                };
                let fits = args.len() >= required && args.len() <= params.len() && typed(self, &params);
                let secondary = members_of_ast(&sd.ast).iter().find_map(|m| match m {
                    Member::Constructor(c)
                        if !fits
                            && c.params.len() == args.len()
                            && c.delegation.as_ref().is_some_and(|d| !d.to_super)
                            && typed(self, &c.params) =>
                    {
                        Some(c.clone())
                    }
                    _ => None,
                });
                // ((WPA-rest) its body run after the primary one's initializer, the object `self`)
                let by_self = this.to_string() == "self";
                // ((stage 14 FINAL-T) a data class's value being made, `&__kz_v`: the body's `this`, its members
                // the base's through it)
                let value_name = this.to_string().trim_start_matches('&').trim().to_string();
                // ((stage 16) another place of the object, an expression: bound first, the body's `this` that)
                let named = value_name.chars().all(|ch| ch.is_alphanumeric() || ch == '_');
                let (value_name, bound) = if by_self || named {
                    (value_name, quote!())
                } else {
                    ("__kz_base_this".to_string(), quote_spanned!(span=> let __kz_base_this = #this;))
                };
                let by_value = !by_self;
                let mut body = quote!();
                let (lets, values) = match secondary {
                    Some(c) => {
                        let given = self.super_args(&c.params, &args, &binds, s.loc);
                        self.push_scope();
                        let mut lets = vec![bound];
                        for (p, v) in c.params.iter().zip(given) {
                            let rust = snake(&p.name.name);
                            let i = self.name_ident(&rust, p.name.loc);
                            let t =
                                p.ty.as_ref()
                                    .map(|t| self.rust_type(&substitute(t, &binds), TypePos::Value))
                                    .unwrap_or_default();
                            let ty = p.ty.as_ref().map(|t| self.ty_of(&substitute(t, &binds))).unwrap_or(Ty::Unknown);
                            self.declare_at(&p.name, rust, LocalKind::Val, ty);
                            lets.push(quote_spanned!(span=> let #i: #t = #v;));
                        }
                        let dargs = c.delegation.as_ref().map(|d| d.args.clone()).unwrap_or_default();
                        let values = self.super_args(&params, &dargs, &binds, s.loc);
                        if let Some(b) = &c.body
                            && by_self
                        {
                            let inner = self.block_inner(b, stmt::Tail::Unit);
                            body = quote_spanned!(span=> #inner);
                        } else if let Some(b) = &c.body
                            && by_value
                        {
                            let params: Vec<Ty> = index::generics(&d.info.rust)
                                .unwrap_or_default()
                                .iter()
                                .map(|p| Ty::named(p))
                                .collect();
                            self.receivers.push(ImplicitReceiver {
                                rust: value_name.clone(),
                                ty: d.info.rust.clone(),
                                value: Ty::Named(d.info.rust.clone(), params),
                                labels: vec![sd.info.kotlin.rsplit('.').next().unwrap_or_default().to_string()],
                                depth: 0,
                                by_ref: false,
                                by_mut: false,
                                owned_used: Default::default(),
                            });
                            let inner = self.block_inner(b, stmt::Tail::Unit);
                            self.receivers.pop();
                            body = quote_spanned!(span=> #inner);
                        }
                        self.pop_scope();
                        (lets, values)
                    }
                    None => (Vec::new(), self.super_args(&params, &args, &binds, s.loc)),
                };
                let a = Ancestor { kind: s.kind.clone(), args: type_args_of(&s.ty) };
                let tr = self.ancestor_trait(&a, true, span);
                let init = ident(&format!("__kz_{}_init", type_snake(r)), span);
                if lets.is_empty() {
                    quote_spanned!(span=> #tr::#init(#this, #(#values),*);)
                } else {
                    quote_spanned!(span=> { #(#lets)* #tr::#init(#this, #(#values),*); #body })
                }
            }
            SuperKind::Base(b) => {
                let Some((_, state)) = base_state(*b) else { return quote!() };
                let st: TokenStream = respan(state.parse().unwrap_or_else(|_| quote!(_)), span);
                let vals: Vec<TokenStream> = args.iter().map(|a| self.value(&a.value)).collect();
                let path = match place {
                    Place::Plain => quote_spanned!(span=> self.__kz_this.__kz_super),
                    Place::Data | Place::Local => quote_spanned!(span=> (#this).__kz_super),
                    Place::Object => quote_spanned!(span=> Self::__kz_state().__kz_super),
                    Place::Trait => {
                        let acc = ident(&format!("__kz_{}", type_snake(&d.info.rust)), span);
                        quote_spanned!(span=> self.#acc().__kz_super)
                    }
                    Place::Enum => return quote!(),
                };
                quote_spanned!(span=> #path.init(#st::new(#(#vals),*));)
            }
            _ => quote!(),
        }
    }

    /// (stage 16) An open (abstract, sealed) class without a primary constructor: each secondary constructor `n` the
    /// trait's maker `__kz_x_make{n}(&self, …)` of the object a subclass makes — its superclass's part (`: super(…)`,
    /// else `super()`, `__kz_x_super{n}`) then the class's initializers (`__kz_x_init`), or the constructor it
    /// delegates to (`: this(…)`); then its body (`__kz_x_body{n}`). A subclass's super call is its maker's
    /// (`super_init`), as the class's own objects' are (`open_class_itself`).
    pub(super) fn open_secondaries(
        &mut self,
        d: &ClassDecl,
        c: &Class,
        cx: &MemberCx,
        wc: &TokenStream,
        span: Span,
    ) -> Vec<TokenStream> {
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let snake_name = type_snake(&d.info.rust);
        let init_fn = ident(&format!("__kz_{snake_name}_init"), span);
        let ctors: Vec<(usize, SecondaryConstructor)> = c
            .body
            .members
            .iter()
            .enumerate()
            .filter_map(|(n, m)| match m {
                Member::Constructor(s) => Some((n, (**s).clone())),
                _ => None,
            })
            .collect();
        let mut out = Vec::new();
        for (n, s) in &ctors {
            let make = format_ident!("__kz_{snake_name}_make{n}", span = span);
            let body_fn = format_ident!("__kz_{snake_name}_body{n}", span = span);
            let mut ps = Vec::new();
            let mut names = Vec::new();
            self.fun = FnState::default();
            self.enter_member(cx, &c.name.name, true);
            for p in &s.params {
                let i = self.name_ident(&snake(&p.name.name), p.name.loc);
                let t = p.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
                ps.push(quote_spanned!(span=> #i: #t));
                let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
                names.push(i);
            }
            let lets = self.member_lets(cx, span);
            // (what makes the object before its body)
            let first = match &s.delegation {
                Some(dl) if !dl.to_super => {
                    // (`: this(…)`: the other constructor's maker, of its arguments)
                    let target = ctors.iter().find(|(m, t)| {
                        m != n
                            && dl.args.len() <= t.params.len()
                            && dl.args.len() >= t.params.iter().filter(|p| p.default.is_none()).count()
                    });
                    match target {
                        Some((m, t)) => {
                            let values = self.super_args(&t.params, &dl.args, &HashMap::new(), dl.loc);
                            let other = format_ident!("__kz_{snake_name}_make{m}", span = span);
                            quote_spanned!(span=> self.#other(#(#values),*);)
                        }
                        None => {
                            self.error(dl.loc, "no constructor of the class takes these arguments");
                            quote!()
                        }
                    }
                }
                _ => {
                    self.classes.super_args = Some(s.delegation.as_ref().map(|dl| dl.args.clone()).unwrap_or_default());
                    let init = self.super_init(d, quote_spanned!(span=> self), Place::Trait, span);
                    self.classes.super_args = None;
                    quote_spanned!(span=> #init self.#init_fn();)
                }
            };
            let body = match &s.body {
                Some(b) => {
                    let b = self.fn_block(b, true);
                    quote_spanned!(span=> #rt::named_args!(#kz_types { #b }))
                }
                None => quote!(),
            };
            out.push(quote_spanned! {span=>
                #[doc(hidden)]
                #[allow(unused_variables)]
                fn #make(&self, #(#ps),*) #wc {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #rt::named_args!(#kz_types { #first });
                    self.#body_fn(#(::core::clone::Clone::clone(&#names)),*);
                }
                #[doc(hidden)]
                #[allow(unused_variables)]
                fn #body_fn(&self, #(#ps),*) #wc {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #body
                }
            });
        }
        out
    }

    /// The values of a super constructor's call, in its parameters' order: as given (by place or name), the others
    /// their defaults.
    pub(super) fn super_args(
        &mut self,
        params: &[Param],
        args: &[Arg],
        binds: &HashMap<String, Type>,
        loc: Loc,
    ) -> Vec<TokenStream> {
        let mut out = Vec::new();
        for (k, p) in params.iter().enumerate() {
            let given = args
                .iter()
                .find(|a| a.name.as_ref().is_some_and(|n| n.name == p.name.name))
                .or_else(|| args.iter().take_while(|a| a.name.is_none()).nth(k));
            let ty = p.ty.as_ref().map(|t| self.ty_of(&substitute(t, binds))).unwrap_or(Ty::Unknown);
            let want = expr::Want { some: ty.is_nullable(), ..Default::default() };
            match given.map(|a| &a.value).or(p.default.as_ref()) {
                Some(e) => {
                    let v = self.value_want(e, want);
                    let span = self.span(e.loc);
                    out.push(if ty == Ty::String { quote_spanned!(span=> ::std::string::String::from(#v)) } else { v });
                }
                None => {
                    self.error(loc, format!("give the super constructor's `{}`", p.name.name));
                    out.push(quote!(::core::unreachable!()));
                }
            }
        }
        out
    }

    /// `super.f(…)` in a class's member: the nearest base class's body of `f` (its hidden method), or an
    /// interface's default (`super<I>.f()` naming it). (`call`: a function called, `super.f()`, not a property read,
    /// `super.f` — (stage 17 K11) a function beside a property of its name is named as an overload is.)
    pub(crate) fn super_call(
        &mut self,
        ty: Option<&Type>,
        label: Option<&Ident>,
        name: &Ident,
        args: &[Arg],
        call: bool,
        loc: Loc,
    ) -> expr::Out {
        let span = self.span(loc);
        // ((stage 16 K3) `super@Outer.f()` in an inner class: the outer object's superclass's `f`, on it)
        let labeled = label.and_then(|l| {
            self.receivers.iter().rev().find(|r| r.rust != "self" && r.labels.contains(&l.name)).cloned()
        });
        let (owner, this) = match labeled {
            Some(r) => {
                let r = self.use_receiver(&r);
                let i = ident(&r.rust, span);
                (Some(r.ty.clone()), quote_spanned!(span=> &#i))
            }
            None => (
                self.receivers.iter().rev().find(|r| r.rust == "self").map(|r| r.ty.clone()),
                quote_spanned!(span=> self),
            ),
        };
        let Some(owner) = owner else {
            return expr::Out::plain(self.error_ts(loc, "`super` is a class's member's"), Ty::Unknown);
        };
        // (the class whose member this is: by its Rust name, or its members' trait's)
        let d = self
            .classes
            .decls
            .iter()
            .find(|d| d.info.rust == owner || d.info.members_trait().as_deref() == Some(owner.as_str()))
            .cloned();
        let Some(d) = d else {
            return expr::Out::plain(self.error_ts(loc, "`super` here: no class around it"), Ty::Unknown);
        };
        // ((stage 17 K9) `Any`'s members a base class overrides, `super.toString()`: by their Rust names beside Rust's
        // own, `member_rust_name`)
        let rust = match (name.name.as_str(), args.len()) {
            ("toString", 0) => "to_string_kt".to_string(),
            ("equals", 1) => "equals_kt".to_string(),
            ("hashCode", 0) => "hash_code_kt".to_string(),
            _ => snake(&name.name),
        };
        let mut candidates: Vec<Ancestor> = Vec::new();
        if let Some(t) = ty.and_then(|t| t.simple_name())
            && let Some(k) = self.super_kind(&t)
        {
            candidates.extend(self.ancestors(&d).into_iter().filter(|a| a.kind == k));
        } else {
            candidates.extend(self.ancestors(&d));
        }
        for a in candidates {
            let Some(ad) = self.ancestor_decl(&a) else { continue };
            let sigs = self.trait_sigs(&ad, &a.args);
            let tname = ad.info.members_trait().unwrap_or_default();
            // (a function's own Rust name in that class: an overload's, or one beside a property of its name)
            let rust = match (call, &ad.ast) {
                (true, ClassAst::Class(k)) if rust == snake(&name.name) => {
                    let fs: Vec<&Function> = k
                        .body
                        .members
                        .iter()
                        .filter_map(|m| match m {
                            Member::Decl(Decl::Function(g)) if g.name.name == name.name && g.receiver.is_none() => {
                                Some(&**g)
                            }
                            _ => None,
                        })
                        .collect();
                    let f = fs.iter().find(|g| g.params.len() == args.len()).or(fs.first());
                    match f {
                        Some(f) => self.member_fn_rust(&ad.info.rust, f),
                        None => rust.clone(),
                    }
                }
                _ => rust.clone(),
            };
            let hidden = Self::hidden_name(&tname, &rust);
            let Some(s) = sigs.iter().find(|s| s.rust == hidden).cloned() else {
                // ((stage 17 K11) a generic function's body: its hidden method of the class's extension trait
                // (`trait_function`), Rust inferring the function's type arguments)
                let generic = members_of_ast(&ad.ast).iter().find_map(|m| match m {
                    Member::Decl(Decl::Function(g))
                        if call
                            && g.name.name == name.name
                            && g.params.len() == args.len()
                            && !g.type_params.is_empty()
                            && g.body.is_some()
                            && g.receiver.is_none() =>
                    {
                        Some((**g).clone())
                    }
                    _ => None,
                });
                let Some(g) = generic else { continue };
                if tname.is_empty() {
                    continue;
                }
                let h = ident(&Self::hidden_name(&tname, &self.member_fn_rust(&ad.info.rust, &g)), span);
                let ext = format_ident!("{tname}Ext", span = span);
                let targs: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
                let path = if targs.is_empty() {
                    quote_spanned!(span=> #ext)
                } else {
                    quote_spanned!(span=> #ext::<#(#targs),*>)
                };
                let vals: Vec<TokenStream> = args
                    .iter()
                    .map(|x| self.value_want(&x.value, expr::Want { str_ok: false, ..Default::default() }))
                    .collect();
                let ret = g.result.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                return expr::Out::plain(quote_spanned!(span=> #path::#h(#this, #(#vals),*)), ret);
            };
            let path = self.ancestor_trait(&a, true, span);
            let h = ident(&hidden, span);
            let vals: Vec<TokenStream> = args
                .iter()
                .map(|x| self.value_want(&x.value, expr::Want { str_ok: false, ..Default::default() }))
                .collect();
            // ((stage 17 K9) `Any`'s members: their types, whatever the override writes)
            let ret = match rust.as_str() {
                "to_string_kt" => Ty::String,
                "hash_code_kt" => Ty::Int,
                "equals_kt" => Ty::Bool,
                _ => s.ret.as_ref().map(|r| Ty::from_rust(&r.to_string())).unwrap_or(Ty::Unit),
            };
            let ts = quote_spanned!(span=> #path::#h(#this, #(#vals),*));
            let ts = if s.suspend {
                let a = self.awaited(Some(&name.name), loc);
                quote_spanned!(span=> #ts #a)
            } else {
                ts
            };
            return expr::Out::plain(ts, ret);
        }
        // ((stage 14 FINAL-T) an API interface's default, `super.metadata` of a `Scene`: the trait's hidden
        // `__kz_super_metadata` — what its provided method calls —, the object its own class's)
        for a in self.ancestors(&d) {
            let SuperKind::Api(t) = &a.kind else { continue };
            let Some(item) = index::lookup(&name.name)
                .iter()
                .find(|i| i.via == t.as_str() && i.kind == index::Kind::Method && i.params.len() == args.len())
            else {
                continue;
            };
            let path = self.ancestor_trait(&a, true, span);
            let h = format_ident!("__kz_super_{}", item.rust, span = span);
            let vals: Vec<TokenStream> = args
                .iter()
                .map(|x| self.value_want(&x.value, expr::Want { str_ok: false, ..Default::default() }))
                .collect();
            let _ = rust;
            return expr::Out::plain(quote_spanned!(span=> #path::#h(#this, #(#vals),*)), Ty::from_rust(item.ret));
        }
        expr::Out::plain(
            self.error_ts(
                name.loc,
                &format!("`super.{}`: no base class or interface above has a body of it", name.name),
            ),
            Ty::Unknown,
        )
    }
}
