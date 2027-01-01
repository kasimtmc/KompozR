# Manifest standardı

Bir KompozR paketi ne olduğunu `Cargo.toml`'unda söyler: Cargo'nun kendi `[package]` alanlarıyla ve KompozR'ın tablosu `[package.metadata.kompoz]` ile. Bu tablo iki tür pakette bulunur:

- **bir uygulama**: her platformdaki kimliği ve paketlerinin onun hakkında söyledikleri (`kompoz package` bunları okur; `app_id!()` kimliğini, `app_updates!()` kendini nereden güncellediğini derleme anında okur);
- **bir KompozR paketi**, yani `part` anahtarı olan paket: platformun çekirdeğinin bir crate'i, bir eklenti kütüphanesi (KompozR'ın kendisininki ya da üçüncü bir tarafınki, bkz. [kütüphaneler](libraries.md)) ya da bir araç: ne olduğu, hangi çekirdekle çalıştığı ve Cargo'nun onda görmedikleri (Android modülü, web için JavaScript'i, yüklediği sistem kütüphaneleri).

Standart, platformdaki tek bir tablodur (kompoz-api-index'in `manifest` modülü; `kompoz` aracı da bu crate'e bağlıdır): `cargo xtask manifests --check` (CI'ın linux işi) deponun her manifestini ona göre denetler, bu sayfanın iki dilde de her anahtarı andığını da. Standardın bilmediği bir anahtar hatadır ve en yakın bilinen anahtar önerilir (`mime_type`? `mime_types`), böylece bir yazım hatası sessizce yok sayılmaz; yanlış türde bir değer ya da anahtarın almadığı bir değer de hatadır. In English: [manifest.md](../en/manifest.md).

## Bir uygulama

```toml
[package]
name = "notes"
version = "1.2.0"                 # uygulamanın her platformdaki sürümü
description = "Notes, kept in sync across your devices."
license = "MIT"
authors = ["Ada Lovelace <ada@example.com>"]
homepage = "https://example.com/notes"
edition = "2024"

[dependencies]
kompoz = { version = "0.7", features = ["material3", "icons"] }

[package.metadata.kompoz]
id = "com.example.notes"
name = "Notes"
summary = "Notes, kept in sync"
developer = "Example Ltd."
maintainer = "Ada Lovelace <ada@example.com>"
icons = ["icons/icon-16.png", "icons/icon-32.png", "icons/icon-48.png", "icons/icon-256.png"]
categories = ["Office", "Utility"]
mime_types = ["text/markdown", "x-scheme-handler/notes"]
opens = "uris"
include = ["assets"]
licenses = ["fonts/OFL.txt"]

[package.metadata.kompoz.android.queries]
packages = ["com.example.gallery"]  # açtığı diğer uygulamalar (Android 11+'ın paket görünürlüğü)
intents = [{ action = "android.intent.action.VIEW", scheme = "geo" }]  # uygulamalarını listelediği niyetler

[package.metadata.kompoz.linux]
appimage_update = "gh-releases-zsync|example|notes|latest|notes-*-linux-x86_64.AppImage.zsync"  # AppImage'ının güncellemelerinin yeri
dbus_services = ["org.freedesktop.FileManager1"]  # veri yolunun onu başlattığı D-Bus adları

[package.metadata.kompoz.updates]
github = "example/notes"          # kendini sürümlerinden güncellediği depo
prereleases = false               # ön sürümler de (varsayılan false)
public_key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3"  # signify'ınki: sürümlerinin SHA256SUMS dosyası onunla imzalı
```

### Cargo'nun alanları

| Alan | KompozR'ın ondan yaptığı |
|---|---|
| `name` | programın adı; aşağıdaki `name` verilmediğinde uygulamanın adı (baş harfi büyük) |
| `version` | uygulamanın her yerdeki sürümü: AppStream'in sürüm kaydı, .deb, .rpm ve AUR paketlerininki, macOS'un `CFBundleShortVersionString` ve `CFBundleVersion` değerleri, Windows'un dosya ve ürün sürümü (derleme betiğinin kaynakları), Android'in `versionName` değeri. Anlamsal sürümleme (`1.2.0`) |
| `description` | paketlerin uzun açıklaması; `summary` verilmediğinde ilk cümlesi özettir |
| `license` | paketlerin lisansı (bir SPDX ifadesi) |
| `authors` | `maintainer` verilmediğinde bakımcı (adresi olan ilk yazar) |
| `homepage`, `repository` | AppStream'in ve paketlerin ana sayfası (ana sayfa yoksa depo) |

### `[package.metadata.kompoz]`

KompozR'ın kendi deposundaki bir uygulama için her anahtar isteğe bağlıdır; deponun dışında uygulamayı paketlemek için `id` gerekir.

| Anahtar | Tür | Varsayılan | Ne olduğu |
|---|---|---|---|
| `id` | metin | (yok) | Uygulamanın kimliği, üç ya da daha çok parçalı ters DNS (`com.example.notes`; harfler, rakamlar ve `_`, `-` son parçada olmaz): Wayland'in `app_id`'si, X11'in `WM_CLASS`'ı, Windows'un AppUserModelID'si, masaüstü girdisinin ve AppStream'in kimliği, Flatpak'inki, macOS'un paket kimliği, Android'in uygulama kimliği. `kompoz::app_id!()` onu derleme anında okur, böylece çalışan uygulama ile paketleri aynı kimliği söyler. Sizindir: uygulama yayımlandıktan sonra asla değiştirmeyin |
| `name` | metin | paketin adı | İnsanların gördüğü ad: menüler, pencere listesi, mağazalar, macOS paketi |
| `summary` | metin | açıklamanın ilk cümlesi | Ne olduğunu söyleyen tek satır (AppStream, .deb, .rpm) |
| `developer` | metin | kimliğin alan adı | Onu yapan (AppStream'in geliştiricisi, macOS'un telif satırı) |
| `maintainer` | metin | adresi olan ilk yazar | `Ad <posta@example.com>`: .deb, .rpm ve AUR paketlerinin bakımcısı (Debian'ın araçları bir adres ister) |
| `icons` | metinler | `icons/*.png` | Simgeleri: manifestin yanındaki kare PNG dosyaları (16, 32, 48, 256 piksel ve daha büyükleri); her platform gereken boyutları alır (Windows'un .ico'su, macOS'un .icns'i, masaüstünün hicolor teması, Android'in başlatıcısı); `kompoz::app_icon!()` birini derleme anında programa gömer (en az 128 piksel genişliğindekilerin en küçüğünü), çalışan uygulamanın kendi simgesi için (`App::icon_bytes`: hiçbir pencereden önce bildirimlerininki) |
| `categories` | metinler | `["Utility"]` | Menü kategorileri, [freedesktop'unkiler](https://specifications.freedesktop.org/menu-spec/latest/category-registry.html) (`AudioVideo`, `Development`, `Graphics`, `Office` …); ilki ana kategoridir (.deb'in bölümü, .rpm'in grubu) |
| `mime_types` | metinler | yok | Açtığı dosya türleri (`image/png`) ve karşıladığı URI şemaları (`x-scheme-handler/notes`): masaüstü girdisinin `MimeType` değeri, böylece "Birlikte aç" onu önerir |
| `opens` | metin | türler arasında bir şema varsa `"uris"`, yoksa `"files"`, tür yoksa `"nothing"` | Birden çoğu birden nasıl verilir: `"files"` (yollar, `%F`), `"uris"` (`%U`), `"nothing"` |
| `include` | metinler | yok | Programın yanında gönderilen, çalışırken okuduğu dosyalar ve klasörler |
| `licenses` | metinler | yok | Crate'inkinin dışındaki kendi lisans dosyaları (bir yazı tipinin OFL'si, çizimlerinki), onunla gönderilir |
| `authentication` | metin | yok | Neden kimlik doğrulaması istediği: kimlik doğrulama kütüphanesinin istemi (`kompoz-authentication`; Linux'ta polkit'in iletisi). Uygulamada kütüphane yoksa paketleme bunu söyler |
| `mpv` | doğru, yanlış ya da bir tablo | mpv kütüphanesini bağlayıp bağlamadığı | Paketlerinin libmpv'yi taşıyıp taşımadığı (AppImage ve Flatpak taşır; .deb, .rpm ve AUR paketi sistemdekine bağlanır); bir tablo (`mpv = { codecs_left_out = ["hevc", "vvc"] }`) onu tablonun dediği gibi derlenmiş olarak taşır |
| `mpv.codecs_left_out` | metinler | yok (her kodek) | Taşınan libmpv'nin ne çözdüğü ne kodladığı kodekler, FFmpeg'in adlarıyla (`["hevc", "vvc"]`: patent lisansı): her kodeğin çözücüleri ve kodlayıcıları, kendisininkiler ve donanımınkiler, derlemenin dışında bırakılır. kompoz aracı böyle derlenmiş hazır paketi (`libmpv-no-hevc-vvc`) AppImage'a ve Flatpak'e koyar, paketini sunmadığı bir kümeyi reddeder; .deb, .rpm ve AUR paketi yine sistemin libmpv'sine bağlanır, onun kodekleri dağıtımındır (HEVC içerebilir) |
| `android` | tablo | yok | Android paketinin kütüphanelerininkinin ötesinde söyledikleri: Android manifestinin uygulamanın kendi parçası (aşağıda) |
| `android.queries` | tablo | yok | Android 11 ve sonrasında gördüğü diğer uygulamalar: manifestinin `<queries>` öğesi |
| `android.queries.packages` | metinler | yok | Açtığı ya da sorduğu uygulamaların paket adları (`com.example.gallery`; iki ya da daha çok parça, harfler, rakamlar ve `_`, her biri bir kez): her biri `<queries>` içinde bir `<package android:name="…" />`. `open_app` adını vermediği bir uygulamayı bulamaz. Asla bütün uygulamalar değil (`QUERY_ALL_PACKAGES`: Play onu yalnızca birkaç tür uygulamaya tanır) |
| `android.queries.intents` | tablolar | yok | Uygulamalarını çözümlediği ya da listelediği niyetler (`resolve_activity`, `query_intent_activities`): her biri `<queries>` içinde bir `<intent>` (`<action>`'ı, her biri için bir `<category>`, verilen şemanın, ana makinenin ve türün bir `<data>`'sı), her niyet bir kez |
| `android.queries.intents.action` | metin | (gerekli) | Niyetin eylemi (`android.intent.action.VIEW`; `.` ile ayrılmış harf, rakam ve `_` parçaları) |
| `android.queries.intents.scheme` | metin | yok | Verisinin URI şeması (`geo`, `https`, `mailto`: bir harf, sonra harfler, rakamlar, `+`, `-`, `.`) |
| `android.queries.intents.host` | metin | yok | Verisinin ana makinesi (`maps.example.com`, `*.example.com`), yalnızca `scheme` ile |
| `android.queries.intents.mime_type` | metin | yok | Verisinin MIME türü (`image/*`, `text/plain`, `*/*`) |
| `android.queries.intents.categories` | metinler | yok | Kategorileri (`android.intent.category.BROWSABLE`) |
| `android.queries.providers` | metinler | yok | Çağırdığı diğer uygulamaların içerik sağlayıcılarının yetkileri (`com.example.notes.provider`: `.` ile ayrılmış harf, rakam, `_` ve `-` parçaları, her biri bir kez): her biri `<queries>` içinde bir `<provider android:authorities="…" />` |
| `linux` | tablo | yok | Linux paketlerinin yukarıdaki anahtarların ötesinde söyledikleri: AppImage'ın güncelleme bilgisi, veri yolunun onu başlattığı D-Bus adları, ayrıcalıklı yardımcıları (aşağıda) |
| `linux.appimage_update` | metin | `updates.github`'tan türetilir (aşağıda); o yoksa yok (güncelleme yok, `.zsync` yok) | AppImage'ın güncelleme bilgisi, AppImage belirtimininki: `gh-releases-zsync\|<sahip>\|<depo>\|<sürüm>\|<dosya>.zsync` (bir GitHub sürümünün dosyası, `latest` ya da bir etiket, `*` herhangi bir metin), `zsync\|<http(s) URL>` ya da `pling-v1-zsync\|<ürün kimliği>\|<dosya>.zsync`; boşluksuz yazdırılabilir ASCII, en çok 1023 bayt. AppImage'a gömülür, `.zsync` dosyası yanına yazılır; AppImageUpdate onu böyle günceller |
| `linux.dbus_services` | metinler | yok (hizmet dosyası yok) | Uygulamanın sunduğu ve oturum veri yolunun onun için uygulamayı başlattığı D-Bus adları (`org.freedesktop.FileManager1`: masaüstünün dosya yöneticisi, kompoz-file-manager-service): her biri bir D-Bus adı (iki parça ya da daha çok; harfler, rakamlar, `_` ve `-`; hiçbir parça rakamla başlamaz; en çok 255 bayt), her biri bir kez. Paketleri her biri için bir hizmet dosyası kurar (aşağıda) |
| `linux.privileged_helpers` | tablo dizisi | yok | Uygulamanın Linux paketlerinin polkit üzerinden root olarak çalıştırmak için kurduğu, uygulamanın kendine ait her küçük program (ayrıcalıklı kütüphanenin `run_privileged_helper` işlevi, aşağıda) |
| `linux.privileged_helpers.name` | metin | (her birinde gerekli) | Yardımcının adı: programının adı (uygulama paketinin bu adlı bir ikili dosyası ya da bildirimin yanındaki bir dosya), `<önek>/libexec/<kimlik>/<ad>` yoluna kurulur; polkit eyleminin son parçasıdır, `<kimlik>.<ad>` (kimlik küçük harfle, `_` yerine `-`); bir küçük harf, ardından küçük harfler, rakamlar ve `-`; her ad bir kez |
| `linux.privileged_helpers.message` | metin | (her birinde gerekli) | Masaüstünün kimlik doğrulama isteminin söylediği (polkit'in `<message>` öğesi: `Bir dosyanın sahibini değiştirmek için kimlik doğrulaması gerekiyor`) |
| `linux.privileged_helpers.allow` | metin | `auth_admin_keep` | Kullanıcının etkin oturumunda kimin çalıştırabileceği, polkit'in `allow_active` değeri: `auth_admin_keep` (bir yöneticinin parolası, birkaç dakika saklanır), `auth_admin`, `auth_self_keep`, `auth_self` (kullanıcının kendi parolası), `yes`, `no`; etkin oturumun dışında her zaman bir yöneticinin parolası istenir |
| `updates` | tablo | yok (kendini güncellemez) | Uygulamanın güncelleyici kütüphaneyle kendini nereden güncellediği: GitHub sürümleri (aşağıda). `kompoz::app_updates!()` onu derleme anında okur |
| `updates.github` | metin | (`updates` içinde zorunlu) | Sürümlerinin GitHub deposu, `sahip/depo` (`example/notes`; sahibinde harfler, rakamlar ve `-`, deponunkinde ayrıca `_` ve `.`) |
| `updates.prereleases` | true ya da false | `false` | Ön sürümlere de güncellenip güncellenmediği (GitHub'ın öyle işaretlediği bir sürüm; SemVer'in sırası, `1.1.0-beta.2` `1.1.0`'dan önce) |
| `updates.public_key` | metin | yok (SHA256SUMS imzasız) | signify'ın Ed25519 açık anahtarı, anahtar dosyasının ikinci satırı (`RWQ…`: `Ed`'in, 8 baytlık anahtar numarasının ve 32 baytlık anahtarın base64'ü, 56 karakter; `kompoz keys generate`'in, `signify -G`'nin yaptığı): bir sürümün `SHA256SUMS` dosyası o zaman onunla imzalanmış olmalıdır (`SHA256SUMS.sig`), yoksa güncelleme reddedilir |

### Sürümü

Uygulamanın sürümü Cargo'nun `version` alanıdır, her platform için tektir. Android'de bir de yalnızca artan tam sayı `versionCode` vardır: uygulamanın Android projesininkidir (`android/app/build.gradle.kts` dosyasındaki `versionCode`, `kompoz new --android`'in yaptığı projede); bir mağazada yayımladığınız her sürümde artırın.

### Neler yapabileceği: izinler

Bir uygulama KompozR kütüphanelerinin izinlerini bildirmez: her kütüphane kendi izinlerini getirir, yalnızca uygulamada o kütüphane varsa. Android'de her kütüphanenin modülü izinlerini ve bileşenlerini bildirir, bunlar uygulamanın manifestine birleştirilir (`CAMERA` `camera` ile, `POST_NOTIFICATIONS` ve iş servisi `notifications` ile, `USE_BIOMETRIC` `authentication` ile gelir …): kütüphanesi olmayan bir uygulamada bunların hiçbiri olmaz (`kompoz package android --check` bunu söyler). Flatpak'in korumalı alan izinleri, .deb ve .rpm'in sistem bağımlılıkları ve macOS'un kullanım açıklamaları (`camera` ile `NSCameraUsageDescription`) da kütüphaneleri aynı biçimde izler. Uygulamanın kütüphanelerinin ötesinde kendisinin istedikleri kendi Android manifestine yazılır (`android/app/src/main/AndroidManifest.xml`, `kompoz new --android` yapar): `<uses-permission android:name="android.permission.RECORD_AUDIO" />`. Çalışırken `LocalPermissions` kullanıcıya sorar (rehberin 10. bölümü).

### Dosya türleri ve URI şemaları

`mime_types` ve `opens` masaüstü girdisinin `MimeType` ve `Exec` (`%F`, `%U`) değerlerini yapar: Linux masaüstleri uygulamayı "Birlikte aç" içinde önerir ve onu dosyalarla ya da URI ile başlatır (`xdg-open notes://item/42`). Yollar ya da URI'lar uygulamaya programının argümanları olarak ulaşır.

### Açtığı diğer uygulamalar (Android)

Android 11'den bu yana bir uygulama yalnızca bildirdiği diğer uygulamaları görür (paket görünürlüğü): `PackageManager` ötekiler yüklü değilmiş gibi yanıt verir. Başka bir uygulamayı paket adıyla açan bir uygulama (`open_app("com.example.gallery")`, rehberin 10. bölümü) o paketi `[package.metadata.kompoz.android.queries]` tablosunun `packages` anahtarında adlandırır. kompoz aracı anahtarı uygulamanın manifestindeki `<queries>` öğesine çevirir (her biri için `<package android:name="com.example.gallery" />`), uygulamanın kendi manifestiyle ve kütüphanelerininkilerle birleştirir; Gradle ile de onsuz da (`kompoz package android`, `kompoz dev android`; `--check` APK'nın manifestinde eksik olanı söyler); KompozR'ın vitrin uygulaması da onu aynı yolla alır (`cargo xtask android build`). Kendi `android/` projesi olan bir uygulama `<queries>` öğesini `app/src/main/AndroidManifest.xml` dosyasına elle de yazabilir; ikisi birleştirilir. Adlandırmadığı bir paket, yüklü olmayan bir paket gibi `OpenAppResult::NotFound` olur.

Bir niyeti hangi uygulamaların aldığını soran bir uygulama (kompoz-intent'in `resolve_activity` ve `query_intent_activities` işlevleri, rehberin 10. bölümü) niyeti `intents` anahtarında adlandırır: bir eylem ve niyette olduğu gibi verisinin `scheme`, `host` ve `mime_type` değerleriyle `categories` — harita uygulamaları için `{ action = "android.intent.action.VIEW", scheme = "geo" }`, metin alanlar için `{ action = "android.intent.action.SEND", mime_type = "text/plain" }`. Örtük bir niyeti başlatmak bunların hiçbirini gerektirmez (sistem onu alan her uygulamayı bulur). Başka bir uygulamanın içerik sağlayıcısını çağıran bir uygulama onun yetkisini `providers` anahtarında adlandırır. İkisini de Gradle ile de onsuz da kompoz-api-index'in `App::android_manifest` işlevi `packages` ile aynı `<queries>` öğesine yazar (KompozR'ın vitrini: `cargo xtask android build`); denetimler iki yapımda da aynıdır (şemasız bir ana makine, alt türü olmayan bir tür, iki kez adlandırılan bir niyet yapımı durdurur). kompoz aracının ayar şablonu (`kompoz new --android`) onları aynı yolla yazar (vitrinin bloğu), `kompoz package android --check` da APK'nın manifestinde eksik olanı söyler.

### AppImage güncellemeleri (Linux)

Bir AppImage kendini güncelleme bilgisinin söylediği yerden günceller (AppImageUpdate ve onu kullanan başlatıcılar): yalnızca değişen bloklar indirilir; AppImage'ın yanında yayımlanan bir `.zsync` dosyası onları tanımlar. AppImage'ını GitHub'ın sürümlerinde yayımlayan bir uygulama, sürümü ve dosyayı `[package.metadata.kompoz.linux]` tablosunun `appimage_update` anahtarında adlandırır: `gh-releases-zsync|example|notes|latest|notes-*-linux-x86_64.AppImage.zsync`; sürüm `*` bırakılır, mimari açıkça yazılır (başka mimarinin AppImage'ı kendini bunun dosyasından güncellememelidir). `kompoz package linux` bunu gömer (appimagetool'un `--updateinformation` seçeneği: AppImage'ın `.upd_info` bölümü) ve AppImage'ın yanına `notes-<sürüm>-linux-x86_64.AppImage.zsync` dosyasını yazar (appimagetool'un kendi zsyncmake'i); AppImage'ın `.zsync` dosyasına uymayan bir dosya kalıbı paketlemeyi derlemeden önce durdurur. AppImage'ın değeri taşıdığı geri okunarak denetlenir, `.zsync` da onun olmalıdır (adı ve uzunluğu; `--check`: SHA-1'i). İkisini de sürümde yayımlayın. KompozR'ın vitrin uygulaması bu anahtarı kullanır, sürümü de `.zsync` dosyasını ekler.

### Ayrıcalıklı yardımcılar (Linux)

Bir işi root olarak yapması gereken bir uygulama (bir dosyanın sahibini değiştiren bir dosya yöneticisi, bir diski biçimlendiren bir disk aracı) o tek işi kendine ait küçük bir program olarak dağıtır ve ayrıcalıklı kütüphaneyle çalıştırır (`kompoz-privileged`, şemsiyenin `privileged` özelliği): `run_privileged_helper("chown-helper", args, input)`. Uygulamanın kendisi hiçbir zaman root olarak çalışmaz. Her yardımcı `[[package.metadata.kompoz.linux.privileged_helpers]]` içinde adlandırılır:

```toml
[[package.metadata.kompoz.linux.privileged_helpers]]
name = "chown-helper"
message = "Bir dosyanın sahibini değiştirmek için kimlik doğrulaması gerekiyor"
allow = "auth_admin_keep"
```

Uygulamanın Linux paketleri programı `<önek>/libexec/<kimlik>/chown-helper` yoluna (`/usr/libexec/com.example.notes/chown-helper`) ve bir polkit ilke dosyasını `/usr/share/polkit-1/actions/<kimlik>.policy` yoluna kurar; dosyada `org.freedesktop.policykit.exec.path` değeri bu program olan bir `<kimlik>.chown-helper` eylemi vardır: `pkexec` program için bu eylemi alır, masaüstünün kimlik doğrulama aracısı da kullanıcıya eylemin iletisiyle sorar. Dosyayı tablodan kompoz-api-index'in `App::polkit_policy(prefix)` işlevi yapar (yardımcılar bir dağıtımın kendi klasöründeyse `App::polkit_policy_in(dir)`). `kompoz package linux` ikisini de kurar: yardımcıyı (uygulamanın paketinin o adlı programı, uygulama gibi derlenir; yoksa manifestinin yanındaki o adlı dosya) ve uygulamanın kimlik doğrulama istemi varsa onun eylemini de taşıyan tek bir ilkeyi; .deb'de ve .rpm'de `/usr` altına; AUR paketinde `/usr/lib/<kimlik>/chown-helper` yoluna (Arch'ta libexec yoktur), ilke onu orada adlandırır; .tar.gz'de `libexec/<kimlik>/` altına, ilke `/usr/local` için yapılır (README'si: herkes için kurulur, ilke `/usr/share/polkit-1/actions` içine kopyalanır). Ayrıcalıklı kütüphanenin `helper_path` işlevi yardımcıyı iki yerde de bulur; program `<önek>/bin/` altında da aracın `<önek>/lib/<paket>/` yolunda da olabilir. Flatpak'te ve AppImage'da yoktur: korumalı alanda hiçbir şey root olarak çalışmaz, polkit de bir AppImage'ın içinden ilke okumaz, yolu bağlandıkça değişir (paketleme bunu söyler). Yardımcı argümanlarını kabuk olmadan ve `pkexec`'in temiz ortamıyla alır: root olarak çalışan her program gibi kendisine verileni denetlemelidir. Flatpak'te ve Snap'te yardımcı yoktur (korumalı alanda hiçbir şey root olarak çalışmaz): `is_privileged_available` bunu söyler; bir AppImage'da `run_privileged_helper` yardımcı bulamaz (`NotFound`).

### Veri yolunun başlatması (Linux)

Masaüstü için bir D-Bus adı sunan bir uygulama (masaüstünün dosya yöneticisi, `org.freedesktop.FileManager1`, kompoz-file-manager-service ile), paketleri o ad için bir D-Bus hizmet dosyası taşıyorsa, ada bir istek geldiğinde ve onu kimse sunmuyorken oturum veri yolu tarafından başlatılır. `[package.metadata.kompoz.linux]` tablosunun `dbus_services` anahtarı bu adları sayar; bir paket her biri için `share/dbus-1/services/<kimlik>.<adın son parçası>.service` dosyasını kurar (`dev.example.Files.FileManager1.service`: uygulamanın kendi dosyası, aynı ad için başka uygulamalarınkinin yanında; `[D-BUS Service]`, `Name=` ad, `Exec=` kurulu uygulama), kompoz-api-index'in `manifest::dbus_service_file` işlevinin yazdığı gibi. Birkaç dosya yöneticisinden hangisini başlatacağı veri yolunun seçimidir (okuduğu ilk hizmet dosyası); kullanıcının seçtiği, çalışanıdır. `kompoz package linux` onları yazar: .deb'de, .rpm'de ve AUR paketinde `/usr/share/dbus-1/services/` altına (`Exec=/usr/bin/<program>`), .tar.gz'de `/usr/local` için yapılmış olarak (README'sindeki `sed` satırı onları `~/.local`'a yöneltir). Bir Flatpak yalnızca adıyla adlandırılmış, uygulama kimliğinin kendi adı olan (`<kimlik>.<tek parça>`) bir hizmet dosyasını dışa açar; aracın Flatpak'inde o vardır (flatpak onun için uygulamayı çalıştırır). Kimliğin dışındaki bir adı, `org.freedesktop.FileManager1` de, Flatpak çalışırken sahiplenir (`--own-name`; araç onu ister: `dbus_services` adlarının her biri için ve kompoz-file-manager-service ile dosya yöneticisininki için), ama onun için başlatılmaz. Bir AppImage'ın veri yolunun başlatacağı sabit bir yolu yoktur: kullanıcı kendisininkini kurana dek hizmet dosyası yoktur (paketleme bunu söyler). Anahtar tablo okunurken denetlenir (`kompoz check`, `cargo xtask manifests --check`).

### Sürümlerinden güncellemeler

Güncelleyici kütüphanesi olan bir uygulama (`kompoz-updater`, şemsiye crate'in `updater` özelliği) kendini GitHub sürümlerinden günceller: en yeni sürümü denetler (`/releases/latest`, `prereleases` ile `/releases`), daha yeni bir sürümü (SemVer'in sırasıyla) önerir ve sürümün, nasıl kurulduğuna göre yapılmış dosyasını kurar (APK'sı, AppImage'ı, `.deb`, `.rpm`, `.pkg.tar.zst`, tar, Windows zip'i ya da macOS `.app` paketi). Nereden olduğunu `[package.metadata.kompoz.updates]` söyler: `github`'ın deposu, ön sürümlerin sayılıp sayılmadığı ve sürümlerinin imzalandığı açık anahtar. `kompoz::app_updates!()` tabloyu derleme anında, paketin adıyla (sürüm dosyalarının öneki: `notes-1.2.0-linux-x86_64.AppImage`), sürümüyle ve uygulamanın `name` değeriyle birlikte güncelleyicinin yapılandırması olarak okur: `AppUpdateManager::create(kompoz::app_updates!())`. Standardın reddettiği bir tablo (`github` yok, depo `sahip/depo` değil, anahtar signify'ınki değil) derlemeyi, `kompoz check`'in söylediği gibi durdurur.

Her sürümün bir `SHA256SUMS` dosyası vardır (`kompoz package` yazar); `public_key` ile imzası `SHA256SUMS.sig` de, anahtarın gizli yarısıyla yapılır (`kompoz release sign`; gizli anahtar CI'ın gizli değerlerinde, asla `Cargo.toml`'da değil). Güncelleyici bir dosyayı yalnızca özeti `SHA256SUMS`'taki satırı olduğunda, bir anahtar varsa yalnızca imza onunla doğrulandığında kurar: gizli anahtar olmadan yayımlanan bir sürüm kurulamaz. Bir sürüm, birlikte derlendiği anahtara güvenir: yeni bir anahtar eskisiyle imzalanmış bir sürümle gelir, ondan sonraki sürüm de yenisiyle imzalanır.

`updates.github` varken `linux.appimage_update` yoksa AppImage'ın güncelleme bilgisi ondan türetilir: `gh-releases-zsync|<sahip>|<depo>|latest|<paket>-*-linux-<mimari>.AppImage.zsync` (`prereleases` ile `latest-all`); böylece AppImageUpdate AppImage'ı aynı sürümlerden günceller.

Bir mağaza (Play, F-Droid) için yapılan derleme `updater` özelliğini dışarıda bırakır: uygulamayı mağaza kendisi günceller, Play bir uygulamanın kendi güncellemelerini kurmasını kısıtlar (F-Droid yasaklar).

### İmzalama

Manifest asla bir imzalama anahtarı, sertifika ya da parola taşımaz (`updates.public_key` açık anahtardır, yalnızca doğrulayan yarı): imzalama yayımcınındır, kaynakların dışındadır. `kompoz package android`, hata ayıklama anahtarıyla (`~/.android/debug.keystore`; yoksa SDK araçlarının yaptığı gibi yapılır) imzalanmış, `adb install` ile kurulabilen bir hata ayıklama APK'sı yapar; `--release` bir yayın derlemesi yapar, `--keystore <dosya>` (keytool'un ve Android Studio'nun tuttuğu gibi bir PKCS #12 ya da JKS anahtar deposu; anahtarı `--key-alias`) da APK'sını, `--bundle` ile uygulama paketini de sizin anahtarınızla imzalar; parolalar komut satırından ya da `Cargo.toml`'dan değil, `KOMPOZ_KEYSTORE_PASSWORD` ve `KOMPOZ_KEY_PASSWORD` değişkenlerinden okunur. macOS paketi ad hoc imzalanır (kimliksiz); Linux ve Windows paketleri imzalanmaz: onları yayımlamadan önce kendi kimliğinizle imzalayın (`codesign`, `signtool`, depoların anahtarları).

## Bir KompozR paketi

Platformun kendi crate'leri, eklenti kütüphaneleri (KompozR'ınkiler `crates/libs` altında, üçüncü bir tarafınkiler: [kütüphaneler](libraries.md)) ve araçlar ne olduklarını söyler. CI platformunkileri `cargo xtask versions --check` ile korur; o, Android tablosunu modülün Gradle dosyasından da yazar.

```toml
[package.metadata.kompoz]
part = "library"
core = "0.7.0"

[package.metadata.kompoz.android]
module = "android"
namespace = "dev.kompozr.media.exoplayer"
min-sdk = 29
compile-sdk = 36
maven = ["androidx.media3:media3-exoplayer:1.11.1"]

[package.metadata.kompoz.web]
module = "src/web/media.js"
files = ["src/web/decoder-worker.js"]

[[package.metadata.kompoz.system]]
name = "GStreamer"
version = ">=1.22"
platforms = ["linux"]
files = ["libgstreamer-1.0.so.0"]
required = false
note = "playbin3; gst-plugins-base and -good for the common formats"
```

| Anahtar | Tür | Ne olduğu |
|---|---|---|
| `part` | metin, zorunlu | Ne olduğu: `"core"` (çekirdeğin bir crate'i, onunla yayımlanır, sürümü çekirdeğinkidir), `"library"` (bir eklenti), `"tool"`, `"umbrella"` (`kompoz`: denenmiş takım, sürümü takımın numarası ve yayının etiketi; `core` bildirmez) |
| `core` | metin | Bir kütüphanenin ve bir aracın: çalıştığı çekirdek sürümleri, Cargo'nun gereksinim sözdizimiyle (`"0.6.0"`, `">=0.6, <0.8"`). Çekirdeğin crate'lerine bağımlılıkları da aynısını ister. Bir çekirdek crate'inde olmaz |
| `android` | tablo | Crate'inin yanındaki Android modülü: |
| `android.module` | metin | modülün manifestin yanındaki klasörü (`android`) |
| `android.project` | metin | modülün Gradle proje yolu (`:kompoz`, kompoz-platform'unki: kütüphanelerin modüllerinin karşısında derlendiği); yoksa `:` ve crate'in adı. Bir uygulamanın Gradle ayarları ve kompoz aracı, uygulamanın derlemesindeki `android.module` bildiren her crate'in modülünü dahil eder |
| `android.namespace` | metin | modülün ad alanı, Kotlin paketi (`dev.kompozr.media`; üçüncü bir tarafınki kendi alan adında) |
| `android.min-sdk` | tam sayı | üzerinde çalıştığı en düşük Android SDK düzeyi |
| `android.compile-sdk` | tam sayı | derlendiği SDK düzeyi |
| `android.maven` | metinler | getirdiği Maven yapıtları (`group:artifact:version`) |
| `web` | tablo | Web'deki JavaScript'i: |
| `web.module` | metin | sayfanın yapıştırıcısındaki payı, kütüphane bağlandıkça yüklenir (`src/web/media.js`) |
| `web.files` | metinler | yanında sunulan dosyalar (bir worker'ın betiği) |
| `system` | tablo dizisi | Çalışırken yüklediği her sistem kütüphanesi (`kompoz doctor` bunları bildirir; test edilmiş küme bunları taşır): |
| `system.name` | metin, zorunlu | ne olduğu (`libmpv`, `GStreamer`, `WPE WebKit`) |
| `system.version` | metin | çalışan sürümleri (`>=0.35`); yoksa: herhangi biri |
| `system.platforms` | metinler | nerede: `linux`, `windows`, `macos`, `android`, `web` |
| `system.files` | metinler | yüklenen dosyalar (`libmpv.so.2`, `libmpv-2.dll`) |
| `system.required` | doğru ya da yanlış | paketin onsuz başarısız olup olmadığı (yoksa kullanılamadığını söyler ya da başka yola geçer) |
| `system.note` | metin | bilinmesi gereken başka şeyler (gereken eklentiler, daha yeni bir sürümün kazandırdıkları) |
| `system.license` | metin | lisansı (SPDX: `LGPL-2.1-or-later`): uygulama paketi bağladığında uygulamanın lisans raporu (`kompoz package`'ın `licenses/`'ı) onu listeler |
| `system.shipped` | metin | onu içeren hazır paket (`prebuilt`'tekilerden biri: `libmpv`, `gstreamer-core`): hedef için kuruluysa uygulamayla birlikte taşınır ve sistemde kütüphane yoksa `kompoz doctor` onu arar; o yoksa kütüphane yalnızca sistemindir |
| `prebuilt` | tablo | kompoz aracının gerektirdiği hazır paketleri, platforma göre: `linux`, `windows`, `macos`, `android`, `web`, her biri paket adlarının bir dizisi (`linux = ["gstreamer-core", "gstreamer-base"]`); `kompoz add` onları kurar, `kompoz dev` ve paketler onları kullanır |
| `prebuilt.linux` | metinler | Linux'takiler |
| `prebuilt.windows` | metinler | Windows'takiler |
| `prebuilt.macos` | metinler | macOS'takiler |
| `prebuilt.android` | metinler | Android'dekiler |
| `prebuilt.web` | metinler | web'dekiler |

Rehberin 1. bölümü ("Sürümler ve uyumluluk") çekirdek gereksiniminin, test edilmiş kümenin ve uyumluluk matrisinin birlikte nasıl çalıştığını anlatır.
