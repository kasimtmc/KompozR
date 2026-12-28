//! JSON text read into elements: RFC 8259's grammar, strictly — no comments, no trailing commas, no unquoted keys or
//! values, no leading zeros, no control characters in strings, no lone surrogates, nothing after the value but
//! whitespace —, each error with its place (the byte offset, the line and column, the path to the value) and the
//! text around it, as kotlinx's `JsonDecodingException` says it. Objects and arrays may nest [`MAX_DEPTH`] deep.

use crate::element::{JsonArray, JsonElement, JsonObject, JsonPrimitive, Members};
use std::fmt;

/// How deep objects and arrays may nest in a text that is read (a deeper one is an error, not a stack overflow).
pub const MAX_DEPTH: usize = 512;

/// What isn't JSON, and where (kotlinx's `JsonDecodingException`, a `SerializationException`): the byte offset
/// in the text, its line and column (1-based, the column in characters), the path to the value being read (`$`,
/// `$.files[2].name`), what was wrong, and the text around the place.
///
/// Its text is kotlinx's: "Unexpected JSON token at offset 9: Expected a value, but had '}' instead at path:
/// $.a (line 1, column 10)" and the JSON input on a line of its own. A `@Serializable` value read from a text that is
/// JSON but not what its type reads (a missing property, an unknown key, a value of another kind) is one too, at the
/// value's place; one read from an element (`decodeFromJsonElement`) has no place in a text: its line is 0, and its
/// message is the reason, the path and the element (kotlinx's tree decoder's).
///
/// Kotlin: `kotlinx.serialization.json.internal.JsonDecodingException`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonDecodingException {
    /// The byte offset of the place in the text.
    pub offset: usize,
    /// The place's line, from 1.
    pub line: usize,
    /// The place's column in its line, from 1, in characters.
    pub column: usize,
    /// The path to the value being read (kotlinx's JSON path: `$`, `$.a`, `$.a[2]`).
    pub path: String,
    /// What was wrong.
    pub reason: String,
    /// The text around the place (all of a short text; kotlinx's minified input).
    pub input: String,
}

impl JsonDecodingException {
    /// Its message (Kotlin's `message`): everything but the class.
    pub fn message(&self) -> String {
        if self.line == 0 {
            return format!("{} at path: {}\nJSON input: {}", self.reason, self.path, self.input);
        }
        format!(
            "Unexpected JSON token at offset {}: {} at path: {} (line {}, column {})\nJSON input: {}",
            self.offset, self.reason, self.path, self.line, self.column, self.input
        )
    }
}

impl fmt::Display for JsonDecodingException {
    /// As Kotlin's `toString()` of the exception says it (its class `SerializationException`, what a `catch` names).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SerializationException: {}", self.message())
    }
}

impl std::error::Error for JsonDecodingException {}

/// One step of the path to the value being read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Key(String),
    Index(usize),
}

struct Parser<'a> {
    text: &'a str,
    s: &'a [u8],
    at: usize,
    path: Vec<Step>,
}

/// A character as a message shows it (`'x'`, `'\n'`, `EOF`).
fn shown(c: Option<char>) -> String {
    match c {
        None => "EOF".into(),
        Some(c) if c.is_control() => format!("'{}'", c.escape_default()),
        Some(c) => format!("'{c}'"),
    }
}

impl Parser<'_> {
    fn error_at(&self, at: usize, reason: impl Into<String>) -> JsonDecodingException {
        let at = at.min(self.s.len());
        // (the offset at a character's start: the place a message points at)
        let at = (0..=at).rev().find(|&i| self.text.is_char_boundary(i)).unwrap_or(0);
        let before = &self.text[..at];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        let path = path_text(&self.path);
        JsonDecodingException { offset: at, line, column, path, reason: reason.into(), input: self.excerpt(at) }
    }

    fn error(&self, reason: impl Into<String>) -> JsonDecodingException {
        self.error_at(self.at, reason)
    }

    /// Where the value of the member `key` of the object at the place starts (its last one, as reading keeps a key
    /// read twice), none where the place isn't an object or has no such member. The place is left where it was.
    fn find_member(&mut self, key: &str) -> Option<usize> {
        let start = self.at;
        let found = self.scan_members(key);
        self.at = start;
        found
    }

    fn scan_members(&mut self, key: &str) -> Option<usize> {
        if self.s.get(self.at) != Some(&b'{') {
            return None;
        }
        self.at += 1;
        let mut found = None;
        loop {
            self.space();
            if self.s.get(self.at) != Some(&b'"') {
                return found;
            }
            let k = self.string().ok()?;
            self.space();
            if self.s.get(self.at) != Some(&b':') {
                return found;
            }
            self.at += 1;
            self.space();
            if k == key {
                found = Some(self.at);
            }
            self.value(0).ok()?;
            self.space();
            if self.s.get(self.at) != Some(&b',') {
                return found;
            }
            self.at += 1;
        }
    }

    /// Where the item `index` of the array at the place starts, none where the place isn't an array or is shorter.
    /// The place is left where it was.
    fn find_item(&mut self, index: usize) -> Option<usize> {
        let start = self.at;
        let found = self.scan_items(index);
        self.at = start;
        found
    }

    fn scan_items(&mut self, index: usize) -> Option<usize> {
        if self.s.get(self.at) != Some(&b'[') {
            return None;
        }
        self.at += 1;
        for i in 0.. {
            self.space();
            if i == index {
                return (self.s.get(self.at) != Some(&b']')).then_some(self.at);
            }
            self.value(0).ok()?;
            self.space();
            if self.s.get(self.at) != Some(&b',') {
                return None;
            }
            self.at += 1;
        }
        None
    }

    /// The text around `at`, as kotlinx minifies it: all of a short text, else 60 bytes either side with `.....`.
    fn excerpt(&self, at: usize) -> String {
        if self.text.len() < 200 {
            return self.text.to_string();
        }
        let boundary = |i: usize, back: bool| {
            let mut i = i.min(self.text.len());
            while !self.text.is_char_boundary(i) {
                if back { i -= 1 } else { i += 1 }
            }
            i
        };
        let from = boundary(at.saturating_sub(60), true);
        let to = boundary(at + 60, false);
        let prefix = if from > 0 { "....." } else { "" };
        let suffix = if to < self.text.len() { "....." } else { "" };
        format!("{prefix}{}{suffix}", &self.text[from..to])
    }

    fn peek_char(&self) -> Option<char> {
        self.text.get(self.at..).and_then(|r| r.chars().next())
    }

    fn space(&mut self) {
        while self.s.get(self.at).is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn expected(&self, what: &str) -> JsonDecodingException {
        self.error(format!("Expected {what}, but had {} instead", shown(self.peek_char())))
    }

    fn value(&mut self, depth: usize) -> Result<JsonElement, JsonDecodingException> {
        self.space();
        match self.s.get(self.at) {
            Some(b'{') => self.object(depth + 1),
            Some(b'[') => self.array(depth + 1),
            Some(b'"') => Ok(JsonElement::Primitive(JsonPrimitive::string(self.string()?))),
            Some(b't') => self.literal("true"),
            Some(b'f') => self.literal("false"),
            Some(b'n') => {
                self.word("null")?;
                Ok(crate::JsonNull)
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.expected("a value")),
        }
    }

    fn deeper(&self, depth: usize) -> Result<(), JsonDecodingException> {
        if depth > crate::MAX_DEPTH {
            Err(self.error(format!("Objects and arrays nest deeper than {} levels", crate::MAX_DEPTH)))
        } else {
            Ok(())
        }
    }

    fn object(&mut self, depth: usize) -> Result<JsonElement, JsonDecodingException> {
        self.deeper(depth)?;
        self.at += 1;
        let mut members = Members::default();
        self.space();
        if self.s.get(self.at) == Some(&b'}') {
            self.at += 1;
            return Ok(JsonElement::Object(JsonObject::from_members(members)));
        }
        loop {
            self.space();
            if self.s.get(self.at) != Some(&b'"') {
                return Err(if self.s.get(self.at) == Some(&b'}') {
                    self.error("Trailing comma before the end of JSON object")
                } else {
                    self.expected("quotation mark '\"'")
                });
            }
            let key = self.string()?;
            self.space();
            if self.s.get(self.at) != Some(&b':') {
                return Err(self.expected("colon ':'"));
            }
            self.at += 1;
            self.path.push(Step::Key(key));
            let value = self.value(depth)?;
            let Some(Step::Key(key)) = self.path.pop() else { unreachable!("the key pushed above") };
            members.put(&key, value);
            self.space();
            match self.s.get(self.at) {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(JsonElement::Object(JsonObject::from_members(members)));
                }
                _ => return Err(self.expected("',' or '}'")),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<JsonElement, JsonDecodingException> {
        self.deeper(depth)?;
        self.at += 1;
        let mut items = Vec::new();
        self.space();
        if self.s.get(self.at) == Some(&b']') {
            self.at += 1;
            return Ok(JsonElement::Array(JsonArray::from_vec(items)));
        }
        loop {
            self.space();
            if self.s.get(self.at) == Some(&b']') {
                return Err(self.error("Trailing comma before the end of JSON array"));
            }
            self.path.push(Step::Index(items.len()));
            items.push(self.value(depth)?);
            self.path.pop();
            self.space();
            match self.s.get(self.at) {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(JsonElement::Array(JsonArray::from_vec(items)));
                }
                _ => return Err(self.expected("',' or ']'")),
            }
        }
    }

    fn word(&mut self, word: &str) -> Result<(), JsonDecodingException> {
        let end = self.at + word.len();
        let follows = self.s.get(end).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
        if self.s.get(self.at..end) == Some(word.as_bytes()) && !follows {
            self.at = end;
            Ok(())
        } else {
            Err(self.error(format!("Unexpected literal: expected '{word}' (a string must be quoted)")))
        }
    }

    fn literal(&mut self, word: &'static str) -> Result<JsonElement, JsonDecodingException> {
        self.word(word)?;
        Ok(JsonElement::Primitive(JsonPrimitive::literal(word)))
    }

    /// A number as RFC 8259 writes one: `-`, `0` or digits not starting with `0`, a fraction, an exponent.
    fn number(&mut self) -> Result<JsonElement, JsonDecodingException> {
        let start = self.at;
        let digits = |p: &mut Self| {
            let from = p.at;
            while p.s.get(p.at).is_some_and(u8::is_ascii_digit) {
                p.at += 1;
            }
            p.at - from
        };
        if self.s.get(self.at) == Some(&b'-') {
            self.at += 1;
        }
        let int_start = self.at;
        match digits(self) {
            0 => return Err(self.expected("a digit")),
            n if n > 1 && self.s[int_start] == b'0' => {
                return Err(self.error_at(int_start, "Leading zeros aren't allowed in a number"));
            }
            _ => {}
        }
        if self.s.get(self.at) == Some(&b'.') {
            self.at += 1;
            if digits(self) == 0 {
                return Err(self.expected("a digit after the decimal point"));
            }
        }
        if matches!(self.s.get(self.at), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.s.get(self.at), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if digits(self) == 0 {
                return Err(self.expected("a digit in the exponent"));
            }
        }
        if self.s.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'+' | b'-')) {
            return Err(self.error(format!("Unexpected symbol {} in numeric literal", shown(self.peek_char()))));
        }
        Ok(JsonElement::Primitive(JsonPrimitive::literal(&self.text[start..self.at])))
    }

    fn hex4(&mut self) -> Result<u32, JsonDecodingException> {
        let digits = self.s.get(self.at..self.at + 4).filter(|d| d.iter().all(u8::is_ascii_hexdigit));
        let Some(digits) = digits else {
            return Err(self.error("Invalid \\u escape: four hexadecimal digits expected"));
        };
        let value = digits.iter().fold(0, |v, d| v * 16 + (*d as char).to_digit(16).unwrap_or(0));
        self.at += 4;
        Ok(value)
    }

    fn string(&mut self) -> Result<String, JsonDecodingException> {
        let open = self.at;
        self.at += 1;
        let mut out = String::new();
        loop {
            let from = self.at;
            while self.s.get(self.at).is_some_and(|&c| c != b'"' && c != b'\\' && c >= 0x20) {
                self.at += 1;
            }
            // (whole characters: the stops are ASCII)
            out.push_str(&self.text[from..self.at]);
            match self.s.get(self.at) {
                None => return Err(self.error_at(open, "Unterminated string: EOF before its closing quotation mark")),
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {}
                Some(_) => {
                    return Err(
                        self.error(format!("Unescaped control character {} in a string", shown(self.peek_char())))
                    );
                }
            }
            let escape = self.at;
            self.at += 1;
            let c = match self.s.get(self.at) {
                Some(b'"') => '"',
                Some(b'\\') => '\\',
                Some(b'/') => '/',
                Some(b'b') => '\u{8}',
                Some(b'f') => '\u{c}',
                Some(b'n') => '\n',
                Some(b'r') => '\r',
                Some(b't') => '\t',
                Some(b'u') => {
                    self.at += 1;
                    let high = self.hex4()?;
                    let code = match high {
                        0xD800..=0xDBFF => {
                            if self.s.get(self.at..self.at + 2) != Some(b"\\u") {
                                return Err(self.error_at(escape, "Lone high surrogate in a \\u escape"));
                            }
                            self.at += 2;
                            let low = self.hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(self.error_at(escape, "A high surrogate not followed by a low one"));
                            }
                            0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
                        }
                        0xDC00..=0xDFFF => return Err(self.error_at(escape, "Lone low surrogate in a \\u escape")),
                        c => c,
                    };
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    continue;
                }
                _ => {
                    return Err(self.error(format!("Invalid escaped char {}", shown(self.peek_char()))));
                }
            };
            self.at += 1;
            out.push(c);
        }
    }
}

/// `text` read as one JSON value, whitespace around it allowed, nothing else.
pub(crate) fn parse(text: &str) -> Result<JsonElement, JsonDecodingException> {
    let mut p = Parser { text, s: text.as_bytes(), at: 0, path: Vec::new() };
    let value = p.value(0)?;
    p.space();
    if p.at != p.s.len() {
        return Err(p.error(format!("Expected EOF after parsing, but had {} instead", shown(p.peek_char()))));
    }
    Ok(value)
}

/// An error at the start of `text`'s value (after its leading whitespace): a value of another kind than asked for.
pub(crate) fn value_error(text: &str, reason: String) -> JsonDecodingException {
    let mut p = Parser { text, s: text.as_bytes(), at: 0, path: Vec::new() };
    p.space();
    p.error(reason)
}

/// An error at the value `steps` lead to in `text`, a text that is JSON (read whole already): a `@Serializable`
/// value's that its type doesn't read. Where a step isn't there (a missing property), the place is the last value
/// that is.
pub(crate) fn error_at_path(text: &str, steps: &[Step], reason: String) -> JsonDecodingException {
    let mut p = Parser { text, s: text.as_bytes(), at: 0, path: Vec::new() };
    p.space();
    for step in steps {
        let found = match step {
            Step::Key(k) => p.find_member(k),
            Step::Index(i) => p.find_item(*i),
        };
        let Some(at) = found else { break };
        p.at = at;
        p.path.push(step.clone());
    }
    p.error(reason)
}

/// The path `steps` make, as kotlinx writes it (`$`, `$.a`, `$.a[2]`).
pub(crate) fn path_text(steps: &[Step]) -> String {
    let mut path = String::from("$");
    for step in steps {
        match step {
            Step::Key(k) => {
                path.push('.');
                path.push_str(k);
            }
            Step::Index(i) => path.push_str(&format!("[{i}]")),
        }
    }
    path
}
