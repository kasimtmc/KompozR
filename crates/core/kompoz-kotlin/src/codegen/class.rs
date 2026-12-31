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
mod collect;
mod data;
mod decl;
mod enum_class;
mod enum_state;
pub(crate) mod ext_property;
// (stage 20) `@Serializable` classes as kompoz-json's typed JSON
mod json;
mod members;
mod object;
mod plain;
pub(crate) mod rewrite;
mod serial;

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
        // ((updater) a class nested in the class being written, or in one around it: Kotlin's scopes, the innermost
        // first — `Entry` in `Rack` is `Rack.Entry` though `Catalog.Entry` has that name too)
        if !kotlin.contains('.')
            && let Some(c) = self.scoped_nested(kotlin)
        {
            return Some(c);
        }
        let rust = self.classes.names.get(kotlin)?;
        self.classes.classes.get(rust)
    }

    /// (updater) The user's nested class a one-segment name is in the class being written ([`Gen::class_scope`]).
    fn scoped_nested(&self, name: &str) -> Option<&UserClass> {
        self.class_scope.iter().find_map(|q| {
            let rust = self.classes.names.get(&format!("{q}.{name}"))?;
            self.classes.classes.get(rust)
        })
    }

    /// (updater) Puts the scopes of the user's class `d` in [`Gen::class_scope`] (what was there returned, to be put
    /// back): Kotlin's qualified names of the class, of its supertypes the user declares (theirs too, upward), then
    /// of each class around it and its supertypes, the innermost first — where a one-segment name is a nested
    /// class before it is any other type of that name.
    pub(crate) fn enter_class_scope(&mut self, d: &ClassDecl) -> Vec<String> {
        let decl = |rust: &str| self.classes.decls.iter().find(|d| d.info.rust == rust);
        let mut scopes: Vec<String> = Vec::new();
        let mut at = Some(d);
        while let Some(d) = at {
            if !scopes.contains(&d.info.kotlin) {
                scopes.push(d.info.kotlin.clone());
            }
            let mut supers = vec![d];
            while let Some(s) = supers.pop() {
                for q in self.declared_supers(s) {
                    if !scopes.contains(&q.info.kotlin) {
                        scopes.push(q.info.kotlin.clone());
                        supers.push(q);
                    }
                }
            }
            at = d.outer.as_deref().and_then(decl);
        }
        std::mem::replace(&mut self.class_scope, scopes)
    }

    /// (updater) The user's classes a declaration's supertypes are, by their names as written where it is (the
    /// classes around it, then the top level): not through [`Gen::user_class`], which reads the scopes these make.
    fn declared_supers(&self, d: &ClassDecl) -> Vec<&ClassDecl> {
        let supers = match &d.ast {
            ClassAst::Class(c) => &c.supers,
            ClassAst::Object(o) => &o.supers,
        };
        let outers: Vec<&str> = {
            let mut v = Vec::new();
            let mut k = d.info.kotlin.as_str();
            while let Some((o, _)) = k.rsplit_once('.') {
                v.push(o);
                k = o;
            }
            v
        };
        supers
            .iter()
            .filter_map(|s| {
                let path = s.ty.scoped_name()?;
                let rust = outers
                    .iter()
                    .map(|o| format!("{o}.{path}"))
                    .chain(std::iter::once(path.clone()))
                    .find_map(|q| self.classes.names.get(&q))?;
                self.classes.decls.iter().find(|d| d.info.rust == *rust)
            })
            .collect()
    }

    /// (stage 16) Whether a nested class's own name is seen where the generator is: in its outer class (and what that
    /// holds), a direct subclass of it, a file importing it — elsewhere a call `Stroke(…)` is another's, the API's, not
    /// `RatingStyle.Stroke`'s (a type of that name outside stays the nested one,
    /// as the generator read Kotlin's names before).
    pub(crate) fn nested_seen(&self, c: &UserClass) -> bool {
        // ((updater) in the class being written's scopes: nested in it, a supertype of it or a class around it)
        let short = c.kotlin.rsplit('.').next().unwrap_or(&c.kotlin);
        if self.scoped_nested(short).is_some_and(|s| s.rust == c.rust) {
            return true;
        }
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

    /// (stage 20) Whether the user's class a one-segment name is hides the API's functions and constructors of that
    /// name where the generator is, as Kotlin's scopes order them: a local class (the innermost scope), a nested
    /// class where its own name is seen (its outer class's scope, before every import: `Slot(2.5)` in the class
    /// nesting `data class Slot<T>`, not kompoz-runtime's `linked::Slot`), a top-level class the text declares
    /// (its package's, before the default imports the prelude's names are) unless the file imports the API's type
    /// of that name by its package.
    pub(crate) fn user_class_hides_api(&self, kotlin: &str) -> bool {
        if kotlin.contains('.') {
            return false;
        }
        if overlay::local_class(kotlin).is_some() {
            return true;
        }
        let Some(c) = self.user_class(kotlin) else { return false };
        if c.kotlin.contains('.') {
            return self.nested_seen(c);
        }
        // (one this text declares: another `kompoz!`'s classes, which the module's reading sees too, may be in another
        // Rust module)
        self.classes.decls.iter().any(|d| d.own && d.info.rust == c.rust)
            && !self.file.crate_imports.contains_key(kotlin)
            && !self.file.outside_imports.contains_key(kotlin)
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
            Ty::Int | Ty::Long | Ty::Bool | Ty::Char | Ty::String | Ty::OtherInt(_) | Ty::Unit => FieldKind::Plain,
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

/// (stage 16 K3) Whether the API has a type of the Kotlin name (an interface it holds as a trait object, a type with
/// members, a base class).
fn api_type(kotlin: &str) -> bool {
    super::resolve::trait_object(kotlin).is_some()
        || index::base(kotlin).is_some()
        || index::ITEMS.iter().any(|i| i.owner == kotlin && !i.krate.is_empty())
}

/// (stage 16 K5) Whether tokens name the identifier `name` anywhere in them (a field's type naming a type parameter).
fn names_ident(ts: &TokenStream, name: &str) -> bool {
    ts.clone().into_iter().any(|t| match t {
        proc_macro2::TokenTree::Ident(i) => i == name,
        proc_macro2::TokenTree::Group(g) => names_ident(&g.stream(), name),
        _ => false,
    })
}
