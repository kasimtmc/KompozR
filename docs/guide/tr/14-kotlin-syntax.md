# 14. Kotlin yazımı

KompozR'ın Kotlin yazımı, Compose uygulamalarının yazdığı Kotlin'dir; bir yordamsal makro onu derleme sırasında Rust'a çevirir. Ne Kotlin derleyicisi ne JVM vardır: Kotlin, elle yazacağınız Rust'ın aynısı olur ve aynı paketleri çağırır.

## Nereye yazılır

- `kompoz_file!("src/app.kt")` ile okunan bir `.kt` dosyasına (yol paketin klasöründen). Dosya düz Kotlin'dir: Kotlin'in izin verdiği her şey yazılabilir, hatalar dosyanın satırlarını gösterir.
- Bir Rust kaynağındaki `kompoz! { … }` bloğuna. Bloğu önce Rust'ın sözcük çözümleyicisi okur; bu yüzden Kotlin'in izin verdiği birkaç şey yazılamaz: ters tırnaklı adlar (`` `fun name` ``), `\$` ve `\b` kaçışları, dört haneli `\u` (yerine `${'$'}`, `\u{8}`, `\u{41}` yazın), ters bölü içeren ham dizgiler. Makro yerine ne yazılacağını söyler.

Bir paketin `.kt` dosyaları ve `kompoz!` blokları birbirlerini bir Kotlin paketinin bildirimleri gibi görür, paketin `pub` Rust öğelerini de görür; Rust da Kotlin'in bildirdiklerini görür. Burada bir Rust programının içinde Kotlin var ve ikisi birbirini çağırıyor:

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

## Neler çevrilir

Oluşturulabilirler ve Compose'un API'sinin aldığı her şey (adlı ve varsayılan bağımsız değişkenler, sondaki lambdalar, `RowScope.() -> Unit` gibi alıcılar, `Modifier` zincirleri, duruma `by` ile devretme) ve Kotlin'in kendisi: sınıflar (data, enum, sealed, open, abstract, inner, soysal, bildirim yerinde değişkenlikle), arayüzler, nesneler ve eşlik eden nesneler, uzantı işlevleri ve özellikleri, işleçler, aşırı yüklemeler, `when`, `try`/`catch`/`finally` ve `throw`, lambdalardan `return@label`, `suspend` işlevler ve eşyordamlar, `Flow`, kapsam işlevleri, standart kitaplığın koleksiyonları ve dizgileri, `kotlin.time.Duration`, `@Preview`.

Bir Kotlin programının parçalarının Rust'taki karşılıkları:

| Kotlin | Rust |
| --- | --- |
| `@Composable fun Name()` | `#[kompozable] fn Name()` |
| `var x by remember { mutableStateOf(0) }` | `let x = remember(\|\| mutable_state_of(0));` ile `x.get()`, `x.set(…)` |
| `fun f(a: Int = 1)`, `f(a = 2)` | `#[default(1)]` parametre, `#[kompozable]` gövdesinde `f(a = 2)` |
| `Modifier.fillMaxSize()`, `16.dp` | `Modifier.fill_max_size()`, `16.dp()` |
| bir lambda `{ … }` | kullandığının kopyasını alan bir kapanış (2. bölüm) |
| `data class` | `Clone`, `PartialEq`, `Debug` ve `copy` ile bir yapı |
| nesneler ve data class'lardan bir `sealed interface` | bir özellik (trait) ve her durum için bir yapı (elle yazarken bir enum) |
| `fun List<T>.f()` (uzantı) | tür için uygulanmış bir özellik (trait) |
| `class VM : ViewModel()` | `ViewModel`'i uygulayan bir yapı |
| `suspend fun`, `launch { }` | `async fn`, `scope.launch(async { … })` |
| `throw`, `try`/`catch` | `catch`'in olduğu yerde yakalanan, yığını çözen bir panik (`panic = "unwind"` kalmalı) |

Aynı küçük program iki yazımla; bir data class, bir sealed interface ve bir uzantı işleviyle:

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

## Sınırlar

- Kotlin'in kendi derleyicisi yoktur: çevrilemeyen bir şey, Kotlin'in satırında neyin desteklenmediğini söyleyen bir derleme hatasıdır; hiçbir zaman sessiz bir farklılık değildir.
- Java'nın kitaplıkları yoktur; Compose uygulamalarının kullandığı ve KompozR'ın sağladığı parçalar dışında (`java.time`'ın tarihleri, `java.util`'in `Calendar`, `Locale`, `UUID`'si).
- Kimlik: bir değişkenlik bağdaştırıcısından (`out T`) görülen değer, `===` için yeni bir nesnedir.
- İstisnalar ve lambdalardan sıçramalar yığını çözer: bir uygulama Rust'ın varsayılanı olan `panic = "unwind"`'ı korur.
- [Bilinen sınırlar](../../limits.tr.md), çevirinin henüz yapmadıklarını sayar.
