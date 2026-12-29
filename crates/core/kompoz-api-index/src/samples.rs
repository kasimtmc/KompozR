//! (stage 20) A library's samples: the code the editors show in a composable's documentation, as Compose's KDoc
//! `@sample` shows a sample function's body. They are Kotlin, written in `.kr` files of the library's `samples/`
//! directory ([`DIR`], beside its `kompoz-index/`), compiled as any `.kr` (KompozR's own by its `kotlin_samples`
//! test, so that none rots), each a function without parameters annotated `@Sample(…)` with the composables it shows,
//! by their Kotlin names:
//!
//! ```kotlin
//! @Sample(LazyColumn)
//! @Kompozable
//! fun LazyColumnSample() {
//!     LazyColumn {
//!         items(100) { Text("Item $it") }
//!     }
//! }
//! ```
//!
//! [`read`] finds them in a file's text, with each function's body as the documentation shows it (its lines without
//! their common indentation); `cargo xtask kotlin-index` writes them into the library's `docs.txt` (its `sample`
//! records, [`crate::docs`]) and checks that each names a composable of the library and that every composable has
//! one. (Stage 20) A sample may show any other item of the library too, a member by its type's name
//! (`@Sample(HttpClient.get)`, a constructor by its own: `@Sample(HttpClient)`): a library without composables has
//! samples.

/// The directory of a library's samples, beside its `Cargo.toml`.
pub const DIR: &str = "samples";
/// The annotation that marks a sample function, with the names of what it shows.
pub const ANNOTATION: &str = "Sample";

/// A sample function of a `.kr` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// The function's name (`LazyColumnSample`).
    pub name: String,
    /// What it shows: the Kotlin names its `@Sample(…)` gives, in order.
    pub shows: Vec<String>,
    /// Its body, as shown: its lines without the braces, their common indentation and the blank lines around them.
    pub code: String,
    /// Its line in the file, from 1.
    pub line: usize,
}

/// The sample functions of a `.kr` file's text, in order, or the first mistake in one, `line 12: …`: a `@Sample`
/// without names, or not on a function, or on a function with parameters or without a block body. Only the file's
/// top-level declarations are read; comments and strings (templates and raw strings too) are skipped.
pub fn read(text: &str) -> Result<Vec<Sample>, String> {
    let tokens = tokens(text);
    let mut out = Vec::new();
    let mut k = 0;
    let mut depth = 0usize;
    while k < tokens.len() {
        let t = &tokens[k];
        match t.text {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth = depth.saturating_sub(1),
            "@" if depth == 0 && tokens.get(k + 1).is_some_and(|n| n.text == ANNOTATION) => {
                let line = t.line;
                let at = |m: &str| format!("line {line}: {m}");
                let mut j = k + 2;
                if tokens.get(j).map(|t| t.text) != Some("(") {
                    return Err(at("`@Sample` without the names of what it shows: `@Sample(LazyColumn)`"));
                }
                j += 1;
                // (each name as the index has it, qualified where it is: `RowScope.AnimatedVisibility`)
                let mut shows: Vec<String> = Vec::new();
                let mut dotted = false;
                while let Some(t) = tokens.get(j) {
                    match t.text {
                        ")" => break,
                        "," => dotted = false,
                        "." if !dotted && !shows.is_empty() => dotted = true,
                        name if ident(name) && dotted => {
                            let last = shows.last_mut().expect("a name before the dot");
                            last.push('.');
                            last.push_str(name);
                            dotted = false;
                        }
                        name if ident(name) => shows.push(name.to_string()),
                        other => return Err(at(&format!("`{other}` in `@Sample(…)`, not a name"))),
                    }
                    j += 1;
                }
                if shows.is_empty() {
                    return Err(at("`@Sample()` names nothing: `@Sample(LazyColumn)`"));
                }
                j += 1;
                // (the other annotations, `@Kompozable`, and the modifiers up to `fun`)
                while let Some(t) = tokens.get(j) {
                    match t.text {
                        "fun" => break,
                        "@" => {
                            j += 2;
                            if tokens.get(j).map(|t| t.text) == Some("(") {
                                j = close(&tokens, j)? + 1;
                            }
                            continue;
                        }
                        word if ident(word) => {}
                        other => return Err(at(&format!("`@Sample` on `{other}`, not a function"))),
                    }
                    j += 1;
                }
                let Some(name) = tokens.get(j + 1).filter(|t| ident(t.text)) else {
                    return Err(at("`@Sample` not on a function"));
                };
                if tokens.get(j + 2).map(|t| t.text) != Some("(") || tokens.get(j + 3).map(|t| t.text) != Some(")") {
                    return Err(at(&format!("the sample `{}` has parameters: a sample takes none", name.text)));
                }
                let open = j + 4;
                if tokens.get(open).map(|t| t.text) != Some("{") {
                    return Err(at(&format!("the sample `{}` has no block body `{{ … }}`", name.text)));
                }
                let end = close(&tokens, open)?;
                let body = &text[tokens[open].end..tokens[end].start];
                out.push(Sample { name: name.text.to_string(), shows, code: dedent(body), line });
                k = end + 1;
                continue;
            }
            _ => {}
        }
        k += 1;
    }
    Ok(out)
}

/// A token of the text: its text and where it is (a name, a number, an operator character; a string, a character
/// literal or a comment is no token).
#[derive(Debug)]
struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    line: usize,
}

fn ident(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The token closing the bracket opened at `open` (`(`, `{`, `[`).
fn close(tokens: &[Token], open: usize) -> Result<usize, String> {
    let mut depth = 0usize;
    for (k, t) in tokens.iter().enumerate().skip(open) {
        match t.text {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => {
                depth -= 1;
                if depth == 0 {
                    return Ok(k);
                }
            }
            _ => {}
        }
    }
    Err(format!("line {}: `{}` not closed", tokens[open].line, tokens[open].text))
}

/// The tokens of a Kotlin text, its comments, strings and character literals left out.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            i += 1;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if text[i..].starts_with("//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if text[i..].starts_with("/*") {
            // (Kotlin's block comments nest)
            let mut depth = 0;
            while i < b.len() {
                if text[i..].starts_with("/*") {
                    depth += 1;
                    i += 2;
                } else if text[i..].starts_with("*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    line += usize::from(b[i] == b'\n');
                    i += 1;
                }
            }
        } else if c == b'"' {
            i = string(text, i, &mut line);
        } else if c == b'\'' {
            i += 1;
            while i < b.len() && b[i] != b'\'' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
        } else if c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80 {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80) {
                i += 1;
            }
            out.push(Token { text: &text[start..i], start, end: i, line });
        } else {
            let n = text[i..].chars().next().map_or(1, char::len_utf8);
            out.push(Token { text: &text[i..i + n], start: i, end: i + n, line });
            i += n;
        }
    }
    out
}

/// The end of the string starting at `i` (`"…"` or `"""…"""`, its `${…}` templates' code skipped with its own
/// strings).
fn string(text: &str, mut i: usize, line: &mut usize) -> usize {
    let b = text.as_bytes();
    let raw = text[i..].starts_with("\"\"\"");
    i += if raw { 3 } else { 1 };
    while i < b.len() {
        if raw && text[i..].starts_with("\"\"\"") {
            i += 3;
            // (a raw string's closing quotes may be more than three: the extra ones are its own)
            while i < b.len() && b[i] == b'"' {
                i += 1;
            }
            return i;
        }
        match b[i] {
            b'"' if !raw => return i + 1,
            b'\\' if !raw => i += 2,
            b'\n' => {
                *line += 1;
                i += 1;
            }
            b'$' if b.get(i + 1) == Some(&b'{') => {
                i += 2;
                let mut depth = 1;
                while i < b.len() && depth > 0 {
                    match b[i] {
                        b'{' => depth += 1,
                        b'}' => depth -= 1,
                        b'"' => {
                            i = string(text, i, line);
                            continue;
                        }
                        b'\n' => *line += 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    i
}

/// A body's lines as shown: the blank lines around them left out, their common indentation removed, their ends
/// trimmed.
fn dedent(body: &str) -> String {
    let lines: Vec<&str> = body.lines().map(str::trim_end).collect();
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let last = lines.iter().rposition(|l| !l.is_empty()).map_or(first, |k| k + 1);
    let lines = &lines[first..last];
    let indent = lines.iter().filter(|l| !l.is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    lines.iter().map(|l| if l.is_empty() { "" } else { &l[indent..] }).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_read_with_their_bodies() {
        let text = "package a.samples\n\nimport dev.kompozr.foundation.*\n\n/* a /* nested */ comment @Sample(X) */\n\
            @Sample(LazyColumn, rememberLazyListState)\n@Kompozable\nfun LazyColumnSample() {\n\n    val s = \"}${\"{\"}\"\n    \
            LazyColumn(state = rememberLazyListState()) {\n        items(3) { Text(\"$it\") }\n    }\n}\n\n\
            @Kompozable\nfun Helper() { val c = '}' }\n\n@Sample(Text) @Kompozable fun TextSample() { Text(\"\"\"}\"\"\") }\n";
        let s = read(text).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].name, "LazyColumnSample");
        assert_eq!(s[0].shows, ["LazyColumn", "rememberLazyListState"]);
        assert_eq!(s[0].line, 6);
        assert_eq!(
            s[0].code,
            "val s = \"}${\"{\"}\"\nLazyColumn(state = rememberLazyListState()) {\n    items(3) { Text(\"$it\") }\n}"
        );
        assert_eq!((s[1].name.as_str(), s[1].code.as_str(), s[1].line), ("TextSample", "Text(\"\"\"}\"\"\")", 19));
    }

    #[test]
    fn mistakes_are_told_by_line() {
        let bad = |text: &str| read(text).unwrap_err();
        assert_eq!(
            bad("\n@Sample\nfun A() {}\n"),
            "line 2: `@Sample` without the names of what it shows: `@Sample(LazyColumn)`"
        );
        assert!(bad("@Sample()\nfun A() {}\n").contains("names nothing"));
        assert!(bad("@Sample(A)\nfun A(x: Int) {}\n").contains("has parameters"));
        assert!(bad("@Sample(A)\nfun A() = Unit\n").contains("no block body"));
        assert!(bad("@Sample(A)\nval a = 1\n").contains("not a function"));
        assert!(bad("@Sample(A..b)\nfun A() {}\n").contains("`.` in `@Sample(…)`, not a name"));
        assert_eq!(
            read("@Sample(RowScope.AnimatedVisibility, B) fun A() {}").unwrap()[0].shows,
            ["RowScope.AnimatedVisibility", "B"]
        );
    }
}
