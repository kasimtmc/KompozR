//! kotlinx.serialization's typed JSON (stage 20): a `@Serializable` type — `#[derive(Serializable)]` — written as
//! JSON and read back by a [`Json`] format, as kotlinx's `Json.encodeToString(value)` and
//! `Json.decodeFromString<T>(text)` do:
//!
//! ```
//! use kompoz_json::{Json, Serializable};
//!
//! #[derive(Serializable, Debug, PartialEq)]
//! struct FileMeta {
//!     path: String,
//!     size: u64,
//! }
//!
//! #[derive(Serializable, Debug, PartialEq)]
//! #[serial_names("snake_case")]
//! enum Message {
//!     PairRequest,
//!     FileOffer { transfer_id: String, files: Vec<FileMeta> },
//!     Clipboard {
//!         text: String,
//!         #[default_value]
//!         #[encode_default(never)]
//!         sensitive: bool,
//!     },
//!     #[default_deserializer]
//!     Unknown,
//! }
//!
//! let json = Json::new(|j| {
//!     j.encode_defaults = true;
//!     j.ignore_unknown_keys = true;
//! });
//! let offer = Message::FileOffer { transfer_id: "t1".into(), files: vec![FileMeta { path: "a.txt".into(), size: 3 }] };
//! let text = json.encode_to_string(&offer);
//! assert_eq!(text, r#"{"type":"file_offer","transfer_id":"t1","files":[{"path":"a.txt","size":3}]}"#);
//! assert_eq!(json.decode_from_string::<Message>(&text), offer);
//! let clip = Message::Clipboard { text: "x".into(), sensitive: false };
//! assert_eq!(json.encode_to_string(&clip), r#"{"type":"clipboard","text":"x"}"#);
//! assert_eq!(json.decode_from_string::<Message>(r#"{"type":"sms.send","to":"x"}"#), Message::Unknown);
//! ```
//!
//! What a type is written as, as kotlinx writes it:
//! - a struct with named fields (a class): an object of its properties in their order, each under its serial name
//!   (the field's name, `#[serial_name("…")]`); a newtype struct (a value class): its field's value; a unit struct
//!   (an object): `{}`;
//! - an enum of unit variants only (an enum class): its entry's serial name, a string;
//! - any other enum (a sealed class; `#[sealed]` makes one of an enum of unit variants): an object of its variant's
//!   properties after the class discriminator (`"type"`: [`class_discriminator`](crate::JsonBuilder), or the enum's
//!   `#[json_class_discriminator("…")]`) holding the variant's serial name; a variant `V(Inner)` writes `Inner`'s
//!   properties after the discriminator;
//! - a number as Rust holds it (an integer as written, a float as its shortest text — serde_json's layout: `1.0`,
//!   `1e20`), `Option`'s `None` as `null`, a list as an array, a map as an object (its keys primitives' texts), an
//!   element as it is, a path and a socket address as their text.
//!
//! Reading takes what was written, and: a property the input doesn't have takes its default value
//! (`#[default_value]`, `#[default_value(expr)]`) or is an error (kotlinx's `MissingFieldException`, a
//! [`JsonDecodingException`] here), an unknown key is an error unless the format or the type ignores them, an unknown
//! subclass or entry is an error unless a variant is the `#[default_deserializer]`. Every error says where: the
//! value's place in the text and its path (`$.files[2].size`).

use crate::element::{JsonElement, JsonObject, JsonPrimitive, Members};
use crate::format::{Json, JsonEncodingException};
use crate::parse::{self, JsonDecodingException, Step};
use std::fmt;

mod float;
mod impls;

/// A type written as JSON and read back by a [`Json`] format (what kotlinx.serialization's `@Serializable` makes of a
/// class: its `serializer()`, a `KSerializer` of the JSON format). `#[derive(Serializable)]` implements it (see the
/// crate's docs for its attributes); the numbers, strings, `bool`, `char`, `Option`, lists, sets, maps, boxes, the
/// elements, paths and socket addresses have it. A type of the app's own written another way implements it by hand
/// (kotlinx's custom `KSerializer`): `serialize` gives its element, `deserialize` reads it back from one, an error
/// made by the decoder ([`JsonDecoder::error`]) saying where.
pub trait Serializable: Sized {
    /// Whether null is one of its values (kotlinx's `descriptor.isNullable`: `Option`'s): a property of it the input
    /// doesn't have reads as null where the format's `explicitNulls` is false.
    const IS_NULLABLE: bool = false;

    /// Its value as an element (kotlinx's `serialize(encoder, value)`).
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException>;

    /// A value read from `element` (kotlinx's `deserialize(decoder)`).
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<Self, SerializationException>;

    /// Whether a property of it with a default value reads as the default where the input has `element` and the
    /// format's `coerceInputValues` is on (kotlinx's coercion): a null where it isn't nullable, an entry its enum
    /// doesn't have.
    fn coerces(decoder: &JsonDecoder<'_>, element: &JsonElement) -> bool {
        let _ = decoder;
        !Self::IS_NULLABLE && element.is_null()
    }
}

/// What a value can't be written as or read back from (kotlinx's `SerializationException`): what a serializer
/// returns; the format gives it as a [`JsonEncodingException`] or a [`JsonDecodingException`] (with the value's place).
///
/// Kotlin: `kotlinx.serialization.SerializationException`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerializationException {
    message: String,
    /// The path to the value it is about (none: the place it surfaced, where the decoder gives it one).
    steps: Option<Vec<Step>>,
}

impl SerializationException {
    /// An exception saying `message` (kotlinx's `SerializationException(message)`).
    ///
    /// Kotlin: `SerializationException(message: String?)`
    pub fn new(message: impl Into<String>) -> SerializationException {
        SerializationException { message: message.into(), steps: None }
    }

    /// What it says (kotlinx's `message`).
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for SerializationException {
    /// As Kotlin's `toString()` of the exception says it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SerializationException: {}", self.message)
    }
}

impl std::error::Error for SerializationException {}

/// What a [`Serializable`] value is written by (kotlinx's `JsonEncoder`): its format, and the values in it.
///
/// Kotlin: `kotlinx.serialization.json.JsonEncoder`
pub struct JsonEncoder<'a> {
    json: &'a Json,
    /// Whether a float is written as Kotlin writes it (`1.0E16`): inside a value of a type of the Kotlin syntax's
    /// (`#[kotlin_floats]`), as kotlinx on the JVM writes its numbers.
    kotlin_floats: bool,
}

impl<'a> JsonEncoder<'a> {
    /// The format it writes (kotlinx's `json`).
    pub fn json(&self) -> &'a Json {
        self.json
    }

    /// `value`'s element (kotlinx's `encodeSerializableValue`).
    pub fn encode<T: Serializable>(&mut self, value: &T) -> Result<JsonElement, SerializationException> {
        value.serialize(self)
    }

    /// A `Double`'s element: its shortest text (`1.0`, `1e20`; inside a `#[kotlin_floats]` type's value as Kotlin
    /// writes it, `1.0E20`); `NaN` and the infinities where the format allows them
    /// (`allowSpecialFloatingPointValues`), an error otherwise.
    ///
    /// Kotlin: `encodeDouble(value: Double)`
    pub fn encode_double(&mut self, value: f64) -> Result<JsonElement, SerializationException> {
        if !value.is_finite() {
            self.special(value.is_nan(), value < 0.0)
        } else if self.kotlin_floats {
            Ok(literal(kompoz_runtime::kt::KtToString::kt_to_string(&value)))
        } else {
            Ok(literal(float::f64_text(value)))
        }
    }

    /// A `Float`'s element: its own shortest text (`0.1`, not the `Double`'s `0.10000000149011612`; inside a
    /// `#[kotlin_floats]` type's value as Kotlin writes it, `1.0E10`).
    ///
    /// Kotlin: `encodeFloat(value: Float)`
    pub fn encode_float(&mut self, value: f32) -> Result<JsonElement, SerializationException> {
        if !value.is_finite() {
            self.special(value.is_nan(), value < 0.0)
        } else if self.kotlin_floats {
            Ok(literal(kompoz_runtime::kt::KtToString::kt_to_string(&value)))
        } else {
            Ok(literal(float::f32_text(value)))
        }
    }

    fn special(&self, nan: bool, negative: bool) -> Result<JsonElement, SerializationException> {
        let text = match (nan, negative) {
            (true, _) => "NaN",
            (false, false) => "Infinity",
            (false, true) => "-Infinity",
        };
        if self.json.allow_special_floating_point_values {
            Ok(literal(text))
        } else {
            Err(SerializationException::new(crate::format::special_number_message(text)))
        }
    }
}

/// What a [`Serializable`] value is read by (kotlinx's `JsonDecoder`): its format, and the path to the value being
/// read (`$.files[2]`), which its errors are given.
///
/// Kotlin: `kotlinx.serialization.json.JsonDecoder`
pub struct JsonDecoder<'a> {
    json: &'a Json,
    path: Vec<Step>,
    /// The class discriminator the next structure read has, to skip as a known key (a sealed class's subclass).
    discriminator: Option<String>,
    /// Whether a map's key is being read: a primitive's content is read from its text (`"12"` an `Int`).
    map_key: bool,
}

impl<'a> JsonDecoder<'a> {
    fn new(json: &'a Json) -> JsonDecoder<'a> {
        JsonDecoder { json, path: Vec::new(), discriminator: None, map_key: false }
    }

    /// The format it reads (kotlinx's `json`).
    pub fn json(&self) -> &'a Json {
        self.json
    }

    /// The path to the value being read, as kotlinx writes it (`$`, `$.files[2].size`).
    pub fn path(&self) -> String {
        parse::path_text(&self.path)
    }

    /// An error about the value being read: `message`, at its place.
    pub fn error(&self, message: impl Into<String>) -> SerializationException {
        SerializationException { message: message.into(), steps: Some(self.path.clone()) }
    }

    /// A value of `T` read from `element`, at the same place (kotlinx's `decodeSerializableValue`).
    pub fn decode<T: Serializable>(&mut self, element: &JsonElement) -> Result<T, SerializationException> {
        T::deserialize(self, element).map_err(|e| self.placed(e))
    }

    /// A value of `T` read from `element`, the member `key` of the object being read.
    pub fn decode_member<T: Serializable>(
        &mut self,
        key: &str,
        element: &JsonElement,
    ) -> Result<T, SerializationException> {
        self.path.push(Step::Key(key.to_string()));
        let r = self.decode(element);
        self.path.pop();
        r
    }

    /// A value of `T` read from `element`, the item `index` of the array being read.
    pub fn decode_item<T: Serializable>(
        &mut self,
        index: usize,
        element: &JsonElement,
    ) -> Result<T, SerializationException> {
        self.path.push(Step::Index(index));
        let r = self.decode(element);
        self.path.pop();
        r
    }

    /// A map's key `key` read as a `K` (a primitive's text: `"12"` an `Int`, an enum entry's name).
    pub fn decode_map_key<K: Serializable>(&mut self, key: &str) -> Result<K, SerializationException> {
        self.path.push(Step::Key(key.to_string()));
        self.map_key = true;
        let r = self.decode(&JsonElement::Primitive(JsonPrimitive::string(key)));
        self.map_key = false;
        self.path.pop();
        r
    }

    /// `e` with the place being read where it has none.
    fn placed(&self, mut e: SerializationException) -> SerializationException {
        if e.steps.is_none() {
            e.steps = Some(self.path.clone());
        }
        e
    }

    /// `element`'s content where it is a primitive that isn't null and, but for a map's key, isn't a string: a
    /// number's or a boolean's text; an error saying it should be `what` otherwise.
    pub(crate) fn literal<'e>(&self, element: &'e JsonElement, what: &str) -> Result<&'e str, SerializationException> {
        match element.as_primitive() {
            Some(p) if !p.is_null() && (!p.is_string() || self.map_key) => Ok(p.as_str()),
            _ => Err(self.error(format!("Expected {what}, but had {} instead", shown(element)))),
        }
    }

    /// `element`'s text where it is a string (or, for a map's key, any primitive but null).
    pub(crate) fn string<'e>(&self, element: &'e JsonElement) -> Result<&'e str, SerializationException> {
        match element.as_primitive() {
            Some(p) if p.is_string() || (self.map_key && !p.is_null()) => Ok(p.as_str()),
            _ => Err(self.error(format!("Expected a string, but had {} instead", shown(element)))),
        }
    }
}

/// An element as an error shows it: its kind and its JSON, cut short.
pub(crate) fn shown(e: &JsonElement) -> String {
    let mut text = String::new();
    crate::print::compact(&mut text, e);
    if text.len() > 60 {
        let mut end = 57;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("...");
    }
    format!("{} {text}", crate::format::kind_of(e))
}

fn literal(text: impl Into<std::sync::Arc<str>>) -> JsonElement {
    JsonElement::Primitive(JsonPrimitive::literal(text))
}

impl Json {
    /// `value` written as JSON (kotlinx's `Json.encodeToString(value)`): compact, or indented where the format prints
    /// prettily.
    ///
    /// # Panics
    /// `SerializationException` where it can't be ([`try_encode_to_string`](Self::try_encode_to_string) gives it as
    /// an error): a number JSON can't hold where the format doesn't allow them, a map's key that isn't a primitive, a
    /// property named as its sealed class's discriminator.
    ///
    /// Kotlin: `encodeToString(value: T): String`
    #[track_caller]
    pub fn encode_to_string<T: Serializable>(&self, value: &T) -> String {
        self.try_encode_to_string(value).unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`encode_to_string`](Self::encode_to_string), what can't be written an error.
    pub fn try_encode_to_string<T: Serializable>(&self, value: &T) -> Result<String, JsonEncodingException> {
        let element = self.try_encode_to_json_element(value)?;
        Ok(self.print(&element))
    }

    /// `value` as an element (kotlinx's `Json.encodeToJsonElement(value)`).
    ///
    /// # Panics
    /// As [`encode_to_string`](Self::encode_to_string).
    ///
    /// Kotlin: `encodeToJsonElement(value: T): JsonElement`
    #[track_caller]
    pub fn encode_to_json_element<T: Serializable>(&self, value: &T) -> JsonElement {
        self.try_encode_to_json_element(value).unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`encode_to_json_element`](Self::encode_to_json_element), what can't be written an error.
    pub fn try_encode_to_json_element<T: Serializable>(&self, value: &T) -> Result<JsonElement, JsonEncodingException> {
        value
            .serialize(&mut JsonEncoder { json: self, kotlin_floats: false })
            .map_err(|e| JsonEncodingException(e.message))
    }

    /// `string` read as JSON and as a `T` (kotlinx's `Json.decodeFromString<T>(string)`).
    ///
    /// # Panics
    /// `SerializationException` where it isn't JSON or isn't a `T` (kotlinx's `JsonDecodingException`;
    /// [`try_decode_from_string`](Self::try_decode_from_string) gives it as an error).
    ///
    /// Kotlin: `decodeFromString(string: String): T`
    #[track_caller]
    pub fn decode_from_string<T: Serializable>(&self, string: &str) -> T {
        self.try_decode_from_string(string).unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`decode_from_string`](Self::decode_from_string), what isn't JSON or isn't a `T` an error: at its place in the
    /// text, with its path (a property the input doesn't have: at its object; an unknown key: at its value).
    pub fn try_decode_from_string<T: Serializable>(&self, string: &str) -> Result<T, JsonDecodingException> {
        let element = parse::parse(string)?;
        T::deserialize(&mut JsonDecoder::new(self), &element)
            .map_err(|e| parse::error_at_path(string, e.steps.as_deref().unwrap_or(&[]), e.message))
    }

    /// `element` read as a `T` (kotlinx's `Json.decodeFromJsonElement<T>(element)`).
    ///
    /// # Panics
    /// `SerializationException` where it isn't a `T`
    /// ([`try_decode_from_json_element`](Self::try_decode_from_json_element) gives it as an error).
    ///
    /// Kotlin: `decodeFromJsonElement(element: JsonElement): T`
    #[track_caller]
    pub fn decode_from_json_element<T: Serializable>(&self, element: &JsonElement) -> T {
        self.try_decode_from_json_element(element).unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`decode_from_json_element`](Self::decode_from_json_element), what isn't a `T` an error: with its path, and no
    /// place in a text (its line 0).
    pub fn try_decode_from_json_element<T: Serializable>(
        &self,
        element: &JsonElement,
    ) -> Result<T, JsonDecodingException> {
        T::deserialize(&mut JsonDecoder::new(self), element).map_err(|e| {
            let mut input = String::new();
            crate::print::compact(&mut input, element);
            if input.len() > 200 {
                let mut end = 200;
                while !input.is_char_boundary(end) {
                    end -= 1;
                }
                input.truncate(end);
                input.push_str(".....");
            }
            JsonDecodingException {
                offset: 0,
                line: 0,
                column: 0,
                path: parse::path_text(e.steps.as_deref().unwrap_or(&[])),
                reason: e.message,
                input,
            }
        })
    }
}

/// What `#[derive(Serializable)]`'s code calls (the crate's `__private`: not an API of its own, it changes with the
/// derive).
pub(crate) mod derive {
    use super::*;

    pub use crate::element::JsonElement;

    /// kotlinx's `EncodeDefault.Mode`: whether a property equal to its default value is written whatever the
    /// format's `encodeDefaults`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum EncodeDefault {
        Always,
        Never,
    }

    /// A `#[kotlin_floats]` type's value written by `f`: its floats as Kotlin writes them (`1.0E16`), the encoder's
    /// way back after it.
    pub fn kotlin_floats<'a, R>(encoder: &mut JsonEncoder<'a>, f: impl FnOnce(&mut JsonEncoder<'a>) -> R) -> R {
        let was = std::mem::replace(&mut encoder.kotlin_floats, true);
        let r = f(encoder);
        encoder.kotlin_floats = was;
        r
    }

    /// A string's element (an enum entry's name).
    pub fn string(text: &'static str) -> JsonElement {
        JsonElement::Primitive(JsonPrimitive::string(text))
    }

    /// The members of an object being written.
    pub struct StructureEncoder {
        members: Members,
        /// The class discriminator's key, the sealed class's and the subclass's serial names.
        discriminator: Option<(String, &'static str, &'static str)>,
    }

    impl StructureEncoder {
        /// A class's object.
        pub fn new() -> StructureEncoder {
            StructureEncoder { members: Members::default(), discriminator: None }
        }

        /// A sealed class's subclass's object: the discriminator (the enum's own key, or the format's) first.
        pub fn polymorphic(
            encoder: &JsonEncoder<'_>,
            key: Option<&'static str>,
            base: &'static str,
            serial_name: &'static str,
        ) -> StructureEncoder {
            let key = key.map_or_else(|| encoder.json.class_discriminator.to_string(), str::to_string);
            let mut members = Members::default();
            members.put(&key, string(serial_name));
            StructureEncoder { members, discriminator: Some((key, base, serial_name)) }
        }

        fn put(
            &mut self,
            encoder: &JsonEncoder<'_>,
            key: &str,
            value: JsonElement,
        ) -> Result<(), SerializationException> {
            if let Some((discriminator, base, serial_name)) = &self.discriminator
                && discriminator == key
            {
                return Err(SerializationException::new(format!(
                    "Sealed class '{serial_name}' cannot be serialized as base class '{base}' because it has property name that conflicts with JSON class discriminator '{discriminator}'. You can either change class discriminator in JsonConfiguration, rename property with #[serial_name] or give the enum another #[json_class_discriminator]"
                )));
            }
            if value.is_null() && !encoder.json.explicit_nulls {
                return Ok(());
            }
            self.members.put(key, value);
            Ok(())
        }

        /// A property without a default value: always written (but a null where the format's `explicitNulls` is
        /// off).
        pub fn property<T: Serializable>(
            &mut self,
            encoder: &mut JsonEncoder<'_>,
            key: &'static str,
            value: &T,
        ) -> Result<(), SerializationException> {
            let element = value.serialize(encoder)?;
            self.put(encoder, key, element)
        }

        /// A property with a default value: written where it isn't the default, or where `mode` or the format's
        /// `encodeDefaults` says so.
        pub fn property_with_default<T: Serializable + PartialEq>(
            &mut self,
            encoder: &mut JsonEncoder<'_>,
            key: &'static str,
            value: &T,
            mode: Option<EncodeDefault>,
            default: impl FnOnce() -> T,
        ) -> Result<(), SerializationException> {
            let write = match mode {
                Some(EncodeDefault::Always) => true,
                Some(EncodeDefault::Never) => *value != default(),
                None => encoder.json.encode_defaults || *value != default(),
            };
            if write { self.property(encoder, key, value) } else { Ok(()) }
        }

        /// The members of `element`, an object (a sealed class's variant `V(Inner)`: `Inner`'s properties).
        pub fn flatten(
            &mut self,
            encoder: &JsonEncoder<'_>,
            element: JsonElement,
            serial_name: &'static str,
        ) -> Result<(), SerializationException> {
            let JsonElement::Object(o) = element else {
                return Err(SerializationException::new(format!(
                    "'{serial_name}' is a sealed class's subclass written as an object, but its value is {}",
                    shown(&element)
                )));
            };
            for (k, v) in o.iter() {
                self.put(encoder, k, v.clone())?;
            }
            Ok(())
        }

        /// The object.
        pub fn end(self) -> JsonElement {
            JsonElement::Object(JsonObject::from_members(self.members))
        }
    }

    impl Default for StructureEncoder {
        fn default() -> StructureEncoder {
            StructureEncoder::new()
        }
    }

    /// An object being read as a class.
    pub struct StructureDecoder<'e> {
        object: &'e JsonObject,
        serial_name: &'static str,
        /// Its sealed class's discriminator, a known key.
        discriminator: Option<String>,
    }

    /// `element` read as the class `serial_name`'s object.
    pub fn begin_structure<'e>(
        decoder: &mut JsonDecoder<'_>,
        element: &'e JsonElement,
        serial_name: &'static str,
    ) -> Result<StructureDecoder<'e>, SerializationException> {
        let discriminator = decoder.discriminator.take();
        match element {
            JsonElement::Object(object) => Ok(StructureDecoder { object, serial_name, discriminator }),
            other => Err(decoder.error(format!(
                "Expected JsonObject, but had {} as the serialized body of {serial_name}",
                shown(other)
            ))),
        }
    }

    impl StructureDecoder<'_> {
        /// The member `key` (or, where the format uses them, one of its `alternatives`): its key and value.
        fn find(
            &self,
            decoder: &JsonDecoder<'_>,
            key: &'static str,
            alternatives: &[&'static str],
        ) -> Option<(&'static str, &JsonElement)> {
            if let Some(v) = self.object.get_ref(key) {
                return Some((key, v));
            }
            if decoder.json.use_alternative_names {
                for a in alternatives {
                    if let Some(v) = self.object.get_ref(a) {
                        return Some((a, v));
                    }
                }
            }
            None
        }

        /// A property without a default value: an error where the input doesn't have it (but a nullable one where
        /// the format's `explicitNulls` is off: null).
        pub fn property<T: Serializable>(
            &self,
            decoder: &mut JsonDecoder<'_>,
            key: &'static str,
            alternatives: &[&'static str],
        ) -> Result<T, SerializationException> {
            match self.find(decoder, key, alternatives) {
                Some((k, v)) => decoder.decode_member(k, v),
                None if T::IS_NULLABLE && !decoder.json.explicit_nulls => decoder.decode(&crate::JsonNull),
                None => Err(decoder.error(format!(
                    "Field '{key}' is required for type with serial name '{}', but it was missing",
                    self.serial_name
                ))),
            }
        }

        /// A property with a default value: the default where the input doesn't have it (or, where the format
        /// coerces input values, has a value its type coerces).
        pub fn property_or<T: Serializable>(
            &self,
            decoder: &mut JsonDecoder<'_>,
            key: &'static str,
            alternatives: &[&'static str],
            default: impl FnOnce() -> T,
        ) -> Result<T, SerializationException> {
            match self.find(decoder, key, alternatives) {
                Some((_, v)) if decoder.json.coerce_input_values && T::coerces(decoder, v) => Ok(default()),
                Some((k, v)) => decoder.decode_member(k, v),
                None => Ok(default()),
            }
        }

        /// Its keys checked: one that is none of `known` (nor the discriminator) is an error, unless the format or the
        /// class (`ignore_unknown_keys`) ignores them.
        pub fn check_unknown_keys(
            &self,
            decoder: &JsonDecoder<'_>,
            known: &[&'static str],
            ignore_unknown_keys: bool,
        ) -> Result<(), SerializationException> {
            if ignore_unknown_keys || decoder.json.ignore_unknown_keys {
                return Ok(());
            }
            for (k, _) in self.object.iter() {
                if !known.contains(&k) && self.discriminator.as_deref() != Some(k) {
                    let mut path = decoder.path.clone();
                    path.push(Step::Key(k.to_string()));
                    return Err(SerializationException {
                        message: format!(
                            "Encountered an unknown key '{k}'. Use 'ignoreUnknownKeys = true' in 'Json {{}}' builder or '#[json_ignore_unknown_keys]' to ignore unknown keys."
                        ),
                        steps: Some(path),
                    });
                }
            }
            Ok(())
        }
    }

    /// A sealed class's object: the index in `names` of its subclass, as its discriminator names it (or
    /// `default_index`'s, the default deserializer's, where it names none or isn't there). The subclass's structure
    /// read next knows the discriminator.
    pub fn begin_polymorphic(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
        base: &'static str,
        key: Option<&'static str>,
        names: &[&'static str],
        default_index: Option<usize>,
    ) -> Result<usize, SerializationException> {
        let key = key.map_or_else(|| decoder.json.class_discriminator.to_string(), str::to_string);
        let JsonElement::Object(o) = element else {
            return Err(decoder.error(format!(
                "Expected JsonObject, but had {} as the serialized body of sealed {base}",
                shown(element)
            )));
        };
        let index = match o.get_ref(&key) {
            None => default_index.ok_or_else(|| {
                decoder.error(format!(
                    "Class discriminator '{key}' was missing and no default serializers were registered in the polymorphic scope of '{base}'."
                ))
            })?,
            Some(JsonElement::Primitive(p)) if p.is_string() => {
                let name = p.as_str();
                match names.iter().position(|n| *n == name).or(default_index) {
                    Some(i) => i,
                    None => {
                        let mut path = decoder.path.clone();
                        path.push(Step::Key(key.clone()));
                        return Err(SerializationException {
                            message: format!(
                                "Serializer for subclass '{name}' is not found in the polymorphic scope of '{base}': no variant has the serial name '{name}' (a #[default_deserializer] variant reads the ones it doesn't know)"
                            ),
                            steps: Some(path),
                        });
                    }
                }
            }
            Some(other) => {
                let mut path = decoder.path.clone();
                path.push(Step::Key(key.clone()));
                return Err(SerializationException {
                    message: format!("Expected the class discriminator '{key}' to be a string, but had {} instead", shown(other)),
                    steps: Some(path),
                });
            }
        };
        decoder.discriminator = Some(key);
        Ok(index)
    }

    /// The discriminator a subclass's structure didn't take (a variant `V(Inner)` whose `Inner` isn't a class)
    /// forgotten.
    pub fn end_polymorphic(decoder: &mut JsonDecoder<'_>) {
        decoder.discriminator = None;
    }

    /// The entry of an enum class `serial_name` that `element` names: its index in `names` (each entry's serial name
    /// and alternative names), or `default_index`'s where it names none.
    pub fn decode_enum(
        decoder: &mut JsonDecoder<'_>,
        element: &JsonElement,
        serial_name: &'static str,
        names: &[(&'static str, &[&'static str])],
        default_index: Option<usize>,
    ) -> Result<usize, SerializationException> {
        let name = decoder.string(element)?;
        match entry(decoder, name, names).or(default_index) {
            Some(i) => Ok(i),
            None => Err(decoder.error(format!("{serial_name} does not contain element with name '{name}'"))),
        }
    }

    fn entry(decoder: &JsonDecoder<'_>, name: &str, names: &[(&'static str, &[&'static str])]) -> Option<usize> {
        let same = |a: &str| {
            if decoder.json.decode_enums_case_insensitive { a.to_lowercase() == name.to_lowercase() } else { a == name }
        };
        names.iter().position(|(n, alternatives)| {
            same(n) || (decoder.json.use_alternative_names && alternatives.iter().any(|a| same(a)))
        })
    }

    /// Whether `element` is a value an enum class's property coerces to its default: a null, or a string naming
    /// none of its entries.
    pub fn enum_coerces(
        decoder: &JsonDecoder<'_>,
        element: &JsonElement,
        names: &[(&'static str, &[&'static str])],
    ) -> bool {
        match element.as_primitive() {
            Some(p) if p.is_null() => true,
            Some(p) if p.is_string() => entry(decoder, p.as_str(), names).is_none(),
            _ => false,
        }
    }
}
