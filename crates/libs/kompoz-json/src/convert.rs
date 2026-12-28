//! What becomes an element: kotlinx's overloads of `JsonPrimitive(x)`, `put(key, x)` and `add(x)` (a string, a
//! number, a boolean, an element, null), and Rust's own values beside them — a reference to any of these, an `Option`
//! (none is [`JsonNull`]), a `Vec`, a slice or an array (an array of their elements), a `HashMap` or `BTreeMap` with
//! text keys (an object): what [`json_of!`](crate::json_of) interpolates and the builders put.

use crate::element::{JsonArray, JsonElement, JsonNull, JsonObject, JsonPrimitive};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;
use std::sync::Arc;

// ---- Primitives ----

impl From<&str> for JsonPrimitive {
    fn from(s: &str) -> JsonPrimitive {
        JsonPrimitive::string(s)
    }
}

impl From<String> for JsonPrimitive {
    fn from(s: String) -> JsonPrimitive {
        JsonPrimitive::string(s)
    }
}

impl From<Arc<str>> for JsonPrimitive {
    fn from(s: Arc<str>) -> JsonPrimitive {
        JsonPrimitive::string(s)
    }
}

impl From<Cow<'_, str>> for JsonPrimitive {
    /// A string of its text (`path.to_string_lossy()`, `String::from_utf8_lossy(bytes)`).
    fn from(s: Cow<'_, str>) -> JsonPrimitive {
        JsonPrimitive::string(&*s)
    }
}

impl From<char> for JsonPrimitive {
    fn from(c: char) -> JsonPrimitive {
        JsonPrimitive::string(c.to_string())
    }
}

impl From<bool> for JsonPrimitive {
    fn from(b: bool) -> JsonPrimitive {
        JsonPrimitive::literal(if b { "true" } else { "false" })
    }
}

macro_rules! integers {
    ($($t:ty),*) => {$(
        impl From<$t> for JsonPrimitive {
            fn from(n: $t) -> JsonPrimitive {
                JsonPrimitive::literal(n.to_string())
            }
        }
    )*};
}
integers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl From<f64> for JsonPrimitive {
    /// As Kotlin writes a `Double` (`1.0`, `1.0E10`, `NaN`: a value JSON can't hold is refused where it is encoded).
    fn from(d: f64) -> JsonPrimitive {
        JsonPrimitive::literal(kompoz_runtime::kt::KtToString::kt_to_string(&d))
    }
}

impl From<f32> for JsonPrimitive {
    /// As Kotlin writes a `Float` (`0.1`, not `0.10000000149011612`).
    fn from(f: f32) -> JsonPrimitive {
        JsonPrimitive::literal(kompoz_runtime::kt::KtToString::kt_to_string(&f))
    }
}

impl<T: Clone + Into<JsonPrimitive>> From<&T> for JsonPrimitive {
    /// A primitive of the value borrowed (`&String`, `&u64`, `&JsonPrimitive`), cloned.
    fn from(v: &T) -> JsonPrimitive {
        v.clone().into()
    }
}

impl<T: Into<JsonPrimitive>> From<Option<T>> for JsonPrimitive {
    /// Kotlin's nullable: none is [`JsonNull`]'s primitive.
    fn from(v: Option<T>) -> JsonPrimitive {
        v.map_or(JsonPrimitive::NULL, Into::into)
    }
}

// ---- Elements ----

macro_rules! via_primitive {
    ($($t:ty),*) => {$(
        impl From<$t> for JsonElement {
            fn from(v: $t) -> JsonElement {
                JsonElement::Primitive(v.into())
            }
        }
    )*};
}
via_primitive!(&str, String, Arc<str>, Cow<'_, str>, char, bool, f64, f32);
via_primitive!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl From<JsonPrimitive> for JsonElement {
    fn from(p: JsonPrimitive) -> JsonElement {
        JsonElement::Primitive(p)
    }
}

impl From<JsonObject> for JsonElement {
    fn from(o: JsonObject) -> JsonElement {
        JsonElement::Object(o)
    }
}

impl From<JsonArray> for JsonElement {
    fn from(a: JsonArray) -> JsonElement {
        JsonElement::Array(a)
    }
}

impl From<()> for JsonElement {
    /// Kotlin's `Nothing?` (`put("k", null)`'s overload): null.
    fn from(_: ()) -> JsonElement {
        JsonNull
    }
}

impl<T: Clone + Into<JsonElement>> From<&T> for JsonElement {
    /// An element of the value borrowed (`&String`, `&u64`, `&JsonElement`, `&Vec<T>`), cloned (an element's clone is
    /// a reference count's step).
    fn from(v: &T) -> JsonElement {
        v.clone().into()
    }
}

impl<T: Into<JsonElement>> From<Option<T>> for JsonElement {
    /// Kotlin's nullable: none is [`JsonNull`].
    fn from(v: Option<T>) -> JsonElement {
        v.map_or(JsonNull, Into::into)
    }
}

impl<T: Into<JsonElement>> From<Vec<T>> for JsonElement {
    /// An array of its elements, in order.
    fn from(items: Vec<T>) -> JsonElement {
        JsonElement::Array(JsonArray::new(items))
    }
}

impl<T: Clone + Into<JsonElement>> From<&[T]> for JsonElement {
    /// An array of its elements, cloned, in order.
    fn from(items: &[T]) -> JsonElement {
        JsonElement::Array(JsonArray::new(items.iter().cloned()))
    }
}

impl<T: Into<JsonElement>, const N: usize> From<[T; N]> for JsonElement {
    /// An array of its elements, in order.
    fn from(items: [T; N]) -> JsonElement {
        JsonElement::Array(JsonArray::new(items))
    }
}

impl<K: AsRef<str>, V: Into<JsonElement>, S: BuildHasher> From<HashMap<K, V, S>> for JsonElement {
    /// An object of its entries (in the map's own order, which a `HashMap` doesn't keep: a `BTreeMap`'s is its keys').
    fn from(map: HashMap<K, V, S>) -> JsonElement {
        JsonElement::Object(map.into())
    }
}

impl<K: AsRef<str>, V: Into<JsonElement>> From<BTreeMap<K, V>> for JsonElement {
    /// An object of its entries, in its keys' order.
    fn from(map: BTreeMap<K, V>) -> JsonElement {
        JsonElement::Object(map.into())
    }
}

// ---- Objects and arrays ----

impl<K: AsRef<str>, V: Into<JsonElement>, S: BuildHasher> From<HashMap<K, V, S>> for JsonObject {
    /// An object of its entries (kotlinx's `JsonObject(map)`), in the map's own order.
    fn from(map: HashMap<K, V, S>) -> JsonObject {
        JsonObject::new(map)
    }
}

impl<K: AsRef<str>, V: Into<JsonElement>> From<BTreeMap<K, V>> for JsonObject {
    /// An object of its entries (kotlinx's `JsonObject(map)`), in its keys' order.
    fn from(map: BTreeMap<K, V>) -> JsonObject {
        JsonObject::new(map)
    }
}

impl<T: Into<JsonElement>> From<Vec<T>> for JsonArray {
    /// An array of its elements (kotlinx's `JsonArray(list)`): what [`JsonArray::to_mutable_list`] gave back.
    fn from(items: Vec<T>) -> JsonArray {
        JsonArray::new(items)
    }
}
