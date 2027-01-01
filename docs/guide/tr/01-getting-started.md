# 1. Başlarken

## Kurulum

KompozR, Rust'ın kararlı araç takımını (Rust 1.95 ya da daha yenisi: en düşük sürümü, MSRV; yalnızca bir ara sürümle yükseltilir) ve derlediğiniz her platformun kendi parçalarını ister: Linux'ta ve Windows'ta Vulkan yükleyicisi, macOS'ta Xcode'un komut satırı araçları, Android için Android SDK ve NDK, web için `rust-src` ile birlikte gecelik (nightly) araç takımı. Kurulum betikleri neyin olduğuna bakar, eksikleri her adımdan önce sorarak kurar; yönetici yetkisi isteyen komutu olduğu gibi yazar ve ancak siz evet dedikten sonra çalıştırır:

```bash
scripts/install.sh --check      # Linux ve macOS: yalnızca neyin olup neyin eksik olduğunu söyler
scripts/install.sh my-app       # eksikleri kurar, sonra my-app adlı yeni bir uygulama yapar
```

```powershell
scripts\install.ps1 -Check      # Windows
```

İletileri, sisteminizin diline göre İngilizce ya da Türkçedir.

Ardından KompozR'ın komut satırı aracı `kompoz`, kendi deposundan ([kompoz-tool](https://github.com/kasimtmc/kompoz-tool)): yeni uygulamalar yapar, onlara kütüphane ekler, onları çalıştırır, önizler ve paketler; bilgisayarınızda her platform için neyin eksik olduğunu da söyler. Kurulum betikleri onu KompozR'ın sabitlediği sürümde kurar (bir KompozR kopyasında `cargo xtask tool install` da aynısını yapar); elle:

```bash
cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool   # crates.io'ya çıkınca: cargo install kompoz-tool
kompoz doctor                   # her platformun istedikleri: neyin olup neyin eksik olduğu
```

## Yeni bir uygulama

```bash
kompoz new my-app                    # arayüzü Kotlin yazımıyla (src/app.kr)
kompoz new my-app --rust             # arayüzü Rust ile (src/lib.rs)
kompoz new my-app --android --web    # Android projesi ve web sayfasıyla birlikte
```

Uygulama bulunduğunuz klasörde, ya da `--path <klasör>` ile verilen klasörde, kendi çalışma alanı olarak yapılır. KompozR'ı `--framework`'ün söylediği yerden alır: `git` (KompozR'ın deposu, aracın bildiği sürüm etiketinde: KompozR crates.io'ya çıkana dek varsayılan budur; `git:<adres>#tag=…`, `#branch=…` ya da `#rev=…` başkasını adlandırır), `path:<kopya>` (sizin bir KompozR kopyanız) ya da `crates-io[:<sürüm>]`.

Yeni paket; bildirim dosyasını (`[package.metadata.kompoz]` ile: uygulamanın adı, kimliği, simgeleri, paketlerin onun için söyledikleri), simgelerini, Windows kaynaklarını ve tıklamaları sayan bir arayüzü içerir. `cargo run` ile çalışır; ekran yoksa `KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT="wait 30; shot shot.png; quit" cargo run` onu bir PNG'ye çizer.

## Özellikler: çekirdek ve kütüphaneler

`kompoz` tek başına KompozR'ın çekirdeğidir: çalışma zamanı, arayüz, foundation, grafikler, metin, animasyon, yaşam döngüsü ve gezinme olayları, platform, GPU çizicisi ve makrolar (Kotlin yazımı da onlarla). KompozR'ın her kütüphanesi `kompoz`'un bir özelliğidir: uygulama kullandıklarını açar, başka hiçbir şey derlenmez, bağlanmaz, paketlenmez:

```toml
[dependencies]
kompoz = { git = "https://github.com/kasimtmc/KompozR", features = ["material3", "icons", "navigation"] }
```

`kompoz add` onları sizin için açar: `kompoz add navigation icons` özellikleri `kompoz`'un `features` listesine, bildirim dosyasının yorumlarını ve düzenini koruyarak yazar; uygulamanın ardından çözülen KompozR paketlerinin birbiriyle uyduğunu denetler; onlarla hangi Android modüllerinin ve izinlerinin geldiğini söyler; bir kütüphanenin bu bilgisayarda istediği önceden derlenmiş parçaları indirmeyi önerir (örneğin Linux'ta `media` için GStreamer). `kompoz remove navigation` birini yeniden çıkarır (13. bölüm).

KompozR'ın deposunda çekirdeğin paketleri `crates/core/`, kütüphanelerinki `crates/libs/` altındadır (tek çalışma alanı); `archive` kütüphanesinin paketi `kompoz-archive`, KompozR'ın kendi araçları da onu kullandığından `crates/core/` altındadır.

`full` bütün kütüphaneleri açar (KompozR'ın vitrin uygulaması ve bu kılavuzun örnekleri onu kullanır). `kompoz new`, şablonu Material 3 kullandığı için uygulamayı `material3` ile yapar. Bir kütüphanenin özelliği, kütüphanenin üstüne kurulduğu kütüphaneleri de açar (`qr`, `camera`'yı; `media`, `video`'yu ve `audio`'yu açar); bir özelliği açmak yalnızca ad ekler: kullandığınız bir ad, başka neyi açarsanız açın aynı ögeyi anlatır. Özelliği kapalı bir kütüphanenin adı, hangi özelliğin açılacağını söyleyen bir hatadır: Kotlin yazımında "`Surface` needs the `material3` library (feature `material3` of `kompoz`)"; Rust'ta ön yüklemenin adı, kullanımdan kaldırma notu aynısını söyleyen bir yer tutucudur, bir modülün ya da bir simgenin yolu ise bulunamaz (`Icons` temalarının modülleri, simgelerinin hangi özellikte olduğunu söyler).

| Özellik | Getirdiği | Alt özellikleri ve açtıkları |
|---|---|---|
| `material3` | Material 3: bileşenleri, teması, yazı biçimleri ve dalgalanma efekti | `material-ripple`'ı açar |
| `material-ripple` | Material'ın dalgalanma efekti (`kompoz::material_ripple`) | |
| `material3-adaptive` | Material 3 Adaptive: pencere boyut sınıfları, liste-ayrıntı ve destek bölmeleri, gezinme takımı | `material3`'ü açar |
| `icons` | Material simgeleri: çekirdek takım, dolgulu (`Icons.Filled`, `Icons.Default`, `Icons.AutoMirrored.Filled`) | `icons-filled`, `icons-outlined`, `icons-rounded`, `icons-sharp`, `icons-twotone`: temanın bütün simgeleri (genişletilmiş takımınkiler de); her biri `icons`'u açar |
| `navigation` | Gezinme: `NavHost`, `NavController`, rotalar | |
| `navigation3` | Navigation 3 | |
| `resources` | Kaynaklar: `Res`'in dizgileri, çizimleri ve yazı tipleri; canlandırılmış vektörler | `updater` ile güncellemenin durumu sözcüklerle (`appUpdateStatus`) |
| `coil` | Coil'in `AsyncImage`'ı | |
| `vico` | Vico'nun grafikleri | `material3`'ü açar |
| `markdown` | Markdown çizimi | `coil`'i, `material3`'ü açar |
| `richtext` | Zengin metin düzenleyicisi | `markdown`'ı, `material3`'ü açar |
| `chiptextfield` | `ChipTextField` | `material3`'ü, `icons`'u açar |
| `placeholder` | Yer tutucular | `material3`'ü açar |
| `shimmer` | Parıltı efekti | |
| `sonner` | Bildirim baloncukları (compose-sonner) | `material3`'ü, `icons`'u açar |
| `unstyled` | Compose Unstyled | |
| `reorderable` | Yeniden sıralanabilir listeler ve ızgaralar | |
| `splitpane` | `SplitPane` | `material3`'ü açar |
| `jewel` | Jewel'in `LazyTree`'si | `material3`'ü, `icons`'u açar |
| `datatable` | Veri tabloları | `material3`'ü, `icons`'u açar |
| `zoomable` | Yakınlaştırma (telephoto'nunki) | |
| `ratingbar` | Puanlama çubukları | |
| `kotstep` | KotStep'in adım göstergeleri | `material3`'ü, `icons`'u açar |
| `fluent` | Fluent'in `BreadcrumbBar`'ı | `material3`'ü, `icons`'u açar |
| `colorpicker` | Renk seçiciler | |
| `qr` | QR kodları ve QR tarayıcısı | `camera`'yı, `material3`'ü, `icons`'u açar |
| `scaling` | Yumuşak ölçekleme | `material3`'ü, `material3-adaptive`'i, `icons`'u açar |
| `motion` | KompozR'ın hareket bileşenleri | `material3`'ü açar |
| `webview` | WebView | `json`'ı açar |
| `filekit` | FileKit: dosya pencereleri, `PlatformFile` | `mime`'ı açar |
| `mime` | Dosyaların MIME türleri: Android'in `MimeTypeMap`'i, ada ve dosyanın ilk baytlarına göre tahmin, bir türün üst türleri | `mime-shared-mime-info`: Linux'ta masaüstünün paylaşılan MIME veritabanı önce yanıtlar; `mime`'ı açar |
| `file-icons` | Bir MIME türünün, bir adın ya da bir dosyanın baytlarının dosya türü (`FileType`) ve onun Material simgesi | `mime`'ı ve `icons`'ı açar; her `icons-<tema>` o temanın simgelerini ekler |
| `open-with` | "Birlikte aç": bir dosyayı ya da türü açan uygulamalar, biriyle açmak, sistemin seçicisi, varsayılan uygulama | `mime`'ı açar |
| `share` | Dosyaları ve metinleri sistemin paylaşım sayfasına vermek (Android, Windows, macOS) | `mime`'ı açar |
| `trash` | Çöp kutusu: dosyaları oraya taşımak, listelemek, geri yüklemek, kalıcı olarak silmek | |
| `recent-files` | Masaüstünün paylaştığı son kullanılan dosyalar listesi (Android'de uygulamanın kendi listesi) | `mime`'ı açar |
| `file-permissions` | Dosyaların kiplerini ve sahiplerini okumak ve değiştirmek (bir klasörün ağacı, ilerlemesiyle) | |
| `file-links` | Her yerde sembolik bağlantılar; Windows'un bağlantı noktaları (junction) ve `.lnk` kısayolları | |
| `shortcuts` | Başlatıcıya ya da masaüstüne iğnelenen bir kısayol (Android, Linux, Windows) | `file-links`'i açar |
| `thumbnails` | Linux masaüstlerinin paylaşılan küçük resim önbelleği | |
| `icon-theme` | Linux'ta masaüstünün simge teması; Linux'ta, Windows'ta ve macOS'ta bir dosyanın ya da türün simgesi | `mime`'ı açar; `open-with` ile bir uygulamanın temadaki simgesi (`AppIcon::resolved`) |
| `archive` | Arşivler: zip, tar, `.tar.gz` / `.tar.xz` / `.tar.zst`, `.gz`, `.xz`, `.zst` listelemek, açmak ve yapmak | `archive-zip`, `archive-tar`, `archive-gz`, `archive-xz`, `archive-zst`: her biçim (özelliği olmadan hiçbiri yoktur); `archive-write`: yazıcılar; her biri `archive`'ı açar |
| `privileged` | Uygulamanın bir yardımcısını polkit ile root olarak çalıştırmak (Linux) | |
| `file-manager-service` | D-Bus üzerinden masaüstünün dosya yöneticisi olan uygulama (`org.freedesktop.FileManager1`, Linux) | |
| `terminal` | Bir klasörde açılan uçbirim (Linux, Windows, macOS) | |
| `wallpaper` | Masaüstünün ya da kilit ekranının duvar kâğıdını ayarlamak | |
| `wake-lock` | Aygıtı uyanık tutmak | |
| `textviewer` | Büyük bir metin ya da kod dosyasını görüntüleme: parça parça okuma, satır numaraları, sözdizimi renkleri, arama | `material3`'ü açar |
| `pdf` | PDF sayfalarını çizme: Android'in `PdfRenderer` API'si, masaüstlerinde çalışma anında yüklenen PDFium ya da Poppler (web'de yok) | |
| `audio-tags` | Bir müzik dosyasının etiketlerini okuma ve yazma (FLAC, MP3, MP4, Ogg Vorbis ve Opus, WAV, AIFF, WavPack, Monkey's Audio, DSF, DSDIFF; CAF'ınkiler yalnızca okunur): alanlar, ReplayGain, kapaklar, öbür her etiket ham olarak | |
| `hyphenation-patterns` | `Hyphens.Auto` için heceleme örüntüleri: Android'in dilleri ve hyph-utf8'in izin veren lisanslı diğer dilleri, her platformda aynı (her dil kompoz-hyphenation-patterns paketinin bir özelliği) | |
| `preview` | Önizlemeler (`#[preview]`, `@Preview`) | |
| `video` | Video kareleri ve çizimleri | |
| `mpv` | Pencerede mpv (libmpv çalışma zamanında yüklenir) | `video`'yu açar |
| `media` | Her platformun kendi motoru üzerindeki ortam motoru (Android'de KompozR'ın MediaCodec üzerindeki kendi motoru: AndroidX yok, Media3 yok), oynatıcı, ses oynatıcısı, efektler, dönüştürücü; `filekit` ile oynatıcının `open_file(PlatformFile)`'ı | `video`'yu, `audio`'yu açar |
| `media-codecs-av1`, `-vpx`, `-theora`, `-opus`, `-vorbis`, `-flac`, `-mp3`, `-alac`, `-wavpack`, `-ape`, `-dsd` | KompozR'ın kendi çözücüleri, her kodek ailesi kendi başına bir kütüphane (AV1; VP8 ve VP9; Theora; Opus; Vorbis; FLAC; MPEG sesi; ALAC; WavPack; Monkey's Audio; DSD): platformun çözücüsü olmayan yerde oynatıcı o kodeği kendisi çözer (AV1'in çevirici dilindeki kodu x86'da nasm ile, Arm'da C derleyicisinin çeviricisiyle derlenir; bunlar yoksa AV1 yalnızca Rust koduyla derlenir, daha yavaş çalışır) | `media-codecs` hepsi; her biri `media`'yı açar |
| `audio-spectrum` | Bir oynatıcının çaldığı sesin spektrumu, kare kare: logaritmik aralıklı bantlar, düzey, vuruşlar, FFT, dalga biçimi | `media`'yı açar |
| `media-exoplayer` | Android'in ortam motoru olarak Media3'ün ExoPlayer'ı: uyarlamalı akışlar, çevrimdışı indirmeler, disk önbelleği (başka yerde bir şey yapmaz) | `media`'yı açar |
| `media-streaming` | HLS, MPEG-DASH, Smooth Streaming | `media`'yı, `media-exoplayer`'ı açar |
| `media-control` | Sistemin ortam denetimleri, bir oynatmanın ortam oturumu (Android'de Android'in kendi `MediaSession`'ı: AndroidX'siz) | `media-session-media3`: Android'de Media3'ün oturumu ve gezilebilir kitaplığı (Android Auto, Wear OS); `media-exoplayer` onu `media-control` ile getirir; `media-control`'ü açar. `media-control` `media`'yı açar |
| `secrets` | Gizli bilgi deposu | |
| `folder-watch` | Klasörleri izlemek | |
| `storage-volumes` | Depolama birimleri: listelemek, bağlamak, ayırmak, çıkarmak ve kilidini açmak | |
| `broadcast` | Android'in yayın alıcıları: ekrandayken uygulamanın durumundan yanıtlanan sıralı bir yayın (masaüstlerinde ve web'de bir şey yapmaz) | `intent`'i açar |
| `intent` | Android'in `Intent`'i: başka bir uygulamanın etkinliğini başlatmak ya da başlatmadan çözmek (masaüstlerinde ve web'de bir şey yapmaz) | |
| `installer` | Android'in PackageInstaller'ıyla bir APK kurmak | |
| `apk` | Bir APK'nın paket adı, etiketi, sürümü, izinleri ve simgesi (Android); `installer` ile `install_apk` | |
| `content-picker` | Başka uygulamaların dosya isteklerini yanıtlayan uygulama (`GET_CONTENT`, `OPEN_DOCUMENT`, Android) | |
| `datastore` | Dosyalarda tutulan uygulama ayarları ve verileri: Jetpack DataStore (Preferences DataStore, türlü bir `DataStore<T>`) | `datastore-serde`: serde türleri için JSON dönüştürücüsü; `datastore`'u açar. `http` ile onun `PersistentCookiesStorage`'ı |
| `http` | Ktor'un HTTP istemcisi: eklentileri, çerezler ve kimlik doğrulama, WebSocket'ler, sunucunun gönderdiği olaylar (16. bölüm) | `json`'ı açar |
| `updater` | Uygulamanın kendini GitHub sürümlerinden güncellemesi (17. bölüm; `material3` ile `AppUpdateCard`) | `installer`'ı, `http`'yi, `json`'ı, `datastore`'u, `archive`'ı açar |
| `json` | JSON: kotlinx.serialization.json'un ögeleri ve türlü dönüştürmesi (`#[derive(Serializable)]`, `Json.encodeToString`), `json_of!` | `json-serde`: bir ögeyi serde değerine ve geri çevirme; `json`'ı açar |
| `authentication` | Kimlik doğrulama istemi | |
| `haptics` | Dokunsal geri bildirim | |
| `camera` | Kamera | |
| `single-instance` | Tek kopya | |
| `notifications` | Uygulamanın bildirimleri ve uzun işleri | |
| `tray` | Masaüstünün tepsi simgeleri, menüleri ve bildirimleri (Linux, Windows, macOS) | `notifications`'ı açar |
| `audio` | Yazıldıkça çalan ses: Android'in `AudioTrack`'i, `AudioFormat`'ı, `AudioAttributes`'ı; çıkış aygıtları (`AudioManager`, `AudioDeviceInfo`), yüksek çözünürlüklü ve bit-perfect çıkış | |
| `wallpaper-color-scheme` | Duvar kâğıdının renkleri; Material 3'ün `wallpaperLightColorScheme` ve `wallpaperDarkColorScheme`'u onları okur (Android, Linux, Windows) | |
| `pip` | Resim içinde resim: Android'in sistem penceresi, masaüstünün küçük penceresi, tarayıcınınki | |
| `gles` | Eski donanım ve WebGPU'su olmayan tarayıcılar için OpenGL ES 3 / WebGL 2 GPU arka ucu (Linux, Android, web) | |
| `window-frame` | Masaüstünün istediği yerde pencerenin kendi çerçevesi (`Window(ownFrame = true)`, Yurt masaüstününki): başlık şeridi, `WindowTitleBar`, ve kenarı | |
| `test` | Test kuralı, `kompoz::test` (bir geliştirme bağımlılığının özelliği) | |
| `full` | Yukarıdaki bütün kütüphaneler (`test` değil) | |

KompozR'ın CI'ı çekirdeği tek başına, her özelliği tek başına, önemli birleşimleri ve `full`'u denetler (`cargo xtask features`).

[Katalog](../../catalog.tr.md) çekirdeğin paketlerini ve bütün kütüphaneleri sayar: her kütüphanenin özelliğini, paketlerini, Rust yollarını ve Kotlin paketlerini, Compose'da ya da AndroidX'te karşılığını, açtığı özellikleri, ön yüklemenin (`prelude`) adlarını getirip getirmediğini, alt modüllerini, Android modülünü ve izinlerini, yüklediği sistem kütüphanelerini ve bu rehberde onu anlatan bölümü.

## Adları almak

Her paket Rust'ta `kompoz`'un bir modülüdür (`kompoz-material3`, sözcükleri `_` ile birleşerek `kompoz::material3`'tür), Kotlin'de bir pakettir (`dev.kompozr.material3`, sözcükleri `.` ile birleşerek): Rust dosyası adları `use` ile, Kotlin dosyası `import` ile alır, bir Compose dosyasının yaptığı gibi.

**Ön yükleme.** `use kompoz::prelude::*` bir uygulamanın yazarken kullandıklarını getirir: çekirdeğin adlarını (çalışma zamanı, eşyordamlar, animasyon, grafikler, metin, arayüz çekirdeği, foundation, yaşam döngüleri, gezinme olayları, `App`, Kotlin yazımının makroları) ve özelliklerinizin açtığı her kütüphanenin ön yüklemesini — `material3` ile Material 3'ünkini (`kompoz::material3::prelude`: `MaterialTheme`, `Text`, `Button`, `PullToRefreshBox`, karuseller, …), `navigation` ile gezinmeninkini, ve öteki kütüphanelerinkini. İki paketin aynı adı varsa ön yükleme, başka ne açılırsa açılsın, onlardan birini kasteder: bir Compose uygulamasının içe aktarmasının orada kastettiğini (`Surface` Material 3'ünkidir, `RepeatMode` animasyonlarınki, `Alignment` arayüz çekirdeğininki, `MediaItem` medya motorununki); Kotlin'in kendi adları Kotlin'indir. Öteki yoluyla, Kotlin'de ise içe aktarmasıyla anılır. Compose'un varsayılan saymadığı bir adda (`MediaInfo` hem medya motorunun hem arayüzün adıdır) ön yükleme ikisini de getirmez: Kotlin dosyası kastettiğini içe aktarır, içe aktarmadan kullanmak ise hangisinin kastedildiğini söyleyecek içe aktarmaları sıralayan bir hatadır. Katalog her paket için ön yüklemenin ondan neyi aldığını söyler.

**Daha az ad.** Bir dosya yalnızca kullandıklarını alabilir:

| | Rust | Kotlin |
|---|---|---|
| bütün bir kütüphane | `use kompoz::material3::*;` | `import dev.kompozr.material3.*` |
| onun bir alt modülü | `use kompoz::material3::pulltorefresh::*;` | `import dev.kompozr.material3.pulltorefresh.*` |
| tek bir öge | `use kompoz::material3::carousel::HorizontalMultiBrowseCarousel;` | `import dev.kompozr.material3.HorizontalMultiBrowseCarousel` |
| çekirdek paketin bir modülünden bir öge | `use kompoz::foundation::lazy::LazyColumn;` | `import dev.kompozr.foundation.LazyColumn` |
| ön yüklemenin getirmediği bir tür | `use kompoz::ui::platform::ClipboardManager;` | `import dev.kompozr.ui.platform.ClipboardManager` |

Bir Kotlin paketinde, hangi Rust modülünde olursa olsun, paketin bütün herkese açık adları vardır (paketin dışından bir yolun ulaştığı adlar: özel bir modülün hiçbir yerden yeniden dışa aktarılmayan `pub` bir ögesi, bir platform arka ucununki ya da bir test modülününki, bunlardan değildir): `dev.kompozr.material3.HorizontalMultiBrowseCarousel`, `kompoz::material3::carousel::HorizontalMultiBrowseCarousel`'dır. Bir Kotlin içe aktarması bir adın Rust modülünü de, Rust yolunun yaptığı gibi, ad ön yüklemede olsun olmasın adlandırabilir (`dev.kompozr.ui.platform.ClipboardManager`, `dev.kompozr.ui.focus.FocusRequester`, `dev.kompozr.ui.input.PointerEventType`, `dev.kompozr.ui.window.Dialog`; özel bir modülün tanımladığı bir ad için onu açık eden genel modül), kataloğun Kotlin biçimini verdiği bir alt modülü de (`dev.kompozr.material3.pulltorefresh.*`) adlandırabilir. Kotlin'in içe aktarmaları denetlenir ama gerekmez: olmayan bir paketin ya da adın içe aktarılması doğrusunu söyleyen bir hatadır; adlar ise `.kr` dosyasını okuyan Rust modülünden gelir (onun `use kompoz::prelude::*` satırından; 14. bölüm).

Aynı ekran iki yazımda, kullandığı her adı alarak (Rust dosyası ön yüklemesiz):

<!-- example: kr/getting_started/names.kr -->
```kotlin
// A file that imports what it uses by name, as a Compose file does.

package guide.start

import dev.kompozr.foundation.LazyColumn
import dev.kompozr.foundation.height
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.material3.pulltorefresh.*
import dev.kompozr.material3.HorizontalMultiBrowseCarousel
import dev.kompozr.material3.rememberCarouselState
import dev.kompozr.runtime.Kompozable
import dev.kompozr.ui.Modifier

val books = listOf("Dune", "Emma", "Ulysses")

@Kompozable
fun Shelf() {
    PullToRefreshBox(isRefreshing = false, onRefresh = {}) {
        LazyColumn {
            item { Text("Shelf") }
            item {
                HorizontalMultiBrowseCarousel(
                    state = rememberCarouselState { books.size },
                    preferredItemWidth = 120.dp,
                    modifier = Modifier.height(80.dp),
                ) { index ->
                    Text(books[index])
                }
            }
        }
    }
}
```

<!-- example: rs/getting_started/names.rs -->
```rust
// A file that brings in what it uses by name, without the prelude.

use kompoz::foundation::layout::SizeModifiers; // a modifier's trait (`.height(…)`)
use kompoz::foundation::lazy::{LazyColumn, LazyListScope}; // items of a core crate's module
use kompoz::graphics::UnitExt; // `80.dp()`
use kompoz::kompozable;
use kompoz::material3::carousel::HorizontalMultiBrowseCarousel; // one item of a library's submodule
use kompoz::material3::carousel::{CarouselItemScope, remember_carousel_state};
use kompoz::material3::pulltorefresh::*; // a library's submodule, whole
use kompoz::material3::*; // a library, whole: Text, MaterialTheme, Button, …
use kompoz::ui::Modifier;

const BOOKS: [&str; 3] = ["Dune", "Emma", "Ulysses"];

#[kompozable]
pub fn Shelf() {
    PullToRefreshBox(
        is_refreshing = false,
        on_refresh = || {},
        content = || {
            LazyColumn(
                content = |this: &mut LazyListScope| {
                    this.item(content = || Text("Shelf"));
                    this.item(
                        content = || {
                            HorizontalMultiBrowseCarousel(
                                state = remember_carousel_state(item_count = || BOOKS.len() as i32),
                                preferred_item_width = 120.dp(),
                                modifier = Modifier.height(80.dp()),
                                content = |_: &CarouselItemScope, index: i32| Text(BOOKS[index as usize]),
                            );
                        },
                    );
                },
            );
        },
    );
}
```

**Ön yüklemenin getirmediği bir tür.** Bazı herkese açık türler ön yüklemede yoktur (`ClipboardManager`, `FocusManager`, `FocusDirection`, `PointerEventType`, …), bazı işlevlerle değerler de (pencerenin `Dialog`'u ve `Popup`'ı, `isRtlLanguage`, …). Rust onları yoluyla ya da yolunun bir `use` satırıyla anar. Kotlin kodu onları, içe aktarmasıyla da onsuz da yalın adıyla yazar: Kotlin ön ucu, türün yazıldığı her yerde (bir parametrenin, bir değişkenin, bir dönüş türünün, bir sınıfın üst türünün, geçersiz kılınan bir yöntemin imzasının) ve işlevin çağrıldığı her yerde ürettiği Rust'a yollarını yazar; bu yüzden `.kr` dosyasını okuyan Rust modülünün onları `use` etmesi gerekmez:

<!-- example: kr/getting_started/outside.kr -->
```kotlin
// A type the prelude doesn't bring into scope, imported by its module path, as its Rust path is.

package guide.start

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.AnnotatedString
import dev.kompozr.ui.platform.ClipboardManager

fun copyGreeting(clipboard: ClipboardManager, name: String) {
    clipboard.setText(AnnotatedString("Hello, $name!"))
}

@Kompozable
fun CopyGreeting(name: String) {
    val clipboard: ClipboardManager = LocalClipboardManager.current
    Button(onClick = { copyGreeting(clipboard, name) }) { Text("Copy the greeting") }
}
```

<!-- example: rs/getting_started/outside.rs -->
```rust
// A type the prelude doesn't bring into scope, named by its path.

use kompoz::prelude::*;
use kompoz::ui::platform::ClipboardManager;

pub fn copy_greeting(clipboard: &ClipboardManager, name: &str) {
    clipboard.set_text(AnnotatedString::new(format!("Hello, {name}!")));
}

#[kompozable]
pub fn CopyGreeting(name: String) {
    let clipboard: ClipboardManager = LocalClipboardManager.current();
    Button(on_click = { copy_greeting(&clipboard, &name) }, content = { Text("Copy the greeting") });
}
```

**Kapalı bir özellik.** Özelliği kapalı bir kütüphane `kompoz`'da yoktur: `use kompoz::material3::*` çözülemeyen bir içe aktarma olarak hata verir; ön yüklemenin onun adlarından taşıdığı bir ad ise, kullanımdan kaldırma notu hangi özelliğin açılacağını söyleyen bir yer tutucudur. Kotlin yazımında onun adlarından birini kullanmak ya da paketini içe aktarmak, eklenecek satırla birlikte "`Surface` needs the `material3` library (feature `material3` of `kompoz`)" hatasıdır. Özelliği açmak işin tamamıdır; kullandığınız hiçbir adı değiştirmez.

**Şemsiye olmadan paketler.** Bir uygulama `kompoz` yerine paketlerin kendilerine (`kompoz-runtime`, `kompoz-ui`, `kompoz-foundation`, `kompoz-material3`, …) bağlı olabilir. Adları o zaman paketlerin kendi yollarıdır (`use kompoz_material3::prelude::*`, `kompoz_ui::platform::ClipboardManager`): `kompoz::prelude` yoktur, uygulama her paketin kendi ön yüklemesini ya da adlarını alır. Makroların ürettiği kod paketleri iki durumda da bulur (uygulama `kompoz`'a bağlıysa onun içinden, değilse doğrudan). Kendi platform parçaları olan bir kütüphane (medya motorları, sistem hizmetleri, …) `main.rs`'de bir kez adıyla anılarak bağlanır; şemsiye bunu özellikleri için kendisi yapar (10. bölüm, "KompozR kütüphaneleri ve kurucuları"):

```rust
kompoz_platform::link_libraries!(kompoz_media, kompoz_haptics, kompoz_camera);
```

## Sürümler ve uyumluluk

KompozR, Compose gibi sürümlenir: çekirdeğin ve her kütüphanenin kendi sürümü vardır, anlamlı sürümleme kuralıyla — yama düzeltir, ara sürüm uyumlu yenilik getirir, ana sürüm (0.x'te ara sürüm) uyumu kırar —, şemsiye `kompoz` ise birlikte giden sürümlerin listesidir (Compose'un BOM'u). Her kütüphane hangi çekirdek sürümleriyle çalıştığını bildirir ve çekirdeğin paketlerine bağımlılıkları tam olarak bunları ister; uyan sürümleri böylece Cargo'nun kendisi seçer.

Bir yayın yalnızca değiştirdiğine yeni sürüm verir: kimsenin dokunmadığı kütüphane sürümünde kalır, yalnızca bir hatası düzeltilen kütüphane, çekirdek ne yaparsa yapsın, bir yama alır. Çekirdeğin paketleri (çalışma zamanı, arayüz, foundation, animation …) tek sürümle birlikte ve yalnızca kendi değişiklikleriyle ilerler: bir kütüphanenin yayını, uyumu kırsa da, çekirdeği ve öbür kütüphaneleri ilerletmez. `kompoz` her yayında en büyük adımıyla ilerler ve sürümü takımın numarasıdır: yayının etiketi (`v0.7.0`) çekirdeğin değil, `kompoz`'un sürümüdür. Her paketin o yayındaki kendi sürümü takımda (`kompoz-set.txt`) ve [kataloğun](../../catalog.tr.md) tablosunda yazılıdır.

- **Şemsiye, denenmiş takımdır.** Özellikleriyle `kompoz`, çekirdeğin ve kütüphanelerin birlikte denenmiş sürümlerini alır (Compose'un BOM'u gibi): kütüphanelerini onun özellikleriyle ekleyen uygulama hiçbir uyumsuzlukla karşılaşmaz, yazdığı yalnızca `kompoz = "0.7"`dir. Takım `kompoz`'la birlikte yayımlanır (`kompoz-set.txt`), CI'ın birlikte derlediği her kütüphane sürümü ve çekirdek sürümünün, her `kompoz` sürümünün hangi çekirdekle olduğunun tablosu da (`compat-matrix.txt`).
- **Kütüphaneleri tek tek**, her birini kendi sürümüyle eklemek de serbesttir: `kompoz-runtime = "0.7"` yanında `kompoz-media = "0.7"` ve `kompoz-mpv = "0.6"`. Kütüphanenin bildirimi hangi çekirdeği aldığını söyler (`[package.metadata.kompoz] core = "0.7.0"`); Android modülü (Maven paketleri ve SDK düzeyleri), web için JavaScript'i ve çalışırken yüklediği sistem kütüphaneleri de oradadır (libmpv 0.35 ya da sonrası, GStreamer 1.22 ya da sonrası, WPE WebKit 2.5x …).
- **Uygulama başına tek çekirdek.** Başka bir çekirdek için yapılmış kütüphane, Cargo bağımlılıkları çözerken, hiçbir şey derlenmeden hata verir: çekirdeğin çalışma zamanı `kompozr-core`'a `links` eder ve Cargo bir derlemede bir `links` değerinden tek paket kabul eder; Cargo'nun iletisi çekirdek isteyen iki paketi de adlandırır. Bildirimi sizin çekirdeğinizi almayan bir kütüphane (Cargo gereksinimi denendiğinden geniş olan) derlemenin ilk makrosunda hata olur: "`kompoz-foo 1.2.0 works with KompozR's core 0.4.0, and this app's core is 0.3.0: use …`".
- **Önce kullanımdan kalkma, sonra kaldırma.** Compose'daki gibi herkese açık hiçbir şey uyarmadan gitmez: bir API bir yayında "kullanımdan kalkacak" diye işaretlenir (paketinin bir ara sürümü) ve çalışmaya devam eder; rustc her kullanımında, Rust'ta da Kotlin yazımında da, yerine geleni söyleyerek uyarır (oluşturulabilir, işlev ya da yöntem üstünde `#[deprecated(note = "…")]`; Kotlin'in `@Deprecated("…", ReplaceWith("…"))`'i). Onu yalnızca o paketin sonraki, uyumu kıran bir yayını, en az bir ara sürüm sonra kaldırır ya da değiştirir; ikisi de CHANGELOG'dadır. Yani bir sonraki sürüme geçmek şudur: derleyin, her kullanımdan kalkma uyarısını yerine gelene doğru izleyin, sonra uyumu kıran yayını alın. KompozR'ın CI'ı, son yayında kullanımdan kalkmamış bir API'yi kaldıran ya da kıran bir değişikliği başarısız kılar (`cargo xtask api`; seyrek istisna nedeniyle yazılır, CHANGELOG'a da). Kotlin işlevinde `@Suppress("DEPRECATION")`, Rust'ta `#[allow(deprecated)]` bir kullanımı susturur.

## İki yazım

`kompoz new`'un yazdığı arayüz, Kotlin yazımıyla: bir Compose uygulamasının yazdığı Kotlin'in ta kendisi, içe aktarmalarıyla birlikte.

<!-- example: kr/getting_started/app.kr -->
```kotlin
// src/app.kr: the app's UI, as a Compose app writes it.

package guide.start

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Alignment
import dev.kompozr.ui.Modifier

@Kompozable
fun App() {
    var count by remember { mutableStateOf(0) }
    MaterialTheme {
        Surface(modifier = Modifier.fillMaxSize()) {
            Column(
                modifier = Modifier.fillMaxSize().padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text("Hello, KompozR!", style = MaterialTheme.typography.headlineMedium)
                Text("Clicked $count times")
                Button(onClick = { count++ }) {
                    Text("Click me")
                }
            }
        }
    }
}
```

Program `.kr` dosyasını `kompoz_file!` ile okur; bu makro dosyayı derleme sırasında, bulunduğu yerde Rust'a çevirir:

<!-- example: examples/hello_kotlin.rs -->
```rust
// src/main.rs of an app whose UI is in Kotlin's syntax: the .kr file is translated where it is read.

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz_file!("kr/getting_started/app.kr");

fn main() -> ExitCode {
    // (its id is Cargo.toml's [package.metadata.kompoz] one: the one its packages have)
    App::new("Hello").id(kompoz::app_id!()).size(480.dp(), 640.dp()).run(App)
}
```

Aynı arayüz Rust ile. Oluşturulabilir bir işlev `#[kompozable]` ile işaretlenir; Compose'un işlevleri adlarını korur (`Column`, `Text`), parametre ve yöntem adları alt çizgilidir (`vertical_arrangement`, `fill_max_size()`), `16.dp` ise `16.dp()` olur. Bir `#[kompozable]` gövdesinde çağrılar Kotlin'deki gibi adlı bağımsız değişken alır (`modifier = …`), verilmeyenler varsayılanlarında kalır:

<!-- example: rs/getting_started/app.rs -->
```rust
// src/app.rs: the same UI in Rust.

use kompoz::prelude::*;

#[kompozable]
pub fn App() {
    let mut count = remember(mutable_state_of(0));
    MaterialTheme(
        content = {
            Surface(
                modifier = Modifier.fill_max_size(),
                content = {
                    Column(
                        modifier = Modifier.fill_max_size().padding(24.dp()),
                        vertical_arrangement = Arrangement::spaced_by_aligned(16.dp(), Alignment::CenterVertically),
                        horizontal_alignment = Alignment::CenterHorizontally,
                        content = {
                            Text("Hello, KompozR!", style = MaterialTheme::typography().headline_medium);
                            Text(format!("Clicked {count} times"));
                            Button(on_click = count += 1, content = { Text("Click me") });
                        },
                    );
                },
            );
        },
    );
}
```

<!-- example: examples/hello_rust.rs -->
```rust
// src/main.rs of an app whose UI is in Rust.

#![allow(non_snake_case)]

#[path = "../rs/getting_started/app.rs"]
mod app;

use kompoz::prelude::*;
use std::process::ExitCode;

fn main() -> ExitCode {
    // (its id is Cargo.toml's [package.metadata.kompoz] one: the one its packages have)
    App::new("Hello").id(kompoz::app_id!()).size(480.dp(), 640.dp()).run(app::App)
}
```

İki yazım aynı API'dir: aynı pakette bir Kotlin dosyası Rust oluşturulabilirlerini, Rust da Kotlin olanları çağırabilir. `use kompoz::prelude::*` bir uygulamanın kullandığı her şeyi getirir; bir uygulamanın tek bağımlılığı `kompoz` paketidir.

## Çalıştırmak

```bash
cargo run                                          # bu bilgisayar: Wayland ya da X11, Windows, macOS
kompoz dev                                         # her kaydedişte yeniden derlenip başlatılır (13. bölüm)
kompoz dev web                                     # web: http://127.0.0.1:8765/ adresinde
kompoz dev android                                 # Android, bir cihazda ya da öykünücüde (adb ile)
kompoz package linux                               # dağıtacağınız paketler (13. bölüm)
```

Araç, içinde çalıştığı klasörün uygulamasıyla çalışır; uygulama KompozR'ı bir yoldan, Git'ten ya da crates.io'dan alıyor olabilir. Birkaç paketli bir çalışma alanında `-p <paket>` birini adlandırır (KompozR'ın kopyasında `-p showcase`), `--manifest-path <Cargo.toml>` ise herhangi bir yerdeki bir uygulamayı. Sıcak yeniden başlatma uygulamanın kendi çalışma alanını izler; `dev android` uygulamanın kendi Android projesini (`new --android`'in yaptığı `android/` klasörü), böyle bir projesi olmayan uygulama içinse aracın onun hedef dizininde yaptığı projeyi derler.

Her platform KompozR'ın kendisinindir: Wayland ve X11 (XDG portalları ve AT-SPI ile), Win32 (UI Automation ile), AppKit (NSAccessibility ile), Android (etkinliği, giriş bağlantısı ve erişilebilirliği) ve web (WebGPU, DOM'un girişi ve erişilebilirliği). Çizici Vulkan, Metal ya da WebGPU ile, Windows'ta Direct3D 11 ile de, `gles` özelliğiyle eski donanımda OpenGL ES 3 ya da WebGL 2 ile de çizer (10. bölüm).
