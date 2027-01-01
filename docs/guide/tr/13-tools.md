# 13. Araçlar

Bu bölümün araçları KompozR'ın komut satırı aracı `kompoz`'dadır; araç kendi deposundan gelir ([kompoz-tool](https://github.com/kasimtmc/kompoz-tool)): `cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool` onu kurar (crates.io'ya çıkınca `cargo install kompoz-tool`). İçinde çalıştığı klasörün uygulamasıyla çalışır; uygulama KompozR'ı bir yoldan, Git'ten ya da crates.io'dan alıyor olabilir. Birkaç paketli bir çalışma alanında `-p <paket>` birini adlandırır, `--manifest-path <Cargo.toml>` ise herhangi bir yerdeki bir uygulamayı. `kompoz <komut> --help` bir komutun seçeneklerini söyler.

## Sıcak yeniden başlatma

`kompoz dev` (`kompoz dev web`, `kompoz dev android`) uygulamanın kaynaklarını izler; her kaydedişte uygulamayı yeniden derler ve eskisinin yerine yeniden başlatır, kaydedilen durumu (`rememberSaveable`, `SavedStateHandle`, gezinmenin geri yığını) ve penceresinin yeri korunur. Webde sayfa yeniden yüklenir, Android'de yeni kitaplık cihaza gönderilir. Bütün başvuru: [sıcak yeniden başlatma](../../reference/tr/hot-restart.md).

## Önizlemeler

Önizleme bir oluşturulabiliri tek başına, verdiğiniz boyut, tema, yazı ölçeği ve dille gösterir: Compose'un `@Preview`'i, Rust'ta `#[preview]`.

<!-- example: kr/tools/preview.kr -->
```kotlin
package guide.tools

import dev.kompozr.material3.*
import dev.kompozr.preview.Preview
import dev.kompozr.preview.PreviewParameter
import dev.kompozr.preview.PreviewParameterProvider
import dev.kompozr.runtime.*

@Kompozable
fun Badge(count: Int) {
    Text(if (count > 99) "99+" else "$count")
}

// Previews: drawn by the editor's preview pane on save, or opened with `kompoz preview`.
@Preview(name = "Few", showBackground = true)
@Kompozable
fun BadgePreview() {
    MaterialTheme { Badge(count = 3) }
}

@Preview(name = "Many", widthDp = 120, locale = "tr")
@Kompozable
fun ManyBadgePreview() {
    MaterialTheme { Badge(count = 120) }
}

// One preview for each value a provider gives: "CountsPreview (count 0)", "CountsPreview (count 1)", …
class CountProvider : PreviewParameterProvider<Int> {
    override val values = listOf(0, 7, 120)
}

@Preview
@Kompozable
fun CountsPreview(@PreviewParameter(CountProvider::class) count: Int) {
    MaterialTheme { Badge(count = count) }
}
```

<!-- example: rs/tools/preview.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Badge(count: i32) {
    Text(if count > 99 { "99+".to_string() } else { format!("{count}") });
}

// Previews: drawn by the editor's preview pane on save, or opened with `kompoz preview`.
#[preview(name = "Few", show_background = true)]
#[kompozable]
pub fn BadgePreview() {
    MaterialTheme(content = { Badge(3) });
}

#[preview(name = "Many", width_dp = 120, locale = "tr")]
#[kompozable]
pub fn ManyBadgePreview() {
    MaterialTheme(content = { Badge(120) });
}

// One preview for each value a provider gives: "CountsPreview (count 0)", "CountsPreview (count 1)", …
#[derive(Default)]
pub struct CountProvider;

impl PreviewParameterProvider<i32> for CountProvider {
    fn values(&self) -> Vec<i32> {
        vec![0, 7, 120]
    }
}

#[preview]
#[kompozable]
pub fn CountsPreview(#[preview_parameter(CountProvider)] count: i32) {
    MaterialTheme(content = { Badge(count) });
}
```

`@PreviewParameter` (`#[preview_parameter]`) ile işaretli bir parametre değerlerini bir sağlayıcıdan alır ve her değer, Android Studio'nun adlandırdığı gibi adlandırılan ayrı bir önizlemedir. Düzenleyiciler bir kaynağın önizlemelerini her kaydedişte çizer; `kompoz preview` onları sayar ve birini pencerede açar, `KOMPOZ_PREVIEW=BadgePreview cargo run` uygulamanın yerine birini gösterir. Bütün başvuru: [önizlemeler](../../reference/tr/previews.md).

## Kütüphaneler: `kompoz add` ve `kompoz remove`

`kompoz add <kütüphane | özellik | crate[@sürüm]>…` uygulamanın Cargo.toml'una, yorumlarını ve düzenini koruyarak ekler: bir KompozR kütüphanesinin özelliği `kompoz` bağımlılığının `features` listesine girer (şemsiye `kompoz` crate'i olmayan bir uygulama kütüphanenin crate'lerini, öteki KompozR crate'lerinin geldiği yerden alır), başka her crate `cargo add` ile eklenir. Ardından:

- uygulamanın çözülmüş bağımlılık çizgesindeki KompozR paketlerinin birbiriyle uyduğu denetlenir: uygulamanın çekirdeğiyle çalışmayan bir kütüphane, ne yapılacağı söylenerek yeniden çıkarılır (`--force` onu tutar);
- onunla hangi Android modüllerinin ve izinlerinin geldiğini söyler (uygulamanın Gradle ayarları modülleri bağımlılık çizgesinden alır, bu yüzden oraya bir şey yazılmaz);
- kütüphanenin bu bilgisayarda ve her `--target` için istediği, Rust olmayan önceden derlenmiş parçaları indirir (aşağıda): önce hangilerini indireceğini söyler ve `--yes` verilmediyse sorar; `--no-fetch` onları bırakır.

```bash
kompoz add media camera                 # iki KompozR kütüphanesi
kompoz add webview --target aarch64-linux-android --dry-run   # neyin değişeceği, hiçbir şeyi değiştirmeden
kompoz remove camera
```

`kompoz remove` bunun tersini yapar: kütüphaneyi açan özellikler de çıkar; hangi modüllerin ve izinlerin gittiğini, uygulamanın yalnızca o kütüphane için gereken kendi izinlerini ve artık hiçbir şeyin istemediği önceden derlenmiş paketleri söyler. `--dry-run` neyin değişeceğini gösterir; `--json` bunu düzenleyiciler ve betikler için söyler.

## Düzenleyiciler

Kotlin yazımının dil sunucusu `kompoz-lsp`'dir: Kotlin'in kendi satırlarında hatalar (çevirininkiler ve rustc'ninkiler), üzerine gelince bilgi, tamamlama, tanıma gitme; `.kr` dosyalarında ve `kompoz! { }` bloklarında. Kotlin'in çevresindeki Rust'a yanıt veren rust-analyzer'ın önünde durur.

rustc'nin uyarıları da, hataları gibi, Kotlin'in satırlarındadır. Tamamlama sıralıdır: önce yazdığınızla başlayan adlar, sonra sözcük başları ona uyanlar (`fMS` `fillMaxSize`'ı bulur, `LC` `LazyColumn`'u), çağrılabildikleri yerde önce oluşturulabilir işlevler, kendi adlarınız ve kütüphanelerinizinkiler ötekilerden önce; en iyi 150'sini verir ve siz yazdıkça yeniden sorulur. Üzerine gelince çıkan bilgi ve tamamlamanın ayrıntısı bir API'nin imzasını Kotlin'in bildirdiği gibi gösterir (`fun Text(text: String, modifier: Modifier = Modifier, …)`), imza yardımı da yazmakta olduğunuz çağrının parametrelerini gösterir.

**Android Studio'daki gibi belgeler.** Bir API öğesinin üzerine gelince, Android Studio'daki gibi, bildirimi, açıklaması, parametrelerininkiler, örnekleri, içe aktarımı ve en sonda, bir çizginin altında, Rust'ta nerede olduğu görünür (`Rust: kompoz_foundation::lazy::list::dsl::LazyColumn`); tamamlama öğesinin belgesinde ve imza yardımında da açıklaması ve parametrelerininkiler vardır. Açıklama, öğenin Rust belgesinin bir Kotlin okuru için okunmuş hâlidir: parametrelerin adları Kotlin'inkilerdir (`content_padding` değil, `contentPadding`), bağlantı verdiği öğeler Kotlin adlarıyla yazılır, `Some(None)` `null`, `None` "verilmezse" olur; Rust örnekleri ve yalnızca Rust'a ait bölümler (`# Safety`) gösterilmez. Belge bir parametreye yalnızca ona ait bir cümle ayırıyorsa parametre açıklamasıyla listelenir. Varsayılanlar Kotlin'inkilerdir: `contentPadding: PaddingValues = PaddingValues(0.dp)`, Rust'taki varsayılan "yok, içeride seçilir" ise belgenin söylediği (`state: LazyListState = rememberLazyListState()`). Türler de Kotlin'inkilerdir: `horizontalAlignment: Alignment.Horizontal`, `verticalArrangement: Arrangement.Vertical`, asla Rust adı (`HorizontalAlignment`) değil. Örnek, bir kullanıcının kopyalayacağı Compose kodudur; Compose'un `@sample`'larının Android Studio'da gösterildiği gibi, parametrelerden sonra bir `kotlin` bloğunda yer alır: KompozR'ın her oluşturulabilir işlevinin bir örneği vardır, kütüphanesinin `samples/` klasöründeki bir `.kr` dosyasında yazılır (`@Sample(LazyColumn) @Kompozable fun LazyColumnSample() { … }`) ve testlerle derlenir, böylece hiçbiri eskimez. Birkaç aşırı yüklemesi olan bir ad, çağrının hangisiyse onun örneklerini gösterir (değer tabanlı olanınkileri değil, durum tabanlı `OutlinedTextField(state = …)`'ınkileri), her biri kendi aşırı yüklemesiyle işaretlenir ("For `OutlinedTextField(state: TextFieldState, …)`"); henüz hiçbir çağrının çözmediği bir ad her aşırı yüklemeninkileri gösterir. Oluşturulabilir bir işlevin ya da `Unit` döndüren bir işlevin bilgisinde `Type: Unit` satırı yoktur. Bir çağrının tamamlanmasından sonra imza yardımı parametreleriyle açılır (VS Code, RustRover ve CLion), sondaki lambdanın süslü ayraçları içinde de yanıt verir (`LazyColumn { | }`: `content` parametresi). Kütüphaneleriniz belgelerini paketlerinde verdiklerinde onlarınki de aynı biçimde gösterilir ([Kütüphaneler](../../reference/tr/libraries.md)).

**Sizin için yazılan çağrılar.** Bir işlevi ya da oluşturulabilir işlevi seçmek, Android Studio'daki gibi, çağrısını API dizinindeki (ya da sizin bildiriminizdeki) imzasından yazar: sondaki içerik lambdası süslü ayraç olarak (`LazyColumn { }`, imleç içinde), varsayılanı olmayan parametreler doldurulacak adlı argümanlar olarak, sıralarıyla (`Text(text = )`, `Button(onClick = { }) { }`), parametre almayan bir işlev için `()`, başka durumlarda imleç ayraçların arasında `Name()`. Tür yerinde kullanılan türler, özellikler, değerler ve ardından zaten `(` ya da `{` gelen bir ad yalnızca adı alır. Kod parçacıklarını (snippet) alan bir düzenleyici (VS Code, RustRover ve CLion, "add parentheses" seçeneği açıkken Kate; seçenek kendiliğinden açıktır) her argümanı Tab'ın gittiği bir durak olarak, imleci de en son sondaki lambdanın içinde alır; Kate metni tutar, durakları atar; başka bir düzenleyici yalnızca ayraçları alır. Zorunlu parametreleri farklı aşırı yüklemeleri olan bir işlev her biri için ayrı bir satır listeler, adın yanındaki parametreleriyle ayırt edilirler (Material 3'ün `Button(onClick: () -> Unit, …) {…}`'u ve `shapes: ButtonShapes` de alanı); aynı çağrıyı yazacak aşırı yüklemeler tek satırdır.

**Hiçbir şey yapmayan bir deyim.** Kotlin'deki gibi, bir deyimin yerine tek başına yazılmış bir işlev adı adın üzerinde bir hatadır, "function invocation `LazyColumn(...)` expected" (`LazyColumn { … }` yazın); eşlik eden nesnesi (companion object) olmayan bir sınıfın adı da öyledir ("classifier `Plain` does not have a companion object, and thus must be initialized here"); kullanılmadan bırakılan bir değer, özellik, karşılaştırma ya da lambda bir uyarıdır ("the expression is unused"; bir lambda için "use `run { ... }`"). İkisi de düzenleyicide ve `cargo build`'de Kotlin'in satırlarındadır.

**Birden çok pakette bulunan adlar.** Yazdığınız ad KompozR'ın birden çok ögesinin adıysa (`Image` foundation'ınkidir, Coil'de de bir tane vardır) tamamlama her birini, yanında paketiyle (`dev.kompozr.foundation`, `dev.kompozr.coil`) ayrı bir satır olarak listeler; Android Studio'nun aynı adlı sınıfları listelediği gibi. Adın tek başına anlattığı öge en üsttedir ve `default` yazar: onu seçmek hiçbir `import` eklemez. Bir başkasını seçmek, adı o dosyada onun adı yapan satırı (`import dev.kompozr.coil.Image`) dosyanın `import` satırlarının arasına sırasıyla ekler, bir `kompoz!` bloğunda da; dosyanın zaten içe aktardığı öge `imported` yazar ve hiçbir satır iki kez eklenmez. Varsayılanı olmayan bir ad (`MediaInfo`: medya motorununki ve arayüzünki) adaylarını aynı biçimde, her birini kendi `import` satırıyla listeler. Böyle bir ad `import` olmadan yazılırsa "`MediaInfo` is more than one item's name in KompozR: import the one meant, …" hatasını verir; bu hatanın her aday için bir hızlı düzeltmesi vardır, **Import dev.kompozr.ui.MediaInfo**; rustc'nin bulamadığı, ama paketlerden birinde bulunan bir adın hatasında da aynı düzeltmeler çıkar. Uygulamanızda olmayan bir kütüphanenin adı listenin sonundadır ve neye gerek duyduğunu söyler (`dev.kompozr.coil · needs coil`): onu seçmek `import` eklemez, çünkü kütüphane eklenene kadar (`kompoz add`) o satır hata olurdu. Tamamlama satırının etiket ayrıntılarını göstermeyen bir düzenleyici paketi satırın ayrıntı metninin başında alır. Adaylar derleyicinin hatasında sayılanlarla aynıdır, sırası da aynıdır: ikisi de API dizinine ve ortak adların tablosuna (`crates/core/kompoz/libraries.txt`) sorar.

Rust dosyalarında bu iş rust-analyzer'ın kendi işidir: tamamlaması aynı adlı ögeleri yollarıyla listeler ve seçilenin `use` satırını ekler, hızlı düzeltmesi bulunamayan bir adı içe aktarır. kompoz-lsp ikisini de olduğu gibi geçirir.

**Uyumluluk, Cargo.toml'da.** Uygulamanın `Cargo.toml` dosyası da sunucunun belgesidir. `kompoz doctor`'ın uygulamanın KompozR paketleri için bildirdiği şey yazıldığı yerde, bağımlılığın satırında (sürümü varsa sürümünün üstünde), `kompoz` kaynağıyla ve aracın sözleriyle gösterilir: uygulamanınkinden başka bir çekirdekle çalışan kütüphane (`other-core`, hata: cargo iki çekirdeği derlemeyi reddeder), çizgede iki çekirdek (`two-cores`, hata), iki sürümü birden bulunan kütüphane (`two-versions`, uyarı) ve uygulamanın çekirdeğiyle hiç birlikte derlenmemiş sürüm (`untested`, bilgi). Hızlı düzeltmeler yalnızca `Cargo.toml`'u değiştirir, yorumlarını ve düzenini korur: **Use kompoz-camera 0.3.1, the newest one tested with core 0.3.0** yeğlenen düzeltmedir, `kompoz add`'in yazacağı sürümdür; kütüphanenin sürümü daha yeni bir çekirdek içinse **Use KompozR's core 0.4.0, which kompoz-camera 0.4.0 works with** bunun yerine çekirdeği yükseltir ve onunla birlikte taşıdığı öteki kütüphaneleri adlarıyla söyler. Bir bağımlılığın her yazılışı okunur (`kompoz-camera = "0.4"`, tablo, `[dependencies.kompoz-camera]`, yeniden adlandırılmış olanın `package` alanı); `workspace = true` ile yazılan bağımlılık kendi satırında işaretlenir ve sürümünün bulunduğu yerde, çalışma alanının kök `Cargo.toml`'unda düzeltilir; `path` ya da `git` ile gelen bağımlılık yalnızca çözülmüş çizgeden bildirilir, düzeltilecek sürümü yoktur.

Bunun için hiçbir şey indirilmez, seçtiğiniz düzeltmeden başka hiçbir şey de yazılmaz. Sunucu uygulamayı cargo'nun çözdüğü biçimiyle okur (`cargo metadata --offline --locked`: kilit dosyası ve diskte zaten bulunan paketler); cargo çevrimdışı yanıt veremiyorsa (`Cargo.toml` kilit dosyasında henüz olmayan bir şeyi istiyorsa) kilit dosyasının kendisini, cargo'da bulunan `kompoz` paketinin denenmiş takımı ve matrisiyle birlikte okur ve her bağımlılığı yazıldığı gibi denetler. Uygulamanın ilk derlemesinden önce kilit dosyası yoktur: `Cargo.toml` için hiçbir şey söylenmez (nedenini sunucunun günlüğü söyler); uygulama, bir dosya her kaydedildiğinde yeniden okunur.

**Uygulamada olmayan kütüphane.** Uygulamanın kütüphaneleri arasında bulunmayan bir KompozR kütüphanesinin adı (`kompoz` bağımlılığında `features = ["material3"]` olan bir uygulamada `Icon(Icons.Filled.Add, null)`) "`Icons.Filled.Add` needs the `icons` library (feature `icons` of `kompoz`)" hatasını verir; hatanın kodu `missing-library`'dir ve `.kr` dosyasında, `kompoz!` bloğunda, şemsiyenin işaretçisinin bildirdiği Rust satırında aynıdır. Hızlı düzeltmesi **Add the `icons` library**, uygulamanın `Cargo.toml` dosyasını `kompoz add icons` ile aynı biçimde değiştirir: özellik `kompoz` bağımlılığının `features` listesine girer (bağımlılık nasıl yazılmış olursa olsun: yalnızca sürüm yazılmışsa tabloya çevrilir); KompozR'ın crate'lerine doğrudan bağlı bir uygulama ise kütüphanenin crate'lerini, öteki KompozR crate'lerinin geldiği yerden ve çekirdeğiyle uyan sürümde alır. Yorumlar ve düzen korunur. Hatanın kendisi rustc'nindir; bu yüzden `Cargo.toml` kaydedildikten sonraki ilk denetimde kalkar.

- **VS Code**: [`editors/vscode-kompozr`](../../../editors/vscode-kompozr/README.md) eklentisi: renklendirme (`kompoz!` içindeki Kotlin de), dil sunucusu (bir KompozR paketini adlandıran `Cargo.toml` da onu başlatır), kaynağın yanında önizlemeler ve `kompoz` aracının komutları (KompozR: New App, Add Library, Remove Library, Doctor, Package App).
- **RustRover ve CLion**: [`editors/jetbrains-kompozr`](../../../editors/jetbrains-kompozr/README.md) eklentisi: Kotlin için ve bir KompozR paketini adlandıran `Cargo.toml` için dil sunucusu, `.kr` renklendirmesi, KompozR Previews araç penceresi ve `kompoz` aracının eylemleri (Tools, KompozR: New App, Add Library, Remove Library, Doctor, Package App).
- **Kate**: `kompoz-lsp --kate` dil sunucusu ayarlarını (Rust kaynakları, `.kr` dosyaları ve `Cargo.toml` dosyaları için; sonuncular kendi renklendirme kipiyle, Kate'in TOML'u olan KompozR Cargo ile), bir kaynağın önizlemelerini açan bir komutu ve `kompoz` aracının komutlarını dış araçlar olarak kurar (Tools, External Tools, KompozR: New App, Add Library ve Remove Library adları seçili metinden alır; Doctor; Kate'in çalıştığı platform için Package).

VS Code ve JetBrains eklentisi açılan dosya için `kompoz-lsp`'yi tek bir kurala göre bulur ([`editors/server-lookup.json`](../../../editors/server-lookup.json), iki düzenleyicinin testlerinin çalıştırdığı durumlarla birlikte): düzenleyicinin ayarı, yoksa `KOMPOZ_LSP`, yoksa dosyanın kendi Cargo çalışma alanında (dosyanın üstünde, `Cargo.toml`'unda `[workspace]` olan en yakın dizin, yoksa paketininki) derlenmiş en yenisi, yoksa açılan projenin hedef dizinlerindeki, yoksa `PATH`'tekisi ve `~/.cargo/bin`'dekisi. Böylece projenin içine yerleşmiş bir kopyanın (içindeki bir git worktree'nin) kendi sunucusu olur ve tek başına açılan bir dosya (JetBrains'in LightEdit'i) kendi dizininden aranır. JetBrains her Cargo çalışma alanı için bir sunucu çalıştırır; VS Code pencere için bir tane.

Sunucuyu KompozR'ın kopyasında `cargo install --path editors/kompoz-lsp` ile derleyin. `kompoz check`, `cargo check`'i çalıştırır ve hatalarıyla uyarılarını, düzenleyicilerin gösterdiği gibi Kotlin yazımının kendi satırlarında verir (`kompoz-lsp --check` aracılığıyla); hata varsa 1 ile çıkar.

Sunucu düzenleyicinin ardında çalışan bir şey bırakmaz: `shutdown`'a hemen yanıt verir, ondan sonraki her isteği geri çevirir; `exit`'te (ya da düzenleyiciyle bağlantısı koptuğunda) başlattığı iki rust-analyzer'a da — arkasındakine ve gölge projeninkine — çıkmalarını söyler, ikisini birlikte bir buçuk saniye bekler, hâlâ çalışanı sonlandırır; böylece düzenleyici onu beklemekten vazgeçmeden kapanmış olur.

## Paketleme

`kompoz package <platform>`, uygulamanın `[package.metadata.kompoz]` bilgisinden (adı, kimliği, simgeleri, menü kategorileri) dağıtacağınız paketleri yapar; `--check` her paketi bir kullanıcının alacağı biçimde çalıştırır:

```bash
kompoz package linux                           # .tar.gz, AppImage, Flatpak, .deb, .rpm, bir AUR paketi
kompoz package windows                         # .zip (program, dosyaları, GPU sürücüsü olmayan bilgisayarlar için Vulkan yükleyicisi ve lavapipe, mpv ile oynatıyorsa libmpv)
kompoz package macos                           # .app, geçici (ad hoc) imzalı; .zip ve .dmg olarak
kompoz package android                         # hata ayıklama anahtarıyla imzalı bir APK (--bundle: bir .aab da; --release, --keystore)
kompoz package web                             # sayfa ve dosyaları, .zip olarak
```

Paketlenen, özelliklerinizi izler: bir uygulama yalnızca eklediği KompozR kütüphanelerini taşır. `kompoz package` kütüphaneleri uygulamanın o platform için kendi bağımlılık çizgesinden okur (`cargo tree -p my-app --target …`: Cargo.toml'unun açtığı `kompoz` özellikleri ya da doğrudan bağımlı olduğu bir kütüphane crate'i), ve her kütüphane platform parçalarını yalnızca oradaysa getirir:

- Android: Gradle modülü (`camera` ile `:kompoz-camera`, `media` ile `:kompoz-media` — AndroidX yok, Media3 yok —, `media-exoplayer` ile `:kompoz-media-exoplayer`, `media-streaming` ile akış biçimlerininkiler, `media-control` ile `:kompoz-media-session` — AndroidX yok —, `media-session-media3` ile `:kompoz-media-session-media3`, …) ve modülün bildiriminden birleştirilen izinleri ile bileşenleri (CAMERA yalnızca `camera` ile; POST_NOTIFICATIONS ve iş hizmeti yalnızca `notifications` ile). Uygulamanın `android/settings.gradle.kts` dosyası (`kompoz new --android`'in yazdığı) modülleri `cargo tree` ve `cargo metadata` çalıştırarak kendisi bulur; bu yüzden tek başına `./gradlew assembleDebug` aynı APK'yı yapar; Cargo.toml'a bir özellik eklemek modülünü bir sonraki derlemede ekler. Listeyi `android/build/kompozr-modules.txt` dosyasına yazar; `package android --check` onu kendi listesiyle karşılaştırır ve dışarıda kalan bir modülün izninin birleşik bildirimde olmadığını denetler. Kendi `android/` projesi olmayan bir uygulama, aracın aynı şablondan onun hedef dizininde her derlemede yeniden yaptığı bir projede derlenir. Paket adıyla açtığı diğer uygulamalar (`[package.metadata.kompoz.android.queries] packages`, [manifest standardı](../../reference/tr/manifest.md)), hangi uygulamaların aldığını sorduğu niyetler (`intents`) ve çağırdığı içerik sağlayıcıları (`providers`) bildiriminin `<queries>` öğesi olur ve Gradle ile de onsuz da aynı biçimde birleştirilir; `--check` APK'nın bildiriminde eksik olanı söyler.
- Gradle'sız Android: kendi Kotlin ya da Java kodu olmayan bir uygulama (etkinlikleri, `kompoz new --android`'in yazdığı gibi, içi boş olarak KompozActivity'yi genişletir) Gradle ve JDK olmadan derlenir: KompozR'ın önceden derlenmiş Android köprüleri (her modül ve kullandığı kitaplıklar, dex'e çevrilmiş olarak; `--bridges <dizin>`, `KOMPOZ_ANDROID_BRIDGES` ya da paket deposundakiler), SDK'nın aapt2'si ve aracın kendi R sınıfları, zip'i ve APK imzası (v2 ve v3). Modüller, izinler ve bileşenler Gradle'la olanlarla aynıdır; `--check` onları aynı biçimde denetler. `--gradle` Gradle ile derler; uygulamanın kendi kodu varsa ya da köprüler yoksa kendiliğinden o seçilir. Yayın derlemesi (`--release`) `--keystore`'un anahtarıyla imzalanır; parolaları `KOMPOZ_KEYSTORE_PASSWORD` ve `KOMPOZ_KEY_PASSWORD` içindedir.
- Web: kütüphanenin JavaScript'i (`[package.metadata.kompoz.web]`: medya kütüphanesinin kod çözme işçisi, WebView'unki, …) sayfanın yanında.
- Linux: .deb, .rpm ve AUR paketinin sistemden istedikleri (`media` ile GStreamer önerilir, `webview` ile WPE WebKit, `mpv` ile libmpv, `authentication` ile polkit, `privileged` ile pkexec), .tar.gz'nin, AppImage'ın ve Flatpak'ın taşıdığı önceden derlenmiş paketler (`media` ile GStreamer'ınkiler, `webview` ile WPE WebKit, `mpv` ile libmpv; kurulu oldukları yerde: aşağıda "Önceden derlenmiş parçalar") ve Flatpak'ın izinleri (`secrets` ile Secret Service, `tray` ile tepsinin D-Bus adları, `media-control` ile MPRIS adı, `haptics` ile feedbackd, `camera` ile bütün aygıtlar, `audio`, `media` ya da `mpv` ile ses sunucusu, `storage-volumes` ile sistem veri yolundaki UDisks2 ve `/run/media` ile `/media`, `file-manager-service` ile dosya yöneticisinin adı ve manifestin `linux.dbus_services` adlarından uygulamanın kimliği dışında kalan her biri). `open-with`, `wallpaper`, `wake-lock` ve `icon-theme` masaüstü portallarından geçer, bir şey istemez; `share`'in Linux'ta bir paylaşım sayfası yoktur; `privileged` ve `terminal`'in korumalı alanda bir karşılığı yoktur (orada hiçbir şey root olarak çalışmaz; ana sistemin uçbirimleri görünmez); `archive` uygulamaya verilen dosyaları okur ve yazar; hiçbir izin bir Flatpak'te `trash`, `recent-files` ya da `thumbnails`'i masaüstününkiler yapmaz (korumalı alanınkileri tutarlar: docs/limits.tr.md).
- Manifestten Linux: ayrıcalıklı yardımcılar (`linux.privileged_helpers`) ve polkit ilkeleri .deb'de ve .rpm'de (`/usr/libexec/<kimlik>/`), AUR paketinde (`/usr/lib/<kimlik>/`, Arch'ta libexec yoktur) ve .tar.gz'de (`libexec/<kimlik>/`, ilkesi `/usr/local` için yapılır); Flatpak'te ve AppImage'da yoktur (yapılırken söylenir); D-Bus hizmet dosyaları (`linux.dbus_services`) .deb'de, .rpm'de, AUR paketinde ve .tar.gz'de, Flatpak'te kendi kimliğinin adlarınınkiler, AppImage'da yok ([manifest standardı](../../reference/tr/manifest.md)).
- macOS: `camera` ile Info.plist'in `NSCameraUsageDescription` anahtarı. Windows: libmpv yalnızca `mpv` ile.

Sayaç (yalnızca çekirdek) `:kompoz`'u (çekirdeğin Android yarısı) alır, hiçbir kütüphanenin modülünü, betiğini ya da sistem paketini almaz; vitrin (`full`) hepsini alır.

Linux'ta .deb (dpkg-deb), .rpm (rpmbuild) ve AUR paketi (PKGBUILD'i ile .SRCINFO'su, Arch'ta makepkg ile yapılır) uygulamayı /usr altına kurar ve sistemden neye gerek duyduğunu söyler: Vulkan yükleyicisi, ekranın kitaplıkları, mpv ile oynatıyorsa libmpv. Her biri aracının olduğu yerde yapılır (`--deb`, `--rpm`, `--aur` onu şart koşar; `--no-deb` … dışarıda bırakır). Masaüstü girdisi uygulamanın neyi açtığını ve birkaç dosyanın ona bir kerede nasıl verildiğini ("Birlikte aç") bildirimden söyler:

```toml
[package.metadata.kompoz]
mime_types = ["image/png", "image/jpeg", "x-scheme-handler/myapp"]
opens = "uris"   # Exec=my-app %U; "files": %F (türler arasında bir şema yoksa varsayılan)
```

libmpv ile oynatan bir uygulama (`kompoz::mpv`) onu AppImage'ında ve Flatpak'ında taşır: kuruluysa aracın önceden derlenmiş `libmpv` paketini (.tar.gz'de de), değilse sisteminkini, masaüstünde olmayan gereksinimleriyle birlikte programının yanında (`lib/<paket>/mpv/`, KompozR önce onu yükler); .deb, .rpm ve AUR paketi sistemin libmpv'sine bağlıdır (bildirimdeki `mpv = true` ya da `false` programın söylediğinin yerine geçer). Lisans koşulları bazı kodekleri dışarıda bırakmayı gerektiren bir uygulama bunu bir tabloyla söyler, `mpv = { codecs_left_out = ["hevc", "vvc"] }` ([manifest standardı](../../reference/tr/manifest.md)): .tar.gz'si, AppImage'ı ve Flatpak'ı o zaman aracın `libmpv-no-hevc-vvc` paketini taşır; onun bu kodekleri ne çözdüğü ne kodladığı denetlenir ve yerine asla sistemin libmpv'si konmaz (paket kurulu değilse paketleme durur); aracın paketini sunmadığı bir küme reddedilir, `package windows` da o zaman libmpv taşımaz (onun libmpv'sinde her kodek vardır: `--no-mpv` ya da kendi derlemenizle `--mpv`). .deb, .rpm ve AUR paketi yine sistemin libmpv'sine bağlıdır; onun kodekleri dağıtımınkilerdir.

AppImage, manifest sonraki sürümlerinin nerede olduğunu AppImage belirtiminin güncelleme bilgisiyle söylediğinde kendini günceller:

```toml
[package.metadata.kompoz.linux]
appimage_update = "gh-releases-zsync|owner|repo|latest|my-app-*-linux-x86_64.AppImage.zsync"
```

`kompoz package linux` bunu AppImage'a gömer ve yanına `my-app-<sürüm>-linux-x86_64.AppImage.zsync` dosyasını yazar (appimagetool'un kendi zsyncmake'i: kurulacak bir şey yok). İkisini de sürümde yayımlayın; AppImageUpdate ve AppImage başlatıcıları yalnızca değişen blokları indirir. `zsync|<URL>` ve `pling-v1-zsync|<kimlik>|<dosya>` biçimleri de alınır; bilinen bir biçimde olmayan değer manifest okunurken reddedilir, AppImage'ın `.zsync` dosyasına uymayan bir dosya kalıbı (başka bir mimarininki) de daha hiçbir şey derlenmeden. AppImage'ın değeri taşıdığı ve `.zsync` dosyasının onun olduğu denetlenir (`--check` ile SHA-1'i de). KompozR'ın vitrin uygulaması bu anahtarı kullanır, sürümü de `.zsync` dosyasını ekler.

`appimage_update` yoksa, manifesti kendini güncellediği sürümleri adlandıran bir uygulamanınki türetilir: `[package.metadata.kompoz.updates] github = "owner/repo"`, `gh-releases-zsync|owner|repo|latest|my-app-*-linux-<mimari>.AppImage.zsync` verir (`prereleases = true` ile `latest-all`); böylece AppImage, uygulamanın kendi güncelleyicisiyle aynı sürümlerden güncellenir.

.tar.gz kurduklarını `lib/my-app/kompoz-installed-files.txt` dosyasında listeler: kopyalandığı önekten (`~/.local`, `/usr/local`) göreli her dosya ve bağlantı. Güncelleyici tar kurulumunu bu listeye göre değiştirir, eski sürümde olup yenisinde olmayanları siler; README'si uygulamanın buna göre kaldırılacağını söyler; `--check` listeyi sistemin tar'ının açtıklarıyla karşılaştırır.

Her `kompoz package` çıktı klasörüne ayrıca `SHA256SUMS` yazar (`sha256sum`'ın biçimi). Liste birleştirilir: bu çalıştırmanın yaptığı dosyaların satırları değiştirilir ya da eklenir, öteki satırlar dosyaları durdukça kalır; böylece birkaç platformun aynı klasöre yapılan çalıştırmaları tek bir liste olur. Güncelleyici bir sürümün dosyasını ancak `SHA256SUMS` onu doğru özetle listeliyorsa kurar; manifestte bir açık anahtar varsa ayrıca `SHA256SUMS.sig` onunla doğrulanmalıdır:

```toml
[package.metadata.kompoz.updates]
github = "owner/repo"
public_key = "RWQ…"   # `kompoz keys generate`'in yazdırdığı
```

```bash
kompoz keys generate release.sec              # gizli anahtar (kip 0600; depoya girmez) ve release.pub
KOMPOZ_SIGNING_KEY="$(cat release.sec)" kompoz package linux   # SHA256SUMS ve SHA256SUMS.sig
kompoz release sign dist                       # dist/'teki her dosya için SHA256SUMS baştan, imzalı (sürüm işinin)
kompoz release verify dist                     # sürüm, güncelleyicinin denetlediği gibi denetlenir
```

İmza OpenBSD signify'ınkidir (Ed25519, kompoz-crypto ile: `signify -V -p release.pub -m SHA256SUMS` de denetler), gizli anahtar da signify'ın şifresiz anahtarıdır (`signify -G -n` de böyle bir anahtar yapar). CI anahtar dosyasının metnini bir gizli değişkende tutar ve `KOMPOZ_SIGNING_KEY` olarak verir. Anahtarın açık yarısı manifestteki `public_key` olmalıdır; manifestinde anahtar olmayan bir uygulama için anahtar verilmesi hatadır, çünkü güncelleyicisi imzayı hiç denetlemezdi. Manifestte anahtar var ama gizli anahtar yoksa `kompoz package` listeyi imzasız yazar ve güncelleyicinin sürümü reddedeceği uyarısını verir, `kompoz release sign` ise hata verir. Paketleri birkaç işte yapılan bir sürüm, `kompoz release sign`'ı sürüm işinde, toplanan dosyalar üzerinde çalıştırır. `kompoz release verify`, `--public-key <anahtar ya da .pub dosyası>` alır; verilmezse uygulamanın kendi anahtarını kullanır.

Windows'ta libmpv yoktur; bu yüzden klasörü (`kompoz windows-dist`) ve zip'i (`package windows`) programın yanında, Windows'un onu yüklediği yerde, bir libmpv taşır. Hiçbir şey indirilmez: `--mpv <libmpv-2.dll ya da onu tutan klasör>` (ya da `KOMPOZ_MPV_WINDOWS`) ile verilir; shinchiro'nun [mpv-winbuild-cmake sürümlerinden](https://github.com/shinchiro/mpv-winbuild-cmake/releases) (`mpv-dev-x86_64-<tarih>-git-<commit>.7z`, açılmış: `libmpv-2.dll`); ya da aracın Windows için `libmpv` paketini kurun (`kompoz packages install libmpv --target x86_64-pc-windows-msvc`): ikisi de verilmediğinde o taşınır. mpv ile oynatan bir uygulama o olmadan reddedilir ve nereden alınacağı söylenir; `--no-mpv` onsuz bir paket yapar (mpv oynatıcısı o zaman mpv'nin orada olmadığını söyler). İkisinin lisansı ayrıdır: shinchiro'nun derlemesi GPL altındadır (sürüm 2 ya da sonrası: mpv'nin ve FFmpeg'in GPL parçaları) ve bildirimi onunla birlikte taşınır (`licenses/mpv/libmpv.txt`, kaynağını adlandırır): paketi başkasına veren, libmpv'yi GPL altında vermiş olur. Aracın paketi mpv'nin kendi LGPL derlemesidir (LGPL sürüm 3 ya da sonrası), paketin kendi lisans dosyalarıyla taşınır.

MinGW için (`x86_64-pc-windows-gnu`, Linux'tan çapraz derleme) derlenen ve C++ ile yazılmış bir bağımlılığı olan bir program — derleme betiğinin C++ olarak derlediği ya da CMake ile kurduğu bir bağımlılık — MinGW'nin C++ çalışma zamanını, `libstdc++-6.dll`'i (ve onun gerektirdiği DLL'leri) içe aktarırdı; Windows'ta bunlar yoktur ve `kompoz windows-dist` böyle bir programı reddeder. Bunun yerine uygulamanın derleme betiği o çalışma zamanını programın içine bağlar: `kompoz_platform::build::windows_resources` (`kompoz new`'un yaptığı her uygulama onu çağırır) araç zincirinin statik `libstdc++.a`'sının bir kopyasını bağlayıcının önce baktığı yere koyar; onu hedef için MinGW-w64'ün `g++`'ı (ya da cc-rs'in okuduğu `CXX`) bulur. Program o zaman MinGW'nin hiçbir DLL'ini içe aktarmaz; libstdc++'ın lisansı (GCC Runtime Library Exception'lı GPL) buna her lisanstan bir program için izin verir. MSVC derlemeleri C çalışma zamanını zaten içlerine bağlar (`+crt-static`).

Paketler dağıtımların denetleyicilerinin istediği gibi yapılır: program sembol tablosundan arındırılır (iyileştirilmiş bir derlemenin; `--profile dev` derlemesininki derlendiği gibi kalır), kılavuz sayfası, .deb'in Debian telif dosyası ile değişiklik günlüğü, .rpm'in grubu ile değişiklik günlüğü. Bakımcıları bildirimdeki `maintainer = "Ad <posta@example.com>"`'dır (yoksa crate'in adresi olan ilk yazarı): Debian'ın araçları bir adres ister. lintian ve rpmlint kuruluysa `--check` onları .deb (lintian'ın Debian profili) ve .rpm üzerinde çalıştırır, hataları denetimi başarısız kılar; işaretledikleri şeylerden hata değil seçim olanlar paketlerin kendisinde söylenir (.deb'in lintian istisnaları, .rpm'in spec'inin yanındaki rpmlint süzgeçleri).

Hiçbir paket bir geliştiricinin kimliğiyle imzalanmaz (yukarıdaki imza, uygulamanın güncelleyicisi için sürümün özetlerinindir): bir mağazada yayımlamadan önce kendi kimliğinizle imzalayın.

## Araç takımı: `kompoz doctor`

`kompoz doctor` her platformun neye gerek duyduğunu ve bu bilgisayarda bunların hangisinin olduğunu söyler: Rust ve hedefleri, Android SDK, NDK ve cargo-ndk, webin gecelik (nightly) araç takımı ve tarayıcıları, Windows'un çapraz bağlayıcısı ve yazılım Vulkan'ı, Linux paketleme araçları, macOS'un araçları, `kompoz-lsp` ve kurulu önceden derlenmiş paketler. Bir uygulamanın klasöründe, uygulamanın KompozR paketlerinin birbiriyle uyup uymadığını da söyler (her biri `[package.metadata.kompoz]` bilgisinde hangi çekirdeklerle çalıştığını söyler). Eksik her parça onu neyin kurduğunu söyler: `--install <parça>` (`kompoz doctor --install android`) ve `--update` çalıştıracakları komutları gösterir ve onları ancak siz evet dedikten sonra çalıştırır (`--yes` bunu önceden söyler); bir sistem paket yöneticisi isteyen şey söylenir, çalıştırılmaz. `--sysinfo` bir hata bildiriminin istediklerini yazar: sistem, işlemcisi ve belleği, her GPU ile sürücüsü ve Vulkan sürümü, ekran, sistemdeki medya motorları, araç takımı ve bir uygulamanın klasöründe uygulamanın KompozR'ı ile bağladığı KompozR kütüphaneleri (`--sysinfo --run` uygulamayı ekransız çalıştırıp onun kendi `KOMPOZ_INFO=1` bloğunu da ekler). `--json` düzenleyiciler ve betikler içindir.

## Lisanslar: `kompoz licenses`

`kompoz licenses`, uygulamanın taşıdığı her şeyin lisanslarını, uygulamanın o hedef için kendi bağımlılık çizgesinden sayar (`--target <üçlü>` ya da `--platform <platform>`): programa derlenen her crate lisansı ve lisans dosyalarıyla, aralarındaki patent lisansları (PATENTS dosyaları, ayrı tutularak), KompozR'ın LICENSE ve NOTICE dosyaları, paketlerinin taşıdığı ya da sistemden istediği sistem kitaplıkları ve önceden derlenmiş paketler. `--out <klasör>` bir paketin taşıdığı klasörü yazar (`THIRD-PARTY.txt` ve metinler); `--json` onu bir uygulamanın lisanslar ekranının okuduğu biçimde verir.

## Önceden derlenmiş parçalar: `kompoz packages`

Bazı kütüphaneler bir platformda olmayan, Rust olmayan parçalara gerek duyar: Linux'ta `media` için GStreamer, WebView için WPE WebKit, `mpv` için libmpv, Windows için Mesa'nın lavapipe'ı ve Vulkan yükleyicisi. Araç onları kendi paket deposundan (GitHub sürümleri, ya da `--repository <klasör>` ile bir klasör) size özel bir saklama yerine kurar (`KOMPOZ_PACKAGES_HOME`, yoksa veri klasörünüzdeki `kompoz/packages`); her biri açılmadan önce SHA-256'sıyla denetlenir. `kompoz package` ve `kompoz dev` onları oradan alır. Siz istemedikçe hiçbir şey indirilmez.

```bash
kompoz packages list --available                # deponun içindekiler
kompoz packages install gstreamer-core          # bu bilgisayar için (--target <üçlü>: başkası için)
kompoz packages update
kompoz packages remove gstreamer-core
```

Neler var ve hangi kütüphane ister (`kompoz add <kütüphane>` onları adlandırır ve bir şey indirmeden önce sorar):

| Paket | Ne için | Hedefler |
|---|---|---|
| `gstreamer-core`, `gstreamer-base`, `gstreamer-good` | Linux'ta `media` | x86_64, aarch64 ve ARMv7 Linux |
| `gstreamer-bad`, `gstreamer-libav` | WPE WebKit'in oynatırken kullandıkları; adıyla kurulunca `media` için H.264, H.265 ve AAC | aynıları |
| `wpewebkit` | Linux'ta `webview` (beş GStreamer paketini de getirir) | aynıları |
| `libmpv` | Linux'ta ve Windows'ta `mpv` | x86_64 ve aarch64 Linux; x86_64 ve ARM64 Windows |
| `libmpv-no-hevc-vvc` | bildirimde `mpv = { codecs_left_out = ["hevc", "vvc"] }` olan `mpv` (henüz deponun sürümünde yok) | x86_64 ve aarch64 Linux |
| `lavapipe`, `vulkan-loader` | her uygulamanın Windows paketi (GPU sürücüsü olmayan bir bilgisayarda çizim) | x86_64 Windows |
| `kompozr-android-bridges` | Gradle'sız Android derlemesi | her Android hedefi |

- `kompoz dev` uygulamayı, kütüphanelerinin gerek duyduğu kurulu paketlerle çalıştırır; `kompoz package linux` onları .tar.gz'ye, AppImage'a ve Flatpak'a koyar (`lib/<paket>/packages/<ad>/`, lisansları `share/licenses/<paket>/packages/` içinde), yanlarına da programı onlarla başlatan bir başlatıcıyı `bin/<program>` olarak (AppImage'ın AppRun'ı). Böyle başlatılan bir uygulama yalnızca paketlerin GStreamer eklentilerini görür, sisteminkileri görmez. .deb, .rpm ve AUR paketi aynı parçaları sistemden ister. Kurulu olmayan bir paket söylenir, uygulama sisteminkini kullanır.
- `kompoz package windows` `lavapipe`, `vulkan-loader` ve `libmpv`'yi saklama yerinden alır, `kompoz package android` köprüleri; `kompoz doctor` ve `kompoz licenses` nelerin kurulu olduğunu söyler.
- `--repository <klasör>` (ya da `KOMPOZ_PACKAGES`) sürümler yerine bir klasörden kurar: çevrimdışıyken, ya da kendi paketleriniz için. `kompoz packages archive` bir klasörden bir arşiv ve dizin girdisini yapar.
- macOS için hiçbiri yoktur (motorları sistemindir; libmpv Homebrew'unkidir). Her paketin dışarıda bıraktıkları [sınırlar](../../limits.tr.md)'dadır.

## Ölçüm ve betikler

- `KOMPOZ_PROFILE=1`: kare süresinin nereye gittiği (her yavaş kare yazılır: giriş, oluşturma, yerleşim, çizim, GPU).
- `KOMPOZ_TRACE=1`: her yeniden oluşturmada neyin çalıştığı.
- `KOMPOZ_FRAME_TIMES=1`: her karenin evreleri bir satırda (`frame-times`: oluşturma, bekleme, kayıt, çizim, sunum …). Bununla ya da `KOMPOZ_PROFILE=1` ile evrelerin içindeki parçalar da ölçülür: uygulama başlarken bir `start-parts` satırı, parçası olan her kareden sonra bir `frame-parts` satırı, ms ve kaç kez olarak — `window`, `device` (GPU aygıtının kurulması), `font-scan` (sistemin yazı tiplerinin listelenmesi ya da önceden taranmalarının beklenmesi), `font-scan-ahead` (uygulama başlarken yazı tiplerinin kendi iş parçacığında önceden taranması), `font-files`, `font-match`, `text-layout`, `shaping`, `segmenting` (satır kırma), `glyphs`, `hinter`, `path-split`, `pipelines` (karenin içinde kurulan), `pipeline-wait`, `pipelines-ahead` (karelerin yanında, kendi iş parçacıklarında kurulan). Bir başkasının içindeki parça (glif içinde ipuçlayıcı, metin yerleşimi içinde şekillendirme) ikisinde de sayılır.
- `KOMPOZ_INFO=1`: uygulama başlarken tek bir blok, bir hata raporunun istediği satırlar — KompozR'ın sürümü ve sistem, GPU (arka uç, bağdaştırıcı ve onları neyin seçtiği), pencere sistemi (Wayland ya da X11 ve masaüstü, Win32, AppKit, Android, tarayıcı), medya motoru (`media` kütüphanesininki ya da hiçbiri), kayıtlı kütüphaneler ve yüklenmiş dinamik kütüphaneler. `kompoz doctor --sysinfo` makinenin tarafını uygulama çalıştırmadan verir.
- `KOMPOZ_HEADLESS=1`: ekransız uygulama; `KOMPOZ_SCRIPT="wait 30; click 70 70; shot a.png; quit"` onu yönetir, ekransız platformda da gerçek platformlarda da (`key F11`, `key Ctrl+S`: tuş adları büyük ya da küçük harfle; `wheel x y dx dy` tekerleği yana ve yukarı çevirir; komutunun biçimine uymayan bir satır, biçimi söyleyen bir hata olarak günlüğe yazılır, 12. bölüm). `KOMPOZ_HEADLESS_SCREEN=GxY` onun ekranıdır (tam ekran bir pencerenin kapladığı); `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<grup>` tek örnek bir uygulamanın o gruptaki ekransız çalıştırmalarının birbirini bulmasını sağlar (12. bölüm).
- `KOMPOZ_STATE_FILE=<dosya>`: uygulamanın kaydedilen durumu kapanırken oraya yazılır, açılırken geri okunur.
