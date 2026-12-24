//! A `.kr` file's text as Rust's lexer reads it: the mirror `kompoz_file!` has rustc read, so that every token of
//! the Rust the file becomes carries a span of its own, at the Kotlin token's line and column.
//!
//! A stable proc macro can't make a span in a file rustc hasn't read, and rustc reads only Rust. So the file is
//! mirrored: the same text, each character at its place (as many characters on every line, the tokens at their
//! columns), with what Rust's lexer would refuse made something it takes — a backticked name's backticks blanks, a
//! string's escapes Rust doesn't know (`\$`, `\b`, `\u0041`) and the quotes inside its templates other characters, a
//! raw string three literals, doc comments left out. rustc's errors in the Rust the file becomes then point into the
//! mirror: the file's line and column, the line shown as the file has it (but for those rewritten characters).
//!
//! What is mirrored is told by the front end's own lexer ([`lexer::lex`]), not guessed: a text it refuses (an
//! unterminated string, a stray character) or whose brackets don't pair has no mirror, and is translated with the
//! one span it had.

use crate::diag::Diagnostics;
use crate::lexer::{self, Token, TokenKind};
use crate::pos::Pos;

/// `text` (a `.kr` file's) as Rust's lexer reads it, each token where it is in `text`; none for a text the front
/// end's lexer refuses or whose brackets don't pair (Rust's lexer pairs them).
pub fn rust_readable(text: &str) -> Option<String> {
    let mut diags = Diagnostics::default();
    let tokens = lexer::lex(text, Pos::start(1, 1), &mut diags);
    if diags.has_errors() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut open: Vec<char> = Vec::new();
    let mut at = 0;
    for (k, t) in tokens.iter().enumerate() {
        gap(&text[at..t.loc.start.offset], &mut out);
        let source = &text[t.loc.start.offset..t.loc.end.offset];
        // (what comes right after it, nothing between: `else"y"` is a prefixed string to Rust, `"a"to` a suffixed one)
        let next = tokens.get(k + 1).filter(|n| n.loc.start.offset == t.loc.end.offset);
        match &t.kind {
            TokenKind::Newline | TokenKind::Eof => out.push_str(source),
            TokenKind::Ident { backticked: false } => {
                let before_quote =
                    next.is_some_and(|n| matches!(n.kind, TokenKind::String { .. } | TokenKind::Char(_)));
                let after_quote = k > 0 && {
                    let p = &tokens[k - 1];
                    p.loc.end.offset == t.loc.start.offset
                        && matches!(p.kind, TokenKind::String { .. } | TokenKind::Char(_))
                };
                if rust_name(source) && !before_quote && !after_quote {
                    out.push_str(source)
                } else {
                    blank(source, &mut out)
                }
            }
            TokenKind::Ident { backticked: true } => {
                if rust_name(&t.text) && next.is_none_or(|n| !quoted(n)) {
                    out.push(' ');
                    out.push_str(&t.text);
                    out.push(' ');
                } else {
                    blank(source, &mut out);
                }
            }
            TokenKind::Number { .. } => {
                let plain = source.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-'));
                if plain && next.is_none_or(|n| !quoted(n)) { out.push_str(source) } else { blank(source, &mut out) }
            }
            TokenKind::String { raw, .. } => string(source, *raw, &mut out),
            TokenKind::Char(_) => char_literal(source, &mut out),
            TokenKind::Op => {
                match source {
                    "(" | "[" | "{" => open.push(source.chars().next().expect("a bracket")),
                    ")" | "]" | "}" => {
                        let pair = match source {
                            ")" => '(',
                            "]" => '[',
                            _ => '{',
                        };
                        if open.pop() != Some(pair) {
                            return None;
                        }
                    }
                    _ => {}
                }
                out.push_str(source);
            }
        }
        at = t.loc.end.offset;
    }
    gap(&text[at..], &mut out);
    open.is_empty().then_some(out)
}

fn quoted(t: &Token) -> bool {
    matches!(t.kind, TokenKind::String { .. } | TokenKind::Char(_))
}

/// Whether `name` is a name to Rust's lexer too (a keyword is: only its place in the text matters).
fn rust_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
        && chars.all(unicode_ident::is_xid_continue)
}

/// `source` as blanks: a space for each of its characters, its line ends kept.
fn blank(source: &str, out: &mut String) {
    out.extend(source.chars().map(|c| if c == '\n' { '\n' } else { ' ' }));
}

/// What is between two tokens (spaces, comments, a script's first line): its spaces and line ends, a line comment
/// as it is (a `///` or `//!` one, a doc comment to Rust, and a block comment as blanks).
fn gap(source: &str, out: &mut String) {
    let mut rest = source;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("//") {
            let line = &rest[..rest.find('\n').unwrap_or(rest.len())];
            if line.starts_with("///") || line.starts_with("//!") || line.contains('\r') {
                blank(line, out);
            } else {
                out.extend(line.chars().map(seen));
            }
            rest = &rest[line.len()..];
        } else if rest.starts_with("/*") {
            let mut depth = 0;
            let mut end = 0;
            while end < rest.len() {
                if rest[end..].starts_with("/*") {
                    depth += 1;
                    end += 2;
                } else if rest[end..].starts_with("*/") {
                    depth -= 1;
                    end += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    end += rest[end..].chars().next().map_or(1, char::len_utf8);
                }
            }
            blank(&rest[..end], out);
            rest = &rest[end..];
        } else {
            out.push(if matches!(c, '\n' | '\t') { c } else { ' ' });
            rest = &rest[c.len_utf8()..];
        }
    }
}

/// A character of a literal or a comment as the mirror shows it: one that turns the direction of the text around it
/// (U+202A–U+202E, U+2066–U+2069; rustc refuses them in a source, where they can hide what the code is: a Kotlin
/// text may well hold them, an Arabic name isolated in a Turkish sentence) a middle dot in its place.
fn seen(c: char) -> char {
    if matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '\u{b7}' } else { c }
}

/// The escapes of Kotlin's that are Rust's too (after the backslash).
const SHARED_ESCAPES: &str = "nrt\\'\"";

/// A string literal, its quotes as they are (a raw string's three are an empty literal, one opening or closing the
/// text's, and another: three literals side by side to Rust), its text Rust's: the quotes in it (a template's own
/// strings, a raw string's) apostrophes, a backslash Rust wouldn't take (a raw string's, an escape of Kotlin's only) a
/// slash.
fn string(source: &str, raw: bool, out: &mut String) {
    let quotes = if raw { 3 } else { 1 };
    let (open, rest) = source.split_at(quotes);
    let (inner, close) = rest.split_at(rest.len() - quotes);
    out.push_str(open);
    text(inner, raw, out);
    out.push_str(close);
}

/// A literal's text as Rust's string literal holds it (see [`string`]).
fn text(inner: &str, raw: bool, out: &mut String) {
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if !raw && chars.peek().is_some_and(|n| SHARED_ESCAPES.contains(*n)) => {
                out.push('\\');
                out.push(chars.next().expect("the escaped character"));
            }
            '\\' => out.push('/'),
            '"' => out.push('\''),
            '\r' => out.push(' '),
            c => out.push(seen(c)),
        }
    }
}

/// A character literal: as it is where Rust reads it as one (a character, an escape of both languages), else a
/// string literal of its text (`'\u0041'`, `'\b'`, `'\$'`).
fn char_literal(source: &str, out: &mut String) {
    let inner = &source[1..source.len() - 1];
    let mut chars = inner.chars();
    let same = match (chars.next(), chars.next(), chars.next()) {
        (Some(c), None, None) => !matches!(c, '\\' | '\'' | '\n' | '\r' | '\t') && seen(c) == c,
        (Some('\\'), Some(e), None) => SHARED_ESCAPES.contains(e),
        _ => false,
    };
    if same {
        out.push_str(source);
    } else {
        out.push('"');
        text(inner, true, out);
        out.push('"');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_marks_are_shown_as_dots() {
        let kotlin = "val a = \"x \u{2067}y\u{2069}\" // \u{202e}z\nval c = '\u{2066}'\n";
        let rust = rust_readable(kotlin).expect("a mirror");
        assert_eq!(rust, "val a = \"x \u{b7}y\u{b7}\" // \u{b7}z\nval c = \"\u{b7}\"\n");
        assert_eq!(rust.chars().count(), kotlin.chars().count());
    }

    /// The mirror keeps every line's length (in characters) and every line.
    fn same_shape(text: &str, mirror: &str) {
        let (a, b): (Vec<&str>, Vec<&str>) = (text.split('\n').collect(), mirror.split('\n').collect());
        assert_eq!(a.len(), b.len(), "lines of {mirror:?}");
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.chars().count(), y.chars().count(), "{x:?} mirrored as {y:?}");
        }
    }

    fn mirrored(text: &str) -> String {
        let m = rust_readable(text).unwrap_or_else(|| panic!("no mirror of {text:?}"));
        same_shape(text, &m);
        // (Rust's lexer takes it: proc_macro2's is the same grammar)
        if let Err(e) = m.parse::<proc_macro2::TokenStream>() {
            panic!("Rust's lexer refuses {m:?}: {e}");
        }
        m
    }

    #[test]
    fn plain_code_is_itself() {
        let text = "package a.b\n\n@Kompozable\nfun Ekran(ad: String, sayı: Int = 1_000) {\n    val x = ad?.length ?: 0 // sonu\n    Text(\"merhaba $ad ${x + 1}\")\n}\n";
        assert_eq!(mirrored(text), text);
    }

    #[test]
    fn what_rust_would_refuse_is_rewritten_in_place() {
        // (escapes of Kotlin's only; the quotes of a template's own string; a backticked name; a raw string)
        assert_eq!(mirrored(r#"val a = "1\$ \b \u0041 \n \" \\""#), r#"val a = "1/$ /b /u0041 \n \" \\""#);
        assert_eq!(mirrored(r#"val b = "${m["k"]} ${f(")")}""#), r#"val b = "${m['k']} ${f(')')}""#);
        assert_eq!(mirrored("val `in` = 1; fun `a b`() {}"), "val  in  = 1; fun      () {}");
        assert_eq!(mirrored("val r = \"\"\"C:\\dir \"quoted\" \"\"\"\""), "val r = \"\"\"C:/dir 'quoted' '\"\"\"");
        assert_eq!(
            mirrored("val c = listOf('a', '\\n', '\\'', '\\u0041', '\\b', '\"')"),
            "val c = listOf('a', '\\n', '\\'', \"/u0041\", \"/b\", '\"')"
        );
        // (a name right before or after a quote: a prefixed or suffixed literal to Rust)
        assert_eq!(mirrored("if (a) \"x\" else\"y\""), "if (a) \"x\"     \"y\"");
        assert_eq!(mirrored("val p = \"a\"to 1"), "val p = \"a\"   1");
        // (numbers as Kotlin writes them)
        let numbers = "val n = listOf(1f, 0xFFuL, 1.5e-3, .5, 1.dp, 0B11, 1_0L, 1e3f, 2.0.dp, 1..2, 3..<4)";
        assert_eq!(mirrored(numbers), numbers);
    }

    #[test]
    fn comments() {
        let text =
            "/** KDoc\n * of it */\nfun a() {} // why\n/// doc\n//! inner\n/* a /* nested */ { */ val x = 1\n#!ignored";
        let m = mirrored(&text[..text.rfind('\n').unwrap()]);
        assert_eq!(m, "        \n           \nfun a() {} // why\n       \n         \n                       val x = 1");
        // (a script's first line)
        assert_eq!(mirrored("#!/usr/bin/env kotlin\nval x = 1"), "                     \nval x = 1");
    }

    #[test]
    fn no_mirror_of_what_the_lexer_refuses() {
        assert_eq!(rust_readable("val a = \"unterminated"), None);
        assert_eq!(rust_readable("fun a() { (] }"), None);
        assert_eq!(rust_readable("fun a() {"), None);
        assert_eq!(rust_readable("fun a() }"), None);
        assert_eq!(rust_readable("val a = 1 | 2"), None);
    }

    #[test]
    fn names_of_other_alphabets() {
        let text = "val çığ = öğe.şu + ünlü";
        assert_eq!(mirrored(text), text);
    }
}
