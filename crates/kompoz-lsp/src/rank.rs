//! How the Kotlin's completion items are ranked: by how the name matches what is typed (its start, else its humps:
//! `fMS` → `fillMaxSize`), whether it is a composable where one can be called (inside a `@Kompozable` function or a
//! composable's content lambda) or not, and where it comes from (locals, the crate's own Kotlin, the crate's Rust,
//! the libraries the package depends on, the other libraries the index has, the libraries it doesn't have) — the
//! list then cut to its best ([`MOST`]), `isIncomplete` telling the editor to ask again as more is typed.

use crate::doc::Doc;
use kompoz_kotlin::analysis::DeclKind;
use kompoz_kotlin::index::{self, Item, LambdaKind};

/// The most items a list gives.
pub const MOST: usize = 150;

/// How a label matches what is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Match {
    /// It starts with it, as typed (letter case too).
    Exact,
    /// It starts with it, letter case aside.
    Prefix,
    /// Its humps do: each typed character the next of the label's current word or the start of a later word
    /// (`fMS`, `fms` → `fillMaxSize`; `LC` → `LazyColumn`).
    Hump,
}

/// How `label` matches `typed` (none: it doesn't).
pub fn matches(typed: &str, label: &str) -> Option<Match> {
    if label.starts_with(typed) {
        return Some(Match::Exact);
    }
    if label.to_lowercase().starts_with(&typed.to_lowercase()) {
        return Some(Match::Prefix);
    }
    hump(&typed.chars().collect::<Vec<_>>(), &label.chars().collect::<Vec<_>>()).then_some(Match::Hump)
}

/// Whether a label's character starts a word: its first, an upper-case letter after a lower-case one or a digit,
/// the one after `_`.
fn word_start(label: &[char], i: usize) -> bool {
    i == 0
        || label[i - 1] == '_'
        || (label[i].is_uppercase() && (label[i - 1].is_lowercase() || label[i - 1].is_ascii_digit()))
        || (label[i].is_ascii_digit() && !label[i - 1].is_ascii_digit())
}

fn hump(typed: &[char], label: &[char]) -> bool {
    fn go(typed: &[char], label: &[char], t: usize, l: usize) -> bool {
        if t == typed.len() {
            return true;
        }
        let same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());
        // (the next character of the current word)
        if l < label.len() && l > 0 && same(typed[t], label[l]) && go(typed, label, t + 1, l + 1) {
            return true;
        }
        // (the start of a later word)
        (l.max(1)..label.len())
            .any(|j| word_start(label, j) && same(typed[t], label[j]) && go(typed, label, t + 1, j + 1))
    }
    // (the first character: the label's first)
    match (typed.first(), label.first()) {
        (None, _) => true,
        (Some(a), Some(b)) if a.to_lowercase().eq(b.to_lowercase()) => go(typed, label, 1, 1),
        _ => false,
    }
}

/// The brackets open at `k` of a Kotlin text, outermost first (`(`, `{`, `[` with their offsets): strings,
/// characters and comments skipped.
pub fn open_brackets(text: &str, k: usize) -> Vec<(u8, usize)> {
    let k = crate::text::floor_char(text, k.min(text.len()));
    let b = text.as_bytes();
    let mut stack: Vec<(u8, usize)> = Vec::new();
    let mut i = 0;
    while i < k {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < k && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < k && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                    i += 1;
                }
                i += 2;
                continue;
            }
            q @ (b'"' | b'\'') => {
                let triple = q == b'"' && text[i..].starts_with("\"\"\"");
                i += if triple { 3 } else { 1 };
                while i < k {
                    if triple && text[i..].starts_with("\"\"\"") {
                        i += 3;
                        break;
                    }
                    if !triple && b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if !triple && (b[i] == q || b[i] == b'\n') {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            c @ (b'(' | b'{' | b'[') => stack.push((c, i)),
            b')' | b'}' | b']' => {
                stack.pop();
            }
            _ => {}
        }
        i += 1;
    }
    stack
}

/// The name ending at `end` of a text (identifier characters), and where it starts.
fn name_before(text: &str, end: usize) -> (&str, usize) {
    let start = text[..end]
        .char_indices()
        .rev()
        .take_while(|(_, c)| kompoz_kotlin::lexer::ident_part(*c))
        .last()
        .map_or(end, |(i, _)| i);
    (&text[start..end], start)
}

/// Kotlin's scope functions and loops whose lambda runs where it is written: a composable context inside one is the
/// one around it.
const TRANSPARENT: &[&str] = &[
    "let",
    "apply",
    "also",
    "run",
    "with",
    "forEach",
    "forEachIndexed",
    "repeat",
    "else",
    "try",
    "finally",
    "do",
    "if",
    "when",
    "for",
    "while",
    "catch",
    "key",
];

/// The parameters of a trailing lambda that aren't composable content: what computes, reacts, or runs as an effect.
fn content_lambda(name: &str) -> bool {
    !(name.starts_with("on")
        || ["calculation", "init", "effect", "block", "factory", "update", "producer", "predicate", "selector"]
            .contains(&name))
}

/// What a call's trailing lambda of the callee `name` is: composable content (`Some(true)`), not (`Some(false)`),
/// or the context around it (`None`: a scope function, a loop).
fn trailing_lambda(doc: &Doc, name: &str) -> Option<bool> {
    if TRANSPARENT.contains(&name) {
        return None;
    }
    for t in &doc.translated {
        if let Some(d) = t.declarations.iter().find(|d| d.kotlin == name) {
            return Some(d.kind == DeclKind::Composable);
        }
    }
    if let Some(m) = doc.module_decls.iter().find(|m| m.decl.kotlin == name) {
        return Some(m.decl.kind == DeclKind::Composable);
    }
    let items = index::lookup(name);
    let composable = |i: &Item| {
        i.has(index::flags::KOMPOZABLE)
            && i.params.iter().rev().find(|p| p.lambda.is_some()).is_some_and(|p| {
                let l = p.lambda.expect("a lambda");
                !l.suspend && l.kind != LambdaKind::Future && content_lambda(p.kotlin)
            })
    };
    if items.iter().any(composable) {
        return Some(true);
    }
    // (a lazy list's or grid's items: their content is)
    if ["item", "items", "itemsIndexed", "stickyHeader"].contains(&name) {
        return Some(true);
    }
    Some(false)
}

/// Whether a composable can be called at `at` of region `region`'s Kotlin: inside a `@Kompozable` function's body,
/// or a composable's content lambda (`Column { … }`), not a callback's (`onClick = { … }`), an effect's
/// (`LaunchedEffect(k) { … }`) or a computation's (`remember { … }`).
pub fn composable_context(doc: &Doc, region: usize, at: usize) -> bool {
    let text = doc.kotlin(region);
    for &(c, open) in open_brackets(text, at).iter().rev() {
        if c != b'{' {
            continue;
        }
        let before = text[..open].trim_end();
        // (`name(…) {`: a call's trailing lambda, a function's body, `if (…) {`)
        let callee = if before.ends_with(')') {
            let opens = open_brackets(text, before.len() - 1);
            let Some(&(_, paren)) = opens.last() else { return false };
            let (name, start) = name_before(text, text[..paren].trim_end().len());
            let head = text[..start].trim_end();
            // (`fun name(…) {`, `fun Receiver.name(…) {`: a function's body)
            let declared = head.ends_with("fun")
                || head
                    .strip_suffix('.')
                    .is_some_and(|h| text[..name_before(h, h.len()).1].trim_end().ends_with("fun"));
            if declared {
                let innermost = doc.translated.get(region).and_then(|t| {
                    t.declarations
                        .iter()
                        .filter(|d| matches!(d.kind, DeclKind::Function | DeclKind::Composable))
                        .filter(|d| d.range.start.offset <= open && open <= d.range.end.offset)
                        .min_by_key(|d| d.range.end.offset - d.range.start.offset)
                });
                if let Some(d) = innermost {
                    return d.kind == DeclKind::Composable;
                }
                let header = &text[text[..start].rfind('}').map_or(0, |i| i + 1)..start];
                return header.contains("@Kompozable") || header.contains("@Composable");
            }
            name
        } else if before.ends_with("->") || before.ends_with('=') || before.ends_with(',') || before.ends_with('(') {
            // (a lambda as a value: a named argument's, a property's)
            let head = before.trim_end_matches(['=', ',', '(']).trim_end();
            let (name, start) = name_before(head, head.len());
            let decl = text[..start].trim_end();
            if before.ends_with('=') && (decl.ends_with("val") || decl.ends_with("var")) {
                return false;
            }
            if before.ends_with('=') && !name.is_empty() {
                return content_lambda(name);
            }
            continue;
        } else {
            name_before(before, before.len()).0
        };
        if callee.is_empty() {
            continue;
        }
        if let Some(c) = trailing_lambda(doc, callee) {
            return c;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_then_humps() {
        assert_eq!(matches("Te", "Text"), Some(Match::Exact));
        assert_eq!(matches("te", "Text"), Some(Match::Prefix));
        assert_eq!(matches("fMS", "fillMaxSize"), Some(Match::Hump));
        assert_eq!(matches("fms", "fillMaxSize"), Some(Match::Hump));
        assert_eq!(matches("fiMaS", "fillMaxSize"), Some(Match::Hump));
        assert_eq!(matches("LC", "LazyColumn"), Some(Match::Hump));
        assert_eq!(matches("mSO", "mutableStateOf"), Some(Match::Hump));
        assert_eq!(matches("fMx", "fillMaxSize"), None);
        assert_eq!(matches("MS", "fillMaxSize"), None);
        assert_eq!(matches("", "anything"), Some(Match::Exact));
    }

    #[test]
    fn brackets_open_at_a_place() {
        let t = "Column { Text(\"a { (\", x = { y }) // (\n  Row(";
        let open: Vec<u8> = open_brackets(t, t.len()).iter().map(|(c, _)| *c).collect();
        assert_eq!(open, [b'{', b'(']);
    }
}
