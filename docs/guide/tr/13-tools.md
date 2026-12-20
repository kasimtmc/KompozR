# 13. Araçlar

## Sıcak yeniden başlatma

`cargo xtask dev -p <paket>` (başka bir yerdeki bir uygulama için kendi klasöründe `cargo kompoz dev` ya da `--manifest-path`) uygulamanın kaynaklarını izler; her kaydedişte uygulamayı yeniden derler ve eskisinin yerine yeniden başlatır, kaydedilen durumu (`rememberSaveable`, `SavedStateHandle`, gezinmenin geri yığını) ve penceresinin yeri korunur. Webde sayfa yeniden yüklenir, Android'de yeni kitaplık cihaza gönderilir. Bütün başvuru: [sıcak yeniden başlatma](../../reference/tr/hot-restart.md).

## Önizlemeler

Önizleme bir oluşturulabiliri tek başına, verdiğiniz boyut, tema, yazı ölçeği ve dille gösterir: Compose'un `@Preview`'i, Rust'ta `#[preview]`.

<!-- example: kt/tools/preview.kt -->
```kotlin
package guide.tools

import plyg.kompozr.material3.*
import plyg.kompozr.preview.Preview
import plyg.kompozr.preview.PreviewParameter
import plyg.kompozr.preview.PreviewParameterProvider
import plyg.kompozr.runtime.*

@Kompozable
fun Badge(count: Int) {
    Text(if (count > 99) "99+" else "$count")
}

// Previews: drawn by the editor's preview pane on save, or opened with `cargo xtask preview`.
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

// Previews: drawn by the editor's preview pane on save, or opened with `cargo xtask preview`.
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

`@PreviewParameter` (`#[preview_parameter]`) ile işaretli bir parametre değerlerini bir sağlayıcıdan alır ve her değer, Android Studio'nun adlandırdığı gibi adlandırılan ayrı bir önizlemedir. Düzenleyiciler bir kaynağın önizlemelerini her kaydedişte çizer; `cargo xtask preview -p <paket>` onları sayar ve birini pencerede açar, `KOMPOZ_PREVIEW=BadgePreview cargo run` uygulamanın yerine birini gösterir. Bütün başvuru: [önizlemeler](../../reference/tr/previews.md).

## Düzenleyiciler

Kotlin yazımının dil sunucusu `kompoz-lsp`'dir: Kotlin'in kendi satırlarında hatalar (çevirininkiler ve rustc'ninkiler), üzerine gelince bilgi, tamamlama, tanıma gitme; `.kt` dosyalarında ve `kompoz! { }` bloklarında. Kotlin'in çevresindeki Rust'a yanıt veren rust-analyzer'ın önünde durur.

- **VS Code**: [`editors/vscode-kompozr`](../../../editors/vscode-kompozr/README.md) eklentisi: renklendirme (`kompoz!` içindeki Kotlin de), dil sunucusu, kaynağın yanında önizlemeler.
- **RustRover ve CLion**: [`editors/jetbrains-kompozr`](../../../editors/jetbrains-kompozr/README.md) eklentisi: Kotlin için dil sunucusu, `.kt` renklendirmesi, KompozR Previews araç penceresi.
- **Kate**: `kompoz-lsp --kate` dil sunucusu ayarlarını ve bir kaynağın önizlemelerini açan bir komutu kurar.

Sunucuyu KompozR'ın kopyasında `cargo install --path editors/kompoz-lsp` ile derleyin.

## Paketleme

`cargo xtask package <platform>`, uygulamanın `[package.metadata.kompoz]` bilgisinden (adı, kimliği, simgeleri, menü kategorileri) dağıtacağınız paketleri yapar; `--check` her paketi bir kullanıcının alacağı biçimde çalıştırır:

```bash
cargo xtask package linux --package my-app     # .tar.gz, AppImage, Flatpak, .deb, .rpm, bir AUR paketi
cargo xtask package windows --package my-app   # .zip (program, dosyaları, GPU sürücüsü olmayan bilgisayarlar için Vulkan yükleyicisi ve lavapipe, mpv ile oynatıyorsa libmpv)
cargo xtask package macos --package my-app     # .app, geçici (ad hoc) imzalı; .zip ve .dmg olarak
cargo xtask package android --package my-app   # hata ayıklama anahtarıyla imzalı bir APK
cargo xtask package web --package my-app       # sayfa ve dosyaları, .zip olarak
```

Paketlenen, özelliklerinizi izler: bir uygulama yalnızca eklediği KompozR kitaplıklarını taşır. `cargo xtask package` kitaplıkları uygulamanın o platform için kendi bağımlılık çizgesinden okur (`cargo tree -p my-app --target …`: Cargo.toml'unun açtığı `kompoz` özellikleri ya da doğrudan bağımlı olduğu bir kitaplık crate'i), ve her kitaplık platform parçalarını yalnızca oradaysa getirir:

- Android: Gradle modülü (`camera` ile `:kompoz-camera`, `media` ile `:kompoz-media` ve akış biçimlerininkiler, …) ve modülün bildiriminden birleştirilen izinleri ile bileşenleri (CAMERA yalnızca `camera` ile; POST_NOTIFICATIONS ve iş hizmeti yalnızca `notifications` ile). Uygulamanın `android/settings.gradle.kts` dosyası (`cargo xtask new --android`'in yazdığı) modülleri `cargo tree` ve `cargo metadata` çalıştırarak kendisi bulur; bu yüzden tek başına `./gradlew assembleDebug` aynı APK'yı yapar; Cargo.toml'a bir özellik eklemek modülünü bir sonraki derlemede ekler. Listeyi `android/build/kompozr-modules.txt` dosyasına yazar; `package android --check` onu kendi listesiyle karşılaştırır ve dışarıda kalan bir modülün izninin birleşik bildirimde olmadığını denetler.
- Web: kitaplığın JavaScript'i (`[package.metadata.kompoz.web]`: medya kitaplığının kod çözme işçisi, WebView'unki, …) sayfanın yanında.
- Linux: .deb, .rpm ve AUR paketinin sistemden istedikleri (`media` ile GStreamer önerilir, `webview` ile WPE WebKit, `mpv` ile libmpv, `authentication` ile polkit) ve Flatpak'ın izinleri (`secrets` ile Secret Service, `tray` ile tepsinin D-Bus adları, `media-control` ile MPRIS adı, `haptics` ile feedbackd, `camera` ile bütün aygıtlar).
- macOS: `camera` ile Info.plist'in `NSCameraUsageDescription` anahtarı. Windows: libmpv yalnızca `mpv` ile.

Sayaç (yalnızca çekirdek) `:kompoz`'u (çekirdeğin Android yarısı) alır, hiçbir kitaplığın modülünü, betiğini ya da sistem paketini almaz; vitrin (`full`) hepsini alır.

Linux'ta .deb (dpkg-deb), .rpm (rpmbuild) ve AUR paketi (PKGBUILD'i ile .SRCINFO'su, Arch'ta makepkg ile yapılır) uygulamayı /usr altına kurar ve sistemden neye gerek duyduğunu söyler: Vulkan yükleyicisi, ekranın kitaplıkları, mpv ile oynatıyorsa libmpv. Her biri aracının olduğu yerde yapılır (`--deb`, `--rpm`, `--aur` onu şart koşar; `--no-deb` … dışarıda bırakır). Masaüstü girdisi uygulamanın neyi açtığını ve birkaç dosyanın ona bir kerede nasıl verildiğini ("Birlikte aç") bildirimden söyler:

```toml
[package.metadata.kompoz]
mime_types = ["image/png", "image/jpeg", "x-scheme-handler/myapp"]
opens = "uris"   # Exec=my-app %U; "files": %F (türler arasında bir şema yoksa varsayılan)
```

libmpv ile oynatan bir uygulama (`kompoz::mpv`) onu AppImage'ında ve Flatpak'ında, masaüstünde olmayan gereksinimleriyle birlikte programının yanında taşır (`lib/<paket>/mpv/`, KompozR önce onu yükler); .deb, .rpm ve AUR paketi sistemin libmpv'sine bağlıdır (bildirimdeki `mpv = true` ya da `false` programın söylediğinin yerine geçer).

Windows'ta libmpv yoktur; bu yüzden klasörü (`cargo xtask windows-dist`) ve zip'i (`package windows`) programın yanında, Windows'un onu yüklediği yerde, bir libmpv taşır. Hiçbir şey indirilmez: `--mpv <libmpv-2.dll ya da onu tutan klasör>` (ya da `KOMPOZ_MPV_WINDOWS`) ile verilir; shinchiro'nun [mpv-winbuild-cmake sürümlerinden](https://github.com/shinchiro/mpv-winbuild-cmake/releases) (`mpv-dev-x86_64-<tarih>-git-<commit>.7z`, açılmış: `libmpv-2.dll`). mpv ile oynatan bir uygulama o olmadan reddedilir ve nereden alınacağı söylenir; `--no-mpv` onsuz bir paket yapar (mpv oynatıcısı o zaman mpv'nin orada olmadığını söyler). Bu derleme GPL altındadır (sürüm 2 ya da sonrası: mpv'nin ve FFmpeg'in GPL parçaları) ve bildirimi onunla birlikte taşınır (`licenses/mpv/libmpv.txt`, kaynağını adlandırır): paketi başkasına veren, libmpv'yi GPL altında vermiş olur.

Paketler dağıtımların denetleyicilerinin istediği gibi yapılır: program sembol tablosundan arındırılır (iyileştirilmiş bir derlemenin; `--profile dev` derlemesininki derlendiği gibi kalır), kılavuz sayfası, .deb'in Debian telif dosyası ile değişiklik günlüğü, .rpm'in grubu ile değişiklik günlüğü. Bakımcıları bildirimdeki `maintainer = "Ad <posta@example.com>"`'dır (yoksa crate'in adresi olan ilk yazarı): Debian'ın araçları bir adres ister. lintian ve rpmlint kuruluysa `--check` onları .deb (lintian'ın Debian profili) ve .rpm üzerinde çalıştırır, hataları denetimi başarısız kılar; işaretledikleri şeylerden hata değil seçim olanlar paketlerin kendisinde söylenir (.deb'in lintian istisnaları, .rpm'in spec'inin yanındaki rpmlint süzgeçleri).

Hiçbir paket bir geliştiricinin kimliğiyle imzalanmaz: bir mağazada yayımlamadan önce kendi kimliğinizle imzalayın.

## Ölçüm ve betikler

- `KOMPOZ_PROFILE=1`: kare süresinin nereye gittiği (her yavaş kare yazılır: giriş, oluşturma, yerleşim, çizim, GPU).
- `KOMPOZ_TRACE=1`: her yeniden oluşturmada neyin çalıştığı.
- `KOMPOZ_HEADLESS=1`: ekransız uygulama; `KOMPOZ_SCRIPT="wait 30; click 70 70; shot a.png; quit"` onu yönetir, ekransız platformda da gerçek platformlarda da.
- `KOMPOZ_STATE_FILE=<dosya>`: uygulamanın kaydedilen durumu kapanırken oraya yazılır, açılırken geri okunur.
