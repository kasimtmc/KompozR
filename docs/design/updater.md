# Design: an app updating itself from its GitHub releases

Status: **design, decisions taken** (phase 1: research, design, API and the work plan; nothing implemented).
Asked for by the downstream app Raf, whose Settings card should read like Konrul's: "Raf 0.1.0 / Raf güncel", a
"Denetle" button, a "Güncellemeleri kendiliğinden denetle" switch, and "Güncelle" once a release is out.

What was read: Konrul's updater (`app-rs/src/model/updates.rs`, `update_install.rs`, the Android `Updater.kt` and
the `airlink-update` crate under it), KompozR's HTTP layer (`kompoz-platform-sys`'s `http`, `linux/curl`,
`windows/http.rs`, `android/content.rs`, the media modules' `MediaHttp` and macOS's `NSURLSession` client in
`kompoz-media`), the packager (kompoz-tool's `crates/kompoz-tool-core/src/package/`, branch `appimage-update`),
KompozR's release workflow, the libraries table, the manifest standard, kompoz-json, kompoz-datastore,
kompoz-notifications (an Android module with a receiver and permissions) and kompoz-material3's translated texts.

The public HTTP library that comes with this is designed in [http.md](http.md). Section 12 below is the
implementation plan for both.

## 1. Summary and decisions

| # | Decision |
|---|---|
| 1 | A public **`kompoz-http`** (Ktor's client API) comes now; the updater uses it ([http.md](http.md)) |
| 2 | **Ed25519-signed SHA256SUMS** now. The public key is in `[package.metadata.kompoz.updates]`; a signed release is required whenever the manifest has a key. Ed25519 is in-house: verification at run time, signing in kompoz-tool, one shared crate (`kompoz-crypto`, section 8) |
| 3 | `kompoz package` writes `SHA256SUMS`, and its signature when there is a key (section 9) |
| 4 | The updater's settings are kept in **kompoz-datastore** |
| 5 | SHA-256 and the zip reader leave kompoz-api-index for core crates of their own (`kompoz-crypto`, `kompoz-archive`); kompoz-api-index uses them from there; no run-time dependency on a build-tools crate |
| 6 | The rpm is trusted through SHA256SUMS and its signature: the unsigned-package flags are passed for that one file; a generic pkexec prompt, no per-app polkit action |
| 7 | No background check while the app isn't running |
| 8 | zsync deltas later; the AppImage keeps its path |
| 9 | `appimage_update` is derived from `updates.github` when not given |
| 10 | tar in a prefix the user can't write: copied with pkexec; the packager writes an installed-files list |
| 11 | Windows folder needing elevation: the install step re-run elevated (UAC) |
| 12 | macOS self-replace from the zip, tested on CI |
| 13 | A ready **`AppUpdateCard`** composable on the state holder; its texts are the library's, translated |
| 14 | A store flavor builds without the `updater` feature; the docs say so |
| 15 | (Raf) **Restart is the app's decision**: after a desktop install the library never restarts by itself (a file manager may be copying); the state becomes `RestartRequired`, the app calls `restart()`, `AppUpdateCard` shows a "Restart" button. Android's PackageInstaller flow is unchanged |
| 16 | (Raf) Kind detection and asset choice checked against Raf's working rules (section 5, section 6) |
| 17 | (user) The card's texts ship in English and Turkish only; other languages fall back to English until the translations stage |
| 18 | (user) kompoz-http comes with cookies (`HttpCookies`: `AcceptAllCookiesStorage`, `ConstantCookiesStorage`, a persistent storage), `Auth` (Bearer with refresh, Basic; Digest too), WebSockets (each platform's own client) and SSE (on the streaming body) ([http.md](http.md) sections 4 to 7) |
| 19 | (lead) Android's HTTP is Cronet's `HttpEngine` where present (Android 11+ with SDK extension 7); without it HttpURLConnection, where PATCH fails with `UnsupportedMethod` ([http.md](http.md) section 2) |

Crates (section 8 and http.md section 1):

| Crate | Kind | Has |
|---|---|---|
| `kompoz-crypto` | core, new | SHA-256 (moved from kompoz-api-index), SHA-512, Ed25519 verification; SHA-1 and MD5 (for protocols only: the WebSocket handshake and HTTP Digest, never for trust); feature `sign`: signing and key generation; signify's key and signature formats |
| `kompoz-archive` | core, new | the zip reader (kompoz-api-index's `jar`, extended), gzip and tar readers; feature `write`: the zip and tar.gz writers (moved from kompoz-tool's `package/archive.rs`) |
| `kompoz-platform-sys` | core | the core HTTP layer completed (http.md section 2) |
| `kompoz-http` | library, feature `http` | Ktor's client with its cookies, auth, WebSockets and SSE (http.md); feature `persistent-cookies` (kompoz-datastore) |
| `kompoz-updater` | library, feature `updater` | the updater; with kompoz-material3 present, `AppUpdateCard` |

## 2. What Konrul does, and what changes

| Konrul | Here |
|---|---|
| `airlink-update`: reqwest + rustls + ring + tokio + serde_json + sha2 | kompoz-http over the platforms' own clients, kompoz-json, kompoz-crypto: no new third-party crate |
| `newer()` drops pre-release suffixes | SemVer 2.0.0 precedence, pre-release identifiers included, build metadata ignored |
| `/releases/latest` only | `/releases/latest`, or `/releases` when the app takes pre-releases |
| kind by Konrul's own paths | kind by the package managers' records and the packager's layout (section 5) |
| SHA256SUMS used when present | SHA256SUMS required; with a key in the manifest, its Ed25519 signature too |
| download through tokio streams, no cancel | streamed to a `.part` file, hashed as it comes, cancelled with the coroutine |
| restart through `setsid sh -c 'while kill -0 …'`, by itself after the install | `RestartRequired`; the app calls `restart()`, which starts the new process with the old pid to wait for (section 7.3) |
| Windows: NSIS `/S`, PowerShell for the zip | the zip unpacked and swapped by the library (a running `.exe` can be renamed), elevated through UAC where the folder needs it |
| Flatpak: the bundle opened in the software center | the Flatpak portal's `UpdateMonitor.Update()`; the bundle only where the install has no remote |
| Android: "grant the permission, then press Güncelle again" | the install continues by itself when the app resumes with the permission |
| the card and its strings are Konrul's | `AppUpdateCard` and its texts are the library's, translated |

## 3. HTTP

The updater uses `kompoz-http` ([http.md](http.md)): one `HttpClient` with `UserAgent` (`<app name>/<version>`),
`DefaultRequest` (`Accept: application/vnd.github+json`, `X-GitHub-Api-Version: 2022-11-28`), `HttpTimeout`
(connect 15 s, socket 30 s; no whole-request limit on downloads) and `ContentNegotiation` with kompoz-json.
HTTPS only (the library's default). Its tests use `MockEngine`.

## 4. The library: `kompoz-updater`

- Crate `crates/libs/kompoz-updater`, `part = "library"`, umbrella feature `updater`, libraries table
  `library updater updater kompoz_updater`, Kotlin package `dev.kompozr.updater`.
- Depends on: `kompoz-http`, `kompoz-json`, `kompoz-crypto`, `kompoz-archive`, `kompoz-datastore`,
  `kompoz-coroutines`, `kompoz-runtime`, `kompoz-ui` (texts' locale, `exit_application`), `kompoz-platform-sys`
  (app id, paths, D-Bus for the Flatpak portal, JNI). Optional `kompoz-material3` (feature `material3`) for
  `AppUpdateCard`: the umbrella's `material3` feature enables `kompoz-updater?/material3`, so the card is there
  exactly when an app has both.
- Android: a Gradle module `android/` (namespace `dev.kompozr.updater`), `KompozUpdater.kt` and its manifest
  (section 6.1), merged into an app's manifest only when the app has the library.
- **Store flavors** build without the `updater` feature: no `REQUEST_INSTALL_PACKAGES` (Google Play restricts it),
  no self-update (F-Droid forbids it). The guide and the library's docs say so, with the Gradle flavor and the
  cargo feature set side by side.
- Registers through `kompoz_platform_sys::library!(Library::new("kompoz-updater").on_register(register))`:
  `register` finishes a restart (section 7.3) — the register hooks run before the app's single-instance claim, the
  start hooks after it (the core's order, checked by kompoz-platform's `tests/libraries.rs`) —, and the Android
  installer registers its natives in `on_jni_load`; what an earlier update left is removed as the manager is made.

### 4.1 Configuration from the manifest

```toml
[package.metadata.kompoz.updates]
github = "kasimtmc/Raf"                                         # owner/repo of the releases
prereleases = false                                             # also take pre-releases (default false)
public_key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3"   # signify's public key: SHA256SUMS must be signed by it
```

New keys of the manifest standard (`updates`, `updates.github`, `updates.prereleases`, `updates.public_key`),
checked by kompoz-api-index's `manifest` (the key's form: base64 of `Ed` + 8-byte key number + 32-byte key).
`kompoz::app_updates!()` reads them at build time with the package's `name` and `version` and expands to an
`AppUpdateConfig`. The packager derives `[package.metadata.kompoz.linux] appimage_update` from `github` when it
isn't given: `gh-releases-zsync|<owner>|<repo>|latest|<pkg>-*-linux-<arch>.AppImage.zsync`.

**Key rotation**: a version trusts the key it was built with. A new key ships in a release signed by the old one;
the release after it is signed by the new one.

### 4.2 Public API, Rust

```rust
pub struct AppUpdateConfig {
    pub repository: String,           // "owner/repo"
    pub current_version: String,      // the app's Cargo version
    pub package: String,              // the Cargo package name: the assets' prefix
    pub app_name: String,             // what the card says ("Raf")
    pub prereleases: bool,
    pub public_key: Option<String>,   // Some: a signed SHA256SUMS is required
    pub first_check_delay: Duration,  // 20 s
    pub check_interval: Duration,     // 12 h, while the app runs
}

/// Process-wide (one per app), as NotificationManager; `LocalAppUpdateManager` in composition.
pub struct AppUpdateManager { /* … */ }

impl AppUpdateManager {
    pub fn create(config: AppUpdateConfig) -> AppUpdateManager;     // AppUpdateManagerFactory.create(…)
    pub fn is_supported(&self) -> bool;                            // false on the web
    pub fn state(&self) -> StateFlow<AppUpdateState>;
    pub fn auto_check(&self) -> StateFlow<bool>;                   // persisted, default true
    pub fn set_auto_check(&self, on: bool);
    pub fn install_kind(&self) -> InstallKind;
    pub fn can_install(&self) -> bool;                             // this kind updates itself
    pub async fn request_app_update_info(&self) -> Result<AppUpdateInfo, UpdateError>;   // Play's
    pub fn start_update(&self);                                    // download and verify
    pub fn complete_update(&self);                                 // install (Play's completeUpdate); never restarts on the desktop
    /// The new version started and this one ended (state RestartRequired only): the app decides when.
    pub fn restart(&self);
    pub fn cancel(&self);                                          // a download; a privileged step isn't stopped
    pub fn open_release_page(&self);
    pub fn request_update_flow(&self) -> Flow<AppUpdateResult>;    // Play KTX's
}

pub struct AppUpdateInfo {
    pub update_availability: UpdateAvailability,
    pub available_version: String,    // "0.2.0"
    pub tag: String,                  // "v0.2.0"
    pub prerelease: bool,
    pub published_at: String,
    pub release_notes: String,        // Markdown
    pub release_page: String,
    pub assets: Vec<ReleaseAsset>,
    pub install_assets: Vec<ReleaseAsset>,   // what this copy installs (empty: can't update itself)
    pub total_bytes_to_download: u64,
}

pub struct ReleaseAsset { pub name: String, pub url: String, pub size: u64, pub content_type: String }

pub enum UpdateAvailability { Unknown, UpdateNotAvailable, UpdateAvailable, DeveloperTriggeredUpdateInProgress }

pub enum AppUpdateResult { NotAvailable, Available(AppUpdateInfo), InProgress(AppUpdateState), Downloaded(AppUpdateInfo) }

pub enum AppUpdateState {
    Idle,
    Checking,
    UpToDate { checked_at: SystemTime },
    Available(AppUpdateInfo),
    Downloading { info: AppUpdateInfo, bytes_downloaded: u64, total_bytes_to_download: u64 },
    Verifying(AppUpdateInfo),
    Downloaded(AppUpdateInfo),
    RequiresPermission(AppUpdateInfo),          // Android: "install unknown apps" asked for
    Installing(AppUpdateInfo),                  // pkexec's or UAC's prompt, the portal, Android's screen
    PendingUserAction(AppUpdateInfo),           // Android: the system's confirmation is showing
    /// Desktop: the new version is in place; this process still runs the old one until the app calls restart().
    RestartRequired { version: String },
    Restarting,                                 // restart() called
    Installed { version: String },              // once, on the first start of the new version
    Failed { info: Option<AppUpdateInfo>, error: UpdateError },
}

pub enum InstallKind { Android, AppImage, Flatpak, Pacman, Deb, Rpm, Tar, WindowsZip, MacosApp, Store(String), None }

pub enum UpdateError {
    Http(HttpException),              // offline, timeouts, 5xx …
    RateLimited { reset_at: Option<SystemTime> },
    NoRelease, BadRelease(String),
    NoAsset,                          // no file for this kind and architecture
    NoChecksum,                       // no SHA256SUMS, or no line for the file
    NoSignature,                      // a key in the manifest, no SHA256SUMS.sig
    BadSignature,                     // the signature doesn't verify with the manifest's key
    ChecksumMismatch { file: String },
    NotWritable(PathBuf),
    NoPolkit,                         // no pkexec, or no authentication agent (exit 127)
    NotAuthorized,                    // the prompt dismissed (pkexec 126, UAC declined)
    InstallFailed { code: Option<i32>, message: String },
    Aborted, ConflictingSignature, Incompatible, Storage, Blocked, Invalid,   // PackageInstaller's
    Cancelled,
}

/// The card's holder (Compose's remember…State), the manager's state collected.
#[kompozable] pub fn remember_app_update_state(manager: AppUpdateManager = LocalAppUpdateManager.current) -> AppUpdateCardState;
pub struct AppUpdateCardState { /* state, auto_check, busy, can_install, fraction; check(), update(), cancel(), restart(), set_auto_check(), open_release_page() */ }

/// The Settings card (feature material3).
#[kompozable] pub fn AppUpdateCard(
    modifier: Modifier = Modifier,
    state: AppUpdateCardState = remember_app_update_state(),
    show_release_notes: bool = true,
    colors: CardColors = CardDefaults.card_colors(),
);
```

`update()` is `start_update()` and, once `Downloaded`, `complete_update()`: one button. Play's two steps stay on the
manager for an app with its own UI. After a desktop install the state is `RestartRequired` and stays so until the
app calls `restart()` (from the card's "Restart" button, or when it judges the moment right: no copy, no unsaved
work); quitting normally is fine too, the next launch is the new version.

### 4.3 Public API, Kotlin syntax (`.kr`)

```kotlin
import dev.kompozr.updater.*

fun main() = application {
    val updates = remember { AppUpdateManagerFactory.create(appUpdates()) }    // appUpdates(): the manifest's
    CompositionLocalProvider(LocalAppUpdateManager provides updates) { App() }
}

@Composable
fun SettingsScreen() {
    Column {
        AppUpdateCard()                       // "Raf 0.1.0", "Raf güncel", Denetle, the switch, Güncelle
    }
}

// Or a card of the app's own, on the same holder:
@Composable
fun MyUpdatesCard() {
    val update = rememberAppUpdateState()
    val state by update.state.collectAsState()
    when (state) {
        is AppUpdateState.Available -> Button(onClick = { update.update() }) { Text("Güncelle") }
        is AppUpdateState.RestartRequired -> Button(onClick = { if (!copying) update.restart() }) { Text("Yeniden başlat") }
        else -> {}
    }
}

// Play KTX's flow, for a notice:
LaunchedEffect(Unit) {
    LocalAppUpdateManager.current.requestUpdateFlow().collect { result ->
        if (result is AppUpdateResult.Available) snackbar.showSnackbar("Raf ${result.info.availableVersion}")
    }
}
```

### 4.4 `AppUpdateCard` and its texts

A Material 3 `Card` (`OutlinedCard` look, the card's default colors) laid out as Konrul's:

```
┌───────────────────────────────────────────────────────┐
│ Raf 0.1.0                                             │
│ Raf güncel   ·   Raf 0.2.0 çıktı   ·   İndiriliyor · 12 MB / 40 MB │
│ [▓▓▓▓▓▓▓░░░░░░] (Downloading, Verifying)              │
│ Sürüm notları (expandable, Markdown as text)          │
│ [Denetle]        [Güncelle | Sürüm sayfasını aç | İptal | Yeniden başlat] │
│ Güncellemeleri kendiliğinden denetle          (switch)│
└───────────────────────────────────────────────────────┘
```

The texts are the library's own `Strings` (kompoz-material3's way: ids, a translation table per locale, the UI's
locale through `LocalStrings`' locale chain, English last), with the app's name and versions as arguments.
They ship in English and Turkish only (the user's decision); other languages fall back to English until the
translations stage adds them to the same table:

| Id | English | Türkçe |
|---|---|---|
| title | %1$s %2$s | %1$s %2$s |
| checking | Checking… | Denetleniyor… |
| up_to_date | %1$s is up to date | %1$s güncel |
| available | %1$s %2$s is out | %1$s %2$s çıktı |
| downloading | Downloading · %1$s / %2$s | İndiriliyor · %1$s / %2$s |
| verifying | Verifying… | Doğrulanıyor… |
| installing | Installing… | Kuruluyor… |
| restart_required | %1$s %2$s is installed: restart to use it | %1$s %2$s kuruldu: kullanmak için yeniden başlatın |
| restart | Restart | Yeniden başlat |
| check | Check | Denetle |
| update | Update | Güncelle |
| open_page | Open the release page | Sürüm sayfasını aç |
| cancel | Cancel | İptal |
| auto_check | Check for updates automatically | Güncellemeleri kendiliğinden denetle |
| notes | Release notes | Sürüm notları |
| allow_installs | Allow %1$s to install apps, then come back | %1$s'a uygulama yükleme izni verin, sonra geri dönün |
| error_* | one per `UpdateError` (offline, rate limited until %1$s, no file for this install, the download is damaged, the signature doesn't match, permission not given, no password prompt (polkit), signed with another key, …) | the same in Turkish |

### 4.5 State and flow

```
 start (+20 s unless checked < 12 h ago, then every 12 h while auto_check and the app runs) ──┐   "Denetle" ──┐
                                                                                             v              v
 Idle ──> Checking ──> UpToDate                (a silent check shows no Checking over Available,
              │   └──> Failed(Http|RateLimited|…) and its failure leaves the last state)
              v
          Available ──"Güncelle"──> Downloading ──> Verifying ──> Downloaded ──> Installing ──> RestartRequired ──restart()──> Restarting ──> (new version)
              │ (can't install:        │ cancel ─> Available   │ NoChecksum|BadSignature|        │   (desktop; the app decides)                └─> Installed (once)
              │  the release page)     └ Http ─> Failed        │ ChecksumMismatch ─> Failed      ├ Android: RequiresPermission ─(resume, granted)─> Installing
              └ none/store: release page                                                         ├ Android: PendingUserAction ─> the process is replaced
                                                                                                 └ NotAuthorized|NoPolkit|Conflicting… ─> Failed
```

- **Persisted** (a Preferences DataStore, `kompoz-updater`): `auto_check` (true), `last_check`, the `etag` of the
  last answer (a 304 to `If-None-Match` doesn't count against GitHub's 60 an hour), `announced` (the version a
  notice was given for), `installing` (the version being installed: equal to the running one at the next start →
  `Installed` once, then cleared).
- **One at a time**: a check while checking or downloading is ignored (`busy`).
- **Threads**: HTTP, hashing, unpacking, pkexec on the coroutines' workers; the state set on the UI thread.

## 5. Install kind detection

Once, on a worker, first match wins. Raf's working rules (`FLATPAK_ID`, `APPIMAGE`, `/usr/lib/<pkg>` with
pacman's, dpkg's or rpm's record, `~/.local/lib/<pkg>` and `/usr/local/lib/<pkg>` for tar) are its rows 2 to 7, with
two refinements: a record must list the running program (not only exist), and a tar in another prefix is found by
its layout. A `/usr/lib/<pkg>` program with no record is `none` (a hand copy: the release page).
`KOMPOZ_UPDATE_KIND` overrides it; read through an `Environment` trait (env
vars, a root directory, the program's path, a command runner) so that CI tests every row on a fake root.

| Order | Kind | How |
|---|---|---|
| 1 | `android` / `store(installer)` | `PackageManager.getInstallSourceInfo(pkg).installingPackageName` (API 30+; `getInstallerPackageName` below): `null`, `com.android.packageinstaller`, `com.google.android.packageinstaller`, `com.android.shell` or the app itself → `android`; any other (`com.android.vending`, `org.fdroid.fdroid`, …) → `store` |
| 2 | `flatpak` | `$FLATPAK_ID` set and `/.flatpak-info` present |
| 3 | `appimage` | `$APPIMAGE` set to an existing file |
| 4 | `pacman` | the program under `/usr/lib/<pkg>/` (Raf's rule) and pacman's record: `/var/lib/pacman/local/<pkg>-bin-*/` (or `<pkg>-*`, its `desc`'s `%NAME%` exactly the package's: `raf-tools-*` isn't `raf`'s) whose `files` lists the program |
| 5 | `deb` | the program under `/usr/lib/<pkg>/` and `/var/lib/dpkg/info/<pkg>.list` (or `<pkg>:<arch>.list`) listing it |
| 6 | `rpm` | the program under `/usr/lib/<pkg>/` and `rpm -q <pkg>` answering (the program's owner confirmed with `rpm -qf`) |
| 7 | `tar` | the program under `~/.local/lib/<pkg>/` or `/usr/local/lib/<pkg>/` (Raf's rule), or any other `<prefix>/lib/<pkg>/` with the packager's layout (`<prefix>/bin/<prog>` a link to it, `lib/<pkg>/kompoz-installed-files.txt`, section 9), and no package manager's record of it |
| 8 | `windows-zip` | Windows, the program in a folder that isn't cargo's `target\{debug,release}`, no `Cargo.toml` above it; packaged (`GetCurrentPackageFullName` succeeds) → `store` |
| 9 | `macos-app` | macOS, inside `<Name>.app/Contents/MacOS/`, not translocated (`SecTranslocateIsTranslocatedURL`) |
| 10 | `none` | a cargo build, the web, anything else |

## 6. Kinds: assets, install, restart

Names are the packager's: `<pkg>` the Cargo package name, `<v>` its version, `<arch>` Rust's (`x86_64`,
`aarch64`; the .deb's file name too). An asset is picked **by its ending**, as Raf picks it (`-linux-x86_64.AppImage`,
`-linux-x86_64.deb`, `-x86_64.pkg.tar.zst`, `-android-arm64.apk` …), among the release's files that start with
`<pkg>-`; where several end alike, the one with the release's version in its name wins, and two still alike are
`BadRelease` (never a guess). APKs: the device's ABIs in `Build.SUPPORTED_ABIS` order, each as
`-android-<abi>.apk` (`arm64-v8a` also as `arm64`, `armeabi-v7a` as `armv7`/`arm`, `x86_64`, `x86`), then the
universal `-android.apk`.

| Kind | Asset | Install | Restart |
|---|---|---|---|
| `android` | `<pkg>-<v>-android-<abi>.apk` for the device's first ABI where the release has per-ABI files, else `<pkg>-<v>-android.apk` (the packager's, every ABI) | PackageInstaller (6.1) | the system's (unchanged); its screen offers "Open" |
| `appimage` | `<pkg>-<v>-linux-<arch>.AppImage` | written beside `$APPIMAGE` as `.<name>.new`, `0755`, `fsync`, renamed over `$APPIMAGE`: **the path is kept** (desktop entries and launchers point at it) even though its name says the old version; a folder the user can't write → `NotWritable`, the release page | `restart()` |
| `flatpak` | none with a remote; else `<pkg>-<v>-linux-<arch>.flatpak` | the Flatpak portal (6.2) | `restart()`: `Spawn` with `LATEST_VERSION` |
| `pacman` | `<pkg>-bin-<pkgver>-1-<arch>.pkg.tar.zst` | `pkexec pacman -U --noconfirm <file>` | `restart()` |
| `deb` | `<pkg>-<v>-linux-<arch>.deb` | `pkexec apt-get install -y <file>`; `pkexec dpkg -i <file>` without apt | `restart()` |
| `rpm` | `<pkg>-<v>-linux-<arch>.rpm` | `pkexec dnf install -y --nogpgcheck <file>` (dnf 4 and 5); `pkexec zypper --non-interactive install --allow-unsigned-rpm <file>`; `pkexec rpm -U <file>` (rpm checks digests, not signatures, by default). The flags apply to that one local file, which SHA256SUMS and its signature already vouch for | `restart()` |
| `tar` | `<pkg>-<v>-linux-<arch>.tar.gz` | 6.3 | `restart()` |
| `windows-zip` | `<pkg>-<v>-windows-<arch>.zip` | 6.4 | `restart()` |
| `macos-app` | `<pkg>-<v>-macos-<arch>.zip` | 6.5 | `restart()`: `open -n` |
| `store(…)` | none | the store's; no automatic check | — |
| `none` | none | the release page | — |

Every `pkexec` command is a fixed argv (no shell, except 6.3's fixed script); the only variable part is a path in
the app's own cache directory, which only the user can write. polkit's own generic prompt is shown.

The release workflow must attach SHA256SUMS (and the signature): `kompoz package` writes them (section 9).
KompozR's current workflow attaches no `.pkg.tar.zst` (no makepkg on its runner): a `pacman` copy of such a
release gets `NoAsset` and the release page; an app whose workflow runs `--aur` where makepkg is gets it.

### 6.1 Android

`KompozUpdater.kt`, after Konrul's `Updater.kt`:

- `canRequestPackageInstalls()` false → `Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES` (`package:<pkg>`), state
  `RequiresPermission`; at the activity's next `ON_RESUME` checked again and the install continues (still denied:
  `Failed(NotAuthorized)`).
- `SessionParams(MODE_FULL_INSTALL)`, `setAppPackageName(<pkg>)`, `setInstallReason(INSTALL_REASON_USER)`, API 31+
  `setRequireUserAction(USER_ACTION_NOT_REQUIRED)` (silent where the app is the installer of record); the APK from
  `cacheDir/updates/` streamed into `openWrite`, `fsync`, `commit` with an explicit `PendingIntent.getBroadcast`
  (`FLAG_MUTABLE` on 31+).
- `KompozUpdater$Receiver`: `STATUS_PENDING_USER_ACTION` → `EXTRA_INTENT` started (`PendingUserAction`);
  `STATUS_SUCCESS`; `FAILURE_ABORTED` → `Aborted`; `FAILURE_CONFLICT` → `ConflictingSignature`;
  `FAILURE_INCOMPATIBLE` → `Incompatible` (a lower `versionCode` too); `FAILURE_STORAGE`, `FAILURE_BLOCKED`,
  `FAILURE_INVALID`; anything else `InstallFailed{message: EXTRA_STATUS_MESSAGE}`; results to Rust by a native.
- The module's manifest:

```xml
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />
    <application>
        <receiver android:name="dev.kompozr.updater.KompozUpdater$Receiver" android:exported="false" />
    </application>
</manifest>
```

### 6.2 Flatpak

`org.freedesktop.portal.Flatpak` (every sandbox has it, no extra permission): `CreateUpdateMonitor()` →
`UpdateMonitor` (`UpdateAvailable`, `Update(parent_window, options)`, `Progress`: running, empty, done, failed).
Used where the installed ref has a remote; the GitHub release is what the card shows. After `done` the state is
`RestartRequired`; `restart()` calls `Spawn(…, LATEST_VERSION)` and this one ends. A bundle install with no remote: its `.flatpak` downloaded,
verified, opened with the software center (the portal's `OpenFile`). The core's D-Bus client.

### 6.3 tar

The packager's layout (`bin/<prog>` → `../lib/<pkg>/<prog>`, `lib/<pkg>/`, `share/…`) in a top folder with a
README.txt, and (new, section 9) `lib/<pkg>/kompoz-installed-files.txt`: every path the archive installs,
relative to the prefix. Unpacked with kompoz-archive (paths checked to stay under the target, no link leaving it,
no device files) into `<prefix>/lib/.<pkg>-update/`. Then `lib/<pkg>` → `lib/.<pkg>-old`, the new one renamed in,
the rest of the layout written over the old one file by file (each atomic), the old list's paths that the new
list lacks removed, `lib/.<pkg>-old` removed on the next start. A prefix the user can't write (`/usr/local`): the
same steps by `pkexec /bin/sh -c '<the fixed script>' sh <staged> <prefix> <pkg>` (the script is the library's
text, the paths positional arguments, never spliced into it), one prompt.

### 6.4 Windows

The zip unpacked into `<dir>\.update\`; `<prog>.exe` → `<prog>.exe.old` (a running `.exe` can be renamed), each
new file moved in (`MoveFileExW`, `MOVEFILE_REPLACE_EXISTING`), then `RestartRequired` (`restart()` starts the new
`.exe` with the old pid to wait for); `*.old` and `.update\` removed at the next start. **A folder that needs elevation** (`Program Files`): the
swap step is re-run elevated: `ShellExecuteExW` with `runas` on the running program with
`--kompoz-update-apply <staged> <dir>` (`SEE_MASK_NOCLOSEPROCESS`), which the library's `on_register` handles before
any window (swap, exit code, exit); the unelevated app waits for it and goes to `RestartRequired`; `restart()`
starts the new version from the unelevated app (so it doesn't run elevated). UAC declined → `NotAuthorized`.

### 6.5 macOS

The zip's `.app` unpacked next to the running bundle (same volume), its signature checked
(`SecStaticCodeCheckValidity`, its designated requirement satisfied as the running app's: the same Developer ID
team, or both ad hoc), the running bundle renamed `<Name>.app.old`, the new one renamed in, `RestartRequired` (`restart()`: `open -n` once this
process ends), `.old` removed at the next start. A translocated app or a folder the user can't write → the release
page. Tested on CI's macOS runners with an ad hoc–signed test bundle.

### 6.6 Web

Not applicable: `is_supported()` false, `AppUpdateCard` shows nothing.

## 7. Security

1. **HTTPS only**: kompoz-http's default, every redirect included. Asset URLs must be
   `https://github.com/<owner>/<repo>/releases/download/…`.
2. **SHA256SUMS required**: ≤ 1 MiB, lines `<64 hex> [ *]<name>`, duplicate names refused; every file's line found
   and its digest equal, computed as it streams; its length equal to the asset's `size`.
3. **Signature required when the manifest has a key**: `SHA256SUMS.sig` (signify's format: `untrusted comment:`
   line, then base64 of `Ed` + key number + 64-byte signature) over SHA256SUMS's exact bytes, its key number the
   manifest key's, verified with Ed25519 before SHA256SUMS is read. No key in the manifest: SHA256SUMS alone.
4. **No install without an exact match**, and only a newer version (SemVer precedence).
5. **Privileged steps**: pkexec (fixed argv; 126 → `NotAuthorized`, 127 → `NoPolkit`), UAC (`runas` of the
   running program with a fixed argument), nothing else.
6. **Limits**: release JSON ≤ 4 MiB, archive entries' paths and sizes checked, nothing extracted outside its target.
7. **Android**: the system checks the APK's signer against the installed one and the package name.

### 7.3 Restart without a shell

Never by the library itself after an install: `complete_update()` ends in `RestartRequired`, and only the app's
`restart()` restarts (a file manager may be in the middle of a copy). `restart()` starts the new program
(`/usr/bin/<prog>`, `$APPIMAGE`, the tar's program, the new `.exe`) directly with `KOMPOZ_UPDATE_WAIT=<old pid>` and
the original arguments; the library's `on_register` waits up to 10 s for that pid
to end before the app's single-instance claim (the core registers the libraries before the claim and starts them
after it: checked in work package U2). The wait: on Windows the process's handle; on unix whether the
old process is still the new one's parent, and on Linux `/proc/<pid>` (not there, or a zombie: ended). macOS's
`open -n` runs once the old process ended (nothing to wait for); Flatpak's `Spawn` starts the new one in another
sandbox, whose pid namespace isn't the old one's: its install (U3) passes what to wait for its own way. The old process then calls `exit_application()` (the app's normal quit: its windows close, its state is saved as on
any quit). Flatpak's through the portal's `Spawn`, macOS's through `open -n` once this process ends. On Windows the
elevated swap's helper only swaps; `restart()` is still the unelevated app's. Android is unchanged: the system
replaces the process as PackageInstaller finishes.

## 8. The shared core crates

### 8.1 `kompoz-crypto` (core, no dependency)

- `sha256` (moved from kompoz-api-index, unchanged API), `sha512` (FIPS 180-4; Ed25519 needs it).
- `ed25519`: `PublicKey::from_bytes` (strict: a non-canonical `y ≥ p` refused, a small-order point refused, the
  identity refused), `Signature::from_bytes`, `verify(public_key, message, signature)` per RFC 8032 §5.1.7, with
  `S < L` required (non-canonical S refused) and R's encoding checked canonical; the cofactorless equation
  `[S]B = R + [k]A` (RFC 8032's, as libsodium's and dalek's strict verification). Field arithmetic in radix 2^51
  (`u128` products), points in extended coordinates, scalars mod L from 512 bits.
- feature `sign`: `SigningKey::from_seed`, `generate()` (the OS's randomness: `getrandom(2)` / `/dev/urandom`,
  `BCryptGenRandom`, `SecRandomCopyBytes`), `sign` (RFC 8032 §5.1.6, deterministic), constant-time scalar
  multiplication (fixed windows, conditional selects, no secret-dependent branches or indices).
- `signify`: public keys, unencrypted secret keys (`signify -G -n`'s: KDF rounds 0, its SHA-512 checksum), and
  signatures, read and written: a key made by OpenBSD's `signify -n` works, and a signature made here verifies with
  `signify -V`. An encrypted secret key (bcrypt_pbkdf) is refused, saying to make it with `-n` (CI keeps it in a
  secret).
- Tests: RFC 8032 §7.1's vectors and the non-canonical/small-order cases, copied from the local registry source
  (`~/.cargo/registry/src/*/aws-lc-sys-0.48.0/aws-lc/crypto/fipsmodule/curve25519/ed25519_test.cc`: RFC 8032 §7.1 and
  §5.1.3's rejections; its licence noted beside the data), plus cases of our own: every small-order point (the 8
  of them, and their non-canonical encodings), `S = L`, `S = L + 1`, `S ≥ 2^253`, a flipped bit in each part, a
  wrong key number, truncated and over-long inputs; SHA-512 by FIPS 180-4's examples; signing then verifying
  random messages; the signify formats against a fixed key and signature made by the tests.

### 8.2 `kompoz-archive` (core, miniz_oxide)

- `zip::ZipReader` (kompoz-api-index's `Jar`, extended with Unix modes, symbolic links and zip64), `gzip` and
  `tar` (ustar, GNU long names, pax `path`/`linkpath`/`size`) readers, each refusing a path outside its target.
- feature `write`: the zip and tar.gz writers moved from kompoz-tool's `package/archive.rs` (reproducible: fixed
  order and time, `SOURCE_DATE_EPOCH`), so kompoz-tool uses them from here.
- kompoz-api-index's `archives` feature and `jar`/`sha256` modules re-export from the new crates for one release
  (`#[deprecated]`), acknowledged in `xtask/api-breaks.txt` when removed; xtask and kompoz-tool move to the new
  crates directly. kompoz-api-index's PNG reader stays where it is.

## 9. The packager (kompoz-tool)

- `kompoz package <platform>` writes `SHA256SUMS` in `--out`, merged: the lines of the files it made replaced or
  added, others kept (several runs into one folder make one list), sorted by name, `sha256sum`'s format.
- With `KOMPOZ_SIGNING_KEY` set (a signify secret key, unencrypted, as one line of base64 or the key file's text),
  it also writes `SHA256SUMS.sig`; the key's public half must be the manifest's `updates.public_key` (else an error).
  A manifest with a key and no secret: SHA256SUMS written, a warning that the release would be refused unsigned.
- `kompoz release sign <dir>` (new): SHA256SUMS over every file of `<dir>` and its signature, failing without
  the secret when the manifest has a key. For workflows whose packages are made in several jobs (KompozR's,
  Raf's): run in the release job over the collected files.
- `kompoz release verify <dir>`: the release as an updater would check it.
- `kompoz keys generate` (new): a key pair in signify's format, the secret written to a file of mode 0600 and
  the public key printed for the manifest; never in `Cargo.toml`.
- The tar.gz's layout gets `lib/<pkg>/kompoz-installed-files.txt`.
- `appimage_update` derived from `updates.github` (section 4.1).
- The archive writers come from kompoz-archive; SHA-256 from kompoz-crypto.
- The release workflow template `kompoz new` writes (and KompozR's own) runs `kompoz release sign dist`.

## 10. Platform behaviour

| Platform / kind | Check | Download | Install | Restart | Can't: the card offers |
|---|---|---|---|---|---|
| Android (APK) | yes | yes | PackageInstaller | system | permission denied: the settings page again |
| Android store flavor | — (built without the feature) | | | | |
| Linux AppImage | yes | yes | replace in place, the path kept | `restart()` | folder not writable: release page |
| Linux Flatpak (remote) | yes | portal | portal `Update` | `restart()`: `Spawn` latest | — |
| Linux Flatpak (bundle) | yes | yes | software center | — | — |
| Linux pacman | yes | yes, if attached | pkexec pacman -U | `restart()` | no `.pkg.tar.zst`: release page |
| Linux deb | yes | yes | pkexec apt-get / dpkg | `restart()` | no polkit agent: release page |
| Linux rpm | yes | yes | pkexec dnf / zypper / rpm | `restart()` | as deb |
| Linux tar | yes | yes | unpack and swap (pkexec where needed) | `restart()` | no polkit agent: release page |
| Windows zip | yes | yes | unpack and swap (UAC where needed) | `restart()` | UAC declined: Failed |
| Windows packaged | — | | | | store |
| macOS .app | yes | yes | unpack, verify, swap | `restart()`: `open -n` | translocated, not writable: release page |
| cargo build | yes | — | — | — | release page |
| Web | — | — | — | — | nothing shown |

## 11. Tests

**CI** (each platform's job where the code is):

- kompoz-crypto: section 8.1's vectors and cases; kompoz-archive: round trips with the writers, archives made by
  GNU tar, bsdtar and Info-ZIP committed as small fixtures, path traversal, links leaving the target, zip64.
- SemVer (2.0.0's own precedence examples, `v` prefixes, build metadata, bad tags).
- The release client against `MockEngine`: `/releases/latest` and `/releases` shaped like GitHub's answers,
  drafts, pre-releases, 404 → `NoRelease`, 403/429 with `x-ratelimit-remaining: 0` → `RateLimited`, 304 with the
  ETag, SHA256SUMS and signature present, missing, wrong, damaged, of another key.
- Asset matching: every kind × arch × file list. Kind detection: every row of section 5 on a fake root.
- The download: progress, cancel, a short body, a wrong digest (MockEngine).
- The privileged installs' command lines with stub `pkexec`/`apt-get`/`dnf`/`zypper`/`rpm`/`pacman` on `PATH`
  recording argv and exiting 0/126/127; tar's pkexec script run with a stub pkexec that runs it unprivileged.
- No desktop install restarts by itself (each ends in `RestartRequired`, no process started); `restart()` starts
  the new one with `KOMPOZ_UPDATE_WAIT` and the old one's wait works.
- AppImage replace, tar unpack-swap-and-prune, the restart's wait (Linux); zip swap of a running `.exe` (Windows;
  the elevated path's argument handling, UAC itself by hand); `.app` unpack, verify and swap (macOS).
- The Flatpak portal faked on a test bus (kompoz-platform-sys's D-Bus testing module).
- Android: the module builds and its manifest merges; the receiver's status mapping as a Rust test of the codes.
- `AppUpdateCard` headless (`KompozTestRule`) in every state (its "Restart" button in `RestartRequired`), in English and Turkish; the `.kr` samples compiled.
- kompoz-tool: SHA256SUMS merging, signing and `release verify`, a signature checked by kompoz-crypto, the
  installed-files list, `appimage_update` derived.

**By hand, before the release that ships it**: an APK update on the phone (permission, confirmation, a
conflicting signature); AppImage, pacman (CachyOS), deb and rpm with a real polkit prompt; tar under `/usr/local`;
a Flatpak from a test remote; the Windows zip on the Windows PC, in a folder needing UAC too; and one signed
release of Raf end to end.

## 12. Implementation plan

Work packages for separate agents. "Needs" is what must be merged first. Packages that need nothing from each
other run in parallel:

```
round 1:  C1 crypto   C2 archive   H1 core HTTP   U1 manifest keys
round 2:  T1 tool (C1, C2)   H2 kompoz-http (H1, C1)   W1 core WebSockets (H1, C1)
round 3:  H3 cookies + auth (H2)   H4 WebSockets API (H2, W1)   H5 SSE (H2)   U2 updater core (C1, H2, U1)
round 4:  U3 Linux (U2, C2)   U4 Android (U2)   U5 Windows + macOS (U2, C2)   U6 card (U2)
round 5:  U7 docs and wiring (all)
```

| WP | What | Files | Needs | Tests |
|---|---|---|---|---|
| **C1** kompoz-crypto | The crate: SHA-256 moved, SHA-512, SHA-1, MD5, Ed25519 verify, the `sign` feature, the signify formats. kompoz-api-index and xtask moved onto it (re-export, deprecated) | `crates/core/kompoz-crypto/**`, `crates/core/kompoz-api-index/src/{lib,sha256}.rs`, `xtask/src/shaders.rs`, workspace `Cargo.toml`, `xtask/api-breaks.txt` | — | 8.1; SHA-1 and MD5 by RFC 3174's and RFC 1321's examples |
| **C2** kompoz-archive | The crate: zip reader moved and extended, gzip and tar readers, the `write` feature with the writers ported from kompoz-tool. kompoz-api-index and xtask moved onto it | `crates/core/kompoz-archive/**`, `crates/core/kompoz-api-index/src/{lib,jar}.rs`, `xtask/src/{compose_l10n,material_icons,material3_strings,compose_ui_strings}.rs` | — | 8.2 |
| **H1** core HTTP | `http_execute` and its types: curl, WinHTTP, NSURLSession moved in. Android: **Cronet's HttpEngine where present** and HttpURLConnection otherwise (Kotlin + JNI), `platformHttpFeatures()`. Each platform's own cookie jar off. `http_get` and the media modules' `MediaHttp` over it, their own clients removed | `crates/core/kompoz-platform-sys/src/{http.rs,linux/curl/*,windows/http.rs,macos/http.rs,android/content.rs}`, `crates/core/kompoz-platform/android/.../KompozContent.kt` (+ `KompozHttpEngine.kt`), `crates/libs/kompoz-media/src/{downloads.rs,macos/http.rs,windows/proxy.rs,…}` | — | http.md §9 (core, Android's two paths); the image and media tests still pass |
| **W1** core WebSockets | `kompoz_platform_sys::websocket`: `ws_connect`, the RFC 6455 frame codec and handshake. libcurl's API with the CONNECT_ONLY fallback, WinHTTP's WebSocket, `NSURLSessionWebSocketTask`, Android's SSLSocket path (Kotlin + JNI). In files of its own beside H1's | `crates/core/kompoz-platform-sys/src/websocket/{mod,frame,handshake}.rs`, `linux/curl/ws.rs` (+ the ws symbols in `ffi.rs`), `windows/websocket.rs`, `macos/websocket.rs`, `android/websocket.rs`, `KompozWebSocket.kt` | H1 (the curl table and the moved NSURLSession), C1 (SHA-1) | http.md §9 (WebSockets, core) |
| **H2** kompoz-http | The library: client, config, `HttpTimeout`/`ContentNegotiation`/`UserAgent`/`DefaultRequest`/`HttpRequestRetry`/`HttpRedirect`/`Logging`, builders, response, channel, forms, multipart, exceptions, the platform engine, the web engine (JS), `MockEngine`. Kotlin index, `.kr` samples | `crates/libs/kompoz-http/**`, `crates/core/kompoz/{Cargo.toml,libraries.txt,src/…}`, `xtask/src/kotlin_index.rs` | H1, C1 | http.md §9 (client) |
| **H3** cookies and auth | `HttpCookies` (RFC 6265, the three storages, the `persistent-cookies` feature, the web's `credentials`), `Auth` (bearer with refresh, basic, digest) | `crates/libs/kompoz-http/src/plugins/{cookies,auth}/**`, the web JS's part, samples | H2 | http.md §9 (cookies, auth) |
| **H4** WebSockets API | `WebSockets` plugin, sessions, frames, the converter, the web's `WebSocket` in the JS module, `MockEngine`'s WebSocket | `crates/libs/kompoz-http/src/websocket/**`, the web JS's part, samples | H2, W1 | http.md §9 (WebSockets, API and web) |
| **H5** SSE | `SSE` plugin, the WHATWG parser, reconnection, typed events | `crates/libs/kompoz-http/src/sse/**`, samples | H2 | http.md §9 (SSE) |
| **T1** kompoz-tool | SHA256SUMS in `package`, `release sign`/`verify`, `keys generate`, the installed-files list, `appimage_update` derived, writers from kompoz-archive. In the kompoz-tool repo; KompozR's `xtask/kompoz-tool.toml` pin moved after | kompoz-tool `crates/kompoz-tool-core/src/package/{mod,linux,archive,system}.rs`, a new `release.rs`, `keys.rs`, the CLI | C1, C2 | §11 (kompoz-tool) |
| **U1** manifest keys | `updates.*` in the manifest standard, `app_updates!()` | `crates/core/kompoz-api-index/src/manifest.rs`, `crates/core/kompoz-macros/src/app_updates.rs`, `docs/reference/{en,tr}/manifest.md` | — | the manifest checks; the macro's expansion |
| **U2** updater core | The crate's skeleton, config, SemVer, the release client (on kompoz-http), SHA256SUMS and its signature, asset matching, kind detection (every kind), download and verify, the state (`RestartRequired`), DataStore persistence, `restart()` and its wait; the hooks' order with the single-instance claim checked | `crates/libs/kompoz-updater/src/{lib,config,version,release,sums,assets,kind,download,state,store,restart}.rs` | C1, H2, U1 | §11 (all but the installs) |
| **U3** Linux installs | AppImage, deb, rpm, pacman, tar (with pkexec), the Flatpak portal | `src/install/{appimage,packages,tar,flatpak}.rs` | U2, C2 | §11 (Linux) |
| **U4** Android | The Gradle module, `KompozUpdater.kt`, its manifest, JNI, the permission resume, store detection | `crates/libs/kompoz-updater/android/**`, `src/android.rs` | U2 | §11 (Android) |
| **U5** Windows and macOS | The zip swap, the UAC step, the `.app` swap and its signature check | `src/install/{windows,macos}.rs` | U2, C2 | §11 (Windows, macOS) |
| **U6** the card | `remember_app_update_state`, `AppUpdateCard` with its "Restart" button, `Strings` in English and Turkish, the umbrella's weak feature | `src/card.rs`, `src/strings*.rs`, `samples/*.kr`, `crates/core/kompoz/Cargo.toml` | U2 | §11 (card) |
| **U7** docs and wiring | The guide's sections en+tr (updates; HTTP with cookies, auth, WebSockets, SSE), the reference pages, limits en+tr (PATCH without HttpEngine, the web's uploads, cookies and WebSocket headers, no per-message deflate on Android and the curl fallback, no public suffix list, zsync later), CHANGELOG, the catalog and components lists, the showcase's Settings card, notes for Raf's release workflow | `docs/**`, `CHANGELOG.md`, `examples/showcase/…` | every other WP | `xtask docs/catalog/components-list/features/kotlin-index --check` |

- **Rounds.** Round 1 runs four agents at once. Round 2 runs three. Round 3 runs four: H3, H4 and H5 touch
  separate modules of kompoz-http, and U2 is in another crate. Round 4 runs four.
- **Checks.** Each package runs its own crate's tests, clippy, fmt and the xtask checks locally.
- **CI.** The lead runs one combined CI round at the end.

## 13. Cost estimate

| Part | Lines (approx., tests included) |
|---|---|
| C1 kompoz-crypto (SHA-512, SHA-1, MD5, Ed25519 field/group/scalar, verify, sign, signify, vectors) | 1,900 |
| C2 kompoz-archive (readers new and moved, writers moved) | 1,100 (≈600 moved) |
| H1 core HTTP (four clients, NSURLSession moved, Android's HttpEngine and HttpURLConnection paths, wrappers) | 2,400 (≈400 moved) |
| W1 core WebSockets (codec and handshake, libcurl's API and fallback, WinHTTP, NSURLSession, Android SSLSocket) | 2,300 |
| H2 kompoz-http (API, plugins, forms, multipart, engines, MockEngine, web JS, Kotlin index, samples) | 3,000 |
| H3 cookies and auth | 1,600 |
| H4 WebSockets API, web's WebSocket, mock | 900 |
| H5 SSE | 600 |
| T1 kompoz-tool | 700 |
| U1 manifest keys and macro | 250 |
| U2 updater core | 1,800 |
| U3 Linux installs and the Flatpak portal | 1,300 |
| U4 Android | 500 |
| U5 Windows and macOS | 800 |
| U6 card and texts | 600 |
| U7 docs (en+tr), CHANGELOG, showcase | 1,200 |
| **Total** | **≈ 21,000** (≈1,000 of it moved) |

## 14. Questions left

None. Every question was decided by the user or the lead (section 1).
