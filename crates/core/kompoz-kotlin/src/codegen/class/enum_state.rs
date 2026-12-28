//! (stage 16) An enum class with state of its own: `var` properties (the constructor's or the body's), stored body
//! properties (made once per entry, as Kotlin's), `init` blocks, secondary constructors, entry bodies with properties
//! or `init` blocks of their own.
//!
//! The entries stay the `Copy` Rust enum (their identity); their state is a table of one object per entry
//! (`__KzE`: cells, as a plain class's), the thread's, made at the enum's first use as Kotlin's enum class is
//! initialized: each entry in order, its arguments evaluated as written, the constructor they choose run (the
//! primary one's properties, then the body's initializers and `init` blocks in order; a secondary one after the
//! constructor it delegates to), then the entry body's own properties and `init` blocks. A property an entry
//! overrides is the enum's `match` of the entries (the entry's value, else the class's, kept as `__kz_super_x`).
//! An entry's own members (Kotlin's anonymous class's, seen only in its body) are the enum's under hidden names
//! (`__kz_plus_count`), the entry body's uses of them written so.

use super::rewrite;
use super::*;
use std::collections::HashSet;

/// A property with a value the class (or the entry) keeps: an initializer, a delegate, `lateinit`, or a `var`.
pub(super) fn stored(p: &Property) -> bool {
    !getter_only(p) && !abstract_property(p)
}

/// `val x get() = …`: computed by its getter, no field.
pub(super) fn getter_only(p: &Property) -> bool {
    p.getter.as_ref().is_some_and(|g| g.body.is_some())
        && matches!(p.init, PropertyInit::None)
        && !p.is_var()
        && p.setter.is_none()
}

/// `abstract val x: T`: no value, no accessor body.
pub(super) fn abstract_property(p: &Property) -> bool {
    matches!(p.init, PropertyInit::None)
        && p.getter.as_ref().is_none_or(|g| g.body.is_none())
        && p.setter.as_ref().is_none_or(|s| s.body.is_none())
        && !p.modifiers.has(ModifierKind::Lateinit)
}

/// The hidden name of a property the entries override, the class's own value of it.
pub(super) fn super_name(name: &str) -> String {
    format!("__kz_super_{}", snake(name))
}

/// An entry's own members (not overrides) by their hidden names: its properties', its functions' — `_0` after a
/// function's beside a property of its name (stage 17 K11: `val hop` is `__kz_jump_hop`, `fun hop()`
/// `__kz_jump_hop_0`).
fn own_renames(e: &EnumEntry) -> rewrite::Renames {
    let members = || e.body.iter().flat_map(|b| &b.members);
    let property_named = |name: &str| {
        members().any(|m| matches!(m, Member::Decl(Decl::Property(p)) if matches!(&p.binding, Binding::Name(n) if n.name == name)))
    };
    let mut out = rewrite::Renames::default();
    for m in members() {
        match m {
            Member::Decl(Decl::Function(f)) if !super::super::hierarchy::is_override(&f.modifiers) => {
                let name = &f.name.name;
                let hidden = entry_own_name(&e.name.name, name);
                let hidden = if property_named(name) { format!("{hidden}_0") } else { hidden };
                out.functions.insert(name.clone(), hidden);
            }
            Member::Decl(Decl::Property(p)) if !super::super::hierarchy::is_override(&p.modifiers) => {
                let Binding::Name(n) = &p.binding else { continue };
                out.properties.insert(n.name.clone(), entry_own_name(&e.name.name, &n.name));
            }
            _ => {}
        }
    }
    out
}

/// The class with its entries' own members under their hidden names (declarations and uses in the entry's body).
pub(super) fn renamed_entries(c: &Class) -> Class {
    let mut c = c.clone();
    for e in &mut c.enum_entries {
        let renames = own_renames(e);
        let Some(b) = &mut e.body else { continue };
        rewrite::rename_members(b, &renames);
        for m in &mut b.members {
            match m {
                Member::Decl(Decl::Function(f)) if !super::super::hierarchy::is_override(&f.modifiers) => {
                    if let Some(r) = renames.functions.get(&f.name.name) {
                        f.name.name = r.clone();
                    }
                }
                Member::Decl(Decl::Property(p)) if !super::super::hierarchy::is_override(&p.modifiers) => {
                    if let Binding::Name(n) = &mut p.binding
                        && let Some(r) = renames.properties.get(&n.name)
                    {
                        n.name = r.clone();
                    }
                }
                _ => {}
            }
        }
    }
    c
}

/// The names of the properties (the constructor's and the body's) some entry overrides with a stored value or which
/// are `var`s overridden: their class value is `__kz_super_x`.
pub(super) fn overridden_stored(c: &Class) -> HashSet<String> {
    let mut out = HashSet::new();
    for e in &c.enum_entries {
        for m in e.body.iter().flat_map(|b| &b.members) {
            if let Member::Decl(Decl::Property(p)) = m
                && super::super::hierarchy::is_override(&p.modifiers)
                && let Binding::Name(n) = &p.binding
            {
                out.insert(n.name.clone());
            }
        }
    }
    // (only those the class keeps a value of; a getter-only or abstract one has none)
    let ctor: HashSet<String> = c
        .primary_constructor
        .iter()
        .flat_map(|p| &p.params)
        .filter(|cp| cp.property.is_some())
        .map(|cp| cp.param.name.name.clone())
        .collect();
    let body: HashSet<String> = c
        .body
        .members
        .iter()
        .filter_map(|m| match m {
            Member::Decl(Decl::Property(p)) if stored(p) => match &p.binding {
                Binding::Name(n) => Some(n.name.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    out.retain(|n| ctor.contains(n) || body.contains(n));
    out
}

/// Whether an enum class has state of its own (see the module's doc); without, its entries are values alone.
pub(super) fn needs_state(c: &Class) -> bool {
    let ctor_var = c.primary_constructor.iter().flat_map(|p| &p.params).any(|cp| cp.property == Some(Mutability::Var));
    let body = c.body.members.iter().any(|m| match m {
        Member::Init(_) | Member::Constructor(_) => true,
        Member::Decl(Decl::Property(p)) => stored(p),
        _ => false,
    });
    let entries = c.enum_entries.iter().flat_map(|e| e.body.iter().flat_map(|b| &b.members)).any(|m| match m {
        Member::Init(_) => true,
        Member::Decl(Decl::Property(p)) => stored(p),
        _ => false,
    });
    ctor_var || body || entries
}

/// Whether a value of type `arg` may be given to a parameter of type `param` (as far as the types are known).
fn fits(arg: &Ty, param: &Ty) -> bool {
    if arg.is_vague() || param.is_vague() || arg == param {
        return true;
    }
    let p = param.non_null();
    let a = arg.non_null();
    if a == p || (param.is_nullable() && a == p) {
        return true;
    }
    // (an integer literal is a `Long` where one is wanted, Kotlin's; the other numbers aren't converted)
    matches!((&a, &p), (Ty::Int, Ty::Long | Ty::OtherInt(_))) || matches!((&a, &p), (Ty::Named(..), Ty::Named(..)))
}

/// What the state of a stateful enum is made of.
pub(super) struct EnumState {
    /// The state's struct, the table, the initializers (beside the enum).
    pub(super) items: TokenStream,
    /// The accessors of its properties (the enum's first `impl`).
    pub(super) accessors: Vec<TokenStream>,
    /// What reads the table first (the entries' own functions: Kotlin's enum class initialized at their use).
    pub(super) touch: TokenStream,
}

/// A constructor an entry's arguments (or a `this(…)` delegation) may choose.
struct Ctor {
    params: Vec<Param>,
    /// `self.__kz_init`, `self.__kz_ctor2`.
    callee: TokenStream,
    /// Its index among the class's members (none: the primary one).
    member: Option<usize>,
}

impl Gen<'_, '_> {
    /// The constructors of an enum class: its primary one (no parameters where none is written), its secondary ones.
    fn enum_ctors(&self, c: &Class, span: Span) -> Vec<Ctor> {
        let mut out = vec![Ctor {
            params: c.primary_constructor.iter().flat_map(|p| &p.params).map(|cp| cp.param.clone()).collect(),
            callee: quote_spanned!(span=> self.__kz_init),
            member: None,
        }];
        for (n, m) in c.body.members.iter().enumerate() {
            if let Member::Constructor(s) = m {
                let f = format_ident!("__kz_ctor{n}", span = span);
                out.push(Ctor { params: s.params.clone(), callee: quote_spanned!(span=> self.#f), member: Some(n) });
            }
        }
        out
    }

    /// Which parameter each argument goes to (named, else in order), if they fit those parameters: every
    /// parameter given or defaulted, the arguments' types the parameters'. How many types are the parameters'
    /// exactly (the most specific constructor is chosen).
    fn enum_binding(&mut self, params: &[Param], args: &[Arg]) -> Option<(Vec<usize>, usize)> {
        let mut to = Vec::new();
        let mut given = vec![false; params.len()];
        let mut next = 0;
        for a in args {
            let k = match &a.name {
                Some(n) => params.iter().position(|p| p.name.name == n.name)?,
                None => {
                    let k = next;
                    next += 1;
                    k
                }
            };
            if k >= params.len() || given[k] {
                return None;
            }
            given[k] = true;
            to.push(k);
        }
        if params.iter().zip(&given).any(|(p, g)| !g && p.default.is_none()) {
            return None;
        }
        let mut exact = 0;
        for (a, k) in args.iter().zip(&to) {
            let from = self.peek_ty(&a.value);
            let pt = params[*k].ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            if !fits(&from, &pt) {
                return None;
            }
            if from == pt {
                exact += 1;
            }
        }
        Some((to, exact))
    }

    /// The call of the constructor `args` choose (Kotlin's overload resolution as far as names, count and types
    /// tell; the most specific): its arguments evaluated in their written order, then the parameters bound in
    /// theirs (a default seeing the parameters before it).
    fn enum_ctor_call(
        &mut self,
        ctors: &[Ctor],
        except: Option<usize>,
        args: &[Arg],
        class: &str,
        loc: Loc,
    ) -> TokenStream {
        let span = self.span(loc);
        let mut best: Option<(usize, Vec<usize>, usize)> = None;
        for (i, c) in ctors.iter().enumerate() {
            if except.is_some() && c.member == except {
                continue;
            }
            if let Some((to, exact)) = self.enum_binding(&c.params.clone(), args)
                && best.as_ref().is_none_or(|(_, _, e)| exact > *e)
            {
                best = Some((i, to, exact));
            }
        }
        let Some((i, to, _)) = best else {
            self.error(loc, format!("no constructor of `{class}` takes these arguments"));
            return quote_spanned!(span=> ::core::unreachable!());
        };
        let ctor = &ctors[i];
        let params = ctor.params.clone();
        self.push_scope();
        let mut lets = Vec::new();
        let mut temps: Vec<Option<proc_macro2::Ident>> = vec![None; params.len()];
        for (j, (a, k)) in args.iter().zip(&to).enumerate() {
            let p = &params[*k];
            let (pty, t) = match &p.ty {
                Some(t) => (self.ty_of(t), self.rust_type(t, TypePos::Value)),
                None => (Ty::Unknown, quote_spanned!(span=> _)),
            };
            let v = self.enum_arg_value(&a.value, &pty, span);
            let tmp = format_ident!("__kz_arg{j}", span = span);
            lets.push(quote_spanned!(span=> let #tmp: #t = #v;));
            temps[*k] = Some(tmp);
        }
        let mut names = Vec::new();
        for (k, p) in params.iter().enumerate() {
            let (pty, t) = match &p.ty {
                Some(t) => (self.ty_of(t), self.rust_type(t, TypePos::Value)),
                None => (Ty::Unknown, quote_spanned!(span=> _)),
            };
            let rust = snake(&p.name.name);
            let i = self.name_ident(&rust, p.name.loc);
            let v = match (&temps[k], &p.default) {
                (Some(tmp), _) => quote_spanned!(span=> #tmp),
                (None, Some(d)) => self.enum_arg_value(&d.clone(), &pty, span),
                (None, None) => quote_spanned!(span=> ::core::unreachable!()),
            };
            lets.push(quote_spanned!(span=> #[allow(unused_variables)] let #i: #t = #v;));
            self.declare_at(&p.name, rust, LocalKind::Param, pty);
            names.push(i);
        }
        self.pop_scope();
        let callee = &ctor.callee;
        quote_spanned!(span=> { #(#lets)* #callee(#(#names),*); })
    }

    /// An argument's value for a parameter of `ty`.
    fn enum_arg_value(&mut self, e: &Expr, ty: &Ty, span: Span) -> TokenStream {
        let want = super::super::expr::Want { some: ty.is_nullable(), ..Default::default() };
        let from = self.peek_ty(e);
        let v = self.expecting(e, ty, |g| g.value_want(e, want));
        let v = self.coerce(v, &from, ty, span);
        if *ty == Ty::String { quote_spanned!(span=> ::std::string::String::from(#v)) } else { v }
    }

    /// The state of an enum class that has some (see the module's doc). `overridden`: its stored properties some
    /// entry overrides (their class's values `__kz_super_x`).
    pub(super) fn enum_state(
        &mut self,
        c: &Class,
        d: &ClassDecl,
        cx: &MemberCx,
        overridden: &HashSet<String>,
    ) -> EnumState {
        let span = self.span(c.loc);
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let name = ident(&d.info.rust, span);
        let state_ty = format_ident!("__Kz{}", d.info.rust, span = span);
        let place = quote_spanned!(span=> self.__kz_state());
        let class = c.name.name.clone();
        let mut fields = Vec::new();
        let mut empties = Vec::new();
        let mut accessors = Vec::new();
        let mut items = Vec::new();

        // The primary constructor: its properties' cells, then the body's initializers and `init` blocks in order.
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        self.fun = FnState::default();
        self.enter_member(cx, &class, true);
        let mut value_params = Vec::new();
        let mut init = Vec::new();
        for cp in &params {
            let pspan = self.span(cp.param.loc);
            let rust = snake(&cp.param.name.name);
            let i = self.name_ident(&rust, cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            value_params.push(quote_spanned!(pspan=> #i: #t));
            self.declare_at(&cp.param.name, rust, LocalKind::Param, ty.clone());
            let Some(m) = cp.property else { continue };
            let var = m == Mutability::Var;
            let field = if overridden.contains(&cp.param.name.name) {
                ident(&super_name(&cp.param.name.name), pspan)
            } else {
                i.clone()
            };
            let fvis = self.member_vis(&cp.param.modifiers, cp.param.loc);
            fields.push(self.cell_field(&field, &t, var, pspan));
            empties.push(self.cell_empty(&field, var, pspan));
            accessors.push(self.cell_accessors(&field, &t, var, &fvis, place.clone(), pspan));
            let v = if self.copied(&ty) {
                quote_spanned!(pspan=> #i)
            } else {
                quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i))
            };
            let put = if var { quote_spanned!(pspan=> set) } else { quote_spanned!(pspan=> init) };
            init.push(quote_spanned!(pspan=> #place.#field.#put(#v);));
        }
        for m in &c.body.members {
            match m {
                Member::Init(b) => {
                    let s = self.braced(b, super::super::stmt::Tail::Unit);
                    init.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) if stored(p) => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let mut q = (**p).clone();
                    if overridden.contains(&n.name) {
                        q.binding = Binding::Name(Ident { name: super_name(&n.name), ..n.clone() });
                        q.modifiers.list.retain(|m| m.kind != ModifierKind::Open);
                    }
                    if let Some((f, e, g, i)) = self.cell_property(&q, cx, place.clone()) {
                        fields.push(f);
                        empties.push(e);
                        accessors.push(g);
                        init.extend(i);
                    }
                    // (its name a member's from here on: the property, Kotlin's `this.x`)
                }
                _ => {}
            }
        }
        let lets = self.member_lets(cx, span);
        items.push(quote_spanned! {span=>
            #[doc(hidden)]
            #[allow(unused_variables, clippy::too_many_arguments)]
            fn __kz_init(self, #(#value_params),*) {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #lets
                #rt::named_args!(#kz_types { #(#init)* })
            }
        });

        // Secondary constructors: the constructor each delegates to (`this(…)`), then its body.
        let ctors = self.enum_ctors(c, span);
        for (n, m) in c.body.members.iter().enumerate() {
            let Member::Constructor(s) = m else { continue };
            let sspan = self.span(s.loc);
            let f = format_ident!("__kz_ctor{n}", span = sspan);
            self.fun = FnState::default();
            self.enter_member(cx, &class, true);
            let mut ps = Vec::new();
            for p in &s.params {
                let rust = snake(&p.name.name);
                let i = self.name_ident(&rust, p.name.loc);
                let t = p.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
                let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                ps.push(quote_spanned!(sspan=> #i: #t));
                self.declare_at(&p.name, rust, LocalKind::Param, ty);
            }
            let delegated = match &s.delegation {
                Some(dl) if dl.to_super => {
                    self.error(
                        dl.loc,
                        "an enum class's constructor can't call `super` (Kotlin's rule): it delegates to `this(…)`",
                    );
                    quote!()
                }
                Some(dl) => self.enum_ctor_call(&ctors, Some(n), &dl.args.clone(), &class, dl.loc),
                // (none written: the primary constructor, which then takes nothing — Kotlin's "primary constructor
                // call expected" otherwise)
                None if params.is_empty() => quote_spanned!(sspan=> self.__kz_init();),
                None => {
                    self.error(
                        s.loc,
                        "a secondary constructor delegates to the primary one, `: this(…)` (Kotlin's rule)",
                    );
                    quote!()
                }
            };
            let body = match &s.body {
                Some(b) => self.fn_block(b, true),
                None => quote!(),
            };
            let lets = self.member_lets(cx, sspan);
            items.push(quote_spanned! {sspan=>
                #[doc(hidden)]
                #[allow(unused_variables, clippy::too_many_arguments)]
                fn #f(self, #(#ps),*) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #delegated
                    #rt::named_args!(#kz_types { #body })
                }
            });
        }

        // Each entry: its constructor's call, then its body's own properties and `init` blocks in order.
        let mut makes = Vec::new();
        for (k, e) in c.enum_entries.iter().enumerate() {
            let espan = self.span(e.loc);
            let v = self.name_ident(&e.name.name, e.name.loc);
            let f = format_ident!("__kz_entry{k}", span = espan);
            self.fun = FnState::default();
            // (the arguments see no `this`: Kotlin's are evaluated before the entry is)
            self.enter_member(cx, &class, false);
            let call = self.enum_ctor_call(&ctors, None, &e.args, &class, e.loc);
            self.enter_member(cx, &e.name.name, true);
            let mut own = Vec::new();
            for m in e.body.iter().flat_map(|b| &b.members) {
                match m {
                    Member::Init(b) => {
                        let s = self.braced(b, super::super::stmt::Tail::Unit);
                        own.push(quote_spanned!(espan=> #s));
                    }
                    Member::Decl(Decl::Property(p)) if stored(p) => {
                        let Binding::Name(n) = &p.binding else { continue };
                        let mut q = (**p).clone();
                        if super::super::hierarchy::is_override(&p.modifiers) {
                            q.binding =
                                Binding::Name(Ident { name: entry_own_name(&e.name.name, &n.name), ..n.clone() });
                            q.modifiers.list.retain(|m| m.kind != ModifierKind::Override);
                            // (its type the class's where the override doesn't write one)
                            if q.ty.is_none() {
                                q.ty = self.enum_property_type(c, &n.name);
                            }
                        }
                        if let Some((fd, em, g, i)) = self.cell_property(&q, cx, place.clone()) {
                            fields.push(fd);
                            empties.push(em);
                            accessors.push(g);
                            own.extend(i);
                        }
                    }
                    _ => {}
                }
            }
            let lets = self.member_lets(cx, espan);
            items.push(quote_spanned! {espan=>
                #[doc(hidden)]
                fn #f(self) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #rt::named_args!(#kz_types { #call #(#own)* })
                }
            });
            makes.push(quote_spanned!(espan=> #name::#v.#f();));
        }
        let fields: Vec<TokenStream> = fields.into_iter().filter(|f| !f.is_empty()).collect();
        let empties: Vec<TokenStream> = empties.into_iter().filter(|f| !f.is_empty()).collect();
        let n = c.enum_entries.len();
        let each = (0..n).map(|_| quote_spanned!(span=> #state_ty { #(#empties),* }));
        let vis = self.class_vis(&c.modifiers, c.loc);
        let allow = class_allow(span);
        let state = quote_spanned! {span=>
            #allow
            #[doc(hidden)]
            #vis struct #state_ty { #(#fields),* }
        };
        items.push(quote_spanned! {span=>
            /// (The entries' state, made at the enum's first use: each entry's in order.)
            #[doc(hidden)]
            fn __kz_states() -> &'static [#state_ty; #n] {
                #kt::thread_local! {
                    static __KZ_STATES: #kt::KtSingleton<[#state_ty; #n]> = const { #kt::KtSingleton::new() };
                }
                __KZ_STATES.with(|s| s.get(|| [#(#each),*], |_| { #(#makes)* }))
            }
            #[doc(hidden)]
            fn __kz_state(self) -> &'static #state_ty {
                &Self::__kz_states()[self as usize]
            }
        });
        let _ = d;
        EnumState {
            items: quote_spanned!(span=> #state #allow impl #name { #(#items)* }),
            accessors,
            touch: quote_spanned!(span=> let _ = Self::__kz_states();),
        }
    }

    /// The type an enum class gives a property (its constructor's or its body's), as written.
    pub(super) fn enum_property_type(&self, c: &Class, name: &str) -> Option<Type> {
        for cp in c.primary_constructor.iter().flat_map(|p| &p.params) {
            if cp.property.is_some() && cp.param.name.name == name {
                return cp.param.ty.clone();
            }
        }
        c.body.members.iter().find_map(|m| match m {
            Member::Decl(Decl::Property(p)) if matches!(&p.binding, Binding::Name(n) if n.name == name) => {
                p.ty.clone().or_else(|| p.getter.as_ref().and_then(|g| g.ty.clone()))
            }
            _ => None,
        })
    }

    /// The index's items of an enum class's hidden properties: the class's values of the overridden ones, the
    /// entries' own and overriding ones.
    pub(super) fn enum_hidden_items(&mut self, k: &Class, owner: &str, cx: &MemberCx) -> Vec<index::Item> {
        let mut out = Vec::new();
        let overridden = overridden_stored(k);
        let mut push = |me: &mut Self, kotlin: &str, p: Option<&Property>, ty: Option<Type>, var: bool| {
            let text = match (&ty, p) {
                (Some(t), _) => me.value_type_text(t),
                (None, Some(p)) => {
                    let t = me.member_property_ty(p, cx);
                    me.rust_of_ty(&t, Span::call_site()).to_string()
                }
                (None, None) => return,
            };
            let mut it = me.property_item(kotlin, owner, &text, var);
            it.rust = overlay::intern(&snake(kotlin));
            it.receiver = Receiver::Value;
            out.push(it);
        };
        for cp in k.primary_constructor.iter().flat_map(|p| &p.params) {
            if cp.property.is_some() && overridden.contains(&cp.param.name.name) {
                push(
                    self,
                    &super_name(&cp.param.name.name),
                    None,
                    cp.param.ty.clone(),
                    cp.property == Some(Mutability::Var),
                );
            }
        }
        for m in &k.body.members {
            if let Member::Decl(Decl::Property(p)) = m
                && let Binding::Name(n) = &p.binding
                && overridden.contains(&n.name)
            {
                push(self, &super_name(&n.name), Some(p), p.ty.clone(), p.is_var());
            }
        }
        for e in &k.enum_entries {
            for m in e.body.iter().flat_map(|b| &b.members) {
                let Member::Decl(Decl::Property(p)) = m else { continue };
                let Binding::Name(n) = &p.binding else { continue };
                if super::super::hierarchy::is_override(&p.modifiers) {
                    if stored(p) {
                        let ty = p.ty.clone().or_else(|| self.enum_property_type(k, &n.name));
                        push(self, &entry_own_name(&e.name.name, &n.name), Some(p), ty, p.is_var());
                    }
                } else {
                    // (already its hidden name: `renamed_entries`)
                    push(self, &n.name, Some(p), p.ty.clone(), p.is_var());
                }
            }
        }
        out
    }
}
