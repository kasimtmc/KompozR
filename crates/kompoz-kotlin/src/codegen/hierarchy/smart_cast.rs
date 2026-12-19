//! `is`/`as` and smart casts: cast targets, smart receivers, `when` over a sealed value and the API's trait
//! objects as user types.

use super::super::{expr, last_segment, resolve, stmt};
use super::*;

impl Gen<'_, '_> {
    /// The type an `is`/`as` of a value of type `of` checks for, and its Rust: a sealed class's case of the value's
    /// type arguments (`is Success` of an `Outcome<Int>`: `OutcomeSuccess<i32>`), a generic class's arguments Rust's
    /// inference where they aren't written; else as written.
    pub(crate) fn cast_target(&mut self, ty: &Type, of: &Ty, span: Span) -> (Ty, TokenStream) {
        // ((stage 16 K6) a case the API has as an enum's variant, `DragData.Text`: the enum, whose members it has)
        if self.api_variant_pattern(ty, span).is_some()
            && let TypeKind::Named(segs) = &ty.kind
        {
            let kotlin: Vec<&str> = segs[..segs.len() - 1].iter().map(|s| s.name.name.as_str()).collect();
            let kotlin = kotlin.join(".");
            let owner =
                index::rust_type(&kotlin).map(str::to_string).unwrap_or_else(|| last_segment(&kotlin).to_string());
            let i = ident(&owner, span);
            return (Ty::named(&owner), quote_spanned!(span=> #i));
        }
        let t = Type { nullable: false, ..ty.clone() };
        let base = self.ty_of(&t);
        if let Some(s) = self.sealed_value_of(of) {
            let mapped = self.case_ty_in(&base, &s);
            if let Ty::Named(_, a) = &mapped
                && !a.is_empty()
                && !a.contains(&Ty::Unknown)
            {
                let r = self.rust_of_ty(&mapped, span);
                return (mapped, r);
            }
        }
        if let Ty::Named(n, a) = &base
            && a.is_empty()
            && let Some(c) = self.user_class_rust(n)
            && !c.type_params.is_empty()
            && !c.is_dyn()
        {
            let i = ident(n, span);
            let us = c.type_params.iter().map(|_| quote_spanned!(span=> _));
            return (base.clone(), quote_spanned!(span=> #i<#(#us),*>));
        }
        // ((stage 16 K5) a generic type of the API named without its type arguments, of a value of a generic type of
        // the API — `is FileKitPickerState.Completed` of a `FileKitPickerState<List<PlatformFile>>` —: Kotlin infers
        // them from the value's type, here those of its type's parameters of the same names, else Rust's inference
        // (`_`: the cast's one impl for the value's type tells them))
        if let Ty::Named(n, a) = &base
            && a.is_empty()
            && self.user_class_rust(n).is_none()
            && let Some(params) = index::generics(n).filter(|p| !p.is_empty())
            && let Ty::Named(o, oa) = of.non_null()
            && let Some(of_params) = index::generics(&o).filter(|p| p.len() == oa.len())
        {
            let args: Vec<Ty> = params
                .iter()
                .map(|p| {
                    of_params
                        .iter()
                        .position(|q| q == p)
                        .map(|k| oa[k].clone())
                        .filter(|t| !t.is_vague())
                        .unwrap_or(Ty::Unknown)
                })
                .collect();
            let toks: Vec<TokenStream> = args
                .iter()
                .map(|t| if *t == Ty::Unknown { quote_spanned!(span=> _) } else { self.rust_of_ty(t, span) })
                .collect();
            let i = ident(n, span);
            return (Ty::Named(n.clone(), args), quote_spanned!(span=> #i<#(#toks),*>));
        }
        (base, self.rust_type(&t, TypePos::Value))
    }

    /// Whether a receiver is `self` of a trait's provided method (an interface's or an open, abstract or sealed
    /// class's members' trait: `Self` unsized there, the object's own class).
    pub(crate) fn receiver_in_trait(&self, r: &ImplicitReceiver) -> bool {
        r.rust == "self" && self.classes.classes.values().any(|c| c.members_trait().as_deref() == Some(r.ty.as_str()))
    }

    /// A receiver (`this`, `this@L`) as the operand of a cast: `self` as it is (a reference already; an enum
    /// class's lent), another by reference.
    pub(crate) fn receiver_operand(&self, r: &ImplicitReceiver, span: Span) -> TokenStream {
        let i = ident(&r.rust, span);
        let by_value_self = r.rust == "self" && self.user_class_rust(&r.ty).is_some_and(|c| c.shape == Shape::Enum);
        if r.rust == "self" && !by_value_self { quote_spanned!(span=> #i) } else { quote_spanned!(span=> &#i) }
    }

    /// `this is T` as a condition (Kotlin's smart cast of the receiver): the receiver bound as a `T`
    /// (`let Some(__kz_smart1) = …`), pushed as the innermost receiver for what the condition guards (its members,
    /// then the others'); the caller drops it after. None where `this` is nothing here.
    pub(crate) fn smart_this(&mut self, label: Option<&Ident>, ty: &Type, span: Span) -> Option<TokenStream> {
        let r = self.receiver(label.map(|l| l.name.as_str()))?;
        let (tty, target) = self.cast_target(ty, &r.value, span);
        let Ty::Named(owner, _) = &tty else { return None };
        let owner = owner.clone();
        let kt = self.kt(span);
        let n = self.fresh("smart", span);
        let operand = self.receiver_operand(&r, span);
        let ts = if self.receiver_in_trait(&r) {
            quote_spanned!(span=> let ::core::option::Option::Some(#n) = #kt::kt_as_this::<#target, _>(#operand))
        } else {
            quote_spanned!(span=> let ::core::option::Option::Some(#n) = #kt::KtAs::<#target>::kt_as_safe(#operand))
        };
        self.push_smart_receiver(&r, n.to_string(), owner, tty);
        Some(ts)
    }

    /// A receiver smart-cast (`this` of type `value` as the local `rust`): the innermost receiver, `this` and its
    /// labels its.
    pub(crate) fn push_smart_receiver(&mut self, r: &ImplicitReceiver, rust: String, owner: String, value: Ty) {
        let depth = self.scopes.len().saturating_sub(1);
        self.receivers.push(ImplicitReceiver {
            rust,
            ty: owner,
            value,
            labels: r.labels.clone(),
            depth,
            by_ref: false,
            by_mut: false,
            owned_used: Default::default(),
        });
    }

    /// Whether a generic sealed class's enum has a variant of its own (a type parameter no case takes).
    pub(crate) fn sealed_phantom(&self, sealed: &str) -> bool {
        let Some(sd) = self.decl_of(sealed) else { return false };
        if sd.info.type_params.is_empty() {
            return false;
        }
        let used: Vec<String> = self
            .sealed_cases(sealed)
            .iter()
            .filter_map(|(_, c)| self.sealed_case_map(c, sealed))
            .flat_map(|m| m.case_args.into_iter().filter_map(|t| t.simple_name()))
            .collect();
        sd.info.type_params.iter().any(|p| !used.contains(p))
    }

    /// The sealed class a user's type name is (its Rust name), if it is one.
    pub(crate) fn sealed_of(&self, ty: &Ty) -> Option<String> {
        let Ty::Named(n, _) = ty else { return None };
        self.user_class_rust(n).filter(|c| c.inherit == Inherit::Sealed).map(|c| c.rust.clone())
    }

    /// `when (s) { is S.A -> …; is S.B -> …; else -> … }` of a sealed class's value: a `match` of its enum, each
    /// branch's subject the case it holds (Kotlin's smart cast). None where the `when` isn't one.
    pub(crate) fn sealed_when(&mut self, w: &When, tail: stmt::Tail, loc: Loc) -> Option<expr::Out> {
        let subject = w.subject.as_ref()?;
        let sty = self.peek_ty(&subject.expr);
        let sealed = self.sealed_of(&sty)?;
        let cases = self.sealed_cases(&sealed);
        // (each branch `is` of cases (one: the subject smart-cast) or an object case itself (`Outcome.Loading ->`), a
        // guard none; or `else`)
        let mut plan: Vec<Option<(Vec<String>, Option<Ty>)>> = Vec::new();
        let mut covered: Vec<String> = Vec::new();
        for b in &w.branches {
            if b.is_else() {
                plan.push(None);
                continue;
            }
            if b.guard.is_some() {
                return None;
            }
            let mut variants = Vec::new();
            let mut smart = None;
            for c in &b.conditions {
                let t = match c {
                    WhenCondition::Is { negated: false, ty, .. } => self.ty_of(ty),
                    WhenCondition::Expr(e) => {
                        let t = self.peek_ty(e);
                        let object = matches!(&t, Ty::Named(n, _)
                            if self.user_class_rust(n).is_some_and(|c| c.shape == Shape::Object));
                        if !object {
                            return None;
                        }
                        t
                    }
                    _ => return None,
                };
                let Ty::Named(case, _) = &t else { return None };
                let v = cases.iter().find(|(_, c)| c == case).map(|(v, _)| v.clone())?;
                smart = match (matches!(c, WhenCondition::Is { .. }), self.sealed_case_map(case, &sealed)) {
                    (false, _) => None,
                    (true, Some(_)) => Some(self.case_ty_in(&t, &sty)),
                    // ((stage 16) a shared object's case: its arguments from the subject's, `dyn_case_ty`; one of
                    // arguments the subject doesn't tell, `is Tagged<*, *>`, stays the sealed class's value)
                    (true, None) => Some(self.dyn_case_ty(case, &sealed, &sty))
                        .filter(|t| matches!(t, Ty::Named(_, a) if !a.contains(&Ty::Unknown))),
                };
                covered.push(v.clone());
                variants.push(v);
            }
            if variants.len() > 1 {
                smart = None;
            }
            plan.push(Some((variants, smart)));
        }
        let this_subject = match &subject.expr.kind {
            ExprKind::This { label } if subject.binding.is_none() => {
                self.receiver(label.as_ref().map(|l| l.name.as_str()))
            }
            _ => None,
        };
        let span = self.span(loc);
        let (ty, tail, shared) = if matches!(tail, stmt::Tail::Unit) {
            (Ty::Unit, tail, None)
        } else {
            let tys: Vec<Ty> = w.branches.iter().map(|b| self.peek_block(&b.body)).collect();
            self.joined(&tys, tail)
        };
        self.push_scope();
        let v = self.value(&subject.expr);
        let subject_local: Option<String> = match (&subject.binding, &subject.expr.kind) {
            (Some((n, _)), _) => Some(n.name.clone()),
            (None, ExprKind::Name(n)) if self.is_local(&n.name) => Some(n.name.clone()),
            _ => None,
        };
        let s = self.fresh("w", span);
        let enum_name = ident(&sealed, span);
        let mut arms = Vec::new();
        let mut has_else = false;
        for (b, p) in w.branches.iter().zip(&plan) {
            match p {
                Some((variants, smart)) => {
                    self.push_scope();
                    let receivers = self.receivers.len();
                    let bind = self.fresh("case", span);
                    // ((stage 16) a case held as the sealed class's shared object: its class's value, downcast)
                    let dyn_case = variants.len() == 1
                        && cases.iter().any(|(v, c)| *v == variants[0] && self.sealed_case_map(c, &sealed).is_none());
                    let value = match smart {
                        Some(t) if dyn_case => {
                            let kt = self.kt(span);
                            let ct = self.rust_of_ty(t, span);
                            quote_spanned!(span=> ::core::option::Option::unwrap(
                                #kt::KtObject::as_any(&**#bind).downcast_ref::<#ct>().cloned()))
                        }
                        _ => quote_spanned!(span=> ::core::clone::Clone::clone(#bind)),
                    };
                    let rebind = match (smart, &subject_local, &this_subject) {
                        (Some(t), Some(name), _) => {
                            let at = self.local(name).and_then(|l| l.at);
                            let rust = snake(name);
                            let i = ident(&rust, span);
                            self.declare(name, rust, LocalKind::Val, t.clone());
                            self.set_local_at(name, at);
                            quote_spanned!(span=> #[allow(unused_variables)] let #i = #value;)
                        }
                        // (`when (this)`: the receiver smart-cast)
                        (Some(t @ Ty::Named(owner, _)), None, Some(r)) => {
                            let n = self.fresh("smart", span);
                            self.push_smart_receiver(r, n.to_string(), owner.clone(), t.clone());
                            quote_spanned!(span=> #[allow(unused_variables)] let #n = #value;)
                        }
                        _ => quote!(),
                    };
                    let body = self.braced(&b.body, tail);
                    self.receivers.truncate(receivers);
                    self.pop_scope();
                    let pats = variants.iter().map(|v| {
                        let vi = ident(v, span);
                        if smart.is_some() {
                            quote_spanned!(span=> #enum_name::#vi(#bind))
                        } else {
                            quote_spanned!(span=> #enum_name::#vi(_))
                        }
                    });
                    arms.push(quote_spanned!(span=> #(#pats)|* => { #rebind #body }));
                }
                None => {
                    has_else = true;
                    let body = self.braced(&b.body, tail);
                    arms.push(quote_spanned!(span=> _ => #body));
                }
            }
        }
        let phantom = self.sealed_phantom(&sealed);
        let partial = cases.iter().any(|(v, _)| !covered.contains(v)) || phantom;
        if !has_else && partial && !matches!(tail, stmt::Tail::Unit) {
            arms.push(quote_spanned!(span=> _ => ::core::unreachable!("no `when` branch matched")));
        } else if !has_else && partial {
            arms.push(quote_spanned!(span=> _ => {}));
        }
        let bind = match &subject.binding {
            Some((n, _)) => {
                let rust = snake(&n.name);
                let i = self.name_ident(&rust, n.loc);
                self.declare_at(n, rust, LocalKind::Val, sty.clone());
                quote_spanned!(span=> #[allow(unused_variables)] let #i = ::core::clone::Clone::clone(&#s);)
            }
            None => quote!(),
        };
        self.pop_scope();
        let ts = quote_spanned!(span=> { let #s = #v; #bind match &#s { #(#arms),* } });
        Some(expr::Out::plain(self.held_shared(ts, shared, span), ty))
    }

    /// An `is`/`as` operand as the cast takes it: an interface's shared object lent as the trait object it holds
    /// (`&*x`: `kt::KtAs` is implemented for `dyn I`).
    pub(crate) fn cast_operand_of(&self, ts: TokenStream, ty: &Ty, span: Span) -> TokenStream {
        let dynamic = match ty.non_null() {
            Ty::Named(n, a) if matches!(n.as_str(), "Rc") && a.len() == 1 => {
                matches!(&a[0], Ty::Named(t, _) if self.user_dyn_trait(t) || t == "KtObject")
            }
            Ty::Named(n, _) => self.user_dyn_trait(&n),
            _ => false,
        };
        if dynamic && !ty.is_nullable() { quote_spanned!(span=> (*#ts)) } else { ts }
    }

    /// (stage 16 K5) A cast's operand when it takes an object held as one of the API's interfaces that tell their
    /// objects' classes (`Arc<dyn Shape>`: `KtClassOf` among its supertraits) to a class of the user's (`s is Tri`,
    /// `s as? Blob`, a `when`'s `is Tri ->`): the object itself, `kt::KtDyn::of(&*s)`, which casts by its class (a
    /// nullable one's, `KtDyn(s.as_deref())`, none when null). None for another cast.
    pub(crate) fn api_object_operand(
        &self,
        operand: &TokenStream,
        from: &Ty,
        target: &Type,
        span: Span,
    ) -> Option<TokenStream> {
        let user_class = target.simple_name().and_then(|c| self.user_class(&c)).is_some_and(|c| !c.is_dyn());
        if !user_class || !expr::api_class_of(&from.non_null()) {
            return None;
        }
        let kt = self.kt(span);
        Some(if from.is_nullable() {
            quote_spanned!(span=> #kt::KtDyn(::core::option::Option::as_deref(&#operand)))
        } else {
            quote_spanned!(span=> #kt::KtDyn::of(&*#operand))
        })
    }

    /// Whether a cast takes an API interface's shared object (`Rc<dyn SnackbarVisuals>`) to a user's class (one not
    /// held as a trait object): the trait object's crate casts it (`KtAs` for `dyn SnackbarVisuals`).
    pub(crate) fn api_dyn_to_class(&self, from: &Ty, target: &Type) -> bool {
        let Ty::Named(n, a) = from else { return false };
        let api = n == "Rc"
            && matches!(a.as_slice(), [Ty::Named(t, _)] if !self.user_dyn_trait(t) && t != "KtObject"
                && resolve::trait_object(t) == Some("Rc"));
        api && target.simple_name().and_then(|c| self.user_class(&c).map(|c| !c.is_dyn())).unwrap_or(false)
    }

    /// (stage 14 FINAL-T) An API interface's shared object cast to the user's interface (or open class) — `(it as
    /// SampleKey).name` of a `NavKey` —: the user's trait's name and the classes of the text implementing it
    /// (concrete, not generic), each tried as the API's trait object casts to a class.
    pub(crate) fn api_dyn_to_user_trait(&self, from: &Ty, target: &Type) -> Option<(String, Vec<String>)> {
        let Ty::Named(n, a) = from else { return None };
        let api_trait = |t: &str| !self.user_dyn_trait(t) && t != "KtObject" && resolve::trait_object(t) == Some("Rc");
        let api = (n == "Rc" && matches!(a.as_slice(), [Ty::Named(t, _)] if api_trait(t)))
            || (n != "Rc" && api_trait(n) && self.user_class_rust(n).is_none());
        if !api {
            return None;
        }
        let c = self.user_class(&target.simple_name()?)?.clone();
        if !c.is_dyn() || !c.type_params.is_empty() {
            return None;
        }
        let implementors = self
            .classes
            .decls
            .iter()
            .filter(|d| {
                !d.info.is_dyn()
                    && d.info.type_params.is_empty()
                    && matches!(d.info.shape, Shape::Data | Shape::Plain | Shape::Object)
                    && self.ancestors(d).iter().any(|x| match &x.kind {
                        SuperKind::Interface(r) | SuperKind::Class(r) => *r == c.rust,
                        _ => false,
                    })
            })
            .map(|d| d.info.rust.clone())
            .collect();
        Some((c.value_rust(), implementors))
    }

    /// Whether a Rust type name is a user's trait whose values are shared trait objects.
    pub(crate) fn user_dyn_trait(&self, name: &str) -> bool {
        self.classes.classes.values().any(|c| c.is_dyn() && c.value_rust() == name)
    }
}
