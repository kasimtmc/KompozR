# 13. Tools

This part's tools are the `kompoz` tool's, KompozR's command line, from its own repository ([kompoz-tool](https://github.com/kasimtmc/kompoz-tool)): `cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool` installs it (once it is on crates.io, `cargo install kompoz-tool`). It works on the app of the folder it runs in, whether the app takes KompozR from a path, from Git or from crates.io; in a workspace of several packages `-p <package>` names one, and `--manifest-path <Cargo.toml>` names an app anywhere. `kompoz <command> --help` says a command's options.

## Hot restart

`kompoz dev` (`kompoz dev web`, `kompoz dev android`) watches the app's sources and, at each save, rebuilds the app and starts it again in place of the old one, with its saved state (`rememberSaveable`, `SavedStateHandle`, the navigation back stack) and its window's place kept; on the web the page reloads, on Android the new library is pushed to the device. The whole reference: [hot restart](../../reference/en/hot-restart.md).

## Previews

A preview shows one composable on its own, with the size, theme, font scale and locale you give it: Compose's `@Preview`, `#[preview]` in Rust.

<!-- example: kr/tools/preview.kr -->
```kotlin
package guide.tools

import dev.kompozr.material3.*
import dev.kompozr.preview.Preview
import dev.kompozr.preview.PreviewParameter
import dev.kompozr.preview.PreviewParameterProvider
import dev.kompozr.runtime.*

@Kompozable
fun Badge(count: Int) {
    Text(if (count > 99) "99+" else "$count")
}

// Previews: drawn by the editor's preview pane on save, or opened with `kompoz preview`.
@Preview(name = "Few", showBackground = true)
@Kompozable
fun BadgePreview() {
    MaterialTheme { Badge(count = 3) }
}

@Preview(name = "Many", widthDp = 120, locale = "tr")
@Kompozable
fun ManyBadgePreview() {
    MaterialTheme { Badge(count = 120) }
}

// One preview for each value a provider gives: "CountsPreview (count 0)", "CountsPreview (count 1)", …
class CountProvider : PreviewParameterProvider<Int> {
    override val values = listOf(0, 7, 120)
}

@Preview
@Kompozable
fun CountsPreview(@PreviewParameter(CountProvider::class) count: Int) {
    MaterialTheme { Badge(count = count) }
}
```

<!-- example: rs/tools/preview.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Badge(count: i32) {
    Text(if count > 99 { "99+".to_string() } else { format!("{count}") });
}

// Previews: drawn by the editor's preview pane on save, or opened with `kompoz preview`.
#[preview(name = "Few", show_background = true)]
#[kompozable]
pub fn BadgePreview() {
    MaterialTheme(content = { Badge(3) });
}

#[preview(name = "Many", width_dp = 120, locale = "tr")]
#[kompozable]
pub fn ManyBadgePreview() {
    MaterialTheme(content = { Badge(120) });
}

// One preview for each value a provider gives: "CountsPreview (count 0)", "CountsPreview (count 1)", …
#[derive(Default)]
pub struct CountProvider;

impl PreviewParameterProvider<i32> for CountProvider {
    fn values(&self) -> Vec<i32> {
        vec![0, 7, 120]
    }
}

#[preview]
#[kompozable]
pub fn CountsPreview(#[preview_parameter(CountProvider)] count: i32) {
    MaterialTheme(content = { Badge(count) });
}
```

A parameter marked `@PreviewParameter` (`#[preview_parameter]`) takes its values from a provider, and each value is a preview of its own, named as Android Studio names it. The editors draw a source's previews each time it is saved; `kompoz preview` lists them and opens one in a window, and `KOMPOZ_PREVIEW=BadgePreview cargo run` shows one instead of the app. The whole reference: [previews](../../reference/en/previews.md).

## Libraries: `kompoz add` and `kompoz remove`

`kompoz add <library | feature | crate[@version]>…` adds to the app's Cargo.toml, keeping its comments and layout: a KompozR library's feature goes in the `kompoz` dependency's `features` (an app without the umbrella `kompoz` crate gets the library's crates, from where its other KompozR crates come), and any other crate is added through `cargo add`. Then:

- the KompozR packages of the app's resolved dependency graph are checked to go together: a library that doesn't work with the app's core is taken back out, saying what to do (`--force` keeps it);
- it says which Android modules and permissions came with it (the app's Gradle settings take the modules from its dependency graph, so nothing is written there);
- it fetches the prebuilt non-Rust parts the library needs on this machine and on each `--target` (below): it says which first and asks, unless `--yes`; `--no-fetch` leaves them.

```bash
kompoz add media camera                 # two KompozR libraries
kompoz add webview --target aarch64-linux-android --dry-run   # what would change, changing nothing
kompoz remove camera
```

`kompoz remove` does the reverse: the features that enable the library go too, and it says which modules and permissions went, the app's own permissions only that library needed, and the prebuilt packages nothing needs any longer. `--dry-run` shows what would change; `--json` says it for editors and scripts.

## The editors

The Kotlin syntax has its language server, `kompoz-lsp`: errors on the Kotlin's own lines (the translation's and rustc's), hovers, completion, going to definitions, in `.kr` files and in `kompoz! { }` blocks. It stands in front of rust-analyzer, which answers for the Rust around the Kotlin.

rustc's warnings are on the Kotlin's lines as its errors are. Completion is ranked: the names that start with what you typed, then those whose humps match it (`fMS` finds `fillMaxSize`, `LC` `LazyColumn`), composables first where one can be called, your own names and your libraries' before the others; it gives its best 150 and is asked again as you type on. Hovers and completion details show an API's signature as Kotlin declares it (`fun Text(text: String, modifier: Modifier = Modifier, …)`), and signature help shows the parameters of the call you are writing.

**Documentation as Android Studio shows it.** A hover on an API item shows, as Android Studio does, its declaration, its description, its parameters', its samples, its import and last, under a rule, where it is in Rust (`Rust: kompoz_foundation::lazy::list::dsl::LazyColumn`); a completion entry's documentation and signature help have its description and its parameters' too. The description is the item's Rust documentation read for a Kotlin reader: the parameters' names are Kotlin's (`contentPadding`, not `content_padding`), the items it links to are their Kotlin names, `Some(None)` is `null` and `None` "left out"; examples in Rust and Rust-only sections (`# Safety`) are left out. A parameter is listed with its description where the documentation gives one sentence to it alone. The defaults are Kotlin's: `contentPadding: PaddingValues = PaddingValues(0.dp)`, and where the Rust default is "none, chosen inside" the one the documentation states (`state: LazyListState = rememberLazyListState()`). The types are Kotlin's too: `horizontalAlignment: Alignment.Horizontal`, `verticalArrangement: Arrangement.Vertical`, never the Rust name (`HorizontalAlignment`). A sample is Compose code a user would copy, in a `kotlin` block after the parameters, as Compose's `@sample`s are in Android Studio: every composable of KompozR's has one, written in a `.kr` file of its library's `samples/` (`@Sample(LazyColumn) @Kompozable fun LazyColumnSample() { … }`) and compiled with the tests, so none goes stale. A name of several overloads shows the samples of the one the call is (the state-based `OutlinedTextField(state = …)`'s, not the value-based one's), each marked with its overload ("For `OutlinedTextField(state: TextFieldState, …)`"); a name no call resolves yet shows every overload's. A composable's or a `Unit` function's hover has no `Type: Unit` line. After a call's completion, signature help opens on its parameters (VS Code, RustRover and CLion), and it answers in a trailing lambda's braces too (`LazyColumn { | }`: the `content` parameter). Your libraries' documentation is shown the same way when they ship it ([Libraries](../../reference/en/libraries.md)).

**Calls written for you.** Choosing a function or a composable writes its call, as Android Studio does, from its signature in the API index (or your own declaration): a trailing content lambda as braces (`LazyColumn { }`, the cursor inside), the parameters that have no default as named arguments to fill in, in their order (`Text(text = )`, `Button(onClick = { }) { }`), `()` for a function that takes none and `Name()` with the cursor between the parentheses otherwise. Types used as types, properties, values and a name already followed by `(` or `{` get the name alone. An editor that takes snippets (VS Code, RustRover and CLion, Kate with its "add parentheses" option, on by default) gets each argument as a stop Tab moves to, and the cursor in the trailing lambda last; Kate keeps the text and drops the stops; another editor gets the parentheses and braces alone. A function with overloads of different required parameters lists one entry for each, told apart by their parameters beside the name (Material 3's `Button(onClick: () -> Unit, …) {…}` and the one with `shapes: ButtonShapes` too); overloads that would write the same call are one entry.

**A statement that does nothing.** As in Kotlin, a function's name written alone where a statement goes is an error at the name, "function invocation `LazyColumn(...)` expected" (write `LazyColumn { … }`), and so is a class's that has no companion object ("classifier `Plain` does not have a companion object, and thus must be initialized here"); a value, a property, a comparison or a lambda left unused is a warning ("the expression is unused"; for a lambda, "use `run { ... }`"). Both are on the Kotlin's lines in the editor and in `cargo build`.

**Names several packages have.** Where more than one of KompozR's items has the name you are writing — `Image` is the foundation's, and Coil has one too —, completion lists each as an entry of its own with its package beside it (`dev.kompozr.foundation`, `dev.kompozr.coil`), as Android Studio lists the classes of one name. The one the name alone means is first and says `default`: choosing it adds no import. Choosing another adds the import that makes the name its own in that file (`import dev.kompozr.coil.Image`), among the file's imports in order, in a `kompoz!` block too; one the file imports already says `imported`, and nothing is imported twice. A name with no default (`MediaInfo`: the media engine's and the UI's) lists its candidates the same way, each with its import. Written without one, it is the error "`MediaInfo` is more than one item's name in KompozR: import the one meant, …", which has a quick fix for each candidate, **Import dev.kompozr.ui.MediaInfo**; so has rustc's error of a name it doesn't find that one of the packages has. A name of a library your app doesn't have is listed last and says what it needs (`dev.kompozr.coil · needs coil`): choosing it adds no import, which would be an error until the library is added (`kompoz add`). An editor that doesn't show a completion entry's label details gets the package at the start of the entry's detail. The candidates are the ones the compiler's error lists, in the same order: both ask the API index and the table of shared names (`crates/core/kompoz/libraries.txt`).

In Rust files this is rust-analyzer's own: its completion lists the items of one name with their paths and adds the `use` of the one chosen, and its quick fix imports a name that isn't found. kompoz-lsp passes both through as they are.

**Compatibility, in Cargo.toml.** An app's `Cargo.toml` is the server's document too. What `kompoz doctor` reports of the app's KompozR packages is shown where it is written, on the dependency's line (its version, where it has one), from `kompoz` and in the tool's words: a library that works with another core than the app's (`other-core`, an error: cargo refuses to build two cores), two cores in the graph (`two-cores`, an error), a library in two versions (`two-versions`, a warning), and a version never built together with the app's core (`untested`, an information). The quick fixes edit `Cargo.toml` only and keep its comments and layout: **Use kompoz-camera 0.3.1, the newest one tested with core 0.3.0** is the preferred one, the version `kompoz add` would write; where the library's version is for a newer core, **Use KompozR's core 0.4.0, which kompoz-camera 0.4.0 works with** raises the core instead and names the app's other libraries it moves with it. Every way of writing a dependency is read (`kompoz-camera = "0.4"`, a table, `[dependencies.kompoz-camera]`, a renamed one's `package`); a `workspace = true` dependency is marked on its line and fixed where its version is, in the workspace's root manifest; one by `path` or `git` is reported from the resolved graph only and has no version to fix.

Nothing is fetched for this, and nothing is written but the fix you choose. The server reads the app as cargo has resolved it (`cargo metadata --offline --locked`: the lock file and the packages already on the disk); where cargo can't answer offline — the manifest asks what the lock file hasn't yet —, it reads the lock file itself, with the tested set and the matrix of the `kompoz` package cargo has, and checks each dependency as it is written. Before an app's first build there is no lock file: nothing is said of the manifest (the server's log says why), and the app is read again each time a file is saved.

**A library the app doesn't have.** A name of a KompozR library that isn't among the app's — `Icon(Icons.Filled.Add, null)` in an app whose `kompoz` has `features = ["material3"]` — is the error "`Icons.Filled.Add` needs the `icons` library (feature `icons` of `kompoz`)", with the code `missing-library`, in a `.kr` file, in a `kompoz!` block and in Rust where the umbrella's marker reports it. Its quick fix, **Add the `icons` library**, edits the app's `Cargo.toml` as `kompoz add icons` does: the feature goes in the `kompoz` dependency's `features` (however the dependency is written: a version alone becomes a table), and an app with KompozR's crates directly gets the library's crates from where its other KompozR crates come, at the version that goes with its core. Comments and layout stay. The error itself is rustc's, so it goes with the next check after the manifest is saved.

- **VS Code**: the extension in [`editors/vscode-kompozr`](../../../editors/vscode-kompozr/README.md): highlighting (the Kotlin inside `kompoz!` too), the language server (a `Cargo.toml` naming a KompozR package starts it too), the previews beside the source, and the `kompoz` tool's commands (KompozR: New App, Add Library, Remove Library, Doctor, Package App).
- **RustRover and CLion**: the plugin in [`editors/jetbrains-kompozr`](../../../editors/jetbrains-kompozr/README.md): the language server for the Kotlin and for a `Cargo.toml` naming a KompozR package, `.kr` highlighting, the KompozR Previews tool window, and the `kompoz` tool's actions (Tools, KompozR: New App, Add Library, Remove Library, Doctor, Package App).
- **Kate**: `kompoz-lsp --kate` installs its language server settings (for Rust sources, `.kr` files and `Cargo.toml` files, the last under a highlighting mode of their own, KompozR Cargo, which is Kate's TOML), a command that opens a source's previews, and the `kompoz` tool's commands as external tools (Tools, External Tools, KompozR: New App, Add Library and Remove Library take the selected text's names; Doctor; Package for the platform Kate runs on).

VS Code and the JetBrains plugin find `kompoz-lsp` for the file opened by one rule ([`editors/server-lookup.json`](../../../editors/server-lookup.json), with the cases both editors' tests run): the editor's setting, else `KOMPOZ_LSP`, else the newest built in the file's own Cargo workspace (the nearest directory above it whose `Cargo.toml` has `[workspace]`, else its package's), else in the opened project's target directories, else on `PATH` and in `~/.cargo/bin`. A checkout nested in the project (a git worktree in it) so has its own server, and a file opened on its own (JetBrains' LightEdit) is looked for from its own directory. JetBrains runs one server for each Cargo workspace; VS Code one for the window.

Build the server with `cargo install --path editors/kompoz-lsp` in KompozR's checkout. `kompoz check` runs `cargo check` with its errors and warnings on the Kotlin syntax's own lines, as the editors show them (through `kompoz-lsp --check`); it exits with 1 when there were errors.

The server leaves nothing running behind the editor: it answers `shutdown` at once, refuses every request after it, and at `exit` (or when the editor's connection ends) tells both rust-analyzers it started — the one behind it and the shadow project's — to exit, waits for them together for a second and a half, and kills those still running, so it is gone before an editor gives up on it.

## Packaging

`kompoz package <platform>` makes what you ship, from the app's `[package.metadata.kompoz]` (its name, id, icons, menu categories), and `--check` runs each package as a user would get it:

```bash
kompoz package linux                           # .tar.gz, AppImage, Flatpak, .deb, .rpm, an AUR package
kompoz package windows                         # .zip (the program, its files, the Vulkan loader and lavapipe for computers without a GPU driver, libmpv where it plays with mpv)
kompoz package macos                           # .app, ad hoc signed, as .zip and .dmg
kompoz package android                         # an APK signed with the debug key (--bundle: and an .aab; --release, --keystore)
kompoz package web                             # the page and its files, as .zip
```

What's packaged follows your features: an app ships only the KompozR libraries it added. `kompoz package` reads the libraries from the app's own dependency graph for the platform (`cargo tree -p my-app --target …`: the `kompoz` features its Cargo.toml enables, or a library's crate it depends on directly), and each library brings its platform parts only when it is there:

- Android: its Gradle module (`:kompoz-camera` with `camera`, `:kompoz-media` with `media` — no AndroidX, no Media3 —, `:kompoz-media-exoplayer` with `media-exoplayer`, the streaming formats' with `media-streaming`, `:kompoz-media-session` with `media-control` — no AndroidX —, `:kompoz-media-session-media3` with `media-session-media3`, …) and, merged from the module's manifest, its permissions and components (CAMERA only with `camera`; POST_NOTIFICATIONS and the job service only with `notifications`). The app's `android/settings.gradle.kts` (the one `kompoz new --android` writes) finds the modules itself by running `cargo tree` and `cargo metadata`, so `./gradlew assembleDebug` alone builds the same APK; adding a feature to Cargo.toml adds its module at the next build. It writes the list to `android/build/kompozr-modules.txt`, which `package android --check` compares with its own, and checks that no left-out module's permission is in the merged manifest. An app without its own `android/` project is built in one the tool makes for it from the same template in its target directory, made again at each build. The other apps it opens by package name (`[package.metadata.kompoz.android.queries] packages`, [the manifest standard](../../reference/en/manifest.md)), the intents whose apps it asks about (`intents`) and the content providers it calls (`providers`) become its manifest's `<queries>`, merged the same way with Gradle or without it; `--check` says where the APK's manifest lacks one.
- Android without Gradle: an app with no Kotlin or Java of its own (its activities extending KompozActivity with nothing in them, as `kompoz new --android` writes them) is built without Gradle or a JDK: KompozR's prebuilt Android bridges (each module and the libraries it uses, already dexed; `--bridges <dir>`, `KOMPOZ_ANDROID_BRIDGES` or the package store's), the SDK's aapt2, and the tool's own R classes, zip and APK signature (v2 and v3). The same modules, permissions and components as with Gradle; `--check` checks them the same way. `--gradle` builds with Gradle; it is chosen by itself where the app has code of its own or the bridges aren't there. A release build (`--release`) is signed with `--keystore`'s key, its passwords in `KOMPOZ_KEYSTORE_PASSWORD` and `KOMPOZ_KEY_PASSWORD`.
- The web: the library's JavaScript (`[package.metadata.kompoz.web]`: the media library's decoding worker, the WebView's, …) beside the page.
- Linux: what the .deb, .rpm and AUR package ask of the system (GStreamer recommended with `media`, WPE WebKit with `webview`, libmpv with `mpv`, polkit with `authentication`, pkexec with `privileged`), the prebuilt packages the .tar.gz, AppImage and Flatpak carry (GStreamer's with `media`, WPE WebKit with `webview`, libmpv with `mpv`, where they are installed: "Prebuilt parts" below) and the Flatpak's permissions (the Secret Service with `secrets`, the tray's D-Bus names with `tray`, the MPRIS name with `media-control`, feedbackd with `haptics`, every device with `camera`, the sound server with `audio`, `media` or `mpv`, UDisks2 on the system bus and `/run/media` and `/media` with `storage-volumes`, the file manager's name with `file-manager-service`, and each of the manifest's `linux.dbus_services` outside the app's id). `open-with`, `wallpaper`, `wake-lock` and `icon-theme` go through the desktop portals and ask for nothing; `share` has no Linux sheet; `privileged` and `terminal` have nothing in a sandbox (nothing runs as root there; the host's terminals aren't seen); `archive` reads and writes the files the app is given; and no permission makes `trash`, `recent-files` or `thumbnails` the desktop's own in a Flatpak (they keep the sandbox's: docs/limits.md).
- Linux, from the manifest: the privileged helpers (`linux.privileged_helpers`) and their polkit policy in the .deb and .rpm (`/usr/libexec/<id>/`), the AUR package (`/usr/lib/<id>/`, Arch having no libexec) and the .tar.gz (`libexec/<id>/`, its policy made for `/usr/local`), none in the Flatpak and the AppImage (said as they are made); the D-Bus service files (`linux.dbus_services`) in the .deb, .rpm, AUR package and .tar.gz, the Flatpak's of the names of its own id, none in the AppImage ([the manifest standard](../../reference/en/manifest.md)).
- macOS: the Info.plist's `NSCameraUsageDescription` with `camera`. Windows: libmpv only with `mpv`.

The counter (the core alone) gets `:kompoz` (the core's Android half), no library's module, script or system package; the showcase (`full`) gets all of them.

On Linux the .deb (dpkg-deb), the .rpm (rpmbuild) and the AUR's package (its PKGBUILD and .SRCINFO, built by makepkg on Arch) install the app under /usr and say what it needs of the system: the Vulkan loader, the display's libraries, libmpv where it plays with mpv. Each is made where its tool is (`--deb`, `--rpm`, `--aur` require it; `--no-deb` … leave it out). The desktop entry says what the app opens and how it is given several files at once ("Open with"), from the manifest:

```toml
[package.metadata.kompoz]
mime_types = ["image/png", "image/jpeg", "x-scheme-handler/myapp"]
opens = "uris"   # Exec=my-app %U; "files": %F (the default without a scheme among the types)
```

An app that plays with libmpv (`kompoz::mpv`) ships it in its AppImage and Flatpak: the tool's prebuilt `libmpv` package where it is installed (in the .tar.gz too), else the system's, with the libraries it needs that a desktop doesn't have, beside its program (`lib/<package>/mpv/`, which KompozR loads first); the .deb, .rpm and AUR package depend on the system's (`mpv = true` or `false` in the manifest overrides what the program says). An app whose licensing rules out some codecs says so with a table, `mpv = { codecs_left_out = ["hevc", "vvc"] }` ([the manifest standard](../../reference/en/manifest.md)): its .tar.gz, AppImage and Flatpak then ship the tool's `libmpv-no-hevc-vvc` package, checked to neither decode nor encode them, never the system's libmpv in its place (packaging stops where the package isn't installed); a set the tool has no package of is refused, and `package windows` ships no libmpv then (its libmpv has every codec: `--no-mpv`, or `--mpv` with a build of yours). The .deb, .rpm and AUR package still depend on the system's libmpv, whose codecs are the distribution's.

The AppImage updates itself where the manifest says where its next versions are, in the AppImage specification's update information:

```toml
[package.metadata.kompoz.linux]
appimage_update = "gh-releases-zsync|owner|repo|latest|my-app-*-linux-x86_64.AppImage.zsync"
```

`kompoz package linux` embeds it in the AppImage and writes `my-app-<version>-linux-x86_64.AppImage.zsync` beside it (appimagetool's own zsyncmake: nothing to install). Publish both in the release; AppImageUpdate and the AppImage launchers then download only the blocks that changed. `zsync|<URL>` and `pling-v1-zsync|<id>|<file>` are taken too; a value of no known form is refused as the manifest is read, and a file pattern that doesn't match the AppImage's `.zsync` (another arch's) before anything is built. The AppImage is checked to carry the value and the `.zsync` to be its own (with `--check`, its SHA-1 too). KompozR's showcase sets it, and its release attaches the `.zsync`.

Without `appimage_update`, an app whose manifest names the releases it updates itself from gets it derived: `[package.metadata.kompoz.updates] github = "owner/repo"` gives `gh-releases-zsync|owner|repo|latest|my-app-*-linux-<arch>.AppImage.zsync` (`latest-all` with `prereleases = true`), so the AppImage updates from the same releases as the app's own updater.

The .tar.gz lists what it installs in `lib/my-app/kompoz-installed-files.txt`: every file and link, relative to the prefix it is copied into (`~/.local`, `/usr/local`). The updater replaces a tar install by that list and removes what an older version had that the newer one hasn't; its README says to remove the app by it; `--check` compares it with what the system's tar unpacks.

Every `kompoz package` also writes `SHA256SUMS` (`sha256sum`'s format) in its output folder. The list is merged: the lines of the files this run made are replaced or added, and the other lines are kept while their files are there, so the runs of several platforms into one folder make one list. The updater installs a release's file only when `SHA256SUMS` lists it with the right digest, and when the manifest has a public key, only when `SHA256SUMS.sig` verifies with it:

```toml
[package.metadata.kompoz.updates]
github = "owner/repo"
public_key = "RWQ…"   # printed by `kompoz keys generate`
```

```bash
kompoz keys generate release.sec              # the secret key (mode 0600; keep it out of the repository) and release.pub
KOMPOZ_SIGNING_KEY="$(cat release.sec)" kompoz package linux   # SHA256SUMS and SHA256SUMS.sig
kompoz release sign dist                       # SHA256SUMS anew over every file of dist/, signed (a release job's)
kompoz release verify dist                     # the release checked as the updater checks it
```

The signature is OpenBSD signify's (Ed25519, by kompoz-crypto: `signify -V -p release.pub -m SHA256SUMS` checks it too), and the secret key is signify's unencrypted one (`signify -G -n` makes one as well). CI keeps the key file's text in a secret and gives it as `KOMPOZ_SIGNING_KEY`. The key's public half must be the manifest's `public_key`; a key for an app whose manifest has none is an error, since its updater would never check the signature. A manifest with a key and no secret: `kompoz package` writes the list unsigned and warns that the updater would refuse the release, and `kompoz release sign` fails. A release whose packages are made in several jobs runs `kompoz release sign` in its release job, over the collected files. `kompoz release verify` takes `--public-key <key or .pub file>`, else the app's own key.

Windows has no libmpv, so its folder (`kompoz windows-dist`) and zip (`package windows`) ship one beside the program, where Windows loads it from. Nothing is downloaded: give it with `--mpv <libmpv-2.dll or the folder holding it>` (or `KOMPOZ_MPV_WINDOWS`), from shinchiro's [mpv-winbuild-cmake releases](https://github.com/shinchiro/mpv-winbuild-cmake/releases) (`mpv-dev-x86_64-<date>-git-<commit>.7z`, extracted: `libmpv-2.dll`), or install the tool's `libmpv` package for Windows (`kompoz packages install libmpv --target x86_64-pc-windows-msvc`), which is shipped when neither is given. An app that plays with mpv is refused without it, saying where to get it; `--no-mpv` makes a package without it (its mpv player then says mpv isn't there). The two differ in their license: shinchiro's build is under the GPL (version 2 or later: mpv's and FFmpeg's GPL parts), and its notice is shipped with it (`licenses/mpv/libmpv.txt`, naming its source): whoever passes the package on passes libmpv on under the GPL. The tool's package is mpv's own LGPL build (LGPL version 3 or later), shipped with the package's own license files.

A program built for MinGW (`x86_64-pc-windows-gnu`, the cross build from Linux) with a dependency written in C++ — one its build script compiles as C++, or builds with CMake — would import MinGW's C++ runtime, `libstdc++-6.dll` (and the DLLs it needs), which Windows doesn't have; `kompoz windows-dist` refuses such a program. The app's build script links that runtime into the program instead: `kompoz_platform::build::windows_resources` (every app made by `kompoz new` calls it) puts a copy of the toolchain's static `libstdc++.a` where the linker looks first, found with MinGW-w64's `g++` for the target (or the `CXX` cc-rs reads). The program then imports none of MinGW's DLLs; libstdc++'s license (the GPL with the GCC Runtime Library Exception) allows that for a program of any license. MSVC's builds link their C runtime in already (`+crt-static`).

They are made as the distributions' linters want them: the program stripped of its symbol table (an optimized build's; a `--profile dev` build's is kept as built), its manual page, the .deb's Debian copyright and changelog, the .rpm's group and changelog. Their maintainer is the manifest's `maintainer = "Name <mail@example.com>"` (else the crate's first author with an address): Debian's tools want an address. Where lintian and rpmlint are installed, `--check` runs them on the .deb (lintian's Debian profile) and the .rpm, and their errors fail it; what they flag that is a choice, not a fault, is said in the packages themselves (the .deb's lintian overrides, the .rpm's rpmlint filters beside its spec).

No package is signed with a developer's identity (the signature above is of the release's checksums, for the app's updater): sign them with yours before publishing them in a store.

## The toolchain: `kompoz doctor`

`kompoz doctor` says what each platform needs and what this machine has of it: Rust and its targets, the Android SDK, NDK and cargo-ndk, the web's nightly toolchain and browsers, Windows' cross linker and software Vulkan, the Linux packaging tools, macOS' tools, `kompoz-lsp` and the prebuilt packages installed. In an app's folder it also says whether the app's KompozR packages go together (each says in its `[package.metadata.kompoz]` which cores it works with). Each missing part says what installs it: `--install <part>` (`kompoz doctor --install android`) and `--update` show the commands they would run and run them only after you say yes (`--yes` says it beforehand); what needs a system package manager is said, not run. `--sysinfo` prints what a bug report needs: the system, its CPU and memory, each GPU with its driver and Vulkan version, the display, the media engines the system has, the toolchain, and in an app's folder the app's KompozR and the KompozR libraries it links (`--sysinfo --run` also runs the app headless and adds its own `KOMPOZ_INFO=1` block). `--json` is for editors and scripts.

## Licenses: `kompoz licenses`

`kompoz licenses` lists the licenses of everything the app ships, from its own dependency graph for the target (`--target <triple>` or `--platform <platform>`): each crate built into the program with its license and license files, the patent licenses among them (PATENTS files, told apart), KompozR's LICENSE and NOTICE, the system libraries its packages ship or ask the system for, and the prebuilt packages. `--out <dir>` writes the folder a package ships (`THIRD-PARTY.txt` and the texts); `--json` gives it in the form an app's licenses screen reads.

## Prebuilt parts: `kompoz packages`

Some libraries need non-Rust parts a platform doesn't have: GStreamer for `media` on Linux, WPE WebKit for the WebView, libmpv for `mpv`, Mesa's lavapipe and the Vulkan loader for Windows. The tool installs them from its package repository (its GitHub releases, or a folder with `--repository <folder>`) into a store of your own (`KOMPOZ_PACKAGES_HOME`, else your data folder's `kompoz/packages`), each checked by its SHA-256 before it is unpacked; `kompoz package` and `kompoz dev` take them from there. Nothing is downloaded unless you ask.

```bash
kompoz packages list --available                # what the repository has
kompoz packages install gstreamer-core          # for this machine (--target <triple>: another's)
kompoz packages update
kompoz packages remove gstreamer-core
```

What there is, and which library asks for it (`kompoz add <library>` names them and asks before it downloads anything):

| Package | For | Targets |
|---|---|---|
| `gstreamer-core`, `gstreamer-base`, `gstreamer-good` | `media` on Linux | x86_64, aarch64 and ARMv7 Linux |
| `gstreamer-bad`, `gstreamer-libav` | what WPE WebKit plays with; by name, H.264, H.265 and AAC for `media` | the same |
| `wpewebkit` | `webview` on Linux (it brings all five GStreamer packages) | the same |
| `libmpv` | `mpv` on Linux and Windows | x86_64 and aarch64 Linux; x86_64 and ARM64 Windows |
| `libmpv-no-hevc-vvc` | `mpv` with the manifest's `mpv = { codecs_left_out = ["hevc", "vvc"] }` (not yet in the repository's release) | x86_64 and aarch64 Linux |
| `lavapipe`, `vulkan-loader` | every app's Windows package (drawing on a computer without a GPU's driver) | x86_64 Windows |
| `kompozr-android-bridges` | an Android build without Gradle | every Android target |

- `kompoz dev` runs the app with the installed packages its libraries need, and `kompoz package linux` puts them in the .tar.gz, the AppImage and the Flatpak (`lib/<package>/packages/<name>/`, their licenses in `share/licenses/<package>/packages/`), with a launcher as `bin/<program>` (the AppImage's AppRun) that starts the program with them. An app started that way sees the packages' GStreamer plugins alone, not the system's. The .deb, .rpm and AUR package ask the system for the same parts instead. A package that isn't installed is said, and the app uses the system's.
- `kompoz package windows` takes `lavapipe`, `vulkan-loader` and `libmpv` from the store, `kompoz package android` the bridges; `kompoz doctor` and `kompoz licenses` tell what is installed.
- `--repository <folder>` (or `KOMPOZ_PACKAGES`) installs from a folder instead of the releases: offline, or packages of your own. `kompoz packages archive` makes an archive and its index entry from a folder.
- macOS has none (its engines are the system's; libmpv is Homebrew's). What each package leaves out is in the [limits](../../limits.md).

## Profiling and scripts

- `KOMPOZ_PROFILE=1`: where frame time goes (each slow frame logged: input, composition, layout, drawing, the GPU).
- `KOMPOZ_TRACE=1`: what each recomposition ran.
- `KOMPOZ_FRAME_TIMES=1`: every frame's phases on a line (`frame-times`: compose, wait, record, render, present …). With it or `KOMPOZ_PROFILE=1`, the parts inside them are timed too: a `start-parts` line as the app starts and a `frame-parts` line after each frame that had any, in ms and how many times — `window`, `device` (the GPU device made), `font-scan` (the system's fonts listed, or the wait for their scan ahead), `font-scan-ahead` (the fonts scanned ahead on a thread of their own as the app starts), `font-files`, `font-match`, `text-layout`, `shaping`, `segmenting` (line breaks), `glyphs`, `hinter`, `path-split`, `pipelines` (made in the frame), `pipeline-wait`, `pipelines-ahead` (made beside the frames, on their own threads). A part inside another (the hinter inside glyphs, shaping inside text layout) is counted in both.
- `KOMPOZ_INFO=1`: one block as the app starts, the lines a bug report wants — KompozR's version and the system, the GPU (backend, adapter and what chose them), the window system (Wayland or X11 and the desktop, Win32, AppKit, Android, the browser), the media engine (the `media` library's, or none), the libraries registered and the dynamic libraries loaded. `kompoz doctor --sysinfo` gives the machine's side without running an app.
- `KOMPOZ_HEADLESS=1`: the app without a display; `KOMPOZ_SCRIPT="wait 30; click 70 70; shot a.png; quit"` drives it, on the headless platform and on the real ones (`key F11`, `key Ctrl+S`: key names in any case; `wheel x y dx dy` turns the wheel sideways and up; a line off its command's form is an error in the log naming the form, part 12). `KOMPOZ_HEADLESS_SCREEN=WxH` is its screen (what a window full screen fills); `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<group>` makes a single instance's headless runs of that group find each other (part 12).
- `KOMPOZ_STATE_FILE=<file>`: the app's saved state written there when it ends and read back when it starts.
