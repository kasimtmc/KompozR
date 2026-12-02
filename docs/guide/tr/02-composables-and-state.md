# 2. Oluşturulabilirler ve durum

Oluşturulabilir (composable) işlev, arayüzü tarif eden bir işlevdir. Okuduğu durum değişince KompozR onu yeniden çalıştırır (*yeniden oluşturur*) ve yalnızca değişen durumu okuyan kapsamlar çalışır: parametreleri öncekilere eşit olan bir oluşturulabilir atlanır.

## Hatırlanan durum

`mutableStateOf` gözlenebilir bir değer yapar; `remember` onu yeniden oluşturmalar boyunca saklar.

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

Rust'ta `mutable_state_of` değere küçük bir tanıtıcı verir: `get()` okur (ve okuyan kapsamı ona abone eder), `set()` yazar.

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

### Rust kapanışları neyi nasıl yakalar

Kotlin'in lambdaları kullandıkları değişkenleri paylaşır. KompozR, bir `#[kompozable]` gövdesinde Rust kapanışlarına aynı davranışı verir: bir oluşturulabilire ya da adlı bağımsız değişkenli bir çağrıya verilen kapanış ve bir `async` bloğu, kullandığı yerel değişkenlerin *kopyasını* alır (durumlar ve `Rc`'ler gösterdikleri şeyi paylaşır, yani kopya aynı durumdur). Yukarıda `count`'un hem `Text` hem düğmenin `on_click`'i tarafından `clone()` yazmadan kullanılabilmesi bundandır. Gövdenin en üstünde açıkça `move` yazılmış bir kapanış, düz Rust'taki gibi taşır.

Bir `#[kompozable]` gövdesinin dışında (düz bir işlevde, bir özelliğin (trait) yönteminde) Rust düz Rust'tır: oluşturulabilir çağıran bir kapanış için `kompozable_lambda!(|| …)`, adlı bağımsız değişkenli çağrılar için `named_args!(…)` ya da her bağımsız değişkeni alan `_with` biçimi kullanılır.

## Durumu yukarı taşımak

Kendi durumunu tutmayan bir oluşturulabilir kolay yeniden kullanılır ve kolay sınanır: bir değeri gösterir ve değişmesini istediğinde haber verir. Durumu çağıran tutar ve paylaşabilir. `rememberSaveable` değeri uygulama yeniden başladığında da korur (Android onu arka planda kapattıktan sonra, sıcak yeniden başlatmada, `KOMPOZ_STATE_FILE` ile).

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

Bir Rust oluşturulabilirinin kapanış parametresi `impl Fn(…) + 'static`'tir; makro onu kopyalanabilir yapar, böylece birden çok çocuğa verilebilir.

## Etkiler ve türetilmiş durum

`LaunchedEffect(key)` oluşturmaya girdiğinde ve anahtarı her değiştiğinde bir eşyordam başlatır, öncekini iptal eder. `derivedStateOf` başka durumlardan bir değer hesaplar ve okuyanlara yalnızca sonuç değişince haber verir. `delay` kare saatinde bekler; bu yüzden bir sınama saati ileri alabilir (12. bölüm).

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

Compose'un çalışma zamanının geri kalanı da Compose'daki adlarıyla vardır: `DisposableEffect`, `SideEffect`, `rememberCoroutineScope`, `produceState`, `snapshotFlow`, `rememberUpdatedState`, `CompositionLocal`'lar, `mutableStateListOf` ve `mutableStateMapOf`, `key`, `movableContentOf`. Eşyordamlar Rust'ın `async`'idir: `Flow`, `StateFlow`, `SharedFlow`, `Channel`, `Job`, `withTimeout`, `collectAsState`.
