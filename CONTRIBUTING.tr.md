# KompozR'a katkı

Yardımınız için teşekkürler. Bu dosya projenin nasıl derlenip sınandığını, sürekli tümleştirmenin neyi denetlediğini, kodun ve işlemelerin (commit) burada nasıl yazıldığını anlatır. English: [CONTRIBUTING.md](CONTRIBUTING.md).

## Derlemek

```bash
scripts/install.sh --check     # sisteminizde her platform için neyin olup neyin eksik olduğu (Windows: scripts\install.ps1 -Check)
cargo build                    # bu bilgisayar için çalışma alanı
cargo test                     # sınamaları
cargo run -p counter           # küçük bir örnek; bütün bileşenler için cargo run -p showcase --release
```

- Rust'ın kararlı araç takımı web dışında her şeyi derler; web, `rust-src` ile birlikte gecelik (nightly) bir araç takımı kullanır: `cargo +nightly check-web --workspace` (`.cargo/config.toml`'daki bir kısayol).
- Öbür hedefler için denetimler: `cargo clippy --target x86_64-pc-windows-gnu`, `aarch64-linux-android`, `aarch64-apple-darwin` (her birinin hangi paketleri kapsadığı için `.github/workflows/ci.yml`'daki `cross` işine bakın).
- Çalışma alanı büyüktür. Bilgisayarınızın kaldırdığı kadar iş kullanın; projenin kendi notlarındaki `cargo -j` sınırları, bakımcıların ortak kullanılan bilgisayarı içindir, sizin için değil.

## Sınamalar

`cargo test --workspace`, ekran ya da GPU istemeyen her şeyi çalıştırır: çalışma zamanı, yerleşim, metin, Material, Kotlin yazımı (derlenmesi ve derlenmemesi gerekenlerin sınamaları da), rehberin örnekleri, ekransız arayüz sınamaları (`kompoz::test`). Sistemden daha fazlasını isteyen sınamalar bunu söyler; o şey yoksa, değişkenleri istemedikçe atlanırlar:

| Değişken | Sınamaların o zaman istediği |
| --- | --- |
| `KOMPOZ_GPU_REQUIRED=1` | bir Vulkan aygıtı (Mesa'nın yazılım sürücüsü lavapipe yeter); çizicinin `crates/kompoz-gpu/tests/golden` ile karşılaştırılan sınamaları |
| `KOMPOZ_DISPLAY_TESTS=1` | gerçek bir ekran: Wayland (Weston), X11 (Xvfb), Windows'un ve macOS'un pencereleri |
| `KOMPOZ_XKB_REQUIRED=1`, `KOMPOZ_DBUS_REQUIRED=1`, `KOMPOZ_CURL_REQUIRED=1` | Linux'ta libxkbcommon, bir D-Bus hizmeti, libcurl |
| `KOMPOZ_WPE_REQUIRED=1` | WPE WebKit (Linux'un WebView'ı) |
| `KOMPOZ_GSTREAMER_REQUIRED=1`, `KOMPOZ_MEDIA_FOUNDATION_REQUIRED=1`, `KOMPOZ_SMTC_REQUIRED=1` | GStreamer (Linux'un ortam motoru), Media Foundation ve System Media Transport Controls (Windows) |
| `KOMPOZ_RUST_ANALYZER_REQUIRED=1`, `KOMPOZ_KATE_REQUIRED=1` | dil sunucusunun sınamaları için rust-analyzer ve Kate |

Platformlara göre:

- **Linux**: yukarıdakilerin hepsi; ekran sınamaları, sürekli tümleştirmenin `linux-display` işinin yaptığı gibi Weston'da ve Xvfb'de.
- **Windows**: Windows'ta (MSVC) `cargo test`, ekran sınamaları `KOMPOZ_DISPLAY_TESTS=1` ile; Windows hedefi Linux'tan MinGW ile de denetlenir.
- **macOS**: bir Mac'te `cargo test` ve ekran sınamaları.
- **Android**: SDK ve NDK ile, bir cihazda ya da öykünücüde `cargo xtask android build|install|shots|compare|a11y`; `cargo xtask android ci-emulator`, sürekli tümleştirmenin öykünücü denetimlerini; `webview-check`, `filekit-check`, `window-check` ve `media-check` de örneklerin ve ortam motorlarının denetimlerini çalıştırır.
- **Web**: `cargo +nightly check-web --workspace`; `cargo xtask web test` (Sayaç'ın ve vitrinin görüntüleri ekransız bir tarayıcıda), `cargo xtask web webview-check` ve `web media-check` (WebView ve ortam oynatıcısı tarayıcıda) ve `cargo xtask web-gpu-test` (çizici WebGPU üzerinde).
- Saf paketlerdeki **güvensiz kod** Miri altında çalışır; Miri sınır dışı ve ilklenmemiş okumaları, takma ad (aliasing) ihlallerini ve veri yarışlarını bulur. Bir kez `rustup +nightly component add miri rust-src` ile kurulur, sonra her seferinde bir paket çalıştırılır, örneğin `cargo +nightly miri test -p kompoz-runtime --lib --test runtime --test macros` ya da `cargo +nightly miri test -p kompoz-av1 --lib`. Miri binlerce kat yavaştır: altında fazla yavaş kalan sınamalar `cfg(miri)` altında daha küçük girdiler alır (güvensiz kod içermiyorlarsa `#[cfg_attr(miri, ignore)]`), dosyalarını `tests/data`'dan okuyan sınamalar `MIRIFLAGS=-Zmiri-disable-isolation` ister. CI'ın `miri` işi hızlı kümeyi her gönderimde çalıştırır (çalışma zamanı, çözücülerin kendi sınamaları, JPEG çözücünün SSE2 kodu, çekirdek sayısı); `.github/workflows/miri-weekly.yml` yavaş kümeyi haftada bir çalıştırır (AV1 ve VP8/VP9 gerçek akışlarda bir ve iki iş parçacığıyla, GPU paketinin saf kısımları, Opus ve Theora). FFI, elle yazılmış makine kodu (assembly) ya da NEON arkasındaki kod Miri altında çalışamaz.

## Sürekli tümleştirme

`.github/workflows/ci.yml` her gönderimde ve çekme isteğinde çalışır: biçim, uyarıları hata sayan clippy, çalışma alanının sınamaları, üretilen dosyaların denetimleri (aşağıda), lavapipe üzerinde GPU sınamaları, ekran sınamaları, Miri, dil sunucusu ve düzenleyici eklentileri, öbür hedeflerin denetimleri, Android derlemesi ve öykünücüsü, Windows, macOS, web ve paketler. Bir çekme isteği, sürekli tümleştirme yeşilken birleştirilir. `.github/workflows/release.yml` paketleri yapar ve bir `v*` etiketinde GitHub sürümünü yayımlar; sürüm notları [CHANGELOG.md](CHANGELOG.md)'deki o sürümün girdisinden alınır.

## xtask komutları

`cargo xtask <görev>` (hepsi `xtask/src/main.rs`'te sayılır). Depoya işlenen dosyalar yazanların bir `--check`'i vardır (sürekli tümleştirme hepsini çalıştırır; Material üreteçlerinin okuduğu Compose kaynakları orada `.github/compose-sources.sha256`'daki sürümler ve sağlama toplamlarıyla indirilir, bir üreteci başka sürüme geçiren o dosyayı da günceller); okudukları şeyi değiştirdiğinizde yazan biçimi çalıştırın:

| Komut | Yazdığı | Kaynağı |
| --- | --- | --- |
| `cargo xtask kotlin-index` | API dizini: her paketin parçaları (`kompoz-index/macros.txt`, `kompoz-index/kotlin.txt`), şemsiye paketin `kompoz-index/umbrella.txt`, `src/prelude_picks.rs` ve `src/libraries.rs` dosyaları (`crates/kompoz/libraries.txt` tablosundan) | herkese açık API'nin kaynakları: herkese açık bir işlevi, yöntemi ya da türü değiştirdikten sonra çalıştırın |
| `cargo xtask docs` | rehberin ve README'lerin alıntıladığı örnekler | `docs/guide/examples` |
| `cargo xtask components-list` | `docs/components.md`, `docs/components.tr.md` | API dizini |
| `cargo xtask shaders` | derlenmiş gölgelendiriciler (SPIR-V, MSL, WGSL) | `crates/kompoz-gpu/shaders/*.slang` (Slang ister) |
| `cargo xtask wayland` | Wayland protokollerinin Rust'ı | XML'leri |
| `cargo xtask material3-tokens`, `material3-strings`, `adaptive-strings`, `compose-ui-strings`, `material-icons` | Material'ın belirteçleri, metinleri ve simgeleri | kitaplıkların kaynak jar'ları ve aar'ları |
| `cargo xtask tzdata` | webin saat dilimi veritabanı | `/usr/share/zoneinfo` |

Öbürleri: `showcase-shots`, `android …`, `web …`, `web-gpu-test`, `windows-dist`, `package …`, `new …`, `dev …`, `preview …`.

## Bütçeler

KompozR üzerine kurulan bir uygulamanın maliyeti `xtask/budgets.txt`'teki sayılarla sınırlanır; sürekli tümleştirmenin `linux` işi denetler:

- **Paketler** (`crates` satırları): sayaç örneğinin ve şemsiye paketin çekirdeğinin derlediği en çok paket sayısı (`cargo tree -e normal,build`). `cargo xtask budgets --check` bunları aşınca başarısız olur, bir paket sayısının altındaysa söyler.
- **İkili dosya boyutu** (`size` satırları, hedef başına): sayacın sürüm derlemesi, sembolleri ayıklanmış olarak, en çok kaydedilen bayt artı satırın toleransı (%3) kadar olabilir. `cargo xtask budgets --size` onu ana makine için sürüm kipinde derler, bir kopyasının sembollerini ayıklar, boyutu ve farkı yazar, tolerans aşılınca başarısız olur. Her satır nerede ölçüldüğünü söyler (`ci-rustc-<sürüm>` ya da `local-rustc-<sürüm>`): başka bir araç zinciri ya da bağlayıcı başka bir boyut verir, bu yüzden denetim yalnızca sayısının ölçüldüğü yerde başarısız olur (sürekli tümleştirme kendi sayısına karşı), başka yerde yalnızca uyarır. Sürekli tümleştirme sayıları, kaydedeceği satırlarla birlikte işin özetine yazar.
- **Derleme süresi** (`build-seconds` satırları): `--size`'ın ölçtüğü sürüm derlemesinin süresi; kaydedilen saniyenin satırdaki çarpanla (1,5) çarpımını aşınca bir uyarı, hiçbir zaman başarısızlık değil.

Bir bütçe, düşebildiğinde bir işlemeyle düşer. Yükseltmek bir karardır: bilerek, nedenini iletisinde söyleyen ayrı bir işlemeyle yapılır (çekirdeğin artık gerektirdiği bir kitaplık, baytlarına değen bir özellik). Sayıları güncellemek için: `cargo xtask budgets`, `crates` satırlarını `cargo tree`'nin söylediğinden yazar; `cargo xtask budgets --size --update`, ana makinenin `size` ve `build-seconds` satırlarını çalıştığı yerde ölçtüğünden yazar. Sürekli tümleştirmenin sayıları için (denetimin onu tuttuğu sayılar) `linux` işinin özetinde yazan satırları `xtask/budgets.txt`'e kopyalayın. Boyutu toleransın ötesine taşıyan bir araç zinciri güncellemesi de aynı yolla güncellenir, iletide bu söylenerek.

## Kod

- **Compose'un adları ve davranışı.** Oluşturulabilirler, sabitler ve türler Compose'daki adlarını korur (`Column`, `Arrangement.spacedBy`); Rust'ın yöntemleri ve parametreleri onların alt çizgili biçimidir (`spaced_by`, `vertical_arrangement`). API ve davranış için başvuru Compose ve özgün kitaplıklardır; KompozR bir şeyi farklı yapıyorsa kod nedenini söyler.
- **Her herkese açık API düz Rust'tan da çalışır**, `#[kompozable]` gövdelerinden ve Kotlin'den olduğu gibi: `#[named]` Compose'un adlı ve varsayılan parametrelerini verir, düz bir giriş noktası (bir `_with` biçimi, bir kurucu) her bağımsız değişkeni alır.
- **Yorumlar nedenini anlatır**: bir şeyin ne olduğunu, ne yaptığını ve neden böyle yapıldığını; İngilizce, kısa, çevresindeki paketin dilinde. Bir sonraki satırın apaçık yaptığını anlatmayın.
- **Yarım iş yok.** Gönderdiğiniz şeyde `todo!()`, `unimplemented!()`, TODO yorumu ya da yer tutucu davranış olmasın: başladığınızı bitirin, ya da dışarıda bırakıp çekme isteğinde neyin eksik olduğunu söyleyin.
- **İki yazım.** Yeni bir bileşen Rust'ta ve Kotlin yazımıyla sınanır (`crates/kompoz/tests/kotlin_*.rs`); yeni bir herkese açık API `cargo xtask kotlin-index` ister.
- **Android'in Kotlin paketleri.** Bir kütüphanenin Android sınıfları `dev.kompozr.<kütüphane>` paketindedir (crate adının her sözcüğü için bir nokta: `kompoz-storage-volumes` `dev.kompozr.storage.volumes`'tur), Gradle modülünün namespace'i de aynısıdır; yalnızca çekirdeğinkiler `dev.kompozr`'dadır. `cargo xtask android-packages --check` bunu ve Rust tarafının adını verdiği her sınıfın (`find_class`, JNI imzaları, `Java_dev_kompozr_…` sembolleri) var olduğunu denetler.
- **Sınamalar değişiklikle gelir**: bir hata düzeltmesi, düzeltmeden önce başarısız olan bir sınamayla.
- `cargo fmt --all` (deponun `rustfmt.toml`'u) ve `cargo clippy --workspace --all-targets -- -D warnings` temiz.

## İşlemeler

- Her işlemede tek bir mantıklı değişiklik; iletisi neyin neden değiştiğini İngilizce söyler: bir özet satırı, sonra okuyanın gerektirdiği kadarı.
- İletilerde katkıcı ekleri (`Co-Authored-By:`, "Generated with …") ve araç imzaları olmaz.
- Dosyaları adlarıyla ekleyin; derleme çıktısını, yerel ayarları ya da gizli bilgileri işlemeyin.

## Başvuru resimleri

Bazı sınamalar çizileni onaylanmış resimlerle karşılaştırır: çizicinin altın resimleri (`crates/kompoz-gpu/tests/golden`), vitrininkiler (`examples/showcase/reference`, açık ve koyu, 1× ve 2×; ne zaman ve neyden yapıldıklarını `REVISION` söyler), Sayaç'ın ve platformların görüntüleri. Bir resmi bir bakımcı onaylar, onu değiştiren değişiklik asla onaylamaz:

1. Değişikliği yapın; `cargo xtask showcase-shots compare`'i (ya da karşılaştıran sınamayı) çalıştırın. Farklı çıkan resimler ve farkları çalıştırmanın yanına yazılır (sürekli tümleştirme onları yapıt olarak yükler).
2. Yeni resimler doğruysa bunu çekme isteğinde, farkları ekleyerek söyleyin; başvuru resimlerini isteğin içinde değiştirmeyin.
3. Bir bakımcı baktıktan sonra onları yeniden yazar (`cargo xtask showcase-shots reference --note "<neden>"`) ve ayrı bir işlemede işler.
