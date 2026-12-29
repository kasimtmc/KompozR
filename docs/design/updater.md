# Design draft: an app updating itself from its GitHub releases

Status: **draft for review** (phase 1: research, design and API; nothing implemented). Asked for by the downstream
app Raf, whose Settings card should read like Konrul's: "Raf 0.1.0 / Raf güncel", a "Denetle" button, a
"Güncellemeleri kendiliğinden denetle" switch, and "Güncelle" once a release is out.

What this draft read: Konrul's updater (`app-rs/src/model/updates.rs`, `update_install.rs`, the Android
`Updater.kt` and the `airlink-update` crate under it), KompozR's HTTP layer (`kompoz-platform-sys`'s `http`,
`linux/curl`, `windows/http.rs`, `android/content.rs`, and the media modules' `MediaHttp` with macOS's
`NSURLSession` client in `kompoz-media`), the packager (kompoz-tool's `crates/kompoz-tool-core/src/package/`,
branch `appimage-update`), KompozR's release workflow, the libraries table, the manifest standard, kompoz-json,
kompoz-datastore and kompoz-notifications (a library with an Android module, a receiver and permissions).

## 1. Summary

- Two pieces of work: **the platform's HTTP client made complete** (streaming with progress and cancel, request
  headers, HTTPS only, on all four native platforms, in the core's `kompoz-platform-sys`), and **a new KompozR
  library, `kompoz-updater`** (umbrella feature `updater`, Kotlin package `dev.kompozr.updater`).
- The API is modelled on the one Android convention for this, **Play Core's in-app updates** (`AppUpdateManager`,
  `AppUpdateInfo`, `UpdateAvailability`, `InstallStatus`, `InstallState`, its KTX `requestUpdateFlow()` and
  `AppUpdateResult`), with GitHub's release in place of Play's, plus a Compose state holder for a Settings card
  (`rememberAppUpdateState()`), as KompozR's other services pair a manager with a `Local…`/`remember…`.
- Configuration comes from the app's manifest (`[package.metadata.kompoz.updates] github = "owner/repo"`), read
  at build time by a macro, as `app_id!()` reads the id: the running version is the app's Cargo `version`, the asset
  names the packager's.
- Security: HTTPS only (redirects included), the release's `SHA256SUMS` is required and every file is checked
  against it before anything is installed, no install without an asset that matches this copy's kind exactly,
  privileged steps only through `pkexec` with a fixed command line.
- Install kinds: `android` (PackageInstaller), `appimage`, `flatpak` (the Flatpak portal's own update monitor),
  `pacman`, `deb`, `rpm`, `tar`, `windows-zip`, `macos-app`, `store` (someone else updates it), `none` (a cargo
  build: the release page only). Each kind's assets, install and restart are in section 6.

## 2. What Konrul does, and what changes

Konrul's updater works and is the starting point, but it is app code with several things a framework can't keep:

| Konrul | Here |
|---|---|
| `airlink-update`: reqwest + rustls + ring + tokio + serde_json + sha2 | the platform's own HTTP clients (libcurl, WinHTTP, NSURLSession, HttpURLConnection), kompoz-json, the SHA-256 KompozR already has (kompoz-api-index's `sha256`): no new third-party crate |
| `newer()` drops pre-release suffixes (`0.3.0-beta` is not older than `0.3.0`) | SemVer 2.0.0 precedence, pre-release identifiers included, build metadata ignored |
| only `/releases/latest`, pre-releases never | `/releases/latest`, or `/releases` when the app takes pre-releases |
| kind by Konrul's own paths (`/opt/konrul/`, `packaging/install.sh`) | kind by the package managers' own records and the packager's layout (section 5) |
| SHA256SUMS used when present, skipped when missing | SHA256SUMS **required** |
| download into memory-backed `tokio` streams, no cancel | streamed to a `.part` file, hashed as it comes, cancellable |
| restart through `setsid sh -c 'while kill -0 …'` | the new process started with the old one's pid to wait for (section 7.3) |
| Windows: NSIS installer `/S`, PowerShell for the zip | the packager makes only the zip: unpacked and swapped by the library itself (renaming the running `.exe` is allowed on Windows) |
| Flatpak: the bundle opened in the software center | the Flatpak portal's `UpdateMonitor.Update()` (no extra sandbox permission); the bundle only where the install has no remote |
| Android: "grant the permission, then press Güncelle again" | the settings page opened, and the install continues by itself when the app resumes with the permission |
| strings, notices and the card are Konrul's | the library has no UI text: states and typed errors; the card and its words are the app's (a sample shows one) |

## 3. The HTTP layer

### 3.1 What there is

| Platform | Client | Whole body | Headers | Streaming with progress | Cancel | HTTPS only |
|---|---|---|---|---|---|---|
| Linux | libcurl, loaded at run time (`linux::curl`) | `get` (30 s cap) | `request`, `stream` | `stream` (`on_head`, `on_data`, 20 s stall limit) | callback, polled ~1/s | no (`http://` allowed, redirects to `http://` followed) |
| Windows | WinHTTP (`windows::http`) | `get` (30 s cap) | `request` | `Request::read` in parts (no callback API) | between parts | redirects https→http refused (WinHTTP's default policy); `http://` URLs allowed |
| macOS | NSURLSession, **in `kompoz-media`** (`macos/http.rs`), not in the core | yes | yes | yes (a delegate per request) | yes | ATS refuses `http://` unless the app opts out |
| Android | HttpURLConnection (`KompozContent.httpGet`) | yes, into a `byte[]` | **no** (no headers at all) | **no** | **no** | HttpURLConnection never follows a redirect across schemes; `http://` URLs allowed (cleartext blocked by default from API 28) |
| Web | none in the core (the media modules use the page's `fetch`) | | | | | |

Two layers overlap: the core's `kompoz_platform_sys::http` (`HttpGet = fn(&str) -> Option<Vec<u8>>`, the image
loader's) and the media engine's `MediaHttp` trait, whose Linux, Windows and macOS implementations sit in
`kompoz-media`. Neither is enough for the updater: Android can't send `User-Agent`/`Accept`/`If-None-Match` nor
stream a 40 MB APK with progress, macOS has no client in the core, and nothing refuses plain HTTP.

### 3.2 What is added (in the core: `kompoz-platform-sys`)

One request/stream API in `kompoz_platform_sys::http`, every native platform's client behind it, the existing
`http_get` and the media modules' `MediaHttp` then thin wrappers over it (cleanest: one client per platform, not
two):

```rust
pub struct HttpRequest<'a> {
    pub url: &'a str,
    pub headers: &'a [(String, String)],
    pub range: Option<(u64, Option<u64>)>,
    /// Only https:// for the URL and every redirect (an http:// step fails the request).
    pub https_only: bool,
    /// None of this many seconds without a byte (a stall); the whole transfer has no limit.
    pub stall_timeout_secs: u32,
}

pub struct HttpHead { pub status: u16, pub headers: Vec<(String, String)>, pub content_length: Option<u64>, pub final_url: Option<String> }

/// `on_head` once, then `on_data` for each part; either returning false ends it. `cancelled` is asked about once a
/// second (and between parts); the app quitting also ends it.
pub fn http_stream(
    request: &HttpRequest<'_>,
    on_head: &mut dyn FnMut(&HttpHead) -> bool,
    on_data: &mut dyn FnMut(&[u8]) -> bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), HttpError>;

/// A small body read whole (a release's JSON, SHA256SUMS), refused past `limit` bytes.
pub fn http_fetch(request: &HttpRequest<'_>, limit: usize) -> Result<(HttpHead, Vec<u8>), HttpError>;

pub enum HttpError { NoClient(String), Insecure(String), Connect(String), Timeout, Cancelled, TooLarge, Other(String) }
```

Per platform:

- **Linux**: `stream` exists; add `CURLOPT_PROTOCOLS_STR`/`CURLOPT_REDIR_PROTOCOLS_STR = "https"` when
  `https_only` (libcurl 7.85+; the bitmask `CURLOPT_PROTOCOLS`/`CURLOPT_REDIR_PROTOCOLS` on older ones, both
  tried), the response headers kept for `HttpHead`.
- **Windows**: `request` + `Request::read` exist; wrap them in `http_stream`, refuse a non-https URL before
  sending, check the final URL's scheme (WinHTTP's default policy already refuses https→http).
- **macOS**: move `NsHttp` from `kompoz-media/src/macos/http.rs` into the core (it needs objc2 and objc2-foundation, which
  kompoz-platform-sys already has on macOS, and block2, which the workspace has already: kompoz-platform's); kompoz-media then uses the core's. The redirect delegate refuses an
  `http://` step.
- **Android**: `KompozContent.httpOpen(request) → handle`, `httpRead(handle, buffer) → count`, `httpClose(handle)`
  (HttpURLConnection, headers set, the connection's `instanceFollowRedirects` with a check of each hop's scheme),
  JNI-called from the worker thread in 64 KiB parts; `cancelled` checked between reads, `disconnect()` on cancel.
  `httpGet` becomes a call of these.
- **Web**: not needed by the updater (section 6.12); left as it is.

**A public HTTP API?** Not required by the updater, which uses the core's API above. A public, Kotlin-shaped client
would mirror **Ktor's client** (`HttpClient`, `client.get(url) { header(…) }`, `bodyAsText()`,
`prepareGet(url).execute { it.bodyAsChannel() }`, `onDownload { sent, total -> }`), the HTTP client Compose
Multiplatform apps use. Proposed as **its own KompozR library (`kompoz-http`), a separate decision** (open
question 1): it is a large, independent API, and the updater shouldn't wait for it.

## 4. The library: `kompoz-updater`

- Crate `crates/libs/kompoz-updater`, `part = "library"`, umbrella feature `updater`, libraries table line
  `library updater updater kompoz_updater`, Kotlin package `dev.kompozr.updater`.
- Depends on: `kompoz-platform-sys` (HTTP, app id, paths, D-Bus for the Flatpak portal, JNI), `kompoz-coroutines`
  (`StateFlow`, `Dispatchers.IO`), `kompoz-runtime` (the Compose state holder), `kompoz-json` (the release's JSON),
  `kompoz-datastore` (the persisted settings, open question 4), and the SHA-256 and zip reader KompozR already has
  (open question 5). No new third-party crate.
- Android: a Gradle module `android/` (namespace `dev.kompozr.updater`) with `KompozUpdater.kt` and its manifest
  (section 6.1): merged into an app's manifest only when the app has the library. An app's store build that must not
  carry `REQUEST_INSTALL_PACKAGES` (Google Play restricts it to a few kinds of app) is built without the `updater`
  feature, or removes it with `tools:node="remove"` (and the library then reports `store`).
- Registers through `kompoz_platform_sys::library!(Library::new("kompoz-updater").on_start(start))`: `start`
  removes what an earlier update left, finishes a restart (section 7.3), registers the JNI natives.

### 4.1 Configuration from the manifest

```toml
[package.metadata.kompoz.updates]
github = "kasimtmc/Raf"      # owner/repo of the releases
prereleases = false          # also take pre-releases (default false)
```

New keys of the manifest standard (`updates`, `updates.github`, `updates.prereleases`), checked by
kompoz-api-index's `manifest` like every key. `kompoz::app_updates!()` reads them at build time with the
package's `name` and `version` and expands to an `AppUpdateConfig`; an app may build one by hand instead
(`AppUpdateConfig::github("kasimtmc/Raf", env!("CARGO_PKG_VERSION"))`). The packager can derive the AppImage's
update information from the same key (`gh-releases-zsync|kasimtmc|Raf|latest|raf-*-linux-x86_64.AppImage.zsync`,
the `appimage_update` key of branch `appimage-update`), so an app says where its releases are once (open question 9).

### 4.2 Public API, Rust

```rust
/// Where the releases are and what this copy is.
pub struct AppUpdateConfig {
    pub repository: String,          // "owner/repo"
    pub current_version: String,     // the app's Cargo version
    pub package: String,             // the Cargo package name: the assets' prefix
    pub prereleases: bool,
    /// The first automatic check after start, then the interval (defaults: 20 s, 12 h).
    pub first_check_delay: Duration,
    pub check_interval: Duration,
}

/// Process-wide, like NotificationManager: made once from the config, `LocalAppUpdateManager` in composition.
pub struct AppUpdateManager { /* … */ }

impl AppUpdateManager {
    pub fn create(config: AppUpdateConfig) -> AppUpdateManager;      // AppUpdateManagerFactory.create(…)
    /// What the Settings card shows (and what a notice reacts to).
    pub fn state(&self) -> StateFlow<AppUpdateState>;
    /// The automatic checks' switch, persisted (default on).
    pub fn auto_check(&self) -> StateFlow<bool>;
    pub fn set_auto_check(&self, on: bool);
    /// This copy's install kind (detected once, on a worker).
    pub fn install_kind(&self) -> InstallKind;
    /// Checks now (Play's `requestAppUpdateInfo()`): the latest release and whether it is newer.
    pub async fn request_app_update_info(&self) -> Result<AppUpdateInfo, UpdateError>;
    /// Downloads the available release's files for this kind and checks them (Play's flexible update's download).
    pub fn start_update(&self);
    /// Installs what was downloaded and restarts where that is sensible (Play's `completeUpdate()`).
    pub fn complete_update(&self);
    /// Stops a download (a running privileged install isn't stopped).
    pub fn cancel(&self);
    /// The release page in the browser (a `none`/`store` copy's only action, any copy's "notes").
    pub fn open_release_page(&self);
    /// Play KTX's `requestUpdateFlow()`.
    pub fn request_update_flow(&self) -> Flow<AppUpdateResult>;
}

pub struct AppUpdateInfo {
    pub update_availability: UpdateAvailability,
    pub available_version: String,   // "0.2.0" (the tag without its "v")
    pub tag: String,                 // "v0.2.0"
    pub prerelease: bool,
    pub published_at: String,        // RFC 3339, as GitHub gives it
    pub release_notes: String,       // the release's body, Markdown (kompoz-markdown can show it)
    pub release_page: String,        // html_url
    pub assets: Vec<ReleaseAsset>,   // every asset of the release
    /// The assets this copy would install (empty: it can't update itself; `can_install` false).
    pub install_assets: Vec<ReleaseAsset>,
    pub total_bytes_to_download: u64,
}

pub struct ReleaseAsset { pub name: String, pub url: String, pub size: u64, pub content_type: String }

pub enum UpdateAvailability { Unknown, UpdateNotAvailable, UpdateAvailable, DeveloperTriggeredUpdateInProgress }

/// The card's state (Play's InstallStatus, with the check's own steps before it).
pub enum AppUpdateState {
    Idle,                                        // never checked yet
    Checking,
    UpToDate { checked_at: SystemTime },
    Available(AppUpdateInfo),
    Downloading { info: AppUpdateInfo, bytes_downloaded: u64, total_bytes_to_download: u64 },
    Downloaded(AppUpdateInfo),                   // checked; complete_update() installs it
    RequiresPermission(AppUpdateInfo),           // Android: "install unknown apps" asked for
    Installing(AppUpdateInfo),                   // pkexec's prompt, the portal, Android's own screen
    PendingUserAction(AppUpdateInfo),            // Android: the system's confirmation is showing
    Restarting,
    Installed { version: String },               // told once, on the first start of the new version
    Failed { info: Option<AppUpdateInfo>, error: UpdateError },
}

pub enum InstallKind { Android, AppImage, Flatpak, Pacman, Deb, Rpm, Tar, WindowsZip, MacosApp, Store(String), None }

pub enum UpdateError {
    Offline(String), RateLimited { reset_at: Option<SystemTime> }, NoRelease, Http(u16), BadRelease(String),
    NoAsset,                         // the release has no file for this kind
    NoChecksum,                      // no SHA256SUMS, or no line for the file
    ChecksumMismatch { file: String },
    NotWritable(PathBuf),            // the AppImage's folder, the tar's prefix, the zip's folder, the .app's
    NoPolkit,                        // no pkexec, or no authentication agent (exit 127)
    NotAuthorized,                   // the password prompt dismissed (exit 126)
    InstallFailed { code: Option<i32>, message: String },
    // Android's PackageInstaller results
    Aborted, ConflictingSignature, Incompatible, Storage, Blocked, Invalid,
    Cancelled,
}

/// The Settings card's holder (Compose's `remember…State` shape), the manager's state collected.
#[kompozable] pub fn remember_app_update_state() -> AppUpdateCardState;
pub struct AppUpdateCardState { /* state(), auto_check(), set_auto_check(), check(), update(), cancel(), … */ }
pub static LocalAppUpdateManager: ProvidableCompositionLocal<Option<AppUpdateManager>>;
```

`check()` on the card is `request_app_update_info()` launched in the composition's scope; `update()` is
`start_update()` then, once `Downloaded`, `complete_update()` (one button: "Güncelle"; Play's flexible flow's two
steps stay available on the manager).

### 4.3 Public API, Kotlin syntax (`.kr`)

```kotlin
import dev.kompozr.updater.*

val updates = AppUpdateManagerFactory.create(appUpdates())     // appUpdates(): the manifest's [updates]

@Composable
fun UpdatesCard() {
    val update = rememberAppUpdateState()
    val state by update.state.collectAsState()
    val autoCheck by update.autoCheck.collectAsState()
    Card {
        Text("Raf ${BuildConfig.version}")
        Text(when (val s = state) {
            is AppUpdateState.Checking -> "Denetleniyor…"
            is AppUpdateState.UpToDate -> "Raf güncel"
            is AppUpdateState.Available -> "Raf ${s.info.availableVersion} çıktı"
            is AppUpdateState.Downloading -> "İndiriliyor · ${s.bytesDownloaded} / ${s.totalBytesToDownload}"
            is AppUpdateState.Installing, is AppUpdateState.PendingUserAction -> "Kuruluyor…"
            is AppUpdateState.Failed -> s.error.toString()
            else -> ""
        })
        if (state is AppUpdateState.Downloading) LinearProgressIndicator(progress = { update.fraction })
        Row {
            OutlinedButton(onClick = { update.check() }, enabled = !update.busy) { Text("Denetle") }
            if (state is AppUpdateState.Available) {
                Button(onClick = { update.update() }) {
                    Text(if (update.canInstall) "Güncelle" else "Sürüm sayfasını aç")
                }
            }
        }
        Row {
            Text("Güncellemeleri kendiliğinden denetle")
            Switch(checked = autoCheck, onCheckedChange = { update.setAutoCheck(it) })
        }
    }
}

// Play KTX's shape, for an app that reacts outside a card (a notice, a notification)
LaunchedEffect(Unit) {
    updates.requestUpdateFlow().collect { result ->
        if (result is AppUpdateResult.Available) notices.show("Raf ${result.updateInfo.availableVersion} çıktı")
    }
}
```

`AppUpdateResult` (Play KTX's): `NotAvailable`, `Available(updateInfo)` (`startUpdate()`), `InProgress(installState)`,
`Downloaded` (`completeUpdate()`). Kotlin names are the Rust ones in camelCase, as kotlin-index makes them.

### 4.4 State and flow

```
            start (+20 s, then every 12 h, while auto_check) ──┐   "Denetle" ──┐
                                                               v              v
 Idle ──> Checking ──> UpToDate                      (silent check: no Checking shown when
              │   └──> Failed(Offline|RateLimited|…)  Available is already showing; a silent
              v                                        check's failure goes back to the last state)
          Available ──"Güncelle"──> Downloading ──> Downloaded ──> Installing ──> Restarting ──> (new version starts)
              │  (can_install false:          │ cancel ─> Available                │                 └─> Installed (once)
              │   the release page)           └ ChecksumMismatch|Offline ─> Failed │
              │                                                                    ├ Android: RequiresPermission ─(resume, granted)─> Installing
              └ none/store: release page only                                      ├ Android: PendingUserAction ─> success: the process is replaced
                                                                                   └ NotAuthorized|NoPolkit|Conflicting… ─> Failed
```

- **Persisted** (DataStore preferences file `kompoz-updater`): `auto_check` (default true), `last_check` (time),
  `etag` of the last `/releases` answer (an `If-None-Match` check answered 304 doesn't count against GitHub's
  60-an-hour limit), `announced` (the last version the app was told about, so a notice comes once), `installing`
  (the version being installed: on the next start equal to the running version → `Installed` once, then cleared).
- **Timing**: the first automatic check `first_check_delay` after start, unless `last_check` is younger than the
  interval; then every `check_interval` while the app runs. No background job when the app isn't running
  (WorkManager on Android, timers on the desktop: open question 7).
- **One at a time**: a check while checking or downloading is ignored; the state's `busy` says so to the card.
- **Threads**: HTTP, hashing, unpacking and pkexec run on `Dispatchers.IO`'s workers; the state changes on the UI
  thread (a `StateFlow` set there).

## 5. Install kind detection

Detected once on a worker, first match wins:

| Order | Kind | How |
|---|---|---|
| 1 | `android` / `store(installer)` | `PackageManager.getInstallSourceInfo(pkg).installingPackageName` (API 30+; `getInstallerPackageName` below): `null`, `com.android.packageinstaller`, `com.google.android.packageinstaller`, `com.android.shell` (adb) or the app itself (it updated itself before) → `android`; any other (`com.android.vending`, `org.fdroid.fdroid`, `com.amazon.venezia`, `com.sec.android.app.samsungapps`, …) → `store(that)`. The manifest without `REQUEST_INSTALL_PACKAGES` → `store` too |
| 2 | `flatpak` | `$FLATPAK_ID` set (and `/.flatpak-info` present) |
| 3 | `appimage` | `$APPIMAGE` set, non-empty, an existing file |
| 4 | `pacman` | `/var/lib/pacman/local` exists and a package's `files` lists the running program (`/usr/lib/<pkg>/<prog>`: `pacman -Qqo` without spawning, by reading the local database's `files`); the package's name kept (the AUR's is `<pkg>-bin`) |
| 5 | `deb` | `/var/lib/dpkg/info/*.list` lists the program (read directly; `dpkg-query -S` as the fallback) |
| 6 | `rpm` | `rpm -qf <program>` answers a package (rpm's database is SQLite: asked, not read) |
| 7 | `tar` | the packager's layout: the program at `<prefix>/lib/<pkg>/<prog>`, `<prefix>/bin/<prog>` a link to it, `<prefix>/share/applications/<id>.desktop`, owned by no package manager (any prefix: `~/.local`, `/usr/local`, elsewhere) |
| 8 | `windows-zip` | Windows, the program beside the zip's files (`<prog>.exe` in a folder that isn't cargo's `target\{debug,release}` and has no `Cargo.toml` above it); an MSIX/Store install (`GetCurrentPackageFullName` succeeds) → `store` |
| 9 | `macos-app` | macOS, the program inside `<Name>.app/Contents/MacOS/`, not translocated (`SecTranslocateIsTranslocatedURL`, or the path under `/private/var/folders/…/AppTranslocation/`) |
| 10 | `none` | anything else: a cargo build, the web, an unknown layout |

An environment variable `KOMPOZ_UPDATE_KIND` overrides it (tests, and someone who knows better); the detection reads
through a small `Environment` trait (env vars, a root directory, the program's path, a command runner) so that CI
tests every row against a fake root.

## 6. Kinds: assets, install, restart

Asset names are the packager's (kompoz-tool `package/linux.rs`, `system.rs`, `windows.rs`, `macos.rs`,
`android.rs`). `<pkg>` is the Cargo package name, `<v>` its version, `<arch>` Rust's (`x86_64`, `aarch64`; the
.deb's file name too, though its control file says `amd64`). The matcher takes the exact name first, then the same
pattern with any version (a release whose files were renamed by hand is refused, not guessed at), and an app may
give its own matcher (`AppUpdateConfig::asset_names`).

| Kind | Asset(s) | Install | Restart |
|---|---|---|---|
| `android` | `<pkg>-<v>-android.apk` (the packager's, every ABI); `<pkg>-<v>-android-<abi>.apk` first where a release has per-ABI ones (`arm64`/`arm64-v8a`, `x86_64`, …, from `Build.SUPPORTED_ABIS`) | PackageInstaller session (6.1) | the system replaces the process; the confirmation screen offers "Open" |
| `appimage` | `<pkg>-<v>-linux-<arch>.AppImage` (+ `.AppImage.zsync`, for a delta, open question 8) | written beside `$APPIMAGE` as `.<name>.new` (same filesystem), `0755`, `fsync`, renamed over `$APPIMAGE` (the running one keeps its open file) | yes |
| `flatpak` | none from the release when the install has a remote; else `<pkg>-<v>-linux-<arch>.flatpak` | the Flatpak portal (6.2) | yes, `Spawn` with `LATEST_VERSION` |
| `pacman` | `<pkg>-bin-<pkgver>-1-<arch>.pkg.tar.zst` (`pkgver`: the version with `-` removed once, then `-`→`.`, `+`→`_`) | `pkexec pacman -U --noconfirm <file>` | yes |
| `deb` | `<pkg>-<v>-linux-<arch>.deb` | `pkexec apt-get install -y <abs path>` (resolves new dependencies); `pkexec dpkg -i <file>` without apt | yes |
| `rpm` | `<pkg>-<v>-linux-<arch>.rpm` | `pkexec dnf install -y <file>` (dnf 4 and 5); `pkexec zypper --non-interactive install <file>`; `pkexec rpm -U <file>` without either (open question 6: the packager's .rpm isn't signed) | yes |
| `tar` | `<pkg>-<v>-linux-<arch>.tar.gz` | unpacked into `<prefix>/lib/.<pkg>-update/`, then `lib/<pkg>` swapped by two renames, the other files of the layout copied over (6.3); a prefix the user can't write: open question 10 | yes |
| `windows-zip` | `<pkg>-<v>-windows-<arch>.zip` | unpacked into `<dir>\.update\`, the running `<prog>.exe` renamed `<prog>.exe.old` (allowed while it runs), the new files moved in; the `.old` removed on the next start (6.4) | yes |
| `macos-app` | `<pkg>-<v>-macos-<arch>.zip` (the `.app` zipped; the `.dmg` is for people) | unpacked beside the bundle, its signature checked (`codesign --verify`, the same ad hoc or Developer ID signer as the running one), the old bundle renamed aside, the new one renamed in, the old one removed (6.5) | yes, `open -n` the bundle after this process ends |
| `store(…)` | none | none: the store updates it; no automatic check, `Available` still shown if the app asks (`request_app_update_info`) | — |
| `none` | none | the release page | — |

The current KompozR release workflow (`cargo xtask package linux --flatpak --deb --rpm`) attaches no `.pkg.tar.zst`
(no makepkg on the runner): a `pacman` copy gets `NoAsset` → the release page and "update it with your AUR helper"
unless the app's own workflow builds it (`--aur` where makepkg is). Raf's release workflow must also attach
`SHA256SUMS` (KompozR's does: `sha256sum -- * > SHA256SUMS`); the packager could write it itself (open question 3).

### 6.1 Android

`KompozUpdater.kt`, a port of Konrul's `Updater.kt` with:

- `canRequestPackageInstalls()` false → `Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES` with `package:<pkg>`,
  state `RequiresPermission`; on the activity's next `ON_RESUME` the permission is checked again and the install
  continues by itself (denied: `Failed(NotAuthorized)`).
- `PackageInstaller.SessionParams(MODE_FULL_INSTALL)`, `setAppPackageName(<pkg>)` (a different package's APK
  fails), `setInstallReason(INSTALL_REASON_USER)`, on API 31+ `setRequireUserAction(USER_ACTION_NOT_REQUIRED)`
  (a silent update where the app is the installer of record), `setRequestUpdateOwnership` (API 34+) not called
  (another installer's ownership of the app isn't taken); the APK streamed from the app's cache (`cacheDir/updates/`) into
  `openWrite`, `fsync`, `commit` with an explicit `PendingIntent.getBroadcast` (`FLAG_MUTABLE` on 31+: the
  installer fills its extras).
- `KompozUpdater$Receiver`: `STATUS_PENDING_USER_ACTION` → the confirmation `Intent.EXTRA_INTENT` started
  (state `PendingUserAction`); `STATUS_SUCCESS` (the process ends as the package is replaced); `FAILURE_ABORTED`
  → `Aborted`; `FAILURE_CONFLICT` → `ConflictingSignature`; `FAILURE_INCOMPATIBLE` → `Incompatible` (a lower
  `versionCode` too: the release's must be higher; `kompoz package android` takes it from the app's Gradle file);
  `FAILURE_STORAGE` → `Storage`; `FAILURE_BLOCKED` → `Blocked`; `FAILURE_INVALID` → `Invalid`; anything else
  `InstallFailed{message: EXTRA_STATUS_MESSAGE}`. Results go to Rust through a registered native.
- The manifest the module merges:

```xml
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />
    <application>
        <receiver android:name="dev.kompozr.updater.KompozUpdater$Receiver" android:exported="false" />
    </application>
</manifest>
```

  `INTERNET` is the core's already. No `FileProvider` (the APK is streamed into the session, never handed to
  another app by URI).

### 6.2 Flatpak

The Flatpak portal (`org.freedesktop.portal.Flatpak`, on the session bus inside every sandbox, no extra permission)
has the update API Flatpak made for this: `CreateUpdateMonitor()` → an `UpdateMonitor` with the
`UpdateAvailable` signal and `Update(parent_window, options)` with `Progress` signals (`n_ops`, `op`, `progress`,
`status`: running, empty, done, failed). The library uses it where the installed ref has a remote (Flathub, a
repository): the GitHub release is only what the card shows. After `done`, `Spawn(…, flags: LATEST_VERSION)`
starts the new version and this one ends. An install from a bundle with no remote can't update this way: its
`.flatpak` asset is downloaded and checked, then opened with the software center (the portal's `OpenFile`),
Konrul's way; the state says so (`Installing`, then the app stays as it is). Uses the core's D-Bus client
(`kompoz_platform_sys::linux::dbus`).

### 6.3 tar

The layout is the packager's (`bin/<prog>` → `../lib/<pkg>/<prog>`, `lib/<pkg>/`, `share/applications`,
`share/icons/hicolor`, `share/metainfo`, `share/man`, `share/licenses/<pkg>`) in a top folder
`<pkg>-<v>-linux-<arch>/` with a README.txt. Unpacked in the process (gzip by miniz_oxide, already a dependency
of the workspace; a ustar/GNU/pax reader of ~200 lines; every path checked to stay under the target, no links
leaving it, no device files), into `<prefix>/lib/.<pkg>-update/`. Then `lib/<pkg>` → `lib/.<pkg>-old`, the new one
renamed in (an atomic step for the program and its files), the rest of the layout written over the old (atomic
per file), `lib/.<pkg>-old` removed on the next start. Files a newer version no longer has stay outside `lib/<pkg>`
unless the packager writes a list of the installed files (open question 10).

### 6.4 Windows

The packager makes only the zip (no installer, unlike Konrul's NSIS). Unpacked with KompozR's zip reader into
`<dir>\.update\`; a running `.exe` can't be overwritten or deleted but can be renamed, so `<prog>.exe` →
`<prog>.exe.old`, each new file moved in (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`), the new `<prog>.exe`
started with the old pid to wait for, the old one exits; the next start deletes `*.old` and `.update\`. A folder
the user can't write (`Program Files`) → `NotWritable` → the release page (no elevation of an unpacked zip:
open question 11).

### 6.5 macOS

The zip's `.app` unpacked next to the running bundle (same volume, so renames are atomic), its signature verified
with the Security framework (`SecStaticCodeCheckValidity`; its designated requirement satisfied by the running
app's: the same Developer ID team, or both ad hoc), the running bundle renamed `<Name>.app.old`, the new one
renamed in, `open -n <bundle>` after this process ends, the `.old` removed on the next start. A translocated app
(run from a quarantined download) or a bundle in a folder the user can't write → the release page. Tested only on
CI's macOS runners (no Mac at hand): open question 12.

### 6.6 Web

Not applicable: the page is the latest version whenever it loads. `InstallKind::None`, `request_app_update_info`
is `Failed(NoClient)`, the card hides itself (`AppUpdateManager::is_supported()` false).

## 7. Security

1. **HTTPS only.** The API URL, the asset URLs and every redirect (`https_only` of section 3.2). An asset URL must
   be `https://github.com/<owner>/<repo>/releases/download/…` (as `browser_download_url` is); its redirect target
   (`release-assets.githubusercontent.com`, `objects.githubusercontent.com`) is whatever GitHub sends, HTTPS.
2. **SHA256SUMS required.** The release must have an asset `SHA256SUMS` (≤ 1 MiB), lines of
   `<64 hex> [ *]<name>`; no file is installed without its line and a matching digest, computed as the file
   streams in. The downloaded length must equal the asset's `size`. A mismatch deletes the file.
3. **No install without an exact match.** Only the assets of section 6 for this kind and architecture; none →
   `NoAsset` and the release page. A newer version only (SemVer precedence; equal or older never installs).
4. **Privileged steps.** Only through `pkexec` with a fixed argv (no shell, no string from the release in it but
   the downloaded file's path in the app's own cache directory, which only the user can write); exit 126 →
   `NotAuthorized`, 127 → `NoPolkit`. polkit's prompt names the program run (`/usr/bin/apt-get`…); an app-specific
   polkit action with its own message is possible later (open question 6).
5. **What this does not protect against**: a compromised GitHub account or repository (it can publish a release
   and its SHA256SUMS together). A release signature checked against a public key built into the app (Ed25519
   over SHA256SUMS, minisign's format) would; it needs an Ed25519 verifier in KompozR (open question 2).
6. **Limits on what is read**: release JSON ≤ 4 MiB, SHA256SUMS ≤ 1 MiB, an archive's entries' paths and sizes
   checked, nothing extracted outside its target, a download's `.part` in the app's cache directory.
7. **Android**: the system checks the APK's signature against the installed one (`ConflictingSignature`), and the
   package name (`setAppPackageName`). F-Droid forbids self-updaters in its builds (the `store` kind keeps them off).

### 7.3 Restart without a shell

The new program is started directly (`/usr/bin/<prog>`, `$APPIMAGE`, the tar's program, the new `.exe`) with
`KOMPOZ_UPDATE_WAIT=<old pid>` and the app's original arguments; the library's `on_start` (before the app's
single-instance claim: to be checked in the core's start order) waits up to 10 s for that pid to end, so the new
launch doesn't hand itself to the old one. The old process then calls `exit_application()`. Flatpak's goes through
the portal's `Spawn`, macOS's through `open -n`, Android's is the system's.

## 8. Platform behaviour

| Platform / kind | Check | Download | Install | Restart | Can't: what the card offers |
|---|---|---|---|---|---|
| Android (APK) | yes | yes | PackageInstaller, the system's confirmation | system | permission denied: settings page again |
| Android (store, F-Droid) | on request only | — | — | — | the store's page (`market://details?id=`) |
| Linux AppImage | yes | yes | replace in place | yes | folder not writable: release page |
| Linux Flatpak (remote) | yes | the portal's | portal `Update` | `Spawn` latest | — |
| Linux Flatpak (bundle) | yes | yes | software center | — | — |
| Linux pacman | yes | yes (if attached) | pkexec pacman -U | yes | no `.pkg.tar.zst`: release page, "use your AUR helper" |
| Linux deb | yes | yes | pkexec apt-get / dpkg | yes | no polkit agent: release page |
| Linux rpm | yes | yes | pkexec dnf / zypper / rpm | yes | as deb |
| Linux tar | yes | yes | unpack over its prefix | yes | prefix not writable: open question 10 |
| Windows zip | yes | yes | unpack, swap the .exe | yes | folder not writable: release page |
| Windows MSIX/Store | on request only | — | — | — | — |
| macOS .app | yes | yes | unpack, verify, swap | `open -n` | translocated or not writable: release page |
| cargo build (`none`) | yes | — | — | — | release page |
| Web | — | — | — | — | card hidden |

## 9. Tests

**On CI** (headless, every platform's job where the code is):

- SemVer precedence (SemVer 2.0.0's own examples, `v` prefixes, build metadata, invalid tags refused).
- Release JSON parsing (`/releases/latest` and `/releases` fixtures shaped like GitHub's answers: drafts,
  pre-releases, no assets, a missing `SHA256SUMS`), 404 → `NoRelease`, 403/429 with `x-ratelimit-remaining: 0` →
  `RateLimited`, 304 with the stored ETag → the last answer.
- SHA256SUMS parsing (text and `*` binary forms, CRLF, duplicate names refused) and the streaming digest
  (NIST's vectors are kompoz-api-index's already).
- Asset matching: a table of every kind × arch × release file list, including renamed and missing files.
- Kind detection: every row of section 5 against a fake root (pacman's local database, dpkg's lists, the tar
  layout, `$APPIMAGE`, `$FLATPAK_ID`), and a fake command runner for `rpm -qf`.
- The download pipeline through the core's HTTP layer against a test server on 127.0.0.1 (as
  `kompoz-platform/tests/http_images.rs` does): progress, cancel, a stall, a short body, a wrong digest; with a
  test-only switch that allows `http://127.0.0.1` (never in a release build), and a test that `https_only` refuses
  `http://` URLs and an https→http redirect.
- The privileged installs' command lines: pkexec, apt-get, dnf, zypper, pacman replaced by stub scripts on `PATH`
  that record their argv and exit 0/126/127.
- AppImage replace, tar unpack-and-swap, the restart's wait (Linux job); zip unpack and running-`.exe` swap
  (Windows job); `.app` unpack, verify and swap of an ad hoc–signed test bundle (macOS job).
- The Flatpak portal: a fake `org.freedesktop.portal.Flatpak` on a test bus (kompoz-platform-sys's D-Bus testing
  module), its `UpdateMonitor` signals driving the state.
- The Android module compiles and its manifest merges (Android job); the receiver's status mapping as a Rust test
  of the codes.
- The Compose card: a headless `KompozTestRule` test of the sample card through every state.

**On the phone / the PC / a VM (by hand, once per platform before the release that ships it):** a real APK update
on the phone (permission flow, confirmation, a conflicting signature); AppImage, pacman (CachyOS), deb and rpm with
a real polkit prompt; a Flatpak from a test remote; Windows zip on the Windows PC; macOS only on CI.

## 10. Cost estimate

| Part | New code (approx. lines, tests included) |
|---|---|
| HTTP: `http_stream`/`http_fetch`, curl's HTTPS-only, WinHTTP's wrapper, NSURLSession moved into the core, Android streaming (Kotlin + JNI), `http_get`/`MediaHttp` over it, tests | 1,300 (≈400 of it moved) |
| SemVer, GitHub release client, SHA256SUMS, asset matching | 900 |
| Kind detection | 500 |
| Linux installs (AppImage, pacman, deb, rpm, tar with its tar reader), restart | 1,100 |
| Flatpak portal | 400 |
| Windows zip, macOS .app | 700 |
| Android module (Kotlin, manifest, JNI, permission resume) | 450 |
| Manager, state, persistence, Compose holder, `app_updates!()` and the manifest keys | 800 |
| Docs (guide en+tr section, reference, limits en+tr, CHANGELOG), Kotlin index, sample card | 600 |
| **Total** | **≈ 6,700** |

Work: four agents in parallel after review — (a) the HTTP layer, (b) the updater's core and Linux, (c) Android,
(d) Windows and macOS (b–d start on the HTTP layer's API as specified above) — then one combined CI round and the
hand tests. Binary cost for an app without the feature: none (a KompozR library, gated). With it: no new
third-party code.

## 11. Open questions

1. **A public HTTP library** (`kompoz-http`, Ktor client's API) now, later, or never? The updater doesn't need it.
2. **Release signatures**: SHA256SUMS protects against corruption and mirrors, not against a compromised repository.
   Add Ed25519-signed SHA256SUMS (a key in the manifest, an in-house verifier, the packager or the release
   workflow signing) now, or later as an option?
3. **SHA256SUMS from the packager**: should `kompoz package` write `SHA256SUMS` beside what it made (so every
   app's release has it without workflow code), or stay the release workflow's?
4. **Where the settings live**: kompoz-datastore (a dependency, but the framework's settings store) or a small
   file of the library's own in the app's data directory (lighter)?
5. **SHA-256 and zip reading at run time**: both are in `kompoz-api-index` (a build-tools crate, zip behind its
   `archives` feature). Depend on it from a runtime library, or move `sha256` (and the zip reader) into a runtime
   core crate (`kompoz-platform-sys`) that both use?
6. **rpm and polkit**: the packager's `.rpm` isn't signed; dnf 5 and zypper refuse an unsigned local package
   unless told (`--nogpgcheck`, `--allow-unsigned-rpm`). Pass those flags (the SHA-256 check stands in for the
   signature), or have the packager sign rpms? And should the packager ship a polkit action for the updater, for a
   prompt in the app's own words?
7. **Background checks** when the app isn't running (WorkManager on Android, nothing on the desktop): wanted, or
   only while it runs (Konrul's way)?
8. **AppImage delta updates (zsync)**: an in-house zsync client (rolling checksum, MD4 block sums, SHA-1 of the
   whole: ≈600 lines) in this stage, later, or never (whole-file download only)? And the AppImage's file name keeps
   the old version after an in-place replace (`raf-0.1.0-…AppImage` now holding 0.2.0): keep the path (desktop
   integrations point at it), or write the new name and remove the old?
9. **One manifest key**: derive the AppImage's `appimage_update` (branch `appimage-update`) from
   `[package.metadata.kompoz.updates] github`, so an app says where its releases are once?
10. **tar into a prefix the user can't write** (`/usr/local`): pkexec a copy, or refuse and open the release page?
    And should the packager write a list of the installed files, so an update can remove what a newer version no
    longer has?
11. **Windows zip in a folder that needs elevation**: refuse (release page), or re-run the app elevated
    (`runas`) to swap the files?
12. **macOS**: self-replace from the zip (section 6.5, testable only on CI's runners), or the release page only
    until a Mac can test it?
13. **A ready-made card**: should the library ship an `AppUpdateCard` composable (it would need material3 and the
    card's strings in Compose's translated sets), or only the state holder and a sample the app copies?
14. **Android store builds**: Play restricts `REQUEST_INSTALL_PACKAGES`. Is "build the Play flavor without the
    `updater` feature" enough, or should the library offer a manifest-free mode (kind `store`, release page only)
    selected at run time?
