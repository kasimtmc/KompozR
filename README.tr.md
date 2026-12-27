<p align="center"><img src="docs/logo/kompozr-256.png" width="160" alt="KompozR amblemi"></p>

<h1 align="center">KompozR</h1>

**KompozR**, **Jetpack Compose**'un çalışma zamanını, Material 3'ü, gezinmeyi, yaşam döngüsünü ve araçlarını **Rust ile** ya da **derleme zamanında çevrilen Kotlin yazımıyla** yazılan uygulamalara getiren, çok platformlu bir **Rust** uygulama platformudur. Arada pencere ya da çizim ara katmanı olmadan, kendi Vulkan/Metal/WebGPU çizicisine dayanan kendi Linux, Windows, macOS, Android ve web katmanları üzerinde tek kod tabanından çalışır.

English: [README.md](README.md).

- **İki yazım, tek API.** Compose uygulamalarının yazdığı Kotlin, `.kr` dosyalarında (`kompoz_file!`) ya da `kompoz! { }` bloklarında; derleme sırasında Rust'a çevrilir — ne JVM ne Kotlin derleyicisi gerekir. Ya da Rust: Compose'un adlı bağımsız değişkenlerini alan `#[kompozable]` işlevler. İkisi aynı pakette birbirini çağırır.
- **Compose'un davranışı.** Çalışma zamanı (anlık görüntüler, yuva tablosu, yeniden oluşturma kapsamları, etkiler, kaydedilen durum), düğüm temelli değiştiriciler, ölçme ve yerleştirme geçişleri, tembel yerleşimler, hareketler, animasyon, Material 3 (1.6, Expressive) ve uyarlanabilir yerleşimleri, Navigation ve Navigation 3, yaşam döngüsü ve ViewModel, Compose Multiplatform'un kaynakları, arayüz sınama API'si. [Bileşenler listesi](docs/components.tr.md) her bileşeni ve API ailesini sayar.
- **Kendi platform katmanları.** Arada pencere ya da çizim kitaplığı yok: KompozR'ın kendi Wayland ve X11 (XDG portalları, AT-SPI), Win32 (UI Automation, TSF), AppKit (NSAccessibility), Android (etkinliği, giriş bağlantısı, erişilebilirliği) ve web (DOM girişi, ARIA) kodu; her biri giriş yöntemleri, panosu, sürükle-bırakı, dosya pencereleri, sistem tepsisi, bildirimleri ve WebView'ıyla.
- **Kendi GPU çizicisi**: Vulkan, Metal ve WebGPU üzerinde (eski donanım ve WebGPU'su olmayan tarayıcılar için, bir kütüphane olarak, OpenGL ES 3 ve WebGL 2), gölgelendiricileri Slang ile bir kez yazılmış; saf Rust metin (yazı tipi okuma, HarfRust ile şekillendirme, çift yönlü metnin tamamı, emoji).

## Bir sayaç

Kotlin yazımıyla:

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

Rust ile:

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

İkisini de her platformda aynı program çalıştırır: `App::new("Counter").run(Counter)`.

## Başlarken

```bash
scripts/install.sh --check        # Linux, macOS: neyin olup neyin eksik olduğu (Windows: scripts\install.ps1 -Check)
scripts/install.sh my-app         # eksikleri (önce sorarak) kurar, sonra yeni bir uygulama yapar
cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool   # kompoz aracı
kompoz new my-app                 # yeni uygulama: arayüzü Kotlin yazımıyla (--rust: Rust ile; --android, --web)
cd my-app && cargo run            # sonra: kompoz add <kütüphane>, kompoz dev, kompoz package <platform>
```

Sonra [rehberi](docs/guide/tr/README.md) okuyun: içindeki her örnek Kotlin yazımıyla ve Rust ile gösterilir; sürekli tümleştirme her birini derler ve çalıştırır.

## Vitrin

[`examples/showcase`](examples/showcase), KompozR'ın bileşenlerini her platformda, açık ve koyu temada gösterir. Sürekli tümleştirme ekranlarını ekransız çizer ve bu onaylanmış resimlerle karşılaştırır.

| Açık                                                                        | Koyu                                                                       |
| --------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| ![Vitrinin ana ekranı, açık](examples/showcase/reference/light-1x/home.png) | ![Vitrinin ana ekranı, koyu](examples/showcase/reference/dark-1x/home.png) |

```bash
cargo run -p showcase --release
cargo xtask web serve showcase          # tarayıcıda
cargo xtask android install             # bir Android cihazında ya da öykünücüde
```

## Belgeler

- [Rehber](docs/guide/tr/README.md) (Türkçe) · [The guide](docs/guide/en/README.md) (English)
- [Katalog](docs/catalog.tr.md) (çekirdek ve bütün kütüphaneler: özellikler, paketler, yollar) · [Bileşenler listesi](docs/components.tr.md) · [Bilinen sınırlar](docs/limits.tr.md) · [Değişiklik günlüğü](CHANGELOG.md) (İngilizce)
- Araçlar: [sıcak yeniden başlatma](docs/reference/tr/hot-restart.md), [önizlemeler](docs/reference/tr/previews.md), [`kompoz` aracı](https://github.com/kasimtmc/kompoz-tool) (yeni uygulamalar, kütüphaneler, paketleme, `kompoz doctor`), düzenleyiciler ([VS Code](editors/vscode-kompozr/README.md), [RustRover ve CLion](editors/jetbrains-kompozr/README.md), `kompoz-lsp --kate` ile Kate)
- Video: [AV1 çözücüsü](docs/reference/tr/av1-decoder.md), lisansı ve patentleri; ses: [yazılım ses çözücüleri](docs/reference/tr/software-sound-decoders.md) (Opus, Vorbis, FLAC, MPEG sesi)
- KompozR üzerine yapmak: [manifest standardı](docs/reference/tr/manifest.md) (bir uygulamanın ve bir kütüphanenin `Cargo.toml`'unun söyledikleri), [KompozR üzerine kütüphaneler](docs/reference/tr/libraries.md) (üçüncü bir tarafın kütüphanesinin uyduğu kurallar; `kompoz new --library`)
- [Katkı rehberi](CONTRIBUTING.tr.md)

KompozR, Rust 1.95 ya da daha yenisiyle derlenir (en düşük sürümü, MSRV; web gecelik bir araç takımı ister).

## Durum

**0.4.0**, dördüncü sürüm (her KompozR kütüphanesi bir özellik olan hafif bir çekirdek, Gradle'sız Android, eski donanım için OpenGL ES 3 ve WebGL 2, daha erken ilk kare, kararlı API: en düşük Rust sürümü, API kırılma denetimi ve manifest standardı; bkz. [CHANGELOG](CHANGELOG.md)). KompozR sürekli tümleştirmede Linux'ta, Windows'ta, macOS'ta, Android'de ve webde derlenir ve sınanır; henüz yapılmamış ya da gerçek donanımda elle değil yalnızca sürekli tümleştirmede sınanmış olanlar [bilinen sınırlar](docs/limits.tr.md)'dadır. crates.io'da yayımlanmaz: depoya (`git = "https://github.com/kasimtmc/KompozR", tag = "v0.4.0"`) ya da bir kopyaya bağlanın.

## Lisans

KompozR, seçiminize bağlı olarak şunlardan biriyle lisanslanmıştır:

- Apache Lisansı, Sürüm 2.0 ([LICENSE-APACHE](LICENSE-APACHE) ya da https://www.apache.org/licenses/LICENSE-2.0)
- MIT lisansı ([LICENSE-MIT](LICENSE-MIT) ya da https://opensource.org/licenses/MIT)

KompozR, Jetpack Compose'un ve bileşenler listesinde adı geçen kitaplıkların herkese açık API'sini ve davranışını izler. Başka projelerden aldıkları kendi lisanslarını korur ve [NOTICE](NOTICE)'ta yazılıdır: yalnızca Apache Lisansı, Sürüm 2.0 ile lisanslı koddan aktarılan dosyalar (Android'in esneme etkisi, Compose'un çevrilmiş metinleri ve tasarım değerleri, Material simgeleri, minikin'in heceleme dosyası yapıcısı) yalnızca o lisanslıdır; her crate'in `license` alanı da dosyalarının bağlı olduğu bütün lisansları adlandırır.

### Katkı

Açıkça aksini belirtmedikçe, eserde yer alması için bilerek gönderdiğiniz her katkı (Apache-2.0 lisansında tanımlandığı biçimiyle), hiçbir ek koşul olmadan, yukarıdaki gibi çift lisanslı olur.
