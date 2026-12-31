# App updates: what a release must have, and what the updater does

`kompoz-updater` (feature `updater`) updates an app from its GitHub releases. This page is the contract between an
app's releases and its updater: the manifest, the files a release must have, the checks, each kind's install, the
states and errors, and the variables the library reads. The guide's "App updates" part shows the API at work.
Türkçesi: [app-updates.md](../tr/app-updates.md).

## The manifest

`[package.metadata.kompoz.updates]` ([the manifest standard](manifest.md)): `github` (`owner/repo`, required),
`prereleases` (false), `public_key` (signify's Ed25519 public key, `RW…`). `appUpdates()` / `kompoz::app_updates!()`
reads it at build time into an `AppUpdateConfig`: `repository`, `current_version` (the package's version),
`package` (the package's name), `app_name` (`[package.metadata.kompoz] name`, else the package's), `prereleases`,
`public_key`, `first_check_delay` (20 s) and `check_interval` (12 h). The packager derives the AppImage's update
information from `github` (`gh-releases-zsync|<owner>|<repo>|latest|<pkg>-*-linux-<arch>.AppImage.zsync`).

## The release

- The newest release: `/releases/latest`, or with `prereleases` the newest of `/releases` (drafts never). Newer only
  by SemVer 2.0.0's precedence (pre-release identifiers count, build metadata doesn't; a `v` before the version is
  allowed). Asked with the last answer's ETag (a 304 doesn't count against GitHub's 60 an hour); the answer at most
  4 MiB.
- Its files must be the repository's own downloads (`https://github.com/<owner>/<repo>/releases/download/…`).
- **`SHA256SUMS`** (at most 1 MiB): `sha256sum`'s lines, `<64 hex> [ *]<name>`, plain names, no name twice. The
  file's line must be there, and its digest and length equal to what is downloaded (hashed as it comes).
- **`SHA256SUMS.sig`**, required when the manifest has `public_key`: signify's signature (an `untrusted comment:`
  line, then base64 of `Ed`, the key's 8-byte number and the 64-byte Ed25519 signature) over `SHA256SUMS`'s exact
  bytes, its key number the manifest key's, verified before `SHA256SUMS` is read.
- The kompoz tool writes both: `kompoz package` writes `SHA256SUMS` (merged across runs into one folder),
  `kompoz release sign <dir>` writes it over every file of the folder and signs it with `KOMPOZ_SIGNING_KEY` (an
  unencrypted signify secret key, the text of `kompoz keys generate`'s file), `kompoz release verify <dir>` checks a
  release as the updater does.

## The file for this copy

Picked by its name's ending among the release's files that start with `<pkg>-`; where several end alike, the one
with the release's version wins, and two still alike are `BadRelease` (never a guess). `<arch>` is Rust's
(`x86_64`, `aarch64`).

| Kind (`InstallKind`) | How it is told | File | Install |
|---|---|---|---|
| `Android` | the installer of record is none, the system's package installer, the shell or the app | `-android-<abi>.apk` in `Build.SUPPORTED_ABIS`' order (`arm64-v8a` also `arm64`, `armeabi-v7a` also `armv7`/`arm`), else `-android.apk` | a PackageInstaller session (kompoz-installer's `install_package`, which brings `REQUEST_INSTALL_PACKAGES`) |
| `Store(installer)` | any other installer of record; an MSIX (`GetCurrentPackageFullName`) | — | its store's page |
| `Flatpak` | `$FLATPAK_ID` and `/.flatpak-info` | none with a remote, else `-linux-<arch>.flatpak` | the portal's `UpdateMonitor.Update()`; a bundle opened with the software center |
| `AppImage` | `$APPIMAGE`, an existing file | `-linux-<arch>.AppImage` | written beside it as `.<name>.new` and renamed over it: its path kept |
| `Pacman` | the program under `/usr/lib/<pkg>/` and pacman's record listing it | `-<arch>.pkg.tar.zst` | `pkexec pacman -U --noconfirm <file>` |
| `Deb` | the program under `/usr/lib/<pkg>/` and dpkg's list naming it | `-linux-<arch>.deb` | `pkexec apt-get install -y <file>` (`dpkg -i` without apt) |
| `Rpm` | the program under `/usr/lib/<pkg>/` and `rpm -qf` owning it | `-linux-<arch>.rpm` | `pkexec dnf install -y --nogpgcheck`, `zypper --non-interactive install --allow-unsigned-rpm` or `rpm -U` (the file vouched for by SHA256SUMS and its signature) |
| `Tar` | the program under `~/.local/lib/<pkg>/`, `/usr/local/lib/<pkg>/` or a prefix with the packager's layout (`kompoz-installed-files.txt`) | `-linux-<arch>.tar.gz` | unpacked into `lib/.<pkg>-update/`, swapped in, the old list's paths pruned; by `pkexec` of the library's fixed script where the prefix isn't the user's |
| `WindowsZip` | Windows, not a cargo build's folder | `-windows-<arch>.zip` | unpacked into `<dir>\.update\`, each file swapped in (the old one `.old` first); elevated through UAC where the folder needs it |
| `MacosApp` | inside `<Name>.app/Contents/MacOS/`, not translocated | `-macos-<arch>.zip`, else the `.dmg` | its signature checked against the running app's, swapped in one step |
| `None` | a cargo build, the web, anything else | — | the release page |

Every `pkexec` command is a fixed argv; the only variable part is a path in the app's own cache folder. pkexec's 126
is `NotAuthorized`, 127 `NoPolkit`.

## States and errors

`AppUpdateState`: `Idle`, `Checking`, `UpToDate { checked_at }`, `Available(info)`, `Downloading { info,
bytes_downloaded, total_bytes_to_download }`, `Verifying`, `Downloaded`, `RequiresPermission` (Android's "install
unknown apps"), `Installing`, `InstallingBySystem` (a Flatpak bundle handed to the software center),
`PendingUserAction` (Android's confirmation showing), `RestartRequired { version }`, `Restarting`,
`Installed { version }` (once, on the new version's first start), `Failed { info, error }`.

`UpdateError`: `Http` (Ktor's exception), `RateLimited { reset_at }`, `NoRelease`, `BadRelease`, `NoAsset`,
`NoChecksum`, `NoSignature`, `BadSignature`, `ChecksumMismatch { file }`, `NotWritable(path)`, `NoPolkit`,
`NotAuthorized`, `InstallFailed { code, message }`, PackageInstaller's `Aborted`, `ConflictingSignature`,
`Incompatible`, `Storage`, `Blocked`, `Invalid`, and `Cancelled`.

## What the library reads and keeps

| Name | What it is |
|---|---|
| `KOMPOZ_UPDATE_KIND` | overrides the kind: `android`, `appimage`, `flatpak`, `pacman`, `deb`, `rpm`, `tar`, `windows-zip`, `macos-app`, `store:<installer>`, `none` |
| `KOMPOZ_UPDATE_WAIT` | set by `restart()` on the new process: the old one's pid, waited for (at most 10 s) in the library's register hook, before the app's single-instance claim |
| `KOMPOZ_UPDATE_WAIT_LOCK` | a Flatpak's restart: the lock file the old version holds (its pid is another sandbox's) |
| `--kompoz-update-apply <zip> <sha256> <dir>` | Windows: the elevated swap step, the running program run again through UAC; handled by the register hook before any window, which then exits |
| the library's DataStore (`kompoz-updater`) | `auto_check`, the last check's time, GitHub's ETag, the version a notice was given for, the version being installed |
| the app's cache folder's `updates/` | the download (`.part` while it comes), removed once installed or at the next start |

Restarts are the app's: no desktop install restarts by itself; the state stays `RestartRequired` until the app calls
`restart()`. The limits: [docs/limits.md](../../limits.md#app-updates-kompoz-updater).
