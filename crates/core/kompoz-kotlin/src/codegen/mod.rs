//! The Rust a Kotlin file becomes: items `#[kompozable]` then processes, so
//! identity, restarting and skipping, builders, captures and memoized lambdas are the Rust syntax's own. Every token
//! gets the span of the Kotlin it comes from (`SpanMap`): rustc's errors and `#[track_caller]`'s call sites land on
//! Kotlin lines.
//!
//! What is translated (the core, from stage 9; stage 14's classes and the rest below):
//!
//! | Kotlin | Rust |
//! |---|---|
//! | `@Kompozable fun Name(p: T = d)` | `#[kompozable] pub fn Name(#[default(d)] p: T)`; `inline` → `#[kompozable(inline)]` |
//! | `fun name(…): R = e` / `{ … }` | `#[named] fn name(…) -> R` (`#[named]` when a parameter has a default); its body in `named_args!` |
//! | `fun Recv.name(…)` | a method of `#[named(trait RecvNameExt)] impl Recv` (see below) |
//! | `val NAME: T = e`, `val NAME = e` (top level) | `const` (numbers, booleans, characters, a string literal), a `static` (what a `const fn` makes: `compositionLocalOf { … }`, known by its address), else a `thread_local!` made at first read; its type its value's when not written (a generic's told by a lambda's value or a type argument), a camelCase name in snake_case |
//! | a name whose declaration isn't seen (another file's `val`, a Rust `thread_local!` or constant) | `kt::top_level!(name)`: a thread-local's value, or the value, cloned; a property of it `kt::top_level_with!(Name, |v| v.prop())`, lent in place; an infix on it in place (`Name.provides(v)`) |
//! | `Int Long Float Double Boolean Char String Unit` | `i32 i64 f32 f64 bool char String ()` |
//! | `T?`, `List<T>`, `Map<K, V>`, `Set<T>`, `Pair<A, B>` | `Option<T>`, `Vec<T>`, `kt::KtMap<K, V>`, `kt::KtSet<T>`, `(A, B)` |
//! | `MutableList<T>`, `MutableMap<K, V>`, `MutableSet<T>` (`ArrayList`, `HashMap`, …) | `kt::MutableList<T>`, `kt::MutableMap<K, V>`, `kt::MutableSet<T>`: one shared object, as Kotlin's (`collections`) |
//! | (stage 16) a function's `List<T>`/`Set<T>`/`Map<K, V>` parameter or result, a `val` of one holding a mutable one | `kt::ListView<T>`, `kt::SetView<T>`, `kt::MapView<K, V>` (a parameter's `impl Into<…>`): the caller's object, a mutable one seen changing (`collections`) |
//! | parameter `String`, `T?`, `(A) -> R` | `impl Into<String>`, `impl Into<Option<T>>`, `impl Fn(A) -> R + 'static` |
//! | parameter of an interface the API has as a trait (`shape: Shape`) | its object shared as the API holds it (`Arc<dyn Shape>`) |
//! | `val x = e`, `var x = e` | `let x = e;`, `let mut x = e;` (a value read again is cloned: Kotlin shares values) |
//! | `var x by remember { mutableStateOf(0) }` | `let x = remember(|| mutable_state_of(0));`, reads `KtDelegate::get_value(&x)`, writes `KtMutableDelegate::set_value(&x, v)`, `x++` → `post_inc(&x)` |
//! | `rememberUpdatedState(v)` | `remember_updated_state!(v)` (a macro: Kotlin's `==` of `v` — its type's `==`, an `Rc`'s instance, or never — read where its type is known), a `State<T>` |
//! | `"a $b ${c}"` | `kt::template!("a ", b, c)` (Kotlin's `toString()` of each) |
//! | `1`, `1L`, `1f`, `1.0`, `0xFF`, `16.dp` | `1`, `1_i64`, `1_f32`, `1.0`, `0xFF`, `16.dp()` |
//! | `a..b`, `a until b`, `a downTo b`, `r step n`, `x in r` | `kt::range_to`, `kt::until`, `kt::down_to`, `kt::step`, `kt::is_in` |
//! | `a?.b`, `a ?: b`, `a!!`, `null` | `kt::safe!(a, |it| it.b())`, `kt::elvis(a, || b)` (a `match` for `?: return`), `kt::not_null(a)`, `None` |
//! | `if (x != null)` on a local | `if let Some(x) = x.clone()` (Kotlin's smart cast) |
//! | `when (x) { a, b -> …; in r -> …; else -> … }` | an `if` chain on the subject |
//! | `for (x in xs)`, `while`, `do … while`, labels | `for x in KtIterable::kt_iter(&xs)` (a range as it is), `while`, `loop`, `'label:` |
//! | `f(a, name = b) { … }` | `f(a, name = b, last = || …)`: named arguments and defaults through the callee's builder |
//! | `a.b`, `a.b = v` | `a.b()`, `a.set_b(v)` (properties one form); `Type.X` → `Type::X`; `Modifier.Companion` → `Modifier`; a nested object Rust names otherwise (`Arrangement.Absolute.Left` → `AbsoluteArrangement::Left`) |
//! | an argument of another type than its parameter's | what converts it: `Into::into` (a `Stroke` given as a `DrawStyle`), `Rc::new`/`Arc::new` (a value given as an interface), `as i32` (another integer type given as an `Int`), `&v` (a list given as a slice) |
//! | Kotlin's standard members (`xs.map { }`, `s.length`) | the kt shims' traits, by the receiver's type when it is known (`KtList::map(&xs, |it| …)`) |
//! | lambdas | closures: borrowing where the callee runs them before returning (Kotlin's inline functions), else capturing clones (`#[kompozable]` does that for the calls it rewrites); a shared one (`Callback`, `Rc<dyn Fn(&T)>`) made one, its parameters typed; a parameter given a `&mut` (`state.update { it.add(…) }`) reborrowed |
//! | receiver lambdas (`Canvas { drawCircle(…) }`) | a closure taking the scope (`|this| this.draw_circle(…)`): free names that are its members resolve through it |
//! | suspend lambdas (`LaunchedEffect(k) { delay(1) }`) | `async move { delay(1).await }`: known suspending calls are awaited |
//! | an inline function's lambda that suspends in a coroutine (`with(a) { animateTo(1f) }`, `xs.forEach { delay(1) }`) | an async closure to the kt shim's suspending twin, awaited: `kt::with_async(a, async \|this\| this.animate_to(1.0).await).await` |
//! | `a?.f()`, `a ?: b` whose `f`/`b` suspends | `kt::flatten!(kt::safe_async(a, async \|it\| it.f().await).await)`, `kt::elvis_async(a, async \|\| b).await` |
//!
//! Extension functions: `fun Modifier.framed(width: Dp = 2.dp): Modifier` is a method of an extension trait,
//! `#[named(pub trait ModifierFramedExt)] impl Modifier { fn framed(self, #[default(2.dp())] width: Dp) -> Modifier }`:
//! one trait per function (two files may extend one type with functions of their own), named after the receiver
//! and the function, as visible as the function; `#[named]` gives it named arguments and defaults at its calls. A
//! call (`Modifier.framed()`, or `framed()` inside another extension of `Modifier`) is a method call: the trait is
//! in scope where the function is (Rust code elsewhere imports it, as Kotlin imports an extension).
//!
//! Kotlin's imports are checked (stage 16 KN, [`crate::names`]: KompozR's packages, `dev.kompozr.material3.Text`, not
//! Compose's) but not translated, nor is the package: the names come from the Rust module's own `use`s (the
//! prelude: `use kompoz::prelude::*;`), the kt shims' traits from a `use` the generated bodies have.
//!
//! Stage 14 adds Kotlin's classes (`class`, `hierarchy`, `object_expr`) and its functions and control flow: exceptions
//! (`exceptions`: `try`/`catch`/`finally`, `throw`, on unwinding — the program needs `panic = "unwind"`), overloads
//! (`overloads`), operator and infix functions (`operators`), properties by delegates, with accessors, `lateinit`,
//! top-level `var`s and extension properties (`property`), local and anonymous functions, callable references and
//! Kotlin's capture of `var`s by reference (`capture`), jumps out of inline lambdas and inline functions' suspending
//! twins (`jumps`), varargs and spreads, nullable and suspending function types. What isn't translated is an error at
//! the Kotlin construct, saying so.
//!
//! Stage 15's closing adds the Android APIs Compose's samples use, on every platform: `LocalConfiguration` and
//! `LocalContext` (an `android.content.res.Configuration`: the activity's on Android, the window's elsewhere;
//! `createConfigurationContext`), android.os's `Build` (`Build.VERSION.SDK_INT`: the system's on Android, elsewhere the
//! level KompozR's Android side is compiled against) and `LocaleList` (`AndroidLocaleList`, by the import, as
//! `java.util.Locale` is `JavaLocale`), activities (`class MyActivity : ComponentActivity()` an API base, `LocalActivity`
//! the app's, material3-window-size-class's `calculateWindowSizeClass(activity)`), `Parcelable` (a class implementing it
//! saved as what it writes into its parcel, read back by its `CREATOR`; kotlin-parcelize's `@Parcelize` written for it)
//! and resources by id (`R.drawable.cat_1` an `Int`, `painterResource(id)`).
//!
//! Stage 16 translates the statements and expressions left: an assignment or increment through a safe call (`a?.b =
//! v`, `a?.b += v`, `a?.b++`: `a` bound once and lent, nothing done — the value not evaluated — where it is null;
//! `stmt::safe_target`) or to a parenthesized place, `a[k]++` of a type with keyed `get`/`set`, a local function's
//! `vararg` (its arguments gathered in a `Vec`), any infix function (the call `a.f(b)` it is), an extension property
//! of a function type (a trait implemented for every `Fn` of it), local classes in any block, member, accessor or
//! init block (hoisted, their names seen in their block: `class::find_locals`, `Gen::enter_block_locals`), a value's
//! class literal (`x::class`: `KClass::of_value`, the runtime class), jumps out of an annotated lambda or an
//! operator's or infix function's (`jumps`), and the suspending twins of every inline function of the file (an
//! extension's, a generic one's, with defaults, a vararg or `suspend`). What Kotlin itself refuses — a local
//! extension property or a local with accessors, a destructuring declaration without a value or at the top level,
//! a local type alias, `break` outside a loop, `super` alone, a place that isn't one — is an error saying it is
//! Kotlin's rule.
//!
//! Stage 16 translates the class side's rest: `tailrec` functions (`tailrec`: their tail calls a loop), modifiers
//! (`expect` and `external` declarations have their bodies elsewhere — an `external fun` is a Rust function of the
//! module —, `actual` ones are as written, `inline class` is a value class; what Kotlin doesn't allow is its error),
//! `protected` members (the crate's, a use outside the class and its subclasses Kotlin's error: `visibility`),
//! extensions of nullable types (of `Option<T>`, `this` smart-cast as a local: `this_name`) and of function types
//! (of every closure of the type), member extensions — functions and properties (`class::ext_property`) — of the
//! crate's classes and in interfaces, composable members of generic classes, interfaces and open classes (a trait's
//! composable through the object's shared value, not restartable on its own as Compose's open composables aren't),
//! an interface's `var` with accessors, constructors delegating to `super` (a class without a primary constructor,
//! open ones too: their objects made in Kotlin's order), a generic sealed class's cases of other type arguments
//! (held as its shared object), nested types of type arguments (`Map.Entry<K, V>` a pair), a nested class's
//! constructor by its own name only where Kotlin sees it, enum classes with state
//! (`var`s, stored properties, `init` blocks, secondary constructors, entry bodies of their own: `class::enum_state`)
//! and object expressions with state (`init` blocks, stored and accessor overrides, `I by value`, suspending and
//! composable overrides; one with a generic function a local class given what it uses). Destructuring members,
//! `@Parcelize`/`@Serializable` constructor parameters that aren't properties and the like are Kotlin's (or its
//! plugins') errors.
//!
//! Stage 16 K3 gives the rest Kotlin's semantics: a local class (and an object expression made one) sees what its
//! function has — its `val`s' values, its `var`s shared, delegated locals, local functions, the implicit receivers
//! around it (`class::captures`: given where it is constructed, `kt::capturing`); object expressions anywhere (in a
//! member, an accessor, an initializer) are classes where they must be: a generic override or a member extension of
//! the user's interface, an inner class, their own members used from outside; a `var` overriding an API base's `open
//! val`; a lambda given by name to a call `#[kompozable]` rewrites shares the `var`s it changes; `super@Outer.f()`;
//! `KClass.simpleName`/`qualifiedName` Kotlin's names (`kt::kt_class_named`: a local class's qualified name null, an
//! object expression's no name); a nested class's own name in a type outside its outer class the API's type of that
//! name; a generic composable member of an interface (a `#[track_caller]` method of its extension trait, the classes'
//! overrides called by the object's class, as other generic members are) and a generic override in an intermediate
//! open class (`generic_dispatch`: each object's nearest override); a generic class's constructor typed by the type
//! wanted (`val x: Keeping<Animal> = Keeping.Value(Dog())`) or by its type argument; a generic composable's lambda
//! parameters typed by an argument holding its type parameter (`state: ChipTextFieldState<T>`); an API open class as
//! a value's type its own part's (`Chip` → `ChipImpl`); `Parcelable.Creator<P>` of a non-null `P` (`newArray`'s
//! `Array<P?>`, `kt::KtNullArray`); `DelegatingNode` (`delegate`/`undelegate`), `shouldAutoInvalidate`, `node`,
//! `invalidateMeasurement`/`Placement`/`Semantics` of `Modifier.Node` classes; read-only collections as views of the
//! caller's object (below).
//!
//! (Stage 16 K4) `x::class` of a value held as an API interface's trait object (`val s: Shape`, an `Arc<dyn Shape>`;
//! a `Box<dyn ModifierNode>`) is its object's class, as Kotlin's: the API's traits standing for Kotlin's interfaces
//! and abstract classes have `kt::KtClassOf` as a supertrait (the index's supertypes of the trait reach it), which
//! `KClass::of_value(&*s)` asks — `RoundedCornerShape` for the API's class, a user's class its Kotlin names, `==` by
//! the object's class. A trait without it (a scope, an extension trait) is asked of its holder, as before.
//! Stage 16 K4 also gives the variance (`out T`/`in T`) of interfaces and plain classes (an adapter of the object:
//! `variance`), a mutable map's entries as Kotlin's `MutableEntry`s (`setValue` the map's: `kt::MutableEntry`), and
//! navigation3's keys of `Any` (`NavDisplay`'s `T` `Any` by its other arguments — a `SceneStrategy<Any>` —: a back
//! stack of `NavKey`s given seen as one of `Any`, `nav_keys_as_any`, Kotlin's `List<NavKey>` a `List<Any>`).
//!
//! (Stage 16 K5) Variance adapters of every interface (composable, generic — through an erased form the extension
//! trait's dispatch asks first — and member extension members, the API's interfaces above it) and every plain class
//! (base classes' parts, delegations, delegated properties, inner and local classes: views of the object's state); a
//! lambda given to a user's interface's function-typed member is kept (it captures and shares the locals, as
//! Kotlin's); a generic user class's members typed through its value's type arguments (`s.all.map { }` of a
//! `Source<Animal>`, a lambda's parameter), a constructor's written type arguments kept (`Holder<Int, String>(4)`), a
//! property of no written type holding the type parameters its initializer's type names; a user's member named as a
//! scope function (`run`, `apply`) called as Kotlin's member before the extension; `withContext(Dispatchers.IO)`
//! running its suspending block on a worker (kompoz-coroutines' `with_context_background`).
//!
//! (Stage 16 K6) What the guide and the macro packages found: an object expression's struct takes the type
//! parameters of the function and class around it (`outer_generics`; Rust's items can't use their function's), and
//! a local class (or an object expression made one) lifts them as its own (`UserClass::lifted`: its uses name them,
//! its constructions are of them, its captures' struct too); an object expression's closures using the object of
//! the member they are made in hold it (`__kz_self`, as a kept lambda does); the trait of a sealed interface's or
//! open class's members takes another name where a nested type has its `…Open` one (`UserClass::open`); an `if`/
//! `when` of values of different user types is of the type they all are, each branch's value made one
//! (`Want::to`, `Gen::common_supertype`: Kotlin's least upper bound); a call whose name is a local of a type that
//! can't be called is the receiver's member, extension or kt shim of that name (`filter { }` beside a parameter
//! `filter`); a list plus an element takes a clone of a local (the lambda may run again); a lambda or a function
//! reference given where the API takes `impl Content` is a composable (`kompozable_lambda!`); `is`/`as?`/`when` of a
//! case the API has as an enum's variant (`DragData.Text`) match the variant, the value keeping the enum's type;
//! `T : Comparable<T>` is Rust's `PartialOrd`.
//!
//! (Stage 17 K7) The stage 16 leftovers: a final class's or an object's property declared without a value (`val x:
//! Int`, then `init { x = … }` or a secondary constructor's `x = …`) an empty cell its initializers set — a `val`'s
//! through a hidden setter initializing it once, assigning it elsewhere Kotlin's error; a generic class's object and
//! a lifted local class of a generic function name their Kotlin class (`kt_class_named::<Self>`); the type
//! parameters a generic class's object expressions show in an accessor bounded as their uses need (`generics`
//! walks object expressions' members); Kotlin's numeric promotion in compound assignments (`Long += Int`, `Float -=
//! Int`); a number's operator functions called by name operators (`n?.plus(1)`, `x.times(2f)`); a set's or map's
//! maker with its type arguments typing a property (`val counts = mapOf<Int, Int>()`); `Int.MAX_VALUE` an `Int`
//! where a value is peeked (an `if` of it given to a `usize` parameter); a lambda value's result type (`val make =
//! { k: Int -> object : Mapper { … } }`, `make(5).map { … }`); a member property's value, and `this.x = v`, made the
//! property's type (a class's object its interface's, a mutable list a `List`'s).
//!
//! (Stage 17 K8) K7's leftovers: a data class with a base class gives the properties its initializers set an empty
//! cell of the value made first (`__kz_v.set_x(…)`); a nullable compared with a value lends it (`kt::eq_nullable(&o,
//! &x)`, `x` still the code's); a type name two crates have (`RepeatMode`: the prelude's the animations', the media
//! engine's too) is named by its crate's path where the item found is the other crate's (`::kompoz::media_engine::
//! RepeatMode::ALL`), and the file's import of the other makes it a `use` of the file; an interface's companion
//! constant Rust keeps free is read so (`VideoPlayerState.MAX_PLAYBACK_SPEED`, a doc line naming it); the private
//! functions of the Rust file the Kotlin is in are known as the crate's `pub` ones (`Options::call_file`), their
//! `&str` parameters lent Strings.
//!
//! (Stage 17 K10) Kotlin's `private` is the file's, Rust's the module's: of the calling file's private functions the
//! Kotlin sees those of the Rust module its call is in (`Options::call_line`, the module table's calls), not a
//! sibling inline module's. `==` is the left object's `equals` whatever the right one's class: a class's `__kz_eq`
//! gives its `equals` (its own or a base class's) the other object as `Any` (`kt::kt_object_rc`, its class's casts
//! answering `Rc<dyn KtObject>`), two objects of classes of one base are compared as its shared objects
//! (`Dog("x") == Animal("x")`), objects held as `Any` through their class's registration; an open class's or an
//! interface's shared objects are `Eq` and `Hash` (their classes' `hashCode()`), and a value of a class given where a
//! collection holds them (`set.add(Dog("a"))`, `map[Animal("k")]`, `x in set`, `mapOf<Animal, Int>(…)`) is made one.
//! The API's enums' Kotlin text is their entries' names (`kotlin_names.rs` of each crate, from `cargo xtask
//! kotlin-index`).
//!
//! Where the Rust differs from Kotlin, on purpose:
//!
//! - A data class is a Rust value (`#[derive(Clone, PartialEq)]`, its copies Rust's): `==` compares it as Kotlin's
//!   does, `===` of two data class values is an error (they have no identity of their own; compare them with `==`).
//!   A plain class, an object and a mutable collection are shared objects, `===` their identity.
//! - A read-only `List`/`Set`/`Map` is a value where it is one's own (a local made of `listOf`, a data class's
//!   property); where Kotlin would share the caller's object — the file's functions' parameters and results, a `val`
//!   (local, top-level, a class's) of a mutable one, a `MutableMap`'s `keys`/`values`/`entries` — it is a view
//!   (`kt::ListView`/`SetView`/`MapView`), the object itself; given to the API (whose Rust takes `Vec`s and slices),
//!   it is the elements as they are then. A read-only map's entries are pairs (`entry.key`/`entry.value` read them;
//!   their text is a pair's `(k, v)`, not Kotlin's `k=v`); a mutable map's (its `entries`, its iteration, a
//!   `MutableMap.MutableEntry<K, V>`) are Kotlin's (`kt::MutableEntry`: `setValue` the map's, `k=v`).
//! - A value class is a data class's struct of its one property (it has `copy` and `componentN`, Kotlin's hasn't).
//! - A state holding an interface's value is compared structurally, as Compose's policy is: writing the same object
//!   again is no change.
//! - Exceptions and non-local jumps unwind (`panic = "unwind"`, Rust's default, is required); a jump out of a
//!   composable lambda ends the groups it leaves through the composer's marker (`end_to_marker`), as Compose's does.
//! - Java's date classes (`java.util.Calendar`, `Date`, `TimeZone`, `java.text.SimpleDateFormat`) run on ICU4X: zone
//!   short names are CLDR's (not the JDK's legacy ones), `Y` reads as the year, there is no `SimpleDateFormat()`.
//! - Android's APIs are KompozR's on every platform (Compose has them on Android only): `LocalConfiguration`'s values
//!   off Android are derived from the window as Android derives its own, `Build.VERSION.SDK_INT` is 36 there and the
//!   device's names `Build.UNKNOWN`; the app is one activity (`LocalActivity`, its window the host's), Kotlin's
//!   `Activity` a `ComponentActivity`, one of the app's own made and restored at once (no `onCreate`).
//! - Android's resource ids (`R.drawable.x`) are a `Res`'s own (`0xPPTTEEEE`, its package's byte of its name, not
//!   0x7f), found by `painterResource(id)` from the program's start (each `Res` registers itself through the
//!   platform's static constructors; on wasm, which has none, once it has been used); `Res.drawable.x` is Compose
//!   Multiplatform's resource object.
//! - Declaration-site variance (`out T`, `in T`) of the user's value types (data classes, sealed classes of data
//!   cases) maps the value; (stage 16 K4) of an interface's or a plain class's object it gives an adapter of the
//!   object (`variance`): its members, `==`, `toString()`, class and casts the object's, but it isn't the object —
//!   `adapter === object` is false where Kotlin's is true; held as a value of an API interface above the user's
//!   (`val i: Indication = glow` of a `Glow<Animal>`), its class there (`i::class`) is the adapter's, not the object's.
//! - `withContext(Dispatchers.IO) { … }`'s block runs on another thread: what it captures must be `Send` (a `String`,
//!   numbers; not an object of the user's classes, which are the UI thread's); a `delay` in it holds its worker.
//! - A member property's `saved { }` key (Kotlin's qualified name of the property) is the class's simple name and the
//!   property's.
//!
//! Errors are per declaration: a declaration with an error is left out, the others are translated.

mod app_macros;
mod call;
mod callbacks;
mod capture;
pub(crate) mod class;
mod collections;
pub(crate) mod covariance;
mod exceptions;
mod expr;
mod generics;
pub(crate) mod hierarchy;
mod jumps;
mod lambda;
pub(crate) mod names;
mod object_expr;
mod operators;
mod overloads;
mod preview;
mod property;
mod record;
mod resolve;
mod stmt;
mod tailrec;
mod this_name;
mod types;
mod unused;
pub(crate) mod variance;
mod visibility;

pub(crate) use generics::{walk_block, walk_expr};

use crate::Paths;
use crate::ast::*;
use crate::diag::Diagnostics;
use crate::pos::{Loc, SpanMap};
use names::{ident, pascal, snake, valid, value_name};
use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use resolve::*;
use std::collections::HashMap;

/// What the generator works with besides the tree.
pub struct Context<'a> {
    pub spans: &'a dyn SpanMap,
    pub paths: &'a Paths,
    /// See `Options::keyed_calls`.
    pub keyed_calls: bool,
    /// See `Options::module`.
    pub module: Option<&'a crate::module::ModuleTable>,
    /// See `Options::call_file`.
    pub call_file: Option<&'a std::path::Path>,
    /// See `Options::call_line`.
    pub call_line: Option<u32>,
    /// See `Options::analyze`.
    pub analyze: bool,
    /// (stage 20 WP-IDX) The text's tokens: its names of libraries the crate hasn't, or a feature gates
    /// (`crate::libraries`); none for a part of a text (a default's).
    pub tokens: &'a [crate::lexer::Token],
}

/// The items `file`'s declarations become; what can't be translated is a diagnostic (and the declaration it is in
/// is left out).
pub fn generate(
    file: &File,
    cx: &Context,
    diags: &mut Diagnostics,
) -> (TokenStream, Option<crate::analysis::Analysis>) {
    // The module table's Kotlin sources, read for their declarations (their own diagnostics are their macros').
    let module_files: Vec<File> = cx
        .module
        .map(|m| {
            m.sources
                .iter()
                .map(|s| {
                    let mut d = Diagnostics::default();
                    let mut tokens = crate::lexer::lex(&s.text, s.base, &mut d);
                    crate::names::legacy_imports(&mut tokens, &mut d);
                    // ((stage 16 K3) its declared types settled as the text's are: one function's the same in both)
                    let mut f = crate::parser::parse(&tokens, &mut d);
                    crate::refine::state_collections(&mut f);
                    crate::refine::inherited_sams(&mut f);
                    crate::refine::nested_names(&mut f);
                    f
                })
                .collect()
        })
        .unwrap_or_default();
    let own: Vec<&Decl> = file.decls.iter().collect();
    let own_names: std::collections::HashSet<&str> =
        file.decls.iter().filter_map(|d| d.name()).map(|n| n.name.as_str()).collect();
    // (another file's declaration of a name the text declares is that one: the text's own block, read again from
    // its file)
    // ((stage 14 WPB) a function of another file of a name the text declares, of other parameters, is an overload)
    let own_fn = |g: &Function| {
        file.decls.iter().any(|d| {
            matches!(d, Decl::Function(f) if f.name.name == g.name.name
                && overloads::mangled("", &f.params) == overloads::mangled("", &g.params)
                && f.receiver.as_ref().and_then(|r| r.simple_name()) == g.receiver.as_ref().and_then(|r| r.simple_name()))
        })
    };
    let module: Vec<&Decl> = module_files
        .iter()
        .flat_map(|f| &f.decls)
        .filter(|d| {
            class::exported(d)
                && match d {
                    Decl::Function(g) => !own_fn(g),
                    _ => d.name().is_none_or(|n| !own_names.contains(n.name.as_str())),
                }
        })
        .collect();
    // ((stage 16 KN) the imports of KompozR's packages, not Compose's: the crate's own names and packages are its)
    let library_markers = {
        let dotted = |f: &File| f.package.as_ref().map(|p| p.dotted()).unwrap_or_default();
        let packages: Vec<String> = std::iter::once(file).chain(&module_files).map(dotted).collect();
        let module_names: std::collections::HashSet<&str> =
            module_files.iter().flat_map(|f| &f.decls).filter_map(|d| d.name()).map(|n| n.name.as_str()).collect();
        let rust_names: std::collections::HashSet<&str> =
            cx.module.map(|m| m.rust.iter().map(|r| r.kotlin.as_str()).collect()).unwrap_or_default();
        let declared = |n: &str| own_names.contains(n) || module_names.contains(n) || rust_names.contains(n);
        crate::names::check_imports(file, &declared, &packages, diags);
        // ((stage 20 WP-IDX) what the index couldn't be read from, once; the names of libraries the crate hasn't)
        if let Some(first) = cx.tokens.first() {
            for e in &crate::index::index().errors {
                diags.push(crate::diag::Diagnostic::error(first.loc, format!("kompoz: the API index: {e}")));
            }
        }
        crate::libraries::check(file, cx.tokens, &declared, cx.paths.umbrella.as_ref(), cx.spans, diags)
    };
    let mut g = Gen::new(cx, diags);
    g.overlay = Some(crate::index::overlay::install(rust_overlay(cx.module, cx.call_file, cx.call_line)));
    crate::libraries::bound_in_file(file, &mut g.file.bound);
    g.collect(file, &own, &module);
    g.protected_uses(file);
    // ((updater) the crates the file's imports say its names of several crates' types mean: those types' members)
    g.file_types = Some(resolve::install_file_types(g.file_types_of(file)));
    // ((stage 17 K8) the types the file imports from another crate than the prelude's of their name are written by
    // their paths, `Gen::outside_path`: no `use` of the file's own, which another file of the module importing the
    // name too would define again, nor one the module's other files would see)
    let mut out = library_markers;
    for decl in &file.decls {
        let before = g.diags.list.len();
        g.decl_range = Some(decl.loc());
        // ((stage 14 WPB) again with the `var`s its kept lambdas assign shared, when there are some: `capture`)
        let ts = g.shared_pass(|g| g.top_decl(decl));
        if !g.diags.list[before..].iter().any(|d| d.is_error()) {
            out.extend(ts);
        }
    }
    // ((stage 20) the API traits outside the prelude its classes implement, in scope for their methods)
    let traits = std::mem::take(&mut g.file.trait_uses);
    out.extend(traits.into_values().map(|p| quote!(#[allow(unused_imports)] use #p as _;)));
    // ((stage 17 K11) the Rust names of the module table's other sources' functions, as this text calls them)
    if let Some(m) = cx.module
        && g.analysis.is_some()
    {
        for (f, s) in module_files.iter().zip(&m.sources) {
            for d in &f.decls {
                g.record_module_rust_names(d, &s.file);
            }
        }
    }
    // (stage 14 WPA) each `types(…)` list kept to the classes its code names
    let out = class::trim_types(out);
    let analysis = g.analysis.take();
    (out, analysis)
}

/// The function being written.
#[derive(Clone, Default)]
pub(crate) struct FnState {
    /// Its body is a `#[kompozable]` one: the macro rewrites its calls and wraps its lambdas.
    pub kompozable: bool,
    /// Its result is nullable (Kotlin's `T?`): a value it returns of a type known not to be is given in `Some`.
    pub nullable_result: bool,
    /// Its declared result is an interface the API holds as a shared trait object (`fun anchors(): DraggableAnchors<Int>
    /// = DraggableAnchors { … }`): a value it returns of a type of its own is made one.
    pub shared_result: Option<expr::Shared>,
    /// (stage 14 WPA) Its declared result type: a value it gives of a sealed class's case, or of a class where the
    /// result is an interface, an open class or `Any`, made one (`fun load(): Outcome<Int> = if (…) Success(1) else
    /// Failure("")`).
    pub result: Option<Ty>,
}

/// A loop being written, for `break` and `continue`.
#[derive(Clone, Default)]
pub(crate) struct LoopCx {
    pub label: Option<String>,
    /// A `do … while` whose body is a labeled block (`continue` breaks out of it to the condition).
    pub body_label: Option<String>,
    /// (stage 14 WPB) An inline lambda written as a loop (`xs.forEach { … }` as a `for`, its jumps leaving it: see
    /// `jumps`): its Rust label (`return@forEach` continues it; Kotlin's `break`/`continue` aren't its).
    pub lowered: Option<(String, Vec<String>)>,
    /// (stage 14 WPB) The Rust label a jump from such a loop inside gave this one (a loop Kotlin doesn't label).
    pub named: std::rc::Rc<std::cell::RefCell<Option<String>>>,
}

/// A lambda being written, for `return@label`.
#[derive(Clone)]
pub(crate) struct LambdaCx {
    pub labels: Vec<String>,
    /// How many loops were open outside it (a `break` can't leave a lambda).
    pub loops: usize,
    /// What its result goes to (a `return@label` value too): Kotlin's `Any` made a key.
    pub result: expr::Want,
    /// (stage 14 FINAL) Its callee runs it in place, before it returns (Kotlin's inline function's lambda, not kept,
    /// not a coroutine's): a jump may leave it (`jumps`).
    pub inline: bool,
}

pub(crate) struct Gen<'a, 'd> {
    pub cx: &'a Context<'a>,
    pub diags: &'d mut Diagnostics,
    pub file: FileTable,
    /// Locals and parameters by Kotlin name, innermost scope last.
    pub scopes: Vec<HashMap<String, Local>>,
    pub receivers: Vec<ImplicitReceiver>,
    pub frames: Vec<CaptureFrame>,
    pub fun: FnState,
    /// In an `async` block: suspending calls are awaited.
    pub in_async: bool,
    /// How many `.await`s have been written ([`Gen::awaited`]): a lambda run in place whose body adds some suspends.
    pub awaits: usize,
    /// The last suspending call awaited (its Kotlin name and place): what an error about a lambda that can't suspend
    /// points at.
    pub last_await: Option<(String, Loc)>,
    /// A lambda given to the call whose arguments are being written suspends (an async closure): the call goes to the
    /// callee's suspending twin, awaited.
    pub inline_async: bool,
    /// The lambdas (by place) a suspending twin could take written plain, in a coroutine (they didn't suspend): a call
    /// whose other lambda suspends writes them again as async closures ([`Gen::force_async`]).
    pub plain_twin_lambdas: Vec<Loc>,
    /// The lambdas (by place) of a call going to its suspending twin: written as async closures whether they suspend
    /// or not (the twin takes each of its lambdas as one: `withTransform({ … }) { delay(1) }`).
    pub force_async: Vec<Loc>,
    pub loops: Vec<LoopCx>,
    pub lambdas: Vec<LambdaCx>,
    /// The names of the calls whose arguments are being written (a lambda's implicit label).
    pub call_labels: Vec<String>,
    /// A kt shim's call being written: its receiver's element type and its own (its lambdas' `it`).
    pub elem_hint: Option<(Ty, Ty)>,
    /// A method of a generic type of one type argument being written (`transition.animateFloat { … }` of a
    /// `Transition<Panel>`): its lambdas' parameters of the type's type parameter (`&S`) are that argument, given as
    /// Kotlin's value of it (a clone).
    pub owner_arg: Option<Ty>,
    /// A generic call's element type `T`, known from the collection it is given (`items(rows, key = { it.id })`:
    /// `items_list(items: impl LazyListItems<T>, key: Rc<dyn Fn(&T) -> LazyKey>)`): what its lambdas' `T` is, written
    /// out where a closure made a trait object can't take it from where it goes.
    pub type_arg: Option<Ty>,
    /// (stage 14 FINAL) The type the expression at the place is to have (a property's declared type, a parameter's
    /// of a generic callee whose type parameter is bound): a generic callee's result `T` (`Saver<T>`) bound by it, for
    /// its lambdas (`listSaver(save = { it… })` given to a `Saver<SnapshotStateList<Item>>`).
    pub expected: Option<(Loc, Ty)>,
    /// (stage 14 FINAL) [`Gen::type_arg`] was bound by [`Gen::expected`]: the lambdas' parameters of it are written
    /// with their types.
    pub type_arg_written: bool,
    /// The name of the type parameter [`Gen::type_arg`] binds (`T` of a collection's element, `S` of
    /// `AnimatedContent(targetState: S, …)`'s state).
    pub type_param: String,
    /// The layout scope of the call whose arguments are being written (`RowScope` for a Row: see
    /// [`call::layout_scope_of`]): its `content` lambda's.
    pub layout_scope_callee: Option<&'static str>,
    /// The layout scopes (Kotlin's `@LayoutScopeMarker` receivers) of the content lambdas being written, innermost
    /// last: a call of a name one of them extends goes to the innermost's (`AnimatedVisibility(…)` in a Row's
    /// content is `RowScope.AnimatedVisibility`), a Box's hiding the outer ones (the marker's DSL rule).
    pub layout_scopes: Vec<&'static str>,
    /// What inference without writing ([`Gen::peek_ty`]) knows inside a lambda or block it looks into: the locals
    /// the block declares before its value (`remember { val a = Animatable(0f); a }`), innermost last…
    pub peek_scopes: std::cell::RefCell<Vec<HashMap<String, Ty>>>,
    /// …and the receivers (Rust type names) of the receiver lambdas it looks into (`with(scope) { … }`,
    /// `providesComputed { … }`), innermost last.
    pub peek_receivers: std::cell::RefCell<Vec<(String, Ty)>>,
    /// The element type the next `listOf(…)` written is to have (a declared type's, an outer list's: Kotlin's
    /// inference of a nested list's elements).
    pub expected_elem: Option<Ty>,
    /// (stage 20) Whether the lambda written last took Kotlin's `it` (its body named it): what a lambda written as
    /// a value is a function of ([`Gen::lambda_value_ty`]).
    pub lambda_took_it: bool,
    /// The shared trait object (Rust's type text, `Rc<dyn SceneStrategy<T>>`) the elements of the next `listOf(…)`
    /// written are to be held as: a parameter's `List<SceneStrategy<T>>` given `listOf(DialogSceneStrategy())`,
    /// Kotlin's values of an interface.
    pub shared_elem: Option<String>,
    /// The value type (Rust's, Kotlin's) the next `mutableStateOf(…)` written holds: its type argument, or the declared
    /// type of the `var` delegated to it (`var job: Job? by remember { mutableStateOf(null) }`) — what
    /// `mutable_state_of!` reads to choose a thread-safe or a confined state.
    pub state_value: Option<(TokenStream, Ty)>,
    /// The type arguments of the calls being written, innermost last (`toRoute<Detail>()`): a callee that takes them
    /// only as a turbofish ([`crate::index::flags::TURBOFISH`]) is called with them.
    pub call_type_args: Vec<Vec<TokenStream>>,
    /// The same type arguments as the generator's types (a reified `entry<Profile> { … }`'s lambda typed by them).
    pub call_type_tys: Vec<Vec<Ty>>,
    /// The user's classes, objects, enum classes, interfaces and type aliases (see [`class`]).
    pub classes: class::ClassTable,
    /// The index's overlay while the translation runs (see [`crate::index::overlay`]).
    pub overlay: Option<crate::index::overlay::Installed>,
    /// (updater) What the file means by the names of several crates' types while the translation runs
    /// ([`resolve::FileTypes`]).
    pub file_types: Option<resolve::FileTypesInstalled>,
    counter: usize,
    /// What is recorded for a language server ([`crate::analysis`]), when the translation asks for it.
    pub analysis: Option<crate::analysis::Analysis>,
    /// How deep in [`Gen::quiet`] passes the generator is (nothing is recorded in one).
    pub quiet_depth: usize,
    /// The blocks and lambdas being written, innermost last: where the locals they declare can be named.
    pub ranges: Vec<Loc>,
    /// The declaration being written (where its parameters can be named).
    pub decl_range: Option<Loc>,
    /// (updater) The scopes of the user's class being written, where its one-segment names are looked up first
    /// (`Gen::enter_class_scope`): Kotlin's qualified names of it, of its supertypes, then of the classes around it,
    /// innermost first. Empty outside a class.
    pub class_scope: Vec<String>,
    /// The name of the call being resolved (`f` of `f(x)`, `g` of `a.g()`): where what it calls is recorded.
    pub callee_loc: Option<Loc>,
    /// (stage 14 WPB) What functions and control flow need: jumps out of closures, the composable calls written,
    /// the locals shared by the lambdas capturing them (see [`exceptions::Control`]).
    pub control: exceptions::Control,
    /// (stage 16 K6) The type parameters of the function (and class) being written, each with its bounds (`T`,
    /// `T: Clone + 'static`): an object expression's struct in its body takes them as its own (Rust's items can't use
    /// their function's, E0401).
    pub outer_generics: Vec<(String, TokenStream)>,
}

impl<'a, 'd> Gen<'a, 'd> {
    fn new(cx: &'a Context<'a>, diags: &'d mut Diagnostics) -> Self {
        Gen {
            cx,
            diags,
            file: FileTable::default(),
            scopes: Vec::new(),
            receivers: Vec::new(),
            frames: Vec::new(),
            fun: FnState::default(),
            in_async: false,
            awaits: 0,
            last_await: None,
            inline_async: false,
            plain_twin_lambdas: Vec::new(),
            force_async: Vec::new(),
            loops: Vec::new(),
            lambdas: Vec::new(),
            call_labels: Vec::new(),
            elem_hint: None,
            owner_arg: None,
            type_arg: None,
            expected: None,
            type_arg_written: false,
            type_param: "T".to_string(),
            layout_scope_callee: None,
            layout_scopes: Vec::new(),
            peek_scopes: Default::default(),
            peek_receivers: Default::default(),
            expected_elem: None,
            lambda_took_it: false,
            shared_elem: None,
            state_value: None,
            call_type_args: Vec::new(),
            call_type_tys: Vec::new(),
            classes: Default::default(),
            overlay: None,
            file_types: None,
            counter: 0,
            analysis: if cx.analyze { Some(Default::default()) } else { None },
            quiet_depth: 0,
            ranges: Vec::new(),
            decl_range: None,
            class_scope: Vec::new(),
            callee_loc: None,
            control: Default::default(),
            outer_generics: Vec::new(),
        }
    }

    pub fn span(&self, loc: Loc) -> Span {
        self.cx.spans.span_of(loc)
    }

    pub fn rt(&self) -> &TokenStream {
        &self.cx.paths.runtime
    }

    /// (stage 17 K8) `krate`'s type `name` by its path through the umbrella crate (`::kompoz::media_engine::
    /// RepeatMode`) where the name alone is another crate's type (the prelude's `RepeatMode` is the animations'), or
    /// the file imports it ([`Self::outside_path`]), else none: the name itself means it.
    pub(crate) fn crate_qualified(&self, name: &str, krate: &str, span: Span) -> Option<TokenStream> {
        if !krate.is_empty()
            && let Some(path) = self.outside_path(name, Some(krate), span)
        {
            return Some(path);
        }
        let umbrella = self.cx.paths.umbrella.as_ref()?;
        if krate.is_empty() || crate::index::prelude_pick(name)? == krate {
            return None;
        }
        let base = crate_path(krate, Some(umbrella), span)?;
        let i = proc_macro2::Ident::new(name, span);
        Some(quote_spanned!(span=> #base::#i))
    }

    /// (stage 20) The items of the index a name written alone means, of `items` (a free name's, of every crate that
    /// has it), where a crate has the name outside the prelude and another has it too: the one's the file's import
    /// names by its path (`import com.example.charts.Badge`), else the prelude's — an item outside the prelude is
    /// reached by its import only where the prelude has the name ([`crate::index::outside_prelude`]'s rule). All
    /// of them else: the prelude's of several crates are told apart by their arguments.
    pub(crate) fn in_scope(
        &self,
        name: &str,
        items: Vec<&'static crate::index::Item>,
    ) -> Vec<&'static crate::index::Item> {
        let api = |i: &crate::index::Item| !i.krate.is_empty() && !crate::candidates::kotlin_own(i);
        let Some(first) = items.iter().find(|i| api(i)) else { return items };
        if items.iter().filter(|i| api(i)).all(|i| i.krate == first.krate) {
            return items;
        }
        let imports = &self.file.outside_imports;
        let imported = items.iter().find(|i| api(i) && imports.get(i.rust).is_some_and(|(k, _)| *k == i.krate));
        if let Some(by) = imported {
            return items.iter().copied().filter(|i| !api(i) || i.krate == by.krate).collect();
        }
        let prelude = crate::candidates::prelude_holders(name);
        if prelude.is_empty() {
            return items;
        }
        items.into_iter().filter(|i| !api(i) || prelude.contains(&i.krate)).collect()
    }

    /// (stage 20) An API type the prelude doesn't bring into scope by its path (`::kompoz::ui::platform::
    /// ClipboardManager`), Kotlin naming it bare as Compose code does: `krate`'s, or the one crate's of the name (none:
    /// the prelude has it, the file declares or binds the name, or several crates have it outside the prelude).
    /// ((updater) a nested class's own name hides it only where Kotlin's scopes see that class, `type_user_class`;
    /// one the file imports by name is the import's at the file's level though a scope inside binds the name too —
    /// what binds it there is read before this, a nested class `Bookcase.Entry` in its class beside `import
    /// dev.kompozr.archive.Entry`)
    pub(crate) fn outside_path(&self, name: &str, krate: Option<&str>, span: Span) -> Option<TokenStream> {
        let imported = self.file.crate_imports.contains_key(name) || self.file.outside_imports.contains_key(name);
        if (self.file.bound.contains(name) && !imported) || self.type_user_class(name).is_some() {
            return None;
        }
        let imports = Imports { crates: &self.file.crate_imports, outside: &self.file.outside_imports };
        outside_path_in(name, krate, imports, self.cx.paths.umbrella.as_ref(), span)
    }

    /// (stage 20) [`Self::outside_path`] of an API trait a class or object implements, the trait kept for the file's
    /// `use … as _` (its methods called on the class's value).
    pub(crate) fn outside_trait(&mut self, name: &str, span: Span) -> Option<TokenStream> {
        let path = self.outside_path(name, None, span)?;
        let at = respan(path.clone(), Span::call_site());
        self.file.trait_uses.entry(at.to_string()).or_insert(at);
        Some(path)
    }

    /// (stage 20) What [`Self::outside_path`] reads, held apart from the generator: for the API traits' method
    /// signatures written where the generator is borrowed (`fn draw(&mut self, scope: &mut ContentDrawScope)`).
    pub(crate) fn outside_paths(&self) -> OutsidePaths {
        let mut own: std::collections::HashSet<String> = self.file.bound.iter().cloned().collect();
        own.extend(self.classes.names.keys().cloned());
        OutsidePaths {
            own,
            crate_imports: self.file.crate_imports.clone(),
            imports: self.file.outside_imports.clone(),
            umbrella: self.cx.paths.umbrella.clone(),
            ui: self.cx.paths.ui.clone(),
        }
    }

    /// (stage 20) A free function's or value's name as the generated Rust calls it: by its path where the prelude
    /// doesn't bring it into scope (`::kompoz::ui::window::Dialog`, an `outside` record of its crate), else by its
    /// name (the prelude's, the kt shims' and the file's own).
    pub(crate) fn item_path(&self, item: &crate::index::Item, span: Span) -> TokenStream {
        let name = ident(item.rust, span);
        if !item.owner.is_empty()
            || item.krate.is_empty()
            || (item.krate == "kompoz_runtime" && item.module.starts_with("kt"))
        {
            return quote!(#name);
        }
        self.outside_path(item.rust, Some(item.krate), span).unwrap_or_else(|| quote!(#name))
    }

    /// `::…::runtime::kt` at `span`.
    pub fn kt(&self, span: Span) -> TokenStream {
        let rt = respan(self.cx.paths.runtime.clone(), span);
        quote_spanned!(span=> #rt::kt)
    }

    /// A call that keeps something in the composition, given its identity where the spans can't (`keyed_calls`):
    /// `key(&(line, column), || call)`.
    pub fn identified(&self, ts: TokenStream, loc: Loc, keeps: bool) -> TokenStream {
        if !(self.cx.keyed_calls && keeps && self.fun.kompozable) {
            return ts;
        }
        let span = self.span(loc);
        let rt = respan(self.rt().clone(), span);
        let (line, column) = (loc.start.line, loc.start.column);
        quote_spanned!(span=> #rt::key(&(#line, #column), || #ts))
    }

    /// `.await` at `span`, counted: a suspension point of the coroutine being written. `kotlin` names the suspending
    /// call it awaits; none for a call that suspends because a lambda in it does (a twin's, a safe call's): the
    /// suspending call in that lambda is the one named.
    pub fn awaited(&mut self, kotlin: Option<&str>, loc: Loc) -> TokenStream {
        self.awaits += 1;
        if let Some(k) = kotlin {
            self.last_await = Some((k.to_string(), loc));
        }
        let span = self.span(loc);
        quote_spanned!(span=> .await)
    }

    /// (stage 14 WPB) How many fresh names have been made (a pass written again from there names its own alike).
    pub(crate) fn counter_now(&self) -> usize {
        self.counter
    }

    pub(crate) fn set_counter(&mut self, n: usize) {
        self.counter = n;
    }

    /// A fresh name for something the generator binds (`__kz_w0`).
    pub fn fresh(&mut self, what: &str, span: Span) -> proc_macro2::Ident {
        self.counter += 1;
        proc_macro2::Ident::new(&format!("__kz_{what}{}", self.counter), span)
    }

    /// An error at `loc`.
    pub fn error(&mut self, loc: Loc, message: impl Into<String>) {
        self.diags.error(loc, message);
    }

    /// A Kotlin name as a Rust identifier (raw for a Rust keyword); an error for one Rust can't have.
    pub fn name_ident(&mut self, name: &str, loc: Loc) -> proc_macro2::Ident {
        let span = self.span(loc);
        if !valid(name) {
            self.error(loc, format!("`{name}` can't be a name in Rust"));
            return proc_macro2::Ident::new("__kz_invalid", span);
        }
        ident(name, span)
    }

    /// `f`'s result without the diagnostics it gives (what is written again later, and reported then).
    /// (stage 14 FINAL) `f` writing `e`, a value of `ty` ([`Gen::expected`]: where `e` is a call).
    pub(crate) fn expecting<R>(&mut self, e: &Expr, ty: &Ty, f: impl FnOnce(&mut Self) -> R) -> R {
        let here = (matches!(e.kind, ExprKind::Call { .. }) && !ty.is_vague()).then(|| (e.loc, ty.clone()));
        let outer = std::mem::replace(&mut self.expected, here);
        let r = f(self);
        self.expected = outer;
        r
    }

    pub fn quiet<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let n = self.diags.list.len();
        // (the jumps it writes out of lambdas land nowhere: the pass is written again, or not at all)
        let leaves = self.control.leaves.clone();
        self.quiet_depth += 1;
        let out = f(self);
        self.quiet_depth -= 1;
        self.diags.list.truncate(n);
        self.control.leaves = leaves;
        out
    }

    // ---- Scopes ------------------------------------------------------------------------------------------------

    pub fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    /// Declares a local (in the innermost scope); its Rust name.
    pub fn declare(&mut self, kotlin: &str, rust: String, kind: LocalKind, ty: Ty) -> String {
        let depth = self.scopes.len() - 1;
        let local = Local {
            rust: rust.clone(),
            kind,
            ty,
            depth,
            kept_closure: false,
            shared_closure: false,
            mut_ref: false,
            used: None,
            lent_ref: None,
            deferred: false,
            narrowed: false,
            at: None,
            variant: None,
        };
        self.scopes.last_mut().expect("a scope").insert(kotlin.to_string(), local);
        rust
    }

    /// Declares a lambda's implicit `it` (in the innermost scope): the flag set when a use resolves to it.
    pub fn declare_it(&mut self, ty: Ty) -> std::rc::Rc<std::cell::Cell<bool>> {
        let used: std::rc::Rc<std::cell::Cell<bool>> = Default::default();
        self.declare("it", "it".into(), LocalKind::LambdaParam, ty);
        if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut("it")) {
            l.used = Some(used.clone());
        }
        used
    }

    /// The local a name is, if it is one; a use of it from inside a lambda is recorded as a capture.
    pub fn local(&mut self, kotlin: &str) -> Option<Local> {
        let mut found = self.scopes.iter().rev().find_map(|s| s.get(kotlin)).cloned()?;
        if let Some(u) = &found.used {
            u.set(true);
        }
        // (a parameter lent by reference used from a lambda kept inside the lending one: the lending lambda's clone)
        if let Some(lent) = &found.lent_ref
            && self.frames.iter().any(|f| found.depth < f.boundary && f.kept)
        {
            lent.set(true);
            found.rust = format!("__kz_{}", found.rust);
        }
        for f in &mut self.frames {
            if found.depth < f.boundary && !f.used.contains(&found.rust) {
                f.used.push(found.rust.clone());
            }
        }
        // ((stage 14 WPB) a `var` a kept lambda captures: shared when it is assigned, `capture`)
        self.note_used(&found);
        Some(found)
    }

    /// Marks a local of the innermost scope as a parameter lent by shared reference (see `Local::lent_ref`): the flag
    /// set when a lambda kept inside uses it.
    pub fn mark_lent_ref(&mut self, kotlin: &str) -> std::rc::Rc<std::cell::Cell<bool>> {
        let flag: std::rc::Rc<std::cell::Cell<bool>> = Default::default();
        if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(kotlin)) {
            l.lent_ref = Some(flag.clone());
        }
        flag
    }

    /// Marks a local of the innermost scope as a `&mut` (see `Local::mut_ref`).
    pub fn mark_mut_ref(&mut self, kotlin: &str) {
        if let Some(l) = self.scopes.last_mut().and_then(|s| s.get_mut(kotlin)) {
            l.mut_ref = true;
        }
    }

    /// Whether a name is a local (without recording a capture).
    pub fn is_local(&self, kotlin: &str) -> bool {
        self.scopes.iter().any(|s| s.contains_key(kotlin))
    }

    /// Narrows a local's type in the innermost scope (a smart cast: the same Rust name, its value non-null).
    pub fn narrow(&mut self, kotlin: &str, ty: Ty) {
        if let Some(mut l) = self.scopes.iter().rev().find_map(|s| s.get(kotlin)).cloned() {
            // ((stage 14 WPD) a nullable function's value narrowed: the shared closure it holds, `Rc<dyn Fn()>`)
            let ty = match (&l.ty, ty) {
                (Ty::Nullable(inner), Ty::Fun(mut f)) if matches!(**inner, Ty::Fun(_)) => {
                    f.shared = true;
                    Ty::Fun(f)
                }
                (_, ty) => ty,
            };
            l.ty = ty;
            l.depth = self.scopes.len() - 1;
            l.narrowed = true;
            self.scopes.last_mut().unwrap().insert(kotlin.to_string(), l);
        }
    }

    /// The innermost receiver (`this`), or the one labeled `label`; its use from a lambda is a capture (see
    /// [`use_receiver`](Self::use_receiver)).
    pub fn receiver(&mut self, label: Option<&str>) -> Option<ImplicitReceiver> {
        let r = match label {
            None => self.receivers.last().cloned(),
            Some(l) => self.receivers.iter().rev().find(|r| r.labels.iter().any(|x| x == l)).cloned(),
        }?;
        Some(self.use_receiver(&r))
    }

    /// `r` used here: from a lambda inside the one it is the receiver of, a capture; one lent by reference used from
    /// a lambda kept inside the lending one is the lending lambda's clone of it (see `ImplicitReceiver::owned_used`):
    /// a reference can't be captured by a lambda kept past the one lending it. What to write for it.
    pub fn use_receiver(&mut self, r: &ImplicitReceiver) -> ImplicitReceiver {
        let mut r = r.clone();
        if r.by_ref && self.frames.iter().any(|f| r.depth < f.boundary && f.kept) {
            r.owned_used.set(true);
            r.rust = format!("__kz_{}", r.rust);
        }
        for f in &mut self.frames {
            if r.depth < f.boundary && !f.used.contains(&r.rust) {
                f.used.push(r.rust.clone());
            }
        }
        r
    }

    // ---- The file ----------------------------------------------------------------------------------------------

    /// The file's top-level functions and properties, for the calls and reads that come before them.
    fn collect(&mut self, file: &File, own: &[&Decl], module: &[&Decl]) {
        self.collect_imports(file);
        // ((stage 14 WPB) the names declared more than once: overloads)
        self.collect_overloads(own.iter().chain(module).copied());
        self.collect_classes(own, module);
        let mut untyped = Vec::new();
        for decl in own.iter().chain(module).copied() {
            match decl {
                Decl::Function(f) => {
                    let info = self.quiet(|g| g.file_fn(f));
                    self.file.functions.entry(f.name.name.clone()).or_default().push(info);
                }
                // ((stage 14 WPB) an extension property: its getter an extension function's, see `property`)
                Decl::Property(p) if p.receiver.is_some() => self.collect_extension_property(p),
                Decl::Property(p) => {
                    if let Binding::Name(n) = &p.binding {
                        match &p.ty {
                            Some(t) => {
                                let ty = self.ty_of(t);
                                self.add_val(p, &n.name, ty);
                            }
                            None => untyped.push((p, n)),
                        }
                    }
                }
                _ => {}
            }
        }
        // A `val` without its type written has its value's, as far as the generator can tell: those its value reads
        // first, wherever they stand in the file (Kotlin's top-level properties are the file's, in any order).
        loop {
            let before = untyped.len();
            untyped.retain(|(p, n)| {
                // ((stage 14 WPB) a delegated one: what its delegate holds)
                let ty = match &p.init {
                    PropertyInit::Value(init) => self.peek_ty(init),
                    PropertyInit::Delegate(d) => self.delegate_ty(d),
                    PropertyInit::None => match &p.getter {
                        Some(Accessor { body: Some(FunctionBody::Expr(e)), .. }) => self.peek_ty(e),
                        _ => return false,
                    },
                };
                if ty.is_vague() {
                    return true;
                }
                self.add_val(p, &n.name, ty);
                false
            });
            if untyped.len() == before {
                break;
            }
        }
    }

    /// The members of classes and objects the file's imports name (Kotlin's `import a.b.Type.member`): an import
    /// whose path goes on past its first capitalized name (a class or object, packages being lowercase) imports a
    /// member of it, a companion's (`Type.Companion.member`) being its class's. The file's names that are none of its
    /// locals or its receivers' members are those members (`ScreenOffset` → `FloatingToolbarDefaults.ScreenOffset`).
    fn collect_imports(&mut self, file: &File) {
        self.file.package = file
            .package
            .as_ref()
            .map(|p| p.segments.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join("."))
            .unwrap_or_default();
        for import in file.imports.iter().filter(|i| !i.star) {
            let segs = &import.path.segments;
            // ((stage 17 K8) a type of KompozR's package whose name the prelude takes from another crate: the file's
            // name for it is this one, as Kotlin's explicit import wins over the default ones; (stage 20 K2) of an
            // original library's package its crate answers too, `import io.ktor.http.Cookie`)
            if let Some((last, package)) = segs.split_last()
                && import.alias.is_none()
                && crate::index::prelude_pick(&last.name).is_some()
            {
                let package = package.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".");
                let answered = crate::names::answered_crate(&package)
                    .filter(|k| crate::names::crates_of(&last.name).any(|c| c == *k));
                if let Some(krate) = crate::names::crate_of(&package).or(answered) {
                    self.picked_by_import(&last.name, krate, false);
                }
            }
            // ((stage 20) an item outside the prelude that several crates or modules have, or the prelude has one
            // of its name, imported by its package or its module (`dev.kompozr.foundation.text.undo_manager.
            // UndoManager`, `com.example.charts.Badge`; (stage 20 K2) `io.ktor.client.statement.HttpResponse`): the
            // file's name for it is that one)
            let names: Vec<&str> = segs.iter().map(|s| s.name.as_str()).collect();
            if import.alias.is_none()
                && let Some((krate, module, at)) = crate::names::import_target(&names)
                && at + 1 == names.len()
            {
                self.outside_by_import(names[at], krate, &module, false);
            }
            let Some(class) = segs.iter().position(|s| s.name.starts_with(|c: char| c.is_ascii_uppercase())) else {
                continue;
            };
            let Some((member, between)) = segs[class..].split_last() else { continue };
            if between.is_empty() {
                continue;
            }
            let qualifier: Vec<Ident> = between.iter().filter(|s| s.name != "Companion").cloned().collect();
            let name = import.alias.as_ref().unwrap_or(member).name.clone();
            self.file.imports.insert(name, (qualifier, member.clone()));
        }
        // ((stage 20 K2) a name the text uses that a wildcard import says which of several items it is — Ktor's
        // `HttpResponse` and `Cookie` by `import io.ktor.client.statement.*` and `import io.ktor.http.*`, kompoz-http's;
        // the media engine's `MediaInfo` by `import dev.kompozr.media.engine.*` —, after the imports by name, as
        // Kotlin's come before its wildcards: the candidates' rule, [`crate::candidates::Candidates::by_wildcard`])
        let wildcards = crate::candidates::Wildcards::of(&file.imports);
        if wildcards.is_empty() {
            return;
        }
        let by_name: std::collections::HashSet<&str> = file
            .imports
            .iter()
            .filter(|i| !i.star)
            .filter_map(|i| i.alias.as_ref().or(i.path.segments.last()))
            .map(|n| n.name.as_str())
            .collect();
        let outside = |n: &str| crate::index::OUTSIDE.get().binary_search_by(|(o, _, _)| (*o).cmp(n)).is_ok();
        let mut uses = Vec::new();
        crate::libraries::names_in(self.cx.tokens, &mut uses);
        let mut seen = std::collections::HashSet::new();
        for (name, _) in uses {
            if by_name.contains(name.as_str()) || self.file.bound.contains(&name) || !seen.insert(name.clone()) {
                continue;
            }
            // (only a name several items have may be chosen: one the table picks, or one outside the prelude)
            let choosing = crate::index::prelude_pick(&name).is_some()
                || outside(&name)
                || crate::index::lookup(&name).iter().any(|i| outside(i.rust));
            if !choosing {
                continue;
            }
            let candidates = crate::candidates::of(&name);
            let Some(c) = candidates.by_wildcard(&wildcards).filter(|c| !c.default) else { continue };
            let (krate, module) = (c.krate, c.module);
            if crate::index::prelude_pick(&name).is_some() {
                self.picked_by_import(&name, krate, true);
            }
            self.outside_by_import(&name, krate, module, true);
        }
    }

    /// (updater) What `file` means by the names of several crates' types ([`resolve::FileTypes`]): its imports
    /// [`Self::collect_imports`] read.
    fn file_types_of(&self, file: &File) -> resolve::FileTypes {
        let mut imported: HashMap<String, &'static str> =
            self.file.outside_imports.iter().map(|(n, (k, _))| (n.clone(), *k)).collect();
        imported.extend(self.file.crate_imports.iter().map(|(n, k)| (n.clone(), *k)));
        let mut own: std::collections::HashSet<String> = file
            .imports
            .iter()
            .filter(|i| !i.star)
            .filter_map(|i| i.alias.as_ref().or(i.path.segments.last()))
            .map(|n| n.name.clone())
            .collect();
        own.extend(self.file.bound.iter().cloned());
        resolve::FileTypes { imported, wildcards: crate::candidates::Wildcards::of(&file.imports), own }
    }

    /// (stage 17 K8) A name the umbrella's prelude picks another crate's item of, imported from `krate` (by name, or
    /// by a wildcard: then after an import by name): the file's name for `krate`'s, not one outside the prelude
    /// (a library's that isn't KompozR's own: by its path, [`Self::outside_by_import`]).
    fn picked_by_import(&mut self, name: &str, krate: &'static str, wildcard: bool) {
        let Some(pick) = crate::index::prelude_pick(name) else { return };
        if krate == pick || crate::index::OUTSIDE.iter().any(|(n, k, _)| *n == name && *k == krate) {
            return;
        }
        if wildcard {
            self.file.crate_imports.entry(name.to_string()).or_insert(krate);
        } else {
            self.file.crate_imports.insert(name.to_string(), krate);
        }
    }

    /// (stage 20) A name outside the prelude several crates or modules have, or the prelude has one of, imported from
    /// `krate`'s `module` (by name, or by a wildcard: then after an import by name): the file's name for that one — by
    /// the Rust name its `outside` record has, a function's too (`niceStep`, `nice_step`). (`module` empty: by the
    /// crate's package, which has the names of all its modules — `import dev.kompozr.media.engine.HttpResponse`, its
    /// `http` module's.)
    fn outside_by_import(&mut self, kotlin: &str, krate: &'static str, module: &str, wildcard: bool) {
        let mut rust = vec![kotlin];
        rust.extend(crate::index::lookup(kotlin).iter().filter(|i| i.krate == krate).map(|i| i.rust));
        rust.dedup();
        let of_module = |m: &str| module.is_empty() || crate::index::packages::under(m, module);
        for name in rust {
            if crate::index::outside_prelude(name).is_none()
                && let Some((n, k, m)) =
                    crate::index::OUTSIDE.iter().find(|(n, k, m)| *n == name && *k == krate && of_module(m))
            {
                if wildcard {
                    self.file.outside_imports.entry(n.to_string()).or_insert((k, m));
                } else {
                    self.file.outside_imports.insert(n.to_string(), (k, m));
                }
            }
        }
    }

    /// A top-level `val` of type `ty`, for its reads.
    fn add_val(&mut self, p: &Property, kotlin: &str, ty: Ty) {
        let form = val_form(p, &ty);
        self.file.vals.insert(kotlin.to_string(), FileVal { rust: value_name(kotlin), ty, form });
    }

    /// (stage 18) Whether `f` extends a style scope (`fun MediaPlayerStyleScope.playerPlaying(block: () -> Unit)`):
    /// the scope lent for as long as the style runs, the lambdas it is given run there, borrowing (an inline
    /// function's, no `'static`) — what captures the scope can't outlive it.
    pub(crate) fn lends_its_lambdas(&self, f: &Function) -> bool {
        !f.is_kompozable() && f.receiver.as_ref().is_some_and(|r| !r.nullable && self.lent_scope(r))
    }

    /// What a call of a file's function needs to know of it.
    fn file_fn(&mut self, f: &Function) -> FileFn {
        let kompozable = f.is_kompozable();
        let inline = f.modifiers.has(ModifierKind::Inline);
        let lent = self.lends_its_lambdas(f);
        let mut params: Vec<PInfo> = f.params.iter().map(|p| self.param_info(p, inline || lent)).collect();
        // ((stage 14 WPB) an inline function's lambdas may suspend in a coroutine: its twin, `jumps`)
        if self.has_inline_twin(f) {
            for l in params.iter_mut().filter_map(|p| p.lambda.as_mut()) {
                l.twin = true;
            }
        }
        let has_defaults = params.iter().any(|p| p.default != PDefault::None);
        let ret = match (&f.result, &f.body) {
            (Some(t), _) => self.ty_of(t),
            (None, Some(FunctionBody::Block(_))) | (None, None) => Ty::Unit,
            (None, Some(FunctionBody::Expr(e))) => {
                // (its parameters and receiver in scope, to tell its expression's type)
                let saved = (std::mem::take(&mut self.scopes), std::mem::take(&mut self.receivers));
                self.scopes = vec![HashMap::new()];
                for p in &f.params {
                    let ty = p.ty.as_ref().map(|t| self.ty_of(t)).unwrap_or(Ty::Unknown);
                    let ty = if p.is_vararg() { Ty::List(Box::new(ty)) } else { ty };
                    self.declare_at(&p.name, snake(&p.name.name), LocalKind::Param, ty);
                }
                if let Some(r) = &f.receiver
                    && let Some(n) = r.simple_name()
                {
                    // ((stage 17 K12) as the function's own body has it: a user's class by its Rust name, the value
                    // of the type written — `List<T>`'s a list, `String?`'s a nullable)
                    let ty = self.type_owner(&n);
                    let value = self.ty_of(r);
                    let ty = if r.nullable { format!("Nullable{ty}") } else { ty };
                    self.receivers.push(ImplicitReceiver {
                        rust: "self".into(),
                        value,
                        ty,
                        labels: Vec::new(),
                        depth: 0,
                        by_ref: false,
                        by_mut: false,
                        owned_used: Default::default(),
                    });
                }
                let t = self.peek_ty(e);
                (self.scopes, self.receivers) = saved;
                t
            }
        };
        FileFn {
            rust: self.fn_rust_name(f),
            params,
            kompozable,
            suspend: f.is_suspend(),
            ret,
            receiver: f.receiver.as_ref().and_then(|r| self.receiver_owner(r)),
            builder: kompozable || has_defaults,
            property: false,
        }
    }

    fn top_decl(&mut self, decl: &Decl) -> TokenStream {
        match decl {
            Decl::Function(f) => {
                // ((stage 14 WPD) its local classes in scope, written beside it)
                let _locals = self.enter_locals(f.loc);
                let mut out = self.function(f);
                out.extend(self.class_decl(decl));
                out
            }
            // ((stage 16) and the local classes of its accessors, its value's lambdas, beside it)
            Decl::Property(p) => {
                let mut out = self.top_property(p);
                out.extend(self.class_decl(decl));
                out
            }
            // (its diagnostics are given)
            Decl::Failed { .. } => TokenStream::new(),
            // (an annotation class: Kotlin's annotations tell its compiler and tools; the generator reads the ones it
            // knows by name (`@Composable`, `@Serializable`…) and leaves the others — nothing to write)
            Decl::Class(c) if c.kind == ClassKind::Annotation => TokenStream::new(),
            Decl::Class(_) | Decl::Object(_) => self.class_decl(decl),
            Decl::TypeAlias(a) => self.type_alias(a),
        }
    }

    // ---- Functions ---------------------------------------------------------------------------------------------

    /// `pub`, `pub(crate)`, nothing; an error for `protected`.
    fn visibility(&mut self, m: &Modifiers, loc: Loc) -> TokenStream {
        let span = self.span(loc);
        match m.visibility() {
            Visibility::Public => quote_spanned!(span=> pub),
            Visibility::Internal => quote_spanned!(span=> pub(crate)),
            Visibility::Private => quote!(),
            Visibility::Protected => {
                let at = m.find(ModifierKind::Protected).unwrap_or(loc);
                self.error(at, "`protected` is for a class's members");
                quote!()
            }
        }
    }

    /// The modifiers a function may have here; the others are errors.
    fn check_fn_modifiers(&mut self, f: &Function) {
        for m in &f.modifiers.list {
            match m.kind {
                ModifierKind::Public
                | ModifierKind::Private
                | ModifierKind::Internal
                | ModifierKind::Protected
                | ModifierKind::Suspend
                | ModifierKind::Inline => {}
                // ((stage 14 WPB) see `operators`)
                ModifierKind::Infix | ModifierKind::Operator => {}
                // ((stage 16) `tailrec`: `tailrec`; `external`, `expect`: no body, the function another's; `actual`:
                // the function as written)
                ModifierKind::Tailrec | ModifierKind::External | ModifierKind::Expect | ModifierKind::Actual => {}
                _ => class::not_applicable(self, m, "a top-level function"),
            }
        }
        if f.body.is_none() && !class::bodiless(&f.modifiers) {
            self.error(f.name.loc, "a function here needs a body");
        }
    }

    fn function(&mut self, f: &Function) -> TokenStream {
        // ((stage 16) `tailrec`: its tail calls a loop; `expect`/`external`: another's body, nothing written)
        if f.modifiers.has(ModifierKind::Tailrec) {
            return self.function(&tailrec::rewrite(f));
        }
        // ((stage 16) a nullable receiver's `this`, smart-cast as a local is: `this_name`)
        let nullable_receiver = f.receiver.as_ref().is_some_and(|r| r.nullable);
        let renamed;
        let f = if nullable_receiver {
            renamed = this_name::renamed(f);
            &renamed
        } else {
            f
        };
        self.check_fn_modifiers(f);
        if class::bodiless(&f.modifiers) {
            if f.body.is_some() {
                let at = f.modifiers.find(ModifierKind::Expect).or(f.modifiers.find(ModifierKind::External));
                self.error(at.unwrap_or(f.loc), "an `expect` or `external` function has no body (Kotlin's rule)");
            }
            return TokenStream::new();
        }
        let span = self.span(f.loc);
        let kompozable = f.is_kompozable();
        let inline = f.modifiers.has(ModifierKind::Inline);
        let suspend = f.is_suspend();
        if kompozable && suspend {
            self.error(f.loc, "a composable can't be `suspend`");
        }
        let info = self.quiet(|g| g.file_fn(f));
        let unit = info.ret == Ty::Unit;
        let restartable = kompozable && !inline && unit && f.result.as_ref().is_none_or(|t| self.ty_of(t) == Ty::Unit);
        let shared_result = f
            .result
            .as_ref()
            .and_then(|t| expr::Shared::of_rust(&self.quiet(|g| g.rust_type(t, types::TypePos::Return)).to_string()));
        self.fun = FnState {
            kompozable,
            nullable_result: info.ret.is_nullable(),
            shared_result,
            result: Some(info.ret.clone()),
        };
        self.scopes = vec![HashMap::new()];
        self.receivers.clear();
        self.frames.clear();
        self.loops.clear();
        self.lambdas.clear();
        self.in_async = suspend;
        self.inline_async = false;

        // The receiver of an extension function: `self` (a composable's: its hidden function's first parameter, a
        // clone of the value it extends).
        let mut self_ty = None;
        // (a drawing object's extension: its receiver `&mut self`, as Rust lends it)
        let mut self_mut = false;
        // ((stage 18) a style scope's extension: of its lent `dyn` value, `&self`)
        let mut self_lent = false;
        let receiver_rust = match (kompozable, nullable_receiver) {
            (true, _) => "__kz_this",
            // ((stage 16) bound to a local, `let this = self;`, which the smart cast rebinds)
            (false, true) => "this",
            (false, false) => "self",
        };
        // (the star projections of the receiver and the parameters: the function's type parameters, its extension
        // trait impl's for the receiver's — `ThreePaneScaffoldNavigator<*>.isExpanded(…)`)
        self.collect_stars();
        if let Some(r) = &f.receiver {
            let starred = matches!(&r.kind, TypeKind::Named(segs)
                if segs.iter().any(|s| s.args.iter().any(|a| matches!(a, TypeArg::Star(_)))));
            // ((stage 16) of a nullable type, `String?.orEmpty()`: of `Option<String>`, its trait's name the
            // nullable's (`NullableString…Ext`); of a function type, `(() -> Unit).twice()`: of its shared closure)
            let fn_owner = self.receiver_owner(r).filter(|_| matches!(r.kind, TypeKind::Function(_)));
            match (r.simple_name().or(fn_owner), r.nullable, &r.kind) {
                // (of a generic type, its arguments given: `List<String>.filteredBy` — a method of an extension trait
                // implemented for `Vec<String>`; one of its own type parameters is a generic function's, stage 14's)
                (Some(n), nullable, TypeKind::Named(_) | TypeKind::Function(_))
                    if nullable
                        || matches!(&r.kind, TypeKind::Function(_))
                        || matches!(&r.kind, TypeKind::Named(segs) if segs.iter().all(|s| s.args.is_empty()))
                        || (f.type_params.is_empty() && !self.ty_of(r).is_vague())
                        || !f.type_params.is_empty()
                        || starred =>
                {
                    let rust_ty = self.rust_type(r, types::TypePos::Value);
                    // ((stage 17 K12) a user's class by its Rust name, which its members are found by: `interface
                    // Sized`'s is `KtSized`, a nested class's its outer's prefixed)
                    let name = if nullable {
                        format!("Nullable{}", self.type_owner(n.trim_end_matches('?')))
                    } else {
                        self.type_owner(&n)
                    };
                    self_mut = !kompozable && self.lent_mut(r);
                    self_lent = !kompozable && !nullable && self.lent_scope(r);
                    let rust_ty = if self_lent { quote_spanned!(span=> #rust_ty + '_) } else { rust_ty };
                    self.receivers.push(ImplicitReceiver {
                        rust: receiver_rust.into(),
                        ty: name.clone(),
                        value: self.ty_of(r),
                        labels: vec![f.name.name.clone()],
                        depth: 0,
                        by_ref: self_lent,
                        by_mut: self_mut,
                        owned_used: Default::default(),
                    });
                    self.declare("this", receiver_rust.into(), LocalKind::Param, self.ty_of(r));
                    if self_mut {
                        self.mark_mut_ref("this");
                    }
                    self_ty = Some((rust_ty, name));
                }
                // ((stage 16) a generic type's arguments KompozR doesn't know: the type's error)
                _ => {
                    self.error(
                        r.loc,
                        format!(
                            "`{}` isn't a type KompozR knows (an extension's receiver: the API's, the crate's, Kotlin's)",
                            r.simple_name().unwrap_or_default()
                        ),
                    );
                }
            }
        }

        // Parameters (their star projections the function's type parameters, stage 14 WPA; the receiver's collected
        // above).
        let mut params = Vec::new();
        let mut converts = Vec::new();
        if receiver_rust == "this" {
            converts.push(quote_spanned!(span=> #[allow(unused_variables)] let this = self;));
        }
        // ((stage 17) a preview's `@PreviewParameter`: kompoz-preview's attribute on it, `preview`)
        let previewable = preview::previewable(f, kompozable, unit);
        let lent = self.lends_its_lambdas(f);
        for p in &f.params {
            let (tokens, convert) = self.param(p, restartable, inline || lent);
            let provided = self.preview_parameter_attr(f, p, previewable);
            params.push(quote!(#provided #tokens));
            converts.extend(convert);
        }
        let ret = match &f.result {
            Some(t) if self.ty_of(t) != Ty::Unit => {
                let rt = self.rust_type(t, types::TypePos::Return);
                let s = self.span(t.loc);
                quote_spanned!(s=> -> #rt)
            }
            Some(_) => quote!(),
            None => match &f.body {
                Some(FunctionBody::Expr(e)) => match &info.ret {
                    Ty::Unit => quote!(),
                    t if t.is_vague() => {
                        self.error(
                            f.name.loc,
                            format!(
                                "write `{}`'s return type: its expression's type isn't one KompozR can tell (`fun {}(…): Type = …`)",
                                f.name.name, f.name.name
                            ),
                        );
                        quote!()
                    }
                    ty => {
                        let s = self.span(e.loc);
                        let t = self.rust_of_ty(ty, s);
                        quote_spanned!(s=> -> #t)
                    }
                },
                _ => quote!(),
            },
        };

        // ((stage 16 K6) its type parameters, which an object expression in its body takes)
        let saved_generics = std::mem::take(&mut self.outer_generics);
        if !f.type_params.is_empty() {
            let bounded = self.quiet(|g| g.fn_type_params(f, span));
            self.outer_generics = f.type_params.iter().map(|p| p.name.name.clone()).zip(bounded).collect();
        }
        let body = match &f.body {
            Some(FunctionBody::Block(b)) => self.fn_block(b, unit),
            Some(FunctionBody::Expr(e)) => {
                if unit {
                    let s = self.stmt_expr(e);
                    quote!(#s;)
                } else {
                    let want = expr::Want {
                        result: true,
                        some: info.ret.is_nullable(),
                        shared: self.fun.shared_result,
                        ..Default::default()
                    };
                    self.value_want(e, want)
                }
            }
            None => quote!(),
        };
        self.outer_generics = saved_generics;
        let kt = self.kt(span);
        let rt = respan(self.rt().clone(), span);
        let kz_types = self.types_arg(span);
        let empty = matches!(&f.body, Some(FunctionBody::Block(b)) if b.stmts.is_empty()) && converts.is_empty();
        let body = if empty {
            quote_spanned!(span=> {})
        } else if kompozable {
            quote_spanned!(span=> {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #(#converts)*
                #body
            })
        } else {
            quote_spanned!(span=> {
                #[allow(unused_imports)]
                use #kt::ext::*;
                #(#converts)*
                #rt::named_args!(#kz_types { #body })
            })
        };

        let vis = self.visibility(&f.modifiers, f.loc);
        let rust_name = self.fn_rust_name(f);
        self.record_rust_name(f.name.loc, &rust_name);
        let name = self.name_ident(&rust_name, f.name.loc);
        let fn_kw = quote_spanned!(span=> fn);
        let asyncness = if suspend { quote_spanned!(span=> async) } else { quote!() };
        let mut allow = allow_attr(span);
        // (WP7: search/tooltips) Kotlin's `@Suppress("DEPRECATION")` on a function calling deprecated API: Rust's
        // deprecation lint kept quiet in it.
        if suppresses(&f.annotations, "DEPRECATION") {
            allow.extend(quote_spanned!(span=> #[allow(deprecated)]));
        }
        // ((stage 20) Kotlin's `@Deprecated("…", ReplaceWith("…"))`: Rust's `#[deprecated(note = …)]`, on what its
        // callers name — rustc warns at each use, Kotlin's or Rust's, as Kotlin's compiler does)
        let deprecated = deprecated_attr(&f.annotations, span);
        let has_defaults = info.params.iter().any(|p| p.default != PDefault::None);
        // (stage 14 WPA) A generic function's type parameters, bounded by their uses (an extension's: its impl's)
        let generics = self.fn_generics(f, span);

        if let Some((self_ty, owner)) = self_ty {
            // ((stage 17 K11) one of several of its name and receiver — overloads, a function beside an extension
            // property of its name —: a trait of its own Rust name's, `StringTwiceIntExt`, `StringInitial0Ext`)
            let rust = self.fn_rust_name(f);
            let named =
                if rust == snake(&f.name.name) || rust == f.name.name { pascal(&f.name.name) } else { pascal(&rust) };
            let trait_name = proc_macro2::Ident::new(&format!("{}{}Ext", pascal(&owner), named), span);
            let trait_vis = match f.modifiers.visibility() {
                Visibility::Private => quote_spanned!(span=> pub(self)),
                _ => vis.clone(),
            };
            if kompozable {
                // A composable extension function: a hidden composable of the receiver (a clone of it) and the
                // parameters, restartable as a composable function is, reached by a method of the receiver's type
                // (`scope.Name(…)`, what a call with the receiver implicit is written as), its defaults the
                // method's. The receiver's type must be `Clone` (a scope value: `TabIndicatorScope`).
                let hidden = proc_macro2::Ident::new(&format!("__kz_ext_{}", f.name.name), span);
                let names: Vec<proc_macro2::Ident> =
                    f.params.iter().map(|p| self.name_ident(&snake(&p.name.name), p.name.loc)).collect();
                let attr =
                    if inline || !unit { self.kompozable_attr(true, span) } else { self.kompozable_attr(false, span) };
                let this = proc_macro2::Ident::new(receiver_rust, span);
                return quote_spanned! {span=>
                    #allow
                    #attr
                    #[doc(hidden)]
                    #vis #fn_kw #hidden #generics (#this: #self_ty, #(#params),*) #ret #body

                    #allow
                    #[#rt::named(#trait_vis trait #trait_name)]
                    impl #generics #self_ty {
                        #deprecated
                        #[track_caller]
                        #fn_kw #name(&self, #(#params),*) #ret {
                            let __kz_receiver = ::core::clone::Clone::clone(self);
                            #rt::kompozable_block!(#kz_types { #hidden(__kz_receiver, #(#names = #names),*) })
                        }
                    }
                };
            }
            let receiver = if self_mut {
                quote_spanned!(span=> &mut self)
            } else if self_lent {
                quote_spanned!(span=> &self)
            } else {
                quote_spanned!(span=> self)
            };
            // ((stage 16) of a function type: of every function of it, a closure or a shared one, `&self` — the trait
            // implemented for `__KzF: Fn(…) -> R`)
            let (generics, self_ty, receiver) = match &f.receiver {
                Some(r @ Type { kind: TypeKind::Function(_), nullable: false, .. }) => {
                    let _ = r;
                    let bound = class::fn_bound(&self_ty);
                    let inner: Vec<proc_macro2::TokenTree> = generics.clone().into_iter().collect();
                    let inner: TokenStream = match inner.len() {
                        0 => quote!(),
                        n => {
                            let i: TokenStream = inner[1..n - 1].iter().cloned().collect();
                            quote!(, #i)
                        }
                    };
                    (
                        quote_spanned!(span=> <__KzF: ?::core::marker::Sized + #bound #inner>),
                        quote_spanned!(span=> __KzF),
                        quote_spanned!(span=> &self),
                    )
                }
                _ => (generics, self_ty, receiver),
            };
            // (a suspending one: an `async fn` of a public trait, no `Send` wanted — coroutines are single-threaded)
            let async_allow = if suspend { quote_spanned!(span=> #[allow(async_fn_in_trait)]) } else { quote!() };
            // ((stage 16) an `inline fun` taking lambdas: its suspending twin beside it, `jumps`)
            let twin = if self.has_inline_twin(f) { self.inline_twin(f) } else { quote!() };
            return quote_spanned! {span=>
                #allow
                #[#rt::named(#trait_vis trait #trait_name)]
                impl #generics #self_ty {
                    #async_allow
                    #deprecated
                    #asyncness #fn_kw #name(#receiver, #(#params),*) #ret #body
                }
                #twin
            };
        }
        let attr = if kompozable {
            if inline || !unit { self.kompozable_attr(true, span) } else { self.kompozable_attr(false, span) }
        } else if has_defaults && self.interface_named(&self.fn_rust_name(f)).is_some() {
            // ((stage 16 MD) a factory function named as the interface it makes, `fun Greeter(name: String = "Bo"):
            // Greeter`: its builder the trait object's, the type namespace being the trait's)
            quote_spanned!(span=> #[#rt::named(dyn)])
        } else if has_defaults {
            quote_spanned!(span=> #[#rt::named])
        } else {
            quote!()
        };
        // ((stage 16 T1) `@Preview`s: kompoz-preview's attributes)
        // (a preview is a composable of no type parameters returning nothing whose parameters all have defaults but
        // a `@PreviewParameter`'s, `preview::previewable`: `@Preview` elsewhere is taken as Kotlin's compiler takes
        // it, unused)
        let previews = if previewable { self.preview_attrs(&f.annotations, span) } else { quote!() };
        // ((stage 14 WPB) an `inline fun` taking lambdas: its suspending twin beside it, `jumps`)
        let twin = if self.has_inline_twin(f) { self.inline_twin(f) } else { quote!() };
        quote_spanned! {span=>
            #allow
            #previews
            #deprecated
            #attr
            #vis #asyncness #fn_kw #name #generics (#(#params),*) #ret #body
            #twin
        }
    }

    /// A function's block body: its statements, the last one its value unless it returns nothing (a `return` does
    /// otherwise).
    fn fn_block(&mut self, b: &Block, unit: bool) -> TokenStream {
        // ((stage 20) the expressions it leaves unused: Kotlin's errors and warnings of them)
        if self.quiet_depth == 0 {
            self.unused_expressions(b);
        }
        self.in_range(b.loc, |g| g.block_inner(b, if unit { stmt::Tail::Unit } else { stmt::Tail::Return }))
    }

    /// A parameter: its tokens (`#[default(d)] name: Type`), and what converts it in the body (an `impl Into<T>`
    /// made a `T`, which a restartable composable's macro does itself).
    fn param(&mut self, p: &Param, restartable: bool, inline: bool) -> (TokenStream, Option<TokenStream>) {
        let span = self.span(p.loc);
        let rust = snake(&p.name.name);
        let name = self.name_ident(&rust, p.name.loc);
        let Some(t) = &p.ty else {
            self.error(p.loc, "a parameter needs a type");
            return (quote!(), None);
        };
        // ((stage 14 WPB) `vararg xs: T`: a `Vec<T>`, Kotlin's array of the arguments, a `List<T>` in the body)
        if p.is_vararg() {
            let el = self.rust_type(t, types::TypePos::Value);
            let ty = Ty::List(Box::new(self.ty_of(t)));
            self.declare_at(&p.name, rust.clone(), LocalKind::Param, ty);
            if let Some(d) = &p.default {
                self.error(d.loc, "a `vararg` parameter has no default (it is given none)");
            }
            return (quote_spanned!(span=> #name: ::std::vec::Vec<#el>), None);
        }
        let ty = self.ty_of(t);
        // ((stage 14 LISTS) one a later default reads: its type itself, the value the default sees)
        let pos = if p.default.is_some() || p.read_by_default {
            types::TypePos::DefaultedParam
        } else {
            types::TypePos::Param
        };
        let rust_ty = self.rust_type(t, pos);
        // ((stage 14 FINAL) an inline function's lambda — not `noinline`, not `crossinline` —: run in place, never
        // kept, so it borrows what it uses: no `'static`; (stage 14 JUMP) an inline composable's too, as Compose's
        // `Column`'s content, which a jump may leave)
        let borrowed = inline
            && !p.modifiers.has(ModifierKind::Noinline)
            && !p.modifiers.has(ModifierKind::Crossinline)
            && matches!(self.unaliased(t).kind, TypeKind::Function(_))
            && !self.unaliased(t).nullable;
        let rust_ty = if borrowed { without_static(rust_ty) } else { rust_ty };
        // (in an inline composable's body, a reference to it: what the lambdas it hands to composables capture —
        // `Box { content() }` —, by a copy, as the macro captures every local)
        let by_ref = (borrowed && self.fun.kompozable).then(|| quote_spanned!(span=> let #name = &#name;));
        let info = self.quiet(|g| g.param_info(p, inline));
        let default = p.default.as_ref().map(|d| {
            // (the builder makes it: the function's locals aren't there; (stage 14 LISTS) the earlier parameters are,
            // by their names, lent — each it reads taken as Kotlin's value of it: a copy, a clone (the object), a
            // function lent)
            let earlier: HashMap<String, resolve::Local> = self
                .scopes
                .last()
                .map(|s| s.iter().filter(|(k, l)| l.kind == LocalKind::Param && *k != "this"))
                .into_iter()
                .flatten()
                .map(|(k, l)| (k.clone(), l.clone()))
                .collect();
            let saved = std::mem::take(&mut self.scopes);
            self.scopes = vec![earlier.clone()];
            let v = self.value_for(d, Some(&info));
            self.scopes = saved;
            let s = self.span(d.loc);
            let mut taken: Vec<&resolve::Local> =
                earlier.values().filter(|l| collections::mentions_ident(&v, &l.rust)).collect();
            taken.sort_by(|a, b| a.rust.cmp(&b.rust));
            let lets = taken.iter().map(|l| {
                let i = ident(&l.rust, s);
                match &l.ty {
                    t if t.is_copy() => quote_spanned!(s=> let #i = *#i;),
                    Ty::Fun(f) if !f.shared => quote!(),
                    _ => quote_spanned!(s=> let #i = ::core::clone::Clone::clone(#i);),
                }
            });
            let lets: Vec<TokenStream> = lets.collect();
            // ((stage 14 LISTS) a default calling with named arguments — `ContentTransform(fadeIn(animationSpec =
            // tween(…)), …, sizeTransform = null)` —: rewritten as a body's calls are, the builder evaluating it)
            let v = if collections::named_call_in(&v) {
                let rt = respan(self.rt().clone(), s);
                let types = self.types_arg(s);
                quote_spanned!(s=> #rt::named_args!(#types { #v }))
            } else {
                v
            };
            if lets.is_empty() {
                quote_spanned!(s=> #[default(#v)])
            } else {
                quote_spanned!(s=> #[default({ #(#lets)* #v })])
            }
        });
        let unaliased = self.unaliased(t);
        let kept_closure = restartable && matches!(unaliased.kind, TypeKind::Function(_)) && !unaliased.nullable;
        let into = types::into_target(&rust_ty);
        let local_ty = ty.clone();
        self.declare_at(&p.name, rust.clone(), LocalKind::Param, local_ty);
        // (a drawing object's: a `&mut` held, reborrowed where it is given on)
        if !t.nullable && self.lent_mut(t) {
            self.mark_mut_ref(&p.name.name);
        }
        if kept_closure && let Some(l) = self.scopes.last_mut().unwrap().get_mut(&p.name.name) {
            l.kept_closure = true;
        }
        let convert = match into {
            Some(target) if !restartable => Some(quote_spanned!(span=>
                let #name: #target = ::core::convert::Into::into(#name);
            )),
            _ => by_ref,
        };
        // ((stage 14 LISTS) one a later default reads may be read there only: Kotlin doesn't warn)
        let allow = if p.read_by_default { quote_spanned!(span=> #[allow(unused_variables)]) } else { quote!() };
        (quote_spanned!(span=> #allow #default #name: #rust_ty), convert)
    }

    /// What a call sees of a parameter of the file's own function.
    pub(crate) fn param_info(&mut self, p: &Param, inline: bool) -> PInfo {
        let (ty_text, lambda, option) = match &p.ty {
            // ((stage 14 WPB) a vararg: a `Vec` of its type)
            Some(t) if p.is_vararg() => {
                (format!("Vec<{}>", self.rust_type(t, types::TypePos::Value)), None, OptionForm::No)
            }
            Some(t) => {
                // ((stage 14 LISTS) one a later default reads: its type itself)
                let plain = p.default.is_some() || p.read_by_default;
                let pos = if plain { types::TypePos::DefaultedParam } else { types::TypePos::Param };
                let rust = self.rust_type(t, pos).to_string();
                let ut = self.unaliased(t);
                // ((stage 16) a `noinline` one's: a value the function keeps, as Kotlin's)
                let stored = !inline || p.modifiers.has(ModifierKind::Noinline);
                let lambda = ut.as_function().filter(|_| !ut.nullable).map(|ft| self.lambda_info(ft, stored));
                // (a fun interface's value — `style: Style` — takes a lambda as its SAM conversion: the interface's
                // lambda, kept, its parameters typed for Rust to find the trait's blanket impl)
                let lambda = lambda.or_else(|| {
                    let name = t.simple_name().filter(|_| !t.nullable)?;
                    let Some(fi) = resolve::fun_interface_type(&name) else {
                        // ((stage 18) the crate's own: its function's receiver and parameters)
                        return self.user_sam_info(&name);
                    };
                    let mut info = Callee::from_item(fi).params.remove(0).lambda?;
                    (info.stored, info.typed) = (true, true);
                    Some(info)
                });
                let option = match (t.nullable, p.default.is_some() || p.read_by_default) {
                    (false, _) => OptionForm::No,
                    (true, false) => OptionForm::IntoOption,
                    (true, true) => OptionForm::Option,
                };
                // ((stage 14 WPB) `((A) -> R)?`: an `Option` of a shared closure, a lambda given made one)
                let (lambda, option, rust) = match ut.as_function().filter(|_| ut.nullable) {
                    Some(ft) => {
                        let mut info = self.lambda_info(ft, true);
                        (info.stored, info.typed, info.file_inline) = (true, true, false);
                        // (a suspending one gives a boxed future, as the shared closure does)
                        info.boxed = info.suspend;
                        // (its type as the index writes one, `Option<Rc<dyn Fn(A) -> R>>`: what the calls read)
                        let output = if info.unit_output() { String::new() } else { format!(" -> {}", info.output) };
                        let inner = if info.suspend {
                            format!("Fn({}) -> Pin<Box<dyn Future<Output = {}>>>", info.inputs.join(", "), info.output)
                        } else {
                            format!("Fn({}){output}", info.inputs.join(", "))
                        };
                        (Some(info), OptionForm::Option, format!("Option<Rc<dyn {inner}>>"))
                    }
                    None => (lambda, option, rust),
                };
                (rust, lambda, option)
            }
            None => (String::new(), None, OptionForm::No),
        };
        PInfo {
            kotlin: p.name.name.clone(),
            rust: snake(&p.name.name),
            ty: ty_text,
            default: if p.default.is_some() { PDefault::Builder } else { PDefault::None },
            vararg: p.is_vararg(),
            lambda,
            option,
        }
    }

    // ---- Top-level properties ----------------------------------------------------------------------------------

    /// `v`, of type `value_ty`, as a value of the type `declared` is written as: an interface's shared object made of a
    /// value of its own type (`val fade: AnimationSpec<Color> = tween(…)`: an `Arc<dyn AnimationSpec<Color>>`).
    pub(crate) fn as_declared(&self, v: TokenStream, value_ty: &Ty, declared: &TokenStream, span: Span) -> TokenStream {
        let d = declared.to_string().replace(' ', "");
        let own = matches!(value_ty, Ty::Named(n, _) if !matches!(n.as_str(), "Arc" | "Rc")
            && resolve::trait_object(n).is_none());
        if own && d.starts_with("::std::sync::Arc<dyn") {
            quote_spanned!(span=> ::std::sync::Arc::new(#v))
        } else if own && d.starts_with("::std::rc::Rc<dyn") {
            quote_spanned!(span=> ::std::rc::Rc::new(#v))
        } else {
            v
        }
    }

    fn top_property(&mut self, p: &Property) -> TokenStream {
        let span = self.span(p.loc);
        // ((stage 16) Kotlin's parser refuses one at the top level: "Destructuring declarations are only allowed for local
        // variables/values")
        let Binding::Name(n) = &p.binding else {
            self.error(p.loc, "a destructuring declaration is only allowed for local variables (Kotlin's rule)");
            return quote!();
        };
        // ((stage 14 WPB) an extension property, a top-level `var`, a delegated one, one with accessors: `property`)
        if p.receiver.is_some() {
            return self.extension_property_decl(p);
        }
        if p.getter.is_some() || p.setter.is_some() {
            return self.top_level_accessors(p);
        }
        if p.is_var() || p.is_delegated() {
            return self.top_level_shared(p);
        }
        let init = match &p.init {
            PropertyInit::Value(e) => e,
            PropertyInit::Delegate(_) => unreachable!("a delegated property is shared"),
            PropertyInit::None => {
                self.error(n.loc, format!("`{}` needs a value", n.name));
                return quote!();
            }
        };
        self.fun = FnState::default();
        self.scopes = vec![HashMap::new()];
        self.receivers.clear();
        // (its type written, or its value's)
        let Some(val) = self.file.vals.get(&n.name).cloned() else {
            self.error(
                n.loc,
                format!("write `{}`'s type: KompozR can't tell its value's type (`val {}: Type = …`)", n.name, n.name),
            );
            return quote!();
        };
        let vis = self.visibility(&p.modifiers, p.loc);
        let name = self.name_ident(&val.rust, n.loc);
        let rt = match &p.ty {
            Some(t) => self.rust_type(t, types::TypePos::Value),
            None => self.rust_of_ty(&val.ty, self.span(n.loc)),
        };
        let allow = allow_attr(span);
        match val.form {
            ValForm::Shared { .. } => self.top_level_shared(p),
            ValForm::Accessors { .. } => self.top_level_accessors(p),
            ValForm::Const => {
                let v = self.value(init);
                quote_spanned!(span=> #allow #vis const #name: #rt = #v;)
            }
            ValForm::StrConst => {
                // ((WP7: search/tooltips) literals joined by `+`: Kotlin's constant of their text, one literal)
                let v = match literal_text(init) {
                    Some(text) if !matches!(init.kind, ExprKind::String(_)) => {
                        let mut l = proc_macro2::Literal::string(&text);
                        l.set_span(self.span(init.loc));
                        quote!(#l)
                    }
                    _ => self.expr(init).ts,
                };
                quote_spanned!(span=> #allow #vis const #name: &str = #v;)
            }
            ValForm::Static => {
                let value_ty = self.peek_ty(init);
                let v = self.value(init);
                let v = self.as_declared(v, &value_ty, &rt, span);
                let kt = self.kt(span);
                quote_spanned! {span=>
                    #allow
                    #vis static #name: #rt = {
                        #[allow(unused_imports)]
                        use #kt::ext::*;
                        #v
                    };
                }
            }
            ValForm::ThreadLocal => {
                let value_ty = self.peek_ty(init);
                let v = self.value(init);
                // ((stage 16 K3) a read-only collection's view of a mutable one: `collections`)
                let declared = p.ty.as_ref().map(|t| self.ty_of(t));
                let v = match declared {
                    Some(d) if self.collection_coerces(&value_ty, &d) => {
                        self.collection_coerce(v, &value_ty, &d, span).unwrap_or_else(|v| v)
                    }
                    // ((stage 18) an API class's value of its API interface: `val e: Effect = Crop(…)`)
                    Some(d)
                        if matches!((value_ty.non_null(), d.non_null()), (Ty::Named(f, _), Ty::Named(t, _))
                            if self.api_converts(&f, &t)) =>
                    {
                        self.coerce(v, &value_ty, &d, span)
                    }
                    _ => self.as_declared(v, &value_ty, &rt, span),
                };
                let kt = self.kt(span);
                let rtp = respan(self.rt().clone(), span);
                let kz_types = self.types_arg(span);
                quote_spanned! {span=>
                    #kt::thread_local! {
                        #allow
                        #vis static #name: #rt = {
                            #[allow(unused_imports)]
                            use #kt::ext::*;
                            #rtp::named_args!(#kz_types #v)
                        };
                    }
                }
            }
        }
    }
}

/// The overlay of the module table's Rust items: its functions, methods, properties, enum variants and types (a
/// `const`/`static`/`thread_local!` is read as before, through `kt::top_level!`, which tells them apart), and its
/// type aliases.
fn rust_overlay(
    module: Option<&crate::module::ModuleTable>,
    call_file: Option<&std::path::Path>,
    call_line: Option<u32>,
) -> crate::index::overlay::Overlay {
    use crate::index::overlay::{intern, intern_params};
    let mut o = crate::index::overlay::Overlay::default();
    let Some(m) = module else { return o };
    // ((stage 17 K8) and the private functions of the file the text is in: its code sees them — (K10) of the Rust
    // module the call is in)
    let private = m.private_seen(call_file, call_line);
    for r in m.rust.iter().chain(private) {
        // (a Rust trait that is a base class of Kotlin's: stage 14 WPA)
        if let Some((open, required)) = &r.base {
            o.bases.push(crate::index::Base {
                kotlin: intern(&r.kotlin),
                rust: intern(&r.rust),
                open: *open,
                required: crate::index::overlay::intern_strs(required.iter().map(|s| intern(s)).collect()),
                value: "",
                params: &[],
                assoc: &[],
            });
            continue;
        }
        if let Some(target) = &r.alias {
            o.aliases.push((intern(&r.rust), intern(target)));
            continue;
        }
        let is_type = r.kind == crate::index::Kind::Value && r.owner == r.rust;
        if r.kind == crate::index::Kind::Value && !is_type {
            continue;
        }
        let params = r
            .params
            .iter()
            .map(|p| crate::index::Param {
                rust: intern(&p.rust),
                kotlin: intern(&p.kotlin),
                ty: intern(&p.ty),
                default: match (&p.default, &p.kotlin_default) {
                    (Some(d), _) => crate::index::Default::Rust(intern(d)),
                    (None, Some(k)) => crate::index::Default::Kotlin(intern(k)),
                    (None, None) => crate::index::Default::None,
                },
                vararg: p.vararg,
                lambda: None,
            })
            .collect();
        o.items.push(crate::index::Item {
            kotlin: intern(&r.kotlin),
            rust: intern(&r.rust),
            kind: r.kind,
            krate: "",
            module: intern(&r.module),
            owner: intern(&r.owner),
            via: intern(&r.via),
            receiver: r.receiver,
            params: intern_params(params),
            ret: intern(&r.ret),
            flags: r.flags,
        });
    }
    o
}

/// How a top-level `val` of type `ty` is held.
fn val_form(p: &Property, ty: &Ty) -> ValForm {
    // ((stage 14 WPB) a `var` or a delegated property: through a thread-local delegate, see `property`; one with
    // accessors and no value: its getter)
    if (p.getter.is_some() || p.setter.is_some()) && !p.is_delegated() {
        return ValForm::Accessors { setter: p.is_var() };
    }
    if p.is_var() || p.is_delegated() {
        return ValForm::Shared { mutable: p.is_var() };
    }
    let literal = |e: &Expr| -> bool {
        fn lit(e: &Expr) -> bool {
            match &e.kind {
                ExprKind::Number(_) | ExprKind::Bool(_) | ExprKind::Char(_) => true,
                ExprKind::Prefix { op: PrefixOp::Minus | PrefixOp::Plus, operand } => lit(operand),
                ExprKind::Paren(x) => lit(x),
                ExprKind::Binary {
                    op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem,
                    lhs,
                    rhs,
                } => lit(lhs) && lit(rhs),
                _ => false,
            }
        }
        lit(e)
    };
    let PropertyInit::Value(init) = &p.init else { return ValForm::ThreadLocal };
    // (made by a `const fn` of the API from literals, lambdas and such calls of its own: `compositionLocalOf { … }`,
    // (stage 20) `compositionLocalOf(structuralEqualityPolicy()) { … }`, a static, known by its address as a local is)
    fn made_const(e: &Expr, literal: &dyn Fn(&Expr) -> bool) -> bool {
        match &e.kind {
            ExprKind::Call { callee, type_args: _, args, trailing_lambda: _ } => {
                matches!(&callee.kind, ExprKind::Name(n)
                    if free_functions(&n.name).any(|i| i.has(crate::index::flags::CONST)))
                    && args.iter().all(|a| {
                        literal(&a.value)
                            || matches!(a.value.kind, ExprKind::Lambda(_))
                            || made_const(&a.value, literal)
                    })
            }
            _ => false,
        }
    }
    let made_const = made_const(init, &literal);
    match ty {
        Ty::Int | Ty::Long | Ty::Float | Ty::Double | Ty::Bool | Ty::Char if literal(init) => ValForm::Const,
        Ty::String if literal_text(init).is_some() => ValForm::StrConst,
        _ if made_const => ValForm::Static,
        _ => ValForm::ThreadLocal,
    }
}

/// The text of a string literal without templates, or of such literals joined by `+` (`"a " + "b"`: (WP7:
/// search/tooltips) Kotlin's constant expression, a `const val`'s).
fn literal_text(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::String(s) => s
            .parts
            .iter()
            .map(|p| match p {
                StringPart::Text { text, .. } => Some(text.as_str()),
                StringPart::Expr { .. } => None,
            })
            .collect(),
        ExprKind::Binary { op: BinaryOp::Add, lhs, rhs } => Some(literal_text(lhs)? + &literal_text(rhs)?),
        ExprKind::Paren(x) => literal_text(x),
        _ => None,
    }
}

/// The last segment of a dotted name.
pub(crate) fn last_segment(dotted: &str) -> &str {
    dotted.rsplit('.').next().unwrap_or(dotted)
}

/// (WP7: search/tooltips) Whether the annotations hold `@Suppress("…")` of `name` (among its names).
fn suppresses(annotations: &[Annotation], name: &str) -> bool {
    annotations.iter().filter(|a| a.name.last().name == "Suppress").flat_map(|a| a.args.iter().flatten()).any(|arg| {
        matches!(&arg.value.kind, ExprKind::String(s)
            if matches!(s.parts.as_slice(), [StringPart::Text { text, .. }] if text == name))
    })
}

/// Kotlin's `@Deprecated(message, replaceWith = ReplaceWith(expression))` as Rust's `#[deprecated(note = …)]` (its
/// `level` is a warning in Rust whatever it is: rustc has no deprecation error); nothing without the annotation.
pub(crate) fn deprecated_attr(annotations: &[Annotation], span: Span) -> TokenStream {
    let Some(a) = annotations.iter().find(|a| a.name.last().name == "Deprecated" && a.use_site.is_none()) else {
        return quote!();
    };
    let text = |e: &Expr| match &e.kind {
        ExprKind::String(s) => match s.parts.as_slice() {
            [StringPart::Text { text, .. }] => Some(text.clone()),
            [] => Some(String::new()),
            _ => None,
        },
        _ => None,
    };
    let args = a.args.as_deref().unwrap_or(&[]);
    let named = |n: &str| args.iter().find(|arg| arg.name.as_ref().is_some_and(|i| i.name == n));
    let positional: Vec<&Arg> = args.iter().filter(|arg| arg.name.is_none()).collect();
    let message = named("message").or(positional.first().copied()).and_then(|arg| text(&arg.value));
    let replace = named("replaceWith").or(positional.get(1).copied()).and_then(|arg| match &arg.value.kind {
        ExprKind::Call { callee, args, .. } if matches!(&callee.kind, ExprKind::Name(n) if n.name == "ReplaceWith") => {
            args.iter().find(|a| a.name.as_ref().is_none_or(|i| i.name == "expression")).and_then(|a| text(&a.value))
        }
        _ => None,
    });
    let note = match (message.filter(|m| !m.is_empty()), replace.filter(|r| !r.is_empty())) {
        (Some(m), Some(r)) => format!("{m} (replace with `{r}`)"),
        (Some(m), None) => m,
        (None, Some(r)) => format!("replace with `{r}`"),
        (None, None) => return quote_spanned!(span=> #[deprecated]),
    };
    quote_spanned!(span=> #[deprecated(note = #note)])
}

/// The lints generated code may trip that the Kotlin it comes from doesn't make wrong: it is written for Kotlin's
/// meaning, not Rust's style.
fn allow_attr(span: Span) -> TokenStream {
    quote_spanned! {span=>
        #[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
    }
}

/// A loop or block label, `'name`.
pub(crate) fn lifetime(name: &str, span: Span) -> TokenStream {
    let tick = proc_macro2::Punct::new('\'', proc_macro2::Spacing::Joint);
    let mut tick = proc_macro2::TokenTree::Punct(tick);
    tick.set_span(span);
    let i = proc_macro2::Ident::new(name, span);
    quote!(#tick #i)
}

/// `tokens` with every span made `span`.
/// An expression an `as` cast is written after: parenthesized when it has a binary operator at its top (`w / 2` —
/// `as` binds tighter —), else as it is (a name, a call chain, a unary operator's operand).
pub(crate) fn cast_operand(ts: TokenStream) -> TokenStream {
    use proc_macro2::TokenTree;
    let binary = ts.clone().into_iter().enumerate().any(
        |(k, t)| matches!(&t, TokenTree::Punct(p) if k > 0 && !matches!(p.as_char(), '.' | ':' | '!' | '#' | '\'')),
    );
    if binary { quote!((#ts)) } else { ts }
}

pub(crate) fn respan(tokens: TokenStream, span: Span) -> TokenStream {
    tokens
        .into_iter()
        .map(|t| match t {
            proc_macro2::TokenTree::Group(g) => {
                let mut group = proc_macro2::Group::new(g.delimiter(), respan(g.stream(), span));
                group.set_span(span);
                proc_macro2::TokenTree::Group(group)
            }
            mut t => {
                t.set_span(span);
                t
            }
        })
        .collect()
}

/// A parameter's type `impl Fn(…) -> R + 'static` without its `+ 'static`.
fn without_static(ts: TokenStream) -> TokenStream {
    let tokens: Vec<proc_macro2::TokenTree> = ts.clone().into_iter().collect();
    match tokens.as_slice() {
        [
            rest @ ..,
            proc_macro2::TokenTree::Punct(plus),
            proc_macro2::TokenTree::Punct(q),
            proc_macro2::TokenTree::Ident(s),
        ] if plus.as_char() == '+' && q.as_char() == '\'' && s == "static" => rest.iter().cloned().collect(),
        _ => ts,
    }
}

/// (stage 20) A crate of the index by its path in the generated Rust: one of KompozR's own through the umbrella crate
/// where the app has it (`::kompoz::ui` for `kompoz_ui`), else by itself (`::kompoz_ui`); a library's that isn't
/// KompozR's own by itself (`::example_charts`: the app depends on it by its own name). None for one of KompozR's
/// the umbrella has no module of (the umbrella itself).
pub(crate) fn crate_path(krate: &str, umbrella: Option<&TokenStream>, span: Span) -> Option<TokenStream> {
    match umbrella.filter(|_| kompoz_api_index::packages::own_crate(krate)) {
        Some(u) => {
            let module = proc_macro2::Ident::new(krate.strip_prefix("kompoz_")?, span);
            let u = respan(u.clone(), span);
            Some(quote_spanned!(span=> #u::#module))
        }
        None => {
            let k = proc_macro2::Ident::new(krate, span);
            Some(quote_spanned!(span=> ::#k))
        }
    }
}

/// (stage 20) [`Gen::outside_path`]'s path of `name`, the file's imports `imports` and the umbrella crate `umbrella`
/// given (the name not the file's own).
fn outside_path_in(
    name: &str,
    krate: Option<&str>,
    imports: Imports<'_>,
    umbrella: Option<&TokenStream>,
    span: Span,
) -> Option<TokenStream> {
    // ((stage 17 K8) a type the file imports from another crate than the prelude takes the name from:
    // `::kompoz::http::ContentType`, by the public module the crate has it in, `::kompoz::http::plugins::cookies::
    // Cookie`)
    if let Some(u) = umbrella
        && let Some(k) = imports.crates.get(name).copied().filter(|k| krate.is_none_or(|c| c == *k))
    {
        let base = crate_path(k, Some(u), span)?;
        let module = crate::index::MODULES.iter().find(|(n, c, _)| *n == name && *c == k).map_or("", |(_, _, m)| *m);
        let segs = module.split("::").filter(|s| !s.is_empty()).map(|s| proc_macro2::Ident::new(s, span));
        let i = proc_macro2::Ident::new(name, span);
        return Some(quote_spanned!(span=> #base #(::#segs)*::#i));
    }
    let imports = imports.outside;
    // ((stage 20) the one the file's import names where the name alone doesn't say,
    // `import dev.kompozr.foundation.text.undo_manager.UndoManager`)
    let imported = imports.get(name).copied().filter(|(k, _)| krate.is_none_or(|c| c == *k));
    let (krate, module) = match (imported, krate) {
        (Some(found), _) => Some(found),
        (None, Some(k)) => {
            crate::index::OUTSIDE.iter().find(|(n, c, _)| *n == name && *c == k).map(|(_, c, m)| (*c, *m)).or_else(
                || {
                    // ((stage 20) a name the prelude has as another crate's: `krate`'s by its path, the UI's `Posture`
                    // (Kotlin's `UiMediaScope.Posture`) beside material3-adaptive's)
                    crate::index::prelude_pick(name)
                        .filter(|pick| *pick != k)
                        .and_then(|_| crate::index::MODULES.iter().find(|(n, c, _)| *n == name && *c == k))
                        .map(|(_, c, m)| (*c, *m))
                },
            )
        }
        (None, None) => crate::index::outside_prelude(name),
    }?;
    let base = crate_path(krate, umbrella, span)?;
    let segs = module.split("::").filter(|s| !s.is_empty()).map(|s| proc_macro2::Ident::new(s, span));
    let i = proc_macro2::Ident::new(name, span);
    Some(quote_spanned!(span=> #base #(::#segs)*::#i))
}

/// The file's imports [`outside_path_in`] reads: [`FileTable::crate_imports`] and [`FileTable::outside_imports`].
#[derive(Clone, Copy)]
struct Imports<'a> {
    crates: &'a HashMap<String, &'static str>,
    outside: &'a HashMap<String, (&'static str, &'static str)>,
}

/// (stage 20) [`Gen::outside_paths`]: the names the file declares or binds, its imports, the umbrella and UI crates.
#[derive(Clone)]
pub(crate) struct OutsidePaths {
    own: std::collections::HashSet<String>,
    crate_imports: HashMap<String, &'static str>,
    imports: std::collections::HashMap<String, (&'static str, &'static str)>,
    umbrella: Option<TokenStream>,
    ui: TokenStream,
}

impl OutsidePaths {
    /// An API name the prelude doesn't bring into scope by its path (none: the prelude's or the file's own).
    pub(crate) fn path(&self, name: &str, span: Span) -> Option<TokenStream> {
        if self.own.contains(name) || crate::index::overlay::local_class(name).is_some() {
            return None;
        }
        let imports = Imports { crates: &self.crate_imports, outside: &self.imports };
        outside_path_in(name, None, imports, self.umbrella.as_ref(), span)
    }

    /// A type of the API index's text, parsed: its names by their paths where the prelude doesn't have them.
    pub(crate) fn types(&self, tokens: TokenStream, span: Span) -> TokenStream {
        respan(lambda::std_paths(tokens, &self.ui, &|n| self.path(n, span)), span)
    }
}
