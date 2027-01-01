# 17. App updates

`kompoz-updater` lets an app update itself from its GitHub releases, with the names of Google Play's in-app update API (`AppUpdateManager`, `AppUpdateInfo`, `startUpdate`, `completeUpdate`, `requestUpdateFlow`). It is a KompozR library, the umbrella's feature `updater` (with `material3` its ready-made card too); in Kotlin its names are in `dev.kompozr.updater`, in Rust in the prelude and `kompoz::updater`.

What it does, in order: it asks GitHub for the newest release, offers it when its version is newer (SemVer's order), downloads the file of the release made for how this copy was installed, checks it against the release's signed `SHA256SUMS`, installs it, and leaves the restart to the app.

## Where the releases are: the manifest

The app's `Cargo.toml` says where it updates itself from:

```toml
[package.metadata.kompoz.updates]
github = "kasimtmc/Notes"                                       # owner/repo of the releases
prereleases = false                                             # also take pre-releases (default false)
public_key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3"   # SHA256SUMS must be signed by it
```

`appUpdates()` in Kotlin (`kompoz::app_updates!()` in Rust) reads this table at build time, with the package's name (the release files' prefix: `notes-1.3.0-linux-x86_64.AppImage`), its version and the app's `name`, and gives the updater's `AppUpdateConfig`. A table the manifest standard refuses fails the build; [the manifest reference](../../reference/en/manifest.md) has every key. The packager derives the AppImage's update information from `github` too.

## The manager and the card

The app makes its `AppUpdateManager` once, on the UI thread, and provides it as `LocalAppUpdateManager` (the first one made is also its default). `AppUpdateCard()` is the Settings card: the app's name and version, the state in words, the download's progress, the release notes, Check, then Update (or the release page where this copy can't install), Cancel, Restart, and the switch of the automatic checks.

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

The automatic checks run 20 s after the start (unless one ran less than 12 h ago) and every 12 h while the app runs and the switch is on; nothing is checked while the app isn't running. The switch, the last check and GitHub's ETag are kept in the library's own DataStore. The card's texts are English and Turkish, in the UI's language; other languages fall back to English.

## A card of the app's own

`rememberAppUpdateState()` is the card's holder: `state` (`Idle`, `Checking`, `UpToDate`, `Available`, `Downloading` with its bytes, `Verifying`, `Downloaded`, on Android `RequiresPermission` ("install unknown apps" asked for) and `PendingUserAction` (the system's confirmation showing), `Installing`, `InstallingBySystem` (a Flatpak bundle handed to the software center, the next start the new version), `RestartRequired`, `Restarting`, `Installed` once on the new version's first start, `Failed` with its `UpdateError`), `busy`, `canInstall`, `fraction`, and `check()`, `update()`, `cancel()`, `restart()`, `setAutoCheck()`, `openReleasePage()`. With `resources`, `appUpdateStatus(update)` gives the library's words for the state.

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

`update()` downloads, verifies and installs in one step. An app with its own flow has Play's two steps on the manager, `startUpdate()` (download and verify) and `completeUpdate()` (install), and `requestUpdateFlow()` for a notice of each new version.

## Each kind of install

How the copy was installed decides the file and the install (`installKind`; `KOMPOZ_UPDATE_KIND` overrides it):

| Kind | The release's file | Install |
|---|---|---|
| Android APK | `<pkg>-<v>-android-<abi>.apk`, else `<pkg>-<v>-android.apk` | PackageInstaller; "install unknown apps" asked for once, the install going on as the app comes back |
| AppImage | `<pkg>-<v>-linux-<arch>.AppImage` | replaced where it is, its path kept |
| Flatpak | none with a remote; else `<pkg>-<v>-linux-<arch>.flatpak` | the Flatpak portal; a bundle without a remote handed to the software center |
| pacman, deb, rpm | `.pkg.tar.zst`, `.deb`, `.rpm` | `pkexec` (polkit's own prompt) with the package manager |
| tar | `<pkg>-<v>-linux-<arch>.tar.gz` | unpacked and swapped in its prefix, with `pkexec` where the user can't write it |
| Windows zip | `<pkg>-<v>-windows-<arch>.zip` | unpacked and swapped beside the running `.exe`, through UAC where the folder needs it |
| macOS app | `<pkg>-<v>-macos-<arch>.zip` (or `.dmg`) | its signature checked against the running app's, swapped in one step |
| A store's (Play, F-Droid, an MSIX) | none | the store's: no automatic check |
| A cargo build, the web | none | the release page; on the web the card shows nothing |

A store flavor is built without the `updater` feature: Google Play restricts `REQUEST_INSTALL_PACKAGES` and F-Droid forbids self-updates. The permission and PackageInstaller's session are `kompoz-installer`'s (`:kompoz-installer`, feature `installer`, which `updater` turns on; part 10, "APKs, another app's request for a file"): an app with neither feature doesn't declare it. An Android app's Gradle flavor and its cargo features go side by side (the store's without `updater`).

## Restarting

After a desktop install the new version is in place, but this process still runs the old one: the state is `RestartRequired` until the app calls `restart()`. The library never restarts by itself, because the app may be in the middle of something (a copy, unsaved work); quitting normally is fine too, the next launch is the new version. `restart()` starts the new program with `KOMPOZ_UPDATE_WAIT=<this pid>` and the same arguments, and this one quits as it always does; the new one waits (at most 10 s) for it to end before it claims the app's single instance. On Android the system replaces the process as the install finishes.

## Signed releases

The updater installs a file only when the release's `SHA256SUMS` lists it with the same digest, computed as it downloads. With `public_key` in the manifest, `SHA256SUMS.sig` (signify's format, Ed25519) must verify with that key first; a release without it is refused. The `kompoz` tool makes all of it:

1. `kompoz keys generate release.sec` makes a key pair and prints the manifest's `public_key = "RW…"` line. The secret key's text goes into the repository's secret `KOMPOZ_SIGNING_KEY`; the file itself is deleted or kept offline, never committed.
2. `kompoz package <platform>` writes `SHA256SUMS` beside the packages (several runs into one folder make one list).
3. `kompoz release sign dist` writes `SHA256SUMS` over every file of `dist` and its signature, with the secret in its environment; `kompoz release verify dist` checks the release as the updater will.

The release workflow `kompoz new` writes does it in its release job, the secret handed to that one step's environment alone:

```yaml
      - name: SHA256SUMS and its signature (kompoz release sign)
        env:
          KOMPOZ_SIGNING_KEY: ${{ secrets.KOMPOZ_SIGNING_KEY }}
        run: kompoz release sign dist
      - name: The release checked (kompoz release verify)
        run: kompoz release verify dist
```

A version trusts the key it was built with: a new key ships in a release signed by the old one, and the release after it is signed by the new one.

What isn't there yet (zsync deltas, a pacman package in KompozR's own releases) and what is still checked by hand is in [the known limits](../../limits.md#app-updates-kompoz-updater).
