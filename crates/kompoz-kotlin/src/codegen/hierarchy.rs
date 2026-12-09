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
        let i = ident(&name, span);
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

    // ---- Interfaces ----------------------------------------------------------------------------------------------

    /// An interface: a trait (see the module's doc).
    pub(crate) fn interface_trait(&mut self, d: &ClassDecl) -> TokenStream {
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let info = d.info.clone();
        let span = self.span(c.loc);
        let kt = self.kt(span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let name = ident(&info.rust, self.span(c.name.loc));
        let allow = super::class::class_allow(span);
        let uses = super::generics::Uses::of_class(&c.body.members, &[], false);
        let g_decl = self.type_param_list(&c.type_params, &uses, false, span);
        let g_use = generic_use(&c.type_params, span);
        // (its provided methods' bounds: a where clause each, the trait's own parameters free)
        let bounds = self.type_param_bounds(&c.type_params, &uses, false, span);
        let saved_where = std::mem::replace(
            &mut self.classes.trait_where,
            if bounds.is_empty() { quote!() } else { quote_spanned!(span=> where #(#bounds),*) },
        );
        let mut supertraits = Vec::new();
        // ((stage 18) one of the API's generic fun interfaces, `CustomStyle<MyScope>`: its function the trait's own
        // (`refine::inherited_sams`), its values the API interface's too)
        let mut sam_bridges = Vec::new();
        for s in self.supers_of(d) {
            let a = Ancestor { kind: s.kind.clone(), args: type_args_of(&s.ty) };
            match &s.kind {
                SuperKind::Api(n) if crate::refine::API_SAMS.iter().any(|(t, _, _)| t == n) => {
                    sam_bridges.push((n.clone(), s.ty.clone()))
                }
                SuperKind::Interface(_) | SuperKind::Api(_) => supertraits.push(self.ancestor_trait(&a, false, span)),
                _ => self.error(s.loc, "an interface derives from interfaces only"),
            }
        }
        // ((stage 18) a style scope of the crate's, `interface MediaPlayerStyleScope : StyleScope`: lent as Rust lends
        // the style scope (`&dyn`, its implementations the node's build's), not a Kotlin object of its own)
        let lent = self.lent_scope_name(&info.kotlin);
        let root = self.is_root(d) && !lent;
        if root {
            supertraits.push(quote_spanned!(span=> #kt::KtObject));
        }
        let cx = MemberCx {
            owner: info.rust.clone(),
            shape: Shape::Interface,
            companion: info.companion.clone(),
            outers: Vec::new(),
        };
        let mut items = Vec::new();
        for m in &c.body.members {
            match m {
                Member::Decl(Decl::Function(f)) => items.extend(self.trait_function(f, &cx, &info.rust)),
                Member::Decl(Decl::Property(p)) => items.extend(self.trait_property(p, &cx, &info.rust)),
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Init(b) => self.error(b.loc, "an interface has no `init` blocks"),
                Member::Constructor(s) => self.error(s.loc, "an interface has no constructors"),
            }
        }
        if root {
            items.push(root_hidden(span, &self.kt(span)));
        }
        items.extend(shared_decl(&c.body.members, &info.rust, &g_use, span));
        self.classes.trait_where = saved_where;
        let companion = match &info.companion {
            Some(cc) => {
                let ci = ident(cc, span);
                quote_spanned! {span=>
                    #allow
                    impl #g_decl dyn #name #g_use {
                        #[allow(non_upper_case_globals)]
                        pub const Companion: #ci = #ci {};
                    }
                }
            }
            None => quote!(),
        };
        let fun = if info.fun_interface { self.fun_interface_impl(d, &g_decl, span) } else { quote!() };
        let bridges: Vec<TokenStream> = sam_bridges.iter().map(|(api, ty)| self.sam_bridge(d, api, ty, span)).collect();
        let (dyn_impls, adapter) = if lent {
            (self.lent_scope_by_style_scope(d, span), quote!())
        } else {
            // ((stage 16 K4) the adapter Kotlin's variance of it makes one object of other type arguments with)
            (self.dyn_impls(d, span), self.variance_adapter(d, span))
        };
        let ext = self.trait_ext(&info.rust, &c.type_params, &vis, span);
        quote_spanned! {span=>
            #allow
            #vis trait #name #g_use: #(#supertraits)+* { #(#items)* }
            #ext
            #companion
            #fun
            #(#bridges)*
            #dyn_impls
            #adapter
        }
    }

    /// (stage 18) A fun interface's values as the API's generic fun interface it derives from ([`crate::refine::
    /// API_SAMS`]): `impl CustomStyle<dyn MediaPlayerStyleScope + '_> for dyn MediaPlayerStyle`, its function the
    /// trait's (what `scope.apply(style)` runs).
    fn sam_bridge(&mut self, d: &ClassDecl, api: &str, ty: &Type, span: Span) -> TokenStream {
        let Some((_, kotlin, index)) = crate::refine::API_SAMS.iter().find(|(t, _, _)| *t == api) else {
            return quote!();
        };
        let TypeKind::Named(segs) = &ty.kind else { return quote!() };
        let Some(TypeArg::Type { ty: scope, .. }) = segs.last().and_then(|l| l.args.get(*index)) else {
            return quote!();
        };
        if !self.lent_scope(scope) {
            return quote!();
        }
        let scope = self.rust_type(scope, TypePos::Value);
        let name = ident(&d.info.rust, span);
        let api = ident(api, span);
        let m = ident(&snake(kotlin), span);
        let allow = super::class::class_allow(span);
        quote_spanned! {span=>
            #allow
            impl<'s> #api<#scope + 's> for dyn #name {
                fn #m(&self, scope: &(#scope + 's)) {
                    #name::#m(self, scope)
                }
            }
        }
    }

    /// (stage 18) A style scope of the crate's made of the style scope (Kotlin's `object : StyleScope by this,
    /// MediaPlayerStyleScope {}`): `impl MediaPlayerStyleScope for StyleScopeRef<'_> {}`, when it has nothing of its own
    /// to give (every member with a body).
    fn lent_scope_by_style_scope(&mut self, d: &ClassDecl, span: Span) -> TokenStream {
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let abstract_member = c.body.members.iter().any(|m| match m {
            Member::Decl(Decl::Function(f)) => f.body.is_none(),
            Member::Decl(Decl::Property(p)) => matches!(p.init, PropertyInit::None) && p.getter.is_none(),
            _ => false,
        });
        if abstract_member || !c.type_params.is_empty() {
            return quote!();
        }
        let name = ident(&d.info.rust, span);
        let allow = super::class::class_allow(span);
        let foundation = super::respan(self.cx.paths.foundation.clone(), span);
        quote_spanned! {span=>
            #allow
            impl #name for #foundation::style::StyleScopeRef<'_> {}
        }
    }

    /// `impl<F: Fn(A) -> R> F for F`: a fun interface's closures (a suspending function's give its future).
    fn fun_interface_impl(&mut self, d: &ClassDecl, g_decl: &TokenStream, span: Span) -> TokenStream {
        let Some(sig) = self.trait_sigs(d, &[]).into_iter().find(|s| s.required && s.role == Role::Function) else {
            self.error(d.info_loc(), "a fun interface has one abstract function");
            return quote!();
        };
        let name = ident(&d.info.rust, span);
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let g_use = generic_use(&c.type_params, span);
        let inner: Vec<TokenStream> = g_decl_inner(&c.type_params, span);
        let tys: Vec<&TokenStream> = sig.params.iter().map(|(_, t)| t).collect();
        let names: Vec<&proc_macro2::Ident> = sig.params.iter().map(|(n, _)| n).collect();
        let m = ident(&sig.rust, span);
        let out = sig.ret.clone().unwrap_or_else(|| quote_spanned!(span=> ()));
        let kt = self.kt(span);
        let _ = g_decl;
        let allow = super::class::class_allow(span);
        if sig.suspend {
            quote_spanned! {span=>
                #allow
                impl<#(#inner,)* __KzF, __KzFut> #name #g_use for __KzF
                where
                    __KzF: ::core::ops::Fn(#(#tys),*) -> __KzFut + 'static,
                    __KzFut: ::core::future::Future<Output = #out> + 'static,
                {
                    fn #m(&self, #(#names: #tys),*) -> #kt::KtFuture<'_, #out> {
                        ::std::boxed::Box::pin(self(#(#names),*))
                    }
                }
            }
        } else {
            quote_spanned! {span=>
                #allow
                impl<#(#inner,)* __KzF: ::core::ops::Fn(#(#tys),*) -> #out + 'static> #name #g_use for __KzF {
                    fn #m(&self, #(#names: #tys),*) -> #out {
                        self(#(#names),*)
                    }
                }
            }
        }
    }

    /// What a user's trait object is to Kotlin: `==` and `toString()` of the object it holds, `is`/`as` (see the
    /// module's doc).
    fn dyn_impls(&mut self, d: &ClassDecl, span: Span) -> TokenStream {
        let kt = self.kt(span);
        let Some(t) = d.info.members_trait() else { return quote!() };
        let name = ident(&t, span);
        let (tps, g_use) = match &d.ast {
            ClassAst::Class(c) => (c.type_params.clone(), generic_use(&c.type_params, span)),
            ClassAst::Object(_) => (Vec::new(), quote!()),
        };
        let inner = g_decl_inner(&tps, span);
        let g = if inner.is_empty() { quote!() } else { quote_spanned!(span=> <#(#inner),*>) };
        let root = self.root_path(d, None, span);
        let allow = super::class::class_allow(span);
        // ((stage 14 WPD) below an API trait that is `Debug` itself (`open class Home : NavKey`): Rust's already)
        let debug = if self
            .ancestors(d)
            .iter()
            .any(|a| matches!(&a.kind, SuperKind::Api(t) if API_DEBUG_TRAITS.contains(&t.as_str())))
        {
            quote!()
        } else {
            quote_spanned! {span=>
                #allow
                impl #g ::core::fmt::Debug for dyn #name #g_use {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        f.write_str(&#kt::KtToString::kt_to_string(self))
                    }
                }
            }
        };
        // ((stage 14 FINAL-T) a trait of the user's exception classes: its value a Kotlin exception, `e is
        // IllegalStateException`, `throw e`)
        let throwable = match self.exception_root(d) {
            Some((_, _, rt)) => {
                let rt = ident(&rt, span);
                quote_spanned! {span=>
                    #allow
                    impl #g #kt::KtThrowableObject for dyn #name #g_use {
                        fn kt_throwable(&self) -> #kt::Throwable {
                            #rt::__kz_throwable(self)
                        }
                    }
                }
            }
            None => quote!(),
        };
        quote_spanned! {span=>
            #throwable
            #allow
            impl #g ::core::cmp::PartialEq for dyn #name #g_use {
                fn eq(&self, other: &Self) -> bool {
                    #root::__kz_eq(self, #root::__kz_object(other))
                }
            }
            // ((stage 17 K10) its objects as keys — Rust's sets and maps of `Rc<dyn …>` —: Kotlin's `hashCode()` and
            // `equals`, the object's class's)
            #allow
            impl #g ::core::cmp::Eq for dyn #name #g_use {}
            #allow
            impl #g ::core::hash::Hash for dyn #name #g_use {
                fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
                    state.write_i32(#root::__kz_hash_code(self))
                }
            }
            #allow
            impl #g #kt::KtToString for dyn #name #g_use {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #root::__kz_write(self, __kz_out)
                }
            }
            // ((stage 17 K9) `hashCode()`: the object's class's)
            #allow
            impl #g #kt::KtHashCode for dyn #name #g_use {
                fn kt_hash_code(&self) -> i32 {
                    #root::__kz_hash_code(self)
                }
            }
            #allow
            impl #g ::core::fmt::Display for dyn #name #g_use {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }
            #debug
            #allow
            impl<#(#inner,)* __KzT: ::core::any::Any + ::core::clone::Clone> #kt::KtAs<__KzT> for dyn #name #g_use {
                fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
                    #kt::kt_dyn_as::<__KzT>(#root::__kz_object(self), || {
                        #root::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
                    })
                }
            }
        }
    }

    // ---- A trait's members -----------------------------------------------------------------------------------------

    /// The hidden name of a trait's member's body (`__kz_plate_describe`).
    pub(crate) fn hidden_name(trait_owner: &str, rust: &str) -> String {
        format!("__kz_{}_{}", type_snake(trait_owner), rust.trim_start_matches("r#"))
    }

    /// A trait's function: required (abstract), or its body a hidden method and the function calling it (an
    /// override of a supertype's: the hidden method alone, what the supertype's impls call).
    fn trait_function(&mut self, f: &Function, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
        // ((stage 16) `tailrec`: a loop; the modifiers a member may have, as a class's)
        if f.modifiers.has(ModifierKind::Tailrec) {
            return self.trait_function(&super::tailrec::rewrite(f), cx, owner);
        }
        self.check_member_fn_modifiers(f);
        // (a generic one with a body: a method of the trait's extension trait, implemented for every value of it —
        // its objects too, `dyn I` —, which a trait object's own methods can't be)
        // ((stage 14 FINAL-T) Kotlin's virtual call of it: the object's class's override when the object is of a
        // class of the text overriding it — `generic_dispatch` —; an abstract one's body that alone)
        if !f.type_params.is_empty() {
            // ((stage 16 K3) an open class's (or an interface's) override of a supertype's generic function: its body
            // a hidden method of its extension trait, which the supertype's dispatch calls for the objects whose
            // nearest override it is, `generic_dispatch`)
            if is_override(&f.modifiers) {
                // ((stage 17 K11) its Rust name beside a property of its name: `size_t`)
                let hidden = Self::hidden_name(owner, &self.member_fn_rust(&cx.owner, f));
                let m = self.trait_fn(f, cx, &hidden, true);
                self.classes.trait_ext.push(m);
                return Vec::new();
            }
            // ((stage 17 K11) its body alone besides, under its hidden name: what a subclass's `super.f(x)` calls, past
            // the dispatch to the overrides)
            if f.body.is_some() {
                let rust = self.member_fn_rust(&cx.owner, f);
                let hidden = Self::hidden_name(owner, &rust);
                let m = self.trait_fn(f, cx, &hidden, true);
                self.classes.trait_ext.push(m);
            }
            let dispatch = self.generic_dispatch(owner, f);
            // ((stage 16 K5) an interface of a variance adapter: its erased form, which an adapter answers, asked
            // first — `variance::erased_generic`)
            let erased = self.erased_generic(owner, f, cx);
            let dispatch = match &erased {
                Some((_, ask)) => quote!(#ask #dispatch),
                None => dispatch,
            };
            let f = &if f.body.is_none() {
                let mut g = f.clone();
                let msg = format!("abstract function {} called on an object that doesn't override it", f.name.name);
                let todo = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(Expr {
                            kind: ExprKind::Name(Ident { name: "TODO".into(), backticked: false, loc: f.loc }),
                            loc: f.loc,
                        }),
                        type_args: Vec::new(),
                        args: vec![Arg {
                            name: None,
                            spread: false,
                            value: Expr {
                                kind: ExprKind::String(StringLit {
                                    parts: vec![StringPart::Text { text: msg, loc: f.loc }],
                                    raw: false,
                                }),
                                loc: f.loc,
                            },
                            loc: f.loc,
                        }],
                        trailing_lambda: None,
                    },
                    loc: f.loc,
                };
                // ((stage 16 K3) a composable one's (it gives nothing): a statement)
                g.body = Some(if f.is_kompozable() {
                    FunctionBody::Block(Block {
                        stmts: vec![Stmt { kind: StmtKind::Expr(todo), loc: f.loc }],
                        braced: true,
                        loc: f.loc,
                    })
                } else {
                    FunctionBody::Expr(todo)
                });
                g
            } else {
                f.clone()
            };
            let saved = std::mem::replace(&mut self.classes.dispatch, dispatch);
            let rust = self.member_fn_rust(&cx.owner, f);
            self.record_rust_name(f.name.loc, &rust);
            let m = self.trait_fn(f, cx, &rust, true);
            self.classes.dispatch = saved;
            self.classes.trait_ext.push(m);
            return erased.map(|(decl, _)| decl).into_iter().collect();
        }
        // ((stage 16) a composable one: `class::composable_virtual`)
        if f.is_kompozable() {
            return self.composable_virtual(f, cx, owner);
        }
        let rust = self.member_fn_rust(&cx.owner, f);
        self.record_rust_name(f.name.loc, &rust);
        let Some(body) = &f.body else {
            return vec![self.trait_fn(f, cx, &rust, false)];
        };
        let _ = body;
        let hidden = Self::hidden_name(owner, &rust);
        let mut out = vec![self.trait_fn(f, cx, &hidden, true)];
        if !is_override(&f.modifiers) {
            out.push(self.trait_forward(f, cx, &rust, &hidden));
        }
        out
    }

    /// (stage 14 FINAL-T) The start of a generic function's body of a trait's extension trait (`fun <T> wrap(x: T)`
    /// of `open class Box`, or of an interface): Kotlin's virtual call, the object's class's override — each class
    /// of the text (not generic) deriving from the trait's class and overriding the function (an object expression
    /// with one is such a class, `class::find_locals`) tried by the object's class (`as_any`), its own method
    /// called; else the body that follows (the class's own, or none of an abstract one's).
    pub(crate) fn generic_dispatch(&mut self, owner: &str, f: &Function) -> TokenStream {
        let span = self.span(f.loc);
        let kt = self.kt(span);
        if f.is_suspend() {
            return quote!();
        }
        let Some(od) = self.classes.decls.iter().find(|d| d.info.members_trait().as_deref() == Some(owner)).cloned()
        else {
            return quote!();
        };
        let rust = self.member_fn_rust_cased(owner, f);
        let names: Vec<proc_macro2::Ident> =
            f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
        // ((stage 16 K3) a function's value: the trait's method has the shared closure, the class's method takes a
        // closure — one calling it)
        let args: Vec<TokenStream> = f
            .params
            .iter()
            .zip(&names)
            .map(|(p, n)| match p.ty.as_ref().map(|t| &t.kind) {
                Some(TypeKind::Function(ft)) if !p.ty.as_ref().is_some_and(|t| t.nullable) => {
                    let xs: Vec<proc_macro2::Ident> =
                        (0..ft.params.len()).map(|k| format_ident!("__kz_a{}", k, span = span)).collect();
                    quote_spanned!(span=> { let __kz_f = ::core::clone::Clone::clone(&#n); move |#(#xs),*| __kz_f(#(#xs),*) })
                }
                _ => quote_spanned!(span=> #n),
            })
            .collect();
        let tps: Vec<proc_macro2::Ident> = f.type_params.iter().map(|t| ident(&t.name.name, span)).collect();
        // ((stage 16 K5) a generic trait's (`Shelf<T>`): the class's object is of its one implementation, `Shelf<Dog>`,
        // so its `T` is `Dog` there — each value given and the result as that type, `kt_same_type`)
        let trait_params: Vec<&str> = od.info.type_params.iter().map(String::as_str).collect();
        let args: Vec<TokenStream> = if od.info.type_params.is_empty() {
            args
        } else {
            f.params
                .iter()
                .zip(&names)
                .zip(args)
                .map(|((p, n), a)| match p.ty.as_ref().map(|t| &t.kind) {
                    _ if !p.ty.as_ref().is_some_and(|t| type_mentions(t, &trait_params)) => a,
                    Some(TypeKind::Function(ft)) if !p.ty.as_ref().is_some_and(|t| t.nullable) => {
                        let xs: Vec<proc_macro2::Ident> =
                            (0..ft.params.len()).map(|k| format_ident!("__kz_a{}", k, span = span)).collect();
                        quote_spanned!(span=> {
                            let __kz_f = ::core::clone::Clone::clone(&#n);
                            move |#(#xs),*| #kt::kt_same_type(__kz_f(#(#kt::kt_same_type(#xs)),*))
                        })
                    }
                    _ => quote_spanned!(span=> #kt::kt_same_type(#a)),
                })
                .collect()
        };
        let same = |call: TokenStream| {
            if f.result.as_ref().is_some_and(|t| type_mentions(t, &trait_params)) {
                quote_spanned!(span=> #kt::kt_same_type(#call))
            } else {
                call
            }
        };
        let mut out = TokenStream::new();
        let overrides = |d: &ClassDecl| {
            members_of_ast(&d.ast).iter().any(|m| {
                matches!(m, Member::Decl(Decl::Function(g))
                    if is_override(&g.modifiers) && g.name.name == f.name.name && g.params.len() == f.params.len()
                        && g.type_params.len() == f.type_params.len())
            })
        };
        for d in self.classes.decls.clone() {
            // (a class whose objects are of its own Rust type: a final one, an open one's own objects)
            if !d.own || !d.info.type_params.is_empty() || d.info.rust == od.info.rust {
                continue;
            }
            if !matches!(d.info.shape, Shape::Data | Shape::Plain | Shape::Object)
                || !matches!(d.info.inherit, Inherit::Final | Inherit::Open)
            {
                continue;
            }
            let derives = self.ancestors(&d).iter().any(|a| match &a.kind {
                SuperKind::Class(r) | SuperKind::Interface(r) => *r == od.info.rust,
                _ => false,
            });
            if !derives {
                continue;
            }
            // ((stage 16 K3) the override nearest it: its own, or an open class's between it and the trait's class
            // — `open class Middle : Wrapper { override fun <T> wrap(…) }`, `class Leaf : Middle()` —, that class's
            // body a method of its extension trait, `trait_function`)
            let mut at = Some(d.clone());
            let mut found = None;
            while let Some(c) = at {
                if c.info.rust == od.info.rust {
                    break;
                }
                if overrides(&c) {
                    found = Some(c);
                    break;
                }
                at = self.superclass(&c).and_then(|s| match s.kind {
                    SuperKind::Class(r) => self.decl_of(&r),
                    _ => None,
                });
            }
            let Some(c) = found else { continue };
            let k = ident(&d.info.rust, span);
            let call = match c.info.members_trait() {
                Some(t) if c.info.inherit != Inherit::Final => {
                    let ext = format_ident!("{t}Ext", span = span);
                    let h = ident(&Self::hidden_name(&t, &rust), span);
                    quote_spanned!(span=> #ext::#h::<#(#tps),*>(__kz_o, #(#args),*))
                }
                _ => {
                    // ((stage 17 K11) the override's own Rust name in its class: `wide_t` beside a property `wide`)
                    let own = members_of_ast(&c.ast).iter().find_map(|m| match m {
                        Member::Decl(Decl::Function(g))
                            if is_override(&g.modifiers)
                                && g.name.name == f.name.name
                                && g.params.len() == f.params.len()
                                && g.type_params.len() == f.type_params.len() =>
                        {
                            Some(self.member_fn_rust_cased(&c.info.rust, g))
                        }
                        _ => None,
                    });
                    let m = ident(own.as_deref().unwrap_or(&rust), span);
                    quote_spanned!(span=> #k::#m::<#(#tps),*>(__kz_o, #(#args),*))
                }
            };
            let call = same(call);
            out.extend(quote_spanned! {span=>
                if let ::core::option::Option::Some(__kz_o) = #kt::KtObject::as_any(self).downcast_ref::<#k>() {
                    return #call;
                }
            });
        }
        out
    }

    /// `fn f(&self, a: A) -> R { self.__kz_b_f(a) }`.
    fn trait_forward(&mut self, f: &Function, cx: &MemberCx, rust: &str, hidden: &str) -> TokenStream {
        let span = self.span(f.loc);
        let (params, ret) = self.trait_signature(f, cx);
        let names: Vec<proc_macro2::Ident> = params.iter().map(|(n, _)| n.clone()).collect();
        let ps = params.iter().map(|(n, t)| quote_spanned!(span=> #n: #t));
        let i = ident(rust, self.span(f.name.loc));
        let h = ident(hidden, span);
        let wc = self.classes.trait_where.clone();
        quote_spanned!(span=> fn #i(&self, #(#ps),*) #ret #wc { self.#h(#(#names),*) })
    }

    /// A trait method's parameters (value types) and result (`-> R`, a suspending one's `-> kt::KtFuture<'_, R>`).
    pub(crate) fn trait_signature(
        &mut self,
        f: &Function,
        cx: &MemberCx,
    ) -> (Vec<(proc_macro2::Ident, TokenStream)>, TokenStream) {
        let span = self.span(f.loc);
        let mut params = Vec::new();
        // ((stage 16) a member extension's: the value it extends first, lent — `__kz_ext: &i32` —, as a class's is)
        if let Some(r) = &f.receiver {
            let t = self.rust_type(r, TypePos::Value);
            let t = if self.lent_mut(r) { quote_spanned!(span=> &mut #t) } else { quote_spanned!(span=> &#t) };
            params.push((ident("__kz_ext", span), t));
        }
        for p in &f.params {
            let n = self.name_ident(&snake(&p.name.name), p.name.loc);
            let t = match &p.ty {
                Some(t) => self.rust_type(t, TypePos::Value),
                None => quote_spanned!(span=> _),
            };
            params.push((n, t));
        }
        let ret_text = self.member_ret_text(f, cx);
        let unit = Ty::from_rust(&ret_text) == Ty::Unit;
        let out = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => Some(self.rust_type(t, TypePos::Value)),
            Some(_) => None,
            None if !unit => {
                let ty = Ty::from_rust(&ret_text);
                let written: Option<TokenStream> = (!ret_text.contains('_')).then(|| ret_text.parse().ok()).flatten();
                if ty.is_vague()
                    && let Some(t) = written
                {
                    Some(respan(t, span))
                } else if ty.is_vague() {
                    self.error(
                        f.name.loc,
                        format!(
                            "write `{}`'s return type: its expression's type isn't one KompozR can tell",
                            f.name.name
                        ),
                    );
                    None
                } else {
                    Some(self.rust_of_ty(&ty, span))
                }
            }
            None => None,
        };
        let kt = self.kt(span);
        let ret = match (f.is_suspend(), out) {
            (true, Some(o)) => quote_spanned!(span=> -> #kt::KtFuture<'_, #o>),
            (true, None) => quote_spanned!(span=> -> #kt::KtFuture<'_, ()>),
            (false, Some(o)) => quote_spanned!(span=> -> #o),
            (false, None) => quote!(),
        };
        (params, ret)
    }

    /// A trait's function as Rust's: `fn name(&self, …) -> R;` without a body, else with its body translated (the
    /// trait's value `self`, its other members in scope).
    pub(crate) fn trait_fn(&mut self, f: &Function, cx: &MemberCx, rust: &str, with_body: bool) -> TokenStream {
        let span = self.span(f.loc);
        let (params, ret) = self.trait_signature(f, cx);
        let generics = if f.type_params.is_empty() { quote!() } else { self.fn_generics(f, span) };
        let i = ident(rust, if with_body { span } else { self.span(f.name.loc) });
        let ps: Vec<TokenStream> = params.iter().map(|(n, t)| quote_spanned!(span=> #n: #t)).collect();
        if !with_body {
            return quote_spanned!(span=> fn #i #generics (&self, #(#ps),*) #ret;);
        }
        let ret_text = self.member_ret_text(f, cx);
        let ret_ty = Ty::from_rust(&ret_text);
        let unit = ret_ty == Ty::Unit;
        let suspend = f.is_suspend();
        // ((stage 16 K3) a generic composable of an interface or open class (a method of its extension trait, see
        // `trait_function`): its body composes, through the caller's place (`#[track_caller]`)
        let composable = f.is_kompozable();
        self.fun = FnState {
            kompozable: composable,
            nullable_result: ret_ty.is_nullable(),
            shared_result: None,
            result: Some(ret_ty.clone()),
        };
        self.enter_member(cx, &f.name.name, true);
        self.in_async = suspend;
        self.inline_async = false;
        // ((stage 16) a member extension's value: the innermost implicit receiver, `this`)
        let renamed;
        let f = match &f.receiver {
            Some(r) => {
                let lent_mut = self.lent_mut(r);
                self.receivers.push(ImplicitReceiver {
                    rust: "__kz_ext".into(),
                    ty: r.simple_name().map(|n| owner_name(last_segment(&n))).unwrap_or_default(),
                    value: self.ty_of(r),
                    labels: vec![f.name.name.clone()],
                    depth: 0,
                    by_ref: true,
                    by_mut: lent_mut,
                    owned_used: Default::default(),
                });
                if r.nullable {
                    self.declare("this", "__kz_ext".into(), LocalKind::Param, self.ty_of(r));
                    renamed = super::this_name::renamed(f);
                    &renamed
                } else {
                    f
                }
            }
            None => f,
        };
        for p in &f.params {
            let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            // ((stage 16 K3) a function's: the trait's method takes the shared closure, `trait_signature`)
            let shared = matches!(ty, Ty::Fun(_));
            let ty = match ty {
                Ty::Fun(mut f) => {
                    f.shared = true;
                    Ty::Fun(f)
                }
                t => t,
            };
            self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
            if shared && let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(&p.name.name)) {
                l.shared_closure = true;
            }
        }
        let body = match &f.body {
            Some(FunctionBody::Block(b)) => self.fn_block(b, unit),
            Some(FunctionBody::Expr(e)) if unit => {
                let s = self.stmt_expr(e);
                quote!(#s;)
            }
            Some(FunctionBody::Expr(e)) => {
                let want = super::expr::Want { some: ret_ty.is_nullable(), result: true, ..Default::default() };
                self.value_want(e, want)
            }
            None => quote!(),
        };
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let lets = self.member_lets(cx, span);
        let dispatch = std::mem::take(&mut self.classes.dispatch);
        if composable {
            // (the object's own override called before the body composes: a jump out of its group would leave it
            // open)
            let wc = self.classes.trait_where.clone();
            return quote_spanned! {span=>
                #[track_caller]
                fn #i #generics (&self, #(#ps),*) #ret #wc {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #dispatch
                    #rt::kompozable_block!({ #lets #rt::named_args!(#kz_types { #body }) })
                }
            };
        }
        let inner = quote_spanned! {span=>
            #[allow(unused_imports)]
            use #kt::ext::*;
            #dispatch
            #lets
            #rt::named_args!(#kz_types { #body })
        };
        let wc = self.classes.trait_where.clone();
        if suspend {
            quote_spanned!(span=> fn #i #generics (&self, #(#ps),*) #ret #wc { ::std::boxed::Box::pin(async move { #inner }) })
        } else {
            quote_spanned!(span=> fn #i #generics (&self, #(#ps),*) #ret #wc { #inner })
        }
    }

    /// A trait's property: an abstract one's getter (and setter) required, a getter's body as a function's.
    fn trait_property(&mut self, p: &Property, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
        let Binding::Name(n) = &p.binding else {
            return vec![self.destructuring_member(p.loc)];
        };
        // ((stage 16) a member extension property: its accessors' functions, `class::ext_property`)
        if p.receiver.is_some() {
            let Some((_, g, s)) = super::class::ext_property::accessors(p) else { return Vec::new() };
            let mut out = self.trait_function(&g, cx, owner);
            if let Some(s) = s {
                out.extend(self.trait_function(&s, cx, owner));
            }
            return out;
        }
        let pspan = self.span(p.loc);
        let rust = snake(&n.name);
        if let Some(g) = &p.getter
            && g.body.is_some()
            && matches!(p.init, PropertyInit::None)
        {
            let f = getter_function(p, n, g);
            let mut out = self.trait_function(&f, cx, owner);
            // ((stage 16) a `var`'s setter: its body the trait's too — an interface has no field to set, Kotlin's
            // rule, so it has one)
            if p.is_var() {
                match p.setter.as_ref().and_then(|s| s.body.clone().map(|b| (s, b))) {
                    Some((s, body)) => {
                        let mut param = s.param.clone().unwrap_or(Param {
                            annotations: Vec::new(),
                            modifiers: Modifiers::default(),
                            name: Ident { name: "value".into(), backticked: false, loc: s.loc },
                            ty: None,
                            default: None,
                            read_by_default: false,
                            loc: s.loc,
                        });
                        param.ty = param.ty.or_else(|| p.ty.clone()).or_else(|| g.ty.clone());
                        let set = Function {
                            annotations: Vec::new(),
                            modifiers: p.modifiers.clone(),
                            type_params: Vec::new(),
                            receiver: None,
                            name: Ident { name: format!("set_{rust}"), backticked: false, loc: s.loc },
                            params: vec![param],
                            result: None,
                            constraints: Vec::new(),
                            body: Some(body),
                            loc: s.loc,
                        };
                        out.extend(self.trait_function(&set, cx, owner));
                    }
                    None => self.error(
                        p.loc,
                        format!(
                            "`{}` needs a setter with a body: an interface's property has no backing field (Kotlin's rule)",
                            n.name
                        ),
                    ),
                }
            }
            return out;
        }
        if !matches!(p.init, PropertyInit::None) || p.getter.is_some() || p.setter.is_some() {
            return vec![self.error_ts(
                p.loc,
                "an interface's property has no value of its own (an abstract one, or one with a getter)",
            )];
        }
        let Some(t) = &p.ty else {
            return vec![self.error_ts(n.loc, &format!("write `{}`'s type", n.name))];
        };
        let i = self.name_ident(&rust, n.loc);
        let t = self.rust_type(t, TypePos::Value);
        let mut out = vec![quote_spanned!(pspan=> fn #i(&self) -> #t;)];
        if p.is_var() {
            let s = format_ident!("set_{}", rust.trim_start_matches("r#"), span = pspan);
            out.push(quote_spanned!(pspan=> fn #s(&self, value: #t);));
        }
        out
    }

    /// An error, as tokens where some are written.
    fn error_ts(&mut self, loc: Loc, message: &str) -> TokenStream {
        self.error(loc, message.to_string());
        quote!()
    }

    /// The methods of a user's trait (its own, not its supertraits'), as a class implementing it writes them: the
    /// trait's type parameters bound to `args`.
    pub(crate) fn trait_sigs(&mut self, d: &ClassDecl, args: &[Type]) -> Vec<Sig> {
        let tps: Vec<String> = d.info.type_params.clone();
        let binds: HashMap<String, Type> = tps.iter().cloned().zip(args.iter().cloned()).collect();
        let owner = d.info.members_trait().unwrap_or_else(|| d.info.rust.clone());
        let cx = MemberCx {
            owner: owner.clone(),
            shape: d.info.shape,
            companion: d.info.companion.clone(),
            outers: Vec::new(),
        };
        let mut out = Vec::new();
        let span = Span::call_site();
        let sig_of = |me: &mut Self, f: &Function, rust: &str, kotlin: &str, role: Role, required: bool| {
            let mut g = f.clone();
            for p in &mut g.params {
                if let Some(t) = &p.ty {
                    p.ty = Some(substitute(t, &binds));
                }
            }
            g.result = g.result.map(|t| substitute(&t, &binds));
            // (the result itself: a suspending one's future is the signature's)
            g.modifiers.list.retain(|m| m.kind != ModifierKind::Suspend);
            let (params, ret) = me.quiet(|me| me.trait_signature(&g, &cx));
            let ret = if ret.is_empty() {
                None
            } else {
                // (`-> R` without the arrow)
                Some(ret.into_iter().skip(2).collect::<TokenStream>())
            };
            Sig {
                kotlin: kotlin.to_string(),
                rust: rust.to_string(),
                params,
                ret,
                suspend: f.is_suspend(),
                role,
                arity: f.params.len(),
                required,
                composable: f.is_kompozable(),
            }
        };
        if d.info.shape != Shape::Interface {
            out.push(Sig {
                kotlin: String::new(),
                rust: format!("__kz_{}", type_snake(&d.info.rust)),
                params: Vec::new(),
                ret: None,
                suspend: false,
                role: Role::Hidden,
                arity: 0,
                required: true,
                composable: false,
            });
        }
        let ctor: Vec<ConstructorParam> = match &d.ast {
            ClassAst::Class(c) => c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect(),
            ClassAst::Object(_) => Vec::new(),
        };
        for cp in ctor.iter().filter(|cp| cp.property.is_some()) {
            let Some(t) = &cp.param.ty else { continue };
            let t = substitute(t, &binds);
            let rust = snake(&cp.param.name.name);
            let tt = self.quiet(|me| me.rust_type(&t, TypePos::Value));
            let name = if is_override(&cp.param.modifiers) { Self::hidden_name(&owner, &rust) } else { rust.clone() };
            out.push(Sig {
                kotlin: cp.param.name.name.clone(),
                rust: name,
                params: Vec::new(),
                ret: Some(tt.clone()),
                suspend: false,
                role: if is_override(&cp.param.modifiers) { Role::Hidden } else { Role::Getter },
                arity: 0,
                required: false,
                composable: false,
            });
            if cp.property == Some(Mutability::Var) {
                out.push(Sig {
                    kotlin: cp.param.name.name.clone(),
                    rust: format!("set_{}", rust.trim_start_matches("r#")),
                    params: vec![(ident("value", span), tt)],
                    ret: None,
                    suspend: false,
                    role: Role::Setter,
                    arity: 1,
                    required: false,
                    composable: false,
                });
            }
        }
        let members = members_of_ast(&d.ast).to_vec();
        for m in &members {
            match m {
                Member::Decl(Decl::Function(f)) if f.type_params.is_empty() => {
                    let rust = self.member_fn_rust(&d.info.rust, f);
                    if f.body.is_none() {
                        out.push(sig_of(self, f, &rust, &f.name.name, Role::Function, true));
                    } else {
                        let hidden = Self::hidden_name(&owner, &rust);
                        out.push(sig_of(self, f, &hidden, &f.name.name, Role::Hidden, false));
                        if !is_override(&f.modifiers) {
                            out.push(sig_of(self, f, &rust, &f.name.name, Role::Function, false));
                        }
                    }
                }
                Member::Decl(Decl::Property(p)) if p.receiver.is_none() => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let rust = snake(&n.name);
                    let getter_only =
                        p.getter.as_ref().is_some_and(|g| g.body.is_some()) && matches!(p.init, PropertyInit::None);
                    // ((stage 17 K7) not one its initializers give its value)
                    let deferred = self.classes.deferred.contains(&(owner.clone(), n.name.clone()));
                    let abstract_ = !deferred && matches!(p.init, PropertyInit::None) && p.getter.is_none();
                    let ty = p.ty.as_ref().map(|t| substitute(t, &binds));
                    let tt = match &ty {
                        Some(t) => self.quiet(|me| me.rust_type(t, TypePos::Value)),
                        None => {
                            let pty = self.quiet(|me| me.member_property_ty(p, &cx));
                            self.rust_of_ty(&pty, span)
                        }
                    };
                    let overridden = is_override(&p.modifiers);
                    let (name, role) = if overridden || getter_only && !abstract_ {
                        if overridden {
                            (Self::hidden_name(&owner, &rust), Role::Hidden)
                        } else {
                            (rust.clone(), Role::Getter)
                        }
                    } else {
                        (rust.clone(), Role::Getter)
                    };
                    out.push(Sig {
                        kotlin: n.name.clone(),
                        rust: name,
                        params: Vec::new(),
                        ret: Some(tt.clone()),
                        suspend: false,
                        role,
                        arity: 0,
                        required: abstract_,
                        composable: false,
                    });
                    if getter_only && !overridden {
                        out.push(Sig {
                            kotlin: n.name.clone(),
                            rust: Self::hidden_name(&owner, &rust),
                            params: Vec::new(),
                            ret: Some(tt.clone()),
                            suspend: false,
                            role: Role::Hidden,
                            arity: 0,
                            required: false,
                            composable: false,
                        });
                    }
                    if p.is_var() {
                        out.push(Sig {
                            kotlin: n.name.clone(),
                            rust: format!("set_{}", rust.trim_start_matches("r#")),
                            params: vec![(ident("value", span), tt)],
                            ret: None,
                            suspend: false,
                            role: Role::Setter,
                            arity: 1,
                            required: abstract_,
                            composable: false,
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }

    // ---- What a class implements ---------------------------------------------------------------------------------

    /// The traits a concrete class implements (each supertype above it), what it overrides through its own
    /// members, the hidden methods answering `==`, `toString()` and casts; for a ViewModel its constructor and
    /// handle.
    pub(crate) fn class_impls(
        &mut self,
        d: &ClassDecl,
        place: Place,
        g_decl: &TokenStream,
        g_use: &TokenStream,
    ) -> TokenStream {
        let span = self.span(d.info_loc());
        let kt = self.kt(span);
        let name = ident(&d.info.rust, span);
        let allow = super::class::class_allow(span);
        let ancestors = self.ancestors(d);
        if ancestors.is_empty() {
            return quote!();
        }
        // (a supertype's `Nothing` argument, `Outcome<Nothing>` of a generic sealed class's case: any type, a type
        // parameter of the impl's own — Kotlin's `out T` makes the case each `Outcome<T>`)
        let (ancestors, nothings) = nothing_params(ancestors, d.info_loc());
        let chain = self.class_chain(d);
        // (`I by value`: the interfaces each delegated one is, and its field)
        let mut delegated: Vec<(SuperKind, TokenStream)> = Vec::new();
        for (k, s) in written_supers(&d.ast).iter().enumerate() {
            if s.delegate.is_none() {
                continue;
            }
            let Some(SuperKind::Interface(r)) = s.ty.simple_name().and_then(|n| self.super_kind(&n)) else { continue };
            let f = format_ident!("__kz_by{k}", span = span);
            let path = match place {
                Place::Data => quote_spanned!(span=> self.#f),
                Place::Object => quote_spanned!(span=> Self::__kz_state().#f),
                _ => quote_spanned!(span=> self.__kz_this.#f),
            };
            delegated.push((SuperKind::Interface(r.clone()), path.clone()));
            if let Some(sd) = self.decl_of(&r) {
                for a in self.ancestors(&sd) {
                    delegated.push((a.kind, path.clone()));
                }
            }
        }
        let own_members = members_of_ast(&d.ast).to_vec();
        let own_ctor: Vec<ConstructorParam> = match &d.ast {
            ClassAst::Class(c) => c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect(),
            ClassAst::Object(_) => Vec::new(),
        };
        let this = |me: &Self| -> TokenStream {
            let _ = me;
            if place == Place::Enum { quote_spanned!(span=> *self) } else { quote_spanned!(span=> self) }
        };
        let casts = self.casts(d, &ancestors, span);
        let casts = if casts.is_empty() { quote_spanned!(span=> let _ = to;) } else { casts };
        let mut out = TokenStream::new();
        for a in &ancestors {
            // ((stage 18) the API's generic fun interface a crate's fun interface derives from, `CustomStyle<S>`: its
            // function the crate's interface's, its values the API's through that (`sam_bridge`))
            if matches!(&a.kind, SuperKind::Api(t) if crate::refine::API_SAMS.iter().any(|(n, _, _)| n == t)) {
                continue;
            }
            let tr = self.ancestor_trait(a, false, span);
            let mut items = Vec::new();
            match &a.kind {
                SuperKind::Interface(_) | SuperKind::Class(_) => {
                    let Some(ad) = self.ancestor_decl(a) else { continue };
                    // (the base class's part the object holds: at its depth below the class)
                    if let SuperKind::Class(r) = &a.kind
                        && ad.info.shape != Shape::Interface
                        && let Some(depth) = std::iter::once(d.clone()).chain(chain.clone()).position(|x| {
                            self.superclass(&x).is_some_and(|s| matches!(&s.kind, SuperKind::Class(c) if c == r))
                        })
                    {
                        let acc = ident(&format!("__kz_{}", type_snake(r)), span);
                        let base = ident(&format!("{r}Base"), span);
                        let bargs: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
                        let bg = if bargs.is_empty() || !self.base_generic(r) {
                            quote!()
                        } else {
                            quote_spanned!(span=> <#(#bargs),*>)
                        };
                        let path = base_path(place, depth, span);
                        items.push(quote_spanned!(span=> fn #acc(&self) -> &#base #bg { #path }));
                    }
                    let sigs = self.trait_sigs(&ad, &a.args);
                    for s in &sigs {
                        if matches!(s.role, Role::Hidden) {
                            continue;
                        }
                        // (who overrides it: the class itself, else a class between, by its hidden body)
                        let mut by: Option<TokenStream> = None;
                        if overrides(&own_members, &own_ctor, s) {
                            let m = ident(&self.overrider_rust(&d.info.rust, &own_members, s), span);
                            // ((stage 16 K4) a function's value: the trait's method has the shared closure, the
                            // class's method takes a closure — one calling it)
                            let kotlin = super::variance::kotlin_types_of(&ad, s).map(|(ps, _)| ps).unwrap_or_default();
                            let names: Vec<TokenStream> = s
                                .params
                                .iter()
                                .enumerate()
                                .map(|(k, (n, _))| match kotlin.get(k).map(|t| (&t.kind, t.nullable)) {
                                    Some((TypeKind::Function(ft), false)) => {
                                        let xs: Vec<proc_macro2::Ident> = (0..ft.params.len())
                                            .map(|k| format_ident!("__kz_a{}", k, span = span))
                                            .collect();
                                        quote_spanned!(span=> move |#(#xs),*| #n(#(#xs),*))
                                    }
                                    _ => quote_spanned!(span=> #n),
                                })
                                .collect();
                            let recv = this(self);
                            by = Some(if s.suspend {
                                quote_spanned!(span=> ::std::boxed::Box::pin(#name::#m(#recv, #(#names),*)))
                            } else {
                                quote_spanned!(span=> #name::#m(#recv, #(#names),*))
                            });
                        } else {
                            for (k, b) in chain.iter().enumerate() {
                                if b.info.rust == ad.info.rust {
                                    break;
                                }
                                let (bm, bc) = (
                                    members_of_ast(&b.ast).to_vec(),
                                    match &b.ast {
                                        ClassAst::Class(c) => {
                                            c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect()
                                        }
                                        ClassAst::Object(_) => Vec::new(),
                                    },
                                );
                                if overrides(&bm, &bc, s) {
                                    let bt = b.info.members_trait().unwrap_or_default();
                                    let h = ident(
                                        &Self::hidden_name(&bt, &self.overrider_rust(&b.info.rust, &bm, s)),
                                        span,
                                    );
                                    let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                                    let anc = self
                                        .ancestors(d)
                                        .into_iter()
                                        .find(|x| x.kind == SuperKind::Class(b.info.rust.clone()));
                                    let path = match anc {
                                        Some(x) => self.ancestor_trait(&x, true, span),
                                        None => ident(&bt, span).into_token_stream(),
                                    };
                                    by = Some(quote_spanned!(span=> #path::#h(self, #(#names),*)));
                                    let _ = k;
                                    break;
                                }
                            }
                        }
                        // (else the delegate of `I by value`, where the interface is one)
                        if by.is_none()
                            && let Some((_, path)) = delegated.iter().find(|(k, _)| *k == a.kind)
                        {
                            let m = ident(&s.rust, span);
                            let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                            let trp = self.ancestor_trait(a, true, span);
                            by = Some(quote_spanned!(span=> #trp::#m(&*#path, #(#names),*)));
                        }
                        if let Some(body) = by {
                            items.push(sig_with_body(s, body, span, &kt));
                        }
                    }
                    // ((stage 14 FINAL-T) the user's exception class's trait: the exception the class's value is)
                    if let ClassAst::Class(k) = &ad.ast
                        && ad.info.inherit != Inherit::Final
                        && self.exception_super(k).is_some()
                        && place != Place::Enum
                    {
                        items.push(quote_spanned! {span=>
                            fn __kz_throwable(&self) -> #kt::Throwable {
                                #kt::KtThrowable::to_throwable(self)
                            }
                        });
                    }
                    // ((stage 16) a trait with a composable body: the object as its shared value)
                    if has_composable_body(members_of_ast(&ad.ast)) {
                        let t = ad.info.members_trait().unwrap_or_else(|| ad.info.rust.clone());
                        let shared = format_ident!("__kz_shared_{}", type_snake(&t), span = span);
                        items.push(quote_spanned! {span=>
                            fn #shared(&self) -> ::std::rc::Rc<dyn #tr> {
                                ::std::rc::Rc::new(::core::clone::Clone::clone(self))
                            }
                        });
                    }
                    // (each root trait's hidden methods: the class's answers, the same in each)
                    if self.is_root(&ad) {
                        // ((stage 17 K10) `==` through the base's trait: the class's `equals` (its own or a base
                        // class's) given the other object as `Any`, whatever its class — `Dog("x") == Animal("x")`,
                        // Kotlin's `equals` of the left one —; else equal to its own class's equal values only)
                        let same = quote_spanned!(span=> other.downcast_ref::<Self>().is_some_and(|o| o == self));
                        let eq = match self.equals_call(
                            d,
                            quote_spanned!(span=> ::core::option::Option::Some(__kz_other)),
                            span,
                        ) {
                            Some(call) if place != Place::Enum => quote_spanned! {span=>
                                match #kt::kt_object_rc(other) {
                                    ::core::option::Option::Some(__kz_other) => #call,
                                    ::core::option::Option::None => #same,
                                }
                            },
                            _ => same,
                        };
                        items.push(quote_spanned! {span=>
                            fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
                                #eq
                            }
                            fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
                                #kt::KtToString::kt_write(self, __kz_out)
                            }
                            fn __kz_hash_code(&self) -> i32 {
                                #kt::KtHashCode::kt_hash_code(self)
                            }
                            fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
                                #casts
                                ::core::option::Option::None
                            }
                        });
                    }
                }
                // ((WPA-rest) of the second kind, `object WrappedUUIDNavType : NavType<WrappedUUID>(…)`: `callbacks`)
                SuperKind::Base(b) if !b.value.is_empty() => {
                    let (its, from) = self.callbacks_class_items(d, *b, &a.args, place, span);
                    items.extend(its);
                    out.extend(from);
                }
                SuperKind::Base(b) => {
                    items.extend(self.base_items(d, *b, place, &chain, &own_members, span));
                    // ((stage 14 M3NODE) a class of `Modifier.Node`: the node a modifier's chain holds of it too —
                    // attached and detached through its base's part, the capabilities of the interfaces it lists)
                    if b.rust == "ModifierNodeBase" && place != Place::Enum {
                        let ui = respan(self.cx.paths.ui.clone(), span);
                        let implemented: Vec<&str> = ancestors
                            .iter()
                            .filter_map(|x| match &x.kind {
                                SuperKind::Api(n) => Some(n.as_str()),
                                _ => None,
                            })
                            .flat_map(super::object_expr::api_chain)
                            .collect();
                        let caps = super::object_expr::self_accessors("ModifierNode", &implemented, span);
                        out.extend(quote_spanned! {span=>
                            #allow
                            impl #g_decl #ui::ModifierNode for #name #g_use {
                                fn on_attach(&mut self, cx: &#ui::NodeCx) { #ui::modifier::attach_node_base(self, cx) }
                                fn on_detach(&mut self, cx: &#ui::NodeCx) { #ui::modifier::detach_node_base(self, cx) }
                                fn on_reset(&mut self) { #ui::ModifierNodeBase::on_reset(self) }
                                fn should_auto_invalidate(&self) -> bool {
                                    #ui::ModifierNodeBase::should_auto_invalidate(self)
                                }
                                #(#caps)*
                            }
                        });
                    }
                }
                SuperKind::Api(t) => {
                    items.extend(self.api_overrides(d, t, &a.args, place, &own_members, span));
                    // ((stage 14 FINAL-T) an API interface's supertraits the index has methods of, `OverlayScene` →
                    // `Scene`: each implemented too, the class's overrides of it; one asking for the object as the
                    // interface (`as_overlay_scene(self: Rc<Self>)`) given it)
                    let g_impl = with_params(g_decl, &nothings[&ancestor_key(a)], span);
                    let as_self = format!("as_{}", type_snake(t));
                    let implemented: Vec<&str> = ancestors
                        .iter()
                        .filter_map(|x| match &x.kind {
                            SuperKind::Api(n) => Some(n.as_str()),
                            _ => None,
                        })
                        .flat_map(super::object_expr::api_chain)
                        .collect();
                    for st in super::object_expr::api_chain(t).into_iter().skip(1) {
                        if super::object_expr::blanket_supertrait(st)
                            || ancestors.iter().any(|x| matches!(&x.kind, SuperKind::Api(n) if n == st))
                        {
                            continue;
                        }
                        let n = index::generics(st).map_or(0, |g| g.len());
                        let sa = Ancestor {
                            kind: SuperKind::Api(st.to_string()),
                            args: a.args.iter().take(n).cloned().collect(),
                        };
                        let str_ = self.ancestor_trait(&sa, false, span);
                        let mut its = self.api_overrides(d, st, &sa.args, place, &own_members, span);
                        its.extend(super::object_expr::self_accessors(st, &implemented, span));
                        if let Some(item) = index::ITEMS
                            .iter()
                            .find(|i| i.via == st && i.rust == as_self && i.receiver == index::Receiver::Value)
                        {
                            let m = ident(item.rust, span);
                            let targs: Vec<TokenStream> = a.args.iter().map(|x| self.type_arg(x)).collect();
                            let binds: HashMap<String, TokenStream> = index::generics(st)
                                .unwrap_or_default()
                                .iter()
                                .map(|p| p.to_string())
                                .zip(targs)
                                .collect();
                            let r = super::callbacks::substituted(item.ret, &binds, span);
                            its.push(quote_spanned! {span=>
                                fn #m(self: ::std::rc::Rc<Self>) -> #r { ::core::option::Option::Some(self) }
                            });
                        }
                        out.extend(quote_spanned! {span=>
                            #allow
                            impl #g_impl #str_ for #name #g_use { #(#its)* }
                        });
                    }
                }
            }
            let g_impl = with_params(g_decl, &nothings[&ancestor_key(a)], span);
            out.extend(quote_spanned! {span=>
                #allow
                impl #g_impl #tr for #name #g_use { #(#items)* }
            });
        }
        // (`==` of the class's value with a value of an interface it is: `shelf == EmptyShelf`)
        for a in &ancestors {
            let dynamic = match &a.kind {
                SuperKind::Interface(_) => true,
                SuperKind::Class(r) => self.user_class_rust(r).is_some_and(|c| c.is_dyn()),
                _ => false,
            };
            if !dynamic {
                continue;
            }
            let tr = self.ancestor_trait(a, false, span);
            let root = match self.ancestor_decl(a) {
                Some(ad) => self.root_path(&ad, Some(&a.args), span),
                None => continue,
            };
            out.extend(quote_spanned! {span=>
                #allow
                impl #g_decl ::core::cmp::PartialEq<#name #g_use> for ::std::rc::Rc<dyn #tr> {
                    fn eq(&self, other: &#name #g_use) -> bool {
                        #root::__kz_eq(&**self, other)
                    }
                }
                #allow
                impl #g_decl ::core::cmp::PartialEq<::std::rc::Rc<dyn #tr>> for #name #g_use {
                    fn eq(&self, other: &::std::rc::Rc<dyn #tr>) -> bool {
                        #root::__kz_eq(&**other, self)
                    }
                }
                // (`x as I` of the class's value: its shared object)
                #allow
                impl #g_decl #kt::KtAs<::std::rc::Rc<dyn #tr>> for #name #g_use {
                    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn #tr>> {
                        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
                    }
                }
            });
        }
        out
    }

    /// The casts a class's object answers (`__kz_cast`): each interface and open class trait it is, as the shared
    /// object; each sealed class it is a case of, as its value.
    fn casts(&mut self, d: &ClassDecl, ancestors: &[Ancestor], span: Span) -> TokenStream {
        let mut out = TokenStream::new();
        for a in ancestors {
            match &a.kind {
                SuperKind::Interface(_) => {}
                SuperKind::Class(r) if self.user_class_rust(r).is_some_and(|c| c.is_dyn()) => {}
                SuperKind::Class(r) if self.user_class_rust(r).is_some_and(|c| c.inherit == Inherit::Sealed) => {
                    // (a generic one's of the arguments the case gives it; none where it is any (`Nothing`))
                    if a.args.iter().any(|t| t.simple_name().is_some_and(|n| n.starts_with("__KzN"))) {
                        continue;
                    }
                    let i = ident(r, span);
                    let targs: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
                    let s = if targs.is_empty() {
                        quote_spanned!(span=> #i)
                    } else {
                        quote_spanned!(span=> #i<#(#targs),*>)
                    };
                    out.extend(quote_spanned! {span=>
                        if to == ::core::any::TypeId::of::<#s>() {
                            return ::core::option::Option::Some(::std::boxed::Box::new(<#s as ::core::convert::From<Self>>::from(::core::clone::Clone::clone(self))));
                        }
                    });
                    continue;
                }
                _ => continue,
            }
            let tr = self.ancestor_trait(a, false, span);
            out.extend(quote_spanned! {span=>
                if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn #tr>>() {
                    let o: ::std::rc::Rc<dyn #tr> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
                    return ::core::option::Option::Some(::std::boxed::Box::new(o));
                }
            });
        }
        // ((stage 17 K10) Kotlin's `Any`, its shared object: what an `equals(other: Any?)` is given of it when it is
        // seen as `&dyn Any` — the right side of `==` through a base's trait (`kt::kt_object_rc`))
        let kt = self.kt(span);
        out.extend(quote_spanned! {span=>
            if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn #kt::KtObject>>() {
                let o: ::std::rc::Rc<dyn #kt::KtObject> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
                return ::core::option::Option::Some(::std::boxed::Box::new(o));
            }
        });
        let _ = d;
        out
    }

    /// A base class of the API's (or the crate's Rust) implemented: its state's accessor, what the class overrides,
    /// and, for a ViewModel, Kotlin's reflective constructor.
    fn base_items(
        &mut self,
        d: &ClassDecl,
        b: index::Base,
        place: Place,
        chain: &[ClassDecl],
        own: &[Member],
        span: Span,
    ) -> Vec<TokenStream> {
        let mut out = Vec::new();
        // (the state: at the bottom of the chain of base parts)
        if let Some((acc, state)) = base_state(b) {
            if place == Place::Enum {
                self.error(d.info_loc(), format!("an enum class can't derive from `{}`", b.kotlin));
            }
            let depth = chain.len();
            let path = base_path(place, depth, span);
            let a = ident(acc, span);
            let s: TokenStream = respan(state.parse().unwrap_or_else(|_| quote!(_)), span);
            out.push(quote_spanned!(span=> fn #a(&self) -> &#s { (#path).get_ref() }));
        }
        // (what the class and those between override of the trait's methods: by Kotlin's names)
        let mut classes: Vec<(ClassDecl, bool)> = vec![(d.clone(), true)];
        classes.extend(chain.iter().map(|c| (c.clone(), false)));
        let mut done: Vec<String> = Vec::new();
        for (c, own_class) in &classes {
            let members = if *own_class { own.to_vec() } else { members_of_ast(&c.ast).to_vec() };
            for m in &members {
                let Member::Decl(Decl::Function(f)) = m else { continue };
                if !is_override(&f.modifiers) || done.contains(&f.name.name) {
                    continue;
                }
                let Some(item) = index::lookup(&f.name.name)
                    .iter()
                    .find(|i| i.via == b.rust && i.kind == index::Kind::Method && i.params.len() == f.params.len())
                else {
                    continue;
                };
                done.push(f.name.name.clone());
                let body = if *own_class {
                    let n = ident(&d.info.rust, span);
                    let m = ident(&self.member_fn_rust(&d.info.rust, f), span);
                    let names: Vec<proc_macro2::Ident> =
                        f.params.iter().map(|p| ident(&snake(&p.name.name), span)).collect();
                    quote_spanned!(span=> #n::#m(self, #(#names),*))
                } else {
                    let bt = c.info.members_trait().unwrap_or_default();
                    let h = ident(&Self::hidden_name(&bt, &self.member_fn_rust(&c.info.rust, f)), span);
                    let t = ident(&bt, span);
                    let names: Vec<proc_macro2::Ident> =
                        f.params.iter().map(|p| ident(&snake(&p.name.name), span)).collect();
                    quote_spanned!(span=> #t::#h(self, #(#names),*))
                };
                out.push(api_method(item, body, span));
            }
        }
        // (a ViewModel: Kotlin's reflective constructor a factory calls — none, or a SavedStateHandle —)
        if b.kotlin == "ViewModel" && place != Place::Enum && self.is_concrete(d) {
            let params: Vec<Param> = match &d.ast {
                ClassAst::Class(c) => {
                    c.primary_constructor.iter().flat_map(|p| p.params.iter().map(|cp| cp.param.clone())).collect()
                }
                ClassAst::Object(_) => Vec::new(),
            };
            let required: Vec<&Param> = params.iter().filter(|p| p.default.is_none()).collect();
            let name = ident(&d.info.rust, span);
            let made = match required.as_slice() {
                [] if place != Place::Object => Some(quote_spanned!(span=> #name::__kz_new_default())),
                [p] if p.ty.as_ref().and_then(|t| t.simple_name()).is_some_and(|n| n == "SavedStateHandle")
                    && params.len() == 1 =>
                {
                    Some(quote_spanned!(span=> #name::__kz_new(extras.create_saved_state_handle())))
                }
                _ => None,
            };
            if let Some(made) = made {
                out.push(quote_spanned! {span=>
                    fn new_instance(extras: &CreationExtras) -> ::core::option::Option<Self> {
                        let _ = extras;
                        ::core::option::Option::Some(#made)
                    }
                });
            }
        }
        out
    }

    /// Whether a declaration is a class one makes objects of (not an open class's members, not an interface).
    pub(crate) fn is_concrete(&self, d: &ClassDecl) -> bool {
        d.info.shape != Shape::Interface && matches!(d.info.inherit, Inherit::Final)
    }

    /// What a class overrides of an API interface's methods.
    fn api_overrides(
        &mut self,
        d: &ClassDecl,
        t: &str,
        args: &[Type],
        place: Place,
        own: &[Member],
        span: Span,
    ) -> Vec<TokenStream> {
        let mut out = Vec::new();
        // ((stage 14 FINAL-T) the trait's type parameters its arguments, `SceneStrategy<NavKey>`'s `T` in its
        // methods' signatures)
        let targs: Vec<TokenStream> = args.iter().map(|x| self.type_arg(x)).collect();
        let binds: HashMap<String, TokenStream> =
            index::generics(t).unwrap_or_default().iter().map(|p| p.to_string()).zip(targs).collect();
        let api_method = |item: &index::Item, body: TokenStream, span: Span| api_method_bound(item, body, &binds, span);
        let name = ident(&d.info.rust, span);
        // ((stage 14 WPD) an overriding property — `override val distanceFraction get() = …`, a constructor's
        // `override val message: String` —: the trait's method its getter; a nullable one Kotlin narrows, `override
        // val actionLabel: String` of a `String?`, the getter's value in `Some`)
        let ctor_props: Vec<(&Ident, Option<&Type>)> = match &d.ast {
            ClassAst::Class(k) => k
                .primary_constructor
                .iter()
                .flat_map(|p| &p.params)
                .filter(|cp| cp.property.is_some() && is_override(&cp.param.modifiers))
                .map(|cp| (&cp.param.name, cp.param.ty.as_ref()))
                .collect(),
            ClassAst::Object(_) => Vec::new(),
        };
        let body_props = own.iter().filter_map(|m| match m {
            Member::Decl(Decl::Property(p)) if is_override(&p.modifiers) => match &p.binding {
                Binding::Name(n) => Some((n, p.ty.as_ref())),
                Binding::Destructure(_) => None,
            },
            _ => None,
        });
        for (n, ty) in ctor_props.into_iter().chain(body_props) {
            let Some(item) = index::lookup(&n.name)
                .iter()
                .find(|i| i.via == t && i.kind == index::Kind::Method && i.params.is_empty())
            else {
                continue;
            };
            let g = ident(&snake(&n.name), span);
            let recv = if place == Place::Enum { quote_spanned!(span=> *self) } else { quote_spanned!(span=> self) };
            let mut v = quote_spanned!(span=> #name::#g(#recv));
            if item.ret.trim_start().starts_with("Option<") && ty.is_some_and(|t| !t.nullable) {
                v = quote_spanned!(span=> ::core::option::Option::Some(#v));
            }
            // ((stage 14 FINAL-T) a property of a function type the API has as a method giving nothing, `override
            // val content: @Composable () -> Unit = { … }` of a `Scene`: the method calls it)
            if item.ret.trim() == "()" && ty.is_some_and(|t| matches!(t.kind, TypeKind::Function(_))) {
                v = quote_spanned!(span=> (#v)());
            }
            out.push(api_method(item, v, span));
        }
        for m in own {
            let Member::Decl(Decl::Function(f)) = m else { continue };
            if !is_override(&f.modifiers) {
                continue;
            }
            // ((stage 14 WPD) a member extension's receiver the trait method's first parameter:
            // `SceneStrategyScope<T>.calculateScene(entries)`, `calculate_scene(&self, scope, entries)`)
            let ext = usize::from(f.receiver.is_some());
            let Some(item) = index::lookup(&f.name.name)
                .iter()
                .find(|i| i.via == t && i.kind == index::Kind::Method && i.params.len() == f.params.len() + ext)
            else {
                continue;
            };
            let m = ident(&snake(&f.name.name), span);
            let recv = if place == Place::Enum { quote_spanned!(span=> *self) } else { quote_spanned!(span=> self) };
            let names: Vec<TokenStream> = item.params[..ext]
                .iter()
                .map(|p| ident(p.rust, span).into_token_stream())
                .chain(f.params.iter().zip(&item.params[ext..]).map(|(p, ip)| lent_value_arg(p, ip, span)))
                .collect();
            // ((stage 14 WPD) a suspending one the API's trait boxes, `LocalFuture<'static, T>`: the class's async
            // function run on a clone of the object, Kotlin's reference to it)
            if f.is_suspend() && item.ret.trim_start().starts_with("LocalFuture") {
                let (this, obj) = if place == Place::Enum {
                    (quote_spanned!(span=> *self), quote_spanned!(span=> __kz_obj))
                } else {
                    (quote_spanned!(span=> ::core::clone::Clone::clone(self)), quote_spanned!(span=> &__kz_obj))
                };
                out.push(api_method(
                    item,
                    quote_spanned!(span=> {
                        let __kz_obj = #this;
                        ::std::boxed::Box::pin(async move { #name::#m(#obj, #(#names),*).await })
                    }),
                    span,
                ));
                continue;
            }
            // ((stage 15 closing) a nullable result the override gives as a value, Kotlin's covariant return —
            // `override fun createFromParcel(source: Parcel) = NavItemData(source)` of a `Parcelable.Creator<
            // NavItemData?>` —: in `Some` (a nullable one as it is))
            let ret = item.ret.trim();
            let bound = binds.get(ret).map(|t| t.to_string().replace(' ', "")).unwrap_or_else(|| ret.replace(' ', ""));
            let call = quote_spanned!(span=> #name::#m(#recv, #(#names),*));
            let call = if bound.starts_with("Option<") || bound.starts_with("::core::option::Option<") {
                quote_spanned!(span=> ::core::convert::Into::into(#call))
            } else if ret.replace(' ', "").starts_with("Vec<Option<") {
                // ((stage 16 K3) Kotlin's `Array<T?>` of a nullable `T`: `kt::KtNullArray`)
                let kt = self.kt(span);
                quote_spanned!(span=> #kt::KtNullArray::kt_null_array(#call))
            } else {
                call
            };
            out.push(api_method(item, call, span));
        }
        // ((stage 15 closing) `@Parcelize class P(…) : Parcelable`: kotlin-parcelize's `writeToParcel`, the
        // constructor's properties written in their order (their saved values), no special contents)
        if t == "Parcelable"
            && let ClassAst::Class(c) = &d.ast
            && super::class::parcelized(c)
            && !own.iter().any(|m| matches!(m, Member::Decl(Decl::Function(f)) if is_override(&f.modifiers)))
        {
            let rt = respan(self.rt().clone(), span);
            let getters: Vec<proc_macro2::Ident> = c
                .primary_constructor
                .iter()
                .flat_map(|p| p.params.iter())
                .map(|p| ident(&snake(&p.param.name.name), span))
                .collect();
            out.push(quote_spanned!(span=> fn describe_contents(&self) -> i32 { 0 }));
            out.push(quote_spanned! {span=>
                fn write_to_parcel(&self, dest: #rt::kt::Parcel, flags: i32) {
                    let _ = flags;
                    #(dest.write_value(#rt::Saveable::save(&self.#getters()));)*
                }
            });
        }
        out
    }

    /// The field of the base class's part a class holds (`__kz_super: BBase`), what it is made empty with, and the
    /// super constructor's call that fills it (the class's object `this`, its constructor's parameters in scope).
    pub(crate) fn super_field(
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
                        quote_spanned!(span=> __kz_super: ::std::rc::Rc::new(#base::__kz_empty())),
                    )
                } else {
                    (
                        quote_spanned!(span=> #[doc(hidden)] pub __kz_super: #base #g),
                        quote_spanned!(span=> __kz_super: #base::__kz_empty()),
                    )
                })
            }
            SuperKind::Base(b) => {
                let (_, state) = base_state(*b)?;
                let st: TokenStream = respan(state.parse().unwrap_or_else(|_| quote!(_)), span);
                Some(if place == Place::Data {
                    (
                        quote_spanned!(span=> #[doc(hidden)] pub __kz_super: ::std::rc::Rc<#kt::KtVal<#st>>),
                        quote_spanned!(span=> __kz_super: ::std::rc::Rc::new(#kt::KtVal::new())),
                    )
                } else {
                    (
                        quote_spanned!(span=> #[doc(hidden)] pub __kz_super: #kt::KtVal<#st>),
                        quote_spanned!(span=> __kz_super: #kt::KtVal::new()),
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
                            let inner = self.block_inner(b, super::stmt::Tail::Unit);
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
                            let inner = self.block_inner(b, super::stmt::Tail::Unit);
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
    fn open_secondaries(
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
    fn super_args(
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
            let want = super::expr::Want { some: ty.is_nullable(), ..Default::default() };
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

    // ---- Open, abstract and sealed classes -------------------------------------------------------------------------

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
        let allow = super::class::class_allow(span);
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
                super::generics::Uses::of_class(&c.body.members, &ctor, info.shape == Shape::Data)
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
                    let s = self.braced(b, super::stmt::Tail::Unit);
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
    fn trait_ext(&mut self, t: &str, tps: &[TypeParam], vis: &TokenStream, span: Span) -> TokenStream {
        let items = std::mem::take(&mut self.classes.trait_ext);
        if items.is_empty() {
            return quote!();
        }
        let name = ident(t, span);
        let ext = format_ident!("{t}Ext", span = span);
        let g_use = generic_use(tps, span);
        let inner = g_decl_inner(tps, span);
        let allow = super::class::class_allow(span);
        quote_spanned! {span=>
            #allow
            #vis trait #ext #g_use: #name #g_use { #(#items)* }
            #allow
            impl<#(#inner,)* __KzS: #name #g_use + ?::core::marker::Sized> #ext #g_use for __KzS {}
        }
    }

    /// `X.Companion` of an abstract class: on its trait object, as an interface's.
    fn companion_on_dyn(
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
        let allow = super::class::class_allow(span);
        quote_spanned! {span=>
            #allow
            impl #g_decl dyn #tn #g_use {
                #[allow(non_upper_case_globals)]
                pub const Companion: #ci = #ci {};
            }
        }
    }

    /// A property of an open class's trait that has no state: abstract (required) or a getter.
    fn class_trait_property(&mut self, p: &Property, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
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
    fn open_class_itself(&mut self, d: &ClassDecl, c: &Class) -> TokenStream {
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

    /// A sealed class's (or interface's) enum of its cases (see the module's doc).
    fn sealed_enum(&mut self, d: &ClassDecl) -> TokenStream {
        let info = d.info.clone();
        let span = self.span(d.info_loc());
        let kt = self.kt(span);
        let vis = match &d.ast {
            ClassAst::Class(c) => self.class_vis(&c.modifiers, c.loc),
            ClassAst::Object(o) => self.class_vis(&o.modifiers, o.loc),
        };
        let name = ident(&info.rust, span);
        let allow = super::class::class_allow(span);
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
                let decl = super::class::merge_generics(&cg_decl, &extra, span);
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
            variants.push(quote_spanned!(span=> #vi(#ci)));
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
    fn init_param_types(&mut self, d: &ClassDecl) -> Vec<TokenStream> {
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
    pub(crate) fn sealed_uses(&self, sealed: &str) -> super::generics::Uses {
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
            let owner = index::rust_type(&kotlin)
                .map(str::to_string)
                .unwrap_or_else(|| super::last_segment(&kotlin).to_string());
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
        // (`_`: the cast's one impl for the value's type tells them), as the C++ Kompoz's `AlternativeIn` does)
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
    pub(crate) fn sealed_when(&mut self, w: &When, tail: super::stmt::Tail, loc: Loc) -> Option<super::expr::Out> {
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
        let (ty, tail, shared) = if matches!(tail, super::stmt::Tail::Unit) {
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
        if !has_else && partial && !matches!(tail, super::stmt::Tail::Unit) {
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
        Some(super::expr::Out::plain(self.held_shared(ts, shared, span), ty))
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
        if !user_class || !super::expr::api_class_of(&from.non_null()) {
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
                && super::resolve::trait_object(t) == Some("Rc"));
        api && target.simple_name().and_then(|c| self.user_class(&c).map(|c| !c.is_dyn())).unwrap_or(false)
    }

    /// (stage 14 FINAL-T) An API interface's shared object cast to the user's interface (or open class) — `(it as
    /// SampleKey).name` of a `NavKey` —: the user's trait's name and the classes of the text implementing it
    /// (concrete, not generic), each tried as the API's trait object casts to a class.
    pub(crate) fn api_dyn_to_user_trait(&self, from: &Ty, target: &Type) -> Option<(String, Vec<String>)> {
        let Ty::Named(n, a) = from else { return None };
        let api_trait =
            |t: &str| !self.user_dyn_trait(t) && t != "KtObject" && super::resolve::trait_object(t) == Some("Rc");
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
    ) -> super::expr::Out {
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
            return super::expr::Out::plain(self.error_ts(loc, "`super` is a class's member's"), Ty::Unknown);
        };
        // (the class whose member this is: by its Rust name, or its members' trait's)
        let d = self
            .classes
            .decls
            .iter()
            .find(|d| d.info.rust == owner || d.info.members_trait().as_deref() == Some(owner.as_str()))
            .cloned();
        let Some(d) = d else {
            return super::expr::Out::plain(self.error_ts(loc, "`super` here: no class around it"), Ty::Unknown);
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
                    .map(|x| self.value_want(&x.value, super::expr::Want { str_ok: false, ..Default::default() }))
                    .collect();
                let ret = g.result.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                return super::expr::Out::plain(quote_spanned!(span=> #path::#h(#this, #(#vals),*)), ret);
            };
            let path = self.ancestor_trait(&a, true, span);
            let h = ident(&hidden, span);
            let vals: Vec<TokenStream> = args
                .iter()
                .map(|x| self.value_want(&x.value, super::expr::Want { str_ok: false, ..Default::default() }))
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
            return super::expr::Out::plain(ts, ret);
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
                .map(|x| self.value_want(&x.value, super::expr::Want { str_ok: false, ..Default::default() }))
                .collect();
            let _ = rust;
            return super::expr::Out::plain(
                quote_spanned!(span=> #path::#h(#this, #(#vals),*)),
                Ty::from_rust(item.ret),
            );
        }
        super::expr::Out::plain(
            self.error_ts(
                name.loc,
                &format!("`super.{}`: no base class or interface above has a body of it", name.name),
            ),
            Ty::Unknown,
        )
    }
}

impl Gen<'_, '_> {
    /// (stage 18) The lambda a parameter of a user's fun interface of no type parameters takes (its SAM conversion,
    /// `style: MediaPlayerStyle` given `{ borderWidth(2.dp) }`): its function's receiver (a style scope's, lent) and
    /// parameters, kept as the trait's object.
    pub(crate) fn user_sam_info(&mut self, name: &str) -> Option<LInfo> {
        let c = self.user_class(name)?.clone();
        if !c.fun_interface || !c.type_params.is_empty() {
            return None;
        }
        let d = self.decl_of(&c.rust)?;
        let ClassAst::Class(k) = &d.ast else { return None };
        let f = k.body.members.iter().find_map(|m| match m {
            Member::Decl(Decl::Function(f)) if f.body.is_none() => Some(f.clone()),
            _ => None,
        })?;
        let mut inputs = Vec::new();
        let mut receiver = None;
        if let Some(r) = &f.receiver {
            let rname = r.simple_name()?;
            if !self.lent_scope(r) {
                return None;
            }
            let rust = self.user_class(&rname).map_or(rname.clone(), |c| c.rust.clone());
            inputs.push(format!("&dyn {rust}"));
            receiver = Some(rust);
        }
        for p in &f.params {
            let t = p.ty.as_ref()?;
            inputs.push(self.quiet(|me| me.rust_type(t, TypePos::Value)).to_string());
        }
        let output = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => self.quiet(|me| me.rust_type(t, TypePos::Value)).to_string(),
            _ => "()".to_string(),
        };
        Some(LInfo {
            kind: index::LambdaKind::Fn,
            inputs,
            output,
            receiver,
            receiver_value: None,
            suspend: f.is_suspend(),
            boxed: false,
            stored: true,
            measure_policy: false,
            typed: true,
            twin: false,
            file_inline: false,
            snapshot_block: false,
            crossinline: None,
        })
    }

    /// `F { x -> … }` of a user's fun interface `F` (its type arguments those the call writes, `Mapper<Int> { … }`):
    /// the lambda as the closure its trait is implemented for, made the shared object (`Rc<dyn F>`).
    pub(crate) fn user_sam(&mut self, n: &Ident, l: &Lambda, loc: Loc) -> Option<super::expr::Out> {
        let c = self.user_class(&n.name)?.clone();
        if !c.fun_interface || self.is_local(&n.name) {
            return None;
        }
        let d = self.decl_of(&c.rust)?;
        let ClassAst::Class(k) = &d.ast else { return None };
        let f = k.body.members.iter().find_map(|m| match m {
            Member::Decl(Decl::Function(f)) if f.body.is_none() => Some(f.clone()),
            _ => None,
        })?;
        let span = self.span(loc);
        let targs: Vec<TokenStream> = self.call_type_args.last().cloned().unwrap_or_default();
        let tys: Vec<Ty> = self.call_type_tys.last().cloned().unwrap_or_default();
        // (a type parameter of the interface: the call's argument for it)
        let text_of = |me: &mut Self, t: &Type| -> String {
            if let Some(name) = t.simple_name()
                && let Some(k) = c.type_params.iter().position(|p| *p == name)
                && let Some(a) = targs.get(k)
            {
                return a.to_string();
            }
            me.quiet(|me| me.rust_type(t, TypePos::Value)).to_string()
        };
        let mut inputs = Vec::new();
        // ((stage 18) its function's receiver, a style scope's: the lambda's, lent — `fun MyScope.applyStyle()`'s
        // lambda takes `&dyn MyScope`, the scope's members its free names')
        let mut receiver = None;
        if let Some(r) = &f.receiver
            && self.lent_scope(r)
            && let Some(name) = r.simple_name()
        {
            let rust = self.user_class(&name).map_or(name.clone(), |c| c.rust.clone());
            inputs.push(format!("&dyn {rust}"));
            receiver = Some(rust);
        }
        for p in &f.params {
            let Some(t) = &p.ty else { continue };
            inputs.push(text_of(self, t));
        }
        let output = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => text_of(self, t),
            _ => "()".to_string(),
        };
        let info = LInfo {
            kind: index::LambdaKind::Fn,
            inputs,
            output,
            receiver,
            receiver_value: None,
            suspend: f.is_suspend(),
            boxed: false,
            stored: true,
            measure_policy: false,
            typed: true,
            twin: false,
            file_inline: false,
            snapshot_block: false,
            crossinline: None,
        };
        let closure = self.lambda_for(l, Some(&info), Some(&n.name), false);
        let t = ident(&c.rust, self.span(n.loc));
        let tr = if targs.is_empty() { quote_spanned!(span=> #t) } else { quote_spanned!(span=> #t<#(#targs),*>) };
        let o = self.fresh("f", span);
        Some(super::expr::Out::plain(
            quote_spanned!(span=> { let #o: ::std::rc::Rc<dyn #tr> = ::std::rc::Rc::new(#closure); #o }),
            Ty::Named(c.rust.clone(), tys),
        ))
    }
}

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
        let (Ty::Named(f, _), Ty::Named(t, _)) = (from.non_null(), to.non_null()) else { return false };
        // ((stage 18) an API class's value where an API interface it is is, Rust's conversion: `HslAdjustment` an
        // `Effect`)
        if self.api_converts(&f, &t) {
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

impl Gen<'_, '_> {
    /// The trait an object expression extending a class (or several types) is a value of: its class's (`BOpen`, an
    /// API base's), else its first interface's.
    pub(crate) fn object_class_trait(&self, supers: &[SuperType]) -> Option<(String, Vec<Type>)> {
        let mut first = None;
        for s in supers {
            let kind = s.ty.simple_name().and_then(|n| self.super_kind(&n))?;
            let args = type_args_of(&s.ty);
            let t = match &kind {
                SuperKind::Class(r) => {
                    let c = self.user_class_rust(r)?;
                    if c.inherit == Inherit::Sealed {
                        return None;
                    }
                    return Some((c.members_trait()?, args));
                }
                SuperKind::Base(b) => return Some((b.rust.to_string(), args)),
                SuperKind::Interface(r) => r.clone(),
                SuperKind::Api(t) => t.clone(),
            };
            first.get_or_insert((t, args));
        }
        first
    }

    /// `object : Base(args), I { … }`: a struct of its own holding the base class's part (a user's open or abstract
    /// class's `BBase`, an API base's state), its overrides as closures of the object (`__kz_this`, their
    /// receiver), its `override val`s' values; each supertype's trait implemented, the base's initializer run on the
    /// object made; its value the class's shared object (`Rc<dyn BOpen>`, `Rc<dyn ViewModel>`).
    pub(crate) fn object_expr_class(&mut self, supers: &[SuperType], body: &ClassBody, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        for s in supers {
            if s.ty.simple_name().and_then(|n| self.super_kind(&n)).is_none() {
                return self.error_ts(
                    s.loc,
                    &format!("`{}` isn't a class or interface KompozR knows", s.ty.simple_name().unwrap_or_default()),
                );
            }
            // ((stage 16) `I by value`: as a class's, an interface of the crate's Kotlin)
            if s.delegate.is_some()
                && !matches!(s.ty.simple_name().and_then(|n| self.super_kind(&n)), Some(SuperKind::Interface(_)))
            {
                return self.error_ts(s.loc, "only an interface is implemented by delegation (`I by value`)");
            }
        }
        // ((WPA-rest) a base of the second kind, `NavigationEventHandler`, `NavType`: its struct made with the
        // object's callbacks, `callbacks`)
        if let [s] = supers
            && let Some(SuperKind::Base(b)) = s.ty.simple_name().and_then(|n| self.super_kind(&n))
            && !b.value.is_empty()
        {
            return self.object_expr_callbacks(b, s, body, loc);
        }
        let Some((main, main_args)) = self.object_class_trait(supers) else {
            // (Kotlin's rules: a sealed class's or interface's subclasses are its declared ones, never local or
            // anonymous; a final class has none)
            for s in supers {
                if let Some(SuperKind::Class(r) | SuperKind::Interface(r)) =
                    s.ty.simple_name().and_then(|n| self.super_kind(&n))
                    && let Some(c) = self.user_class_rust(&r)
                {
                    let name = s.ty.simple_name().unwrap_or_default();
                    if c.inherit == Inherit::Sealed {
                        return self.error_ts(
                            s.loc,
                            &format!("an object expression can't extend the sealed `{name}` (Kotlin's rule: a sealed type's subclasses are declared, not local or anonymous)"),
                        );
                    }
                    if c.members_trait().is_none() {
                        return self
                            .error_ts(s.loc, &format!("`{name}` is final: it can't be extended (Kotlin's rule)"));
                    }
                }
            }
            return self.error_ts(loc, "an object expression extends a class or interface KompozR knows");
        };
        let d = ClassDecl {
            info: super::class::UserClass {
                kotlin: "<object>".into(),
                rust: "__KzObject".into(),
                shape: Shape::Object,
                companion: None,
                inherit: Inherit::Final,
                type_params: Vec::new(),
                inner: None,
                fun_interface: false,
                open: "__KzObjectOpen".into(),
                lifted: Vec::new(),
            },
            ast: ClassAst::Object(Box::new(Object {
                annotations: Vec::new(),
                modifiers: Modifiers::default(),
                name: None,
                supers: supers.to_vec(),
                body: body.clone(),
                loc,
            })),
            outer: None,
            own: true,
        };
        let obj = ident("__KzObject", span);
        let mut fields = Vec::new();
        let mut values = Vec::new();
        if let Some((f, e)) = self.super_field(&d, Place::Plain, span) {
            fields.push(f);
            values.push(e);
        }
        let init = self.super_init(&d, quote_spanned!(span=> &__kz_o), Place::Data, span);
        // ((stage 16) `I by value`: the delegate held (`__kz_by0`), what the object doesn't override of the
        // interface (and of the interfaces above it) its)
        let mut delegated: Vec<(SuperKind, TokenStream)> = Vec::new();
        for (k, s) in supers.iter().enumerate() {
            let Some(e) = &s.delegate else { continue };
            let Some(SuperKind::Interface(r)) = s.ty.simple_name().and_then(|n| self.super_kind(&n)) else { continue };
            let f = format_ident!("__kz_by{k}", span = span);
            let ty = self.ty_of(&s.ty);
            let t = self.rust_type(&s.ty, TypePos::Value);
            let from = self.peek_ty(e);
            let v = self.value(e);
            let v = self.coerce(v, &from, &ty, span);
            fields.push(quote_spanned!(span=> #f: #t));
            values.push(quote_spanned!(span=> #f: #v));
            let path = quote_spanned!(span=> self.#f);
            delegated.push((SuperKind::Interface(r.clone()), path.clone()));
            if let Some(sd) = self.decl_of(&r) {
                for a in self.ancestors(&sd) {
                    delegated.push((a.kind, path.clone()));
                }
            }
        }
        let ancestors = self.ancestors(&d);
        let chain = self.class_chain(&d);
        // (the class trait the overrides' bodies see the object as: its members theirs)
        let recv_trait = main.clone();
        let main_path = self.ancestor_trait_named(&main, &main_args, span);
        // (each own member: the closure or value it is, by Kotlin's name)
        // ((stage 17 K11) a property's getter told from a function of its name: `true`)
        let mut overrides: Vec<(String, usize, TokenStream, bool)> = Vec::new();
        // (an `override var`'s setter's body, by Kotlin's name; the higher-ranked closures' functions)
        let mut setters: Vec<(String, TokenStream)> = Vec::new();
        let mut helpers: Vec<TokenStream> = Vec::new();
        let mut k = 0;
        for m in &body.members {
            match m {
                Member::Decl(Decl::Function(f)) if f.receiver.is_none() && f.type_params.is_empty() => {
                    let Some((params, ret)) = self.object_override_sig(&ancestors, &f.name.name, f.params.len(), false)
                    else {
                        self.error(
                            f.name.loc,
                            format!("`{}` overrides no function of the object's supertypes", f.name.name),
                        );
                        continue;
                    };
                    let fspan = self.span(f.loc);
                    let names: Vec<proc_macro2::Ident> =
                        f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
                    let field = format_ident!("m{k}", span = fspan);
                    k += 1;
                    // ((WPA-rest) a suspending one: the boxed future borrowing the object (`KtFuture<'_, R>`), its
                    // closure made higher-ranked by a function of the block's own)
                    let ret = if f.is_suspend() {
                        let kt = self.kt(fspan);
                        let r = ret.clone().unwrap_or_else(|| quote_spanned!(fspan=> ()));
                        Some(quote_spanned!(fspan=> #kt::KtFuture<'_, #r>))
                    } else {
                        ret
                    };
                    let r = ret.as_ref().map(|r| quote_spanned!(fspan=> -> #r));
                    fields.push(
                        quote_spanned!(fspan=> #field: ::std::rc::Rc<dyn ::core::ops::Fn(&#obj, #(#params),*) #r>),
                    );
                    let closure = self.object_fn_closure_with(
                        f,
                        &params,
                        ret.as_ref(),
                        &names,
                        Some((&quote!(#obj), &recv_trait)),
                    );
                    if f.is_suspend() {
                        let kt = self.kt(fspan);
                        let out = ret
                            .as_ref()
                            .and_then(|r| super::object_expr::future_output(&r.to_string()))
                            .and_then(|o| o.parse::<TokenStream>().ok())
                            .unwrap_or_else(|| quote!(()));
                        let hr = format_ident!("__kz_hr{k}", span = fspan);
                        helpers.push(quote_spanned! {fspan=>
                            fn #hr<F: for<'a> ::core::ops::Fn(&'a #obj, #(#params),*) -> #kt::KtFuture<'a, #out>>(f: F) -> F { f }
                        });
                        values.push(quote_spanned!(fspan=> #field: ::std::rc::Rc::new(#hr(#closure))));
                    } else {
                        values.push(quote_spanned!(fspan=> #field: ::std::rc::Rc::new(#closure)));
                    }
                    overrides.push((
                        f.name.name.clone(),
                        f.params.len(),
                        quote_spanned!(fspan=> (self.#field)(self, #(#names),*)),
                        false,
                    ));
                }
                // ((WPA-rest) an `override var`: a cell of the object's, its setter's too)
                Member::Decl(Decl::Property(p))
                    if p.is_var()
                        && matches!(p.init, PropertyInit::Value(_))
                        && p.getter.is_none()
                        && p.setter.is_none() =>
                {
                    let (Binding::Name(n), PropertyInit::Value(v)) = (&p.binding, &p.init) else { continue };
                    let Some((_, Some(t))) = self.object_override_sig(&ancestors, &n.name, 0, true) else {
                        self.error(n.loc, format!("`{}` overrides no property of the object's supertypes", n.name));
                        continue;
                    };
                    let pspan = self.span(p.loc);
                    let field = format_ident!("p{k}", span = pspan);
                    k += 1;
                    let val = self.value_want(v, super::expr::Want { str_ok: false, ..Default::default() });
                    fields.push(quote_spanned!(pspan=> #field: ::std::cell::RefCell<#t>));
                    values.push(quote_spanned!(pspan=> #field: ::std::cell::RefCell::new(#val)));
                    overrides.push((
                        n.name.clone(),
                        0,
                        quote_spanned!(pspan=> ::core::clone::Clone::clone(&*self.#field.borrow())),
                        true,
                    ));
                    setters.push((n.name.clone(), quote_spanned!(pspan=> *self.#field.borrow_mut() = value)));
                }
                Member::Decl(Decl::Property(p)) if !p.is_var() && matches!(p.init, PropertyInit::Value(_)) => {
                    let (Binding::Name(n), PropertyInit::Value(v)) = (&p.binding, &p.init) else { continue };
                    let Some((_, Some(t))) = self.object_override_sig(&ancestors, &n.name, 0, true) else {
                        self.error(n.loc, format!("`{}` overrides no property of the object's supertypes", n.name));
                        continue;
                    };
                    let pspan = self.span(p.loc);
                    let field = format_ident!("p{k}", span = pspan);
                    k += 1;
                    let val = self.value_want(v, super::expr::Want { str_ok: false, ..Default::default() });
                    fields.push(quote_spanned!(pspan=> #field: #t));
                    values.push(quote_spanned!(pspan=> #field: #val));
                    overrides.push((
                        n.name.clone(),
                        0,
                        quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#field)),
                        true,
                    ));
                }
                // ((stage 16) an override computed by its accessors (a stored one the object's state made a local
                // of, `object_expr_value`, read and written by them): closures of the object, a getter's and a
                // setter's)
                Member::Decl(Decl::Property(p)) if p.getter.as_ref().is_some_and(|g| g.body.is_some()) => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let ty = match &p.ty {
                        Some(t) => Some(self.rust_type(t, TypePos::Value)),
                        None => self.object_override_sig(&ancestors, &n.name, 0, true).and_then(|(_, t)| t),
                    };
                    let Some(t) = ty else {
                        self.error(n.loc, format!("`{}` overrides no property of the object's supertypes", n.name));
                        continue;
                    };
                    // (a setter where a supertype's property has one)
                    let settable = ancestors.iter().any(|a| {
                        self.ancestor_decl(a).is_some_and(|ad| {
                            self.quiet(|me| me.trait_sigs(&ad, &a.args))
                                .iter()
                                .any(|s| s.kotlin == n.name && s.role == Role::Setter)
                        })
                    });
                    for (f, param) in super::object_expr::accessor_functions(p, n) {
                        if param.is_some() && !settable {
                            continue;
                        }
                        let fspan = self.span(f.loc);
                        let field = format_ident!("m{k}", span = fspan);
                        k += 1;
                        let (ps, names, ret) = match &param {
                            None => (Vec::new(), Vec::new(), Some(t.clone())),
                            Some(v) => (vec![t.clone()], vec![self.name_ident(&snake(&v.name.name), v.name.loc)], None),
                        };
                        let r = ret.as_ref().map(|r| quote_spanned!(fspan=> -> #r));
                        fields.push(
                            quote_spanned!(fspan=> #field: ::std::rc::Rc<dyn ::core::ops::Fn(&#obj, #(#ps),*) #r>),
                        );
                        let closure = self.object_fn_closure_with(
                            &f,
                            &ps,
                            ret.as_ref(),
                            &names,
                            Some((&quote!(#obj), &recv_trait)),
                        );
                        values.push(quote_spanned!(fspan=> #field: ::std::rc::Rc::new(#closure)));
                        match &param {
                            None => {
                                overrides.push((n.name.clone(), 0, quote_spanned!(fspan=> (self.#field)(self)), true))
                            }
                            Some(_) => {
                                setters.push((n.name.clone(), quote_spanned!(fspan=> (self.#field)(self, value))))
                            }
                        }
                    }
                }
                // (its diagnostics are given)
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Decl(Decl::Function(f)) if !f.type_params.is_empty() => {
                    self.error(f.loc, super::object_expr::generic_override_error(f));
                }
                Member::Decl(Decl::Function(f)) => {
                    // (a member extension, `override fun ContentDrawScope.draw()`: a class's member, `class.rs`)
                    self.error(
                        f.loc,
                        format!(
                            "`{}` is a member extension of an object expression: declare the object as a class (a class's member extensions are translated)",
                            f.name.name
                        ),
                    );
                }
                Member::Decl(Decl::Property(p)) => {
                    self.error(
                        p.loc,
                        "this property of an object expression is the object's state: written so it is one",
                    );
                }
                Member::Decl(d) => self.error(d.loc(), super::object_expr::object_declaration_error(d)),
                // (run where the object is made: `object_expr_value` writes its state and `init` blocks first)
                Member::Init(_) => {}
                Member::Constructor(c) => self.error(c.loc, "an object has no constructors"),
            }
        }
        // The traits: each supertype's, what the object overrides routed to its closures.
        let kt = self.kt(span);
        let mut impls = TokenStream::new();
        for a in &ancestors {
            let tr = self.ancestor_trait(a, false, span);
            let mut items = Vec::new();
            match &a.kind {
                SuperKind::Interface(_) | SuperKind::Class(_) => {
                    let Some(ad) = self.ancestor_decl(a) else { continue };
                    if let SuperKind::Class(r) = &a.kind
                        && ad.info.shape != Shape::Interface
                        && let Some(depth) = std::iter::once(d.clone()).chain(chain.clone()).position(|x| {
                            self.superclass(&x).is_some_and(|s| matches!(&s.kind, SuperKind::Class(c) if c == r))
                        })
                    {
                        let acc = ident(&format!("__kz_{}", type_snake(r)), span);
                        let base = ident(&format!("{r}Base"), span);
                        let bargs: Vec<TokenStream> = a.args.iter().map(|t| self.type_arg(t)).collect();
                        let bg = if bargs.is_empty() || !self.base_generic(r) {
                            quote!()
                        } else {
                            quote_spanned!(span=> <#(#bargs),*>)
                        };
                        let path = base_path(Place::Local, depth, span);
                        items.push(quote_spanned!(span=> fn #acc(&self) -> &#base #bg { #path }));
                    }
                    for s in self.trait_sigs(&ad, &a.args) {
                        if s.role == Role::Hidden {
                            continue;
                        }
                        let own = overrides.iter().find(|(n, ar, _, property)| {
                            *n == s.kotlin
                                && match s.role {
                                    Role::Function => *ar == s.arity && !*property,
                                    Role::Getter => *property,
                                    _ => false,
                                }
                        });
                        let setter = setters.iter().find(|(n, _)| *n == s.kotlin && s.role == Role::Setter);
                        let body = match (own, setter) {
                            (_, Some((_, b))) => {
                                let v = s.params.first().map(|(n, _)| n.clone());
                                Some(match v {
                                    Some(v) if v != "value" => quote_spanned!(span=> { let value = #v; #b; }),
                                    _ => quote_spanned!(span=> #b;),
                                })
                            }
                            (Some((_, _, b, _)), _) if s.suspend => Some(b.clone()),
                            (Some((_, _, b, _)), _) => Some(b.clone()),
                            (None, None) => None,
                        };
                        let body = match body {
                            Some(b) => Some(b),
                            None => chain.iter().take_while(|b| b.info.rust != ad.info.rust).find_map(|b| {
                                let bc: Vec<ConstructorParam> = match &b.ast {
                                    ClassAst::Class(c) => {
                                        c.primary_constructor.iter().flat_map(|p| p.params.clone()).collect()
                                    }
                                    ClassAst::Object(_) => Vec::new(),
                                };
                                let bm = members_of_ast(&b.ast);
                                crate::codegen::hierarchy::overrides(bm, &bc, &s).then(|| {
                                    let bt = b.info.members_trait().unwrap_or_default();
                                    let h = ident(
                                        &Self::hidden_name(&bt, &self.overrider_rust(&b.info.rust, bm, &s)),
                                        span,
                                    );
                                    let t = ident(&bt, span);
                                    let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                                    quote_spanned!(span=> #t::#h(self, #(#names),*))
                                })
                            }),
                        };
                        // ((stage 16) else the delegate of `I by value`, where the interface is one)
                        let body = match body {
                            None if s.required || delegated.iter().any(|(k, _)| *k == a.kind) => {
                                match delegated.iter().find(|(k, _)| *k == a.kind) {
                                    Some((_, path)) => {
                                        let m = ident(&s.rust, span);
                                        let names: Vec<&proc_macro2::Ident> = s.params.iter().map(|(n, _)| n).collect();
                                        let trp = self.ancestor_trait(a, true, span);
                                        Some(quote_spanned!(span=> #trp::#m(&*#path, #(#names),*)))
                                    }
                                    None => None,
                                }
                            }
                            b => b,
                        };
                        if let Some(b) = body {
                            items.push(sig_with_body(&s, b, span, &kt));
                        }
                    }
                }
                SuperKind::Base(b) => {
                    if let Some((acc, state)) = base_state(*b) {
                        let depth = chain.len();
                        let path = base_path(Place::Local, depth, span);
                        let a = ident(acc, span);
                        let s: TokenStream = respan(state.parse().unwrap_or_else(|_| quote!(_)), span);
                        items.push(quote_spanned!(span=> fn #a(&self) -> &#s { (#path).get_ref() }));
                    }
                    items.extend(self.object_api_overrides(b.rust, &overrides, span));
                }
                SuperKind::Api(t) => {
                    let t = t.clone();
                    items.extend(self.object_api_overrides(&t, &overrides, span));
                }
            }
            impls.extend(quote_spanned!(span=> #[allow(non_snake_case, clippy::all)] impl #tr for #obj { #(#items)* }));
        }
        let ptr = if trait_object(&main) == Some("Arc") {
            quote_spanned!(span=> ::std::sync::Arc)
        } else {
            quote_spanned!(span=> ::std::rc::Rc)
        };
        let o = self.fresh("object", span);
        quote_spanned! {span=>
            {
                #[allow(non_camel_case_types, clippy::type_complexity)]
                struct #obj { #(#fields),* }
                #(#helpers)*
                #impls
                let __kz_o = #obj { #(#values),* };
                #init
                let #o: #ptr<dyn #main_path> = #ptr::new(__kz_o);
                #o
            }
        }
    }

    /// A trait's path by its Rust name and type arguments (`PlateOpen`, `Feed<i32>`).
    fn ancestor_trait_named(&mut self, t: &str, args: &[Type], span: Span) -> TokenStream {
        let i = ident(t, span);
        let a: Vec<TokenStream> = args.iter().map(|x| self.type_arg(x)).collect();
        if a.is_empty() { quote_spanned!(span=> #i) } else { quote_spanned!(span=> #i<#(#a),*>) }
    }

    /// The signature (Rust's parameter types and result) of the member of an object's supertypes its member named
    /// `name` overrides: a user's trait's (by its declaration), an API trait's (by the index).
    fn object_override_sig(
        &mut self,
        ancestors: &[Ancestor],
        name: &str,
        arity: usize,
        property: bool,
    ) -> Option<(Vec<TokenStream>, Option<TokenStream>)> {
        for a in ancestors {
            match &a.kind {
                SuperKind::Interface(_) | SuperKind::Class(_) => {
                    let Some(ad) = self.ancestor_decl(a) else { continue };
                    let found = self.trait_sigs(&ad, &a.args).into_iter().find(|s| {
                        s.kotlin == name
                            && if property {
                                s.role == Role::Getter
                            } else {
                                s.role == Role::Function && s.arity == arity
                            }
                    });
                    if let Some(s) = found {
                        return Some((s.params.into_iter().map(|(_, t)| t).collect(), s.ret));
                    }
                }
                SuperKind::Base(b) => {
                    if let Some(x) = api_sig(b.rust, name, arity, a.kind.clone()) {
                        return Some(x);
                    }
                }
                SuperKind::Api(t) => {
                    if let Some(x) = api_sig(t, name, arity, a.kind.clone()) {
                        return Some(x);
                    }
                }
            }
        }
        None
    }

    /// An API trait's methods an object's members override, routed to them.
    fn object_api_overrides(
        &mut self,
        t: &str,
        overrides: &[(String, usize, TokenStream, bool)],
        span: Span,
    ) -> Vec<TokenStream> {
        let mut out = Vec::new();
        for (name, arity, body, _) in overrides {
            let Some(item) = index::lookup(name)
                .iter()
                .find(|i| i.via == t && i.kind == index::Kind::Method && i.params.len() == *arity)
            else {
                continue;
            };
            out.push(api_method(item, body.clone(), span));
        }
        out
    }
}

/// An API trait's method's parameter types and result, by its Kotlin name.
fn api_sig(t: &str, name: &str, arity: usize, _kind: SuperKind) -> Option<(Vec<TokenStream>, Option<TokenStream>)> {
    let item =
        index::lookup(name).iter().find(|i| i.via == t && i.kind == index::Kind::Method && i.params.len() == arity)?;
    let parse = |s: &str| -> TokenStream { s.parse().unwrap_or_else(|_| quote!(_)) };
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
pub(crate) fn api_method_pub(item: &index::Item, body: TokenStream, span: Span) -> TokenStream {
    api_method(item, body, span)
}

fn api_method(item: &index::Item, body: TokenStream, span: Span) -> TokenStream {
    api_method_bound(item, body, &HashMap::new(), span)
}

/// [`api_method`] of a generic trait's method, its type parameters `binds` (the trait's arguments).
fn api_method_bound(
    item: &index::Item,
    body: TokenStream,
    binds: &HashMap<String, TokenStream>,
    span: Span,
) -> TokenStream {
    let parse = |t: &str| -> TokenStream {
        if binds.is_empty() {
            respan(t.parse().unwrap_or_else(|_| quote!(_)), span)
        } else {
            super::callbacks::substituted(t, binds, span)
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
