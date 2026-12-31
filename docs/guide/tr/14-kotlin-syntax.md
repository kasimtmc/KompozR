# 14. Kotlin yazımı

KompozR'ın Kotlin yazımı, Compose uygulamalarının yazdığı Kotlin'dir; bir yordamsal makro onu derleme sırasında Rust'a çevirir. Ne Kotlin derleyicisi ne JVM vardır: Kotlin, elle yazacağınız Rust'ın aynısı olur ve aynı paketleri çağırır.

## Nereye yazılır

- `kompoz_file!("src/app.kr")` ile okunan bir `.kr` dosyasına (yol paketin klasöründen). Dosya düz Kotlin'dir: Kotlin'in izin verdiği her şey yazılabilir, çevirinin hataları dosyanın satırlarını söyler (`dosya:satır:sütun`). Rust'ın kendi derleyicisinin, dosyanın dönüştüğü Rust'taki hataları (bir tür uyuşmazlığı) da Kotlin satırını ve sütununu gösterir: rustc onları `kompoz_file!`'ın hedef klasöründe tuttuğu kopyada gösterir (`target/debug/kompoz-kr/<paket>/src/app.kr`: aynı metin, aynı satır ve sütunlarda; her derlemede yeniden yazılır, bu yüzden kopyayı değil dosyanın kendisini düzeltin); kompoz-lsp onları yazarken dosyanın kendisinde gösterir.
  KompozR'ın Kotlin dosyaları `.kt` değil `.kr` uzantılıdır (KompozR'ın ilk ve son harfleri): `.kt` dosyası JVM Kotlin'inindir, örneğin bir Android uygulamasının kotlinc'nin derlediği kendi Kotlin'i; düzenleyiciler ve araçlar ikisini birbirinden ayırır. `kompoz_file!` bir `.kt` dosyasını okumaz, adını değiştirmenizi söyler (`` `src/app.kt`: KompozR's Kotlin files are `.kr` now: rename it to `src/app.kr` ``).
- Bir Rust kaynağındaki `kompoz! { … }` bloğuna. Bloğu önce Rust'ın sözcük çözümleyicisi okur; bu yüzden Kotlin'in izin verdiği birkaç şey yazılamaz: ters tırnaklı adlar (`` `fun name` ``), `\$` ve `\b` kaçışları, dört haneli `\u` (yerine `${'$'}`, `\u{8}`, `\u{41}` yazın), ters bölü içeren ham dizgiler, tırnaktan hemen önce gelen bir ad (`else"y"`). Makro yerine ne yazılacağını söyler.

Bir paketin `.kr` dosyaları ve `kompoz!` blokları birbirlerini bir Kotlin paketinin bildirimleri gibi görür, paketin `pub` Rust öğelerini de görür; Rust da Kotlin'in bildirdiklerini görür. Burada bir Rust programının içinde Kotlin var ve ikisi birbirini çağırıyor:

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

Kotlin bir Rust fonksiyonunu parametrelerinin camelCase adlarıyla çağırır. Belge yorumundaki bir `Kotlin:` satırı, fonksiyonu Kotlin'in bildirdiği gibi yazarak daha fazlasını söyler: başka adlar, Kotlin varsayılanları (bir Rust `#[default]`'u bunlardan önce gelir) ve Rust'ın bir `Vec<T>` ya da `&[T]` olarak aldığı bir `vararg` parametresi. Kotlin ona istediği sayıda değer, yayılmış bir dizi (`*words`, aktarılan bir Kotlin `vararg`'ı) ya da adıyla bir dizi verir; `vararg args: Any?` bir `Vec<Option<Rc<dyn KtObject>>>` alır, her değer Kotlin'in nesnesi yapılır (`null` bir `None`):

```rust
/// Kotlin: `joinWith(separator: String = "-", vararg parts: String): String`
pub fn join_with(sep: &str, words: Vec<String>) -> String {
    words.join(sep)
}
```

`joinWith(", ", "a", "b")`, `joinWith()`, `joinWith(parts = arrayOf("p", "q"))` ve bir Kotlin fonksiyonunda (`fun f(vararg words: String)`) `joinWith("/", "start", *words)` hepsi onu çağırır.

Rust'ın dilim aldığı yere (`&[String]`) verilen bir Kotlin `List`'i, öğeleridir; değişebilir bir listenin ya da bir fonksiyonun `List` parametresinin öğeleri o anki halleriyle verilir. Rust'ın herhangi bir yinelenebilir olarak aldığı bir `vararg` (`FileKitType.File(vararg extensions: String)` gibi, `S: Into<String>` ile `impl IntoIterator<Item = S>`) listeyi olduğu gibi alır (`FileKitType.File(listOf("png"))`); hiçbir şey verilmezse öğelerinin dönüştüğü türden boş bir listedir.

Paketin `KotlinProperties` türeten ve bütün alanları görünür olan bir `pub` yapısı, orada bir Kotlin `data class`'ıdır. `DeviceSettings(clipboard = true, batteryAlerts = false)` onu alanlarını adlarıyla (ya da sırasıyla) vererek kurar; verilmeyen alanlar yapının `Default`'undan gelir (türetilmiş olsun, paketin herhangi bir yerinde elle yazılmış olsun); `Default`'u yoksa hata eksik alanları sayar. `saved.copy(clipboard = false)`, o alanları değişmiş bir kopyadır. Alanları özellikleridir; `#[kotlin(set)]` (bir alanda, ya da hepsi için yapının üstünde) onları yazılabilir yapar.

Değerleri, bir `data class`'ınkiler gibi Rust'ın değerleridir: `val changed = saved`, `saved`'in bir kopyasıdır ve `#[kotlin(set)]` bir alanda `changed.clipboard = false` yalnızca o kopyayı değiştirir (çeviri böyle bir `val`'ı `let mut` yapar). Sınıfın paylaşılan bir nesne olduğu Kotlin'de `saved` da değişirdi; `saved`'in tuttuğunu değiştirmek için onu `var` yapıp yeniden atayın (`saved = saved.copy(clipboard = false)`).

## Neler çevrilir

Oluşturulabilirler ve Compose'un API'sinin aldığı her şey (adlı ve varsayılan bağımsız değişkenler, sondaki lambdalar, `RowScope.() -> Unit` gibi alıcılar, `Modifier` zincirleri, duruma `by` ile devretme) ve Kotlin'in kendisi: sınıflar (data, enum, sealed, open, abstract, inner, soysal, bildirim yerinde değişkenlikle), arayüzler, nesneler ve eşlik eden nesneler, uzantı işlevleri ve özellikleri, işleçler, aşırı yüklemeler, `when`, `try`/`catch`/`finally` ve `throw`, lambdalardan `return@label`, `suspend` işlevler ve eşyordamlar, `Flow`, kapsam işlevleri, standart kitaplığın koleksiyonları ve dizgileri, `kotlin.time.Duration`, `@Preview` ve `@PreviewParameter`.

Bir Kotlin programının parçalarının Rust'taki karşılıkları:

| Kotlin | Rust |
| --- | --- |
| `@Kompozable fun Name()` | `#[kompozable] fn Name()` |
| `var x by remember { mutableStateOf(0) }` | `let mut x = remember(mutable_state_of(0));`, bir durum değişkeni: `x`, `x = 1`, `x += 1` (2. bölüm) |
| `fun f(a: Int = 1)`, `f(a = 2)` | `#[default(1)]` parametre, `#[kompozable]` gövdesinde `f(a = 2)` |
| `Modifier.fillMaxSize()`, `16.dp` | `Modifier.fill_max_size()`, `16.dp()` |
| bir lambda `{ … }`, `{ x = it }`, `onClick = { n++ }` | lambda alan bir parametrede aynısı: `{ … }`, `{ x = it }`, `on_click = n += 1`; başka yerde bir kapanış (2. bölüm) |
| `data class` | `Clone`, `PartialEq`, `Debug` ve `copy` ile bir yapı |
| nesneler ve `data class`'lardan bir `sealed interface` | bir özellik (trait) ve her durum için bir yapı (elle yazarken bir enum) |
| `fun List<T>.f()` (uzantı) | tür için uygulanmış bir özellik (trait) |
| `class VM : ViewModel()` | `ViewModel`'i uygulayan bir yapı |
| `suspend fun`, `launch { }` | `async fn`, `scope.launch({ … })` |
| `throw`, `try`/`catch` | `catch`'in olduğu yerde yakalanan, yığını çözen bir panik (`panic = "unwind"` kalmalı) |

Çevrilen Kotlin'i kullanan Rust kodu onu şu adlarla çağırır: bir `label` özelliği `label()` yöntemidir (`var` ise bir de `set_label(v)`), bir işlev ise snake_case yazılmış adıdır. Kotlin bir ada birden çok işlev (aşırı yüklemeler) ve bir işlevin yanında bir özellik (`val label` ile `fun label()`; bir sınıfta, üst türlerinde, bir nesnede ya da en üst düzeyde, uzantılarda da) verebilir; Rust'ta her ada tek yöntem düşer, bu yüzden o işlevler parametrelerinin türleriyle adlandırılır: `describe(n: Int)` `describe_int`, `label()` `label_0` olur, özellik ise `label()` olarak kalır. Kotlin kodu her birine Kotlin'in eriştiği gibi erişir (`x.label` özelliği okur, `x.label()` işlevi çağırır); bir kez bildirilen ad yalın adını korur. Açık bir sınıfın özelliği taban sınıfının bir işleviyle aynı Rust adını taşıdığında ikisi de özellik (trait) yöntemidir: Rust özelliği adıyla anar, `MidOpen::tag(&*m)` ve `RootOpen::tag(&*m)`. Bir özelliğin yanındaki türe bağlı (generic) bir işlev de böyle adlandırılır (`fun <T> size(x: T)` `size_t` olur). İkisinden birine başvuru (`Badge::label`), Kotlin'deki gibi beklenen türün söylediğini seçer: `KProperty1<Badge, String>` özelliği, `KFunction1<Badge, String>` işlevi, bir işlev türü de parametre sayısı uyanı; ikisi de uyduğunda ya da hangisi olduğunu hiçbir şey söylemediğinde bu Kotlin'in aşırı yükleme belirsizliği hatasıdır. `KPropertyN` ve `KFunctionN` değerleri okudukları ya da çağırdıkları işlevlerdir: çağrılırlar (`p(badge)`) ya da bir işlev türü bekleyen yere verilirler.

Adı Rust'ın başlangıç kitaplığındaki (prelude) adlardan biri (`Sized`, `Send`, `Clone`, `Copy`, `Default`, `Drop`, `Fn`, `Iterator`, `Result`, `Ok`, `Err`, `Some`, `None`, …) ya da üreticinin okuduğu standart bir tür (`Vec`, `Option`, `String`, `Box`, …) olan en üst düzey bir tür, Rust'ta adının önüne `Kt` alır: `interface Sized` `KtSized` özelliği (trait), `class Ok` `KtOk` yapısı, `typealias Result = …` `KtResult` türü olur; böylece modülün kendi Rust kodu başlangıç kitaplığınınkileri kullanmayı sürdürür (`T: ?Sized`, `Ok(x)`). Kotlin kodu onu yazıldığı adla anar, kompoz-lsp'nin üzerine gelme bilgisi Rust adını gösterir; iç içe bir tür ise bunun yerine dıştaki türün önekini alır (`Shape.Clone` `ShapeClone` olur).

Kotlin'in kendi türlerindeki değişkenlik geçerlidir: bir `List<Dog>` bir `List<Animal>`, bir `Set<Dog>` bir `Iterable<Animal>` ya da `Collection<Animal>` sayılır; kümeler, bir eşlemin değerleri, çiftler, boş olabilenleri, `Flow`'lar, bir işlev türünün sonucu ve ters yönde parametreleri de (bir `(Animal) -> Unit` bir `(Dog) -> Unit` sayılır) böyledir, iç içe olanlar da; daha geniş türün beklendiği yerde öğeler o türe çevrilir. Bir koleksiyon değişmezi türünü, Kotlin'in çıkardığı gibi, gittiği yerden alır: `val zoo: List<Animal> = listOf(Dog(), Cow())`, bir `List<Any>` bekleyen yere verilen `listOf(1, "a")`, bildirilen türdeki bir `if`'in ya da lambdanın `listOf(…)`'u; orada bir tür yoksa öğelerin kullanıcıya ait en yakın ortak türü (`listOf(Dog(), Cow())` bir `List<Animal>` olur). Bir uzantının gövdesi alıcısının üyelerine `this.` yazmadan erişir (`val String.twin get() = length * 2`, `fun Base.g() = n + c()`), bir üst türün uzantısı da alt türlerinin değerlerine uygulanır.

Bir ad, Kotlin'in kapsamlarının ona verdiği anlamı taşır; programın kendi bildirimleri API'ninkilerden önce gelir: bir sınıfta onun iç sınıfı (`data class Slot<T>(val value: T)` yanındaki `fun slot() = Slot(2.5)`), bir işlevde onun yerel sınıfı, dosyada üst düzey sınıfı (dosya API'nin o addaki türünü içe aktarmadıkça); API'de aynı adda bir tür olsa bile. Bir iç sınıfın adı, dış sınıfında ve onun tuttuğu her şeyde (bir iç arayüzün üyelerinde, bir iç sınıfınkilerde, bir alt sınıfta üst türünün iç sınıflarında) görülür; en içteki sınıfınki önce gelir, her içe aktarmadan önce; bir imza da onu nerede okunursa okunsun böyle anlar: `class Catalog { data class Entry(…) }` içindeki `interface Filter { fun keep(e: Entry): Boolean }`, içe aktarılan bir kütüphanede `Entry` olsa da bir `Catalog.Entry` alır; başka yerdeki bir `object : Catalog.Filter` içinde de. Java'nın `ArrayList`'i, üç kurucusuyla Kotlin'in `MutableList`'idir: `ArrayList<String>()` (tür bildirilmişse `ArrayList()`), `ArrayList(16)` (başlangıç kapasitesi; negatif olanı `IllegalArgumentException` fırlatır) ve bir koleksiyonun (liste, değiştirilebilir liste, küme) öğelerinden yeni bir liste olan `ArrayList(names)`: kopyayı değiştirmek aslını olduğu gibi bırakır. `HashSet`, `LinkedHashSet`, `HashMap` ve `LinkedHashMap`, Java'nın kurucularıyla Kotlin'in `MutableSet` ve `MutableMap`'idir: boş, `(initialCapacity)`, `(initialCapacity, loadFactor)` (negatif kapasite ya da 0'dan büyük olmayan yük oranı `IllegalArgumentException` fırlatır) ve bir koleksiyonun (`HashSet(names)`) ya da bir eşlemenin (`HashMap(ages)`) kopyası. `LinkedHashMap(16, 0.75f, true)`, Java'nınki gibi erişim sıralıdır: girdileri en son kullanıldıkları sırada durur (`get`, `put`, `getOrPut`), en uzun süredir kullanılmayan başta; `removeEldestEntry`'yi geçersiz kılan bir alt sınıfa — `object : LinkedHashMap<String, Bitmap>(16, 0.75f, true) { override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Bitmap>?) = size > 20 }` ya da kendi sınıfı, `class Cache(val max: Int) : LinkedHashMap<String, Bitmap>(16, 0.75f, true)` — her yeni girdiden sonra sorulur ve evet derse en eski girdisi çıkarılır: Android'in LRU önbelleği. Dış sınıfının adıyla oluşturulan soysal bir iç sınıf, `Holder.Slot(1)`, sınıfın içindeki gibi argümanlarının söylediği tür argümanlarını alır.

Rust'ın tamsayıları Kotlin'de kendi türlerini korur; Rust'tan Kotlin'e ve geri, her bit korunur: `i32` `Int`, `i64` `Long`, `u8` `UByte`, `u16` `UShort`, `u32` `UInt`, `u64` `ULong`, `i8` `Byte`, `i16` `Short` olur; API'nin `usize` ve `isize` sıra numaraları ve sayıları Compose'un `Int`'leridir (`lineCount`, bir metnin `length`'i), `i128` ve `u128` ise Rust'taki türleriyle kalır. Bir Rust özelliğinden ya da yönteminden okunup bir Rust parametresine geri verilen değer aynı değerdir (`u64::MAX` olan bir `u64` kimlik `u64::MAX` olarak döner). Bir tamsayı başka bir tamsayı türüyle karşılaştığında olduğu gibi yalnızca hiçbir şey yitirilmeyen yerde dönüştürülür: `Long` beklenen yere verilen bir `UInt`, bir `Int` işlemindeki bir `UByte`; aynı genişlikteki iki tür arasında da (`ULong` ile `Long`, `UInt` ile `Int`: bir ARGB rengin `Int`'i) Kotlin'in `toLong()` ve `toULong()`'u gibi her bit korunur. Her değerin sığmadığı yerde (`Int` beklenen yerde bir `usize`, bir `u8` ya da `usize` parametresine verilen bir `Int`) değer denetlenir: sığmayan bir değer Kotlin'in `ArithmeticException`'ını fırlatır, asla daha az bite kırpılmaz; bir `Int` sabiti verildiği yerin türünü alır, sığmazsa bunu rustc söyler. Türleri farklı iki tamsayı değerleriyle karşılaştırılır (bir `usize` ile bir `Int`). `UInt` ve `ULong`, Kotlin'deki gibi aritmetikte `Int` ve `Long` ile karışmaz: `1u` yazın ya da dönüştürün (`id.toLong()`). Kotlin'in kendi dönüştürmeleri (`toInt()`, `toUByte()`, `toULong()`) Kotlin'dekiler gibi kırpar: onları yazmak bunu istemektir.

kotlinx.serialization'ın `@Serializable` sınıfları kompoz-json'un türlü JSON'udur (`json` özelliği): `Json.encodeToString(value)`, `Json.decodeFromString<T>(text)`, `Json { ignoreUnknownKeys = true; encodeDefaults = true }` ve Ktor'un `body<T>()` ile `setBody(value)`'su onları kotlinx'in yazdığı gibi, bayt bayt aynı yazar ve okur. Bir data sınıfı, son (final) düz bir sınıf ya da bir değer sınıfı, yapıcısının özellikleridir (`val` ve `var`), sırasıyla, Kotlin adları ya da `@SerialName`'leri altında: varsayılan değer `encodeDefaults` ya da `@EncodeDefault` yazdırmadıkça yazılmaz ve eksik bir özellik onu okur; `@Transient` bir özellik yazılmaz (varsayılanını okur); boş olabilen bir özellik `null` olur; `@JsonNames` de okunur. Geri okunan değer yapıcısıyla yapılır, böylece `init` blokları Kotlin'deki gibi çalışır. Her enum sınıfı (kotlinx onları `@Serializable` olmadan da yazar) girdisinin adı ya da `@SerialName`'idir; bir `object` ve bir `data object` `{}` olur; `@Serializable` bir sealed sınıf ya da arayüz, durumunun nesnesidir: önce sınıf ayırıcısı (`"type"` ya da sınıfın `@JsonClassDiscriminator`'ı) durumun seri adını tutar: `@SerialName`'i, yoksa nitelikli adı (`Shape.Circle`, `com.example.Shape.Circle`). Kayan noktalı sayılar Kotlin'in yazdığı gibi yazılır (`1.0E16`, `1.0E-5`). Listeler, kümeler ve eşlemler (değiştirilebilirleri de), JSON öğeleri ve bu sınıflar iç içe girer; `@JsonIgnoreUnknownKeys` ve `Json`'un ayarları (`explicitNulls`, `coerceInputValues`, `prettyPrint`, …) geçerlidir; `catch (e: SerializationException)` kotlinx'in fırlatacağını yakalar. kotlinx'in yazıp bunun yazmadığı bir şeyi olan sınıfın — gövdesinde destek alanı olan bir özellik, durum tutan bir taban sınıf, tür parametreleri, kendi serileştiricisi olan (`@Serializable(with = …)`) ya da `@Contextual` bir özellik — JSON'u yoktur; `encodeToString`'in neyi eksik bulduğunu rustc söyler ([bilinen sınırlar](../../limits.tr.md#json)). `@Serializable`, JSON'un yanında, `rememberSaveable`'ın, `rememberSerializable`'ın ve gezinmenin türlü rotalarının aldığını (`Saveable`) vermeyi sürdürür.

Aynı küçük program iki yazımla; bir `data class`, bir `sealed interface` ve bir uzantı işleviyle:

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

## KompozR'ın adları: paketler ve ek açıklamalar

Kotlin yazımı Compose'un değil, KompozR'ın kendi adlarını kullanır.

- **Paketler.** Her crate, `dev.kompozr` altında bir pakettir: crate'in adından `kompoz-` atılır, `-` yerine `.` gelir. Bir crate'in herkese açık her adı, hangi Rust modülünde olursa olsun, kendi paketindedir.

  | Crate | Paket | Örnek |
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

  **`plyg.kompozr`'dan geçiş.** 0.4.0'a dek paketler `plyg.kompozr` altındaydı (`import plyg.kompozr.material3.Text`); artık aynı kuralla `dev.kompozr` altındalar, KompozR'ın Android sınıflarının 0.4.0'dan beri olduğu gibi. İçe aktarımlarınızda `plyg.kompozr` yerine `dev.kompozr` yazın: `plyg.kompozr.material3.Text` → `dev.kompozr.material3.Text`, `plyg.kompozr.media.player.*` → `dev.kompozr.media.player.*`. Eski bir içe aktarım yine çevrilir, satırında tek bir uyarıyla: "`plyg.kompozr.material3` is now `dev.kompozr.material3` (`plyg.kompozr` imports are deprecated and removed in a later release): use `import dev.kompozr.material3.Text`". kompoz-lsp'nin hızlı düzeltmesi onu yeniden yazar (bütün dosyanın düzeltmesi ya da kaydederken `source.fixAll` hepsini yazar). Sonraki bir sürüm `plyg.kompozr` içe aktarımlarını kaldırır: o zaman derleme hatası olurlar.

  Joker (`import dev.kompozr.material3.*`) bütün bir paketi alır. Kotlin'in kendi paketleri olduğu gibi kalır: `kotlin.*`, `kotlinx.*` (`import kotlinx.coroutines.launch`) ve KompozR'ın sağladığı JVM ve Android sınıfları (`java.util.Locale`, `android.os.Build`); sizin paketleriniz de öyle.

  İki paketin de sahip olduğu bir ad, dosya ötekini almadıkça ön yüklemenin kastettiğidir: `RepeatMode` animasyonlarınkidir (`RepeatMode.Reverse`); `import dev.kompozr.media.engine.RepeatMode` onu o dosyada video oynatıcınınki yapar, Kotlin'de açık içe aktarma kazandığı gibi. İçe aktarma olmadan da yalnızca ötekinde olan bir üye onu bulur (`playerState.repeatMode = RepeatMode.ALL`).

  Başka hiçbir şey söylemediğinde hangisi olduğunu joker de söyler: `MediaInfo` tek başına hatadır (medya motorunda da arayüzde de ön yükleme dışında birer tane var), `import dev.kompozr.media.engine.*` onu medya motorununki yapar. Joker ön yüklemenin seçimini değiştirmez (`import dev.kompozr.coil.*` `Image`'ı foundation'ınki bırakır): bir KompozR paketi crate başına birdir, Compose'un bir paketinden çok daha fazla ad taşır. Kotlin'de olduğu gibi, adıyla içe aktarma jokerden önce gelir.

  Bir dosyanın içe aktarmaları, Kotlin'deki gibi, yalnızca onundur. Birkaç `kompoz_file!` tek bir Rust modülünü paylaştığında her dosyanın içe aktarması adın yalnızca o dosyada ne olduğunu söyler ve bunların istenen sayıda olanı aynı adları içe aktarabilir (tek modülde ikisi de `import io.ktor.http.*` yazan iki Ktor dosyası): üretilen Rust, içe aktarılan bir türü yoluyla yazar (`::kompoz::http::ContentType`), modülün öteki dosyalarının göreceği ya da yeniden tanımlayacağı bir `use` olmadan. Bir dosya, önceden olduğu gibi, modüldeki başka bir dosyanın bildirimlerini çağırmaya devam eder.

  **Ktor'un kendi içe aktarmaları.** kompoz-http Ktor'un istemcisidir ve Kotlin kodu onu Ktor'unki gibi içe aktarır: `import io.ktor.client.*`, `io.ktor.client.request.*`, `io.ktor.client.statement.*`, `io.ktor.client.plugins.*`, `io.ktor.http.*`, `io.ktor.serialization.kotlinx.json.*`, `io.ktor.utils.io.*` (`io.ktor.client`, `io.ktor.http`, `io.ktor.websocket`, `io.ktor.sse`, `io.ktor.serialization`, `io.ktor.utils.io` ve `io.ktor.util` altındaki paketler) joker de ad da yazıldığı gibi kabul edilir, `kotlinx.serialization`'ınkilerin kompoz-json'unki olduğu gibi. kompoz-http'nin bir adı başka bir kütüphanede de varsa böyle bir içe aktarma onu kompoz-http'ninki yapar: `HttpResponse` (medya motorunun kendine ait bir tane var) `import io.ktor.client.statement.*` ya da `import io.ktor.client.statement.HttpResponse` ile, `Cookie` ve `ContentType` (ön yüklemedekiler compose-webview-multiplatform'un çerezi ve arayüzün otomatik doldurma türü) `import io.ktor.http.*` ile. Ktor'un paketlerinden herhangi biri, Ktor onu hangisinde tutarsa tutsun, kompoz-http'nin her adı demektir. İçe aktarma bir değerin üyelerinin ne olduğunu da söyler: bir `Cookie`'nin `name`'i ve `value`'su (`cookies.map { it.name }`) web görünümünün çerezininkiler değil, kompoz-http'nin alanlarıdır. Açık bir alana, Ktor'un özelliklerinin ayarlandığı gibi, bir bloğa ödünç verilen nesnenin alanı olduğu yerde yazılır: `install(HttpRequestRetry) { maxRetries = 3 }`, `client.get(url) { method = HttpMethod.Put; url.encodedPath = "/a" }`, `defaultRequest { url { host = "example.com" } }`. Bloklar Ktor'un alıcılarını taşır: bir WebSocket'in ve bir SSE akışının oturumu (`webSocket(url) { send(Frame.Text("hi")); for (frame in incoming) { if (frame is Frame.Text) … } }`), `refreshTokens { }`'ın `RefreshTokensParams`'ı (`oldTokens`); `sendWithoutRequest { request -> … }` isteğini parametre olarak alır.

  **Modülüyle bir ad.** Bir ad, paketin altında crate'inin onu tanımladığı Rust modülüyle de içe aktarılabilir, Rust yolu nasılsa öyle: `import dev.kompozr.ui.platform.ClipboardManager`, `kompoz_ui::platform::ClipboardManager`'dır; Compose'taki karşılığı `androidx.compose.ui.platform.ClipboardManager` olduğu gibi. Bu, ön yüklemenin kapsama getirmediği her tür (`ClipboardManager`, `FocusManager`, `FocusDirection`, …; Kotlin kodu bunları da yalın adıyla yazar, üretilen Rust da bir türün yazıldığı her yerde yollarını yazar) ve serbest işlevlerle değerler (`import dev.kompozr.ui.platform.LocalClipboardManager`; ön yüklemenin kapsama getirmedikleri, pencerenin `Dialog`'u ve `Popup`'ı, …, yalın adlarıyla da çağrılır, üretilen Rust yollarını yazar) için geçerlidir; özel bir modülün tanımladığı bir adın modülü, onu açık eden genel modüldür (`window::dialog`'da tanımlı `Dialog` için `import dev.kompozr.ui.window.Dialog`); ön yüklemenin kapsama getirdiği bir ad da modülüyle içe aktarılabilir (`import dev.kompozr.ui.focus.FocusRequester`, `import dev.kompozr.ui.input.PointerEventType`); böyle bir modülün jokeri (`import dev.kompozr.ui.platform.*`) de öyle. Ön yüklemenin dışında aynı adlı bir türü iki modül ya da iki crate taşıyorsa, içe aktarma dosyanın hangisini kastettiğini söyler. Adın modülü olmayan bir modül yolu, doğru içe aktarımları söyleyen bir derleme hatasıdır: "`ClipboardManager` isn't in `dev.kompozr.ui.focus`: use `import dev.kompozr.ui.platform.ClipboardManager` or `import dev.kompozr.ui.ClipboardManager`".
- **Compose değil, Kompoz.** Compose'ta Compose ya da Composable diyen ek açıklamalar ve API adları burada Kompoz ve Kompozable der: `@Kompozable`, `@ReadOnlyKompozable`, `@NonRestartableKompozable`, `createKompozRule()`, `KompozTimeoutException`, bir gezinme grafiğinin `kompozable<Route> { }`'i; kaynakların klasörü ve makrosu da öyle, `kompozResources/` ve `kompoz_resources!()` ([Kaynaklar](09-resources.md)).
- **Yalnız bu adlar.** Bir `androidx.*` içe aktarımı, bir KompozR crate'inin uyarladığı kütüphanenin içe aktarımı (`org.jetbrains.compose.resources.*`, `io.github.vinceglb.filekit.*`, …), yanlış paketten alınan bir ad ya da `@Composable`, ne yazılacağını söyleyen bir derleme hatasıdır: "`import androidx.compose.ui.graphics.Color` is Compose's package: use `import dev.kompozr.graphics.Color`", "`@Composable` is Compose's name: use `@Kompozable`". Bir Compose uygulamasından yapıştırılan kod bunlara uyularak KompozR'ın olur (kompoz-lsp onları yazarken gösterir).
- **Eklemediğiniz bir kütüphane.** Kotlin kodunun bulduğu adlar, crate'inizin bağımlı olduğu kütüphanelerinkidir: her biri API dizininin kendi parçasını (`kompoz-index/` klasörünü) getirir ve derleme, bağımlılıklarınızdaki kütüphanelerin parçalarını okur. KompozR'ın eklemediğiniz bir kütüphanesinin adı, Rust'ın yalnızca adın bulunamadığını söyleyeceği yerde, neyin ekleneceğini söyleyen bir derleme hatasıdır: "`VideoPlayerSurface` needs the `media` library (feature `media` of `kompoz`)", açmak için gereken satırla birlikte, `kompoz = { …, features = ["media"] }`; paketinin içe aktarımı da aynısını söyler ("`import dev.kompozr.media.player.VideoPlayerSurface`: `dev.kompozr.media.player` needs the `media` library …"). `kompoz` crate'i üzerinden, özelliklerinden birinin arkasındaki bir kütüphane crate derlenirken denetlenir: özellik kapalıysa hata aynı iletidir. Bağımlılığı ya da özelliği eklemek düzeltmenin tamamıdır; bir özelliği açmak yalnızca ad ekler, kullandığınız bir adın anlamını hiçbir zaman değiştirmez.
- **Başkalarının kütüphaneleri.** KompozR'ın kendisinin olmayan bir kütüphanenin kendi Kotlin paketi vardır: dizin parçasında bildirdiği paket (ters alan adı, asla `dev.kompozr.*` değil). Crate'iniz ona bağımlı olduğunda adları o paketle içe aktarılır ve KompozR'ınkiler gibi denetlenir.

  ```kotlin
  import com.example.charts.LineChart
  import com.example.charts.axis.AxisStyle
  import com.example.charts.*
  ```

  - Yalnızca o kütüphanede olan bir ad, KompozR'ınkiler gibi, içe aktarım istemez.
  - KompozR'da da olan bir ad tek başına yazıldığında KompozR'ınki olarak kalır (`Badge`, Material 3'ünkidir); onu içe aktaran dosyada kütüphaneninkidir (`import com.example.charts.Badge`). İkisi de KompozR'ın ön yüklemesinde değilse tek başına ad, iki içe aktarımı da sayan bir hatadır.
  - Çalışma alanınızın, bu crate'in bağımlı olmadığı bir kütüphanesini hata adıyla söyler: "`LineChart` needs the `example-charts` library", eklenecek bağımlılıkla birlikte.
  - Bir uygulamanın aynı paketi bildiren iki kütüphanesi, ikisini de adıyla söyleyen bir derleme hatasıdır.

  Bir kütüphanenin paketini nasıl bildirdiği: [KompozR üzerine kütüphaneler](../../reference/tr/libraries.md#kotlin-sözdizimi).
- **Kullanımdan kalkanlar.** "Kullanımdan kalkacak" diye işaretlenmiş bir KompozR API'si (Rust'ta `#[deprecated]`), Kotlin kodunuzun onu kullandığı yerde yerine geleni söyleyerek uyarır: `kompoz! { }` bloğunda da `.kr` dosyasında da sizin satırınızda (rustc bir `.kr` dosyasının satırını dosyanın hedef klasöründeki kopyasında gösterir; kompoz-lsp yazarken dosyanın kendisinde gösterir); işlevin üstündeki `@Suppress("DEPRECATION")` Kotlin'deki gibi susturur. Kendi işlevinize yazdığınız `@Deprecated("Use Greeting", ReplaceWith("Greeting(name)"))`, Rust'ın `#[deprecated(note = "Use Greeting (replace with `Greeting(name)`)")]`'i olur; kullanımları Kotlin'de de Rust'ta da uyarır (`level` hep uyarıdır: rustc'nin kullanımdan kalkma hatası yoktur).
- **Onay ek açıklaması yok.** KompozR'da deneysel API'ler için onay işaretleri yoktur: Compose'ta deneysel olan bir API (`TopAppBar`, `ModalBottomSheet`, Expressive bileşenleri, …) öbürleri gibi kullanılır, `@OptIn(ExperimentalMaterial3Api::class)` yazılmaz; Compose'un onu deneysel saydığını Rust belgesi söyler. Compose'tan uyarlanan kod onaylarını koruyabilir: herhangi bir sınıfla `@OptIn(…)` (yazıldığı gibi Compose'un `ExperimentalComposeUiApi`'si de), `@file:OptIn(…)`, bir bildirimi işaretleyen bir onay işareti (`@ExperimentalMaterial3Api`) ve bir işaretin içe aktarımı kabul edilir ve yok sayılır.

İçe aktarımlar denetlenir ama gerekmez: bir ad içe aktarılsa da aktarılmasa da bulunur (Rust modülünün `use kompoz::prelude::*;`'ı API'yi getirir), Kotlin'in bir paketin adlarını bulduğu gibi.

## Sınırlar

- Kotlin'in kendi derleyicisi yoktur: çevrilemeyen bir şey, Kotlin'in satırında neyin desteklenmediğini söyleyen bir derleme hatasıdır; hiçbir zaman sessiz bir farklılık değildir (bilerek yapılan birkaç farklılık bilinen sınırlarda yazılıdır).
- Java'nın kitaplıkları yoktur; Compose uygulamalarının kullandığı ve KompozR'ın sağladığı parçalar dışında (`java.time`'ın tarihleri, `java.util`'in `Calendar`, `Date`, `TimeZone`, `Locale`, `UUID`'si ve `ArrayList`, `HashSet`, `LinkedHashSet`, `HashMap` ile `LinkedHashMap`'i, `java.text`'in `SimpleDateFormat` ve `DateFormat`'ı, `java.io.File`, `java.lang.System`).
- Kimlik: bir değişkenlik bağdaştırıcısından (`out T`) görülen değer, `===` için yeni bir nesnedir; daha dar öğeli bir koleksiyonun daha geniş öğeli olarak verilmesi de öyledir (bir `List<Dog>` bir `List<Animal>` olarak: aynı öğelerden yeni bir liste). Bir `List<Animal>` olarak verilen `MutableList<Dog>` verildiği anda okunur. Bir `StateFlow<Dog>` bir `Flow<Animal>` sayılır ama bir `StateFlow<Animal>` sayılmaz.
- En üst düzeydeki bir `var` (ve sabit olmayan bir en üst düzey `val`) ile bir `object`'in özellikleri her iş parçacığının kendinedir: başka bir iş parçacığında çalışan kod (`withContext(Dispatchers.IO)`) o iş parçacığının orada yeniden yapılan kendi kopyasını görür.
- İstisnalar ve lambdalardan sıçramalar yığını çözer: bir uygulama Rust'ın varsayılanı olan `panic = "unwind"`'ı korur.
- [Bilinen sınırlar](../../limits.tr.md), çevirinin henüz yapmadıklarını sayar.
