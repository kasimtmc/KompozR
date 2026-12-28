//! (stage 20) Rust's text as a Kotlin reader reads it: the one rule for what the API's Rust says, written where a
//! Kotlin user reads it — a parameter's default (`PaddingValues::all(Dp(0.0))` → `PaddingValues(0.dp)`, `None` →
//! `null`), and an item's documentation (`content_padding` → `contentPadding`, `[`LazyListScope`]` → `` `LazyListScope` ``,
//! a Rust example left out). `cargo xtask kotlin-index` writes the documentation of [`crate::docs`] by it, the
//! language server shows the defaults by it; both name the API's items as the Kotlin index does ([`Names`]).
//!
//! # The rules
//!
//! Names: a Rust name is Kotlin's by the generator's rule ([`camel`]: `snake_case` → `camelCase`, a type's name as it
//! is), unless the index names it otherwise (a doc line's ``Kotlin: `…` ``, `PaddingValues::all` is Kotlin's
//! `PaddingValues(all)`; a type's Kotlin name, `VerticalArrangement` is `Arrangement.Vertical`): [`Names`] says.
//!
//! An expression ([`expr`]): paths with `.` (`Color::Red` → `Color.Red`, a module's path left out:
//! `kompoz_graphics::Dp` → `Dp`); `X::new(…)` and `X::default()` → `X(…)`; `None` → `null`; `Some(x)`,
//! `Rc::new(x)`, `Arc::new(x)`, `Box::new(x)`, `&x`, `x.clone()`, `x.into()` → `x`; `Dp(8.0)` and `8.dp()` → `8.dp`;
//! `x.current()` → `x.current`; `vec![a, b]` → `listOf(a, b)`; a closure → a lambda (`|x| f(x)` → `{ x -> f(x) }`);
//! `Vec::new()` → `emptyList()`, `String::new()` → `""`; the integer types' `MAX` → `Int.MAX_VALUE`/`Long.MAX_VALUE`.
//! What doesn't read as one of these is written with only its paths and names translated.
//!
//! Documentation ([`doc`]), Markdown for a Kotlin reader:
//!
//! - a code span naming one of the item's parameters is its Kotlin name; one that is an expression is translated as
//!   above; `None` and `Some(x)` by the parameter named last before them: `null` and `x` for an `Option<T>`; for an
//!   `Option<Option<T>>` (Kotlin's nullable parameter whose default isn't null) `None` is "left out" (its default),
//!   `Some(None)` `null`;
//! - an intra-doc link is its target's Kotlin name in a code span (`[`LazyListScope`]`, `[text](path)` → `text`), a
//!   link to a web page kept; reference definitions (`[x]: path`) left out;
//! - the doc line ``Kotlin: `…` `` left out (it is the signature, shown above the text);
//! - a Rust code block left out (fenced without a language, or `rust`, `no_run`, `ignore`, `should_panic`,
//!   `compile_fail`, `edition…`), with the paragraph introducing it (one ending in `:` just before it); a `kotlin` or
//!   `text` block kept; a heading with nothing left under it left out;
//! - the section `# Safety` left out (Kotlin calls no `unsafe` function); the others (`# Panics`, `# Examples`) kept,
//!   their headings bold lines (a hover's headings are too large);
//! - a parameter's description ([`Doc::params`]) is the clause about it — a clause being a sentence's part up to a
//!   top-level `;` or the sentence's end — that starts with the parameter's name in a code span and names no other
//!   parameter: `` `state` (remembered by default) scrolls it and tells where it is``. A clause naming several, or
//!   none of them first, is no parameter's (the description keeps every clause).

/// Kotlin's names of the API's items and types, as the Kotlin index has them.
pub trait Names {
    /// Kotlin's name of the item `rust` of the type `owner` (empty: a free item), where the index has it.
    fn item(&self, owner: &str, rust: &str) -> Option<String>;
    /// Kotlin's name of the Rust type `rust` where it names it otherwise (`VerticalArrangement` →
    /// `Arrangement.Vertical`).
    fn ty(&self, rust: &str) -> Option<String>;
}

/// No names known: every name by the generator's rule ([`camel`]).
pub struct NoNames;

impl Names for NoNames {
    fn item(&self, _: &str, _: &str) -> Option<String> {
        None
    }

    fn ty(&self, _: &str) -> Option<String> {
        None
    }
}

/// `snake_case` as Kotlin's `camelCase` (`join_to_string` → `joinToString`), the generator's rule for every name it
/// doesn't have a doc line's of; a PascalCase or upper-case name as it is, a raw identifier's `r#` left out; a
/// dimension's `2d` after a word Kotlin's `2D` (`draggable2d` → `draggable2D`; `is_1d` stays `is1d`).
pub fn camel(name: &str) -> String {
    let name = name.trim_start_matches("r#");
    if name.chars().next().is_some_and(|c| c.is_uppercase()) {
        return name.to_string();
    }
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    let mut up = false;
    for (i, &c) in chars.iter().enumerate() {
        let dimension = c == 'd'
            && i > 1
            && chars[i - 1].is_ascii_digit()
            && chars[i - 2].is_ascii_alphabetic()
            && chars.get(i + 1).is_none_or(|n| *n == '_');
        if c == '_' {
            up = !out.is_empty();
        } else if up || dimension {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

// ---- Expressions -------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Number(String),
    Str(String),
    Punct(&'static str),
}

const PUNCTS: &[&str] = &[
    "::", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "..", "(", ")", "[", "]", "{", "}", "<", ">", ",", ".", ";",
    ":", "!", "&", "*", "+", "-", "/", "%", "|", "=", "?", "#", "@", "^",
];

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = s[i..].chars().next()?;
        if c.is_whitespace() {
            i += c.len_utf8();
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < b.len() {
                let ch = s[i..].chars().next()?;
                if ch.is_alphanumeric() || ch == '_' {
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
            // (a raw identifier)
            if &s[start..i] == "r" && b.get(i) == Some(&b'#') {
                i += 1;
                continue;
            }
            out.push(Tok::Ident(s[start..i].to_string()));
        } else if c.is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            // (a fraction: `.` and a digit; `0.dp()` is a method)
            if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
                i += 1;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
            }
            out.push(Tok::Number(s[start..i].to_string()));
        } else if c == '"' {
            let start = i;
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(b.len());
            out.push(Tok::Str(s.get(start..i)?.to_string()));
        } else if c == '\'' {
            // (a character, or a lifetime: neither is an expression's here)
            return None;
        } else {
            let p = PUNCTS.iter().find(|p| s[i..].starts_with(**p))?;
            out.push(Tok::Punct(p));
            i += p.len();
        }
    }
    Some(out)
}

/// A number literal as Kotlin writes it: its Rust suffix left out (`1.5f32` → `1.5f`, `2usize` → `2`), `_`s kept.
fn literal(n: &str) -> String {
    for (suffix, kotlin) in [
        ("f32", "f"),
        ("f64", ""),
        ("usize", ""),
        ("isize", "L"),
        ("i32", ""),
        ("i64", "L"),
        ("u32", "u"),
        ("u64", "uL"),
        ("u8", "u"),
        ("i8", ""),
        ("u16", "u"),
        ("i16", ""),
    ] {
        if let Some(digits) = n.strip_suffix(suffix)
            && !n.starts_with("0x")
        {
            let digits = digits.trim_end_matches('_');
            let digits = if kotlin == "f" { digits.strip_suffix(".0").unwrap_or(digits) } else { digits };
            return format!("{digits}{kotlin}");
        }
    }
    n.to_string()
}

/// A number as a `Dp`'s: `8.0` → `8`.
fn whole(n: &str) -> String {
    let n = literal(n);
    let n = n.trim_end_matches('f');
    n.strip_suffix(".0").unwrap_or(n).to_string()
}

struct Parser<'a> {
    toks: Vec<Tok>,
    at: usize,
    names: &'a dyn Names,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn is(&self, p: &str) -> bool {
        matches!(self.peek(), Some(Tok::Punct(q)) if *q == p)
    }

    fn eat(&mut self, p: &str) -> bool {
        if self.is(p) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn eat_ident(&mut self, word: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(w)) if w == word) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn ident(&mut self) -> Option<String> {
        match self.peek() {
            Some(Tok::Ident(w)) => {
                let w = w.clone();
                self.at += 1;
                Some(w)
            }
            _ => None,
        }
    }

    fn expr(&mut self) -> Option<String> {
        let mut out = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Punct(p))
                    if ["+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&&", "||", ".."].contains(p) =>
                {
                    *p
                }
                _ => return Some(out),
            };
            self.at += 1;
            let rhs = self.unary()?;
            out = format!("{out} {op} {rhs}");
        }
    }

    fn unary(&mut self) -> Option<String> {
        if self.eat("&") {
            self.eat_ident("mut");
            return self.unary();
        }
        if self.eat("*") {
            return self.unary();
        }
        if self.eat("!") {
            return Some(format!("!{}", self.unary()?));
        }
        if self.eat("-") {
            return Some(format!("-{}", self.unary()?));
        }
        self.postfix()
    }

    fn args(&mut self, close: &str) -> Option<Vec<String>> {
        let mut args = Vec::new();
        while !self.eat(close) {
            args.push(self.expr()?);
            if !self.eat(",") {
                if !self.eat(close) {
                    return None;
                }
                break;
            }
        }
        Some(args)
    }

    fn postfix(&mut self) -> Option<String> {
        let mut out = self.primary()?;
        loop {
            if self.eat("?") {
                continue;
            }
            if !self.eat(".") {
                return Some(out);
            }
            let name = match self.peek() {
                Some(Tok::Ident(w)) => w.clone(),
                // (a tuple's field)
                Some(Tok::Number(n)) => n.clone(),
                _ => return None,
            };
            self.at += 1;
            let generics = self.turbofish()?;
            let call = if self.eat("(") { Some(self.args(")")?) } else { None };
            out = match (name.as_str(), &call) {
                ("clone" | "into" | "to_owned" | "to_string" | "unwrap", Some(a)) if a.is_empty() => out,
                ("dp" | "sp" | "em", Some(a)) if a.is_empty() && out.parse::<f64>().is_ok() => {
                    format!("{}.{name}", whole(&out))
                }
                ("current", Some(a)) if a.is_empty() => format!("{out}.current"),
                _ => {
                    let call = call.map(|a| format!("({})", a.join(", "))).unwrap_or_default();
                    format!("{out}.{}{generics}{call}", camel(&name))
                }
            };
        }
    }

    /// `::<T, U>` → `<T, U>`.
    fn turbofish(&mut self) -> Option<String> {
        if !(self.is("::") && matches!(self.toks.get(self.at + 1), Some(Tok::Punct("<")))) {
            return Some(String::new());
        }
        self.at += 2;
        let mut depth = 1;
        let mut text = String::new();
        while depth > 0 {
            let t = self.peek()?.clone();
            self.at += 1;
            match t {
                Tok::Punct("<") => depth += 1,
                Tok::Punct(">") => depth -= 1,
                _ => {}
            }
            if depth > 0 {
                match t {
                    Tok::Ident(w) => text.push_str(&self.names.ty(&w).unwrap_or(w)),
                    Tok::Punct(",") => text.push_str(", "),
                    Tok::Punct(p) => text.push_str(p),
                    Tok::Number(n) | Tok::Str(n) => text.push_str(&n),
                }
            }
        }
        Some(format!("<{text}>"))
    }

    fn primary(&mut self) -> Option<String> {
        match self.peek()?.clone() {
            Tok::Number(n) => {
                self.at += 1;
                Some(literal(&n))
            }
            Tok::Str(s) => {
                self.at += 1;
                Some(s)
            }
            Tok::Punct("(") => {
                self.at += 1;
                let items = self.args(")")?;
                match items.len() {
                    0 => Some("Unit".to_string()),
                    1 => Some(items.into_iter().next()?),
                    2 => Some(format!("{} to {}", items[0], items[1])),
                    _ => None,
                }
            }
            Tok::Punct("|") | Tok::Punct("||") => self.closure(),
            Tok::Punct("{") => {
                self.at += 1;
                if self.eat("}") {
                    return Some(String::new());
                }
                let e = self.expr()?;
                self.eat("}").then_some(e)
            }
            // (`self.x`: Kotlin's `x`, the receiver implied)
            Tok::Ident(w) if w == "self" && matches!(self.toks.get(self.at + 1), Some(Tok::Punct("."))) => {
                self.at += 2;
                self.primary()
            }
            Tok::Ident(w) if w == "move" => {
                self.at += 1;
                self.closure()
            }
            Tok::Ident(w) if w == "true" || w == "false" => {
                self.at += 1;
                Some(w)
            }
            Tok::Ident(w) if w == "vec" && matches!(self.toks.get(self.at + 1), Some(Tok::Punct("!"))) => {
                self.at += 2;
                let close = if self.eat("[") {
                    "]"
                } else if self.eat("(") {
                    ")"
                } else {
                    return None;
                };
                let items = self.args(close)?;
                Some(if items.is_empty() { "emptyList()".to_string() } else { format!("listOf({})", items.join(", ")) })
            }
            Tok::Punct("::") | Tok::Ident(_) => self.path(),
            _ => None,
        }
    }

    fn closure(&mut self) -> Option<String> {
        let mut params = Vec::new();
        if !self.eat("||") {
            if !self.eat("|") {
                return None;
            }
            while !self.eat("|") {
                self.eat("&");
                self.eat_ident("mut");
                let Tok::Ident(p) = self.peek()?.clone() else { return None };
                self.at += 1;
                // (a parameter's type: Kotlin's lambda takes it as the parameter's)
                if self.eat(":") {
                    let mut depth = 0;
                    while let Some(t) = self.peek() {
                        match t {
                            Tok::Punct("<" | "(") => depth += 1,
                            Tok::Punct(">" | ")") => depth -= 1,
                            Tok::Punct("," | "|") if depth == 0 => break,
                            _ => {}
                        }
                        self.at += 1;
                    }
                }
                params.push(if p == "_" { p } else { camel(&p) });
                self.eat(",");
            }
        }
        let body = self.expr()?;
        let body = body.trim();
        Some(match (params.is_empty(), body.is_empty()) {
            (true, true) => "{}".to_string(),
            (true, false) => format!("{{ {body} }}"),
            (false, true) => format!("{{ {} -> }}", params.join(", ")),
            (false, false) => format!("{{ {} -> {body} }}", params.join(", ")),
        })
    }

    fn path(&mut self) -> Option<String> {
        self.eat("::");
        let mut segs = vec![self.ident()?];
        let mut generics = String::new();
        loop {
            if self.is("::") && matches!(self.toks.get(self.at + 1), Some(Tok::Punct("<"))) {
                generics = self.turbofish()?;
                continue;
            }
            if !self.eat("::") {
                break;
            }
            segs.push(self.ident()?);
        }
        let call = if self.eat("(") { Some(self.args(")")?) } else { None };
        Some(self.resolve(segs, &generics, call))
    }

    /// A path (and its call's arguments) as Kotlin's.
    fn resolve(&self, mut segs: Vec<String>, generics: &str, call: Option<Vec<String>>) -> String {
        let args = |a: &Option<Vec<String>>| a.as_ref().map(|a| format!("({})", a.join(", "))).unwrap_or_default();
        if let Some(k) = special(&segs, &call) {
            return k;
        }
        // (a module's path left out: Kotlin imports the name)
        let upper = |s: &str| s.starts_with(|c: char| c.is_uppercase());
        if let Some(first) = segs.iter().position(|s| upper(s)) {
            segs.drain(..first);
        } else if segs.len() > 1 {
            segs.drain(..segs.len() - 1);
        }
        if let Some(k) = special(&segs, &call) {
            return k;
        }
        let ty = |s: &str| self.names.ty(s).unwrap_or_else(|| s.to_string());
        if let [name] = segs.as_slice() {
            let kotlin = match upper(name) {
                true => self.names.item("", name).or_else(|| self.names.ty(name)).unwrap_or_else(|| name.clone()),
                false => self.names.item("", name).unwrap_or_else(|| camel(name)),
            };
            return format!("{kotlin}{generics}{}", args(&call));
        }
        let last = segs.pop().unwrap_or_default();
        let owner = segs.pop().unwrap_or_default();
        let mut prefix: Vec<String> = segs.iter().map(|s| ty(s)).collect();
        let owner_k = ty(&owner);
        let named = match self.names.item(&owner, &last) {
            // (Kotlin's constructor of the type, or a name qualified by it: `PaddingValues::all` is `PaddingValues(…)`,
            // `PaddingValues::absolute` `PaddingValues.Absolute(…)`)
            Some(k) if k == owner_k || k.starts_with(&format!("{owner_k}.")) => k,
            Some(k) => format!("{owner_k}.{k}"),
            None if (last == "new" || last == "default") && call.is_some() => owner_k,
            None if upper(&last) => format!("{owner_k}.{last}"),
            None => format!("{owner_k}.{}", camel(&last)),
        };
        prefix.push(named);
        format!("{}{generics}{}", prefix.join("."), args(&call))
    }
}

/// The paths of Rust's own that Kotlin writes otherwise (`None`, `Some(x)`, `Dp(8.0)`, `usize::MAX`…).
fn special(segs: &[String], call: &Option<Vec<String>>) -> Option<String> {
    let joined: Vec<&str> = segs.iter().map(String::as_str).collect();
    Some(match (joined.as_slice(), call) {
        (["None"], None) => "null".to_string(),
        (["Some"] | ["Rc" | "Arc" | "Box", "new"], Some(a)) if a.len() == 1 => a[0].clone(),
        (["Dp"], Some(a)) if a.len() == 1 && a[0].trim_end_matches('f').parse::<f64>().is_ok() => {
            format!("{}.dp", whole(&a[0]))
        }
        (["Vec" | "VecDeque", "new" | "default"], Some(a)) if a.is_empty() => "emptyList()".to_string(),
        (["String", "new" | "default"], Some(a)) if a.is_empty() => "\"\"".to_string(),
        (["usize" | "i32" | "u32", "MAX"], None) => "Int.MAX_VALUE".to_string(),
        (["usize" | "i32" | "u32", "MIN"], None) => "Int.MIN_VALUE".to_string(),
        (["i64" | "u64" | "isize", "MAX"], None) => "Long.MAX_VALUE".to_string(),
        (["f32", "NAN"], None) => "Float.NaN".to_string(),
        (["f32", "INFINITY"], None) => "Float.POSITIVE_INFINITY".to_string(),
        (["f32", "NEG_INFINITY"], None) => "Float.NEGATIVE_INFINITY".to_string(),
        (["f32", "MAX"], None) => "Float.MAX_VALUE".to_string(),
        _ => return None,
    })
}

/// An expression's text with only its paths and names translated (`self.` left out, `::` → `.`, names in camelCase,
/// a turbofish's types Kotlin's): what [`expr`] writes of what it doesn't parse.
fn loose(d: &str, names: &dyn Names) -> String {
    let d = d.strip_prefix("self.").unwrap_or(d).replace("::<", "<").replace("::", ".");
    let mut out = String::new();
    let mut word = String::new();
    let mut in_string = false;
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            let w = match word.as_str() {
                "f32" => "Float".to_string(),
                "f64" => "Double".to_string(),
                "i32" | "usize" => "Int".to_string(),
                "None" => "null".to_string(),
                w if w.starts_with(|c: char| c.is_uppercase()) => names.ty(w).unwrap_or_else(|| w.to_string()),
                w if w.chars().all(|c| c == '_') => w.to_string(),
                w => camel(w),
            };
            out.push_str(&w);
            word.clear();
        }
    };
    for c in d.chars() {
        if in_string {
            out.push(c);
            in_string = c != '"';
        } else if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            in_string = c == '"';
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// A Rust expression (a `#[default(…)]`'s) as Kotlin writes it (the module's rules); `ty`: the Rust type it is of
/// (a `Float`'s literal gets its `f`: `0.5` of an `f32` is `0.5f`, `1.0` `1f`).
pub fn expr(rust: &str, ty: &str, names: &dyn Names) -> String {
    let d = rust.trim();
    let float = ty.trim() == "f32";
    if d.parse::<f64>().is_ok() {
        let n = d.strip_suffix(".0").unwrap_or(d);
        return if float { format!("{n}f") } else { n.to_string() };
    }
    let parsed = tokenize(d).and_then(|toks| {
        let mut p = Parser { toks, at: 0, names };
        let e = p.expr()?;
        (p.at == p.toks.len()).then_some(e)
    });
    parsed.unwrap_or_else(|| loose(d, names))
}

// ---- Documentation -----------------------------------------------------------------------------------------------

/// A parameter of the item a documentation is of.
#[derive(Clone, Copy, Debug)]
pub struct Param<'a> {
    /// Its Rust name.
    pub rust: &'a str,
    /// Its Kotlin name.
    pub kotlin: &'a str,
    /// Its Rust type (`Option<Option<…>>` tells what `None` means).
    pub ty: &'a str,
}

/// An item's documentation as a Kotlin reader reads it ([`doc`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doc {
    /// Its text, Markdown (empty: nothing left of it for Kotlin).
    pub text: String,
    /// The parameters it describes, each by its Kotlin name, in the parameters' order.
    pub params: Vec<(String, String)>,
}

/// What a code span or a link is translated with: the item's parameters, the one named last.
struct Spans<'a> {
    params: &'a [Param<'a>],
    names: &'a dyn Names,
    last: Option<Param<'a>>,
}

impl Spans<'_> {
    fn param(&self, name: &str) -> Option<Param<'_>> {
        self.params.iter().find(|p| p.rust == name).copied()
    }

    /// A code span's content as Kotlin's: `Some(text)` written in backticks, `Err(text)` written as prose.
    fn code(&mut self, code: &str) -> Result<String, String> {
        let code = code.trim();
        if let Some(p) = self.params.iter().find(|p| p.rust == code).copied() {
            self.last = Some(p);
            return Ok(p.kotlin.to_string());
        }
        let double = self.last.is_some_and(|p| {
            let t = p.ty.trim();
            t.strip_prefix("Option<").is_some_and(|inner| inner.trim_start().starts_with("Option<"))
        });
        match code {
            "None" if double => return Err("left out".to_string()),
            "Some(None)" if double => return Ok("null".to_string()),
            _ => {}
        }
        // (a name or an expression; a sentence in backticks, a type's text with spaces, kept)
        let rusty = !code.is_empty()
            && !code.contains(['`', '\n'])
            && (code.contains("::")
                || code.contains('(')
                || code.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.'));
        if !rusty {
            return Ok(code.to_string());
        }
        Ok(expr(code, "", self.names))
    }

    /// An intra-doc link's target (`LazyListScope`, `crate::lazy::LazyListScope`, `Self::new`, `fn@x`) as its
    /// Kotlin name.
    fn target(&self, target: &str) -> String {
        let t = target.trim().trim_matches('`');
        let t = t.split_once('@').map_or(t, |(_, rest)| rest);
        let t = t.trim_end_matches("()").trim_end_matches('!');
        if let Some(p) = self.param(t) {
            return p.kotlin.to_string();
        }
        expr(t, "", self.names)
    }

    /// A paragraph's text (several lines) with its code spans and links translated.
    fn inline(&mut self, text: &str) -> String {
        let mut out = String::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        let rest = |i: usize| chars[i..].iter().collect::<String>();
        while i < chars.len() {
            let c = chars[i];
            if c == '`' {
                // (a code span: its backticks' run closes it)
                let ticks = chars[i..].iter().take_while(|c| **c == '`').count();
                let open = "`".repeat(ticks);
                let after: String = rest(i + ticks);
                if let Some(end) = after.find(&open) {
                    let code: String = after[..end].to_string();
                    match self.code(&code) {
                        Ok(k) => out.push_str(&format!("{open}{k}{open}")),
                        Err(prose) => out.push_str(&prose),
                    }
                    i += ticks + code.chars().count() + ticks;
                    continue;
                }
                out.push_str(&open);
                i += ticks;
                continue;
            }
            if c == '['
                && let Some((written, used)) = self.link(&rest(i))
            {
                out.push_str(&written);
                i += used;
                continue;
            }
            out.push(c);
            i += 1;
        }
        out
    }

    /// A link at the start of `s` (`[…]`, `[…](…)`, `[…][…]`): what it is written as, and how many characters it
    /// took; none where `s` doesn't start with one.
    fn link(&mut self, s: &str) -> Option<(String, usize)> {
        let close = matching(s, '[', ']')?;
        let label = &s[1..close];
        let after = &s[close + 1..];
        let (target, used) = if after.starts_with('(') {
            let end = matching(after, '(', ')')?;
            (Some(&after[1..end]), close + 1 + end + 1)
        } else if after.starts_with('[') {
            let end = matching(after, '[', ']')?;
            (Some(&after[1..end]), close + 1 + end + 1)
        } else {
            (None, close + 1)
        };
        let count = |n: usize| s[..n].chars().count();
        let code = label.strip_prefix('`').and_then(|l| l.strip_suffix('`'));
        match (code, target) {
            // (a web page: the link kept, its label's spans translated)
            (_, Some(t)) if t.starts_with("http://") || t.starts_with("https://") => {
                Some((format!("[{}]({t})", self.inline(label)), count(used)))
            }
            (Some(code), Some(_)) => {
                let k = self.target(code);
                Some((format!("`{k}`"), count(used)))
            }
            (Some(code), None) => Some((format!("`{}`", self.target(code)), count(used))),
            (None, Some(_)) => Some((self.inline(label), count(used))),
            // (`[Name]`, `[path::Name]`: rustdoc's link without backticks; anything else is text)
            (None, None)
                if !label.is_empty()
                    && label.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')
                    && (label.starts_with(|c: char| c.is_uppercase()) || label.contains("::")) =>
            {
                Some((format!("`{}`", self.target(label)), count(used)))
            }
            (None, None) => None,
        }
    }
}

/// The byte offset of the bracket closing the one `s` starts with (`open`), code spans skipped.
fn matching(s: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    let mut in_code = false;
    for (i, c) in s.char_indices() {
        match c {
            '`' => in_code = !in_code,
            _ if in_code => {}
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            '\n' if open == '(' => return None,
            _ => {}
        }
    }
    None
}

/// A block of a documentation: a paragraph (its lines), a heading (its level and text), a code block (its fence's
/// info and lines).
#[derive(Debug)]
enum Block {
    Para(Vec<String>),
    Heading(usize, String),
    Code(String, Vec<String>),
}

fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut code: Option<(String, String, Vec<String>)> = None;
    let flush = |para: &mut Vec<String>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Para(std::mem::take(para)));
        }
    };
    for line in text.lines() {
        if let Some((fence, _, lines)) = &mut code {
            if line.trim_start().starts_with(fence.as_str()) {
                let (_, info, lines) = code.take().unwrap_or_default();
                out.push(Block::Code(info, lines));
            } else {
                lines.push(line.to_string());
            }
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            flush(&mut para, &mut out);
            let fence: String = trimmed.chars().take_while(|c| *c == '`' || *c == '~').collect();
            let info = trimmed[fence.len()..].trim().to_string();
            code = Some((fence, info, Vec::new()));
        } else if trimmed.is_empty() {
            flush(&mut para, &mut out);
        } else if let Some(h) = trimmed.strip_prefix('#')
            && para.is_empty()
        {
            let level = 1 + h.chars().take_while(|c| *c == '#').count();
            let title = h.trim_start_matches('#');
            if title.starts_with(' ') {
                out.push(Block::Heading(level, title.trim().to_string()));
            } else {
                para.push(line.to_string());
            }
        } else {
            para.push(line.to_string());
        }
    }
    flush(&mut para, &mut out);
    if let Some((_, info, lines)) = code {
        out.push(Block::Code(info, lines));
    }
    out
}

/// Whether a code block's info string is Rust's (rustdoc's default language).
fn rust_block(info: &str) -> bool {
    let words: Vec<&str> = info.split([',', ' ']).map(str::trim).filter(|w| !w.is_empty()).collect();
    words.is_empty()
        || words.iter().all(|w| {
            ["rust", "no_run", "ignore", "should_panic", "compile_fail", "test_harness"].contains(w)
                || w.starts_with("edition")
        })
}

/// Whether a doc line is the ``Kotlin: `…` `` line (the generator's: the Kotlin signature or name).
fn kotlin_line(line: &str) -> bool {
    line.trim().strip_prefix("Kotlin: `").is_some_and(|rest| rest.ends_with('`'))
}

/// The clauses of a paragraph's text: split at top-level `;` and at sentences' ends (`. ` after a word), outside
/// parentheses, brackets and code spans.
fn clauses(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut in_code = false;
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        match c {
            '`' => in_code = !in_code,
            _ if in_code => {}
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ';' if depth == 0 => out.push(std::mem::take(&mut cur)),
            '.' if depth == 0 && chars.get(i + 1).is_none_or(|n| n.is_whitespace()) => {
                out.push(std::mem::take(&mut cur));
            }
            _ => {}
        }
    }
    out.push(cur);
    out.into_iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()
}

/// A paragraph's lines as one line each of its list items has (or one line): the sources' wrapping undone, which an
/// editor showing a line break where Markdown has a space would keep.
fn unwrap(lines: &[String]) -> String {
    let item = |l: &str| {
        let t = l.trim_start();
        t.starts_with("- ")
            || t.starts_with("* ")
            || t.starts_with("+ ")
            || t.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            out.push(if item(l) { '\n' } else { ' ' });
        }
        out.push_str(if item(l) || i == 0 { l.trim_end() } else { l.trim() });
    }
    out
}

/// An item's documentation (rustdoc's Markdown, as its `///` lines say it) as a Kotlin reader reads it, its
/// parameters' descriptions apart (the module's rules).
pub fn doc(raw: &str, params: &[Param<'_>], names: &dyn Names) -> Doc {
    // (the lines as rustdoc reads them: one leading space left out, the doc line of the signature too)
    let lines: Vec<&str> = raw.lines().filter(|l| !kotlin_line(l)).collect();
    let indent = lines.iter().all(|l| l.is_empty() || l.starts_with(' '));
    let text: String =
        lines.iter().map(|l| if indent { l.strip_prefix(' ').unwrap_or(l) } else { l }).collect::<Vec<_>>().join("\n");
    let mut kept: Vec<Block> = Vec::new();
    let mut skip_level: Option<usize> = None;
    for b in blocks(&text) {
        if let (Some(level), Block::Heading(l, _)) = (skip_level, &b)
            && *l <= level
        {
            skip_level = None;
        }
        if skip_level.is_some() {
            continue;
        }
        match b {
            Block::Heading(level, title) if title == "Safety" => skip_level = Some(level),
            Block::Code(info, _) if rust_block(&info) => {
                // (the paragraph introducing it goes with it)
                if matches!(kept.last(), Some(Block::Para(p)) if p.last().is_some_and(|l| l.trim_end().ends_with(':')))
                {
                    kept.pop();
                }
            }
            Block::Para(p) if p.iter().all(|l| l.trim_start().starts_with('[') && l.contains("]:")) => {}
            b => kept.push(b),
        }
    }
    // (a heading with nothing under it left out)
    // (from the end: a heading emptied by the one after it being left out is seen after it)
    let mut i = kept.len();
    while i > 0 {
        i -= 1;
        let empty = match (&kept[i], kept.get(i + 1)) {
            (Block::Heading(..), None) => true,
            (Block::Heading(l, _), Some(Block::Heading(m, _))) => m <= l,
            _ => false,
        };
        if empty {
            kept.remove(i);
        }
    }
    let mut spans = Spans { params, names, last: None };
    let mut parts: Vec<String> = Vec::new();
    let mut described: Vec<(usize, String, String)> = Vec::new();
    for b in &kept {
        match b {
            Block::Para(lines) => {
                let joined = unwrap(lines);
                for clause in clauses(&joined.replace('\n', " ")) {
                    let Some(rest) = clause.strip_prefix('`') else { continue };
                    let Some((name, tail)) = rest.split_once('`') else { continue };
                    let Some(n) = params.iter().position(|p| p.rust == name) else { continue };
                    let others =
                        params.iter().enumerate().any(|(m, p)| m != n && tail.contains(&format!("`{}`", p.rust)));
                    let tail = tail.trim().trim_end_matches(['.', ';']).trim();
                    if others || tail.is_empty() || described.iter().any(|(m, _, _)| *m == n) {
                        continue;
                    }
                    let mut s = Spans { params, names, last: Some(params[n]) };
                    described.push((n, params[n].kotlin.to_string(), s.inline(tail)));
                }
                parts.push(spans.inline(&joined));
            }
            Block::Heading(_, title) => parts.push(format!("**{}**", spans.inline(title))),
            Block::Code(info, lines) => parts.push(format!("```{info}\n{}\n```", lines.join("\n"))),
        }
    }
    described.sort_by_key(|(n, _, _)| *n);
    Doc { text: parts.join("\n\n"), params: described.into_iter().map(|(_, k, t)| (k, t)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Index;

    impl Names for Index {
        fn item(&self, owner: &str, rust: &str) -> Option<String> {
            match (owner, rust) {
                ("PaddingValues", "all") => Some("PaddingValues".into()),
                ("PaddingValues", "absolute") => Some("PaddingValues.Absolute".into()),
                ("", "remember_overscroll_effect") => Some("rememberOverscrollEffect".into()),
                ("Lifecycle", "Resumed") => Some("RESUMED".into()),
                _ => None,
            }
        }

        fn ty(&self, rust: &str) -> Option<String> {
            (rust == "VerticalArrangement").then(|| "Arrangement.Vertical".into())
        }
    }

    #[test]
    fn names_as_the_generator_writes_them() {
        assert_eq!(camel("join_to_string"), "joinToString");
        assert_eq!(camel("draggable2d"), "draggable2D");
        assert_eq!(camel("is_1d"), "is1d");
        assert_eq!(camel("Color"), "Color");
        assert_eq!(camel("r#type"), "type");
        assert_eq!(camel("_private"), "private");
    }

    #[test]
    fn defaults_as_kotlins() {
        let e = |r: &str, ty: &str| expr(r, ty, &NoNames);
        assert_eq!(e("None", "Option<Color>"), "null");
        assert_eq!(e("Color::Unspecified", "Color"), "Color.Unspecified");
        assert_eq!(e("Modifier", "Modifier"), "Modifier");
        assert_eq!(e("Dp(8.0)", "Dp"), "8.dp");
        assert_eq!(e("Dp(0.5)", "Dp"), "0.5.dp");
        assert_eq!(e("0.dp()", "Dp"), "0.dp");
        assert_eq!(e("|| { }", "impl Fn()"), "{}");
        assert_eq!(e("|| true", "impl Fn() -> bool"), "{ true }");
        assert_eq!(e("|_, value| value.len()", ""), "{ _, value -> value.len() }");
        assert_eq!(e("1.0", "f32"), "1f");
        assert_eq!(e("0.5", "f32"), "0.5f");
        assert_eq!(e("1", "usize"), "1");
        assert_eq!(e("usize::MAX", "usize"), "Int.MAX_VALUE");
        assert_eq!(e("DialogProperties::default()", "DialogProperties"), "DialogProperties()");
        assert_eq!(e("Arc::new(RectangleShape)", "Arc<dyn Shape>"), "RectangleShape");
        assert_eq!(e("LocalTextStyle.current()", "TextStyle"), "LocalTextStyle.current");
        assert_eq!(e("AlertDialogDefaults::TonalElevation", "Dp"), "AlertDialogDefaults.TonalElevation");
        assert_eq!(e("SearchBarDefaults::input_field_shape()", "Shape"), "SearchBarDefaults.inputFieldShape()");
        assert_eq!(e("ButtonDefaults.button_colors()", "ButtonColors"), "ButtonDefaults.buttonColors()");
        assert_eq!(e("String::new()", "String"), "\"\"");
        assert_eq!(e("Vec::new()", "Vec<T>"), "emptyList()");
        assert_eq!(e("vec![1, 2]", "Vec<i32>"), "listOf(1, 2)");
        assert_eq!(e("Some(Color::Red)", "Option<Color>"), "Color.Red");
        assert_eq!(e("kompoz_graphics::Dp(0.0)", "Dp"), "0.dp");
        assert_eq!(e("0.5f32", ""), "0.5f");
        assert_eq!(
            e("PaddingValues::new(Dp(0.0), Dp(0.0), Dp(0.0), Dp(0.0))", "PaddingValues"),
            "PaddingValues(0.dp, 0.dp, 0.dp, 0.dp)"
        );
        // (the index's names: a constructor, a qualified name, a type's)
        let i = |r: &str| expr(r, "", &Index);
        assert_eq!(i("PaddingValues::all(Dp(0.0))"), "PaddingValues(0.dp)");
        assert_eq!(i("PaddingValues::absolute(Dp(1.0))"), "PaddingValues.Absolute(1.dp)");
        assert_eq!(i("remember_overscroll_effect()"), "rememberOverscrollEffect()");
        assert_eq!(i("Lifecycle::Resumed"), "Lifecycle.RESUMED");
        assert_eq!(i("VerticalArrangement::top()"), "Arrangement.Vertical.top()");
        // (what doesn't parse: its paths and names)
        assert_eq!(i("match x { _ => a_b }"), "match x { _ => aB }");
    }

    fn params() -> Vec<Param<'static>> {
        vec![
            Param { rust: "state", kotlin: "state", ty: "Option<LazyListState>" },
            Param { rust: "content_padding", kotlin: "contentPadding", ty: "PaddingValues" },
            Param { rust: "reverse_layout", kotlin: "reverseLayout", ty: "bool" },
            Param { rust: "vertical_arrangement", kotlin: "verticalArrangement", ty: "Option<VerticalArrangement>" },
            Param { rust: "horizontal_alignment", kotlin: "horizontalAlignment", ty: "HorizontalAlignment" },
            Param {
                rust: "overscroll_effect",
                kotlin: "overscrollEffect",
                ty: "Option<Option<Rc<dyn OverscrollEffect>>>",
            },
        ]
    }

    #[test]
    fn a_documentation_as_a_kotlin_reader_reads_it() {
        let raw = " A vertically scrolling list (Compose's `LazyColumn`): its `content` block adds the items\n \
                   ([`LazyListScope`]). `state` (remembered by default) scrolls it; `content_padding` pads the content;\n \
                   `vertical_arrangement` puts the items along, `horizontal_alignment` across; `overscroll_effect`\n \
                   (`None`: `remember_overscroll_effect()`; `Some(None)`: none).\n \
                   Kotlin: `LazyColumn(state: LazyListState = rememberLazyListState())`\n\n \
                   # Examples\n\n For example:\n\n ```\n LazyColumn(Modifier, None, …);\n ```\n\n \
                   # Safety\n\n Rust's only.\n\n # Panics\n\n When `reverse_layout` is [`Self::new`]'s.\n\n \
                   See [the guide](https://kompozr.dev/guide) and [the scope][LazyListScope].\n\n \
                   [LazyListScope]: crate::lazy::LazyListScope";
        let d = doc(raw, &params(), &Index);
        assert_eq!(
            d.text,
            "A vertically scrolling list (Compose's `LazyColumn`): its `content` block adds the items \
             (`LazyListScope`). `state` (remembered by default) scrolls it; `contentPadding` pads the content; \
             `verticalArrangement` puts the items along, `horizontalAlignment` across; `overscrollEffect` \
             (left out: `rememberOverscrollEffect()`; `null`: none).\n\n\
             **Panics**\n\n\
             When `reverseLayout` is `Self.new`'s.\n\n\
             See [the guide](https://kompozr.dev/guide) and the scope."
        );
        assert_eq!(
            d.params,
            [
                ("state".to_string(), "(remembered by default) scrolls it".to_string()),
                ("contentPadding".to_string(), "pads the content".to_string()),
                ("overscrollEffect".to_string(), "(left out: `rememberOverscrollEffect()`; `null`: none)".to_string()),
            ]
        );
        // (`None` of a plain option is `null`)
        let d = doc(" `state` (`None`: its own).", &params(), &Index);
        assert_eq!(d.text, "`state` (`null`: its own).");
        // (nothing left for Kotlin)
        assert_eq!(doc(" ```\n x();\n ```", &[], &NoNames).text, "");
        assert_eq!(doc(" ```kotlin\n Text(\"a\")\n ```", &[], &NoNames).text, "```kotlin\nText(\"a\")\n```");
        // (a list's items keep their lines, a wrapped item's continuation joined)
        assert_eq!(
            doc(" Either:\n - one,\n   wrapped;\n - two.", &[], &NoNames).text,
            "Either:\n- one, wrapped;\n- two."
        );
    }
}
