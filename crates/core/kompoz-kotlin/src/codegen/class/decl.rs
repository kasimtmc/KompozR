//! A class-like declaration written: which kind of class it is, the modifiers it may have, its visibility, its
//! delegated fields, the constructors of its inner classes.

use super::super::{hierarchy, last_segment};
use super::*;

impl Gen<'_, '_> {
    /// A top-level class-like declaration of the text and those nested in it.
    pub(crate) fn class_decl(&mut self, decl: &Decl) -> TokenStream {
        let loc = decl.loc();
        let found: Vec<ClassDecl> = self
            .classes
            .decls
            .iter()
            .filter(|d| {
                d.own
                    && class_loc(&d.ast).start.offset >= loc.start.offset
                    && class_loc(&d.ast).end.offset <= loc.end.offset
            })
            .cloned()
            .collect();
        let mut out = TokenStream::new();
        for d in &found {
            out.extend(self.write_class(d));
            // (what its members put beside it: a composable member's hidden function)
            out.extend(std::mem::take(&mut self.classes.side_items));
        }
        out
    }

    /// A class-like declaration written, its names read in its scope (`class_scope`).
    pub(super) fn write_class(&mut self, d: &ClassDecl) -> TokenStream {
        let outer = self.enter_class_scope(d);
        let out = self.write_class_in(d);
        self.class_scope = outer;
        out
    }

    fn write_class_in(&mut self, d: &ClassDecl) -> TokenStream {
        use hierarchy::Inherit;
        // ((stage 16) an `expect` class or object: its `actual` one is the class, elsewhere — nothing written)
        let modifiers = match &d.ast {
            ClassAst::Class(c) => &c.modifiers,
            ClassAst::Object(o) => &o.modifiers,
        };
        if modifiers.has(ModifierKind::Expect) {
            return TokenStream::new();
        }
        let _locals = self.enter_locals_of(&d.info.rust);
        let serializable = self.serializable_class(d);
        let parcelable = self.parcelable_class(d);
        // ((stage 20) kompoz-json's typed JSON of it, where kotlinx writes it)
        let json = self.json_impl(d);
        let serializable = quote!(#serializable #parcelable #json);
        // ((stage 16 K3) a local class's captures: their struct, `captures`)
        let env = self.env_struct(&d.info.rust, self.span(class_loc(&d.ast)));
        let serializable = quote!(#env #serializable);
        let out = match (&d.ast, d.info.shape, d.info.inherit) {
            (ClassAst::Class(_), Shape::Interface, Inherit::Sealed) => self.open_class(d),
            (ClassAst::Class(_), Shape::Interface, _) => self.interface_trait(d),
            (ClassAst::Class(_), Shape::Data | Shape::Plain, Inherit::Open | Inherit::Abstract | Inherit::Sealed) => {
                self.open_class(d)
            }
            (ClassAst::Class(_), Shape::Data, _) => self.data_class(d),
            (ClassAst::Class(_), Shape::Plain, _) => self.plain_class_decl(d),
            (ClassAst::Class(c), Shape::Enum, _) => self.enum_class(c, d),
            (ClassAst::Object(o), _, _) => self.object(o, d),
            _ => TokenStream::new(),
        };
        quote!(#out #serializable)
    }

    /// The modifiers a class may have; its supertypes known.
    pub(super) fn check_class(&mut self, d: &ClassDecl, c: &Class) -> bool {
        let mut ok = true;
        for m in &c.modifiers.list {
            match m.kind {
                ModifierKind::Public
                | ModifierKind::Private
                | ModifierKind::Internal
                | ModifierKind::Data
                | ModifierKind::Value
                | ModifierKind::Final
                | ModifierKind::Open
                | ModifierKind::Abstract
                | ModifierKind::Sealed
                | ModifierKind::Inner
                // ((stage 16) `inline class`: Kotlin's older `value class`; `actual`: the class as written (an
                // `expect` one isn't written: `write_class`))
                | ModifierKind::Inline
                | ModifierKind::Actual
                | ModifierKind::Expect => {}
                // ((stage 16) a nested class's `protected`: its outer class's and their subclasses', the crate's here)
                ModifierKind::Protected if d.outer.is_some() => {}
                _ => {
                    not_applicable(self, m, if d.outer.is_some() { "a nested class" } else { "a top-level class" });
                    ok = false;
                }
            }
        }
        // (Kotlin's rule: a value class has one property, its primary constructor's only parameter, a `val`)
        if c.is_value() {
            let params = c.primary_constructor.as_ref().map(|p| p.params.as_slice()).unwrap_or_default();
            if !matches!(params, [p] if p.property == Some(Mutability::Val)) {
                self.error(c.loc, "a value class has one property: its constructor's only parameter, a `val`");
                ok = false;
            }
        }
        if c.is_inner() && d.outer.is_none() {
            self.error(c.loc, "an `inner` class is one nested in another");
        }
        // (Kotlin's rule: a data class can't be inner, nor open, abstract or sealed)
        if c.is_data() && (c.is_inner() || c.is_open() || c.is_abstract() || c.is_sealed()) {
            self.error(c.loc, "a data class can't be `inner`, `open`, `abstract` or `sealed` (Kotlin's rule)");
            ok = false;
        }
        // ((stage 14 WPB) a standard exception class as the superclass: `exceptions`)
        let exception = usize::from(self.exception_super(c).is_some());
        let known = self.supers_of(d).len() + exception;
        if known < c.supers.len() {
            for s in &c.supers {
                let exception_class = s.ty.simple_name().is_some_and(|n| self.exception_type(last_segment(&n)));
                if !exception_class && s.ty.simple_name().is_none_or(|n| self.super_kind(&n).is_none()) {
                    self.error(
                        s.loc,
                        format!(
                            "`{}` isn't a class or interface KompozR knows (the crate's Kotlin, an API trait, a Rust trait whose doc line says ``Kotlin: `open class …` ``)",
                            s.ty.simple_name().unwrap_or_default()
                        ),
                    );
                }
            }
            ok = false;
        }
        if let Some(s) = c.supers.iter().find(|s| {
            s.delegate.is_some()
                && !matches!(
                    s.ty.simple_name().and_then(|n| self.super_kind(&n)),
                    Some(hierarchy::SuperKind::Interface(_))
                )
        }) {
            self.error(s.loc, "only an interface is implemented by delegation (`I by value`)");
            ok = false;
        }
        ok
    }

    /// The fields of a class's `I by value` delegates (`__kz_by0: Rc<dyn I>`) and their values (its constructor's
    /// parameters in scope).
    pub(super) fn delegate_fields(&mut self, d: &ClassDecl, span: Span) -> Vec<(TokenStream, TokenStream)> {
        let mut out = Vec::new();
        for (k, s) in hierarchy::written_supers(&d.ast).to_vec().iter().enumerate() {
            let Some(e) = &s.delegate else { continue };
            let ty = self.ty_of(&s.ty);
            let t = self.rust_type(&s.ty, TypePos::Value);
            let from = self.peek_ty(e);
            let v = self.value(e);
            let v = self.coerce(v, &from, &ty, span);
            let f = format_ident!("__kz_by{k}", span = span);
            out.push((quote_spanned!(span=> #[doc(hidden)] pub #f: #t), quote_spanned!(span=> #f: #v)));
        }
        out
    }

    pub(crate) fn class_vis(&mut self, m: &Modifiers, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        match m.visibility() {
            // (a private class is the file's: the Rust module's; (stage 16) a nested `protected` one its outer
            // class's and their subclasses', the crate's — a top-level one is an error of its declaration's)
            Visibility::Private | Visibility::Protected => quote_spanned!(span=> pub(crate)),
            _ => self.visibility(m, loc),
        }
    }

    /// ((stage 14 WPD) a function-typed property's constructor parameter — `class SampleCallbackHelper(val
    /// preparePop: () -> Unit, …)` —: the closure given (`impl Fn`), held as the shared one the property is.)
    pub(super) fn closure_convert(&mut self, p: &Param) -> Option<TokenStream> {
        let t = p.ty.as_ref()?;
        let ut = self.unaliased(t);
        if ut.nullable || ut.as_function().is_none() {
            return None;
        }
        let pos = if p.default.is_some() { TypePos::DefaultedParam } else { TypePos::Param };
        let given = self.quiet(|g| g.rust_type(t, pos)).to_string();
        let held = self.quiet(|g| g.rust_type(t, TypePos::Value));
        let held_text = held.to_string();
        if !given.starts_with("impl") || !(held_text.contains("Rc <") || held_text.contains("Arc <")) {
            return None;
        }
        let span = self.span(p.loc);
        let i = self.name_ident(&snake(&p.name.name), p.name.loc);
        let ptr = if held_text.contains("Arc <") {
            quote_spanned!(span=> ::std::sync::Arc)
        } else {
            quote_spanned!(span=> ::std::rc::Rc)
        };
        Some(quote_spanned!(span=> let #i: #held = #ptr::new(#i);))
    }

    /// The constructors of the inner classes of `outer`: its methods (`outer.Inner(…)`), each giving its object
    /// holding `outer` (a clone of its handle, or its value).
    pub(super) fn inner_ctors(&mut self, outer: &UserClass) -> Vec<TokenStream> {
        let inner: Vec<ClassDecl> = self
            .classes
            .decls
            .iter()
            .filter(|d| d.own && d.info.inner.as_deref() == Some(outer.rust.as_str()))
            .cloned()
            .collect();
        let mut out = Vec::new();
        for d in inner {
            let ClassAst::Class(c) = &d.ast else { continue };
            if !matches!(d.info.inherit, hierarchy::Inherit::Final | hierarchy::Inherit::Open) {
                continue;
            }
            let span = self.span(c.loc);
            let cx = MemberCx {
                owner: outer.rust.clone(),
                shape: outer.shape,
                companion: outer.companion.clone(),
                outers: self.outers_of(outer),
            };
            self.fun = FnState::default();
            self.enter_member(&cx, &c.name.name, false);
            let mut params = Vec::new();
            let mut converts = Vec::new();
            let mut names = Vec::new();
            for cp in c.primary_constructor.iter().flat_map(|p| &p.params) {
                let (ts, convert) = self.param(&cp.param, false, false);
                params.push(ts);
                converts.extend(convert);
                names.push(self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc));
            }
            let (_, g_use, _) = self.class_generics(&d, span);
            // ((stage 16 K5) a generic one's own type parameters: the method's)
            let own = self.inner_own_generics(&d, span);
            let ty = proc_macro2::Ident::new(&d.info.rust, span);
            let m = proc_macro2::Ident::new(&c.name.name, self.span(c.name.loc));
            let vis = self.member_vis(&c.modifiers, c.loc);
            let (recv, this) = if outer.shape == Shape::Enum {
                (quote_spanned!(span=> self), quote_spanned!(span=> self))
            } else {
                (quote_spanned!(span=> &self), quote_spanned!(span=> ::core::clone::Clone::clone(self)))
            };
            out.push(quote_spanned! {span=>
                #[allow(non_snake_case)]
                #vis fn #m #own (#recv, #(#params),*) -> #ty #g_use {
                    #(#converts)*
                    #ty::__kz_new(#this, #(#names),*)
                }
            });
        }
        out
    }
}
