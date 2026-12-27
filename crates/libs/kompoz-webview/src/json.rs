//! kotlinx.serialization's `Json` for `@Serializable` classes (KompozR's [`Saveable`] types, Kotlin's `@Serializable`
//! data classes as the Kotlin syntax makes them): [`process_params`] and [`data_to_json_string`]
//! (compose-webview-multiplatform's), through a value's [`SavedValue`] and its [`SerialDescriptor`]. The JSON itself —
//! the JS bridge's messages, the console's, a string quoted for a script — is kompoz-json's ([`JsonElement`]).

use crate::types::JsMessage;
use kompoz_json::{Json, JsonElement, JsonPrimitive, quote};
use kompoz_runtime::{Saveable, SavedValue, SerialDescriptor, SerialKind};
use std::fmt;

/// What isn't the JSON a type is (kotlinx.serialization's `SerializationException`): what isn't JSON at all says
/// where, as kompoz-json's error does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonError(pub String);

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "kompoz: JSON: {}", self.0)
    }
}

impl std::error::Error for JsonError {}

fn fail<T>(what: impl Into<String>) -> Result<T, JsonError> {
    Err(JsonError(what.into()))
}

/// `text` read as JSON (what isn't, a [`JsonError`] saying where).
pub(crate) fn parse(text: &str) -> Result<JsonElement, JsonError> {
    Json.try_parse_to_json_element(text).map_err(|e| JsonError(e.message()))
}

/// A number as an integer (one written with a fraction or an exponent: its value, cut; a page's `scrollX` may have
/// one), none for anything else.
pub(crate) fn integer(e: &JsonElement) -> Option<i64> {
    let p = e.as_primitive().filter(|p| !p.is_string() && p.boolean_or_null().is_none())?;
    p.long_or_null().or_else(|| p.double_or_null().map(|d| d as i64))
}

/// A string's text, none for anything else.
pub(crate) fn string_of(e: &JsonElement) -> Option<String> {
    e.as_primitive().filter(|p| p.is_string()).map(JsonPrimitive::content)
}

/// `s` as a JSON string literal (a script's argument).
pub(crate) fn quoted(s: &str) -> String {
    quote(s)
}

/// What a primitive is, as the codec below tells them apart.
enum Primitive<'a> {
    Null,
    Bool(bool),
    Number(&'a str),
    String(&'a str),
}

fn primitive(p: &JsonPrimitive) -> Primitive<'_> {
    if p.is_null() {
        Primitive::Null
    } else if p.is_string() {
        Primitive::String(p.as_str())
    } else if let Some(b) = p.boolean_or_null() {
        Primitive::Bool(b)
    } else {
        Primitive::Number(p.as_str())
    }
}

// ---- kotlinx.serialization's Json over Saveable --------------------------------------------------------------------

/// A JSON value as the saved value `descriptor` describes (kotlinx's `Json.decodeFromString`): a class's object by
/// its fields' names (a key the class hasn't is an error, as Json's default `ignoreUnknownKeys = false`; one it
/// lacks keeps its default where the class has one), an enum's entry by name, lists and maps, numbers as integers
/// where the type is one.
fn decode(v: &JsonElement, d: &SerialDescriptor) -> Result<SavedValue, JsonError> {
    if d.nullable {
        // (an `Option`'s saved value: none, or its one value)
        if v.is_null() {
            return Ok(SavedValue::list([]));
        }
        let inner = SerialDescriptor { nullable: false, ..d.clone() };
        return Ok(SavedValue::list([decode(v, &inner)?]));
    }
    if v.is_null() {
        return Ok(SavedValue::Null);
    }
    let p = v.as_primitive().map(primitive);
    let integer = |p: Option<Primitive<'_>>| match p {
        Some(Primitive::Number(n)) => {
            n.parse::<i64>().map(SavedValue::Int).map_err(|_| JsonError(format!("not a number of its type: {n}")))
        }
        _ => fail("a number expected"),
    };
    match d.kind {
        SerialKind::Boolean => match p {
            Some(Primitive::Bool(b)) => Ok(SavedValue::Bool(b)),
            _ => fail("a boolean expected"),
        },
        SerialKind::Byte | SerialKind::Short | SerialKind::Int | SerialKind::Long => integer(p),
        SerialKind::Float | SerialKind::Double => match p {
            Some(Primitive::Number(n)) => Ok(SavedValue::Double(n.parse().unwrap_or(0.0))),
            _ => fail("a number expected"),
        },
        SerialKind::Char | SerialKind::String => match p {
            Some(Primitive::String(s)) => Ok(SavedValue::String(s.to_string())),
            _ => fail("a string expected"),
        },
        SerialKind::Enum => match p {
            Some(Primitive::String(s)) => d
                .element_index(s)
                .map(|i| SavedValue::Int(i as i64))
                .ok_or_else(|| JsonError(format!("no entry '{s}' in {}", d.serial_name))),
            _ => fail("an enum's entry expected"),
        },
        SerialKind::Class | SerialKind::Object => {
            let Some(members) = v.as_object() else { return fail("an object expected") };
            let mut out = std::collections::BTreeMap::new();
            for (key, item) in members.iter() {
                let Some(i) = d.element_index(key) else {
                    return fail(format!("no field '{key}' in {}", d.serial_name));
                };
                out.insert(key.to_string(), decode(item, &d.element_descriptor(i))?);
            }
            Ok(SavedValue::Map(std::sync::Arc::new(out)))
        }
        SerialKind::List => match v.as_array() {
            Some(items) => {
                let item = d.element_descriptor(0);
                Ok(SavedValue::list(items.iter().map(|i| decode(i, &item)).collect::<Result<Vec<_>, _>>()?))
            }
            None => fail("an array expected"),
        },
        SerialKind::Map => match v.as_object() {
            // (a map with string keys is an object; any other, kotlinx's way, an array of keys and values in turn)
            Some(members) => {
                let value = d.element_descriptor(1);
                let mut out = Vec::new();
                for (k, item) in members.iter() {
                    out.push(SavedValue::list([SavedValue::String(k.to_string()), decode(item, &value)?]));
                }
                Ok(SavedValue::list(out))
            }
            None => fail("an object expected"),
        },
        SerialKind::Contextual => Ok(untyped(v)),
    }
}

/// A JSON value as a saved value of no described type: numbers as integers when they are.
fn untyped(v: &JsonElement) -> SavedValue {
    match v {
        JsonElement::Primitive(p) => match primitive(p) {
            Primitive::Null => SavedValue::Null,
            Primitive::Bool(b) => SavedValue::Bool(b),
            Primitive::Number(n) => {
                n.parse::<i64>().map(SavedValue::Int).unwrap_or_else(|_| SavedValue::Double(n.parse().unwrap_or(0.0)))
            }
            Primitive::String(s) => SavedValue::String(s.to_string()),
        },
        JsonElement::Array(items) => SavedValue::list(items.iter().map(untyped)),
        JsonElement::Object(members) => SavedValue::map(members.iter().map(|(k, v)| (k.to_string(), untyped(v)))),
    }
}

/// A number as Kotlin writes a `Double` (`1.0`, not `1`).
fn double_text(d: f64) -> String {
    if !d.is_finite() {
        // (as kotlinx's Json with allowSpecialFloatingPointValues; plain Json would throw)
        return if d.is_nan() {
            "NaN".into()
        } else if d > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    let text = format!("{d}");
    if text.contains(['.', 'e', 'E']) { text } else { format!("{text}.0") }
}

/// A saved value as JSON, as `descriptor` describes it (kotlinx's `Json.encodeToString`): a class's fields in its
/// order, an enum's entry by name, floating-point numbers as Kotlin writes them.
fn encode(out: &mut String, v: &SavedValue, d: &SerialDescriptor) {
    if d.nullable {
        // (an `Option`'s saved value: none, or its one value)
        match v.as_list() {
            Some([]) => out.push_str("null"),
            Some([value]) => encode(out, value, &SerialDescriptor { nullable: false, ..d.clone() }),
            _ => out.push_str(&untyped_text(v)),
        }
        return;
    }
    match (d.kind, v) {
        (_, SavedValue::Null) => out.push_str("null"),
        (SerialKind::Float | SerialKind::Double, SavedValue::Double(x)) => out.push_str(&double_text(*x)),
        (SerialKind::Float | SerialKind::Double, SavedValue::Int(x)) => out.push_str(&double_text(*x as f64)),
        (SerialKind::Enum, SavedValue::Int(i)) if (*i as usize) < d.elements.len() => {
            out.push_str(&quote(d.element_name(*i as usize)));
        }
        (SerialKind::Class | SerialKind::Object, SavedValue::Map(fields)) => {
            out.push('{');
            let mut first = true;
            for i in 0..d.elements.len() {
                let name = d.element_name(i);
                let Some(value) = fields.get(name) else { continue };
                if !std::mem::take(&mut first) {
                    out.push(',');
                }
                out.push_str(&quote(name));
                out.push(':');
                encode(out, value, &d.element_descriptor(i));
            }
            out.push('}');
        }
        (SerialKind::List, SavedValue::List(items)) => {
            let item = d.element_descriptor(0);
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode(out, v, &item);
            }
            out.push(']');
        }
        (SerialKind::Map, SavedValue::List(entries)) => {
            let value = d.element_descriptor(1);
            out.push('{');
            for (i, entry) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let pair = entry.as_list().unwrap_or(&[]);
                let key = match pair.first() {
                    Some(SavedValue::String(s)) => s.clone(),
                    Some(other) => untyped_text(other),
                    None => String::new(),
                };
                out.push_str(&quote(&key));
                out.push(':');
                encode(out, pair.get(1).unwrap_or(&SavedValue::Null), &value);
            }
            out.push('}');
        }
        (_, v) => out.push_str(&untyped_text(v)),
    }
}

/// A saved value as JSON with nothing to say what it is.
fn untyped_text(v: &SavedValue) -> String {
    let mut out = String::new();
    match v {
        SavedValue::Null => out.push_str("null"),
        SavedValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        SavedValue::Int(i) => out.push_str(&i.to_string()),
        SavedValue::Double(d) => out.push_str(&double_text(*d)),
        SavedValue::String(s) => out.push_str(&quote(s)),
        SavedValue::List(items) => {
            out.push('[');
            out.push_str(&items.iter().map(untyped_text).collect::<Vec<_>>().join(","));
            out.push(']');
        }
        SavedValue::Map(fields) => {
            out.push('{');
            let members: Vec<String> =
                fields.iter().map(|(k, v)| format!("{}:{}", quote(k), untyped_text(v))).collect();
            out.push_str(&members.join(","));
            out.push('}');
        }
    }
    out
}

/// A JSON text as a `T` (kotlinx's `Json.decodeFromString<T>`).
pub fn decode_from_string<T: Saveable>(json: &str) -> Result<T, JsonError> {
    let d = T::descriptor();
    let saved = decode(&parse(json)?, &d)?;
    T::restore(&saved).ok_or_else(|| JsonError(format!("not a {}: {json}", d.serial_name)))
}

/// A `T` as a JSON text (kotlinx's `Json.encodeToString(value)`).
pub fn encode_to_string<T: Saveable>(value: &T) -> String {
    let mut out = String::new();
    encode(&mut out, &value.save(), &T::descriptor());
    out
}

/// A message's params as a `T` (compose-webview-multiplatform's `processParams<T>(message)`, kotlinx's Json): `T` a
/// `@Serializable` class (`#[derive(Saveable)]`: its fields strings, numbers, booleans, lists, maps, nullable,
/// other such classes). Panics, as kotlinx's `SerializationException` is thrown, if the params aren't one: see
/// [`try_process_params`].
///
/// Kotlin: `processParams<T>(message: JsMessage): T`
pub fn process_params<T: Saveable>(message: &JsMessage) -> T {
    try_process_params(message).unwrap_or_else(|e| panic!("{e}"))
}

/// The same, what isn't one an error.
pub fn try_process_params<T: Saveable>(message: &JsMessage) -> Result<T, JsonError> {
    decode_from_string(&message.params)
}

/// `value` as JSON (compose-webview-multiplatform's `dataToJsonString(value)`, kotlinx's Json).
///
/// Kotlin: `dataToJsonString(res: T): String`
pub fn data_to_json_string<T: Saveable>(value: &T) -> String {
    encode_to_string(value)
}
