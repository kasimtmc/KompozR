//! NavKey.kt, and what Kotlin's `T : Any` keys are here.

use kompoz_navigationevent::DynEq;
use kompoz_runtime::kt::KtObject;
use kompoz_runtime::{Saveable, SavedValue};
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

/// A key of a back stack's destination (Compose's marker interface `NavKey`): a data holder compared structurally,
/// as Kotlin's `data class` and `object` keys are (`PartialEq`), written out with the back stack (Kotlin: keys "must
/// be marked with the `@Serializable` annotation in order to be saved"; here a key is [`Saveable`], a compile-time
/// rule: `#[derive(Saveable)]`). A type says it is one: `impl NavKey for Profile {}`.
///
/// Kotlin's type `NavKey` (a back stack of keys of any type, `NavBackStack<NavKey>`) is `Rc<dyn NavKey>`: what
/// `rememberNavBackStack(Profile)` holds, what `entry<Profile> { … }` finds its `Profile` in. A key is a value of
/// Kotlin's `Any` too (`Rc<dyn KtObject>`, [`nav_key_as_any`]): a `NavDisplay<Any>`'s.
///
/// ```
/// # use kompoz_navigation3::runtime::NavKey;
/// # use kompoz_runtime::{Saveable, SavedValue};
/// #[derive(Clone, PartialEq, Debug)]
/// struct Profile;
/// impl NavKey for Profile {}
/// # impl Saveable for Profile {
/// #     fn save(&self) -> SavedValue { SavedValue::map::<&str>([]) }
/// #     fn restore(_: &SavedValue) -> Option<Self> { Some(Profile) }
/// # }
/// ```
pub trait NavKey: kompoz_runtime::kt::KtObject + DynEq + SaveNavKey + fmt::Debug + 'static {}

/// Kotlin's `key as? K` (`is K`) of a key: the key, if it is of the class `K`.
impl<K: std::any::Any + Clone> kompoz_runtime::kt::KtAs<K> for dyn NavKey {
    fn kt_as_safe(&self) -> Option<K> {
        DynEq::as_any(self).downcast_ref::<K>().cloned()
    }
}

/// What saves a [`NavKey`] of any type (kotlinx's polymorphic serializer of `NavKey`, NavKeySerializer.android.kt: its
/// class's name and its value): every [`Saveable`] key has it.
#[doc(hidden)]
pub trait SaveNavKey {
    /// Its class's name (Kotlin's `value::class.java.name`).
    fn nav_key_class_name(&self) -> &'static str;
    /// Its value written out.
    fn save_nav_key(&self) -> SavedValue;
    /// What reads its class's keys back.
    fn nav_key_restorer(&self) -> fn(&SavedValue) -> Option<Rc<dyn NavKey>>;
    /// (stage 16 K4) Says its class's `equals` and `toString()` for its keys held as `Any` (`kt_any_class_of`).
    fn note_nav_key_class(&self);
}

fn restore_nav_key<K: NavKey + Saveable>(saved: &SavedValue) -> Option<Rc<dyn NavKey>> {
    K::restore(saved).map(|k| Rc::new(k) as Rc<dyn NavKey>)
}

impl<K: NavKey + Saveable> SaveNavKey for K {
    fn nav_key_class_name(&self) -> &'static str {
        std::any::type_name::<K>()
    }
    fn save_nav_key(&self) -> SavedValue {
        self.save()
    }
    fn nav_key_restorer(&self) -> fn(&SavedValue) -> Option<Rc<dyn NavKey>> {
        restore_nav_key::<K>
    }
    fn note_nav_key_class(&self) {
        fn eq<K: NavKey>(a: &dyn Any, b: &dyn Any) -> bool {
            a.downcast_ref::<K>().is_some_and(|x| x.dyn_eq(b))
        }
        fn write<K: NavKey>(a: &dyn Any, out: &mut String) {
            if let Some(k) = a.downcast_ref::<K>() {
                out.push_str(&format!("{k:?}"));
            }
        }
        fn hash<K: NavKey>(a: &dyn Any) -> i32 {
            let mut s = String::new();
            write::<K>(a, &mut s);
            kompoz_runtime::kt::KtHashCode::kt_hash_code(&s)
        }
        let class = kompoz_runtime::kt::KtAnyClass { eq: eq::<K>, write: write::<K>, hash: hash::<K> };
        kompoz_runtime::kt::kt_register_any_class(std::any::TypeId::of::<K>(), class);
        note_any_saver::<K>();
    }
}

impl dyn NavKey {
    /// Whether it is a `K` (Kotlin's `key is K`).
    pub fn is<K: 'static>(&self) -> bool {
        DynEq::as_any(self).is::<K>()
    }

    /// It as a `K`, if it is one (Kotlin's `key as? K`).
    pub fn downcast_ref<K: 'static>(&self) -> Option<&K> {
        DynEq::as_any(self).downcast_ref::<K>()
    }
}

impl PartialEq for dyn NavKey {
    fn eq(&self, other: &Self) -> bool {
        self.dyn_eq(DynEq::as_any(other))
    }
}

kompoz_runtime::tls::thread_local! {
    /// The classes of the keys seen (their readers by name): what restores a back stack of keys of any type
    /// (Android's reflection, `Class.forName(className)`, in NavKeySerializer.android.kt). A class is known once a
    /// key of it was put in a back stack, or registered ([`register_nav_key`]).
    static CLASSES: RefCell<HashMap<&'static str, fn(&SavedValue) -> Option<Rc<dyn NavKey>>>> =
        RefCell::new(HashMap::new());
}

/// Makes `K`'s keys restorable by their class's name before any is seen in this process (what Android's reflection
/// finds by itself; kotlinx's `polymorphic(NavKey::class) { subclass(K::class) }`).
pub fn register_nav_key<K: NavKey + Saveable>() {
    CLASSES.with(|c| c.borrow_mut().insert(std::any::type_name::<K>(), restore_nav_key::<K> as _));
}

pub(crate) fn note_nav_key(key: &dyn NavKey) {
    key.note_nav_key_class();
    let (name, restore) = (key.nav_key_class_name(), key.nav_key_restorer());
    CLASSES.with(|c| {
        c.borrow_mut().entry(name).or_insert(restore);
    });
}

/// (stage 16 K4) A key as a value of Kotlin's `Any` (`NavBackStack<NavKey>` seen as a `List<Any>`, `NavDisplay<Any>`'s
/// keys): the one object, its class's `equals` and `toString()` those of `Any`'s values (`kt_any_class_of`), saved
/// and restored as a key of any type is (its class's name, its value).
pub fn nav_key_as_any(key: Rc<dyn NavKey>) -> Rc<dyn KtObject> {
    note_nav_key(&*key);
    key
}

/// A key of any type written out (NavKeySerializer's structure: its class's name, then its value).
pub(crate) fn save_any_nav_key(key: &Rc<dyn NavKey>) -> SavedValue {
    note_nav_key(&**key);
    SavedValue::map([("type", SavedValue::from(key.nav_key_class_name())), ("value", key.save_nav_key())])
}

/// A key of any type read back: `None` if its class isn't known (seen in this process, registered, or a subclass of
/// `NavKey` in the serializers module of a configuration in effect: kotlinx's open polymorphism) or its value isn't
/// one of it.
pub(crate) fn restore_any_nav_key(saved: &SavedValue) -> Option<Rc<dyn NavKey>> {
    let name = saved.get("type").as_str()?;
    if let Some(restore) = kompoz_lifecycle::polymorphic_restorer::<dyn NavKey>(name) {
        return restore(saved.get("value"));
    }
    let restore = CLASSES.with(|c| c.borrow().get(name).copied())?;
    restore(saved.get("value"))
}

/// A key is a `NavKey`'s value (kotlinx's `polymorphic(NavKey::class) { subclass(Home::class) }`).
impl<K: NavKey + Saveable> kompoz_lifecycle::PolymorphicBase<K> for dyn NavKey {
    fn upcast(value: K) -> Rc<dyn NavKey> {
        Rc::new(value)
    }
}

/// What a back stack's keys can be (Kotlin's `T : Any` of `NavEntry<T>`, `NavDisplay<T>`, …): compared by `==`,
/// written by `Debug` (Kotlin's `toString`), each of a class (Kotlin's `key::class`: what `entry<K> { }` finds it by).
/// [`NavKey`] types are, and `Rc<dyn NavKey>` (its class the key's), texts and numbers.
pub trait NavEntryKey: Clone + PartialEq + fmt::Debug + 'static {
    /// The key as a value of its class (an `Rc<dyn NavKey>`'s key itself).
    fn key_value(&self) -> &dyn Any;
    /// Its class's name (Kotlin's `key::class`'s).
    fn key_class_name(&self) -> &'static str;
    /// Kotlin's `toString()` of it.
    fn key_to_string(&self) -> String {
        format!("{self:?}")
    }
}

impl<K: NavKey + Clone + PartialEq> NavEntryKey for K {
    fn key_value(&self) -> &dyn Any {
        self
    }
    fn key_class_name(&self) -> &'static str {
        std::any::type_name::<K>()
    }
}

impl NavEntryKey for Rc<dyn NavKey> {
    fn key_value(&self) -> &dyn Any {
        DynEq::as_any(&**self)
    }
    fn key_class_name(&self) -> &'static str {
        self.nav_key_class_name()
    }
}

/// (stage 16 K4) Kotlin's `Any` keys (`NavDisplay<Any>`, `SceneStrategy<Any>`, `entry<Landing> { }` of an
/// `EntryProviderScope<Any>`): compared and written as Kotlin's `Any` values are (a key's class's `equals` and
/// `toString()` once a key of it was seen as one: [`nav_key_as_any`]), each of its object's class.
impl NavEntryKey for Rc<dyn KtObject> {
    fn key_value(&self) -> &dyn Any {
        KtObject::as_any(&**self)
    }
    fn key_class_name(&self) -> &'static str {
        let any = KtObject::as_any(&**self);
        macro_rules! named {
            ($($t:ty => $name:literal),*) => {$(
                if any.is::<$t>() {
                    return $name;
                }
            )*};
        }
        named!(String => "kotlin.String", i32 => "kotlin.Int", i64 => "kotlin.Long", char => "kotlin.Char",
            bool => "kotlin.Boolean");
        kompoz_runtime::kt::KtClassOf::kt_class_of(&**self).rust_name
    }
    fn key_to_string(&self) -> String {
        kompoz_runtime::kt::KtToString::kt_to_string(&**self)
    }
}

/// (stage 16 K4) A key of `Any` written out with its class's name (kotlinx's polymorphic serializer of `Any`): a
/// `NavKey`'s seen as one in this process, or one of a class a configuration in effect has
/// (`polymorphic(Any::class) { subclass(…) }`); none for another class's (kotlinx: no serializer of it).
pub(crate) fn save_any_key(key: &Rc<dyn KtObject>) -> Option<SavedValue> {
    let any = KtObject::as_any(&**key);
    let (name, value) = match ANY_SAVERS.with(|s| s.borrow().get(&any.type_id()).copied()) {
        Some((name, save)) => (name, save(any)),
        None => kompoz_lifecycle::polymorphic_saver::<dyn KtObject>(any)?,
    };
    Some(SavedValue::map([("type", SavedValue::from(name)), ("value", value)]))
}

/// A key of `Any` read back: by a configuration's serializers module (`polymorphic(Any::class) { subclass(…) }`), else
/// by its class if it is a [`NavKey`]'s seen in this process or registered.
pub(crate) fn restore_any_key(saved: &SavedValue) -> Option<Rc<dyn KtObject>> {
    let name = saved.get("type").as_str()?;
    if let Some(restore) = kompoz_lifecycle::polymorphic_restorer::<dyn KtObject>(name) {
        return restore(saved.get("value"));
    }
    restore_any_nav_key(saved).map(nav_key_as_any)
}

kompoz_runtime::tls::thread_local! {
    /// What saves a key held as `Any`, by its class (a `NavKey`'s noted as its keys are seen, `note_nav_key`).
    static ANY_SAVERS: RefCell<HashMap<std::any::TypeId, (&'static str, fn(&dyn Any) -> SavedValue)>> =
        RefCell::new(HashMap::new());
}

pub(crate) fn note_any_saver<K: Saveable + 'static>() {
    fn save<K: Saveable + 'static>(v: &dyn Any) -> SavedValue {
        v.downcast_ref::<K>().map(Saveable::save).unwrap_or(SavedValue::Null)
    }
    ANY_SAVERS.with(|s| {
        s.borrow_mut().entry(std::any::TypeId::of::<K>()).or_insert((std::any::type_name::<K>(), save::<K>));
    });
}

macro_rules! plain_keys {
    ($($t:ty => $name:literal),*) => {$(
        impl NavEntryKey for $t {
            fn key_value(&self) -> &dyn Any {
                self
            }
            fn key_class_name(&self) -> &'static str {
                $name
            }
            fn key_to_string(&self) -> String {
                self.to_string()
            }
        }
    )*};
}
plain_keys!(
    String => "kotlin.String", &'static str => "kotlin.String", i32 => "kotlin.Int", i64 => "kotlin.Long",
    u32 => "kotlin.UInt", u64 => "kotlin.ULong", usize => "kotlin.Long", char => "kotlin.Char", bool => "kotlin.Boolean"
);

/// Kotlin's `defaultContentKey(key)` (`"$key:${key::class}"`): what tells an entry's content apart by default.
pub fn default_content_key<T: NavEntryKey>(key: &T) -> kompoz_ui::layout::SlotKey {
    kompoz_ui::layout::SlotKey::new(format!("{}:class {}", key.key_to_string(), key.key_class_name()))
}
