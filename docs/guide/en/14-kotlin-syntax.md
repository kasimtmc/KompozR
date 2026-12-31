# 14. The Kotlin syntax

KompozR's Kotlin syntax is Kotlin as Compose apps write it, translated to Rust at compile time by a procedural macro. There is no Kotlin compiler and no JVM: the Kotlin becomes the same Rust you would write by hand, calling the same crates.

## Where it goes

- A `.kr` file, read by `kompoz_file!("src/app.kr")` (path from the crate's folder). The file is plain Kotlin: anything Kotlin allows can be written in it, and the translation's errors name its lines (`file:line:column`). rustc's own errors in the Rust it becomes (a type mismatch) are on the Kotlin line and column too: rustc shows them in the copy of the file that `kompoz_file!` keeps under the target directory (`target/debug/kompoz-kr/<crate>/src/app.kr`: the same text at the same lines and columns, written anew at each build, so fix the file itself, not the copy); kompoz-lsp shows them in the file as you type.
  KompozR's Kotlin files are `.kr` (KompozR's first and last letters), not `.kt`: a `.kt` file is JVM Kotlin's, such as an Android app's own Kotlin that kotlinc compiles, and editors and tools keep the two apart. `kompoz_file!` refuses a `.kt` file and says to rename it (`` `src/app.kt`: KompozR's Kotlin files are `.kr` now: rename it to `src/app.kr` ``).
- A `kompoz! { … }` block in a Rust source. Rust's lexer reads the block first, so a few things Kotlin allows can't be written in it: backtick names (`` `fun name` ``), the escapes `\$` and `\b` and four-digit `\u` (write `${'$'}`, `\u{8}`, `\u{41}`), raw strings with backslashes, a name right before a quote (`else"y"`). The macro says what to write instead.

The declarations of a crate's `.kr` files and `kompoz!` blocks see each other as a Kotlin package's do, and they see the crate's `pub` Rust items; Rust sees what the Kotlin declares. Here a Rust program has Kotlin in it, and each calls the other:

<!-- example: examples/kotlin_inline.rs -->
```rust
// A Rust program with Kotlin inside it: kompoz! { } translates its Kotlin where it stands, and each side calls the
// other (the Kotlin sees the crate's `pub` Rust items; the Rust sees what the Kotlin declares).

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz! {
    @Kompozable
    fun Greeting(name: String) {
        Text("Hello, ${shout(name)}!")
    }
}

/// A Rust function the Kotlin calls.
pub fn shout(name: String) -> String {
    name.to_uppercase()
}

fn main() -> ExitCode {
    App::new("Greeting").run(kompozable_lambda!(|| Greeting("KompozR".to_string())))
}
```

The Kotlin calls a Rust function with its parameters' names in camelCase. A `Kotlin:` line in its doc comment says more, written as Kotlin declares the function: other names, Kotlin defaults (a Rust `#[default]` wins over one), and a `vararg` parameter, which the Rust takes as a `Vec<T>` or a `&[T]`. The Kotlin then gives it any number of values, a spread array (`*words`, a Kotlin `vararg` passed on) or, by name, an array; `vararg args: Any?` takes a `Vec<Option<Rc<dyn KtObject>>>`, each value made Kotlin's object (`null` a `None`):

```rust
/// Kotlin: `joinWith(separator: String = "-", vararg parts: String): String`
pub fn join_with(sep: &str, words: Vec<String>) -> String {
    words.join(sep)
}
```

`joinWith(", ", "a", "b")`, `joinWith()`, `joinWith(parts = arrayOf("p", "q"))` and, in a Kotlin function `fun f(vararg words: String)`, `joinWith("/", "start", *words)` all call it.

A Kotlin `List` given where the Rust takes a slice (`&[String]`) is its elements, a mutable list's or a function's `List` parameter's as they are then. A `vararg` the Rust takes as any iterable (`impl IntoIterator<Item = S>` with `S: Into<String>`, as `FileKitType.File(vararg extensions: String)` is) takes a list as it is (`FileKitType.File(listOf("png"))`), and none given is an empty list of what its elements convert to.

A `pub` struct of the crate that derives `KotlinProperties`, every field visible, is a Kotlin data class there. `DeviceSettings(clipboard = true, batteryAlerts = false)` builds it with its fields named (or in order); the fields left out are its `Default`'s, a derived one or one written by hand anywhere in the crate, and without a `Default` the error names the fields missing. `saved.copy(clipboard = false)` is a clone with those fields changed. Its fields are its properties, and `#[kotlin(set)]` (on a field, or on the struct for all of them) makes them writable.

Its values are Rust's values, as a data class's are: `val changed = saved` is a copy of `saved`, and `changed.clipboard = false` on a `#[kotlin(set)]` field changes that copy only (the translation makes such a `val` a `let mut`). Kotlin, where a class is a shared object, would change `saved` too; to change what `saved` holds, make it a `var` and assign it (`saved = saved.copy(clipboard = false)`).

## What is translated

Composables and everything Compose's API takes (named and default arguments, trailing lambdas, receivers such as `RowScope.() -> Unit`, `Modifier` chains, `by` delegates to state), and Kotlin itself: classes (data, enum, sealed, open, abstract, inner, generic, with declaration-site variance), interfaces, objects and companions, extension functions and properties, operators, overloads, `when`, `try`/`catch`/`finally` and `throw`, `return@label` out of lambdas, `suspend` functions and coroutines, `Flow`, scope functions, the standard library's collections and strings, `kotlin.time.Duration`, `@Preview` and `@PreviewParameter`.

This is how the parts of a Kotlin program map to Rust:

| Kotlin | Rust |
| --- | --- |
| `@Kompozable fun Name()` | `#[kompozable] fn Name()` |
| `var x by remember { mutableStateOf(0) }` | `let mut x = remember(mutable_state_of(0));`, a state variable: `x`, `x = 1`, `x += 1` (part 2) |
| `fun f(a: Int = 1)`, `f(a = 2)` | a `#[default(1)]` parameter, `f(a = 2)` in a `#[kompozable]` body |
| `Modifier.fillMaxSize()`, `16.dp` | `Modifier.fill_max_size()`, `16.dp()` |
| a lambda `{ … }`, `{ x = it }`, `onClick = { n++ }` | the same where a parameter takes a lambda: `{ … }`, `{ x = it }`, `on_click = n += 1`; a closure elsewhere (part 2) |
| `data class` | a struct with `Clone`, `PartialEq`, `Debug`, `copy` |
| `sealed interface` with objects and data classes | a trait and a struct per case (or, by hand, an enum) |
| `fun List<T>.f()` (extension) | a trait implemented for the type |
| `class VM : ViewModel()` | a struct implementing `ViewModel` |
| `suspend fun`, `launch { }` | `async fn`, `scope.launch({ … })` |
| `throw`, `try`/`catch` | an unwinding panic caught where `catch` is (keep `panic = "unwind"`) |

Rust code using the translated Kotlin calls it by these names: a property `label` is the method `label()` (and `set_label(v)` for a `var`), a function its name in snake_case. Kotlin lets one name have several functions (overloads), and a property beside a function (`val label` and `fun label()`, in a class, its supertypes, an object or at the top level, extensions too); Rust has one method per name, so those functions are named by their parameters' types: `describe(n: Int)` is `describe_int`, `label()` is `label_0`, while the property keeps `label()`. The Kotlin reaches each as Kotlin does (`x.label` reads the property, `x.label()` calls the function), and a name declared once keeps its plain name. Where an open class's property has the Rust name of a function of its base class, both are trait methods: Rust names the trait, `MidOpen::tag(&*m)` and `RootOpen::tag(&*m)`. A generic function beside a property is named so too (`fun <T> size(x: T)` is `size_t`). A reference to one of the two (`Badge::label`) names the one its expected type says, as in Kotlin: `KProperty1<Badge, String>` the property, `KFunction1<Badge, String>` the function, a function type the one with its parameter count; where both fit, or nothing says which, it is Kotlin's overload resolution ambiguity, an error. `KPropertyN` and `KFunctionN` values are the functions they read or call: call them (`p(badge)`) or pass them where a function type is taken.

A top-level type named as one of Rust's prelude's names (`Sized`, `Send`, `Clone`, `Copy`, `Default`, `Drop`, `Fn`, `Iterator`, `Result`, `Ok`, `Err`, `Some`, `None`, …) or a standard type the generator reads (`Vec`, `Option`, `String`, `Box`, …) is `Kt` and its name in Rust: `interface Sized` is the trait `KtSized`, `class Ok` the struct `KtOk`, `typealias Result = …` the type `KtResult`, so the module's own Rust keeps the prelude's (`T: ?Sized`, `Ok(x)`). The Kotlin names it as written, and kompoz-lsp's hover shows the Rust name; a nested type has its outer type's prefix instead (`Shape.Clone` is `ShapeClone`).

Kotlin's variance of its own types holds: a `List<Dog>` is a `List<Animal>`, a `Set<Dog>` an `Iterable<Animal>` or a `Collection<Animal>`, and so are sets, a map's values, pairs, nullable ones, `Flow`s, a function type's result and, the other way, its parameters (a `(Animal) -> Unit` is a `(Dog) -> Unit`), nested too; where the wider type is taken, the elements are made it. A collection literal takes its type from where it goes, as Kotlin infers it: `val zoo: List<Animal> = listOf(Dog(), Cow())`, `listOf(1, "a")` given to a `List<Any>`, an `if`'s or a lambda's `listOf(…)` of the declared type; without a type there, the elements' nearest common type of the user's (`listOf(Dog(), Cow())` is a `List<Animal>`). An extension's body reaches its receiver's members without `this.` (`val String.twin get() = length * 2`, `fun Base.g() = n + c()`), and an extension of a supertype applies to the values of its subtypes.

A name means what Kotlin's scopes make it, the program's own before the API's: in a class, its nested class (`fun slot() = Slot(2.5)` beside `data class Slot<T>(val value: T)`), in a function its local class, in the file its top-level class (unless the file imports the API's type of that name), even where the API has a type of the same name. A nested class's name is seen in its outer class and in all that holds (a nested interface's members, a nested class's, a supertype's nested classes in a subclass), the innermost class's first, before any import, and a signature means it wherever it is read: `interface Filter { fun keep(e: Entry): Boolean }` in `class Catalog { data class Entry(…) }` takes a `Catalog.Entry`, also in an `object : Catalog.Filter` elsewhere, though an imported library has an `Entry`. Java's `ArrayList` is Kotlin's `MutableList` with its three constructors: `ArrayList<String>()` (or `ArrayList()` where the type is declared), `ArrayList(16)` (an initial capacity; a negative one throws `IllegalArgumentException`) and `ArrayList(names)`, a new list of a collection's elements (a list, a mutable list, a set): changing the copy leaves the original as it was. `HashSet`, `LinkedHashSet`, `HashMap` and `LinkedHashMap` are Kotlin's `MutableSet` and `MutableMap` with Java's constructors: empty, `(initialCapacity)`, `(initialCapacity, loadFactor)` (a negative capacity or a load factor not above 0 throws `IllegalArgumentException`) and a copy of a collection (`HashSet(names)`) or of a map (`HashMap(ages)`). `LinkedHashMap(16, 0.75f, true)` is access-ordered, as Java's: its entries in the order they were last used (`get`, `put`, `getOrPut`), the least recently used first; a subclass overriding `removeEldestEntry` — `object : LinkedHashMap<String, Bitmap>(16, 0.75f, true) { override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Bitmap>?) = size > 20 }`, or a class of its own, `class Cache(val max: Int) : LinkedHashMap<String, Bitmap>(16, 0.75f, true)` — is asked after each new entry and its eldest removed when it says so: Android's LRU cache. A generic nested class made by its outer class's name, `Holder.Slot(1)`, is of the type arguments its arguments tell, as inside the class.

Rust's integers keep their types in Kotlin, every bit kept from Rust to Kotlin and back: `i32` is `Int`, `i64` `Long`, `u8` `UByte`, `u16` `UShort`, `u32` `UInt`, `u64` `ULong`, `i8` `Byte`, `i16` `Short`; the API's `usize` and `isize` indices and counts are Compose's `Int`s (`lineCount`, a text's `length`), and `i128` and `u128` keep Rust's types. A value read from a Rust property or method and given back to a Rust parameter is the same value (a `u64` id at `u64::MAX` comes back as `u64::MAX`). Where an integer meets another integer type it is converted as it is only where nothing is lost: a `UInt` given where a `Long` is, a `UByte` in an `Int`'s arithmetic, and between two types as wide (`ULong` and `Long`, `UInt` and `Int`: an ARGB color's `Int`) every bit kept, as Kotlin's `toLong()` and `toULong()` keep them. Where not every value fits (a `usize` where an `Int` is, an `Int` given to a `u8` or a `usize` parameter) the value is checked: one that doesn't fit throws Kotlin's `ArithmeticException`, never a value cut to fewer bits; an `Int` literal is of the type it is given to, and rustc says when it doesn't fit. Two integers of different types compare by their values (a `usize` with an `Int`). `UInt` and `ULong` don't mix with `Int` and `Long` in arithmetic, as in Kotlin: write `1u` or convert (`id.toLong()`). Kotlin's own conversions (`toInt()`, `toUByte()`, `toULong()`) cut as Kotlin's do: that is what writing them asks for.

kotlinx.serialization's `@Serializable` classes are kompoz-json's typed JSON (feature `json`): `Json.encodeToString(value)`, `Json.decodeFromString<T>(text)`, `Json { ignoreUnknownKeys = true; encodeDefaults = true }` and Ktor's `body<T>()` and `setBody(value)` write and read them as kotlinx does, byte for byte. A data class, a plain final class or a value class is its constructor's properties (`val` and `var`) under their Kotlin names or `@SerialName`s, in their order: a default value is left out unless `encodeDefaults` or `@EncodeDefault` writes it, and is what a missing property reads as; a `@Transient` property isn't written (it reads as its default); a nullable one is `null`; `@JsonNames` are read too. A value read back is made by its constructor, so its `init` blocks run as Kotlin's do. Any enum class (kotlinx writes them without `@Serializable` too) is its entry's name or `@SerialName`; an `object` and a `data object` are `{}`; a `@Serializable` sealed class or interface is its case's object, the class discriminator first (`"type"`, or the class's `@JsonClassDiscriminator`) holding the case's serial name: its `@SerialName`, else its qualified name (`Shape.Circle`, `com.example.Shape.Circle`). Floats are written as Kotlin writes them (`1.0E16`, `1.0E-5`). Lists, sets and maps (mutable ones too), JSON elements and these classes nest in each other; `@JsonIgnoreUnknownKeys` and `Json`'s settings (`explicitNulls`, `coerceInputValues`, `prettyPrint`, …) hold; `catch (e: SerializationException)` catches what kotlinx would throw. A class with what kotlinx writes and this doesn't — a property of its body with a backing field, a base class with state, type parameters, a property of its own serializer (`@Serializable(with = …)`) or `@Contextual` — has no JSON, and rustc names what `encodeToString` lacks (the [known limits](../../limits.md#json)). `@Serializable` keeps giving what `rememberSaveable`, `rememberSerializable` and navigation's typed routes take (`Saveable`), beside the JSON.

The same small program in both, with a data class, a sealed interface and an extension function:

<!-- example: kr/kotlin_syntax/tasks.kr -->
```kotlin
package guide.kotlin

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

data class Task(val title: String, val done: Boolean = false)

sealed interface Filter {
    object All : Filter
    object Open : Filter
    data class Search(val text: String) : Filter
}

fun List<Task>.visible(filter: Filter): List<Task> = when (filter) {
    Filter.All -> this
    Filter.Open -> filter { !it.done }
    is Filter.Search -> filter { it.title.contains(filter.text, ignoreCase = true) }
}

@Kompozable
fun TaskList(tasks: List<Task>, filter: Filter) {
    val shown = tasks.visible(filter)
    Column {
        Text("${shown.size} of ${tasks.size}")
        shown.forEach { task -> Text(if (task.done) "✓ ${task.title}" else task.title) }
    }
}
```

<!-- example: rs/kotlin_syntax/tasks.rs -->
```rust
use kompoz::prelude::*;

// A data class: a struct with Clone and PartialEq (equals, copy); a default: a constructor of your own.
#[derive(Clone, PartialEq, Debug)]
pub struct Task {
    pub title: String,
    pub done: bool,
}

impl Task {
    pub fn new(title: &str) -> Task {
        Task { title: title.to_string(), done: false }
    }
}

// A sealed interface of objects and data classes: an enum.
#[derive(Clone, PartialEq, Debug)]
pub enum Filter {
    All,
    Open,
    Search(String),
}

// An extension function: a trait of yours, implemented for the type.
pub trait Visible {
    fn visible(&self, filter: &Filter) -> Vec<Task>;
}

impl Visible for [Task] {
    fn visible(&self, filter: &Filter) -> Vec<Task> {
        match filter {
            Filter::All => self.to_vec(),
            Filter::Open => self.iter().filter(|t| !t.done).cloned().collect(),
            Filter::Search(text) => {
                self.iter().filter(|t| t.title.to_lowercase().contains(&text.to_lowercase())).cloned().collect()
            }
        }
    }
}

#[kompozable]
pub fn TaskList(tasks: Vec<Task>, filter: Filter) {
    let shown = tasks.visible(&filter);
    Column(
        content = {
            Text(format!("{} of {}", shown.len(), tasks.len()));
            for task in &shown {
                Text(if task.done { format!("✓ {}", task.title) } else { task.title.clone() });
            }
        },
    );
}
```

## KompozR's names: packages and annotations

The Kotlin syntax uses KompozR's own names, not Compose's.

- **Packages.** Each crate is one package under `dev.kompozr`: the crate's name without `kompoz-`, with `-` becoming `.`. Every public name of a crate is in its package, whatever Rust module it is in.

  | Crate | Package | Example |
  | --- | --- | --- |
  | kompoz-runtime | `dev.kompozr.runtime` | `import dev.kompozr.runtime.remember` |
  | kompoz-graphics | `dev.kompozr.graphics` | `import dev.kompozr.graphics.Color`, `….dp` |
  | kompoz-text | `dev.kompozr.text` | `import dev.kompozr.text.TextStyle` |
  | kompoz-ui | `dev.kompozr.ui` | `import dev.kompozr.ui.Modifier` |
  | kompoz-foundation | `dev.kompozr.foundation` | `import dev.kompozr.foundation.*` |
  | kompoz-animation | `dev.kompozr.animation` | `import dev.kompozr.animation.AnimatedVisibility` |
  | kompoz-material3 | `dev.kompozr.material3` | `import dev.kompozr.material3.Text` |
  | kompoz-material3-adaptive | `dev.kompozr.material3.adaptive` | `import dev.kompozr.material3.adaptive.*` |
  | kompoz-material-icons-core | `dev.kompozr.material.icons.core` | `import dev.kompozr.material.icons.core.Icons` |
  | kompoz-coroutines | `dev.kompozr.coroutines` | `import dev.kompozr.coroutines.LaunchedEffect` |
  | kompoz-lifecycle, kompoz-navigation, kompoz-navigation3, kompoz-resources, … | `dev.kompozr.lifecycle`, `dev.kompozr.navigation`, … | |
  | kompoz-webview, kompoz-filekit, kompoz-richtext, kompoz-markdown, … | `dev.kompozr.webview`, `dev.kompozr.filekit`, … | |
  | kompoz-media-player, kompoz-media-engine | `dev.kompozr.media.player`, `dev.kompozr.media.engine` | `import dev.kompozr.media.player.VideoPlayerSurface` |
  | kompoz-media-session, kompoz-media-control, kompoz-audio-player | `dev.kompozr.media.session`, `dev.kompozr.media.control`, `dev.kompozr.audio.player` | `import dev.kompozr.media.session.MediaSessionEffect` |
  | kompoz-media-hls, kompoz-media-dash, kompoz-media-smoothstreaming | `dev.kompozr.media.hls`, `dev.kompozr.media.dash`, `dev.kompozr.media.smoothstreaming` | `import dev.kompozr.media.hls.HlsFormat` |
  | kompoz-open-with, kompoz-trash, kompoz-storage-volumes, kompoz-archive, … | `dev.kompozr.open.with`, `dev.kompozr.trash`, `dev.kompozr.storage.volumes`, `dev.kompozr.archive`, … | `import dev.kompozr.archive.*` |
  | kompoz-vico | `dev.kompozr.vico` | `import dev.kompozr.vico.CartesianChartHost` |
  | kompoz-test | `dev.kompozr.test` | `import dev.kompozr.test.createKompozRule` |

  **Moving from `plyg.kompozr`.** Until 0.4.0 the packages were under `plyg.kompozr` (`import plyg.kompozr.material3.Text`); they are under `dev.kompozr` now, by the same rule, as KompozR's Android classes have been since 0.4.0. Replace `plyg.kompozr` with `dev.kompozr` in your imports: `plyg.kompozr.material3.Text` → `dev.kompozr.material3.Text`, `plyg.kompozr.media.player.*` → `dev.kompozr.media.player.*`. An old import still translates, with one warning on its line: "`plyg.kompozr.material3` is now `dev.kompozr.material3` (`plyg.kompozr` imports are deprecated and removed in a later release): use `import dev.kompozr.material3.Text`". kompoz-lsp's quick fix rewrites it (its fix for the whole file, or `source.fixAll` on save, rewrites them all). A later release removes the `plyg.kompozr` imports: they are errors then.

  A wildcard imports a whole package (`import dev.kompozr.material3.*`). Kotlin's own packages stay as they are: `kotlin.*`, `kotlinx.*` (`import kotlinx.coroutines.launch`), and the JVM's and Android's classes KompozR provides (`java.util.Locale`, `android.os.Build`); so do your own packages.

  A name two packages have is the one the prelude means unless the file imports the other: `RepeatMode` is the animations' (`RepeatMode.Reverse`), and `import dev.kompozr.media.engine.RepeatMode` makes it the video player's in that file, as Kotlin's explicit import wins. Without the import, a member only the other has still finds it (`playerState.repeatMode = RepeatMode.ALL`).

  A wildcard says which as well where nothing else does: `MediaInfo` alone is an error (the media engine and the UI both have one, outside the prelude), and `import dev.kompozr.media.engine.*` makes it the media engine's. It doesn't override the prelude's choice (`import dev.kompozr.coil.*` leaves `Image` foundation's): a KompozR package is one per crate, with many more names than one of Compose's. An import by name comes before a wildcard, as in Kotlin.

  A file's imports are its own, as in Kotlin. Where several `kompoz_file!`s share one Rust module, each file's import says what the name means in that file only, and any number of them may import the same names (two Ktor files of one module both with `import io.ktor.http.*`): the generated Rust writes an imported type by its path (`::kompoz::http::ContentType`), with no `use` the module's other files would see or define again. One file still calls another's declarations of the module, as before.

  **Ktor's own imports.** kompoz-http is Ktor's client, and Kotlin code imports it as Ktor's: `import io.ktor.client.*`, `io.ktor.client.request.*`, `io.ktor.client.statement.*`, `io.ktor.client.plugins.*`, `io.ktor.http.*`, `io.ktor.serialization.kotlinx.json.*`, `io.ktor.utils.io.*` (the packages under `io.ktor.client`, `io.ktor.http`, `io.ktor.websocket`, `io.ktor.sse`, `io.ktor.serialization`, `io.ktor.utils.io` and `io.ktor.util`) are accepted as written, wildcards or names, as `kotlinx.serialization`'s are kompoz-json's. Where another library has a name of kompoz-http's too, such an import makes it kompoz-http's: `HttpResponse` (the media engine has its own) with `import io.ktor.client.statement.*` or `import io.ktor.client.statement.HttpResponse`, `Cookie` and `ContentType` (the prelude's are compose-webview-multiplatform's cookie and the UI's autofill type) with `import io.ktor.http.*`. Any of Ktor's packages means every name of kompoz-http, whichever of them Ktor has it in. The import says what a value's members are too: a `Cookie`'s `name` and `value` (`cookies.map { it.name }`) are kompoz-http's fields, not the web view's cookie's. A public field is written where it is the field of the object a block is lent, as Ktor's properties are set: `install(HttpRequestRetry) { maxRetries = 3 }`, `client.get(url) { method = HttpMethod.Put; url.encodedPath = "/a" }`, `defaultRequest { url { host = "example.com" } }`. The blocks have Ktor's receivers: a WebSocket's and an SSE stream's session (`webSocket(url) { send(Frame.Text("hi")); for (frame in incoming) { if (frame is Frame.Text) … } }`), `refreshTokens { }`'s `RefreshTokensParams` (`oldTokens`); `sendWithoutRequest { request -> … }` takes its request.

  **A name by its module.** A name can also be imported by the Rust module its crate defines it in, under the package, as its Rust path is: `import dev.kompozr.ui.platform.ClipboardManager` is `kompoz_ui::platform::ClipboardManager`, as Compose's is `androidx.compose.ui.platform.ClipboardManager`. This holds for every type the prelude doesn't bring into scope (`ClipboardManager`, `FocusManager`, `FocusDirection`, …; Kotlin code names them bare as well, and the generated Rust writes their paths in every place a type is written) and for the free functions and values (`import dev.kompozr.ui.platform.LocalClipboardManager`; those the prelude doesn't bring into scope, window's `Dialog` and `Popup`, …, are called by their names alone too, the generated Rust writing their paths); for a name a private module defines, the module is the public one that makes it public (`import dev.kompozr.ui.window.Dialog`, defined in `window::dialog`); a name the prelude does bring into scope can be imported by its module as well (`import dev.kompozr.ui.focus.FocusRequester`, `import dev.kompozr.ui.input.PointerEventType`); a wildcard of such a module (`import dev.kompozr.ui.platform.*`) too. Where two modules or crates have a type of the same name outside the prelude, the import says which one the file means. A module path that isn't the name's is a compile error naming the right imports: "`ClipboardManager` isn't in `dev.kompozr.ui.focus`: use `import dev.kompozr.ui.platform.ClipboardManager` or `import dev.kompozr.ui.ClipboardManager`".
- **Kompoz, not Compose.** Annotations and API names that say Compose or Composable in Compose say Kompoz and Kompozable here: `@Kompozable`, `@ReadOnlyKompozable`, `@NonRestartableKompozable`, `createKompozRule()`, `KompozTimeoutException`, a navigation graph's `kompozable<Route> { }`; the resources' folder and macro too, `kompozResources/` and `kompoz_resources!()` ([Resources](09-resources.md)).
- **Only these names.** An `androidx.*` import, the import of a library a KompozR crate ports (`org.jetbrains.compose.resources.*`, `io.github.vinceglb.filekit.*`, …), a name imported from the wrong package, or `@Composable` is a compile error that names what to write: "`import androidx.compose.ui.graphics.Color` is Compose's package: use `import dev.kompozr.graphics.Color`", "`@Composable` is Compose's name: use `@Kompozable`". Code pasted from a Compose app becomes KompozR's by following them (kompoz-lsp shows them as you type).
- **A library you haven't added.** The names Kotlin code finds are those of the libraries your crate depends on: each ships its part of the API index (its `kompoz-index/`), and the build reads the parts of the libraries in your dependencies. A name of one of KompozR's libraries you haven't added is a compile error that says what to add, where Rust would only say the name isn't found: "`VideoPlayerSurface` needs the `media` library (feature `media` of `kompoz`)", with the line to enable it, `kompoz = { …, features = ["media"] }`; an import of its package says the same ("`import dev.kompozr.media.player.VideoPlayerSurface`: `dev.kompozr.media.player` needs the `media` library …"). Through the `kompoz` crate, a library behind one of its features is checked when the crate is compiled: with the feature off, the same message is the error. Adding the dependency or the feature is the whole fix; enabling a feature only adds names, it never changes what a name you already use means.
- **Other people's libraries.** A library that isn't KompozR's own has its own Kotlin package, the one it declares in its index fragment (its reverse domain, never `dev.kompozr.*`): once your crate depends on it, its names are imported by that package and checked as KompozR's are.

  ```kotlin
  import com.example.charts.LineChart
  import com.example.charts.axis.AxisStyle
  import com.example.charts.*
  ```

  - A name only that library has needs no import, like KompozR's own.
  - A name KompozR has too stays KompozR's when written alone (`Badge` is Material 3's), and is the library's in a file that imports it (`import com.example.charts.Badge`). Where neither is in KompozR's prelude, the name alone is an error that lists both imports.
  - A library of your workspace that this crate doesn't depend on is named by the error: "`LineChart` needs the `example-charts` library", with the dependency to add.
  - Two libraries of one app that declare the same package are a compile error naming both.

  How a library declares its package: [Libraries on top of KompozR](../../reference/en/libraries.md#the-kotlin-syntax).
- **Deprecations.** A KompozR API marked deprecated (`#[deprecated]` in Rust) warns where your Kotlin uses it, with what to use instead: on your line, in a `kompoz! { }` block and in a `.kr` file alike (rustc shows a `.kr` file's line in the file's copy under the target directory; kompoz-lsp shows it in the file as you type); `@Suppress("DEPRECATION")` on the function keeps it quiet, as in Kotlin. Your own `@Deprecated("Use Greeting", ReplaceWith("Greeting(name)"))` on a function becomes Rust's `#[deprecated(note = "Use Greeting (replace with `Greeting(name)`)")]`, so its uses warn in Kotlin and in Rust alike (its `level` is always a warning: rustc has no deprecation error).
- **No opt-in annotations.** KompozR has no opt-in markers: an API experimental in Compose (`TopAppBar`, `ModalBottomSheet`, the Expressive components, …) is used as any other, with no `@OptIn(ExperimentalMaterial3Api::class)`; its Rust documentation says Compose marks it experimental. Code ported from Compose may keep its opt-ins: an `@OptIn(…)` of any class (Compose's `ExperimentalComposeUiApi` too, as written), `@file:OptIn(…)`, a marker annotating a declaration (`@ExperimentalMaterial3Api`) and a marker's import are accepted and ignored.

Imports are checked, not needed: a name is found whether or not it is imported (the Rust module's `use kompoz::prelude::*;` brings the API in), as Kotlin finds a package's names.

## Limits

- Kotlin's own compiler isn't there: what can't be translated is a compile error saying what isn't supported, at the Kotlin's line, never a silent difference (the few differences on purpose are in the known limits).
- Java's libraries aren't there, except the parts Compose apps use that KompozR provides (`java.time`'s dates, `java.util`'s `Calendar`, `Date`, `TimeZone`, `Locale`, `UUID` and its `ArrayList`, `HashSet`, `LinkedHashSet`, `HashMap` and `LinkedHashMap`, `java.text`'s `SimpleDateFormat` and `DateFormat`, `java.io.File`, `java.lang.System`).
- Identity: a value seen through a variance adapter (`out T`) is a new object to `===`, and so is a collection of narrower elements given as one of wider elements (a `List<Dog>` as a `List<Animal>`: a new list of the same elements); a `MutableList<Dog>` given as a `List<Animal>` is read when it is given. A `StateFlow<Dog>` is a `Flow<Animal>` but not a `StateFlow<Animal>`.
- A top-level `var` (and a top-level `val` that isn't a constant) and an `object`'s properties are each thread's own: code run on another thread (`withContext(Dispatchers.IO)`) sees that thread's, made anew there.
- Exceptions and jumps out of lambdas unwind the stack: an app keeps Rust's default `panic = "unwind"`.
- The [known limits](../../limits.md) list what the translation doesn't do yet.
