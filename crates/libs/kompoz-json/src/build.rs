//! kotlinx's element builders (JsonElementBuilders.kt): `buildJsonObject { put("k", v); putJsonObject("o") { … };
//! putJsonArray("a") { add(1) } }`, `buildJsonArray { add("x"); addJsonObject { … } }`. A value put is anything a
//! [`JsonElement`] is made of (`impl Into<JsonElement>`: a string, a number, a boolean, an element, an object, an
//! array, a nullable of these: null is [`JsonNull`](crate::JsonNull)), which are kotlinx's overloads of `put` and `add`.
//!
//! kotlinx's builders are inline functions, their lambdas run in place: each has a twin taking an async closure
//! (`#[doc(hidden)]`, `<name>_async`), where Kotlin's lambda suspends with the coroutine it is called in.

use crate::element::{JsonArray, JsonElement, JsonObject, Members};

/// What builds an object (kotlinx's `JsonObjectBuilder`): its members in the order they are put, a key put again
/// keeping its place and taking the new value.
///
/// Kotlin: `kotlinx.serialization.json.JsonObjectBuilder`
#[derive(Default)]
pub struct JsonObjectBuilder {
    members: Members,
}

impl JsonObjectBuilder {
    /// An empty builder.
    pub fn new() -> JsonObjectBuilder {
        JsonObjectBuilder::default()
    }

    /// Puts `element` under `key` (kotlinx's `put` and its overloads of strings, numbers, booleans and null): the
    /// value it replaces, or null.
    ///
    /// Kotlin: `put(key: String, element: JsonElement): JsonElement?`
    pub fn put(&mut self, key: &str, element: impl Into<JsonElement>) -> Option<JsonElement> {
        self.members.put(key, element.into())
    }

    /// Puts the object `builder_action` builds under `key` (kotlinx's `putJsonObject`).
    ///
    /// Kotlin: `putJsonObject(key: String, builderAction: JsonObjectBuilder.() -> Unit): JsonElement?`
    pub fn put_json_object(
        &mut self,
        key: &str,
        builder_action: impl FnOnce(&mut JsonObjectBuilder),
    ) -> Option<JsonElement> {
        self.put(key, build_json_object(builder_action))
    }

    /// [`put_json_object`](Self::put_json_object) whose lambda suspends.
    #[doc(hidden)]
    pub async fn put_json_object_async(
        &mut self,
        key: &str,
        builder_action: impl AsyncFnOnce(&mut JsonObjectBuilder),
    ) -> Option<JsonElement> {
        let object = build_json_object_async(builder_action).await;
        self.put(key, object)
    }

    /// Puts the array `builder_action` builds under `key` (kotlinx's `putJsonArray`).
    ///
    /// Kotlin: `putJsonArray(key: String, builderAction: JsonArrayBuilder.() -> Unit): JsonElement?`
    pub fn put_json_array(
        &mut self,
        key: &str,
        builder_action: impl FnOnce(&mut JsonArrayBuilder),
    ) -> Option<JsonElement> {
        self.put(key, build_json_array(builder_action))
    }

    /// [`put_json_array`](Self::put_json_array) whose lambda suspends.
    #[doc(hidden)]
    pub async fn put_json_array_async(
        &mut self,
        key: &str,
        builder_action: impl AsyncFnOnce(&mut JsonArrayBuilder),
    ) -> Option<JsonElement> {
        let array = build_json_array_async(builder_action).await;
        self.put(key, array)
    }

    /// The object built.
    pub fn build(self) -> JsonObject {
        JsonObject::from_members(self.members)
    }
}

/// What builds an array (kotlinx's `JsonArrayBuilder`).
///
/// Kotlin: `kotlinx.serialization.json.JsonArrayBuilder`
#[derive(Default)]
pub struct JsonArrayBuilder {
    items: Vec<JsonElement>,
}

impl JsonArrayBuilder {
    /// An empty builder.
    pub fn new() -> JsonArrayBuilder {
        JsonArrayBuilder::default()
    }

    /// Adds `element` at the end (kotlinx's `add` and its overloads of strings, numbers, booleans and null): always
    /// true, as a list's `add`.
    ///
    /// Kotlin: `add(element: JsonElement): Boolean`
    pub fn add(&mut self, element: impl Into<JsonElement>) -> bool {
        self.items.push(element.into());
        true
    }

    /// Adds each of `elements` at the end (kotlinx's `addAll` of elements, strings, numbers or booleans): whether
    /// there was any.
    ///
    /// Kotlin: `addAll(elements: Collection<JsonElement>): Boolean`
    pub fn add_all<V: Into<JsonElement>>(&mut self, elements: impl IntoIterator<Item = V>) -> bool {
        let before = self.items.len();
        self.items.extend(elements.into_iter().map(Into::into));
        self.items.len() > before
    }

    /// Adds the object `builder_action` builds (kotlinx's `addJsonObject`).
    ///
    /// Kotlin: `addJsonObject(builderAction: JsonObjectBuilder.() -> Unit): Boolean`
    pub fn add_json_object(&mut self, builder_action: impl FnOnce(&mut JsonObjectBuilder)) -> bool {
        self.add(build_json_object(builder_action))
    }

    /// [`add_json_object`](Self::add_json_object) whose lambda suspends.
    #[doc(hidden)]
    pub async fn add_json_object_async(&mut self, builder_action: impl AsyncFnOnce(&mut JsonObjectBuilder)) -> bool {
        let object = build_json_object_async(builder_action).await;
        self.add(object)
    }

    /// Adds the array `builder_action` builds (kotlinx's `addJsonArray`).
    ///
    /// Kotlin: `addJsonArray(builderAction: JsonArrayBuilder.() -> Unit): Boolean`
    pub fn add_json_array(&mut self, builder_action: impl FnOnce(&mut JsonArrayBuilder)) -> bool {
        self.add(build_json_array(builder_action))
    }

    /// [`add_json_array`](Self::add_json_array) whose lambda suspends.
    #[doc(hidden)]
    pub async fn add_json_array_async(&mut self, builder_action: impl AsyncFnOnce(&mut JsonArrayBuilder)) -> bool {
        let array = build_json_array_async(builder_action).await;
        self.add(array)
    }

    /// The array built.
    pub fn build(self) -> JsonArray {
        JsonArray::from_vec(self.items)
    }
}

/// The object `builder_action` builds (kotlinx's `buildJsonObject`).
///
/// Kotlin: `buildJsonObject(builderAction: JsonObjectBuilder.() -> Unit): JsonObject`
pub fn build_json_object(builder_action: impl FnOnce(&mut JsonObjectBuilder)) -> JsonObject {
    let mut b = JsonObjectBuilder::new();
    builder_action(&mut b);
    b.build()
}

/// [`build_json_object`] whose lambda suspends (kotlinx's is inline: its lambda, run in place, suspends with the
/// coroutine it is called in).
#[doc(hidden)]
pub async fn build_json_object_async(builder_action: impl AsyncFnOnce(&mut JsonObjectBuilder)) -> JsonObject {
    let mut b = JsonObjectBuilder::new();
    builder_action(&mut b).await;
    b.build()
}

/// The array `builder_action` builds (kotlinx's `buildJsonArray`).
///
/// Kotlin: `buildJsonArray(builderAction: JsonArrayBuilder.() -> Unit): JsonArray`
pub fn build_json_array(builder_action: impl FnOnce(&mut JsonArrayBuilder)) -> JsonArray {
    let mut b = JsonArrayBuilder::new();
    builder_action(&mut b);
    b.build()
}

/// [`build_json_array`] whose lambda suspends.
#[doc(hidden)]
pub async fn build_json_array_async(builder_action: impl AsyncFnOnce(&mut JsonArrayBuilder)) -> JsonArray {
    let mut b = JsonArrayBuilder::new();
    builder_action(&mut b).await;
    b.build()
}
