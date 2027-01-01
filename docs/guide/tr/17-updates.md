# 17. Uygulama güncellemeleri

`kompoz-updater` bir uygulamanın kendini GitHub sürümlerinden güncellemesini sağlar; adları Google Play'in uygulama içi güncelleme API'sininkilerdir (`AppUpdateManager`, `AppUpdateInfo`, `startUpdate`, `completeUpdate`, `requestUpdateFlow`). Bir KompozR kütüphanesidir, şemsiye crate'in `updater` özelliği (`material3` ile hazır kartı da gelir); Kotlin'de adları `dev.kompozr.updater` içinde, Rust'ta ön yüklemede ve `kompoz::updater` içindedir.

Sırasıyla yaptıkları: GitHub'a en yeni sürümü sorar, sürümü daha yeniyse (SemVer'in sırasıyla) onu önerir, sürümün bu kopyanın nasıl kurulduğuna göre yapılmış dosyasını indirir, sürümün imzalı `SHA256SUMS`'ına karşı denetler, kurar ve yeniden başlatmayı uygulamaya bırakır.

## Sürümler nerede: bildirim dosyası

Uygulamanın `Cargo.toml`'u kendini nereden güncellediğini söyler:

```toml
[package.metadata.kompoz.updates]
github = "kasimtmc/Notes"                                       # sürümlerin sahip/depo'su
prereleases = false                                             # ön sürümleri de al (varsayılan false)
public_key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3"   # SHA256SUMS bununla imzalanmış olmalı
```

Kotlin'de `appUpdates()` (Rust'ta `kompoz::app_updates!()`) bu tabloyu derleme anında, paketin adıyla (sürüm dosyalarının öneki: `notes-1.3.0-linux-x86_64.AppImage`), sürümüyle ve uygulamanın `name` değeriyle okur ve güncelleyicinin `AppUpdateConfig`'ini verir. Bildirim standardının reddettiği bir tablo derlemeyi durdurur; her anahtar [bildirim başvurusundadır](../../reference/tr/manifest.md). Paketleyici AppImage'ın güncelleme bilgisini de `github`'dan çıkarır.

## Yönetici ve kart

Uygulama `AppUpdateManager`'ını bir kez, arayüz iş parçacığında yapar ve onu `LocalAppUpdateManager` olarak sağlar (ilk yapılan aynı zamanda onun varsayılanıdır). `AppUpdateCard()` Ayarlar kartıdır: uygulamanın adı ve sürümü, durumun sözcüklerle anlatımı, indirmenin ilerlemesi, sürüm notları, Denetle, ardından Güncelle (bu kopya kuramıyorsa sürüm sayfası), İptal, Yeniden başlat ve kendiliğinden denetlemenin anahtarı.

<!-- example: kr/updates/settings.kr -->
```kotlin
package guide.updates

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.updater.*

// The app's updater, made once as the app starts (on the UI thread): its manifest's
// [package.metadata.kompoz.updates], read at build time by appUpdates().
fun appUpdateManager(): AppUpdateManager = AppUpdateManagerFactory.create(appUpdates())

// The Settings screen: the updater given to what it shows, and the ready-made card — the app's name and version, its
// state ("Notes is up to date", "Notes 1.3.0 is out", the download's progress), Check, Update or Restart, the
// release notes and the switch of the automatic checks.
@Kompozable
fun SettingsScreen(updates: AppUpdateManager) {
    CompositionLocalProvider(LocalAppUpdateManager provides updates) {
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Settings", style = MaterialTheme.typography.titleLarge)
            AppUpdateCard()
        }
    }
}
```

<!-- example: rs/updates/settings.rs -->
```rust
use kompoz::prelude::*;
use kompoz::updater::AppUpdateCard;

// The app's updater, made once as the app starts (on the UI thread): its manifest's
// [package.metadata.kompoz.updates], read at build time by app_updates!().
pub fn app_update_manager() -> AppUpdateManager {
    AppUpdateManagerFactory::create(kompoz::app_updates!())
}

// The Settings screen: the updater given to what it shows, and the ready-made card — the app's name and version, its
// state ("Notes is up to date", "Notes 1.3.0 is out", the download's progress), Check, Update or Restart, the
// release notes and the switch of the automatic checks.
#[kompozable]
pub fn SettingsScreen(updates: AppUpdateManager) {
    KompozitionLocalProvider(
        &[LocalAppUpdateManager.provides(updates)],
        content = {
            Column(
                modifier = Modifier.padding(16.dp()),
                vertical_arrangement = Arrangement::spaced_by(12.dp()),
                content = {
                    Text("Settings", style = MaterialTheme::typography().title_large);
                    AppUpdateCard();
                },
            );
        },
    );
}
```

Kendiliğinden denetlemeler başlangıçtan 20 sn sonra (son denetim 12 saatten yakın değilse) ve uygulama çalışıp anahtar açıkken her 12 saatte bir çalışır; uygulama çalışmazken hiçbir şey denetlenmez. Anahtar, son denetim ve GitHub'ın ETag'i kütüphanenin kendi DataStore'unda saklanır. Kartın metinleri İngilizce ve Türkçedir, arayüzün dilinde; öbür diller İngilizceye düşer.

## Uygulamanın kendi kartı

`rememberAppUpdateState()` kartın tutucusudur: `state` (`Idle`, `Checking`, `UpToDate`, `Available`, baytlarıyla `Downloading`, `Verifying`, `Downloaded`, Android'de `RequiresPermission` ("bilinmeyen uygulamaları yükle" izni istendi) ve `PendingUserAction` (sistemin onayı ekranda), `Installing`, `InstallingBySystem` (yazılım merkezine verilen bir Flatpak paketi; bir sonraki açılış yeni sürümdür), `RestartRequired`, `Restarting`, yeni sürümün ilk açılışında bir kez `Installed`, `UpdateError`'ıyla `Failed`), `busy`, `canInstall`, `fraction` ve `check()`, `update()`, `cancel()`, `restart()`, `setAutoCheck()`, `openReleasePage()`. `resources` ile `appUpdateStatus(update)` durum için kütüphanenin sözcüklerini verir.

<!-- example: kr/updates/own_card.kr -->
```kotlin
package guide.updates

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.updater.*

// A card of the app's own on the same holder as AppUpdateCard: the library's words for the state, the app's own
// buttons. A restart waits while the app copies files (the update is in place, the running copy is the old one).
@Kompozable
fun UpdatesRow(copying: Boolean) {
    val update = rememberAppUpdateState()
    Column {
        Text("${update.appName} ${update.currentVersion}")
        appUpdateStatus(update)?.let { Text(it) }
        when (update.state) {
            is AppUpdateState.Available -> Button(onClick = { update.update() }) { Text("Update") }
            is AppUpdateState.Downloading -> LinearProgressIndicator(progress = { update.fraction ?: 0f })
            is AppUpdateState.RestartRequired -> Button(onClick = { update.restart() }, enabled = !copying) { Text("Restart") }
            else -> Button(onClick = { update.check() }, enabled = !update.busy) { Text("Check") }
        }
    }
}
```

<!-- example: rs/updates/own_card.rs -->
```rust
use kompoz::prelude::*;
use kompoz::updater::app_update_status;

// A card of the app's own on the same holder as AppUpdateCard: the library's words for the state, the app's own
// buttons. A restart waits while the app copies files (the update is in place, the running copy is the old one).
#[kompozable]
pub fn UpdatesRow(copying: bool) {
    let update = remember_app_update_state();
    Column(
        content = {
            Text(format!("{} {}", update.app_name(), update.current_version()));
            if let Some(status) = app_update_status(update.clone()) {
                Text(status);
            }
            match update.state() {
                AppUpdateState::Available(_) => {
                    let u = update.clone();
                    Button(on_click = move || u.update(), content = { Text("Update") });
                }
                AppUpdateState::Downloading { .. } => {
                    let fraction = update.fraction().unwrap_or(0.0);
                    LinearProgressIndicator(progress = move || fraction);
                }
                AppUpdateState::RestartRequired { .. } => {
                    let u = update.clone();
                    Button(on_click = move || u.restart(), enabled = !copying, content = { Text("Restart") });
                }
                _ => {
                    let u = update.clone();
                    Button(on_click = move || u.check(), enabled = !update.busy(), content = { Text("Check") });
                }
            }
        },
    );
}
```

`update()` tek adımda indirir, doğrular ve kurar. Kendi akışı olan bir uygulama için Play'in iki adımı yöneticidedir: `startUpdate()` (indir ve doğrula) ve `completeUpdate()` (kur); her yeni sürümün duyurusu için de `requestUpdateFlow()`.

## Her kurulum türü

Kopyanın nasıl kurulduğu dosyayı ve kurulumu belirler (`installKind`; `KOMPOZ_UPDATE_KIND` onu geçersiz kılar):

| Tür | Sürümün dosyası | Kurulum |
|---|---|---|
| Android APK | `<pkg>-<v>-android-<abi>.apk`, yoksa `<pkg>-<v>-android.apk` | PackageInstaller; "bilinmeyen uygulamaları yükle" izni bir kez istenir, uygulamaya dönülünce kurulum sürer |
| AppImage | `<pkg>-<v>-linux-<arch>.AppImage` | olduğu yerde değiştirilir, yolu korunur |
| Flatpak | uzak deposu varsa yok; yoksa `<pkg>-<v>-linux-<arch>.flatpak` | Flatpak portalı; uzak deposu olmayan bir paket yazılım merkezine devredilir |
| pacman, deb, rpm | `.pkg.tar.zst`, `.deb`, `.rpm` | paket yöneticisiyle `pkexec` (polkit'in kendi istemi) |
| tar | `<pkg>-<v>-linux-<arch>.tar.gz` | önekinde açılıp değiştirilir, kullanıcının yazamadığı yerde `pkexec` ile |
| Windows zip | `<pkg>-<v>-windows-<arch>.zip` | çalışan `.exe`'nin yanında açılıp değiştirilir, klasör gerektiriyorsa UAC ile |
| macOS uygulaması | `<pkg>-<v>-macos-<arch>.zip` (ya da `.dmg`) | imzası çalışan uygulamanınkine karşı denetlenir, tek adımda değiştirilir |
| Bir mağazanınki (Play, F-Droid, bir MSIX) | yok | mağazanınki: kendiliğinden denetim yok |
| Bir cargo derlemesi, web | yok | sürüm sayfası; web'de kart bir şey göstermez |

Mağaza sürümü `updater` özelliği olmadan derlenir: Google Play `REQUEST_INSTALL_PACKAGES`'ı kısıtlar, F-Droid kendi kendini güncellemeyi yasaklar. İzin ve PackageInstaller'ın oturumu `kompoz-installer`'ındır (`:kompoz-installer`, `updater`'ın açtığı `installer` özelliği; 10. bölüm, "APK'lar, başka bir uygulamanın dosya isteği"): iki özelliği de olmayan bir uygulama onu bildirmez. Bir Android uygulamasının Gradle sürüm türü ve cargo özellikleri yan yana gider (mağazanınki `updater` olmadan).

## Yeniden başlatma

Masaüstünde bir kurulumdan sonra yeni sürüm yerindedir, ama bu süreç hâlâ eskisini çalıştırır: uygulama `restart()`'ı çağırana dek durum `RestartRequired`'dır. Kütüphane kendiliğinden asla yeniden başlatmaz, çünkü uygulama bir şeyin ortasında olabilir (bir kopyalama, kaydedilmemiş bir iş); olağan bir çıkış da olur, sonraki açılış yeni sürümdür. `restart()` yeni programı `KOMPOZ_UPDATE_WAIT=<bu pid>` ve aynı argümanlarla başlatır, bu süreç her zamanki gibi kapanır; yeni süreç uygulamanın tek örneğini almadan önce onun bitmesini (en çok 10 sn) bekler. Android'de kurulum biterken sistem süreci değiştirir.

## İmzalı sürümler

Güncelleyici bir dosyayı yalnızca sürümün `SHA256SUMS`'ı onu indirilirken hesaplanan aynı özetle listeliyorsa kurar. Bildirim dosyasında `public_key` varsa önce `SHA256SUMS.sig`'in (signify'ın biçimi, Ed25519) o anahtarla doğrulanması gerekir; onsuz bir sürüm reddedilir. Hepsini `kompoz` aracı yapar:

1. `kompoz keys generate release.sec` bir anahtar çifti yapar ve bildirim dosyasının `public_key = "RW…"` satırını yazdırır. Gizli anahtarın metni deponun `KOMPOZ_SIGNING_KEY` gizli değerine girer; dosyanın kendisi silinir ya da çevrimdışı saklanır, asla işlenmez.
2. `kompoz package <platform>` paketlerin yanına `SHA256SUMS` yazar (aynı klasöre birkaç çalıştırma tek liste yapar).
3. `kompoz release sign dist`, gizli anahtar ortamındayken `dist`'in her dosyası üzerinden `SHA256SUMS`'ı ve imzasını yazar; `kompoz release verify dist` sürümü güncelleyicinin denetleyeceği gibi denetler.

`kompoz new`'un yazdığı yayın iş akışı bunu yayın işinde yapar, gizli anahtar yalnızca o adımın ortamına verilir:

```yaml
      - name: SHA256SUMS and its signature (kompoz release sign)
        env:
          KOMPOZ_SIGNING_KEY: ${{ secrets.KOMPOZ_SIGNING_KEY }}
        run: kompoz release sign dist
      - name: The release checked (kompoz release verify)
        run: kompoz release verify dist
```

Bir sürüm derlendiği anahtara güvenir: yeni bir anahtar eskisiyle imzalanmış bir sürümle gelir, ondan sonraki sürüm yenisiyle imzalanır.

Henüz olmayanlar (zsync farkları, KompozR'ın kendi sürümlerinde pacman paketi) ve hâlâ elle denetlenenler [bilinen sınırlarda](../../limits.tr.md#uygulama-güncellemeleri-kompoz-updater).
