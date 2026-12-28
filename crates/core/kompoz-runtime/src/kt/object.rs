//! What Kotlin's classes and objects are made of in the Rust the Kotlin syntax writes (stage 14): [`KtObject`]
//! (Kotlin's `Any`: a value whose class can be asked, `is`/`as` on it), the cells a class's properties live in
//! ([`KtVal`], [`KtVar`]: set as the object is made, in Kotlin's order of initializers and `init` blocks), a data
//! class's `var` property ([`KtShared`]: shared by the copies Rust makes of the value, as Kotlin's one object is),
//! an object declaration's single instance ([`KtSingleton`]), and Kotlin's default `toString()` of a class
//! ([`default_to_string`]).

use super::text::KtToString;
use super::{KtAs, panic_kt};
use std::any::Any;
use std::cell::{OnceCell, RefCell};
use std::fmt;
use std::rc::Rc;

/// Kotlin's `Any`: a value whose class can be asked at run time (`x is T`, `x as T`). Every `'static` type is one;
/// a value held as `Rc<dyn KtObject>` (what Kotlin types `Any`) is cast with [`<dyn KtObject>::kt_as`].
pub trait KtObject: Any + KtClassOf {
    /// The value as Rust's `Any` (what a cast downcasts).
    fn as_any(&self) -> &dyn Any;

    /// Its class's name (Rust's type name, the last segment).
    fn kt_class_name(&self) -> &'static str {
        let full = std::any::type_name_of_val(self.as_any());
        let path = full.split('<').next().unwrap_or(full);
        path.rsplit("::").next().unwrap_or(path)
    }
}

impl<T: Any> KtObject for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kt_class_name(&self) -> &'static str {
        let full = std::any::type_name::<T>();
        let path = full.split('<').next().unwrap_or(full);
        path.rsplit("::").next().unwrap_or(path)
    }
}

impl dyn KtObject {
    /// Whether it is a `T` (Kotlin's `x is T`): of the class, or (stage 17 K9) of a class whose object is one
    /// ([`kt_object_casts`]: a user's class's object as its open class or interface).
    pub fn kt_is<T: Any>(&self) -> bool {
        self.as_any().is::<T>() || kt_registered_cast(self.as_any(), std::any::TypeId::of::<T>()).is_some()
    }

    /// It as a `T`, if it is one (Kotlin's `x as? T`: a clone of it, Kotlin's reference being the object's; (stage
    /// 17 K9) a user's class's object as its open class's or interface's shared object, [`kt_object_casts`]).
    pub fn kt_as<T: Any + Clone>(&self) -> Option<T> {
        kt_dyn_as::<T>(self.as_any(), || kt_registered_cast(self.as_any(), std::any::TypeId::of::<T>()))
    }
}

/// Kotlin's `x is T`/`x as? T` of a value of `Any` (`&*x` of an `Rc<dyn KtObject>`): the object's class.
impl<T: Any + Clone> KtAs<T> for dyn KtObject {
    fn kt_as_safe(&self) -> Option<T> {
        self.kt_as::<T>()
    }
}

/// Kotlin's `toString()` of a value of `Any`: a string's, a number's, a boolean's or a char's text, a registered
/// class's ([`kt_any_class_of`]), else its class's name and an identity hash (a value of `Any` whose text its class
/// gives is held as its interface's).
impl KtToString for dyn KtObject {
    fn kt_write(&self, out: &mut String) {
        let any = self.as_any();
        macro_rules! shown {
            ($($t:ty),*) => {$(
                if let Some(v) = any.downcast_ref::<$t>() {
                    return v.kt_write(out);
                }
            )*};
        }
        shown!(String, &'static str, i32, i64, f32, f64, bool, char, u8, u16, u32, u64, i8, i16, usize);
        if let Some(c) = kt_any_class(any.type_id()) {
            return (c.write)(any, out);
        }
        out.push_str(&default_to_string(self.kt_class_name(), any as *const dyn Any as *const ()));
    }
}

/// Kotlin's `==` of two values of `Any` (a data class's property of `Any`, `TopLevelRoute(route: Any, …)`): the same
/// object, or equal strings, numbers, booleans or chars (their classes' `equals`), or (stage 16 K4) equal values of a
/// registered class ([`kt_any_class_of`]); values of other classes are equal when they are the one object (their
/// `equals` isn't known through `Any` here).
/// (Of any lifetimes: a derived `==` of a field `Rc<dyn KtObject>` compares through them.)
impl<'a, 'b> PartialEq<dyn KtObject + 'b> for dyn KtObject + 'a {
    fn eq(&self, other: &(dyn KtObject + 'b)) -> bool {
        let (a, b) = (self.as_any(), other.as_any());
        if std::ptr::addr_eq(a as *const dyn Any, b as *const dyn Any) {
            return true;
        }
        macro_rules! same {
            ($($t:ty),*) => {$(
                if let (Some(x), Some(y)) = (a.downcast_ref::<$t>(), b.downcast_ref::<$t>()) {
                    return x == y;
                }
            )*};
        }
        same!(String, &'static str, i32, i64, f32, f64, bool, char, u8, u16, u32, u64, i8, i16, usize);
        // (a registered class's `equals` of the other, whatever its class: (stage 17 K10) a user's class's asks it as
        // Kotlin does — `Dog("x") == Animal("x")` held as `Any`, the dog's `equals` of the animal —; the others' are of
        // their own class's values only)
        if let Some(c) = kt_any_class(a.type_id()) {
            return (c.eq)(a, b);
        }
        false
    }
}

impl fmt::Display for dyn KtObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

/// Kotlin's `==` of a value (`None`: null) with one of `Any`/`Any?` (`Money(5) == m`, `m == Money(5)`): the
/// value's class's `equals` — the other a value of its class, equal to it —; null equal to null only.
#[doc(hidden)]
pub fn eq_object<T: Any + PartialEq>(value: Option<&T>, other: Option<&dyn KtObject>) -> bool {
    match (value, other) {
        (None, None) => true,
        (Some(v), Some(o)) => o.as_any().downcast_ref::<T>() == Some(v),
        _ => false,
    }
}

/// Kotlin's `hashCode()` of a value of the API's or the standard library's types (stage 14 FINAL-T): Kotlin's own
/// for numbers, booleans, chars, strings (Java's `s[0]*31^(n-1) + …`) and lists (`31 * h + e.hashCode()`); a type
/// of the API its own, consistent with its `==`. A user's class's is its `Hash` ([`hash_code_of`]) or its own
/// `hashCode()`.
#[doc(hidden)]
pub trait KtHashCode {
    fn kt_hash_code(&self) -> i32;
}

impl KtHashCode for i32 {
    fn kt_hash_code(&self) -> i32 {
        *self
    }
}

impl KtHashCode for i64 {
    fn kt_hash_code(&self) -> i32 {
        (*self ^ (*self >> 32)) as i32
    }
}

impl KtHashCode for bool {
    fn kt_hash_code(&self) -> i32 {
        if *self { 1231 } else { 1237 }
    }
}

impl KtHashCode for char {
    fn kt_hash_code(&self) -> i32 {
        *self as i32
    }
}

impl KtHashCode for f32 {
    fn kt_hash_code(&self) -> i32 {
        super::KtBits::kt_bits(self) as i32
    }
}

impl KtHashCode for f64 {
    fn kt_hash_code(&self) -> i32 {
        let b = super::KtBits::kt_bits(self);
        (b ^ (b >> 32)) as i32
    }
}

impl KtHashCode for String {
    fn kt_hash_code(&self) -> i32 {
        self.as_str().kt_hash_code()
    }
}

impl KtHashCode for str {
    fn kt_hash_code(&self) -> i32 {
        self.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
    }
}

impl<T: KtHashCode> KtHashCode for Vec<T> {
    fn kt_hash_code(&self) -> i32 {
        self.iter().fold(1i32, |h, e| h.wrapping_mul(31).wrapping_add(e.kt_hash_code()))
    }
}

impl<T: KtHashCode> KtHashCode for Option<T> {
    fn kt_hash_code(&self) -> i32 {
        self.as_ref().map_or(0, KtHashCode::kt_hash_code)
    }
}

impl<T: KtHashCode + ?Sized> KtHashCode for Rc<T> {
    fn kt_hash_code(&self) -> i32 {
        (**self).kt_hash_code()
    }
}

/// Kotlin's `hashCode()` of a value whose `==` Rust's `Hash` agrees with (a user's data class's, enum's): its hash.
#[doc(hidden)]
pub fn hash_code_of<T: std::hash::Hash + ?Sized>(value: &T) -> i32 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    let v = h.finish();
    (v ^ (v >> 32)) as i32
}

/// A value of Kotlin's `Any` cast (`Rc<dyn KtObject>` as a `T`: Kotlin's `x as? T`).
pub fn kt_as_object<T: Any + Clone>(value: &Rc<dyn KtObject>) -> Option<T> {
    (**value).kt_as::<T>()
}

/// Kotlin's `Nothing` as a type argument (`Outcome<Nothing>`: a type no value has, Rust's `!` there being
/// unstable): what a value of every type is, so each of the traits Kotlin's values have (`==`, `toString()`,
/// ordering, hashing) is its.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum KtNothing {}

impl fmt::Display for KtNothing {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

impl KtToString for KtNothing {
    fn kt_write(&self, _: &mut String) {
        match *self {}
    }
}

/// Kotlin's `this as? T` in a member of an interface or of an open, abstract or sealed class (a trait's provided
/// method: `Self` the object's own class, unsized there): the object, if it is a `T` (`this is Success` in a sealed
/// class's member, the case it is).
#[doc(hidden)]
pub fn kt_as_this<T: Any + Clone, V: KtObject + ?Sized>(value: &V) -> Option<T> {
    value.as_any().downcast_ref::<T>().cloned()
}

/// Kotlin's `x is T` of a value: [`KtAs`]'s cast succeeding.
pub fn kt_is<T, V: KtAs<T> + ?Sized>(value: &V) -> bool {
    value.kt_as_safe().is_some()
}

/// A `val` property of a class: set once while the object is made (its initializer, or the constructor's
/// parameter), read after. Reading it before (a member function an `init` block calls reading a property declared
/// after it) is an error, where Kotlin reads the type's default. (Stage 16 K4) Or a view of another object's
/// property ([`view`](Self::view)): what an adapter of a class's variance reads its object's through.
pub struct KtVal<T>(OnceCell<T>, Option<Box<dyn Fn() -> T>>, Option<KtLent<T>>);

/// (stage 16 K5) What a [`KtVal::lent`] cell lends: a part of another object, which it holds.
struct KtLent<T> {
    owner: std::rc::Rc<dyn Any>,
    part: fn(&dyn Any) -> &T,
}

impl<T> KtVal<T> {
    pub const fn new() -> KtVal<T> {
        KtVal(OnceCell::new(), None, None)
    }

    /// (stage 16 K4) A view: its value what `read` gives each time it is read (another object's property, mapped:
    /// `Box<Dog>`'s `item` seen as `Box<Animal>`'s).
    pub fn view(read: impl Fn() -> T + 'static) -> KtVal<T> {
        KtVal(OnceCell::new(), Some(Box::new(read)), None)
    }

    /// (stage 16 K5) A cell lending another object's (`part` of `owner`, which it holds): a variance adapter's base
    /// part of the API's (a `ViewModel`'s `ViewModelImpl`, one state, not a copy — the object's own).
    pub fn lent(owner: std::rc::Rc<dyn Any>, part: fn(&dyn Any) -> &T) -> KtVal<T> {
        KtVal(OnceCell::new(), None, Some(KtLent { owner, part }))
    }

    /// Sets it (as the object is made).
    pub fn init(&self, value: T) {
        if self.0.set(value).is_err() {
            panic_kt("IllegalStateException", "a val property set twice");
        }
    }

    /// Its value, lent.
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        if let Some(read) = &self.1 {
            return f(&read());
        }
        if let Some(l) = &self.2 {
            return f((l.part)(&*l.owner));
        }
        match self.0.get() {
            Some(v) => f(v),
            None => panic_kt("UninitializedPropertyAccessException", "a property read before it was initialized"),
        }
    }

    /// Its value (Kotlin's value shared: a clone).
    #[track_caller]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// Its value, lent for as long as the cell lives (a base class's part a class's object holds: a ViewModel's
    /// `ViewModelImpl`).
    #[track_caller]
    pub fn get_ref(&self) -> &T {
        if let Some(l) = &self.2 {
            return (l.part)(&*l.owner);
        }
        match self.0.get() {
            Some(v) => v,
            None => panic_kt("UninitializedPropertyAccessException", "a property read before it was initialized"),
        }
    }
}

impl<T> Default for KtVal<T> {
    fn default() -> Self {
        KtVal::new()
    }
}

/// A `var` property of a class: set while the object is made, read and written after. (Stage 16 K4) Or a view of
/// another object's property ([`view`](Self::view)), read and written through.
pub struct KtVar<T>(RefCell<Option<T>>, Option<VarView<T>>);

/// What a [`KtVar`] view reads and writes through.
type VarView<T> = (Box<dyn Fn() -> T>, Box<dyn Fn(T)>);

impl<T> KtVar<T> {
    pub const fn new() -> KtVar<T> {
        KtVar(RefCell::new(None), None)
    }

    /// (stage 16 K4) A view: read by `read`, written by `write` (another object's property: an adapter of a class's
    /// variance changing its object's).
    pub fn view(read: impl Fn() -> T + 'static, write: impl Fn(T) + 'static) -> KtVar<T> {
        KtVar(RefCell::new(None), Some((Box::new(read), Box::new(write))))
    }

    /// Sets it (as the object is made, or later: Kotlin's assignment).
    pub fn set(&self, value: T) {
        if let Some((_, write)) = &self.1 {
            return write(value);
        }
        *self.0.borrow_mut() = Some(value);
    }

    /// Its value, lent (not across a write of it).
    #[track_caller]
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        if let Some((read, _)) = &self.1 {
            return f(&read());
        }
        match &*self.0.borrow() {
            Some(v) => f(v),
            None => panic_kt("UninitializedPropertyAccessException", "a property read before it was initialized"),
        }
    }

    /// Its value (a clone).
    #[track_caller]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }
}

impl<T> Default for KtVar<T> {
    fn default() -> Self {
        KtVar::new()
    }
}

/// A data class's `var` property: the copies Rust makes of the value (Kotlin's references to one object) share it,
/// so a write through one is seen through the others; `==`, `toString()` and `copy()` see its value.
pub struct KtShared<T>(Rc<RefCell<T>>);

impl<T> KtShared<T> {
    pub fn new(value: T) -> KtShared<T> {
        KtShared(Rc::new(RefCell::new(value)))
    }

    pub fn set(&self, value: T) {
        *self.0.borrow_mut() = value;
    }

    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.0.borrow().clone()
    }
}

impl<T> Clone for KtShared<T> {
    fn clone(&self) -> Self {
        KtShared(self.0.clone())
    }
}

/// Kotlin's `==` of two values of `Any` (`Any?`) as a data class holds them (its property's field: the shared object,
/// in an `Option`, in a `var`'s [`KtShared`]): what they hold compared (`dyn KtObject`'s `==`). A derived `==` of an
/// `Rc<dyn KtObject>` field isn't one Rust writes.
#[doc(hidden)]
pub trait KtEqAny {
    fn kt_eq_any(&self, other: &Self) -> bool;
}
impl KtEqAny for Rc<dyn KtObject> {
    fn kt_eq_any(&self, other: &Self) -> bool {
        **self == **other
    }
}
impl KtEqAny for Option<Rc<dyn KtObject>> {
    fn kt_eq_any(&self, other: &Self) -> bool {
        match (self, other) {
            (Some(a), Some(b)) => a.kt_eq_any(b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}
impl<T: KtEqAny> KtEqAny for KtShared<T> {
    fn kt_eq_any(&self, other: &Self) -> bool {
        self.0.borrow().kt_eq_any(&other.0.borrow())
    }
}

/// [`KtEqAny`]'s `==`.
#[doc(hidden)]
pub fn eq_any<T: KtEqAny>(a: &T, b: &T) -> bool {
    a.kt_eq_any(b)
}

impl<T: PartialEq> PartialEq for KtShared<T> {
    fn eq(&self, other: &Self) -> bool {
        *self.0.borrow() == *other.0.borrow()
    }
}

impl<T: KtToString> KtToString for KtShared<T> {
    fn kt_write(&self, out: &mut String) {
        self.0.borrow().kt_write(out);
    }
}

/// A data class's `var` property hashed as its value is (Kotlin's `hashCode()` of the data class reads it).
impl<T: std::hash::Hash> std::hash::Hash for KtShared<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.borrow().hash(state);
    }
}

impl<T: Eq> Eq for KtShared<T> {}

/// A data class's `Float`/`Double` property as Kotlin's generated `equals`/`hashCode` see it (stage 14): its bits
/// (`floatToIntBits`: every NaN one value, `0.0` and `-0.0` two), so `P(Float.NaN) == P(Float.NaN)` and
/// `P(0f) != P(-0f)`, as Kotlin's `Float.compare` makes them, and equal values hash alike.
#[doc(hidden)]
pub trait KtBits {
    type Bits: Eq + std::hash::Hash;
    fn kt_bits(&self) -> Self::Bits;
}

impl KtBits for f32 {
    type Bits = u32;
    fn kt_bits(&self) -> u32 {
        if self.is_nan() { f32::NAN.to_bits() } else { self.to_bits() }
    }
}

impl KtBits for f64 {
    type Bits = u64;
    fn kt_bits(&self) -> u64 {
        if self.is_nan() { f64::NAN.to_bits() } else { self.to_bits() }
    }
}

impl<T: KtBits> KtBits for Option<T> {
    type Bits = Option<T::Bits>;
    fn kt_bits(&self) -> Option<T::Bits> {
        self.as_ref().map(KtBits::kt_bits)
    }
}

impl<T: KtBits> KtBits for KtShared<T> {
    type Bits = T::Bits;
    fn kt_bits(&self) -> T::Bits {
        self.0.borrow().kt_bits()
    }
}

/// A `@Serializable` data class's `var` property saved as its value is.
impl<T: crate::Saveable> crate::Saveable for KtShared<T> {
    fn save(&self) -> crate::SavedValue {
        self.0.borrow().save()
    }
    fn restore(saved: &crate::SavedValue) -> Option<Self> {
        T::restore(saved).map(KtShared::new)
    }
    fn descriptor() -> crate::SerialDescriptor {
        T::descriptor()
    }
}

impl<T: fmt::Debug> fmt::Debug for KtShared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.borrow().fmt(f)
    }
}

/// An object declaration's instance, per thread (Kotlin's object is made at its first use; the Kotlin syntax's
/// state is the thread's, as its top-level properties are): `get` gives it, made by `empty` (and stored before its
/// initializers run, so they may use the object, as Kotlin's do) the first time. It lives as long as the program
/// (Kotlin's object is never collected): a reference to it is `'static`, what a base class's part an object holds
/// (`fn view_model_impl(&self) -> &ViewModelImpl`) is lent from.
pub struct KtSingleton<F: 'static>(OnceCell<&'static F>);

impl<F: 'static> KtSingleton<F> {
    pub const fn new() -> KtSingleton<F> {
        KtSingleton(OnceCell::new())
    }

    /// The instance: made with `empty` and initialized with `init` the first time.
    pub fn get(&self, empty: impl FnOnce() -> F, init: impl FnOnce(&'static F)) -> &'static F {
        if let Some(f) = self.0.get() {
            return f;
        }
        let f: &'static F = Box::leak(Box::new(empty()));
        // (under Miri: kept reachable from a static, so its leak check sees the object Kotlin keeps for the
        // program's life as kept, not lost when the thread holding the cell ends)
        #[cfg(miri)]
        miri_keep(f as *const F as *const u8);
        let _ = self.0.set(f);
        init(f);
        f
    }
}

/// The objects [`KtSingleton`] made, reachable from a static (Miri's leak check).
#[cfg(miri)]
fn miri_keep(p: *const u8) {
    struct Kept(Vec<*const u8>);
    // SAFETY: the pointers are only kept, never read.
    unsafe impl Send for Kept {}
    static KEPT: std::sync::Mutex<Kept> = std::sync::Mutex::new(Kept(Vec::new()));
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).0.push(p);
}

/// What a suspending member of a Kotlin interface gives in Rust (a trait's `async` method can't be called through a
/// trait object): its future, boxed.
pub type KtFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + 'a>>;

/// A value of a Kotlin interface (a trait object: `value`, what its object is, and `cast`, the object's own answer
/// for the interfaces and sealed classes it is) as a `T`, if it is one: Kotlin's `x as? T` of an interface's value.
pub fn kt_dyn_as<T: Any + Clone>(value: &dyn Any, cast: impl FnOnce() -> Option<Box<dyn Any>>) -> Option<T> {
    if let Some(v) = value.downcast_ref::<T>() {
        return Some(v.clone());
    }
    cast().and_then(|b| b.downcast::<T>().ok()).map(|b| *b)
}

/// Whether two values are one object (Kotlin's `===`, and `==` of a class that doesn't override `equals`).
pub fn kt_same_object(a: &dyn Any, b: &dyn Any) -> bool {
    std::ptr::addr_eq(a as *const dyn Any, b as *const dyn Any)
}

/// Kotlin's `===` of an object of a class whose copies share one object (`identity`: its shared state's address)
/// and a value of `Any`/`Any?` (`this === other` in `equals`): the same object, `equals` never asked.
#[doc(hidden)]
pub fn kt_same_as<T: Any>(value: &T, other: Option<&dyn KtObject>, identity: fn(&T) -> *const ()) -> bool {
    other.and_then(|o| o.as_any().downcast_ref::<T>()).is_some_and(|o| identity(o) == identity(value))
}

impl<F: 'static> Default for KtSingleton<F> {
    fn default() -> Self {
        KtSingleton::new()
    }
}

// ---- Kotlin's names of the user's classes (stage 16 K3) ----

/// A class's names as Kotlin's reflection gives them (`KClass.simpleName`, `qualifiedName`): an anonymous object's
/// none, a local class's no qualified one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KtClassNames {
    pub simple: Option<&'static str>,
    pub qualified: Option<&'static str>,
}

crate::tls::thread_local! {
    /// The Kotlin names of the classes the Kotlin syntax wrote whose objects have been made (see
    /// [`kt_class_named`]).
    static CLASS_NAMES: RefCell<std::collections::HashMap<std::any::TypeId, KtClassNames>> =
        RefCell::new(std::collections::HashMap::new());
}

/// Says that `T` is the Kotlin class named so (the Kotlin syntax writes it where an object of one of the file's
/// classes is made: its Rust name may differ — a local class's has its function's, a nested one's its outer's, an
/// object expression's is none of Kotlin's): what [`kt_class_names`] gives for an object of it held as one of its
/// interfaces or as `Any`.
pub fn kt_class_named<T: Any>(simple: Option<&'static str>, qualified: Option<&'static str>) {
    CLASS_NAMES.with(|n| {
        n.borrow_mut().entry(std::any::TypeId::of::<T>()).or_insert(KtClassNames { simple, qualified });
    });
}

/// The Kotlin names of the class of type `id`, if the Kotlin syntax said them ([`kt_class_named`]).
pub fn kt_class_names(id: std::any::TypeId) -> Option<KtClassNames> {
    CLASS_NAMES.with(|n| n.borrow().get(&id).copied())
}

// ---- Kotlin's names of the API's classes and of Kotlin's own (stage 18) ----

/// Kotlin's names of Rust's types that are Kotlin's own (`kotlin.Int` is `i32`): (Rust's name, Kotlin's simple name).
const KOTLIN_OWN: &[(&str, &str)] = &[
    ("i8", "Byte"),
    ("i16", "Short"),
    ("i32", "Int"),
    ("i64", "Long"),
    ("u8", "UByte"),
    ("u16", "UShort"),
    ("u32", "UInt"),
    ("u64", "ULong"),
    ("f32", "Float"),
    ("f64", "Double"),
    ("bool", "Boolean"),
    ("char", "Char"),
    ("()", "Unit"),
    ("str", "String"),
    ("&str", "String"),
    ("alloc::string::String", "String"),
    ("std::string::String", "String"),
];

/// The roots of the packages a Kotlin name the API gives a type (its doc line ``Kotlin: `java.util.Locale` ``) may
/// already be in: those names are whole.
const WHOLE_ROOTS: &[&str] = &["kotlin.", "kotlinx.", "java.", "javax.", "android.", "androidx.", "plyg."];

/// (stage 20) A crate's types Kotlin names otherwise than Rust does — (Rust's name, Kotlin's:
/// `("AsyncImagePainterState", "AsyncImagePainter.State")`) —, what [`kt_api_class_names`] gives for a value of one
/// (`x::class`): each KompozR crate's, written into its `kotlin_names.rs` by `cargo xtask kotlin-index` from its
/// doc lines (``Kotlin: `AsyncImagePainter.State` ``) and registered once, by linking ([`kt_renamed!`]): the
/// program's crates' tables are there whichever crate asks a value's class, and no generated code carries them.
#[derive(Debug)]
pub struct KtRenamed {
    /// The crate's name, as Rust's names of its types start (`kompoz_coil`).
    pub krate: &'static str,
    /// (Rust's name, Kotlin's).
    pub names: &'static [(&'static str, &'static str)],
}

impl KtRenamed {
    /// Kotlin's name of the crate's type named `rust` in Rust, where Kotlin names it otherwise.
    pub fn kotlin_name(&self, rust: &str) -> Option<&'static str> {
        self.names.iter().find(|(r, _)| *r == rust).map(|(_, k)| *k)
    }
}

/// (stage 20) Registers the calling crate's types Kotlin names otherwise than Rust ([`KtRenamed`]: Rust's name =>
/// Kotlin's) by linking (`kompoz_runtime::linked`): what a value's `::class` names a value of one, in any crate of
/// the program. `cargo xtask kotlin-index` writes it into each KompozR crate's `kotlin_names.rs`, once; it defines
/// the crate's `KOTLIN_RENAMED` there.
///
/// ```ignore
/// kompoz_runtime::kt_renamed!("AsyncImagePainterState" => "AsyncImagePainter.State");
/// ```
#[macro_export]
macro_rules! kt_renamed {
    ($($rust:literal => $kotlin:literal),* $(,)?) => {
        /// The crate's types Kotlin names otherwise than Rust (what a value's `::class` names).
        pub static KOTLIN_RENAMED: $crate::kt::KtRenamed = $crate::kt::KtRenamed {
            krate: ::core::env!("CARGO_CRATE_NAME"),
            names: &[$(($rust, $kotlin)),*],
        };

        $crate::linked_slot!(
            elf = "kompoz_kt_renamed",
            macho = "__kompozktnames",
            pe = ".kpzktn",
            export = ::core::concat!("kompoz_kt_renamed$", ::core::env!("CARGO_CRATE_NAME")),
            $crate::kt::KtRenamed = &KOTLIN_RENAMED
        );
    };
}

crate::linked_section!(
    /// The crates' renamed types' section ([`kt_renamed!`]).
    mod renamed_section: KtRenamed;
    elf = "kompoz_kt_renamed", macho = "__kompozktnames", pe = ".kpzktn", wasm = "kompoz_kt_renamed$"
);

/// The names [`kt_api_class_names`] made, by Rust's name (made once each: a class's names live as long as it).
static API_NAMES: std::sync::Mutex<Option<std::collections::HashMap<&'static str, KtClassNames>>> =
    std::sync::Mutex::new(None);

/// Kotlin's name of the type `rust` of `krate` where Kotlin names it otherwise ([`KtRenamed`]): the runtime's own
/// (its kt shims') from its table, any other crate's from the linked tables (read once: on the web, once the page's
/// glue reads them).
fn renamed(krate: &str, rust: &str) -> Option<&'static str> {
    if krate == "kompoz_runtime" {
        return crate::kotlin_names::KOTLIN_RENAMED.kotlin_name(rust);
    }
    type Linked = std::collections::HashMap<&'static str, &'static KtRenamed>;
    static LINKED: std::sync::OnceLock<Linked> = std::sync::OnceLock::new();
    let linked = match LINKED.get() {
        Some(linked) => linked,
        None => {
            let tables = renamed_section::entries();
            if tables.is_empty() {
                return None; // (the web's, before its glue: not kept)
            }
            LINKED.get_or_init(|| tables.into_iter().map(|t| (t.krate, t)).collect())
        }
    };
    linked.get(krate)?.kotlin_name(rust)
}

/// (stage 18) Kotlin's names of a type of the API's or of Kotlin's own, from Rust's name of it (`rust_name`,
/// `std::any::type_name`'s): Kotlin's `KClass.simpleName` and `qualifiedName`.
///
/// - Kotlin's own types are theirs: `i32` is `kotlin.Int`, a `String` `kotlin.String`.
/// - A KompozR crate's type is in that crate's package (`dev.kompozr.<crate>`, every public name of the crate in it,
///   as the Kotlin syntax imports them): `kompoz_graphics::shape::RoundedCornerShape` is
///   `dev.kompozr.graphics.RoundedCornerShape`; one Kotlin names otherwise (a doc line ``Kotlin:
///   `Arrangement.Absolute` ``) by that name, nested in its package (`dev.kompozr.foundation.Arrangement.Absolute`,
///   simple name `Absolute`), or whole where it is the JVM's (`java.util.Locale`); the kt shims, Kotlin's standard
///   library, in `kotlin`.
/// - Any other type keeps Rust's names: its path's last segment, and its path.
///
/// A generic type's names are without its arguments, as Kotlin's are.
pub fn kt_api_class_names(rust_name: &'static str) -> KtClassNames {
    if let Some(n) = API_NAMES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(rust_name)) {
        return *n;
    }
    let names = api_class_names(rust_name);
    API_NAMES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(rust_name, names);
    names
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn api_class_names(rust_name: &'static str) -> KtClassNames {
    let path = rust_name.split('<').next().unwrap_or(rust_name).trim();
    let path = path.strip_prefix("dyn ").unwrap_or(path);
    let simple_rust = path.rsplit("::").next().unwrap_or(path);
    if let Some((_, k)) = KOTLIN_OWN.iter().find(|(r, _)| *r == path) {
        return KtClassNames { simple: Some(k), qualified: Some(leak(format!("kotlin.{k}"))) };
    }
    let krate = path.split("::").next().unwrap_or(path);
    let Some(rest) = krate.strip_prefix("kompoz_").filter(|_| path.contains("::")) else {
        return KtClassNames { simple: Some(simple_rust), qualified: Some(path) };
    };
    let kotlin = renamed(krate, simple_rust).unwrap_or(simple_rust);
    let simple = kotlin.rsplit('.').next().unwrap_or(kotlin);
    let shim = krate == "kompoz_runtime" && path.starts_with("kompoz_runtime::kt::");
    let qualified = if WHOLE_ROOTS.iter().any(|r| kotlin.starts_with(r)) {
        kotlin.to_string()
    } else if shim {
        format!("kotlin.{kotlin}")
    } else {
        format!("dev.kompozr.{}.{kotlin}", rest.replace('_', "."))
    };
    KtClassNames { simple: Some(simple), qualified: Some(leak(qualified)) }
}

// ---- the class of an object held as an interface (stage 16 K4) ----

/// The class of a value at run time (what Kotlin's `x::class` is of): its Rust type, by id and by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KtRuntimeClass {
    pub type_id: std::any::TypeId,
    /// Rust's name of the type, with its path (`kompoz_foundation::shape::RoundedCornerShape`).
    pub rust_name: &'static str,
}

impl KtRuntimeClass {
    /// The class of type `T`.
    pub fn of<T: Any + ?Sized>() -> KtRuntimeClass {
        KtRuntimeClass { type_id: std::any::TypeId::of::<T>(), rust_name: std::any::type_name::<T>() }
    }

    /// Kotlin's names of the class: those the Kotlin syntax said for a class of its own ([`kt_class_named`]), none
    /// for an object expression's own class (Rust's `__Kz…`, which Kotlin doesn't name); `None` for a class of Rust's
    /// (the API's), whose names are its Rust type's.
    pub fn kotlin_names(&self) -> Option<KtClassNames> {
        kt_class_names(self.type_id).or_else(|| {
            self.simple_rust_name().starts_with("__Kz").then_some(KtClassNames { simple: None, qualified: None })
        })
    }

    /// (stage 18) Kotlin's names of the class whatever wrote it: [`kotlin_names`](Self::kotlin_names)'s for a class
    /// of the Kotlin syntax, else the API's or Kotlin's own ([`kt_api_class_names`]).
    pub fn kotlin_names_of_any(&self) -> KtClassNames {
        self.kotlin_names().unwrap_or_else(|| kt_api_class_names(self.rust_name))
    }

    /// Rust's name of the type without its path and type arguments (`RoundedCornerShape`).
    pub fn simple_rust_name(&self) -> &'static str {
        let path = self.rust_name.split('<').next().unwrap_or(self.rust_name);
        path.rsplit("::").next().unwrap_or(path)
    }
}

/// What a value's class is asked through (Kotlin's `x::class`), the object's own also where it is held as a trait
/// object: every sized `'static` type has it, and the API's traits standing for Kotlin's interfaces and abstract
/// classes have it as a supertrait (`Shape: KtClassOf + …`), so that a `dyn Shape` answers with its object's class
/// through its vtable (`RoundedCornerShape`, not the `Arc` holding it). Its one method has a name of its own: many of
/// those traits have their own `as_any`, which a `KtObject` supertrait would make ambiguous.
pub trait KtClassOf {
    /// The value's class (call it on the object — `&*shape` of an `Arc<dyn Shape>` —, not on what holds it).
    #[doc(hidden)]
    fn kt_class_of(&self) -> KtRuntimeClass;

    /// (stage 16 K5) The object as Rust's `Any` (what `is`/`as` of a class of the Kotlin syntax downcasts:
    /// [`KtDyn`]).
    #[doc(hidden)]
    fn kt_class_any(&self) -> &dyn Any;
}

impl<T: Any> KtClassOf for T {
    fn kt_class_of(&self) -> KtRuntimeClass {
        KtRuntimeClass::of::<T>()
    }

    fn kt_class_any(&self) -> &dyn Any {
        self
    }
}

/// (stage 16 K5) An object held as one of the API's interfaces (`&*shape` of an `Arc<dyn Shape>`, a trait whose
/// supertraits reach [`KtClassOf`]) cast to a class of the Kotlin syntax's: Kotlin's `shape is Tri`, `shape as? Tri`,
/// a `when`'s `is Tri ->` — the object itself (a clone of its reference), if it is of that class; a nullable one's
/// (`None`: null) none.
#[doc(hidden)]
pub struct KtDyn<'a, D: ?Sized>(pub Option<&'a D>);

impl<'a, D: ?Sized> KtDyn<'a, D> {
    /// The object (`&*shape`).
    #[doc(hidden)]
    pub fn of(object: &'a D) -> KtDyn<'a, D> {
        KtDyn(Some(object))
    }
}

impl<T: Any + Clone, D: KtClassOf + ?Sized> KtAs<T> for KtDyn<'_, D> {
    fn kt_as_safe(&self) -> Option<T> {
        self.0?.kt_class_any().downcast_ref::<T>().cloned()
    }
}

// ---- a class's object where the API wants a thread-safe one (stage 16 K5) ----

/// (stage 16 K5) The object of a class of the Kotlin syntax that implements one of the API's interfaces Rust wants
/// thread-safe (`Shape: Send + Sync`, held as `Arc<dyn Shape>`): its state (`Rc` of its cells — Kotlin's one object,
/// its `var`s written in place) bound to the thread that made it. On that thread it is the object as any other class's
/// is (identity, `var` state, `is`, `::class`); Rust may hold it anywhere the interface's objects go — a shape kept in
/// a static or sent along — but only the thread that made it touches it: read or cloned on another, it throws
/// (IllegalStateException), dropped on another it is left (never freed there, as its `Rc` mustn't be).
///
/// Why this and not cells made thread-safe: the class's properties keep Kotlin's types as every class's do (a lambda,
/// an interface's object, a `MutableList` — `Rc`s Rust won't send), its object is one object (no copy that a lock
/// would have to keep in step), and KompozR's UI — where Kotlin's code reads its shapes — is the one thread, so the
/// check never fails where Kotlin's program runs; Kotlin's own object may be read from any thread, which only a
/// program reading it off the UI thread sees differ.
#[doc(hidden)]
pub struct KtThreadBound<T> {
    value: std::mem::ManuallyDrop<T>,
    thread: std::thread::ThreadId,
}

// SAFETY: the value is reached only on the thread that made it (`get`, `clone` check; `drop` elsewhere leaves it):
// another thread holding or sharing the wrapper never touches what isn't thread-safe in it.
unsafe impl<T> Send for KtThreadBound<T> {}
// SAFETY: as for `Send`: a shared reference gives the value only on its own thread.
unsafe impl<T> Sync for KtThreadBound<T> {}

crate::tls::thread_local! {
    /// This thread's id (asked at every touch of a thread-bound object: no `thread::current()` handle made each time).
    static THREAD_ID: std::thread::ThreadId = std::thread::current().id();
}

fn this_thread() -> std::thread::ThreadId {
    THREAD_ID.with(|t| *t)
}

impl<T> KtThreadBound<T> {
    /// The value, bound to this thread.
    #[doc(hidden)]
    pub fn new(value: T) -> KtThreadBound<T> {
        KtThreadBound { value: std::mem::ManuallyDrop::new(value), thread: this_thread() }
    }

    /// Whether this is the thread that made it.
    #[doc(hidden)]
    pub fn is_here(&self) -> bool {
        self.thread == this_thread()
    }

    /// The value (on the thread that made it; an IllegalStateException on another).
    #[doc(hidden)]
    #[track_caller]
    pub fn get(&self) -> &T {
        if !self.is_here() {
            panic_kt(
                "IllegalStateException",
                "an object of a class of the Kotlin syntax used off the thread that made it (KompozR's UI thread)",
            );
        }
        &self.value
    }
}

/// (What the generator writes where a class's object is made from its state, whatever holds it: `Into::into(rc)`, the
/// state itself for most classes, bound to this thread for these.)
impl<T> From<T> for KtThreadBound<T> {
    fn from(value: T) -> Self {
        KtThreadBound::new(value)
    }
}

impl<T> std::ops::Deref for KtThreadBound<T> {
    type Target = T;
    #[track_caller]
    fn deref(&self) -> &T {
        self.get()
    }
}

impl<T: Clone> Clone for KtThreadBound<T> {
    #[track_caller]
    fn clone(&self) -> Self {
        KtThreadBound::new(self.get().clone())
    }
}

impl<T> Drop for KtThreadBound<T> {
    fn drop(&mut self) {
        // (on another thread left as it is: its `Rc`'s count isn't that thread's to change)
        if self.is_here() {
            // SAFETY: dropped once, here, never read again.
            unsafe { std::mem::ManuallyDrop::drop(&mut self.value) }
        }
    }
}

// ---- what a user's class's objects are as `Any` (stage 17 K9) ----

/// How an object of a class is cast to another type (its `__kz_cast`: its open classes' and interfaces' shared
/// objects): given the object (`&dyn Any` of the class) and the type's id.
pub type KtObjectCast = fn(&dyn Any, std::any::TypeId) -> Option<Box<dyn Any>>;

crate::tls::thread_local! {
    static OBJECT_CASTS: RefCell<std::collections::HashMap<std::any::TypeId, KtObjectCast>> =
        RefCell::new(std::collections::HashMap::new());
}

/// (stage 17 K9) Says how an object of the user's class `T` held as `Any` (`Rc<dyn KtObject>`, an `equals`'s
/// `other`) is its supertypes: `other is Animal` of a `Dog` is the dog as an `Animal` (`Rc<dyn AnimalOpen>`), which a
/// downcast can't give. Said as an object of the class is made, as its names are ([`kt_class_named`]).
#[doc(hidden)]
pub fn kt_object_casts<T: Any>(cast: KtObjectCast) {
    OBJECT_CASTS.with(|c| {
        c.borrow_mut().entry(std::any::TypeId::of::<T>()).or_insert(cast);
    });
}

/// The object `value` as the type of id `to`, by its class's [`kt_object_casts`].
fn kt_registered_cast(value: &dyn Any, to: std::any::TypeId) -> Option<Box<dyn Any>> {
    let cast = OBJECT_CASTS.with(|c| c.borrow().get(&value.type_id()).copied())?;
    cast(value, to)
}

/// The object `value` (`&dyn Any` of a user's class) as Kotlin's `Any`, its shared object (a clone of it: Kotlin's
/// reference to it), when its class said how ([`kt_object_casts`]: (stage 17 K10) `Rc<dyn KtObject>` is one of its
/// types): what an `equals(other: Any?)` is given of an object seen as `&dyn Any` (`Dog("x") == Animal("x")`
/// through their base's `==`).
#[doc(hidden)]
pub fn kt_object_rc(value: &dyn Any) -> Option<Rc<dyn KtObject>> {
    let made = kt_registered_cast(value, std::any::TypeId::of::<Rc<dyn KtObject>>())?;
    made.downcast::<Rc<dyn KtObject>>().ok().map(|b| *b)
}

/// (stage 17 K9) Says what Kotlin's `==`, `toString()` and `hashCode()` of the user's class `T`'s objects are when
/// they are held as `Any` (`val a: Any = Dog("x")`, `"$a"`): its own — its `equals`, `toString()`, `hashCode()`,
/// overridden or inherited ([`kt_register_any_class`]; a class's first registration holds). (stage 17 K10) `eq`: its
/// `equals` of another object of any class (`a` its own), where it has one of a base class's trait (Kotlin's `==` of
/// a dog and an animal held as `Any`: the dog's `equals`); none: equal to its own class's equal values only.
#[doc(hidden)]
pub fn kt_object_class<T: Any + PartialEq + KtToString + KtHashCode>(eq: Option<fn(&dyn Any, &dyn Any) -> bool>) {
    fn same<T: Any + PartialEq>(a: &dyn Any, b: &dyn Any) -> bool {
        matches!((a.downcast_ref::<T>(), b.downcast_ref::<T>()), (Some(x), Some(y)) if x == y)
    }
    fn write<T: Any + KtToString>(a: &dyn Any, out: &mut String) {
        if let Some(v) = a.downcast_ref::<T>() {
            v.kt_write(out);
        }
    }
    fn hash<T: Any + KtHashCode>(a: &dyn Any) -> i32 {
        a.downcast_ref::<T>().map_or(0, KtHashCode::kt_hash_code)
    }
    let eq = eq.unwrap_or(same::<T>);
    kt_register_any_class(std::any::TypeId::of::<T>(), KtAnyClass { eq, write: write::<T>, hash: hash::<T> });
}

// ---- Kotlin's `equals`/`toString()` of the values of a class held as `Any` (stage 16 K4) ----

/// What Kotlin's `==`, `toString()` and `hashCode()` of a value of `Any` are for one class: its `equals` (given
/// another value of the class), its `toString()`, its `hashCode()`. Registered by what holds such values as `Any`
/// ([`kt_any_class_of`]: navigation3's keys of any type, `NavDisplay<Any>`'s), so that two keys of one data class
/// are equal as Kotlin's are, a key's text is its class's.
#[derive(Clone, Copy)]
pub struct KtAnyClass {
    pub eq: fn(&dyn Any, &dyn Any) -> bool,
    pub write: fn(&dyn Any, &mut String),
    pub hash: fn(&dyn Any) -> i32,
}

crate::tls::thread_local! {
    static ANY_CLASSES: RefCell<std::collections::HashMap<std::any::TypeId, KtAnyClass>> =
        RefCell::new(std::collections::HashMap::new());
}

/// Says what Kotlin's `==`, `toString()` and `hashCode()` of `T`'s values are when they are held as `Any`
/// (`Rc<dyn KtObject>`, whose own `==` knows only Kotlin's standard types and identity).
pub fn kt_any_class_of<T: Any + PartialEq + fmt::Debug>() {
    fn eq<T: Any + PartialEq>(a: &dyn Any, b: &dyn Any) -> bool {
        matches!((a.downcast_ref::<T>(), b.downcast_ref::<T>()), (Some(x), Some(y)) if x == y)
    }
    fn write<T: Any + fmt::Debug>(a: &dyn Any, out: &mut String) {
        if let Some(v) = a.downcast_ref::<T>() {
            out.push_str(&format!("{v:?}"));
        }
    }
    fn hash<T: Any + fmt::Debug>(a: &dyn Any) -> i32 {
        // (Kotlin's contract: equal values, equal hashes — a value's text is its class's, equal for equal values)
        let mut s = String::new();
        write::<T>(a, &mut s);
        s.kt_hash_code()
    }
    kt_register_any_class(std::any::TypeId::of::<T>(), KtAnyClass { eq: eq::<T>, write: write::<T>, hash: hash::<T> });
}

/// [`kt_any_class_of`] of the class of type `id`, its functions given (the first registration of a class holds).
pub fn kt_register_any_class(id: std::any::TypeId, class: KtAnyClass) {
    ANY_CLASSES.with(|c| {
        c.borrow_mut().entry(id).or_insert(class);
    });
}

/// The registered `equals`/`toString()`/`hashCode()` of the class of type `id` ([`kt_any_class_of`]).
pub fn kt_any_class(id: std::any::TypeId) -> Option<KtAnyClass> {
    ANY_CLASSES.with(|c| c.borrow().get(&id).copied())
}

/// Kotlin's `hashCode()` of a value of `Any`: a standard type's own, a registered class's ([`kt_any_class_of`]), else
/// its identity's.
impl KtHashCode for dyn KtObject {
    fn kt_hash_code(&self) -> i32 {
        let any = self.as_any();
        macro_rules! own {
            ($($t:ty),*) => {$(
                if let Some(v) = any.downcast_ref::<$t>() {
                    return v.kt_hash_code();
                }
            )*};
        }
        own!(String, i32, i64, bool, char);
        if let Some(c) = kt_any_class(any.type_id()) {
            return (c.hash)(any);
        }
        (any as *const dyn Any as *const () as usize) as i32
    }
}

impl fmt::Debug for dyn KtObject {
    /// Kotlin's `toString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

/// Kotlin's default `toString()` of an object of class `name` (`Ledger@1b6d3586`): its class's name and its
/// identity hash code in hex ([`identity_hash_code`] of the object's address: what its `hashCode()` gives when its
/// class doesn't override it, as Kotlin's `Any.toString()` prints `hashCode()`).
pub fn default_to_string(name: &str, address: *const ()) -> String {
    default_to_string_of(name, identity_hash_code(address))
}

/// Kotlin's `Any.toString()` of an object of class `name` whose `hashCode()` is `hash` (a class overriding
/// `hashCode()` but not `toString()`: `Door@ff`).
pub fn default_to_string_of(name: &str, hash: i32) -> String {
    format!("{name}@{:x}", hash as u32)
}

/// Kotlin's identity hash code of the object at `address` (`System.identityHashCode`, `Any.hashCode()`): its
/// address, hashed — Rust's `Hash` of the object's pointer, which a user's plain class's `Hash` is, so
/// `hash_code_of(&object)` gives the same. Two objects alive at once have different addresses; an object made
/// after another was dropped may reuse its address and so its hash, which Kotlin's contract allows (equal hash codes
/// of unequal objects).
pub fn identity_hash_code(address: *const ()) -> i32 {
    hash_code_of(&address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_values_cast() {
        let v: Rc<dyn KtObject> = Rc::new(5_i32);
        assert!(v.kt_is::<i32>() && !v.kt_is::<String>());
        assert_eq!(kt_as_object::<i32>(&v), Some(5));
        assert_eq!(kt_as_object::<String>(&v), None);
        // (through the `Rc`: an `Rc` is a `KtObject` of its own)
        assert_eq!((*v).kt_class_name(), "i32");
        assert!(kt_is::<i32, _>(&3_i32));
    }

    #[test]
    fn registered_classes_held_as_any() {
        #[derive(PartialEq, Debug)]
        struct Key(i32);
        let (a, b): (Rc<dyn KtObject>, Rc<dyn KtObject>) = (Rc::new(Key(1)), Rc::new(Key(1)));
        assert!(*a != *b);
        kt_any_class_of::<Key>();
        assert!(*a == *b && *a != *(Rc::new(Key(2)) as Rc<dyn KtObject>));
        assert_eq!(a.kt_to_string(), "Key(1)");
        assert_eq!(a.kt_hash_code(), b.kt_hash_code());
        assert_eq!(format!("{:?}", &*a), "Key(1)");
    }

    #[test]
    fn views_read_and_write_through() {
        let a: Rc<KtVar<i32>> = Rc::new(KtVar::new());
        a.set(1);
        let (r, w) = (a.clone(), a.clone());
        let v = KtVar::view(move || r.get() * 10, move |x| w.set(x / 10));
        assert_eq!(v.get(), 10);
        v.set(50);
        assert_eq!(a.get(), 5);
        let s = Rc::new(KtVal::new());
        s.init(String::from("a"));
        let t = s.clone();
        let u = KtVal::view(move || t.get() + "!");
        assert_eq!(u.get(), "a!");
    }

    #[test]
    fn cells() {
        let v = KtVal::new();
        v.init(String::from("a"));
        assert_eq!(v.get(), "a");
        let w = KtVar::new();
        w.set(1);
        w.set(w.get() + 1);
        assert_eq!(w.get(), 2);
        let s = KtShared::new(1);
        let t = s.clone();
        t.set(5);
        assert_eq!(s.get(), 5);
        assert!(s == KtShared::new(5));
        assert_eq!(s.kt_to_string(), "5");
    }

    #[test]
    fn a_singleton_is_made_once_and_seen_while_made() {
        crate::tls::thread_local! { static S: KtSingleton<KtVar<i32>> = const { KtSingleton::new() }; }
        let first = S.with(|s| s.get(KtVar::new, |f| f.set(10)));
        first.set(11);
        let again = S.with(|s| s.get(KtVar::new, |f| f.set(99)));
        assert_eq!(again.get(), 11);
    }

    #[test]
    fn interface_values_cast() {
        #[derive(Clone, PartialEq, Debug)]
        struct A(i32);
        let a = A(1);
        assert_eq!(kt_dyn_as::<A>(&a, || None), Some(A(1)));
        assert_eq!(kt_dyn_as::<String>(&a, || Some(Box::new(String::from("as")))), Some("as".to_string()));
        assert_eq!(kt_dyn_as::<String>(&a, || None), None);
        let b = A(1);
        assert!(kt_same_object(&a, &a) && !kt_same_object(&a, &b));
    }

    /// (stage 20) The crates' renamed types, registered by linking: the runtime's own table is in the program's
    /// section (as a library's is), and a value's class has its Kotlin names — whole where they are the JVM's, in
    /// `kotlin` for a kt shim.
    #[test]
    fn renamed_types_are_linked() {
        // (Miri links nothing: the section has no entries there)
        #[cfg(not(miri))]
        {
            let tables = renamed_section::entries();
            let own = tables.iter().find(|t| t.krate == "kompoz_runtime").expect("the runtime's own table, linked");
            assert!(std::ptr::eq(*own, &crate::kotlin_names::KOTLIN_RENAMED));
        }
        let own = &crate::kotlin_names::KOTLIN_RENAMED;
        assert_eq!(own.kotlin_name("JavaLocale"), Some("java.util.Locale"));
        assert_eq!(own.kotlin_name("KtVar"), None);
        let locale = kt_api_class_names(std::any::type_name::<crate::kt::JavaLocale>());
        assert_eq!((locale.simple, locale.qualified), (Some("Locale"), Some("java.util.Locale")));
        let nested = kt_api_class_names("kompoz_runtime::kt::android_os::ParcelableCreator<i32>");
        assert_eq!((nested.simple, nested.qualified), (Some("Creator"), Some("kotlin.Parcelable.Creator")));
        // (a crate no table names keeps Rust's names in its package)
        assert_eq!(renamed("kompoz_nothing", "Thing"), None);
    }
}

#[cfg(test)]
mod class_of_tests {
    use super::*;
    use std::sync::Arc;

    /// An interface of the API's kind: its trait objects tell their objects' classes.
    trait Outline: KtClassOf {
        fn sides(&self) -> u32;
    }
    /// One below it, its class asked through the root's method.
    trait Rounded: Outline {}

    struct Square;
    impl Outline for Square {
        fn sides(&self) -> u32 {
            4
        }
    }
    struct Pill<T>(T);
    impl<T: 'static> Outline for Pill<T> {
        fn sides(&self) -> u32 {
            0
        }
    }
    impl<T: 'static> Rounded for Pill<T> {}
    struct __KzObject1;

    #[test]
    fn trait_objects_tell_their_objects_class() {
        let a: Arc<dyn Outline> = Arc::new(Square);
        let b: Rc<dyn Rounded> = Rc::new(Pill(1_u8));
        let c: Box<dyn Outline> = Box::new(Square);
        assert_eq!(a.sides() + b.sides(), 4);
        let (ca, cb, cc) = ((*a).kt_class_of(), (*b).kt_class_of(), (*c).kt_class_of());
        assert_eq!(ca.type_id, std::any::TypeId::of::<Square>());
        assert_eq!(ca, cc);
        assert_eq!(ca, KtRuntimeClass::of::<Square>());
        assert_eq!(ca.simple_rust_name(), "Square");
        assert!(ca.rust_name.ends_with("::Square"));
        assert_eq!(cb.type_id, std::any::TypeId::of::<Pill<u8>>());
        assert_eq!(cb.simple_rust_name(), "Pill");
        // (asked of what holds it, the holder's: the object is reached through `&*`)
        assert_eq!(a.kt_class_of().simple_rust_name(), "Arc");
        // (a value of `Any` too)
        let any: Rc<dyn KtObject> = Rc::new(Square);
        assert_eq!((*any).kt_class_of(), ca);
        assert_eq!(5_i32.kt_class_of().rust_name, "i32");
    }

    #[test]
    fn kotlin_names_of_the_users_classes() {
        struct Named;
        let class = KtRuntimeClass::of::<Named>();
        assert_eq!(class.kotlin_names(), None);
        kt_class_named::<Named>(Some("Box"), None);
        assert_eq!(class.kotlin_names(), Some(KtClassNames { simple: Some("Box"), qualified: None }));
        // (an object expression's class: no names)
        assert_eq!(__KzObject1.kt_class_of().kotlin_names(), Some(KtClassNames { simple: None, qualified: None }));
        assert_eq!(Square.kt_class_of().kotlin_names(), None);
    }

    #[test]
    fn interface_objects_cast_to_their_classes() {
        // (stage 16 K5) an object held as a trait whose supertrait is `KtClassOf`: its own class, through `KtDyn`
        trait Outline: KtClassOf {}
        #[derive(Clone, PartialEq, Debug)]
        struct Tri(i32);
        #[derive(Clone)]
        struct Square;
        impl Outline for Tri {}
        impl Outline for Square {}
        let s: std::sync::Arc<dyn Outline> = std::sync::Arc::new(Tri(3));
        assert_eq!(KtAs::<Tri>::kt_as_safe(&KtDyn::of(&*s)), Some(Tri(3)));
        assert!(!kt_is::<Square, _>(&KtDyn::of(&*s)) && kt_is::<Tri, _>(&KtDyn::of(&*s)));
        let none: Option<std::sync::Arc<dyn Outline>> = None;
        assert!(!kt_is::<Tri, _>(&KtDyn(none.as_deref())));
    }

    #[test]
    fn thread_bound_objects_stay_on_their_thread() {
        // (stage 16 K5) one object on its thread; another thread may hold it, not touch it
        let a = KtThreadBound::new(Rc::new(std::cell::Cell::new(1)));
        let b = a.clone();
        b.set(2);
        assert!(Rc::ptr_eq(&a, &b) && a.get().get() == 2);
        let back = std::thread::spawn(move || {
            let touched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.get().get()));
            assert!(touched.is_err() && !b.is_here());
            b
        })
        .join()
        .expect("the thread ends");
        // (given back, its own thread drops it: freed)
        assert_eq!(back.get().get(), 2);
        drop(back);
        assert_eq!(Rc::strong_count(&a), 1);
    }
}

/// (stage 16 K5) The shared state a class's object holds (`Rc` of its cells, bound to its thread for some,
/// [`KtThreadBound`]): what a variance adapter's [`KtVal::lent`] base part holds of the object.
#[doc(hidden)]
pub trait KtStateRc<T> {
    fn kt_state_rc(&self) -> Rc<T>;
}

impl<T> KtStateRc<T> for Rc<T> {
    fn kt_state_rc(&self) -> Rc<T> {
        self.clone()
    }
}

impl<T> KtStateRc<T> for KtThreadBound<Rc<T>> {
    #[track_caller]
    fn kt_state_rc(&self) -> Rc<T> {
        self.get().clone()
    }
}
