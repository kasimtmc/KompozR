//! kotlinx's `Json` format as far as elements go: `Json.parseToJsonElement(text)`, a configured instance
//! (`Json { prettyPrint = true }`), and `encodeToString`/`decodeFromString` of an element through its serializer
//! (`JsonElement.serializer()`, `JsonObject.serializer()`, …).

use crate::element::{JsonArray, JsonElement, JsonObject, JsonPrimitive};
use crate::parse::{self, JsonDecodingException};
use kompoz_runtime::KotlinProperties;
use std::borrow::Cow;
use std::fmt;

/// The JSON format (kotlinx's `Json`): how it writes elements — compact (its default, [`Json::Default`]) or indented
/// ([`pretty_print`](JsonBuilder::pretty_print)) — and reads them (always strictly, RFC 8259's grammar: see
/// [`parse_to_json_element`](Self::parse_to_json_element)). Kotlin's `Json.parseToJsonElement(text)` is the
/// default's: the value [`Json`](const@Json).
///
/// Kotlin: `kotlinx.serialization.json.Json`
#[derive(Clone, Debug, PartialEq)]
pub struct Json {
    pretty_print: bool,
    pretty_print_indent: Cow<'static, str>,
    allow_special_floating_point_values: bool,
}

/// The default format (kotlinx's `Json`, its companion `Json.Default`): what `Json.parseToJsonElement(text)` and
/// `Json.encodeToString(…)` are called on.
///
/// Kotlin: `Json`
#[allow(non_upper_case_globals)]
pub const Json: Json = Json::Default;

/// What configures a format (kotlinx's `JsonBuilder`, the receiver of `Json { … }`'s lambda): its properties start as
/// the format's it is made from.
///
/// Kotlin: `kotlinx.serialization.json.JsonBuilder`
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct JsonBuilder {
    /// Whether elements are written indented, each member and element on a line of its own (kotlinx's
    /// `prettyPrint`; false: compact).
    pub pretty_print: bool,
    /// What indents a level where it is written indented (kotlinx's `prettyPrintIndent`: four spaces); only
    /// whitespace JSON allows (spaces, tabs, line breaks).
    pub pretty_print_indent: String,
    /// Whether a number JSON can't hold (`NaN`, `Infinity`) is written as such (kotlinx's
    /// `allowSpecialFloatingPointValues`; false: writing one is an error).
    pub allow_special_floating_point_values: bool,
}

impl Json {
    /// The default format: compact, special floating-point values refused.
    ///
    /// Kotlin: `Json.Default`
    #[allow(non_upper_case_globals)]
    pub const Default: Json = Json {
        pretty_print: false,
        pretty_print_indent: Cow::Borrowed("    "),
        allow_special_floating_point_values: false,
    };

    /// A format configured by `builder_action` from the default one (kotlinx's `Json { prettyPrint = true }`).
    ///
    /// # Panics
    /// `IllegalArgumentException` where the indent isn't whitespace JSON allows (kotlinx's `require`).
    ///
    /// Kotlin: `Json(builderAction: JsonBuilder.() -> Unit): Json`
    #[track_caller]
    pub fn new(builder_action: impl FnOnce(&mut JsonBuilder)) -> Json {
        Json::with_base(&Json::Default, builder_action)
    }

    /// A format configured by `builder_action` from `from`'s configuration (kotlinx's `Json(from) { … }`).
    ///
    /// # Panics
    /// `IllegalArgumentException` where the indent isn't whitespace JSON allows.
    ///
    /// Kotlin: `Json(from: Json, builderAction: JsonBuilder.() -> Unit): Json`
    #[track_caller]
    pub fn with_base(from: &Json, builder_action: impl FnOnce(&mut JsonBuilder)) -> Json {
        let mut b = JsonBuilder {
            pretty_print: from.pretty_print,
            pretty_print_indent: from.pretty_print_indent.to_string(),
            allow_special_floating_point_values: from.allow_special_floating_point_values,
        };
        builder_action(&mut b);
        if !b.pretty_print_indent.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
            panic!(
                "IllegalArgumentException: Only whitespace, tab, newline and carriage return are allowed as pretty print symbols. Had {}",
                b.pretty_print_indent
            );
        }
        Json {
            pretty_print: b.pretty_print,
            pretty_print_indent: Cow::Owned(b.pretty_print_indent),
            allow_special_floating_point_values: b.allow_special_floating_point_values,
        }
    }

    /// `string` read as one JSON element (kotlinx's `parseToJsonElement`): RFC 8259's grammar, strictly (no comments,
    /// trailing commas, unquoted keys or values, leading zeros, control characters in strings, lone surrogates, or
    /// text after the value), objects and arrays nested at most [`MAX_DEPTH`](crate::MAX_DEPTH) deep. Numbers keep
    /// their text (an integer of any size reads back exactly as a `Long`), an object its members' order.
    ///
    /// # Panics
    /// `SerializationException` where `string` isn't JSON (kotlinx's `JsonDecodingException`: the offset, line and
    /// column, the path and what was wrong). [`try_parse_to_json_element`](Self::try_parse_to_json_element) gives
    /// it as an error.
    ///
    /// Kotlin: `parseToJsonElement(string: String): JsonElement`
    #[track_caller]
    pub fn parse_to_json_element(&self, string: &str) -> JsonElement {
        self.try_parse_to_json_element(string).unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`parse_to_json_element`](Self::parse_to_json_element), what isn't JSON an error.
    pub fn try_parse_to_json_element(&self, string: &str) -> Result<JsonElement, JsonDecodingException> {
        parse::parse(string)
    }

    /// `value` written as JSON by `serializer` (kotlinx's `encodeToString(JsonElement.serializer(), element)`):
    /// compact, or indented where the format prints prettily.
    ///
    /// # Panics
    /// `SerializationException` for a number JSON can't hold (`NaN`, `Infinity`) where the format doesn't allow them
    /// ([`try_encode_to_string`](Self::try_encode_to_string) gives it as an error).
    ///
    /// Kotlin: `encodeToString(serializer: SerializationStrategy<T>, value: T): String`
    #[track_caller]
    pub fn encode_to_string<S: ElementSerializer>(&self, serializer: S, value: &S::Value) -> String {
        self.try_encode_to_string(serializer, value).unwrap_or_else(|e| panic!("{e}"))
    }

    /// An element written as JSON (kotlinx's reified `encodeToString(element)`).
    ///
    /// # Panics
    /// As [`encode_to_string`](Self::encode_to_string).
    ///
    /// Kotlin: `encodeToString(value: JsonElement): String`
    #[track_caller]
    pub fn encode_element_to_string(&self, value: &JsonElement) -> String {
        self.encode_to_string(JsonElementSerializer, value)
    }

    /// [`encode_to_string`](Self::encode_to_string), a number JSON can't hold an error.
    pub fn try_encode_to_string<S: ElementSerializer>(
        &self,
        _serializer: S,
        value: &S::Value,
    ) -> Result<String, JsonEncodingException> {
        let element = S::to_element(value);
        if !self.allow_special_floating_point_values
            && let Some(special) = special_number(&element)
        {
            return Err(JsonEncodingException(format!(
                "Unexpected special floating-point value {special}. By default, non-finite floating point values are prohibited because they do not conform JSON specification. It is possible to deserialize them using 'JsonBuilder.allowSpecialFloatingPointValues = true'"
            )));
        }
        let mut out = String::new();
        if self.pretty_print {
            crate::print::pretty(&mut out, &element, &self.pretty_print_indent, 0);
        } else {
            crate::print::compact(&mut out, &element);
        }
        Ok(out)
    }

    /// `string` read as JSON and as what `serializer` reads (kotlinx's `decodeFromString(JsonObject.serializer(),
    /// text)`): an element, or an object, an array, a primitive.
    ///
    /// # Panics
    /// `SerializationException` where it isn't JSON, or isn't of the serializer's kind.
    ///
    /// Kotlin: `decodeFromString(deserializer: DeserializationStrategy<T>, string: String): T`
    #[track_caller]
    pub fn decode_from_string<S: ElementSerializer>(&self, serializer: S, string: &str) -> S::Value {
        self.try_decode_from_string(serializer, string).unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`decode_from_string`](Self::decode_from_string), what isn't of the serializer's kind an error.
    pub fn try_decode_from_string<S: ElementSerializer>(
        &self,
        _serializer: S,
        string: &str,
    ) -> Result<S::Value, JsonDecodingException> {
        let element = parse::parse(string)?;
        let kind = kind_of(&element);
        S::from_element(element)
            .ok_or_else(|| parse::value_error(string, format!("Expected {}, but had {kind} instead", S::KIND)))
    }
}

/// The first number JSON can't hold in `e` (a `Double` or `Float` made `NaN` or infinite), as written.
fn special_number(e: &JsonElement) -> Option<String> {
    match e {
        JsonElement::Primitive(p) => {
            (!p.is_string() && matches!(p.as_str(), "NaN" | "Infinity" | "-Infinity")).then(|| p.content())
        }
        JsonElement::Object(o) => o.iter().find_map(|(_, v)| special_number(v)),
        JsonElement::Array(a) => a.iter().find_map(special_number),
    }
}

fn kind_of(e: &JsonElement) -> &'static str {
    match e {
        JsonElement::Primitive(p) if p.is_null() => "JsonNull",
        JsonElement::Primitive(_) => "JsonPrimitive",
        JsonElement::Object(_) => "JsonObject",
        JsonElement::Array(_) => "JsonArray",
    }
}

/// What can't be written as JSON (kotlinx's `JsonEncodingException`, a `SerializationException`): a number JSON
/// can't hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonEncodingException(pub String);

impl fmt::Display for JsonEncodingException {
    /// As Kotlin's `toString()` of the exception says it (its class `SerializationException`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SerializationException: {}", self.0)
    }
}

impl std::error::Error for JsonEncodingException {}

/// A serializer of an element kind (kotlinx's `JsonElement.serializer()`, `JsonObject.serializer()`,
/// `JsonArray.serializer()`, `JsonPrimitive.serializer()`): what [`Json::encode_to_string`] and
/// [`Json::decode_from_string`] take.
pub trait ElementSerializer {
    /// The kind it writes and reads.
    type Value;
    /// The kind's name, for errors.
    const KIND: &'static str;
    /// A value as an element.
    fn to_element(value: &Self::Value) -> JsonElement;
    /// An element as a value (none: not of the kind).
    fn from_element(element: JsonElement) -> Option<Self::Value>;
}

/// [`JsonElement`]'s serializer (kotlinx's `JsonElement.serializer()`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JsonElementSerializer;

/// [`JsonObject`]'s serializer (kotlinx's `JsonObject.serializer()`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JsonObjectSerializer;

/// [`JsonArray`]'s serializer (kotlinx's `JsonArray.serializer()`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JsonArraySerializer;

/// [`JsonPrimitive`]'s serializer (kotlinx's `JsonPrimitive.serializer()`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JsonPrimitiveSerializer;

impl ElementSerializer for JsonElementSerializer {
    type Value = JsonElement;
    const KIND: &'static str = "JsonElement";
    fn to_element(value: &JsonElement) -> JsonElement {
        value.clone()
    }
    fn from_element(element: JsonElement) -> Option<JsonElement> {
        Some(element)
    }
}

impl ElementSerializer for JsonObjectSerializer {
    type Value = JsonObject;
    const KIND: &'static str = "JsonObject";
    fn to_element(value: &JsonObject) -> JsonElement {
        JsonElement::Object(value.clone())
    }
    fn from_element(element: JsonElement) -> Option<JsonObject> {
        element.as_object().cloned()
    }
}

impl ElementSerializer for JsonArraySerializer {
    type Value = JsonArray;
    const KIND: &'static str = "JsonArray";
    fn to_element(value: &JsonArray) -> JsonElement {
        JsonElement::Array(value.clone())
    }
    fn from_element(element: JsonElement) -> Option<JsonArray> {
        element.as_array().cloned()
    }
}

impl ElementSerializer for JsonPrimitiveSerializer {
    type Value = JsonPrimitive;
    const KIND: &'static str = "JsonPrimitive";
    fn to_element(value: &JsonPrimitive) -> JsonElement {
        JsonElement::Primitive(value.clone())
    }
    fn from_element(element: JsonElement) -> Option<JsonPrimitive> {
        element.as_primitive().cloned()
    }
}

impl JsonObject {
    /// Its serializer (kotlinx's `JsonObject.serializer()`).
    pub fn serializer() -> JsonObjectSerializer {
        JsonObjectSerializer
    }
}

impl JsonArray {
    /// Its serializer (kotlinx's `JsonArray.serializer()`).
    pub fn serializer() -> JsonArraySerializer {
        JsonArraySerializer
    }
}

impl JsonPrimitive {
    /// Its serializer (kotlinx's `JsonPrimitive.serializer()`).
    pub fn serializer() -> JsonPrimitiveSerializer {
        JsonPrimitiveSerializer
    }
}
