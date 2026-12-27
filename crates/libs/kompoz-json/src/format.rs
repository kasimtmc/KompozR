//! kotlinx's `Json` format: `Json.parseToJsonElement(text)`, a configured instance (`Json { prettyPrint = true;
//! ignoreUnknownKeys = true }`), and `encodeToString`/`decodeFromString` of an element through its serializer
//! (`JsonElement.serializer()`, `JsonObject.serializer()`, …). A `@Serializable` type's (`#[derive(Serializable)]`)
//! `encodeToString(value)`, `decodeFromString<T>(text)` and their element forms are the `serial` module's.

use crate::element::{JsonArray, JsonElement, JsonObject, JsonPrimitive};
use crate::parse::{self, JsonDecodingException};
use kompoz_runtime::KotlinProperties;
use std::borrow::Cow;
use std::fmt;

/// The JSON format (kotlinx's `Json`): how it writes elements and `@Serializable` values — compact (its default,
/// [`Json::Default`]) or indented ([`pretty_print`](JsonBuilder::pretty_print)), default values written or not
/// ([`encode_defaults`](JsonBuilder::encode_defaults)), nulls written or not
/// ([`explicit_nulls`](JsonBuilder::explicit_nulls)), a sealed class's discriminator
/// ([`class_discriminator`](JsonBuilder::class_discriminator)) — and how it reads them (always strictly, RFC 8259's
/// grammar: see [`parse_to_json_element`](Self::parse_to_json_element); unknown keys an error or not:
/// [`ignore_unknown_keys`](JsonBuilder::ignore_unknown_keys)). Kotlin's `Json.parseToJsonElement(text)` is the
/// default's: the value [`Json`](const@Json).
///
/// Kotlin: `kotlinx.serialization.json.Json`
#[derive(Clone, Debug, PartialEq)]
pub struct Json {
    pub(crate) pretty_print: bool,
    pub(crate) pretty_print_indent: Cow<'static, str>,
    pub(crate) allow_special_floating_point_values: bool,
    pub(crate) encode_defaults: bool,
    pub(crate) explicit_nulls: bool,
    pub(crate) ignore_unknown_keys: bool,
    pub(crate) class_discriminator: Cow<'static, str>,
    pub(crate) coerce_input_values: bool,
    pub(crate) use_alternative_names: bool,
    pub(crate) decode_enums_case_insensitive: bool,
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
    /// Whether a `@Serializable` value's property equal to its default value (`#[default_value]`) is written
    /// (kotlinx's `encodeDefaults`; false: it is left out, as kotlinx leaves it; `#[encode_default]` on the property
    /// overrides it).
    pub encode_defaults: bool,
    /// Whether a property whose value is null is written as `null` (kotlinx's `explicitNulls`; true). False: it is
    /// left out, and a nullable property (`Option<T>`) the input doesn't have reads as null.
    pub explicit_nulls: bool,
    /// Whether a key of an object that its type has no property of is skipped when it is read (kotlinx's
    /// `ignoreUnknownKeys`; false: it is an error).
    pub ignore_unknown_keys: bool,
    /// The key of a sealed class's (an enum with fields') discriminator, its subclass's serial name (kotlinx's
    /// `classDiscriminator`: `"type"`); `#[json_class_discriminator("…")]` on the enum overrides it.
    pub class_discriminator: String,
    /// Whether a property with a default value reads as its default where the input has a null and its type isn't
    /// nullable, or an enum entry its enum doesn't have (kotlinx's `coerceInputValues`; false: both are errors).
    pub coerce_input_values: bool,
    /// Whether a property's alternative names (`#[json_names("…")]`) are read too (kotlinx's
    /// `useAlternativeNames`; true).
    pub use_alternative_names: bool,
    /// Whether an enum entry's name is read whatever its letters' case (kotlinx's `decodeEnumsCaseInsensitive`;
    /// false).
    pub decode_enums_case_insensitive: bool,
}

impl Json {
    /// The default format: compact, special floating-point values refused, default values left out, nulls written,
    /// unknown keys an error, the class discriminator `"type"`.
    ///
    /// Kotlin: `Json.Default`
    #[allow(non_upper_case_globals)]
    pub const Default: Json = Json {
        pretty_print: false,
        pretty_print_indent: Cow::Borrowed("    "),
        allow_special_floating_point_values: false,
        encode_defaults: false,
        explicit_nulls: true,
        ignore_unknown_keys: false,
        class_discriminator: Cow::Borrowed("type"),
        coerce_input_values: false,
        use_alternative_names: true,
        decode_enums_case_insensitive: false,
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
            encode_defaults: from.encode_defaults,
            explicit_nulls: from.explicit_nulls,
            ignore_unknown_keys: from.ignore_unknown_keys,
            class_discriminator: from.class_discriminator.to_string(),
            coerce_input_values: from.coerce_input_values,
            use_alternative_names: from.use_alternative_names,
            decode_enums_case_insensitive: from.decode_enums_case_insensitive,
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
            encode_defaults: b.encode_defaults,
            explicit_nulls: b.explicit_nulls,
            ignore_unknown_keys: b.ignore_unknown_keys,
            class_discriminator: Cow::Owned(b.class_discriminator),
            coerce_input_values: b.coerce_input_values,
            use_alternative_names: b.use_alternative_names,
            decode_enums_case_insensitive: b.decode_enums_case_insensitive,
        }
    }

    /// Its configuration (kotlinx's `json.configuration`): what it was built with.
    ///
    /// Kotlin: `configuration: JsonConfiguration`
    pub fn configuration(&self) -> JsonConfiguration {
        JsonConfiguration {
            pretty_print: self.pretty_print,
            pretty_print_indent: self.pretty_print_indent.to_string(),
            allow_special_floating_point_values: self.allow_special_floating_point_values,
            encode_defaults: self.encode_defaults,
            explicit_nulls: self.explicit_nulls,
            ignore_unknown_keys: self.ignore_unknown_keys,
            class_discriminator: self.class_discriminator.to_string(),
            coerce_input_values: self.coerce_input_values,
            use_alternative_names: self.use_alternative_names,
            decode_enums_case_insensitive: self.decode_enums_case_insensitive,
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
    /// compact, or indented where the format prints prettily. A value of a `Serializable` type (an element is one)
    /// is [`encode_to_string`](Self::encode_to_string)'s.
    ///
    /// # Panics
    /// `SerializationException` for a number JSON can't hold (`NaN`, `Infinity`) where the format doesn't allow them
    /// ([`try_encode_to_string_with`](Self::try_encode_to_string_with) gives it as an error).
    ///
    /// Kotlin: `encodeToString(serializer: SerializationStrategy<T>, value: T): String`
    #[track_caller]
    pub fn encode_to_string_with<S: ElementSerializer>(&self, serializer: S, value: &S::Value) -> String {
        self.try_encode_to_string_with(serializer, value).unwrap_or_else(|e| panic!("{e}"))
    }

    /// An element written as JSON (kotlinx's reified `encodeToString(element)`; the same as
    /// [`encode_to_string`](Self::encode_to_string) of it).
    ///
    /// # Panics
    /// As [`encode_to_string_with`](Self::encode_to_string_with).
    ///
    /// Kotlin: `encodeToString(value: JsonElement): String`
    #[track_caller]
    pub fn encode_element_to_string(&self, value: &JsonElement) -> String {
        self.encode_to_string_with(JsonElementSerializer, value)
    }

    /// [`encode_to_string_with`](Self::encode_to_string_with), a number JSON can't hold an error.
    pub fn try_encode_to_string_with<S: ElementSerializer>(
        &self,
        _serializer: S,
        value: &S::Value,
    ) -> Result<String, JsonEncodingException> {
        let element = S::to_element(value);
        if !self.allow_special_floating_point_values
            && let Some(special) = special_number(&element)
        {
            return Err(JsonEncodingException(special_number_message(&special)));
        }
        Ok(self.print(&element))
    }

    /// `element` written as this format writes: compact, or indented.
    pub(crate) fn print(&self, element: &JsonElement) -> String {
        let mut out = String::new();
        if self.pretty_print {
            crate::print::pretty(&mut out, element, &self.pretty_print_indent, 0);
        } else {
            crate::print::compact(&mut out, element);
        }
        out
    }

    /// `string` read as JSON and as what `serializer` reads (kotlinx's `decodeFromString(JsonObject.serializer(),
    /// text)`): an element, or an object, an array, a primitive. A `Serializable` type (an element kind is one) is
    /// [`decode_from_string`](Self::decode_from_string)'s.
    ///
    /// # Panics
    /// `SerializationException` where it isn't JSON, or isn't of the serializer's kind.
    ///
    /// Kotlin: `decodeFromString(deserializer: DeserializationStrategy<T>, string: String): T`
    #[track_caller]
    pub fn decode_from_string_with<S: ElementSerializer>(&self, serializer: S, string: &str) -> S::Value {
        self.try_decode_from_string_with(serializer, string).unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`decode_from_string_with`](Self::decode_from_string_with), what isn't of the serializer's kind an error.
    pub fn try_decode_from_string_with<S: ElementSerializer>(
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

/// What writing a number JSON can't hold says (kotlinx's `InvalidFloatingPointEncoded`).
pub(crate) fn special_number_message(special: &str) -> String {
    format!(
        "Unexpected special floating-point value {special}. By default, non-finite floating point values are prohibited because they do not conform JSON specification. It is possible to deserialize them using 'JsonBuilder.allowSpecialFloatingPointValues = true'"
    )
}

/// The first number JSON can't hold in `e` (a `Double` or `Float` made `NaN` or infinite), as written.
pub(crate) fn special_number(e: &JsonElement) -> Option<String> {
    match e {
        JsonElement::Primitive(p) => {
            (!p.is_string() && matches!(p.as_str(), "NaN" | "Infinity" | "-Infinity")).then(|| p.content())
        }
        JsonElement::Object(o) => o.iter().find_map(|(_, v)| special_number(v)),
        JsonElement::Array(a) => a.iter().find_map(special_number),
    }
}

pub(crate) fn kind_of(e: &JsonElement) -> &'static str {
    match e {
        JsonElement::Primitive(p) if p.is_null() => "JsonNull",
        JsonElement::Primitive(_) => "JsonPrimitive",
        JsonElement::Object(_) => "JsonObject",
        JsonElement::Array(_) => "JsonArray",
    }
}

/// What can't be written as JSON (kotlinx's `JsonEncodingException`, a `SerializationException`): a number JSON
/// can't hold, a map's key that isn't a primitive, a property named as its sealed class's discriminator.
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
/// `JsonArray.serializer()`, `JsonPrimitive.serializer()`): what [`Json::encode_to_string_with`] and
/// [`Json::decode_from_string_with`] take.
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

/// A format's configuration (kotlinx's `JsonConfiguration`, [`Json::configuration`]): what [`JsonBuilder`] set.
///
/// Kotlin: `kotlinx.serialization.json.JsonConfiguration`
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
pub struct JsonConfiguration {
    /// Kotlin's `prettyPrint`.
    pub pretty_print: bool,
    /// Kotlin's `prettyPrintIndent`.
    pub pretty_print_indent: String,
    /// Kotlin's `allowSpecialFloatingPointValues`.
    pub allow_special_floating_point_values: bool,
    /// Kotlin's `encodeDefaults`.
    pub encode_defaults: bool,
    /// Kotlin's `explicitNulls`.
    pub explicit_nulls: bool,
    /// Kotlin's `ignoreUnknownKeys`.
    pub ignore_unknown_keys: bool,
    /// Kotlin's `classDiscriminator`.
    pub class_discriminator: String,
    /// Kotlin's `coerceInputValues`.
    pub coerce_input_values: bool,
    /// Kotlin's `useAlternativeNames`.
    pub use_alternative_names: bool,
    /// Kotlin's `decodeEnumsCaseInsensitive`.
    pub decode_enums_case_insensitive: bool,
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
