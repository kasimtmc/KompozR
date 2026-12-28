//! Elements written as JSON, as kotlinx writes them: compact (`toString()`: `{"a":1,"b":[true,null]}`) or indented
//! (`prettyPrint`: each member and element on a line of its own, `"key": value`, an empty object `{}` and array `[]`),
//! a string quoted with kotlinx's escapes (`printQuoted`: `\"`, `\\`, `\b`, `\t`, `\n`, `\f`, `\r`, the other
//! control characters `\u00xx` in lower-case hex, everything else as it is).

use crate::element::{JsonArray, JsonElement, JsonObject, JsonPrimitive};

/// `s` quoted as kotlinx's `printQuoted` writes a string.
pub(crate) fn quote(out: &mut String, s: &str) {
    out.reserve(s.len() + 2);
    out.push('"');
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let escape: Option<&str> = match b {
            b'"' => Some("\\\""),
            b'\\' => Some("\\\\"),
            b'\t' => Some("\\t"),
            0x08 => Some("\\b"),
            b'\n' => Some("\\n"),
            b'\r' => Some("\\r"),
            0x0c => Some("\\f"),
            0x00..=0x1f => None,
            _ => continue,
        };
        out.push_str(&s[from..i]);
        match escape {
            Some(e) => out.push_str(e),
            None => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                out.push_str("\\u00");
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0xf) as usize] as char);
            }
        }
        from = i + 1;
    }
    out.push_str(&s[from..]);
    out.push('"');
}

pub(crate) fn primitive(out: &mut String, p: &JsonPrimitive) {
    if p.is_string() {
        quote(out, p.as_str());
    } else {
        out.push_str(p.as_str());
    }
}

pub(crate) fn compact(out: &mut String, e: &JsonElement) {
    match e {
        JsonElement::Primitive(p) => primitive(out, p),
        JsonElement::Object(o) => compact_object(out, o),
        JsonElement::Array(a) => compact_array(out, a),
    }
}

pub(crate) fn compact_object(out: &mut String, o: &JsonObject) {
    out.push('{');
    for (i, (k, v)) in o.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        quote(out, k);
        out.push(':');
        compact(out, v);
    }
    out.push('}');
}

pub(crate) fn compact_array(out: &mut String, a: &JsonArray) {
    out.push('[');
    for (i, v) in a.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        compact(out, v);
    }
    out.push(']');
}

/// `e` indented by `indent` a level, `level` levels in already (kotlinx's pretty printing).
pub(crate) fn pretty(out: &mut String, e: &JsonElement, indent: &str, level: usize) {
    let line = |out: &mut String, level: usize| {
        out.push('\n');
        for _ in 0..level {
            out.push_str(indent);
        }
    };
    match e {
        JsonElement::Primitive(p) => primitive(out, p),
        JsonElement::Object(o) => {
            out.push('{');
            for (i, (k, v)) in o.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                line(out, level + 1);
                quote(out, k);
                out.push_str(": ");
                pretty(out, v, indent, level + 1);
            }
            if !o.is_empty() {
                line(out, level);
            }
            out.push('}');
        }
        JsonElement::Array(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                line(out, level + 1);
                pretty(out, v, indent, level + 1);
            }
            if !a.is_empty() {
                line(out, level);
            }
            out.push(']');
        }
    }
}
