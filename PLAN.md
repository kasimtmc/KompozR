# KompozR planı

KompozR, Rust için kendi başına bir uygulama geliştirme platformu: Jetpack Compose / Compose Multiplatform'un
zihinsel modeli (oluşturulabilir işlevler, durum, akıllı yeniden oluşturma, değiştiriciler) ve adları, Compose'unkiler
gibi görünen ve davranan Material 3 bileşenleri; Linux, Windows, macOS, Android ve web tek kod tabanından, Rust ve
Kotlin yazımıyla. Kararlarını kendi amacına göre verir; davranışta başvuru, Compose'un ve taşınan kütüphanelerin
özgün davranışıdır.

**Amaç (kullanıcı, 2026-12-15):** KompozR'ı en kolay projeye katılan, en kolay derlenen, en geliştirici dostu uygulama
geliştirme platformu yapmak. Her tasarım kararı buna göre ölçülür: geliştirici eklemediği hiçbir şeyi derlemez, beklemez,
taşımaz; katmak, yazmak, derlemek, çalıştırmak hiçbir adımda darboğaz olmaz (ayrıntı: 1. bölümdeki geliştirici
deneyimi ve sürümleme ilkeleri, 20. ve 22. aşamalar).

## 1. Kararlar (2026-11-14)

| Konu | Karar |
|---|---|
| Yazım | İki yazım. Temel: Rust ve `#[kompozable]` yordamsal makrosu (Compose derleyici eklentisinin işini yapar). Üstünde: Kotlin/Compose sözdizimi, `kompoz! { … }` makrosu içinde |
| Platform | Hepsi bizim: Wayland, X11, Win32, AppKit, Android, web katmanları ve GPU arka uçları. Pencere soyutlaması ya da hazır çizim kütüphanesi (winit, wgpu, SDL) yok |
| GPU | Vulkan, Metal, WebGPU; Windows'ta seçilebilir Direct3D 11 (19. aşama); eski ve sınırlı donanım için OpenGL ES 3 / WebGL 2 (20. aşama; kullanıcının kararı 2026-12-15, eski "OpenGL ES / WebGL 2 yok" kararının yerine) |
| Metin | Saf Rust: `skrifa`/`swash` (yazı tipi okuma, glif çizimi), `harfrust` (şekillendirme), `fontique` (sistem yazı tipleri, yedek yazı tipleri) |
| Lisans | Apache 2.0; çevirilerin bağımsız yeniden yazımından sonra paket paket `MIT OR Apache-2.0` (lisans aşaması, 4. bölümde derlenmiş kütüphaneler incelemesinden önce; kullanıcının kararları 2026-12-27 ve 2026-12-31) |
| Dil sürümü | Rust 2024 baskısı, kararlı derleyici; en düşük sürüm ilk yayında sabitlenir |
| Rust yazımında çağrılar | A biçimi (Aşama 0 prototipinden): `#[kompozable]` gövdesinde Kotlin'deki gibi adlı bağımsız değişkenler (`ad = değer`), varsayılanlar ve sondaki kapanış; büyük harfli çağrılar her zaman, küçük harfli işlev ve yöntem çağrıları adlı bir değişken olduğunda kurucuya çevrilir |
| Rust yazımında adlar | İşlevler Compose'daki gibi (`Column`, `Text`), parametre ve yöntemler Rust'taki gibi (`vertical_arrangement`, `fill_max_width()`) |
| Gönderme | Her aşama bitince `main`'e gönderilir, sürekli tümleştirme yeşil olmalı |
| Kapanışların yakaladığı (Aşama 3) | `#[kompozable]` gövdesinde oluşturulabilir ve adlı çağrılara verilen kapanışlar ve `async` blokları, kullandıkları yerel değişkenlerin kopyasını alır (Kotlin'deki paylaşımın karşılığı; durumlar ve `Rc`'ler paylaşır). Başka bir kapanışın içindeki `move` kapanışları da kopyalar. Gövdenin en üstünde açıkça `move` yazılan kapanış, düz Rust'taki gibi taşır |
| Birimler (Aşama 4) | Compose'unki: yerleşim ve çizim piksel (kısıtlar ve ölçüler tam sayı piksel), `Dp`, `Sp`, `DpOffset`, `DpSize` ayrı türler, `Rect` sol/üst/sağ/alt. |
| Arayüz çekirdeğinin yapısı (Aşama 5) | Compose'unki: düğüm temelli değiştiriciler (`Modifier.Node`, zincir karşılaştırılarak düğümler yeniden kullanılır), ölçme ve yerleştirme ayrı geçişler, gerçek iç boyutlar, sağdan sola `place_relative` ile, tıklama/kaydırma/odak değiştirici düğümleri, testler anlam ağacını sorgular. Davranışta başvuru Compose. |
| Foundation'ın bir kısmı (Aşama 5) | `kompoz-foundation` Aşama 5'te açılır: Box, Row, Column, Spacer, dizilim, dolgu ve boyut değiştiricileri, clickable, focusable, selectable, toggleable (Compose'daki gibi eksiksiz). Kaydırma, tembel listeler ve geri kalanı Aşama 10'da |
| Metinden önceki testler (Aşama 5) | `kompoz-test`'te sabit bir formülle ölçülen tek satırlık bir sınama `Text`'i; satır kırma isteyen testler Aşama 6'ya kalır, Aşama 6'da gerçek `Text`'e geçilir |
| Oluşturulabilir türleri (Aşama 3) | Hiçbir şey döndürmeyen `#[kompozable]` yeniden başlatılabilir; bütün parametreleri `PartialEq` ise atlanabilir. `#[kompozable(inline)]` ve değer döndüren oluşturulabilir, çağıranın kapsamında çalışır (Compose'un satır içi oluşturulabilirleri gibi). Oluşturulabilirler yalnızca oluşturulabilir gövdelerinden (`#[kompozable]`, `kompozable_lambda!`, `kompozable_block!`) çağrılır; kimlik çağrı yerinden gelir |

"Hepsi bizim" çizgisi: işletim sisteminin kendi arayüzüne erişmek için yalnızca ince bağlama paketleri kullanılır
(`wayland-client` + `wayland-protocols`, `x11rb`, `windows`, `objc2-*`, `jni`/`ndk-sys`, `web-sys`, `ash`). Bunlar
yalnızca sistemin başlık dosyalarının karşılığıdır; pencere, olay döngüsü, giriş yöntemi, çizim, erişilebilirlik
köprüleri kendi kodumuzdur.

Depo ve dağıtım (2026-12-14): kod tek depoda kalır (androidx gibi); yayın paket paket olur (crates.io'da her
paket kendi adı ve sürümüyle, `kompoz`'da ince varsayılan ve özellik bayraklarıyla), geliştirici önce çekirdeği,
sonra eklediği kütüphaneleri indirir. Bölme kütüphane düzeyindedir (material3, adaptive, navigation, medya, mpv,
grafikler; büyükler gerekirse daha da bölünür), bileşen başına paket yoktur. SDK ve NDK gibi araç zinciri parçalarını
(platform araçları, Android NDK, imzalama, paketleme, GStreamer ve WebKit gibi isteğe bağlı çalışma zamanı parçaları)
`kompoz` aracı kurar, günceller ve listeler (`sdkmanager` gibi; `kompoz doctor`). `kompoz` aracı ayrı bir depoya
taşınır (kullanıcının kararı, 2026-12-14): kendi sürümü ve yayını olur, framework'ün paketlerine crates.io
sürümleriyle bağlanır; hazır paket deposu da onunla gider. Taşıma, 20. aşamadaki kurulabilir araç işiyle yapılır.

Geliştirici deneyimi (kullanıcının kararı, 2026-12-17; bağlayıcı ilke): KompozR, Kotlin'le uygulama yazmak gibi
kullanılır. Projeye yalnız çekirdek gelir; çekirdeğin dışındaki her şey (medya, WebView, Material 3, Coil, QR …) ayrı
bir bağımlılıktır, geliştirici ekledikçe iner ve kurulur, eklemediğini ne derler ne taşır. Bu, komut satırında ve
desteklenen her geliştirme ortamında (VS Code, JetBrains ailesi, Kate ve sonra eklenenler) aynı biçimde ve aynı
kalitede çalışır: ekleme ve çıkarma tek adımdır (`kompoz add` ya da ortamdaki düğme; `Cargo.toml`, Android'in
Gradle modülü ve izinleri, Rust dışı parçalar birlikte), tamamlama, hata gösterme, önizleme, paketleme ve bağımlılık
yönetimi her ortamda tamdır, biri tam öbürü yarım olmaz. Araçlar profesyonel bir iş olarak yapılır. İşin sonunda:
geliştirici kod yazarken arayüzü canlı görür, koda dokunmadan menülerden ve listelerden seçerek bileşen yerleştirir ve
düzenler (kod ile tasarım iki yönlü bağlı; Rust ve Kotlin dosyalarında); KompozR'ın kendi kütüphanelerini ve uyumlu
üçüncü taraf kütüphaneleri bir katalogda aratır, görür ve tek adımda projesine ekler.

Sürümleme ve uyumluluk (kullanıcının kararı, 2026-12-17; bağlayıcı ilke): çekirdek ve her kütüphane kendi sürümüyle
ayrı yayımlanır, anlamlı sürümleme kuralıyla (yama: düzeltme, ara: geriye uyumlu yenilik, ana: uyumu kıran
değişiklik). Her kütüphane hangi çekirdek aralığıyla ve hangi kardeş kütüphane sürümleriyle çalıştığını bildirir;
Cargo'nun çözdüğü kısmın dışını (Android modülleri, Kotlin tarafı, Rust dışı parçalar) bizim araçlarımız taşır ve
denetler. Uyumluluk beyanla değil sınamayla belirlenir: CI her kütüphane sürümünü çekirdeğin desteklenen
sürümleriyle derleyip dener, çıkan tablo katalogda ve araçlarda gösterilir. Birlikte denenmiş sürümlerden bir sürüm
takımı yayımlanır (Compose'un BOM'u gibi); geliştirici takımı seçerse uyumsuzlukla karşılaşmaz, tek tek sürüm seçmek
de serbesttir. Uyumsuzluk her yerde açıkça bildirilir ve çözüm önerilir: daha yeni çekirdek isteyen bir kütüphane
eklenirken "çekirdeğinle çalışan en yeni sürüm şu, onu ekleyeyim mi / çekirdeği şuna yükselteyim mi (etkilenen öbür
kütüphaneler şunlar)" sorulur; çekirdek yeni, kütüphane eskiyse uyumlu sürüme yükseltme önerilir, uyumlu sürüm
yoksa bu ve kalınması gereken çekirdek sürümü söylenir. Geliştirme ortamında bağımlılık satırında uyarı ve tek
tıkla düzeltme, komut satırında `kompoz doctor` raporu, derlemenin en başında anlaşılır bir hata (Rust ya da
bağlayıcı hatalarının arasında kaybolmadan), katalogda "projendeki çekirdekle çalışır / çalışmaz". Bir API önce en
az bir ara sürüm boyunca "kullanımdan kalkacak" diye işaretlenir; araçlar uyarır ve yerine geleni önerir.
Compose gibi (kullanıcının kararı, 2026-12-30): şemsiye `kompoz` takımın kendisidir, sürümü takımın numarasıdır
(yayının etiketi `v<kompoz'un sürümü>`); çekirdeğin paketleri tek sürümle birlikte, her kütüphane kendi sürümüyle,
yalnızca kendi değişiklikleriyle ilerler; bir kütüphanenin uyumu kırması o kütüphaneyi, ona bağımlıları ve `kompoz`'u
ilerletir, çekirdeği ve öbür kütüphaneleri değil. Kaldırma süreci zorunludur: son yayında kullanımdan kalkmamış bir
API'yi kaldıran ya da kıran değişikliği `cargo xtask api` reddeder; gerçek bir istisna `xtask/api-breaks.txt`'ye
nedeniyle yazılır.

## 2. Paket yapısı (Cargo çalışma alanı)

Compose'un modül ayrımı izlenir; Compose bilen biri neyin nerede olduğunu tahmin edebilsin. Aşağıdaki liste
ilk tasarımdır; bugün bunlara medya, çözücü, WebView, FileKit, ikon, QR ve küçük bileşen paketleri eklendi
(`crates/`). 20. aşamada paketler çekirdek ve eklenti kütüphaneleri olarak yeniden düzenlenir (1. bölümdeki
ilkeler): `kompoz` şemsiye paketi o zaman her şeyi değil, ince varsayılanda yalnız çekirdeği dışa verir, öbürleri
özellik olarak açılır; `kompoz-platform`'un medya, WebView ve çekirdek dışı platform hizmetleri kendi
kütüphanelerine taşınır; Material 3'ün simgeleri ayrı ikon paketlerindedir. Depo düzeni (20. aşama): tek çalışma
alanı, çekirdeğin paketleri `crates/core/*`, eklenti kütüphaneleri `crates/libs/*`, dil sunucusu düzenleyici
eklentilerinin yanında `editors/kompoz-lsp`.

```
kompoz                  şemsiye paket, `use kompoz::prelude::*` (20. aşamada: ince varsayılan = çekirdek)
kompoz-runtime          anlık görüntüler (MVCC), yuva tablosu, oluşturucu, yeniden başlatma kapsamları, remember,
                        etkiler, KompozitionLocal, rememberSaveable, derivedStateOf, durum listeleri/haritaları
kompoz-coroutines       kendi yürütücümüz (kare saatine bağlı), Job ve yapılandırılmış eşzamanlılık, delay,
                        withTimeout, async/await, Flow/StateFlow/SharedFlow, Channel
kompoz-macros           #[kompozable], #[derive(Route)], #[derive(Saveable)] …
kompoz-kotlin           Kotlin yazımının çevirisi (sözcük çözümleyici, ayrıştırıcı, Rust üretici) — kitaplık
kompoz-kotlin-macro     kompoz! { } makrosu (kompoz-kotlin'in ince sarmalayıcısı)
kompoz-graphics         Color ve renk uzayları, HCT ve tonal paletler, dinamik renk, geometri, Path (+ işlemler,
                        efektler), Brush, Shape, ImageVector, ImageBitmap, görüntü çözme
kompoz-text             AnnotatedString, yazı tipleri, şekillendirme, çift yönlü metin, satır kırma, TextMeasurer
kompoz-ui               LayoutNode ağacı, Constraints, Modifier düğümleri, ölçme → yerleştirme → çizme (artımlı),
                        DrawScope, graphicsLayer, görüntü listesi, işaretçi girişi, odak, tuşlar, anlam ağacı,
                        KompozHost, açılır katman, iç içe kaydırma, pencere kenar boşlukları, sağdan sola
kompoz-foundation       Box/Row/Column/FlowRow/FlexBox/Grid, Layout/SubkompozLayout, kaydırma fiziği, tembel
                        listeler ve ızgaralar, sayfalayıcılar, metin alanı, tıklanabilirlik, sürükle-bırak
kompoz-animation        özellikler, Animatable, animate*AsState, geçişler, AnimatedVisibility/Content,
                        Crossfade, animateContentSize, SharedTransitionLayout
kompoz-material3        tema, tipografi, şekiller, Material 3 1.4 + Expressive bileşenlerinin hepsi, simgeler
kompoz-navigation       Navigation 2.10: NavHost, NavController, türlü rotalar, derin bağlantılar, iç içe grafikler
kompoz-navigation3      Navigation 3: NavDisplay, NavEntry, entryProvider, NavBackStack, sahneler, sonuçlar
kompoz-navigationevent  geri ve ileri olayları (navigationevent): dağıtıcı, işleyiciler, öngörülü geri hareketi
kompoz-lifecycle        Lifecycle, ViewModel, SavedStateHandle, kayıtlı durum (savedstate)
kompoz-resources        Compose Multiplatform kaynakları: Res, resimler, yazı tipleri, dizgiler (kompoz_resources!)
kompoz-coil             AsyncImage (Coil 3'ün Compose katmanı)
kompoz-gpu              çizici çekirdeği + aygıt katmanı: Vulkan (ash), Metal (objc2-metal), WebGPU (web-sys);
                        Slang gölgelendiricilerinden üretilmiş SPIR-V / MSL / WGSL
kompoz-platform         uygulama çekirdeği (kare döngüsü, olaylar, kendi başlık çubuğumuz) + platformlar:
                        wayland, x11, win32, appkit, android (Java tarafıyla), web, headless
kompoz-test             KompozTestRule (başsız arayüz testleri), altın görüntü karşılaştırması
xtask                   geliştirme komutları: paketleme, gölgelendirici üretimi, belgeler, ekran görüntüleri
examples/showcase       vitrin: platformun bütün bileşenleri ve özellikleri
editors/                dil sunucusu ve düzenleyici eklentileri (Kotlin yazımı için)
docs/guide/{en,tr}      rehber, iki dilde
```

## 3. Rust'a özgü tasarım

- **Kimlik.** Her oluşturulabilir işlev `#[track_caller]` olur; çağrı yeri (`Location::caller()`) ve üst
  öğedeki sıra kimliktir; elle parametre eklemek yok: makro ekler.
- **Yeniden başlatma ve atlama.** `#[kompozable]` gövdeyi bir kapsama sarar; kapsam okuduğu durum değişince tek
  başına yeniden çalışır. Bağımsız değişkenleri `PartialEq` olan işlev, değişkenleri öncekine eşitse atlanır;
  karşılaştırılamayan bir değişken (kapanış vb.) işlevi yeniden başlatılabilir ama atlanamaz yapar (makro bunu
  derleme zamanında seçer).
- **Sahiplik.** `MutableState<T>` kopyalanabilir küçük bir tanıtıcıdır (anlık görüntü deposundaki kayda bir
  kimlik). Kapanışlar `move` ile yakalar; sarkan başvuru hataları derlenmez bile.
- **İş parçacıkları.** Oluşturma arayüz iş parçacığında; anlık görüntüler sayesinde arka plandan durum yazmak
  güvenli (MVCC, `Send`/`Sync` sınırlarıyla derleyicinin denetiminde).
- **Eşyordamlar.** Rust'ın `async`/`await`'i; kendi tek iş parçacıklı yürütücümüz kare saatine bağlı
  (`delay`, `withFrameNanos`). İptal, geleceği (future) bırakarak ve yapılandırılmış kapsamlarla.
- **Birimler.** Rust yazımında `16.dp()`, Kotlin yazımında `16.dp`.
- **Modifier.** Compose'daki gibi düğüm temelli (`Modifier.Node`); zincirde değişmeyen düğümler yeniden
  kullanılır.

### Aşama 0'da seçilen iki şey

İkisi de karara bağlandı (1. bölüm): Rust yazımında işlev adları Compose'daki gibi, parametre adları Rust'taki gibi;
adlı ve isteğe bağlı parametreler A biçimiyle (`#[kompozable]` gövdesinde `ad = değer`).

### Kotlin yazımı nasıl çalışacak

`kompoz! { @Kompozable fun Counter() { var count by remember { mutableStateOf(0) } … } }` bir `.rs` dosyasının
içinde durur. Makro, içeriğin özgün metnini (`Span::source_text`) kendi Kotlin sözcük çözümleyicisiyle yeniden
okur; böylece `"${if (a) "x" else "y"}"` gibi iç içe dizgi şablonları da doğru çözülür, hatalar Kotlin satırlarını
gösterir. Bilinen tek sınır: Rust'ın sözcük çözümleyicisinin hiç kabul etmediği karakterler (Kotlin'in ters tırnaklı
adları, `` `fun name` ``) makronun içine yazılamaz. Düzenleyici desteği için bir dil
sunucusu, `rust-analyzer`'ın önünde durur.

## 4. Aşamalar

Her aşama: davranışı Compose'unkiyle (ya da taşınan kütüphanenin özgün davranışıyla) karşılaştıran testler yazılır ve geçer, `cargo clippy` ve `cargo fmt` temiz,
güvensiz (`unsafe`) kod Miri'den geçer, iş parça parça ve her parça derlenip test edilerek işlenir. Bir aşama
bitmeden sonrakine geçilmez.

**Aşama 0 — Temel ve yazım prototipleri.** Çalışma alanı, lisans, `.gitignore`, sürekli tümleştirme (GitHub
Actions: Linux'ta derleme, test, clippy, fmt). Yukarıdaki iki seçim için prototipler. *Doğrulama:* prototipler
derlenir; sen biçimi seçersin.

**Aşama 1 — Çalışma zamanı.** Anlık görüntüler, yuva tablosu, oluşturucu, kapsamlar ve okuma izleme, `remember`
(çok anahtarlı), `key`, etkiler Compose'un sırasında (`DisposableEffect`, `SideEffect`, `RememberObserver`),
`KompozitionLocal`, `derivedStateOf`, `mutableStateListOf`/`mutableStateMapOf`, `rememberUpdatedState`, değişim
politikaları, `rememberSaveable` ve `Saver`. *Doğrulama:* `kompoz_tests.cpp`'nin çalışma zamanı testleri.

**Aşama 2 — Eşyordamlar ve akışlar.** Yürütücü, kare saati, `delay`, `awaitFrame`, `Job`, `async`/`Deferred`,
`coroutineScope`/`supervisorScope`, `withTimeout(OrNull)`, `LaunchedEffect`, `rememberCoroutineScope`,
`produceState`, `snapshotFlow`, `Flow`/`StateFlow`/`SharedFlow`/`Channel`, `collectAsState`.
*Doğrulama:* kotlinx.coroutines davranışını karşılaştıran eşyordam ve akış testleri.

**Aşama 3 — `#[kompozable]`.** Kimlik, yeniden başlatma, atlama, Aşama 0'da seçilen parametre biçimi.
*Doğrulama:* kimlik, yeniden başlatma ve atlama testleri + derleme hatası testleri (`trybuild`).

**Aşama 4 — Grafik temelleri.** Renk uzayları, HCT, tonal paletler, dinamik renk şemaları, geometri, `Path` ve
yol işlemleri, yol efektleri, `Brush`, `Shape` (Material şekilleri dahil), `ImageVector` (vektör çizim XML'i),
`ImageBitmap`, PNG/JPEG/WebP çözme (`png`, `image-webp`; JPEG kendi çözücümüz). *Doğrulama:* birim testleri;
HCT ve renk sonuçları Material Color Utilities ile birebir.

**Aşama 5 — Arayüz çekirdeği.** Yerleşim düğümleri, kısıtlar, artımlı ölçme ve yerleştirme, iç boyutlar,
`DrawScope`, `graphicsLayer`, görüntü listesi (yalnızca değişeni yeniden çizme), işaretçi girişi (düğüm başına
eşyordam), hareketler, odak ve tuşlar, anlam ağacı, `KompozHost`, açılır katman, iç içe kaydırma, kenar
boşlukları, sağdan sola. Başsız `KompozTestRule`. *Doğrulama:* yerleşim, hareket, odak, anlam testleri (Compose davranışı).

**Aşama 6 — Metin.** Sistem yazı tipleri ve yedek yazı tipleri, emoji, `harfrust` ile şekillendirme, tam Unicode
çift yön algoritması (UAX #9'un tamamı), satır kırma ve sözcük sınırları, `AnnotatedString`,
`TextMeasurer`, seçim, otomatik boyut, taşma. *Doğrulama:* metin testleri + Arapça, Hintçe, emoji dizileri.

**Aşama 7 — GPU çizici.** Aygıt katmanı ve çizici çekirdeği; önce Vulkan.
Slang gölgelendiricileri, `xtask shaders` SPIR-V / MSL / WGSL üretir (üretilenler depoya işlenir). Glif atlası, yol geometrisi, bulanık gölgeler, katmanlar.
*Doğrulama:* GPU testleri; çıktılar onaylı altın görüntülerle piksel piksel
karşılaştırılır (lavapipe ve gerçek GPU).

**Aşama 8 — İlk platform: Linux.** Uygulama çekirdeği, Wayland (xdg-shell, metin girişi v3, işaretçi hareketleri,
tablet, kendi başlık çubuğumuz), X11, başsız platform; koyu tema ve vurgu rengi XDG portalından, AT-SPI
erişilebilirlik köprüsü, pano, sistem yazı tipi ölçeği, dil. *Doğrulama:* ekranda çalışan Counter; platform
testleri.

**Aşama 9 — Kotlin yazımının çekirdeği.** `kompoz! { }`: sözcük çözümleyici, ayrıştırıcı, Rust üretici; Counter ve
ilk bileşenler Kotlin yazımıyla. Bundan sonra her yeni bileşen iki yazımla da test edilir.
*Doğrulama:* Kotlin yazımı testleri (her yapı Rust karşılığıyla aynı sonucu verir).

**Aşama 10 — Foundation.** Bütün yerleşimler, `SubkompozLayout` (gerçek alt oluşturma, baştan), tembel listeler,
ızgaralar, kademeli ızgaralar, sayfalayıcılar, döngüler, Android'in savurma eğrisi ve esneyen aşırı kaydırma,
yapışma, metin alanı ve yazılım klavyesi, tıklanabilirlik ve dalga efekti, etkileşim kaynakları, çapalı
sürükleme, sürükle-bırak. *Doğrulama:* Compose davranışını karşılaştıran testler.

**Aşama 11 — Animasyon.** Hepsi (bkz. paket yapısı). *Doğrulama:* Compose davranışını karşılaştıran testler.

**Aşama 12 — Material 3.** `docs/components.md`'deki her bileşen, Compose Material 3 1.4 ve Expressive
bileşenleriyle aynı ölçüler ve davranış. *Doğrulama:* testler + vitrinin onaylı başvuru
ekran görüntüleriyle karşılaştırma.

**Aşama 13 — Navigasyon, yaşam döngüsü, ViewModel.** Türlü rotalar (`#[derive(Route)]`), derin bağlantılar, iç
içe grafikler, `SavedStateHandle`, süreç bitip geri gelince durumun korunması.

**Aşama 14 — Kotlin yazımının tamamı.** Kotlin dilinin uygulama yazarken kullanılan her yapısı: veri, enum, mühürlü ve iç
sınıflar, arayüzler, nesneler, eşlik eden nesneler, soysal türler, `suspend fun`, `try`/`throw`, işleçler, uzantı
işlevleri ve özellikleri, devredilen özellikler, aşırı yüklemeler. Dil sunucusu ve düzenleyici eklentileri
(CLion, VS Code, Kate).

**Aşama 15 — Diğer platformlar.** Android (kendi Java/Kotlin tarafımız: giriş bağlantısı, erişilebilirlik,
kenar boşlukları, dinamik renk, geri hareketi; `cargo-ndk`; telefonda deneme), Windows (Win32, UI Automation,
Vulkan), web (wasm32, WebGPU), macOS (AppKit, Metal; sürekli tümleştirmede).
*Doğrulama:* her platformda vitrin; sürekli tümleştirme matrisi.

**Aşama 16 — Vitrin, araçlar, belgeler.** Vitrinin tamamı (bütün bileşenler ve özellikler), kaydedince yeniden derleyip
durumu koruyarak yeniden başlatma, önizlemeler, betikli ekran görüntüleri, kare profilleme (`KOMPOZ_PROFILE`,
`KOMPOZ_TRACE`), her platform için paketleme, README ve rehber iki dilde, değişiklik günlüğü.

**Aşama 17 — Medya.** Nucleus'un medya oynatıcısı ve motoru (her platformda: GStreamer, Media Foundation,
AVFoundation, Media3, tarayıcının `<video>`'su), oynatma listeleri, izler ve altyazılar, ses efektleri, medya oturumu
ve denetimleri, ses oynatıcı, uyarlamalı akışlar (HLS, DASH, Smooth Streaming) ve çevrimdışı indirmeler, Android'de
videonun penceresi (dış yüzey, resim içinde resim), resimler ve JPEG çözücümüz. *Doğrulama:* her platformun medya
denetimi (`media-check`), telefonda deneme.

**Aşama 18 — Kendi çözücülerimiz ve platformların eksikleri.** KompozR'ın kendi video çözücüleri (AV1: rav1d'den,
VP8/VP9, Theora) ve ses çözücüleri (Opus, Vorbis, FLAC, MP3), her motora bağlı: önce donanım ve platform, yoksa
bizimki (`ExtensionRendererMode`); kendi motorumuz (kaplar, ses yolu, görüntü sesi izler), H.273'ün bütün renkleri,
HDR10+ ve Dolby Vision, Android ve Windows'un yerel katmanları, web'de çözme işçisi (parça parça okuma, yalıtımlı
sayfada iş parçacıkları), hızlı çekirdek sayımı; medya dönüştürücü, fotoğrafların renkleri (ICC, Ultra HDR), titreşim
motoru, Vico grafikleri, kimlik doğrulama istemi; Rust yazımında `||`'sız lambdalar ve durum değişkenleri.
*Doğrulama:* çözücüler başvuru çözücüleriyle bit bit (ya da standardın payı içinde), her motorun testleri, gösterinin
başvuru resimleri, telefonda ölçüm ve deneme.

**Aşama 19 — Platform bütünleştirme.** Önce küçük işler: JNI dize yardımcıları (UTF-16, `String[]`,
`call_static_int`), Kotlin `vararg`'ının bir uygulama paketinin Rust işlevine iletilmesi, sürükle-bırakın cihazlarda
(Android'de başka uygulamalardan; Windows'ta) ve tepsiye gizlemenin Wayland, X11 ve Win32'de elle denenmesi. Sonra:
panonun değişikliğini izleme (Wayland data-control, XFixes, AddClipboardFormatListener, changeCount, Android'in
dinleyicisi); zengin bildirimler (eylemler, ilerleme, yerinde güncelleme, kaldırma; Linux, Windows, Android, macOS);
Android'de Activity olmadan çalışma (süreç düzeyinde döngü ve dağıtıcı, servisten giriş); Windows'ta yedek olarak
Direct3D 11 arka ucu ve gerçek GPU'lu Windows test planı; Android'de açılır pencere başına odak
(`isWindowFocused` bir iletişim kutusunun altında yanlış, Compose'daki gibi); tek kopya çalışma
(`on_second_instance`, Wayland'de etkinleştirme belirtecinin iletilmesi). Dosya yöneticisi Raf'ın istekleri: uzun işler
için Android ön plan servisi (iptal düğmeli ilerleme bildirimi, bildirim izni isteği), çalışma anında izin isteme
(sonucu Rust'a) ve "Tüm dosyalara erişim" (denetim, ayar ekranı, dönüşte sonuç), depolama birimleri (Android'in
`StorageManager`'ı: yol, ad, çıkarılabilir mi, toplam ve boş yer; masaüstünde bağlama noktaları), PNG, WebP ve HEIF'in
çözülürken küçültülmesi. Galeri uygulaması Sergi'nin Linux istekleri: Secret Service (ve aynı API'de gizli
depolama her platformda: Keychain, Windows Credential Manager, Android Keystore; şifreleme uygulamanın crate'leriyle), klasör izleme (inotify),
XDG kullanıcı klasörleri, deb, rpm ve AUR paketleri, Wayland ve X11'de pencere içinde mpv (masaüstünde dış yüzey ve
libmpv için çizim hedefi), bağlama bildirimli depolama birimleri; içerikten pencereyi tam ekrana alma,
"klasörde göster", başsız betikte değiştirici tuşlu fare olayları ve `= + -` tuş adları; paket bildiriminde dosya
türleri ve `Exec` alan kodu, çalışırken açılan kütüphanelerin pakete konması ya da gereksinim yazılması, paket dosyasına
uygulamanın adı, sonucunu veren bağlantı açma, başsız çalışmada medya motoru. AirLink'in KompozR'a geçişi için: QR
üretici (qrose'un `rememberQrCodePainter`'ı gibi) ve Android'de kamerayla QR okuyucu (`QrScanner`; izin bileşenin
içinde, Google ya da ML Kit'siz, çözme saf Rust), aynı süreçte yeniden kurulan Activity'ye kompozisyonun yeniden
bağlanması, Windows tepsisinde tek tıkla eylem seçeneği; Wayland'de küçültülmüş pencerenin çizmeden kompozisyona devam
etmesi; resim içinde resmin masaüstünde ve web'de de aynı API'yle
(`enterPictureInPictureMode`, `setAutoEnterEnabled` ile simge durumuna küçültülünce kendiliğinden, `rememberIsInPipMode`):
macOS'ta sistemin kendi PiP'i, web'de tarayıcının, Windows ve X11'de köşede hep üstte duran çerçevesiz pencere,
Wayland'de KDE'de layer-shell ile köşede, GNOME'da yeri compositor'ın. *Doğrulama:* her platformda testler, telefonda ve Windows bilgisayarda deneme.

**Aşama 20 — Hafiflik, hız ve sağlamlık.** İlk ve ana iş: gerçek bir çekirdek ve eklenebilir kütüphaneler
(kullanıcının kararı, 2026-12-15; SDK/NDK sahibi platform hedefinin ön koşulu). İlke (kullanıcı): hiçbir geliştirici projesine
eklemediği bir bağımlılığın derlenmesini beklemez, onu taşımaz ve uygulamasının boyutuna katlanmaz; KompozR'ı projeye
katmak, yazmak, derlemek, çalıştırmak ve başarımı hiçbir adımda darboğaz olmaz. Gereken yerde arayüzü olan araçlar
yazılır: bağımlılık ekleme ve çıkarma ve projeye katma bu aşamada, desteklenen her geliştirme ortamında; arayüzün
görsel testi, önizlemesi ve düzenlenmesi 22. aşamada (görsel tasarımcı). Aşamanın içindeki sıra: önce çekirdek ve
eklenti ayrımı, sürümleme ve uyumluluk, ayrı depoya taşınan `kompoz` aracı ve hazır paket deposu; ayrımın hemen
ardından KompozR'ın kendi API'lerinin Kotlin paket adları (`dev.kompozr.*`, yeni kütüphane düzenine göre; 19. aşamadan
ertelendi, kullanıcının kararı 2026-12-17: adlar bir kez verilsin, ayrımda yeniden değişmesin); ölçümler, dil
sunucusu, bellek güvenliği, dosya bölme, crates.io'ya hazırlık, donanım açıkları ve OpenGL ES 3 bunların üstüne
kurulur (yeni yapıya sonradan uydurulmasın diye). Bugünkü kod, çekirdeğin ayrı olarak
var olabileceği biçime getirilir; daha kolay bir yola (yalnız özellik kapıları, "şimdilik yeter" ara çözümleri)
sapılmaz. Çekirdek: çalışma zamanı, eşyordamlar, grafik, metin, arayüz, foundation, animasyon, yaşam döngüsü ve
platformun yalnız temeli (pencere, olaylar, GPU, giriş, erişilebilirlik, pano). Medya (motor, çözücüler,
HLS/DASH/Smooth Streaming, denetim ve oturum, mpv), WebView, FileKit, önizleme, Material 3 ve uyarlanabilir düzen,
ikon setleri, gezinme, kaynaklar, Coil, Vico, Markdown, zengin metin, tablo ve küçük bileşen paketleri çekirdeğin
dışındadır. Kullanıcının kararları (2026-12-19): pano ve pano izleme çekirdekte kalır; medya dört birimdir, her biri kendi paketi ve şemsiye özelliği: `media` (motor, oynatıcı, ses oynatıcı, efektler), `media-streaming` (HLS, DASH, Smooth Streaming), `media-control` (denetim ve oturum), `media-codecs` (her çözücü ayrı özellik: av1, vpx, theora, opus, vorbis, flac, mp3 …); servisler (bildirimler, tepsi, kamera ve QR, gizli bilgi deposu, biyometrik doğrulama, titreşim, depolama birimleri ve klasör izleme, tek örnek, duvar kâğıdı renkleri, resim içinde resim) ayrı kütüphanelerdir, dosya iletişim kutuları FileKit'e gider; kütüphaneler bağlayıcı bölümlerindeki bir kayıtla (eklemek yeter; açık çağrı yedek) çekirdeğe kaydolur; platform iç parçaları (dlopen, D-Bus, JNI, HTTP, günlük) ayrı bir `kompoz-platform-sys` paketindedir; video çizimi ayrı bir `kompoz-video` kütüphanesidir; Kotlin ve makro API dizini kütüphane başına parçalardır; her kütüphanenin kendi Gradle modülü ve web JS modülü vardır; tek depo (`crates/core`, `crates/libs`). Özellik kuralları: KompozR paketleri birbirinin varsayılan özelliklerini açmaz (CI denetler), paketleme, prelude, `Icons` ve Kotlin dizini açık özellikleri izler, bir özelliği açmak prelude'a yalnız ad ekler (hiçbir adı silmez ya da başka öğeye bağlamaz), çakışan adlar Rust ve Kotlin için tek tablodan çözülür, her özellik tek başına ve önemli birleşimleriyle CI'da derlenir. Ayrıntı: tasarım notları (stage20 design). Bağımlılığın yönü tersine çevrilir: `kompoz-platform` bugün medyayı, çözücüleri ve WebView'ı koşulsuz
çekiyor; bundan sonra her kütüphane kendi platform arka uçlarını (Media Foundation, GStreamer, Android Media3 köprüsü,
WebView sunucuları …) kendisi taşır ve çekirdeğe kaydolur, çekirdek onların varlığını bilmez ve hiçbir yapılandırmada
onları derlemez. Android'de her kütüphanenin Kotlin/Java sınıfları ve izinleri ayrı Gradle modülündedir (androidx'in
ayrı bileşenleri gibi); paketleme yalnız eklenen kütüphanelerin çalışma zamanı parçalarını (libmpv, GStreamer,
lavapipe …) koyar. Yayın: her kütüphane crates.io'da kendi paketi, `kompoz` şemsiyesi aynı kütüphaneleri özellik
olarak da sunar (ince varsayılan = çekirdek, `full` = hepsi; ikon temaları ve medya çözücüleri — AV1'in ayrı lisansı
ve nasm yükü dahil — tek tek seçilir); `prelude` ve `Icons` özelliğe göre açılır, ad çakışma kuralları her birleşimde
tutarlı kalır. `kompoz add <kütüphane>` / `kompoz remove` (Maven Central / Gradle bağımlılığı gibi): `Cargo.toml`,
Android modülü ve izinleri, gerekiyorsa hazır paket deposundan Rust dışı parçalar tek adımda. Makrolar ve Kotlin ön
ucu, eksik kütüphane için "bu bileşen `media` kütüphanesini gerektirir" der (API dizininde kaynak paket ve özellik).
CI: özellik birleşimleri matrisi (çekirdek yalnız, varsayılan, tek tek kütüphaneler, `full`) ve sayaç örneği için
boyut ve süre bütçesi (aşılırsa CI kırılır). Değişikliğe göre iş seçen CI (kullanıcının kararı, 2026-12-16): değişen
dosyalardan paketler, paketlerden bağımlılık grafiği üzerinden etkilenenler bulunur; yalnız onlar derlenip sınanır,
platform işleri de (macOS, Windows, Android emülatörü, web) yalnız etkilenen paketler o platformun kodunu taşıyorsa
koşar. Çekirdeğe dokunan değişiklik her şeyi sınar; bir kütüphanenin değişikliği yalnız onu ve ona bağlı olanları.
Ana dala ve etikete giden her şeyde tam CI yine koşar. Hazır paket deposu (1. bölümdeki karar; `kompoz add`'in Rust dışı parçaları buradan
gelir): uygulamayı kullananlara sistem kurulumu gerektirmeyen, geliştiricinin seçtiği parçalar (GStreamer parça
parça, WPE WebKit üç yapıda, libmpv, lavapipe). Süreler önce ve sonra ölçülür, hedefler yazılır (çekirdek
değişikliği, kütüphane değişikliği, belge değişikliği için ayrı ayrı) ve bütçe gibi denetlenir. Ölçüm önce ve sonra, `-p counter` ile tek başına: derlenen paket sayısı
(aşamanın başında 137, ayrımdan sonra 108), derleme süresi, çalıştırılabilir dosya ve APK boyutu, açılış süresi. İlk karelerin takılmaları (40–58
ms): profilde boru hattı derleme, glif çizimi, yol bölme ve
hinter süreleri ayrı ayrı, nedenin bulunup giderilmesi, ilk açılış için hazır boru hattı listesi. kompoz-lsp ve Kotlin
yazımı: uyarıların da Kotlin satırına eşlenmesi, imzaların Kotlin tipleriyle gösterilmesi, alakaya göre sıralanan
tamamlama (400 sınırı yerine), çok paketli çalışma alanında doğru `target` dizini, `.kt` satırına eşlenen hatalarla bir
`cargo xtask check`. Rehbere px↔dp dönüşümü (`Density`, `LocalDensity`) ve yazının nasıl geldiği (metin giriş oturumu
ile `KeyEvent.utf16CodePoint`, yazı alanı olmayan pencerede ne yapılacağı) bölümleri, örnek kodlarla. Bellek
güvenliği: Miri'nin saf Rust `unsafe` kullanan öbür paketlere (AV1, iş parçacıkları, çekirdek sayımı, grafik)
genişlemesi; Kotlin ayrıştırıcısı, D-Bus ve Wayland çözücüleri, XML ve yol ayrıştırıcıları, medya kapları ve çözücüleri
için fuzz hedefleri ve CI'da periyodik bir iş. Büyük dosyaların sorumluluklarına göre bölünmesi (x11 `ffi.rs`,
`composer.rs`, Kotlin `codegen`, makroların `transform.rs`, büyük medya oynatıcı dosyaları), crates.io'ya hazırlık (iç
bağımlılıklara sürüm, bağımlılık sırasıyla yayın betiği; asıl yayın her seferinde kullanıcının onayıyla). Üçüncü taraf
geliştiriciler için ekosistem: kurulabilir bir araç (`cargo install` ile; `new`, `package`, `dev`, `check`, `doctor`;
Git ya da crates.io bağımlılığıyla kurulan uygulama da paketlenebilsin), Gradle'sız Android derlemesi (kullanıcının kararı, 2026-12-18): KompozR'ın Kotlin köprü modülleri ve kullandıkları AndroidX ve Media3 kütüphaneleri her KompozR sürümüyle önceden derlenmiş (dex/AAR) gelir, kütüphane başına ayrı; APK ve AAB'yi `kompoz` aracı Android SDK'nın araçlarıyla (`aapt2`, `d8`, `zipalign`) kendisi kurar, imzayı (APK imza şeması v2/v3) kendi Rust kodumuzla atar; geliştiriciye Rust ve Android SDK yeter (Gradle, Kotlin derleyicisi ve Maven indirmesi yok); kendi Java/Kotlin kodunu ya da ek bir Android kütüphanesini katmak isteyen için Gradle yolu bir seçenek olarak kalır; ikisi de aynı uygulama bildiriminden derler, CI'da ikisi de denenir. *Doğrulama:* aynı uygulamanın iki yoldan çıkan APK'larının aynı davranması, derleme süresi ve gereken araçların önce ve sonra ölçümü. Kararlı API sözü (sürümleme ve kaldırma
süreci, en düşük Rust sürümü, CI'da API kırılma denetimi), belgelenmiş uygulama bildirimi standardı (alanların şeması,
izinler, dosya türleri, sürüm, imzalama), üçüncü taraf bileşen paketi için şablon ve kurallar. Gerçek
donanım açıkları: Windows'ta TSF ile Japonca, Çince, Korece IME, NVDA ve Ekran Okuyucusu ile UIA; Android'de
kardeşlerinin örttüğü öğelerin erişilebilirlik ağacından çıkarılması; `dev android` ve `dev web`'in gerçek cihazda ve
tarayıcıda denenmesi; tarayıcıda IME, pano ve `sessionStorage` uçtan uca testleri; Mac, Apple silicon ve VoiceOver
(bir Mac bulunduğunda); NVIDIA'nın CUDA karelerinin kopyasız alınması. Sürümleme ve uyumluluk (1. bölümdeki ilke, 2026-12-17): her paketin bildiriminde çekirdek aralığı ve kardeş kütüphane sürümleri, Android modülleri ve Rust dışı parçalar için aynı bilgi; CI'da kütüphane × çekirdek sürümü uyumluluk matrisi; birlikte denenmiş sürüm takımı (BOM gibi); `kompoz add`'in uyumlu sürümü seçmesi ya da çekirdek yükseltmesini etkilenenlerle birlikte önermesi; `kompoz doctor`'un uyumluluk raporu; derlemenin en başında anlaşılır uyumsuzluk hatası; kullanımdan kaldırma işaretleri ve uyarıları. Bağımlılık ekleme, çıkarma ve uyumluluk uyarıları desteklenen her geliştirme ortamında aynı biçimde çalışır (VS Code, JetBrains ailesi, Kate). Eski ve sınırlı donanım için OpenGL ES 3 / WebGL 2 arka ucu (kullanıcının kararı, 2026-12-15): tek arka uç, Android'de ve Linux'ta EGL ile OpenGL ES 3.0, web'de WebGL 2 (masaüstü OpenGL yok); gölgelendiriciler Slang'den GLSL ES 3.00'e (Direct3D 11'in HLSL yolu gibi); 19. aşamanın arka uç seçicisine yeni bir seçenek olarak girer, geliştirici kendisi de seçebilir. Otomatik seçim yalnız o platformda olan arka uçlar arasından yapılır (Linux: Vulkan → OpenGL ES 3 → lavapipe; Android: Vulkan → OpenGL ES 3; web: WebGPU → WebGL 2; Windows: Vulkan → Direct3D 11 → WARP → lavapipe; Apple: Metal) ve bozuk sürücü listesindeki aygıtları atlar. Sıra: önce web (WebGPU'suz tarayıcılarda uygulama bugün hiç açılmıyor), sonra Android (Vulkan'ı olmayan ya da sürücüsü sorunlu eski cihazlar), sonra Linux (eski Intel, eski sürücülü kartlar, virgl'li sanal makineler). Zayıf kalanlar belgelenir (HDR, web'de kopyasız video yok); başvuru resimleri her ortamda doğrulanır. *Doğrulama:* derleme süresi ve paket boyutu
ölçümü önce ve sonra, profil ölçümleri, fuzz ve Miri işlerinin CI'da temiz koşması, cihazlarda deneme.

**Aşama 21 — Dosya ve ses eklentileri** (kullanıcının kararı, 2026-12-15; Raf'ın ve Player'ın istekleri). 20. aşamanın
çekirdeği üzerine ayrı eklenti kütüphaneleri olarak yazılır; yalnız ekleyen derler ve taşır. Sıra: önce Raf'ın ilk
aşamasının istedikleri, sonra Player'ın en önemlileri, sonra kalanlar. *Dosya sistemi ve masaüstü kabuğu:* Linux'ta
dosya türü tespiti (shared-mime-info glob ve magic; her platformda aynı API), UDisks2 ile bağlama, ayırma ve çıkarma,
`org.freedesktop.FileManager1` hizmetini sunma (tek örnekle birlikte), freedesktop Çöp kutusu ve Windows Geri dönüşüm
kutusu, mimeapps listesiyle "birlikte aç" (belirli uygulamayla, varsayılan uygulama), simge teması araması, ortak küçük
resim önbelleği, panoda kes/kopyala ayrımı (`x-special/gnome-copied-files`), polkit ile yetkili yardımcı süreç.
Android'de SAF'ta dosya tanıtıcısıyla ve akışla okuma/yazma, yeniden adlandırma, kopyalama ve taşıma, çoklu paylaşım
(`ACTION_SEND_MULTIPLE`), tür seçimli ve seçicili "birlikte aç", `MediaScannerConnection.scanFile`, uzun işlerde
`PARTIAL_WAKE_LOCK`, APK bilgisi, simgesi ve kurulumu, `GET_CONTENT`/`OPEN_DOCUMENT` isteklerine yanıt, ana ekran
kısayolu. *Arşiv* (kullanıcının kararı, 2026-12-30; Raf'ın isteği; Raf o zamana dek saf Rust crate'leriyle
yazar, kütüphane gelince ona geçer): kendi arşiv kütüphanemiz — zip ve tar.gz/xz/zst oluşturma ve açma, içeriği
klasör gibi listeleme, ilerleme ve iptal; her biçim ayrı özellik, yalnız ekleyen derler. *Sergi'nin istekleri* (kullanıcının kararı, 2026-12-30): "birlikte aç" her platformda
aynı API ile — dosyayı (yol ya da MIME türüyle) açabilen uygulamaların listesi (adı, simgesi, varsayılan mı),
seçilen uygulamayla bir ya da birkaç dosyayı açma ve sistemin "başka uygulama seç" penceresi (Linux'ta mimeapps
listesi, `.desktop` dosyaları ve portalın OpenURI `ask`'ı; Windows'ta SHAssocEnumHandlers ve SHOpenWithDialog;
macOS'ta NSWorkspace; Android'de ACTION_VIEW, queryIntentActivities ve createChooser); duvar kağıdı yapma ayrı bir
eklenti olarak — bir resmi masaüstüne, kilit ekranına ya da ikisine, hedefin desteklenip desteklenmediği sorulabilir
(Linux'ta portalın Wallpaper'ı, Windows'ta IDesktopWallpaper ve LockScreen, macOS'ta NSWorkspace, Android'de
WallpaperManager); masaüstünde paylaşma ayrı bir eklenti olarak — Windows'ta DataTransferManager, macOS'ta
NSSharingServicePicker, Android'de paylaşım isteği, Linux'ta ortak paylaşım penceresi olmadığından "yok". Sergi'nin önerdiği başlangıç adları (aşamada kesinleşir): `shell::apps_for`,
`shell::open_with`, `shell::choose_app_for`, `set_wallpaper(path, WallpaperTarget)`, `share(files)`. *Raf'ın
ekleri* (kullanıcının kararı, 2026-12-30): "birlikte aç"ta uygulamanın kimliği ve "varsayılan yap"; Android'de
paylaşma bir ya da birçok dosya için FileProvider/content URI'leri ve okuma izniyle; duvar kağıdında Linux'ta KDE
Plasma, GNOME ve COSMIC (kilit ekranı yalnız destekleyende); "burada terminal aç" ayrı bir masaüstü özelliği olarak
(xdg-terminal-exec, `$TERMINAL`, masaüstünün varsayılanı; bulunamazsa hata); dört özelliğin her birinde "bu
platformda var mı" sorgusu, uygulama menü öğesini ona göre gösterir ya da gizler. *Ses:* AndroidX'siz Android medya oturumu (platform `MediaSession`, `Notification.MediaStyle`,
`mediaPlayback` ön plan hizmeti, kulaklık ve Bluetooth tuşları, kilit ekranı) KompozR'ın kendi MediaCodec motoru için;
Android'in MediaCodec motorunda ve Linux'ta örnek düzeyinde gerçek boşluksuz geçiş (LAME/Xing gecikme ve dolgu, MP4
iTunSMPB ve düzenleme listesi) ve isteğe bağlı çapraz geçiş; (ses etiketi okuyucusu yazmasıyla birlikte 20. aşamaya
taşındı: kompoz-audio-tags); kendi ALAC çözücümüz, AIFF/AIFF-C, DSD'den (DSF, DFF) PCM'e dönüştürme;
yeniden örneklemesiz hi-res çıkış (AAudio dosyanın hızında ve bit derinliğinde, PipeWire'a dosyanın hızı; isteğe bağlı
USB DAC'a bit-perfect); çıkış cihazı seçimi ve değişiklik olayı; (çalan sesin spektrum verisi 20. aşamaya taşındı:
kompoz-audio-spectrum); WavPack ve APE
çözücüleri. *Sergi'nin çok parçalı videosu* (kullanıcının kararı, 2026-12-31; 21. aşamanın ilk işi; taslak Sergi'yle kararlaştırıldı): kompoz-media-transformer'da en çok üç video parçası ve üç ses parçası, parça başına yerleşim (konum, boyut, saydamlık, sıra), boşluklar, geçişler (çapraz geçiş, siyaha geçiş, kaydırma), öğe başına ve bileşimin sonunda ses kısılması; önizleme için CompositionPlayer karşılığı (değişiklikte yeniden açmadan güncellenir). Katmanlar, geçişler ve önizleme iki platformda da KompozR'ın kendi GPU çizicisinde bir kez yazılır. *Android'de başka bir uygulamanın ekranını açmak* (kullanıcının kararı, 2026-12-28; 2026-12-31'de sıradaki iş): bir kompoz Intent'iyle başka bir uygulamanın etkinliğini başlatma ve başlatmadan çözümleme; kompoz-broadcast ile aynı Intent türü. *Doğrulama:* her eklentinin yalnız başına derlenmesi, testler ve başvuru dosyaları, gerçek cihazda ve
masaüstlerinde (GNOME, KDE) deneme.

**Aşama 22 — Görsel tasarımcı, katalog ve geliştirici araçları** (kullanıcının kararı, 2026-12-17; 1. bölümdeki
geliştirici deneyimi ilkesi). 20. ve 21. aşamaların çekirdeği, eklenti kaydı ve önizleme altyapısı üzerine.
*Görsel tasarımcı:* kod yazarken canlı önizleme; menülerden ve listelerden seçerek bileşen yerleştirme, taşıma ve
düzenleme; kod ile tasarım iki yönlü bağlı (tasarımdaki değişiklik koda, koddaki tasarıma), Rust ve Kotlin
dosyalarında; seçilen bileşenin parametreleri için özellik paneli (renkler ve yazı tipleri temanın değerlerinden);
Material 3 tema düzenleyicisi (renk şeması ve yazı tipleri görsel kurulur, koda yazılır); çoklu önizleme ızgarası
(telefon, tablet, masaüstü; açık ve koyu; diller; büyük yazı); tasarım anında erişilebilirlik denetimi (karşıtlık,
adsız düğme, küçük dokunma alanı); çalışan uygulamanın (cihazda ve masaüstünde) bileşen ağacı, ölçüleri ve yeniden
oluşturma sayıları. *Katalog:* KompozR'ın kendi kütüphaneleri ve uyumlu üçüncü taraf kütüphaneler aranır, görülür
ve tek adımda eklenir; her kütüphanenin kartında lisans, uygulamaya eklediği boyut, derleme süresine etkisi,
platformlar, istediği izinler, önizleme aracının çektiği görüntüler ve CI'ın sınadığı uyumluluk tablosu
("projendeki çekirdekle çalışır / çalışmaz"); uyumsuzlukta tek tıkla düzeltme; sürüm kilidi ve internetsiz
kullanım için önbellek; üçüncü taraf kütüphanelerin kataloğa girmesi için kurallar ve otomatik sınama. *Diğer
araçlar:* uygulama ikonu üretici, ikon seti tarayıcısı, yazı tipi ekleme, çeviri metinlerinin tablo hâlinde
düzenlenmesi; 20. aşamadaki `kompoz new` ve `kompoz doctor`'un
geliştirme ortamlarındaki arayüzü: şablonlu ve hedef platform seçimli yeni proje sihirbazı, eksik araç zinciri
parçalarını söyleyip onayla kuran kurulum ekranı. Hepsi desteklenen her geliştirme ortamında aynı kalitede. *KompozR Geliştirici Araçları* (kullanıcının fikri, 2026-12-18): bütün araçlar tek bir masaüstü uygulamasında, kategori kategori, KompozR'ın kendisiyle yazılır. *Proje:* uygulama bildiriminin (ad, kimlik, sürüm, ikonlar, izinler, dosya türleri, adres şemaları, platform ayarları) form olarak görülmesi ve düzenlenmesi, eklenen kütüphaneler (katalogla bağlı). *Derleme:* hedef platformlar, hata ayıklama ya da yayın, GPU arka uçları, Android'de Gradle'lı ya da Gradle'sız yol, derleme günlüğü ve hataların Rust ya da Kotlin satırına bağlanması. *Paketleme:* her platformun paket türleri tek tek seçilir (AppImage, Flatpak, deb, rpm, AUR; MSIX, MSI, taşınabilir zip; dmg, pkg; APK, AAB; web), çıktıların boyutu ve içeriği. *İmzalama:* Windows (Authenticode), Android (APK imza şeması, yükleme anahtarı), macOS (codesign, noter onayı; bir Mac ve Apple hesabı gerekir) ve Linux paketleri (GPG); anahtarlar sistemin anahtar deposunda tutulur, araç onları göstermez ve dışarı yazmaz; anahtar üretme ve yedekleme yardımcısı. *Araç zinciri:* `kompoz doctor`'un ve kurulumun arayüzü (SDK, NDK, imzalama araçları, isteğe bağlı çalışma zamanı parçaları; onayla kurulur ve güncellenir). Tasarımcı, katalog ve yukarıdaki diğer araçlar da aynı uygulamanın kategorileridir. Komut satırı (`kompoz`), geliştirme ortamı eklentileri ve bu uygulama aynı Rust çekirdeğini kullanır: biri ne yapabiliyorsa öbürleri de yapar, CI komut satırını kullanır. *Doğrulama:* her ortamda uçtan uca
testler (tasarımcının koda yazdığı değişiklik derlenir ve önizlemeyle aynı görünür), katalogun uyumluluk tablosunun
CI sonuçlarıyla aynı olması, gerçek projelerle deneme.

**Sonra (sırada, onaylı):** kendi saf Rust HTTP istemcimiz (libcurl yerine; GStreamer'ın
akış kaynağı ve Media Foundation altında HTTP'den VP9 HDR10+ da onunla), AAC-LC'nin patent durumunun doğrulanması ve
kendi AAC-LC çözücümüz, kaçınılabilir `unsafe`'in denetimi. Linux'ta HEIC/AVIF (kullanıcının kararı, 2026-12-16): AVIF kendi `kompoz-av1` çözücümüzle açılır (AV1 tek kare resimleri ve AVIF kabı; küçültülerek açma ve Coil'in kesinlik ayarı dahil, diğer platformlardaki gibi); HEIC sonra: HEVC'nin patent durumu netleşene kadar (Access Advance'in SSS'si ücretsiz indirilen yazılım için "genel olarak lisans gerekir" diyor, 2016'daki yazılım istisnası sitelerinde yok; Via LA'nın programını Aralık 2025'te satın aldılar) Linux'ta HEIC'in gömülü küçük resmi gösterilir; kendi HEVC çözücümüz ancak bu soru yanıtlanınca, varsayılan olarak kapalı ve isteğe bağlı bir eklenti olarak yazılır. Windows, macOS, Android ve web'de HEIC/AVIF platformun çözücüsüyle açılmaya devam eder. Kayan yüzeyler (kullanıcının fikri, 2026-12-14): resim içinde resmin bir video özelliği olmaktan çıkıp genel bir "Floating Surface" API'sine dönüşmesi — video oynatıcının PiP penceresi, müzik çaların küçük oynatıcısı, indirmelerin ilerleme penceresi, görüntülü görüşmenin katılımcı penceresi, sistem izleyicisi aynı pencere altyapısını kullanır, içeriği ve etkileşimi uygulama yönetir; aynı anda birden çok kayan yüzey, uygulamaya göre denetimler, birbirini ve önemli içeriği örtmeyen akıllı yerleşim, kullanıcının sabitlemesi, boyutlandırması ve arkaya göndermesi. Platformların sınırları belgelenir (Android'de uygulama başına tek PiP, web'de tek Document PiP, GNOME Wayland'de "her zaman üstte" yok); Wayland'de `xx_pip_v1` kararlı ve varsayılan olunca kullanılır. Direct3D 12 (kullanıcının kararı, 2026-12-15): 19. aşamada Windows'a Direct3D 11 arka ucu geliştiricinin seçebileceği bir seçenek olarak eklenir (varsayılan otomatik seçim); Direct3D 12 ileride bunun yanına ayrı bir seçenek olarak konabilir — Xbox gibi yalnız Direct3D 12 sunan bir hedef ya da yalnız onda olan bir özellik gerektiğinde; seçim arayüzü buna şimdiden uygun kurulur. *Öneri (onaylanmadı):* kendi medya motorumuz
(GStreamer'sız).

**Lisans aşaması — Çevirilerin bağımsız yeniden yazımı ve `MIT OR Apache-2.0`** (kullanıcının kararı, 2026-12-27; 2026-12-31'de 21. aşamanın en sonuna, aynı gün kuyruğun arkasına alındı: 0.7.0 Apache-2.0 olarak çıkar, sonra 22. aşama ve sıradaki işler, sonra lisans aşaması; en son derlenmiş kütüphaneler incelemesi). 20. aşamadaki bir denetim, KompozR'ın bazı dosyalarının Apache-2.0 lisanslı
kaynaklardan (Jetpack Compose ve öbür AndroidX kütüphaneleri, AOSP çatısı ve hwui, graphics-shapes, Coil, Compose
Multiplatform) satır satır çeviri (A sınıfı) ya da yakın uyarlama (B sınıfı) olduğunu buldu; 20. aşamada KompozR
Apache-2.0 kalır, bu dosyalar NOTICE'ta ve başlıklarında kaynaklarıyla anılır. Bu aşamada her A ve B dosyası bağımsız
olarak yeniden yazılır: aynı genel API ve aynı gözlenebilir davranış, testler geçmeye devam eder; kaynağın yapısı, özel
yardımcıları, yerel adları ve yorumları alınmaz. İş paket paket yürür; bir paketin çeviri dosyası kalmayınca lisansı
`MIT OR Apache-2.0` olur, NOTICE'taki ve başlıklarındaki anılma kaldırılır (hazır lisans değişikliği
`origin/s20-dual-license` dalında bekler: MIT lisans dosyası, README ve CONTRIBUTING metni, paketlerin lisans ifadeleri).
Denetimin diskte kaynağını bulamadıkları da tamamlanır: Vico'nun kaynakları ve üçüncü taraf Compose kütüphanelerinin
(taşınanların) kaynakları kullanıcının onayıyla indirilip aynı yolla denetlenir. Denetimin sayıları (A/B; ayrıntı:
araç notlarındaki `port-audit/ab_all.tsv`): kompoz-foundation 92/44, kompoz-material3 96/34, kompoz-animation 22/5,
kompoz-graphics 15/6, kompoz-ui 9/14, kompoz-material3-adaptive 10/8, kompoz-text 4/5, kompoz-navigation 4/5,
kompoz-navigation3 2/4, kompoz-lifecycle 2/3, kompoz-navigationevent 3/2, kompoz-animation-graphics 3/2, kompoz-test
0/3, kompoz-resources 1/2, kompoz-material-ripple 2/0, kompoz-material3-ripple 1/1,
kompoz-material3-adaptive-navigation-suite 1/1, kompoz-coil 0/1, kompoz-platform 0/1; elle bakınca bunlara 17 dosya
daha eklendi (kompoz-foundation 11, kompoz-material3 2, kompoz-ui, kompoz-lifecycle, kompoz-navigation3,
kompoz-material3-adaptive ve kompoz-material3-ripple birer; denetimin C sayıları üst sınırdır, küçük dosyaları
kaçırır: aşamanın başında her paket yeniden taranır), kompoz-audio-tags ve kompoz-richtext'in birer dosyası ise elle
bakınca C çıktı. *Doğrulama:* her paketin testleri yeniden yazımdan önce ve sonra aynı geçer; denetimin betikleri
yeniden koşunca paketin A ve B dosyası kalmaz; `cargo deny` lisans listesi. *Kullanıcının kararları (2026-12-31):* appmenu ve kde_blur'daki LGPL'li protokol tanımları LGPL kalır ve NOTICE'ta anılır (yalnız o XML'ler, kodumuz değil); yayınlanan her pakete kendi LICENSE-MIT ve LICENSE-APACHE dosyaları konur; kompoz aracı da `MIT OR Apache-2.0` olur ve iki lisans dosyasını okur; Vico'nun ve taşınan üçüncü taraf Compose kütüphanelerinin kaynak arşivleri denetim için indirilebilir (yalnız karşılaştırma için okunur, hiçbir şey kurulmaz).

**Son aşama — Derlenmiş kütüphaneler incelemesi** (kullanıcının kararı, 2026-12-29; bütün aşamalardan ve sıradaki işlerden sonra; lisans aşamasından da sonra, en son yapılan iş). KompozR'ın kendi Rust kütüphanelerinin (çekirdek, Material 3, medya ve öbürleri) uygulama geliştiricisine derlenmiş olarak sunulup sunulamayacağının incelenmesi; bugün Rust dışı parçalar (hazır paket deposu) ve Android'in köprü modülleri (dex/AAR) derlenmiş gelir, Rust kütüphaneleri her uygulamanın içinde derlenir. Rust'ın kararlı bir ikili arayüzü yoktur: derlenmiş bir kütüphane ancak aynı derleyici sürümü, hedef, özellikler ve profil için kullanılabilir; makrolar ve genel (generic) kod uygulamanın içinde derlenmek zorundadır. İncelenecek seçenekler: sürüm, hedef ve özellik takımı başına önceden derlenmiş `rlib`'ler (derleyici sürümüne sabitlenmiş, imzalı ve sağlama toplamlı, hazır paket deposu gibi), paylaşılan bir derleme önbelleği (sccache gibi, yerel ve uzak), KompozR'ın bir kısmının kararlı bir C arayüzünün arkasında `dylib` olarak verilmesi, ve yalnızca derleme süresini düşüren başka yollar (daha ince kütüphane bölümü, kodun genel olmaktan çıkarılması). Her seçenek için ölçülenler: temiz derleme ve değişiklikten sonraki derleme süresi (`-p counter`, showcase, gerçek uygulamalar), indirme boyutu, desteklenecek derleyici ve hedef sayısı, güvenlik (imza, yeniden üretilebilirlik), çevrimdışı çalışma ve hafiflik ilkesine uyum (kimse eklemediğini indirmez). *Çıktı:* ölçümlerle bir karar belgesi ve kullanıcıya bir öneri; uygulama ancak kullanıcının onayıyla. *Kullanıcının ilk cevapları (2026-12-29; aşamaya gelindiğinde yeniden sorulacak):* hedef — ilk temiz derleme, değişiklikten sonraki derleme ve GitHub'daki testlerin süresi eşit önemde; indirme — hazır parçalar yalnızca geliştirici kompoz ayarıyla isterse gelir, istemeyen bugünkü gibi kendisi derler; derleyici — geliştirici bağlanmasın, Rust'ın her kararlı sürümü için hazır parçalar yeniden üretilsin (paket sayısı ve bakım yükü ölçülüp gösterilecek); kapsam — bütün KompozR kütüphanelerinin hazır sunulması ve indirme gerektirmeyen kendi derleme hızlandırmalarımız (özellik bölümü, bağımlılık azaltma, makroların hafifletilmesi).

## 5. Baştan doğru kurulanlar

Ara çözüm olmadan baştan tam kurulan noktalar:

- Gerçek alt oluşturma (tembel listeler ve `BoxWithConstraints` Compose'daki gibi).
- Tembel listelerde `contentType`'a göre oluşturma havuzu.
- Tam Unicode çift yön algoritması (gömme ve geçersiz kılmalar dahil).
- İç içe kaydırmada `onPreFling`/`onPostFling`'in Compose'daki gibi askıya alınması.
- Yeniden oluşturma vurgulayıcısının sayaçlarının 3 saniyede sıfırlanması.

## 6. Açık sorular

Aşama sırası, "hepsi bizim" çizgisi, GPU arka uçları ve Kotlin yazımının yeri onaylandı (1. bölüm). Açık kalanlar:

1. HEVC'nin lisans durumu: Access Advance'e sorulacak; yanıta göre Linux'ta HEIC (Sonra bölümü).
2. AAC-LC'nin patent durumunun doğrulanması (Sonra bölümü).
3. Kendi medya motorumuz (GStreamer'sız): öneri, onaylanmadı.
4. crates.io adları: `kompoz`, `kompozr` ve `kompoz-*` 2026-12-17'de boştu; ilk yayında alınır (yayın her seferinde
   kullanıcının onayıyla).
