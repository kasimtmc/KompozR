//! Changing an element, the way kotlinx changes one: a [`JsonObject`] is a read-only `Map` (shared, never changed in
//! place), so Kotlin copies it into a `MutableMap`, changes that and makes an object of it again —
//! `JsonObject(obj.toMutableMap().apply { put("k", v); remove("old") })` — or makes a changed copy at once, `obj +
//! ("k" to v)`, `obj - "old"`. Rust's are [`JsonObject::to_mutable_map`] (a [`MutableJsonObject`]: `put`, `remove`,
//! `get_mut`, `m["k"] = v`) and back with [`MutableJsonObject::into_json_object`], and [`JsonObject::plus`] and
//! [`JsonObject::minus`]; an array's are [`JsonArray::to_mutable_list`] (a `Vec`, Kotlin's `MutableList`) and
//! [`JsonArray::plus`].

use crate::element::{JsonArray, JsonElement, JsonObject, Members};
use crate::read::NULL;
use std::fmt;
use std::ops::{Index, IndexMut};

/// An object being changed (Kotlin's `MutableMap<String, JsonElement>`, what `jsonObject.toMutableMap()` gives): its
/// members in order, a key put again keeping its place, a key removed taking its place away; made an object again with
/// [`into_json_object`](Self::into_json_object) (Kotlin's `JsonObject(map)`).
///
/// `m["key"]` reads a member ([`JsonNull`](crate::JsonNull) where there is none), `m["key"] = value` puts one (serde_json's
/// `value["key"] = …`).
#[derive(Clone, Default)]
pub struct MutableJsonObject {
    members: Members,
}

impl MutableJsonObject {
    /// An empty one (Kotlin's `mutableMapOf<String, JsonElement>()`).
    pub fn new() -> MutableJsonObject {
        MutableJsonObject::default()
    }

    /// Puts `value` under `key` (Kotlin's `put`, `map[key] = value`): in the key's place where it is there, last
    /// otherwise; the value it replaces, or none.
    pub fn put(&mut self, key: &str, value: impl Into<JsonElement>) -> Option<JsonElement> {
        self.members.put(key, value.into())
    }

    /// Puts each of `from`'s members (Kotlin's `putAll`).
    pub fn put_all<K: AsRef<str>, V: Into<JsonElement>>(&mut self, from: impl IntoIterator<Item = (K, V)>) {
        for (k, v) in from {
            self.members.put(k.as_ref(), v.into());
        }
    }

    /// Takes the member `key` out (Kotlin's `remove`), the others keeping their order: its value, or none.
    pub fn remove(&mut self, key: &str) -> Option<JsonElement> {
        self.members.remove(key)
    }

    /// Takes every member out (Kotlin's `clear()`).
    pub fn clear(&mut self) {
        self.members.clear();
    }

    /// The member `key`, or none (Kotlin's `get`).
    pub fn get(&self, key: &str) -> Option<&JsonElement> {
        self.members.get(key)
    }

    /// The member `key`, to change in place, or none.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut JsonElement> {
        self.members.get_mut(key)
    }

    /// Whether it has the member `key` (Kotlin's `containsKey`).
    pub fn contains_key(&self, key: &str) -> bool {
        self.members.get(key).is_some()
    }

    /// How many members it has (Kotlin's `size`).
    pub fn size(&self) -> i32 {
        i32::try_from(self.members.len()).unwrap_or(i32::MAX)
    }

    /// How many members it has.
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether it has none (Kotlin's `isEmpty()`).
    pub fn is_empty(&self) -> bool {
        self.members.len() == 0
    }

    /// Its members, in order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, &JsonElement)> {
        self.members.iter()
    }

    /// The object of its members, in their order (Kotlin's `JsonObject(map)`), without a copy.
    pub fn into_json_object(self) -> JsonObject {
        JsonObject::from_members(self.members)
    }
}

impl JsonObject {
    /// A copy of its members to change (Kotlin's `toMutableMap()`): the object itself stays as it is. A copy of the
    /// members, not of their values (an element's clone is a reference count's step).
    ///
    /// Kotlin: `Map<K, V>.toMutableMap(): MutableMap<K, V>`
    pub fn to_mutable_map(&self) -> MutableJsonObject {
        MutableJsonObject { members: self.members().clone() }
    }

    /// [`to_mutable_map`](Self::to_mutable_map) taking the object: no copy where nothing else shares it (an object
    /// just read or built).
    pub fn into_mutable_map(self) -> MutableJsonObject {
        MutableJsonObject { members: self.into_members() }
    }

    /// A copy with `value` under `key` (Kotlin's `object + (key to value)`): in the key's place where it is there,
    /// last otherwise.
    ///
    /// Kotlin: `Map<K, V>.plus(pair: Pair<K, V>): Map<K, V>`
    pub fn plus(&self, key: &str, value: impl Into<JsonElement>) -> JsonObject {
        let mut members = self.members().clone();
        members.put(key, value.into());
        JsonObject::from_members(members)
    }

    /// A copy without the member `key` (Kotlin's `object - key`).
    ///
    /// Kotlin: `Map<K, V>.minus(key: K): Map<K, V>`
    pub fn minus(&self, key: &str) -> JsonObject {
        if !self.contains_key(key) {
            return self.clone();
        }
        let mut members = self.members().clone();
        members.remove(key);
        JsonObject::from_members(members)
    }
}

impl JsonArray {
    /// A copy of its elements to change (Kotlin's `toMutableList()`, Rust's `Vec`); an array of them again with
    /// `JsonArray::from(list)` (Kotlin's `JsonArray(list)`).
    ///
    /// Kotlin: `Collection<T>.toMutableList(): MutableList<T>`
    pub fn to_mutable_list(&self) -> Vec<JsonElement> {
        self.as_slice().to_vec()
    }

    /// [`to_mutable_list`](Self::to_mutable_list) taking the array: no copy where nothing else shares it.
    pub fn into_mutable_list(self) -> Vec<JsonElement> {
        self.into_vec()
    }

    /// A copy with `element` added at the end (Kotlin's `array + element`).
    ///
    /// Kotlin: `Collection<T>.plus(element: T): List<T>`
    pub fn plus(&self, element: impl Into<JsonElement>) -> JsonArray {
        let mut items = Vec::with_capacity(self.len() + 1);
        items.extend_from_slice(self.as_slice());
        items.push(element.into());
        JsonArray::from_vec(items)
    }
}

impl Index<&str> for MutableJsonObject {
    type Output = JsonElement;
    /// The member `key`, [`JsonNull`](crate::JsonNull) where there is none (never a panic).
    fn index(&self, key: &str) -> &JsonElement {
        self.members.get(key).unwrap_or(&NULL)
    }
}

impl IndexMut<&str> for MutableJsonObject {
    /// The member `key`, to change or to set (`m["key"] = value`): put last as [`JsonNull`](crate::JsonNull) first where there is none.
    fn index_mut(&mut self, key: &str) -> &mut JsonElement {
        self.members.get_or_put_null(key)
    }
}

impl PartialEq for MutableJsonObject {
    /// A map's equality: the same keys, each with an equal value, whatever their order.
    fn eq(&self, other: &MutableJsonObject) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

impl<K: AsRef<str>, V: Into<JsonElement>> FromIterator<(K, V)> for MutableJsonObject {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> MutableJsonObject {
        let mut m = MutableJsonObject::new();
        m.put_all(iter);
        m
    }
}

impl<K: AsRef<str>, V: Into<JsonElement>> Extend<(K, V)> for MutableJsonObject {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        self.put_all(iter);
    }
}

impl From<JsonObject> for MutableJsonObject {
    fn from(object: JsonObject) -> MutableJsonObject {
        object.into_mutable_map()
    }
}

impl From<MutableJsonObject> for JsonObject {
    fn from(m: MutableJsonObject) -> JsonObject {
        m.into_json_object()
    }
}

impl From<MutableJsonObject> for JsonElement {
    fn from(m: MutableJsonObject) -> JsonElement {
        JsonElement::Object(m.into_json_object())
    }
}

impl fmt::Debug for MutableJsonObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for MutableJsonObject {
    /// Its JSON, compact, as its object's.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&JsonObject::from_members(self.members.clone()), f)
    }
}
