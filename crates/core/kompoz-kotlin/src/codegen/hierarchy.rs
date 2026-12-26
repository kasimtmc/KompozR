//! Kotlin's class hierarchies (stage 14 WPA): interfaces, open, abstract and sealed classes, the API's and the
//! crate's Rust base classes, and what a class deriving from them is made of.
//!
//! | Kotlin | Rust |
//! |---|---|
//! | `interface I : J { val p: T; fun f(): R; fun g() = … }` | `pub trait I: J { fn p(&self) -> T; fn f(&self) -> R; fn g(&self) -> R { … } }`; a root interface's trait (one with no interface above it) is a `kt::KtObject` and has the hidden methods a class's object answers Kotlin's `==`, `toString()` and casts with; its values `Rc<dyn I>` (`==`, `toString()`, `is`/`as` through them); a `suspend fun` gives a boxed future (`kt::KtFuture`: a trait object's method can't be `async`) |
//! | `fun interface F { fun f(x: A): R }` | the trait, implemented for the closures `Fn(A) -> R` (a suspending one's for the closures giving its future); `F { x -> … }` (SAM) is `Rc::new(closure)` as an `Rc<dyn F>` |
//! | `abstract class B(val p: T) : I { abstract fun f(); open fun g() = …; fun h() = … }` | `pub struct BBase` (its state: the constructor's properties, the body's, in cells; its base class's within), `pub trait BOpen: I` (the members: abstract ones required, the others provided, their bodies hidden methods `__kz_b_g` a subclass's `super.g()` calls; `__kz_b(&self) -> &BBase`, `__kz_b_init(…)` running its initializers); Kotlin's type `B` is `Rc<dyn BOpen>` |
//! | `open class B(…)` | the same, and the class itself: `pub struct B` (an object of it, a subclass of `BOpen` adding nothing), its constructor `B(…)` |
//! | `class C(…) : B(args), I` | the class (its shape: data, plain, object, enum) holding `__kz_super: BBase`, its initializer calling `BOpen::__kz_b_init(self, args)` first; `impl BOpen for C`, `impl I for C`, … (each supertype above it): what it overrides its own members (`C::f(self)`), what a class between overrides that class's hidden body, the rest the traits' defaults |
//! | `sealed class S { data object A : S(); data class B(…) : S() }` (or `sealed interface`) | `pub enum S { A(SA), B(SB), … }` of its subclasses (nested and the file's), `From` each, `KtAs` each (`is`/`as`), `==` with each; its members (`SOpen`) and interfaces the enum's too, through the case it holds; `when (s) { is S.A -> … }` a `match` |
//! | `sealed class Outcome<out T> { data class Done<out T>(val value: T) : Outcome<T>(); object Loading : Outcome<Nothing>() }` | `pub enum Outcome<T> { Done(OutcomeDone<T>), Loading(OutcomeLoading) }` (its state, `OutcomeBase`, of none of `T`'s values); a case of `Nothing` one type in every `Outcome<T>` (`impl<T> From<OutcomeLoading> for Outcome<T>`, its traits implemented for every argument: `impl<__KzN0> OutcomeOpen<__KzN0> for OutcomeLoading`), Kotlin's `Nothing` elsewhere `kt::KtNothing`; `when`/`is` give the case of the value's arguments (`OutcomeDone<i32>` of an `Outcome<Int>`); `this is Done` in a member the receiver smart-cast (`kt::kt_as_this`) |
//! | `class V : ViewModel()` (an API base: a trait with a doc line ``Kotlin: `abstract class ViewModel` ``) | `impl ViewModel for V`: its state (`view_model_impl`: a `ViewModelImpl` the object holds, made of the super constructor's arguments), its overrides (`onCleared`), its `new_instance` (Kotlin's reflective constructor: none, or a `SavedStateHandle`), `ViewModelRef` (`viewModel<V>()` gives the handle) |
//! | `class P : Greeting()` (a Rust trait of the crate with a doc line ``Kotlin: `open class Greeting` ``) | `impl Greeting for P`, its overrides |
//!
//! Kotlin's `x is T`/`x as T` of an interface's value go through `kt::KtAs` implemented for the trait object
//! (`dyn I`): the object's class (a downcast), else what the object says it is too (another interface, a sealed
//! class: its `__kz_cast`).

use super::class::{ClassAst, ClassDecl, MemberCx, Shape, substitute};
use super::names::{ident, snake};
use super::resolve::*;
use super::types::TypePos;
use super::{FnState, Gen, last_segment, respan};
use crate::ast::*;
use crate::index;
use crate::pos::Loc;
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use std::collections::HashMap;

mod base;
mod coerce;
mod impls;
mod interface;
mod object_class;
mod open;
mod sealed;
mod smart_cast;
mod trait_members;

/// The API's interfaces whose traits are `Debug` themselves (a supertrait): a user's trait below one is.
const API_DEBUG_TRAITS: &[&str] = &["NavKey", "Scene", "OverlayScene", "NavigationEventInfo", "RequestExtrasKey"];

/// How a case of a generic sealed class (`data class Success<out T>(val data: T) : Outcome<T>()`, `object Loading :
/// Outcome<Nothing>()`) takes the class's type arguments.
#[derive(Clone, Debug)]
pub(crate) struct CaseMap {
    /// The case's type arguments in the sealed class's type parameters (`Success<T>` of `Outcome<T>`).
    pub case_args: Vec<Type>,
    /// Each type argument of the sealed class the case fixes (`IntCase : S<Int>`); none: any (`Nothing`, or one of
    /// the case's type parameters).
    pub fixed: Vec<Option<Type>>,
}

/// What may derive from a class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Inherit {
    Final,
    Open,
    Abstract,
    Sealed,
}

impl Inherit {
    pub(crate) fn of(m: &Modifiers, shape: Shape) -> Inherit {
        if m.has(ModifierKind::Sealed) {
            Inherit::Sealed
        } else if m.has(ModifierKind::Abstract) && shape != Shape::Interface {
            Inherit::Abstract
        } else if m.has(ModifierKind::Open) && shape != Shape::Interface {
            Inherit::Open
        } else {
            Inherit::Final
        }
    }
}

/// What a supertype is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SuperKind {
    /// A user's interface (its trait's Rust name).
    Interface(String),
    /// A user's open, abstract or sealed class (its Rust name).
    Class(String),
    /// An abstract or open class of the API or of the crate's Rust (a trait).
    Base(index::Base),
    /// An interface the API has as a trait.
    Api(String),
}

/// A supertype as written: what it is, its type (its arguments), its constructor's arguments.
#[derive(Clone, Debug)]
pub(crate) struct SuperRef {
    pub kind: SuperKind,
    pub ty: Type,
    pub args: Option<Vec<Arg>>,
    pub loc: Loc,
}

/// A supertype of a class, direct or not, its type arguments in the class's own terms.
#[derive(Clone, Debug)]
pub(crate) struct Ancestor {
    pub kind: SuperKind,
    pub args: Vec<Type>,
}

/// A method of a user's trait, as the classes implementing it write it.
#[derive(Clone, Debug)]
pub(crate) struct Sig {
    /// Kotlin's member it is of (a property's name for its getter and setter).
    pub kotlin: String,
    pub rust: String,
    /// Its parameters: Rust's names and value types.
    pub params: Vec<(proc_macro2::Ident, TokenStream)>,
    pub ret: Option<TokenStream>,
    pub suspend: bool,
    pub role: Role,
    /// Its parameter count in Kotlin (a function's).
    pub arity: usize,
    /// It has no body: a class implementing the trait must give it.
    pub required: bool,
    /// (stage 16) A composable function: `#[track_caller]` where it is written, its call site the composition's key.
    pub composable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Function,
    Getter,
    Setter,
    /// A hidden one: a body (`__kz_b_g`), the base's state (`__kz_b`), its initializer, the root's.
    Hidden,
}

/// Where a class's object keeps its base class's part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A plain class's object: `self.__kz_this.__kz_super`.
    Plain,
    /// A data class's value: `self.__kz_super` (shared by its copies).
    Data,
    /// An object's state: `Self::__kz_state().__kz_super`.
    Object,
    /// An enum class's entry: no base class.
    Enum,
    /// An open class's trait, its state the class's base part (`self.__kz_b()`).
    Trait,
    /// An object expression's struct: `self.__kz_super`.
    Local,
}

/// The supertypes written after a class's or an object's name.
pub(crate) fn written_supers(a: &ClassAst) -> &[SuperType] {
    match a {
        ClassAst::Class(c) => &c.supers,
        ClassAst::Object(o) => &o.supers,
    }
}

pub(crate) fn members_of_ast(a: &ClassAst) -> &[Member] {
    match a {
        ClassAst::Class(c) => &c.body.members,
        ClassAst::Object(o) => &o.body.members,
    }
}

pub(crate) fn type_args_of(t: &Type) -> Vec<Type> {
    match &t.kind {
        TypeKind::Named(segs) => segs
            .last()
            .map(|s| {
                s.args
                    .iter()
                    .filter_map(|a| match a {
                        TypeArg::Type { ty, .. } => Some(ty.clone()),
                        TypeArg::Star(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Whether a member is written `override`.
pub(crate) fn is_override(m: &Modifiers) -> bool {
    m.has(ModifierKind::Override)
}

/// A class's member a supertype's method is overridden by: a function (by its name and arity), a property (by its
/// name), a constructor's property.
pub(crate) fn overrides(members: &[Member], ctor: &[ConstructorParam], sig: &Sig) -> bool {
    match sig.role {
        Role::Function => members.iter().any(|m| {
            matches!(m, Member::Decl(Decl::Function(f)) if is_override(&f.modifiers) && f.name.name == sig.kotlin
                && f.params.len() == sig.arity
                // ((stage 16) a member extension overrides one: its signature's value `__kz_ext` first)
                && f.receiver.is_some() == sig.params.first().is_some_and(|(n, _)| n == "__kz_ext"))
        }),
        Role::Getter | Role::Setter => {
            members.iter().any(|m| {
                matches!(m, Member::Decl(Decl::Property(p)) if is_override(&p.modifiers)
                    && matches!(&p.binding, Binding::Name(n) if n.name == sig.kotlin))
            }) || ctor
                .iter()
                .any(|cp| cp.property.is_some() && is_override(&cp.param.modifiers) && cp.param.name.name == sig.kotlin)
        }
        Role::Hidden => false,
    }
}

impl Gen<'_, '_> {
    /// (stage 17 K11) The Rust name a class (of Rust name `owner`, members `members`) gives its override of a trait's
    /// method `s`: a function's own (`title_0` where the class has a property `title` too, the trait's `title`), else
    /// the trait's.
    pub(crate) fn overrider_rust(&self, owner: &str, members: &[Member], s: &Sig) -> String {
        if s.role != Role::Function {
            return s.rust.clone();
        }
        let candidates: Vec<&Function> = members
            .iter()
            .filter_map(|m| match m {
                Member::Decl(Decl::Function(f))
                    if is_override(&f.modifiers)
                        && f.name.name == s.kotlin
                        && f.params.len() == s.arity
                        && f.receiver.is_some() == s.params.first().is_some_and(|(n, _)| n == "__kz_ext") =>
                {
                    Some(&**f)
                }
                _ => None,
            })
            .collect();
        // (an overload of the trait's — `take(x: Int)` and `take(x: String)` — named as the trait names it: its own
        // name; the one override of its name and arity under another — `title_0` beside a property — that one)
        let names: Vec<String> = candidates.iter().map(|f| self.member_fn_rust(owner, f)).collect();
        match names.as_slice() {
            [one] => one.clone(),
            _ => s.rust.clone(),
        }
    }

    // ---- What a class derives from ---------------------------------------------------------------------------------

    /// The declaration of a user's type, by its Rust name.
    pub(crate) fn decl_of(&self, rust: &str) -> Option<ClassDecl> {
        self.classes.decls.iter().find(|d| d.info.rust == rust).cloned()
    }

    /// A supertype's name resolved: a user's interface or class, a base class, an API interface.
    pub(crate) fn super_kind(&self, name: &str) -> Option<SuperKind> {
        if let Some(c) = self.user_class(name) {
            return Some(if c.shape == Shape::Interface && c.inherit != Inherit::Sealed {
                SuperKind::Interface(c.rust.clone())
            } else {
                SuperKind::Class(c.rust.clone())
            });
        }
        // ((stage 16 K3) Compose's `DelegatingNode`: KompozR's `Modifier.Node` class delegates (`ModifierNodeBase`'s
        // `delegate`))
        if last_segment(name) == "DelegatingNode" {
            return index::base("ModifierNodeBase").map(SuperKind::Base);
        }
        // (a nested type Rust names otherwise: `ViewModelProvider.Factory` → `ViewModelProviderFactory`)
        let last = index::rust_type(name).unwrap_or_else(|| last_segment(name));
        if let Some(b) = index::base(last) {
            return Some(SuperKind::Base(b));
        }
        trait_object(last).map(|_| SuperKind::Api(last.to_string()))
    }

    /// A class's supertypes as written, resolved (those that aren't known: an error said so where it is written).
    pub(crate) fn supers_of(&self, d: &ClassDecl) -> Vec<SuperRef> {
        let mut out = Vec::new();
        for s in written_supers(&d.ast) {
            let Some(name) = s.ty.simple_name() else { continue };
            // (inside the class it is nested in, a sibling by its own name: `Step(2)` of `Wizard.Step` — first, as
            // Kotlin's innermost name: `Home` of `NavBackStackSerializerSamples.Home` beside another object's `Home`)
            let nested = || {
                let outer = d.outer.as_ref().and_then(|o| self.user_class_rust(o))?;
                self.super_kind(&format!("{}.{name}", outer.kotlin))
                    .filter(|k| matches!(k, SuperKind::Interface(_) | SuperKind::Class(_)))
            };
            let kind = nested().or_else(|| self.super_kind(&name));
            if let Some(kind) = kind {
                out.push(SuperRef { kind, ty: s.ty.clone(), args: s.constructor_args.clone(), loc: s.loc });
            }
        }
        out
    }

    /// A class's base class: a user's (an open, abstract or sealed one) or a base of the API's.
    pub(crate) fn superclass(&self, d: &ClassDecl) -> Option<SuperRef> {
        self.supers_of(d).into_iter().find(|s| {
            matches!(&s.kind, SuperKind::Base(_))
                || matches!(&s.kind, SuperKind::Class(r) if self.user_class_rust(r).is_some_and(|c| c.shape != Shape::Interface))
        })
    }

    /// Every supertype of a class, nearest first, each once, its type arguments in the class's terms.
    pub(crate) fn ancestors(&self, d: &ClassDecl) -> Vec<Ancestor> {
        let mut out: Vec<Ancestor> = Vec::new();
        let mut queue: Vec<(ClassDecl, HashMap<String, Type>)> = vec![(d.clone(), HashMap::new())];
        let mut next = 0;
        while next < queue.len() {
            let (cur, binds) = queue[next].clone();
            next += 1;
            for s in self.supers_of(&cur) {
                let args: Vec<Type> = type_args_of(&s.ty).iter().map(|t| substitute(t, &binds)).collect();
                if out.iter().any(|a| a.kind == s.kind) {
                    continue;
                }
                out.push(Ancestor { kind: s.kind.clone(), args: args.clone() });
                if let SuperKind::Interface(r) | SuperKind::Class(r) = &s.kind
                    && let Some(sd) = self.decl_of(r)
                {
                    let b: HashMap<String, Type> = sd.info.type_params.iter().cloned().zip(args).collect();
                    queue.push((sd, b));
                }
            }
        }
        out
    }

    /// (stage 17 K12) The user's supertypes of a value of `ty` (its class's interfaces and base classes, nearest
    /// first), each as its values' type: where the value is taken as one of them — an extension of a supertype
    /// called on it (`fun Sized.thrice()` of a `Box2`), as Kotlin's subtyping does.
    pub(crate) fn user_supertypes(&self, ty: &Ty) -> Vec<Ty> {
        let Some(own) = ty.non_null().owner().map(str::to_string) else { return Vec::new() };
        let Some(d) = self.decl_of(&own).or_else(|| {
            // (an open class's objects' trait: the class)
            self.classes.decls.iter().find(|d| d.info.value_rust() == own).cloned()
        }) else {
            return Vec::new();
        };
        // (an open class's own object, `Base(1)`, is one of its objects' trait first: `fun Base.g()`'s)
        let own_open =
            Some(&d.info).filter(|c| c.is_dyn() && c.value_rust() != own).map(|c| Ty::named(&c.value_rust()));
        own_open
            .into_iter()
            .chain(self.ancestors(&d).into_iter().filter_map(|a| match a.kind {
                SuperKind::Interface(r) | SuperKind::Class(r) => {
                    let c = self.user_class_rust(&r)?;
                    let args: Vec<Ty> = a.args.iter().map(|t| self.dyn_norm(&self.ty_of(t))).collect();
                    (args.len() == c.type_params.len()).then(|| Ty::Named(c.value_rust(), args))
                }
                _ => None,
            }))
            .filter(|t| t.owner() != Some(own.as_str()))
            .collect()
    }

    /// (stage 17 K12) A value of `from` as its supertype `to` ([`Gen::user_supertypes`]): coerced (a class's value
    /// made the shared object), or an object of an interface or open class as one above it (Rust's trait upcasting
    /// of `Rc<dyn Sub>` to `Rc<dyn Base>`, written by the type of a binding).
    pub(crate) fn as_supertype(&mut self, v: TokenStream, from: &Ty, to: &Ty, span: Span) -> TokenStream {
        if self.coerces(from, to) {
            return self.coerce(v, from, to, span);
        }
        let tt = self.rust_of_ty(to, span);
        let f = self.fresh("up", span);
        quote_spanned!(span=> { let #f: #tt = #v; #f })
    }

    /// The classes a class derives from, nearest first: its base class, that one's, … (the user's).
    pub(crate) fn class_chain(&self, d: &ClassDecl) -> Vec<ClassDecl> {
        let mut out = Vec::new();
        let mut cur = d.clone();
        let mut first = true;
        while let Some(s) = self.superclass(&cur) {
            let SuperKind::Class(r) = &s.kind else { break };
            let Some(sd) = self.decl_of(r) else { break };
            // ((stage 16) an open class's own objects' class (`open_class_itself`) derives from the open class of
            // its name: that one, then what it derives from)
            let own_open = first && sd.info.rust == d.info.rust && sd.info.inherit != Inherit::Final;
            first = false;
            if out.iter().any(|x: &ClassDecl| x.info.rust == sd.info.rust) || (sd.info.rust == d.info.rust && !own_open)
            {
                break;
            }
            out.push(sd.clone());
            cur = sd;
        }
        out
    }

    /// (stage 17 K9) The body of `Any`'s member `kotlin` (`toString`, `equals`, `hashCode`; `params` its parameters)
    /// a class inherits from its base classes: the nearest one overriding it — its members trait's hidden method, as
    /// a path the class's object is given to (`AnimalOpen::__kz_animal_open_to_string_kt`) —, as Kotlin's virtual
    /// call of it on a class that doesn't override it itself gives. None when no base class overrides it (`Any`'s
    /// then), or the nearest declares it abstract (the class must override it then, as Kotlin says). `final_only`: a
    /// data class's (or data object's) — Kotlin generates its own unless a base class's is `final`.
    pub(crate) fn inherited_any_member(
        &self,
        d: &ClassDecl,
        kotlin: &str,
        params: usize,
        final_only: bool,
        span: Span,
    ) -> Option<TokenStream> {
        for c in self.class_chain(d) {
            let found = members_of_ast(&c.ast).iter().find_map(|m| match m {
                Member::Decl(Decl::Function(f)) if f.name.name == kotlin && f.params.len() == params => Some(f),
                _ => None,
            });
            let Some(f) = found else { continue };
            if f.body.is_none() || (final_only && !f.modifiers.has(ModifierKind::Final)) {
                return None;
            }
            let t = c.info.members_trait()?;
            let rust = match kotlin {
                "toString" => "to_string_kt",
                "equals" => "equals_kt",
                _ => "hash_code_kt",
            };
            let h = ident(&Self::hidden_name(&t, rust), span);
            let t = ident(&t, span);
            return Some(quote_spanned!(span=> #t::#h));
        }
        None
    }

    /// An ancestor's trait, as a type (`Feed<i32>`, `PlateOpen`, `ViewModel`), or as a path to call its functions
    /// through (`Feed::<i32>`).
    pub(crate) fn ancestor_trait(&mut self, a: &Ancestor, turbofish: bool, span: Span) -> TokenStream {
        let name = match &a.kind {
            SuperKind::Interface(r) => r.clone(),
            SuperKind::Class(r) => self.user_class_rust(r).and_then(|c| c.members_trait()).unwrap_or_default(),
            SuperKind::Base(b) => b.rust.to_string(),
            SuperKind::Api(n) => n.clone(),
        };
        // ((stage 20) an API trait the prelude doesn't bring into scope by its path: `DrawModifierNode`)
        let i = match &a.kind {
            // ((stage 20) kt's, `LinkedHashMap`'s: by its kt path)
            SuperKind::Base(b) if super::callbacks::kt_base(*b) => {
                let (kt, i) = (self.kt(span), ident(&name, span));
                quote!(#kt::#i)
            }
            SuperKind::Base(_) | SuperKind::Api(_) => self.outside_trait(&name, span).unwrap_or_else(|| {
                let i = ident(&name, span);
                quote!(#i)
            }),
            _ => {
                let i = ident(&name, span);
                quote!(#i)
            }
        };
        let args: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
        // ((WPA-rest) a base of the second kind's trait of no type parameters, `NavTypeImpl`: Kotlin's `T` its
        // associated type's)
        let args = match &a.kind {
            SuperKind::Base(b) if !b.value.is_empty() && index::generics(b.rust).is_none_or(|g| g.is_empty()) => {
                Vec::new()
            }
            _ => args,
        };
        match (args.is_empty(), turbofish) {
            (true, _) => quote_spanned!(span=> #i),
            (false, false) => quote_spanned!(span=> #i<#(#args),*>),
            (false, true) => quote_spanned!(span=> #i::<#(#args),*>),
        }
    }

    /// A type argument's Rust (`Nothing`: kt's `KtNothing`, `!` being unstable there).
    pub(crate) fn type_arg(&mut self, t: &Type) -> TokenStream {
        if is_nothing(t) {
            let span = self.span(t.loc);
            let kt = self.kt(span);
            return quote_spanned!(span=> #kt::KtNothing);
        }
        self.rust_type(t, TypePos::Value)
    }

    /// The user's trait an ancestor is (an interface's, a class's members'), with its declaration.
    pub(crate) fn ancestor_decl(&self, a: &Ancestor) -> Option<ClassDecl> {
        match &a.kind {
            SuperKind::Interface(r) | SuperKind::Class(r) => self.decl_of(r),
            _ => None,
        }
    }

    /// The first root trait among a trait's own and its ancestors (the one whose hidden methods answer `==`,
    /// `toString()` and casts), as a path.
    /// (`args`: the trait's type arguments, none for its own type parameters)
    pub(crate) fn root_path(&mut self, d: &ClassDecl, args: Option<&[Type]>, span: Span) -> TokenStream {
        let args: Vec<Type> = match args {
            Some(a) => a.to_vec(),
            None => d.info.type_params.iter().map(|p| named_type(p, Loc::default())).collect(),
        };
        let binds: HashMap<String, Type> = d.info.type_params.iter().cloned().zip(args.iter().cloned()).collect();
        let own = Ancestor {
            kind: if d.info.shape == Shape::Interface && d.info.inherit != Inherit::Sealed {
                SuperKind::Interface(d.info.rust.clone())
            } else {
                SuperKind::Class(d.info.rust.clone())
            },
            args,
        };
        let mut all = vec![own];
        all.extend(
            self.ancestors(d)
                .into_iter()
                .map(|a| Ancestor { kind: a.kind, args: a.args.iter().map(|t| substitute(t, &binds)).collect() }),
        );
        let root = all.into_iter().find(|a| self.ancestor_decl(a).is_some_and(|x| self.is_root(&x)));
        match root {
            Some(r) => self.ancestor_trait(&r, true, span),
            None => quote_spanned!(span=> ::core::unreachable),
        }
    }

    /// Whether an open, abstract or sealed class's state (`XBase`) has its type parameters: a sealed class's hasn't
    /// (its cases' `Nothing` arguments hold it whatever the type arguments are).
    pub(crate) fn base_generic(&self, rust: &str) -> bool {
        self.user_class_rust(rust).is_some_and(|c| {
            !c.type_params.is_empty()
                && (c.inherit != Inherit::Sealed
                    // ((stage 14 FINAL-T) a sealed one holding its type parameters' values: its cases' arguments)
                    || self.decl_of(rust).is_some_and(|d| matches!(&d.ast, ClassAst::Class(k) if sealed_state_typed(k).is_some())))
        })
    }

    /// Whether a user's trait is a root (no user's trait above it: it declares the hidden methods).
    pub(crate) fn is_root(&self, d: &ClassDecl) -> bool {
        !self.supers_of(d).iter().any(|s| match &s.kind {
            SuperKind::Interface(_) => true,
            SuperKind::Class(r) => self.user_class_rust(r).is_some_and(|c| c.members_trait().is_some()),
            _ => false,
        })
    }

    // ---- Generics ------------------------------------------------------------------------------------------------

    /// A class's type parameters declared (`<T: Clone + 'static>`, the bounds its uses need) and used (`<T>`).
    /// (what an impl and a constructor declare, what names them, what the struct declares: the bounds every use
    /// needs, `Clone + 'static`)
    pub(crate) fn class_generics(&mut self, d: &ClassDecl, span: Span) -> (TokenStream, TokenStream, TokenStream) {
        self.class_generics_of(d, true, span)
    }

    /// (stage 16 K5) An inner class's own type parameters' list, without its outer class's: what the outer class's
    /// method making it declares (the outer's impl has the others).
    pub(crate) fn inner_own_generics(&mut self, d: &ClassDecl, span: Span) -> TokenStream {
        self.class_generics_of(d, false, span).0
    }

    fn class_generics_of(
        &mut self,
        d: &ClassDecl,
        with_outer: bool,
        span: Span,
    ) -> (TokenStream, TokenStream, TokenStream) {
        let list = self.class_type_params(d, with_outer, span);
        if list.is_empty() {
            return (quote!(), quote!(), quote!());
        }
        let names: Vec<proc_macro2::Ident> = list.iter().map(|(n, _)| ident(n, span)).collect();
        let decl: Vec<&TokenStream> = list.iter().map(|(_, b)| b).collect();
        // (a struct's own: none, its impls' bounds the uses', as the `#[named(type)]` builder's names it)
        (
            quote_spanned!(span=> <#(#decl),*>),
            quote_spanned!(span=> <#(#names),*>),
            quote_spanned!(span=> <#(#names),*>),
        )
    }

    /// A class's type parameters (an inner one's outer class's first, `with_outer`), each named and with the bounds
    /// its uses need (`T`, `T: Clone + 'static`).
    pub(crate) fn class_type_params(
        &mut self,
        d: &ClassDecl,
        with_outer: bool,
        span: Span,
    ) -> Vec<(String, TokenStream)> {
        let (params, data) = match &d.ast {
            ClassAst::Class(c) => (c.type_params.clone(), d.info.shape == Shape::Data),
            ClassAst::Object(_) => (Vec::new(), false),
        };
        // (an inner class's: its outer class's too, first)
        let mut all: Vec<TypeParam> = Vec::new();
        if with_outer
            && let Some(o) = &d.info.inner
            && let Some(od) = self.decl_of(o)
            && let ClassAst::Class(oc) = &od.ast
        {
            all.extend(oc.type_params.iter().cloned());
        }
        all.extend(params);
        if all.is_empty() {
            return Vec::new();
        }
        let members = members_of_ast(&d.ast).to_vec();
        let ctor: Vec<ConstructorParam> = match &d.ast {
            ClassAst::Class(c) => c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect(),
            ClassAst::Object(_) => Vec::new(),
        };
        let mut uses = super::generics::Uses::of_class(&members, &ctor, data);
        // (an inner class's: what its outer class's members need of them too, which it calls)
        if let Some(o) = &d.info.inner
            && let Some(od) = self.decl_of(o)
            && let ClassAst::Class(oc) = &od.ast
        {
            let octor: Vec<ConstructorParam> = oc.primary_constructor.iter().flat_map(|p| p.params.clone()).collect();
            let ou = super::generics::Uses::of_class(&oc.body.members, &octor, od.info.shape == Shape::Data);
            uses.all |= ou.all;
            uses.shown.extend(ou.shown);
            uses.compared.extend(ou.compared);
            uses.hashed.extend(ou.hashed);
        }
        // (what its supertypes need of the arguments it gives them: `class X<T> : Holder<T>(…)`)
        let pnames: Vec<String> = all.iter().map(|p| p.name.name.clone()).collect();
        for s in written_supers(&d.ast) {
            self.uses_through(&s.ty, &pnames, &mut uses);
        }
        let bounded = self.type_param_bounds(&all, &uses, false, span);
        all.iter().map(|p| p.name.name.clone()).zip(bounded).collect()
    }
}

/// The API's trait a type is the shared trait object of (`Rc<dyn ViewModel>`: an API interface's or base's), if it is.
pub(crate) fn api_shared(t: &Ty) -> Option<String> {
    let Ty::Named(p, a) = t else { return None };
    if !matches!(p.as_str(), "Rc" | "Arc") {
        return None;
    }
    let [Ty::Named(n, _)] = a.as_slice() else { return None };
    (n != "KtObject" && (index::base(n).is_some_and(|b| b.value.is_empty()) || trait_object(n).is_some()))
        .then(|| n.clone())
}

/// (stage 14 M3NODE) The API's trait a type is the boxed trait object of (`Box<dyn ModifierNode>`), if it is.
pub(crate) fn api_boxed(t: &Ty) -> Option<String> {
    let Ty::Named(p, a) = t else { return None };
    if p != "Box" {
        return None;
    }
    let [Ty::Named(n, _)] = a.as_slice() else { return None };
    (n != "KtObject" && trait_object(n).is_some()).then(|| n.clone())
}

/// Whether a type is Kotlin's `Any` (`Rc<dyn kt::KtObject>`).
pub(crate) fn is_any(t: &Ty) -> bool {
    matches!(t, Ty::Named(n, a) if n == "Rc" && matches!(a.as_slice(), [Ty::Named(k, x)] if k == "KtObject" && x.is_empty()))
}

/// A type's name as Rust's names of its items take it (`PlateOpen` → `plate_open`).
pub(crate) fn type_snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// An API trait's method's parameter types and result, by its Kotlin name.
fn api_sig(
    t: &str,
    name: &str,
    arity: usize,
    _kind: SuperKind,
    paths: &super::OutsidePaths,
) -> Option<(Vec<TokenStream>, Option<TokenStream>)> {
    let item =
        index::lookup(name).iter().find(|i| i.via == t && i.kind == index::Kind::Method && i.params.len() == arity)?;
    let span = Span::call_site();
    let parse = |s: &str| -> TokenStream { paths.types(s.parse().unwrap_or_else(|_| quote!(_)), span) };
    let params = item.params.iter().map(|p| parse(p.ty)).collect();
    let ret = (item.ret.trim() != "()").then(|| parse(item.ret));
    Some((params, ret))
}

/// Where a generic class's own state (its constructor's properties, its body's stored ones) is written with one of
/// its type parameters, if it is.
fn sealed_state_typed(c: &Class) -> Option<Loc> {
    let names: Vec<&str> = c.type_params.iter().map(|t| t.name.name.as_str()).collect();
    let mentions = |t: &Type| type_mentions(t, &names);
    for cp in c.primary_constructor.iter().flat_map(|p| &p.params) {
        if cp.property.is_some() && cp.param.ty.as_ref().is_some_and(mentions) {
            return Some(cp.param.loc);
        }
    }
    for m in &c.body.members {
        if let Member::Decl(Decl::Property(p)) = m
            && !matches!(p.init, PropertyInit::None)
            && p.ty.as_ref().is_some_and(mentions)
        {
            return Some(p.loc);
        }
    }
    None
}

/// Whether a type names one of `names` (a type parameter) anywhere in it.
pub(crate) fn type_mentions(t: &Type, names: &[&str]) -> bool {
    match &t.kind {
        TypeKind::Named(segs) => segs.iter().any(|s| {
            (segs.len() == 1 && s.args.is_empty() && names.contains(&s.name.name.as_str()))
                || s.args.iter().any(|a| matches!(a, TypeArg::Type { ty, .. } if type_mentions(ty, names)))
        }),
        TypeKind::Function(f) => {
            f.params.iter().any(|p| type_mentions(&p.ty, names))
                || type_mentions(&f.result, names)
                || f.receiver.as_ref().is_some_and(|r| type_mentions(r, names))
        }
        TypeKind::Error => false,
    }
}

/// The supertypes' `Nothing` arguments replaced by type parameters of their impls' own (`__KzN0`), and those
/// parameters by supertype ([`ancestor_key`]).
fn nothing_params(ancestors: Vec<Ancestor>, loc: Loc) -> (Vec<Ancestor>, HashMap<String, Vec<String>>) {
    let mut out = Vec::new();
    let mut params = HashMap::new();
    for mut a in ancestors {
        let mut own = Vec::new();
        for t in &mut a.args {
            if is_nothing(t) {
                let n = format!("__KzN{}", own.len());
                *t = named_type(&n, loc);
                own.push(n);
            }
        }
        params.insert(ancestor_key(&a), own);
        out.push(a);
    }
    (out, params)
}

/// Whether a type is Kotlin's `Nothing`.
pub(crate) fn is_nothing(t: &Type) -> bool {
    !t.nullable
        && matches!(&t.kind, TypeKind::Named(s) if s.len() == 1 && s[0].args.is_empty() && s[0].name.name == "Nothing")
}

/// A supertype's key among a class's (its kind).
fn ancestor_key(a: &Ancestor) -> String {
    format!("{:?}", a.kind)
}

/// `<…>` of an impl's type parameters with `extra` ones added (bounded as every value's: `Clone + 'static`).
fn with_params(g_decl: &TokenStream, extra: &[String], span: Span) -> TokenStream {
    if extra.is_empty() {
        return g_decl.clone();
    }
    let toks: Vec<proc_macro2::TokenTree> = g_decl.clone().into_iter().collect();
    let inner: TokenStream =
        if toks.len() >= 2 { toks[1..toks.len() - 1].iter().cloned().collect() } else { TokenStream::new() };
    let extra = extra.iter().map(|n| {
        let i = ident(n, span);
        quote_spanned!(span=> #i: ::core::clone::Clone + 'static)
    });
    if inner.is_empty() { quote_spanned!(span=> <#(#extra),*>) } else { quote_spanned!(span=> <#inner, #(#extra),*>) }
}

/// A named type of a name alone (`T`).
pub(crate) fn named_type(name: &str, loc: Loc) -> Type {
    Type {
        kind: TypeKind::Named(vec![TypeSegment {
            name: Ident { name: name.to_string(), backticked: false, loc },
            args: Vec::new(),
        }]),
        nullable: false,
        annotations: Vec::new(),
        loc,
    }
}

/// `<T, U>` of type parameters' names.
pub(crate) fn generic_use_names(names: &[String], span: Span) -> TokenStream {
    if names.is_empty() {
        return quote!();
    }
    let names = names.iter().map(|p| ident(p, span));
    quote_spanned!(span=> <#(#names),*>)
}

/// `<T, U>` of type parameters.
pub(crate) fn generic_use(params: &[TypeParam], span: Span) -> TokenStream {
    if params.is_empty() {
        return quote!();
    }
    let names = params.iter().map(|p| ident(&p.name.name, span));
    quote_spanned!(span=> <#(#names),*>)
}

/// `T: Clone + 'static, …` of type parameters (an impl's of a trait object's, its blanket impl's).
fn g_decl_inner(params: &[TypeParam], span: Span) -> Vec<TokenStream> {
    params
        .iter()
        .map(|p| {
            let i = ident(&p.name.name, span);
            quote_spanned!(span=> #i: ::core::clone::Clone + 'static)
        })
        .collect()
}

/// The variants' names of a sealed class's cases, as identifiers.
fn ident_list(cases: &[(String, String)], span: Span) -> Vec<proc_macro2::Ident> {
    cases.iter().map(|(v, _)| ident(v, span)).collect()
}

/// A getter's body as a function's (`val big get() = …` → `fun big() = …`).
pub(crate) fn getter_function(p: &Property, n: &Ident, g: &Accessor) -> Function {
    Function {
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
    }
}

/// (stage 16) A class made by its secondary constructors only: none primary, some secondary.
pub(crate) fn made_by_secondaries(c: &Class) -> bool {
    c.primary_constructor.is_none() && c.body.members.iter().any(|m| matches!(m, Member::Constructor(_)))
}

/// (stage 16) Whether a trait's members have a composable function with a body (its hidden composable takes the
/// trait's shared object: `class::composable_virtual`).
pub(crate) fn has_composable_body(members: &[Member]) -> bool {
    members.iter().any(|m| matches!(m, Member::Decl(Decl::Function(f)) if f.is_kompozable() && f.body.is_some()))
}

/// (stage 16) `fn __kz_shared_x(&self) -> Rc<dyn X>;` of a trait with a composable body: the object as Kotlin's
/// value of it, which each class implementing the trait gives (`class_impls`).
fn shared_decl(members: &[Member], trait_name: &str, g_use: &TokenStream, span: Span) -> Option<TokenStream> {
    if !has_composable_body(members) {
        return None;
    }
    let shared = format_ident!("__kz_shared_{}", type_snake(trait_name), span = span);
    let t = ident(trait_name, span);
    Some(quote_spanned! {span=>
        #[doc(hidden)]
        fn #shared(&self) -> ::std::rc::Rc<dyn #t #g_use>;
    })
}

/// The hidden methods a root trait declares, with the defaults an object without a class of its own (an object
/// expression, a closure) answers with: identity, Kotlin's default text, no other types.
fn root_hidden(span: Span, kt: &TokenStream) -> TokenStream {
    quote_spanned! {span=>
        #[doc(hidden)]
        fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
            ::core::ptr::addr_eq(self as *const Self as *const (), other as *const dyn ::core::any::Any as *const ())
        }
        #[doc(hidden)]
        fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
            let name = ::std::any::type_name::<Self>();
            let name = name.split('<').next().unwrap_or(name);
            let name = name.rsplit("::").next().unwrap_or(name);
            __kz_out.push_str(&#kt::default_to_string(name, self as *const Self as *const ()));
        }
        // ((stage 17 K9) Kotlin's `hashCode()` of the object: its class's, `kt::KtHashCode`; the identity's here)
        #[doc(hidden)]
        fn __kz_hash_code(&self) -> i32 {
            #kt::identity_hash_code(self as *const Self as *const ())
        }
        #[doc(hidden)]
        fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
            let _ = to;
            ::core::option::Option::None
        }
        // ((stage 16 K4) the object itself and its class: an adapter of the interface's variance gives its object's)
        #[doc(hidden)]
        fn __kz_object(&self) -> &dyn ::core::any::Any {
            #kt::KtObject::as_any(self)
        }
        #[doc(hidden)]
        fn __kz_class(&self) -> #kt::KtRuntimeClass {
            #kt::KtClassOf::kt_class_of(self)
        }
    }
}

/// The root hidden methods as signatures (an enum delegating them).
fn root_sigs() -> Vec<Sig> {
    ["__kz_eq", "__kz_write", "__kz_cast", "__kz_hash_code"]
        .iter()
        .map(|r| Sig {
            kotlin: String::new(),
            rust: r.to_string(),
            params: Vec::new(),
            ret: (*r == "__kz_hash_code").then(|| quote!(i32)),
            suspend: false,
            role: Role::Hidden,
            arity: 0,
            required: false,
            composable: false,
        })
        .collect()
}

/// A method of a signature with a body.
fn sig_with_body(s: &Sig, body: TokenStream, span: Span, kt: &TokenStream) -> TokenStream {
    let m = ident(&s.rust, span);
    let ps = s.params.iter().map(|(n, t)| quote_spanned!(span=> #n: #t));
    let ret = match (&s.ret, s.suspend) {
        (Some(r), true) => quote_spanned!(span=> -> #kt::KtFuture<'_, #r>),
        (None, true) => quote_spanned!(span=> -> #kt::KtFuture<'_, ()>),
        (Some(r), false) => quote_spanned!(span=> -> #r),
        (None, false) => quote!(),
    };
    // ((stage 16) a composable's: its caller's call site the composition's key, through the trait too)
    let caller = if s.composable { quote_spanned!(span=> #[track_caller]) } else { quote!() };
    quote_spanned!(span=> #caller fn #m(&self, #(#ps),*) #ret { #body })
}

/// An API trait's method written with its index signature, its body given.
/// (stage 16 K5) [`api_method`], for an adapter's forwarding of an API trait (`variance`).
pub(crate) fn api_method_pub(
    item: &index::Item,
    body: TokenStream,
    paths: &super::OutsidePaths,
    span: Span,
) -> TokenStream {
    api_method(item, body, paths, span)
}

fn api_method(item: &index::Item, body: TokenStream, paths: &super::OutsidePaths, span: Span) -> TokenStream {
    api_method_bound(item, body, &HashMap::new(), paths, span)
}

/// [`api_method`] of a generic trait's method, its type parameters `binds` (the trait's arguments).
fn api_method_bound(
    item: &index::Item,
    body: TokenStream,
    binds: &HashMap<String, TokenStream>,
    paths: &super::OutsidePaths,
    span: Span,
) -> TokenStream {
    // ((stage 20) the API's names the prelude doesn't have by their paths: `&mut ContentDrawScope`)
    let parse = |t: &str| -> TokenStream {
        if binds.is_empty() {
            paths.types(t.parse().unwrap_or_else(|_| quote!(_)), span)
        } else {
            paths.types(super::callbacks::substituted(t, binds, span), span)
        }
    };
    let m = ident(item.rust, span);
    let ps = item.params.iter().map(|p| {
        let n = ident(p.rust, span);
        let t = parse(p.ty);
        quote_spanned!(span=> #n: #t)
    });
    let ret = if item.ret.trim() == "()" {
        quote!()
    } else {
        let r = parse(item.ret);
        quote_spanned!(span=> -> #r)
    };
    let recv = match item.receiver {
        index::Receiver::RefMut => quote_spanned!(span=> &mut self),
        index::Receiver::Value => quote_spanned!(span=> self),
        _ => quote_spanned!(span=> &self),
    };
    quote_spanned!(span=> fn #m(#recv, #(#ps),*) #ret { #body })
}

/// An API base's state: its accessor (a required method giving `&State`) and the state's type.
fn base_state(b: index::Base) -> Option<(&'static str, String)> {
    for r in b.required {
        let item = index::ITEMS
            .iter()
            .copied()
            .chain(index::overlay::items())
            .find(|i| i.via == b.rust && i.rust == *r && i.params.is_empty());
        if let Some(i) = item
            && let Some(state) = i.ret.trim().strip_prefix('&')
        {
            return Some((i.rust, state.trim().to_string()));
        }
    }
    None
}

/// Where a class's base part at `depth` below it is (0: its own `__kz_super`).
fn base_path(place: Place, depth: usize, span: Span) -> TokenStream {
    let mut p = match place {
        Place::Plain => quote_spanned!(span=> &self.__kz_this.__kz_super),
        Place::Data => quote_spanned!(span=> &*self.__kz_super),
        Place::Object => quote_spanned!(span=> &Self::__kz_state().__kz_super),
        Place::Local => quote_spanned!(span=> &self.__kz_super),
        Place::Enum | Place::Trait => quote_spanned!(span=> ::core::unreachable!()),
    };
    for _ in 0..depth {
        p = quote_spanned!(span=> &(#p).__kz_super);
    }
    p
}

use quote::ToTokens;

/// (stage 16 K4) A class's override's argument as its API trait's method gives it: a value the trait lends
/// (`density: &Density` of `Shape.createOutline`) that the class's own method takes as Kotlin's value (`density:
/// Density`) a copy of it; else the parameter itself.
fn lent_value_arg(p: &Param, api: &index::Param, span: Span) -> TokenStream {
    let n = ident(&snake(&p.name.name), span);
    let lent = api.ty.trim().strip_prefix('&').map(str::trim).filter(|t| {
        !t.starts_with("mut ")
            && !t.starts_with("dyn ")
            && t.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')
    });
    let kotlin = p.ty.as_ref().filter(|t| !t.nullable).and_then(|t| match &t.kind {
        // ((stage 18 E) a nested type by its whole name: `ColumnCartesianLayerModel.Entry`)
        TypeKind::Named(segs) if segs.iter().all(|s| s.args.is_empty()) => {
            let whole = segs.iter().map(|s| s.name.name.as_str()).collect::<Vec<_>>().join(".");
            index::rust_type(&whole).or_else(|| segs.last().map(|s| s.name.name.as_str()))
        }
        _ => None,
    });
    match (lent, kotlin) {
        (Some(l), Some(k)) if l.rsplit("::").next() == Some(index::rust_type(k).unwrap_or(k)) && l != "str" => {
            quote_spanned!(span=> ::core::clone::Clone::clone(#n))
        }
        _ => n.into_token_stream(),
    }
}
