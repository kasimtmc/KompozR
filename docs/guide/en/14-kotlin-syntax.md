# 14. The Kotlin syntax

KompozR's Kotlin syntax is Kotlin as Compose apps write it, translated to Rust at compile time by a procedural macro. There is no Kotlin compiler and no JVM: the Kotlin becomes the same Rust you would write by hand, calling the same crates.

## Where it goes

- A `.kt` file, read by `kompoz_file!("src/app.kt")` (path from the crate's folder). The file is plain Kotlin: anything Kotlin allows can be written in it, and errors point at its lines.
- A `kompoz! { … }` block in a Rust source. Rust's lexer reads the block first, so a few things Kotlin allows can't be written in it: backtick names (`` `fun name` ``), the escapes `\$` and `\b` and four-digit `\u` (write `${'$'}`, `\u{8}`, `\u{41}`), raw strings with backslashes. The macro says what to write instead.

The declarations of a crate's `.kt` files and `kompoz!` blocks see each other as a Kotlin package's do, and they see the crate's `pub` Rust items; Rust sees what the Kotlin declares. Here a Rust program has Kotlin in it, and each calls the other:

<!-- example: examples/kotlin_inline.rs -->
```rust
// A Rust program with Kotlin inside it: kompoz! { } translates its Kotlin where it stands, and each side calls the
// other (the Kotlin sees the crate's `pub` Rust items; the Rust sees what the Kotlin declares).

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz! {
    @Composable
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

## What is translated

Composables and everything Compose's API takes (named and default arguments, trailing lambdas, receivers such as `RowScope.() -> Unit`, `Modifier` chains, `by` delegates to state), and Kotlin itself: classes (data, enum, sealed, open, abstract, inner, generic, with declaration-site variance), interfaces, objects and companions, extension functions and properties, operators, overloads, `when`, `try`/`catch`/`finally` and `throw`, `return@label` out of lambdas, `suspend` functions and coroutines, `Flow`, scope functions, the standard library's collections and strings, `kotlin.time.Duration`, `@Preview`.

This is how the parts of a Kotlin program map to Rust:

| Kotlin | Rust |
| --- | --- |
| `@Composable fun Name()` | `#[kompozable] fn Name()` |
| `var x by remember { mutableStateOf(0) }` | `let x = remember(\|\| mutable_state_of(0));` and `x.get()`, `x.set(…)` |
| `fun f(a: Int = 1)`, `f(a = 2)` | a `#[default(1)]` parameter, `f(a = 2)` in a `#[kompozable]` body |
| `Modifier.fillMaxSize()`, `16.dp` | `Modifier.fill_max_size()`, `16.dp()` |
| a lambda `{ … }` | a closure that copies what it uses (part 2) |
| `data class` | a struct with `Clone`, `PartialEq`, `Debug`, `copy` |
| `sealed interface` with objects and data classes | a trait and a struct per case (or, by hand, an enum) |
| `fun List<T>.f()` (extension) | a trait implemented for the type |
| `class VM : ViewModel()` | a struct implementing `ViewModel` |
| `suspend fun`, `launch { }` | `async fn`, `scope.launch(async { … })` |
| `throw`, `try`/`catch` | an unwinding panic caught where `catch` is (keep `panic = "unwind"`) |

The same small program in both, with a data class, a sealed interface and an extension function:

<!-- example: kt/kotlin_syntax/tasks.kt -->
```kotlin
package guide.kotlin

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*

data class Task(val title: String, val done: Boolean = false)

sealed interface Filter {
    object All : Filter
    object Pending : Filter
    data class Search(val text: String) : Filter
}

fun List<Task>.visible(filter: Filter): List<Task> = when (filter) {
    Filter.All -> this
    Filter.Pending -> this.filter { !it.done }
    is Filter.Search -> this.filter { it.title.contains(filter.text, ignoreCase = true) }
}

@Composable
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
    Pending,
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
            Filter::Pending => self.iter().filter(|t| !t.done).cloned().collect(),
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
        content = || {
            Text(format!("{} of {}", shown.len(), tasks.len()));
            for task in &shown {
                Text(if task.done { format!("✓ {}", task.title) } else { task.title.clone() });
            }
        },
    );
}
```

## Limits

- Kotlin's own compiler isn't there: what can't be translated is a compile error saying what isn't supported, at the Kotlin's line, never a silent difference.
- Java's libraries aren't there, except the parts Compose apps use that KompozR provides (`java.time`'s dates, `java.util`'s `Calendar`, `Locale`, `UUID`).
- Identity: a value seen through a variance adapter (`out T`) is a new object to `===`.
- Exceptions and jumps out of lambdas unwind the stack: an app keeps Rust's default `panic = "unwind"`.
- The [known limits](../../limits.md) list what the translation doesn't do yet.
