//! The call a completion of a callable writes, as Android Studio's does: `LazyColumn { | }` for a trailing content
//! lambda, `Text(text = |)` and `Button(onClick = { | }) { | }` for the parameters a call must give (those without a
//! default), `Name()` for a function without parameters, `Name(|)` for one whose parameters all have defaults. Made
//! from what hover and signature help read: the API index's parameters (their Kotlin names, defaults, lambdas), the
//! crate's Rust items', the Kotlin's own declarations' headers.
//!
//! An editor that takes snippets (LSP's `snippetSupport`) gets tab stops in the parameters' order, the last (`$0`)
//! inside the trailing lambda or after the call; one that doesn't gets the parentheses and braces as plain text
//! (`Text()`, `LazyColumn {}`, `Button() {}`), its signature help saying what goes in them.

use crate::signature;
use kompoz_kotlin::index::{self, Item, Kind};
use kompoz_kotlin::module::RustItem;

/// A parameter a call must give.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Arg {
    /// Its Kotlin name (empty where the callee takes its arguments only in order).
    name: String,
    /// Its Kotlin type, as the label shows it.
    ty: String,
    /// It is a lambda: written `{ … }`.
    lambda: bool,
}

/// What a call of a callable must write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The parameters without a default that go in the parentheses, in order.
    args: Vec<Arg>,
    /// The callee takes named arguments (`text = …`): a Kotlin function, an API item with a builder (`#[named]`).
    named: bool,
    /// Its last parameter is a lambda without a default: written after the parentheses, Kotlin's trailing lambda.
    pub trailing: bool,
    /// It has parameters a call may leave out (a default, a `vararg`).
    optional: bool,
}

impl Shape {
    fn new(params: Vec<(Arg, bool)>, named: bool) -> Shape {
        let trailing = params.last().is_some_and(|(a, required)| *required && a.lambda);
        let optional = params.iter().any(|(_, required)| !required);
        let mut args: Vec<Arg> = params.into_iter().filter(|(_, required)| *required).map(|(a, _)| a).collect();
        if trailing {
            args.pop();
        }
        if !named {
            for a in &mut args {
                a.name.clear();
            }
        }
        Shape { args, named, trailing, optional }
    }

    /// An API item's: its parameters (a function, a method, an overload's tuple, a fun interface's lambda); none
    /// for what isn't called (a type, a property, a value, a constant: Kotlin's completion writes a class's name
    /// alone, which a `.` or a type's place may follow as well as a call).
    pub fn of_item(i: &Item) -> Option<Shape> {
        if !matches!(i.kind, Kind::Function | Kind::Method | Kind::Overload | Kind::FunInterface) {
            return None;
        }
        let this = signature::owner_type(i);
        let params = i
            .params
            .iter()
            .map(|p| {
                let name = if p.kotlin.chars().all(|c| c.is_ascii_digit()) { "" } else { p.kotlin };
                let arg = Arg {
                    name: name.to_string(),
                    ty: signature::param_type_in(p, this, i.krate),
                    lambda: p.lambda.is_some(),
                };
                (arg, p.default == index::Default::None && !p.vararg)
            })
            .collect();
        // (an overload's tuple is given in order; a builder's arguments by name)
        let named = i.has(index::flags::NAMED) && i.kind != Kind::Overload;
        Some(Shape::new(params, named))
    }

    /// The shapes of an API item: an `OVERLOADED` function's are its overloads' (the items taking Kotlin's overloads
    /// as one tuple), each its own; any other's its own.
    pub fn all_of_item(i: &'static Item) -> Vec<(&'static Item, Shape)> {
        if i.has(index::flags::OVERLOADED) {
            let overloads: Vec<(&'static Item, Shape)> = index::lookup(i.kotlin)
                .iter()
                .filter(|o| {
                    o.kind == Kind::Overload && o.krate == i.krate && o.module == i.module && o.owner == i.owner
                })
                .filter_map(|o| Some((o, Shape::of_item(o)?)))
                .collect();
            if !overloads.is_empty() {
                return overloads;
            }
        }
        Shape::of_item(i).map(|s| (i, s)).into_iter().collect()
    }

    /// One of the crate's Rust items (a function, an associated function).
    pub fn of_rust(r: &RustItem) -> Option<Shape> {
        if !matches!(r.kind, Kind::Function | Kind::Method) {
            return None;
        }
        let params = r
            .params
            .iter()
            .map(|p| {
                let ty = signature::kotlin_type(&p.ty, "");
                let lambda = ty.contains("->");
                let required = p.default.is_none() && p.kotlin_default.is_none() && !p.vararg;
                (Arg { name: p.kotlin.clone(), ty, lambda }, required)
            })
            .collect();
        Some(Shape::new(params, r.flags & index::flags::NAMED != 0))
    }

    /// A Kotlin function's, from its header as the generator records it (`@Kompozable fun Greeting(name: String,
    /// content: @Kompozable () -> Unit)`): Kotlin's functions take named arguments.
    pub fn of_header(header: &str) -> Shape {
        let params = signature::declared_params(header)
            .into_iter()
            .map(|r| {
                let text = &header[r];
                let (head, default) = split_top(text, '=');
                let (name, ty) = head.split_once(':').unwrap_or((head, ""));
                let mut words: Vec<&str> = name.split_whitespace().collect();
                let vararg = words.contains(&"vararg");
                let name = words.pop().unwrap_or("").to_string();
                let ty = ty.trim().to_string();
                let lambda = is_function_type(&ty);
                (Arg { name, ty, lambda }, default.is_none() && !vararg)
            })
            .collect();
        Shape::new(params, true)
    }

    /// (stage 20) Whether a call of it takes arguments (a parameter, a trailing lambda): after `Name()` there is
    /// nothing for signature help to say.
    pub fn takes_arguments(&self) -> bool {
        !self.args.is_empty() || self.trailing || self.optional
    }

    /// What tells two shapes of one name apart: the parameters a call must give, their types, the trailing lambda.
    pub fn key(&self) -> String {
        let args: Vec<String> = self.args.iter().map(|a| format!("{}:{}", a.name, a.ty)).collect();
        format!("({}){}", args.join(","), if self.trailing { "{}" } else { "" })
    }

    /// The label's detail beside the name (LSP's `labelDetails.detail`), as Android Studio shows a call's tail: the
    /// parameters a call must give, `…` for the others, `{…}` for a trailing lambda (`(onClick: () -> Unit, …) {…}`).
    pub fn label_detail(&self) -> String {
        let mut parts: Vec<String> = self
            .args
            .iter()
            .map(|a| if a.name.is_empty() { a.ty.clone() } else { format!("{}: {}", a.name, a.ty) })
            .collect();
        if self.optional {
            parts.push("…".to_string());
        }
        let lambda = if self.trailing { " {…}" } else { "" };
        if parts.is_empty() && self.trailing { lambda.to_string() } else { format!("({}){lambda}", parts.join(", ")) }
    }

    /// The call as a snippet: tab stops in the parameters' order, `$0` inside the trailing lambda (or in the
    /// parentheses of a call whose parameters all have defaults, else after the call).
    pub fn snippet(&self, name: &str) -> String {
        let mut out = escape(name);
        let args: Vec<String> = self
            .args
            .iter()
            .enumerate()
            .map(|(n, a)| {
                let value = if a.lambda { format!("{{ ${} }}", n + 1) } else { format!("${}", n + 1) };
                if a.name.is_empty() { value } else { format!("{} = {value}", escape(&a.name)) }
            })
            .collect();
        match (args.is_empty(), self.trailing) {
            (true, true) => out.push_str(" { $0 }"),
            (false, true) => out.push_str(&format!("({}) {{ $0 }}", args.join(", "))),
            (true, false) if self.optional => out.push_str("($0)"),
            (true, false) => out.push_str("()"),
            (false, false) => out.push_str(&format!("({})$0", args.join(", "))),
        }
        out
    }

    /// The call as plain text, for an editor without snippets: the parentheses and braces.
    pub fn plain(&self, name: &str) -> String {
        match (self.args.is_empty(), self.trailing) {
            (true, true) => format!("{name} {{}}"),
            (false, true) => format!("{name}() {{}}"),
            _ => format!("{name}()"),
        }
    }
}

/// A snippet's text taken literally (`$`, `}`, `\` escaped).
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '$' | '}' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` split at its first `sep` outside brackets and strings: before it, and after it if there is one.
fn split_top(text: &str, sep: char) -> (&str, Option<&str>) {
    let (mut depth, mut in_str) = (0i32, false);
    let b = text.as_bytes();
    for (i, c) in text.char_indices() {
        match c {
            '"' => in_str = !in_str,
            _ if in_str => {}
            '(' | '<' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '>' if i == 0 || b[i - 1] != b'-' => depth -= 1,
            c if c == sep && depth == 0 => {
                // (`==`, `>=`, `->` aren't the separator)
                let next = text[i + 1..].chars().next();
                if sep == '=' && (next == Some('=') || i > 0 && matches!(b[i - 1], b'!' | b'<' | b'>' | b'=')) {
                    continue;
                }
                return (text[..i].trim(), Some(text[i + 1..].trim()));
            }
            _ => {}
        }
    }
    (text.trim(), None)
}

/// Whether a Kotlin type is a function type (`@Kompozable RowScope.() -> Unit`, `suspend () -> Unit`, `(() -> Unit)?`).
/// (stage 20) Whether a declared parameter's text (`content: @Kompozable () -> Unit = {}`) takes a lambda: its type a
/// function type (signature help's trailing lambda).
pub(crate) fn declared_lambda(param: &str) -> bool {
    let (head, _) = split_top(param, '=');
    head.split_once(':').is_some_and(|(_, ty)| is_function_type(ty))
}

fn is_function_type(ty: &str) -> bool {
    let mut t = ty.trim();
    while let Some(rest) = t.strip_prefix('@') {
        // (an annotation: its name, and its arguments if any)
        let end = rest.find(|c: char| !kompoz_kotlin::lexer::ident_part(c) && c != '.').unwrap_or(rest.len());
        t = rest[end..].trim_start();
    }
    let t = t.strip_prefix("suspend ").unwrap_or(t).trim();
    let t = t.strip_suffix('?').unwrap_or(t);
    let t = t.strip_prefix('(').and_then(|x| x.strip_suffix(')')).filter(|x| x.contains("->")).unwrap_or(t);
    // (an arrow at the top level, not inside a type's arguments)
    let mut depth = 0i32;
    let b = t.as_bytes();
    for (i, c) in t.char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '>' if i > 0 && b[i - 1] == b'-' => {
                if depth == 0 {
                    return true;
                }
            }
            '>' => depth -= 1,
            _ => {}
        }
    }
    false
}

/// Whether a completion at `start..k` of a region's Kotlin `text` may write a call's parentheses and braces: not
/// where the text has them already after the cursor (`(`, a trailing lambda's `{`) or the name goes on there, not in
/// a type's place (after `:`, `as`, `is`, in `<…>`), a callable reference's (`::name`) or a declaration's name
/// (`fun name`).
pub fn calls_written(text: &str, start: usize, k: usize) -> bool {
    let rest = text.get(k..).unwrap_or("");
    if rest.starts_with(|c: char| kompoz_kotlin::lexer::ident_part(c)) {
        return false;
    }
    let after = rest.trim_start_matches([' ', '\t']);
    if after.starts_with('(') || after.starts_with('{') || after.starts_with('<') {
        return false;
    }
    let before = text.get(..start).unwrap_or("").trim_end_matches([' ', '\t']);
    // (a `->` is left alone: a lambda's or a `when` branch's body far more often than a function type's result)
    if before.ends_with(':') {
        return false;
    }
    // (a type's arguments: `List<Na`, `Map<String, Na`)
    if in_angle(before) {
        return false;
    }
    let word =
        before.rsplit(|c: char| !kompoz_kotlin::lexer::ident_part(c) && c != '?' && c != '!').next().unwrap_or("");
    let ends_with_word = |w: &str| {
        word == w && (before.len() == w.len() || !before[..before.len() - w.len()].ends_with(char::is_alphanumeric))
    };
    const DECLARING: &[&str] = &[
        "fun",
        "val",
        "var",
        "class",
        "object",
        "interface",
        "typealias",
        "as",
        "as?",
        "is",
        "!is",
        "import",
        "package",
    ];
    !DECLARING.iter().any(|w| ends_with_word(w))
}

/// Whether the text before a place is inside a type's angle brackets (`List<Map<String, ` — a `<` opened after the
/// last statement's start and not closed, written right after a name).
fn in_angle(before: &str) -> bool {
    let mut depth = 0i32;
    for (i, c) in before.char_indices().rev() {
        match c {
            '>' if i > 0 && before.as_bytes()[i - 1] == b'-' => {}
            '>' => depth += 1,
            '<' => {
                if depth == 0 {
                    let name_before = before[..i].ends_with(|c: char| kompoz_kotlin::lexer::ident_part(c));
                    return name_before;
                }
                depth -= 1;
            }
            '\n' | ';' | '{' | '}' | '(' | ')' | '=' => return false,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(h: &str) -> Shape {
        Shape::of_header(h)
    }

    #[test]
    fn shapes_of_headers() {
        let s = header("@Kompozable fun Greeting(name: String, modifier: Modifier = Modifier)");
        assert_eq!(s.snippet("Greeting"), "Greeting(name = $1)$0");
        assert_eq!(s.plain("Greeting"), "Greeting()");
        assert_eq!(s.label_detail(), "(name: String, …)");
        let s =
            header("@Kompozable fun Card(modifier: Modifier = Modifier, content: @Kompozable ColumnScope.() -> Unit)");
        assert_eq!(s.snippet("Card"), "Card { $0 }");
        assert_eq!(s.plain("Card"), "Card {}");
        assert_eq!(s.label_detail(), "(…) {…}");
        let s = header("fun Tap(onClick: () -> Unit, content: @Kompozable () -> Unit)");
        assert_eq!(s.snippet("Tap"), "Tap(onClick = { $1 }) { $0 }");
        assert_eq!(s.plain("Tap"), "Tap() {}");
        assert_eq!(s.label_detail(), "(onClick: () -> Unit) {…}");
        let s = header("fun refresh()");
        assert_eq!(
            (s.snippet("refresh"), s.plain("refresh"), s.label_detail()),
            ("refresh()".into(), "refresh()".into(), "()".into())
        );
        let s = header("fun total(a: Int = 1, vararg rest: Int): Int");
        assert_eq!((s.snippet("total"), s.label_detail()), ("total($0)".into(), "(…)".into()));
        // (a lambda with a default isn't trailing; a type's arguments with commas and `->` inside them)
        let s = header("fun on(map: Map<String, (Int) -> Unit>, done: (() -> Unit)? = null)");
        assert_eq!(s.snippet("on"), "on(map = $1)$0");
        assert_eq!(s.label_detail(), "(map: Map<String, (Int) -> Unit>, …)");
        assert!(!header("fun f(x: (Int) -> Unit = {})").trailing);
        assert!(header("fun f(block: suspend () -> Unit)").trailing);
        assert!(header("fun f(block: (() -> Unit)?)").trailing);
        assert!(!header("fun f(x: List<() -> Unit>)").trailing);
    }

    #[test]
    fn snippets_escape_their_text() {
        assert_eq!(escape("a$b}c\\"), "a\\$b\\}c\\\\");
    }

    #[test]
    fn where_calls_are_written() {
        let at = |text: &str| {
            let k = text.find('|').unwrap();
            let text = text.replace('|', "");
            let start = text[..k].rfind(|c: char| !kompoz_kotlin::lexer::ident_part(c)).map_or(0, |i| i + 1);
            calls_written(&text, start, k)
        };
        assert!(at("    LazyCol|\n"));
        assert!(at("    Column { Tex| }"));
        assert!(at("val m = Modifier.padd|"));
        assert!(at("    Button(onClick = { onC| })"));
        assert!(!at("    LazyCol|(modifier)"), "a call's parentheses there already");
        assert!(!at("    LazyCol| { }"), "a trailing lambda there already");
        assert!(!at("    LazyCol|umn"), "inside a name");
        assert!(!at("fun a(info: MediaI|) = 1"), "a type");
        assert!(!at("val x: Butt| = b"), "a type");
        assert!(!at("val xs = listOf<Not|>()"), "a type argument");
        assert!(!at("val xs: Map<String, Not|>"), "a type argument");
        assert!(!at("val f = ::Gree|"), "a reference");
        assert!(!at("fun Gree|"), "a declaration's name");
        assert!(!at("if (x is Butt|)"), "a type test");
        assert!(at("    val ok = a < Mat|"), "a comparison, not a type's arguments");
        assert!(at("    when (x) { 1 -> Tex| }"), "a branch's body");
        assert!(at("    items.forEach { item -> Tex| }"), "a lambda's body");
    }
}
