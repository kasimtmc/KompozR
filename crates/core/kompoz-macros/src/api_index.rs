//! The API index: which functions and methods take named, defaulted parameters (`#[named]`, `#[kompozable]`), and
//! which of their parameters have a default. What the macros can't see (other crates, other items of a crate) they
//! read here: a call given more positional arguments than the parameters without a default goes through the
//! callee's builder (`Font(source, FontWeight::Bold)`, `color.copy(0.5)`), a named call of a PascalCase function
//! that isn't a composable goes through its type (`TextStyle::__kz_builder()`), and a call of one with a
//! `#[memoized]` parameter goes through its builder whenever its arguments fill the parameters (which gives the
//! closure it is given its identity: `LocalX.provides_computed(|s| …)`).
//!
//! (stage 20 WP-IDX) Each package ships its part, a fragment: `kompoz-index/macros.txt`, its library's items and its
//! other targets' (kompoz-api-index finds those of the packages a crate depends on; `known` merges them).
//! `cargo xtask kotlin-index` writes KompozR's (checked in; `--check` in CI) with [`render`]; kompoz-macros reads
//! them with [`parse`]. This file is shared as it is (`#[path]`): std only.
//!
//! # Format
//!
//! UTF-8 text, one item per line; lines starting with `#` and blank lines are ignored. An item's line is five
//! fields separated by single spaces, the last running to the end of the line:
//!
//! ```text
//! <scope> <kind> <name> <parameters> <owner>
//! * fn Constraints dddd crates/core/kompoz-graphics/src/constraints.rs
//! * fn Font rdddd crates/core/kompoz-text/src/font/font.rs
//! * method copy dddd crates/core/kompoz-graphics/src/constraints.rs Constraints
//! * method padding dddd crates/core/kompoz-foundation/src/layout/padding.rs Modifier as FoundationLayoutModifiers
//! * method provides_computed R crates/core/kompoz-runtime/src/local.rs KompozitionLocal
//! * fn TooltipState ddd crates/libs/kompoz-material3/src/tooltip.rs dyn TooltipState
//! * kompozable Counter - examples/counter/src/main.rs
//! kompoz-runtime/macros fn Twice rd crates/core/kompoz-runtime/tests/macros.rs
//! ```
//!
//! - `scope`: `*` for an item of a library (`src/` of a package with a lib target, but not `src/main.rs` or
//!   `src/bin/`): it counts in every crate (one that can't call it never names it). `<package>/<crate>` for an item
//!   of another target, counting only there: the package's name as in its Cargo.toml and the target's crate name
//!   (`kompoz-runtime/macros` for `crates/core/kompoz-runtime/tests/macros.rs`, `counter/counter` for the binary of the
//!   package `counter`): cargo's `CARGO_PKG_NAME` and `CARGO_CRATE_NAME` when it compiles that target. An item of
//!   a file several targets include (`tests/common/mod.rs`) has a line for each.
//! - `kind`: `fn` (a `#[named]` function), `kompozable` (a `#[kompozable]` function) or `method` (a method of a
//!   `#[named]` impl, `#[named(trait …)]` ones included).
//! - `name`: the function's or method's name as written (no `r#`).
//! - `parameters`: one letter per parameter in order (the receiver not counted), `r` for one without a
//!   `#[default(…)]`, `d` for one with, in upper case (`R`, `D`) for a `#[memoized]` one; `-` for none. (stage 20)
//!   Then `:<position>` where a call's trailing closure goes to a parameter before the last: the last one taking a
//!   closure or a future as written (`rrdd:1`, `DropdownMenuItem(text, on_click, …)`; `trailing.rs`).
//! - `owner`: where it is: the file, relative to the workspace root, with `/` separators (for readers); for a
//!   method then a space and the impl's type as written (its last path segment, generics left out; `{T}` for an
//!   impl of every type of its type parameter `T`, a blanket one), and ` as <Trait>` for a `#[named(trait Trait)]`
//!   impl. The macros read the type and the trait: a method call whose receiver has a type they see (a typed
//!   parameter or `let`) that is none of them, nor has one as a supertype (below), keeps its plain call. For a
//!   `#[named(dyn)]` function (one named as the trait it makes objects of: `BottomAppBarState(…)`) then
//!   ` dyn <name>` (` dyn <name><_,_>` for a trait of two type parameters): the macros reach its builder through
//!   the trait's object, `<dyn Name>::__kz_builder()` (`<dyn Name<_, _>>::…`).
//! - `lambdas` and `method-lambdas` lines (`* lambdas Button 10/0:on_click:F0,9:content:F0 crates/…/button.rs`):
//!   how many parameters a function (a method) has, `/`, and those that take a lambda as it is written — `impl Fn…`, a generic `F: Fn…`, a fun
//!   interface's, `impl Future` —, each `<position>:<name>:<shape>`, the shape `f<n>` (a closure of `n` parameters
//!   giving `()`), `v<n>` (giving a value), `s<n>` (giving a future), `a` (a future), in upper case where the lambda
//!   must be `'static`; `owner` as its function's (its method's). Listed for every `#[named]` and `#[kompozable]`
//!   function and `#[named]` impl's method, and the public functions and methods of the libraries of the API's
//!   crates (`remember`, `derived_state_of`, `CoroutineScope::launch`): what lets a body give them a lambda in
//!   Kotlin's form (`on_click = { … }`, `on_click = count += 1`, `remember(mutable_state_of(0))`; see `transform`).
//! - `super` lines (`* super VectorPainter - Painter`): the API's supertypes of a type as Kotlin sees them (what it
//!   derefs to, the traits of the API it implements, a trait's supertraits; the Kotlin index's `DEREFS`), `name` the
//!   type, `-` for the parameters, `owner` the supertype.
//!
//! What is listed: every `#[named]` and `#[kompozable]` function, and every method of a `#[named]` impl that has a
//! defaulted or `#[memoized]` parameter (the others are plain methods), of every target of every workspace package (`src/`,
//! `tests/` but not trybuild's `tests/ui/`, `examples/`, `benches/`; items inside function bodies too, not what
//! macro invocations hold: `macro_rules!` bodies, `quote!`), and nothing else. Lines are sorted by name, then
//! scope (`*` first, then by package, then crate), kind (`fn`, `kompozable`, `method`), parameters and owner
//! (byte order), with no duplicates; the file starts with the header [`render`] writes.

#![allow(dead_code)]

use std::fmt::Write as _;

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A `#[named]` function.
    Fn,
    /// A `#[kompozable]` function.
    Kompozable,
    /// A method of a `#[named]` impl.
    Method,
    /// What a type has the members of besides its own (Kotlin's supertypes: what it derefs to, the API's traits
    /// it implements, a trait's supertraits): `name` the type, `owner` the supertype.
    Super,
    /// A function's parameters that take a lambda (`lambdas` its line's parameters field): what a body's call of
    /// it may give in Kotlin's form (`on_click = { … }`, `remember(mutable_state_of(0))`).
    Lambdas,
    /// The same for a method.
    MethodLambdas,
    /// (stage 20 WP-IDX) A method of a `#[named]` impl, without defaults, of a name another package's `method` line
    /// has: it gets a builder (a call of that name the macros can't tell the receiver of goes through one), which
    /// the package's own fragment says, as its dependencies' fragments don't know the name.
    Builder,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Fn => "fn",
            Kind::Kompozable => "kompozable",
            Kind::Method => "method",
            Kind::Super => "super",
            Kind::Lambdas => "lambdas",
            Kind::MethodLambdas => "method-lambdas",
            Kind::Builder => "builder",
        }
    }

    fn parse(s: &str) -> Option<Kind> {
        match s {
            "fn" => Some(Kind::Fn),
            "kompozable" => Some(Kind::Kompozable),
            "method" => Some(Kind::Method),
            "super" => Some(Kind::Super),
            "lambdas" => Some(Kind::Lambdas),
            "method-lambdas" => Some(Kind::MethodLambdas),
            "builder" => Some(Kind::Builder),
            _ => None,
        }
    }
}

/// Where an item counts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// A library's: everywhere.
    All,
    /// Another target's: only in the crate of that package and crate name.
    Target { package: String, krate: String },
}

impl Scope {
    /// Whether it counts in the crate cargo is compiling as `package`'s `krate`.
    pub fn includes(&self, package: &str, krate: &str) -> bool {
        match self {
            Scope::All => true,
            Scope::Target { package: p, krate: k } => p == package && k == krate,
        }
    }

    fn render(&self, out: &mut String) {
        match self {
            Scope::All => out.push('*'),
            Scope::Target { package, krate } => {
                let _ = write!(out, "{package}/{krate}");
            }
        }
    }
}

/// An item of the index.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Entry {
    pub scope: Scope,
    pub kind: Kind,
    pub name: String,
    /// Whether each parameter has a default, in order (not the receiver).
    pub defaults: Vec<bool>,
    /// Whether each parameter is `#[memoized]`, in order (as many as `defaults`).
    pub memoized: Vec<bool>,
    /// Where it is, for readers (see the format).
    pub owner: String,
    /// A `lambdas`/`method-lambdas` line's parameters that take a lambda.
    pub lambdas: Vec<LambdaParam>,
    /// A `lambdas`/`method-lambdas` line's: how many parameters the function has (the receiver not counted).
    pub params: usize,
    /// (stage 20) A `fn`/`kompozable`/`method` line's: the parameter a call's trailing closure goes to, where it is
    /// one before the last (the last taking a closure or a future as written); none for the last.
    pub trailing: Option<usize>,
}

/// What a parameter's type takes as a lambda: a closure (`impl Fn(A) -> R`, a generic `F: FnMut(…)`, a fun
/// interface's closure) or a future (`impl Future<Output = ()>`, a suspending block), given as it is (not in an
/// `Option`, `Rc` or `Box`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LambdaShape {
    /// A closure giving `()` (an event, a composable content): its parameters.
    Unit(usize),
    /// A closure giving a value (`remember`'s calculation, a key): its parameters.
    Value(usize),
    /// A closure giving a future (a suspending lambda): its parameters.
    Suspend(usize),
    /// A future (`LaunchedEffect`'s block): an `async` block.
    Future,
}

/// A parameter taking a lambda: its position (the receiver not counted), its name, its shape, and whether the
/// lambda must be `'static` (it is kept: made `move`, capturing clones, as Kotlin's lambdas share what they
/// capture), else it is run while the call runs (`remember`'s: it borrows, as the expression would in place).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LambdaParam {
    pub position: usize,
    pub name: String,
    pub shape: LambdaShape,
    pub kept: bool,
}

impl LambdaParam {
    /// `<position>:<name>:<shape>`: `f<n>` a closure of `n` parameters giving `()`, `v<n>` one giving a value,
    /// `s<n>` one giving a future, `a` a future; in upper case for a `'static` one.
    fn render(&self) -> String {
        let shape = match self.shape {
            LambdaShape::Unit(n) => format!("f{n}"),
            LambdaShape::Value(n) => format!("v{n}"),
            LambdaShape::Suspend(n) => format!("s{n}"),
            LambdaShape::Future => "a".to_string(),
        };
        let shape = if self.kept { shape.to_uppercase() } else { shape };
        format!("{}:{}:{shape}", self.position, self.name)
    }

    fn parse(s: &str) -> Option<LambdaParam> {
        let mut parts = s.splitn(3, ':');
        let position = parts.next()?.parse().ok()?;
        let name = parts.next()?.to_string();
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return None;
        }
        let code = parts.next()?;
        let kept = code.starts_with(|c: char| c.is_ascii_uppercase());
        let code = code.to_lowercase();
        let arity = || code[1..].parse::<usize>().ok();
        let shape = match code.chars().next()? {
            'f' => LambdaShape::Unit(arity()?),
            'v' => LambdaShape::Value(arity()?),
            's' => LambdaShape::Suspend(arity()?),
            'a' if code.len() == 1 => LambdaShape::Future,
            _ => return None,
        };
        Some(LambdaParam { position, name, shape, kept })
    }
}

impl Entry {
    /// How many parameters have no default.
    pub fn required(&self) -> usize {
        self.defaults.iter().filter(|d| !**d).count()
    }

    /// Whether a parameter is `#[memoized]`.
    pub fn has_memoized(&self) -> bool {
        self.memoized.contains(&true)
    }

    /// For a `#[named(dyn)]` function (its builder the object's of the trait of its name: its owner field ends with
    /// ` dyn <name>`, or ` dyn <name><_,_>` for a generic trait), how many type arguments the trait takes.
    pub fn trait_object_args(&self) -> Option<usize> {
        if self.kind != Kind::Fn {
            return None;
        }
        let (file, t) = self.owner.rsplit_once(" dyn ")?;
        let (name, args) = match t.split_once('<') {
            Some((name, rest)) => {
                let inner = rest.strip_suffix('>')?;
                if !inner.split(',').all(|a| a == "_") {
                    return None;
                }
                (name, inner.split(',').count())
            }
            None => (t, 0),
        };
        (!file.is_empty() && name == self.name).then_some(args)
    }

    /// Whether it is a `#[named(dyn)]` function ([`Entry::trait_object_args`]).
    pub fn of_trait_object(&self) -> bool {
        self.trait_object_args().is_some()
    }

    /// The `parameters` field.
    pub fn pattern(&self) -> String {
        if matches!(self.kind, Kind::Lambdas | Kind::MethodLambdas) {
            let list = self.lambdas.iter().map(LambdaParam::render).collect::<Vec<_>>().join(",");
            return format!("{}/{list}", self.params);
        }
        if self.defaults.is_empty() {
            return "-".into();
        }
        let letters: String = self
            .defaults
            .iter()
            .zip(&self.memoized)
            .map(|(d, m)| match (*d, *m) {
                (false, false) => 'r',
                (true, false) => 'd',
                (false, true) => 'R',
                (true, true) => 'D',
            })
            .collect();
        match self.trailing {
            Some(t) => format!("{letters}:{t}"),
            None => letters,
        }
    }

    /// The order lines are written in.
    pub fn sort_key(&self) -> (&str, &Scope, Kind, String, &str) {
        (&self.name, &self.scope, self.kind, self.pattern(), &self.owner)
    }
}

/// The header [`render`] starts the file with.
pub const HEADER: &str = "\
# KompozR's API index: the #[named] and #[kompozable] functions and the #[named] methods with defaults.
# Written by `cargo xtask kotlin-index` (don't edit by hand); read by kompoz-macros and kompoz-kotlin.
# The format: crates/core/kompoz-macros/src/api_index.rs. Parameters: r without a default, d with one (R, D #[memoized]);
# :N where a trailing closure goes to the parameter N, one before the last.
# <scope> <kind> <name> <parameters> <owner>
";

/// The index's text: [`HEADER`], then the entries sorted, without duplicates.
pub fn render(entries: &[Entry]) -> String {
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    sorted.dedup();
    let mut out = String::from(HEADER);
    for e in sorted {
        e.scope.render(&mut out);
        let _ = writeln!(out, " {} {} {} {}", e.kind.as_str(), e.name, e.pattern(), e.owner);
    }
    out
}

/// The entries of an index's text, or what is wrong with it (with its line number).
pub fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let n = n + 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.splitn(5, ' ');
        let mut next = |what: &str| fields.next().ok_or_else(|| format!("api index, line {n}: no {what}"));
        let scope = match next("scope")? {
            "*" => Scope::All,
            s => match s.split_once('/') {
                Some((package, krate)) if !package.is_empty() && !krate.is_empty() && !krate.contains('/') => {
                    Scope::Target { package: package.to_string(), krate: krate.to_string() }
                }
                _ => return Err(format!("api index, line {n}: a scope is `*` or `<package>/<crate>`, not `{s}`")),
            },
        };
        let kind = next("kind")?;
        let kind = Kind::parse(kind).ok_or_else(|| {
            format!(
                "api index, line {n}: a kind is `fn`, `kompozable`, `method`, `super`, `lambdas`, `method-lambdas` or `builder`, not `{kind}`"
            )
        })?;
        let name = next("name")?.to_string();
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Err(format!("api index, line {n}: `{name}` isn't a name"));
        }
        let parameters = next("parameters")?;
        if matches!(kind, Kind::Lambdas | Kind::MethodLambdas) {
            let bad = || format!("api index, line {n}: lambda parameters are `<count>/<lambda>,…`, not `{parameters}`");
            let (count, list) = parameters.split_once('/').ok_or_else(bad)?;
            let params: usize = count.parse().map_err(|_| bad())?;
            let lambdas = list
                .split(',')
                .map(|p| {
                    LambdaParam::parse(p).ok_or_else(|| {
                        format!("api index, line {n}: a lambda parameter is `<position>:<name>:<shape>`, not `{p}`")
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let owner = next("owner")?.to_string();
            entries.push(Entry {
                scope,
                kind,
                name,
                defaults: Vec::new(),
                memoized: Vec::new(),
                owner,
                lambdas,
                params,
                trailing: None,
            });
            continue;
        }
        let (parameters, trailing) = match parameters.split_once(':') {
            Some((letters, t)) => {
                let t: usize = t.parse().map_err(|_| {
                    format!("api index, line {n}: a trailing closure's parameter is `:<position>`, not `:{t}`")
                })?;
                if t + 1 >= letters.len() {
                    return Err(format!(
                        "api index, line {n}: a trailing closure's parameter `:{t}` is before the last of `{letters}`"
                    ));
                }
                (letters, Some(t))
            }
            None => (parameters, None),
        };
        let (defaults, memoized) = match parameters {
            "-" => (Vec::new(), Vec::new()),
            p => p
                .chars()
                .map(|c| match c {
                    'r' => Ok((false, false)),
                    'd' => Ok((true, false)),
                    'R' => Ok((false, true)),
                    'D' => Ok((true, true)),
                    _ => Err(format!("api index, line {n}: parameters are `r`, `d`, `R` and `D` (or `-`), not `{p}`")),
                })
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .unzip(),
        };
        let owner = next("owner")?.to_string();
        entries.push(Entry { scope, kind, name, defaults, memoized, owner, lambdas: Vec::new(), params: 0, trailing });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_render_writes_parse_reads() {
        let entries = vec![
            Entry {
                scope: Scope::Target { package: "kompoz-runtime".into(), krate: "macros".into() },
                kind: Kind::Fn,
                name: "Twice".into(),
                defaults: vec![false, true],
                memoized: vec![false; 2],
                owner: "crates/core/kompoz-runtime/tests/macros.rs".into(),
                lambdas: Vec::new(),
                params: 0,
                trailing: None,
            },
            Entry {
                scope: Scope::All,
                kind: Kind::Method,
                name: "copy".into(),
                defaults: vec![true; 4],
                memoized: vec![false; 4],
                owner: "crates/core/kompoz-graphics/src/constraints.rs Constraints".into(),
                lambdas: Vec::new(),
                params: 0,
                trailing: None,
            },
            Entry {
                scope: Scope::All,
                kind: Kind::Kompozable,
                name: "Counter".into(),
                defaults: Vec::new(),
                memoized: Vec::new(),
                owner: "examples/counter/src/main.rs".into(),
                lambdas: Vec::new(),
                params: 0,
                trailing: None,
            },
            Entry {
                scope: Scope::All,
                kind: Kind::Kompozable,
                name: "Layout".into(),
                defaults: vec![true, true, false],
                memoized: vec![false, true, false],
                owner: "crates/core/kompoz-ui/src/layout/composables.rs".into(),
                lambdas: Vec::new(),
                params: 0,
                trailing: None,
            },
            Entry {
                scope: Scope::All,
                kind: Kind::Lambdas,
                name: "Button".into(),
                defaults: Vec::new(),
                memoized: Vec::new(),
                owner: "crates/libs/kompoz-material3/src/button.rs".into(),
                lambdas: vec![
                    LambdaParam { position: 0, name: "on_click".into(), shape: LambdaShape::Unit(0), kept: true },
                    LambdaParam { position: 9, name: "content".into(), shape: LambdaShape::Unit(1), kept: false },
                ],
                params: 10,
                trailing: None,
            },
        ];
        let text = render(&entries);
        assert!(
            text.contains(
                "* lambdas Button 10/0:on_click:F0,9:content:f1 crates/libs/kompoz-material3/src/button.rs\n"
            )
        );
        assert!(text.ends_with(
            "* kompozable Counter - examples/counter/src/main.rs\n\
             * kompozable Layout dDr crates/core/kompoz-ui/src/layout/composables.rs\n\
             kompoz-runtime/macros fn Twice rd crates/core/kompoz-runtime/tests/macros.rs\n\
             * method copy dddd crates/core/kompoz-graphics/src/constraints.rs Constraints\n"
        ));
        let mut back = parse(&text).unwrap();
        back.sort();
        let mut want = entries;
        want.sort();
        assert_eq!(back, want);
        assert_eq!(want.iter().map(Entry::required).collect::<Vec<_>>(), [0, 1, 0, 0, 1]);
        assert_eq!(want.iter().map(Entry::has_memoized).collect::<Vec<_>>(), [false, true, false, false, false]);
        assert!(parse("* lambdas x 1/0:a:q f").unwrap_err().contains("line 1"));
        assert_eq!(parse("* method-lambdas launch 2/1:block:A f T").unwrap()[0].lambdas[0].shape, LambdaShape::Future);
        assert!(want.iter().all(|e| !e.of_trait_object()));
        assert!(parse("* fn x rx f").unwrap_err().contains("line 1"));
        // ((stage 20) a trailing closure's parameter before the last)
        let item = parse("* kompozable DropdownMenuItem rrdd:1 crates/m.rs").unwrap();
        assert_eq!(item[0].trailing, Some(1));
        assert_eq!(item[0].defaults, [false, false, true, true]);
        assert!(render(&item).ends_with("* kompozable DropdownMenuItem rrdd:1 crates/m.rs\n"));
        assert!(parse("* fn x rd:1 f").unwrap_err().contains("before the last"));
        assert!(parse("* fn x rd:a f").unwrap_err().contains("line 1"));
        assert!(parse("# c\n\nmine fn x r f").unwrap_err().contains("line 3"));
    }

    #[test]
    fn a_function_named_as_its_trait_says_so_in_its_owner() {
        let text = "* fn TooltipState ddd crates/libs/kompoz-material3/src/tooltip.rs dyn TooltipState\n\
                    * fn TooltipStates ddd crates/libs/kompoz-material3/src/tooltip.rs dyn TooltipState\n\
                    * fn TextStyle dd crates/core/kompoz-text/src/style.rs\n\
                    * method copy d crates/a.rs dyn TooltipState\n\
                    * fn Source rd crates/b.rs dyn Source<_,_>\n\
                    * fn Source rd crates/b.rs dyn Source<T>\n";
        let entries = parse(text).unwrap();
        let dyn_ones: Vec<Option<usize>> = entries.iter().map(Entry::trait_object_args).collect();
        // (the trait's name is the function's; a method's `dyn X` owner is its impl's type; a generic trait's
        // arguments are `_`)
        assert_eq!(dyn_ones, [Some(0), None, None, None, Some(2), None]);
        assert_eq!(entries[0].owner, "crates/libs/kompoz-material3/src/tooltip.rs dyn TooltipState");
    }
}
