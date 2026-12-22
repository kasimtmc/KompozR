//! Open, abstract and sealed classes: their state, their members' trait and extension trait, their companion and
//! the class itself.

use super::super::{class, generics, stmt};
use super::*;

impl Gen<'_, '_> {
    /// An open, abstract or sealed class: its state, its members' trait, and the class itself (an open one's
    /// objects; a sealed one's enum of its cases).
    pub(crate) fn open_class(&mut self, d: &ClassDecl) -> TokenStream {
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        // (a generic sealed class's state is its cases' whatever their type arguments, none of its type parameters'
        // values in it; ((stage 14 FINAL-T) one holding its type parameters' values (`sealed class Loaded<out T>(val first: T)`):
        // its state of its cases' arguments, each case of them as they are — a case of `Nothing` or of another type
        // has no `T` to give))
        if d.info.inherit == Inherit::Sealed && !c.type_params.is_empty() && sealed_state_typed(c).is_some() {
            let mut ok = true;
            for (_, case) in self.sealed_cases(&d.info.rust) {
                let m = self.sealed_case_map(&case, &d.info.rust);
                if m.as_ref().is_none_or(|m| m.fixed.iter().any(Option::is_some)) {
                    let loc = self.decl_of(&case).map(|cd| cd.info_loc()).unwrap_or(c.name.loc);
                    self.error(
                        loc,
                        format!(
                            "`{}` holds its type parameters' values: each case gives them its own type parameters (a case of `Nothing` or of another type has none to give)",
                            c.name.name
                        ),
                    );
                    ok = false;
                }
            }
            if !ok {
                return quote!();
            }
        }
        // ((WPA-rest) an exception class others derive from: its state holds the exception's message and cause, its
        // trait has them)
        let c = (**c).clone();
        let info = d.info.clone();
        let span = self.span(c.loc);
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let allow = class::class_allow(span);
        let trait_name = info.members_trait().unwrap_or_default();
        let tname = ident(&trait_name, self.span(c.name.loc));
        let base = ident(&format!("{}Base", info.rust), span);
        let (g_decl, g_use, g_struct) = self.class_generics(d, span);
        let g_base = if self.base_generic(&info.rust) { g_use.clone() } else { quote!() };
        let g_struct = if self.base_generic(&info.rust) { g_struct } else { quote!() };
        let wc = {
            let ctor: Vec<ConstructorParam> = c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect();
            let uses = if info.inherit == Inherit::Sealed {
                self.sealed_uses(&info.rust)
            } else {
                generics::Uses::of_class(&c.body.members, &ctor, info.shape == Shape::Data)
            };
            let bounds = self.type_param_bounds(&c.type_params, &uses, false, span);
            if bounds.is_empty() { quote!() } else { quote_spanned!(span=> where #(#bounds),*) }
        };
        let saved_where = std::mem::replace(&mut self.classes.trait_where, wc.clone());
        let cx = MemberCx {
            owner: trait_name.clone(),
            shape: info.shape,
            companion: info.companion.clone(),
            outers: Vec::new(),
        };
        let sealed_interface = info.shape == Shape::Interface;
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        // The state.
        let mut fields = Vec::new();
        let mut empties = Vec::new();
        let mut items = Vec::new();
        let mut init = Vec::new();
        let place = quote_spanned!(span=> #tname::__kz_base_of(self));
        let _ = &place;
        let acc = ident(&format!("__kz_{}", type_snake(&info.rust)), span);
        let state = quote_spanned!(span=> self.#acc());
        // (the base class's part, within)
        let mut supertraits = Vec::new();
        for s in self.supers_of(d) {
            let a = Ancestor { kind: s.kind.clone(), args: type_args_of(&s.ty) };
            supertraits.push(self.ancestor_trait(&a, false, span));
            if let SuperKind::Base(b) = &s.kind
                && !supertraits.iter().any(|t| t.to_string().contains("KtObject"))
            {
                let _ = b;
                supertraits.push(quote_spanned!(span=> #kt::KtObject));
            }
        }
        if let Some((f, e)) = self.super_field(d, Place::Plain, span) {
            fields.push(f);
            empties.push(e);
        }
        // ((stage 16 K3) a local class's captures, given where it (or a subclass) is constructed)
        if let Some((f, e)) = self.env_field(&info.rust, false, span) {
            fields.push(f);
            empties.push(e);
        }
        let exception_base = self.exception_super(&c).is_some();
        if exception_base {
            fields.push(quote_spanned!(span=> #[doc(hidden)] pub __kz_exception: #kt::KtVal<#kt::Throwable>));
            empties.push(quote_spanned!(span=> __kz_exception: #kt::KtVal::new()));
            items.push(quote_spanned! {span=>
                /// Kotlin's `message`.
                fn message(&self) -> ::core::option::Option<::std::string::String> {
                    #state.__kz_exception.with(|e| e.message())
                }
                /// Kotlin's `cause`.
                fn cause(&self) -> ::core::option::Option<#kt::Throwable> {
                    #state.__kz_exception.with(|e| e.cause())
                }
            });
            // ((stage 14 FINAL-T) the exception a value of the trait is, `e is IllegalStateException` of an
            // `Rc<dyn AppErrorOpen>`: each class's own, Kotlin's class of it — an object expression's its standard
            // class's)
            if let Some((std, _)) = self.exception_super(&c) {
                let std = proc_macro2::Literal::string(&std);
                items.push(quote_spanned! {span=>
                    #[doc(hidden)]
                    fn __kz_throwable(&self) -> #kt::Throwable {
                        #kt::exception(#std, #tname::message(self), #tname::cause(self))
                    }
                });
            }
        }
        let root = self.is_root(d);
        if root && !supertraits.iter().any(|t| t.to_string().contains("KtObject")) {
            supertraits.push(quote_spanned!(span=> #kt::KtObject));
        }
        if !sealed_interface {
            items.push(quote_spanned!(span=> #[doc(hidden)] fn #acc(&self) -> &#base #g_base;));
        }
        // (its constructor's parameters: the initializer's, its properties the state's)
        self.fun = FnState::default();
        self.enter_member(&cx, &c.name.name, true);
        let mut init_params = Vec::new();
        for cp in &params {
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            init_params.push(quote_spanned!(span=> #i: #t));
            let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            self.declare_at(&cp.param.name, snake(&cp.param.name.name), LocalKind::Param, ty.clone());
            if let Some(m) = cp.property {
                let pspan = self.span(cp.param.loc);
                let var = m == Mutability::Var;
                fields.push(self.cell_field(&i, &t, var, pspan));
                empties.push(self.cell_empty(&i, var, pspan));
                // (a value the body's initializers read too: a clone of it held)
                let v = if self.copied(&ty) {
                    quote_spanned!(pspan=> #i)
                } else {
                    quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i))
                };
                init.push(if var {
                    quote_spanned!(pspan=> #state.#i.set(#v);)
                } else {
                    quote_spanned!(pspan=> #state.#i.init(#v);)
                });
                let getter = if is_override(&cp.param.modifiers) {
                    ident(&Self::hidden_name(&trait_name, &snake(&cp.param.name.name)), pspan)
                } else {
                    i.clone()
                };
                items.push(quote_spanned!(pspan=> fn #getter(&self) -> #t #wc { #state.#i.get() }));
                if var {
                    let s = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                    items.push(quote_spanned!(pspan=> fn #s(&self, value: #t) #wc { #state.#i.set(value) }));
                }
            }
        }
        // (the body: its stored properties the state's, initialized in order with the init blocks; functions and
        // getters the trait's)
        let members = c.body.members.clone();
        let mut fns = Vec::new();
        for m in &members {
            match m {
                Member::Init(b) => {
                    // ((stage 17 K7) where the properties declared without a value are given it)
                    self.control.initializing = true;
                    let s = self.braced(b, stmt::Tail::Unit);
                    self.control.initializing = false;
                    init.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) => {
                    let Binding::Name(n) = &p.binding else {
                        self.destructuring_member(p.loc);
                        continue;
                    };
                    // ((stage 17 K7) one declared without a value that isn't `abstract`: the initializers give it
                    // one, Kotlin's rule — a cell of the state, as a stored one)
                    let deferred = self.classes.deferred.contains(&(cx.owner.clone(), n.name.clone()));
                    let abstract_ = !deferred && matches!(p.init, PropertyInit::None) && p.getter.is_none();
                    let getter_only =
                        p.getter.as_ref().is_some_and(|g| g.body.is_some()) && matches!(p.init, PropertyInit::None);
                    if abstract_ || getter_only {
                        fns.push(m.clone());
                        continue;
                    }
                    self.control.initializing = true;
                    let made = self.cell_property(p, &cx, state.clone());
                    self.control.initializing = false;
                    if let Some((f, e, _g, i)) = made {
                        fields.push(f);
                        empties.push(e);
                        init.extend(i);
                        let pspan = self.span(p.loc);
                        let rust = snake(&n.name);
                        let iv = self.name_ident(&rust, n.loc);
                        let ty = self.quiet(|me| me.member_property_ty(p, &cx));
                        let t = match &p.ty {
                            Some(t) => self.rust_type(t, TypePos::Value),
                            None => self.rust_of_ty(&ty, pspan),
                        };
                        let getter = if is_override(&p.modifiers) {
                            ident(&Self::hidden_name(&trait_name, &rust), pspan)
                        } else {
                            iv.clone()
                        };
                        items.push(quote_spanned!(pspan=> fn #getter(&self) -> #t #wc { #state.#iv.get() }));
                        if p.is_var() {
                            let s = format_ident!("set_{}", rust.trim_start_matches("r#"), span = pspan);
                            items.push(quote_spanned!(pspan=> fn #s(&self, value: #t) #wc { #state.#iv.set(value) }));
                        } else if deferred {
                            // (a `val`'s: initializing it, once — what its class's initializers call)
                            let s = format_ident!("set_{}", rust.trim_start_matches("r#"), span = pspan);
                            items.push(quote_spanned!(pspan=>
                                #[doc(hidden)]
                                fn #s(&self, value: #t) #wc { #state.#iv.init(value) }
                            ));
                        }
                    }
                }
                Member::Decl(Decl::Function(_)) => fns.push(m.clone()),
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
                // (a secondary constructor: the open class's own objects' (its class's), and what a subclass's super
                // call `: X(…)` of its parameters goes through — the primary one's arguments of them)
                // ((stage 16) of one without a primary constructor: its makers, `open_secondaries`)
                Member::Constructor(_) => {}
            }
        }
        // ((stage 16) without a primary constructor, made by secondary ones: the superclass's part theirs)
        let by_secondaries = !sealed_interface && made_by_secondaries(&c);
        let super_init =
            if by_secondaries { quote!() } else { self.super_init(d, quote_spanned!(span=> self), Place::Trait, span) };
        // ((WPA-rest) an exception class's: the message and cause its standard class is given, first)
        if let Some((std, args)) = self.exception_super(&c) {
            let args = args.to_vec();
            let ctor = Ident { name: std, backticked: false, loc: c.loc };
            if let Some(made) = self.exception_constructor(&ctor, &args, c.loc) {
                let m = made.ts;
                init.insert(0, quote_spanned!(span=> #state.__kz_exception.init(#m);));
            }
        }
        let lets = self.member_lets(&cx, span);
        let init_fn = ident(&format!("__kz_{}_init", type_snake(&info.rust)), span);
        if !sealed_interface {
            items.push(quote_spanned! {span=>
                #[doc(hidden)]
                fn #init_fn(&self, #(#init_params),*) #wc {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #super_init
                    #rt::named_args!(#kz_types { #(#init)* })
                }
            });
        }
        if by_secondaries {
            items.extend(self.open_secondaries(d, &c, &cx, &wc, span));
        }
        for m in &fns {
            let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
            match m {
                Member::Decl(Decl::Function(f)) => items.extend(self.trait_function(f, &cx, &trait_name)),
                Member::Decl(Decl::Property(p)) => items.extend(self.class_trait_property(p, &cx, &trait_name)),
                _ => {}
            }
            (self.scopes, self.receivers) = saved;
        }
        if root {
            items.push(root_hidden(span, &self.kt(span)));
        }
        items.extend(shared_decl(&c.body.members, &trait_name, &g_use, span));
        let base_struct = if sealed_interface {
            quote!()
        } else {
            quote_spanned! {span=>
                #allow
                #[doc(hidden)]
                #vis struct #base #g_struct { #(#fields),* }
                #allow
                impl #g_struct #base #g_struct {
                    #[doc(hidden)]
                    pub fn __kz_empty() -> Self { #base { #(#empties),* } }
                }
            }
        };
        let tsup = if supertraits.is_empty() {
            quote_spanned!(span=> #kt::KtObject)
        } else {
            quote_spanned!(span=> #(#supertraits)+*)
        };
        self.classes.trait_where = saved_where;
        // ((stage 16) a sealed class with a case held as its shared object: that object's `==`, text, casts)
        let dyn_cases = info.inherit == Inherit::Sealed
            && self.sealed_cases(&info.rust).iter().any(|(_, k)| self.sealed_case_map(k, &info.rust).is_none());
        let dyn_impls = if info.is_dyn() || dyn_cases { self.dyn_impls(d, span) } else { quote!() };
        let ext = self.trait_ext(&trait_name, &c.type_params, &vis, span);
        let rest = match info.inherit {
            Inherit::Open => self.open_class_itself(d, &c),
            Inherit::Sealed => self.sealed_enum(d),
            _ => quote!(),
        };
        let companion =
            if info.inherit != Inherit::Sealed { self.companion_on_dyn(d, &g_decl, &g_use, span) } else { quote!() };
        quote_spanned! {span=>
            #base_struct
            #allow
            #vis trait #tname #g_use: #tsup { #(#items)* }
            #ext
            #dyn_impls
            #companion
            #rest
        }
    }

    /// The extension trait of a trait's generic functions (`TitledExt`), implemented for every value of it.
    pub(super) fn trait_ext(&mut self, t: &str, tps: &[TypeParam], vis: &TokenStream, span: Span) -> TokenStream {
        let items = std::mem::take(&mut self.classes.trait_ext);
        if items.is_empty() {
            return quote!();
        }
        let name = ident(t, span);
        let ext = format_ident!("{t}Ext", span = span);
        let g_use = generic_use(tps, span);
        let inner = g_decl_inner(tps, span);
        let allow = class::class_allow(span);
        quote_spanned! {span=>
            #allow
            #vis trait #ext #g_use: #name #g_use { #(#items)* }
            #allow
            impl<#(#inner,)* __KzS: #name #g_use + ?::core::marker::Sized> #ext #g_use for __KzS {}
        }
    }

    /// `X.Companion` of an abstract class: on its trait object, as an interface's.
    pub(super) fn companion_on_dyn(
        &mut self,
        d: &ClassDecl,
        g_decl: &TokenStream,
        g_use: &TokenStream,
        span: Span,
    ) -> TokenStream {
        let (Some(cc), Some(t)) = (d.info.companion.clone(), d.info.members_trait()) else { return quote!() };
        if d.info.inherit == Inherit::Open {
            // (an open class's companion is its class's: written with it)
            return quote!();
        }
        let ci = ident(&cc, span);
        let tn = ident(&t, span);
        let allow = class::class_allow(span);
        quote_spanned! {span=>
            #allow
            impl #g_decl dyn #tn #g_use {
                #[allow(non_upper_case_globals)]
                pub const Companion: #ci = #ci {};
            }
        }
    }

    /// A property of an open class's trait that has no state: abstract (required) or a getter.
    pub(super) fn class_trait_property(&mut self, p: &Property, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
        let Binding::Name(n) = &p.binding else { return Vec::new() };
        if let Some(g) = &p.getter
            && g.body.is_some()
        {
            let f = getter_function(p, n, g);
            return self.trait_function(&f, cx, owner);
        }
        let Some(t) = &p.ty else {
            return vec![self.error_ts(n.loc, &format!("write `{}`'s type", n.name))];
        };
        let pspan = self.span(p.loc);
        let rust = snake(&n.name);
        let i = self.name_ident(&rust, n.loc);
        let t = self.rust_type(t, TypePos::Value);
        let mut out = vec![quote_spanned!(pspan=> fn #i(&self) -> #t;)];
        if p.is_var() {
            let s = format_ident!("set_{}", rust.trim_start_matches("r#"), span = pspan);
            out.push(quote_spanned!(pspan=> fn #s(&self, value: #t);));
        }
        out
    }

    /// An open class's own objects: the class (a plain one deriving from its trait, adding nothing), its
    /// constructor taking the open class's parameters.
    pub(super) fn open_class_itself(&mut self, d: &ClassDecl, c: &Class) -> TokenStream {
        let params: Vec<ConstructorParam> = c
            .primary_constructor
            .iter()
            .flat_map(|p| p.params.iter())
            .map(|cp| ConstructorParam { property: None, param: cp.param.clone() })
            .collect();
        let args: Vec<Arg> = params
            .iter()
            .map(|cp| Arg {
                name: None,
                spread: false,
                value: Expr { kind: ExprKind::Name(cp.param.name.clone()), loc: cp.param.loc },
                loc: cp.param.loc,
            })
            .collect();
        let self_ty = Type {
            kind: TypeKind::Named(vec![TypeSegment {
                name: c.name.clone(),
                args: c
                    .type_params
                    .iter()
                    .map(|t| TypeArg::Type { variance: None, ty: named_type(&t.name.name, t.loc) })
                    .collect(),
            }]),
            nullable: false,
            annotations: Vec::new(),
            loc: c.name.loc,
        };
        let mut modifiers = c.modifiers.clone();
        modifiers
            .list
            .retain(|m| matches!(m.kind, ModifierKind::Public | ModifierKind::Private | ModifierKind::Internal));
        let synth = Class {
            annotations: c.annotations.clone(),
            modifiers,
            kind: ClassKind::Class,
            name: c.name.clone(),
            type_params: c.type_params.clone(),
            primary_constructor: Some(PrimaryConstructor {
                annotations: Vec::new(),
                modifiers: Modifiers::default(),
                params,
                loc: c.loc,
            }),
            supers: vec![SuperType { ty: self_ty, constructor_args: Some(args), delegate: None, loc: c.loc }],
            constraints: c.constraints.clone(),
            enum_entries: Vec::new(),
            body: ClassBody {
                members: c
                    .body
                    .members
                    .iter()
                    .filter(|m| {
                        matches!(m, Member::Decl(Decl::Object(o)) if o.is_companion())
                            || matches!(m, Member::Constructor(_))
                    })
                    .cloned()
                    .collect(),
                ..Default::default()
            },
            loc: c.loc,
        };
        // ((stage 16) one made by its secondary constructors: each passing its parameters to the class's maker of it,
        // `open_secondaries`)
        let mut synth = synth;
        if made_by_secondaries(c) {
            synth.primary_constructor = None;
            for m in &mut synth.body.members {
                if let Member::Constructor(s) = m {
                    let args = s
                        .params
                        .iter()
                        .map(|p| Arg {
                            name: None,
                            spread: false,
                            value: Expr { kind: ExprKind::Name(p.name.clone()), loc: p.loc },
                            loc: p.loc,
                        })
                        .collect();
                    s.delegation = Some(ConstructorDelegation { to_super: true, args, loc: s.loc });
                    s.body = None;
                }
            }
        }
        let mut info = d.info.clone();
        info.inherit = Inherit::Final;
        let sd = ClassDecl { info, ast: ClassAst::Class(Box::new(synth)), outer: d.outer.clone(), own: d.own };
        self.plain_class_decl(&sd)
    }
}
