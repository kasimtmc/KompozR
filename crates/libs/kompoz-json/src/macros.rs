//! [`json_of!`](crate::json_of): an element written as JSON in Rust — what kotlinx's `buildJsonObject { … }` and
//! `buildJsonArray { … }` build, where Kotlin has builders because it has no literal syntax for JSON.

/// An element written as JSON (a [`JsonElement`](crate::JsonElement)): objects, arrays, `null`, and any Rust value
/// that becomes an element where a value goes — a string, a number, a boolean, an `Option` (none is null), a `Vec`, a
/// slice, a `HashMap` or `BTreeMap` with text keys, an element, a reference to any of these (`impl
/// Into<JsonElement>`). A key is a string or any expression of text (`AsRef<str>`: a variable, `format!(…)`, `(a.b)`);
/// a trailing comma is allowed.
///
/// What kotlinx builds with `buildJsonObject` and `buildJsonArray` (each object's members in the order written, a key
/// written twice keeping its first place and its last value, as theirs):
///
/// ```
/// use kompoz_json::{build_json_object, json_of};
///
/// let id = 7;
/// let name: Option<&str> = None;
/// let request = json_of!({
///     "id": id,
///     "method": "devices.list",
///     "params": { "online": true, "name": name, "limit": 10 * 2 },
///     "fields": ["name", "address"],
/// });
/// assert_eq!(request.to_string(),
///            r#"{"id":7,"method":"devices.list","params":{"online":true,"name":null,"limit":20},"fields":["name","address"]}"#);
///
/// // The same, as kotlinx builds it:
/// let built = build_json_object(|o| {
///     o.put("id", id);
///     o.put("method", "devices.list");
///     o.put_json_object("params", |p| {
///         p.put("online", true);
///         p.put("name", name);
///         p.put("limit", 10 * 2);
///     });
///     o.put_json_array("fields", |a| {
///         a.add("name");
///         a.add("address");
///     });
/// });
/// assert_eq!(request, built.into());
/// ```
///
/// Named `json_of!` (Kotlin's `listOf`, `mapOf`: a value *of* what is written), not `json!`: an app moving from
/// serde_json has both while it moves, and `kompoz::json` is the library's module.
#[macro_export]
macro_rules! json_of {
    // ---- Arrays: the elements gathered as expressions, one at a time ----
    (@array [$($done:expr,)*]) => {
        $crate::__private::array(::std::vec![$($done,)*])
    };
    // (one token: null, a nested array or object, a literal, a variable)
    (@array [$($done:expr,)*] $next:tt $(, $($rest:tt)*)?) => {
        $crate::json_of!(@array [$($done,)* $crate::json_of!($next),] $($($rest)*)?)
    };
    (@array [$($done:expr,)*] $next:expr $(, $($rest:tt)*)?) => {
        $crate::json_of!(@array [$($done,)* $crate::__private::element($next),] $($($rest)*)?)
    };

    // ---- Objects: each member put, its key's tokens gathered up to its `:` ----
    (@object $object:ident ()) => {};
    (@object $object:ident () $key:tt : $value:tt $(, $($rest:tt)*)?) => {
        $object.put($crate::__private::key(&$key), $crate::json_of!($value));
        $crate::json_of!(@object $object () $($($rest)*)?);
    };
    (@object $object:ident () $key:tt : $value:expr $(, $($rest:tt)*)?) => {
        $object.put($crate::__private::key(&$key), $crate::__private::element($value));
        $crate::json_of!(@object $object () $($($rest)*)?);
    };
    (@object $object:ident ($($key:tt)+) : $value:tt $(, $($rest:tt)*)?) => {
        $object.put($crate::__private::key(&($($key)+)), $crate::json_of!($value));
        $crate::json_of!(@object $object () $($($rest)*)?);
    };
    (@object $object:ident ($($key:tt)+) : $value:expr $(, $($rest:tt)*)?) => {
        $object.put($crate::__private::key(&($($key)+)), $crate::__private::element($value));
        $crate::json_of!(@object $object () $($($rest)*)?);
    };
    (@object $object:ident ($($key:tt)+)) => {
        ::core::compile_error!(::core::concat!(
            "json_of!: the key `", ::core::stringify!($($key)+), "` has no `: value`"
        ));
    };
    (@object $object:ident ($($key:tt)*) $next:tt $($rest:tt)*) => {
        $crate::json_of!(@object $object ($($key)* $next) $($rest)*)
    };

    // ---- The forms ----
    (null) => {
        $crate::JsonNull
    };
    // (every element one token: no step per element)
    ([$($element:tt),* $(,)?]) => {
        $crate::JsonElement::Array($crate::__private::array(::std::vec![$($crate::json_of!($element)),*]))
    };
    ([$($elements:tt)*]) => {
        $crate::JsonElement::Array($crate::json_of!(@array [] $($elements)*))
    };
    ({$($members:tt)*}) => {{
        #[allow(unused_mut)]
        let mut object = $crate::JsonObjectBuilder::new();
        $crate::json_of!(@object object () $($members)*);
        $crate::JsonElement::Object(object.build())
    }};
    ($other:expr) => {
        $crate::__private::element($other)
    };
}

/// What [`json_of!`](crate::json_of)'s expansion calls (not an API).
#[doc(hidden)]
pub mod __private {
    use crate::{JsonArray, JsonElement};

    /// A key's text.
    #[doc(hidden)]
    #[inline]
    pub fn key<K: AsRef<str> + ?Sized>(key: &K) -> &str {
        key.as_ref()
    }

    /// A value as an element.
    #[doc(hidden)]
    #[inline]
    pub fn element(value: impl Into<JsonElement>) -> JsonElement {
        value.into()
    }

    /// An array of elements.
    #[doc(hidden)]
    #[inline]
    pub fn array(items: Vec<JsonElement>) -> JsonArray {
        JsonArray::from_vec(items)
    }
}
