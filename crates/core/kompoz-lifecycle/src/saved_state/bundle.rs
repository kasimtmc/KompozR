//! (stage 20) Android's `android.os.Bundle` as KompozR has it: the [`SavedState`] (savedstate's `typealias SavedState =
//! Bundle` on Android), with Android's getters ([`BundleGetters`]) and setters ([`BundleSetters`]) and core-ktx's
//! `bundleOf` ([`bundle_of`]). Navigation's arguments (`entry.arguments?.getInt("n")`) and an intent's extras or a
//! broadcast's result extras (kompoz-broadcast) are these.

use super::SavedState;
use kompoz_runtime::SavedValue;
use kompoz_runtime::kt::{KtObject, MutableList};
use std::rc::Rc;

/// Android's `android.os.Bundle`: the [`SavedState`] (savedstate's `typealias SavedState = Bundle` on Android), what
/// Android code names it (NavigationSamples' `NavType.put(bundle: Bundle, …)`, a broadcast's `setResultExtras(bundle)`).
pub type Bundle = SavedState;

/// Android's `Bundle` getters on a [`SavedState`] (Kotlin's `entry.arguments?.getInt("n")`): a number or bool not
/// there (or not of the type) is 0 / `false`, as Android's; a string, an array, a list, a bundle, none.
pub trait BundleGetters {
    /// Whether it has `key` (Android's `containsKey`).
    fn contains_key(&self, key: &str) -> bool;
    /// Its keys (Android's `keySet`).
    fn key_set(&self) -> Vec<String>;
    fn get_int(&self, key: &str) -> i32;
    fn get_long(&self, key: &str) -> i64;
    fn get_float(&self, key: &str) -> f32;
    fn get_double(&self, key: &str) -> f64;
    fn get_boolean(&self, key: &str) -> bool;
    fn get_string(&self, key: &str) -> Option<String>;
    fn get_int_array(&self, key: &str) -> Option<Vec<i32>>;
    fn get_long_array(&self, key: &str) -> Option<Vec<i64>>;
    fn get_float_array(&self, key: &str) -> Option<Vec<f32>>;
    fn get_double_array(&self, key: &str) -> Option<Vec<f64>>;
    fn get_boolean_array(&self, key: &str) -> Option<Vec<bool>>;
    fn get_string_array(&self, key: &str) -> Option<Vec<String>>;
    /// (stage 20) A list of strings (Android's `getStringArrayList`: an `ArrayList<String>`).
    fn get_string_array_list(&self, key: &str) -> Option<Vec<String>>;
    /// (stage 20) A list of numbers (Android's `getIntegerArrayList`).
    fn get_integer_array_list(&self, key: &str) -> Option<Vec<i32>>;
    /// (stage 20) A bundle under `key` (Android's `getBundle`): a copy of it.
    fn get_bundle(&self, key: &str) -> Option<Bundle>;
}

impl BundleGetters for SavedState {
    fn contains_key(&self, key: &str) -> bool {
        self.read(|r| r.contains(key))
    }
    fn key_set(&self) -> Vec<String> {
        self.read(|r| r.to_map().into_keys().collect())
    }
    fn get_int(&self, key: &str) -> i32 {
        self.read(|r| r.get_int_or_null(key)).unwrap_or(0)
    }
    fn get_long(&self, key: &str) -> i64 {
        self.read(|r| r.get_long_or_null(key)).unwrap_or(0)
    }
    fn get_float(&self, key: &str) -> f32 {
        self.read(|r| r.get_float_or_null(key)).unwrap_or(0.0)
    }
    fn get_double(&self, key: &str) -> f64 {
        self.read(|r| r.get_double_or_null(key)).unwrap_or(0.0)
    }
    fn get_boolean(&self, key: &str) -> bool {
        self.read(|r| r.get_boolean_or_null(key)).unwrap_or(false)
    }
    fn get_string(&self, key: &str) -> Option<String> {
        self.read(|r| r.get_string_or_null(key))
    }
    fn get_int_array(&self, key: &str) -> Option<Vec<i32>> {
        self.read(|r| r.get_int_array_or_null(key))
    }
    fn get_long_array(&self, key: &str) -> Option<Vec<i64>> {
        self.read(|r| r.get_long_array_or_null(key))
    }
    fn get_float_array(&self, key: &str) -> Option<Vec<f32>> {
        self.read(|r| r.get_float_array_or_null(key))
    }
    fn get_double_array(&self, key: &str) -> Option<Vec<f64>> {
        self.read(|r| r.get_double_array_or_null(key))
    }
    fn get_boolean_array(&self, key: &str) -> Option<Vec<bool>> {
        self.read(|r| r.get_boolean_array_or_null(key))
    }
    fn get_string_array(&self, key: &str) -> Option<Vec<String>> {
        self.read(|r| r.get_string_array_or_null(key))
    }
    fn get_string_array_list(&self, key: &str) -> Option<Vec<String>> {
        self.read(|r| r.get_string_list_or_null(key))
    }
    fn get_integer_array_list(&self, key: &str) -> Option<Vec<i32>> {
        self.read(|r| r.get_int_list_or_null(key))
    }
    fn get_bundle(&self, key: &str) -> Option<Bundle> {
        self.read(|r| r.get_saved_state_or_null(key))
    }
}

/// Android's `Bundle` setters on a [`SavedState`] (NavigationSamples' WrappedUUIDNavType: `bundle.putString(key, …)`;
/// a broadcast's result extras: `putStringArrayList(key, uris)`).
pub trait BundleSetters {
    fn put_int(&self, key: &str, value: i32);
    fn put_long(&self, key: &str, value: i64);
    fn put_float(&self, key: &str, value: f32);
    fn put_double(&self, key: &str, value: f64);
    fn put_boolean(&self, key: &str, value: bool);
    /// A null `value` is kept as a null (Android's `putString(key, null)`).
    fn put_string(&self, key: &str, value: Option<String>);
    /// (stage 20) A list of strings (Android's `putStringArrayList`); a null one kept as a null.
    fn put_string_array_list(&self, key: &str, value: Option<Vec<String>>);
    /// (stage 20) An array of strings (Android's `putStringArray`); a null one kept as a null.
    fn put_string_array(&self, key: &str, value: Option<Vec<String>>);
    /// (stage 20) An array of numbers (Android's `putIntArray`); a null one kept as a null.
    fn put_int_array(&self, key: &str, value: Option<Vec<i32>>);
    /// (stage 20) An array of numbers (Android's `putLongArray`); a null one kept as a null.
    fn put_long_array(&self, key: &str, value: Option<Vec<i64>>);
    /// (stage 20) A bundle under `key` (Android's `putBundle`: its contents as they are now); a null one kept as a null.
    fn put_bundle(&self, key: &str, value: Option<Bundle>);
    /// (stage 20) All of `bundle`'s values (Android's `putAll`: replacing those of the same keys).
    fn put_all(&self, bundle: &Bundle);
    /// (stage 20) Takes the value under `key` away (Android's `remove`).
    fn remove(&self, key: &str);
}

impl BundleSetters for SavedState {
    fn put_int(&self, key: &str, value: i32) {
        self.write(|w| w.put_int(key, value));
    }
    fn put_long(&self, key: &str, value: i64) {
        self.write(|w| w.put_long(key, value));
    }
    fn put_float(&self, key: &str, value: f32) {
        self.write(|w| w.put_float(key, value));
    }
    fn put_double(&self, key: &str, value: f64) {
        self.write(|w| w.put_double(key, value));
    }
    fn put_boolean(&self, key: &str, value: bool) {
        self.write(|w| w.put_boolean(key, value));
    }
    fn put_string(&self, key: &str, value: Option<String>) {
        match value {
            Some(v) => self.write(|w| w.put_string(key, v)),
            None => self.write(|w| w.put_null(key)),
        }
    }
    fn put_string_array_list(&self, key: &str, value: Option<Vec<String>>) {
        match value {
            Some(v) => self.write(|w| w.put_string_list(key, v)),
            None => self.write(|w| w.put_null(key)),
        }
    }
    fn put_string_array(&self, key: &str, value: Option<Vec<String>>) {
        match value {
            Some(v) => self.write(|w| w.put_string_array(key, v)),
            None => self.write(|w| w.put_null(key)),
        }
    }
    fn put_int_array(&self, key: &str, value: Option<Vec<i32>>) {
        match value {
            Some(v) => self.write(|w| w.put_int_array(key, v)),
            None => self.write(|w| w.put_null(key)),
        }
    }
    fn put_long_array(&self, key: &str, value: Option<Vec<i64>>) {
        match value {
            Some(v) => self.write(|w| w.put_long_array(key, v)),
            None => self.write(|w| w.put_null(key)),
        }
    }
    fn put_bundle(&self, key: &str, value: Option<Bundle>) {
        match value {
            Some(v) => self.write(|w| w.put_saved_state(key, &v)),
            None => self.write(|w| w.put_null(key)),
        }
    }
    fn put_all(&self, bundle: &Bundle) {
        self.write(|w| w.put_all(bundle));
    }
    fn remove(&self, key: &str) {
        self.write(|w| w.remove(key));
    }
}

/// A Kotlin value as a bundle holds it (core-ktx's `bundleOf`'s types); none of a type a bundle can't hold.
fn bundle_value(value: &dyn KtObject) -> Option<SavedValue> {
    let any = value.as_any();
    macro_rules! scalar {
        ($($t:ty => $f:expr),* $(,)?) => {
            $(if let Some(v) = any.downcast_ref::<$t>() {
                #[allow(clippy::redundant_closure_call)]
                return Some(($f)(v));
            })*
        };
    }
    macro_rules! list {
        ($($t:ty => $f:expr),* $(,)?) => {
            $(if let Some(v) = any.downcast_ref::<Vec<$t>>() {
                return Some(SavedValue::list(v.iter().map($f)));
            }
            if let Some(v) = any.downcast_ref::<MutableList<$t>>() {
                return Some(SavedValue::list(v.to_vec().iter().map($f)));
            }
            if let Some(v) = any.downcast_ref::<Rc<[$t]>>() {
                return Some(SavedValue::list(v.iter().map($f)));
            })*
        };
    }
    scalar!(
        bool => |v: &bool| SavedValue::Bool(*v),
        i8 => |v: &i8| SavedValue::Int(*v as i64),
        i16 => |v: &i16| SavedValue::Int(*v as i64),
        i32 => |v: &i32| SavedValue::Int(*v as i64),
        i64 => |v: &i64| SavedValue::Int(*v),
        f32 => |v: &f32| SavedValue::from(*v),
        f64 => |v: &f64| SavedValue::Double(*v),
        char => |v: &char| SavedValue::String(v.to_string()),
        String => |v: &String| SavedValue::String(v.clone()),
        &'static str => |v: &&str| SavedValue::String(v.to_string()),
        SavedState => |v: &SavedState| v.to_saved_value(),
        SavedValue => |v: &SavedValue| v.clone(),
    );
    list!(
        String => |s: &String| SavedValue::String(s.clone()),
        i32 => |n: &i32| SavedValue::Int(*n as i64),
        i64 => |n: &i64| SavedValue::Int(*n),
        f32 => |n: &f32| SavedValue::from(*n),
        f64 => |n: &f64| SavedValue::Double(*n),
        bool => |b: &bool| SavedValue::Bool(*b),
        SavedState => |s: &SavedState| s.to_saved_value(),
    );
    None
}

/// A new bundle of `pairs`, each value under its key (core-ktx's `bundleOf("uris" to arrayListOf(uri))`): a
/// boolean, a number, a character, a string, a bundle, a list or array of strings, numbers, booleans or bundles, or
/// null.
///
/// # Panics
/// A value of another type (core-ktx's IllegalArgumentException "Illegal value type … for key \"…\"").
///
/// Kotlin: `bundleOf(vararg pairs: Pair<String, Any?>): Bundle`
pub fn bundle_of(pairs: Vec<(String, Option<Rc<dyn KtObject>>)>) -> Bundle {
    let bundle = SavedState::new();
    bundle.write(|w| {
        for (key, value) in &pairs {
            match value {
                None => w.put_null(key),
                Some(v) => match bundle_value(&**v) {
                    Some(saved) => w.put_value(key, saved),
                    None => panic!(
                        "IllegalArgumentException: Illegal value type {} for key \"{key}\"",
                        v.kt_class_name()
                    ),
                },
            }
        }
    });
    bundle
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj<T: 'static>(v: T) -> Option<Rc<dyn KtObject>> {
        Some(Rc::new(v))
    }

    #[test]
    fn a_bundle_of_pairs_holds_each_value_under_its_key() {
        let inner = bundle_of(vec![("n".into(), obj(1_i32))]);
        let b = bundle_of(vec![
            ("uris".into(), obj(MutableList::from_vec(vec!["file:///a".to_string(), "file:///b".to_string()]))),
            ("count".into(), obj(2_i32)),
            ("big".into(), obj(1_i64 << 40)),
            ("ok".into(), obj(true)),
            ("name".into(), obj("x".to_string())),
            ("ratio".into(), obj(0.5_f32)),
            ("none".into(), None),
            ("inner".into(), obj(inner)),
            ("ids".into(), obj(vec![1_i64, 2])),
        ]);
        assert_eq!(b.get_string_array_list("uris"), Some(vec!["file:///a".to_string(), "file:///b".to_string()]));
        assert_eq!((b.get_int("count"), b.get_long("big"), b.get_boolean("ok")), (2, 1 << 40, true));
        assert_eq!((b.get_string("name"), b.get_float("ratio")), (Some("x".into()), 0.5));
        assert!(b.contains_key("none") && b.get_string("none").is_none());
        assert_eq!(b.get_bundle("inner").map(|i| i.get_int("n")), Some(1));
        assert_eq!(b.get_long_array("ids"), Some(vec![1, 2]));
        assert_eq!(b.key_set().len(), 9);
    }

    #[test]
    #[should_panic(expected = "Illegal value type")]
    fn a_value_a_bundle_cant_hold_is_refused() {
        struct Other;
        bundle_of(vec![("o".into(), obj(Other))]);
    }

    #[test]
    fn the_setters_write_what_the_getters_read() {
        let b = Bundle::new();
        b.put_string_array_list("l", Some(vec!["a".into()]));
        b.put_int_array("i", Some(vec![1, 2]));
        b.put_bundle("b", Some(bundle_of(vec![("k".into(), obj(3_i32))])));
        b.put_string("s", None);
        assert_eq!(b.get_string_array_list("l"), Some(vec!["a".to_string()]));
        assert_eq!(b.get_int_array("i"), Some(vec![1, 2]));
        assert_eq!(b.get_bundle("b").map(|x| x.get_int("k")), Some(3));
        assert!(b.contains_key("s"));
        b.remove("s");
        assert!(!b.contains_key("s"));
        let c = Bundle::new();
        c.put_all(&b);
        assert_eq!(c.key_set(), b.key_set());
    }
}
