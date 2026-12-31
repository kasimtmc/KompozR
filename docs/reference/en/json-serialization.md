# Typed JSON: `#[derive(Serializable)]`

kotlinx.serialization's `@Serializable` classes with its `Json` format, as the `kompoz-json` library (feature `json`)
has them: a type of the app's own written as JSON and read back, `Json.encode_to_string(&value)` and
`Json.decode_from_string::<T>(text)`, configured as `Json { … }` is. Its text is, for the shapes an app moving from
serde uses, byte for byte what serde_json writes, so the app talks to its builds that still used serde. The guide's
"JSON" part shows the elements this is built on. Türkçesi: [json-serialization.md](../tr/json-serialization.md).

```rust
use kompoz::prelude::*;

#[derive(Serializable, Debug, Clone, PartialEq)]
struct FileMeta {
    path: String,
    size: u64,
}

#[derive(Serializable, Debug, Clone, PartialEq)]
#[serial_names("snake_case")]
enum Message {
    Hello { name: String },
    FileOffer { transfer_id: String, files: Vec<FileMeta> },
    Clipboard {
        text: String,
        #[default_value]
        #[encode_default(never)]
        sensitive: bool,
    },
    Ack,
    #[default_deserializer]
    Unknown,
}

let json = Json::new(|j| {
    j.encode_defaults = true;
    j.ignore_unknown_keys = true;
});
let text = json.encode_to_string(&Message::Ack); // {"type":"ack"}
let back: Message = json.decode_from_string(&text);
let unknown: Message = json.decode_from_string(r#"{"type":"sms.send","to":"x"}"#); // Message::Unknown
```

## The API

- `Json.encode_to_string(&value)`, `encode_to_json_element(&value)` (kotlinx's `encodeToString(value)`,
  `encodeToJsonElement`): a panic is kotlinx's `SerializationException`; `try_encode_to_string` and
  `try_encode_to_json_element` give a `JsonEncodingException`.
- `Json.decode_from_string::<T>(text)`, `decode_from_json_element::<T>(&element)` (`decodeFromString<T>`,
  `decodeFromJsonElement<T>`); `try_…` give a `JsonDecodingException`.
- An element's own serializer, kotlinx's `encodeToString(JsonElement.serializer(), e)`, is
  `encode_to_string_with(JsonElement::serializer(), &e)` (and `decode_from_string_with`, `try_…_with`); an element is
  `Serializable` too, so `encode_to_string(&e)` writes it the same.
- `Json::Default` (the value `Json`), `Json::new(|j| …)` (`Json { … }`), `Json::with_base(&from, |j| …)`
  (`Json(from) { … }`), `json.configuration()` (`JsonConfiguration`).
- `Serializable` (the trait the derive implements; kotlinx's generated serializer), `JsonEncoder` and `JsonDecoder`
  (what a serializer is given: the format, `encode`, `decode`, `decode_member`, `decode_item`, `error`, `path`),
  `SerializationException`. A type written another way implements `Serializable` by hand (kotlinx's own
  `KSerializer`): `serialize` gives its element, `deserialize` reads it from one.

## What a type is written as

| Rust | kotlinx | JSON |
|---|---|---|
| struct with named fields | class | an object of its properties in declaration order |
| newtype struct `Id(String)` | value class | its field's value |
| unit struct | object | `{}` |
| enum of unit variants | enum class | the entry's serial name, a string |
| any other enum, or `#[sealed]` | sealed class | an object: the class discriminator (`"type"`) holding the variant's serial name, then its properties; a variant `V(Inner)` has `Inner`'s properties |
| `i8`…`i64`, `u8`…`u64`, `isize`, `usize` | `Byte`…`Long`, `UByte`…`ULong` | an integer |
| `f64`, `f32` | `Double`, `Float` | the shortest digits that read back the same, as serde_json lays them out (see below) |
| `bool`, `char`, `String` | `Boolean`, `Char`, `String` | `true`/`false`, a one-character string, a string |
| `Option<T>` | `T?` | `null` or the value |
| `Vec`, `VecDeque`, `[T; N]`, `HashSet`, `BTreeSet` | `List`, `Set` | an array |
| `HashMap<K, V>`, `BTreeMap<K, V>` | `Map<K, V>` | an object; a key is a primitive's text (`2` → `"2"`), an enum entry's name |
| `Box`, `Rc`, `Arc` | — | the value |
| `JsonElement`, `JsonObject`, `JsonArray`, `JsonPrimitive` | the same | as it is |
| `PathBuf`, `IpAddr`, `SocketAddr`, … | — | its text (`"10.0.0.2:47321"`), as serde writes them |

A variant's default serial name is its Rust name (kotlinx's is the class's full name); a field's its Rust name.

## The attributes

kotlinx's annotations:

| Attribute | kotlinx | On | What it does |
|---|---|---|---|
| `#[serial_name("…")]` | `@SerialName` | field, variant, type | its serial name: a field's key, a variant's discriminator value or entry name, the type's name in errors |
| `#[json_names("a", "b")]` | `@JsonNames` | field, entry | other names it is read by (where the format's `useAlternativeNames` is on) |
| `#[transient]` | `@Transient` | field | neither written nor read: its default value |
| `#[default_value]`, `#[default_value(expr)]` | `val x: T = expr` | field | its default value (bare: `Default::default()`): what a missing property reads as; a value equal to it isn't written unless the format's `encodeDefaults` is on |
| `#[default_value]` | — | struct | each field's default is `Self::default()`'s |
| `#[encode_default]`, `#[encode_default(always)]`, `#[encode_default(never)]` | `@EncodeDefault(Mode)` | field with a default | written whatever `encodeDefaults` says / never where it is the default |
| `#[json_class_discriminator("…")]` | `@JsonClassDiscriminator` | sealed enum | its discriminator's key |
| `#[json_ignore_unknown_keys]` | `@JsonIgnoreUnknownKeys` | type | its unknown keys skipped |

KompozR's own, where kotlinx has a module's setting or a strategy instead:

| Attribute | Instead of | What it does |
|---|---|---|
| `#[serial_names("snake_case")]` on a type | `@SerialName` on each, `JsonNamingStrategy` | the variants' (an enum's) or fields' (a struct's) serial names made from their Rust names: `lowercase`, `UPPERCASE`, `PascalCase`, `camelCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, `kebab-case`, `SCREAMING-KEBAB-CASE` (serde's rules); `#[serial_name]` overrides it |
| `#[default_deserializer]` on a variant | a module's `polymorphicDefaultDeserializer` | what an unknown subclass, a missing discriminator or an unknown entry reads as; its unknown keys are skipped |
| `#[sealed]` on an enum of unit variants | — | a sealed class of objects (`{"type":"ack"}`), not an enum class |
| `#[kotlin_floats]` on a type | — | its value's floats written as Kotlin writes them (`1.0E16`, `1.0E-5`), as kotlinx on the JVM does: what the Kotlin syntax's classes have |

A field with a default value is `PartialEq` (it is compared with its default, as kotlinx's generated code does); a
generic parameter is bound by `Serializable`.

## The configuration

`Json::new(|j| …)` sets kotlinx's `JsonBuilder` properties: `pretty_print`, `pretty_print_indent` (four spaces),
`allow_special_floating_point_values`, `encode_defaults` (false), `explicit_nulls` (true: a null is written; false:
left out, and a missing nullable property reads as null), `ignore_unknown_keys` (false), `class_discriminator`
(`"type"`), `coerce_input_values` (a property with a default reads as it where the input has a null for a type that
isn't nullable, or an entry its enum doesn't have), `use_alternative_names` (true), `decode_enums_case_insensitive`.

## From serde

What each of serde's attributes is here, for the same text:

| serde | KompozR |
|---|---|
| `#[derive(Serialize, Deserialize)]` | `#[derive(Serializable)]` (both ways) |
| `#[serde(rename = "x")]` | `#[serial_name("x")]` |
| `#[serde(rename_all = "snake_case")]` | `#[serial_names("snake_case")]` |
| `#[serde(alias = "x")]` | `#[json_names("x")]` |
| `#[serde(tag = "type")]` on an enum with data | nothing: a sealed enum's discriminator is the format's `"type"` |
| `#[serde(tag = "event")]` | `#[json_class_discriminator("event")]` |
| `#[serde(tag = "type")]` on an enum of unit variants | `#[sealed]` |
| a unit-variant enum without a tag | the same: an enum class, its entry's name |
| `#[serde(other)]` | `#[default_deserializer]` |
| `#[serde(default)]` on a field | `#[default_value]`, and a format with `encode_defaults = true` (serde writes it always) |
| `#[serde(default = "one")]` | `#[default_value(one())]` |
| `#[serde(default)]` on a struct | `#[default_value]` on the struct |
| `#[serde(default, skip_serializing_if = "String::is_empty")]`, `"std::ops::Not::not"`, `"Option::is_none"`, `"Vec::is_empty"` | `#[default_value]` and `#[encode_default(never)]`: not written where it is its default (the empty string, `false`, `None`, the empty list) |
| `#[serde(skip)]` | `#[transient]` |
| `#[serde(deny_unknown_fields)]` | a format without `ignore_unknown_keys` (kotlinx's default) |
| serde ignoring unknown keys | `ignore_unknown_keys = true` |
| `Option<T>` missing reads as `None` | `#[default_value]` on the field (kotlinx's `= null`); or a format with `explicit_nulls = false`, which also leaves `null`s out when writing |
| `serde_json::Value` | `JsonElement` |
| `serde_json::to_string` / `to_vec` | `json.encode_to_string(&v)` (`.into_bytes()`) |
| `serde_json::to_string_pretty` | a format with `pretty_print = true` and `pretty_print_indent = "  "` |
| `serde_json::from_str` / `from_slice` | `json.try_decode_from_string::<T>(text)` (`std::str::from_utf8` first) |

An app's format for serde's text is then `Json::new(|j| { j.encode_defaults = true; j.ignore_unknown_keys = true; })`.

## The text, beside serde_json's

The suite `crates/libs/kompoz-json/tests/wire_compat.rs` writes each shape with both and compares the bytes, and reads
each one's text with the other. Where they differ:

- **Floats**: written with the shortest digits that read back the same, laid out as serde_json lays them out: plain
  while the first digit's exponent is within −5…15 (−6…12 for `f32`) — `1.0`, `0.1`, `123456.0`, `0.00001` —, else
  `1e+16`, `1.5e-7`; a tie between two as near broken to the even one. That is serde_json's formatter since 1.0.15x
  (zmij); before it (ryu) a positive exponent had no `+` (`1e16`): the same number, read the same by both. An
  element made from a `Double` (`JsonPrimitive(1e16)`) is written as Kotlin writes it, `1.0E16`.
- **`NaN` and the infinities**: serde_json writes `null`; kotlinx refuses them (`SerializationException`) unless
  `allow_special_floating_point_values` (then `NaN`, `Infinity`).
- **A `HashMap`**: its entries in its own order, in both (a different order each run): use a `BTreeMap` for a text
  that is the same every time.
- **Strings**: escaped the same (`\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, the other control characters `\u00xx`,
  everything else as it is).
- **Reading**: always strict RFC 8259 (serde_json is too). A number for an integer type may have an exponent that
  keeps it an integer (`1e2`, kotlinx's reading), which serde_json refuses; a string isn't read as a number, nor a
  number as a string.

## Errors

A text that isn't what its type reads is a `JsonDecodingException` at the value's place: its byte offset, line and
column, its path (`$.files[2].size`), the reason (kotlinx's words: "Field 'nonce' is required for type with serial name
'PairNonce', but it was missing", "Encountered an unknown key 'x'", "Serializer for subclass 'square' is not found in
the polymorphic scope of 'Shape'", "Color does not contain element with name 'pink'"). A missing property is placed at
its object, an unknown key at its value. One read from an element has no place in a text (its line is 0).

## Not here

- `SerializersModule`: contextual serializers, open polymorphism (`polymorphic(Base::class) { subclass(…) }`): a
  sealed enum is the polymorphism; a variant is `#[default_deserializer]` instead of a default deserializer.
- `useArrayPolymorphism`, `classDiscriminatorMode`, `isLenient`, `allowComments`, `allowTrailingComma`,
  `allowStructuredMapKeys`, `namingStrategy` (the type's `#[serial_names]` instead), `JsonTransformingSerializer`,
  `JsonContentPolymorphicSerializer`, the streams' `encodeToStream` / `decodeFromStream`.
- Other formats (CBOR, ProtoBuf, Properties): a `Serializable` type is JSON's.
- Tuples and tuple structs of more than one field.
- Of the Kotlin syntax's `@Serializable` classes (written as kotlinx writes them: the guide's part 14), the ones the
  [known limits](../../limits.md#json) name.
