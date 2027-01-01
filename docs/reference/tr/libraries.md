# KompozR üzerine kütüphaneler

KompozR'ın kendi eklentileri (Material 3, medya, WebView …) çekirdeğinin üzerindeki kütüphanelerdir ve herkes aynı biçimde bir tane yazabilir: bir bileşen paketi (bir puanlama çubuğu, bir takvim, bir grafik türü) ya da platform parçalarıyla bir hizmet (bir algılayıcı, bir ödeme sayfası). Bu sayfa böyle bir kütüphanenin uyduğu kurallardır; böylece bir uygulama onu KompozR'ın kendininkiler gibi, aynı denetimlerle ve aynı sözle ekler. In English: [libraries.md](../en/libraries.md).

`kompoz new --library <ad>` bu kurallara uyan bir tane yazar: manifesti, `prelude`'u ile bir oluşturulabilir işlev, ekransız bir test, bir README.

```bash
kompoz new --library calendar-kompoz
cd calendar-kompoz && cargo test
```

## Ad

- `kompoz`, `kompoz-*` ve `kompozr*` platformun kendi crate'lerinin adlarıdır: üçüncü bir tarafın kütüphanesi başka bir ad alır (crates.io izin verir, KompozR'ın kataloğu ve araçları vermez: bir `kompoz-` crate'ini KompozR'ınkilerden biri sayarlar).
- KompozR için olduğunu söyleyen bir ad bulunmasını kolaylaştırır: `calendar-kompoz`, `<markanız>-kompoz-charts`.
- Bir Compose kütüphanesinin aktarımı, KompozR'ın kendi aktarımları gibi, özgün olanın adını açıklamasında ve README'sinde korur ("…'in compose-ratingbar'ının KompozR aktarımı").

## Manifest

[Manifest standardının](manifest.md) paket anahtarları, `part = "library"` ve çalıştığı çekirdek:

```toml
[package]
name = "calendar-kompoz"
version = "0.1.0"
edition = "2024"
rust-version = "1.95"           # KompozR'ın en düşük Rust sürümü ya da daha yenisi
license = "Apache-2.0"          # SPDX: dosyalarınızın lisansı
description = "A month calendar for KompozR apps"
repository = "https://github.com/example/calendar-kompoz"
keywords = ["kompozr", "compose", "gui"]

[package.metadata.kompoz]
part = "library"
core = "0.7"                    # onunla derlenip test edildiği çekirdek sürümleri

[dependencies]
kompoz = { version = "0.7", default-features = false, features = ["material3"] }

[dev-dependencies]
kompoz = { version = "0.7", features = ["material3", "test"] }
```

- **`core`**, kütüphaneyi onunla derleyip test ettiğiniz çekirdek sürümleridir, Cargo'nun gereksinim sözdizimiyle; `kompoz` bağımlılığınız o çekirdeklerin test edilmiş kümelerini ister. 0.6.0'a dek bir kümenin numarası çekirdeğininkiydi; 0.7.0'dan beri `kompoz`'un sürümü kümenin kendi numarasıdır, her kümenin hangi çekirdeği taşıdığını kataloğun başlığı ve küme (`kompoz-set.txt`) söyler. Çekirdeğini almadığı bir uygulama ilk makrosunda başarısız olur ve kütüphanenizin hangi sürümünün o çekirdeği aldığını söyler (rehberin 1. bölümü, "Sürümler ve uyumluluk"). Onu yalnızca test ettiğiniz bir çekirdek için genişletin.
- **`kompoz`'a** `default-features = false` ve kullandığınız özelliklerle (`material3`, `icons`, `media` …) bağlanın, fazlasıyla değil: kütüphanenizi ekleyen uygulama sizin gerektirdiğinizi derler, başka bir şey değil. Başka bir kütüphanenin varsayılan özelliklerini asla açmayın. KompozR'ın kendi crate'leri de (`kompoz-ui`, `kompoz-material3` …) doğrudan anılabilir, her biri aynı gereksinimle; `#[doc(hidden)]` ögeleri API değildir ve haber verilmeden değişir.
- **`rust-version`**, KompozR'ın en düşük Rust sürümüdür (Rust 1.95), ya da gerekiyorsa daha yenisi.
- Cargo'nun görmedikleri, KompozR'ın kütüphanelerinde olduğu gibi yanında bildirilir: Android modülü (`[package.metadata.kompoz.android]`), web için JavaScript (`[package.metadata.kompoz.web]`), çalışırken yüklenen sistem kütüphaneleri (`[[package.metadata.kompoz.system]]`, çalışan sürümleriyle).

`kompoz doctor`, aralarında sizinki de olan uygulama paketlerinin onun çekirdeğini alıp almadığını bildirir; standardın kendi denetimi (kompoz-api-index'in `manifest::check`'i) bir manifestte neyin yanlış olduğunu söyler.

## API

- **Compose'un biçimi.** Bir oluşturulabilir işlev, Compose'un adlandırdığı gibi adlandırılmış bir `#[kompozable] pub fn`'dir (`Calendar`, `MonthHeader`), parametreleri Rust'ınkidir (`selected_date`, `on_date_click`), varsayılanı olan ilk parametre `modifier: Modifier`'dır. Varsayılanlar `#[default(…)]` ile verilir; bir durum tutucu `remember…State()`'tir; yuvalar `#[kompozable]` kapanışlardır. Kotlin imzasını, KompozR'ın crate'lerindeki gibi belge yorumuna yazın (`Kotlin: Calendar(selectedDate: LocalDate, …)`).
- **Bir `prelude`.** `pub mod prelude`, uygulamanın onunla yazdıklarını (oluşturulabilir işlevler, durumları, biçemleri ve varsayılanları) yeniden dışa açar; başka bir kütüphanenin ön yüklemesinde adı olan hiçbir şeyi açmaz: bir uygulama birkaç ön yüklemeyi birden yıldızla (`*`) alır.
- **KompozR'ınki gibi kararlı API sözü.** Anlamsal sürümleme: bir yama düzeltir, bir ara sürüm ekler, bir ana sürüm (0.x'te bir ara sürüm) uyumu kırar. Bir sürümde olan, kıran bir sürüme dek kalır ve ancak bir sürüm onu `#[deprecated(note = "use …")]` ile işaretledikten sonra gider (`#[kompozable]` işareti çağıranların andığı şeye koyar). KompozR kendi API'sini `cargo xtask api` ile ve cargo-semver-checks'in denetimleriyle (`cargo xtask semver`) denetler; bir kütüphane kendi deposunda rustdoc JSON'unun aynı karşılaştırmasını ya da `cargo-semver-checks`'i çalıştırabilir.
- **Gereksiz `unsafe` yok.** Gereken yerde her blokta nedenini söyleyin (`// SAFETY:`) ve testleri Miri altında çalıştırın.

## Kotlin sözdizimi

Uygulamalar KompozR'ı Kotlin sözdizimiyle de yazar (`kompoz_file!`, `kompoz! { … }`). Kotlin ön ucunun bir kütüphane hakkında bildiği, paketin içinde manifestin yanında gönderilen **dizin parçalarıdır**: `kompoz-index/kotlin.txt` (ögeleri, Kotlin adları, parametreleri ve varsayılanları) ve `kompoz-index/macros.txt` (makroların yeniden yazdıkları). Ön uç bunları derlerken uygulamanın bağımlılıklarında, cargo'nun okuduğu dosyalardan bulur — `Cargo.lock`, manifestler, cargo'nun yapılandırması (`[patch]` yolları ve `cargo vendor`'ın dizin kaynakları) ve cargo'nun indirdiği paketler —; hiçbir şey çalıştırmaz (derleyicinin sürecinde `cargo metadata` yok). Bir uygulamanın bağımlılığı olarak (cargo'nun git çıkışından, kayıt defterinden ya da vendor edilmiş kaynaklardan) derlenen bir kütüphane kendi bağımlılıklarını çözer — yollarından, derleyiciye verilen crate'lerden, derlemenin crate'lerinden —, uygulamanın kilit dosyasını asla okumaz; böylece her hedef dizininde, soğuk başlangıçta da aynı derlenir. Makrolar, derlenen crate'in bağımlı olduklarının parçalarını okur.

- **Kotlin paketini `kotlin.txt` içinde bildirin.** `crate` satırından sonra tek bir kayıt (alanları, her kayıtta olduğu gibi, sekmeyle ayrılır): `kotlin-package`, paket ve paketin ait olduğu Rust modülü; crate'in kendi paketi için modül boş bırakılır. Bir modül kendi başına bir paket olabilir: modülün yoluyla (`month`, `month::grid`) bir kayıt daha. Kaydı olmayan bir modül, üstündeki en yakın paketin altında Rust yoluyla içe aktarılır (`com.example.calendar.month.grid`).

  ```text
  kompoz-kotlin-index 1.3
  crate	calendar_kompoz
  kotlin-package	com.example.calendar
  kotlin-package	com.example.calendar.month	month
  ```

  Kendi başına paket olan bir modüldeki ad o paketindir (`import com.example.calendar.month.MonthHeader`), crate'in paketinin değil.
- **Paket sizindir.** Kendi ters alan adınız, küçük harfle, en az iki ad (`com.example.calendar`). Asla `dev.kompozr.*` (KompozR'ın eski kökü `plyg.kompozr.*` de değil), `androidx.*`, `kotlin.*`, `kotlinx.*`, `java.*`, `javax.*` ya da `android.*` değil: derleme, bunlardan birini sahiplenen parçayı satırını söyleyerek reddeder. Her paket bir kez, her modül bir kez. Bir uygulamanın iki kütüphanesi aynı paketi bildirirse ya da aynı tam nitelikli ada sahipse bu, ikisini de adıyla söyleyen bir derleme hatasıdır.
- **Her adın nerede olduğunu söyleyin.** Bir uygulamanın tek başına yazabildiği her adın bir `package` kaydı ve ona bir yolun ulaştığı açık modülü söyleyen bir `outside` kaydı vardır (crate'in kökü için boş): adlarınız KompozR'ın `prelude`'unda değildir; üretilen Rust onları yollarıyla anar (`::calendar_kompoz::month::MonthHeader`), uygulama da crate'inize kendi adıyla bağımlıdır.
- **Uygulamanın eline geçen.** KompozR'ın kendi paketlerinde olan her şey:
  - `import com.example.calendar.Calendar` ve `import com.example.calendar.*`, denetlenerek: pakette olmayan bir ad, onu içeren içe aktarımı söyleyen bir hatadır.
  - Yalnızca sizin kütüphanenizde olan bir ad, KompozR'ınkiler gibi, içe aktarım istemez.
  - KompozR'da da olan bir ad (`Badge`) tek başına yazıldığında KompozR'ınki olarak kalır; onu içe aktaran dosyada sizinkidir (`import com.example.calendar.Badge`). İkisi de `prelude`'da değilse tek başına ad, iki içe aktarımı da sayan bir hatadır.
  - Çalışma alanının, kütüphanenize bağımlı olmayan bir crate'inde hata neyin ekleneceğini söyler: "`Calendar` needs the `calendar-kompoz` library".
  - kompoz-lsp adlarınızı yanında paketiyle tamamlar ve içe aktarımı ekler, hızlı düzeltme olarak "Import com.example.calendar.Calendar" önerir, üzerine gelindiğinde içe aktarımı gösterir.
- **Açık alanlar.** Açık bir yapının açık bir alanı bir `field` kaydıdır (Kotlin adı, Rust adı, modülü, sahibi ve Rust türü): Kotlin onu yapının özelliği olarak okur (`block.isTight`), alanın değerinin bir kopyasını. Ona yazılmaz: yapı, Kotlin'in paylaşacağı bir Rust değeridir; uygulama değerle yeni bir tane yapar.
- **İstisnalar, beklenen kurucular, eklentilerin türleri.** Kotlin istisnası olan bir tür (`kompoz_runtime::kt::KtThrowable`'ı uygular) bir `exception` kaydıdır: adı ve fırlatıldığı Kotlin sınıfları, boşlukla ayrılmış (`exception	HttpException	ClientRequestException ServerResponseException`). Onun `Result<T, E>`'sini veren bir işlev, Kotlin'de `T` veren ve `E` fırlatan işlevdir; Rust kapanışı böyle bir `Result` veren lambda da Kotlin'de `T` verendir; `catch (e: ClientRequestException)` türün değerini alır. Başka her `Result` Kotlin'in `Result<T>`'si olarak kalır. Bir çağrının verdiği ve Kotlin'in beklediği bir tür (`IntoFuture`'ı uygular; Ktor'un istek kurucusu) `Output`'uyla bir `into-future` kaydıdır: onu veren işlev Kotlin'de askıya alınır, değeri çıktıdır. Bir özelliğin (trait), onu uygulayan bir türdeki ilişkili türü bir `assoc-type` kaydıdır (tür, özellik, ilişkili türün adı, ne olduğu): çağrı `P`'ye bir değer verdiğinde genel bir işlevin `P::Config`'i o türdür (`install(HttpTimeout) { … }` bloğunun alıcısı).
- **Biçimin bir sürümü var.** İlk satır onu söyler (`kompoz-kotlin-index 1.3`; `1.2` `exception`, `into-future` ve `assoc-type` olmadandır, `1.1` `field` olmadandır, `1`, 1.0'dır: KompozR 0.4.0'ınki, `kotlin-package` olmadan). Daha yeni bir küçük sürüm yeni kayıt türleri ekler: daha eski bir KompozR parçanızı okur, o kayıtları dışarıda bırakır. Daha yeni bir büyük sürüm okunmaz: hata KompozR'ı güncellemeyi söyler.
- **Denetleyin.** kompoz-api-index'in `fragment::check` işlevi sıkı kipinde (`fragment::Mode::Strict`) parçayı KompozR'ın CI'ının kendisininkileri denetlediği gibi denetler (`cargo xtask kotlin-index` onu KompozR'ın test kütüphanesinde çalıştırır): biçim, her kayıt, paket kuralları ve her adın `package` ile `outside` kayıtları. Onu kütüphanenizin bir testinden `kompoz-index/kotlin.txt` üzerinde çağırın; `kompoz` aracının bunun için bir komutu yoktur. Bir uygulamanın derlemesi parçayı daha hoşgörülü okur (daha yeni bir küçük sürümün kayıtlarını atlar), ama kuralların yasakladığı bir paketi reddeder.
- **Düzenleyiciler için belgeler (isteğe bağlı).** `kompoz-index/docs.txt` (ilk satırı `kompoz-docs-index 1.1`, sonra `crate`; `sample` kayıtları olmayan `1.0` da okunur), kompoz-lsp'ye öğelerinizin üzerine gelince, tamamlamada ve imza yardımında ne göstereceğini bir Kotlin okuru için yazılmış olarak verir: `doc` (öğenin modülü, sahibi, Rust adı ve tek satırlık açıklaması, içinde Kotlin'in adları), ardından `param` (bir parametrenin Kotlin adı ve açıklaması) ve `default` (`kotlin.txt`'deki Rust varsayılanı kötü okunduğunda Kotlin'in göstereceği varsayılan: bir yapı değişmezi yerine `ChartStyle()`) ve `sample` (bir örneğin işlev adı ve Compose kodu, bir `kotlin` bloğunda gösterilir; `\n` ve `\t` açıklamalardaki gibi kaçışlıdır), bir de `type` (bir türün modülü, Rust adı ve açıklaması). KompozR'ın kendi örnekleri her crate'in `samples/` klasöründeki `.kr` dosyalarıdır (`@Sample(LazyColumn) @Kompozable fun LazyColumnSample() { … }`); bir test onları derler, `cargo xtask kotlin-index` de `docs.txt`'ye taşır. Onu yalnızca düzenleyiciler okur, hiçbir derleme okumaz; onsuz bir kütüphanenin yalnızca imzaları görünür. kompoz-api-index'in `docs::check`'i onu `kotlin.txt`'ye göre denetler (her `doc` parçanın bir öğesi, her `param` ve `default` onun bir parametresi olmalı), `cargo xtask kotlin-index` de KompozR'ın test kütüphanesinde bunu yapar. Daha yeni bir küçük sürümün kayıt türlerini eski bir KompozR atlar.
- `kompoz-index/` klasörünü crate ile gönderin (`[package]` içindeki daraltılmış bir `include` onu da saymalı).
- KompozR kendi crate'lerinin parçalarını kaynaklarından yazar (`cargo xtask kotlin-index`); kendi crate'leri paket bildirmez, onlarınki kural gereği `dev.kompozr.<crate>`'tir. `kompoz` aracı üçüncü bir tarafın parçasını kaynaklarından yazmaz: kayıtları siz yazarsınız ([biçim](https://github.com/kasimtmc/KompozR/blob/main/crates/core/kompoz-api-index/src/lib.rs); KompozR'ın kendi test kütüphanesi küçük bir örnektir, `crates/core/kompoz/tests/third-party/example-charts`).

## Platform parçaları

Bir platform için kodu olan bir kütüphane (bir hizmet, yerel bir görünüm) onu kendisi taşır, asla uygulamanın içinde değil:

- **Kayıt.** `kompoz_platform_sys::library!(Library::new("calendar-kompoz").on_start(start))`: platform her kütüphanenin kurucularını başlarken bir kez, sabit bir sırayla çalıştırır; crate'e bağlı bir uygulama onu bağlar (KompozR'ın kendininkiler için bunu şemsiyenin özellikleri yapar; crate'leri doğrudan anan bir uygulama bir kez `kompoz_platform::link_libraries!(calendar_kompoz)` yazar).
- **Android.** Crate'in yanında bir Gradle modülü (`android/`), ad alanı sizin Kotlin paketiniz, `[package.metadata.kompoz.android]` içinde bildirilir; manifesti gerektirdiği izinleri ve bileşenleri bildirir, bunlar bir uygulamanınkine yalnızca uygulamada kütüphaneniz varsa birleştirilir. JNI yerel işlevlerini, KompozR'ın kütüphanelerinde olduğu gibi, kütüphanenin kurucusu kaydeder.
- **Web.** Kendine ait bir JavaScript modülü (`[package.metadata.kompoz.web] module`), platformun payından sonra yüklenir.
- **Sistem kütüphaneleri** çalışırken yüklenir (dlopen), çalışan sürümleriyle bildirilir ve yoklukları çökme değil bir bildirimdir (`required = true` değilse).
- **İzinler** yalnızca modülünüzün manifestinde ve yalnızca kullandıklarınız; her birinin neden gerektiğini README'de söyleyin.
- **GPU'da çizim.** Bir bitmap'in tuttuğu ve kütüphanenizin GPU'da çizdiği içerik, çizicinin eklenti yolundan geçer: türü için kaydedilmiş bir `kompoz_gpu::renderer::ContentDrawer` (`register_content_drawer`), bitmap'in dokusunu kendi geçişleriyle yapar. Gölgelendiricileri sizindir: `Cargo.toml` dosyanızın yanındaki `shaders/*.slang` Slang kaynakları, KompozR'ın `cargo xtask shaders <crate'inizin dizini>` komutuyla her arka uç için (SPIR-V, MSL, WGSL, HLSL, GLSL ES) `src/shaders/generated/` içine derlenir ve bunları commit'lersiniz: kütüphanenizi derlemek gölgelendirici derleyicisi istemez. Üretilen `kompoz_gpu::shaders::ShaderSource` sabitleri, yalnızca hedefin biçimlerini tutan `code()` ile bir aygıtın koduna dönüşür; böylece bir uygulama gölgelendiricilerinizi yalnızca kütüphaneniz varsa taşır. Boru hatlarınız çizicinizin durumunda yaşar. Kurallar ve testlerinizin koştuğu denetimler `kompoz_gpu::shaders` belgelerindedir (örnek kompoz-video'dur).

## Lisanslar

- `license`, dosyalarınız için bir SPDX ifadesidir; lisans metinleri crate ile gönderilir (`LICENSE` ya da `LICENSE-APACHE` ve `LICENSE-MIT`).
- Bir aktarım özgününün lisansını ve telif satırlarını korur (dosyalarda ve bir `NOTICE` içinde) ve neyden aktarıldığını söyler.
- Crate'in içinde başka bir lisansla gelen kod (bir çözücü, bir yazı tipi) bunu kendi klasöründe ve README'de söyler; bir patent lisansı (AV1'inki) ya da copyleft bir lisans (GPL) açıklamada söylenir: kütüphanenizi bağlayan bir uygulama ona bağlı olur ve `kompoz licenses` onu uygulamanın bildirimlerinde listeler.

## Testler

- `kompoz::test` ile ekransız testler (geliştirme bağımlılığı olarak `test` özelliğiyle `kompoz`): `KompozTestRule` ile oluşturun, düğümleri gösterdikleriyle ya da test etiketleriyle bulun, onlar üzerinde eylemde bulunun, neyin değiştiğini ve neyin çizildiğini denetleyin. KompozR'ın kendi testleri tek bir iş parçacığında, kendi programları olarak çalışır (`[[test]] harness = false`): şablonunkiler de öyle.
- Her oluşturulabilir işlevin bir testi vardır; bir aktarım özgününün davranışıyla karşılaştırır (onun testleri, aktarılmış olarak).
- Onu kendi CI'ınızda `core`'unun aldığı en eski ve en yeni çekirdekle, her özelliği tek başına ve hepsi birlikte, kodu olan her platformda derleyip test edin.

## Yayımlama

Onu crates.io'da her zamanki gibi yayımlayın (`cargo publish`); `kompoz-index/` klasörü, Android modülü ve web JavaScript'i paketin içindedir. Bir uygulama onu `cargo add calendar-kompoz` ile ekler. KompozR'ın [kataloğu](../../catalog.tr.md) yalnızca KompozR'ın kendi kütüphanelerini listeler; insanlar sizinkini crates.io'da, `kompozr` anahtar sözcüğüyle ve adıyla bulur.
