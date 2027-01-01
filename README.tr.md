<p align="center"><img src="docs/logo/kompozr-256.png" width="160" alt="KompozR amblemi"></p>

<h1 align="center">KompozR</h1>

**KompozR**, **Jetpack Compose**'un çalışma zamanını, Material 3'ü, gezinmeyi, yaşam döngüsünü ve araçlarını **Rust ile** ya da **derleme zamanında çevrilen Kotlin yazımıyla** yazılan uygulamalara getiren, çok platformlu bir **Rust** uygulama platformudur. Arada pencere ya da çizim ara katmanı olmadan, kendi Vulkan/Metal/WebGPU çizicisine dayanan kendi Linux, Windows, macOS, Android ve web katmanları üzerinde tek kod tabanından çalışır.

English: [README.md](README.md).

- **İki yazım, tek API.** Compose uygulamalarının yazdığı Kotlin, `.kr` dosyalarında (`kompoz_file!`) ya da `kompoz! { }` bloklarında; derleme sırasında Rust'a çevrilir — ne JVM ne Kotlin derleyicisi gerekir. Ya da Rust: Compose'un adlı bağımsız değişkenlerini alan `#[kompozable]` işlevler. İkisi aynı pakette birbirini çağırır.
- **Compose'un davranışı.** Çalışma zamanı (anlık görüntüler, yuva tablosu, yeniden oluşturma kapsamları, etkiler, kaydedilen durum), düğüm temelli değiştiriciler, ölçme ve yerleştirme geçişleri, tembel yerleşimler, hareketler, animasyon, Material 3 (1.6, Expressive) ve uyarlanabilir yerleşimleri, Navigation ve Navigation 3, yaşam döngüsü ve ViewModel, Compose Multiplatform'un kaynakları, arayüz sınama API'si. [Bileşenler listesi](docs/components.tr.md) her bileşeni ve API ailesini sayar.
- **Kendi platform katmanları.** Arada pencere ya da çizim kitaplığı yok: KompozR'ın kendi Wayland ve X11 (XDG portalları, AT-SPI), Win32 (UI Automation, TSF), AppKit (NSAccessibility), Android (etkinliği, giriş bağlantısı, erişilebilirliği) ve web (DOM girişi, ARIA) kodu; her biri giriş yöntemleri, panosu, sürükle-bırakı, dosya pencereleri, sistem tepsisi, bildirimleri ve WebView'ıyla; sistemde varsa sistemin kendi bağlam menüleri, saydam bir pencerenin arkasında buzlu cam, katman pencereleri (paneller, rıhtımlar, başlatıcılar) ve masaüstü istediğinde uygulamanın kendi pencere çerçevesi.
- **Kendi GPU çizicisi**: Vulkan, Metal ve WebGPU üzerinde (eski donanım ve WebGPU'su olmayan tarayıcılar için, bir kütüphane olarak, OpenGL ES 3 ve WebGL 2), gölgelendiricileri Slang ile bir kez yazılmış; saf Rust metin (yazı tipi okuma, HarfRust ile şekillendirme, çift yönlü metnin tamamı, emoji).
- **KompozR kütüphaneleri**, uygulamanın eklediği şeyler için; her biri `kompoz`'un bir özelliğidir (`kompoz add <kütüphane>`; uygulamanın eklemediği hiçbir şey derlenmez): Material 3 ve simgeleri, Navigation, kaynaklar, çizelgeler (Vico) ve başka Compose kütüphanelerinin bileşenleri; ortam (KompozR'ın kendi çözücüleriyle, kayıpsız ve DSD ses de içlerinde, bir oynatıcı, boşluksuz çalma listeleri ve çapraz geçişler, akış, dışa aktarmalar ve bir kompozisyon oynatıcısı, çalınan sesin spektrumu, müzik dosyalarının etiketleri), yazıldıkça, seçilen çıkış aygıtında, yüksek çözünürlükte ve bit-perfect çalınan ses (`AudioTrack`), kamera, WebView; dosyalar (FileKit, MIME türleri, dosya simgeleri ve simge teması, küçük resimler, PDF sayfaları, çok büyük metin dosyaları için bir görüntüleyici, arşivler, çöp kutusu, "Birlikte aç", paylaşma penceresi, son kullanılan dosyalar, dosyaların izinleri ve bağlantıları, bağlanan ve çıkarılan depolama birimleri, izlenen bir klasörün değişiklikleri); veriler (DataStore, türlü JSON, gizli bilgiler); ağ (Ktor'un HTTP istemcisi, uygulamanın kendi sürümlerinden güncellenmesi); heceleme örüntüleri; sistem hizmetleri (sistemin kimlik doğrulama istemi, bildirimler, sistem tepsisi, niyetler ve yayın alıcıları, titreşim, resim içinde resim, tek örnek, cihazın uyanık tutulması, duvar kâğıdı, bir klasörde açılan uçbirim, kısayollar, masaüstüne sunulan dosya yöneticisi hizmeti, yetkili yardımcılar, Android'in paket kurulumları ve içerik istekleri). [Katalog](docs/catalog.tr.md) her birini sayar.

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
- [Katalog](docs/catalog.tr.md) (çekirdek ve bütün kütüphaneler: özellikler, paketler, yollar, Kotlin paketleri) · [Bileşenler listesi](docs/components.tr.md) · [Bilinen sınırlar](docs/limits.tr.md) · [Değişiklik günlüğü](CHANGELOG.md) (İngilizce)
- Araçlar: [sıcak yeniden başlatma](docs/reference/tr/hot-restart.md), [önizlemeler](docs/reference/tr/previews.md), [`kompoz` aracı](https://github.com/kasimtmc/kompoz-tool) (yeni uygulamalar, kütüphaneler, paketleme, `kompoz doctor`), düzenleyiciler ([VS Code](editors/vscode-kompozr/README.md), [RustRover ve CLion](editors/jetbrains-kompozr/README.md), `kompoz-lsp --kate` ile Kate)
- Video: [yazılım video çözücüleri](docs/reference/tr/software-video-decoders.md) (VP8, VP9) ve [AV1 çözücüsü](docs/reference/tr/av1-decoder.md), lisansları ve patentleri; ses: [yazılım ses çözücüleri](docs/reference/tr/software-sound-decoders.md) (Opus, Vorbis, FLAC, MPEG sesi), [kayıpsız ve DSD ses](docs/reference/tr/lossless-sound-decoders.md) (ALAC, WavPack, Monkey's Audio, DSD), [boşluksuz oynatma ve çapraz geçişler](docs/reference/tr/gapless-playback.md); dışa aktarmalar: [parçalı MP4](docs/reference/tr/fragmented-mp4.md) (yapıldıkça yazılır ve akıtılır); veri: [türlü JSON](docs/reference/tr/json-serialization.md) (`#[derive(Serializable)]`, serde_json'ın metni); ağ: [HTTP istemcisi](docs/reference/tr/http-client.md) (platformun kendi istemcisi üzerinde Ktor'un API'si), [uygulama güncellemeleri](docs/reference/tr/app-updates.md) (bir sürümde olması gerekenler, her kurulum türü); dosyalar: [arşivler](docs/reference/tr/archives.md) (zip, tar, gzip, xz, KompozR'ın kendi Zstandard'ı; listelenir, açılır ve yapılır)
- KompozR üzerine yapmak: [manifest standardı](docs/reference/tr/manifest.md) (bir uygulamanın ve bir kütüphanenin `Cargo.toml`'unun söyledikleri), [KompozR üzerine kütüphaneler](docs/reference/tr/libraries.md) (üçüncü bir tarafın kütüphanesinin uyduğu kurallar; `kompoz new --library`)
- [Katkı rehberi](CONTRIBUTING.tr.md)

KompozR, Rust 1.95 ya da daha yenisiyle derlenir (en düşük sürümü, MSRV; web gecelik bir araç takımı ister).

## Durum

**0.7.0**, yedinci sürüm (her paketin kendi sürümü, şemsiye `kompoz` Compose'un BOM'u gibi denenmiş takımın numarası; yeni KompozR kütüphaneleri: Ktor'un API'siyle HTTP istemcisi, WebSocket'ler ve sunucunun gönderdiği olaylar, uygulamanın GitHub yayınlarından kendini güncellemesi, arşivler, çöp kutusu, paylaşım sayfası, "Birlikte aç", başka uygulamaların niyetleri, son dosyalar, dosya izinleri ve bağlantıları, küçük resimler, simge temaları, masaüstünün dosya yöneticisi, "burada uçbirim aç", "duvar kâğıdı yap", cihazı uyanık tutma, sabitlenmiş kısayollar, APK'lar ve kurulumları, içerik seçici, yetkili yardımcılar, pencerenin kendi çerçevesi; ALAC, WavPack, Monkey's Audio ve DSD çözücüleri, boşluksuz çalma listeleri, geçişler ve çıkış aygıtları, dışa aktarılırken önizlenen çok izli düzenlemeler; bağlanan ve kilidi açılan depolama birimleri; paneller ve başlatıcılar için katman pencereleri; bkz. [CHANGELOG](CHANGELOG.md)). KompozR sürekli tümleştirmede Linux'ta, Windows'ta, macOS'ta, Android'de ve webde derlenir ve sınanır; henüz yapılmamış ya da gerçek donanımda elle değil yalnızca sürekli tümleştirmede sınanmış olanlar [bilinen sınırlar](docs/limits.tr.md)'dadır. crates.io'da yayımlanmaz: depoya (`git = "https://github.com/kasimtmc/KompozR", tag = "v0.7.0"`) ya da bir kopyaya bağlanın. KompozR, Compose gibi sürümlenir: bir yayının etiketi, sürüm takımının numarasıdır, yani şemsiye `kompoz`'un sürümü (Compose'un BOM'u); çekirdeğin paketleri tek sürümle birlikte, her kütüphane kendi sürümüyle, her biri yalnızca onu değiştiren bir yayında ilerler; bir API kaldırılmadan önce en az bir ara sürüm boyunca kullanımdan kalkmış olarak kalır. Bir yayındaki her paketin sürümü denenmiş takımında (`crates/core/kompoz/kompoz-set.txt`) ve [katalogda](docs/catalog.tr.md) yazılıdır.

## Lisans

Apache Lisansı 2.0: bkz. [LICENSE](LICENSE). KompozR, Jetpack Compose'un ve bileşenler listesinde adı geçen kitaplıkların herkese açık API'sini ve davranışını izler; başka projelerden aldıkları [NOTICE](NOTICE)'ta yazılıdır.
