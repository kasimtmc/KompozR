# 2. Composables and state

A composable is a function that describes UI. When state it reads changes, KompozR runs it again (it *recomposes*), and only the scopes that read the changed state run: a composable whose parameters are equal to last time's is skipped.

## Remembered state

`mutableStateOf` makes an observable value; `remember` keeps it across recompositions.

<!-- example: kr/state/counter.kr -->
```kotlin
package guide.state

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

@Kompozable
fun Counter() {
    // Remembered across recompositions; reading it in Text subscribes this scope to it.
    var count by remember { mutableStateOf(0) }
    Row {
        Text("Count: $count")
        Button(onClick = { count++ }) { Text("Add") }
    }
}
```

In Rust, `let mut count = remember(mutable_state_of(0))` declares a *state variable*, Kotlin's `var count by remember { mutableStateOf(0) }`: reading `count` reads the state (and subscribes the scope reading it), `count = v` and `count += 1` write it. The braces and the assignment are lambdas, as in Kotlin (below).

<!-- example: rs/state/counter.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Counter() {
    // A state variable, remembered across recompositions: reading it (in `Text`) subscribes this scope to it.
    let mut count = remember(mutable_state_of(0));
    Row(content = {
        Text(format!("Count: {count}"));
        Button(on_click = count += 1, content = { Text("Add") });
    });
}
```

### Lambdas without `||`, and state variables

In a `#[kompozable]` body, a parameter that takes a lambda (a closure, `impl Fn…`, or a future) is given it in Kotlin's forms, and the macro writes the closure:

| Written | Is |
| --- | --- |
| `content = { Text("a") }` | braces: the lambda's body (`move \|\| { Text("a") }`) |
| `on_click = count += 1`, `on_click = open = false` | an assignment: the body |
| `on_value_change = { name = it }` | `it`: the lambda's one parameter (`move \|it\| …`) |
| `remember(mutable_state_of(0))`, `derived_state_of(seconds / 60)` | a function's calculation (`FnOnce() -> T`): the expression is the body, as `remember { … }` is |
| `LaunchedEffect(key, { … })`, `scope.launch({ … })` | where a future goes, braces are an `async` block |
| `on_click = handler`, `on_click = \|\| …`, `async { … }` | a name, a closure, an `async` block: given as written |
| `on_click = make_handler()` | a call is its value, as in Kotlin; a call of `()` given by name is an error saying to write braces, `on_click = { vm.save() }` |

The last positional argument of a composable's call, when it is a lambda or closure, goes to the parameter Kotlin's trailing lambda goes to: the last parameter when that takes a function (`AppTheme({ … })`), else the last one that takes a closure as written (`DropdownMenuItem(|| Text("Kopyala"), || copy())`: `on_click`, the parameters after it left to their defaults). A `None` is the parameter's own (`border = None` for an `Option<Option<Dp>>` is the outer `None`, `Some(None)` the inner), a closure given in `Some(Rc::new(…))` is remembered by what it captures as Compose remembers a nullable lambda (the composable taking it is skipped while that stays the same), and the positional arguments of a function or tuple struct that has no builder are taken as its parameters' types, as in a plain call. These lambdas capture as the closures below do: `move`, and copies of what they use. Closures written out (`move || …`, `|v| …`) compile too and mean what they mean in plain Rust; write a closure where a lambda takes several parameters (`|a, b| …`) or where a parameter is better named (`|padding| …`).

A state variable is `let mut` of a remembered state: `mutable_state_of`, `mutable_int_state_of` and the others, `remember_saveable`, `derived_state_of`, `collect_as_state` and the other `…_as_state`, `produce_state`. Then:

- `count` reads it (`count.get()`), in lambdas too and in `format!("{count}")`;
- `count = v` writes it (`count.set(v)`); `count += 1`, `-=` and the others update it, reading it once;
- `let` without `mut` keeps the handle, used through its methods: `count.get()`, `count.set(v)`;
- `state!(count)` is the handle, where the state itself goes (a struct keeping it, a function taking a `MutableState`);
- a binding of the same name hides it, as any binding does;
- what only a handle has (`count.set(…)`, `count.update(…)`) and changes in place (`items.push(…)`, `&mut items`, `point.x = 1`) are errors that say what to write: `items = …`, or `state!(items).update(|v| v.push(x))`.

It is syntax only: the types are the same (an editor's hover on `count` shows the `MutableState`), nothing else changes.

What Rust doesn't allow: `{ v -> … }` (rustc rejects `->` there before the macro sees it: write `|v| …`, or use `it`), and `Row { … }` after a call (Rust reads it as a struct literal: `Row(content = { … })`). The forms are known by the functions' names (KompozR's and your crate's `#[kompozable]` and `#[named]` ones); see the [limits](../../limits.md#rust-syntax).

### How Rust's closures capture

Kotlin's lambdas share the variables they use. In a `#[kompozable]` body, KompozR gives Rust's closures the same behaviour: a lambda in braces, a closure passed to a composable or to a call with named arguments, and an `async` block, take *copies* of the locals they use (states and `Rc`s share what they point to, so the copy is the same state). That is why `count` can be used both by the `Text` and by the button's `on_click` above without `clone()`. A `move` closure written at the top of the body moves as in plain Rust.

Outside a `#[kompozable]` body (a plain function, a trait's method), Rust is plain Rust: use `kompozable_lambda!(|| …)` for a closure that calls composables, and `named_args!(…)` for calls with named arguments, or the `_with` form of a function, which takes every argument.

## State hoisting

A composable that holds no state of its own is easy to reuse and to test: it shows a value and says when it wants it changed. The caller holds the state, and can share it. `rememberSaveable` keeps the value when the app is restarted (after Android ends it in the background, on a hot restart, with `KOMPOZ_STATE_FILE`).

<!-- example: kr/state/hoisting.kr -->
```kotlin
package guide.state

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

// Stateless: shows a value and says when the user wants it changed.
@Kompozable
fun Stepper(value: Int, onValueChange: (Int) -> Unit) {
    Row {
        Button(onClick = { onValueChange(value - 1) }) { Text("-") }
        Text("$value")
        Button(onClick = { onValueChange(value + 1) }) { Text("+") }
    }
}

// The state lives in the caller, which can share it; rememberSaveable keeps it across a restart.
@Kompozable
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
    Row(content = {
        Button(on_click = { on_value_change(value - 1) }, content = { Text("-") });
        Text(format!("{value}"));
        Button(on_click = { on_value_change(value + 1) }, content = { Text("+") });
    });
}

// The state lives in the caller, which can share it; remember_saveable keeps it across a restart.
#[kompozable]
pub fn Order() {
    let mut cups = remember_saveable(mutable_state_of(1));
    Column(
        content = {
            Stepper(value = cups, on_value_change = { cups = it.max(0) });
            Text(if cups == 0 { "No coffee".to_string() } else { format!("{cups} cups") });
        },
    );
}
```

A Rust composable's closure parameter is `impl Fn(…) + 'static`; the macro makes it clonable, so it can go to several children.

## Effects and derived state

`LaunchedEffect(key)` runs a coroutine when it enters the composition and again each time its key changes, cancelling the previous one. `derivedStateOf` computes a value from other states and tells its readers only when the result changes. `delay` suspends on the frame clock, so a test can advance it (part 12).

<!-- example: kr/state/effects.kr -->
```kotlin
package guide.state

import kotlinx.coroutines.delay
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

@Kompozable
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
    let mut running = remember(mutable_state_of(false));
    let mut seconds = remember(mutable_state_of(0));
    // Started when `running` becomes true, cancelled when it changes again or the composable leaves.
    LaunchedEffect(running, {
        while running {
            delay(1000).await;
            seconds += 1;
        }
    });
    // Recomputed only when `seconds` changes, and only tells its readers when the result changes.
    let mut minutes = remember(derived_state_of(seconds / 60));
    Column(
        content = {
            Text(format!("{minutes} min {} s", seconds % 60));
            Button(on_click = { running = !running }, content = { Text(if running { "Stop" } else { "Start" }) });
        },
    );
}
```

The rest of Compose's runtime is there with Compose's names: `DisposableEffect`, `SideEffect`, `rememberCoroutineScope`, `produceState`, `snapshotFlow`, `rememberUpdatedState`, `CompositionLocal`s, `mutableStateListOf` and `mutableStateMapOf`, `key`, `movableContentOf`. Coroutines are Rust's `async`: `Flow`, `StateFlow`, `SharedFlow`, `Channel`, `Job`, `withTimeout`, `collectAsState`.

## Retained values

`retain { … }` keeps a value as `remember` does, and also while the content that called it is away, if the `RetainedValuesStore` it was retained in is retaining then: when the content comes back, it gets the same object back (not saved and restored, as `rememberSaveable` does), so a player, a cache or a connection lives on while its screen is hidden. Where nothing installed a store, the store is the forgetful one and `retain` is a `remember`. `retainManagedRetainedValuesStore()` with `LocalRetainedValuesStoreProvider(store) { … }` keeps what the content retained while it is gone; `retainRetainedValuesStoreRegistry()` keeps a store per key (`registry.LocalRetainedValuesStoreProvider(key) { … }`) for pages or tabs that come and go. Navigation 3's entries get a store each from `rememberRetainedValuesStoreNavEntryDecorator()` in `NavDisplay`'s `entryDecorators` (part 8). `RetainedEffect(key) { …; onRetire { … } }` runs when its value is retained and cleans up when it is retired, not when its content only leaves for a while. A value implementing `RetainObserver` is told its callbacks (retained, entered, exited, retired, unused) as in Compose; in Rust such a value is retained with `retain_observer` (Kotlin's `retain { … }` of one becomes it), and `retain(keys) { … }` is `retain_keyed`.
