# Uygulama güncellemeleri: bir sürümde olması gerekenler ve güncelleyicinin yaptıkları

`kompoz-updater` (`updater` özelliği) bir uygulamayı GitHub sürümlerinden günceller. Bu sayfa bir uygulamanın
sürümleriyle güncelleyicisi arasındaki sözleşmedir: bildirim dosyası, bir sürümde olması gereken dosyalar,
denetimler, her türün kurulumu, durumlar ve hatalar, kütüphanenin okuduğu değişkenler. Kılavuzun "Uygulama
güncellemeleri" bölümü API'yi iş başında gösterir. In English: [app-updates.md](../en/app-updates.md).

## Bildirim dosyası

`[package.metadata.kompoz.updates]` ([bildirim standardı](manifest.md)): `github` (`sahip/depo`, zorunlu),
`prereleases` (false), `public_key` (signify'ın Ed25519 açık anahtarı, `RW…`). `appUpdates()` /
`kompoz::app_updates!()` onu derleme anında bir `AppUpdateConfig`'e okur: `repository`, `current_version` (paketin
sürümü), `package` (paketin adı), `app_name` (`[package.metadata.kompoz] name`, yoksa paketinki), `prereleases`,
`public_key`, `first_check_delay` (20 sn) ve `check_interval` (12 sa). Paketleyici AppImage'ın güncelleme bilgisini
`github`'dan çıkarır (`gh-releases-zsync|<sahip>|<depo>|latest|<pkg>-*-linux-<arch>.AppImage.zsync`).

## Sürüm

- En yeni sürüm: `/releases/latest`, `prereleases` ile `/releases`'in en yenisi (taslaklar asla). Yalnızca SemVer
  2.0.0'ın önceliğiyle daha yeniyse (ön sürüm tanımlayıcıları sayılır, derleme üst verisi sayılmaz; sürümden önce bir
  `v` olabilir). Son yanıtın ETag'iyle sorulur (bir 304 GitHub'ın saatte 60'ından düşmez); yanıt en çok 4 MiB.
- Dosyaları deponun kendi indirmeleri olmalıdır (`https://github.com/<sahip>/<depo>/releases/download/…`).
- **`SHA256SUMS`** (en çok 1 MiB): `sha256sum`'ın satırları, `<64 onaltılık> [ *]<ad>`, düz adlar, iki kez geçen ad
  yok. Dosyanın satırı bulunmalı, özeti ve uzunluğu indirilenle (geldikçe özetlenir) eşit olmalıdır.
- Bildirim dosyasında `public_key` varsa zorunlu **`SHA256SUMS.sig`**: signify'ın imzası (bir `untrusted comment:`
  satırı, ardından `Ed`'nin, anahtarın 8 baytlık numarasının ve 64 baytlık Ed25519 imzasının base64'ü),
  `SHA256SUMS`'ın tam baytları üzerinde, anahtar numarası bildirim dosyasındaki anahtarınki; `SHA256SUMS` okunmadan
  önce doğrulanır.
- İkisini de kompoz aracı yazar: `kompoz package` `SHA256SUMS` yazar (bir klasöre yapılan çalıştırmalarda
  birleştirilir), `kompoz release sign <klasör>` onu klasörün her dosyası üzerinden yazar ve `KOMPOZ_SIGNING_KEY` ile
  imzalar (şifresiz bir signify gizli anahtarı, `kompoz keys generate`'in dosyasının metni), `kompoz release verify
  <klasör>` bir sürümü güncelleyicinin yaptığı gibi denetler.

## Bu kopyanın dosyası

Sürümün `<pkg>-` ile başlayan dosyaları arasından adının sonuyla seçilir; birkaçı aynı biterse adında sürümün sürümü
olan kazanır, hâlâ aynı olan iki dosya `BadRelease`'dir (asla tahmin edilmez). `<arch>` Rust'ınkidir (`x86_64`,
`aarch64`).

| Tür (`InstallKind`) | Nasıl anlaşılır | Dosya | Kurulum |
|---|---|---|---|
| `Android` | kayıtlı yükleyici yok, sistemin paket yükleyicisi, kabuk ya da uygulamanın kendisi | `Build.SUPPORTED_ABIS` sırasıyla `-android-<abi>.apk` (`arm64-v8a` `arm64` olarak da, `armeabi-v7a` `armv7`/`arm` olarak da), yoksa `-android.apk` | bir PackageInstaller oturumu (kompoz-installer'ın `install_package`'ı; `REQUEST_INSTALL_PACKAGES`'ı o getirir) |
| `Store(installer)` | başka her kayıtlı yükleyici; bir MSIX (`GetCurrentPackageFullName`) | — | mağazasının sayfası |
| `Flatpak` | `$FLATPAK_ID` ve `/.flatpak-info` | uzak deposu varsa yok, yoksa `-linux-<arch>.flatpak` | portalın `UpdateMonitor.Update()`'i; bir paket yazılım merkeziyle açılır |
| `AppImage` | var olan bir dosyaya `$APPIMAGE` | `-linux-<arch>.AppImage` | yanına `.<ad>.new` olarak yazılır ve üstüne yeniden adlandırılır: yolu korunur |
| `Pacman` | `/usr/lib/<pkg>/` altındaki program ve onu listeleyen pacman kaydı | `-<arch>.pkg.tar.zst` | `pkexec pacman -U --noconfirm <dosya>` |
| `Deb` | `/usr/lib/<pkg>/` altındaki program ve onu adlandıran dpkg listesi | `-linux-<arch>.deb` | `pkexec apt-get install -y <dosya>` (apt yoksa `dpkg -i`) |
| `Rpm` | `/usr/lib/<pkg>/` altındaki program ve ona sahip `rpm -qf` | `-linux-<arch>.rpm` | `pkexec dnf install -y --nogpgcheck`, `zypper --non-interactive install --allow-unsigned-rpm` ya da `rpm -U` (dosyaya SHA256SUMS ve imzası kefildir) |
| `Tar` | `~/.local/lib/<pkg>/`, `/usr/local/lib/<pkg>/` ya da paketleyicinin düzenindeki bir önek (`kompoz-installed-files.txt`) altındaki program | `-linux-<arch>.tar.gz` | `lib/.<pkg>-update/`'e açılır, yerine konur, eski listenin yolları budanır; önek kullanıcınınki değilse kütüphanenin sabit betiğinin `pkexec`'iyle |
| `WindowsZip` | Windows, bir cargo derlemesinin klasörü değil | `-windows-<arch>.zip` | `<dir>\.update\`'e açılır, her dosya yerine konur (eskisi önce `.old`); klasör gerektiriyorsa UAC ile yükseltilerek |
| `MacosApp` | `<Ad>.app/Contents/MacOS/` içinde, yeri değiştirilmemiş | `-macos-<arch>.zip`, yoksa `.dmg` | imzası çalışan uygulamanınkine karşı denetlenir, tek adımda yerine konur |
| `None` | bir cargo derlemesi, web, başka her şey | — | sürüm sayfası |

Her `pkexec` komutu sabit bir argv'dir; değişken tek parça uygulamanın kendi önbellek klasöründeki bir yoldur.
pkexec'in 126'sı `NotAuthorized`, 127'si `NoPolkit`'tir.

## Durumlar ve hatalar

`AppUpdateState`: `Idle`, `Checking`, `UpToDate { checked_at }`, `Available(info)`, `Downloading { info,
bytes_downloaded, total_bytes_to_download }`, `Verifying`, `Downloaded`, `RequiresPermission` (Android'in
"bilinmeyen uygulamaları yükle"si), `Installing`, `InstallingBySystem` (yazılım merkezine devredilen bir Flatpak
paketi), `PendingUserAction` (Android'in onayı gösteriliyor), `RestartRequired { version }`, `Restarting`,
`Installed { version }` (bir kez, yeni sürümün ilk açılışında), `Failed { info, error }`.

`UpdateError`: `Http` (Ktor'un istisnası), `RateLimited { reset_at }`, `NoRelease`, `BadRelease`, `NoAsset`,
`NoChecksum`, `NoSignature`, `BadSignature`, `ChecksumMismatch { file }`, `NotWritable(path)`, `NoPolkit`,
`NotAuthorized`, `InstallFailed { code, message }`, PackageInstaller'ın `Aborted`, `ConflictingSignature`,
`Incompatible`, `Storage`, `Blocked`, `Invalid`'i ve `Cancelled`.

## Kütüphanenin okudukları ve sakladıkları

| Ad | Nedir |
|---|---|
| `KOMPOZ_UPDATE_KIND` | türü geçersiz kılar: `android`, `appimage`, `flatpak`, `pacman`, `deb`, `rpm`, `tar`, `windows-zip`, `macos-app`, `store:<installer>`, `none` |
| `KOMPOZ_UPDATE_WAIT` | `restart()`'ın yeni süreçte koyduğu: eskisinin pid'i; uygulamanın tek örneği almasından önce kütüphanenin kayıt kancasında (en çok 10 sn) beklenir |
| `KOMPOZ_UPDATE_WAIT_LOCK` | bir Flatpak'in yeniden başlaması: eski sürümün tuttuğu kilit dosyası (pid'i başka bir korumalı alanınkidir) |
| `--kompoz-update-apply <zip> <sha256> <dir>` | Windows: yükseltilmiş değiştirme adımı, çalışan program UAC ile yeniden çalıştırılır; her pencereden önce kayıt kancası onu işler, sonra çıkar |
| kütüphanenin DataStore'u (`kompoz-updater`) | `auto_check`, son denetimin zamanı, GitHub'ın ETag'i, duyurusu yapılan sürüm, kurulmakta olan sürüm |
| uygulamanın önbellek klasörünün `updates/`'i | indirilen (gelirken `.part`), kurulunca ya da sonraki açılışta silinir |

Yeniden başlatmalar uygulamanındır: hiçbir masaüstü kurulumu kendiliğinden yeniden başlatmaz; uygulama `restart()`'ı
çağırana dek durum `RestartRequired`'da kalır. Sınırlar: [docs/limits.tr.md](../../limits.tr.md#uygulama-güncellemeleri-kompoz-updater).
