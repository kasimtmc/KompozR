//! Kotlin's classes, objects, enum classes and type aliases (stage 14 WP0): what the generator knows of them (the
//! translation's own and the module table's, as items of the index's overlay) and the Rust they become.
//!
//! | Kotlin | Rust |
//! |---|---|
//! | `data class P(val x: Int, var y: String = "")` | `#[derive(Clone, PartialEq)] pub struct P { pub x: i32, pub y: kt::KtShared<String> }`; the constructor `#[named(type)] pub fn P(x: i32, #[default(…)] y: String) -> P`; getters `x()`, setters `set_y(v)`; `copy(…)` (`#[named]`, each parameter defaulting to the value's own), `component1()`…; Kotlin's `toString()` (`P(x=1, y=)`) as `KtToString`, `Display` and `Debug` |
//! | `class C(val id: Int) { var n = 0; init { … } }` | `pub struct C(Rc<__KzC>)`: Kotlin's reference (clones share the object; `==` is identity unless `equals` is overridden); its properties in `kt::KtVal`/`kt::KtVar` cells set as the object is made — the constructor's properties, then the initializers and `init` blocks in their order (`__kz_init`), the object already there (a member function an `init` block calls works); secondary constructors `C::__kz_ctor1(…)` delegating to the primary one, then their bodies |
//! | `object O { … }` | `pub struct O {}` (`O {}` its value: a braced struct, so a function `O` can be beside it); its members `&self` methods; its state the thread's (`kt::KtSingleton`), made at first use as Kotlin's object is |
//! | `companion object { … }` of `C` | an object `CCompanion` (`C.Companion`; a named one `CName`), `C::Companion` its value; `C.f()` is `CCompanion {}.f()`; its members are in scope in `C`'s body (an implicit receiver, `__kz_companion`) |
//! | `enum class E(val n: Int) { A(1), B(2) }` | `#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)] pub enum E { A, B }` with `name()`, `ordinal()`, `E::entries()`, `E::values()`, `E::value_of(…)`, the constructor's properties as getters (`n()`: a `match` of the entries' arguments), member functions taking `self` |
//! | (stage 16) `enum class E(var n: Int) { A(1) { init { … } }, B("b"); val m = n * 2; init { … }; constructor(s: String) : this(s.length) }` | the same enum, its entries' state a table of one object per entry (`__KzE`, cells; the thread's `KtSingleton`) made at the enum's first use as Kotlin's class initialization: each entry in order, its arguments, the constructor they choose (by names, count, types), the body's initializers and `init` blocks, then the entry body's own; `n()`/`set_n(v)` the entry's cell; an overridden property a `match` of the entries (the class's value `__kz_super_x`), an entry's own members hidden methods (`__kz_a_x`) its body's uses name (`enum_state`) |
//! | `interface I { fun f(): Int; val p: String }` | `pub trait I { fn f(&self) -> i32; fn p(&self) -> String; }` and what Kotlin's values of it are (`Rc<dyn I>`: see [`super::hierarchy`]); its companion an object as a class's (`I.Companion`) |
//! | `inner class C(…)` of `O` | a plain class holding `O`'s value (`__kz_outer`), made by `O`'s method `C(…)` (`o.C(…)`, `C(…)` in `O`); its members see `O`'s (`this@O`) after their own |
//! | `class C<T>(…)`, `fun <T> f(…)` | Rust's type parameters, bounded by their uses (see [`super::generics`]) |
//! | nested declarations (`class A { data class B … }`) | the outer's name before theirs (`AB`), Kotlin's `A.B` that type (the overlay's types), `B` alone inside `A` |
//! | `typealias N<T> = List<T>` | `pub type N<T> = Vec<T>;` and seen through wherever the generator reads a type (Kotlin's alias is the type) |
//! | `@Serializable` on a data class or an object | `#[derive(Route, Saveable)]` (a typed navigation route: kompoz-navigation's; no route of a property of a class or of its own serializer), its companion `serializer()` |
//! | `@Serializable` on a plain, open or sealed class | `impl Saveable` (its constructor's properties by name; a sealed class's case under `"type"`), `serializer()` |
//! | `class P(…) : Parcelable` (android.os's) with its `companion object CREATOR : Parcelable.Creator<P>` | `impl Saveable` (what `writeToParcel` writes, `kt::save_parcelable`; read back by `CREATOR.createFromParcel`); `@Parcelize` its `writeToParcel` too (the constructor's properties in order) and read back by its constructor |
//!
//! A class's members are translated as functions are (named arguments and defaults through `#[named]`), with the
//! class's value the implicit receiver (`self`). Inheritance — interfaces implemented, `open`, `abstract` and
//! `sealed` classes, the API's base classes — is [`super::hierarchy`]'s (stage 14 WPA), what a class's own Rust
//! holds of it written here (its base part `__kz_super`, its constructor's call first in its initializer, the trait
//! impls); an enum entry's body is an arm of its class's members' `match`es; a data class's body holds stored and
//! delegated (`by lazy`) properties, `==` and `toString()` of its constructor's properties only. (Stage 16) A
//! composable member is a hidden composable of the object beside the class (generic as its class and itself are; an
//! interface's or open class's through the trait's shared object, `composable_virtual`); a member extension a method
//! taking the extended value first (`__kz_ext`; its properties their accessors' functions, `ext_property`); a class
//! without a primary constructor made by its secondary ones (`: super(…)` first, then the class's initializers,
//! then their bodies: `__kz_new_with`); a nested class's constructor called by its own name only where Kotlin sees
//! that name (`nested_seen`).

use super::names::{ident, is_pascal, snake};
use super::resolve::*;
use super::types::TypePos;
use super::{FnState, Gen, allow_attr, respan};
use crate::ast::*;
use crate::index::{self, Kind, Receiver, flags, overlay};
use crate::pos::Loc;
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use std::collections::HashMap;

pub(crate) mod captures;
mod enum_state;
pub(crate) mod ext_property;
pub(crate) mod rewrite;

/// What a user's class-like declaration is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Data,
    Plain,
    Object,
    Companion,
    Enum,
    Interface,
}

/// How a data class's property is compared and hashed ([`Gen::data_field_kind`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldKind {
    /// `==` and `Hash` of its own.
    Plain,
    /// Its bits (`kt::KtBits`): a `Float`/`Double`.
    Bits,
    /// `==` only: the class has no `Hash`.
    Compared,
    /// (stage 14 LISTS) Kotlin's `Any` (`Any?`): `==` of what it holds (`kt::KtObject`'s; a derived `==` of an
    /// `Rc<dyn KtObject>` isn't Rust's to write), no `Hash`.
    Any,
}

/// A user's class, object, enum class or interface, as the generator knows it.
#[derive(Clone, Debug)]
pub(crate) struct UserClass {
    /// Kotlin's name, qualified by the classes it is nested in (`Catalog.Entry`).
    pub kotlin: String,
    /// Its Rust type's name (`CatalogEntry`).
    pub rust: String,
    pub shape: Shape,
    /// Its companion object's Rust type.
    pub companion: Option<String>,
    /// (stage 14 WPA) What may derive from it: a final class, an open, abstract or sealed one.
    pub inherit: super::hierarchy::Inherit,
    /// Its type parameters' names (`T` of `Crate<T>`).
    pub type_params: Vec<String>,
    /// An `inner` class: its objects hold their outer class's (the Rust type of `outer`).
    pub inner: Option<String>,
    /// A `fun interface`.
    pub fun_interface: bool,
    /// (stage 16 K6) The name of the trait of its members an open, abstract or sealed class (or a sealed interface)
    /// has: `{rust}Open`, unless another of the user's types is named so — a sealed interface's nested `object
    /// Open` (`FilterOpen`) — then `{rust}OpenMembers` (`collect_classes` chooses).
    pub open: String,
    /// (stage 16 K6) A local class's type parameters of the functions and classes around it (`T` of `fun <T> f() {
    /// class Holder : Box<T> }`), its own first: Rust's hoisted item can't see them, so it has them as its own.
    pub lifted: Vec<String>,
}

impl UserClass {
    /// The trait of its members a class others derive from has (`PlateOpen` of `abstract class Plate`; an
    /// interface's is itself); none for a final class.
    pub fn members_trait(&self) -> Option<String> {
        use super::hierarchy::Inherit;
        match (self.shape, self.inherit) {
            // (a sealed interface's values are its enum's: its members' trait another)
            (Shape::Interface, Inherit::Sealed) => Some(self.open.clone()),
            (Shape::Interface, _) => Some(self.rust.clone()),
            (_, Inherit::Open | Inherit::Abstract | Inherit::Sealed) => Some(self.open.clone()),
            _ => None,
        }
    }

    /// The Rust type Kotlin's type of its name is, a value's: an open or abstract class's trait object
    /// (`PlateOpen`, held as `Rc<dyn PlateOpen>`), else its own (an interface's trait, held so too).
    pub fn value_rust(&self) -> String {
        use super::hierarchy::Inherit;
        match (self.shape, self.inherit) {
            (Shape::Data | Shape::Plain, Inherit::Open | Inherit::Abstract) => self.open.clone(),
            _ => self.rust.clone(),
        }
    }

    /// Whether Kotlin's values of its type are shared trait objects (`Rc<dyn …>`).
    pub fn is_dyn(&self) -> bool {
        use super::hierarchy::Inherit;
        (self.shape == Shape::Interface && self.inherit != Inherit::Sealed)
            || (matches!(self.shape, Shape::Data | Shape::Plain)
                && matches!(self.inherit, Inherit::Open | Inherit::Abstract))
    }
}

/// A class-like declaration found, with what encloses it.
#[derive(Clone, Debug)]
pub(crate) enum ClassAst {
    Class(Box<Class>),
    Object(Box<Object>),
}

#[derive(Clone, Debug)]
pub(crate) struct ClassDecl {
    pub info: UserClass,
    pub ast: ClassAst,
    /// The Rust name of the class it is nested in.
    pub outer: Option<String>,
    /// Declared by the translation's own text (else the module table's: known, not written).
    pub own: bool,
}

/// The tables of the user's types.
#[derive(Default)]
pub(crate) struct ClassTable {
    /// By Rust name.
    pub classes: HashMap<String, UserClass>,
    /// (stage 17 K7) The properties declared without a value that the class's initializers give one (`val x: Int`,
    /// then `init { x = … }`): their classes' Rust names and their Kotlin names.
    pub deferred: std::collections::HashSet<(String, String)>,
    /// (stage 17 K7) Those of [`deferred`](Self::deferred) that are `val`s: assigned by the initializers only.
    pub deferred_vals: std::collections::HashSet<(String, String)>,
    /// Kotlin's names (qualified, and a nested one's own name) → Rust names.
    pub names: HashMap<String, String>,
    /// The type aliases (the translation's and the module table's Kotlin ones) by name.
    pub aliases: HashMap<String, TypeAlias>,
    pub decls: Vec<ClassDecl>,
    /// The type arguments of the object expression being written's interface (`Source<Int>`'s).
    pub object_args: Vec<Type>,
    /// Items a class's members put beside the class (a composable member's hidden composable function).
    pub side_items: TokenStream,
    /// The generic functions of the trait being written (its extension trait's).
    pub trait_ext: Vec<TokenStream>,
    /// The where clause of the trait being written's provided methods (its type parameters' bounds).
    pub trait_where: TokenStream,
    /// (stage 14 FINAL-T) What a generic function's body of an extension trait starts with: its overrides' calls
    /// (`hierarchy::generic_dispatch`).
    pub dispatch: TokenStream,
    /// The star projections of the function's parameters being written (their places, the type parameters they are).
    pub stars: Option<Vec<(crate::pos::Loc, proc_macro2::Ident)>>,
    /// (stage 14 WPD) The local classes of the text's functions, by the function's place (its start's offset):
    /// (Kotlin's name, Rust's), what [`Gen::enter_locals`] puts in scope.
    pub locals: HashMap<usize, Vec<(&'static str, &'static str)>>,
    /// The function each local class (Rust's name) is declared in (its start's offset).
    pub local_fn: HashMap<String, usize>,
    /// The places of local declarations refused (with an error of their own: a local interface, enum, object).
    pub refused_locals: Vec<Loc>,
    /// The object expressions made local classes (`find_locals`), by their start's offset: the classes' Rust names.
    pub local_objects: HashMap<usize, String>,
    /// (stage 16 K3) What each local class (Rust's name) uses of the function around it, recorded where it is
    /// declared (`captures`).
    pub captures: HashMap<String, Vec<captures::Capture>>,
    /// (stage 16) The superclass constructor's arguments a secondary constructor gives (`constructor(x: Int) :
    /// super(x)`), read by the next `super_init` in place of the class header's.
    pub super_args: Option<Vec<Arg>>,
    /// (stage 16 K6) The type parameters (and `where` bounds) of the functions and classes around each place that
    /// may declare local classes, by the place's key (`local_hosts`'): what a local class there lifts.
    pub generic_scopes: HashMap<usize, (Vec<TypeParam>, Vec<TypeConstraint>)>,
}

/// The Rust name of a companion of the class `outer_rust`, named `name` (none: `Companion`).
fn companion_rust(outer_rust: &str, name: Option<&Ident>) -> String {
    format!("{outer_rust}{}", name.map_or("Companion", |n| n.name.as_str()))
}

/// The class-like declarations of `decls` (and those nested in them), with their Rust names.
pub(crate) fn find_classes(decls: &[&Decl], own: bool, out: &mut Vec<ClassDecl>) {
    for d in decls {
        find_in(d, None, own, out);
    }
}

/// (stage 14 FINAL-T) The Rust names of the standard library's types the generator reads in the API's signatures
/// (`Vec<T>` a list, `Option<T>` a nullable, …) and the prelude puts in every module: a user's top-level class of
/// one of these names is `Kt` and its name in Rust (`class Vec` → `KtVec`), so that neither its signatures are read
/// as the standard type's nor the module's own Rust loses the prelude's type.
///
/// (Stage 17 K12) Every name of Rust's prelude too (its traits and types, `Sized`, `Clone`, `Default`, `Fn`,
/// `Iterator`, `Result`, …, and its values `Some`, `None`, `Ok`, `Err`): a Kotlin `interface Sized` or `class Ok` is
/// Kotlin's own name, as legal as any, while a Rust item of that name in the module would hide the prelude's from
/// every bound and path written there (`T: ?Sized` is an error once `Sized` is the user's trait; `Ok(x)` builds the
/// user's class). `interface Sized` is `KtSized` in Rust — for the generated code, the module's own Rust, the
/// language server's hover, alike; a nested one keeps its outer's prefix (`Shape.Sized` is `ShapeSized`).
const STD_NAMES: &[&str] = &[
    "Vec",
    "VecDeque",
    "Option",
    "String",
    "Box",
    "Rc",
    "Arc",
    "HashMap",
    "HashSet",
    "BTreeMap",
    "BTreeSet",
    "KtSet",
    "KtMap",
    "KtProgression",
    "RangeInclusive",
    "List",
    "MutableList",
    // (stage 17 K12) Rust's prelude (2024 edition), its types and traits …
    "Copy",
    "Send",
    "Sized",
    "Sync",
    "Unpin",
    "Drop",
    "Fn",
    "FnMut",
    "FnOnce",
    "AsyncFn",
    "AsyncFnMut",
    "AsyncFnOnce",
    "ToOwned",
    "Clone",
    "PartialEq",
    "PartialOrd",
    "Eq",
    "Ord",
    "AsRef",
    "AsMut",
    "Into",
    "From",
    "Default",
    "Iterator",
    "Extend",
    "IntoIterator",
    "DoubleEndedIterator",
    "ExactSizeIterator",
    "Result",
    "ToString",
    "TryFrom",
    "TryInto",
    "FromIterator",
    "Future",
    "IntoFuture",
    // … and its values (a class's constructor function, an object's value, have these names)
    "Some",
    "None",
    "Ok",
    "Err",
];

/// The Rust name of a user's top-level type named `name` (see [`STD_NAMES`]).
pub(crate) fn top_level_rust(name: &str) -> String {
    if STD_NAMES.contains(&name) { format!("Kt{name}") } else { name.to_string() }
}

fn find_in(d: &Decl, outer: Option<(&str, &str)>, own: bool, out: &mut Vec<ClassDecl>) {
    let qualify = |name: &str| match outer {
        Some((k, r)) => (format!("{k}.{name}"), format!("{r}{name}")),
        None => (name.to_string(), top_level_rust(name)),
    };
    match d {
        Decl::Class(c) => {
            let (kotlin, rust) = qualify(&c.name.name);
            let shape = match c.kind {
                ClassKind::Enum => Shape::Enum,
                ClassKind::Interface | ClassKind::FunInterface => Shape::Interface,
                ClassKind::Annotation => return,
                ClassKind::Class if c.is_data() => Shape::Data,
                ClassKind::Class => Shape::Plain,
            };
            let companion = c.companion().map(|o| companion_rust(&rust, o.name.as_ref()));
            let inherit = super::hierarchy::Inherit::of(&c.modifiers, shape);
            let mut c = api_typed_overrides(c);
            // ((stage 16) its member extension properties: their accessors' functions, `ext_property`)
            let ext_properties = ext_property::as_functions(&mut c.body);
            ext_property::reads_as_calls(&mut c.body, &ext_properties);
            let c = &c;
            out.push(ClassDecl {
                info: UserClass {
                    kotlin: kotlin.clone(),
                    rust: rust.clone(),
                    shape,
                    companion,
                    inherit,
                    type_params: c.type_params.iter().map(|t| t.name.name.clone()).collect(),
                    inner: if c.is_inner() { outer.map(|(_, r)| r.to_string()) } else { None },
                    fun_interface: c.kind == ClassKind::FunInterface,
                    open: format!("{rust}Open"),
                    lifted: Vec::new(),
                },
                ast: ClassAst::Class(c.clone()),
                outer: outer.map(|(_, r)| r.to_string()),
                own,
            });
            for m in &c.body.members {
                if let Member::Decl(inner) = m {
                    find_in(inner, Some((&kotlin, &rust)), own, out);
                }
            }
        }
        Decl::Object(o) => {
            let (kotlin, rust, shape) = if o.is_companion() {
                let (ok, or) = outer.unwrap_or(("", ""));
                let name = o.name.as_ref().map_or("Companion", |n| n.name.as_str());
                (format!("{ok}.{name}"), companion_rust(or, o.name.as_ref()), Shape::Companion)
            } else {
                let Some(n) = &o.name else { return };
                let (k, r) = qualify(&n.name);
                (k, r, Shape::Object)
            };
            out.push(ClassDecl {
                info: UserClass {
                    kotlin: kotlin.clone(),
                    rust: rust.clone(),
                    shape,
                    companion: None,
                    inherit: super::hierarchy::Inherit::Final,
                    type_params: Vec::new(),
                    inner: None,
                    fun_interface: false,
                    open: format!("{rust}Open"),
                    lifted: Vec::new(),
                },
                ast: ClassAst::Object({
                    // ((stage 16) its member extension properties: `ext_property`)
                    let mut o = o.clone();
                    let names = ext_property::as_functions(&mut o.body);
                    ext_property::reads_as_calls(&mut o.body, &names);
                    o
                }),
                outer: outer.map(|(_, r)| r.to_string()),
                own,
            });
            for m in &o.body.members {
                if let Member::Decl(inner) = m {
                    find_in(inner, Some((&kotlin, &rust)), own, out);
                }
            }
        }
        _ => {}
    }
}

/// (stage 14 FINAL-T) A class implementing an API interface, its overriding properties typed as the API's methods
/// give them where the API names a type of its own for what Kotlin's declaration writes otherwise (`override val
/// metadata: Map<String, Any>` of a `Scene`: navigation3's `Metadata`).
fn api_typed_overrides(c: &Class) -> Box<Class> {
    let mut c = Box::new(c.clone());
    let traits: Vec<String> = c
        .supers
        .iter()
        .filter_map(|s| s.ty.simple_name())
        .map(|n| index::rust_type(&n).unwrap_or_else(|| super::last_segment(&n)).to_string())
        .collect();
    let api_type = |name: &str, ty: &Type| -> Option<Type> {
        let item = index::lookup(name).iter().find(|i| {
            traits.iter().any(|t| *t == i.via) && i.kind == Kind::Method && i.params.is_empty() && i.owner.is_empty()
        })?;
        let ret = item.ret.trim();
        let own = ret.chars().all(|ch| ch.is_alphanumeric() || ch == '_');
        let written = ty.simple_name().unwrap_or_default();
        (own && ret.chars().next().is_some_and(char::is_uppercase) && super::last_segment(&written) != ret)
            .then(|| super::hierarchy::named_type(ret, ty.loc))
    };
    for m in &mut c.body.members {
        if let Member::Decl(Decl::Property(p)) = m
            && super::hierarchy::is_override(&p.modifiers)
            && let (Binding::Name(n), Some(t)) = (&p.binding, &p.ty)
            && let Some(nt) = api_type(&n.name, t)
        {
            p.ty = Some(nt);
        }
    }
    if let Some(pc) = &mut c.primary_constructor {
        for cp in &mut pc.params {
            if cp.property.is_some()
                && super::hierarchy::is_override(&cp.param.modifiers)
                && let Some(t) = &cp.param.ty
                && let Some(nt) = api_type(&cp.param.name.name, t)
            {
                cp.param.ty = Some(nt);
            }
        }
    }
    c
}

/// (stage 14 FINAL-T) Whether an initializer reads the object being made (`this`, `super`).
fn reads_object(e: &Expr) -> bool {
    let mut found = false;
    super::generics::walk_expr(e, &mut |x| {
        found |= matches!(x.kind, ExprKind::This { .. } | ExprKind::Super { .. })
            || matches!(&x.kind, ExprKind::Member { receiver, .. } if matches!(receiver.kind, ExprKind::Super { .. }));
    });
    found
}

/// Whether a declaration of the module table is seen by another file (Kotlin's `private` is the file's).
pub(crate) fn exported(d: &Decl) -> bool {
    let m = match d {
        Decl::Function(f) => &f.modifiers,
        Decl::Property(p) => &p.modifiers,
        Decl::Class(c) => &c.modifiers,
        Decl::Object(o) => &o.modifiers,
        Decl::TypeAlias(a) => &a.modifiers,
        Decl::Failed { .. } => return false,
    };
    m.visibility() != Visibility::Private
}

/// What a member function or property is written in.
#[derive(Clone)]
pub(crate) struct MemberCx {
    /// The type it is a member of (Rust's name; an open class's or an interface's trait).
    pub owner: String,
    pub shape: Shape,
    /// The companion whose members are in scope (the class's own, or the companion itself's).
    pub companion: Option<String>,
    /// An inner class's outer objects, nearest first: implicit receivers after its own (`this@Outer`).
    pub outers: Vec<Outer>,
}

/// An inner class's outer object, as its members see it: a local made at their start (`let __kz_outer =
/// self.__kz_outer();`), an implicit receiver labeled with the outer class's name.
#[derive(Clone, Debug)]
pub(crate) struct Outer {
    /// The local (`__kz_outer`, `__kz_outer2`, …).
    pub var: String,
    /// What it is read from (`self.__kz_outer()`, `__kz_outer.__kz_outer()`).
    pub from: String,
    /// The outer class's Rust name.
    pub ty: String,
    pub value: Ty,
    /// Its Kotlin name (`this@Scoreboard`).
    pub label: String,
}

impl ClassDecl {
    /// Where the declaration is.
    pub(crate) fn info_loc(&self) -> Loc {
        class_loc(&self.ast)
    }
}

impl MemberCx {
    /// The receiver a member takes: `&self`, an enum's `self` (a `Copy` value).
    fn receiver(&self, span: Span) -> TokenStream {
        if self.shape == Shape::Enum { quote_spanned!(span=> self) } else { quote_spanned!(span=> &self) }
    }
}

fn item(kotlin: &str, rust: &str, kind: Kind, owner: &str) -> index::Item {
    index::Item {
        kotlin: overlay::intern(kotlin),
        rust: overlay::intern(rust),
        kind,
        krate: "",
        module: "",
        owner: overlay::intern(owner),
        via: "",
        receiver: Receiver::None,
        params: &[],
        ret: "()",
        flags: flags::REACHABLE,
    }
}

impl Gen<'_, '_> {
    // ---- What the generator knows ------------------------------------------------------------------------------

    /// The user's type a Kotlin type name is (`Entry` inside `Catalog`, `Catalog.Entry`, `Note`).
    pub(crate) fn user_class(&self, kotlin: &str) -> Option<&UserClass> {
        // (a local class of the function being written first: Kotlin's innermost declaration)
        if let Some(rust) = overlay::local_class(kotlin) {
            return self.classes.classes.get(rust);
        }
        let rust = self.classes.names.get(kotlin)?;
        self.classes.classes.get(rust)
    }

    /// (stage 16) Whether a nested class's own name is seen where the generator is: in its outer class (and what that
    /// holds), a direct subclass of it, a file importing it — elsewhere a call `Stroke(…)` is another's, the API's, not
    /// `RatingStyle.Stroke`'s (C++ kompozc's 6bc4fbf/0704e5d point; a type of that name outside stays the nested one,
    /// as the generator read Kotlin's names before).
    pub(crate) fn nested_seen(&self, c: &UserClass) -> bool {
        let Some(range) = self.decl_range else { return true };
        // (its outermost class)
        // ((stage 16 K3) the text's own declaration first: the module's other copy of it isn't where it is written)
        let find = |rust: &str| {
            let all = || self.classes.decls.iter().filter(move |d| d.info.rust == rust);
            all().find(|d| d.own).or_else(|| all().next())
        };
        let mut top = find(&c.rust);
        let mut outers = Vec::new();
        while let Some(d) = top {
            match &d.outer {
                Some(o) => {
                    outers.push(o.clone());
                    top = find(o);
                }
                None => break,
            }
        }
        let Some(top) = top else { return true };
        if !top.own {
            return false;
        }
        let at = class_loc(&top.ast);
        if at.start.offset >= range.start.offset && at.end.offset <= range.end.offset {
            return true;
        }
        // ((stage 16 K3) a declaration written inside it: one of its nested classes, `interface Filter { fun keep(e:
        // Entry) }` in `Catalog`)
        if range.start.offset >= at.start.offset && range.end.offset <= at.end.offset {
            return true;
        }
        // (imported by its outer's name: `import ….RatingStyle.Stroke`)
        let short = c.kotlin.rsplit('.').next().unwrap_or(&c.kotlin);
        let outer_kotlin = c.kotlin.rsplit_once('.').map_or("", |(o, _)| o);
        let outer_name = outer_kotlin.rsplit('.').next().unwrap_or(outer_kotlin);
        if self.file.imports.get(short).is_some_and(|(q, _)| q.last().is_some_and(|l| l.name == outer_name)) {
            return true;
        }
        // (in a direct subclass of an outer class: the classes of the declaration being written, by their supertypes'
        // names — not `ancestors`, which reads names through here)
        let outer_names: Vec<&str> = outers
            .iter()
            .filter_map(|o| self.classes.classes.get(o))
            .map(|o| o.kotlin.rsplit('.').next().unwrap_or(&o.kotlin))
            .collect();
        self.classes.decls.iter().filter(|d| d.own).any(|d| {
            let l = class_loc(&d.ast);
            let supers = match &d.ast {
                ClassAst::Class(k) => &k.supers,
                ClassAst::Object(o) => &o.supers,
            };
            l.start.offset >= range.start.offset
                && l.end.offset <= range.end.offset
                && supers
                    .iter()
                    .any(|s| s.ty.simple_name().is_some_and(|n| outer_names.contains(&super::last_segment(&n))))
        })
    }

    /// (stage 16 K3) Kotlin's names of the user's class `rust` (`KClass.simpleName`, `qualifiedName`): an object
    /// expression's none, a local class's (and what it holds) its own name only, another's its name and the file's
    /// package with its outer classes'.
    pub(crate) fn kotlin_class_names(&self, rust: &str, kotlin: &str) -> (Option<String>, Option<String>) {
        let kotlin = self.classes.classes.get(rust).map_or(kotlin, |c| c.kotlin.as_str());
        if kotlin == "<object>" || kotlin.starts_with("<object>.") {
            return (None, None);
        }
        let simple = kotlin.rsplit('.').next().unwrap_or(kotlin).to_string();
        // (a local class, or a class in one: Kotlin's qualified name is null)
        let mut cur = self.classes.decls.iter().find(|d| d.info.rust == rust);
        while let Some(d) = cur {
            if self.classes.local_fn.contains_key(&d.info.rust) {
                return (Some(simple), None);
            }
            cur = d.outer.as_ref().and_then(|o| self.classes.decls.iter().find(|x| x.info.rust == *o));
        }
        let qualified =
            if self.file.package.is_empty() { kotlin.to_string() } else { format!("{}.{}", self.file.package, kotlin) };
        (Some(simple), Some(qualified))
    }

    /// `kt::kt_class_named::<T>(…)`: what an object of the user's class `d` says as it is made (see
    /// `kompoz_runtime::kt::kt_class_named`), in its `impl`. ((stage 17 K7) A generic class's too — a local class of a
    /// generic function is one, its function's type parameters lifted onto it —: `Self`, each of its types said as it
    /// is first made; its type parameters are `'static`, as every class's are.)
    pub(crate) fn class_named(&mut self, d: &ClassDecl, span: Span) -> TokenStream {
        let generic = !d.info.type_params.is_empty()
            || d.info
                .inner
                .as_ref()
                .is_some_and(|o| self.user_class_rust(o).is_some_and(|o| !o.type_params.is_empty()));
        let kt = self.kt(span);
        let ty = if generic {
            quote_spanned!(span=> Self)
        } else {
            let i = ident(&d.info.rust, span);
            quote!(#i)
        };
        let (s, q) = self.kotlin_class_names(&d.info.rust, &d.info.kotlin);
        let opt = |v: Option<String>| match v {
            Some(v) => quote_spanned!(span=> ::core::option::Option::Some(#v)),
            None => quote_spanned!(span=> ::core::option::Option::None),
        };
        let (s, q) = (opt(s), opt(q));
        // ((stage 17 K9) what its objects are as `Any`: their supertypes — `other is Animal` of a `Dog`, an
        // `equals`'s — through a root trait's `__kz_cast` (its casts, the same in each root); a class not generic, its
        // `==`, `toString()` and `hashCode()`)
        let root = self.ancestors(d).into_iter().find(|a| {
            matches!(a.kind, super::hierarchy::SuperKind::Interface(_) | super::hierarchy::SuperKind::Class(_))
                && self.ancestor_decl(a).is_some_and(|x| self.is_root(&x))
        });
        let mut eq = quote_spanned!(span=> ::core::option::Option::None);
        let casts = match root {
            Some(r) if d.info.shape != Shape::Enum => {
                let tr = self.ancestor_trait(&r, true, span);
                // ((stage 17 K10) its `equals` of an object of any class held as `Any`: the root's `__kz_eq`, which
                // asks the class's own or inherited `equals`)
                eq = quote_spanned!(span=> ::core::option::Option::Some(|__kz_a, __kz_b| {
                    __kz_a.downcast_ref::<#ty>().is_some_and(|__kz_a| #tr::__kz_eq(__kz_a, __kz_b))
                }));
                quote_spanned!(span=> #kt::kt_object_casts::<#ty>(|__kz_o, __kz_to| {
                    ::core::option::Option::and_then(__kz_o.downcast_ref::<#ty>(), |__kz_o| #tr::__kz_cast(__kz_o, __kz_to))
                });)
            }
            _ => quote!(),
        };
        let any_class = if generic || d.info.shape == Shape::Enum {
            quote!()
        } else {
            quote_spanned!(span=> #kt::kt_object_class::<#ty>(#eq);)
        };
        quote_spanned!(span=> #kt::kt_class_named::<#ty>(#s, #q); #casts #any_class)
    }

    /// (stage 16 K3) The user's type a type's one-segment name is where the generator is: a local class, a top-level
    /// one, a nested one where its own name is seen (`nested_seen`) — outside its outer class `Stroke` is the API's
    /// type of that name, as Kotlin resolves it (where the API has none, the nested one: a member's signature read
    /// where another declaration implements it is its class's).
    pub(crate) fn type_user_class(&self, kotlin: &str) -> Option<&UserClass> {
        let c = self.user_class(kotlin)?;
        if overlay::local_class(kotlin).is_none()
            && !kotlin.contains('.')
            && c.kotlin.contains('.')
            && !self.nested_seen(c)
            && api_type(kotlin)
        {
            return None;
        }
        Some(c)
    }

    /// Puts the local classes of the function at `loc` in scope until the guard is dropped.
    pub(crate) fn enter_locals(&self, loc: Loc) -> overlay::LocalsEntered {
        overlay::enter_locals(self.classes.locals.get(&loc.start.offset).map_or(&[], |l| l.as_slice()))
    }

    /// Puts the local classes of the function a local class (Rust's name) is declared in in scope, so its members
    /// see them, until the guard is dropped.
    fn enter_locals_of(&self, rust: &str) -> overlay::LocalsEntered {
        let names = self.classes.local_fn.get(rust).and_then(|f| self.classes.locals.get(f));
        overlay::enter_locals(names.map_or(&[], |l| l.as_slice()))
    }

    /// (stage 16) Puts the local classes `stmts` declare in scope (their Kotlin names theirs, over any of an outer
    /// block's), until the guard is dropped.
    pub(crate) fn enter_block_locals(&self, stmts: &[Stmt]) -> Option<overlay::LocalsEntered> {
        let mut names = Vec::new();
        for s in stmts {
            let StmtKind::Decl(d @ (Decl::Class(_) | Decl::Object(_))) = &s.kind else { continue };
            let at = d.loc();
            for c in &self.classes.decls {
                let l = class_loc(&c.ast);
                if c.own
                    && l.start.offset >= at.start.offset
                    && l.end.offset <= at.end.offset
                    && self.classes.local_fn.contains_key(&c.info.rust)
                {
                    names.push((overlay::intern(&c.info.kotlin), overlay::intern(&c.info.rust)));
                }
            }
        }
        (!names.is_empty()).then(|| overlay::enter_locals(&names))
    }

    /// Whether a declaration at `loc` is a local class hoisted beside its function (written there, not where
    /// declared), or one refused.
    pub(crate) fn is_hoisted_local(&self, loc: Loc) -> bool {
        self.classes.refused_locals.contains(&loc)
            || self
                .classes
                .decls
                .iter()
                .any(|d| d.own && class_loc(&d.ast) == loc && self.classes.local_fn.contains_key(&d.info.rust))
    }

    /// The user's type of a Rust name.
    pub(crate) fn user_class_rust(&self, rust: &str) -> Option<&UserClass> {
        self.classes.classes.get(rust)
    }

    /// The user's class whose open trait (`UserClass::open`, `PlateOpen`) has this Rust name.
    pub(crate) fn user_class_of_open(&self, rust: &str) -> Option<&UserClass> {
        self.classes.classes.values().find(|c| c.open == rust && c.members_trait().is_some())
    }

    /// The user's type an expression names, if it is a type's name (`Tally`, `Catalog.Defaults`).
    pub(crate) fn user_type_expr(&self, e: &Expr) -> Option<UserClass> {
        match &e.kind {
            ExprKind::Name(n) if is_pascal(&n.name) && !self.is_local(&n.name) => self.user_class(&n.name).cloned(),
            ExprKind::Member { receiver, safe: false, name } if is_pascal(&name.name) => {
                let outer = self.user_type_expr(receiver)?;
                self.user_class(&format!("{}.{}", outer.kotlin, name.name)).cloned()
            }
            _ => None,
        }
    }

    /// `receiver.member` where `receiver` names a user's object, or a class whose companion has `member`: the object's
    /// value (`Tally {}`, `LedgerCompanion {}`), its type's name.
    pub(crate) fn user_object_value(&self, receiver: &Expr, member: &str, span: Span) -> Option<(TokenStream, String)> {
        let rust = self.user_object_ty(receiver, member)?;
        let v = self.object_value(&rust, span);
        Some((v, rust))
    }

    /// (stage 16 K5) The value of the user's object `rust` (its struct, `Tally {}`), an object's through
    /// `__kz_object()`: Kotlin's object is initialized at its first reference — its `init` blocks run, its class's
    /// Kotlin names said (`kt_class_named`) —, whatever that reference is (`val i: Indication = NoIndication`, its
    /// `::class`, a member); a companion's is its struct as it is (made where its class is).
    pub(crate) fn object_value(&self, rust: &str, span: Span) -> TokenStream {
        let i = proc_macro2::Ident::new(rust, span);
        if self.user_class_rust(rust).is_some_and(|c| c.shape == Shape::Object) {
            quote_spanned!(span=> #i::__kz_object())
        } else {
            quote_spanned!(span=> #i {})
        }
    }

    /// The object [`Gen::user_object_value`] gives: its Rust type's name.
    pub(crate) fn user_object_ty(&self, receiver: &Expr, member: &str) -> Option<String> {
        let c = self.user_type_expr(receiver)?;
        let rust = match c.shape {
            Shape::Object | Shape::Companion => c.rust.clone(),
            _ => {
                let companion = c.companion.clone()?;
                if member == "Companion" || members_of(&companion, member).next().is_some() {
                    companion
                } else {
                    return None;
                }
            }
        };
        Some(rust)
    }

    /// A user's type named as a value (`Tally`, `Ledger` of a class with a companion: Kotlin's companion): the
    /// object's value and type.
    pub(crate) fn user_name_value(&self, name: &str, span: Span) -> Option<(TokenStream, Ty)> {
        let c = self.user_class(name)?;
        let rust = match c.shape {
            Shape::Object | Shape::Companion => c.rust.clone(),
            _ => c.companion.clone()?,
        };
        let i = proc_macro2::Ident::new(&rust, span);
        // ((WPA-rest) an object of a base of the second kind, `object WrappedUUIDNavType : NavType<…>(…)`: Kotlin's
        // value of it the base's struct made of it)
        if let Some(b) = self.callbacks_base_of(&rust) {
            // ((stage 14 FINAL-T) of the base's type arguments: `NavigationEventHandler<NavigationEventInfo.None>`)
            let args = self
                .decl_of(&rust)
                .and_then(|d| self.superclass(&d))
                .map(|s| super::hierarchy::type_args_of(&s.ty))
                .unwrap_or_default();
            // ((stage 14 FINAL) a generic struct given no arguments, `KSerializer<T>`: its arguments the object's,
            // inferred)
            let n = crate::index::generics(b.value).map_or(0, |g| g.len());
            if args.is_empty() && n > 0 {
                let v = proc_macro2::Ident::new(b.value, span);
                let holes = (0..n).map(|_| quote_spanned!(span=> _));
                let v = quote_spanned!(span=> #v<#(#holes),*>);
                let o = self.object_value(&rust, span);
                return Some((quote_spanned!(span=> <#v as ::core::convert::From<#i>>::from(#o)), Ty::named(b.value)));
            }
            let ty = self.callbacks_value_ty(b, &args);
            let v = self.rust_of_ty(&ty, span);
            let o = self.object_value(&rust, span);
            return Some((quote_spanned!(span=> <#v as ::core::convert::From<#i>>::from(#o)), ty));
        }
        Some((self.object_value(&rust, span), Ty::named(&rust)))
    }

    /// A Kotlin type alias's type for `t` (`Names` → `List<String>`, `Cells<Int>` → `List<List<Int>>`), its
    /// nullability added; none for a type that isn't one.
    pub(crate) fn expand_alias(&self, t: &Type) -> Option<Type> {
        let TypeKind::Named(segs) = &t.kind else { return None };
        let [seg] = segs.as_slice() else { return None };
        // ((stage 17 K11) Kotlin's `KProperty1<T, V>`, `KFunction1<T, R>`: the function types their values are here)
        if !self.classes.aliases.contains_key(&seg.name.name)
            && self.user_class(&seg.name.name).is_none()
            && let Some(f) = super::types::reflect_fn_type(t)
        {
            return Some(f);
        }
        let alias = self.classes.aliases.get(&seg.name.name)?;
        let mut binds: HashMap<String, Type> = HashMap::new();
        for (p, a) in alias.type_params.iter().zip(&seg.args) {
            if let TypeArg::Type { ty, .. } = a {
                binds.insert(p.name.name.clone(), ty.clone());
            }
        }
        let mut out = substitute(&alias.ty, &binds);
        out.nullable |= t.nullable;
        Some(out)
    }

    /// The user's classes whose constructors are `#[named(type)]` functions, as `named_args!` and `#[kompozable]`
    /// are told of them (`Note(rrd), CatalogEntry(rd)`: the API index doesn't list them): their calls with named
    /// arguments or defaults left out go through their types' builders.
    pub(crate) fn types_list(&self, span: Span) -> Option<TokenStream> {
        let mut out = Vec::new();
        for d in &self.classes.decls {
            let ClassAst::Class(k) = &d.ast else { continue };
            if !matches!(d.info.shape, Shape::Data | Shape::Plain) {
                continue;
            }
            // (an abstract or sealed class has no constructor of its own, an inner one's is its outer's method)
            if matches!(d.info.inherit, super::hierarchy::Inherit::Abstract | super::hierarchy::Inherit::Sealed)
                || d.info.inner.is_some()
            {
                continue;
            }
            let letters: String = k
                .primary_constructor
                .iter()
                .flat_map(|p| &p.params)
                .map(|cp| if cp.param.default.is_some() { 'd' } else { 'r' })
                .collect();
            let name = proc_macro2::Ident::new(&d.info.rust, span);
            out.push(if letters.is_empty() {
                quote_spanned!(span=> #name())
            } else {
                let l = proc_macro2::Ident::new(&letters, span);
                quote_spanned!(span=> #name(#l))
            });
        }
        // ((stage 16 MD) the file's PascalCase functions with defaults that aren't composables — Kotlin's factory
        // functions, `fun Greeter(name: String = "Bo"): Greeter` —: their builders reached through their types too,
        // a function named as an interface through the trait's object, `dyn Greeter(d)`)
        let mut fns: Vec<(&String, &super::resolve::FileFn)> = self
            .file
            .functions
            .iter()
            .flat_map(|(k, fs)| fs.iter().map(move |f| (k, f)))
            .filter(|(_, f)| f.receiver.is_none() && f.builder && !f.kompozable && is_pascal(&f.rust))
            .filter(|(_, f)| {
                !self.classes.decls.iter().any(|d| d.info.rust == f.rust && !matches!(d.info.shape, Shape::Interface))
            })
            .collect();
        fns.sort_by(|a, b| a.1.rust.cmp(&b.1.rust));
        for (_, f) in fns {
            let letters: String =
                f.params.iter().map(|p| if p.default == super::resolve::PDefault::None { 'r' } else { 'd' }).collect();
            let name = proc_macro2::Ident::new(&f.rust, span);
            let open = match self.interface_named(&f.rust) {
                Some(0) => quote_spanned!(span=> dyn),
                Some(n) => {
                    let holes = (0..n).map(|_| quote_spanned!(span=> _));
                    out.push(if letters.is_empty() {
                        quote_spanned!(span=> dyn #name<#(#holes),*>())
                    } else {
                        let l = proc_macro2::Ident::new(&letters, span);
                        quote_spanned!(span=> dyn #name<#(#holes),*>(#l))
                    });
                    continue;
                }
                None => quote!(),
            };
            out.push(if letters.is_empty() {
                quote_spanned!(span=> #open #name())
            } else {
                let l = proc_macro2::Ident::new(&letters, span);
                quote_spanned!(span=> #open #name(#l))
            });
        }
        if out.is_empty() { None } else { Some(quote_spanned!(span=> types(#(#out),*))) }
    }

    /// The user's interface (a trait, not a sealed one's enum) a function of Rust name `rust` is named as — Kotlin's
    /// factory function of it, `fun Greeter(…): Greeter` —, and how many type parameters it has.
    pub(crate) fn interface_named(&self, rust: &str) -> Option<usize> {
        use super::hierarchy::Inherit;
        let c = self.classes.classes.get(rust)?;
        (c.shape == Shape::Interface && c.inherit != Inherit::Sealed).then_some(c.type_params.len())
    }

    /// `types(…),` opening a `named_args!`, `kompozable_block!` (none without the user's classes).
    pub(crate) fn types_arg(&self, span: Span) -> TokenStream {
        match self.types_list(span) {
            Some(t) => quote_spanned!(span=> #t,),
            None => quote!(),
        }
    }

    /// `#[kompozable]` (`inline`), telling it of the user's classes ([`Gen::types_list`]).
    pub(crate) fn kompozable_attr(&self, inline: bool, span: Span) -> TokenStream {
        let rt = respan(self.rt().clone(), span);
        let mut options = Vec::new();
        if inline {
            options.push(quote_spanned!(span=> inline));
        }
        options.extend(self.types_list(span));
        if options.is_empty() {
            quote_spanned!(span=> #[#rt::kompozable])
        } else {
            quote_spanned!(span=> #[#rt::kompozable(#(#options),*)])
        }
    }

    /// `t` with the type aliases it is (at its top) expanded: what a function type's alias (`Format`) is.
    pub(crate) fn unaliased(&self, t: &Type) -> Type {
        let mut out = t.clone();
        // (bounded: an alias naming itself through others is an error rustc reports on the `type` items)
        for _ in 0..32 {
            match self.expand_alias(&out) {
                Some(e) => out = e,
                None => break,
            }
        }
        out
    }

    /// Whether a value of `ty` is `Copy`: Kotlin's numbers and the API's small values ([`Ty::is_copy`]), and the
    /// user's enum classes and objects (derived `Copy`).
    pub(crate) fn copied(&self, ty: &Ty) -> bool {
        ty.is_copy()
            || matches!(ty, Ty::Named(n, a) if a.is_empty()
                && self.user_class_rust(n).is_some_and(|c| matches!(c.shape, Shape::Enum | Shape::Object | Shape::Companion)))
    }

    /// (stage 14 FINAL-T) A property of a function type given a lambda, `override val content: @Composable () -> Unit
    /// = { entry.Content() }`: the lambda as that type's (its parameters typed, composable as the type says), the
    /// shared closure the field holds.
    pub(crate) fn lambda_property_value(&mut self, p: &Property, init: &Expr) -> Option<TokenStream> {
        let ExprKind::Lambda(l) = &init.kind else { return None };
        let t = self.unaliased(p.ty.as_ref()?);
        let f = t.as_function().filter(|_| !t.nullable)?;
        let span = self.span(init.loc);
        // (a composable one of no parameters, a `Scene`'s `content`: its body a composable block's, as an object
        // expression's is)
        if f.params.is_empty() && f.receiver.is_none() && t.annotations.iter().any(|a| a.is_kompozable()) {
            let Binding::Name(n) = &p.binding else { return None };
            let g = Function {
                annotations: t.annotations.clone(),
                modifiers: Modifiers::default(),
                type_params: Vec::new(),
                receiver: None,
                name: n.clone(),
                params: Vec::new(),
                result: None,
                constraints: Vec::new(),
                body: Some(FunctionBody::Block(l.body.clone())),
                loc: l.loc,
            };
            let c = self.object_fn_closure_with(&g, &[], None, &[], None);
            return Some(quote_spanned!(span=> ::std::rc::Rc::new(#c)));
        }
        let mut info = self.lambda_info(f, true);
        info.typed = true;
        let c = self.lambda(l, Some(&info), None);
        Some(quote_spanned!(span=> ::std::rc::Rc::new(#c)))
    }

    /// (stage 14 FINAL-T) How a data class's property of type `ty` takes part in its `equals`/`hashCode` as Kotlin's
    /// generated ones do: compared and hashed as it is, by its bits (a `Float`/`Double`, nullable too: Kotlin's
    /// `Float.compare`), or compared only (a type without a structural hash of Rust's: no `Hash` of the class).
    /// `tparams`: the class's type parameters (hashed as they are, bounded `Hash`); `seen`: the data classes asked
    /// about already (a recursive one hashes).
    pub(crate) fn data_field_kind(&self, ty: &Ty, tparams: &[String], seen: &mut Vec<String>) -> FieldKind {
        let plain_if = |b: bool| if b { FieldKind::Plain } else { FieldKind::Compared };
        if super::hierarchy::is_any(&ty.non_null()) {
            return FieldKind::Any;
        }
        match ty {
            Ty::Int | Ty::Long | Ty::Bool | Ty::Char | Ty::String | Ty::OtherInt | Ty::Unit => FieldKind::Plain,
            Ty::Float | Ty::Double => FieldKind::Bits,
            Ty::Nullable(t) if matches!(**t, Ty::Float | Ty::Double) => FieldKind::Bits,
            Ty::Nullable(t) | Ty::List(t) => plain_if(self.data_field_kind(t, tparams, seen) == FieldKind::Plain),
            Ty::Pair(a, b) => plain_if(
                self.data_field_kind(a, tparams, seen) == FieldKind::Plain
                    && self.data_field_kind(b, tparams, seen) == FieldKind::Plain,
            ),
            Ty::Named(n, a) if a.is_empty() && tparams.contains(n) => FieldKind::Plain,
            Ty::Named(n, a) => {
                let Some(c) = self.user_class_rust(n) else { return FieldKind::Compared };
                if !a.iter().all(|t| self.data_field_kind(t, tparams, seen) == FieldKind::Plain) {
                    return FieldKind::Compared;
                }
                match c.shape {
                    Shape::Enum => FieldKind::Plain,
                    Shape::Plain => plain_if(c.inherit == super::hierarchy::Inherit::Final),
                    Shape::Data if c.inherit == super::hierarchy::Inherit::Final => {
                        if seen.contains(n) {
                            return FieldKind::Plain;
                        }
                        seen.push(n.clone());
                        let Some(d) = self.decl_of(n) else { return FieldKind::Compared };
                        let ClassAst::Class(k) = &d.ast else { return FieldKind::Compared };
                        let own = d.info.type_params.clone();
                        plain_if(
                            k.primary_constructor.iter().flat_map(|p| &p.params).filter(|p| p.property.is_some()).all(
                                |p| {
                                    p.param.ty.as_ref().is_some_and(|t| {
                                        self.data_field_kind(&self.ty_of(t), &own, seen) != FieldKind::Compared
                                    })
                                },
                            ),
                        )
                    }
                    _ => FieldKind::Compared,
                }
            }
            _ => FieldKind::Compared,
        }
    }

    // ---- Collecting --------------------------------------------------------------------------------------------

    /// The user's types (the text's own `own`, the module table's `module`): their names first (the overlay's types:
    /// what the members' types name), then their members as the overlay's items.
    pub(crate) fn collect_classes(&mut self, own: &[&Decl], module: &[&Decl]) {
        let mut decls = Vec::new();
        find_classes(own, true, &mut decls);
        self.find_locals(own, &mut decls);
        let own_names: Vec<String> = decls.iter().map(|d| d.info.rust.clone()).collect();
        let mut theirs = Vec::new();
        find_classes(module, false, &mut theirs);
        decls.extend(theirs.into_iter().filter(|d| !own_names.contains(&d.info.rust)));
        // ((stage 16 K6) a members trait named as another type — `sealed interface Filter { object Open : Filter }`'s
        // `FilterOpen` — takes another name: the type keeps Kotlin's)
        let taken: std::collections::HashSet<String> = decls.iter().map(|d| d.info.rust.clone()).collect();
        for d in &mut decls {
            let mut n = 1;
            while taken.contains(&d.info.open) {
                d.info.open =
                    format!("{}OpenMembers{}", d.info.rust, if n == 1 { String::new() } else { n.to_string() });
                n += 1;
            }
        }
        for d in own.iter().chain(module) {
            if let Decl::TypeAlias(a) = d {
                self.classes.aliases.entry(a.name.name.clone()).or_insert_with(|| (**a).clone());
            }
        }
        let mut types = Vec::new();
        for d in &decls {
            self.classes.classes.insert(d.info.rust.clone(), d.info.clone());
            // (a local class's names are its function's: `enter_locals`)
            if self.classes.local_fn.contains_key(&d.info.rust) {
                continue;
            }
            self.classes.names.entry(d.info.kotlin.clone()).or_insert(d.info.rust.clone());
            if d.outer.is_some() {
                types.push((overlay::intern(&d.info.kotlin), overlay::intern(&d.info.rust)));
            }
        }
        // (a nested one's own name, where no other type has it: the top-level ones' first)
        for d in decls.iter().filter(|d| d.outer.is_some() && !self.classes.local_fn.contains_key(&d.info.rust)) {
            let short = d.info.kotlin.rsplit('.').next().unwrap_or(&d.info.kotlin).to_string();
            self.classes.names.entry(short).or_insert(d.info.rust.clone());
        }
        self.classes.decls = decls.clone();
        let mut base = overlay::current().map(|o| (*o).clone()).unwrap_or_default();
        base.types.extend(types);
        base.locals.extend(self.classes.local_fn.keys().map(|r| overlay::intern(r)));
        // (the traits whose values are shared objects: interfaces', open and abstract classes')
        base.interfaces.extend(decls.iter().filter(|d| d.info.is_dyn()).map(|d| overlay::intern(&d.info.value_rust())));
        // (what a type's members are: its supertypes' too)
        for d in &decls {
            let own = overlay::intern(&d.info.rust);
            if let Some(t) = d.info.members_trait()
                && t != d.info.rust
            {
                base.supertypes.push((own, overlay::intern(&t)));
            }
            for s in self.supers_of(d) {
                let t = match &s.kind {
                    super::hierarchy::SuperKind::Interface(r) => r.clone(),
                    super::hierarchy::SuperKind::Class(r) => {
                        self.user_class_rust(r).and_then(|c| c.members_trait()).unwrap_or_else(|| r.clone())
                    }
                    super::hierarchy::SuperKind::Base(b) => b.rust.to_string(),
                    super::hierarchy::SuperKind::Api(t) => t.clone(),
                };
                base.supertypes.push((own, overlay::intern(&t)));
                if let Some(mt) = d.info.members_trait()
                    && mt != d.info.rust
                {
                    base.supertypes.push((overlay::intern(&mt), overlay::intern(&t)));
                }
            }
            if !d.info.type_params.is_empty() || d.info.inner.is_some() {
                let mut ps: Vec<&'static str> = Vec::new();
                if let Some(o) = &d.info.inner
                    && let Some(oc) = self.user_class_rust(o)
                {
                    ps.extend(oc.type_params.iter().map(|t| overlay::intern(t)));
                }
                ps.extend(d.info.type_params.iter().map(|t| overlay::intern(t)));
                if !ps.is_empty() {
                    let ps = overlay::intern_strs(ps);
                    base.generics.push((own, ps));
                    if let Some(mt) = d.info.members_trait()
                        && mt != d.info.rust
                    {
                        base.generics.push((overlay::intern(&mt), ps));
                    }
                }
            }
        }
        self.overlay = Some(overlay::install(base.clone()));
        self.classes.decls = decls.clone();
        let mut items = Vec::new();
        for d in &decls {
            items.extend(self.quiet(|g| g.class_items(d)));
        }
        // ((stage 14 WPB) again with them known: a member's type told by another member's — `fun both() = put(2) +
        // put("b")`)
        let mut first = base.clone();
        first.items.splice(0..0, items);
        self.overlay = None;
        self.overlay = Some(overlay::install(first));
        self.classes.decls = decls.clone();
        let mut items = Vec::new();
        for d in &decls {
            items.extend(self.quiet(|g| g.class_items(d)));
        }
        // (again, the first pass's items seen: a member's type told by another class's constructor or member,
        // `val items = MutableStateFlow(listOf(Todo(1, "Yaz")))`)
        let mut first = base.clone();
        first.items.splice(0..0, items);
        self.overlay = None;
        self.overlay = Some(overlay::install(first));
        let mut items = Vec::new();
        for d in &decls {
            items.extend(self.quiet(|g| g.class_items(d)));
        }
        base.items.splice(0..0, items);
        self.overlay = None;
        self.overlay = Some(overlay::install(base));
        self.classes.decls = decls;
    }

    /// (stage 14 WPD) The local classes of the text's functions (declared in their bodies' statements; stage 16: in
    /// any block of them — a loop's, a lambda's, a local function's —, and of a class's members, init blocks,
    /// constructors and accessors, a local class's too): hoisted beside their function, private, their Rust names the
    /// function's (`StateFlowSampleExampleState`; several functions may have one of a name), their Kotlin names seen
    /// in the block declaring them (`Gen::enter_block_locals`). They capture nothing of
    /// it (what Kotlin's would capture is rustc's unknown name). An object expression with members of its own
    /// (`remember { object : ViewModel() { fun refresh() … } }`, its members seen through its value's type, Kotlin's
    /// anonymous one) is one too, when it uses none of the function's locals (else it stays an object expression,
    /// its value its supertype's).
    fn find_locals(&mut self, own: &[&Decl], out: &mut Vec<ClassDecl>) {
        // ((stage 16 K6) the type parameters each place that may declare local classes sees, by its key)
        for d in own {
            generic_scopes(d, &[], &mut self.classes.generic_scopes);
        }
        // (what declares local classes: its name (theirs' prefix), its place (their key), the local declarations)
        let mut hosts: Vec<(String, usize, Vec<Decl>)> = Vec::new();
        for d in own {
            local_hosts(d, &mut hosts);
        }
        let mut next = 0;
        while next < hosts.len() {
            let (host, key, locals) = hosts[next].clone();
            next += 1;
            for local in locals {
                let mut local = local.clone();
                let (modifiers, loc) = match &mut local {
                    Decl::Class(c) if matches!(c.kind, ClassKind::Interface | ClassKind::FunInterface) => {
                        self.error(c.name.loc, "an interface can't be local (Kotlin's rule)");
                        self.classes.refused_locals.push(c.loc);
                        continue;
                    }
                    Decl::Class(c) if c.kind == ClassKind::Enum => {
                        self.error(c.name.loc, "an enum class can't be local (Kotlin's rule)");
                        self.classes.refused_locals.push(c.loc);
                        continue;
                    }
                    Decl::Class(c) if c.kind == ClassKind::Class => (&mut c.modifiers, c.loc),
                    Decl::Object(o) if o.name.is_some() => {
                        self.error(
                            o.loc,
                            "an object declaration can't be local (Kotlin's rule): an object expression can",
                        );
                        self.classes.refused_locals.push(o.loc);
                        continue;
                    }
                    _ => continue,
                };
                if let Some(m) = modifiers.list.iter().find(|m| {
                    matches!(
                        m.kind,
                        ModifierKind::Public | ModifierKind::Private | ModifierKind::Internal | ModifierKind::Protected
                    )
                }) {
                    self.error(m.loc, "a local class has no visibility (Kotlin's rule)");
                }
                modifiers.list.push(Modifier { kind: ModifierKind::Private, loc });
                self.hoist_local(&local, &host, key, out);
                // (its own members' local classes)
                local_hosts(&local, &mut hosts);
            }
        }
        // (stage 16 K3) Object expressions with members of their own, anywhere in the file's declarations (a
        // function's, a member's, an accessor's, an initializer's, a local class's or such object's own members'):
        // hosts in order, the classes found (local ones too) read as they are added.
        let mut hosts: Vec<ObjectHost> = Vec::new();
        for d in own {
            match d {
                Decl::Function(f) => hosts.push(ObjectHost::function(f)),
                Decl::Property(p) => hosts.extend(ObjectHost::property(p)),
                _ => {}
            }
        }
        let mut next_class = 0;
        let mut next_host = 0;
        loop {
            while next_class < out.len() {
                if out[next_class].own {
                    hosts.extend(ObjectHost::members(&out[next_class]));
                }
                next_class += 1;
            }
            if next_host >= hosts.len() {
                break;
            }
            let host = hosts[next_host].clone();
            next_host += 1;
            for (supers, body, loc) in host.objects() {
                // ((stage 18) a member extension it overrides — `override val SharedContentState.isEnabled` of a
                // SharedContentConfig —: a class's member, so the object one, as for a user's interface)
                let extension = body.members.iter().any(|m| match m {
                    Member::Decl(Decl::Function(g)) => g.receiver.is_some(),
                    Member::Decl(Decl::Property(p)) => p.receiver.is_some(),
                    _ => false,
                });
                if !has_own_members(&body) && !extension {
                    continue;
                }
                // ((stage 16) of a sealed type: no local class — Kotlin's error, the object expression's)
                let sealed = supers.iter().any(|s| {
                    s.ty.simple_name().is_some_and(|n| {
                        out.iter().any(|d| {
                            (d.info.kotlin == n || d.info.kotlin.rsplit('.').next() == Some(n.as_str()))
                                && d.info.inherit == super::hierarchy::Inherit::Sealed
                        })
                    })
                });
                if sealed {
                    continue;
                }
                // A class when it has to be one: a generic function of the user's interface (Rust's closures can't
                // be generic; an API interface's is erased, `object_expr`), a member extension (a class's member), an
                // inner class, its own members used from outside (`val x = object { fun f() … }; x.f()`: its value's
                // type shows them) — or when it uses none of the locals around it (its members seen through its
                // value's type, Kotlin's anonymous one). What it uses of them it is given where it is made
                // (`captures`).
                let users = supers.iter().any(|s| {
                    s.ty.simple_name().is_some_and(|n| {
                        out.iter().any(|d| d.info.kotlin == n || d.info.kotlin.rsplit('.').next() == Some(n.as_str()))
                    })
                });
                let needs_class = body.members.iter().any(|m| match m {
                    Member::Decl(Decl::Function(g)) => users && (!g.type_params.is_empty() || g.receiver.is_some()),
                    Member::Decl(Decl::Property(p)) => users && p.receiver.is_some(),
                    Member::Decl(Decl::Class(c)) => c.is_inner(),
                    _ => false,
                }) || extension
                    || host.uses_members_of(&body, loc);
                // (one of an API base of the second kind, `object : NavType<T>(…)`: the base's struct made of its
                // callbacks, `callbacks` — its state locals made before it, as before)
                let callbacks = matches!(supers.as_slice(), [sup] if sup.ty.simple_name().and_then(|n| self.super_kind(&n)).is_some_and(|k| matches!(k, super::hierarchy::SuperKind::Base(b) if !b.value.is_empty())));
                if !needs_class && (callbacks || uses_names(&body, &host.locals)) {
                    continue;
                }
                let class = Class {
                    annotations: Vec::new(),
                    modifiers: Modifiers { list: vec![Modifier { kind: ModifierKind::Private, loc }] },
                    kind: ClassKind::Class,
                    name: Ident { name: "Object".into(), backticked: false, loc },
                    type_params: Vec::new(),
                    primary_constructor: None,
                    supers,
                    constraints: Vec::new(),
                    enum_entries: Vec::new(),
                    body,
                    loc,
                };
                let start = self.hoist_local(&Decl::Class(Box::new(class)), &host.name, host.key, out);
                // (no name of Kotlin's: its value's type only)
                let rust = out[start].info.rust.clone();
                out[start].info.kotlin = "<object>".into();
                if let Some(names) = self.classes.locals.get_mut(&host.key) {
                    names.retain(|(_, r)| *r != rust);
                }
                self.classes.local_objects.insert(loc.start.offset, rust);
            }
        }
    }

    /// A function's local class (or object expression made one) beside it: its declarations found, their Rust names
    /// the function's (`host`, at `key`), their Kotlin names its; where they start in `out`.
    fn hoist_local(&mut self, local: &Decl, host: &str, key: usize, out: &mut Vec<ClassDecl>) -> usize {
        let start = out.len();
        find_in(local, None, true, out);
        // (its Rust name the function's; one more of that name a number)
        let mut prefix = super::names::pascal(host);
        let root = out[start].info.rust.clone();
        let taken = |p: &str, out: &[ClassDecl]| out.iter().any(|o| o.info.rust == format!("{p}{root}"));
        if taken(&prefix, &out[..start]) {
            let mut n = 2;
            while taken(&format!("{prefix}{n}"), &out[..start]) {
                n += 1;
            }
            prefix = format!("{prefix}{n}");
        }
        let rename = |r: &mut String| *r = format!("{prefix}{r}");
        // ((stage 16 K6) the type parameters around it, its own (an inner class of it gets them through it))
        if let Some((params, constraints)) = self.classes.generic_scopes.get(&key).cloned()
            && let ClassAst::Class(c) = &mut out[start].ast
        {
            let lifted: Vec<TypeParam> =
                params.into_iter().filter(|p| !c.type_params.iter().any(|q| q.name.name == p.name.name)).collect();
            if !lifted.is_empty() {
                let names: Vec<String> = lifted.iter().map(|p| p.name.name.clone()).collect();
                c.constraints.extend(constraints.into_iter().filter(|k| names.contains(&k.name.name)));
                c.type_params.splice(0..0, lifted);
                out[start].info.type_params.splice(0..0, names.iter().cloned());
                out[start].info.lifted = names;
            }
        }
        for c in &mut out[start..] {
            rename(&mut c.info.rust);
            // ((stage 16 K3) what a local class holds is as private as it: its function's)
            let modifiers = match &mut c.ast {
                ClassAst::Class(k) => &mut k.modifiers,
                ClassAst::Object(o) => &mut o.modifiers,
            };
            if modifiers.visibility() == Visibility::Public && !modifiers.has(ModifierKind::Public) {
                modifiers.list.push(Modifier { kind: ModifierKind::Private, loc: local.loc() });
            }
            for r in [c.info.companion.as_mut(), c.info.inner.as_mut(), c.outer.as_mut()].into_iter().flatten() {
                rename(r);
            }
            let names = self.classes.locals.entry(key).or_default();
            names.push((overlay::intern(&c.info.kotlin), overlay::intern(&c.info.rust)));
            self.classes.local_fn.insert(c.info.rust.clone(), key);
        }
        start
    }

    /// (stage 17 K7) Whether a body property of a final class or an object is declared without a value its
    /// initializers give it (`val x: Int` then `init { x = 2 }`, Kotlin's definite assignment): typed, no accessors,
    /// not `lateinit`, `abstract`, delegated or an extension.
    pub(crate) fn deferred_property(p: &Property) -> bool {
        matches!(p.init, PropertyInit::None)
            && p.ty.is_some()
            && p.getter.is_none()
            && p.setter.is_none()
            && p.receiver.is_none()
            && matches!(p.binding, Binding::Name(_))
            && !p.modifiers.has(ModifierKind::Lateinit)
            && !p.modifiers.has(ModifierKind::Abstract)
            && !p.modifiers.has(ModifierKind::Expect)
    }

    /// The local class an object expression at `loc` was made (its Rust name).
    pub(crate) fn local_object(&self, loc: Loc) -> Option<String> {
        self.classes.local_objects.get(&loc.start.offset).cloned()
    }

    /// The overlay's items of a declaration: what a use of it finds.
    fn class_items(&mut self, d: &ClassDecl) -> Vec<index::Item> {
        let _locals = self.enter_locals_of(&d.info.rust);
        let mut out = Vec::new();
        let c = &d.info;
        // (an open, abstract or sealed class's members are its trait's: its subclasses' through it)
        let mowner = c.members_trait().unwrap_or_else(|| c.rust.clone());
        let cx = MemberCx {
            owner: mowner.clone(),
            shape: c.shape,
            companion: c.companion.clone(),
            outers: self.outers_of(c),
        };
        let members = match &d.ast {
            ClassAst::Class(k) => &k.body.members,
            ClassAst::Object(o) => &o.body.members,
        };
        let generic = |name: &str| -> String {
            let mut ps: Vec<String> = Vec::new();
            if let Some(o) = &c.inner
                && let Some(oc) = self.user_class_rust(o)
            {
                ps.extend(oc.type_params.iter().cloned());
            }
            ps.extend(c.type_params.iter().cloned());
            if ps.is_empty() { name.to_string() } else { format!("{name}<{}>", ps.join(", ")) }
        };
        let self_ty = generic(&c.rust);
        // (the type itself: a value the user's code names)
        let mut ty = item(&c.rust, &c.rust, Kind::Value, &c.rust);
        ty.ret = overlay::intern(&c.rust);
        ty.flags = 0;
        out.push(ty);
        if let ClassAst::Class(k) = &d.ast {
            match c.shape {
                Shape::Data | Shape::Plain => {
                    let params: Vec<Param> = k
                        .primary_constructor
                        .as_ref()
                        .map(|p| p.params.iter().map(|cp| cp.param.clone()).collect())
                        .unwrap_or_default();
                    // ((stage 14 WPB) an exception class's `message` and `cause`)
                    out.extend(self.exception_items(k, &c.rust));
                    // ((WPA-rest) an open exception class's members' trait has them too)
                    if let Some(t) = c.members_trait() {
                        out.extend(self.exception_items(k, &t));
                    }
                    let makes = matches!(c.inherit, super::hierarchy::Inherit::Final | super::hierarchy::Inherit::Open);
                    if let Some(outer) = c.inner.clone().filter(|_| makes) {
                        // (an inner class's constructor: a method of its outer class, `outer.Inner(…)`)
                        let mut ctor = item(&k.name.name, &k.name.name, Kind::Method, &outer);
                        let enum_outer = self.user_class_rust(&outer).is_some_and(|o| o.shape == Shape::Enum);
                        ctor.receiver = if enum_outer { Receiver::Value } else { Receiver::Ref };
                        ctor.params = self.item_params(&params, None);
                        ctor.ret = overlay::intern(&self_ty);
                        ctor.flags |= flags::NAMED;
                        out.push(ctor);
                    } else if makes
                        // ((stage 16) one made by its secondary constructors only: theirs, below)
                        && !(k.primary_constructor.is_none()
                            && members.iter().any(|m| matches!(m, Member::Constructor(_))))
                    {
                        let mut ctor = item(&k.name.name, &c.rust, Kind::Function, "");
                        ctor.params = self.item_params(&params, None);
                        ctor.ret = overlay::intern(&self_ty);
                        // ((stage 18) of a base of the second kind: the base's struct it makes)
                        if let Some(v) = self.callbacks_class_value(&c.rust) {
                            let text = self.rust_of_ty(&v, proc_macro2::Span::call_site()).to_string().replace(' ', "");
                            ctor.ret = overlay::intern(&text);
                        }
                        ctor.flags |= flags::NAMED;
                        if !c.type_params.is_empty() {
                            ctor.flags |= flags::TURBOFISH;
                        }
                        out.push(ctor);
                        if c.kotlin != k.name.name {
                            let mut q = ctor;
                            q.kotlin = overlay::intern(&c.kotlin);
                            out.push(q);
                        }
                    }
                    for (n, m) in members.iter().enumerate().filter_map(|(n, m)| match m {
                        Member::Constructor(s) => Some((n, s)),
                        _ => None,
                    }) {
                        let mut s = item(&k.name.name, &format!("__kz_ctor{n}"), Kind::Function, &c.rust);
                        s.params = self.item_params(&m.params, None);
                        s.ret = overlay::intern(&c.rust);
                        out.push(s);
                    }
                    if let Some(p) = &k.primary_constructor {
                        for cp in p.params.iter().filter(|cp| cp.property.is_some()) {
                            let ty = cp.param.ty.as_ref().map(|t| self.value_type_text(t)).unwrap_or_default();
                            out.push(self.property_item(
                                &cp.param.name.name,
                                &mowner,
                                &ty,
                                cp.property == Some(Mutability::Var),
                            ));
                        }
                    }
                    if c.shape == Shape::Data {
                        let props: Vec<&ConstructorParam> = k
                            .primary_constructor
                            .iter()
                            .flat_map(|p| &p.params)
                            .filter(|cp| cp.property.is_some())
                            .collect();
                        let mut copy = item("copy", "copy", Kind::Method, &c.rust);
                        copy.receiver = Receiver::Ref;
                        let mut ps: Vec<Param> = props.iter().map(|cp| cp.param.clone()).collect();
                        for p in &mut ps {
                            p.default = Some(Expr { kind: ExprKind::Null, loc: p.loc });
                        }
                        copy.params = self.item_params(&ps, None);
                        copy.ret = overlay::intern(&c.rust);
                        copy.flags |= flags::NAMED;
                        out.push(copy);
                        for (k, cp) in props.iter().enumerate() {
                            let name = format!("component{}", k + 1);
                            let mut it = item(&name, &name, Kind::Method, &c.rust);
                            it.receiver = Receiver::Ref;
                            it.ret = overlay::intern(
                                &cp.param.ty.as_ref().map(|t| self.value_type_text(t)).unwrap_or_default(),
                            );
                            out.push(it);
                        }
                    }
                }
                Shape::Enum => {
                    for e in &k.enum_entries {
                        let mut it = item(&e.name.name, &e.name.name, Kind::Variant, &c.rust);
                        it.ret = overlay::intern(&c.rust);
                        out.push(it);
                    }
                    for (name, ret) in [("name", "String"), ("ordinal", "i32")] {
                        let mut it = item(name, name, Kind::Property, &c.rust);
                        it.receiver = Receiver::Value;
                        it.ret = overlay::intern(ret);
                        out.push(it);
                    }
                    let list = format!("Vec<{}>", c.rust);
                    let mut entries = item("entries", "entries", Kind::Function, &c.rust);
                    entries.ret = overlay::intern(&list);
                    out.push(entries);
                    let mut values = item("values", "values", Kind::Function, &c.rust);
                    values.ret = overlay::intern(&list);
                    out.push(values);
                    // (an entry's own functions: methods only its body calls, under their hidden names; its own
                    // properties and the overridden ones' values: `enum_state`)
                    let k = &enum_state::renamed_entries(k);
                    for e in &k.enum_entries {
                        for m in e.body.iter().flat_map(|b| &b.members) {
                            let Member::Decl(Decl::Function(f)) = m else { continue };
                            if super::hierarchy::is_override(&f.modifiers) || f.receiver.is_some() {
                                continue;
                            }
                            let mut it = item(&f.name.name, &f.name.name, Kind::Method, &c.rust);
                            it.receiver = Receiver::Value;
                            it.params = self.item_params(&f.params, None);
                            it.ret = overlay::intern(&self.member_ret_text(f, &cx));
                            out.push(it);
                        }
                    }
                    out.extend(self.enum_hidden_items(k, &c.rust, &cx));
                    let mut value_of = item("valueOf", "value_of", Kind::Function, &c.rust);
                    value_of.params = overlay::intern_params(vec![index::Param {
                        rust: "value",
                        kotlin: "value",
                        ty: "impl Into<String>",
                        default: index::Default::None,
                        vararg: false,
                        lambda: None,
                    }]);
                    value_of.ret = overlay::intern(&c.rust);
                    out.push(value_of);
                    if let Some(p) = &k.primary_constructor {
                        for cp in p.params.iter().filter(|cp| cp.property.is_some()) {
                            let ty = cp.param.ty.as_ref().map(|t| self.value_type_text(t)).unwrap_or_default();
                            let var = cp.property == Some(Mutability::Var);
                            let mut it = self.property_item(&cp.param.name.name, &c.rust, &ty, var);
                            it.receiver = Receiver::Value;
                            out.push(it);
                        }
                    }
                }
                _ => {}
            }
        }
        // (the members: functions, properties)
        for m in members {
            let Member::Decl(decl) = m else { continue };
            match decl {
                Decl::Function(f) if f.receiver.is_none() => {
                    let rust = self.member_fn_rust(&c.rust, f);
                    // ((stage 17 K11) an open class's (an interface's) override named apart from what it overrides —
                    // beside a property of its name, `tag_0` of `RootOpen::tag` —: no method of its trait, the
                    // overridden one is what its values are called by)
                    if super::hierarchy::is_override(&f.modifiers)
                        && c.members_trait().is_some()
                        && self.overrides_renamed(&self.class_supers(&c.rust), f, &rust)
                    {
                        continue;
                    }
                    let mut it = item(&f.name.name, &rust, Kind::Method, &mowner);
                    it.receiver = if c.shape == Shape::Enum { Receiver::Value } else { Receiver::Ref };
                    // (a trait's method takes its values as they are: no `impl Into<…>`, which a trait object can't)
                    let in_trait = (mowner != c.rust || c.shape == Shape::Interface).then_some(&cx);
                    it.params = self.item_params(&f.params, in_trait);
                    it.ret = overlay::intern(&self.member_ret_text(f, &cx));
                    if f.params.iter().any(|p| p.default.is_some()) {
                        it.flags |= flags::NAMED;
                    }
                    if f.is_suspend() {
                        it.flags |= flags::SUSPEND;
                    }
                    out.push(it);
                }
                // ((stage 16) a member extension, `fun Point.scaled()`: a method of the class whose first parameter is
                // the value it extends, lent — what a call on that value in the class's scope finds, `p.scaled()`)
                Decl::Function(f) if f.type_params.is_empty() && !f.is_kompozable() => {
                    let Some(r) = &f.receiver else { continue };
                    let rust = self.member_fn_rust(&c.rust, f);
                    let mut it = item(&f.name.name, &rust, Kind::Method, &mowner);
                    it.receiver = if c.shape == Shape::Enum { Receiver::Value } else { Receiver::Ref };
                    let in_trait = (mowner != c.rust || c.shape == Shape::Interface).then_some(&cx);
                    let rt = self.quiet(|g| g.rust_type(r, TypePos::Value)).to_string();
                    let mut params = vec![index::Param {
                        rust: "__kz_ext",
                        kotlin: "this",
                        ty: overlay::intern(&format!("& {rt}")),
                        default: index::Default::None,
                        vararg: false,
                        lambda: None,
                    }];
                    params.extend(self.item_params(&f.params, in_trait).iter().cloned());
                    it.params = overlay::intern_params(params);
                    it.ret = overlay::intern(&self.member_ret_text(f, &cx));
                    if f.params.iter().any(|p| p.default.is_some()) {
                        it.flags |= flags::NAMED;
                    }
                    if f.is_suspend() {
                        it.flags |= flags::SUSPEND;
                    }
                    out.push(it);
                }
                Decl::Property(p) if p.receiver.is_none() => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let ty = self.member_property_ty(p, &cx);
                    let text = self.rust_of_ty(&ty, Span::call_site()).to_string();
                    let text = match &p.ty {
                        Some(t) => self.value_type_text(t),
                        None => text,
                    };
                    // ((stage 17 K7) one declared without a value: set by the initializers (`x = …`), a `val` too;
                    // (K8) a data class's as well — one with a base class keeps it in a cell its initializers set)
                    let deferred = Self::deferred_property(p)
                        && matches!(c.shape, Shape::Plain | Shape::Data | Shape::Object | Shape::Companion);
                    if deferred {
                        self.classes.deferred.insert((mowner.clone(), n.name.clone()));
                        if !p.is_var() {
                            self.classes.deferred_vals.insert((mowner.clone(), n.name.clone()));
                        }
                    }
                    let mut it = self.property_item(&n.name, &mowner, &text, p.is_var() || deferred);
                    if c.shape == Shape::Enum {
                        it.receiver = Receiver::Value;
                    }
                    out.push(it);
                }
                _ => {}
            }
        }
        out
    }

    fn property_item(&mut self, kotlin: &str, owner: &str, ty: &str, var: bool) -> index::Item {
        let mut it = item(kotlin, &snake(kotlin), Kind::Property, owner);
        it.receiver = Receiver::Ref;
        it.ret = overlay::intern(ty);
        if var {
            it.flags |= flags::SETTER;
        }
        it
    }

    /// A type as the index's text for a value of it (Rust's, as `quote` prints it).
    pub(crate) fn value_type_text(&mut self, t: &Type) -> String {
        self.quiet(|g| g.rust_type(t, TypePos::Value)).to_string()
    }

    /// Parameters as the index's.
    fn item_params(&mut self, params: &[Param], in_trait: Option<&MemberCx>) -> &'static [index::Param] {
        let mut out = Vec::new();
        for p in params {
            let Some(t) = &p.ty else { continue };
            let pos = match (in_trait, p.default.is_some()) {
                (Some(_), _) => TypePos::Value,
                (None, true) => TypePos::DefaultedParam,
                (None, false) => TypePos::Param,
            };
            let ty = self.quiet(|g| g.rust_type(t, pos)).to_string();
            let ut = self.unaliased(t);
            let lambda = ut.as_function().filter(|_| !ut.nullable).map(|ft| {
                let l = self.quiet(|g| g.lambda_info(ft, true));
                index::Lambda {
                    kind: index::LambdaKind::Fn,
                    inputs: overlay::intern_strs(l.inputs.iter().map(|s| overlay::intern(s)).collect()),
                    output: overlay::intern(&l.output),
                    receiver: overlay::intern(l.receiver.as_deref().unwrap_or("")),
                    suspend: l.suspend,
                    boxed: false,
                }
            });
            out.push(index::Param {
                rust: overlay::intern(&snake(&p.name.name)),
                kotlin: overlay::intern(&p.name.name),
                ty: overlay::intern(&ty),
                default: if p.default.is_some() { index::Default::Rust("_") } else { index::Default::None },
                vararg: p.is_vararg(),
                lambda,
            });
        }
        overlay::intern_params(out)
    }

    /// Opens a member's scope: its receivers (the value `self`, the companion in scope, an inner class's outer
    /// objects), as `MemberCx` says.
    pub(crate) fn enter_member(&mut self, cx: &MemberCx, label: &str, with_self: bool) {
        self.scopes = vec![HashMap::new()];
        self.receivers.clear();
        self.frames.clear();
        self.loops.clear();
        self.lambdas.clear();
        for o in cx.outers.iter().rev() {
            self.receivers.push(ImplicitReceiver {
                rust: o.var.clone(),
                ty: o.ty.clone(),
                value: o.value.clone(),
                labels: vec![o.label.clone()],
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
        }
        if let Some(c) = &cx.companion {
            self.receivers.push(ImplicitReceiver {
                rust: "__kz_companion".into(),
                ty: c.clone(),
                value: Ty::named(c),
                labels: vec!["Companion".into()],
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
        }
        if with_self {
            // (a generic class's value of its own type parameters: what its members' `T` is inside it)
            let params: Vec<Ty> = index::generics(&cx.owner).unwrap_or_default().iter().map(|p| Ty::named(p)).collect();
            let value = Ty::Named(cx.owner.clone(), params);
            // ((stage 14 M3NODE) labeled with the class's name too: `this@Node` in a member extension, whose own
            // `this` is its receiver)
            let mut labels = vec![label.to_string()];
            if let Some(c) = self.user_class_rust(&cx.owner) {
                let k = c.kotlin.rsplit('.').next().unwrap_or(&c.kotlin).to_string();
                if k != label {
                    labels.push(k);
                }
            }
            self.receivers.push(ImplicitReceiver {
                rust: "self".into(),
                ty: cx.owner.clone(),
                value: value.clone(),
                labels,
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
            self.declare("this", "self".into(), LocalKind::Param, value);
        }
        // ((stage 16 K3) a local class's captures of its function's locals: `captures`)
        self.declare_captures(&cx.owner, &cx.outers);
    }

    /// (stage 14 M3NODE) The result type of the API's method a member function overrides, where it is a boxed trait
    /// object (`Box<dyn ModifierNode>` of `IndicationNodeFactory.create`): Rust's text.
    pub(crate) fn api_boxed_result(&mut self, cx: &MemberCx, f: &Function) -> Option<String> {
        if !super::hierarchy::is_override(&f.modifiers) {
            return None;
        }
        let d = self.decl_of(&cx.owner)?;
        let ext = usize::from(f.receiver.is_some());
        for a in self.ancestors(&d) {
            let t = match &a.kind {
                super::hierarchy::SuperKind::Api(t) => t.clone(),
                super::hierarchy::SuperKind::Base(b) => b.rust.to_string(),
                _ => continue,
            };
            for tr in super::object_expr::api_chain(&t) {
                let found = index::lookup(&f.name.name)
                    .iter()
                    .find(|i| i.via == tr && i.kind == index::Kind::Method && i.params.len() == f.params.len() + ext);
                if let Some(i) = found {
                    let r = i.ret.trim();
                    return (r.starts_with("Box<dyn ") && !r.contains("Fn")).then(|| r.to_string());
                }
            }
        }
        None
    }

    /// A member function's result type as the index's text.
    pub(crate) fn member_ret_text(&mut self, f: &Function, cx: &MemberCx) -> String {
        if let Some(t) = &f.result {
            return self.quiet(|g| g.rust_type(t, TypePos::Return)).to_string();
        }
        match &f.body {
            Some(FunctionBody::Expr(e)) => {
                let ty = self.member_expr_ty(f, e, cx);
                // (an override's: the overridden member's, where its expression doesn't tell — `override fun next()
                // = value` of a `T`)
                if (ty.is_vague() || matches!(&ty, Ty::Named(n, a) if a.is_empty() && n.len() == 1))
                    && super::hierarchy::is_override(&f.modifiers)
                    && let Some(t) = self.overridden_result(&cx.owner, f)
                {
                    return t;
                }
                if ty == Ty::Unit { "()".into() } else { self.rust_of_ty(&ty, Span::call_site()).to_string() }
            }
            _ => "()".into(),
        }
    }

    /// The type of a member function's expression body, its parameters and receivers in scope.
    fn member_expr_ty(&mut self, f: &Function, e: &Expr, cx: &MemberCx) -> Ty {
        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
        self.enter_member(cx, &f.name.name, true);
        for p in &f.params {
            let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
        }
        let t = self.peek_ty(e);
        (self.scopes, self.receivers) = saved;
        t
    }

    /// A member property's type: written, or its initializer's (the class's other members and the constructor's
    /// parameters in scope).
    pub(crate) fn member_property_ty(&mut self, p: &Property, cx: &MemberCx) -> Ty {
        if let Some(t) = &p.ty {
            return self.ty_of(t);
        }
        let e = match (&p.init, &p.getter) {
            // ((stage 14 WPB) a getter's expression before an initializer: the property's value is the getter's)
            (_, Some(Accessor { body: Some(FunctionBody::Expr(e)), .. })) => e,
            (PropertyInit::Value(e), _) => e,
            (PropertyInit::Delegate(e), _) => e,
            _ => return Ty::Unknown,
        };
        let delegated = p.is_delegated() && p.getter.is_none();
        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
        self.enter_member(cx, "", true);
        if let Some(c) = self.classes.decls.iter().find(|d| d.info.rust == cx.owner).cloned()
            && let ClassAst::Class(k) = &c.ast
            && let Some(pc) = &k.primary_constructor
        {
            for cp in &pc.params {
                let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                self.declare_at(&cp.param.name, snake(&cp.param.name.name), LocalKind::Param, ty);
            }
        }
        let t = if delegated { self.delegate_ty(e) } else { self.peek_ty(e) };
        (self.scopes, self.receivers) = saved;
        t
    }

    // ---- Writing -----------------------------------------------------------------------------------------------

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

    fn write_class(&mut self, d: &ClassDecl) -> TokenStream {
        use super::hierarchy::Inherit;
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
        let serializable = quote!(#serializable #parcelable);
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

    /// ((stage 15 closing) A class implementing android.os's `Parcelable`: `Saveable` as Android keeps it in a
    /// `Bundle` — what it writes into a parcel (`writeToParcel`), read back by its companion `CREATOR`'s
    /// `createFromParcel` (a `Parcelable.Creator<P?>`'s null: not restored); a `@Parcelize` one's (kotlin-parcelize's,
    /// no `CREATOR` written) by its constructor, given its properties' values in their order.)
    fn parcelable_class(&mut self, d: &ClassDecl) -> TokenStream {
        use super::hierarchy::Inherit;
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        if !matches!(d.info.shape, Shape::Data | Shape::Plain) || d.info.inherit != Inherit::Final {
            return quote!();
        }
        let named = |t: &Type, n: &str| t.simple_name().is_some_and(|s| s == n);
        if !c.supers.iter().any(|s| named(&s.ty, "Parcelable")) {
            return quote!();
        }
        let span = self.span(c.loc);
        let rt = respan(self.rt().clone(), span);
        let kt = self.kt(span);
        let allow = class_allow(span);
        let name = ident(&d.info.rust, span);
        let restore = if parcelized(c) {
            let mut values = Vec::new();
            for p in c.primary_constructor.iter().flat_map(|p| p.params.iter()) {
                let Some(ty) = &p.param.ty else { return quote!() };
                // ((stage 16) kotlin-parcelize's error: it writes the constructor's properties)
                if p.property.is_none() {
                    self.error(
                        p.param.loc,
                        "a `@Parcelize` class's constructor parameter must be a `val` or `var` (kotlin-parcelize's rule)",
                    );
                    return quote!();
                }
                let t = self.rust_type(ty, TypePos::Value);
                values.push(quote_spanned!(span=> <#t as #rt::Saveable>::restore(&__kz_parcel.read_value())?));
            }
            quote_spanned! {span=>
                let __kz_parcel = #kt::Parcel::of_saved_value(__kz_saved)?;
                ::core::option::Option::Some(#name::__kz_new(#(#values),*))
            }
        } else {
            // (the companion `CREATOR : Parcelable.Creator<P>` (or `<P?>`) the class's own)
            let creator_of = |supers: &[SuperType]| {
                supers.iter().find_map(|s| {
                    let TypeKind::Named(segs) = &s.ty.kind else { return None };
                    (segs.last().is_some_and(|l| l.name.name == "Creator")).then(|| segs.last().cloned()).flatten()
                })
            };
            let companion = c.companion();
            let creator = companion.and_then(|o| creator_of(&o.supers));
            // ((stage 16) Java's form, a companion's `@JvmField val CREATOR = object : Parcelable.Creator<P> { … }`:
            // that object's)
            let creator_property = companion.and_then(|o| {
                o.body.members.iter().find_map(|m| match m {
                    Member::Decl(Decl::Property(p)) => match (&p.binding, &p.init) {
                        (Binding::Name(n), PropertyInit::Value(e)) if n.name == "CREATOR" => {
                            let made = match &e.kind {
                                ExprKind::Object { supers, .. } => creator_of(supers),
                                _ => None,
                            };
                            let typed = p.ty.as_ref().and_then(|t| match &t.kind {
                                TypeKind::Named(segs) if segs.last().is_some_and(|l| l.name.name == "Creator") => {
                                    segs.last().cloned()
                                }
                                _ => None,
                            });
                            Some((n.clone(), typed.or(made)))
                        }
                        _ => None,
                    },
                    _ => None,
                })
            });
            match (creator, creator_property) {
                (Some(creator), _) => {
                    let nullable = matches!(creator.args.first(), Some(TypeArg::Type { ty, .. }) if ty.nullable);
                    let flatten = if nullable { quote_spanned!(span=> .flatten()) } else { quote!() };
                    quote_spanned! {span=>
                        #kt::restore_parcelable(__kz_saved, |__kz_parcel| {
                            #kt::ParcelableCreator::create_from_parcel(&#name::Companion, __kz_parcel)
                        })#flatten
                    }
                }
                (None, Some((n, creator))) => {
                    let nullable = creator
                        .as_ref()
                        .is_some_and(|c| matches!(c.args.first(), Some(TypeArg::Type { ty, .. }) if ty.nullable));
                    let flatten = if nullable { quote_spanned!(span=> .flatten()) } else { quote!() };
                    let getter = ident(&snake(&n.name), span);
                    quote_spanned! {span=>
                        #kt::restore_parcelable(__kz_saved, |__kz_parcel| {
                            #kt::ParcelableCreator::create_from_parcel(&*#name::Companion.#getter(), __kz_parcel)
                        })#flatten
                    }
                }
                // ((stage 16) no `CREATOR`: Kotlin compiles it, Android's unparceling throws — so does its restore)
                (None, None) => {
                    let message = format!(
                        "Parcelable protocol requires a Parcelable.Creator object called CREATOR on class {}",
                        d.info.kotlin
                    );
                    quote_spanned! {span=>
                        let _ = __kz_saved;
                        #kt::panic_kt("BadParcelableException", #message)
                    }
                }
            }
        };
        quote_spanned! {span=>
            #allow
            impl #rt::Saveable for #name {
                fn save(&self) -> #rt::SavedValue {
                    #kt::save_parcelable(self)
                }
                #[allow(unused_variables, clippy::question_mark)]
                fn restore(__kz_saved: &#rt::SavedValue) -> ::core::option::Option<Self> {
                    #restore
                }
            }
        }
    }

    /// ((stage 14 WPD) A `@Serializable` plain class (final or open: Kotlin's reference, not a data class's derive)
    /// or sealed class: `Saveable` as kotlinx serializes it — a class a map of its constructor's properties by their
    /// Kotlin names (read back through its constructor: every one of them a property, each given), a sealed class
    /// its case's name under `"type"` and the case's value under `"value"` —, and its companion `serializer()`.)
    fn serializable_class(&mut self, d: &ClassDecl) -> TokenStream {
        use super::hierarchy::Inherit;
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let c = (**c).clone();
        if !c.annotations.iter().any(|a| a.name.last().name == "Serializable") {
            return quote!();
        }
        let span = self.span(c.loc);
        let rt = respan(self.rt().clone(), span);
        let allow = class_allow(span);
        let name = ident(&d.info.rust, span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let (save, restore, descriptor) = match (d.info.shape, d.info.inherit) {
            (Shape::Plain, Inherit::Final | Inherit::Open) if c.type_params.is_empty() => {
                let params: Vec<ConstructorParam> =
                    c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
                let (mut saves, mut restores, mut elements) = (Vec::new(), Vec::new(), Vec::new());
                for p in &params {
                    let Some(ty) = &p.param.ty else { return quote!() };
                    // ((stage 16) kotlinx.serialization's error: it serializes the constructor's properties)
                    if p.property.is_none() {
                        self.error(
                            p.param.loc,
                            "a `@Serializable` class's constructor parameter must be a `val` or `var` \
                             (kotlinx.serialization's rule)",
                        );
                        return quote!();
                    }
                    let key = p.param.name.name.clone();
                    let getter = ident(&snake(&key), span);
                    let t = self.rust_type(ty, TypePos::Value);
                    // ((stage 14 FINAL) `@Serializable(with = UUIDSerializer::class) val uuid: UUID`: written and
                    // read by that serializer)
                    match self.serializer_with(&p.param.annotations, span) {
                        Some(sv) => {
                            saves.push(
                                quote_spanned!(span=> (#key, #rt::IntoSaver::into_saver(#sv).save(&self.#getter()))),
                            );
                            restores.push(
                                quote_spanned!(span=> #rt::IntoSaver::<#t>::into_saver(#sv).restore(__kz_map.get(#key)?)?),
                            );
                        }
                        None => {
                            saves.push(quote_spanned!(span=> (#key, #rt::Saveable::save(&self.#getter()))));
                            restores.push(quote_spanned!(span=> <#t as #rt::Saveable>::restore(__kz_map.get(#key)?)?));
                        }
                    }
                    elements.push(quote_spanned!(span=> #rt::SerialElement::of::<#t>(#key, false)));
                }
                (
                    quote_spanned!(span=> #rt::SavedValue::map::<&str>([#(#saves),*])),
                    quote_spanned!(span=> let __kz_map = __kz_saved.as_map()?; ::core::option::Option::Some(#name(#(#restores),*))),
                    quote_spanned!(span=> #rt::SerialDescriptor::class(::core::any::type_name::<Self>(), ::std::vec![#(#elements),*])),
                )
            }
            (_, Inherit::Sealed) if c.type_params.is_empty() && d.info.shape != Shape::Interface => {
                let cases = self.sealed_cases(&d.info.rust);
                let vs: Vec<proc_macro2::Ident> = cases.iter().map(|(v, _)| ident(v, span)).collect();
                let names: Vec<String> = cases.iter().map(|(v, _)| v.clone()).collect();
                let tys: Vec<proc_macro2::Ident> = cases.iter().map(|(_, r)| ident(r, span)).collect();
                (
                    quote_spanned! {span=>
                        match self {
                            #(#name::#vs(v) => #rt::SavedValue::map::<&str>([
                                ("type", #rt::SavedValue::from(#names)),
                                ("value", #rt::Saveable::save(v)),
                            ]),)*
                        }
                    },
                    quote_spanned! {span=>
                        let __kz_value = __kz_saved.get("value");
                        match __kz_saved.get("type").as_str()? {
                            #(#names => <#tys as #rt::Saveable>::restore(__kz_value).map(#name::#vs),)*
                            _ => ::core::option::Option::None,
                        }
                    },
                    quote_spanned!(span=> #rt::SerialDescriptor::new(::core::any::type_name::<Self>(), #rt::SerialKind::Contextual)),
                )
            }
            _ => return quote!(),
        };
        quote_spanned! {span=>
            #allow
            impl #rt::Saveable for #name {
                fn descriptor() -> #rt::SerialDescriptor {
                    #descriptor
                }
                fn save(&self) -> #rt::SavedValue {
                    #save
                }
                #[allow(unused_variables, clippy::question_mark)]
                fn restore(__kz_saved: &#rt::SavedValue) -> ::core::option::Option<Self> {
                    #restore
                }
            }
            #allow
            impl #name {
                #[allow(dead_code)]
                #vis fn serializer() -> #rt::Saver<Self> {
                    #rt::serializer::<Self>()
                }
            }
        }
    }

    /// The modifiers a class may have; its supertypes known.
    fn check_class(&mut self, d: &ClassDecl, c: &Class) -> bool {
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
                let exception_class = s.ty.simple_name().is_some_and(|n| self.exception_type(super::last_segment(&n)));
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
                    Some(super::hierarchy::SuperKind::Interface(_))
                )
        }) {
            self.error(s.loc, "only an interface is implemented by delegation (`I by value`)");
            ok = false;
        }
        ok
    }

    /// The fields of a class's `I by value` delegates (`__kz_by0: Rc<dyn I>`) and their values (its constructor's
    /// parameters in scope).
    fn delegate_fields(&mut self, d: &ClassDecl, span: Span) -> Vec<(TokenStream, TokenStream)> {
        let mut out = Vec::new();
        for (k, s) in super::hierarchy::written_supers(&d.ast).to_vec().iter().enumerate() {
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
    fn closure_convert(&mut self, p: &Param) -> Option<TokenStream> {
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

    /// (stage 14 FINAL) The serializer `@Serializable(with = S::class)` among `annotations` names, as a value: the
    /// object `S` (its base's struct where it is one's, `KSerializer<T>`), a class's `S()`; none for another.
    fn serializer_with(&mut self, annotations: &[Annotation], span: Span) -> Option<TokenStream> {
        let a = annotations.iter().find(|a| a.name.last().name == "Serializable")?;
        let with = a.args.as_deref()?.iter().find(|x| x.name.as_ref().is_some_and(|n| n.name == "with"))?;
        let ExprKind::CallableRef { receiver: Some(r), name } = &with.value.kind else { return None };
        let ExprKind::Name(n) = &r.kind else { return None };
        if name.name != "class" {
            return None;
        }
        let c = self.user_class(&n.name)?.clone();
        match c.shape {
            Shape::Object => self.user_name_value(&n.name, span).map(|(v, _)| v),
            Shape::Plain => {
                let i = ident(&c.rust, span);
                Some(quote_spanned!(span=> #i()))
            }
            _ => None,
        }
    }

    /// ((stage 14 FINAL) A `@Serializable` plain class: a typed route of its constructor's properties and a route's
    /// value — navigation-compose's `@Serializable class User(val id: WrappedUUID)`, a route whose argument's NavType
    /// is the typeMap's, `@Serializable class WrappedUUID(…)` —: `#[derive(Route, RouteValue)]` with
    /// `#[route(class(…))]` (only a route's value where a property has a serializer of its own).)
    fn plain_route_attrs(&mut self, c: &Class, span: Span) -> TokenStream {
        if !c.annotations.iter().any(|a| a.name.last().name == "Serializable") || !c.type_params.is_empty() {
            return quote!();
        }
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        if params.iter().any(|p| p.property.is_none() || p.param.ty.is_none()) {
            return quote!();
        }
        if params.iter().any(|p| custom_serializer(&p.param)) {
            return quote_spanned!(span=> #[derive(RouteValue)]);
        }
        let fields: Vec<TokenStream> = params
            .iter()
            .map(|p| {
                let n = proc_macro2::Ident::new(&p.param.name.name, span);
                let t = self.rust_type(p.param.ty.as_ref().expect("its type"), TypePos::Value);
                quote_spanned!(span=> #n: #t)
            })
            .collect();
        // (`@SerialName("…")`: the route's name, as a data class's)
        let named = self.route_derive(&c.annotations, span).into_iter().skip(2).collect::<TokenStream>();
        quote_spanned!(span=> #[derive(Route, RouteValue)] #named #[route(class(#(#fields),*))])
    }

    /// `#[derive(Route, Saveable)]` for `@Serializable`.
    fn route_derive(&self, annotations: &[Annotation], span: Span) -> TokenStream {
        if annotations.iter().any(|a| a.name.last().name == "Serializable") {
            // ((stage 14 WPD) `@SerialName("login")`: the route's name)
            let serial_name = annotations.iter().filter(|a| a.name.last().name == "SerialName").find_map(|a| {
                match a.args.as_deref() {
                    Some([arg]) => match &arg.value.kind {
                        ExprKind::String(lit) => match lit.parts.as_slice() {
                            [StringPart::Text { text, .. }] => Some(text.clone()),
                            [] => Some(String::new()),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                }
            });
            // (and saved as kotlinx serializes it: `#[derive(Saveable)]`, what a back stack's keys, `rememberSerializable`
            // and `encodeToSavedState` take)
            let rt = respan(self.rt().clone(), span);
            match serial_name {
                Some(n) => quote_spanned!(span=> #[derive(Route, #rt::Saveable)] #[route(name = #n)]),
                None => quote_spanned!(span=> #[derive(Route, #rt::Saveable)]),
            }
        } else {
            quote!()
        }
    }

    /// ((stage 14 WPD) A `@Serializable` class's companion `serializer()` (kotlinx's generated one: `Home.serializer()`):
    /// its `Saver`, `serializer::<Self>()`; nothing for another class (`route` empty).)
    fn serializer_fn(&self, route: &TokenStream, vis: &TokenStream, header: TokenStream, span: Span) -> TokenStream {
        if route.is_empty() {
            return quote!();
        }
        let rt = respan(self.rt().clone(), span);
        quote_spanned! {span=>
            #header {
                #[allow(dead_code)]
                #vis fn serializer() -> #rt::Saver<Self> {
                    #rt::serializer::<Self>()
                }
            }
        }
    }

    /// The constructors of the inner classes of `outer`: its methods (`outer.Inner(…)`), each giving its object
    /// holding `outer` (a clone of its handle, or its value).
    fn inner_ctors(&mut self, outer: &UserClass) -> Vec<TokenStream> {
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
            if !matches!(d.info.inherit, super::hierarchy::Inherit::Final | super::hierarchy::Inherit::Open) {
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

    /// A data class (see the module's doc): its body's stored and delegated properties made with the value, its
    /// base class's part shared by its copies; `==` and `toString()` of its constructor's properties only.
    fn data_class(&mut self, d: &ClassDecl) -> TokenStream {
        use super::hierarchy::Place;
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let c = &**c;
        let info = &d.info;
        let span = self.span(c.loc);
        if !self.check_class(d, c) {
            return quote!();
        }
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let name = proc_macro2::Ident::new(&info.rust, self.span(c.name.loc));
        let allow = class_allow(span);
        let mut route = self.route_derive(&c.annotations, span);
        // ((stage 14 WPD) a property of its own serializer, `@Serializable(with = ProductSerializer::class) val
        // product: Product`, or of a class of the crate's, `val name: Name` (a navigation key's: a deep link's
        // arguments): saved, no typed route of it — a route's arguments are primitives, enums and lists of them)
        let class_typed = |me: &Self, p: &Param| {
            p.ty.as_ref()
                .and_then(|t| t.simple_name())
                .and_then(|n| me.user_class(&n).cloned())
                .is_some_and(|u| u.shape != Shape::Enum)
        };
        if !route.is_empty()
            && c.primary_constructor
                .iter()
                .flat_map(|p| &p.params)
                .any(|p| custom_serializer(&p.param) || class_typed(self, &p.param))
        {
            route = quote_spanned!(span=> #[derive(#rt::Saveable)]);
        }
        let (g_decl, g_use, g_struct) = self.class_generics(d, span);
        let cx = MemberCx {
            owner: info.rust.clone(),
            shape: Shape::Data,
            companion: info.companion.clone(),
            outers: self.outers_of(info),
        };
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        // The constructor's parameters (a plain function's: `impl Into<String>`, defaults).
        self.fun = FnState::default();
        self.enter_member(&cx, &c.name.name, false);
        let mut ctor_params = Vec::new();
        let mut converts = Vec::new();
        let mut names = Vec::new();
        let mut value_params = Vec::new();
        for cp in &params {
            let (ts, convert) = self.param(&cp.param, false, false);
            ctor_params.push(ts);
            converts.extend(convert);
            converts.extend(self.closure_convert(&cp.param));
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            value_params.push(quote_spanned!(span=> #i: #t));
            names.push(i);
        }
        // Fields: the constructor's properties, then the body's stored properties.
        let mut fields = Vec::new();
        let mut field_values = Vec::new();
        let mut getters = Vec::new();
        let mut to_string = Vec::new();
        let mut components = Vec::new();
        let mut copy_params = Vec::new();
        let mut route_attrs = Vec::new();
        let mut compared = Vec::new();
        let mut kinds = Vec::new();
        // (a base class's constructor reads the parameters after the value is made: the fields clones of them)
        let has_super = self.superclass(d).is_some();
        for (k, cp) in params.iter().enumerate() {
            let Some(m) = cp.property else {
                continue;
            };
            let pspan = self.span(cp.param.loc);
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            // (a `Copy` value read as it is: a clone of it is clippy's `clone_on_copy`)
            let read = if cp.param.ty.as_ref().is_some_and(|t| self.copied(&self.ty_of(t))) {
                quote_spanned!(pspan=> self.#i)
            } else {
                quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#i))
            };
            let fvis = self.member_vis(&cp.param.modifiers, cp.param.loc);
            let route_default = match (&cp.param.default, route.is_empty()) {
                (Some(d), false) => {
                    let saved = std::mem::take(&mut self.scopes);
                    self.scopes = vec![HashMap::new()];
                    // ((stage 14 WPD) a nullable property's: an `Option` — `val userId: String? = "no value given"`)
                    let nullable = cp.param.ty.as_ref().is_some_and(|t| t.nullable);
                    let v = self.value_want(d, super::expr::Want { some: nullable, ..Default::default() });
                    self.scopes = saved;
                    // (kotlinx's too: a key the JSON lacks keeps the value, `processParams<T>`'s)
                    quote_spanned!(pspan=> #[route(default = #v)] #[saveable(default = #v)])
                }
                _ => quote!(),
            };
            // (saved under its Kotlin name, as kotlinx writes it: `userId`)
            let kotlin_name = &cp.param.name.name;
            let route_default = if !route.is_empty() && snake(kotlin_name) != *kotlin_name {
                quote_spanned!(pspan=> #route_default #[saveable(name = #kotlin_name)])
            } else {
                route_default
            };
            route_attrs.push(route_default.clone());
            compared.push(i.clone());
            let kind = cp.param.ty.as_ref().map_or(FieldKind::Compared, |t| {
                self.data_field_kind(&self.ty_of(t), &info.type_params, &mut vec![info.rust.clone()])
            });
            kinds.push(kind);
            let given = if has_super { quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i)) } else { quote!(#i) };
            if m == Mutability::Var {
                fields.push(quote_spanned!(pspan=> #route_default #fvis #i: #kt::KtShared<#t>));
                field_values.push(quote_spanned!(pspan=> #i: #kt::KtShared::new(#given)));
                let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                getters.push(quote_spanned! {pspan=>
                    #fvis fn #i(&self) -> #t { self.#i.get() }
                    #fvis fn #setter(&self, value: #t) { self.#i.set(value) }
                });
                copy_params.push(quote_spanned!(pspan=> #[default(self.#i.get())] #i: #t));
            } else {
                fields.push(quote_spanned!(pspan=> #route_default #fvis #i: #t));
                field_values.push(if has_super {
                    quote_spanned!(pspan=> #i: #given)
                } else {
                    quote_spanned!(pspan=> #i)
                });
                getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { #read }));
                copy_params.push(quote_spanned!(pspan=> #[default(#read)] #i: #t));
            }
            let label = format!("{}{}=", if to_string.is_empty() { "" } else { ", " }, cp.param.name.name);
            to_string.push(
                quote_spanned!(pspan=> __kz_out.push_str(#label); (&#kt::KtProbe(&self.#i)).kt_write_probe(__kz_out);),
            );
            let comp = format_ident!("component{}", k + 1, span = pspan);
            components.push(quote_spanned!(pspan=> #fvis fn #comp(&self) -> #t { self.#i() }));
        }
        // (its base class's part: shared by the copies, made anew by `copy()`)
        let mut own_fields = false;
        if let Some((f, e)) = self.super_field(d, Place::Data, span) {
            fields.push(f);
            field_values.push(e);
            own_fields = true;
        }
        for (f, e) in self.delegate_fields(d, span) {
            fields.push(f);
            field_values.push(e);
            own_fields = true;
        }
        // ((stage 16 K3) a local class's captures, not part of its value)
        let env_field = self.env_field(&info.rust, true, span);
        if let Some((f, e)) = &env_field {
            fields.push(f.clone());
            field_values.push(e.clone());
        }
        // The body: stored properties computed as the value is made (the constructor's parameters in scope), init
        // blocks run then, member functions.
        self.enter_member(&cx, &c.name.name, false);
        for cp in &params {
            let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            self.declare_at(&cp.param.name, snake(&cp.param.name.name), LocalKind::Param, ty);
        }
        let super_init = self.super_init(d, quote_spanned!(span=> &__kz_v), Place::Data, span);
        // (with a base class, Kotlin's order: the value made first — its body's properties empty cells —, the base's
        // initializer run on it, then the body's initializers and init blocks in order)
        let after_super = !super_init.is_empty();
        // (then the value its initializers see: the base's members theirs, as `this`'s)
        if after_super {
            let params: Vec<Ty> =
                index::generics(&info.rust).unwrap_or_default().iter().map(|p| Ty::named(p)).collect();
            self.receivers.push(ImplicitReceiver {
                rust: "__kz_v".into(),
                ty: info.rust.clone(),
                value: Ty::Named(info.rust.clone(), params),
                labels: vec![c.name.name.clone()],
                depth: 0,
                by_ref: false,
                by_mut: false,
                owned_used: Default::default(),
            });
        }
        let mut made = Vec::new();
        let mut methods = Vec::new();
        let mut own_to_string = false;
        for m in &c.body.members {
            match m {
                Member::Init(b) => {
                    // ((stage 17 K8) its initializers: where a `val` declared without a value is given it)
                    let outer = std::mem::replace(&mut self.control.initializing, true);
                    let s = self.braced(b, super::stmt::Tail::Unit);
                    self.control.initializing = outer;
                    made.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) => {
                    let Binding::Name(n) = &p.binding else {
                        self.destructuring_member(p.loc);
                        continue;
                    };
                    if p.getter.is_some() && matches!(p.init, PropertyInit::None) {
                        methods.push(self.getter_member(p, &cx));
                        continue;
                    }
                    let celled = after_super || p.is_var() || p.getter.is_some() || p.setter.is_some();
                    let kt_path = kt.clone();
                    let pspan = self.span(p.loc);
                    let i = self.name_ident(&snake(&n.name), n.loc);
                    let fvis = self.member_vis(&p.modifiers, p.loc);
                    // ((stage 17 K8) with a base class, the value made first: an empty cell of it, which the
                    // initializers set through `__kz_v` — a `val`'s by a hidden setter initializing it, once)
                    if after_super
                        && Self::deferred_property(p)
                        && let Some(pt) = &p.ty
                    {
                        let t = self.rust_type(pt, TypePos::Value);
                        let cell = if p.is_var() {
                            quote_spanned!(pspan=> #kt::KtVar)
                        } else {
                            quote_spanned!(pspan=> #kt::KtVal)
                        };
                        fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#cell<#t>>));
                        field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(#cell::new())));
                        own_fields = true;
                        let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                        getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { self.#i.get() }));
                        getters.push(if p.is_var() {
                            quote_spanned!(pspan=> #fvis fn #setter(&self, value: #t) { self.#i.set(value) })
                        } else {
                            quote_spanned!(pspan=> #[doc(hidden)] fn #setter(&self, value: #t) { self.#i.init(value) })
                        });
                        continue;
                    }
                    // ((stage 17 K7) one declared without a value, which the `init` blocks give it: a local of the
                    // constructor they assign (rustc checks it is given before it is read, as Kotlin does), then the
                    // value's field — a `var`'s a cell, as any `var`'s)
                    if !after_super
                        && Self::deferred_property(p)
                        && let Some(pt) = &p.ty
                    {
                        let ty = self.ty_of(pt);
                        let t = self.rust_type(pt, TypePos::Value);
                        if p.is_var() {
                            made.push(quote_spanned!(pspan=> let mut #i: #t;));
                            self.declare_at(n, snake(&n.name), LocalKind::Var, ty.clone());
                            field_values.push(quote_spanned!(pspan=> #i: {
                                let c = #kt::KtVar::new();
                                c.set(::core::clone::Clone::clone(&#i));
                                ::std::rc::Rc::new(c)
                            }));
                            fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#kt::KtVar<#t>>));
                            own_fields = true;
                            let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                            getters.push(self.accessors_with_field(p, &i, &t, &ty, &fvis, &cx, Some(&quote!(self))));
                            (self.scopes, self.receivers) = saved;
                        } else {
                            made.push(quote_spanned!(pspan=> let #i: #t;));
                            self.declare_at(n, snake(&n.name), LocalKind::Val, ty.clone());
                            if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(&n.name)) {
                                l.deferred = true;
                            }
                            fields.push(quote_spanned!(pspan=> #fvis #i: #t));
                            field_values.push(quote_spanned!(pspan=> #i));
                            own_fields = true;
                            let read = if self.copied(&ty) {
                                quote_spanned!(pspan=> self.#i)
                            } else {
                                quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#i))
                            };
                            getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { #read }));
                        }
                        continue;
                    }
                    if celled && !p.is_delegated() {
                        // (a `var`, one with accessors, or one made after the base's initializer: a cell of the value,
                        // shared by its copies, `copy()` making it anew)
                        let PropertyInit::Value(init) = &p.init else {
                            self.error(n.loc, format!("`{}` needs a value", n.name));
                            continue;
                        };
                        let ty = match &p.ty {
                            Some(t) => self.ty_of(t),
                            None => self.peek_ty(init),
                        };
                        let t = match &p.ty {
                            Some(t) => self.rust_type(t, TypePos::Value),
                            None if !ty.is_vague() => self.rust_of_ty(&ty, pspan),
                            None => {
                                self.error(
                                    n.loc,
                                    format!("write `{}`'s type: KompozR can't tell its value's type", n.name),
                                );
                                continue;
                            }
                        };
                        let cell = if p.is_var() {
                            quote_spanned!(pspan=> #kt::KtVar)
                        } else {
                            quote_spanned!(pspan=> #kt::KtVal)
                        };
                        let put = if p.is_var() { quote_spanned!(pspan=> set) } else { quote_spanned!(pspan=> init) };
                        let v = self.expecting(init, &ty, |g| g.value(init));
                        if after_super {
                            made.push(quote_spanned!(pspan=> let #i: #t = #v; __kz_v.#i.#put(::core::clone::Clone::clone(&#i));));
                            field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(#cell::new())));
                        } else {
                            made.push(quote_spanned!(pspan=> let #i: #t = #v;));
                            field_values.push(quote_spanned!(pspan=> #i: {
                                let c = #cell::new();
                                c.#put(::core::clone::Clone::clone(&#i));
                                ::std::rc::Rc::new(c)
                            }));
                        }
                        self.declare_at(n, snake(&n.name), LocalKind::Val, ty.clone());
                        fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#cell<#t>>));
                        own_fields = true;
                        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                        getters.push(self.accessors_with_field(p, &i, &t, &ty, &fvis, &cx, Some(&quote!(self))));
                        (self.scopes, self.receivers) = saved;
                        continue;
                    }
                    // ((stage 14 FINAL-T) a `val` whose initializer reads the object, `super.metadata + more` (Kotlin's
                    // `this` while it is made, the properties above it set): its value made of the object, once, when
                    // first read — the object's whole value then, what the properties above give it alike)
                    if let PropertyInit::Value(init) = &p.init
                        && !p.is_var()
                        && !after_super
                        && reads_object(init)
                    {
                        let Some(pt) = &p.ty else {
                            self.error(n.loc, format!("write `{}`'s type (its value reads the object)", n.name));
                            continue;
                        };
                        let t = self.rust_type(pt, TypePos::Value);
                        let made_name = format!("__kz_make_{}", snake(&n.name));
                        let f = Function {
                            annotations: Vec::new(),
                            modifiers: Modifiers { list: vec![Modifier { kind: ModifierKind::Private, loc: p.loc }] },
                            type_params: Vec::new(),
                            receiver: None,
                            name: Ident { name: made_name.clone(), backticked: false, loc: n.loc },
                            params: Vec::new(),
                            result: Some(pt.clone()),
                            constraints: Vec::new(),
                            body: Some(FunctionBody::Expr(init.clone())),
                            loc: p.loc,
                        };
                        let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                        methods.push(self.member_fn(&f, &cx));
                        (self.scopes, self.receivers) = saved;
                        let make = proc_macro2::Ident::new(&made_name, pspan);
                        fields.push(
                            quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<::std::cell::OnceCell<#t>>),
                        );
                        field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(::std::cell::OnceCell::new())));
                        getters.push(quote_spanned!(pspan=>
                            #fvis fn #i(&self) -> #t {
                                ::core::clone::Clone::clone(self.#i.get_or_init(|| self.#make()))
                            }
                        ));
                        own_fields = true;
                        continue;
                    }
                    // (a delegated one, `val label by lazy { … }`: the delegate kept, its value read through it)
                    // ((stage 14 WPB) the delegate held as a plain class's is, `property`: a shared `KtDelegate` (a
                    // `var`'s `KtMutableDelegate`) of the property's type, whatever the delegate's own type is)
                    if let PropertyInit::Delegate(e) = &p.init {
                        let vty = match &p.ty {
                            Some(t) => self.ty_of(t),
                            None => self.delegate_ty(e),
                        };
                        let vt = match &p.ty {
                            Some(t) => self.rust_type(t, TypePos::Value),
                            None if !vty.is_vague() => self.rust_of_ty(&vty, pspan),
                            None => {
                                self.error(n.loc, format!("write `{}`'s type", n.name));
                                continue;
                            }
                        };
                        let dt = if p.is_var() {
                            quote_spanned!(pspan=> ::std::rc::Rc<dyn #kt_path::KtMutableDelegate<Value = #vt>>)
                        } else {
                            quote_spanned!(pspan=> ::std::rc::Rc<dyn #kt_path::KtDelegate<Value = #vt>>)
                        };
                        let class = info.kotlin.clone();
                        let made_delegate = self.keyed_delegate_value(e, &n.name, Some(&class));
                        let v =
                            quote_spanned!(pspan=> ::std::rc::Rc::new(#kt_path::delegate_of::<#vt, _>(#made_delegate)));
                        if p.is_var() {
                            let set = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                            let read = if after_super {
                                quote_spanned!(pspan=> self.#i.get_ref())
                            } else {
                                quote_spanned!(pspan=> &self.#i)
                            };
                            getters.push(quote_spanned!(pspan=>
                                #fvis fn #set(&self, value: #vt) { #kt::KtMutableDelegate::set_value(#read, value) }
                            ));
                        }
                        if after_super {
                            made.push(quote_spanned!(pspan=> __kz_v.#i.init(#v);));
                            fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: ::std::rc::Rc<#kt::KtVal<#dt>>));
                            field_values.push(quote_spanned!(pspan=> #i: ::std::rc::Rc::new(#kt::KtVal::new())));
                            getters.push(quote_spanned!(pspan=>
                                #fvis fn #i(&self) -> #vt { #kt::KtDelegate::get_value(self.#i.get_ref()) }
                            ));
                        } else {
                            made.push(quote_spanned!(pspan=> let #i: #dt = #v;));
                            fields.push(quote_spanned!(pspan=> #[doc(hidden)] pub #i: #dt));
                            field_values.push(quote_spanned!(pspan=> #i));
                            getters.push(
                                quote_spanned!(pspan=> #fvis fn #i(&self) -> #vt { #kt::KtDelegate::get_value(&self.#i) }),
                            );
                        }
                        own_fields = true;
                        continue;
                    }
                    let PropertyInit::Value(init) = &p.init else {
                        self.error(n.loc, format!("`{}` needs a value", n.name));
                        continue;
                    };
                    let ty = match &p.ty {
                        Some(t) => self.ty_of(t),
                        None => self.peek_ty(init),
                    };
                    let t = match &p.ty {
                        Some(t) => self.rust_type(t, TypePos::Value),
                        None if !ty.is_vague() => self.rust_of_ty(&ty, pspan),
                        None => {
                            self.error(
                                n.loc,
                                format!("write `{}`'s type: KompozR can't tell its value's type", n.name),
                            );
                            continue;
                        }
                    };
                    let v = match self.lambda_property_value(p, init) {
                        Some(v) => v,
                        None => self.expecting(init, &ty, |g| g.value(init)),
                    };
                    made.push(quote_spanned!(pspan=> let #i: #t = #v;));
                    self.declare_at(n, snake(&n.name), LocalKind::Val, ty.clone());
                    fields.push(quote_spanned!(pspan=> #fvis #i: #t));
                    field_values.push(quote_spanned!(pspan=> #i));
                    own_fields = true;
                    let read = if self.copied(&ty) {
                        quote_spanned!(pspan=> self.#i)
                    } else {
                        quote_spanned!(pspan=> ::core::clone::Clone::clone(&self.#i))
                    };
                    getters.push(quote_spanned!(pspan=> #fvis fn #i(&self) -> #t { #read }));
                }
                Member::Decl(Decl::Function(f)) => {
                    own_to_string |= f.name.name == "toString" && f.params.is_empty();
                    let saved = std::mem::take(&mut self.scopes);
                    methods.push(self.member_fn(f, &cx));
                    self.scopes = saved;
                }
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Constructor(s) => {
                    methods.push(self.secondary_ctor(s, &cx, &c.name.name, d));
                }
            }
        }
        methods.extend(self.inner_ctors(info));
        let kt_name = &c.name.name;
        // ((stage 17 K9) a base class's `final override fun toString()`: Kotlin generates none then, that one is it)
        let inherited_to_string =
            if own_to_string { None } else { self.inherited_any_member(d, "toString", 0, true, span) };
        let display = if own_to_string {
            quote_spanned!(span=> __kz_out.push_str(&self.to_string_kt());)
        } else if let Some(h) = inherited_to_string {
            quote_spanned!(span=> __kz_out.push_str(&#h(self));)
        } else {
            let open = format!("{kt_name}(");
            quote_spanned!(span=> __kz_out.push_str(#open); #(#to_string)* __kz_out.push(')');)
        };
        let companion_const = self.companion_const(info, span);
        let new_body = if super_init.is_empty() {
            quote_spanned!(span=> #(#made)* #name { #(#field_values),* })
        } else {
            quote_spanned!(span=> let __kz_v = #name { #(#field_values),* }; #super_init #(#made)* __kz_v)
        };
        let impls = self.class_impls(d, Place::Data, &g_decl, &g_use);
        // (Kotlin's `equals` of a data class: its constructor's properties)
        // ((stage 14 WPB) `equals`/`hashCode` overridden: theirs)
        // ((stage 14 FINAL-T) a `Float`/`Double` property by its bits, Kotlin's `Float.compare`; hashed — Kotlin's
        // `hashCode()` of the properties — when every property's type hashes, `Eq` then too)
        let bits = kinds.contains(&FieldKind::Bits) || kinds.contains(&FieldKind::Any);
        let compares = compared.iter().zip(&kinds).map(|(i, k)| match k {
            FieldKind::Bits => quote_spanned!(span=> #kt::KtBits::kt_bits(&self.#i) == #kt::KtBits::kt_bits(&other.#i)),
            FieldKind::Any => quote_spanned!(span=> #kt::eq_any(&self.#i, &other.#i)),
            _ => quote_spanned!(span=> self.#i == other.#i),
        });
        let hashes = !kinds.contains(&FieldKind::Compared) && !kinds.contains(&FieldKind::Any);
        let structural_hash = if hashes {
            let each = compared.iter().zip(&kinds).map(|(i, k)| match k {
                FieldKind::Bits => {
                    quote_spanned!(span=> ::core::hash::Hash::hash(&#kt::KtBits::kt_bits(&self.#i), state);)
                }
                _ => quote_spanned!(span=> ::core::hash::Hash::hash(&self.#i, state);),
            });
            quote_spanned!(span=> #(#each)*)
        } else {
            quote!()
        };
        let (eq_body, hash_body) = self.equality_bodies(
            d,
            &c.body.members,
            (quote_spanned!(span=> true #(&& #compares)*), structural_hash),
            true,
            span,
        );
        // (the class's type parameters `Hash`/`Eq` where its value is)
        let bound = |tr: TokenStream| -> TokenStream {
            let ps: Vec<proc_macro2::Ident> =
                info.type_params.iter().map(|p| proc_macro2::Ident::new(p, span)).collect();
            if ps.is_empty() { quote!() } else { quote_spanned!(span=> where #(#ps: #tr),*) }
        };
        let hash = if hash_body.is_empty() {
            quote!()
        } else {
            let wh = bound(quote_spanned!(span=> ::core::hash::Hash));
            let eq_wh = bound(quote_spanned!(span=> ::core::cmp::Eq));
            quote_spanned! {span=>
                #allow
                impl #g_decl ::core::hash::Hash for #name #g_use #wh {
                    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
                        #hash_body
                    }
                }
                #allow
                impl #g_decl ::core::cmp::Eq for #name #g_use #eq_wh {}
            }
        };
        // ((stage 17 K9) its `hashCode()`, `kt::KtHashCode`: its override's, a base class's `final` one, its `Hash`'s
        // (of its properties), else (a property Rust's `Hash` hasn't) its text's — equal values, equal texts —)
        let own_hash = self.overrides_equality(&c.body.members).1
            || self.inherited_any_member(d, "hashCode", 0, true, span).is_some();
        let kt_hash = if own_hash {
            let body = self.hash_code_body(d, &c.body.members, quote!(), true, span);
            quote_spanned! {span=>
                #allow
                impl #g_decl #kt::KtHashCode for #name #g_use {
                    fn kt_hash_code(&self) -> i32 { #body }
                }
            }
        } else if !hash_body.is_empty() && info.type_params.is_empty() {
            quote_spanned! {span=>
                #allow
                impl #g_decl #kt::KtHashCode for #name #g_use {
                    fn kt_hash_code(&self) -> i32 { #kt::hash_code_of(self) }
                }
            }
        } else {
            // (a generic one's too: its `Hash` asks its type arguments' (`T: Hash`), what a trait it implements
            // (`__kz_hash_code`) and Kotlin's `T` don't)
            quote_spanned! {span=>
                #allow
                impl #g_decl #kt::KtHashCode for #name #g_use {
                    fn kt_hash_code(&self) -> i32 {
                        #kt::KtHashCode::kt_hash_code(&#kt::KtToString::kt_to_string(self))
                    }
                }
            }
        };
        let overrides_eq = self.overrides_equality(&c.body.members).0
            || self.inherited_any_member(d, "equals", 1, true, span).is_some();
        let (derive_eq, eq) = if own_fields || overrides_eq || bits {
            (
                quote!(),
                quote_spanned! {span=>
                    #allow
                    impl #g_decl ::core::cmp::PartialEq for #name #g_use {
                        fn eq(&self, other: &Self) -> bool {
                            #eq_body
                        }
                    }
                    #hash
                },
            )
        } else {
            (quote_spanned!(span=> , ::core::cmp::PartialEq), hash)
        };
        let serializer = self.serializer_fn(&route, &vis, quote!(#allow impl #g_decl #name #g_use), span);
        let data_env = self.data_env_lets(&info.rust, span);
        let data_named = self.class_named(d, span);
        // ((stage 16 K3) a copy of a local class's value: its captures)
        let copy_env = if env_field.is_some() {
            quote_spanned!(span=> let __kz_capturing = #kt::capturing(::core::clone::Clone::clone(&self.__kz_env.0));)
        } else {
            quote!()
        };
        // ((stage 14 FINAL-T) `out` type parameters: `variance`)
        let out_method = self.out_method_data(d, &g_decl, &g_use, span);
        quote_spanned! {span=>
            #allow
            #[derive(::core::clone::Clone #derive_eq)]
            #route
            #vis struct #name #g_struct { #(#fields),* }

            #serializer
            #out_method

            #allow
            #[#rt::named(type)]
            #vis fn #name #g_decl (#(#ctor_params),*) -> #name #g_use {
                #(#converts)*
                #name::__kz_new(#(#names),*)
            }

            #allow
            impl #g_decl #name #g_use {
                #[doc(hidden)]
                #vis fn __kz_new(#(#value_params),*) -> #name #g_use {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #data_named
                    #data_env
                    #rt::named_args!(#kz_types { #new_body })
                }
                #(#getters)*
                #(#components)*
                #companion_const
            }

            #allow
            #[#rt::named]
            impl #g_decl #name #g_use {
                #vis fn copy(&self, #(#copy_params),*) -> #name #g_use {
                    #copy_env
                    #name::__kz_new(#(#names),*)
                }
                #(#methods)*
            }

            #eq
            #kt_hash

            #allow
            impl #g_decl #kt::KtToString for #name #g_use {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #[allow(unused_imports)]
                    use #kt::{KtViaDisplay as _, KtViaToString as _};
                    #display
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

            #impls
        }
    }
    /// A body property's accessors (a data class's, a plain class's, an object's): its getter and setter, Kotlin's
    /// accessors' bodies where written. `place` holds its backing field (`self` of a data class's value,
    /// `self.__kz_this` of a plain class's object: `place.x` a cell), `field` its value, a setter's assignment to it
    /// written back; none for a property without one (its accessors computing it from the others).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn accessors_with_field(
        &mut self,
        p: &Property,
        i: &proc_macro2::Ident,
        t: &TokenStream,
        ty: &Ty,
        vis: &TokenStream,
        cx: &MemberCx,
        place: Option<&TokenStream>,
    ) -> TokenStream {
        let span = self.span(p.loc);
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let field_ident = Ident { name: "field".into(), backticked: false, loc: p.loc };
        let getter = match (p.getter.as_ref().and_then(|g| g.body.as_ref()), place) {
            (Some(body), _) => {
                self.fun = FnState {
                    kompozable: false,
                    nullable_result: ty.is_nullable(),
                    shared_result: None,
                    result: Some(ty.clone()),
                };
                self.enter_member(cx, "", true);
                let field = match place {
                    Some(place) => {
                        self.declare_at(&field_ident, "field".into(), LocalKind::Val, ty.clone());
                        quote_spanned!(span=> #[allow(unused_variables)] let field: #t = #place.#i.get();)
                    }
                    None => quote!(),
                };
                let b = match body {
                    FunctionBody::Block(b) => self.fn_block(b, false),
                    FunctionBody::Expr(e) => self.value_want(
                        e,
                        super::expr::Want { some: ty.is_nullable(), result: true, ..Default::default() },
                    ),
                };
                let lets = self.member_lets(cx, span);
                quote_spanned! {span=>
                    #vis fn #i(&self) -> #t {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        #lets
                        #field
                        #rt::named_args!(#kz_types { #b })
                    }
                }
            }
            (None, Some(place)) => quote_spanned!(span=> #vis fn #i(&self) -> #t { #place.#i.get() }),
            (None, None) => {
                self.error(p.loc, "a property without a value needs a getter");
                return quote!();
            }
        };
        if !p.is_var() {
            return getter;
        }
        let set = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = span);
        let setter_vis = match p.setter.as_ref() {
            Some(s) if s.modifiers.visibility() != Visibility::Public => self.member_vis(&s.modifiers, s.loc),
            _ => vis.clone(),
        };
        let setter = match (p.setter.as_ref().and_then(|s| s.body.as_ref().map(|b| (s, b))), place) {
            (Some((s, body)), _) => {
                let pname = s.param.as_ref().map(|p| p.name.clone()).unwrap_or(Ident {
                    name: "value".into(),
                    backticked: false,
                    loc: p.loc,
                });
                self.fun = FnState::default();
                self.enter_member(cx, "", true);
                if place.is_some() {
                    self.declare_at(&field_ident, "field".into(), LocalKind::Var, ty.clone());
                }
                let pr = snake(&pname.name);
                self.declare_at(&pname, pr.clone(), LocalKind::Param, ty.clone());
                let b = match body {
                    FunctionBody::Block(b) => self.fn_block(b, true),
                    FunctionBody::Expr(e) => {
                        let s = self.stmt_expr(e);
                        quote!(#s;)
                    }
                };
                let lets = self.member_lets(cx, span);
                let pi = ident(&pr, span);
                let (read, write) = match place {
                    Some(place) => (
                        quote_spanned!(span=> #[allow(unused_mut, unused_assignments)] let mut field: #t = #place.#i.get();),
                        quote_spanned!(span=> #place.#i.set(field)),
                    ),
                    None => (quote!(), quote!()),
                };
                quote_spanned! {span=>
                    #setter_vis fn #set(&self, #pi: #t) {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        #lets
                        #read
                        #rt::named_args!(#kz_types { #b });
                        #write
                    }
                }
            }
            (None, Some(place)) => {
                quote_spanned!(span=> #setter_vis fn #set(&self, value: #t) { #place.#i.set(value) })
            }
            (None, None) => {
                self.error(p.loc, "a `var` without a value needs a setter");
                return quote!();
            }
        };
        quote!(#getter #setter)
    }

    /// `pub const Companion: CCompanion = CCompanion {};` of a class with a companion (Kotlin's `C.Companion`).
    fn companion_const(&self, info: &UserClass, span: Span) -> TokenStream {
        match &info.companion {
            Some(c) => {
                let ci = proc_macro2::Ident::new(c, span);
                quote_spanned!(span=> #[allow(non_upper_case_globals)] pub const Companion: #ci = #ci {};)
            }
            None => quote!(),
        }
    }

    /// (stage 16) `val (a, b) = …` as a class's member: Kotlin's destructuring declarations are local ones only.
    pub(crate) fn destructuring_member(&mut self, loc: Loc) -> TokenStream {
        self.error(loc, "a destructuring declaration is a local one only, not a member (Kotlin's rule)");
        quote!()
    }

    /// A member's visibility: `pub`, `pub(crate)`, private (Kotlin's `private` member: the class's, Rust's module's).
    fn member_vis(&mut self, m: &Modifiers, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        match m.visibility() {
            Visibility::Public => quote_spanned!(span=> pub),
            Visibility::Internal => quote_spanned!(span=> pub(crate)),
            Visibility::Private => quote!(),
            // (Kotlin's `protected`: the class's and its subclasses' — the crate's here, where they are)
            Visibility::Protected => {
                let _ = loc;
                quote_spanned!(span=> pub(crate))
            }
        }
    }

    /// A property with only a getter (`val big get() = total > 100`): a method.
    fn getter_member(&mut self, p: &Property, cx: &MemberCx) -> TokenStream {
        let Binding::Name(n) = &p.binding else { return quote!() };
        let Some(g) = &p.getter else { return quote!() };
        let Some(body) = &g.body else {
            // ((stage 16) `val x: Int get` (an annotated default getter) with nothing to give: Kotlin's error)
            self.error(
                n.loc,
                format!("`{}` must be initialized, have a getter's body or be abstract (Kotlin's rule)", n.name),
            );
            return quote!();
        };
        let f = Function {
            annotations: Vec::new(),
            modifiers: p.modifiers.clone(),
            type_params: Vec::new(),
            receiver: None,
            name: n.clone(),
            params: Vec::new(),
            result: p.ty.clone().or_else(|| g.ty.clone()),
            constraints: Vec::new(),
            body: Some(body.clone()),
            loc: p.loc,
        };
        let saved = std::mem::take(&mut self.scopes);
        let out = self.member_fn(&f, cx);
        self.scopes = saved;
        out
    }

    /// A member function: a method of the type (`&self`; an enum's `self`), translated as a function is.
    pub(crate) fn member_fn(&mut self, f: &Function, cx: &MemberCx) -> TokenStream {
        // ((stage 14 FINAL-T) `hashCode()`'s arithmetic Kotlin's, wrapping)
        let hash = f.name.name == "hashCode" && f.params.is_empty();
        let saved = std::mem::replace(&mut self.control.wrapping, hash);
        let out = self.member_fn_with(f, cx, None);
        self.control.wrapping = saved;
        out
    }

    /// A composable member function, `@Composable fun Content()` of a class: a hidden composable of the object (a
    /// clone of its handle, or its value) and the parameters, restartable as a composable function is, beside the
    /// class; the method `Content(…)` calls it (`state.Content()` in a composable).
    fn composable_member(&mut self, f: &Function, cx: &MemberCx) -> TokenStream {
        // ((stage 16) of an interface or an open class: the trait's method, `composable_virtual`)
        if cx.shape == Shape::Interface || self.user_class_rust(&cx.owner).is_none() {
            return self.composable_virtual(f, cx, &cx.owner).into_iter().collect();
        }
        self.composable_parts(f, cx, None).1
    }

    /// (stage 16) A composable member of a trait (an interface's, an open class's `XOpen`), `@Composable fun
    /// Content()`: an abstract one the trait's `#[track_caller]` method, one with a body a hidden composable of the
    /// object as Kotlin's virtual call has it — the trait's shared object (`Rc<dyn X>`, from `__kz_shared_x`, which
    /// every class implementing the trait gives) — called by the trait's hidden method (what overrides and
    /// `super` reach) and the method calling that. Not restartable on its own, as Compose's open composables aren't.
    pub(crate) fn composable_virtual(&mut self, f: &Function, cx: &MemberCx, owner: &str) -> Vec<TokenStream> {
        let span = self.span(f.loc);
        let caller = quote_spanned!(span=> #[track_caller]);
        let rust = self.member_fn_rust(&cx.owner, f);
        if f.body.is_none() {
            let decl = self.trait_fn(f, cx, &rust, false);
            return vec![quote!(#caller #decl)];
        }
        let (hidden, _, method_sig) = self.composable_parts(f, cx, Some(owner));
        let Some((params, ret, names)) = method_sig else { return Vec::new() };
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let shared = format_ident!("__kz_shared_{}", super::hierarchy::type_snake(owner), span = span);
        let hidden_m = ident(&Self::hidden_name(owner, &rust), span);
        let i = self.name_ident(&rust, f.name.loc);
        // ((stage 16 K5) a generic trait's: its parameters' bounds, which the hidden composable has)
        let wc = self.classes.trait_where.clone();
        let mut out = vec![quote_spanned! {span=>
            #[doc(hidden)]
            #caller
            fn #hidden_m(&self, #(#params),*) #ret #wc {
                let __kz_receiver = self.#shared();
                #rt::kompozable_block!(#kz_types { #hidden(__kz_receiver, #(#names = #names),*) })
            }
        }];
        if !super::hierarchy::is_override(&f.modifiers) {
            out.push(
                quote_spanned!(span=> #caller fn #i(&self, #(#params),*) #ret #wc { self.#hidden_m(#(#names),*) }),
            );
        }
        out
    }

    /// A composable member's hidden composable (beside the class, `side_items`) and the method calling it; of a
    /// trait (`virtual_of`), the hidden composable takes the trait's shared object and, instead of the method, its
    /// trait signature's parameters, result and parameter names are given.
    #[allow(clippy::type_complexity)]
    fn composable_parts(
        &mut self,
        f: &Function,
        cx: &MemberCx,
        virtual_of: Option<&str>,
    ) -> (proc_macro2::Ident, TokenStream, Option<(Vec<TokenStream>, TokenStream, Vec<proc_macro2::Ident>)>) {
        let span = self.span(f.loc);
        // ((stage 16) of a generic class, or generic itself: the hidden composable has the class's type parameters,
        // then its own; the method its own)
        let decl = match virtual_of {
            Some(t) => self.classes.decls.iter().find(|d| d.info.members_trait().as_deref() == Some(t)).cloned(),
            None => self.decl_of(&cx.owner),
        };
        let (class_generics, owner_args) = match &decl {
            Some(d) => {
                let (g, u, _) = self.class_generics(d, span);
                (g, u)
            }
            None => (quote!(), quote!()),
        };
        self.collect_stars();
        let fn_generics = self.fn_generics(f, span);
        let hidden_generics = merge_generics(&class_generics, &fn_generics, span);
        let inline = f.modifiers.has(ModifierKind::Inline) || virtual_of.is_some();
        let unit = f.result.as_ref().is_none_or(|t| self.ty_of(t) == Ty::Unit);
        let restartable = !inline && unit;
        self.fun = FnState { kompozable: true, nullable_result: false, shared_result: None, result: None };
        self.enter_member(cx, &f.name.name, true);
        // (the object: the hidden function's first parameter)
        if let Some(r) = self.receivers.iter_mut().rev().find(|r| r.rust == "self") {
            r.rust = "__kz_this".into();
        }
        let this_ty = self.receivers.iter().rev().find(|r| r.rust == "__kz_this").map(|r| r.value.clone());
        self.declare("this", "__kz_this".into(), LocalKind::Param, this_ty.unwrap_or(Ty::named(&cx.owner)));
        self.in_async = false;
        self.inline_async = false;
        let mut params = Vec::new();
        let mut converts = Vec::new();
        for p in &f.params {
            let (tokens, convert) = self.param(p, restartable, inline);
            params.push(tokens);
            converts.extend(convert);
        }
        let ret = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => {
                let rt = self.rust_type(t, TypePos::Return);
                quote_spanned!(span=> -> #rt)
            }
            _ => quote!(),
        };
        let body = match &f.body {
            Some(FunctionBody::Block(b)) => self.fn_block(b, unit),
            Some(FunctionBody::Expr(e)) if unit => {
                let s = self.stmt_expr(e);
                quote!(#s;)
            }
            // ((stage 16) one giving a value, `fun label(): String = stringResource(…)`: its value)
            Some(FunctionBody::Expr(e)) => {
                let nullable = f.result.as_ref().is_some_and(|t| t.nullable);
                self.value_want(e, super::expr::Want { some: nullable, result: true, ..Default::default() })
            }
            None => {
                self.error(f.name.loc, "a function here needs a body");
                quote!()
            }
        };
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let lets = self.member_lets(cx, span).to_string().replace("self.", "__kz_this.");
        let lets: TokenStream = respan(lets.parse().unwrap_or_default(), span);
        let owner_ident = proc_macro2::Ident::new(&cx.owner, span);
        // (a trait's: its shared object, as Kotlin's values of it are)
        let owner = match virtual_of {
            Some(t) => {
                let t = proc_macro2::Ident::new(t, span);
                quote_spanned!(span=> ::std::rc::Rc<dyn #t #owner_args>)
            }
            None => quote_spanned!(span=> #owner_ident #owner_args),
        };
        let hidden = format_ident!("__kz_member_{}_{}", cx.owner, f.name.name, span = span);
        // ((stage 14 LISTS) a camelCase one — `fun toLayoutType(): NavigationSuiteType` of an enum — snake_case, as its
        // calls write it; a PascalCase one as written)
        let rust_name =
            if f.name.name.starts_with(char::is_uppercase) { f.name.name.clone() } else { snake(&f.name.name) };
        let name = self.name_ident(&rust_name, f.name.loc);
        let names: Vec<proc_macro2::Ident> =
            f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
        let vis = self.member_vis(&f.modifiers, f.loc);
        let attr = self.kompozable_attr(inline || !unit, span);
        let allow = allow_attr(span);
        let (recv, this) = if cx.shape == Shape::Enum {
            (quote_spanned!(span=> self), quote_spanned!(span=> self))
        } else {
            (quote_spanned!(span=> &self), quote_spanned!(span=> ::core::clone::Clone::clone(self)))
        };
        self.classes.side_items.extend(quote_spanned! {span=>
            #allow
            #attr
            #[doc(hidden)]
            #vis fn #hidden #hidden_generics (__kz_this: #owner, #(#params),*) #ret {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #lets
                #(#converts)*
                #body
            }
        });
        let mparams: Vec<TokenStream> = f
            .params
            .iter()
            .map(|p| {
                let saved = std::mem::take(&mut self.scopes);
                self.scopes = vec![HashMap::new()];
                let (t, _) = self.param(p, false, false);
                self.scopes = saved;
                t
            })
            .collect();
        if virtual_of.is_some() {
            let (tparams, tret) = self.trait_signature(f, cx);
            let ps: Vec<TokenStream> = tparams.iter().map(|(n, t)| quote_spanned!(span=> #n: #t)).collect();
            return (hidden, quote!(), Some((ps, tret, names)));
        }
        let method = quote_spanned! {span=>
            #[track_caller]
            #vis fn #name #fn_generics (#recv, #(#mparams),*) #ret {
                let __kz_receiver = #this;
                #rt::kompozable_block!(#kz_types { #hidden(__kz_receiver, #(#names = #names),*) })
            }
        };
        (hidden, method, None)
    }

    /// The modifiers a member function may have (a class's, an interface's, an open class's); the others are
    /// Kotlin's errors.
    pub(crate) fn check_member_fn_modifiers(&mut self, f: &Function) {
        for m in &f.modifiers.list {
            match m.kind {
                ModifierKind::Public
                | ModifierKind::Private
                | ModifierKind::Internal
                | ModifierKind::Suspend
                | ModifierKind::Inline
                | ModifierKind::Final
                | ModifierKind::Open
                | ModifierKind::Abstract
                | ModifierKind::Override
                // ((stage 14 WPB) see `operators`)
                | ModifierKind::Operator
                | ModifierKind::Infix
                // ((stage 16) `protected`: `member_vis`; `actual`: as written; `tailrec`: a loop, `tailrec`)
                | ModifierKind::Protected
                | ModifierKind::Actual
                | ModifierKind::Tailrec => {}
                ModifierKind::External => self.error(
                    m.loc,
                    "an `external` member function has no body KompozR can call (a JNI method's): a Rust function of \
                     the module is a top-level `external fun`",
                ),
                _ => not_applicable(self, m, "a member function"),
            }
        }
    }

    /// [`member_fn`](Self::member_fn), its body `given` where there is one (an enum class's `match` of its entries).
    pub(crate) fn member_fn_with(&mut self, f: &Function, cx: &MemberCx, given: Option<TokenStream>) -> TokenStream {
        let span = self.span(f.loc);
        // ((stage 16) its tail calls of itself a loop, `tailrec`)
        if f.modifiers.has(ModifierKind::Tailrec) {
            return self.member_fn_with(&super::tailrec::rewrite(f), cx, given);
        }
        self.check_member_fn_modifiers(f);
        if f.is_kompozable() {
            return self.composable_member(f, cx);
        }
        // ((stage 14 WPD) a member extension, `override fun SceneStrategyScope<T>.calculateScene(…)`: its receiver an
        // API type's value lent (`&SceneStrategyScope<T>`), the parameter `__kz_ext` before the others, the innermost
        // implicit receiver of its body)
        // ((stage 16) of the crate's class or a nullable type too: its value lent, `&Point`, `&Option<String>`)
        let ext = f.receiver.clone();
        // ((stage 16) a nullable one's `this`, smart-cast as a local: `this_name`)
        let nullable_ext = ext.as_ref().is_some_and(|r| r.nullable);
        let renamed;
        let f = if nullable_ext {
            renamed = super::this_name::renamed(f);
            &renamed
        } else {
            f
        };
        let suspend = f.is_suspend();
        // ((stage 14 M3NODE) an override of the API's method giving a boxed trait object Kotlin writes as an interface
        // its class is — `override fun create(…): DelegatableNode = Node(…)` of an `IndicationNodeFactory`, Rust's
        // `Box<dyn ModifierNode>` —: the API's type, the value boxed)
        let api_boxed = self.api_boxed_result(cx, f);
        let ret_text = api_boxed.clone().unwrap_or_else(|| self.member_ret_text(f, cx));
        let ret_ty = Ty::from_rust(&ret_text);
        let unit = ret_ty == Ty::Unit;
        self.fun = FnState {
            kompozable: false,
            nullable_result: ret_ty.is_nullable(),
            shared_result: None,
            result: Some(ret_ty.clone()),
        };
        self.enter_member(cx, &f.name.name, true);
        self.in_async = suspend;
        self.inline_async = false;
        self.collect_stars();
        let mut params = Vec::new();
        let mut converts = Vec::new();
        // ((stage 14 FINAL-T) the receiver lent, used by a lambda kept past the call — an object expression's
        // closures: a clone of it, `__kz___kz_ext`, `use_receiver`)
        let ext_owned: std::rc::Rc<std::cell::Cell<bool>> = Default::default();
        if let Some(r) = &ext {
            let rust_ty = self.rust_type(r, TypePos::Value);
            let name = r.simple_name().map(|n| owner_name(super::last_segment(&n))).unwrap_or_default();
            self.receivers.push(super::resolve::ImplicitReceiver {
                rust: "__kz_ext".into(),
                ty: name,
                value: self.ty_of(r),
                labels: vec![f.name.name.clone()],
                depth: 0,
                by_ref: true,
                by_mut: false,
                owned_used: ext_owned.clone(),
            });
            if nullable_ext {
                self.declare("this", "__kz_ext".into(), LocalKind::Param, self.ty_of(r));
            }
            let i = proc_macro2::Ident::new("__kz_ext", span);
            // ((stage 14 M3NODE) a drawing object Rust lends mutably, `override fun ContentDrawScope.draw()` of a
            // `DrawModifierNode`: `&mut`, as the trait's method takes it)
            if self.lent_mut(r) {
                if let Some(x) = self.receivers.last_mut() {
                    x.by_mut = true;
                }
                params.push(quote_spanned!(span=> #i: &mut #rust_ty));
            } else {
                params.push(quote_spanned!(span=> #i: &#rust_ty));
            }
        }
        for p in &f.params {
            let (tokens, convert) = self.param(p, false, false);
            params.push(tokens);
            converts.extend(convert);
        }
        let generics = self.fn_generics(f, span);
        let ret = match &f.result {
            _ if api_boxed.is_some() => {
                let rt: TokenStream = respan(ret_text.parse().unwrap_or_default(), span);
                quote_spanned!(span=> -> #rt)
            }
            Some(t) if self.ty_of(t) != Ty::Unit => {
                let rt = self.rust_type(t, TypePos::Return);
                quote_spanned!(span=> -> #rt)
            }
            Some(_) => quote!(),
            None => match &f.body {
                Some(FunctionBody::Expr(e)) if !unit => {
                    // (a generic type of the class's own type parameters, `Duo<B, A>`: as inference wrote it)
                    let written: Option<TokenStream> =
                        (!ret_text.contains('_') && ret_text != "()").then(|| ret_text.parse().ok()).flatten();
                    if ret_ty.is_vague()
                        && let Some(t) = written
                    {
                        let s = self.span(e.loc);
                        let t = respan(t, s);
                        quote_spanned!(s=> -> #t)
                    } else if ret_ty.is_vague() {
                        self.error(
                            f.name.loc,
                            format!(
                                "write `{}`'s return type: its expression's type isn't one KompozR can tell (`fun {}(…): Type = …`)",
                                f.name.name, f.name.name
                            ),
                        );
                        quote!()
                    } else {
                        let s = self.span(e.loc);
                        let t = self.rust_of_ty(&ret_ty, s);
                        quote_spanned!(s=> -> #t)
                    }
                }
                _ => quote!(),
            },
        };
        // ((stage 16 K6) its class's type parameters and its own, which an object expression in its body takes)
        let saved_generics = std::mem::take(&mut self.outer_generics);
        let owner = self.decl_of(&cx.owner).or_else(|| {
            self.classes.decls.iter().find(|d| d.info.members_trait().as_deref() == Some(cx.owner.as_str())).cloned()
        });
        if let Some(d) = owner {
            self.outer_generics = self.quiet(|g| g.class_type_params(&d, true, span));
        }
        if !f.type_params.is_empty() {
            let bounded = self.quiet(|g| g.fn_type_params(f, span));
            self.outer_generics.extend(f.type_params.iter().map(|p| p.name.name.clone()).zip(bounded));
        }
        let body = match (&f.body, given) {
            (_, Some(g)) => g,
            (Some(FunctionBody::Block(b)), None) => self.fn_block(b, unit),
            (Some(FunctionBody::Expr(e)), None) => {
                if unit {
                    let s = self.stmt_expr(e);
                    quote!(#s;)
                } else {
                    let want = super::expr::Want { some: ret_ty.is_nullable(), result: true, ..Default::default() };
                    self.value_want(e, want)
                }
            }
            (None, None) => {
                self.error(f.name.loc, "a function here needs a body");
                quote!()
            }
        };
        self.outer_generics = saved_generics;
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let companion = self.member_lets(cx, span);
        let vis = self.member_vis(&f.modifiers, f.loc);
        // ((stage 14 WPB) `toString` as `to_string_kt`; one of several overloads mangled)
        let rust_name = self.member_fn_rust(&cx.owner, f);
        self.record_rust_name(f.name.loc, &rust_name);
        let name = self.name_ident(&rust_name, f.name.loc);
        let recv = cx.receiver(span);
        let asyncness = if suspend { quote_spanned!(span=> async) } else { quote!() };
        // ((WPA-rest) an override's parameters it doesn't use: Kotlin says nothing of them)
        let unused = if super::hierarchy::is_override(&f.modifiers) && !f.params.is_empty() {
            let names = f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc));
            quote_spanned!(span=> let _ = (#(&#names,)*);)
        } else {
            quote!()
        };
        let owned = if ext_owned.get() {
            quote_spanned!(span=> let __kz___kz_ext = ::core::clone::Clone::clone(__kz_ext);)
        } else {
            quote!()
        };
        quote_spanned! {span=>
            #vis #asyncness fn #name #generics (#recv, #(#params),*) #ret {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #companion
                #(#converts)*
                #unused
                #owned
                #rt::named_args!(#kz_types { #body })
            }
        }
    }

    /// `let __kz_companion = CCompanion {};` where a companion's members are in scope.
    fn companion_let(&self, cx: &MemberCx, span: Span) -> TokenStream {
        match &cx.companion {
            Some(c) => {
                let ci = proc_macro2::Ident::new(c, span);
                quote_spanned!(span=> #[allow(unused_variables)] let __kz_companion = #ci {};)
            }
            None => quote!(),
        }
    }

    /// What a member's body starts with: the companion's value, an inner class's outer objects, a local class's
    /// captures.
    pub(crate) fn member_lets(&self, cx: &MemberCx, span: Span) -> TokenStream {
        let mut out = self.companion_let(cx, span);
        for o in &cx.outers {
            let v = proc_macro2::Ident::new(&o.var, span);
            let from: TokenStream = respan(o.from.parse().expect("a path"), span);
            out.extend(quote_spanned!(span=> #[allow(unused_variables)] let #v = #from;));
        }
        out.extend(self.capture_lets(&cx.owner, &cx.outers, span));
        out
    }

    /// The outer objects an inner class's members see (none for another class).
    pub(crate) fn outers_of(&self, info: &UserClass) -> Vec<Outer> {
        let mut out = Vec::new();
        let mut cur = info.clone();
        let mut from = "self.__kz_outer()".to_string();
        while let Some(o) = cur.inner.clone() {
            let Some(oc) = self.user_class_rust(&o).cloned() else { break };
            let var = if out.is_empty() { "__kz_outer".to_string() } else { format!("__kz_outer{}", out.len() + 1) };
            let label = oc.kotlin.rsplit('.').next().unwrap_or(&oc.kotlin).to_string();
            let args: Vec<Ty> = oc.type_params.iter().map(|t| Ty::named(t)).collect();
            out.push(Outer {
                var: var.clone(),
                from: from.clone(),
                ty: oc.rust.clone(),
                value: Ty::Named(oc.rust.clone(), args),
                label,
            });
            from = format!("{var}.__kz_outer()");
            cur = oc;
        }
        out
    }

    /// A secondary constructor: `C::__kz_ctorN(…)`, the primary constructor (`: this(…)`) then its body run on the
    /// object.
    fn secondary_ctor(&mut self, s: &SecondaryConstructor, cx: &MemberCx, class: &str, d: &ClassDecl) -> TokenStream {
        // ((stage 17 K7) its body gives the properties declared without a value theirs, as `init` blocks do)
        let outer = std::mem::replace(&mut self.control.initializing, true);
        let out = self.secondary_ctor_body(s, cx, class, d);
        self.control.initializing = outer;
        out
    }

    fn secondary_ctor_body(
        &mut self,
        s: &SecondaryConstructor,
        cx: &MemberCx,
        class: &str,
        d: &ClassDecl,
    ) -> TokenStream {
        let span = self.span(s.loc);
        let n = match self.classes.decls.iter().find(|d| d.info.rust == cx.owner).map(|d| &d.ast) {
            Some(ClassAst::Class(k)) => {
                k.body.members.iter().position(|m| matches!(m, Member::Constructor(x) if x.loc == s.loc)).unwrap_or(0)
            }
            _ => 0,
        };
        // ((stage 16) of a class without a primary constructor: its superclass's constructor (`: super(…)`, else
        // `super()`) on the object made empty, then the class's initializers, then its body — Kotlin's order)
        let decl = Some(d.clone());
        let no_primary =
            matches!(decl.as_ref().map(|d| &d.ast), Some(ClassAst::Class(k)) if k.primary_constructor.is_none());
        let to_super = s.delegation.as_ref().is_some_and(|d| d.to_super);
        if to_super && !no_primary {
            self.error(
                s.loc,
                "a class with a primary constructor is made by it: delegate to `this(…)` (Kotlin's rule)",
            );
            return quote!();
        }
        let super_path = no_primary && s.delegation.as_ref().is_none_or(|d| d.to_super);
        let owner = proc_macro2::Ident::new(&cx.owner, span);
        let ctor = format_ident!("__kz_ctor{n}", span = span);
        let body_fn = format_ident!("__kz_ctor_body{n}", span = span);
        // (the delegation's arguments: the parameters in scope, no object yet)
        self.fun = FnState::default();
        self.enter_member(cx, class, false);
        let mut params = Vec::new();
        let mut converts = Vec::new();
        let mut names = Vec::new();
        for p in &s.params {
            let (tokens, convert) = self.param(p, false, false);
            params.push(tokens);
            converts.extend(convert);
            names.push(self.name_ident(&snake(&p.name.name), p.name.loc));
        }
        let primary = Expr {
            kind: ExprKind::Call {
                callee: Box::new(Expr {
                    kind: ExprKind::Name(Ident { name: class.to_string(), backticked: false, loc: s.loc }),
                    loc: s.loc,
                }),
                type_args: Vec::new(),
                args: s.delegation.as_ref().map(|d| d.args.clone()).unwrap_or_default(),
                trailing_lambda: None,
            },
            loc: s.loc,
        };
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let mut super_fn = quote!();
        let made = if super_path {
            // (the superclass's part made by a hidden method of the object, its parameters in scope)
            let super_name = format_ident!("__kz_super{n}", span = span);
            let value_params: Vec<TokenStream> = s
                .params
                .iter()
                .map(|p| {
                    let i = ident(&snake(&p.name.name), span);
                    let t = p.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
                    quote_spanned!(span=> #i: #t)
                })
                .collect();
            self.enter_member(cx, class, true);
            for p in &s.params {
                let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
            }
            self.classes.super_args = Some(s.delegation.as_ref().map(|d| d.args.clone()).unwrap_or_default());
            let init = match &decl {
                Some(d) => self.super_init(d, quote_spanned!(span=> self), super::hierarchy::Place::Plain, span),
                None => quote!(),
            };
            self.classes.super_args = None;
            let lets = self.member_lets(cx, span);
            super_fn = quote_spanned! {span=>
                #[doc(hidden)]
                #[allow(unused_variables)]
                fn #super_name(&self, #(#value_params),*) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #rt::named_args!(#kz_types { #init })
                }
            };
            quote_spanned! {span=>
                #owner::__kz_new_with(|__kz_o: &#owner| __kz_o.#super_name(#(::core::clone::Clone::clone(&#names)),*))
            }
        } else {
            self.value(&primary)
        };
        let body = match &s.body {
            Some(b) => {
                let value_params: Vec<TokenStream> = s
                    .params
                    .iter()
                    .map(|p| {
                        let i = ident(&snake(&p.name.name), span);
                        let t = p.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
                        quote_spanned!(span=> #i: #t)
                    })
                    .collect();
                self.enter_member(cx, class, true);
                for p in &s.params {
                    let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                    self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
                }
                let b = self.fn_block(b, true);
                let companion = self.companion_let(cx, span);
                quote_spanned! {span=>
                    #[doc(hidden)]
                    fn #body_fn(&self, #(#value_params),*) {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        #companion
                        #rt::named_args!(#kz_types { #b })
                    }
                }
            }
            None => quote!(),
        };
        let call_body =
            if s.body.is_some() { quote_spanned!(span=> __kz_this.#body_fn(#(#names),*);) } else { quote!() };
        let vis = self.member_vis(&s.modifiers, s.loc);
        quote_spanned! {span=>
            #[doc(hidden)]
            #vis fn #ctor(#(#params),*) -> #owner {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #(#converts)*
                let __kz_this: #owner = #rt::named_args!(#kz_types #made);
                #call_body
                __kz_this
            }
            #super_fn
            #body
        }
    }

    /// A plain class: a reference to an object of cells (see the module's doc); an inner one's object holds its
    /// outer one, a subclass's its base class's part.
    pub(crate) fn plain_class_decl(&mut self, d: &ClassDecl) -> TokenStream {
        use super::hierarchy::Place;
        let ClassAst::Class(c) = &d.ast else { return quote!() };
        let c = &**c;
        let info = &d.info;
        let span = self.span(c.loc);
        if !self.check_class(d, c) {
            return quote!();
        }
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let vis = self.class_vis(&c.modifiers, c.loc);
        let name = proc_macro2::Ident::new(&info.rust, self.span(c.name.loc));
        let fields_ty = format_ident!("__Kz{}", info.rust, span = span);
        let allow = class_allow(span);
        let route_attrs = self.plain_route_attrs(c, span);
        let (g_decl, g_use, g_struct) = self.class_generics(d, span);
        let cx = MemberCx {
            owner: info.rust.clone(),
            shape: Shape::Plain,
            companion: info.companion.clone(),
            outers: self.outers_of(info),
        };
        let params: Vec<ConstructorParam> =
            c.primary_constructor.as_ref().map(|p| p.params.clone()).unwrap_or_default();
        self.fun = FnState::default();
        self.enter_member(&cx, &c.name.name, false);
        let mut ctor_params = Vec::new();
        let mut converts = Vec::new();
        let mut names = Vec::new();
        let mut value_params = Vec::new();
        for cp in &params {
            let (ts, convert) = self.param(&cp.param, false, false);
            ctor_params.push(ts);
            converts.extend(convert);
            converts.extend(self.closure_convert(&cp.param));
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            value_params.push(quote_spanned!(span=> #i: #t));
            names.push(i);
        }
        let mut fields = Vec::new();
        let mut empty = Vec::new();
        let mut getters = Vec::new();
        let mut init = Vec::new();
        // (an inner class's outer object: given to its constructor, held first)
        let outer = match &info.inner {
            Some(o) => {
                let oc = self.user_class_rust(o).cloned();
                let ot = proc_macro2::Ident::new(o, span);
                let og = oc.map(|oc| super::hierarchy::generic_use_names(&oc.type_params, span)).unwrap_or_default();
                fields.push(quote_spanned!(span=> #[doc(hidden)] pub __kz_outer: #ot #og));
                empty.push(quote_spanned!(span=> __kz_outer));
                getters.push(quote_spanned! {span=>
                    #[doc(hidden)]
                    pub fn __kz_outer(&self) -> #ot #og { ::core::clone::Clone::clone(&self.__kz_this.__kz_outer) }
                });
                Some(quote_spanned!(span=> __kz_outer: #ot #og))
            }
            None => None,
        };
        // (a subclass's base class's part)
        if let Some((f, e)) = self.super_field(d, Place::Plain, span) {
            fields.push(f);
            empty.push(e);
        }
        for (f, e) in self.delegate_fields(d, span) {
            fields.push(f);
            empty.push(e);
        }
        // ((stage 16 K3) a local class's captures, given where it is constructed)
        if let Some((f, e)) = self.env_field(&info.rust, false, span) {
            fields.push(f);
            empty.push(e);
        }
        // ((stage 16 K4) a class of `out`/`in` parameters: its identity, kept by an adapter of its variance)
        let adaptable = self.plain_adaptable(&info.rust);
        // ((stage 16 K5) an API interface Rust wants thread-safe among its supertypes (`Shape: Send + Sync`): its object
        // bound to the thread that made it, `kt::KtThreadBound` — see there why that and not thread-safe cells)
        let thread_bound = self.ancestors(d).iter().any(|a| match &a.kind {
            super::hierarchy::SuperKind::Api(t) => crate::index::thread_safe(t),
            super::hierarchy::SuperKind::Base(b) => crate::index::thread_safe(b.rust),
            _ => false,
        });
        if adaptable {
            fields.push(quote_spanned!(span=> #[doc(hidden)] pub __kz_id: ::core::cell::Cell<*const ()>));
            empty.push(quote_spanned!(span=> __kz_id: ::core::cell::Cell::new(::core::ptr::null())));
        }
        for cp in params.iter().filter(|cp| cp.property.is_some()) {
            let pspan = self.span(cp.param.loc);
            let i = self.name_ident(&snake(&cp.param.name.name), cp.param.name.loc);
            let t = cp.param.ty.as_ref().map(|t| self.rust_type(t, TypePos::Value)).unwrap_or_default();
            let fvis = self.member_vis(&cp.param.modifiers, cp.param.loc);
            let var = cp.property == Some(Mutability::Var);
            fields.push(self.cell_field(&i, &t, var, pspan));
            empty.push(self.cell_empty(&i, var, pspan));
            getters.push(self.cell_accessors(&i, &t, var, &fvis, quote_spanned!(pspan=> self.__kz_this), pspan));
            // (a value the body's initializers read too: a clone of it held)
            let copied = cp.param.ty.as_ref().is_some_and(|t| self.copied(&self.ty_of(t)));
            let v = if copied {
                quote_spanned!(pspan=> #i)
            } else {
                quote_spanned!(pspan=> ::core::clone::Clone::clone(&#i))
            };
            init.push(if var {
                quote_spanned!(pspan=> self.__kz_this.#i.set(#v);)
            } else {
                quote_spanned!(pspan=> self.__kz_this.#i.init(#v);)
            });
        }
        // The body in order: the base class's constructor, initializers and init blocks in `__kz_init`, the object
        // `self`.
        self.enter_member(&cx, &c.name.name, true);
        for cp in &params {
            let ty = cp.param.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
            // ((stage 14 FINAL-T) a function's: the shared closure `__kz_init` is given, `value_params`)
            let ty = match ty {
                Ty::Fun(mut f) => {
                    f.shared = true;
                    Ty::Fun(f)
                }
                t => t,
            };
            self.declare_at(&cp.param.name, snake(&cp.param.name.name), LocalKind::Param, ty);
        }
        // ((stage 16) without a primary constructor, made by secondary ones: the superclass's part theirs)
        let by_secondaries =
            c.primary_constructor.is_none() && c.body.members.iter().any(|m| matches!(m, Member::Constructor(_)));
        let super_init =
            if by_secondaries { quote!() } else { self.super_init(d, quote_spanned!(span=> self), Place::Plain, span) };
        // ((stage 14 WPB) an exception class: the message and cause its base is given, first)
        let overrides_to_string =
            c.body.members.iter().any(
                |m| matches!(m, Member::Decl(Decl::Function(f)) if f.name.name == "toString" && f.params.is_empty()),
            );
        let exception = match self.exception_class_parts(c, &info.rust, overrides_to_string, span) {
            Some(x) => Some(x),
            // ((WPA-rest) one deriving from the user's open exception class: its base part has them)
            None => self.exception_chain_parts(d, &info.rust, overrides_to_string, span),
        };
        if let Some(x) = &exception
            && !x.field.is_empty()
        {
            fields.push(x.field.clone());
            empty.push(x.empty.clone());
            init.insert(0, x.init.clone());
            getters.push(x.members.clone());
        }
        let mut methods = Vec::new();
        let mut own_to_string = false;
        let members = c.body.members.clone();
        let mut body_init = Vec::new();
        for m in &members {
            match m {
                Member::Init(b) => {
                    // ((stage 14 WPB) the object being made: a kept lambda holds it weakly, `capture`)
                    self.control.in_init = true;
                    self.control.initializing = true;
                    let s = self.braced(b, super::stmt::Tail::Unit);
                    self.control.initializing = false;
                    self.control.in_init = false;
                    body_init.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) => {
                    self.control.in_init = true;
                    self.control.initializing = true;
                    let made = self.cell_property(p, &cx, quote_spanned!(span=> self.__kz_this));
                    self.control.initializing = false;
                    self.control.in_init = false;
                    if let Some((f, e, g, i)) = made {
                        fields.push(f);
                        empty.push(e);
                        getters.push(g);
                        body_init.extend(i);
                    }
                }
                // ((stage 18) an override given its base's struct, of a class's too: the trait's method's)
                Member::Decl(Decl::Function(f)) if self.handler_override(&d.info.rust, f) => {}
                Member::Decl(Decl::Function(f)) => {
                    own_to_string |= f.name.name == "toString" && f.params.is_empty();
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    methods.push(self.member_fn(f, &cx));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Constructor(s) => {
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    methods.push(self.secondary_ctor(s, &cx, &c.name.name, d));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
            }
        }
        methods.extend(self.inner_ctors(info));
        // ((stage 14 WPB) a property of no field of its own: none)
        fields.retain(|f| !f.is_empty());
        empty.retain(|f| !f.is_empty());
        // ((stage 14 FINAL-T) type parameters none of its fields holds — `class Strategy<T : Any> : SceneStrategy<T>`,
        // its `T` its interface's —: Rust's marker of them) ((stage 16 K5) by the fields as written, a property of no
        // type written its initializer's: `val tag = "h"` holds none)
        let unheld: Vec<proc_macro2::Ident> = c
            .type_params
            .iter()
            .map(|t| t.name.name.as_str())
            .filter(|n| !fields.iter().any(|f| names_ident(f, n)))
            .map(|n| proc_macro2::Ident::new(n, span))
            .collect();
        if !unheld.is_empty() {
            fields.push(quote_spanned!(span=> #[doc(hidden)] pub __kz_types: ::core::marker::PhantomData<fn() -> (#(#unheld,)*)>));
            empty.push(quote_spanned!(span=> __kz_types: ::core::marker::PhantomData));
        }
        let lets = self.member_lets(&cx, span);
        // (the object's state as it is held: its cells, made empty)
        let (handle, made_state) = if thread_bound {
            (
                quote_spanned!(span=> #kt::KtThreadBound<::std::rc::Rc<#fields_ty #g_use>>),
                quote_spanned!(span=> #kt::KtThreadBound::new(::std::rc::Rc::new(#fields_ty { #(#empty),* }))),
            )
        } else {
            (
                quote_spanned!(span=> ::std::rc::Rc<#fields_ty #g_use>),
                quote_spanned!(span=> ::std::rc::Rc::new(#fields_ty { #(#empty),* })),
            )
        };
        let companion_const = self.companion_const(info, span);
        let kt_name = &c.name.name;
        // ((stage 17 K9) one a base class's `toString()` override is inherited by (an exception class's too): that)
        let inherited_to_string =
            if overrides_to_string { None } else { self.inherited_any_member(d, "toString", 0, false, span) };
        let display = if let Some(h) = &inherited_to_string {
            quote_spanned!(span=> __kz_out.push_str(&#h(self));)
        } else if let Some(x) = &exception {
            x.display.clone()
        } else if own_to_string {
            quote_spanned!(span=> __kz_out.push_str(&self.to_string_kt());)
        } else {
            quote_spanned!(span=> __kz_out.push_str(&#kt::default_to_string(#kt_name, ::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())))
        };
        let new_params: Vec<TokenStream> = outer.iter().cloned().chain(value_params.iter().cloned()).collect();
        let impls = self.class_impls(d, Place::Plain, &g_decl, &g_use);
        // (a ViewModel's object made by its store's factory: Kotlin's constructor taking nothing)
        let default_new = if names.is_empty() && outer.is_none() && self.derives_from(d, "ViewModel") {
            quote_spanned! {span=>
                #[doc(hidden)]
                #vis fn __kz_new_default() -> #name #g_use { #name::__kz_new() }
            }
        } else {
            quote!()
        };
        let view_model = if self.derives_from(d, "ViewModel") {
            quote_spanned! {span=>
                #allow
                impl #g_decl ViewModelRef for #name #g_use {
                    type Model = #name #g_use;
                    fn from_rc(model: ::std::rc::Rc<#name #g_use>) -> #name #g_use {
                        ::core::clone::Clone::clone(&*model)
                    }
                }
            }
        } else {
            quote!()
        };
        // ((stage 16 K3) Kotlin's names of its class, said as an object is made)
        let named = self.class_named(d, span);
        // ((stage 16) a secondary constructor's object: made empty, its superclass's part made by `made`, then the
        // class's initializers)
        let new_with = if by_secondaries && outer.is_none() {
            quote_spanned! {span=>
                #[doc(hidden)]
                #vis fn __kz_new_with(made: impl ::core::ops::FnOnce(&#name #g_use)) -> #name #g_use {
                    #named
                    let __kz_this = #name { __kz_this: #made_state };
                    made(&__kz_this);
                    __kz_this.__kz_init();
                    __kz_this
                }
            }
        } else {
            quote!()
        };
        let ctor_fn = if outer.is_some() || by_secondaries {
            quote!()
        } else if let Some(v) = self.callbacks_class_value(&d.info.rust) {
            // ((stage 18) of a base of the second kind: the base's struct made of the object, `From`)
            let v = self.rust_of_ty(&v, span);
            quote_spanned! {span=>
                #allow
                #[#rt::named(type)]
                #vis fn #name #g_decl (#(#ctor_params),*) -> #v {
                    #(#converts)*
                    <#v as ::core::convert::From<#name #g_use>>::from(#name::__kz_new(#(#names),*))
                }
            }
        } else {
            quote_spanned! {span=>
                #allow
                #[#rt::named(type)]
                #vis fn #name #g_decl (#(#ctor_params),*) -> #name #g_use {
                    #(#converts)*
                    #name::__kz_new(#(#names),*)
                }
            }
        };
        let exception_impls = exception.map(|x| x.impls);
        // ((stage 14 WPB) `equals`/`hashCode` overridden: Kotlin's `==` and hash are theirs, else the identity's;
        // (stage 16 K4) an adaptable class's its object's, `__kz_id`)
        // ((stage 17 K9) or a base class's it inherits)
        let id = if adaptable {
            quote_spanned!(span=> self.__kz_id())
        } else {
            quote_spanned!(span=> ::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
        };
        let (eq_body, hash_body) = if adaptable {
            self.equality_bodies(
                d,
                &c.body.members,
                (
                    quote_spanned!(span=> self.__kz_id() == other.__kz_id()),
                    quote_spanned!(span=> ::core::ptr::hash(self.__kz_id(), state)),
                ),
                false,
                span,
            )
        } else {
            self.equality_bodies(
                d,
                &c.body.members,
                (
                    quote_spanned!(span=> ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)),
                    quote_spanned!(span=> ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)),
                ),
                false,
                span,
            )
        };
        // ((stage 17 K9) its `hashCode()`: the identity's its address's, as its `Hash` and default text are)
        let hash_code =
            self.hash_code_body(d, &c.body.members, quote_spanned!(span=> #kt::identity_hash_code(#id)), false, span);
        // ((stage 16 K4) `__kz_as`: the adapter of its variance, an object of its class viewing this one's state)
        let adapter_methods = if adaptable {
            let base: Vec<TokenStream> =
                empty.iter().filter(|e| !e.to_string().starts_with("__kz_id")).cloned().collect();
            self.plain_adapter_parts(d, &base, span).map(|(_, _, m)| m).unwrap_or_default()
        } else {
            quote!()
        };
        // ((stage 17 K9) Kotlin's `Any.toString()`: the class's name and its `hashCode()` in hex — its own, inherited
        // or the identity's)
        let display = if !own_to_string && inherited_to_string.is_none() && exception_impls.is_none() {
            quote_spanned!(span=> __kz_out.push_str(&#kt::default_to_string_of(#kt_name, #kt::KtHashCode::kt_hash_code(self))))
        } else {
            display
        };
        quote_spanned! {span=>
            #exception_impls

            #allow
            #[doc(hidden)]
            #vis struct #fields_ty #g_struct { #(#fields),* }

            #allow
            #[derive(::core::clone::Clone)]
            #route_attrs
            #vis struct #name #g_struct { #[doc(hidden)] pub __kz_this: #handle }

            #ctor_fn

            #allow
            impl #g_decl #name #g_use {
                #[doc(hidden)]
                #vis fn __kz_new(#(#new_params),*) -> #name #g_use {
                    #named
                    let __kz_this = #name { __kz_this: #made_state };
                    __kz_this.__kz_init(#(#names),*);
                    __kz_this
                }
                #new_with
                #default_new
                #[doc(hidden)]
                #[allow(unused_variables)]
                fn __kz_init(&self, #(#value_params),*) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #lets
                    #super_init
                    #(#init)*
                    #rt::named_args!(#kz_types { #(#body_init)* })
                }
                #(#getters)*
                #companion_const
                #adapter_methods
            }

            #allow
            #[#rt::named]
            impl #g_decl #name #g_use {
                #(#methods)*
            }

            #allow
            impl #g_decl ::core::cmp::PartialEq for #name #g_use {
                fn eq(&self, other: &Self) -> bool {
                    #eq_body
                }
            }
            #allow
            impl #g_decl ::core::cmp::Eq for #name #g_use {}
            #allow
            impl #g_decl ::core::hash::Hash for #name #g_use {
                fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
                    #hash_body
                }
            }
            #allow
            impl #g_decl #kt::KtHashCode for #name #g_use {
                fn kt_hash_code(&self) -> i32 {
                    #hash_code
                }
            }
            #allow
            impl #g_decl #kt::KtToString for #name #g_use {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #display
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

            #impls
            #view_model
        }
    }

    /// Whether a class derives from a base class of the API (by its Kotlin name), directly or not.
    pub(crate) fn derives_from(&self, d: &ClassDecl, base: &str) -> bool {
        self.ancestors(d).iter().any(|a| matches!(&a.kind, super::hierarchy::SuperKind::Base(b) if b.kotlin == base))
    }
    pub(crate) fn cell_field(&self, i: &proc_macro2::Ident, t: &TokenStream, var: bool, span: Span) -> TokenStream {
        let kt = self.kt(span);
        if var { quote_spanned!(span=> #i: #kt::KtVar<#t>) } else { quote_spanned!(span=> #i: #kt::KtVal<#t>) }
    }

    pub(crate) fn cell_empty(&self, i: &proc_macro2::Ident, var: bool, span: Span) -> TokenStream {
        let kt = self.kt(span);
        if var { quote_spanned!(span=> #i: #kt::KtVar::new()) } else { quote_spanned!(span=> #i: #kt::KtVal::new()) }
    }

    /// A cell property's getter (and setter): `x()` reading `place.x`.
    fn cell_accessors(
        &self,
        i: &proc_macro2::Ident,
        t: &TokenStream,
        var: bool,
        vis: &TokenStream,
        place: TokenStream,
        span: Span,
    ) -> TokenStream {
        let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = span);
        let get = quote_spanned!(span=> #vis fn #i(&self) -> #t { #place.#i.get() });
        if var { quote_spanned!(span=> #get #vis fn #setter(&self, value: #t) { #place.#i.set(value) }) } else { get }
    }

    /// A body property of a class or object held in a cell: its field, its empty cell, its accessors, and its
    /// initialization (in `__kz_init`); a getter-only one a method.
    pub(crate) fn cell_property(
        &mut self,
        p: &Property,
        cx: &MemberCx,
        place: TokenStream,
    ) -> Option<(TokenStream, TokenStream, TokenStream, Option<TokenStream>)> {
        let Binding::Name(n) = &p.binding else {
            self.destructuring_member(p.loc);
            return None;
        };
        let pspan = self.span(p.loc);
        if p.getter.is_some() && matches!(p.init, PropertyInit::None) && p.setter.is_none() {
            let m = self.getter_member(p, cx);
            return Some((quote!(), quote!(), m, None));
        }
        // ((stage 14 WPB) by a delegate, with accessors, `lateinit`: `property`)
        if p.is_delegated() || p.getter.is_some() || p.setter.is_some() || p.modifiers.has(ModifierKind::Lateinit) {
            return self.member_special_property(p, cx, place);
        }
        // ((stage 17 K7) one its class's initializers give its value: an empty cell they set — a `val`'s through a
        // hidden setter that initializes it, once)
        if let PropertyInit::None = &p.init
            && self.classes.deferred.contains(&(cx.owner.clone(), n.name.clone()))
            && let Some(ty) = &p.ty
        {
            let t = self.rust_type(ty, TypePos::Value);
            let i = self.name_ident(&snake(&n.name), n.loc);
            let fvis = self.member_vis(&p.modifiers, p.loc);
            let field = self.cell_field(&i, &t, p.is_var(), pspan);
            let empty = self.cell_empty(&i, p.is_var(), pspan);
            let mut acc = self.cell_accessors(&i, &t, p.is_var(), &fvis, place.clone(), pspan);
            if !p.is_var() {
                let setter = format_ident!("set_{}", i.to_string().trim_start_matches("r#"), span = pspan);
                acc.extend(quote_spanned!(pspan=>
                    #[doc(hidden)]
                    fn #setter(&self, value: #t) { #place.#i.init(value) }
                ));
            }
            return Some((field, empty, acc, None));
        }
        let PropertyInit::Value(init) = &p.init else {
            self.error(n.loc, format!("`{}` needs a value", n.name));
            return None;
        };
        let ty = match &p.ty {
            Some(t) => self.ty_of(t),
            None => self.peek_ty(init),
        };
        let t = match &p.ty {
            Some(t) => self.rust_type(t, TypePos::Value),
            None if !ty.is_vague() => self.rust_of_ty(&ty, pspan),
            None => {
                self.error(n.loc, format!("write `{}`'s type: KompozR can't tell its value's type", n.name));
                return None;
            }
        };
        let i = self.name_ident(&snake(&n.name), n.loc);
        let var = p.is_var();
        let v = if let Some(v) = self.lambda_property_value(p, init) {
            v
        } else if ty.is_nullable() {
            self.expecting(init, &ty, |g| g.value_want(init, super::expr::Want { some: true, ..Default::default() }))
        } else {
            self.expecting(init, &ty, |g| g.value(init))
        };
        // ((stage 14 LISTS) a mutable collection held by a read-only type's property, a list by a view's)
        // ((stage 17 K7) and a class's value by its interface's — `val m: Mapper = run { object : Mapper { … } }`, the
        // object a local class —, as an assignment's)
        let from = self.peek_ty(init);
        let v = if p.ty.is_some() && !ty.is_nullable() {
            self.coerce(v, &from, &ty, pspan)
        } else {
            match self.collection_coerce(v, &from, &ty, pspan) {
                Ok(v) | Err(v) => v,
            }
        };
        let fvis = self.member_vis(&p.modifiers, p.loc);
        let field = self.cell_field(&i, &t, var, pspan);
        let empty = self.cell_empty(&i, var, pspan);
        let acc = self.cell_accessors(&i, &t, var, &fvis, place.clone(), pspan);
        let set =
            if var { quote_spanned!(pspan=> #place.#i.set(#v);) } else { quote_spanned!(pspan=> #place.#i.init(#v);) };
        Some((field, empty, acc, Some(set)))
    }

    /// An object declaration (or a companion): `struct O {}` and its members as methods, its state the thread's
    /// (made at its first use and kept: `&'static`), a base class's part in it.
    fn object(&mut self, o: &Object, d: &ClassDecl) -> TokenStream {
        use super::hierarchy::Place;
        let info = &d.info;
        let span = self.span(o.loc);
        for m in &o.modifiers.list {
            match m.kind {
                ModifierKind::Public
                | ModifierKind::Private
                | ModifierKind::Internal
                | ModifierKind::Data
                | ModifierKind::Companion
                // ((stage 16) `actual`: as written; `final`: what an object is anyway)
                | ModifierKind::Actual
                | ModifierKind::Final => {}
                // ((stage 16) a nested object's `protected`: the crate's, as a nested class's)
                ModifierKind::Protected if d.outer.is_some() => {}
                _ => not_applicable(self, m, if d.outer.is_some() { "a nested object" } else { "a top-level object" }),
            }
        }
        if self.supers_of(d).len() < o.supers.len() {
            for s in &o.supers {
                if s.ty.simple_name().is_none_or(|n| self.super_kind(&n).is_none()) {
                    self.error(
                        s.loc,
                        format!(
                            "`{}` isn't a class or interface KompozR knows",
                            s.ty.simple_name().unwrap_or_default()
                        ),
                    );
                }
            }
            return quote!();
        }
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        // ((stage 15 closing) a companion as visible as its class: a private class's `companion object CREATOR`)
        let outer_modifiers = match d.outer.as_ref().and_then(|r| self.decl_of(r)).map(|o| o.ast) {
            Some(ClassAst::Class(c)) if o.is_companion() && o.modifiers.visibility() == Visibility::Public => {
                Some(c.modifiers.clone())
            }
            _ => None,
        };
        let vis = self.class_vis(outer_modifiers.as_ref().unwrap_or(&o.modifiers), o.loc);
        let name = proc_macro2::Ident::new(&info.rust, self.span(o.name.as_ref().map_or(o.loc, |n| n.loc)));
        let fields_ty = format_ident!("__Kz{}", info.rust, span = span);
        let allow = class_allow(span);
        let route = self.route_derive(&o.annotations, span);
        let cx = MemberCx { owner: info.rust.clone(), shape: Shape::Object, companion: None, outers: Vec::new() };
        self.fun = FnState::default();
        self.enter_member(&cx, &info.rust, true);
        let place = quote_spanned!(span=> Self::__kz_state());
        let mut fields = Vec::new();
        let mut empty = Vec::new();
        let mut getters = Vec::new();
        let mut init = Vec::new();
        let mut methods = Vec::new();
        let mut own_to_string = false;
        if let Some((f, e)) = self.super_field(d, Place::Object, span) {
            fields.push(f);
            empty.push(e);
        }
        for (f, e) in self.delegate_fields(d, span) {
            fields.push(f);
            empty.push(e);
        }
        init.push(self.super_init(d, quote_spanned!(span=> self), Place::Object, span));
        for m in &o.body.members {
            match m {
                Member::Init(b) => {
                    self.control.initializing = true;
                    let s = self.braced(b, super::stmt::Tail::Unit);
                    self.control.initializing = false;
                    init.push(quote_spanned!(span=> #s));
                }
                Member::Decl(Decl::Property(p)) => {
                    self.control.initializing = true;
                    let made = self.cell_property(p, &cx, place.clone());
                    self.control.initializing = false;
                    if let Some((f, e, g, i)) = made {
                        fields.push(f);
                        empty.push(e);
                        getters.push(g);
                        init.extend(i);
                    }
                }
                // ((stage 14 FINAL-T) an override given its base's struct: the trait's method's, `callbacks`)
                Member::Decl(Decl::Function(f)) if self.handler_override(&d.info.rust, f) => {}
                Member::Decl(Decl::Function(f)) => {
                    own_to_string |= f.name.name == "toString" && f.params.is_empty();
                    let saved = std::mem::take(&mut self.scopes);
                    let saved_r = std::mem::take(&mut self.receivers);
                    methods.push(self.member_fn(f, &cx));
                    self.scopes = saved;
                    self.receivers = saved_r;
                }
                Member::Decl(Decl::Class(_) | Decl::Object(_) | Decl::TypeAlias(_)) => {}
                Member::Decl(Decl::Failed { .. }) => {}
                Member::Constructor(s) => {
                    self.error(s.loc, "an object has no constructors");
                }
            }
        }
        let fields: Vec<TokenStream> = fields.into_iter().filter(|f| !f.is_empty()).collect();
        let empty: Vec<TokenStream> = empty.into_iter().filter(|f| !f.is_empty()).collect();
        let shown = if info.shape == Shape::Companion {
            format!("{}$Companion", info.kotlin.rsplit_once('.').map_or("", |(o, _)| o))
        } else {
            info.kotlin.clone()
        };
        // ((stage 17 K9) a base class's `toString()` override: an object's, a data object's when it is `final`)
        let inherited_to_string =
            if own_to_string { None } else { self.inherited_any_member(d, "toString", 0, o.is_data(), span) };
        let display = if own_to_string {
            quote_spanned!(span=> __kz_out.push_str(&self.to_string_kt());)
        } else if let Some(h) = inherited_to_string {
            quote_spanned!(span=> __kz_out.push_str(&#h(self));)
        } else if o.is_data() {
            // (a data object's text: its own name)
            let own = shown.rsplit('.').next().unwrap_or(&shown).to_string();
            quote_spanned!(span=> __kz_out.push_str(#own);)
        } else {
            quote_spanned!(span=> __kz_out.push_str(&#kt::default_to_string_of(#shown, #kt::KtHashCode::kt_hash_code(self)));)
        };
        // ((stage 17 K9) its `hashCode()`: its override's, a base class's (a data object's of a `final` one), else the
        // identity's, its state's address)
        let hash_code = self.hash_code_body(
            d,
            &o.body.members,
            quote_spanned!(span=> #kt::identity_hash_code(Self::__kz_state() as *const #fields_ty as *const ())),
            o.is_data(),
            span,
        );
        let impls = self.class_impls(d, Place::Object, &quote!(), &quote!());
        let serializer = self.serializer_fn(&route, &vis, quote!(#allow impl #name), span);
        // ((stage 16 K5) read back from a saved state or a route as Kotlin's one object, first referenced so)
        let route = if route.is_empty() {
            route
        } else {
            quote_spanned!(span=> #route #[saveable(object = #name::__kz_object())] #[route(object = #name::__kz_object())])
        };
        // ((stage 16 K3) Kotlin's names of its class, said as its state is made; (stage 16 K5) made at the object's
        // first reference, `__kz_object()`: what the Kotlin syntax writes for its name, `object_value`)
        let object_named = self.class_named(d, span);
        quote_spanned! {span=>
            #allow
            #[doc(hidden)]
            #vis struct #fields_ty { #(#fields),* }

            #allow
            #[derive(::core::clone::Clone, ::core::marker::Copy, ::core::cmp::PartialEq, ::core::cmp::Eq, ::core::hash::Hash)]
            #route
            #vis struct #name {}

            #serializer

            #allow
            impl ::core::default::Default for #name {
                fn default() -> Self {
                    #name::__kz_object()
                }
            }

            #allow
            impl #name {
                #[doc(hidden)]
                #vis fn __kz_object() -> #name {
                    let _ = Self::__kz_state();
                    #name {}
                }
                #[doc(hidden)]
                fn __kz_state() -> &'static #fields_ty {
                    #kt::thread_local! {
                        static __KZ_STATE: #kt::KtSingleton<#fields_ty> = const { #kt::KtSingleton::new() };
                    }
                    __KZ_STATE.with(|s| s.get(|| #fields_ty { #(#empty),* }, |_| #name {}.__kz_init()))
                }
                #[doc(hidden)]
                fn __kz_init(&self) {
                    #[allow(unused_imports)]
                    use #kt::ext::*;
                    #object_named
                    #rt::named_args!(#kz_types { #(#init)* })
                }
                #(#getters)*
            }

            #allow
            #[#rt::named]
            impl #name {
                #(#methods)*
            }

            #allow
            impl #kt::KtHashCode for #name {
                fn kt_hash_code(&self) -> i32 {
                    #hash_code
                }
            }
            #allow
            impl #kt::KtToString for #name {
                fn kt_write(&self, __kz_out: &mut ::std::string::String) {
                    #display
                }
            }
            #allow
            impl ::core::fmt::Display for #name {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }
            #allow
            impl ::core::fmt::Debug for #name {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str(&#kt::KtToString::kt_to_string(self))
                }
            }

            #impls
        }
    }
    /// An enum class (see the module's doc): its entries' bodies are arms of its members' `match`es (an entry's
    /// override; the class's own member for the others), its interfaces implemented through them; its state, where
    /// it has some, a table of the entries' objects (`enum_state`).
    fn enum_class(&mut self, c: &Class, d: &ClassDecl) -> TokenStream {
        use super::hierarchy::Place;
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
                Some(super::hierarchy::SuperKind::Interface(_) | super::hierarchy::SuperKind::Api(_)) => {}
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
        for e in &c.enum_entries {
            let v = self.name_ident(&e.name.name, e.name.loc);
            let text = &e.name.name;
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
                    Member::Decl(Decl::Function(f)) if super::hierarchy::is_override(&f.modifiers) => {
                        entry_fns.entry((f.name.name.clone(), true)).or_default().push((e.name.clone(), (**f).clone()));
                    }
                    Member::Decl(Decl::Property(p)) if super::hierarchy::is_override(&p.modifiers) => {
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
                        let want = super::expr::Want { some: pty.is_nullable(), ..Default::default() };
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
            #vis enum #name { #(#variants),* }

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
    fn enum_member(&mut self, c: &Class, f: &Function, overrides: &[(Ident, Function)], cx: &MemberCx) -> TokenStream {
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
    fn enum_arm_body(&mut self, f: &Function, unit: bool, ret: &Ty) -> TokenStream {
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
                let want = super::expr::Want { some: ret.is_nullable(), result: true, ..Default::default() };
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

    /// `typealias N<T> = Type`: `pub type N<T> = Type;`.
    pub(crate) fn type_alias(&mut self, a: &TypeAlias) -> TokenStream {
        let span = self.span(a.loc);
        let vis = self.class_vis(&a.modifiers, a.loc);
        // ((stage 17 K12) of a name of Rust's prelude, `typealias Result = …`: `KtResult`, as a class of it is)
        let name = self.name_ident(&top_level_rust(&a.name.name), a.name.loc);
        let params: Vec<proc_macro2::Ident> =
            a.type_params.iter().map(|p| proc_macro2::Ident::new(&p.name.name, self.span(p.loc))).collect();
        // (written as it is, not through itself: an alias's own name isn't seen in its target)
        let t = self.rust_type(&a.ty, TypePos::Value);
        let allow = class_allow(span);
        let g = if params.is_empty() { quote!() } else { quote_spanned!(span=> <#(#params),*>) };
        quote_spanned!(span=> #allow #vis type #name #g = #t;)
    }
}

/// (stage 16) The error of a modifier Kotlin doesn't allow on `on` (`a top-level function`).
pub(crate) fn not_applicable(g: &mut Gen<'_, '_>, m: &Modifier, on: &str) {
    g.error(m.loc, format!("`{}` isn't allowed on {on} (Kotlin's rule)", m.kind.keyword()));
}

impl Gen<'_, '_> {
    /// An extension's receiver as the file's table names it (`Modifier`; (stage 16) a nullable type's `String?`, a
    /// function type's `Function`).
    pub(crate) fn receiver_owner(&self, r: &Type) -> Option<String> {
        let n = match &r.kind {
            TypeKind::Function(_) => "Function".to_string(),
            _ => self.value_owner(&r.simple_name()?),
        };
        Some(if r.nullable { format!("{n}?") } else { n })
    }

    /// (stage 17 K12) The owner name of the values of the type a Kotlin type's name `n` names ([`Ty::owner`] of
    /// them, which calls look an extension up by): [`Gen::type_owner`], an open class's objects' trait's
    /// (`Base` → `BaseOpen`).
    ///
    /// [`Ty::owner`]: super::resolve::Ty::owner
    pub(crate) fn value_owner(&self, n: &str) -> String {
        match self.user_class(n) {
            Some(c) => c.value_rust(),
            None => super::resolve::owner_name(super::last_segment(n)),
        }
    }

    /// (stage 17 K12) The owner name (the index's, a value's [`Ty::owner`](super::resolve::Ty::owner)) of the type a
    /// Kotlin type's name `n` names: a user's class by its Rust name (`Sized` → `KtSized`, `Outer.Inner` →
    /// `OuterInner`), else as the index names it (`Int` → `i32`).
    pub(crate) fn type_owner(&self, n: &str) -> String {
        match self.user_class(n) {
            Some(c) => c.rust.clone(),
            None => super::resolve::owner_name(super::last_segment(n)),
        }
    }
}

/// (stage 16) Two generic parameter lists as one (`<T: A>` and `<R>` → `<T: A, R>`), either may be empty.
pub(crate) fn merge_generics(a: &TokenStream, b: &TokenStream, span: Span) -> TokenStream {
    let inner = |g: &TokenStream| -> Option<TokenStream> {
        let tts: Vec<proc_macro2::TokenTree> = g.clone().into_iter().collect();
        (tts.len() >= 2).then(|| tts[1..tts.len() - 1].iter().cloned().collect())
    };
    match (inner(a), inner(b)) {
        (Some(x), Some(y)) => quote_spanned!(span=> <#x, #y>),
        (Some(_), None) => a.clone(),
        (None, Some(_)) => b.clone(),
        (None, None) => quote!(),
    }
}

/// (stage 16) The closure trait of a shared function's Rust type (`Rc<dyn Fn(A) -> R>` → `Fn(A) -> R`): what
/// follows its `dyn` up to its last `>`.
pub(crate) fn fn_bound(shared: &TokenStream) -> TokenStream {
    let tts: Vec<proc_macro2::TokenTree> = shared.clone().into_iter().collect();
    let start = tts.iter().position(|t| matches!(t, proc_macro2::TokenTree::Ident(i) if i == "dyn"));
    let end = tts.iter().rposition(|t| matches!(t, proc_macro2::TokenTree::Punct(p) if p.as_char() == '>'));
    match (start, end) {
        (Some(s), Some(e)) if s < e => tts[s + 1..e].iter().cloned().collect(),
        _ => shared.clone(),
    }
}

/// (stage 16) A declaration whose body is another's: `expect` (its `actual` one's), `external` (a Rust function of
/// the module, as Kotlin/JVM's is a native one).
pub(crate) fn bodiless(m: &Modifiers) -> bool {
    m.has(ModifierKind::Expect) || m.has(ModifierKind::External)
}

/// Whether a class is kotlin-parcelize's `@Parcelize` (its `Parcelable` members and saved value made of its
/// constructor's properties).
pub(crate) fn parcelized(c: &Class) -> bool {
    c.annotations.iter().any(|a| a.name.last().name == "Parcelize")
}

/// The lints a class's Rust keeps quiet: [`allow_attr`]'s, and dead code (what Kotlin gives every class of its
/// kind — `componentN`, `copy`, `entries`, `values()` — is there whether the program uses it or not).
pub(crate) fn class_allow(span: Span) -> TokenStream {
    let mut a = allow_attr(span);
    a.extend(quote_spanned!(span=> #[allow(dead_code)]));
    a
}

/// The translation with each `types(…)` list (what `named_args!`, `kompozable_block!` and `#[kompozable]` are told
/// of the user's classes) naming only the classes the code it is given names: the list is what the macros need to
/// rewrite those classes' calls, and the generator writes every class it knows at each place.
pub(crate) fn trim_types(ts: TokenStream) -> TokenStream {
    use proc_macro2::{Delimiter, Group, TokenTree};
    use std::collections::HashSet;
    fn idents(ts: &TokenStream, out: &mut HashSet<String>) {
        for t in ts.clone() {
            match t {
                TokenTree::Ident(i) => {
                    out.insert(i.to_string());
                }
                TokenTree::Group(g) => idents(&g.stream(), out),
                _ => {}
            }
        }
    }
    /// `types(A(r), B(rd), dyn C<_, _>(d))` kept to the entries `used` names.
    fn filtered(list: &Group, used: &HashSet<String>) -> Option<TokenTree> {
        let mut kept = Vec::new();
        let mut entry: Vec<TokenTree> = Vec::new();
        let flush = |entry: &mut Vec<TokenTree>, kept: &mut Vec<TokenStream>| {
            // (an entry's name: after the `dyn` of a function named as its interface)
            let name = entry.iter().find(|t| !matches!(t, TokenTree::Ident(i) if i == "dyn"));
            if let Some(TokenTree::Ident(i)) = name
                && used.contains(&i.to_string())
            {
                kept.push(entry.iter().cloned().collect());
            }
            entry.clear();
        };
        // (the commas between a generic interface's `<_, _>` aren't the list's)
        let mut angles = 0usize;
        for t in list.stream() {
            match &t {
                TokenTree::Punct(p) if p.as_char() == ',' && angles == 0 => flush(&mut entry, &mut kept),
                TokenTree::Punct(p) if p.as_char() == '<' => {
                    angles += 1;
                    entry.push(t);
                }
                TokenTree::Punct(p) if p.as_char() == '>' => {
                    angles = angles.saturating_sub(1);
                    entry.push(t);
                }
                _ => entry.push(t),
            }
        }
        flush(&mut entry, &mut kept);
        if kept.is_empty() {
            return None;
        }
        let mut g = Group::new(Delimiter::Parenthesis, quote!(#(#kept),*));
        g.set_span(list.span());
        Some(TokenTree::Group(g))
    }
    fn walk(ts: TokenStream) -> TokenStream {
        let tokens: Vec<TokenTree> = ts.into_iter().collect();
        let mut out: Vec<TokenTree> = Vec::new();
        let mut k = 0;
        while k < tokens.len() {
            let t = tokens[k].clone();
            match t {
                TokenTree::Group(g) => {
                    let inner: Vec<TokenTree> = walk(g.stream()).into_iter().collect();
                    // (`types(…), rest`: a macro's own list, of what the rest names)
                    let inner = match inner.as_slice() {
                        [TokenTree::Ident(i), TokenTree::Group(list), rest @ ..]
                            if i == "types"
                                && list.delimiter() == Delimiter::Parenthesis
                                && matches!(rest.first(), Some(TokenTree::Punct(p)) if p.as_char() == ',') =>
                        {
                            let mut used = HashSet::new();
                            idents(&rest.iter().cloned().collect(), &mut used);
                            match filtered(list, &used) {
                                Some(l) => {
                                    [TokenTree::Ident(i.clone()), l].into_iter().chain(rest.iter().cloned()).collect()
                                }
                                // (none left: the list and its comma go)
                                None => rest.iter().skip(1).cloned().collect::<Vec<_>>(),
                            }
                        }
                        _ => inner,
                    };
                    let mut ng = Group::new(g.delimiter(), inner.into_iter().collect());
                    ng.set_span(g.span());
                    out.push(TokenTree::Group(ng));
                }
                t => out.push(t),
            }
            k += 1;
        }
        // (`#[…kompozable(types(…), …)]` of the item after it: trimmed to what that item names)
        let mut k = 0;
        while k + 1 < out.len() {
            if let (TokenTree::Punct(p), TokenTree::Group(attr)) = (&out[k], &out[k + 1])
                && p.as_char() == '#'
                && attr.delimiter() == Delimiter::Bracket
            {
                let a: Vec<TokenTree> = attr.stream().into_iter().collect();
                if let Some(pos) = a.iter().position(|t| matches!(t, TokenTree::Ident(i) if i == "kompozable"))
                    && let Some(TokenTree::Group(opts)) = a.get(pos + 1)
                    && opts.delimiter() == Delimiter::Parenthesis
                {
                    // (the item: up to its body)
                    let mut used = HashSet::new();
                    for t in &out[k + 2..] {
                        idents(&TokenStream::from(t.clone()), &mut used);
                        if matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace) {
                            break;
                        }
                    }
                    let o: Vec<TokenTree> = opts.stream().into_iter().collect();
                    let mut no: Vec<TokenTree> = Vec::new();
                    let mut j = 0;
                    while j < o.len() {
                        match (&o[j], o.get(j + 1)) {
                            (TokenTree::Ident(i), Some(TokenTree::Group(list))) if i == "types" => {
                                if let Some(l) = filtered(list, &used) {
                                    no.push(o[j].clone());
                                    no.push(l);
                                } else if no
                                    .last()
                                    .is_some_and(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ','))
                                {
                                    no.pop();
                                } else if matches!(o.get(j + 2), Some(TokenTree::Punct(p)) if p.as_char() == ',') {
                                    j += 1;
                                }
                                j += 2;
                            }
                            _ => {
                                no.push(o[j].clone());
                                j += 1;
                            }
                        }
                    }
                    let mut new_a: Vec<TokenTree> = a[..=pos].to_vec();
                    if !no.is_empty() {
                        let mut g = Group::new(Delimiter::Parenthesis, no.into_iter().collect());
                        g.set_span(opts.span());
                        new_a.push(TokenTree::Group(g));
                    }
                    new_a.extend(a[pos + 2..].iter().cloned());
                    let mut ng = Group::new(Delimiter::Bracket, new_a.into_iter().collect());
                    ng.set_span(attr.span());
                    out[k + 1] = TokenTree::Group(ng);
                }
            }
            k += 1;
        }
        out.into_iter().collect()
    }
    walk(ts)
}

/// The Rust name of an enum entry's own function (`__kz_plus_twice`).
fn entry_own_name(entry: &str, name: &str) -> String {
    format!("__kz_{}_{}", entry.to_lowercase(), snake(name))
}

/// (stage 16) What `d` has that may declare local classes — a function, an accessor, a class's (an object's) members,
/// init blocks and constructors —, each with its name, its place and the declarations of its blocks (`stmt`'s
/// `local_decls`).
/// (stage 16 K6) The type parameters (and `where` bounds) each place of `d` that may declare local classes sees — a
/// function's, its class's, the functions' and classes' it is local to —, by the key `local_hosts` gives the place.
fn generic_scopes(d: &Decl, outer: &[TypeParam], out: &mut HashMap<usize, (Vec<TypeParam>, Vec<TypeConstraint>)>) {
    fn with(outer: &[TypeParam], own: &[TypeParam]) -> Vec<TypeParam> {
        let mut all: Vec<TypeParam> =
            outer.iter().filter(|p| !own.iter().any(|q| q.name.name == p.name.name)).cloned().collect();
        all.extend(own.iter().cloned());
        all
    }
    fn insert(
        out: &mut HashMap<usize, (Vec<TypeParam>, Vec<TypeConstraint>)>,
        key: usize,
        params: &[TypeParam],
        constraints: &[TypeConstraint],
    ) {
        if !params.is_empty() {
            out.insert(key, (params.to_vec(), constraints.to_vec()));
        }
    }
    match d {
        Decl::Function(f) => {
            let params = with(outer, &f.type_params);
            insert(out, f.loc.start.offset, &params, &f.constraints);
            for l in super::stmt::body_local_decls(f.body.as_ref()) {
                generic_scopes(&l, &params, out);
            }
        }
        Decl::Property(p) => {
            let params = with(outer, &p.type_params);
            insert(out, p.loc.start.offset, &params, &p.constraints);
            let mut decls = Vec::new();
            for a in [&p.getter, &p.setter].into_iter().flatten() {
                decls.extend(super::stmt::body_local_decls(a.body.as_ref()));
            }
            if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                super::stmt::expr_local_decls(e, &mut decls);
            }
            for l in decls {
                generic_scopes(&l, &params, out);
            }
        }
        Decl::Class(_) | Decl::Object(_) => {
            let (own, body, inner) = match d {
                Decl::Class(c) => (c.type_params.as_slice(), &c.body, c.is_inner()),
                Decl::Object(o) => (&[][..], &o.body, false),
                _ => return,
            };
            let params = with(outer, own);
            for m in &body.members {
                match m {
                    // (a nested class sees no type parameter of its outer class; an inner one does)
                    Member::Decl(d @ (Decl::Class(_) | Decl::Object(_))) => {
                        let nested_inner = matches!(d, Decl::Class(c) if c.is_inner()) || inner;
                        generic_scopes(d, if nested_inner { &params } else { &[] }, out);
                    }
                    Member::Decl(d) => generic_scopes(d, &params, out),
                    Member::Init(b) => {
                        insert(out, b.loc.start.offset, &params, &[]);
                        let mut decls = Vec::new();
                        super::stmt::local_decls(b, &mut decls);
                        for l in decls {
                            generic_scopes(&l, &params, out);
                        }
                    }
                    Member::Constructor(c) => {
                        insert(out, c.loc.start.offset, &params, &[]);
                        let mut decls = Vec::new();
                        if let Some(b) = &c.body {
                            super::stmt::local_decls(b, &mut decls);
                        }
                        for l in decls {
                            generic_scopes(&l, &params, out);
                        }
                    }
                }
            }
        }
        Decl::TypeAlias(_) | Decl::Failed { .. } => {}
    }
}

fn local_hosts(d: &Decl, hosts: &mut Vec<(String, usize, Vec<Decl>)>) {
    let mut push = |name: String, key: usize, decls: Vec<Decl>| {
        if !decls.is_empty() {
            hosts.push((name, key, decls));
        }
    };
    match d {
        Decl::Function(f) => {
            push(f.name.name.clone(), f.loc.start.offset, super::stmt::body_local_decls(f.body.as_ref()))
        }
        Decl::Property(p) => {
            let Binding::Name(n) = &p.binding else { return };
            let mut decls = Vec::new();
            for a in [&p.getter, &p.setter].into_iter().flatten() {
                decls.extend(super::stmt::body_local_decls(a.body.as_ref()));
            }
            if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                super::stmt::expr_local_decls(e, &mut decls);
            }
            push(n.name.clone(), p.loc.start.offset, decls);
        }
        Decl::Class(_) | Decl::Object(_) => {
            let (name, body) = match d {
                Decl::Class(c) => (c.name.name.clone(), &c.body),
                Decl::Object(o) => (o.name.as_ref().map_or("Companion".to_string(), |n| n.name.clone()), &o.body),
                _ => return,
            };
            for m in &body.members {
                match m {
                    Member::Decl(d) => local_hosts(d, hosts),
                    Member::Init(b) => {
                        let mut decls = Vec::new();
                        super::stmt::local_decls(b, &mut decls);
                        if !decls.is_empty() {
                            hosts.push((format!("{name}Init"), b.loc.start.offset, decls));
                        }
                    }
                    Member::Constructor(c) => {
                        let mut decls = Vec::new();
                        if let Some(b) = &c.body {
                            super::stmt::local_decls(b, &mut decls);
                        }
                        if !decls.is_empty() {
                            hosts.push((format!("{name}Constructor"), c.loc.start.offset, decls));
                        }
                    }
                }
            }
        }
        Decl::TypeAlias(_) | Decl::Failed { .. } => {}
    }
}

pub(crate) fn class_loc(a: &ClassAst) -> Loc {
    match a {
        ClassAst::Class(c) => c.loc,
        ClassAst::Object(o) => o.loc,
    }
}

/// `t` with the type parameters `binds` names replaced.
pub(crate) fn substitute(t: &Type, binds: &HashMap<String, Type>) -> Type {
    let mut out = t.clone();
    match &mut out.kind {
        TypeKind::Named(segs) => {
            if let [seg] = segs.as_slice()
                && seg.args.is_empty()
                && let Some(b) = binds.get(&seg.name.name)
            {
                let mut b = b.clone();
                b.nullable |= t.nullable;
                return b;
            }
            for s in segs.iter_mut() {
                for a in s.args.iter_mut() {
                    if let TypeArg::Type { ty, .. } = a {
                        *ty = substitute(ty, binds);
                    }
                }
            }
        }
        TypeKind::Function(f) => {
            if let Some(r) = &mut f.receiver {
                **r = substitute(r, binds);
            }
            for p in f.params.iter_mut() {
                p.ty = substitute(&p.ty, binds);
            }
            *f.result = substitute(&f.result, binds);
        }
        TypeKind::Error => {}
    }
    out
}

/// Whether an object expression's body has more than overriding functions and values (what `object_expr` makes
/// closures and values of): members of its own (its value's type shows them), state, an `init` block, suspending
/// functions — a class's.
fn has_own_members(body: &ClassBody) -> bool {
    body.members.iter().any(|m| match m {
        Member::Decl(Decl::Function(f)) => {
            !super::hierarchy::is_override(&f.modifiers)
                || f.is_suspend()
                || !f.type_params.is_empty()
                || f.receiver.is_some()
        }
        Member::Decl(Decl::Property(p)) => {
            !super::hierarchy::is_override(&p.modifiers) || p.is_var() || !matches!(p.init, PropertyInit::Value(_))
        }
        Member::Init(_) => true,
        _ => false,
    })
}

/// Whether a constructor's parameter is serialized by a serializer of its own: `@Serializable(with = S::class)` on
/// it or on a type in its type (`List<@Serializable(with = HatSerializer::class) Hat>`).
fn custom_serializer(p: &Param) -> bool {
    fn with(a: &[Annotation]) -> bool {
        a.iter().any(|a| {
            a.name.last().name == "Serializable"
                && a.args
                    .as_deref()
                    .is_some_and(|args| args.iter().any(|x| x.name.as_ref().is_some_and(|n| n.name == "with")))
        })
    }
    fn in_type(t: &Type) -> bool {
        with(&t.annotations)
            || match &t.kind {
                TypeKind::Named(segs) => segs.iter().flat_map(|s| &s.args).any(|a| match a {
                    TypeArg::Type { ty, .. } => in_type(ty),
                    TypeArg::Star(_) => false,
                }),
                _ => false,
            }
    }
    with(&p.annotations) || p.ty.as_ref().is_some_and(in_type)
}

/// (stage 16 K3) What holds object expressions (`find_locals`): a function, an accessor, an initializer, an init block,
/// a constructor — its local classes' name prefix and key (as `local_hosts` gives them), its bodies, and the names of
/// its locals (parameters, `val`s and `var`s, local functions, lambdas' parameters: what an object in it may use).
#[derive(Clone)]
struct ObjectHost {
    name: String,
    key: usize,
    exprs: Vec<Expr>,
    blocks: Vec<Block>,
    locals: Vec<String>,
}

impl ObjectHost {
    fn function(f: &Function) -> ObjectHost {
        let mut h = ObjectHost {
            name: f.name.name.clone(),
            key: f.loc.start.offset,
            exprs: f.params.iter().filter_map(|p| p.default.clone()).collect(),
            blocks: Vec::new(),
            locals: f.params.iter().map(|p| p.name.name.clone()).collect(),
        };
        h.add_body(f.body.as_ref());
        h.find_locals();
        h
    }

    fn property(p: &Property) -> Option<ObjectHost> {
        let Binding::Name(n) = &p.binding else { return None };
        let mut h = ObjectHost {
            name: n.name.clone(),
            key: p.loc.start.offset,
            exprs: Vec::new(),
            blocks: Vec::new(),
            locals: Vec::new(),
        };
        if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
            h.exprs.push(e.clone());
        }
        for a in [&p.getter, &p.setter].into_iter().flatten() {
            h.add_body(a.body.as_ref());
        }
        h.find_locals();
        Some(h)
    }

    /// The hosts of a class's members.
    fn members(d: &ClassDecl) -> Vec<ObjectHost> {
        let (name, body) = match &d.ast {
            ClassAst::Class(c) => (c.name.name.clone(), &c.body),
            ClassAst::Object(o) => (o.name.as_ref().map_or_else(|| d.info.rust.clone(), |n| n.name.clone()), &o.body),
        };
        let mut out = Vec::new();
        for m in &body.members {
            match m {
                Member::Decl(Decl::Function(f)) => out.push(ObjectHost::function(f)),
                Member::Decl(Decl::Property(p)) => out.extend(ObjectHost::property(p)),
                Member::Init(b) => {
                    let mut h = ObjectHost {
                        name: format!("{name}Init"),
                        key: b.loc.start.offset,
                        exprs: Vec::new(),
                        blocks: vec![b.clone()],
                        locals: Vec::new(),
                    };
                    h.find_locals();
                    out.push(h);
                }
                Member::Constructor(c) => {
                    let mut h = ObjectHost {
                        name: format!("{name}Constructor"),
                        key: c.loc.start.offset,
                        exprs: c.delegation.iter().flat_map(|d| d.args.iter().map(|a| a.value.clone())).collect(),
                        blocks: c.body.iter().cloned().collect(),
                        locals: c.params.iter().map(|p| p.name.name.clone()).collect(),
                    };
                    h.find_locals();
                    out.push(h);
                }
                _ => {}
            }
        }
        out
    }

    fn add_body(&mut self, b: Option<&FunctionBody>) {
        match b {
            Some(FunctionBody::Block(b)) => self.blocks.push(b.clone()),
            Some(FunctionBody::Expr(e)) => self.exprs.push(e.clone()),
            None => {}
        }
    }

    fn walk(&self, f: &mut impl FnMut(&Expr)) {
        for e in &self.exprs {
            super::generics::walk_expr(e, f);
        }
        for b in &self.blocks {
            super::generics::walk_block(b, f);
        }
    }

    /// Its locals' names, added to its parameters'.
    fn find_locals(&mut self) {
        fn block(b: &Block, out: &mut Vec<String>) {
            for s in &b.stmts {
                match &s.kind {
                    StmtKind::Decl(Decl::Property(p)) => match &p.binding {
                        Binding::Name(n) => out.push(n.name.clone()),
                        Binding::Destructure(es) => out.extend(es.iter().map(|e| e.name.name.clone())),
                    },
                    StmtKind::Decl(Decl::Function(g)) => out.push(g.name.name.clone()),
                    StmtKind::For { body, .. } | StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } => {
                        block(body, out)
                    }
                    _ => {}
                }
            }
        }
        let mut out = std::mem::take(&mut self.locals);
        for b in &self.blocks {
            block(b, &mut out);
        }
        self.walk(&mut |e| match &e.kind {
            ExprKind::Lambda(l) => {
                block(&l.body, &mut out);
                match &l.params {
                    None => out.push("it".into()),
                    Some(ps) => out.extend(ps.iter().flat_map(|p| binding_names(&p.binding))),
                }
            }
            ExprKind::If { then, otherwise, .. } => {
                block(then, &mut out);
                if let Some(o) = otherwise {
                    block(o, &mut out);
                }
            }
            _ => {}
        });
        // (a `for` loop's variables)
        out.extend(self.blocks.iter().flat_map(for_vars));
        self.locals = out;
    }

    /// Its object expressions (not those inside them).
    fn objects(&self) -> Vec<(Vec<SuperType>, ClassBody, Loc)> {
        let mut out = Vec::new();
        self.walk(&mut |e| {
            if let ExprKind::Object { supers, body } = &e.kind {
                out.push((supers.clone(), body.clone(), e.loc));
            }
        });
        out
    }

    /// Whether the members of its own of the object at `loc` are used from outside it (`x.refresh()`).
    fn uses_members_of(&self, body: &ClassBody, loc: Loc) -> bool {
        let own: Vec<&str> = body
            .members
            .iter()
            .filter_map(|m| match m {
                Member::Decl(Decl::Function(f)) if !super::hierarchy::is_override(&f.modifiers) => {
                    Some(f.name.name.as_str())
                }
                Member::Decl(Decl::Property(p)) if !super::hierarchy::is_override(&p.modifiers) => match &p.binding {
                    Binding::Name(n) => Some(n.name.as_str()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let mut used = false;
        self.walk(&mut |e| {
            if let ExprKind::Member { name, .. } = &e.kind
                && own.contains(&name.name.as_str())
                && !(e.loc.start.offset >= loc.start.offset && e.loc.end.offset <= loc.end.offset)
            {
                used = true;
            }
        });
        used
    }
}

/// (stage 16 K3) Whether the API has a type of the Kotlin name (an interface it holds as a trait object, a type with
/// members, a base class).
fn api_type(kotlin: &str) -> bool {
    super::resolve::trait_object(kotlin).is_some()
        || index::base(kotlin).is_some()
        || index::ITEMS.iter().any(|i| i.owner == kotlin && !i.krate.is_empty())
}

/// The names a binding declares.
fn binding_names(b: &Binding) -> Vec<String> {
    match b {
        Binding::Name(n) => vec![n.name.clone()],
        Binding::Destructure(es) => es.iter().map(|e| e.name.name.clone()).collect(),
    }
}

/// The variables of a block's `for` loops (and those nested in its statements).
fn for_vars(b: &Block) -> Vec<String> {
    let mut out = Vec::new();
    for s in &b.stmts {
        if let StmtKind::For { binding, body, .. } = &s.kind {
            out.extend(binding_names(binding));
            out.extend(for_vars(body));
        }
    }
    out
}

/// Whether an object expression's members use any of `names`.
fn uses_names(body: &ClassBody, names: &[String]) -> bool {
    let mut used = false;
    let mut look = |e: &Expr| {
        if let ExprKind::Name(n) = &e.kind {
            used |= names.contains(&n.name);
        }
    };
    for m in &body.members {
        match m {
            Member::Decl(Decl::Function(g)) => super::generics::walk_body(g.body.as_ref(), &mut look),
            Member::Decl(Decl::Property(p)) => {
                if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                    super::generics::walk_expr(e, &mut look);
                }
                for a in [&p.getter, &p.setter].into_iter().flatten() {
                    super::generics::walk_body(a.body.as_ref(), &mut look);
                }
            }
            Member::Init(b) => super::generics::walk_block(b, &mut look),
            _ => {}
        }
    }
    used
}

/// (stage 16 K5) Whether tokens name the identifier `name` anywhere in them (a field's type naming a type parameter).
fn names_ident(ts: &TokenStream, name: &str) -> bool {
    ts.clone().into_iter().any(|t| match t {
        proc_macro2::TokenTree::Ident(i) => i == name,
        proc_macro2::TokenTree::Group(g) => names_ident(&g.stream(), name),
        _ => false,
    })
}
