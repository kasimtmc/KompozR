//! The API's items as Kotlin declares them: their signatures with Kotlin's types and defaults (`fun Text(text: String,
//! modifier: Modifier = Modifier, …)`) for hovers, completion details and signature help. The API index has Rust's
//! types (`impl Into<String>`, `Option<Rc<dyn Fn()>>`, `f32`) and defaults (`Color::Unspecified`, `None`): written
//! here the way Kotlin's declaration of the item would write them (`String`, `(() -> Unit)?`, `Float`;
//! `Color.Unspecified`, `null`), the parameters' Kotlin names as the index has them.

use crate::doc::Doc;
use crate::json::Json;
use kompoz_kotlin::analysis::{DeclKind, Target};
use kompoz_kotlin::index::{self, Item, Kind, LambdaKind, Param};
use std::ops::Range;

// ---- Rust's types as Kotlin's ----------------------------------------------------------------------------------

/// A Kotlin type made of a Rust one: its text, whether it is a function type (parenthesized where it is made
/// nullable), whether it is nullable.
#[derive(Clone, Debug)]
struct Kt {
    text: String,
    func: bool,
    nullable: bool,
}

impl Kt {
    fn plain(text: impl Into<String>) -> Kt {
        Kt { text: text.into(), func: false, nullable: false }
    }

    fn nullable(self) -> Kt {
        if self.nullable {
            return self;
        }
        let text = if self.func { format!("({})?", self.text) } else { format!("{}?", self.text) };
        Kt { text, func: false, nullable: true }
    }
}

/// The tokens of a Rust type's text: names (with `'lifetimes`), `::`, `->`, and single punctuation.
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        if c.is_whitespace() {
            i += 1;
        } else if c.is_alphanumeric() || c == '_' || c == '\'' || !c.is_ascii() {
            let start = i;
            i += 1;
            while i < b.len() && ((b[i] as char).is_alphanumeric() || b[i] == b'_' || !b[i].is_ascii()) {
                i += 1;
            }
            out.push(s[start..i].to_string());
        } else if s[i..].starts_with("::") || s[i..].starts_with("->") {
            out.push(s[i..i + 2].to_string());
            i += 2;
        } else {
            out.push(c.to_string());
            i += 1;
        }
    }
    out
}

/// A Rust type parsed and written as Kotlin's.
struct TypeParser<'a> {
    toks: Vec<String>,
    at: usize,
    /// What `Self` is (a method's owner, Kotlin's name).
    this: &'a str,
    /// (stage 20) The crate whose item's types these are (empty: unknown): its own type of a Rust name another crate
    /// has too is its Kotlin name (the UI's `Posture`, `UiMediaScope.Posture`).
    krate: &'a str,
}

/// Bounds of an `impl`/`dyn` type that say nothing in Kotlin.
const MARKER_BOUNDS: &[&str] = &["Send", "Sync", "Unpin", "Clone", "Copy", "Sized", "Debug", "PartialEq", "Eq", "Hash"];

impl TypeParser<'_> {
    fn peek(&self) -> &str {
        self.toks.get(self.at).map_or("", String::as_str)
    }

    fn eat(&mut self, t: &str) -> bool {
        if self.peek() == t {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn next(&mut self) -> String {
        let t = self.peek().to_string();
        self.at += 1;
        t
    }

    fn ty(&mut self) -> Kt {
        match self.peek() {
            "&" => {
                self.at += 1;
                if self.peek().starts_with('\'') {
                    self.at += 1;
                }
                self.eat("mut");
                self.ty()
            }
            "*" => {
                self.at += 1;
                if !self.eat("const") {
                    self.eat("mut");
                }
                self.ty()
            }
            "impl" | "dyn" => {
                self.at += 1;
                self.bounds()
            }
            "(" => {
                self.at += 1;
                let items = self.list(")");
                match items.len() {
                    0 => Kt::plain("Unit"),
                    1 => items.into_iter().next().unwrap_or_else(|| Kt::plain("Unit")),
                    2 => Kt::plain(format!("Pair<{}, {}>", items[0].text, items[1].text)),
                    3 => Kt::plain(format!("Triple<{}, {}, {}>", items[0].text, items[1].text, items[2].text)),
                    _ => Kt::plain(format!("({})", join(&items))),
                }
            }
            "[" => {
                self.at += 1;
                let start = self.at;
                let elem = self.ty();
                let raw = self.toks[start..self.at].concat();
                // (an array's length)
                if self.eat(";") {
                    while !self.peek().is_empty() && self.peek() != "]" {
                        self.at += 1;
                    }
                }
                self.eat("]");
                sequence(&raw, elem)
            }
            "fn" => {
                self.at += 1;
                self.function()
            }
            "_" => {
                self.at += 1;
                Kt::plain("Any")
            }
            "" => Kt::plain("Unit"),
            _ => self.path(),
        }
    }

    /// Types up to `close` (eaten), comma-separated.
    fn list(&mut self, close: &str) -> Vec<Kt> {
        let mut items = Vec::new();
        while !self.peek().is_empty() && !self.eat(close) {
            items.push(self.ty());
            if !self.eat(",") {
                self.eat(close);
                break;
            }
        }
        items
    }

    /// `(inputs) -> output` after `fn` or an `Fn` trait's name.
    fn function(&mut self) -> Kt {
        let inputs = if self.eat("(") { self.list(")") } else { Vec::new() };
        let output = if self.eat("->") { self.ty() } else { Kt::plain("Unit") };
        Kt { text: format!("({}) -> {}", join(&inputs), output.text), func: true, nullable: false }
    }

    /// `impl`/`dyn` bounds: the first saying something (an `Fn` trait as a function type, `Into<T>` as `T`, …).
    fn bounds(&mut self) -> Kt {
        let mut found: Option<Kt> = None;
        loop {
            if self.eat("?") {
                self.next();
            } else if self.peek().starts_with('\'') {
                self.at += 1;
            } else if self.eat("(") {
                let k = self.bounds();
                self.eat(")");
                found.get_or_insert(k);
            } else if !self.peek().is_empty() {
                let name = self.peek().to_string();
                let k = if ["Fn", "FnMut", "FnOnce"].contains(&name.as_str()) {
                    self.at += 1;
                    self.function()
                } else {
                    self.path()
                };
                if !MARKER_BOUNDS.contains(&name.as_str()) {
                    found.get_or_insert(k);
                }
            }
            if !self.eat("+") {
                break;
            }
        }
        found.unwrap_or_else(|| Kt::plain("Any"))
    }

    /// A path type, by its last segment's name and its generic arguments.
    fn path(&mut self) -> Kt {
        self.eat("::");
        let mut segs: Vec<(String, Vec<Kt>, Vec<String>)> = Vec::new();
        loop {
            let name = self.next();
            let (mut args, mut raw) = (Vec::new(), Vec::new());
            if self.peek() == "<" || (self.peek() == "::" && self.toks.get(self.at + 1).is_some_and(|t| t == "<")) {
                self.eat("::");
                self.at += 1;
                while !self.peek().is_empty() && !self.eat(">") {
                    if self.peek().starts_with('\'') {
                        self.at += 1;
                    } else if self.toks.get(self.at + 1).is_some_and(|t| t == "=") {
                        // (an associated type's binding: `Item = T`, `Output = T`)
                        self.at += 2;
                        let start = self.at;
                        args.push(self.ty());
                        raw.push(self.toks[start..self.at].concat());
                    } else {
                        let start = self.at;
                        args.push(self.ty());
                        raw.push(self.toks[start..self.at].concat());
                    }
                    self.eat(",");
                }
            }
            segs.push((name, args, raw));
            if !self.eat("::") {
                break;
            }
        }
        let (name, args, raw) = segs.pop().unwrap_or_default();
        // (`Self::Item`, `T::Output`: an associated type, unknown here)
        if !segs.is_empty() && segs.iter().all(|(n, _, _)| n == "Self" || n.len() == 1) {
            return Kt::plain("T");
        }
        let first = || args.first().cloned().unwrap_or_else(|| Kt::plain("Any"));
        let arg = |i: usize| args.get(i).map_or("Any".to_string(), |a| a.text.clone());
        match name.as_str() {
            "f32" => Kt::plain("Float"),
            "f64" => Kt::plain("Double"),
            "i8" => Kt::plain("Byte"),
            "i16" => Kt::plain("Short"),
            "i32" | "usize" => Kt::plain("Int"),
            "i64" | "isize" | "i128" => Kt::plain("Long"),
            "u8" => Kt::plain("UByte"),
            "u16" => Kt::plain("UShort"),
            "u32" => Kt::plain("UInt"),
            "u64" | "u128" => Kt::plain("ULong"),
            "bool" => Kt::plain("Boolean"),
            "char" => Kt::plain("Char"),
            // (`BasicTextValue`: what `Text` takes, a `String` or an `AnnotatedString`, Kotlin's overloads)
            "str" | "String" | "Cow" | "OsStr" | "OsString" | "BasicTextValue" => Kt::plain("String"),
            "Self" => Kt::plain(if self.this.is_empty() { "Self" } else { self.this }),
            "Option" => first().nullable(),
            "Box" | "Rc" | "Arc" | "RefCell" | "Cell" | "Pin" | "Into" | "AsRef" | "Borrow" | "ToOwned" | "Mutex"
            | "RwLock" | "Weak" | "Future" | "IntoFuture" => first(),
            "Vec" | "VecDeque" | "SmallVec" => sequence(raw.first().map_or("", String::as_str), first()),
            "IntoIterator" | "Iterable" => Kt::plain(format!("Iterable<{}>", first().text)),
            "Iterator" | "DoubleEndedIterator" | "ExactSizeIterator" => {
                Kt::plain(format!("Iterator<{}>", first().text))
            }
            "HashMap" | "BTreeMap" | "IndexMap" => Kt::plain(format!("Map<{}, {}>", arg(0), arg(1))),
            "HashSet" | "BTreeSet" | "IndexSet" => Kt::plain(format!("Set<{}>", arg(0))),
            "Path" | "PathBuf" => Kt::plain("String"),
            "Duration" => Kt::plain("Duration"),
            _ => {
                // ((stage 20) one written by the standard library's path, `std::ops::Range`: Rust's own)
                let std = segs.first().is_some_and(|(n, _, _)| matches!(n.as_str(), "std" | "core" | "alloc"));
                let kotlin = if std {
                    name.as_str()
                } else if self.krate.is_empty() {
                    index::kotlin_type(&name)
                } else {
                    index::kotlin_type_in(&name, self.krate)
                };
                // (a type Kotlin names otherwise and doesn't declare generic — a generic alias's Kotlin name,
                // `HorizontalOrVerticalArrangement<A>`'s `Arrangement.HorizontalOrVertical` —: its arguments are
                // Rust's alone)
                if args.is_empty() || (kotlin != name && index::generics(&name).is_none()) {
                    Kt::plain(kotlin)
                } else {
                    Kt::plain(format!("{kotlin}<{}>", join(&args)))
                }
            }
        }
    }
}

/// A slice's or vector's Kotlin type: the primitive arrays (`ByteArray`, …) for bytes and numbers, else a list.
fn sequence(raw_elem: &str, elem: Kt) -> Kt {
    match raw_elem {
        "u8" | "i8" => Kt::plain("ByteArray"),
        "f32" => Kt::plain("FloatArray"),
        "f64" => Kt::plain("DoubleArray"),
        "i32" => Kt::plain("IntArray"),
        "i64" => Kt::plain("LongArray"),
        "bool" => Kt::plain("BooleanArray"),
        "char" => Kt::plain("CharArray"),
        _ => Kt::plain(format!("List<{}>", elem.text)),
    }
}

fn join(items: &[Kt]) -> String {
    items.iter().map(|k| k.text.as_str()).collect::<Vec<_>>().join(", ")
}

fn kt_of(rust: &str, this: &str, krate: &str) -> Kt {
    let mut p = TypeParser { toks: tokens(rust), at: 0, this, krate };
    let k = p.ty();
    if p.at < p.toks.len() { Kt::plain(rust) } else { k }
}

/// Kotlin's type of a Rust type (`Option<Rc<dyn Fn(Offset)>>` → `((Offset) -> Unit)?`, `impl Into<String>` →
/// `String`, `&[f32]` → `FloatArray`); `this`: what `Self` is.
pub fn kotlin_type(rust: &str, this: &str) -> String {
    kt_of(rust, this, "").text
}

/// (stage 20) [`kotlin_type`] of a type of an item of `krate` (its own types by their Kotlin names where another
/// crate has the Rust name too).
pub fn kotlin_type_in(rust: &str, this: &str, krate: &str) -> String {
    kt_of(rust, this, krate).text
}

/// A parameter's Kotlin type: its lambda's as Kotlin declares it (a receiver's `DrawScope.() -> Unit`, a suspending
/// one's `suspend`), else its type's.
pub fn param_type(p: &Param, this: &str) -> String {
    param_type_in(p, this, "")
}

/// (stage 20) [`param_type`] of a parameter of an item of `krate` ([`kotlin_type_in`]).
pub fn param_type_in(p: &Param, this: &str, krate: &str) -> String {
    let kotlin_type = |t: &str, this: &str| kotlin_type_in(t, this, krate);
    let Some(l) = p.lambda else { return kotlin_type(p.ty, this) };
    let nullable = p.ty.trim_start().starts_with("Option");
    let suspend = if l.suspend || l.kind == LambdaKind::Future { "suspend " } else { "" };
    let mut inputs: Vec<String> = l.inputs.iter().map(|t| kotlin_type(t, this)).collect();
    let receiver = if l.receiver.is_empty() {
        String::new()
    } else {
        if !inputs.is_empty() {
            inputs.remove(0);
        }
        format!("{}.", kotlin_type(l.receiver, this))
    };
    let output = if l.output.is_empty() { "Unit".to_string() } else { kotlin_type(l.output, this) };
    let text = format!("{suspend}{receiver}({}) -> {output}", inputs.join(", "));
    if nullable { format!("({text})?") } else { text }
}

// ---- Rust's defaults as Kotlin's -------------------------------------------------------------------------------

/// Kotlin's names of the API's items and types, as the index of the document's package has them: what a Rust
/// default is written with (kompoz-api-index's `kotlin_text`, the rule the documentation is written by too).
struct IndexNames;

impl kompoz_api_index::kotlin_text::Names for IndexNames {
    fn item(&self, owner: &str, rust: &str) -> Option<String> {
        index::item_of(owner, rust).map(|i| i.kotlin.to_string())
    }

    fn ty(&self, rust: &str) -> Option<String> {
        let k = index::kotlin_type(rust);
        (k != rust).then(|| k.to_string())
    }
}

/// A Rust default expression (`#[default(…)]`) as Kotlin writes it, by kompoz-api-index's `kotlin_text::expr`: `None`
/// → `null`, `Color::Unspecified` → `Color.Unspecified`, `Dp(8.0)` → `8.dp`, `|| { }` → `{}`, `X::default()` →
/// `X()`, `PaddingValues::all(Dp(0.0))` → `PaddingValues(0.dp)` (the index's name of `all`), `usize::MAX` →
/// `Int.MAX_VALUE`, names in camelCase; `ty`: the parameter's Rust type (a `Float`'s literals get their `f`).
pub fn kotlin_default(rust: &str, ty: &str) -> String {
    kompoz_api_index::kotlin_text::expr(rust, ty, &IndexNames)
}

/// A parameter's default as Kotlin shows it, and its type: the documentation's (`docs.txt`'s `default`, where `None`
/// stands for a value the function makes: `state: LazyListState = rememberLazyListState()`, the type then not
/// nullable — Kotlin's `null` is the same as leaving it out —, but an `Option<Option<T>>`'s, whose `null` is a value
/// of its own: `overscrollEffect: OverscrollEffect? = rememberOverscrollEffect()`), else the index's, written as
/// Kotlin.
pub fn param_shown(p: &Param, this: &str, krate: &str, docs: Option<&index::ItemDoc>) -> (String, Option<String>) {
    let ty = param_type_in(p, this, krate);
    if let Some(shown) = docs.and_then(|d| d.default_of(p.kotlin)) {
        let t = p.ty.trim();
        let single = t.strip_prefix("Option<").is_some_and(|inner| !inner.trim_start().starts_with("Option<"));
        let ty = if single && shown != "null" { non_null(&ty) } else { ty };
        return (ty, Some(shown.to_string()));
    }
    let default = match p.default {
        index::Default::None => None,
        index::Default::Kotlin(d) => Some(d.to_string()),
        index::Default::Rust(d) => Some(kotlin_default(d, p.ty)),
    };
    (ty, default)
}

/// A nullable Kotlin type's non-null one: `T?` → `T`, `(() -> Unit)?` → `() -> Unit`.
fn non_null(ty: &str) -> String {
    let Some(t) = ty.strip_suffix('?') else { return ty.to_string() };
    match t.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) if t.contains("->") => inner.to_string(),
        _ => t.to_string(),
    }
}

// ---- Signatures ------------------------------------------------------------------------------------------------

/// An API item's Kotlin declaration (`@Kompozable fun Text(text: String, modifier: Modifier = Modifier, …)`), and
/// each parameter's byte range in it (signature help's parameter labels).
pub fn item_signature_parts(i: &Item) -> (String, Vec<Range<usize>>) {
    let this = owner_type(i);
    let owner = if this.is_empty() || i.kind == Kind::Variant || i.kind == Kind::Constant && i.owner == i.rust {
        String::new()
    } else {
        format!("{this}.")
    };
    let ret_kt = if i.ret.is_empty() { "Unit".to_string() } else { kotlin_type_in(i.ret, this, i.krate) };
    let docs = index::docs_of(i);
    let ret = if ret_kt == "Unit" { String::new() } else { format!(": {ret_kt}") };
    let mut ranges = Vec::new();
    let params = |head: &mut String, ranges: &mut Vec<Range<usize>>| {
        for (n, p) in i.params.iter().enumerate() {
            if n > 0 {
                head.push_str(", ");
            }
            let start = head.len();
            if p.vararg {
                head.push_str("vararg ");
            }
            // (a tuple's or an enum entry's field: its place, no name)
            let named = !p.kotlin.is_empty() && !p.kotlin.chars().all(|c| c.is_ascii_digit());
            if named {
                head.push_str(p.kotlin);
                head.push_str(": ");
            }
            let (ty, default) = param_shown(p, this, i.krate, docs);
            head.push_str(&ty);
            if let Some(d) = default {
                head.push_str(" = ");
                head.push_str(&d);
            }
            ranges.push(start..head.len());
        }
    };
    let kompozable = if i.has(index::flags::KOMPOZABLE) { "@Kompozable " } else { "" };
    let suspend = if i.has(index::flags::SUSPEND) { "suspend " } else { "" };
    let text = match i.kind {
        Kind::Function | Kind::Method | Kind::Overload => {
            let mut head = format!("{kompozable}{suspend}fun {owner}{}(", i.kotlin);
            params(&mut head, &mut ranges);
            head.push(')');
            head + &ret
        }
        Kind::FunInterface => {
            let mut head = format!("fun interface {}(", i.kotlin);
            params(&mut head, &mut ranges);
            head.push(')');
            head
        }
        Kind::Property => {
            let keyword = if i.has(index::flags::SETTER) { "var" } else { "val" };
            format!("{keyword} {owner}{}: {ret_kt}", i.kotlin)
        }
        Kind::Value if !i.owner.is_empty() && i.owner == i.rust => format!("class {}", i.kotlin),
        Kind::Value => format!("val {}: {ret_kt}", i.kotlin),
        Kind::Constant | Kind::Variant => {
            let mut head = format!("{owner}{}", i.kotlin);
            if !i.params.is_empty() {
                head.push('(');
                params(&mut head, &mut ranges);
                head.push(')');
            }
            if i.kind == Kind::Constant && !ret.is_empty() && ret_kt != this {
                head += &ret;
            }
            head
        }
    };
    (text, ranges)
}

/// The Kotlin type an API item belongs to (what `Self` is in its types), or nothing (a free item).
pub fn owner_type(i: &Item) -> &'static str {
    if i.owner.is_empty() { "" } else { index::kotlin_type_in(i.owner, i.krate) }
}

/// [`item_signature_parts`]'s text.
pub fn item_signature(i: &Item) -> String {
    item_signature_parts(i).0
}

/// The parameters' byte ranges of a declaration's Kotlin line (`fun total(a: Int, b: Int = 2): Int`): its top-level
/// parentheses' commas.
pub fn declared_params(detail: &str) -> Vec<Range<usize>> {
    let Some(open) = detail.find('(') else { return Vec::new() };
    let mut ranges = Vec::new();
    let (mut depth, mut start) = (0i32, open + 1);
    for (i, c) in detail[open..].char_indices().map(|(i, c)| (i + open, c)) {
        match c {
            '(' | '<' | '[' | '{' => depth += 1,
            ')' | '>' | ']' | '}' if !(c == '>' && detail[..i].ends_with('-')) => {
                depth -= 1;
                if depth == 0 {
                    if !detail[start..i].trim().is_empty() {
                        ranges.push(start..i);
                    }
                    break;
                }
            }
            ',' if depth == 1 => {
                ranges.push(start..i);
                start = i + 1;
            }
            _ => {}
        }
    }
    ranges
        .into_iter()
        .map(|r| {
            let lead = detail[r.clone()].len() - detail[r.clone()].trim_start().len();
            r.start + lead..r.end - (detail[r.clone()].len() - detail[r].trim_end().len())
        })
        .collect()
}

// ---- Signature help ----------------------------------------------------------------------------------------------

/// The call around offset `k` of a Kotlin text: the callee's name, its start, whether it is a member's (after `.`),
/// the argument being written (its index), and the name it is given (`name = `), if any; (stage 20) or the trailing
/// lambda being written (`LazyColumn { | }`, `Button(onClick = {}) { | }`: Android Studio's parameter info there).
#[derive(Debug, PartialEq)]
pub struct CallAt {
    pub name: String,
    pub name_start: usize,
    pub member: bool,
    pub arg: usize,
    pub named: Option<String>,
    /// In the braces of the call's trailing lambda: its last parameter is the one being written.
    pub trailing: bool,
}

/// The callee whose parenthesis or trailing lambda's brace opens at `open`: its name and start (a type's arguments
/// `<…>` between them skipped); none for a control flow keyword's (`if (`, `when (`) or no name.
fn callee_before(text: &str, open: usize) -> Option<(String, usize)> {
    let mut end = text[..open].trim_end().len();
    if text[..end].ends_with('>') {
        let mut depth = 0;
        for (j, ch) in text[..end].char_indices().rev() {
            match ch {
                '>' => depth += 1,
                '<' => {
                    depth -= 1;
                    if depth == 0 {
                        end = text[..j].trim_end().len();
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    let start = text[..end]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| kompoz_kotlin::lexer::ident_part(*ch))
        .last()
        .map_or(end, |(j, _)| j);
    let name = &text[start..end];
    if name.is_empty() || name.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        return None;
    }
    if ["if", "while", "for", "when", "catch", "fun", "return"].contains(&name) {
        return None;
    }
    Some((name.to_string(), start))
}

/// The innermost unclosed call's parenthesis before `k` (strings, characters and comments skipped; none where a
/// bracket is open inside it, an index, or a brace that isn't the call's trailing lambda's: a lambda argument's
/// body). (stage 20) In the braces of a trailing lambda (`LazyColumn { | }`), that call's, its lambda the argument.
pub fn call_at(text: &str, k: usize) -> Option<CallAt> {
    let k = crate::text::floor_char(text, k.min(text.len()));
    let stack = crate::rank::open_brackets(text, k);
    let &(c, open) = stack.last()?;
    match c {
        b'(' => {}
        b'{' => return trailing_call(text, open),
        _ => return None,
    }
    let (name, start) = callee_before(text, open)?;
    let member = text[..start].trim_end().ends_with('.');
    // (the argument being written: the commas at the call's own depth before `k`)
    let mut arg = 0;
    let mut arg_start = open + 1;
    let mut depth = 0i32;
    let mut in_str = false;
    for (j, ch) in text[open + 1..k].char_indices().map(|(j, ch)| (j + open + 1, ch)) {
        match ch {
            '"' => in_str = !in_str,
            _ if in_str => {}
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            ',' if depth == 0 => {
                arg += 1;
                arg_start = j + 1;
            }
            _ => {}
        }
    }
    let current = text[arg_start..k].trim_start();
    let named = current.split_once('=').and_then(|(n, rest)| {
        let n = n.trim();
        (!rest.starts_with('=') && !n.is_empty() && n.chars().all(kompoz_kotlin::lexer::ident_part))
            .then(|| n.to_string())
    });
    Some(CallAt { name, name_start: start, member, arg, named, trailing: false })
}

/// The call whose trailing lambda's brace opens at `open` (`Name {`, `Name(…) {`, `Name<T> {`): none for a
/// declaration's body (`fun f() {`, `class X : Y {`) or a block of control flow (`if (…) {`, `else {`, `try {`).
fn trailing_call(text: &str, open: usize) -> Option<CallAt> {
    let before = text[..open].trim_end();
    let paren = if before.ends_with(')') {
        // (the parenthesis opening the call's arguments)
        let mut depth = 0i32;
        let mut found = None;
        for (j, ch) in before.char_indices().rev() {
            match ch {
                ')' => depth += 1,
                '(' => {
                    depth -= 1;
                    if depth == 0 {
                        found = Some(j);
                        break;
                    }
                }
                _ => {}
            }
        }
        found?
    } else {
        open
    };
    let (name, start) = callee_before(text, paren)?;
    if ["else", "try", "finally", "do", "init", "object", "get", "set", "constructor"].contains(&name.as_str()) {
        return None;
    }
    let lead = text[..start].trim_end();
    let word = lead.rsplit(|c: char| !kompoz_kotlin::lexer::ident_part(c)).next().unwrap_or("");
    if lead.ends_with(':') || ["fun", "class", "interface", "object", "enum", "typealias"].contains(&word) {
        return None;
    }
    let member = lead.ends_with('.');
    Some(CallAt { name, name_start: start, member, arg: 0, named: None, trailing: true })
}

/// UTF-16 length of a text (LSP's parameter label offsets).
fn utf16(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

fn signature_json(label: &str, ranges: &[Range<usize>], doc: Option<String>) -> Json {
    let params: Vec<Json> = ranges
        .iter()
        .map(|r| {
            let (a, b) = (utf16(&label[..r.start]), utf16(&label[..r.end]));
            Json::object([("label", Json::Array(vec![a.into(), b.into()]))])
        })
        .collect();
    let mut s = Json::object([("label", label.into()), ("parameters", Json::Array(params))]);
    if let Some(d) = doc {
        s.set("documentation", Json::object([("kind", "markdown".into()), ("value", d.into())]));
    }
    s
}

/// The parameter a call's argument is for: the named one's place, else its place in order (a trailing vararg takes
/// the rest).
fn active_param(names: &[&str], call: &CallAt, vararg_last: bool) -> usize {
    if call.trailing {
        return names.len().saturating_sub(1);
    }
    if let Some(n) = &call.named
        && let Some(i) = names.iter().position(|p| p == n)
    {
        return i;
    }
    if vararg_last && call.arg >= names.len() { names.len().saturating_sub(1) } else { call.arg }
}

/// Signature help at a document offset in the Kotlin: the called API function's (or the crate's own function's)
/// Kotlin declarations, its overloads each a signature, the argument being written their active parameter.
pub fn signature_help(doc: &Doc, offset: usize) -> Option<Json> {
    let (region, k) = doc.region_at(offset)?;
    let text = doc.kotlin(region);
    let call = call_at(text, k)?;
    // (each signature with its parameters' names, whether its last is a vararg, and whether a lambda)
    let mut sigs: Vec<(Json, Vec<String>, bool, bool)> = Vec::new();
    // (what the generator says the name is, where it says so)
    let target =
        doc.translated.get(region).and_then(|t| t.analysis.reference_at(call.name_start).map(|r| r.target.clone()));
    let mut api: Vec<&Item> = Vec::new();
    match &target {
        Some(Target::Api { kotlin, rust, krate, module, owner }) => {
            if let Some(i) = crate::kotlin::api_item(kotlin, rust, krate, module, owner) {
                api.push(i);
                // (its overloads: the other items of its name and owner)
                api.extend(
                    index::lookup(kotlin)
                        .iter()
                        .filter(|o| o.owner == i.owner && o != &i && callable(o) && !o.kotlin.contains('.')),
                );
            }
        }
        Some(Target::Declaration(kotlin)) => {
            if let Some(found) = crate::kotlin::find_declaration_as(doc, kotlin, Some(true)) {
                let d = match found {
                    crate::kotlin::Found::Here(_, d) => d,
                    crate::kotlin::Found::Module(m) => &m.decl,
                };
                if matches!(d.kind, DeclKind::Function | DeclKind::Composable | DeclKind::Constructor) {
                    let ranges = declared_params(&d.detail);
                    let names = ranges
                        .iter()
                        .map(|r| d.detail[r.clone()].split(':').next().unwrap_or("").trim().to_string())
                        .collect();
                    let lambda = ranges.last().is_some_and(|r| crate::skeleton::declared_lambda(&d.detail[r.clone()]));
                    sigs.push((signature_json(&d.detail, &ranges, None), names, false, lambda));
                }
            }
        }
        _ => {}
    }
    if sigs.is_empty() && api.is_empty() {
        // (the name's items: a member call's members, else the free functions and constructors)
        for d in doc.translated.iter().flat_map(|t| t.declarations.iter()) {
            if !call.member
                && d.kotlin == call.name
                && matches!(d.kind, DeclKind::Function | DeclKind::Composable | DeclKind::Constructor)
            {
                let ranges = declared_params(&d.detail);
                let names = ranges
                    .iter()
                    .map(|r| d.detail[r.clone()].split(':').next().unwrap_or("").trim().to_string())
                    .collect();
                let lambda = ranges.last().is_some_and(|r| crate::skeleton::declared_lambda(&d.detail[r.clone()]));
                sigs.push((signature_json(&d.detail, &ranges, None), names, false, lambda));
            }
        }
        if sigs.is_empty() {
            api.extend(index::lookup(&call.name).iter().filter(|i| {
                callable(i)
                    && !i.kotlin.contains('.')
                    && (call.member == (i.kind == Kind::Method || i.receiver != index::Receiver::None))
            }));
            api.truncate(12);
        }
    }
    for i in api {
        let (label, ranges) = item_signature_parts(i);
        let names = i.params.iter().map(|p| p.kotlin.to_string()).collect();
        let mut json = signature_json(
            &label,
            &ranges,
            Some(crate::kotlin::api_markdown(i, false, crate::kotlin::Samples::None, None, None)),
        );
        // ((stage 20) each parameter's description, where the documentation has one)
        if let (Some(docs), Some(params)) = (index::docs_of(i), json.entry("parameters").array_mut()) {
            for (j, p) in params.iter_mut().zip(i.params) {
                if let Some(d) = docs.param(p.kotlin) {
                    j.set("documentation", Json::object([("kind", "markdown".into()), ("value", d.into())]));
                }
            }
        }
        sigs.push((
            json,
            names,
            i.params.last().is_some_and(|p| p.vararg),
            i.params.last().is_some_and(|p| p.lambda.is_some()),
        ));
    }
    if sigs.is_empty() {
        return None;
    }
    // (the first signature the argument fits: one with that many parameters, or that name)
    let fits = |(_, names, vararg, lambda): &(Json, Vec<String>, bool, bool)| {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        match &call.named {
            _ if call.trailing => *lambda,
            Some(n) => names.contains(&n.as_str()),
            None => *vararg || call.arg < names.len().max(1),
        }
    };
    let active = sigs.iter().position(fits).unwrap_or(0);
    let names: Vec<&str> = sigs[active].1.iter().map(String::as_str).collect();
    let param = active_param(&names, &call, sigs[active].2);
    Some(Json::object([
        ("signatures", Json::Array(sigs.into_iter().map(|(s, _, _, _)| s).collect())),
        ("activeSignature", (active as i64).into()),
        ("activeParameter", (param as i64).into()),
    ]))
}

/// An item a call names: a function, a method, an overload, a fun interface's constructor.
fn callable(i: &Item) -> bool {
    matches!(i.kind, Kind::Function | Kind::Method | Kind::Overload | Kind::FunInterface)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_types_as_kotlins() {
        let t = |r: &str| kotlin_type(r, "Owner");
        assert_eq!(t("impl Into<String>"), "String");
        assert_eq!(t("&str"), "String");
        assert_eq!(t("&'static str"), "String");
        assert_eq!(t("f32"), "Float");
        assert_eq!(t("usize"), "Int");
        assert_eq!(t("bool"), "Boolean");
        assert_eq!(t("Option<Color>"), "Color?");
        assert_eq!(t("Option<Option<BorderStroke>>"), "BorderStroke?");
        assert_eq!(t("impl Fn() + 'static"), "() -> Unit");
        assert_eq!(t("Option<Rc<dyn Fn()>>"), "(() -> Unit)?");
        assert_eq!(t("impl Fn(bool) + 'static"), "(Boolean) -> Unit");
        assert_eq!(t("impl Fn() -> f32 + 'static"), "() -> Float");
        assert_eq!(t("Arc<dyn Shape>"), "Shape");
        assert_eq!(t("Arc<dyn AnimationSpec<f32>>"), "AnimationSpec<Float>");
        assert_eq!(t("&[u8]"), "ByteArray");
        assert_eq!(t("&[f32]"), "FloatArray");
        assert_eq!(t("Vec<T>"), "List<T>");
        assert_eq!(t("HashMap<String, i32>"), "Map<String, Int>");
        assert_eq!(t("impl FnOnce(&mut DrawScope<'a>)"), "(DrawScope) -> Unit");
        assert_eq!(t("impl FnMut(Self::Item) -> bool"), "(T) -> Boolean");
        assert_eq!(t("Self"), "Owner");
        assert_eq!(t("()"), "Unit");
        assert_eq!(t("(f32, f32)"), "Pair<Float, Float>");
        assert_eq!(t("TwoWayConverter<T, V>"), "TwoWayConverter<T, V>");
        assert_eq!(t("impl IntoIterator<Item = T>"), "Iterable<T>");
    }

    #[test]
    fn rust_defaults_as_kotlins() {
        assert_eq!(kotlin_default("None", "Option<Color>"), "null");
        assert_eq!(kotlin_default("Color::Unspecified", "Color"), "Color.Unspecified");
        assert_eq!(kotlin_default("Modifier", "Modifier"), "Modifier");
        assert_eq!(kotlin_default("Dp(8.0)", "Dp"), "8.dp");
        assert_eq!(kotlin_default("0.dp()", "Dp"), "0.dp");
        assert_eq!(kotlin_default("|| { }", "impl Fn()"), "{}");
        assert_eq!(kotlin_default("|| true", "impl Fn() -> bool"), "{ true }");
        assert_eq!(kotlin_default("1.0", "f32"), "1f");
        assert_eq!(kotlin_default("0.5", "f32"), "0.5f");
        assert_eq!(kotlin_default("1", "usize"), "1");
        assert_eq!(kotlin_default("usize::MAX", "usize"), "Int.MAX_VALUE");
        assert_eq!(kotlin_default("DialogProperties::default()", "DialogProperties"), "DialogProperties()");
        assert_eq!(kotlin_default("Arc::new(RectangleShape)", "Arc<dyn Shape>"), "RectangleShape");
        assert_eq!(kotlin_default("LocalTextStyle.current()", "TextStyle"), "LocalTextStyle.current");
        assert_eq!(kotlin_default("AlertDialogDefaults::TonalElevation", "Dp"), "AlertDialogDefaults.TonalElevation");
        assert_eq!(
            kotlin_default("SearchBarDefaults::input_field_shape()", "Shape"),
            "SearchBarDefaults.inputFieldShape()"
        );
        assert_eq!(kotlin_default("String::new()", "String"), "\"\"");
    }

    #[test]
    fn calls_around_a_place() {
        let text = "Text(\"a, b\", modifier = Modifier.padding(4.dp), col";
        let c = call_at(text, text.len()).unwrap();
        assert_eq!((c.name.as_str(), c.member, c.arg, c.named), ("Text", false, 2, None));
        let text = "Modifier.padding(start = ";
        let c = call_at(text, text.len()).unwrap();
        assert_eq!((c.name.as_str(), c.member, c.arg, c.named.as_deref()), ("padding", true, 0, Some("start")));
        // (inside a lambda's body: no call)
        assert_eq!(call_at("Button(onClick = { x", 20), None);
        assert_eq!(call_at("if (a", 5), None);
        // ((stage 20) in a trailing lambda's braces: its call, the lambda the argument)
        let trailing = |text: &str| call_at(text, text.len()).map(|c| (c.name, c.member, c.trailing));
        assert_eq!(trailing("LazyColumn { "), Some(("LazyColumn".to_string(), false, true)));
        assert_eq!(trailing("Button(onClick = {}) {\n  Text(\"a\")\n  "), Some(("Button".to_string(), false, true)));
        assert_eq!(trailing("Modifier.pointerInput(Unit) { "), Some(("pointerInput".to_string(), true, true)));
        assert_eq!(trailing("remember<Int> { "), Some(("remember".to_string(), false, true)));
        for text in
            ["fun f() { ", "fun f(a: Int) { ", "if (a) { ", "} else { ", "class X : Y { ", "when (x) { ", "x = { "]
        {
            assert_eq!(call_at(text, text.len()), None, "{text}");
        }
    }

    #[test]
    fn arrangements_as_compose_s_overloads() {
        // ((stage 20) `Arrangement.spacedBy`'s and `aligned`'s overloads by the alignment's axis, Compose's types)
        let shown = |name: &str, owner: &str| -> Vec<String> {
            let mut v: Vec<String> =
                index::lookup(name).iter().filter(|i| i.owner == owner).map(item_signature).collect();
            v.sort();
            v
        };
        assert_eq!(
            shown("spacedBy", "Arrangement"),
            [
                "fun Arrangement.spacedBy(space: Dp): Arrangement.HorizontalOrVertical",
                "fun Arrangement.spacedBy(space: Dp, alignment: Alignment.Horizontal): Arrangement.Horizontal",
                "fun Arrangement.spacedBy(space: Dp, alignment: Alignment.Vertical): Arrangement.Vertical",
            ]
        );
        assert_eq!(
            shown("aligned", "Arrangement"),
            [
                "fun Arrangement.aligned(alignment: Alignment.Horizontal): Arrangement.Horizontal",
                "fun Arrangement.aligned(alignment: Alignment.Vertical): Arrangement.Vertical",
            ]
        );
        assert_eq!(shown("spacedBy", "AbsoluteArrangement").len(), 3);
    }

    #[test]
    fn nested_types_by_compose_s_names() {
        // ((stage 20) a crate's own type by its Kotlin name where another crate has the Rust name: the UI's
        // `UiMediaScope.Posture` beside material3-adaptive's `Posture`; the standard library's `Range` as Rust's)
        assert_eq!(kotlin_type_in("Posture", "", "kompoz_ui"), "UiMediaScope.Posture");
        assert_eq!(kotlin_type_in("Posture", "", "kompoz_material3_adaptive"), "Posture");
        assert_eq!(kotlin_type("Posture", ""), "Posture");
        assert_eq!(kotlin_type_in("Interval<T>", "", "kompoz_foundation"), "IntervalList.Interval<T>");
        assert_eq!(kotlin_type("Interval<T>", ""), "Interval<T>");
        assert_eq!(kotlin_type("Range<SpanStyle>", ""), "AnnotatedString.Range<SpanStyle>");
        assert_eq!(kotlin_type("std::ops::Range<usize>", ""), "Range<Int>");
        let kind = index::lookup("keyboardKind").iter().find(|i| i.owner == "UiMediaScope").map(item_signature);
        assert_eq!(kind.as_deref(), Some("fun UiMediaScope.keyboardKind(): UiMediaScope.KeyboardKind"));
    }

    #[test]
    fn declared_parameters() {
        let d = "fun total(a: Int, b: (Int) -> Unit = {}, c: Map<K, V>): Int";
        let r: Vec<&str> = declared_params(d).into_iter().map(|r| &d[r]).collect();
        assert_eq!(r, ["a: Int", "b: (Int) -> Unit = {}", "c: Map<K, V>"]);
    }
}
