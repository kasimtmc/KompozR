//! KompozR's JSON, a KompozR library (stage 20): kotlinx.serialization.json's element API — JSON read into a tree
//! of elements, read through kotlinx's helpers, built with kotlinx's builders and written back — with no dependency
//! but KompozR's runtime:
//!
//! ```text
//! import kotlinx.serialization.json.*
//!
//! val response = Json.parseToJsonElement(line).jsonObject
//! val ok = response["ok"]?.jsonPrimitive?.booleanOrNull ?: false
//! val devices = response["devices"]?.jsonArray.orEmpty().map { it.jsonObject["name"]!!.jsonPrimitive.content }
//! val request = buildJsonObject {
//!     put("id", 7)
//!     put("method", "devices.list")
//!     putJsonObject("params") { put("online", true) }
//!     putJsonArray("fields") { add("name"); add("address") }
//! }
//! socket.write(request.toString() + "\n")
//! ```
//!
//! - [`Json`] (`Json.parseToJsonElement(text)`, `Json { prettyPrint = true }`, `encodeToString(JsonElement.serializer(),
//!   e)`): reading is strict, RFC 8259's grammar — no comments, trailing commas, unquoted keys or values, leading
//!   zeros, control characters in strings, lone surrogates, text after the value — and an error says where
//!   ([`JsonDecodingException`]: the byte offset, the line and column, the path such as `$.devices[2].name`, what was
//!   wrong, the text around it); objects and arrays nest at most [`MAX_DEPTH`] deep (a deeper text is an error, not a
//!   stack overflow). Kotlin's `parseToJsonElement` throws `SerializationException`; Rust's
//!   [`try_parse_to_json_element`](Json::try_parse_to_json_element) gives the error.
//! - [`JsonElement`] — [`JsonObject`] (an ordered map: the members in the order they came), [`JsonArray`] (a list:
//!   `array[0]`, `size`, `for`, `map`), [`JsonPrimitive`] (a string, a number, a boolean) and [`JsonNull`] —, and
//!   kotlinx's readers: `jsonObject`, `jsonArray`, `jsonPrimitive`, `content`, `contentOrNull`, `isString`, `int`,
//!   `long`, `double`, `float`, `boolean` and their `OrNull`s. A number keeps its text, so `long` is exact whatever
//!   the size and `double` is Kotlin's `toDouble()`.
//! - [`build_json_object`] and [`build_json_array`] (`put`, `putJsonObject`, `putJsonArray`, `add`, `addJsonObject`,
//!   `addJsonArray`, `addAll`), `JsonPrimitive(x)`, `JsonObject(map)`, `JsonArray(list)`.
//! - Writing: `toString()` ([`Display`](std::fmt::Display)) is kotlinx's compact JSON with kotlinx's escapes; a
//!   pretty-printing [`Json`] writes it indented (four spaces a level, `"key": value`).
//!
//! Rust's own forms beside kotlinx's, where Kotlin's syntax has no counterpart (an app that moves from serde_json's
//! `Value` finds each of its calls here; the guide's JSON section has the table):
//!
//! - [`json_of!`] writes an element as JSON — `json_of!({ "id": id, "params": { "online": true }, "fields": [a, b]
//!   })` —, what `buildJsonObject` and `buildJsonArray` build; anything `Into<JsonElement>` goes where a value goes
//!   (a string, a number, a boolean, an `Option`, a `Vec`, a slice, a map with text keys, an element, a reference to
//!   one of these).
//! - Changing: kotlinx's objects are read-only maps, changed as Kotlin changes one — a copy
//!   ([`JsonObject::to_mutable_map`], a [`MutableJsonObject`]: `put`, `remove`, `get_mut`, `m["k"] = v`) made an
//!   object again ([`MutableJsonObject::into_json_object`]), or a changed copy at once ([`JsonObject::plus`],
//!   [`JsonObject::minus`], [`JsonArray::plus`], [`JsonArray::to_mutable_list`]).
//! - Reading without a panic: `element["a"]["b"][0]` is [`JsonNull`] where there is nothing (a missing member, an
//!   index out of range, a step into a primitive), and the element has the readers that give none where a value
//!   isn't there or isn't one — kotlinx's `jsonPrimitive.…OrNull` ([`content_or_null`](JsonElement::content_or_null),
//!   [`int_or_null`](JsonElement::int_or_null), [`long_or_null`](JsonElement::long_or_null), …) and the JSON type's
//!   ([`as_str`](JsonElement::as_str), [`as_i64`](JsonElement::as_i64), [`as_u64`](JsonElement::as_u64),
//!   [`as_f64`](JsonElement::as_f64), [`as_bool`](JsonElement::as_bool)).
//!
//! Elements are immutable and shared (a clone is a reference count's step), `Send` and `Sync`: a response read on a
//! worker thread goes to the UI thread whole.
//!
//! With the `serde` feature an element is a serde value ([`serde::Serialize`], [`serde::Deserialize`]): a bridge to
//! the app's own serde code. kotlinx's typed serialization (`@Serializable` classes, `Json.decodeFromString<T>`) isn't
//! this library's (see docs/limits.md); kompoz-webview's `decodeFromString` does it for `@Serializable` classes over
//! its saved values.
//!
//! A KompozR library: the umbrella `kompoz` has it as the feature `json` (`kompoz::json`, its names in the prelude);
//! the Kotlin syntax's `import kotlinx.serialization.json.*` (Kotlin's own package, left as written) finds its names.

#![deny(unsafe_code)]

mod build;
mod convert;
mod element;
mod format;
// (stage 20) The names of the crate's types Kotlin names otherwise, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
// (stage 20) json_of!, an element written as JSON.
mod macros;
// (stage 20) Changing an object or an array: Kotlin's toMutableMap(), plus and minus.
mod mutable;
mod number;
mod parse;
mod print;
// (stage 20) Reading without a panic: element["a"][0], the …OrNull readers on an element.
#[cfg(test)]
mod ergonomics_tests;
mod read;
#[cfg(feature = "serde")]
mod serde;
#[cfg(test)]
mod tests;

pub use build::{
    JsonArrayBuilder, JsonObjectBuilder, build_json_array, build_json_array_async, build_json_object,
    build_json_object_async,
};
pub use element::{JsonArray, JsonElement, JsonNull, JsonObject, JsonPrimitive};
pub use format::{
    ElementSerializer, Json, JsonArraySerializer, JsonBuilder, JsonElementSerializer, JsonEncodingException,
    JsonObjectSerializer, JsonPrimitiveSerializer,
};
#[doc(hidden)]
pub use macros::__private;
pub use mutable::MutableJsonObject;
pub use parse::{JsonDecodingException, MAX_DEPTH};

/// `s` as a JSON string literal, quoted with kotlinx's escapes (`"a\"b\n"`).
pub fn quote(s: &str) -> String {
    let mut out = String::new();
    print::quote(&mut out, s);
    out
}
