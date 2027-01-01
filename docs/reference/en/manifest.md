# The manifest standard

A KompozR package says what it is in its `Cargo.toml`: Cargo's own `[package]` fields and KompozR's table, `[package.metadata.kompoz]`. Two kinds of package have that table:

- **an app**: its identity on every platform and what its packages say of it (`kompoz package` reads them; `app_id!()` reads its id at build time, `app_updates!()` where it updates itself from);
- **a KompozR package**, one with `part`: a crate of the framework's core, an add-on library (KompozR's own or a third party's, see [libraries](libraries.md)), or a tool: what it is, the core it works with, and what Cargo doesn't see of it (its Android module, its JavaScript for the web, the system libraries it loads).

The standard is one table in the framework (kompoz-api-index's `manifest` module, a crate the `kompoz` tool depends on): `cargo xtask manifests --check` (CI's linux job) checks every manifest of the repository against it, and that this page in both languages names each of its keys. A key the standard doesn't have is an error, with the nearest known key suggested (`mime_type`? `mime_types`), so a typo isn't silently ignored; so is a value of the wrong type, or one a key doesn't take. Türkçesi: [manifest.md](../tr/manifest.md).

## An app

```toml
[package]
name = "notes"
version = "1.2.0"                 # the app's version on every platform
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
packages = ["com.example.gallery"]  # the other apps it opens (Android 11+'s package visibility)
intents = [{ action = "android.intent.action.VIEW", scheme = "geo" }]  # the intents whose apps it lists

[package.metadata.kompoz.linux]
appimage_update = "gh-releases-zsync|example|notes|latest|notes-*-linux-x86_64.AppImage.zsync"  # where its AppImage's updates are
dbus_services = ["org.freedesktop.FileManager1"]  # the D-Bus names the bus starts it for

[package.metadata.kompoz.updates]
github = "example/notes"          # the repository whose releases it updates itself from
prereleases = false               # also pre-releases (default false)
public_key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3"  # signify's: its releases' SHA256SUMS signed by it
```

### Cargo's fields

| Field | What KompozR makes of it |
|---|---|
| `name` | the program's name; the app's name where `name` below isn't given (capitalized) |
| `version` | the app's version everywhere: AppStream's release, the .deb's, .rpm's and AUR package's, macOS's `CFBundleShortVersionString` and `CFBundleVersion`, Windows' file and product version (the build script's resources), Android's `versionName`. Semantic versioning (`1.2.0`) |
| `description` | the packages' long description; its first sentence the summary where `summary` isn't given |
| `license` | the packages' licence (an SPDX expression) |
| `authors` | the maintainer where `maintainer` isn't given (the first one with an address) |
| `homepage`, `repository` | AppStream's and the packages' home page (the repository where there is no homepage) |

### `[package.metadata.kompoz]`

Every key is optional for an app of KompozR's own repository; outside it, `id` is required to package the app.

| Key | Type | Default | What it is |
|---|---|---|---|
| `id` | text | (none) | The app's id, reverse DNS of three parts or more (`com.example.notes`; letters, digits and `_`, `-` not in the last part): Wayland's `app_id`, X11's `WM_CLASS`, Windows' AppUserModelID, the desktop entry's and AppStream's id, Flatpak's, macOS's bundle id, Android's application id. `kompoz::app_id!()` reads it at build time, so the running app and its packages say the same id. Yours: never change it once the app is published |
| `name` | text | the package's name | The name people see: menus, the window list, the stores, the macOS bundle |
| `summary` | text | the description's first sentence | One line of what it is (AppStream, .deb, .rpm) |
| `developer` | text | the id's domain | Who makes it (AppStream's developer, macOS's copyright line) |
| `maintainer` | text | the first author with an address | `Name <mail@example.com>`: the .deb's, .rpm's and AUR package's maintainer (Debian's tools want an address) |
| `icons` | texts | `icons/*.png` | Its icons: square PNG files beside the manifest (16, 32, 48, 256 pixels and more); each platform takes the sizes it needs (Windows' .ico, macOS's .icns, the desktop's hicolor theme, Android's launcher); `kompoz::app_icon!()` embeds one at build time (the smallest at least 128 pixels wide), for the running app's own icon (`App::icon_bytes`: its notifications' before any window) |
| `categories` | texts | `["Utility"]` | Its menu categories, [freedesktop's](https://specifications.freedesktop.org/menu-spec/latest/category-registry.html) (`AudioVideo`, `Development`, `Graphics`, `Office` …); the first is the main one (the .deb's section, the .rpm's group) |
| `mime_types` | texts | none | The file types it opens (`image/png`) and the URI schemes it handles (`x-scheme-handler/notes`): its desktop entry's `MimeType`, so "Open with" offers it |
| `opens` | text | `"uris"` with a scheme among the types, else `"files"`, without types `"nothing"` | How it is given several at once: `"files"` (paths, `%F`), `"uris"` (`%U`), `"nothing"` |
| `include` | texts | none | Files and folders shipped beside the program, which it reads at run time |
| `licenses` | texts | none | Its own licence files besides its crate's (a font's OFL, artwork's), shipped with it |
| `authentication` | text | none | Why it asks for authentication: the authentication library's prompt (`kompoz-authentication`; polkit's message on Linux). Packaging says so when the app hasn't the library |
| `mpv` | true, false or a table | whether it links the mpv library | Whether its packages ship libmpv (the AppImage and Flatpak carry it; the .deb, .rpm and AUR package depend on the system's); a table (`mpv = { codecs_left_out = ["hevc", "vvc"] }`) ships it, built as the table says |
| `mpv.codecs_left_out` | texts | none (every codec) | The codecs the shipped libmpv neither decodes nor encodes, by FFmpeg's names (`["hevc", "vvc"]`: patent licensing): each codec's decoders and encoders, its own and the hardware ones, are left out of the build. The kompoz tool ships the prebuilt package built so (`libmpv-no-hevc-vvc`) in the AppImage and the Flatpak, and refuses a set it offers no package of; the .deb, .rpm and AUR package still depend on the system's libmpv, whose codecs are the distribution's (it may have HEVC) |
| `android` | table | none | What its Android package says beyond its libraries': the app's own part of its Android manifest (below) |
| `android.queries` | table | none | The other apps it sees on Android 11 and later: its manifest's `<queries>` |
| `android.queries.packages` | texts | none | The package names of the apps it opens or asks about (`com.example.gallery`; two parts or more, letters, digits and `_`, each once): a `<package android:name="…" />` each in `<queries>`. `open_app` finds no app it doesn't name. Never all apps (`QUERY_ALL_PACKAGES`: Play allows it only to a few kinds of app) |
| `android.queries.intents` | tables | none | The intents whose apps it resolves or lists (`resolve_activity`, `query_intent_activities`): an `<intent>` each in `<queries>` (its `<action>`, a `<category>` each, a `<data>` of the scheme, host and type given), each intent once |
| `android.queries.intents.action` | text | (required) | The intent's action (`android.intent.action.VIEW`; parts of letters, digits and `_` split by `.`) |
| `android.queries.intents.scheme` | text | none | Its data's URI scheme (`geo`, `https`, `mailto`: a letter, then letters, digits, `+`, `-`, `.`) |
| `android.queries.intents.host` | text | none | Its data's host (`maps.example.com`, `*.example.com`), with `scheme` only |
| `android.queries.intents.mime_type` | text | none | Its data's MIME type (`image/*`, `text/plain`, `*/*`) |
| `android.queries.intents.categories` | texts | none | Its categories (`android.intent.category.BROWSABLE`) |
| `android.queries.providers` | texts | none | The authorities of the other apps' content providers it calls (`com.example.notes.provider`: parts of letters, digits, `_` and `-` split by `.`, each once): a `<provider android:authorities="…" />` each in `<queries>` |
| `linux` | table | none | What its Linux packages say beyond the keys above: the AppImage's update information, the D-Bus names the bus starts it for, its privileged helpers (below) |
| `linux.appimage_update` | text | derived from `updates.github` (below); without it none (no updates, no `.zsync`) | The AppImage's update information, the AppImage specification's: `gh-releases-zsync\|<owner>\|<repo>\|<release>\|<file>.zsync` (a GitHub release's file, `latest` or a tag, `*` any text), `zsync\|<http(s) URL>` or `pling-v1-zsync\|<product id>\|<file>.zsync`; printable ASCII without spaces, at most 1023 bytes. Embedded in the AppImage, its `.zsync` written beside it, so AppImageUpdate updates it |
| `linux.dbus_services` | texts | none (no service file) | The D-Bus names the app serves that the session bus starts it for (`org.freedesktop.FileManager1`: the desktop's file manager, kompoz-file-manager-service): a D-Bus name each (two parts or more, letters, digits, `_` and `-`, no part starting with a digit, at most 255 bytes), each once. Its packages install a service file each (below) |
| `linux.privileged_helpers` | array of tables | none | Each small program of the app's own its Linux packages install to run as root through polkit (the privileged library's `run_privileged_helper`, below) |
| `linux.privileged_helpers.name` | text | (required in each) | The helper's name: its program's (a binary of the app's package of that name, or a file beside the manifest), installed at `<prefix>/libexec/<id>/<name>`, and its polkit action's last part, `<id>.<name>` (the id in lower case, `_` as `-`); a lower-case letter, then lower-case letters, digits and `-`, each name once |
| `linux.privileged_helpers.message` | text | (required in each) | What the desktop's authentication prompt says (polkit's `<message>`: `Authentication is required to change a file's owner`) |
| `linux.privileged_helpers.allow` | text | `auth_admin_keep` | Who may run it in the user's active session, polkit's `allow_active`: `auth_admin_keep` (an administrator's password, kept a few minutes), `auth_admin`, `auth_self_keep`, `auth_self` (the user's own password), `yes`, `no`; outside the active session it is always an administrator's password |
| `updates` | table | none (it doesn't update itself) | Where the app updates itself from, with the updater library: its GitHub releases (below). `kompoz::app_updates!()` reads it at build time |
| `updates.github` | text | (required in `updates`) | The GitHub repository of its releases, `owner/repo` (`example/notes`; the owner's letters, digits and `-`, the repository's also `_` and `.`) |
| `updates.prereleases` | true or false | `false` | Whether it also updates to pre-releases (a release GitHub marks so; SemVer's order, `1.1.0-beta.2` before `1.1.0`) |
| `updates.public_key` | text | none (SHA256SUMS unsigned) | signify's Ed25519 public key, its key file's second line (`RWQ…`: 56 characters of base64, of `Ed`, the 8-byte key number and the 32-byte key; `kompoz keys generate`'s, `signify -G`'s): a release's `SHA256SUMS` must then be signed by it (`SHA256SUMS.sig`), else the update is refused |

### Its version

The app's version is Cargo's `version`, one for every platform. Android also has an integer `versionCode`, which only goes up: it is the app's Android project's (`android/app/build.gradle.kts`'s `versionCode`, in the project `kompoz new --android` makes); raise it with each release you publish on a store.

### What it may do: permissions

An app declares no permission of a KompozR library: each library brings its own, only when the app has it. On Android each library's module declares its permissions and components, merged into the app's manifest (`CAMERA` comes with `camera`, `POST_NOTIFICATIONS` and the job service with `notifications`, `USE_BIOMETRIC` with `authentication` …): an app without the library has none of them (`kompoz package android --check` says so). The Flatpak's sandbox permissions, the .deb's and .rpm's system dependencies and macOS's usage descriptions (`NSCameraUsageDescription` with `camera`) follow the libraries the same way. What the app itself asks beyond its libraries goes in its own Android manifest (`android/app/src/main/AndroidManifest.xml`, made by `kompoz new --android`): `<uses-permission android:name="android.permission.RECORD_AUDIO" />`. At run time `LocalPermissions` asks the user (the guide's part 10).

### File types and URI schemes

`mime_types` and `opens` make the desktop entry's `MimeType` and `Exec` (`%F`, `%U`): the Linux desktops offer the app in "Open with" and start it with the files or the URI (`xdg-open notes://item/42`). The paths or URIs reach the app as its program's arguments.

### Other apps it opens (Android)

From Android 11 on, an app sees only the other apps it declares (package visibility): `PackageManager` answers as if the others weren't installed. An app that opens another one by its package name (`open_app("com.example.gallery")`, the guide's part 10) names that package in `[package.metadata.kompoz.android.queries]`'s `packages`. The kompoz tool turns the key into the app's manifest's `<queries>` (`<package android:name="com.example.gallery" />` each), merged with its own and its libraries' manifests, with Gradle or without it (`kompoz package android`, `kompoz dev android`; `--check` says where the APK's manifest lacks one); KompozR's showcase gets it the same way (`cargo xtask android build`). An app with its own `android/` project can also write `<queries>` in its `app/src/main/AndroidManifest.xml` by hand; both are merged. A package it doesn't name is `OpenAppResult::NotFound`, as one that isn't installed.

An app that asks which apps take an intent (kompoz-intent's `resolve_activity` and `query_intent_activities`, the guide's part 10) names the intent in `intents`: an action, and as the intent has them its data's `scheme`, `host` and `mime_type` and its `categories` — `{ action = "android.intent.action.VIEW", scheme = "geo" }` for the maps apps, `{ action = "android.intent.action.SEND", mime_type = "text/plain" }` for those that take text. Starting an implicit intent needs none of it (the system finds every app that takes it). An app that calls another app's content provider names its authority in `providers`. Both are written into the same `<queries>` as `packages` by kompoz-api-index's `App::android_manifest`, with Gradle and without it (KompozR's showcase: `cargo xtask android build`); the checks are the same in both builds (a host without a scheme, a type without its subtype, an intent named twice stop the build). The kompoz tool's settings template (`kompoz new --android`) writes them the same way (the showcase's block), and `kompoz package android --check` says where the APK's manifest lacks one of them.

### AppImage updates (Linux)

An AppImage updates itself from where its update information says (AppImageUpdate, and the launchers that use it): only the blocks that changed are downloaded, as a `.zsync` file published beside the AppImage describes them. An app that publishes its AppImage in GitHub's releases names the release and the file in `[package.metadata.kompoz.linux]`'s `appimage_update`: `gh-releases-zsync|example|notes|latest|notes-*-linux-x86_64.AppImage.zsync`, the version left as `*`, the arch written out (an AppImage of another arch must not update itself from this one's). `kompoz package linux` embeds it (appimagetool's `--updateinformation`: the AppImage's `.upd_info` section) and writes `notes-<version>-linux-x86_64.AppImage.zsync` beside the AppImage (appimagetool's own zsyncmake); a file pattern that doesn't match the AppImage's `.zsync` stops packaging before the build. The AppImage is read back to carry the value, and the `.zsync` must be its own (its name and length; `--check`: its SHA-1). Publish both in the release. KompozR's showcase sets it, and its release attaches the `.zsync`.

### Privileged helpers (Linux)

An app that must do one thing as root (a file manager changing a file's owner, a disk tool formatting a disk) ships that one thing as a small program of its own and runs it with the privileged library (`kompoz-privileged`, the umbrella's `privileged` feature): `run_privileged_helper("chown-helper", args, input)`. The app itself never runs as root. Each helper is named in `[[package.metadata.kompoz.linux.privileged_helpers]]`:

```toml
[[package.metadata.kompoz.linux.privileged_helpers]]
name = "chown-helper"
message = "Authentication is required to change a file's owner"
allow = "auth_admin_keep"
```

The app's Linux packages install the program at `<prefix>/libexec/<id>/chown-helper` (`/usr/libexec/com.example.notes/chown-helper`) and a polkit policy file, `/usr/share/polkit-1/actions/<id>.policy`, with an action `<id>.chown-helper` whose `org.freedesktop.policykit.exec.path` is the program: `pkexec` takes that action for it and the desktop's authentication agent asks the user with its message. kompoz-api-index's `App::polkit_policy(prefix)` makes the file from the table (`App::polkit_policy_in(dir)` with the helpers in a distribution's own folder). `kompoz package linux` installs both: the helper (the app's package's program of that name, built as the app is, else a file of that name beside its manifest) and one policy, with the action of the authentication prompt where the app has one, in the .deb and the .rpm under `/usr`; in the AUR package at `/usr/lib/<id>/chown-helper` (Arch has no libexec), the policy naming it there; in the .tar.gz under `libexec/<id>/` with the policy made for `/usr/local` (its README: installed for everyone, the policy copied into `/usr/share/polkit-1/actions`). The privileged library's `helper_path` finds the helper at either place, beside the program at `<prefix>/bin/` or at the tool's `<prefix>/lib/<package>/`. The Flatpak and the AppImage have none: nothing in a sandbox runs as root, and polkit reads no policy from inside an AppImage, whose path changes as it is mounted (packaging says so). The helper gets its arguments without a shell and `pkexec`'s clean environment: it must check what it is given, as every program run as root must. The Flatpak and the Snap have no helper (nothing in a sandbox runs as root): `is_privileged_available` says so; in an AppImage `run_privileged_helper` finds none (`NotFound`).

### Started by the bus (Linux)

An app that serves a D-Bus name for the desktop (the desktop's file manager, `org.freedesktop.FileManager1`, with kompoz-file-manager-service) is started by the session bus when a request comes to the name and nothing serves it, if its packages carry a D-Bus service file for the name. `[package.metadata.kompoz.linux]`'s `dbus_services` names them; a package installs `share/dbus-1/services/<id>.<the name's last part>.service` for each (`dev.example.Files.FileManager1.service`: the app's own file, beside other apps' for the same name; `[D-BUS Service]`, `Name=` the name, `Exec=` the installed app), as kompoz-api-index's `manifest::dbus_service_file` writes it. Which of several file managers the bus starts is the bus's choice (the first service file it reads); the one the user chose is the one running. `kompoz package linux` writes them: in the .deb, the .rpm and the AUR package under `/usr/share/dbus-1/services/` (`Exec=/usr/bin/<program>`), in the .tar.gz made for `/usr/local` (its README's `sed` line points them at `~/.local`). A Flatpak exports only a service file named as its name, a name of its app id's own (`<id>.<one part>`), which the tool's Flatpak has (flatpak runs the app for it); a name outside its id, `org.freedesktop.FileManager1` among them, the Flatpak owns while it runs (`--own-name`, which the tool asks for: each of `dbus_services`' and, with kompoz-file-manager-service, the file manager's) but isn't started for. An AppImage has no fixed path for the bus to start: it has no service file (packaging says so) until the user installs one of their own. The key is checked as the table is read (`kompoz check`, `cargo xtask manifests --check`).

### Updates from its releases

An app with the updater library (`kompoz-updater`, the umbrella's `updater` feature) updates itself from its GitHub releases: it checks the newest release (`/releases/latest`, or `/releases` with `prereleases`), offers a newer version (SemVer's order) and installs the file of the release made for how it was installed (its APK, AppImage, `.deb`, `.rpm`, `.pkg.tar.zst`, tar, Windows zip or macOS `.app`). `[package.metadata.kompoz.updates]` says where: `github`'s repository, whether pre-releases count, and the public key its releases are signed with. `kompoz::app_updates!()` reads the table at build time, with the package's name (the release files' prefix: `notes-1.2.0-linux-x86_64.AppImage`) and version and the app's `name`, as the updater's configuration: `AppUpdateManager::create(kompoz::app_updates!())`. A table the standard refuses (no `github`, a repository that isn't `owner/repo`, a key that isn't signify's) fails the build, as `kompoz check` says.

Every release has a `SHA256SUMS` (`kompoz package` writes it); with `public_key`, its signature `SHA256SUMS.sig` too, made with the secret half of the key (`kompoz release sign`, the secret in CI's secrets, never in `Cargo.toml`). The updater installs a file only when its digest is `SHA256SUMS`' line, and with a key only when the signature verifies with it: a release published without the secret can't be installed. A version trusts the key it was built with: a new key ships in a release signed by the old one, and the release after it is signed by the new one.

With `updates.github` and no `linux.appimage_update`, the AppImage's update information is derived from it, `gh-releases-zsync|<owner>|<repo>|latest|<package>-*-linux-<arch>.AppImage.zsync` (`latest-all` with `prereleases`), so AppImageUpdate updates the AppImage from the same releases.

A build for a store (Play, F-Droid) leaves out the `updater` feature: a store updates the app itself, and Play restricts (F-Droid forbids) an app installing its own updates.

### Signing

The manifest never holds a signing key, a certificate or a password (`updates.public_key` is a public key, the half that only verifies): signing is the publisher's, outside the sources. `kompoz package android` makes a debug APK signed with the debug key (`~/.android/debug.keystore`, made as the SDK's tools make it where there is none), installable with `adb install`; `--release` makes a release build, and `--keystore <file>` (a PKCS #12 or JKS key store, as keytool and Android Studio keep it; `--key-alias` its key) signs its APK, and with `--bundle` its app bundle, with your key, the passwords read from `KOMPOZ_KEYSTORE_PASSWORD` and `KOMPOZ_KEY_PASSWORD`, never from the command line or `Cargo.toml`. macOS's bundle is signed ad hoc (no identity); Linux's and Windows' packages aren't signed: before publishing them, sign with your own identity (`codesign`, `signtool`, the repositories' keys).

## A KompozR package

The framework's own crates, the add-on libraries (KompozR's under `crates/libs`, and a third party's: [libraries](libraries.md)) and the tools say what they are. CI keeps the framework's with `cargo xtask versions --check`, which also writes the Android table from the module's Gradle file.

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

| Key | Type | What it is |
|---|---|---|
| `part` | text, required | What it is: `"core"` (a crate of the core, released with it, its version the core's), `"library"` (an add-on), `"tool"`, `"umbrella"` (`kompoz`: the tested set, its version the set's number and the release's tag; it declares no `core`) |
| `core` | text | A library's and a tool's: the core releases it works with, in Cargo's requirement syntax (`"0.6.0"`, `">=0.6, <0.8"`). Its dependencies on the core's crates ask for the same. Not a core crate's |
| `android` | table | Its Android module, beside its crate: |
| `android.module` | text | the module's directory beside the manifest (`android`) |
| `android.project` | text | the module's Gradle project path (`:kompoz`, kompoz-platform's, the one the libraries' modules compile against); else `:` and the crate's name. An app's Gradle settings and the kompoz tool include the module of every crate of the app's build that declares `android.module` |
| `android.namespace` | text | the module's namespace, its Kotlin package (`dev.kompozr.media`; a third party's in its own domain) |
| `android.min-sdk` | whole number | the lowest Android SDK level it runs on |
| `android.compile-sdk` | whole number | the SDK level it is compiled against |
| `android.maven` | texts | the Maven artifacts it brings (`group:artifact:version`) |
| `web` | table | Its JavaScript on the web: |
| `web.module` | text | its part of the page's glue, loaded as the library is linked (`src/web/media.js`) |
| `web.files` | texts | the files served beside it (a worker's script) |
| `system` | array of tables | Each system library it loads at run time (`kompoz doctor` reports them; the tested set carries them): |
| `system.name` | text, required | what it is (`libmpv`, `GStreamer`, `WPE WebKit`) |
| `system.version` | text | its versions that work (`>=0.35`); none: any |
| `system.platforms` | texts | where: `linux`, `windows`, `macos`, `android`, `web` |
| `system.files` | texts | the files loaded (`libmpv.so.2`, `libmpv-2.dll`) |
| `system.required` | true or false | whether the package fails without it (else it says it is unavailable, or falls back) |
| `system.note` | text | what else to know (the plugins it needs, what a newer version gains) |
| `system.license` | text | its licence (SPDX: `LGPL-2.1-or-later`): the app's licence report (`kompoz package`'s `licenses/`) lists it where the app links the package |
| `system.shipped` | text | the prebuilt package (one of `prebuilt`'s) that has it (`libmpv`, `gstreamer-core`): shipped with the app where it is installed for the target, and what `kompoz doctor` looks for where the system hasn't the library; without it the library is the system's alone |
| `prebuilt` | table | the kompoz tool's prebuilt packages it needs, by platform: `linux`, `windows`, `macos`, `android`, `web`, each an array of the packages' names (`linux = ["gstreamer-core", "gstreamer-base"]`); `kompoz add` installs them, `kompoz dev` and the packages use them |
| `prebuilt.linux` | texts | those on Linux |
| `prebuilt.windows` | texts | those on Windows |
| `prebuilt.macos` | texts | those on macOS |
| `prebuilt.android` | texts | those on Android |
| `prebuilt.web` | texts | those on the web |

The guide's part 1 ("Versions and compatibility") says how the core requirement, the tested set and the compatibility matrix work together.
