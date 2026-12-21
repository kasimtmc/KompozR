# KompozR'a katkı

Yardımınız için teşekkürler. Bu dosya projenin nasıl derlenip sınandığını, sürekli tümleştirmenin neyi denetlediğini, kodun ve işlemelerin (commit) burada nasıl yazıldığını anlatır. English: [CONTRIBUTING.md](CONTRIBUTING.md).

## Derlemek

```bash
scripts/install.sh --check     # sisteminizde her platform için neyin olup neyin eksik olduğu (Windows: scripts\install.ps1 -Check)
cargo build                    # bu bilgisayar için çalışma alanı
cargo test                     # sınamaları
cargo run -p counter           # küçük bir örnek; bütün bileşenler için cargo run -p showcase --release
```

- Tek çalışma alanı: `crates/core/*` her uygulamanın aldığı çekirdektir (çalışma zamanı, arayüz, foundation, grafikler, metin, animasyon, yaşam döngüsü, gezinme olayları, platform ve onun `-sys` paketi, GPU çizicisi, makrolar ve Kotlin yazımı, sınama desteği, `kompoz` şemsiye paketi); `crates/libs/*` eklenti kütüphaneleridir (Material 3, simgeler, gezinme, kaynaklar, medya ve çözücüleri, WebView, FileKit, sistem hizmetleri, bileşen kütüphaneleri …), her biri `kompoz`'un kendi özelliğiyle açılır; `editors/` dil sunucusunu (`kompoz-lsp`) ve düzenleyici eklentilerini, `examples/` uygulamaları, `xtask/` geliştirme komutlarını tutar.
- Rust'ın kararlı araç takımı (Rust 1.95 ya da daha yenisi: MSRV, bkz. "Kararlı API") web dışında her şeyi derler; web, `rust-src` ile birlikte gecelik (nightly) bir araç takımı kullanır: `cargo +nightly check-web --workspace` (`.cargo/config.toml`'daki bir kısayol).
- Öbür hedefler için denetimler: `cargo clippy --target x86_64-pc-windows-gnu`, `aarch64-linux-android`, `aarch64-apple-darwin` (her birinin hangi paketleri kapsadığı için `.github/workflows/ci.yml`'daki `cross` işine bakın).
- Çalışma alanı büyüktür. Bilgisayarınızın kaldırdığı kadar iş kullanın; projenin kendi notlarındaki `cargo -j` sınırları, bakımcıların ortak kullanılan bilgisayarı içindir, sizin için değil.

## Sınamalar

`cargo test --workspace`, ekran ya da GPU istemeyen her şeyi çalıştırır: çalışma zamanı, yerleşim, metin, Material, Kotlin yazımı (derlenmesi ve derlenmemesi gerekenlerin sınamaları da), rehberin örnekleri, ekransız arayüz sınamaları (`kompoz::test`). Sistemden daha fazlasını isteyen sınamalar bunu söyler; o şey yoksa, değişkenleri istemedikçe atlanırlar:

| Değişken | Sınamaların o zaman istediği |
| --- | --- |
| `KOMPOZ_GPU_REQUIRED=1` | bir Vulkan aygıtı (Mesa'nın yazılım sürücüsü lavapipe yeter); çizicinin `crates/core/kompoz-gpu/tests/golden` ile karşılaştırılan sınamaları |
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

`.github/workflows/ci.yml` main'e her gönderimde, her çekme isteğinde ve elle başlatıldığında çalışır: biçim, uyarıları hata sayan clippy, çalışma alanının sınamaları, üretilen dosyaların denetimleri (aşağıda), MSRV ile derleme ve API kırılması denetimi ("Kararlı API"), lavapipe üzerinde GPU sınamaları, ekran sınamaları, Miri, dil sunucusu ve düzenleyici eklentileri, öbür hedeflerin denetimleri, Android derlemesi ve öykünücüsü, Windows, macOS, web ve paketler. Bir çekme isteği, sürekli tümleştirme yeşilken birleştirilir.

**Hangi işler çalışır.** Sürekli tümleştirme, bir değişikliğin dokunduğu şeyleri sınar. İlk iş olan `changes`, `cargo xtask affected` komutunu çalıştırır. Öbür her iş, yalnızca bu işin yanıtında adı geçiyorsa çalışır:

- Değişen dosyalar, onları klasöründe tutan paketlere eşlenir. Bir dosyayı başka bir paketin klasöründen `#[path]`, `include_str!` ya da `include_bytes!` ile okuyan paketler de bu eşlemeye girer. Etkilenen paketler, derlemesinde değişen bir paket bulunanlardır. Burada paket tüm özellikleri ve geliştirme bağımlılıklarıyla, bağımlılıkları da kendilerinden istenen özelliklerle hesaba katılır. Bir kütüphanenin değişikliği kütüphanenin kendisini, şemsiye paketi ve onu açan uygulamaları etkiler; öbürlerini etkilemez.
- Çekirdekteki bir değişiklik her şeyi çalıştırır. Çekirdek, şemsiye paketin özelliksiz derlemesidir: çalışma zamanı, arayüz, temel, platform, GPU ve makro paketleri. xtask'teki bir değişiklik de, her şeyin nasıl derlendiğini belirleyen dosyalardaki bir değişiklik de her şeyi çalıştırır: `ci.yml`, `.github/actions/`, kökteki `Cargo.toml` ve `Cargo.lock`, araç zinciri, `.cargo/`. Paketlerin dışında olup hiçbir kuralın adını anmadığı bir dosya da her şeyi çalıştırır.
- Her iş, neyi sınadığını ya da derlediğini bildirir; bu, işin adımlarından çıkar: her `-p`, her örnek, bir uygulama derleyen her xtask komutu. Bir iş, bu paketlerden biri etkilendiğinde çalışır. Paketin derlemesi, işin platformu için olan derlemedir ve o hedefin bağımlılıklarıyla hesaplanır. gpu ve web-gpu işleri vitrinin sayfalarını onaylanmış resimlerle karşılaştırır: lavapipe üzerinde ve tarayıcılarda. Vitrin her kütüphaneyi gösterir. Bu yüzden herhangi bir kütüphanedeki bir değişiklik, örneğin kompoz-sonner'daki, bu işleri çalıştırır ve bu işler kütüphanenin bozulan görünüşünü yakalar. Yalnızca web'in derlediği bir paket web-gpu'yu çalıştırır, gpu'yu çalıştırmaz.
- İşletim sistemi işleri bunun dışındadır: Windows, macOS, Android ve öykünücüsü, cross, Linux ekranı ve paketler. Bu işler yalnızca değişen bir paket o işletim sisteminin kodunu taşıyorsa ya da işin kendi dosyalarından biri değiştiyse çalışır. Bir paket şunlardan birine sahipse o işletim sisteminin kodunu taşır: `cfg(target_os = …)` ya da `cfg(unix)` ile koşullanmış kod veya bağımlılıklar, bir `android/` modülü, web için JavaScript, Windows kaynakları. Çekirdek her platformu taşır. Bu işlerin sınadığı paketler yine bildirilir ve denetlenir, ama bu işleri seçmez. Nedeni şudur: bir işletim sisteminin kodunu taşımayan bir kütüphane her işletim sisteminde aynı koda derlenir. linux işi onu sınar, gpu ve web-gpu da onu çizer. İşletim sistemine göre değişen şeyler (yazı tipleri, GPU arka ucu, pencereler) çekirdekte ya da platform kütüphanelerindedir; onlardaki bir değişiklik bu işleri çalıştırır.
- linux işi yalnızca etkilenen paketleri derler ve sınar (`cargo clippy`/`cargo test -p …`). cross, Android, Windows, macOS ve web-check işlerinin çalışma alanı adımları da, işleri çalıştığında, öyle yapar. gpu ile web-gpu'nun çizdiği hiçbir uygulamaya ulaşmayan ve hiçbir işletim sisteminin kodunu taşımayan bir değişiklik (örneğin bir kılavuz örneği) yalnızca Linux işlerini çalıştırır. features işi, şemsiye paket ya da bir örnek etkilendiğinde çalışır. Miri, dil sunucusu, gölgelendiriciler ve WPE WebView işleri, kendi paketleri etkilendiğinde çalışır. Dil sunucusunun işi, Kotlin Counter etkilendiğinde de çalışır: onu gölge projesi üzerinden denetler (`cargo xtask check -p counter-kotlin`).
- Yalnızca belgeleri değiştiren değişiklikler (`docs/`, kökteki Markdown dosyaları, LICENSE, NOTICE) yalnızca `docs` işini çalıştırır (`cargo xtask docs --check`, `components-list --check`). Bir kılavuz örneği bir pakettir (`docs/guide/examples`), bu yüzden onun değişikliği belge denetimlerini ve kendi sınamalarını çalıştırır.
- Düzenleyici eklentileri kendi işlerini çalıştırır (`editors/vscode-kompozr`, `editors/jetbrains-kompozr`). İşlerin çağırdığı betikler de öyle.

Her işin neyi sınadığını ya da derlediğini gösteren çizelge tek bir yerdedir: `xtask/src/affected.rs` içindeki `JOBS`. Her paketin taşıdığı platformlar da aynı dosyadaki `PLATFORMS`'tadır. `cargo xtask affected --check` şu durumlarda başarısız olur: `ci.yml`'deki bir iş çizelgede yoksa; bir iş `changes` işine sormuyorsa; bir adım, işinin girdisinde olmayan bir paketin adını anıyorsa (`-p`, bir xtask komutunun uygulaması, bir Gradle derlemesinin paketi) ya da girdi hiçbir adımın anmadığı bir paketi listeliyorsa; etkilenen paketler üzerinde çalışan bir adım bildirilmemişse; ya da kod bir platformu koşulluyor ama paketi o platformu bildirmiyorsa. linux işi bu denetimi çalıştırır. Yeni bir iş ya da yeni bir adım, `ci.yml`'ye ve `JOBS`'a birlikte eklenir.

Bir değişikliğin neleri çalıştıracağını görmek için `cargo xtask affected` kullanılır. Bu, `origin/main`'e göre ve çalışma ağacıyla birlikte bakar. `--base <ref>` ya da `--files <yol>…` da verilebilir. Çıktı değişen ve etkilenen paketleri, her işi nedeniyle birlikte ve süre tahminini gösterir.

**Her şey çalışır:** main'e her gönderimde, bir etikette ve öntanımlı olarak elle başlatılan her çalıştırmada. Bir dalda tam çalıştırmayı zorlamak için `gh workflow run ci.yml --ref <dal>` kullanılır (ya da GitHub'da "Run workflow"). Yalnızca dalın main'e göre değişikliğini çalıştırmak için `-f selection=affected` eklenir. Başka bir tabana göre, örneğin dalın çıktığı dala göre çalıştırmak için `-f base=<dal ya da işleme>` de eklenir. Bir aşamanın dalından çıkan bir dal buna örnektir: main'e göre bakıldığında aşamanın `ci.yml`'deki kendi değişikliği her şeyi çalıştırır. Bir çekme isteği her zaman kendi tabanına göre değişikliğini çalıştırır.

**Zorunlu denetimler.** Bir değişikliğin gerekmediği bir iş atlanır. Dal koruması atlanan bir işi zorunlu tutarsa, o iş birleştirmeyi bekletir. Bu yüzden dal koruması tek bir denetimi zorunlu tutmalıdır: `ci-ok`. Bu iş en son çalışır, her işi bekler ve hiçbiri başarısız olmadıysa ya da iptal edilmediyse geçer (atlananlar geçer). Seçimin kendisi başarısız olduysa `ci-ok` da başarısız olur. Öbür işler zorunlu olarak listelenmemelidir.

**Süreler.** `xtask/ci-times.txt`, her işin seçimden önceki tam çalıştırmalardaki süresini ve her değişiklik türü için bir hedefi tutar. Türler şunlardır: `full`, `platform` (bir işletim sistemi işi çalışır: o sistemin kodunu taşıyan bir paket değişti), `packages` (bir işletim sisteminin kodunu taşımayan bir kütüphane: Linux işleri, gpu ve web-gpu), `docs` ve `other`. Son iş olan `ci-times`, çalıştırmanın duvar saati süresini ve çalıştırıcı dakikalarını ölçer ve bunları özete yazar. Türünün hedefini aşmak bir uyarıdır, asla bir başarısızlık değildir. Bütçelerde olduğu gibi, bir hedef bir işlemeyle düşer; yükselmesi ise nedeni işleme iletisinde yazılarak olur. `.github/workflows/release.yml` paketleri yapar ve bir `v*` etiketinde GitHub sürümünü yayımlar; sürüm notları [CHANGELOG.md](CHANGELOG.md)'deki o sürümün girdisinden alınır.

## xtask komutları

`cargo xtask <görev>` (hepsi `xtask/src/main.rs`'te sayılır). Depoya işlenen dosyalar yazanların bir `--check`'i vardır (sürekli tümleştirme hepsini çalıştırır; Material üreteçlerinin okuduğu Compose kaynakları orada `.github/compose-sources.sha256`'daki sürümler ve sağlama toplamlarıyla indirilir, bir üreteci başka sürüme geçiren o dosyayı da günceller); okudukları şeyi değiştirdiğinizde yazan biçimi çalıştırın:

| Komut | Yazdığı | Kaynağı |
| --- | --- | --- |
| `cargo xtask kotlin-index` | API dizini: her paketin parçaları (`kompoz-index/macros.txt`, `kompoz-index/kotlin.txt`), şemsiye paketin `kompoz-index/umbrella.txt`, `src/prelude_picks.rs` ve `src/libraries.rs` dosyaları (`crates/core/kompoz/libraries.txt` tablosundan) | herkese açık API'nin kaynakları: herkese açık bir işlevi, yöntemi ya da türü değiştirdikten sonra çalıştırın |
| `cargo xtask docs` | rehberin ve README'lerin alıntıladığı örnekler | `docs/guide/examples` |
| `cargo xtask components-list` | `docs/components.md`, `docs/components.tr.md` | API dizini |
| `cargo xtask shaders` | derlenmiş gölgelendiriciler (SPIR-V, MSL, WGSL) | `crates/core/kompoz-gpu/shaders/*.slang` (Slang ister) |
| `cargo xtask wayland` | Wayland protokollerinin Rust'ı | XML'leri |
| `cargo xtask material3-tokens`, `material3-strings`, `adaptive-strings`, `compose-ui-strings`, `material-icons` | Material'ın belirteçleri, metinleri ve simgeleri | kitaplıkların kaynak jar'ları ve aar'ları |
| `cargo xtask tzdata` | webin saat dilimi veritabanı | `/usr/share/zoneinfo` |
| `cargo xtask versions` | her paketin `[package.metadata.kompoz]`'u (bölümü, çalıştığı çekirdek, `build.gradle.kts`'ten Android modülü), kütüphanelerin kendi sürümleri, başka bir KompozR paketine her bağımlılığın sürümü, şemsiyenin `kompoz-set.txt`'i ve `compat-matrix.txt`'i, kompoz-resources'un XML okuyucusunun kompoz-macros'taki kopyası | bildirimler: bir sürümü, bir bağımlılığı ya da bir Android modülünü değiştirdikten sonra çalıştırın |

Öbürleri: `showcase-shots`, `android …`, `web …`, `web-gpu-test`, `windows-dist`, `package …`, `new …`, `dev …`, `preview …`, `compat`, `publish …`, `api`, `msrv`, `manifests` ("Kararlı API").

## Sürümler ve yayımlama

KompozR anlamlı sürümleme kuralına uyar (PLAN.md, 1. bölüm): çekirdek ve her kütüphane kendi sürümüyle yayımlanır; yama düzeltir, ara sürüm uyumlu yenilik getirir, ana sürüm (0.x'te ara sürüm) uyumu kırar.

- **Çekirdek** `crates/core/*`'dır: tek sürüm, çalışma alanınınki (`[workspace.package] version`). `kompoz-runtime` `kompozr-core`'a `links` eder; bir uygulamanın bağımlılık çizgesinde tek çekirdek olur.
- **Bir kütüphanenin** (`crates/libs/*`) bildiriminde kendi `version`'ı vardır; bir kütüphanenin paketleri (`crates/core/kompoz/libraries.txt`) tek sürümlüdür. `[package.metadata.kompoz]`'u `part = "library"` ve çalıştığı çekirdek sürümlerini, `core = "<gereksinim>"`'i söyler; çekirdeğin paketlerine bağımlılıkları bu gereksinimi, öbür kütüphanelere bağımlılıkları onların sürümlerini ister (geliştirme bağımlılıklarının sürümü yoktur: Cargo onları yayımlanan bildirimden çıkarır). Araç (`editors/kompoz-lsp`) da `part = "tool"` ile aynıdır.
- **Cargo'nun görmediği** yanında bildirilir: `[package.metadata.kompoz.android]` (Android modülünün `build.gradle.kts`'inden yazılır: ad alanı, SDK düzeyleri ve Maven paketleri; her modülde tek SDK düzeyi ve bir Maven grubunun tek sürümü), `[package.metadata.kompoz.web]` (JavaScript'i), `[[package.metadata.kompoz.system]]` (çalışırken yüklediği her sistem kütüphanesi: adı, çalışan sürümleri, platformları, dosyaları, onsuz hata verip vermediği).
- **Denenmiş takım** (`crates/core/kompoz/kompoz-set.txt`, şemsiyeyle yayımlanır) her paketin sürümünü ve bildirimini tutar; **uyumluluk tablosu** (`crates/core/kompoz/compat-matrix.txt`) CI'ın derlediği her (paket sürümü, çekirdek sürümü) çiftini: çalışma alanınınkiler ve her yayınla çaprazlananlar (ağacında takım olan bir `v*` etiketi). `cargo xtask compat` çaprazlananları derler (`linux` işi, etiketleri çektikten sonra; `--list` gösterir, `--all` çalışma alanınınkileri de derler); başarısız bir çift CI'ı başarısız kılar, çözüm ya paketin `core`'unu daraltmak ya da kodu düzeltmektir. kompoz-api-index'in `compat` modülü ikisini de `kompoz` aracı için okur (`kompoz add`, `kompoz doctor`).

`cargo xtask versions` hepsini bildirimlerden yazar, `--check` (`linux` işi) bir fark olunca başarısız olur. Bir sürümü değiştirmek için: `cargo xtask versions --set core 0.4.0` (çekirdek; `core`'u yenisini almayan kütüphaneye yenisi yazılır, söylenir, derlenip sınanmalıdır), `--set media 0.3.1` (bir kütüphanenin paketleri), `--set kompoz-qr 0.3.1` (tek paket).

**Kullanımdan kaldırma.** Herkese açık bir API kaldırılmadan önce en az bir ara sürüm boyunca `#[deprecated(note = "use X")]` ile işaretlenir (Kotlin dosyasında Kotlin'in `@Deprecated`'ı); `#[kompozable]` ve `#[named]` işareti çağıranların adlandırdığı öğeye koyar, her kullanım Rust'ta da Kotlin yazımında da uyarır. Kaldırmak uyumu kıran bir değişikliktir, CHANGELOG'a yazılır.

**Yayımlamak** bir bakımcının kararıdır, CI'ın asla değil. `cargo xtask publish --list` paketleri bağımlılık sırasıyla yazar; `--dry-run` (`linux` işi) her paketin dosyalarını (dizin parçaları, Android modülü, web JavaScript'i; şemsiyenin takımı ve tablosu), açıklamasını ve lisansını denetler, her `.crate`'i (crates.io'nun 10 MiB'ının altında) yayımlamadan yapar; `--dry-run --verify`, `cargo publish`'in önce yaptığı gibi her birini `.crate`'inden derler de. `cargo xtask publish --yes` temiz bir ağaçtan bu sırayla yayımlar, crates.io'da zaten olan sürümü atlar (crates.io yeni paketlerin yayımlanma hızını sınırlar: durunca yeniden çalıştırın ya da `--from <paket>`). İki paketin derlediği bir kaynak her birine kopyalanır (paketin dışına giden `#[path]` yayımlanınca pakette yoktur); `cargo xtask versions` kopyaları aynı tutar.

## Kararlı API

Bir sürümün içerdiği bir sözdür; CI onu korur:

- **MSRV.** KompozR Rust 1.95 ya da daha yenisiyle derlenir: çalışma alanının `rust-version`'ı (`[workspace.package]`, her paket onu devralır). Bağımlılıkların en yeni `rust-version`'ıdır (`cargo xtask msrv` hangisi olduğunu söyler); her clippy çalışmasının parçası olan `incompatible_msrv` denetimi ondan yeni bir standart kütüphane API'sini yakalar, CI'ın `msrv` işi de çalışma alanını tam o derleyiciyle derler (dilin özellikleri). Yalnızca bir ara sürümle (0.x'te bir ara sürüm) yükseltilir, asla bir yamayla değil, ve CHANGELOG'da söylenir. `cargo xtask msrv --check` (`linux` işi) her paketin onu devraldığını, hiçbir bağımlılığın daha yeni bir Rust istemediğini, `ci.yml`'daki `MSRV`'nin aynı olduğunu ve belgelerin onu söylediğini denetler.
- **Herkese açık API.** Bir sürümün içerdiği, uyumu kıran bir sürüme (0.x'te bir sonraki ara sürüme) dek kalır ve ancak bir sürüm onu `#[deprecated]` ile işaretledikten sonra gider (yukarıda "Kullanımdan kaldırma"). `cargo xtask api` (CI'ın `api` işi) her paketin herkese açık API'sini son sürümünkiyle (en yeni `v*` etiketi), şemsiyenin özellik tablosunun her takımı altında (yalnız çekirdek, her özellik tek başına, başlıca birleşimler, `full`) karşılaştırır: web'in sabitlenmiş gecelik araç takımında rustdoc'un JSON'u, her herkese açık yol imzasıyla, yeniden dışa açmalar paketler arasında izlenerek. Kaldırılan (ya da gerekmediği bir özelliğin arkasına konan: "gated") ya da imzası değişen bir yol bir kırılmadır: sürümde kullanımdan kaldırılmış olan gidebilir; başka her biri nedeniyle `xtask/api-breaks.txt`'ye yazılmalıdır (`<removed|gated|changed|any> <yol kalıbı> <neden>`, değişiklikle birlikte gözden geçirilir; dosya her sürümden sonra yeniden başlar). Kırılması olan bir paket yayımlanırken uyumu kıran bir sürüm almalıdır: sürümü hâlâ yayımlanmış olanınkiyken görev hangisi olduğunu söyler (`its next release is a breaking one (0.4.0)`); yayımlanmışınkiyle uyumlu bir sürüm (0.3.0'dan sonra 0.3.1) görevi başarısız kılar. `--list` özellik takımlarını yazar, `--base <etiket>` başka bir sürümle karşılaştırır; raporun tamamı `target/api/report.txt`'dir. Denetlenen API, çalıştığı makinenin API'sidir (CI'da Linux'unki).
- **Bildirimler.** `cargo xtask manifests --check` (`linux` işi) her paketin `[package.metadata.kompoz]`'unu manifest standardına göre ([docs/reference/tr/manifest.md](docs/reference/tr/manifest.md): anahtarları, türleri ve değerleri, bir uygulamanın andığı dosyalar) ve sayfasının iki dilde de her anahtarı andığını denetler; `--keys` onları listeler. Üçüncü tarafların kütüphaneleri [kütüphanelerin kurallarına](docs/reference/tr/libraries.md) uyar.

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
- **İki yazım.** Yeni bir bileşen Rust'ta ve Kotlin yazımıyla sınanır (`crates/core/kompoz/tests/kotlin_*.rs`); yeni bir herkese açık API `cargo xtask kotlin-index` ister.
- **Android'in Kotlin paketleri.** Bir kütüphanenin Android sınıfları `dev.kompozr.<kütüphane>` paketindedir (crate adının her sözcüğü için bir nokta: `kompoz-storage-volumes` `dev.kompozr.storage.volumes`'tur), Gradle modülünün namespace'i de aynısıdır; yalnızca çekirdeğinkiler `dev.kompozr`'dadır. `cargo xtask android-packages --check` bunu ve Rust tarafının adını verdiği her sınıfın (`find_class`, JNI imzaları, `Java_dev_kompozr_…` sembolleri) var olduğunu denetler.
- **Sınamalar değişiklikle gelir**: bir hata düzeltmesi, düzeltmeden önce başarısız olan bir sınamayla.
- `cargo fmt --all` (deponun `rustfmt.toml`'u) ve `cargo clippy --workspace --all-targets -- -D warnings` temiz.

## İşlemeler

- Her işlemede tek bir mantıklı değişiklik; iletisi neyin neden değiştiğini İngilizce söyler: bir özet satırı, sonra okuyanın gerektirdiği kadarı.
- İletilerde katkıcı ekleri (`Co-Authored-By:`, "Generated with …") ve araç imzaları olmaz.
- Dosyaları adlarıyla ekleyin; derleme çıktısını, yerel ayarları ya da gizli bilgileri işlemeyin.

## Başvuru resimleri

Bazı sınamalar çizileni onaylanmış resimlerle karşılaştırır: çizicinin altın resimleri (`crates/core/kompoz-gpu/tests/golden`), vitrininkiler (`examples/showcase/reference`, açık ve koyu, 1× ve 2×; ne zaman ve neyden yapıldıklarını `REVISION` söyler), Sayaç'ın ve platformların görüntüleri. Bir resmi bir bakımcı onaylar, onu değiştiren değişiklik asla onaylamaz:

1. Değişikliği yapın; `cargo xtask showcase-shots compare`'i (ya da karşılaştıran sınamayı) çalıştırın. Farklı çıkan resimler ve farkları çalıştırmanın yanına yazılır (sürekli tümleştirme onları yapıt olarak yükler).
2. Yeni resimler doğruysa bunu çekme isteğinde, farkları ekleyerek söyleyin; başvuru resimlerini isteğin içinde değiştirmeyin.
3. Bir bakımcı baktıktan sonra onları yeniden yazar (`cargo xtask showcase-shots reference --note "<neden>"`) ve ayrı bir işlemede işler.
