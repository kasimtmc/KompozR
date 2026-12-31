//! The API index: what the generator knows of the Rust API Kotlin code calls, without compiling it — names
//! (Kotlin's ↔ Rust's), parameters in order with their types and defaults, lambdas (arity, receiver, suspending),
//! receivers, what suspends, what is `#[kompozable]`, value objects and constants, properties. (stage 20) Each
//! library ships its part, a fragment (`kompoz-index/kotlin.txt`; `cargo xtask kotlin-index` writes KompozR's from
//! the sources, checked in, `--check` in CI; the format and how they are found: kompoz-api-index): the index is the
//! fragments of the libraries the crate being compiled depends on, merged ([`load`]) — a library it doesn't have
//! isn't known but by the umbrella's catalog, which says which library and feature a name needs ([`absent_library`]).
//!
//! What it reads, and the conventions the Rust API follows for it:
//!
//! - a Kotlin name is the Rust one in camelCase (`join_to_string` → `joinToString`; PascalCase and constants as
//!   they are), unless a doc line ``Kotlin: `name(param: Type = default, …)` `` names it: a Rust function Kotlin
//!   calls by another name (`println_empty` is Kotlin's `println()`, `add_at` its `add(index, element)`, several Rust
//!   functions may have one Kotlin name, told apart by their parameters), or whose Kotlin parameters have defaults
//!   (Kotlin expressions, [`Default::Kotlin`]: the generator translates them as it does any Kotlin and passes them
//!   where a call leaves them out); `vararg` marks a parameter Kotlin passes as several arguments (an array here:
//!   `listOf(1, 2)` → `list_of([1, 2])`);
//! - a Rust parameter of type `Option<T>` takes `Some(v)` for a Kotlin value and `None` for `null`;
//! - a function pointer parameter (`fn(&KompozitionLocalAccessorScope) -> T`) takes a lambda capturing nothing, its
//!   receiver a scope as a closure's is (`compositionLocalWithComputedDefaultOf { LocalX.currentValue }`);
//! - `#[named]`/`#[kompozable]` defaults are Rust expressions ([`Default::Rust`]): such a callee is called through
//!   its builder (`#[kompozable]` does that) when a call leaves them out or names them;
//! - Kotlin's overloads of a constructor that differ by their types (`Color(Int)`, `Color(Float, Float, Float)`) are
//!   one Rust function taking `impl XArgs` ([`flags::OVERLOADED`]): one argument is given as itself, several as a
//!   tuple; each overload is an item of its own ([`Kind::Overload`]) with Kotlin's parameter names, from its
//!   `impl XArgs for (…)`'s doc line;
//! - a Kotlin property read `a.b` is `a.b()`, a write `a.set_b(v)`: [`Kind::Property`] items are the fields of
//!   `#[derive(KotlinProperties)]` types ([`flags::SETTER`] where Kotlin writes them); any other getter is a method;
//! - the methods of `kompoz_runtime::kt`'s extension traits (`KtStr`, `KtList`, …) are found through their trait
//!   ([`Item::via`]), with the receivers they are implemented for unknown here: they are Kotlin's members of
//!   `String`, `Iterable`, `Map`, … (a Rust method of the same name on the type comes first in a method call: such
//!   a call goes through the trait, `KtStr::split(&s, …)`);
//! - what a type derefs to ([`DEREFS`]: a `MeasureScope`'s `Density`) is what Kotlin's supertype is: its members are
//!   the type's too (`dp.roundToPx()` in a measure block); a trait's supertraits are its Kotlin supertypes the same
//!   way (`StyleScope` → `BorderScope`, …; a `Deref<Target = Density>` supertrait → `Density`), and so are the
//!   interfaces a type implements (`impl Painter for VectorPainter`: a trait declaring methods, implemented for a
//!   named type), Kotlin's subtyping (`with(painter) { draw(size) }` on a `VectorPainter`);
//! - a generic type's type parameters ([`GENERICS`]: `Animatable<T, V>`) tell what its members' `T` is of a value's
//!   type arguments (`value` of an `Animatable<Float, …>` a `Float`); an overload's result is its impl's associated
//!   type (`type Animatable = Animatable<f32, AnimationVector1D>` for `Animatable(0f)`);
//! - a trait implemented for the closures of one signature (`impl<F: Fn(&dyn Fn())> TextFieldDecorator for F`) is a
//!   Kotlin fun interface ([`Kind::FunInterface`]): a parameter of it (`impl T`, `Rc<dyn T>`, a Kotlin function's of
//!   its type) takes a lambda, and its SAM constructor (`TextFieldDecorator { … }`) is that lambda, beside the
//!   functions of its name taking no lambda (`Style { … }` and `Style(style1, style2)`);
//! - a type Kotlin names otherwise, a nested object (`Arrangement.Absolute`), says so in a doc line ``Kotlin:
//!   `Arrangement.Absolute` `` ([`TYPES`]);
//! - a parameter of a closure's alias (`Callback`) is written out (`Rc<dyn Fn()>`); what a `macro_rules!` of the
//!   same file makes of a type's name (`transforms!(DrawScope)`) is read as written out; a `const fn` is flagged
//!   ([`flags::CONST`]: what it makes can be a `static`);
//! - a suspending twin ([`flags::ASYNC_TWIN`]) bounding a parameter by a narrower trait than its function does
//!   (`with_style_async(style: impl SuspendingBuilderStyle, …)`, `with_style(style: impl BuilderStyle, …)`) takes
//!   Kotlin's overloads whose lambdas may suspend: the others (the types implementing only the function's trait,
//!   `ParagraphStyle`) take theirs `crossinline` ([`TWIN_BOUNDS`]).

pub mod load;
pub mod overlay;
pub mod packages;

pub use kompoz_api_index::docs::ItemDoc;
pub use load::{CrateDocs, Index, Library, Table, index, install, installed, with_index};

/// Every item, sorted by Kotlin name (then crate, module, owner, Rust name).
pub static ITEMS: Table<Item> = Table(|i| &i.items);
/// What a type's values have of another's members (`impl Deref for X { type Target = Y; }`): (X, Y).
pub static DEREFS: Table<(&str, &str)> = Table(|i| &i.derefs);
/// Kotlin's names of types Rust names otherwise (`Arrangement.Absolute` → `AbsoluteArrangement`): (Kotlin, Rust).
pub static TYPES: Table<(&str, &str)> = Table(|i| &i.types);
/// (stage 20) The crate of each of [`TYPES`]: (Kotlin, crate, Rust) — `UiMediaScope.Posture` of `kompoz_ui`, whose
/// Rust name is `Posture`; each library's own, its fragment's (what a value's class is named at run time the
/// runtime has from each library itself: `kt::KtRenamed`).
pub static TYPE_CRATES: Table<(&str, &str, &str)> = Table(|i| &i.type_crates);
/// The generic types' type parameters, in order (`Animatable` → `T`, `V`).
pub static GENERICS: Table<(&str, &[&str])> = Table(|i| &i.generics);
/// The parameters suspending twins take fewer types of than their functions.
pub static TWIN_BOUNDS: Table<TwinBound> = Table(|i| &i.twin_bounds);
/// (stage 14 FINAL) The generic functions' type parameters' trait bounds: (crate, module, owner, Rust name,
/// [(parameter, bounds)]).
#[allow(clippy::type_complexity)]
pub static FN_BOUNDS: Table<(&str, &str, &str, &str, &[(&str, &str)])> = Table(|i| &i.fn_bounds);
/// The API's `pub type` aliases (name, target).
pub static ALIASES: Table<(&str, &str)> = Table(|i| &i.aliases);
/// The API's abstract and open classes Kotlin's classes derive from.
pub static BASES: Table<Base> = Table(|i| &i.bases);
/// What the API's generic types need of their type parameters: by type, each parameter's traits.
pub static PARAM_BOUNDS: Table<(&str, &[&[&str]])> = Table(|i| &i.param_bounds);
/// Kotlin's subtypes of the API's interfaces Rust has as conversions: (X, Y).
pub static SUBTYPES: Table<(&str, &str)> = Table(|i| &i.subtypes);
/// (stage 16 K5) The API's traits that are `Send` or `Sync` themselves.
pub static THREAD_SAFE: Table<&str> = Table(|i| &i.thread_safe);
/// (stage 18) The API's traits of supertraits only, nothing of their own (`StyleScope`).
pub static SUPERTRAITS_ONLY: Table<&str> = Table(|i| &i.supertraits_only);
/// (stage 16 KN) The names an import of KompozR's packages names, sorted: (Kotlin's name, the crate whose package
/// has it; `kompoz_material3` is `dev.kompozr.material3`, `kompoz_motion` `dev.kompozr.motion`).
pub static PACKAGES: Table<(&str, &str)> = Table(|i| &i.packages);
/// (stage 17 K8; stage 20: the umbrella's table, crates/core/kompoz/libraries.txt) The names of more than one crate's
/// package the umbrella crate's prelude takes from one by name: (the name, that crate). Another crate's is named by
/// its path where the prelude is the scope.
pub static PRELUDE_PICKS: Table<(&str, &str)> = Table(|i| &i.prelude_picks);
/// (stage 20) The public items of the crates' Kotlin packages the umbrella's prelude doesn't bring into scope — types,
/// free functions, values —, sorted: (Rust's name, crate, the public module a path reaches it by — `ClipboardManager`,
/// `kompoz_ui`, `platform`; `Dialog`, `kompoz_ui`, `window` —). The Kotlin syntax names them bare, as Compose code
/// does; the generated Rust names them by their paths. (A type Kotlin names otherwise is here by Rust's name: the path
/// of its Kotlin name, `TextFieldBuffer.ChangeList`, no bare name of Kotlin's.)
pub static OUTSIDE: Table<(&str, &str, &str)> = Table(|i| &i.outside);

/// (stage 20) The public items of the crates' Kotlin packages the umbrella's prelude brings into scope, by the public
/// module a path reaches each by: (Rust's name, crate, module — `FocusRequester`, `kompoz_ui`, `focus` —). What an
/// import may name them by (`import dev.kompozr.ui.focus.FocusRequester`); the generated Rust names them bare.
pub static MODULES: Table<(&str, &str, &str)> = Table(|i| &i.modules);

/// (stage 20) The modules of each crate a Kotlin import may name, by [`kompoz_api_index::importable_module`]'s rule
/// (the catalog's too): (crate, module).
pub static IMPORTABLE: Table<(&str, &str)> = Table(|i| &i.importable);

/// (stage 20) The API's public types that are `Copy` (derived or implemented; not generic), sorted.
pub static COPY: Table<&str> = Table(|i| &i.copy);

/// (stage 20, format 1.3) The API's types that are Kotlin exceptions, sorted (`impl KtThrowable for HttpException`): a
/// function giving a `Result<T, E>` of one gives `T` in Kotlin and throws `E` ([`kotlin_exception`]).
pub static EXCEPTIONS: Table<&str> = Table(|i| &i.exceptions);

/// (stage 20, format 1.3) The API's types a call gives that Kotlin awaits, and their outputs, sorted
/// (`HttpRequestBuilder`, `Result<HttpResponse, HttpException>`; [`into_future_output`]).
pub static INTO_FUTURES: Table<(&str, &str)> = Table(|i| &i.into_futures);

/// (stage 20, format 1.3) Traits' associated types of the types implementing them, sorted: (type, trait, name,
/// target) — `HttpTimeout`, `HttpClientPlugin`, `Config`, `HttpTimeoutConfig` ([`assoc_type`]).
pub static ASSOC_TYPES: Table<(&str, &str, &str, &str)> = Table(|i| &i.assoc_types);

/// (stage 20) The Kotlin classes the API's exception types are thrown as, sorted, each with its type
/// (`("ClientRequestException", "HttpException")`).
pub static EXCEPTION_CLASSES: Table<(&str, &str)> = Table(|i| &i.exception_classes);

/// (stage 20) The API's type whose values are thrown as the Kotlin exception class `class` (Ktor's
/// `ClientRequestException`: kompoz-http's `HttpException`), if one is; none where two types are.
pub fn exception_of_class(class: &str) -> Option<&'static str> {
    let mut of = EXCEPTION_CLASSES.get().iter().filter(|(c, _)| *c == class).map(|(_, t)| *t);
    let first = of.next()?;
    of.next().is_none().then_some(first)
}

/// (stage 20) Whether the API's type `name` is a Kotlin exception ([`EXCEPTIONS`]): `HttpException`, by its name or a
/// path ending in it (`crate::HttpException`).
pub fn kotlin_exception(name: &str) -> bool {
    let name = name.rsplit("::").next().unwrap_or(name).trim();
    EXCEPTIONS.get().binary_search(&name).is_ok()
}

/// (stage 20) What Kotlin's call giving a value of the API's type `name` is, awaited ([`INTO_FUTURES`]): its output's
/// Rust type, as text; none for a type Kotlin doesn't await.
pub fn into_future_output(name: &str) -> Option<&'static str> {
    let name = name.rsplit("::").next().unwrap_or(name).trim();
    let all = INTO_FUTURES.get();
    all.binary_search_by(|(t, _)| (*t).cmp(name)).ok().map(|k| all[k].1)
}

/// (stage 20) The associated type `name` of the trait `trait_` that the API's type `ty` has ([`ASSOC_TYPES`]):
/// `HttpTimeout`'s `HttpClientPlugin::Config`, `HttpTimeoutConfig`. Any trait's where `trait_` is empty.
pub fn assoc_type(ty: &str, trait_: &str, name: &str) -> Option<&'static str> {
    let all = ASSOC_TYPES.get();
    let start = all.partition_point(|(t, _, _, _)| *t < ty);
    let mut found = all[start..]
        .iter()
        .take_while(|(t, _, _, _)| *t == ty)
        .filter(|(_, tr, n, _)| *n == name && (trait_.is_empty() || *tr == trait_));
    let (_, _, _, target) = found.next()?;
    // (two traits' of one name, the trait not said: neither)
    if found.next().is_some() {
        return None;
    }
    Some(target)
}

/// (stage 20) Whether the API's type `name` is `Copy` ([`COPY`]).
pub fn is_copy(name: &str) -> bool {
    COPY.get().binary_search(&name).is_ok()
}

/// (stage 20) Where a public item the prelude doesn't bring into scope is: (crate, module) — one crate's only (a name
/// several crates have outside the prelude is left to rustc), and none where the prelude has an item of that name:
/// the bare name is the prelude's then, the other's by its import (`com.example.charts.Badge` beside Material 3's
/// `Badge`; [`crate::candidates::prelude_holders`], the one rule of what a bare name means).
pub fn outside_prelude(name: &str) -> Option<(&'static str, &'static str)> {
    let all = OUTSIDE.get();
    let start = all.partition_point(|(n, _, _)| *n < name);
    let mut found = all[start..].iter().take_while(|(n, _, _)| *n == name);
    let (_, krate, module) = found.next()?;
    if found.next().is_some() || prelude_pick(name).is_some() || !crate::candidates::prelude_holders(name).is_empty() {
        return None;
    }
    Some((krate, module))
}

/// (stage 20 WP-IDX) The umbrella's library of a crate (`kompoz_media_player` → `media`).
pub fn library_of(krate: &str) -> Option<&'static Library> {
    index().libraries.iter().find(|l| l.krate == krate)
}

/// (stage 20 WP-IDX) Whether the crate's fragment was read: the crate being compiled depends on it.
pub fn has_crate(krate: &str) -> bool {
    index().crates.binary_search(&krate).is_ok()
}

/// (stage 20 WP-IDX) The library a name of the umbrella's catalog needs where none of the crates having it is a
/// dependency (`VideoPlayerSurface` → `media`); none for a name the index has or the catalog hasn't.
pub fn absent_library(name: &str) -> Option<&'static Library> {
    let catalog = &index().catalog;
    let start = catalog.partition_point(|(n, _)| *n < name);
    let crates: Vec<&str> = catalog[start..].iter().take_while(|(n, _)| *n == name).map(|(_, k)| *k).collect();
    if crates.is_empty() || crates.iter().any(|k| has_crate(k)) {
        return None;
    }
    crates.iter().find_map(|k| library_of(k))
}

/// (stage 20 WP-IDX) The library a crate's package is (`dev.kompozr.media.player` → `media`) where the crate isn't a
/// dependency.
pub fn absent_crate(krate: &str) -> Option<&'static Library> {
    (!has_crate(krate)).then(|| library_of(krate)).flatten()
}

/// (stage 20 WP-IDX) What a name of an absent library needs, as said.
pub fn needs(name: &str, lib: &Library) -> String {
    // (the words are the API index's, which reads them back for the language server's quick fix)
    kompoz_api_index::add::needs(name, lib.library, (lib.feature != "-").then_some(lib.feature))
}

/// (stage 20) How to have an absent library, as a diagnostic's note says it: the umbrella's feature to enable, or
/// — a library that isn't KompozR's own — the dependency to add. None for a library that is always there.
pub fn needs_note(lib: &Library) -> Option<String> {
    if lib.third_party() {
        Some(format!("add it to this crate's dependencies: `{} = …` in its Cargo.toml", lib.library))
    } else if lib.feature != "-" {
        Some(format!("enable it: `kompoz = {{ …, features = [\"{}\"] }}`", lib.feature))
    } else {
        None
    }
}

/// (stage 20) The umbrella's feature a Material icon needs: `theme` the path after `Icons.` (`Outlined`,
/// `AutoMirrored.Rounded`; `Default` is `Filled`), `Icons.Outlined.Search` → `icons-outlined`; an icon of the core
/// set in a theme the `icons` library has (`Icons.Filled.Add`) that library's feature (`icons`, where the umbrella
/// gates it); none for a theme the table hasn't.
pub fn icon_feature(theme: &str, name: &str) -> Option<&'static str> {
    let (mirrored, base) = match theme.strip_prefix("AutoMirrored.") {
        Some(base) => (true, base),
        None => (false, theme),
    };
    let base = if base == "Default" { "Filled" } else { base };
    let ix = index();
    let &(_, feature, core) = ix.icon_themes.iter().find(|(t, _, _)| *t == base)?;
    if core {
        let full = if mirrored { format!("AutoMirrored.{base}") } else { base.to_string() };
        if ix.icon_core.binary_search_by(|&(t, n)| (t, n).cmp(&(full.as_str(), name))).is_ok() {
            return library_of("kompoz_material_icons_core").filter(|l| l.gated).map(|l| l.feature);
        }
    }
    Some(feature)
}

/// (stage 20 WP-IDX) The feature a name of the index needs where every crate whose package has it is of a library
/// the umbrella's features gate (the Kotlin output then calls its marker: the error is rustc's where the feature is
/// off); none where one of them is always there, or where it is only a member's name (`SemanticsMatcher.and`: a
/// name written alone may be another type's member, an infix call's).
pub fn gated_feature(name: &str) -> Option<&'static str> {
    if !lookup(name).iter().any(|i| i.owner.is_empty()) {
        return None;
    }
    let all = PACKAGES.get();
    let start = all.partition_point(|(n, _)| *n < name);
    let mut feature = None;
    for (_, k) in all[start..].iter().take_while(|(n, _)| *n == name) {
        match library_of(k) {
            Some(l) if l.gated => feature = feature.or(Some(l.feature)),
            _ => return None,
        }
    }
    feature
}

/// (stage 20 K1) The features of the gated libraries whose types have a method or property `name`: where a text uses
/// one of those libraries, a bare `name` may be its member on an implicit receiver (`install(HttpTimeout) { … }` in
/// an `HttpClient { … }` block is kompoz-http's `HttpClientConfig.install`, not another library's free `install`).
pub fn gated_member_features(name: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = lookup(name)
        .iter()
        .filter(|i| matches!(i.kind, Kind::Method | Kind::Property) && !i.owner.is_empty())
        .filter_map(|i| library_of(i.krate).filter(|l| l.gated).map(|l| l.feature))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// An item of the Rust API.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    /// Its Kotlin name: a function's, a method's, a property's, a constant's (`Red` of `Color.Red`); possibly
    /// qualified, as a doc line writes it (`PaddingValues.Absolute`).
    pub kotlin: &'static str,
    /// Its Rust name.
    pub rust: &'static str,
    pub kind: Kind,
    /// The crate it is in (`kompoz_foundation`).
    pub krate: &'static str,
    /// The module it is defined in, in its crate (`layout::padding`; the crates' preludes re-export most).
    pub module: &'static str,
    /// The type it belongs to: a method's, an associated function's or constant's, a property's, an enum
    /// entry's; empty for a free item, a trait's method or a blanket impl's.
    pub owner: &'static str,
    /// The trait it is reached through: an extension trait (`#[named(trait FoundationLayoutModifiers)]`, `KtStr`),
    /// a trait's method; for an overload, the `…Args` trait.
    pub via: &'static str,
    /// How a method takes its receiver (`None` for a function).
    pub receiver: Receiver,
    /// Its parameters in order (not the receiver); an enum entry's fields; an overload's tuple's elements.
    pub params: &'static [Param],
    /// What it gives (Rust's type, as text): a function's result, a property's or a value's type.
    pub ret: &'static str,
    /// [`flags`].
    pub flags: u16,
}

pub use kompoz_api_index::fragment::{Kind, LambdaKind, Receiver, flags};

/// A parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Param {
    /// Its Rust name (an enum entry's or a tuple's field: its place).
    pub rust: &'static str,
    /// Its Kotlin name.
    pub kotlin: &'static str,
    /// Its Rust type, as text (`impl Fn(&mut DrawScope) + 'static`, `Option<String>`).
    pub ty: &'static str,
    pub default: Default,
    /// Kotlin passes it as several arguments (`vararg`), Rust takes them as one array.
    pub vararg: bool,
    /// What it is when it is a lambda (or a nullable one, or a suspending block).
    pub lambda: Option<Lambda>,
}

impl Param {
    /// Whether a Kotlin argument named `name` is for it (see [`answers_to`]).
    pub fn answers_to(&self, name: &str) -> bool {
        answers_to(self.kotlin, self.ty, name)
    }
}

/// Whether a Kotlin argument named `name` is for a parameter of Kotlin name `kotlin` and Rust type `ty`: its own
/// name, or `color` for a `brush: impl Into<Brush>` — Compose's pairs of overloads taking a `Color` or a `Brush`
/// (`DrawScope.drawRoundRect(color = …)` and `drawRoundRect(brush = …)`) are one Rust function taking either.
pub fn answers_to(kotlin: &str, ty: &str, name: &str) -> bool {
    kotlin == name || (name == "color" && kotlin == "brush" && ty.replace(' ', "").starts_with("implInto<Brush>"))
}

/// A parameter's default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Default {
    None,
    /// `#[default(expr)]`: a Rust expression, the builder's.
    Rust(&'static str),
    /// A doc line's: a Kotlin expression for the generator to translate and pass.
    Kotlin(&'static str),
}

/// A lambda parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lambda {
    pub kind: LambdaKind,
    /// Its parameters' types (Rust's, as text): its arity is their number.
    pub inputs: &'static [&'static str],
    /// What it gives (a suspending one: what its future gives).
    pub output: &'static str,
    /// The type of its receiver when its first parameter is one (a scope: `DrawScope`, `PointerInputScope`,
    /// `SemanticsPropertyReceiver`, a builder…), Kotlin's `T.() -> R`; empty otherwise.
    pub receiver: &'static str,
    /// It suspends: it gives a future (`async move { … }`), or it is one ([`LambdaKind::Future`]).
    pub suspend: bool,
    /// Its future is boxed (`Pin<Box<dyn Future<…>>>`, an alias of one: foundation's `LocalFuture`): it gives
    /// `Box::pin(async move { … })`, Kotlin's suspending function type kept as a trait object.
    pub boxed: bool,
}

/// A parameter a suspending twin ([`flags::ASYNC_TWIN`]) takes fewer types of than its function: Kotlin's overloads
/// taking the others take their lambda `crossinline`, which can't suspend (`withStyle(ParagraphStyle)`; the twin
/// `with_style_async(style: impl SuspendingBuilderStyle, …)`, where `with_style` takes `impl BuilderStyle`). The types
/// are those the API's crates implement the twin's and the function's traits for ([`TWIN_BOUNDS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwinBound {
    /// The function's [`Item::krate`], [`Item::module`], [`Item::owner`] and [`Item::rust`].
    pub krate: &'static str,
    pub module: &'static str,
    pub owner: &'static str,
    pub rust: &'static str,
    /// The parameter's Rust name.
    pub param: &'static str,
    /// The types the twin takes there (Rust's names): Kotlin's overloads whose lambdas may suspend.
    pub suspending: &'static [&'static str],
    /// The types only the function takes there: Kotlin's overloads taking their lambda `crossinline`.
    pub crossinline: &'static [&'static str],
}

/// (stage 14 WPA) An abstract or open class of the API, or of the crate's Rust, that Kotlin's classes derive from: a
/// trait whose doc line says ``Kotlin: `abstract class ViewModel` `` (or `open class`), its methods the class's
/// members (a required one abstract, a provided one open). A required method taking nothing but `&self` and giving
/// `&State` is the base's own part a subclass holds (`view_model_impl(&self) -> &ViewModelImpl`: made by
/// `State::new(…)` of the super constructor's arguments).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Base {
    /// Kotlin's name (`ViewModel`).
    pub kotlin: &'static str,
    /// The trait (`ViewModel`).
    pub rust: &'static str,
    /// An open class (else abstract).
    pub open: bool,
    /// The trait's methods without a default body (Rust's names).
    pub required: &'static [&'static str],
    /// (stage 14 WPA-rest) A base of the second kind: the struct Kotlin's class is (`NavigationEventHandler`,
    /// `NavType`), the trait (`NavigationEventHandlerCallbacks`, `NavTypeImpl`) its open members, which a
    /// constructor of the struct takes an implementation of (`NavigationEventHandler::new(info, true, callbacks)`,
    /// `NavType::new(imp)`): a subclass's object is the struct, its overrides the implementation's; a method given
    /// the struct's object first (`handler: &NavigationEventHandler<T>`) has it as Kotlin's `this`. Empty: the trait
    /// is the class (`ViewModel`).
    pub value: &'static str,
    /// Kotlin's constructor's parameters (Kotlin's names, the doc line's `(initialInfo: T, …)`): what a
    /// constructor function takes, or a method of the trait taking nothing gives (`isNullableAllowed`).
    pub params: &'static [&'static str],
    /// The trait's associated types, Kotlin's type parameters in their order (`Value`: `NavType<T>`'s `T`).
    pub assoc: &'static [&'static str],
}

/// (stage 14 FINAL) A generic function's type parameters with their trait bounds (Rust's text, `+`-joined: empty for
/// none), in order: what a Kotlin type parameter given to it as a type argument needs (`rememberListDetailPaneScaffold
/// Navigator<T>()`'s `T: NavigatorContentKey`). Empty for one without bounds.
pub fn fn_bounds(item: &Item) -> &'static [(&'static str, &'static str)] {
    FN_BOUNDS
        .iter()
        .find(|(k, m, o, r, _)| *k == item.krate && *m == item.module && *o == item.owner && *r == item.rust)
        .map_or(&[], |e| e.4)
}

/// The base class a Kotlin name is: the translation's crate's (the overlay's) or the API's.
pub fn base(kotlin: &str) -> Option<Base> {
    overlay::current()
        .and_then(|o| o.bases.iter().find(|b| b.kotlin == kotlin).copied())
        .or_else(|| BASES.iter().find(|b| b.kotlin == kotlin).copied())
}

/// (stage 16 K3) The Rust type a value of an API's open class is when it is of that class itself, not a subclass's
/// (`Chip("x")` of `open class Chip`: a `ChipImpl`, the base's own part a plain one is): the type named after it
/// that derefs to it (`(ChipImpl, Chip)` of [`DEREFS`]).
pub fn base_value_type(kotlin: &str) -> Option<&'static str> {
    let b = base(kotlin)?;
    if !b.open || !b.value.is_empty() {
        return None;
    }
    let own = format!("{}Impl", b.rust);
    DEREFS.iter().find(|(from, to)| *from == own && *to == b.rust).map(|(from, _)| *from)
}

impl Item {
    pub fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }

    /// How many parameters a call must give (those without a default).
    pub fn required(&self) -> usize {
        self.params.iter().filter(|p| p.default == Default::None).count()
    }
}

/// The items of a Kotlin name (all of them: functions, methods of any type, overloads, properties…), in the
/// index's order.
pub fn lookup(kotlin: &str) -> &'static [Item] {
    let start = ITEMS.partition_point(|i| i.kotlin < kotlin);
    let end = start + ITEMS[start..].partition_point(|i| i.kotlin == kotlin);
    let api = &ITEMS[start..end];
    overlay::merged(kotlin, api).unwrap_or(api)
}

/// The types whose members a value of Rust type `owner` has, in the order Rust's method calls try them: itself,
/// then what it derefs to, and so on (`MeasureScope` → `Density`); a trait's supertraits, breadth first (Kotlin's
/// supertypes of an interface: `StyleScope` → `CustomStyleScope`, `StyleStateScope`, … → `Density`, …).
pub fn deref_chain(owner: &str) -> Vec<&str> {
    let mut chain = vec![owner];
    let mut next = 0;
    while next < chain.len() {
        let from = chain[next];
        for (f, to) in DEREFS {
            if *f == from && !chain.contains(to) {
                chain.push(to);
            }
        }
        // (the user's types' supertypes: their interfaces and base classes, whose members are theirs)
        for to in overlay::supertypes(from) {
            if !chain.contains(&to) {
                chain.push(to);
            }
        }
        next += 1;
    }
    chain
}

/// The Rust type a Kotlin (qualified) type name is when Rust names it otherwise (`Arrangement.Absolute` →
/// `AbsoluteArrangement`).
pub fn rust_type(kotlin: &str) -> Option<&'static str> {
    overlay::rust_type(kotlin).or_else(|| TYPES.iter().find(|(k, _)| *k == kotlin).map(|(_, r)| *r))
}

/// (stage 17 K8) The crate whose `name` the umbrella crate's prelude means, where another crate has one too
/// ([`PRELUDE_PICKS`]: `RepeatMode` is the animations', the media engine's named by its path).
pub fn prelude_pick(name: &str) -> Option<&'static str> {
    PRELUDE_PICKS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

/// (stage 18) Whether the API's `sub` is Kotlin's subtype of its interface `sup` Rust has as a conversion
/// ([`SUBTYPES`]: `HslAdjustment` of `Effect`, `TextOverlay` of `TextureOverlay`).
pub fn api_subtype(sub: &str, sup: &str) -> bool {
    SUBTYPES.iter().any(|(a, b)| *a == sub && *b == sup)
}

/// (stage 18) The API's interfaces `sub` is Kotlin's subtype of as conversions ([`SUBTYPES`]).
pub fn api_supertypes(sub: &str) -> impl Iterator<Item = &'static str> {
    SUBTYPES.iter().filter(move |(a, _)| *a == sub).map(|(_, b)| *b)
}

/// (stage 18) Whether the API's `sup` is an interface types convert to ([`SUBTYPES`]).
pub fn api_interface_of_conversions(sup: &str) -> bool {
    SUBTYPES.iter().any(|(_, b)| *b == sup)
}

/// (stage 20) The crate whose type Kotlin's name `kotlin` is, where [`TYPES`] names it (`UiMediaScope.Posture` →
/// `kompoz_ui`, beside material3-adaptive's `Posture`).
pub fn type_crate(kotlin: &str) -> Option<&'static str> {
    TYPE_CRATES.iter().find(|(k, _, _)| *k == kotlin).map(|(_, c, _)| *c)
}

/// Kotlin's name of a Rust type: what [`TYPES`] says, else the Rust one. (stage 20) A Rust name the prelude has as
/// another crate's type, one Kotlin names as Rust does (`Posture`: material3-adaptive's, the UI's being
/// `UiMediaScope.Posture`), is that one's: Rust's name ([`kotlin_type_in`] tells a crate's own).
pub fn kotlin_type(rust: &str) -> &str {
    if let Some(k) = overlay::kotlin_type(rust) {
        return k;
    }
    let named = || TYPES.iter().filter(move |(_, r)| *r == rust).map(|(k, _)| *k);
    match prelude_pick(rust) {
        Some(pick) => named().find(|k| type_crate(k) == Some(pick)).unwrap_or(rust),
        None => named().next().unwrap_or(rust),
    }
}

/// (stage 20) Kotlin's name of `krate`'s Rust type `rust` (an item's own crate's, as the index writes its types):
/// the crate's [`TYPES`] record, else [`kotlin_type`]'s.
pub fn kotlin_type_in<'a>(rust: &'a str, krate: &str) -> &'a str {
    if overlay::kotlin_type(rust).is_none()
        && let Some((k, _)) = TYPES.iter().find(|(k, r)| *r == rust && type_crate(k) == Some(krate))
    {
        return k;
    }
    kotlin_type(rust)
}

/// What a type alias names (`NavHostController` → `NavController`, Rust's text of the target): the translation's own
/// and the module table's (`typealias`, `pub type`, see [`overlay`]), then the API's ([`ALIASES`]).
pub fn alias(name: &str) -> Option<&'static str> {
    overlay::alias(name).or_else(|| ALIASES.iter().find(|(a, _)| *a == name).map(|(_, t)| *t))
}

/// The parameters `item`'s suspending twin takes fewer types of ([`TwinBound`]).
pub fn twin_bounds(item: &Item) -> impl Iterator<Item = &'static TwinBound> + use<'_> {
    TWIN_BOUNDS
        .iter()
        .filter(move |b| (b.krate, b.module, b.owner, b.rust) == (item.krate, item.module, item.owner, item.rust))
}

/// (stage 16 K5) Whether the API's trait `name` is `Send`/`Sync` — itself or through a supertrait (`Shape`;
/// `IndicationNodeFactory`'s `Indication`) —: what an object implementing it must be.
pub fn thread_safe(name: &str) -> bool {
    deref_chain(name).iter().any(|t| THREAD_SAFE.contains(t))
}

/// A generic type's type parameters, in order (`Animatable` → `["T", "V"]`).
pub fn generics(owner: &str) -> Option<&'static [&'static str]> {
    overlay::generics(owner).or_else(|| GENERICS.iter().find(|(o, _)| *o == owner).map(|(_, p)| *p))
}

/// (stage 14 FINAL-T) What an API generic type needs of its type parameters (its crate's traits bounding them, each
/// parameter's): `NavEntry` → `[["NavEntryKey"]]`.
pub fn param_bounds(owner: &str) -> Option<&'static [&'static [&'static str]]> {
    PARAM_BOUNDS.iter().find(|(o, _)| *o == owner).map(|(_, b)| *b)
}

/// (stage 20) An item's documentation for the editors (its crate's `docs.txt`, read when first asked for): its
/// description, its parameters' and the defaults Kotlin shows. None where its library has none.
pub fn docs_of(item: &Item) -> Option<&'static ItemDoc> {
    index().docs(item.krate)?.item(item.module, item.owner, item.rust)
}

/// (stage 20) A type's description for the editors (`docs.txt`'s `type` record).
pub fn type_docs(krate: &str, module: &str, rust: &str) -> Option<&'static str> {
    index().docs(krate)?.ty(module, rust)
}

/// (stage 20) The item `rust` of the type `owner` (empty: a free item), by Rust's names.
pub fn item_of(owner: &str, rust: &str) -> Option<&'static Item> {
    index().item_of(owner, rust)
}

/// The items of a Rust name, in the index's order (a scan).
pub fn by_rust(rust: &str) -> impl Iterator<Item = &'static Item> + use<'_> {
    ITEMS.iter().filter(move |i| i.rust == rust)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(kotlin: &str, owner: &str) -> &'static Item {
        lookup(kotlin)
            .iter()
            .find(|i| i.owner == owner)
            .unwrap_or_else(|| panic!("no `{kotlin}` of `{owner}` in the index"))
    }

    /// (stage 20 WP-IDX) The workspace's fragments merged: each crate's, the umbrella's table and catalog, the
    /// newer rules kept (Kotlin's own packages `dev.kompozr.*`, `vararg`, boxed futures).
    #[test]
    fn the_fragments_merged() {
        let ix = index();
        assert!(ix.errors.is_empty(), "{:?}", ix.errors);
        assert!(ix.crates.contains(&"kompoz_foundation") && ix.crates.contains(&"kompoz_media_player"));
        assert!(ix.items.iter().any(|i| i.krate == "kompoz_motion"));
        assert_eq!(crate::names::package_of("kompoz_motion"), "dev.kompozr.motion");
        assert!(lookup("listOf").iter().any(|i| i.params.first().is_some_and(|p| p.vararg)));
        assert!(ITEMS.iter().any(|i| i.params.iter().any(|p| p.lambda.is_some_and(|l| l.boxed))));
        assert_eq!(library_of("kompoz_media_player").map(|l| (l.library, l.feature)), Some(("media", "media")));
        assert_eq!(prelude_pick("Surface"), Some("kompoz_material3"));
        // (the picks are the table's, whatever their number: each sorted for the lookup, none twice)
        assert!(PRELUDE_PICKS.windows(2).all(|w| w[0].0 < w[1].0), "the picks are sorted by name, each once");
        // (every crate is a dependency here: no name needs a library)
        assert!(absent_library("VideoPlayerSurface").is_none());
        assert_eq!(gated_feature("createKompozRule"), Some("test"));
        assert_eq!(gated_feature("Modifier"), None);
    }

    #[test]
    fn sorted_for_lookup() {
        assert!(ITEMS.windows(2).all(|w| w[0].kotlin <= w[1].kotlin));
        assert!(!lookup("Text").is_empty() || !lookup("BasicText").is_empty());
        assert!(lookup("noSuchNameAnywhere").is_empty());
    }

    #[test]
    fn what_the_generator_reads() {
        // (a composable with defaults and a receiver lambda)
        let canvas = one("Canvas", "");
        assert!(canvas.has(flags::KOMPOZABLE) && canvas.krate == "kompoz_foundation");
        let on_draw = canvas.params.iter().find(|p| p.kotlin == "onDraw").unwrap().lambda.unwrap();
        assert_eq!((on_draw.receiver, on_draw.inputs.len(), on_draw.suspend), ("DrawScope", 1, false));
        // (an extension trait's method)
        let padding = lookup("padding").iter().find(|i| i.owner == "Modifier" && i.has(flags::NAMED)).unwrap();
        assert!(!padding.via.is_empty() && padding.receiver == Receiver::Value);
        // (what suspends)
        assert!(one("delay", "").has(flags::SUSPEND));
        let effect = one("LaunchedEffect", "").params[1].lambda.unwrap();
        assert!(effect.suspend && effect.kind == LambdaKind::Future);
        let pointer = lookup("pointerInput").iter().find(|i| i.owner == "Modifier").unwrap();
        let block = pointer.params.iter().find_map(|p| p.lambda).unwrap();
        assert!(block.suspend && block.receiver == "PointerInputScope");
        // (values, constants, entries, properties)
        assert_eq!(one("Modifier", "").kind, Kind::Value);
        assert_eq!(one("Red", "Color").kind, Kind::Constant);
        assert_eq!(one("Center", "TextAlign").kind, Kind::Variant);
        let width = one("width", "Size");
        assert_eq!((width.kind, width.ret), (Kind::Property, "f32"));
        assert_eq!(one("fontScale", "Density").rust, "font_scale");
        // (Kotlin's overloads as a tuple)
        assert!(one("Color", "").has(flags::OVERLOADED));
        let overloads: Vec<&Item> = lookup("Color").iter().filter(|i| i.kind == Kind::Overload).collect();
        assert!(overloads.iter().any(|o| o.params.len() == 4 && o.params[0].kotlin == "red"));
        // (the kt shims: Kotlin's names, defaults as Kotlin writes them)
        let join = lookup("joinToString").iter().find(|i| i.via == "KtList").unwrap();
        assert_eq!(join.params[0].default, Default::Kotlin("\", \""));
        assert_eq!(join.required(), 0);
        let list_of = one("listOf", "");
        assert!(list_of.params[0].vararg);
        assert!(lookup("println").iter().any(|i| i.rust == "println_empty" && i.params.is_empty()));
        assert!(lookup("add").iter().any(|i| i.rust == "add_at" && i.params.len() == 2));
        assert!(lookup("PaddingValues").iter().any(|i| i.rust == "all"));
        // (Compose's inline functions with suspending twins; a generic type's parameters; an overload's result)
        assert!(one("buildAnnotatedString", "").has(flags::ASYNC_TWIN));
        assert!(one("withStyle", "AnnotatedStringBuilder").has(flags::ASYNC_TWIN));
        assert!(!one("withAnnotation", "AnnotatedStringBuilder").has(flags::ASYNC_TWIN));
        assert!(one("translate", "DrawScope").has(flags::ASYNC_TWIN));
        // (`withStyle(ParagraphStyle)` takes its lambda `crossinline`: the twin takes only a span style)
        let bounds: Vec<_> = twin_bounds(one("withStyle", "AnnotatedStringBuilder")).collect();
        assert_eq!(bounds.len(), 1);
        assert_eq!(
            (bounds[0].param, bounds[0].suspending, bounds[0].crossinline),
            ("style", &["SpanStyle"][..], &["ParagraphStyle"][..])
        );
        assert_eq!(twin_bounds(one("translate", "DrawScope")).count(), 0);
        assert_eq!(generics("Animatable"), Some(&["T", "V"][..]));
        // (a trait's supertraits, breadth first: a style scope's members are its scopes', a Density's too)
        let chain = deref_chain("StyleScope");
        assert!(["CustomStyleScope", "DrawStyleScope", "BorderScope", "Density"].iter().all(|t| chain.contains(t)));
        assert!(chain.iter().position(|t| *t == "DrawStyleScope") < chain.iter().position(|t| *t == "BorderScope"));
        assert!(
            lookup("Animatable")
                .iter()
                .any(|i| i.kind == Kind::Overload && i.ret == "Animatable<f32, AnimationVector1D>")
        );
    }

    /// (stage 20 K1) Ktor's client in the index: `HttpException` a Kotlin exception thrown as Ktor's classes, the
    /// request builder awaited, each plugin's `Config`, the gated members a bare name may be.
    #[test]
    fn ktor_records() {
        assert!(kotlin_exception("HttpException") && kotlin_exception("crate::HttpException"));
        assert!(!kotlin_exception("String"));
        assert_eq!(exception_of_class("ClientRequestException"), Some("HttpException"));
        assert_eq!(exception_of_class("IllegalStateException"), None);
        assert_eq!(into_future_output("HttpRequestBuilder"), Some("Result<HttpResponse, HttpException>"));
        assert_eq!(into_future_output("Deferred"), None, "a `Deferred` isn't awaited by its call");
        assert_eq!(assoc_type("HttpTimeout", "HttpClientPlugin", "Config"), Some("HttpTimeoutConfig"));
        assert_eq!(assoc_type("HttpTimeout", "", "Config"), Some("HttpTimeoutConfig"));
        assert_eq!(assoc_type("HttpTimeout", "HttpClientPlugin", "Nothing"), None);
        assert!(one("get", "HttpClient").has(flags::SUSPEND));
        assert!(!one("prepareGet", "HttpClient").has(flags::SUSPEND), "a statement is executed, not awaited");
        assert!(gated_member_features("install").contains(&"http"));
        assert!(gated_member_features("noSuchNameAnywhere").is_empty());
    }
}
