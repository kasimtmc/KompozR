//! Preferences DataStore's data: [`Preferences`] (a map of typed keys to values), [`MutablePreferences`] (what
//! `edit` changes), the keys of each type and the factories of both.

use crate::{DataStore, DataStoreError};
use kompoz_runtime::kt::{KtMap, KtSet};
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

/// A preference's value (what Kotlin's `Preferences.asMap()` holds as `Any`): one of the eight types a preferences
/// file keeps.
#[derive(Clone, Debug)]
pub enum PreferencesValue {
    Boolean(bool),
    Float(f32),
    Int(i32),
    Long(i64),
    Double(f64),
    String(String),
    /// A set of strings, in the order they were added (Kotlin's `Set<String>`).
    StringSet(KtSet<String>),
    ByteArray(Vec<u8>),
}

/// Kotlin's `equals` of the boxed values: floats equal by their bits (NaN equal to itself, `0.0` not to `-0.0`), byte
/// arrays by their contents (DataStore's `MutablePreferences.equals`), a set to one of the same strings in any order.
impl PartialEq for PreferencesValue {
    fn eq(&self, other: &Self) -> bool {
        use PreferencesValue::*;
        match (self, other) {
            (Boolean(a), Boolean(b)) => a == b,
            (Float(a), Float(b)) => a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
            (Double(a), Double(b)) => a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
            (Int(a), Int(b)) => a == b,
            (Long(a), Long(b)) => a == b,
            (String(a), String(b)) => a == b,
            (StringSet(a), StringSet(b)) => a == b,
            (ByteArray(a), ByteArray(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for PreferencesValue {
    /// Kotlin's `toString()` of the value (DataStore's `Preferences.toString()` writes them so).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use PreferencesValue::*;
        let join = |items: Vec<std::string::String>| items.join(", ");
        match self {
            Boolean(v) => write!(f, "{v}"),
            Float(v) => f.write_str(&kotlin_float(*v as f64, true)),
            Double(v) => f.write_str(&kotlin_float(*v, false)),
            Int(v) => write!(f, "{v}"),
            Long(v) => write!(f, "{v}"),
            String(v) => f.write_str(v),
            StringSet(v) => write!(f, "[{}]", join(v.iter().cloned().collect())),
            ByteArray(v) => write!(f, "[{}]", join(v.iter().map(|b| (*b as i8).to_string()).collect())),
        }
    }
}

/// A float as Kotlin prints it: always with a fraction (`1.0`), `NaN`, `Infinity`.
fn kotlin_float(v: f64, single: bool) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let text = if single { format!("{}", v as f32) } else { format!("{v}") };
    if text.contains('.') || text.contains('e') { text } else { format!("{text}.0") }
}

mod sealed {
    pub trait Sealed {}
}

/// The types a preference may have: `bool`, `i32`, `i64`, `f32`, `f64`, `String`, a set of strings
/// (`KtSet<String>`, Kotlin's `Set<String>`) and bytes (`Vec<u8>`, Kotlin's `ByteArray`) — the eight a preferences
/// file keeps, each with its key function ([`boolean_preferences_key`] …).
pub trait PreferenceValue: sealed::Sealed + Clone + Send + Sync + 'static {
    #[doc(hidden)]
    fn into_value(self) -> PreferencesValue;
    #[doc(hidden)]
    fn from_value(value: &PreferencesValue) -> Option<Self>;
}

macro_rules! preference_value {
    ($t:ty, $variant:ident) => {
        impl sealed::Sealed for $t {}
        impl PreferenceValue for $t {
            fn into_value(self) -> PreferencesValue {
                PreferencesValue::$variant(self)
            }
            fn from_value(value: &PreferencesValue) -> Option<Self> {
                match value {
                    PreferencesValue::$variant(v) => Some(v.clone()),
                    _ => None,
                }
            }
        }
    };
}

preference_value!(bool, Boolean);
preference_value!(f32, Float);
preference_value!(i32, Int);
preference_value!(i64, Long);
preference_value!(f64, Double);
preference_value!(String, String);
preference_value!(KtSet<String>, StringSet);
preference_value!(Vec<u8>, ByteArray);

/// A preference's key: its name and its value's type (DataStore's `Preferences.Key<T>`, made by
/// [`int_preferences_key`] and the others). Keys are equal by their names alone, as DataStore's: an `Int` key and a
/// `String` key of one name are the same preference (reading it as the other type gives none). Clones are the same
/// key; keep one as a constant of the app's (`static DARK: LazyLock<PreferencesKey<bool>> = …`, or make it where it
/// is used: making one is a name and nothing else).
///
/// Kotlin: `Preferences.Key`
pub struct PreferencesKey<T> {
    name: Arc<str>,
    _type: PhantomData<fn() -> T>,
}

impl<T> PreferencesKey<T> {
    fn new(name: &str) -> PreferencesKey<T> {
        PreferencesKey { name: name.into(), _type: PhantomData }
    }

    /// Its name, the preference's in the file.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl<T: PreferenceValue> PreferencesKey<T> {
    /// The key with a value, for [`preferences_of`] and [`MutablePreferences::put_all`] (Kotlin's infix `key to
    /// value`).
    pub fn to(&self, value: T) -> PreferencesPair {
        PreferencesPair { name: self.name.to_string(), value: value.into_value() }
    }
}

impl<T> Clone for PreferencesKey<T> {
    fn clone(&self) -> Self {
        PreferencesKey { name: self.name.clone(), _type: PhantomData }
    }
}

/// Equal by their names (DataStore's `Key.equals`).
impl<T, U> PartialEq<PreferencesKey<U>> for PreferencesKey<T> {
    fn eq(&self, other: &PreferencesKey<U>) -> bool {
        self.name == other.name
    }
}

impl<T> Eq for PreferencesKey<T> {}

impl<T> std::hash::Hash for PreferencesKey<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl<T> fmt::Display for PreferencesKey<T> {
    /// Its name (DataStore's `Key.toString()`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl<T> fmt::Debug for PreferencesKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PreferencesKey({:?})", self.name)
    }
}

/// A key of a `Boolean` preference.
///
/// Kotlin: `booleanPreferencesKey(name: String): Preferences.Key<Boolean>`
pub fn boolean_preferences_key(name: &str) -> PreferencesKey<bool> {
    PreferencesKey::new(name)
}

/// A key of an `Int` preference.
///
/// Kotlin: `intPreferencesKey(name: String): Preferences.Key<Int>`
pub fn int_preferences_key(name: &str) -> PreferencesKey<i32> {
    PreferencesKey::new(name)
}

/// A key of a `Long` preference.
///
/// Kotlin: `longPreferencesKey(name: String): Preferences.Key<Long>`
pub fn long_preferences_key(name: &str) -> PreferencesKey<i64> {
    PreferencesKey::new(name)
}

/// A key of a `Float` preference.
///
/// Kotlin: `floatPreferencesKey(name: String): Preferences.Key<Float>`
pub fn float_preferences_key(name: &str) -> PreferencesKey<f32> {
    PreferencesKey::new(name)
}

/// A key of a `Double` preference.
///
/// Kotlin: `doublePreferencesKey(name: String): Preferences.Key<Double>`
pub fn double_preferences_key(name: &str) -> PreferencesKey<f64> {
    PreferencesKey::new(name)
}

/// A key of a `String` preference.
///
/// Kotlin: `stringPreferencesKey(name: String): Preferences.Key<String>`
pub fn string_preferences_key(name: &str) -> PreferencesKey<String> {
    PreferencesKey::new(name)
}

/// A key of a `Set<String>` preference (its strings in the order they were added).
///
/// Kotlin: `stringSetPreferencesKey(name: String): Preferences.Key<Set<String>>`
pub fn string_set_preferences_key(name: &str) -> PreferencesKey<KtSet<String>> {
    PreferencesKey::new(name)
}

/// A key of a `ByteArray` preference.
///
/// Kotlin: `byteArrayPreferencesKey(name: String): Preferences.Key<ByteArray>`
pub fn byte_array_preferences_key(name: &str) -> PreferencesKey<Vec<u8>> {
    PreferencesKey::new(name)
}

/// A preference's key with its value (DataStore's `Preferences.Pair`, made by [`PreferencesKey::to`]).
///
/// Kotlin: `Preferences.Pair`
#[derive(Clone, PartialEq, Debug)]
pub struct PreferencesPair {
    name: String,
    value: PreferencesValue,
}

/// Preferences: a map of keys to values, immutable (DataStore's `Preferences`, what a preferences store keeps): read
/// by key ([`get`](Preferences::get)); changed through [`MutablePreferences`] (a store's
/// [`edit`](DataStore::edit)). Its entries keep the order they were put in (the file's). Equal to preferences of the
/// same keys and values in any order. Clones share their entries.
#[derive(Clone, Default)]
pub struct Preferences {
    entries: Arc<Vec<(String, PreferencesValue)>>,
}

impl Preferences {
    /// `key`'s value; none if there is none, or it is of another type (a file written by another version of the
    /// app: Kotlin's unchecked cast would throw as the value is used).
    ///
    /// Kotlin: `get(key: Preferences.Key<T>): T?`
    pub fn get<T: PreferenceValue>(&self, key: &PreferencesKey<T>) -> Option<T> {
        self.value(key.name()).and_then(T::from_value)
    }

    /// Whether there is a value for `key` (of any type).
    ///
    /// Kotlin: `contains(key: Preferences.Key<T>): Boolean`
    pub fn contains<T>(&self, key: &PreferencesKey<T>) -> bool {
        self.value(key.name()).is_some()
    }

    /// Every preference: its name and value, in order (Kotlin's `asMap()`, its keys' names).
    ///
    /// Kotlin: `asMap(): Map<Preferences.Key<*>, Any>`
    pub fn as_map(&self) -> KtMap<String, PreferencesValue> {
        self.entries.iter().cloned().collect()
    }

    /// The preference named `name`'s value, of whichever type.
    pub fn value(&self, name: &str) -> Option<&PreferencesValue> {
        self.entries.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// How many preferences there are.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// A mutable copy (Kotlin's `toMutablePreferences()`).
    ///
    /// Kotlin: `toMutablePreferences(): MutablePreferences`
    pub fn to_mutable_preferences(&self) -> MutablePreferences {
        MutablePreferences { preferences: self.clone() }
    }

    /// An immutable copy (Kotlin's `toPreferences()`; preferences are immutable: itself).
    ///
    /// Kotlin: `toPreferences(): Preferences`
    pub fn to_preferences(&self) -> Preferences {
        self.clone()
    }

    pub(crate) fn entries(&self) -> &[(String, PreferencesValue)] {
        &self.entries
    }

    pub(crate) fn from_entries(entries: Vec<(String, PreferencesValue)>) -> Preferences {
        Preferences { entries: Arc::new(entries) }
    }
}

/// The same keys with equal values, in any order (DataStore's `MutablePreferences.equals`).
impl PartialEq for Preferences {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.entries, &other.entries)
            || (self.entries.len() == other.entries.len()
                && other.entries.iter().all(|(name, value)| self.value(name) == Some(value)))
    }
}

impl fmt::Display for Preferences {
    /// DataStore's `toString()`: `{`, a line `  name = value` each, `}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lines: Vec<String> = self.entries.iter().map(|(n, v)| format!("  {n} = {v}")).collect();
        write!(f, "{{\n{}\n}}", lines.join(",\n"))
    }
}

impl fmt::Debug for Preferences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.entries.iter().map(|(n, v)| (n, v))).finish()
    }
}

/// Preferences being changed (DataStore's `MutablePreferences`): what a store's [`edit`](DataStore::edit) gives its
/// transform, and [`mutable_preferences_of`] makes. Reads as [`Preferences`] (it derefs to them).
#[derive(Clone, Default, PartialEq)]
pub struct MutablePreferences {
    preferences: Preferences,
}

impl std::ops::Deref for MutablePreferences {
    type Target = Preferences;
    fn deref(&self) -> &Preferences {
        &self.preferences
    }
}

impl MutablePreferences {
    fn entries_mut(&mut self) -> &mut Vec<(String, PreferencesValue)> {
        Arc::make_mut(&mut self.preferences.entries)
    }

    fn put(&mut self, name: &str, value: PreferencesValue) {
        let entries = self.entries_mut();
        match entries.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = value,
            None => entries.push((name.to_string(), value)),
        }
    }

    /// `key`'s value set (Kotlin's `prefs[key] = value`); one of another type before is replaced.
    ///
    /// Kotlin: `set(key: Preferences.Key<T>, value: T)`
    pub fn set<T: PreferenceValue>(&mut self, key: &PreferencesKey<T>, value: T) {
        self.put(key.name(), value.into_value());
    }

    /// Every preference of `prefs` set here (Kotlin's `prefs += other`).
    ///
    /// Kotlin: `plusAssign(prefs: Preferences)`
    pub fn plus_assign(&mut self, prefs: &Preferences) {
        for (name, value) in prefs.entries() {
            self.put(name, value.clone());
        }
    }

    /// `pair`'s value set (Kotlin's `prefs += key to value`).
    ///
    /// Kotlin: `plusAssign(pair: Preferences.Pair<*>)`
    pub fn plus_assign_pair(&mut self, pair: PreferencesPair) {
        self.put(&pair.name, pair.value);
    }

    /// `key`'s value removed (Kotlin's `prefs -= key`).
    ///
    /// Kotlin: `minusAssign(key: Preferences.Key<*>)`
    pub fn minus_assign<T>(&mut self, key: &PreferencesKey<T>) {
        self.entries_mut().retain(|(n, _)| n != key.name());
    }

    /// Each pair's value set (Kotlin's `putAll(vararg pairs)`).
    ///
    /// Kotlin: `putAll(vararg pairs: Preferences.Pair<*>)`
    pub fn put_all(&mut self, pairs: impl IntoIterator<Item = PreferencesPair>) {
        for pair in pairs {
            self.plus_assign_pair(pair);
        }
    }

    /// `key`'s value removed; what it was, if it was of `key`'s type.
    ///
    /// Kotlin: `remove(key: Preferences.Key<T>): T`
    pub fn remove<T: PreferenceValue>(&mut self, key: &PreferencesKey<T>) -> Option<T> {
        let entries = self.entries_mut();
        let at = entries.iter().position(|(n, _)| n == key.name())?;
        T::from_value(&entries.remove(at).1)
    }

    /// Every preference removed.
    ///
    /// Kotlin: `clear()`
    pub fn clear(&mut self) {
        self.entries_mut().clear();
    }
}

impl std::ops::AddAssign<&Preferences> for MutablePreferences {
    fn add_assign(&mut self, prefs: &Preferences) {
        self.plus_assign(prefs);
    }
}

impl std::ops::AddAssign<PreferencesPair> for MutablePreferences {
    fn add_assign(&mut self, pair: PreferencesPair) {
        self.plus_assign_pair(pair);
    }
}

impl<T> std::ops::SubAssign<&PreferencesKey<T>> for MutablePreferences {
    fn sub_assign(&mut self, key: &PreferencesKey<T>) {
        self.minus_assign(key);
    }
}

impl fmt::Display for MutablePreferences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.preferences.fmt(f)
    }
}

impl fmt::Debug for MutablePreferences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.preferences.fmt(f)
    }
}

impl From<MutablePreferences> for Preferences {
    fn from(m: MutablePreferences) -> Preferences {
        m.preferences
    }
}

/// Preferences without any (a preferences store's data without a file).
///
/// Kotlin: `emptyPreferences(): Preferences`
pub fn empty_preferences() -> Preferences {
    Preferences::default()
}

/// Preferences of these pairs (`preferencesOf(KEY to 1)`).
///
/// Kotlin: `preferencesOf(vararg pairs: Preferences.Pair<*>): Preferences`
pub fn preferences_of(pairs: impl IntoIterator<Item = PreferencesPair>) -> Preferences {
    mutable_preferences_of(pairs).into()
}

/// Mutable preferences of these pairs.
///
/// Kotlin: `mutablePreferencesOf(vararg pairs: Preferences.Pair<*>): MutablePreferences`
pub fn mutable_preferences_of(pairs: impl IntoIterator<Item = PreferencesPair>) -> MutablePreferences {
    let mut prefs = MutablePreferences::default();
    prefs.put_all(pairs);
    prefs
}

impl DataStore<Preferences> {
    /// The preferences changed by `transform` as one transaction (DataStore's `edit`): `transform` given them as
    /// [`MutablePreferences`], what it leaves written atomically (nothing written if it changed nothing); the
    /// preferences given here once durable. Serialized with every other change of the store, as
    /// [`update_data`](DataStore::update_data) (whose transform may suspend). A failure throws, as Kotlin's (see
    /// `update_data`); [`try_edit`](DataStore::try_edit) gives it as an error.
    ///
    /// ```text
    /// dataStore.edit { settings ->
    ///     val count = settings[COUNTER] ?: 0
    ///     settings[COUNTER] = count + 1
    /// }
    /// ```
    ///
    /// Kotlin: `edit(transform: suspend (MutablePreferences) -> Unit): Preferences`
    pub async fn edit(&self, transform: impl FnOnce(&mut MutablePreferences)) -> Preferences {
        match self.try_edit(transform).await {
            Ok(prefs) => prefs,
            Err(e) => e.throw(),
        }
    }

    /// [`edit`](DataStore::edit), its failure given as an error (as
    /// [`try_update_data`](DataStore::try_update_data)'s).
    pub async fn try_edit(
        &self,
        transform: impl FnOnce(&mut MutablePreferences),
    ) -> Result<Preferences, DataStoreError> {
        self.try_update_data(move |prefs| {
            let mut mutable = prefs.to_mutable_preferences();
            transform(&mut mutable);
            std::future::ready(Preferences::from(mutable))
        })
        .await
    }

    /// [`edit`](DataStore::edit) of a transform that suspends (the Kotlin syntax's, where `edit`'s lambda calls a
    /// suspending function).
    #[doc(hidden)]
    pub async fn edit_async(&self, transform: impl AsyncFnOnce(&mut MutablePreferences)) -> Preferences {
        self.update_data(move |prefs| async move {
            let mut mutable = prefs.to_mutable_preferences();
            transform(&mut mutable).await;
            Preferences::from(mutable)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_their_names() {
        let a = int_preferences_key("count");
        assert_eq!(a.name(), "count");
        assert_eq!(a.to_string(), "count");
        assert_eq!(a, string_preferences_key("count"));
        assert_ne!(a, int_preferences_key("other"));
        assert_eq!(a.clone(), a);
    }

    #[test]
    fn preferences_are_read_by_typed_keys() {
        let (count, name, dark) =
            (int_preferences_key("count"), string_preferences_key("name"), boolean_preferences_key("dark"));
        let prefs = preferences_of([count.to(3), name.to("Raf".into())]);
        assert_eq!(prefs.get(&count), Some(3));
        assert_eq!(prefs.get(&name), Some("Raf".to_string()));
        assert_eq!(prefs.get(&dark), None);
        assert!(prefs.contains(&count) && !prefs.contains(&dark));
        // (another type of the same name: the same preference, none as this type)
        assert!(prefs.contains(&string_preferences_key("count")));
        assert_eq!(prefs.get(&string_preferences_key("count")), None);
        assert_eq!(prefs.len(), 2);
        assert!(empty_preferences().is_empty());
        let map = prefs.as_map();
        assert_eq!(map.as_slice()[0], ("count".to_string(), PreferencesValue::Int(3)));
    }

    #[test]
    fn mutable_preferences_change_and_freeze_into_preferences() {
        let (count, recent, token) =
            (long_preferences_key("count"), string_set_preferences_key("recent"), byte_array_preferences_key("token"));
        let before = preferences_of([count.to(1)]);
        let mut m = before.to_mutable_preferences();
        m.set(&count, 2);
        m.set(&recent, ["/b", "/a"].into_iter().map(String::from).collect());
        m += token.to(vec![1, 2]);
        // (the copy's change isn't the original's)
        assert_eq!(before.get(&count), Some(1));
        assert_eq!(m.get(&count), Some(2));
        assert_eq!(m.get(&recent).unwrap().as_slice(), ["/b", "/a"]);
        assert_eq!(m.remove(&token), Some(vec![1, 2]));
        assert_eq!(m.remove(&token), None);
        m -= &count;
        assert!(!m.contains(&count));
        let mut other = mutable_preferences_of([double_preferences_key("ratio").to(0.5)]);
        other += &Preferences::from(m.clone());
        assert_eq!(other.len(), 2);
        other.put_all([float_preferences_key("zoom").to(1.5), int_preferences_key("n").to(-1)]);
        assert_eq!(other.get(&float_preferences_key("zoom")), Some(1.5));
        other.clear();
        assert!(other.is_empty());
    }

    #[test]
    fn preferences_are_equal_by_their_entries_in_any_order() {
        let (a, b) = (int_preferences_key("a"), float_preferences_key("b"));
        assert_eq!(preferences_of([a.to(1), b.to(f32::NAN)]), preferences_of([b.to(f32::NAN), a.to(1)]));
        assert_ne!(preferences_of([b.to(0.0)]), preferences_of([b.to(-0.0)]));
        assert_ne!(preferences_of([a.to(1)]), preferences_of([a.to(1), b.to(1.0)]));
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<KtSet<String>>();
        let s = string_set_preferences_key("s");
        assert_eq!(preferences_of([s.to(set(&["x", "y"]))]), preferences_of([s.to(set(&["y", "x"]))]));
    }

    #[test]
    fn preferences_print_as_datastores() {
        let prefs = preferences_of([
            boolean_preferences_key("dark").to(true),
            float_preferences_key("zoom").to(2.0),
            byte_array_preferences_key("t").to(vec![1, 255]),
            string_set_preferences_key("s").to(["a".to_string()].into_iter().collect()),
        ]);
        assert_eq!(prefs.to_string(), "{\n  dark = true,\n  zoom = 2.0,\n  t = [1, -1],\n  s = [a]\n}");
    }
}
