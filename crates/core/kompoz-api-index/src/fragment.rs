//! (stage 20) A library's index fragment for the Kotlin front end, `kompoz-index/kotlin.txt` ([`crate::KOTLIN`]): its
//! one model and parser. The Kotlin front end reads the fragments of a build through here ([`Mode::Reader`]: a
//! library's fragment may be written for a newer KompozR than the app has), `cargo xtask kotlin-index` checks what it
//! writes and the fragments a third party wrote ([`check`], [`Mode::Strict`]), and so does the `kompoz` tool (`kompoz
//! index check`, a library author's check of the fragment they ship).
//!
//! The text format and each record's fields are the crate's documentation's ("The text format of `kotlin.txt` and
//! `umbrella.txt`"); a record read is a [`Record`].
//!
//! # The format's version
//!
//! The rule is [`crate::format`]'s; the version is the number of the fragment's first line, `kompoz-kotlin-index
//! <major>[.<minor>]` ([`header`]):
//!
//! - **1.0** (`kompoz-kotlin-index 1`, as KompozR 0.4.0's fragments have it): `crate`, `item`, `param`, `deref`,
//!   `type`, `generics`, `twin`, `fn-bounds`, `alias`, `base`, `param-bounds`, `subtype`, `thread-safe`,
//!   `supertraits-only`, `package`, `outside`, `copy`, `module`.
//! - **1.1** added `kotlin-package`: the Kotlin package a library's names are imported by, and each of its modules'
//!   that is a package of its own ([`crate::packages`]).
//! - **1.2** added `field`: a public field of a public struct, Kotlin's property read and written as the field
//!   itself (`block.level`); a parser leaving it out reads the field as a getter's call, as 1.1 did.
//! - **1.3** added `exception`, `into-future` and `assoc-type`: a type that is a Kotlin exception (a function giving
//!   a `Result` of it throws it in Kotlin), a type a call gives that Kotlin awaits (Ktor's `client.get(url)`), and a
//!   trait's associated type of a type implementing it (what a generic plugin's `P::Config` block's receiver is); a
//!   parser leaving them out reads such a `Result` as Kotlin's `Result<T>`, such a call as giving the type itself.
//!
//! A new kind of record that a parser not knowing it can leave out is a new minor: add it to [`Record`] and
//! [`Reader`], to the crate's documentation and to this list, and move [`FORMAT`]. Anything else is a new major.
//!
//! - **Strict**: the fragment says [`FORMAT`] exactly; an unknown kind of record is an error.
//! - **Reader**: a fragment of a newer minor is read, its unknown kinds of record left out ([`Reader::skipped`]); one
//!   of a newer major is refused; an unknown kind in a fragment that isn't newer is an error. A record of a known
//!   kind that doesn't read is an error in both modes, and so are fields after a record's last.

pub use crate::format::{Format, Mode, Skipped};
use crate::packages::{self, Declared};
use crate::unescape;
use std::borrow::Cow;
use std::collections::BTreeSet;

/// The format this parser is of (the module's list says what each version added).
pub const FORMAT: Format = Format::new(1, 3);
/// The first word of a fragment's first line; the format's version follows it.
pub const HEADER: &str = "kompoz-kotlin-index";

/// A fragment's first line in `format`: `kompoz-kotlin-index 1.1` (a minor of 0 isn't written: `kompoz-kotlin-index
/// 1`, as 0.4.0's fragments have it).
pub fn header(format: Format) -> String {
    match format.minor {
        0 => format!("{HEADER} {}", format.major),
        _ => format!("{HEADER} {format}"),
    }
}

/// A field of a record: the text between two tabs, unescaped.
pub type Field<'a> = Cow<'a, str>;

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A free function or an associated one (`Rect::from_center`, Kotlin's companion functions).
    Function,
    /// A method (a receiver of its owner's type, or of any type its trait is implemented for).
    Method,
    /// A Kotlin property of a `#[derive(KotlinProperties)]` type: read `x()`, written `set_x(v)`.
    Property,
    /// A `const` or `static` of a module: a value object (`Modifier`, `LocalDensity`).
    Value,
    /// An associated constant (`Color::Red`, `Dp::Hairline`).
    Constant,
    /// An enum's entry (`TextAlign::Center`).
    Variant,
    /// One of Kotlin's overloads of a function taking them as a tuple ([`flags::OVERLOADED`]).
    Overload,
    /// A Kotlin fun interface: a trait the API implements for the closures of one signature
    /// (`impl<F: Fn(&dyn Fn())> TextFieldDecorator for F`). Its one parameter is the lambda its SAM constructor
    /// (`TextFieldDecorator { innerTextField -> … }`) takes, of type `impl Trait`; what it gives is the trait's name.
    FunInterface,
}

impl Kind {
    /// Each kind by its name, as the fragments write them.
    pub const NAMES: &[(&str, Kind)] = &[
        ("Function", Kind::Function),
        ("Method", Kind::Method),
        ("Property", Kind::Property),
        ("Value", Kind::Value),
        ("Constant", Kind::Constant),
        ("Variant", Kind::Variant),
        ("Overload", Kind::Overload),
        ("FunInterface", Kind::FunInterface),
    ];
}

/// How a method takes its receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    None,
    /// `self`.
    Value,
    /// `&self`.
    Ref,
    /// `&mut self`.
    RefMut,
}

impl Receiver {
    /// Each receiver by its name, as the fragments write them.
    pub const NAMES: &[(&str, Receiver)] =
        &[("None", Receiver::None), ("Value", Receiver::Value), ("Ref", Receiver::Ref), ("RefMut", Receiver::RefMut)];
}

/// What kind of closure a lambda is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LambdaKind {
    Fn,
    FnMut,
    FnOnce,
    /// A future itself (`LaunchedEffect`'s `effect: impl Future<Output = ()>`): Kotlin's suspending block, an
    /// `async move { … }`.
    Future,
}

impl LambdaKind {
    /// Each kind by its name, as the fragments write them.
    pub const NAMES: &[(&str, LambdaKind)] = &[
        ("Fn", LambdaKind::Fn),
        ("FnMut", LambdaKind::FnMut),
        ("FnOnce", LambdaKind::FnOnce),
        ("Future", LambdaKind::Future),
    ];
}

/// What an item's flags hold.
pub mod flags {
    /// Each flag by its name, as the fragments write them.
    pub const NAMES: &[(&str, u16)] = &[
        ("KOMPOZABLE", KOMPOZABLE),
        ("INLINE", INLINE),
        ("NAMED", NAMED),
        ("SUSPEND", SUSPEND),
        ("OVERLOADED", OVERLOADED),
        ("SETTER", SETTER),
        ("REACHABLE", REACHABLE),
        ("CONST", CONST),
        ("MEMOIZED", MEMOIZED),
        ("ASYNC_TWIN", ASYNC_TWIN),
        ("TURBOFISH", TURBOFISH),
        ("RECORD", RECORD),
    ];

    /// `#[kompozable]`.
    pub const KOMPOZABLE: u16 = 1;
    /// `#[kompozable(inline)]`: it runs in its caller's scope.
    pub const INLINE: u16 = 1 << 1;
    /// `#[named]` (or a method of a `#[named]` impl, or one with a defaulted parameter): it has a builder.
    pub const NAMED: u16 = 1 << 2;
    /// It suspends: an `async fn`, or one giving a future (`delay`) or (format 1.3) a type Kotlin awaits
    /// ([`super::Record::IntoFuture`]: Ktor's `client.get(url)`): awaited in a coroutine.
    pub const SUSPEND: u16 = 1 << 3;
    /// It takes Kotlin's overloads as one `impl …Args` (see [`super::Kind::Overload`]).
    pub const OVERLOADED: u16 = 1 << 4;
    /// A property Kotlin writes: `set_x(v)`.
    pub const SETTER: u16 = 1 << 5;
    /// Every module on the way to it is public (else it is reached through a re-export, as a prelude's).
    pub const REACHABLE: u16 = 1 << 6;
    /// A `const fn`: what it makes can be a `static` (`compositionLocalOf { … }`).
    pub const CONST: u16 = 1 << 7;
    /// A parameter is `#[memoized]`: in a composable body `#[kompozable]` rewrites its calls, giving the closure
    /// passed to it its identity (and capturing for it), as it does a rewritten call's (`LocalX.provides_computed(…)`).
    pub const MEMOIZED: u16 = 1 << 8;
    /// Kotlin's inline function (a kt shim's: `with`, `let`, `forEach`, `repeat`, `map`…) with a suspending twin, a
    /// `#[doc(hidden)] async fn <rust>_async` taking its lambdas as async closures: a lambda given to it in a coroutine
    /// may suspend (Kotlin's inline lambdas suspend with their caller), the call then going to the twin, awaited.
    pub const ASYNC_TWIN: u16 = 1 << 9;
    /// It has a type parameter none of its parameters' types names (`to_route<T: Route>(&self)`, Kotlin's reified
    /// `toRoute<T>()`): Kotlin's type arguments of a call of it are its turbofish.
    pub const TURBOFISH: u16 = 1 << 10;
    /// (stage 20) A type's item ([`super::Kind::Value`]): a struct of the app's whose fields are Kotlin's properties
    /// (`#[derive(KotlinProperties)]`, every field visible), its parameters the fields in order — what Kotlin's data
    /// class constructor and `copy` name; each defaulted (`Default::default()`) when the struct has a `Default`.
    pub const RECORD: u16 = 1 << 11;
    /// (stage 20) A property that is a public field ([`super::Record::Field`]'s item): read `x.b` (a clone), written
    /// `x.b = v`. Never among an `item` record's flags: a `field` record is one.
    pub const FIELD: u16 = 1 << 12;
}

/// A parameter's default, as its record says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Default<'a> {
    None,
    /// `#[default(expr)]`: a Rust expression, the builder's.
    Rust(Field<'a>),
    /// A doc line's: a Kotlin expression for the generator to translate and pass.
    Kotlin(Field<'a>),
}

/// A lambda parameter's part of its `param` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lambda<'a> {
    pub kind: LambdaKind,
    /// Its parameters' types (Rust's, as text).
    pub inputs: Vec<Field<'a>>,
    /// What it gives.
    pub output: Field<'a>,
    /// The type of its receiver when its first parameter is one; empty otherwise.
    pub receiver: Field<'a>,
    pub suspend: bool,
    pub boxed: bool,
}

/// A record of a fragment (the crate's documentation says what each kind and field means).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record<'a> {
    Item {
        kotlin: Field<'a>,
        rust: Field<'a>,
        kind: Kind,
        module: Field<'a>,
        owner: Field<'a>,
        via: Field<'a>,
        receiver: Receiver,
        ret: Field<'a>,
        /// [`flags`].
        flags: u16,
    },
    /// A parameter of the `Item` before it.
    Param {
        rust: Field<'a>,
        kotlin: Field<'a>,
        ty: Field<'a>,
        default: Default<'a>,
        vararg: bool,
        lambda: Option<Lambda<'a>>,
    },
    Deref {
        ty: Field<'a>,
        target: Field<'a>,
    },
    Type {
        kotlin: Field<'a>,
        rust: Field<'a>,
    },
    Generics {
        ty: Field<'a>,
        params: Vec<Field<'a>>,
    },
    Twin {
        module: Field<'a>,
        owner: Field<'a>,
        rust: Field<'a>,
        param: Field<'a>,
        suspending: Vec<Field<'a>>,
        crossinline: Vec<Field<'a>>,
    },
    FnBounds {
        module: Field<'a>,
        owner: Field<'a>,
        rust: Field<'a>,
        /// (parameter, its bounds).
        bounds: Vec<(Field<'a>, Field<'a>)>,
    },
    Alias {
        name: Field<'a>,
        target: Field<'a>,
    },
    Base {
        kotlin: Field<'a>,
        rust: Field<'a>,
        open: bool,
        value: Field<'a>,
        required: Vec<Field<'a>>,
        params: Vec<Field<'a>>,
        assoc: Vec<Field<'a>>,
    },
    ParamBounds {
        ty: Field<'a>,
        /// The traits of each type parameter, in order.
        each: Vec<Vec<Field<'a>>>,
    },
    Subtype {
        sub: Field<'a>,
        sup: Field<'a>,
    },
    ThreadSafe(Field<'a>),
    SupertraitsOnly(Field<'a>),
    /// A name the crate's Kotlin package has.
    Package(Field<'a>),
    Outside {
        name: Field<'a>,
        module: Field<'a>,
    },
    Copy(Field<'a>),
    Module {
        name: Field<'a>,
        module: Field<'a>,
    },
    /// (format 1.1) The Kotlin package of the crate (`module` empty) or of one of its modules ([`crate::packages`]).
    KotlinPackage {
        package: Field<'a>,
        module: Field<'a>,
    },
    /// (format 1.2) A public field of a public struct (one not `#[derive(KotlinProperties)]`, whose fields are read
    /// through getters): Kotlin's property of it, read as the field (`x.b`, a copy of it); not written, the struct
    /// being a value Kotlin would share.
    Field {
        kotlin: Field<'a>,
        rust: Field<'a>,
        module: Field<'a>,
        owner: Field<'a>,
        ty: Field<'a>,
    },
    /// (format 1.3) A type that is a Kotlin exception (`impl kompoz_runtime::kt::KtThrowable for HttpException`): a
    /// function giving a `Result<T, E>` of it is Kotlin's function giving `T` and throwing `E` (Ktor's `body<T>()`); a
    /// lambda whose `Result<T, E>` of it Rust's closure gives is Kotlin's giving `T`. Other `Result`s stay Kotlin's
    /// `Result<T>`. And the Kotlin classes its values are thrown as (its impl's doc line, ``Kotlin:
    /// `ClientRequestException, ServerResponseException, …` ``), space-separated: what a `catch (e:
    /// ClientRequestException)` takes as the type's value; empty where none is written.
    Exception {
        ty: Field<'a>,
        classes: Field<'a>,
    },
    /// (format 1.3) A type a call gives that Kotlin awaits, and what it is then (`impl IntoFuture for
    /// HttpRequestBuilder`, doc-lined ``Kotlin: `suspend` ``; its `Output`): a function giving one suspends, its
    /// value the output (Ktor's `client.get(url)`, an `HttpResponse`).
    IntoFuture {
        ty: Field<'a>,
        output: Field<'a>,
    },
    /// (format 1.3) A trait's associated type of a type implementing it (`impl HttpClientPlugin for HttpTimeout {
    /// type Config = HttpTimeoutConfig; }`): what a generic function's `P::Config` is where its `P` is given a value
    /// of the type (`install(HttpTimeout) { … }`'s block's receiver).
    AssocType {
        ty: Field<'a>,
        trait_: Field<'a>,
        name: Field<'a>,
        target: Field<'a>,
    },
}

impl<'a> Record<'a> {
    /// The module of its crate a Kotlin import may name by this record, the one rule kompoz-kotlin's imports and the
    /// catalog's lists of importable submodules follow: an `outside` record's (a name the prelude doesn't reach, by
    /// the public module a path reaches it through), a `module` record's (one it does reach, the same), an `item` of
    /// no owner, not a method, that a public path reaches (`REACHABLE`): its module. None for the crate's root (no
    /// module) and every other record.
    pub fn importable_module(&self) -> Option<&Field<'a>> {
        let module = match self {
            Record::Outside { module, .. } | Record::Module { module, .. } => module,
            Record::Item { kind, module, owner, flags, .. }
                if owner.is_empty() && *kind != Kind::Method && flags & flags::REACHABLE != 0 =>
            {
                module
            }
            _ => return None,
        };
        (!module.is_empty()).then_some(module)
    }
}

/// The kinds of record a fragment of [`FORMAT`] has.
pub const KINDS: &[&str] = &[
    "item",
    "param",
    "deref",
    "type",
    "generics",
    "twin",
    "fn-bounds",
    "alias",
    "base",
    "param-bounds",
    "subtype",
    "thread-safe",
    "supertraits-only",
    "package",
    "outside",
    "copy",
    "module",
    "kotlin-package",
    "field",
    "exception",
    "into-future",
    "assoc-type",
];

/// A record's fields, read in order.
struct Fields<'a>(std::str::Split<'a, char>);

impl<'a> Fields<'a> {
    fn next(&mut self) -> Result<Field<'a>, String> {
        self.0.next().map(unescape).ok_or_else(|| "a field missing".to_string())
    }

    fn rest(&self) -> bool {
        self.0.clone().next().is_some()
    }

    fn flag(&mut self) -> Result<bool, String> {
        match &*self.next()? {
            "0" => Ok(false),
            "1" => Ok(true),
            f => Err(format!("`{f}` isn't a flag (`0` or `1`)")),
        }
    }

    fn count(&mut self) -> Result<usize, String> {
        let f = self.next()?;
        f.parse().map_err(|_| format!("`{f}` isn't a list's length"))
    }

    fn list(&mut self) -> Result<Vec<Field<'a>>, String> {
        let n = self.count()?;
        (0..n).map(|_| self.next()).collect()
    }

    fn named<T: Copy>(&mut self, names: &[(&str, T)], what: &str) -> Result<T, String> {
        let f = self.next()?;
        names.iter().find(|(n, _)| *n == f).map(|(_, v)| *v).ok_or_else(|| format!("`{f}` isn't {what}"))
    }

    fn flags(&mut self) -> Result<u16, String> {
        let f = self.next()?;
        let mut bits = 0;
        for name in f.split('|').filter(|n| !n.is_empty()) {
            bits |= flags::NAMES
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, b)| *b)
                .ok_or_else(|| format!("`{name}` isn't a flag of an item"))?;
        }
        Ok(bits)
    }
}

/// One record's line read (`kind`: its first field, a known one).
fn record<'a>(kind: &str, f: &mut Fields<'a>) -> Result<Record<'a>, String> {
    Ok(match kind {
        "item" => Record::Item {
            kotlin: f.next()?,
            rust: f.next()?,
            kind: f.named(Kind::NAMES, "an item's kind")?,
            module: f.next()?,
            owner: f.next()?,
            via: f.next()?,
            receiver: f.named(Receiver::NAMES, "a receiver")?,
            ret: f.next()?,
            flags: f.flags()?,
        },
        "param" => {
            let (rust, kotlin, ty) = (f.next()?, f.next()?, f.next()?);
            let default = match (&*f.next()?, f.next()?) {
                ("none", _) => Default::None,
                ("rust", d) => Default::Rust(d),
                ("kotlin", d) => Default::Kotlin(d),
                (k, _) => return Err(format!("`{k}` isn't a default's kind (`none`, `rust` or `kotlin`)")),
            };
            let vararg = f.flag()?;
            let lambda = if f.rest() {
                let kind = f.named(LambdaKind::NAMES, "a lambda's kind")?;
                let inputs = f.list()?;
                let (output, receiver) = (f.next()?, f.next()?);
                Some(Lambda { kind, inputs, output, receiver, suspend: f.flag()?, boxed: f.flag()? })
            } else {
                None
            };
            Record::Param { rust, kotlin, ty, default, vararg, lambda }
        }
        "deref" => Record::Deref { ty: f.next()?, target: f.next()? },
        "type" => Record::Type { kotlin: f.next()?, rust: f.next()? },
        "generics" => Record::Generics { ty: f.next()?, params: f.list()? },
        "twin" => Record::Twin {
            module: f.next()?,
            owner: f.next()?,
            rust: f.next()?,
            param: f.next()?,
            suspending: f.list()?,
            crossinline: f.list()?,
        },
        "fn-bounds" => {
            let (module, owner, rust) = (f.next()?, f.next()?, f.next()?);
            let n = f.count()?;
            let bounds = (0..n).map(|_| Ok((f.next()?, f.next()?))).collect::<Result<Vec<_>, String>>()?;
            Record::FnBounds { module, owner, rust, bounds }
        }
        "alias" => Record::Alias { name: f.next()?, target: f.next()? },
        "base" => Record::Base {
            kotlin: f.next()?,
            rust: f.next()?,
            open: f.flag()?,
            value: f.next()?,
            required: f.list()?,
            params: f.list()?,
            assoc: f.list()?,
        },
        "param-bounds" => {
            let ty = f.next()?;
            let n = f.count()?;
            Record::ParamBounds { ty, each: (0..n).map(|_| f.list()).collect::<Result<Vec<_>, String>>()? }
        }
        "subtype" => Record::Subtype { sub: f.next()?, sup: f.next()? },
        "thread-safe" => Record::ThreadSafe(f.next()?),
        "supertraits-only" => Record::SupertraitsOnly(f.next()?),
        "package" => Record::Package(f.next()?),
        "outside" => Record::Outside { name: f.next()?, module: f.next()? },
        "copy" => Record::Copy(f.next()?),
        "module" => Record::Module { name: f.next()?, module: f.next()? },
        "kotlin-package" => Record::KotlinPackage { package: f.next()?, module: f.next()? },
        "field" => {
            Record::Field { kotlin: f.next()?, rust: f.next()?, module: f.next()?, owner: f.next()?, ty: f.next()? }
        }
        "exception" => Record::Exception { ty: f.next()?, classes: f.next()? },
        "into-future" => Record::IntoFuture { ty: f.next()?, output: f.next()? },
        "assoc-type" => Record::AssocType { ty: f.next()?, trait_: f.next()?, name: f.next()?, target: f.next()? },
        _ => unreachable!("a kind of KINDS"),
    })
}

/// A fragment being read: its format and crate, then its records in order (an iterator: each with its line, from 1,
/// or the error of a record that doesn't read, `line 12: …`; reading stops at the first error).
pub struct Reader<'a> {
    /// The format the fragment says.
    pub format: Format,
    /// The crate whose items every record is, as Rust names it (`kompoz_foundation`).
    pub krate: Field<'a>,
    /// The records left out so far: of kinds a newer minor added ([`Mode::Reader`] only).
    pub skipped: Vec<Skipped>,
    lines: std::iter::Enumerate<std::str::Lines<'a>>,
    skip_unknown: bool,
    failed: bool,
}

impl<'a> Reader<'a> {
    /// The fragment of `text`, its first two records read: the header with its format (taken or refused as `mode`
    /// says), and the crate.
    pub fn open(text: &'a str, mode: Mode) -> Result<Reader<'a>, String> {
        let mut lines = text.lines().enumerate();
        let mut records = lines.by_ref().filter(|(_, l)| crate::is_record(l));
        let Some((n, first)) = records.next() else { return Err("an empty fragment".to_string()) };
        let format =
            first.strip_prefix(HEADER).and_then(|rest| rest.strip_prefix(' ')).and_then(Format::parse).ok_or_else(
                || format!("line {}: `{first}` isn't `{}`: the fragment's first line", n + 1, header(FORMAT)),
            )?;
        let skip_unknown = FORMAT
            .admits_for(format, mode, "this index fragment", crate::format::Reader::KOMPOZR)
            .map_err(|e| match mode {
                Mode::Strict => format!("line {}: {e} (`{}`)", n + 1, header(FORMAT)),
                Mode::Reader => format!("line {}: {e}", n + 1),
            })?;
        let krate = match records.next() {
            Some((_, l)) if l.starts_with("crate\t") && !l["crate\t".len()..].contains('\t') => {
                unescape(&l["crate\t".len()..])
            }
            Some((n, l)) => {
                return Err(format!("line {}: `{l}` isn't `crate <name>`: the record after the header", n + 1));
            }
            None => return Err("no `crate <name>` record after the header".to_string()),
        };
        Ok(Reader { format, krate, skipped: Vec::new(), lines, skip_unknown, failed: false })
    }
}

impl<'a> Iterator for Reader<'a> {
    type Item = Result<(usize, Record<'a>), String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        loop {
            let (n, line) = self.lines.by_ref().find(|(_, l)| crate::is_record(l))?;
            let mut fields = Fields(line.split('\t'));
            let kind = fields.0.next().unwrap_or("");
            if !KINDS.contains(&kind) {
                if self.skip_unknown {
                    self.skipped.push(Skipped { line: n + 1, kind: kind.to_string() });
                    continue;
                }
                self.failed = true;
                return Some(Err(format!(
                    "line {}: an unknown kind of record `{kind}` (format {}; the kinds: {})",
                    n + 1,
                    self.format,
                    KINDS.join(", ")
                )));
            }
            let read = record(kind, &mut fields).and_then(|r| match fields.rest() {
                true => Err("fields after its last (a tab in a field is written `\\t`)".to_string()),
                false => Ok(r),
            });
            return Some(match read {
                Ok(r) => Ok((n + 1, r)),
                Err(e) => {
                    self.failed = true;
                    Err(format!("line {}: a `{kind}` record doesn't read so: {e}", n + 1))
                }
            });
        }
    }
}

/// A fragment that keeps the rules ([`check`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub format: Format,
    /// The fragment's crate.
    pub krate: String,
    /// The Kotlin packages it declares: (package, module), the crate's own first.
    pub packages: Vec<(String, String)>,
    /// How many items and how many names of its packages it has.
    pub items: usize,
    pub names: usize,
    /// The records left out ([`Mode::Reader`]: of a format newer than this check knows).
    pub skipped: Vec<Skipped>,
}

/// Whether an item's record is of the form a name written alone means: a free function, a value or a fun interface
/// (a type's constructor too: a function of its name).
fn free_item(kind: Kind, owner: &str, kotlin: &str) -> bool {
    owner.is_empty() && matches!(kind, Kind::Function | Kind::Value | Kind::FunInterface) && !kotlin.contains('.')
}

/// One library's fragment checked, as its author's tools check it (`cargo xtask kotlin-index`; `kompoz index
/// check`): every record reads ([`Reader`], in `mode`), a `param` follows an item, and the packages it declares keep
/// the rules of [`crate::packages`]. For a library that isn't one of KompozR's own crates besides (what a third
/// party writes by hand):
///
/// - it declares its crate's package; a module a `kotlin-package` record names is one its records name;
/// - a free function, value or constructor an `item` records has a `package` record of its Kotlin name (else no
///   import names it), and an `outside` record of its Rust name (the umbrella's prelude brings none of a third
///   party's names into scope: the generated Rust names each by its path, `::example_charts::axis::AxisStyle`);
/// - a capitalized name of its package has an `outside` record, or a `type` record naming the Rust type it is.
///
/// The errors are each `<file>:<line>: …` (`file`: what they call the fragment).
pub fn check(text: &str, file: &str, mode: Mode) -> Result<Checked, Vec<String>> {
    let said = |e: &str| match e.strip_prefix("line ").and_then(|rest| rest.split_once(": ")) {
        Some((line, rest)) if line.bytes().all(|b| b.is_ascii_digit()) => format!("{file}:{line}: {rest}"),
        _ => format!("{file}: {e}"),
    };
    let mut reader = Reader::open(text, mode).map_err(|e| vec![said(&e)])?;
    let (format, krate) = (reader.format, reader.krate.to_string());
    let mut errors: Vec<String> = Vec::new();
    // (what the rules read of the records)
    let mut declared: Vec<(usize, String, String)> = Vec::new();
    let mut free: Vec<(usize, String, String, String)> = Vec::new();
    let mut modules: BTreeSet<String> = BTreeSet::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut outside: BTreeSet<String> = BTreeSet::new();
    let mut types: Vec<(String, String)> = Vec::new();
    let mut items = 0;
    let mut item_before = false;
    for r in reader.by_ref() {
        let (line, r) = match r {
            Ok(r) => r,
            // (what follows a record that doesn't read isn't read: the rules below would miss its records)
            Err(e) => {
                errors.push(said(&e));
                return Err(errors);
            }
        };
        if matches!(r, Record::Param { .. }) && !item_before {
            errors.push(format!("{file}:{line}: a `param` record before any `item`: it is the item's before it"));
        }
        item_before = matches!(r, Record::Item { .. } | Record::Param { .. });
        match r {
            Record::Item { kotlin, rust, kind, module, owner, .. } => {
                items += 1;
                if free_item(kind, &owner, &kotlin) {
                    free.push((line, kotlin.into_owned(), rust.into_owned(), module.to_string()));
                }
                modules.insert(module.into_owned());
            }
            Record::Package(name) => {
                names.insert(name.into_owned());
            }
            Record::Outside { name, module } | Record::Module { name, module } => {
                outside.insert(name.into_owned());
                modules.insert(module.into_owned());
            }
            Record::Type { kotlin, rust } => types.push((kotlin.into_owned(), rust.into_owned())),
            Record::KotlinPackage { package, module } => {
                declared.push((line, package.into_owned(), module.into_owned()))
            }
            _ => {}
        }
    }
    let claims: Vec<Declared> =
        declared.iter().map(|(line, package, module)| Declared { line: *line, package, module }).collect();
    errors.extend(packages::check_fragment(&krate, &claims).iter().map(|e| said(e)));
    if !packages::own_crate(&krate) {
        // (a module is one of the records' or above one)
        let known = |module: &str| {
            modules.iter().any(|m| m.strip_prefix(module).is_some_and(|rest| rest.is_empty() || rest.starts_with("::")))
        };
        for (line, package, module) in declared.iter().filter(|(_, _, m)| !m.is_empty() && !known(m)) {
            errors.push(format!(
                "{file}:{line}: `{package}` is declared the package of the module `{module}`, which no record of \
                 the fragment names (an `item`'s module, an `outside` record's)"
            ));
        }
        for (line, kotlin, rust, module) in &free {
            if !names.contains(kotlin) {
                errors.push(format!(
                    "{file}:{line}: `{kotlin}` has no `package` record (`package\\t{kotlin}`): no import names it"
                ));
            }
            if !outside.contains(rust) {
                errors.push(format!(
                    "{file}:{line}: `{rust}` has no `outside` record (`outside\\t{rust}\\t{module}`: the public \
                     module a path reaches it by, empty for the crate's root): the generated Rust names a third \
                     party's item by its path"
                ));
            }
        }
        for name in names.iter().filter(|n| n.starts_with(|c: char| c.is_ascii_uppercase())) {
            let suffix = format!(".{name}");
            let typed = |(kotlin, rust): &(String, String)| {
                (kotlin == name || kotlin.ends_with(&suffix)) && outside.contains(rust)
            };
            let item = free.iter().any(|(_, kotlin, rust, _)| kotlin == name && outside.contains(rust));
            if !outside.contains(name) && !item && !types.iter().any(typed) {
                errors.push(format!(
                    "{file}: the package's name `{name}` has no `outside` record (`outside\\t{name}\\t<module>`), \
                     nor a `type` record naming the Rust type it is: the generated Rust can't name it"
                ));
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut packages: Vec<(String, String)> =
        declared.into_iter().map(|(_, package, module)| (package, module)).collect();
    packages.sort_by(|a, b| (!a.1.is_empty(), &a.1).cmp(&(!b.1.is_empty(), &b.1)));
    Ok(Checked { format, krate, packages, items, names: names.len(), skipped: reader.skipped })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "kompoz-index/kotlin.txt";

    /// A third party's fragment, every rule kept: a composable, a class by its constructor, a function, a
    /// sub-package.
    const CHARTS: &str = "kompoz-kotlin-index 1.3\n\
                          # a library's fragment\n\
                          crate\texample_charts\n\
                          kotlin-package\tcom.example.charts\t\n\
                          kotlin-package\tcom.example.charts.axis\taxis\n\
                          item\tLineChart\tLineChart\tFunction\tchart\t\t\tNone\t()\tKOMPOZABLE|NAMED\n\
                          param\tpoints\tpoints\tVec<f32>\tnone\t\t0\n\
                          param\ton_pick\tonPick\timpl Fn(f32) + 'static\tnone\t\t0\tFn\t1\tf32\t()\t\t0\t0\n\
                          item\tAxisStyle\tAxisStyle\tFunction\taxis\t\t\tNone\tAxisStyle\tNAMED|REACHABLE\n\
                          item\tniceStep\tnice_step\tFunction\tchart\t\t\tNone\tf32\t\n\
                          item\tdescribe\tdescribe\tMethod\taxis\tAxisStyle\t\tRef\tString\tREACHABLE\n\
                          copy\tAxisStyle\n\
                          package\tAxisStyle\npackage\tLineChart\npackage\tniceStep\npackage\tdescribe\n\
                          outside\tAxisStyle\taxis\noutside\tLineChart\t\noutside\tnice_step\t\n";

    fn records(text: &str, mode: Mode) -> Result<Vec<(usize, Record<'_>)>, String> {
        Reader::open(text, mode)?.collect()
    }

    fn errors(text: &str) -> Vec<String> {
        check(text, FILE, Mode::Strict).unwrap_err()
    }

    #[test]
    fn every_kind_of_record_is_read() {
        let text = "kompoz-kotlin-index 1.3\ncrate\tkompoz_x\n\
                    item\tf\tf\tMethod\tm::n\tOwner\tVia\tRefMut\tOption<T>\tNAMED|SUSPEND\n\
                    param\ta\ta\tT\trust\tT::new()\t1\n\
                    param\tb\tb\timpl Fn()\tkotlin\t{ }\t0\tFuture\t2\tA\tB\tR\tScope\t1\t1\n\
                    deref\tA\tB\ntype\tA.B\tAB\ngenerics\tA\t2\tT\tV\n\
                    twin\tm\tO\tf\tp\t1\tA\t2\tB\tC\n\
                    fn-bounds\tm\tO\tf\t2\tT\tClone + Send\tV\t\n\
                    alias\tCallback\tRc<dyn Fn()>\n\
                    base\tViewModel\tViewModel\t1\tImpl\t1\ta\t0\t2\tx\ty\n\
                    param-bounds\tA\t2\t1\tClone\t0\n\
                    subtype\tA\tB\nthread-safe\tT\nsupertraits-only\tS\npackage\tf\noutside\tA\tm\ncopy\tA\n\
                    module\tA\tm\nkotlin-package\tcom.example.x\tm\nfield\tisTight\tis_tight\tm\tBlock\tbool\n\
                    exception\tHttpException\tClientRequestException IOException\ninto-future\tB\tResult<R, E>\nassoc-type\tP\tPlugin\tConfig\tC\n";
        let all = records(text, Mode::Strict).unwrap();
        assert_eq!(all.len(), KINDS.len() + 1, "one of each kind, two params");
        let f = |s: &'static str| Field::Borrowed(s);
        assert_eq!(
            all[0],
            (
                3,
                Record::Item {
                    kotlin: f("f"),
                    rust: f("f"),
                    kind: Kind::Method,
                    module: f("m::n"),
                    owner: f("Owner"),
                    via: f("Via"),
                    receiver: Receiver::RefMut,
                    ret: f("Option<T>"),
                    flags: flags::NAMED | flags::SUSPEND,
                }
            )
        );
        assert_eq!(
            all[2].1,
            Record::Param {
                rust: f("b"),
                kotlin: f("b"),
                ty: f("impl Fn()"),
                default: Default::Kotlin(f("{ }")),
                vararg: false,
                lambda: Some(Lambda {
                    kind: LambdaKind::Future,
                    inputs: vec![f("A"), f("B")],
                    output: f("R"),
                    receiver: f("Scope"),
                    suspend: true,
                    boxed: true,
                }),
            }
        );
        assert_eq!(
            all[7].1,
            Record::FnBounds {
                module: f("m"),
                owner: f("O"),
                rust: f("f"),
                bounds: vec![(f("T"), f("Clone + Send")), (f("V"), f(""))],
            }
        );
        assert_eq!(all[10].1, Record::ParamBounds { ty: f("A"), each: vec![vec![f("Clone")], vec![]] });
        assert_eq!(all[all.len() - 5].1, Record::KotlinPackage { package: f("com.example.x"), module: f("m") });
        assert_eq!(
            all[all.len() - 4].1,
            Record::Field {
                kotlin: f("isTight"),
                rust: f("is_tight"),
                module: f("m"),
                owner: f("Block"),
                ty: f("bool")
            }
        );
        assert_eq!(
            all[all.len() - 3].1,
            Record::Exception { ty: f("HttpException"), classes: f("ClientRequestException IOException") }
        );
        assert_eq!(all[all.len() - 2].1, Record::IntoFuture { ty: f("B"), output: f("Result<R, E>") });
        assert_eq!(
            all.last().unwrap().1,
            Record::AssocType { ty: f("P"), trait_: f("Plugin"), name: f("Config"), target: f("C") }
        );
        // (an escaped field is read back)
        let escaped = records("kompoz-kotlin-index 1.3\ncrate\tk\nalias\ta\\tb\tc\\\\d\n", Mode::Strict).unwrap();
        assert_eq!(escaped[0].1, Record::Alias { name: "a\tb".into(), target: "c\\d".into() });
    }

    #[test]
    fn importable_modules_are_the_records_paths() {
        let m = |record: &'static str| {
            let text = format!("kompoz-kotlin-index 1.3\ncrate\tk\n{record}\n");
            let all = records(&text, Mode::Strict).unwrap();
            all[0].1.importable_module().map(|m| m.to_string())
        };
        assert_eq!(m("outside\tClipboardManager\tplatform").as_deref(), Some("platform"));
        assert_eq!(m("module\tFocusRequester\tfocus").as_deref(), Some("focus"));
        assert_eq!(
            m("item\tPullToRefreshBox\tPullToRefreshBox\tFunction\tpulltorefresh\t\t\tNone\t()\tKOMPOZABLE|REACHABLE")
                .as_deref(),
            Some("pulltorefresh")
        );
        // (no public path to it, a method, a member, the root, another record)
        assert_eq!(m("item\tCarousel\tCarousel\tFunction\tcarousel::carousel\t\t\tNone\t()\t"), None);
        assert_eq!(m("item\tshape\tshape\tMethod\tchip\t\tChipDefaults\tRef\tShape\tREACHABLE"), None);
        assert_eq!(m("item\tshape\tshape\tProperty\tchip\tChipDefaults\t\tRef\tShape\tREACHABLE"), None);
        assert_eq!(m("outside\tDialog\t"), None);
        assert_eq!(m("package\tDialog"), None);
    }

    #[test]
    fn the_header_says_the_format() {
        assert_eq!(header(Format::new(1, 0)), "kompoz-kotlin-index 1");
        assert_eq!(header(FORMAT), "kompoz-kotlin-index 1.3");
        let open = |text, mode| Reader::open(text, mode).map(|r| (r.format, r.krate.to_string()));
        assert_eq!(open("kompoz-kotlin-index 1.3\ncrate\tk\n", Mode::Strict), Ok((FORMAT, "k".to_string())));
        // (0.4.0's fragments: format 1.0; a reader takes them, KompozR's own check wants its format said)
        assert_eq!(open("kompoz-kotlin-index 1\ncrate\tk\n", Mode::Reader), Ok((Format::new(1, 0), "k".to_string())));
        let older = open("kompoz-kotlin-index 1\ncrate\tk\n", Mode::Strict).unwrap_err();
        assert!(older.starts_with("line 1: this index fragment says format 1.0, older than its parser's"), "{older}");
        assert!(older.ends_with("(`kompoz-kotlin-index 1.3`)"), "{older}");
        for bad in ["", "# only a comment\n", "kompoz-index 1\n", "kompoz-kotlin-index\n", "kompoz-kotlin-index x\n"] {
            assert!(open(bad, Mode::Reader).is_err(), "{bad:?}");
        }
        assert_eq!(
            open("kompoz-kotlin-index 1.3\nitem\tx\n", Mode::Reader).unwrap_err(),
            "line 2: `item\tx` isn't `crate <name>`: the record after the header"
        );
        assert!(open("kompoz-kotlin-index 1.3\n", Mode::Reader).unwrap_err().starts_with("no `crate <name>`"));
    }

    #[test]
    fn a_reader_leaves_out_a_newer_minors_kinds_and_refuses_a_newer_major() {
        let newer = "kompoz-kotlin-index 1.4\ncrate\tk\npackage\tA\nsealed\tA\tB\ncopy\tA\n";
        let mut reader = Reader::open(newer, Mode::Reader).unwrap();
        let read: Vec<_> = reader.by_ref().collect::<Result<_, _>>().unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(reader.skipped, [Skipped { line: 4, kind: "sealed".into() }]);
        // (strict: the parser's format exactly)
        let strict = Reader::open(newer, Mode::Strict).err().unwrap();
        assert!(strict.starts_with("line 1: this index fragment says format 1.4, newer than its parser's"), "{strict}");
        assert_eq!(
            Reader::open("kompoz-kotlin-index 2\ncrate\tk\n", Mode::Reader).err().unwrap(),
            "line 1: this index fragment (format 2.0) is newer than this KompozR understands (format 1.3): update \
             KompozR"
        );
        // (an unknown kind in a fragment that isn't newer is a mistake in it, in both modes)
        for mode in [Mode::Reader, Mode::Strict] {
            let e = records("kompoz-kotlin-index 1.3\ncrate\tk\nsealed\tA\n", mode).unwrap_err();
            assert!(e.starts_with("line 3: an unknown kind of record `sealed` (format 1.3; the kinds: item, "), "{e}");
        }
        let old = records("kompoz-kotlin-index 1\ncrate\tk\nsealed\tA\n", Mode::Reader).unwrap_err();
        assert!(old.starts_with("line 3: an unknown kind of record `sealed` (format 1.0;"), "{old}");
    }

    #[test]
    fn a_record_that_doesnt_read_is_an_error_with_its_line() {
        let of = |record: &str| {
            records(&format!("kompoz-kotlin-index 1.3\ncrate\tk\n\n{record}\ncopy\tA\n"), Mode::Reader).unwrap_err()
        };
        assert_eq!(of("package"), "line 4: a `package` record doesn't read so: a field missing");
        assert_eq!(
            of("package\tA\tB"),
            "line 4: a `package` record doesn't read so: fields after its last (a tab in a field is written `\\t`)"
        );
        assert_eq!(
            of("item\tf\tf\tFunktion\t\t\t\tNone\t()\t"),
            "line 4: a `item` record doesn't read so: `Funktion` isn't an item's kind"
        );
        assert!(of("item\tf\tf\tFunction\t\t\t\tNone\t()\tNAMED|FAST").ends_with("`FAST` isn't a flag of an item"));
        assert!(of("item\tf\tf\tFunction\t\t\t\tself\t()\t").ends_with("`self` isn't a receiver"));
        assert!(
            of("param\ta\ta\tT\tmaybe\t\t0").ends_with("`maybe` isn't a default's kind (`none`, `rust` or `kotlin`)")
        );
        assert!(of("param\ta\ta\tT\tnone\t\tyes").ends_with("`yes` isn't a flag (`0` or `1`)"));
        assert!(of("generics\tA\ttwo\tT").ends_with("`two` isn't a list's length"));
        assert!(of("generics\tA\t2\tT").ends_with("a field missing"));
        assert!(of("kotlin-package\tcom.example.x").ends_with("a field missing"));
        // (reading stops at the first error)
        let mut reader = Reader::open("kompoz-kotlin-index 1.3\ncrate\tk\ncopy\ncopy\tA\n", Mode::Reader).unwrap();
        assert!(reader.next().unwrap().is_err());
        assert!(reader.next().is_none());
    }

    #[test]
    fn a_third_partys_fragment_that_keeps_the_rules() {
        let checked = check(CHARTS, FILE, Mode::Strict).unwrap();
        assert_eq!((checked.format, checked.krate.as_str()), (FORMAT, "example_charts"));
        assert_eq!(
            checked.packages,
            [
                ("com.example.charts".to_string(), String::new()),
                ("com.example.charts.axis".to_string(), "axis".to_string())
            ]
        );
        assert_eq!((checked.items, checked.names), (4, 4));
        assert!(checked.skipped.is_empty());
        // (one of KompozR's own: no package declared, no `outside` wanted of what its prelude has)
        let own = "kompoz-kotlin-index 1.3\ncrate\tkompoz_x\n\
                   item\tColumn\tColumn\tFunction\tlayout\t\t\tNone\t()\tKOMPOZABLE\n";
        assert_eq!(check(own, FILE, Mode::Strict).unwrap().packages, []);
    }

    #[test]
    fn a_third_partys_package_rules() {
        // (no package of its own)
        let none = CHARTS.replace("kotlin-package\tcom.example.charts\t\n", "");
        assert_eq!(errors(&none).len(), 1);
        assert!(errors(&none)[0].starts_with(
            "kompoz-index/kotlin.txt: the library `example_charts` declares no Kotlin package of its own: a \
             `kotlin-package <package>` record"
        ));
        // (KompozR's, Compose's, Kotlin's, Android's)
        for (claimed, whose) in [
            ("dev.kompozr.charts", "KompozR's own"),
            ("androidx.compose.charts", "Compose's and AndroidX's"),
            ("kotlin.charts", "Kotlin's"),
            ("android.charts", "the JVM's and Android's"),
        ] {
            let text = CHARTS.replace("com.example.charts\t\n", &format!("{claimed}\t\n"));
            assert_eq!(
                errors(&text),
                [format!(
                    "kompoz-index/kotlin.txt:4: `{claimed}` is {whose} package: a library declares one of its own \
                     (its reverse domain, `com.example.charts`)"
                )]
            );
        }
        // (a module no record names)
        let module = CHARTS.replace("\taxis\nitem", "\taxes\nitem");
        assert_eq!(
            errors(&module),
            ["kompoz-index/kotlin.txt:5: `com.example.charts.axis` is declared the package of the module `axes`, \
              which no record of the fragment names (an `item`'s module, an `outside` record's)"]
        );
        // (one of KompozR's own names declaring one)
        let own = CHARTS.replace("crate\texample_charts", "crate\tkompoz_charts");
        assert!(
            errors(&own)[0].contains(":4: `kompoz_charts` is one of KompozR's own crates' names"),
            "{:?}",
            errors(&own)
        );
    }

    #[test]
    fn a_third_partys_items_are_named_by_their_imports_and_paths() {
        let no_package = CHARTS.replace("package\tLineChart\n", "");
        assert_eq!(
            errors(&no_package),
            ["kompoz-index/kotlin.txt:6: `LineChart` has no `package` record (`package\\tLineChart`): no import \
              names it"]
        );
        let no_outside = CHARTS.replace("outside\tnice_step\t\n", "");
        assert_eq!(
            errors(&no_outside),
            ["kompoz-index/kotlin.txt:10: `nice_step` has no `outside` record (`outside\\tnice_step\\tchart`: the \
              public module a path reaches it by, empty for the crate's root): the generated Rust names a third \
              party's item by its path"]
        );
        // (a type that is only a name of the package)
        let class = CHARTS.replace("package\tdescribe\n", "package\tdescribe\npackage\tChartStyle\n");
        assert_eq!(
            errors(&class),
            ["kompoz-index/kotlin.txt: the package's name `ChartStyle` has no `outside` record \
              (`outside\\tChartStyle\\t<module>`), nor a `type` record naming the Rust type it is: the generated \
              Rust can't name it"]
        );
        assert!(check(&format!("{class}outside\tChartStyle\t\n"), FILE, Mode::Strict).is_ok());
        assert!(check(&format!("{class}type\tChartStyle\tStyle\noutside\tStyle\t\n"), FILE, Mode::Strict).is_ok());
        // (a param before any item; a record that doesn't read: its line)
        let param = CHARTS.replace("item\tLineChart", "param\ta\ta\tT\tnone\t\t0\nitem\tLineChart");
        assert!(errors(&param)[0].starts_with("kompoz-index/kotlin.txt:6: a `param` record before any `item`"));
        let bad = CHARTS.replace("copy\tAxisStyle\n", "copy\n");
        assert_eq!(errors(&bad), ["kompoz-index/kotlin.txt:12: a `copy` record doesn't read so: a field missing"]);
    }
}
