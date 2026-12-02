# 2. Composables and state

A composable is a function that describes UI. When state it reads changes, KompozR runs it again (it *recomposes*), and only the scopes that read the changed state run: a composable whose parameters are equal to last time's is skipped.

## Remembered state

`mutableStateOf` makes an observable value; `remember` keeps it across recompositions.

<!-- example: kt/state/counter.kt -->
```kotlin
package guide.state

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*

@Composable
fun Counter() {
    // Remembered across recompositions; reading it in Text subscribes this scope to it.
    var count by remember { mutableStateOf(0) }
    Row {
        Text("Count: $count")
        Button(onClick = { count++ }) { Text("Add") }
    }
}
```

In Rust, `mutable_state_of` gives a small handle to the value: `get()` reads it (and subscribes the scope reading it), `set()` writes it.

<!-- example: rs/state/counter.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Counter() {
    // A small handle to the state, remembered across recompositions; `get` subscribes this scope to it.
    let count = remember(|| mutable_state_of(0));
    Row(content = move || {
        Text(format!("Count: {}", count.get()));
        Button(on_click = move || count.set(count.get() + 1), content = || Text("Add"));
    });
}
```

### How Rust's closures capture

Kotlin's lambdas share the variables they use. In a `#[kompozable]` body, KompozR gives Rust's closures the same behaviour: a closure passed to a composable or to a call with named arguments, and an `async` block, take *copies* of the locals they use (states and `Rc`s share what they point to, so the copy is the same state). That is why `count` can be used both by the `Text` and by the button's `on_click` above without `clone()`. A `move` closure written at the top of the body moves as in plain Rust.

Outside a `#[kompozable]` body (a plain function, a trait's method), Rust is plain Rust: use `kompozable_lambda!(|| …)` for a closure that calls composables, and `named_args!(…)` for calls with named arguments, or the `_with` form of a function, which takes every argument.

## State hoisting

A composable that holds no state of its own is easy to reuse and to test: it shows a value and says when it wants it changed. The caller holds the state, and can share it. `rememberSaveable` keeps the value when the app is restarted (after Android ends it in the background, on a hot restart, with `KOMPOZ_STATE_FILE`).

<!-- example: kt/state/hoisting.kt -->
```kotlin
package guide.state

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable

// Stateless: shows a value and says when the user wants it changed.
@Composable
fun Stepper(value: Int, onValueChange: (Int) -> Unit) {
    Row {
        Button(onClick = { onValueChange(value - 1) }) { Text("-") }
        Text("$value")
        Button(onClick = { onValueChange(value + 1) }) { Text("+") }
    }
}

// The state lives in the caller, which can share it; rememberSaveable keeps it across a restart.
@Composable
fun Order() {
    var cups by rememberSaveable { mutableStateOf(1) }
    Column {
        Stepper(value = cups, onValueChange = { cups = it.coerceAtLeast(0) })
        Text(if (cups == 0) "No coffee" else "$cups cups")
    }
}
```

<!-- example: rs/state/hoisting.rs -->
```rust
use kompoz::prelude::*;

// Stateless: shows a value and says when the user wants it changed.
#[kompozable]
pub fn Stepper(value: i32, on_value_change: impl Fn(i32) + Clone + 'static) {
    Row(content = move || {
        let change = on_value_change.clone();
        Button(on_click = move || change(value - 1), content = || Text("-"));
        Text(format!("{value}"));
        let change = on_value_change.clone();
        Button(on_click = move || change(value + 1), content = || Text("+"));
    });
}

// The state lives in the caller, which can share it; remember_saveable keeps it across a restart.
#[kompozable]
pub fn Order() {
    let cups = remember_saveable(|| mutable_state_of(1));
    Column(
        content = move || {
            Stepper(value = cups.get(), on_value_change = move |v: i32| cups.set(v.max(0)));
            Text(if cups.get() == 0 { "No coffee".to_string() } else { format!("{} cups", cups.get()) });
        },
    );
}
```

A Rust composable's closure parameter is `impl Fn(…) + 'static`; the macro makes it clonable, so it can go to several children.

## Effects and derived state

`LaunchedEffect(key)` runs a coroutine when it enters the composition and again each time its key changes, cancelling the previous one. `derivedStateOf` computes a value from other states and tells its readers only when the result changes. `delay` suspends on the frame clock, so a test can advance it (part 12).

<!-- example: kt/state/effects.kt -->
```kotlin
package guide.state

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import kotlinx.coroutines.delay

@Composable
fun Stopwatch() {
    var running by remember { mutableStateOf(false) }
    var seconds by remember { mutableStateOf(0) }
    // Started when `running` becomes true, cancelled when it changes again or the composable leaves.
    LaunchedEffect(running) {
        while (running) {
            delay(1000)
            seconds++
        }
    }
    // Recomputed only when `seconds` changes, and only tells its readers when the result changes.
    val minutes by remember { derivedStateOf { seconds / 60 } }
    Column {
        Text("$minutes min ${seconds % 60} s")
        Button(onClick = { running = !running }) { Text(if (running) "Stop" else "Start") }
    }
}
```

<!-- example: rs/state/effects.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Stopwatch() {
    let running = remember(|| mutable_state_of(false));
    let seconds = remember(|| mutable_state_of(0));
    // Started when `running` becomes true, cancelled when it changes again or the composable leaves.
    LaunchedEffect(running.get(), async {
        while running.get() {
            delay(1000).await;
            seconds.set(seconds.get() + 1);
        }
    });
    // Recomputed only when `seconds` changes, and only tells its readers when the result changes.
    let minutes = remember(|| derived_state_of(move || seconds.get() / 60));
    Column(
        content = move || {
            Text(format!("{} min {} s", minutes.get(), seconds.get() % 60));
            Button(
                on_click = move || running.set(!running.get()),
                content = move || Text(if running.get() { "Stop" } else { "Start" }),
            );
        },
    );
}
```

The rest of Compose's runtime is there with Compose's names: `DisposableEffect`, `SideEffect`, `rememberCoroutineScope`, `produceState`, `snapshotFlow`, `rememberUpdatedState`, `CompositionLocal`s, `mutableStateListOf` and `mutableStateMapOf`, `key`, `movableContentOf`. Coroutines are Rust's `async`: `Flow`, `StateFlow`, `SharedFlow`, `Channel`, `Job`, `withTimeout`, `collectAsState`.
