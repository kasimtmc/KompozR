//! kotlinx.serialization.json's elements (JsonElement.kt, JsonElementBuilders.kt's values): a JSON value as a tree,
//! immutable and shared — a clone is a reference count's step, so a tree read on a worker thread is handed to the UI
//! thread whole and read there without copying.

use crate::number;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// A JSON value (kotlinx's `JsonElement`, a sealed class): a [`JsonPrimitive`] (a string, a number, a boolean, or
/// null: [`JsonNull`]), a [`JsonObject`] or a [`JsonArray`]. Its `toString()` ([`Display`](fmt::Display)) is its
/// JSON, compact, as kotlinx writes it.
///
/// The readers are kotlinx's extension properties: [`json_object`](Self::json_object),
/// [`json_array`](Self::json_array), [`json_primitive`](Self::json_primitive) (each throws
/// `IllegalArgumentException` for another kind, as kotlinx's do), with Rust's borrowing
/// [`as_object`](Self::as_object), [`as_array`](Self::as_array), [`as_primitive`](Self::as_primitive) beside them.
///
/// Kotlin: `kotlinx.serialization.json.JsonElement`
#[derive(Clone, PartialEq)]
pub enum JsonElement {
    /// A string, a number, a boolean, or null (kotlinx's `JsonPrimitive`: `JsonLiteral` or `JsonNull`).
    Primitive(JsonPrimitive),
    /// An object (kotlinx's `JsonObject`).
    Object(JsonObject),
    /// An array (kotlinx's `JsonArray`).
    Array(JsonArray),
}

/// JSON's null (kotlinx's `object JsonNull`, a [`JsonPrimitive`]): its `content` is `"null"`, its
/// `contentOrNull` null.
///
/// Kotlin: `JsonNull`
#[allow(non_upper_case_globals)]
pub const JsonNull: JsonElement = JsonElement::Primitive(JsonPrimitive::NULL);

/// A JSON string, number, boolean or null (kotlinx's `JsonPrimitive`): its [`content`](Self::content) — a string's
/// text unescaped, a number as it was written (`12`, `-0.5e3`: an integer read as a `Long` is exact whatever its
/// size, a float as a `Double` is Kotlin's), `true`, `false`, `null` —, and whether it is a string
/// ([`is_string`](Self::is_string): `"12"` and `12` have the same content).
///
/// Kotlin: `kotlinx.serialization.json.JsonPrimitive`
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct JsonPrimitive(Prim);

#[derive(Clone, PartialEq, Eq, Hash)]
enum Prim {
    Null,
    /// A string's text.
    String(Arc<str>),
    /// A number or a boolean as written (kotlinx's `JsonLiteral` with `isString = false`).
    Literal(Arc<str>),
}

impl JsonPrimitive {
    /// JSON's null ([`JsonNull`]'s primitive).
    pub const NULL: JsonPrimitive = JsonPrimitive(Prim::Null);

    /// A primitive of `value` (kotlinx's `JsonPrimitive(value)`): a string (its text), a number (an integer as
    /// written, a `Double` or a `Float` as Kotlin writes it: `1.0`, `1.0E10`), a boolean; a null one is
    /// [`JsonNull`].
    ///
    /// Kotlin: `JsonPrimitive(value: String?)`
    pub fn new(value: impl Into<JsonPrimitive>) -> JsonPrimitive {
        value.into()
    }

    /// A string of `text`.
    pub fn string(text: impl Into<Arc<str>>) -> JsonPrimitive {
        JsonPrimitive(Prim::String(text.into()))
    }

    /// A literal written as `text` as it is, unquoted: a number or a boolean the parser read (the caller says it is
    /// one: its JSON is the text).
    pub(crate) fn literal(text: impl Into<Arc<str>>) -> JsonPrimitive {
        JsonPrimitive(Prim::Literal(text.into()))
    }

    /// Whether it is a string (kotlinx's `isString`): `"12"` is, `12` isn't.
    pub fn is_string(&self) -> bool {
        matches!(self.0, Prim::String(_))
    }

    /// Whether it is JSON's null.
    pub fn is_null(&self) -> bool {
        matches!(self.0, Prim::Null)
    }

    /// Its content (kotlinx's `content`): a string's text, a number or a boolean as written, `"null"` for null.
    pub fn content(&self) -> String {
        self.as_str().to_string()
    }

    /// Its content, null for JSON's null (kotlinx's `contentOrNull`).
    pub fn content_or_null(&self) -> Option<String> {
        if self.is_null() { None } else { Some(self.content()) }
    }

    /// Its content, borrowed (`"null"` for null).
    pub fn as_str(&self) -> &str {
        match &self.0 {
            Prim::Null => "null",
            Prim::String(s) | Prim::Literal(s) => s,
        }
    }

    /// Its content as an `Int` (kotlinx's `int`: a string's too, `"12"`; an integer written with an exponent that
    /// makes it one, `1e3`).
    ///
    /// # Panics
    /// `NumberFormatException` where it isn't an integer or is outside `Int`'s range (kotlinx's).
    #[track_caller]
    pub fn int(&self) -> i32 {
        self.int_or_null().unwrap_or_else(|| panic!("NumberFormatException: {} is not an Int", self.as_str()))
    }

    /// Its content as an `Int`, or null (kotlinx's `intOrNull`).
    pub fn int_or_null(&self) -> Option<i32> {
        self.long_or_null().and_then(|n| i32::try_from(n).ok())
    }

    /// Its content as a `Long`, exactly (kotlinx's `long`).
    ///
    /// # Panics
    /// `NumberFormatException` where it isn't an integer or is outside `Long`'s range (kotlinx's).
    #[track_caller]
    pub fn long(&self) -> i64 {
        self.long_or_null().unwrap_or_else(|| panic!("NumberFormatException: {} is not a Long", self.as_str()))
    }

    /// Its content as a `Long`, or null (kotlinx's `longOrNull`).
    pub fn long_or_null(&self) -> Option<i64> {
        if self.is_null() { None } else { number::parse_long(self.as_str()) }
    }

    /// Its content as a `Double` (kotlinx's `double`: Kotlin's `String.toDouble()`, so `NaN` and `Infinity` too).
    ///
    /// # Panics
    /// `NumberFormatException` where it isn't a number.
    #[track_caller]
    pub fn double(&self) -> f64 {
        self.double_or_null()
            .unwrap_or_else(|| panic!("NumberFormatException: For input string: \"{}\"", self.as_str()))
    }

    /// Its content as a `Double`, or null (kotlinx's `doubleOrNull`).
    pub fn double_or_null(&self) -> Option<f64> {
        if self.is_null() { None } else { number::parse_double(self.as_str()) }
    }

    /// Its content as a `Float` (kotlinx's `float`).
    ///
    /// # Panics
    /// `NumberFormatException` where it isn't a number.
    #[track_caller]
    pub fn float(&self) -> f32 {
        self.float_or_null().unwrap_or_else(|| panic!("NumberFormatException: For input string: \"{}\"", self.as_str()))
    }

    /// Its content as a `Float`, or null (kotlinx's `floatOrNull`).
    pub fn float_or_null(&self) -> Option<f32> {
        if self.is_null() { None } else { number::parse_float(self.as_str()) }
    }

    /// Its content as a `Boolean` (kotlinx's `boolean`: `true` or `false` exactly, a string's too).
    ///
    /// # Panics
    /// `IllegalStateException` for anything else (kotlinx's).
    #[track_caller]
    pub fn boolean(&self) -> bool {
        self.boolean_or_null()
            .unwrap_or_else(|| panic!("IllegalStateException: {} does not represent a Boolean", self.as_str()))
    }

    /// Its content as a `Boolean`, or null (kotlinx's `booleanOrNull`).
    pub fn boolean_or_null(&self) -> Option<bool> {
        match self.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

impl fmt::Debug for JsonPrimitive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for JsonPrimitive {
    /// Its JSON (kotlinx's `toString()`): a string quoted and escaped, anything else its content.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        crate::print::primitive(&mut out, self);
        f.write_str(&out)
    }
}

/// A JSON object (kotlinx's `JsonObject`, a `Map<String, JsonElement>`): its members in the order they were read or
/// put (a key at most once: a key read twice keeps its first place and its last value, as kotlinx's `LinkedHashMap`
/// does). Two objects are equal when they have the same members, whatever their order (a map's equality).
///
/// Kotlin: `kotlinx.serialization.json.JsonObject`
#[derive(Clone, Default)]
pub struct JsonObject(Arc<Members>);

/// An object's members, in order, and where each key is.
#[derive(Clone, Default)]
pub(crate) struct Members {
    entries: Vec<(Arc<str>, JsonElement)>,
    index: HashMap<Arc<str>, usize>,
}

impl Members {
    /// Puts `value` under `key`: in its place where the key is there (its old value given back), last otherwise.
    pub(crate) fn put(&mut self, key: &str, value: JsonElement) -> Option<JsonElement> {
        if let Some(&i) = self.index.get(key) {
            return Some(std::mem::replace(&mut self.entries[i].1, value));
        }
        let key: Arc<str> = key.into();
        self.index.insert(key.clone(), self.entries.len());
        self.entries.push((key, value));
        None
    }
}

impl JsonObject {
    /// An object of `content`'s members, in its order (kotlinx's `JsonObject(content: Map<String, JsonElement>)`; a
    /// key given twice keeps its first place and its last value).
    ///
    /// Kotlin: `JsonObject(content: Map<String, JsonElement>)`
    pub fn new<K: AsRef<str>, V: Into<JsonElement>>(content: impl IntoIterator<Item = (K, V)>) -> JsonObject {
        let mut members = Members::default();
        for (k, v) in content {
            members.put(k.as_ref(), v.into());
        }
        JsonObject(Arc::new(members))
    }

    pub(crate) fn from_members(members: Members) -> JsonObject {
        JsonObject(Arc::new(members))
    }

    /// The member `key`, or null (Kotlin's `object[key]`, `get(key)`).
    pub fn get(&self, key: &str) -> Option<JsonElement> {
        self.get_ref(key).cloned()
    }

    /// The member `key`, borrowed.
    pub fn get_ref(&self, key: &str) -> Option<&JsonElement> {
        self.0.index.get(key).map(|&i| &self.0.entries[i].1)
    }

    /// Whether it has the member `key` (Kotlin's `containsKey`, `key in object`).
    pub fn contains_key(&self, key: &str) -> bool {
        self.0.index.contains_key(key)
    }

    /// Whether one of its members is `value` (Kotlin's `containsValue`).
    pub fn contains_value(&self, value: &JsonElement) -> bool {
        self.0.entries.iter().any(|(_, v)| v == value)
    }

    /// How many members it has (Kotlin's `size`).
    pub fn size(&self) -> i32 {
        self.0.entries.len() as i32
    }

    /// How many members it has.
    pub fn len(&self) -> usize {
        self.0.entries.len()
    }

    /// Whether it has none (Kotlin's `isEmpty()`).
    pub fn is_empty(&self) -> bool {
        self.0.entries.is_empty()
    }

    /// Its keys, in order (Kotlin's `keys`).
    pub fn keys(&self) -> Vec<String> {
        self.0.entries.iter().map(|(k, _)| k.to_string()).collect()
    }

    /// Its values, in order (Kotlin's `values`).
    pub fn values(&self) -> Vec<JsonElement> {
        self.0.entries.iter().map(|(_, v)| v.clone()).collect()
    }

    /// Its members, in order (Kotlin's `entries`: each `(key, value)`).
    pub fn entries(&self) -> Vec<(String, JsonElement)> {
        self.0.entries.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    /// Its members, in order, borrowed.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, &JsonElement)> {
        self.0.entries.iter().map(|(k, v)| (&**k, v))
    }
}

impl PartialEq for JsonObject {
    /// A map's equality: the same keys, each with an equal value, whatever their order.
    fn eq(&self, other: &JsonObject) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.len() == other.len() && self.iter().all(|(k, v)| other.get_ref(k) == Some(v)))
    }
}

impl<'a> IntoIterator for &'a JsonObject {
    type Item = (&'a str, &'a JsonElement);
    type IntoIter = Box<dyn ExactSizeIterator<Item = (&'a str, &'a JsonElement)> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

/// Kotlin's iteration of a map: its entries, `(key, value)` each (`for ((k, v) in object)`).
impl kompoz_runtime::kt::KtIterable for JsonObject {
    type Item = (String, JsonElement);
    fn kt_iter(&self) -> impl Iterator<Item = (String, JsonElement)> {
        self.0.entries.iter().map(|(k, v)| (k.to_string(), v.clone()))
    }
}

impl<K: AsRef<str>, V: Into<JsonElement>> FromIterator<(K, V)> for JsonObject {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> JsonObject {
        JsonObject::new(iter)
    }
}

impl fmt::Debug for JsonObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for JsonObject {
    /// Its JSON, compact (kotlinx's `toString()`: `{"a":1,"b":[true]}`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        crate::print::compact_object(&mut out, self);
        f.write_str(&out)
    }
}

/// A JSON array (kotlinx's `JsonArray`, a `List<JsonElement>`): Kotlin's list reads work on it (`array[0]`,
/// `size`, `for (e in array)`, `map { … }`).
///
/// Kotlin: `kotlinx.serialization.json.JsonArray`
#[derive(Clone, Default, PartialEq)]
pub struct JsonArray(Arc<Vec<JsonElement>>);

impl JsonArray {
    /// An array of `content`'s elements (kotlinx's `JsonArray(content: List<JsonElement>)`).
    ///
    /// Kotlin: `JsonArray(content: List<JsonElement>)`
    pub fn new<V: Into<JsonElement>>(content: impl IntoIterator<Item = V>) -> JsonArray {
        JsonArray(Arc::new(content.into_iter().map(Into::into).collect()))
    }

    pub(crate) fn from_vec(items: Vec<JsonElement>) -> JsonArray {
        JsonArray(Arc::new(items))
    }

    /// Its elements.
    pub fn as_slice(&self) -> &[JsonElement] {
        &self.0
    }

    /// The element at `index`, or null where there is none (Kotlin's `getOrNull`).
    pub fn get_or_null(&self, index: i32) -> Option<JsonElement> {
        usize::try_from(index).ok().and_then(|i| self.0.get(i)).cloned()
    }

    /// How many elements it has.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Its elements, borrowed.
    pub fn iter(&self) -> std::slice::Iter<'_, JsonElement> {
        self.0.iter()
    }
}

impl std::ops::Deref for JsonArray {
    type Target = [JsonElement];
    fn deref(&self) -> &[JsonElement] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a JsonArray {
    type Item = &'a JsonElement;
    type IntoIter = std::slice::Iter<'a, JsonElement>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Kotlin's list: its elements in order (`array[i]`, `size`, `for (e in array)`, …).
impl kompoz_runtime::kt::KtIterable for JsonArray {
    type Item = JsonElement;
    fn kt_iter(&self) -> impl Iterator<Item = JsonElement> {
        self.0.iter().cloned()
    }
}

impl<V: Into<JsonElement>> FromIterator<V> for JsonArray {
    fn from_iter<I: IntoIterator<Item = V>>(iter: I) -> JsonArray {
        JsonArray::new(iter)
    }
}

impl fmt::Debug for JsonArray {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for JsonArray {
    /// Its JSON, compact (kotlinx's `toString()`: `[1,"a",null]`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        crate::print::compact_array(&mut out, self);
        f.write_str(&out)
    }
}

/// The name of an element's class as kotlinx's messages write it.
fn class_of(e: &JsonElement) -> &'static str {
    match e {
        JsonElement::Primitive(p) if p.is_null() => "kotlinx.serialization.json.JsonNull",
        JsonElement::Primitive(_) => "kotlinx.serialization.json.JsonLiteral",
        JsonElement::Object(_) => "kotlinx.serialization.json.JsonObject",
        JsonElement::Array(_) => "kotlinx.serialization.json.JsonArray",
    }
}

impl JsonElement {
    /// It as an object (kotlinx's `jsonObject`).
    ///
    /// # Panics
    /// `IllegalArgumentException` where it isn't one (kotlinx's: "Element class … is not a JsonObject").
    #[track_caller]
    pub fn json_object(&self) -> JsonObject {
        match self {
            JsonElement::Object(o) => o.clone(),
            _ => self.not_a("JsonObject"),
        }
    }

    /// It as an array (kotlinx's `jsonArray`).
    ///
    /// # Panics
    /// `IllegalArgumentException` where it isn't one.
    #[track_caller]
    pub fn json_array(&self) -> JsonArray {
        match self {
            JsonElement::Array(a) => a.clone(),
            _ => self.not_a("JsonArray"),
        }
    }

    /// It as a primitive (kotlinx's `jsonPrimitive`: a string, a number, a boolean or null).
    ///
    /// # Panics
    /// `IllegalArgumentException` where it is an object or an array.
    #[track_caller]
    pub fn json_primitive(&self) -> JsonPrimitive {
        match self {
            JsonElement::Primitive(p) => p.clone(),
            _ => self.not_a("JsonPrimitive"),
        }
    }

    /// It as JSON's null (kotlinx's `jsonNull`).
    ///
    /// # Panics
    /// `IllegalArgumentException` where it isn't null.
    #[track_caller]
    pub fn json_null(&self) -> JsonPrimitive {
        match self {
            JsonElement::Primitive(p) if p.is_null() => p.clone(),
            _ => self.not_a("JsonNull"),
        }
    }

    #[track_caller]
    fn not_a(&self, kind: &str) -> ! {
        panic!("IllegalArgumentException: Element class {} is not a {kind}", class_of(self))
    }

    /// It as an object, borrowed (none for another kind).
    pub fn as_object(&self) -> Option<&JsonObject> {
        match self {
            JsonElement::Object(o) => Some(o),
            _ => None,
        }
    }

    /// It as an array, borrowed.
    pub fn as_array(&self) -> Option<&JsonArray> {
        match self {
            JsonElement::Array(a) => Some(a),
            _ => None,
        }
    }

    /// It as a primitive, borrowed.
    pub fn as_primitive(&self) -> Option<&JsonPrimitive> {
        match self {
            JsonElement::Primitive(p) => Some(p),
            _ => None,
        }
    }

    /// Whether it is JSON's null (Kotlin's `element is JsonNull`, `element == JsonNull`).
    pub fn is_null(&self) -> bool {
        matches!(self, JsonElement::Primitive(p) if p.is_null())
    }

    /// The member `key` of an object (none for another kind, or where it has none): Rust's shortcut for
    /// `element.as_object()?.get(key)`.
    pub fn get(&self, key: &str) -> Option<&JsonElement> {
        self.as_object()?.get_ref(key)
    }

    /// Its serializer (kotlinx's `JsonElement.serializer()`), what [`Json::encode_to_string_with`](crate::Json) and
    /// [`Json::decode_from_string_with`](crate::Json) take.
    pub fn serializer() -> crate::JsonElementSerializer {
        crate::JsonElementSerializer
    }
}

impl Default for JsonElement {
    /// JSON's null.
    fn default() -> JsonElement {
        JsonNull
    }
}

impl fmt::Debug for JsonElement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for JsonElement {
    /// Its JSON, compact (kotlinx's `toString()`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        crate::print::compact(&mut out, self);
        f.write_str(&out)
    }
}

/// Kotlin's `toString()`: the JSON, compact.
macro_rules! kt_text {
    ($($t:ty),*) => {$(
        impl kompoz_runtime::kt::KtToString for $t {
            fn kt_write(&self, out: &mut String) {
                use std::fmt::Write as _;
                let _ = write!(out, "{self}");
            }
        }
    )*};
}
kt_text!(JsonElement, JsonPrimitive, JsonObject, JsonArray);

// ---- Conversions: what `JsonPrimitive(x)`, `put(key, x)` and `add(x)` take ----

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

impl From<&String> for JsonPrimitive {
    fn from(s: &String) -> JsonPrimitive {
        JsonPrimitive::string(s.as_str())
    }
}

impl From<Arc<str>> for JsonPrimitive {
    fn from(s: Arc<str>) -> JsonPrimitive {
        JsonPrimitive::string(s)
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
        impl From<$t> for JsonElement {
            fn from(n: $t) -> JsonElement {
                JsonElement::Primitive(n.into())
            }
        }
        impl From<Option<$t>> for JsonPrimitive {
            fn from(n: Option<$t>) -> JsonPrimitive {
                n.map_or(JsonPrimitive::NULL, Into::into)
            }
        }
        impl From<Option<$t>> for JsonElement {
            fn from(n: Option<$t>) -> JsonElement {
                JsonElement::Primitive(n.into())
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

macro_rules! via_primitive {
    ($($t:ty),*) => {$(
        impl From<$t> for JsonElement {
            fn from(v: $t) -> JsonElement {
                JsonElement::Primitive(v.into())
            }
        }
        impl From<Option<$t>> for JsonPrimitive {
            fn from(v: Option<$t>) -> JsonPrimitive {
                v.map_or(JsonPrimitive::NULL, Into::into)
            }
        }
        impl From<Option<$t>> for JsonElement {
            fn from(v: Option<$t>) -> JsonElement {
                JsonElement::Primitive(v.into())
            }
        }
    )*};
}
via_primitive!(&str, String, &String, Arc<str>, char, bool, f64, f32);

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

impl From<&JsonElement> for JsonElement {
    fn from(e: &JsonElement) -> JsonElement {
        e.clone()
    }
}

impl From<Option<JsonElement>> for JsonElement {
    /// A null one is [`JsonNull`].
    fn from(e: Option<JsonElement>) -> JsonElement {
        e.unwrap_or(JsonNull)
    }
}

impl From<Option<JsonObject>> for JsonElement {
    fn from(o: Option<JsonObject>) -> JsonElement {
        o.map_or(JsonNull, JsonElement::Object)
    }
}

impl From<Option<JsonArray>> for JsonElement {
    fn from(a: Option<JsonArray>) -> JsonElement {
        a.map_or(JsonNull, JsonElement::Array)
    }
}

impl From<()> for JsonElement {
    /// Kotlin's `Nothing?` (`put("k", null)`'s overload): null.
    fn from(_: ()) -> JsonElement {
        JsonNull
    }
}
