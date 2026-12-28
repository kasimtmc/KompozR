//! Coercions between a class's value and its supertypes' (its enum, its shared object), and the common supertype
//! of several values.

use super::*;

impl Gen<'_, '_> {
    /// The result type (Rust's text) of the member an override of `owner` overrides, where a supertype writes it.
    pub(crate) fn overridden_result(&mut self, owner: &str, f: &Function) -> Option<String> {
        let d = self
            .classes
            .decls
            .iter()
            .find(|d| d.info.rust == owner || d.info.members_trait().as_deref() == Some(owner))
            .cloned()?;
        for a in self.ancestors(&d) {
            let Some(ad) = self.ancestor_decl(&a) else { continue };
            let binds: HashMap<String, Type> =
                ad.info.type_params.iter().cloned().zip(a.args.iter().cloned()).collect();
            let found = members_of_ast(&ad.ast).iter().find_map(|m| match m {
                Member::Decl(Decl::Function(g)) if g.name.name == f.name.name && g.params.len() == f.params.len() => {
                    g.result.clone()
                }
                _ => None,
            });
            if let Some(t) = found {
                let t = substitute(&t, &binds);
                return Some(self.quiet(|me| me.rust_type(&t, TypePos::Return)).to_string());
            }
        }
        None
    }
}

impl Gen<'_, '_> {
    /// Whether a value of `from` goes where `to` is taken through [`coerce`](Self::coerce): a case of a sealed
    /// class where the class is (its enum), a class's value where an interface or an open class it is is (its
    /// shared object).
    pub(crate) fn coerces(&self, from: &Ty, to: &Ty) -> bool {
        // ((stage 17 K12) Kotlin's covariant types of narrower elements: `covariance`)
        if self.covariant(from, to) {
            return true;
        }
        // ((stage 14 M3NODE) a class's value where the API takes a boxed trait object of an interface or base it is:
        // `Box<dyn ModifierNode>` of a `Modifier.Node` class)
        if api_boxed(&to.non_null()).is_some()
            && let Ty::Named(f, _) = from.non_null()
        {
            return self.user_class_rust(&f).is_some_and(|c| !c.is_dyn() && c.shape != Shape::Interface);
        }
        // ((stage 14 LISTS) one of Kotlin's collections where another kind it is is taken: `collections`)
        if self.collection_coerces(from, to) {
            return true;
        }
        // ((stage 16 K4) a mutable map's entry where a read-only `Map.Entry` (a pair) is taken)
        if matches!((from.non_null(), to.non_null()), (Ty::Named(n, _), Ty::Pair(..)) if n == "MutableEntry") {
            return true;
        }
        // (a value of a type of its own where Kotlin's `Any` is: the shared object)
        if is_any(&to.non_null()) {
            return !matches!(from.non_null(), Ty::Unknown | Ty::Unit | Ty::Fun(_) | Ty::Nullable(_))
                && !matches!(from.non_null(), Ty::Named(n, _) if matches!(n.as_str(), "Rc" | "Arc" | "Box") || self.user_dyn_trait(&n));
        }
        // ((WPA-rest) a class's value where the API's shared trait object of an interface or base it is is (a
        // generic override's erased `T`: `Rc<dyn ViewModel>`))
        if api_shared(&to.non_null()).is_some()
            && let Ty::Named(f, _) = from.non_null()
        {
            return self.user_class_rust(&f).is_some_and(|c| !c.is_dyn() && c.shape != Shape::Interface);
        }
        let (Ty::Named(f, fa), Ty::Named(t, _)) = (from.non_null(), to.non_null()) else { return false };
        // ((stage 18) an API class's value where an API interface it is is, Rust's conversion: `HslAdjustment` an
        // `Effect`; (stage 20) not one of type arguments the place tells — `Arrangement.spacedBy(8.dp)`'s
        // `HorizontalOrVerticalArrangement<A>`, a Row's or a Column's by where it goes —, only a value of the type itself)
        if fa.is_empty() && self.api_converts(&f, &t) {
            return true;
        }
        // ((stage 14 FINAL-T) one class of other type arguments: by its variance; (stage 16 K4) an interface's
        // through its adapter)
        if f == t {
            return self.out_coerces(from, to) || self.adapter_coerces(from, to);
        }
        if let Some(s) =
            self.user_class_rust(&t).filter(|c| c.inherit == Inherit::Sealed && c.shape != Shape::Companion)
        {
            return self.is_case_of(&f, &s.rust);
        }
        self.user_dyn_trait(&t)
            && !self.user_dyn_trait(&f)
            && !matches!(f.as_str(), "Rc" | "Arc" | "Box")
            && self.user_class_rust(&f).is_some()
    }

    /// (stage 18) Whether the API's class `from` is Kotlin's subtype of the API's interface `to` Rust has as a
    /// conversion (the index's `SUBTYPES`: `HslAdjustment` of `Effect`); neither a name of the user's.
    pub(crate) fn api_converts(&self, from: &str, to: &str) -> bool {
        from != to
            && self.user_class_rust(from).is_none()
            && self.user_class_rust(to).is_none()
            && crate::index::api_subtype(from, to)
    }

    /// (stage 18) The API interface Rust has as conversions that values of several API classes all are, Kotlin's
    /// common supertype (`listOf(HslAdjustment…, Presentation…)` a `List<Effect>`): none where they are one type.
    pub(crate) fn common_api_conversion(&self, tys: &[Ty]) -> Option<String> {
        let names: Vec<String> = tys
            .iter()
            .filter(|t| **t != Ty::Unknown)
            .map(|t| match t.non_null() {
                Ty::Named(n, a) if a.is_empty() && self.user_class_rust(&n).is_none() => Some(n),
                _ => None,
            })
            .collect::<Option<Vec<String>>>()?;
        let first = names.first()?.as_str();
        if names.iter().all(|n| n == first) {
            return None;
        }
        let fits = |c: &str| names.iter().all(|n| n == c || self.api_converts(n, c));
        if fits(first) {
            return Some(first.to_string());
        }
        crate::index::api_supertypes(first).find(|c| fits(c)).map(str::to_string)
    }

    /// (stage 16 K4) The user's interface `to` names as a class's value `from` is one: its type arguments as the class
    /// gives them (`Source<Dog>` of `class DogSource : Source<Dog>`).
    pub(crate) fn own_interface_args(&self, from: &Ty, to: &Ty) -> Option<Ty> {
        let (Ty::Named(f, _), Ty::Named(t, _)) = (from.non_null(), to.non_null()) else { return None };
        if f == t || !self.has_variance_adapter(&t) {
            return None;
        }
        let d = self.decl_of(&f)?;
        let a = self.ancestors(&d).into_iter().find(|a| matches!(&a.kind, SuperKind::Interface(r) if *r == t))?;
        Some(Ty::Named(t.clone(), a.args.iter().map(|x| self.dyn_norm(&self.ty_of(x))).collect()))
    }

    /// Whether a place of type `to` makes values of other types one ([`coerce`](Self::coerce)): a sealed class, an
    /// interface or open class of the user's, `Any`.
    pub(crate) fn takes_coerced(&self, to: &Ty) -> bool {
        let to = to.non_null();
        // ((stage 14 LISTS) a read-only collection, a `MutableList`, a `List` that may be one: `collections`)
        let collection = matches!(&to, Ty::List(_) | Ty::Set(_) | Ty::Map(..))
            || matches!(&to, Ty::Named(n, _) if n == "MutableList" || n == "ListView");
        collection
            // ((stage 16 K4) a read-only map entry, which a mutable map's entry is)
            || matches!(&to, Ty::Pair(..))
            // ((stage 17 K12) a function type: its result's covariance, its parameters' contravariance)
            || matches!(&to, Ty::Fun(_))
            // ((stage 17 K12) a flow: its values')
            || matches!(&to, Ty::Named(n, a) if n == "Flow" && a.len() == 1)
            || is_any(&to)
            // ((stage 18) an API interface Rust has as conversions: `Effect`)
            || matches!(&to, Ty::Named(n, _) if self.user_class_rust(n).is_none() && crate::index::api_interface_of_conversions(n))
            || api_shared(&to).is_some()
            || api_boxed(&to).is_some()
            || matches!(&to, Ty::Named(n, a) if !a.is_empty() && self.out_mappable(n))
            || matches!(&to, Ty::Named(n, _)
                if self.user_class_rust(n).is_some_and(|c| c.inherit == Inherit::Sealed && c.shape != Shape::Companion)
                    || self.user_dyn_trait(n))
    }

    /// Whether a user's type is a case of the sealed class `sealed` (directly, or a case of one of its cases).
    pub(crate) fn is_case_of(&self, rust: &str, sealed: &str) -> bool {
        let Some(d) = self.decl_of(rust) else { return false };
        self.ancestors(&d).iter().any(|a| matches!(&a.kind, SuperKind::Class(r) if r == sealed))
    }

    /// A value of `from` where `to` is taken (see [`coerces`](Self::coerces)); as it is otherwise.
    pub(crate) fn coerce(&mut self, v: TokenStream, from: &Ty, to: &Ty, span: Span) -> TokenStream {
        if !self.coerces(from, to) {
            return v;
        }
        if self.covariant(from, to) {
            return self.covariant_coerce(v, from, to, span);
        }
        let v = match self.collection_coerce(v, from, to, span) {
            Ok(made) => return made,
            Err(v) => v,
        };
        if matches!((from.non_null(), to.non_null()), (Ty::Named(n, _), Ty::Pair(..)) if n == "MutableEntry") {
            let p = if from.is_nullable() {
                quote_spanned!(span=> ::core::option::Option::map(#v, |__kz_e| __kz_e.to_pair()))
            } else {
                quote_spanned!(span=> (#v).to_pair())
            };
            return if to.is_nullable() && !from.is_nullable() {
                quote_spanned!(span=> ::core::option::Option::Some(#p))
            } else {
                p
            };
        }

        if self.out_coerces(from, to) {
            return self.out_coerce(v, from, to, span);
        }
        if self.adapter_coerces(from, to) {
            return self.adapter_coerce(v, from, to, span);
        }
        // ((stage 16 K4) a class's value where its interface of other type arguments is: its own interface's object,
        // then the adapter)
        if let Some(own) = self.own_interface_args(from, to)
            && own != to.non_null()
            && self.adapter_coerces(&own, to)
        {
            let tt = self.rust_of_ty(&own, span);
            let f = self.fresh("shared", span);
            let mid = quote_spanned!(span=> { let #f: #tt = ::std::rc::Rc::new(#v); #f });
            return self.adapter_coerce(mid, &own, to, span);
        }
        let Ty::Named(t, _) = to.non_null() else { return v };
        let v = if api_boxed(&to.non_null()).is_some() {
            let tt = self.rust_of_ty(&to.non_null(), span);
            let f = self.fresh("boxed", span);
            quote_spanned!(span=> { let #f: #tt = ::std::boxed::Box::new(#v); #f })
        } else if api_shared(&to.non_null()).is_some() {
            let tt = self.rust_of_ty(&to.non_null(), span);
            let f = self.fresh("shared", span);
            let ptr =
                if t == "Arc" { quote_spanned!(span=> ::std::sync::Arc) } else { quote_spanned!(span=> ::std::rc::Rc) };
            quote_spanned!(span=> { let #f: #tt = #ptr::new(#v); #f })
        } else if is_any(&to.non_null()) {
            let kt = self.kt(span);
            let f = self.fresh("any", span);
            // ((stage 20) a nullable value — `other()` of a `String?` given to a `vararg Any?` —: what it holds made
            // the shared object, `null` left null)
            if from.is_nullable() {
                let x = self.fresh("x", span);
                return quote_spanned!(span=> ::core::option::Option::map(#v, |#x| {
                    let #f: ::std::rc::Rc<dyn #kt::KtObject> = ::std::rc::Rc::new(#x);
                    #f
                }));
            }
            quote_spanned!(span=> { let #f: ::std::rc::Rc<dyn #kt::KtObject> = ::std::rc::Rc::new(#v); #f })
        } else if let Ty::Named(f, _) = from.non_null()
            && self.api_converts(&f, &t)
        {
            // ((stage 18) an API class's value as its API interface: Rust's conversion)
            let tt = self.rust_of_ty(&to.non_null(), span);
            if from.is_nullable() {
                quote_spanned!(span=> ::core::option::Option::map(#v, ::core::convert::Into::<#tt>::into))
            } else {
                quote_spanned!(span=> ::core::convert::Into::<#tt>::into(#v))
            }
        } else if self.user_class_rust(&t).is_some_and(|c| c.inherit == Inherit::Sealed) {
            // (a generic one's arguments unknown here: Rust's inference)
            let n = self.user_class_rust(&t).map_or(0, |c| c.type_params.len());
            let s = match to.non_null() {
                Ty::Named(_, a) if n > 0 && (a.len() != n || a.contains(&Ty::Unknown)) => {
                    let i = ident(&t, span);
                    let us = (0..n).map(|_| quote_spanned!(span=> _));
                    quote_spanned!(span=> #i<#(#us),*>)
                }
                to => {
                    let to = self.dyn_norm(&to);
                    self.rust_of_ty(&to, span)
                }
            };
            quote_spanned!(span=> ::core::convert::Into::<#s>::into(#v))
        } else {
            let tt = self.rust_of_ty(&to.non_null(), span);
            let f = self.fresh("shared", span);
            quote_spanned!(span=> { let #f: #tt = ::std::rc::Rc::new(#v); #f })
        };
        if to.is_nullable() && !from.is_nullable() {
            quote_spanned!(span=> ::core::option::Option::Some(#v))
        } else {
            v
        }
    }

    /// ((stage 14 WPD) The API interface values of several of the user's classes share — `NavBackStack(Home("abc"),
    /// Details(42))`, Kotlin's `T` their common supertype `NavKey` —: its trait's name, when the values are of two
    /// classes or more.)
    pub(crate) fn common_api_interface(&self, tys: &[Ty]) -> Option<String> {
        let names: Vec<&str> = tys
            .iter()
            .map(|t| match t {
                Ty::Named(n, _) => Some(n.as_str()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        if names.iter().all(|n| *n == names[0]) {
            return None;
        }
        let apis = |n: &str| -> Option<Vec<String>> {
            let d = self.decl_of(n)?;
            Some(
                self.ancestors(&d)
                    .into_iter()
                    .filter_map(|a| match a.kind {
                        SuperKind::Api(t) => Some(t),
                        _ => None,
                    })
                    .collect(),
            )
        };
        let first = apis(names[0])?;
        first.into_iter().find(|t| names[1..].iter().all(|n| apis(n).is_some_and(|ts| ts.contains(t))))
    }

    /// (stage 14 FINAL-T) The user's interface values of several of the user's classes share, the nearest —
    /// `listOf(Home, User)` of two objects of `SampleTabKey` (a `NavKey` too): Kotlin's most specific common
    /// supertype —, when the values are of two classes or more.
    pub(crate) fn common_user_interface(&self, tys: &[Ty]) -> Option<String> {
        let names: Vec<&str> = tys
            .iter()
            .map(|t| match t {
                Ty::Named(n, _) => Some(n.as_str()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        if names.iter().all(|n| *n == names[0]) {
            return None;
        }
        let users = |n: &str| -> Option<Vec<String>> {
            let d = self.decl_of(n)?;
            Some(
                self.ancestors(&d)
                    .into_iter()
                    .filter_map(|a| match a.kind {
                        SuperKind::Interface(t) if a.args.is_empty() => Some(t),
                        _ => None,
                    })
                    .collect(),
            )
        };
        let first = users(names[0])?;
        first.into_iter().find(|t| names[1..].iter().all(|n| users(n).is_some_and(|ts| ts.contains(t))))
    }

    /// (stage 17 K10) The nearest type two values of the user's classes of other classes are both of — an open
    /// class's or an interface's, of no type arguments, whose values are its shared objects (`Rc<dyn AnimalOpen>`):
    /// what `Dog("x") == Animal("x")` compares them as, the left one's `equals` asked of the right one. None for two
    /// values of one class, a value already a shared object, a type not the user's.
    pub(crate) fn common_open_ty(&self, a: &Ty, b: &Ty) -> Option<Ty> {
        let (Ty::Named(x, xa), Ty::Named(y, ya)) = (a, b) else { return None };
        if x == y || !xa.is_empty() || !ya.is_empty() || self.user_dyn_trait(x) || self.user_dyn_trait(y) {
            return None;
        }
        let shared = |n: &str| -> Option<Vec<String>> {
            let d = self.decl_of(n)?;
            let mut out = Vec::new();
            // (an open class's own objects are of it: `Animal("x")`)
            if let Some(c) = self.user_class_rust(n).filter(|c| c.is_dyn()) {
                out.push(c.value_rust());
            }
            for anc in self.ancestors(&d) {
                if !anc.args.is_empty() {
                    continue;
                }
                match &anc.kind {
                    SuperKind::Interface(t) => out.push(t.clone()),
                    SuperKind::Class(r) => {
                        if let Some(c) = self.user_class_rust(r).filter(|c| c.is_dyn()) {
                            out.push(c.value_rust());
                        }
                    }
                    _ => {}
                }
            }
            Some(out)
        };
        let (ours, theirs) = (shared(x)?, shared(y)?);
        ours.into_iter().find(|t| theirs.contains(t)).map(|t| Ty::named(&t))
    }

    /// The type a collection's elements of several user's types share: the sealed class they are cases of.
    pub(crate) fn common_sealed(&self, tys: &[Ty]) -> Option<Ty> {
        let names: Vec<&str> = tys
            .iter()
            .map(|t| match t {
                Ty::Named(n, _) => Some(n.as_str()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let first = self.decl_of(names.first()?)?;
        let sealed: Vec<String> = self
            .ancestors(&first)
            .into_iter()
            .filter_map(|a| match a.kind {
                SuperKind::Class(r) if self.user_class_rust(&r).is_some_and(|c| c.inherit == Inherit::Sealed) => {
                    Some(r)
                }
                _ => None,
            })
            .collect();
        sealed.into_iter().find(|s| names.iter().all(|n| *n == s || self.is_case_of(n, s))).map(|s| Ty::named(&s))
    }
}
