//! JSON as the JS bridge and the console speak it: a value parsed and written ([`JsonValue`]), a string literal
//! quoted, and kotlinx.serialization's `Json` for `@Serializable` classes (KompozR's [`Saveable`] types, Kotlin's
//! `@Serializable` data classes as the Kotlin syntax makes them): [`process_params`] and [`data_to_json_string`]
//! (compose-webview-multiplatform's), through a value's [`SavedValue`] and its [`SerialDescriptor`].

use crate::types::JsMessage;
use kompoz_runtime::{Saveable, SavedValue, SerialDescriptor, SerialKind};
use std::fmt;

/// A JSON value: its numbers as they are written (an integer stays one).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum JsonValue {
    #[default]
    Null,
    Bool(bool),
    /// The number's text (`12`, `1.5`, `-3e2`).
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    /// Its members in order (a key may come twice: the last wins where it is read as a map).
    Object(Vec<(String, JsonValue)>),
}

/// What isn't JSON, or isn't the JSON a type is (kotlinx.serialization's `SerializationException`).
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

struct Parser<'a> {
    s: &'a [u8],
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.at < self.s.len() && matches!(self.s[self.at], b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
    }
    fn take(&mut self, c: u8) -> bool {
        self.space();
        if self.s.get(self.at) == Some(&c) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, c: u8) -> Result<(), JsonError> {
        if self.take(c) { Ok(()) } else { fail(format!("'{}' expected at {}", c as char, self.at)) }
    }
    fn word(&mut self, w: &str) -> Result<(), JsonError> {
        if self.s[self.at..].starts_with(w.as_bytes()) {
            self.at += w.len();
            Ok(())
        } else {
            fail(format!("unexpected text at {}", self.at))
        }
    }
    fn hex4(&mut self) -> Result<u32, JsonError> {
        let digits = self.text.get(self.at..self.at + 4).ok_or_else(|| JsonError("a short \\u escape".into()))?;
        let c = u32::from_str_radix(digits, 16).map_err(|_| JsonError("a bad \\u escape".into()))?;
        self.at += 4;
        Ok(c)
    }
    fn string(&mut self) -> Result<String, JsonError> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            // (the text up to the next quote or escape as it is: it is UTF-8 already)
            let from = self.at;
            while self.at < self.s.len() && self.s[self.at] != b'"' && self.s[self.at] != b'\\' {
                self.at += 1;
            }
            out.push_str(&self.text[from..self.at]);
            match self.s.get(self.at) {
                None => return fail("an unended string"),
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                _ => {}
            }
            self.at += 1;
            let Some(&e) = self.s.get(self.at) else { return fail("an unended string") };
            self.at += 1;
            match e {
                b'n' => out.push('\n'),
                b't' => out.push('\t'),
                b'r' => out.push('\r'),
                b'b' => out.push('\u{8}'),
                b'f' => out.push('\u{c}'),
                b'u' => {
                    let mut c = self.hex4()?;
                    if (0xD800..0xDC00).contains(&c) && self.s[self.at..].starts_with(b"\\u") {
                        // (a surrogate pair)
                        self.at += 2;
                        let low = self.hex4()?;
                        c = 0x10000 + ((c - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                    }
                    out.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
                }
                _ => {
                    // (`\"`, `\\`, `\/`, and any other character as it is; at a char boundary: escapes are ASCII)
                    let rest = &self.text[self.at - 1..];
                    let c = rest.chars().next().unwrap_or('\u{FFFD}');
                    out.push(c);
                    self.at += c.len_utf8() - 1;
                }
            }
        }
    }
    fn value(&mut self) -> Result<JsonValue, JsonError> {
        self.space();
        let Some(&c) = self.s.get(self.at) else { return fail("a value expected") };
        match c {
            b'{' => {
                self.at += 1;
                let mut members = Vec::new();
                if self.take(b'}') {
                    return Ok(JsonValue::Object(members));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.expect(b':')?;
                    members.push((key, self.value()?));
                    if !self.take(b',') {
                        break;
                    }
                }
                self.expect(b'}')?;
                Ok(JsonValue::Object(members))
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                if self.take(b']') {
                    return Ok(JsonValue::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    if !self.take(b',') {
                        break;
                    }
                }
                self.expect(b']')?;
                Ok(JsonValue::Array(items))
            }
            b'"' => Ok(JsonValue::String(self.string()?)),
            b't' => self.word("true").map(|_| JsonValue::Bool(true)),
            b'f' => self.word("false").map(|_| JsonValue::Bool(false)),
            b'n' => self.word("null").map(|_| JsonValue::Null),
            _ => {
                let from = self.at;
                while self.at < self.s.len()
                    && (self.s[self.at].is_ascii_digit() || b"+-.eE".contains(&self.s[self.at]))
                {
                    self.at += 1;
                }
                if self.at == from {
                    return fail(format!("unexpected text at {}", self.at));
                }
                let text = self.text[from..self.at].trim_start_matches('+');
                if text.parse::<f64>().is_err() {
                    return fail(format!("not a number: {text}"));
                }
                Ok(JsonValue::Number(text.to_string()))
            }
        }
    }
}

impl JsonValue {
    /// Parses `json` (the whole of it).
    pub fn parse(json: &str) -> Result<JsonValue, JsonError> {
        let mut p = Parser { s: json.as_bytes(), text: json, at: 0 };
        let v = p.value()?;
        p.space();
        if p.at != json.len() {
            return fail(format!("text after the value at {}", p.at));
        }
        Ok(v)
    }

    /// A member of an object (the last of that key), or none.
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(members) => members.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// A string's text.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(s) => Some(s),
            _ => None,
        }
    }

    /// A number as an integer (one written with a fraction or an exponent: its value, cut).
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Number(n) => n.parse::<i64>().ok().or_else(|| n.parse::<f64>().ok().map(|f| f as i64)),
            _ => None,
        }
    }

    /// The value written out (compactly).
    pub fn write(&self, out: &mut String) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            JsonValue::Number(n) => out.push_str(n),
            JsonValue::String(s) => quote(out, s),
            JsonValue::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            JsonValue::Object(members) => {
                out.push('{');
                for (i, (k, v)) in members.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    quote(out, k);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

impl fmt::Display for JsonValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        self.write(&mut out);
        f.write_str(&out)
    }
}

/// `s` as a JSON string literal, appended to `out`.
pub fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `s` as a JSON string literal.
pub fn quoted(s: &str) -> String {
    let mut out = String::new();
    quote(&mut out, s);
    out
}

// ---- kotlinx.serialization's Json over Saveable --------------------------------------------------------------------

/// A JSON value as the saved value `descriptor` describes (kotlinx's `Json.decodeFromString`): a class's object by
/// its fields' names (a key the class hasn't is an error, as Json's default `ignoreUnknownKeys = false`; one it
/// lacks keeps its default where the class has one), an enum's entry by name, lists and maps, numbers as integers
/// where the type is one.
fn decode(v: &JsonValue, d: &SerialDescriptor) -> Result<SavedValue, JsonError> {
    if d.nullable {
        // (an `Option`'s saved value: none, or its one value)
        if *v == JsonValue::Null {
            return Ok(SavedValue::list([]));
        }
        let inner = SerialDescriptor { nullable: false, ..d.clone() };
        return Ok(SavedValue::list([decode(v, &inner)?]));
    }
    if *v == JsonValue::Null {
        return Ok(SavedValue::Null);
    }
    let integer = |v: &JsonValue| match v {
        JsonValue::Number(n) => {
            n.parse::<i64>().map(SavedValue::Int).map_err(|_| JsonError(format!("not a number of its type: {n}")))
        }
        _ => fail("a number expected"),
    };
    match d.kind {
        SerialKind::Boolean => match v {
            JsonValue::Bool(b) => Ok(SavedValue::Bool(*b)),
            _ => fail("a boolean expected"),
        },
        SerialKind::Byte | SerialKind::Short | SerialKind::Int | SerialKind::Long => integer(v),
        SerialKind::Float | SerialKind::Double => match v {
            JsonValue::Number(n) => Ok(SavedValue::Double(n.parse().unwrap_or(0.0))),
            _ => fail("a number expected"),
        },
        SerialKind::Char | SerialKind::String => match v {
            JsonValue::String(s) => Ok(SavedValue::String(s.clone())),
            _ => fail("a string expected"),
        },
        SerialKind::Enum => match v {
            JsonValue::String(s) => d
                .element_index(s)
                .map(|i| SavedValue::Int(i as i64))
                .ok_or_else(|| JsonError(format!("no entry '{s}' in {}", d.serial_name))),
            _ => fail("an enum's entry expected"),
        },
        SerialKind::Class | SerialKind::Object => {
            let JsonValue::Object(members) = v else { return fail("an object expected") };
            let mut out = std::collections::BTreeMap::new();
            for (key, item) in members {
                let Some(i) = d.element_index(key) else {
                    return fail(format!("no field '{key}' in {}", d.serial_name));
                };
                out.insert(key.clone(), decode(item, &d.element_descriptor(i))?);
            }
            Ok(SavedValue::Map(std::sync::Arc::new(out)))
        }
        SerialKind::List => match v {
            JsonValue::Array(items) => {
                let item = d.element_descriptor(0);
                Ok(SavedValue::list(items.iter().map(|i| decode(i, &item)).collect::<Result<Vec<_>, _>>()?))
            }
            _ => fail("an array expected"),
        },
        SerialKind::Map => match v {
            // (a map with string keys is an object; any other, kotlinx's way, an array of keys and values in turn)
            JsonValue::Object(members) => {
                let value = d.element_descriptor(1);
                let mut out = Vec::new();
                for (k, item) in members {
                    out.push(SavedValue::list([SavedValue::String(k.clone()), decode(item, &value)?]));
                }
                Ok(SavedValue::list(out))
            }
            _ => fail("an object expected"),
        },
        SerialKind::Contextual => Ok(untyped(v)),
    }
}

/// A JSON value as a saved value of no described type: numbers as integers when they are.
fn untyped(v: &JsonValue) -> SavedValue {
    match v {
        JsonValue::Null => SavedValue::Null,
        JsonValue::Bool(b) => SavedValue::Bool(*b),
        JsonValue::Number(n) => {
            n.parse::<i64>().map(SavedValue::Int).unwrap_or_else(|_| SavedValue::Double(n.parse().unwrap_or(0.0)))
        }
        JsonValue::String(s) => SavedValue::String(s.clone()),
        JsonValue::Array(items) => SavedValue::list(items.iter().map(untyped)),
        JsonValue::Object(members) => SavedValue::map(members.iter().map(|(k, v)| (k.clone(), untyped(v)))),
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
            quote(out, d.element_name(*i as usize));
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
                quote(out, name);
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
                quote(out, &key);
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
        SavedValue::String(s) => quote(&mut out, s),
        SavedValue::List(items) => {
            out.push('[');
            out.push_str(&items.iter().map(untyped_text).collect::<Vec<_>>().join(","));
            out.push(']');
        }
        SavedValue::Map(fields) => {
            out.push('{');
            let members: Vec<String> =
                fields.iter().map(|(k, v)| format!("{}:{}", quoted(k), untyped_text(v))).collect();
            out.push_str(&members.join(","));
            out.push('}');
        }
    }
    out
}

/// A JSON text as a `T` (kotlinx's `Json.decodeFromString<T>`).
pub fn decode_from_string<T: Saveable>(json: &str) -> Result<T, JsonError> {
    let d = T::descriptor();
    let saved = decode(&JsonValue::parse(json)?, &d)?;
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
