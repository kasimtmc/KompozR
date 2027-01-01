# 2. Oluşturulabilirler ve durum

Oluşturulabilir (composable) işlev, arayüzü tarif eden bir işlevdir. Okuduğu durum değişince KompozR onu yeniden çalıştırır (*yeniden oluşturur*) ve yalnızca değişen durumu okuyan kapsamlar çalışır: parametreleri öncekilere eşit olan bir oluşturulabilir atlanır.

## Hatırlanan durum

`mutableStateOf` gözlenebilir bir değer yapar; `remember` onu yeniden oluşturmalar boyunca saklar.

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

Rust'ta `let mut count = remember(mutable_state_of(0))` bir *durum değişkeni* tanımlar, Kotlin'in `var count by remember { mutableStateOf(0) }` yazımı gibi: `count`'u okumak durumu okur (ve okuyan kapsamı ona abone eder), `count = v` ve `count += 1` onu yazar. Süslü ayraçlar ve atama, Kotlin'deki gibi birer lambdadır (aşağıda).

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

### `||` yazmadan lambdalar ve durum değişkenleri

Bir `#[kompozable]` gövdesinde lambda alan bir parametreye (bir kapanış, `impl Fn…`, ya da bir gelecek değer) lambda Kotlin'in biçimleriyle verilir; kapanışı makro yazar:

| Yazılan | Anlamı |
| --- | --- |
| `content = { Text("a") }` | süslü ayraçlar: lambdanın gövdesi (`move \|\| { Text("a") }`) |
| `on_click = count += 1`, `on_click = open = false` | bir atama: gövde |
| `on_value_change = { name = it }` | `it`: lambdanın tek parametresi (`move \|it\| …`) |
| `remember(mutable_state_of(0))`, `derived_state_of(seconds / 60)` | bir işlevin hesabı (`FnOnce() -> T`): ifadenin kendisi gövdedir, `remember { … }` gibi |
| `LaunchedEffect(key, { … })`, `scope.launch({ … })` | gelecek değer beklenen yerde süslü ayraçlar bir `async` bloğudur |
| `on_click = handler`, `on_click = \|\| …`, `async { … }` | bir ad, bir kapanış, bir `async` bloğu: yazıldığı gibi verilir |
| `on_click = make_handler()` | bir çağrı, Kotlin'deki gibi, değeridir; adıyla verilen ve `()` döndüren bir çağrı, süslü ayraç yazmayı söyleyen bir hatadır: `on_click = { vm.save() }` |

Bir oluşturulabilir çağrısının sıradaki son bağımsız değişkeni bir lambda ya da kapanış olduğunda, Kotlin'in sondaki lambdasının gittiği parametreye gider: işlev alıyorsa son parametreye (`AppTheme({ … })`), değilse yazıldığı hâliyle kapanış alan son parametreye (`DropdownMenuItem(|| Text("Kopyala"), || copy())`: `on_click`, ondan sonrakiler varsayılanlarında kalır). Bir `None` parametrenin kendisinindir (`Option<Option<Dp>>` için `border = None` dıştaki `None`'dır, `Some(None)` içteki), `Some(Rc::new(…))` içinde verilen bir kapanış, Compose'un boş olabilen bir lambdayı hatırladığı gibi yakaladıklarıyla hatırlanır (onu alan oluşturulabilir işlev bunlar aynı kaldıkça atlanır) ve kurucusu olmayan bir işlevin ya da demet yapının sıradaki bağımsız değişkenleri, düz bir çağrıdaki gibi parametrelerinin türleriyle alınır. Bu lambdalar aşağıdaki kapanışlar gibi yakalar: `move` ile ve kullandıklarının kopyalarıyla. Açıkça yazılan kapanışlar (`move || …`, `|v| …`) de derlenir ve düz Rust'taki anlamlarını taşır; birden çok parametre alan bir lambda için (`|a, b| …`) ya da parametrenin adı daha açık olduğunda (`|padding| …`) kapanış yazın.

Durum değişkeni, hatırlanan bir durumun `let mut` ile bağlanmasıdır: `mutable_state_of`, `mutable_int_state_of` ve benzerleri, `remember_saveable`, `derived_state_of`, `collect_as_state` ve öteki `…_as_state` işlevleri, `produce_state`. Bundan sonra:

- `count` onu okur (`count.get()`), lambdaların içinde ve `format!("{count}")` içinde de;
- `count = v` onu yazar (`count.set(v)`); `count += 1`, `-=` ve benzerleri onu bir kez okuyarak günceller;
- `mut` olmadan `let` tanıtıcıyı tutar, tanıtıcı kendi yöntemleriyle kullanılır: `count.get()`, `count.set(v)`;
- `state!(count)` tanıtıcının kendisidir; durumun kendisinin gittiği yerde kullanılır (onu tutan bir yapı, `MutableState` alan bir işlev);
- aynı adlı bir bağlama, her bağlama gibi, onu gizler;
- yalnızca tanıtıcıda olanlar (`count.set(…)`, `count.update(…)`) ve yerinde değiştirmeler (`items.push(…)`, `&mut items`, `point.x = 1`) ne yazılacağını söyleyen hatalardır: `items = …`, ya da `state!(items).update(|v| v.push(x))`.

Bu yalnızca bir yazım kolaylığıdır: türler aynıdır (bir düzenleyicide `count`'un üzerine gelince `MutableState` görünür), başka hiçbir şey değişmez.

Rust'ın izin vermedikleri: `{ v -> … }` (rustc oradaki `->`'yu makro görmeden reddeder: `|v| …` yazın ya da `it` kullanın) ve bir çağrının ardından `Row { … }` (Rust onu bir yapı değişmezi olarak okur: `Row(content = { … })`). Biçimler işlevlerin adlarından tanınır (KompozR'ınkiler ve paketinizin `#[kompozable]` ve `#[named]` işlevleri); bkz. [sınırlar](../../limits.tr.md#rust-yazımı).

### Rust kapanışları neyi nasıl yakalar

Kotlin'in lambdaları kullandıkları değişkenleri paylaşır. KompozR, bir `#[kompozable]` gövdesinde Rust kapanışlarına aynı davranışı verir: süslü ayraçlı bir lambda, bir oluşturulabilire ya da adlı bağımsız değişkenli bir çağrıya verilen kapanış ve bir `async` bloğu, kullandığı yerel değişkenlerin *kopyasını* alır (durumlar ve `Rc`'ler gösterdikleri şeyi paylaşır, yani kopya aynı durumdur). Yukarıda `count`'un hem `Text` hem düğmenin `on_click`'i tarafından `clone()` yazmadan kullanılabilmesi bundandır. Gövdenin en üstünde açıkça `move` yazılmış bir kapanış, düz Rust'taki gibi taşır.

Bir `#[kompozable]` gövdesinin dışında (düz bir işlevde, bir özelliğin (trait) yönteminde) Rust düz Rust'tır: oluşturulabilir çağıran bir kapanış için `kompozable_lambda!(|| …)`, adlı bağımsız değişkenli çağrılar için `named_args!(…)` ya da her bağımsız değişkeni alan `_with` biçimi kullanılır.

## Durumu yukarı taşımak

Kendi durumunu tutmayan bir oluşturulabilir kolay yeniden kullanılır ve kolay sınanır: bir değeri gösterir ve değişmesini istediğinde haber verir. Durumu çağıran tutar ve paylaşabilir. `rememberSaveable` değeri uygulama yeniden başladığında da korur (Android onu arka planda kapattıktan sonra, sıcak yeniden başlatmada, `KOMPOZ_STATE_FILE` ile).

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

Bir Rust oluşturulabilirinin kapanış parametresi `impl Fn(…) + 'static`'tir; makro onu kopyalanabilir yapar, böylece birden çok çocuğa verilebilir.

## Etkiler ve türetilmiş durum

`LaunchedEffect(key)` oluşturmaya girdiğinde ve anahtarı her değiştiğinde bir eşyordam başlatır, öncekini iptal eder. `derivedStateOf` başka durumlardan bir değer hesaplar ve okuyanlara yalnızca sonuç değişince haber verir. `delay` kare saatinde bekler; bu yüzden bir sınama saati ileri alabilir (12. bölüm).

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

Compose'un çalışma zamanının geri kalanı da Compose'daki adlarıyla vardır: `DisposableEffect`, `SideEffect`, `rememberCoroutineScope`, `produceState`, `snapshotFlow`, `rememberUpdatedState`, `CompositionLocal`'lar, `mutableStateListOf` ve `mutableStateMapOf`, `key`, `movableContentOf`. Eşyordamlar Rust'ın `async`'idir: `Flow`, `StateFlow`, `SharedFlow`, `Channel`, `Job`, `withTimeout`, `collectAsState`.

## Saklanan değerler

`retain { … }` bir değeri `remember` gibi tutar; onu çağıran içerik bir süre yokken de, saklandığı `RetainedValuesStore` o sırada saklıyorsa tutar: içerik geri geldiğinde aynı nesneyi geri alır (`rememberSaveable`'daki gibi kaydedilip geri yüklenmez); böylece bir oynatıcı, bir önbellek ya da bir bağlantı, ekranı gizliyken yaşamaya devam eder. Hiçbir depo kurulmamışsa depo unutkan depodur ve `retain` bir `remember`'dır. `retainManagedRetainedValuesStore()`, `LocalRetainedValuesStoreProvider(store) { … }` ile birlikte, içeriğin sakladıklarını içerik yokken tutar; `retainRetainedValuesStoreRegistry()` gelip giden sayfalar ya da sekmeler için anahtar başına bir depo tutar (`registry.LocalRetainedValuesStoreProvider(key) { … }`). Navigation 3'ün girdileri, `NavDisplay`'in `entryDecorators`'ındaki `rememberRetainedValuesStoreNavEntryDecorator()` ile birer depo alır (8. bölüm). `RetainedEffect(key) { …; onRetire { … } }` değeri saklandığında çalışır ve değer emekliye ayrıldığında temizler; içeriği yalnızca bir süreliğine ayrıldığında değil. `RetainObserver` uygulayan bir değere geri çağrıları (saklandı, girdi, çıktı, emekliye ayrıldı, kullanılmadı) Compose'daki gibi bildirilir; Rust'ta böyle bir değer `retain_observer` ile saklanır (Kotlin'in onun için yazılmış `retain { … }`'i ona dönüşür), `retain(keys) { … }` ise `retain_keyed`'dir.
