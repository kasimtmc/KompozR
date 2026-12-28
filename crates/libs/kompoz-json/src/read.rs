//! Reading an element without a panic: Kotlin's safe calls (`e.jsonObject["a"]?.jsonPrimitive?.intOrNull`) as Rust
//! reads them — `e["a"]["b"]` ([`JsonNull`] for a missing member, an element out of range, or a step into a string,
//! a number or null: never a panic, as serde_json's `value["a"]["b"]`), then the `…OrNull` reader on the element
//! itself: kotlinx's ([`content_or_null`](JsonElement::content_or_null), [`int_or_null`](JsonElement::int_or_null),
//! [`long_or_null`](JsonElement::long_or_null), [`double_or_null`](JsonElement::double_or_null),
//! [`boolean_or_null`](JsonElement::boolean_or_null), …: a primitive's content as kotlinx reads it, `"12"` an `Int`
//! too), or the JSON type's ([`as_str`](JsonElement::as_str), [`as_i64`](JsonElement::as_i64),
//! [`as_u64`](JsonElement::as_u64), [`as_f64`](JsonElement::as_f64), [`as_bool`](JsonElement::as_bool): a string
//! only a string, a number only a number, as serde_json's).

use crate::element::{JsonArray, JsonElement, JsonNull, JsonObject, JsonPrimitive};
use crate::number;
use std::ops::Index;

/// The null a missing member or element reads as (a `&JsonNull` that lives for ever).
pub(crate) static NULL: JsonElement = JsonNull;

impl JsonElement {
    /// A primitive that is no null: its content's readers.
    fn non_null(&self) -> Option<&JsonPrimitive> {
        self.as_primitive().filter(|p| !p.is_null())
    }

    /// A number or a boolean (a primitive that is neither a string nor null): its text.
    fn literal_text(&self) -> Option<&str> {
        self.non_null().filter(|p| !p.is_string()).map(JsonPrimitive::as_str)
    }

    /// A primitive's content, none for null, an object or an array (kotlinx's `jsonPrimitive.contentOrNull`, without
    /// its throw for an object or an array): a string's text, a number or a boolean as written.
    pub fn content_or_null(&self) -> Option<String> {
        self.non_null().map(JsonPrimitive::content)
    }

    /// A primitive's content as an `Int` (kotlinx's `jsonPrimitive.intOrNull`: a string's too, `"12"`), none for
    /// anything else.
    pub fn int_or_null(&self) -> Option<i32> {
        self.non_null()?.int_or_null()
    }

    /// A primitive's content as a `Long`, exactly (kotlinx's `jsonPrimitive.longOrNull`), none for anything else.
    pub fn long_or_null(&self) -> Option<i64> {
        self.non_null()?.long_or_null()
    }

    /// A primitive's content as a `Double` (kotlinx's `jsonPrimitive.doubleOrNull`), none for anything else.
    pub fn double_or_null(&self) -> Option<f64> {
        self.non_null()?.double_or_null()
    }

    /// A primitive's content as a `Float` (kotlinx's `jsonPrimitive.floatOrNull`), none for anything else.
    pub fn float_or_null(&self) -> Option<f32> {
        self.non_null()?.float_or_null()
    }

    /// A primitive's content as a `Boolean` (kotlinx's `jsonPrimitive.booleanOrNull`: `true` or `false`, a string's
    /// too), none for anything else.
    pub fn boolean_or_null(&self) -> Option<bool> {
        self.non_null()?.boolean_or_null()
    }

    /// A string's text, borrowed; none for a number, a boolean, null, an object or an array (serde_json's
    /// `as_str`; kotlinx's `contentOrNull` where it is a string). [`JsonPrimitive::as_str`] is any primitive's
    /// content.
    pub fn as_str(&self) -> Option<&str> {
        self.non_null().filter(|p| p.is_string()).map(JsonPrimitive::as_str)
    }

    /// A number that is an integer in `i64`'s range (serde_json's `as_i64`; `1e3` is one, as kotlinx reads it),
    /// none for anything else — a string of digits too.
    pub fn as_i64(&self) -> Option<i64> {
        number::parse_long(self.literal_text()?)
    }

    /// A number that is an integer in `u64`'s range (serde_json's `as_u64`), none for anything else — a negative
    /// one, a string of digits.
    pub fn as_u64(&self) -> Option<u64> {
        let text = self.literal_text()?;
        if let Ok(n) = text.parse::<u64>() {
            return Some(n);
        }
        number::parse_long(text).and_then(|n| u64::try_from(n).ok())
    }

    /// A number as an `f64` (serde_json's `as_f64`: an integer too, as near as `f64` holds it), none for anything
    /// else.
    pub fn as_f64(&self) -> Option<f64> {
        number::parse_double(self.literal_text()?)
    }

    /// A boolean (serde_json's `as_bool`), none for anything else — the string `"true"` too.
    pub fn as_bool(&self) -> Option<bool> {
        match self.literal_text()? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    /// Whether it is an object (Kotlin's `element is JsonObject`).
    pub fn is_object(&self) -> bool {
        matches!(self, JsonElement::Object(_))
    }

    /// Whether it is an array (Kotlin's `element is JsonArray`).
    pub fn is_array(&self) -> bool {
        matches!(self, JsonElement::Array(_))
    }

    /// Whether it is a string (kotlinx's `jsonPrimitive.isString`, false for anything but a primitive).
    pub fn is_string(&self) -> bool {
        self.as_primitive().is_some_and(JsonPrimitive::is_string)
    }

    /// Whether it is a boolean: `true` or `false`, not a string.
    pub fn is_boolean(&self) -> bool {
        matches!(self.literal_text(), Some("true" | "false"))
    }

    /// Whether it is a number: a primitive neither a string, a boolean nor null.
    pub fn is_number(&self) -> bool {
        self.literal_text().is_some_and(|t| t != "true" && t != "false")
    }
}

impl Index<&str> for JsonElement {
    type Output = JsonElement;
    /// An object's member `key`; [`JsonNull`] where there is none or it isn't an object (never a panic).
    fn index(&self, key: &str) -> &JsonElement {
        self.get(key).unwrap_or(&NULL)
    }
}

impl Index<&String> for JsonElement {
    type Output = JsonElement;
    /// An object's member `key` (`element[&name]`), as `element[name.as_str()]`.
    fn index(&self, key: &String) -> &JsonElement {
        &self[key.as_str()]
    }
}

impl Index<usize> for JsonElement {
    type Output = JsonElement;
    /// An array's element `index`; [`JsonNull`] where it is out of range or it isn't an array (never a panic).
    fn index(&self, index: usize) -> &JsonElement {
        self.as_array().and_then(|a| a.as_slice().get(index)).unwrap_or(&NULL)
    }
}

impl Index<&str> for JsonObject {
    type Output = JsonElement;
    /// The member `key`; [`JsonNull`] where there is none (never a panic; Kotlin's `object[key]` is null there).
    fn index(&self, key: &str) -> &JsonElement {
        self.get_ref(key).unwrap_or(&NULL)
    }
}

impl Index<&String> for JsonObject {
    type Output = JsonElement;
    /// The member `key` (`object[&name]`), as `object[name.as_str()]`.
    fn index(&self, key: &String) -> &JsonElement {
        &self[key.as_str()]
    }
}

impl Index<usize> for JsonArray {
    type Output = JsonElement;
    /// The element `index`; [`JsonNull`] where it is out of range (never a panic: Kotlin's `getOrNull(index) ?:
    /// JsonNull`). A range is the slice's (`array[1..]`).
    fn index(&self, index: usize) -> &JsonElement {
        self.as_slice().get(index).unwrap_or(&NULL)
    }
}

/// A range of an array: its slice's (`array[1..]`, `array[..n]`; a range out of bounds panics, as a slice's).
macro_rules! array_ranges {
    ($($range:ty),*) => {$(
        impl Index<$range> for JsonArray {
            type Output = [JsonElement];
            fn index(&self, range: $range) -> &[JsonElement] {
                &self.as_slice()[range]
            }
        }
    )*};
}
array_ranges!(
    std::ops::Range<usize>,
    std::ops::RangeFrom<usize>,
    std::ops::RangeTo<usize>,
    std::ops::RangeFull,
    std::ops::RangeInclusive<usize>,
    std::ops::RangeToInclusive<usize>,
    (std::ops::Bound<usize>, std::ops::Bound<usize>)
);
