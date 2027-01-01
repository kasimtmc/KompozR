# 1. Getting started

## Installing

KompozR needs Rust's stable toolchain, Rust 1.95 or newer (its minimum, the MSRV: raised only by a minor release), and, for each platform you build for, that platform's own pieces (the Vulkan loader on Linux and Windows, Xcode's command-line tools on macOS, the Android SDK and NDK for Android, a nightly toolchain with `rust-src` for the web). The install scripts check what is there and install what is missing, asking before each step; what needs root is printed in full and run only after you say yes:

```bash
scripts/install.sh --check      # Linux and macOS: only says what is there and what is missing
scripts/install.sh my-app       # installs what is missing, then makes a new app called my-app
```

```powershell
scripts\install.ps1 -Check      # Windows
```

Their messages are in English or Turkish, as your locale is.

Then the `kompoz` tool, KompozR's command line, from its own repository ([kompoz-tool](https://github.com/kasimtmc/kompoz-tool)): it makes new apps, adds libraries to them, runs, previews and packages them, and says what your machine still needs for each platform. The install scripts install it at the revision KompozR pins (`cargo xtask tool install` in a KompozR checkout does the same); by hand:

```bash
cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool   # once on crates.io: cargo install kompoz-tool
kompoz doctor                   # what each platform needs: what is there and what is missing
```

## A new app

```bash
kompoz new my-app                    # its UI in Kotlin's syntax (src/app.kr)
kompoz new my-app --rust             # its UI in Rust (src/lib.rs)
kompoz new my-app --android --web    # with its Android project and its web page
```

The app is made in the current folder, or in `--path <dir>`, as a workspace of its own. It takes KompozR from where `--framework` says: `git` (KompozR's repository at the release tag the tool knows: the default until KompozR is on crates.io; `git:<url>#tag=…`, `#branch=…` or `#rev=…` names another), `path:<checkout>` (a KompozR checkout of yours) or `crates-io[:<version>]`.

The new crate has its manifest (with `[package.metadata.kompoz]`: the app's name, its id, its icons, what the packages say of it), its icons and Windows resources, and a UI that counts clicks. Run it with `cargo run`; without a display, `KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT="wait 30; shot shot.png; quit" cargo run` draws it into a PNG.

## Features: the core and the libraries

`kompoz` alone is KompozR's core: the runtime, the UI, foundation, graphics, text, animation, lifecycle and navigation events, the platform, the GPU renderer and the macros (Kotlin's syntax with them). Each KompozR library is a feature of `kompoz`: an app enables the ones it uses, and nothing else is built, linked or packaged:

```toml
[dependencies]
kompoz = { git = "https://github.com/kasimtmc/KompozR", features = ["material3", "icons", "navigation"] }
```

`kompoz add` enables them for you: `kompoz add navigation icons` puts the features in `kompoz`'s `features`, keeping the manifest's comments and layout, checks that the KompozR packages the app then resolves go together, says which Android modules and permissions came with them, and offers to fetch the prebuilt parts a library needs on this machine (GStreamer for `media` on Linux, say). `kompoz remove navigation` takes one out again (part 13).

In KompozR's repository the core's crates are in `crates/core/` and the libraries' in `crates/libs/` (one workspace); the `archive` library's crate, `kompoz-archive`, is in `crates/core/`, as KompozR's own tools use it too.

`full` enables every library (KompozR's showcase and this guide's examples use it). `kompoz new` makes an app with `material3`, which its template uses. A library's feature enables the libraries it builds on (`qr` enables `camera`, `media` enables `video` and `audio`), and enabling a feature only adds names: a name you already use means the same item whatever else you enable. A name of a library whose feature is off is an error saying which feature to enable: in Kotlin's syntax "`Surface` needs the `material3` library (feature `material3` of `kompoz`)"; in Rust the prelude's name is a placeholder whose deprecation note says the same, and a module's or an icon's path isn't found (the `Icons` themes' modules say which feature has their icons).

| Feature | What it brings | Its sub-features, and what it enables |
|---|---|---|
| `material3` | Material 3: its components, theme, typography and ripple | enables `material-ripple` |
| `material-ripple` | Material's ripple (`kompoz::material_ripple`) | |
| `material3-adaptive` | Material 3 Adaptive: window size classes, list-detail and supporting panes, the navigation suite | enables `material3` |
| `icons` | Material's icons: the core set, filled (`Icons.Filled`, `Icons.Default`, `Icons.AutoMirrored.Filled`) | `icons-filled`, `icons-outlined`, `icons-rounded`, `icons-sharp`, `icons-twotone`: every icon of the theme (the extended set's too); each enables `icons` |
| `navigation` | Navigation: `NavHost`, `NavController`, routes | |
| `navigation3` | Navigation 3 | |
| `resources` | Resources: `Res`'s strings, drawables and fonts; animated vectors | with `updater`, the update's status in words (`appUpdateStatus`) |
| `coil` | Coil's `AsyncImage` | |
| `vico` | Vico's charts | enables `material3` |
| `markdown` | Markdown rendering | enables `coil`, `material3` |
| `richtext` | The rich text editor | enables `markdown`, `material3` |
| `chiptextfield` | `ChipTextField` | enables `material3`, `icons` |
| `placeholder` | Placeholders | enables `material3` |
| `shimmer` | Shimmer | |
| `sonner` | Toasts (compose-sonner) | enables `material3`, `icons` |
| `unstyled` | Compose Unstyled | |
| `reorderable` | Reorderable lists and grids | |
| `splitpane` | `SplitPane` | enables `material3` |
| `jewel` | Jewel's `LazyTree` | enables `material3`, `icons` |
| `datatable` | Data tables | enables `material3`, `icons` |
| `zoomable` | Zooming (telephoto's) | |
| `ratingbar` | Rating bars | |
| `kotstep` | KotStep's steppers | enables `material3`, `icons` |
| `fluent` | Fluent's `BreadcrumbBar` | enables `material3`, `icons` |
| `colorpicker` | Colour pickers | |
| `qr` | QR codes and the QR scanner | enables `camera`, `material3`, `icons` |
| `scaling` | Smooth scaling | enables `material3`, `material3-adaptive`, `icons` |
| `motion` | KompozR's motion components | enables `material3` |
| `webview` | The WebView | enables `json` |
| `filekit` | FileKit: file dialogs, `PlatformFile` | enables `mime` |
| `mime` | Files' MIME types: Android's `MimeTypeMap`, guesses by name and by a file's first bytes, a type's parents | `mime-shared-mime-info`: the desktop's shared MIME database answers first on Linux; enables `mime` |
| `file-icons` | A file type (`FileType`) of a MIME type, a name or a file's bytes, and its Material icon | enables `mime`, `icons`; each `icons-<theme>` adds that theme's icons |
| `open-with` | "Open with": the apps that open a file or a type, opening with one, the system's chooser, the default app | enables `mime` |
| `share` | Files and texts handed to the system's share sheet (Android, Windows, macOS) | enables `mime` |
| `trash` | The trash: files moved there, listed, restored, deleted for good | |
| `recent-files` | The recent files list the desktop shares (and the app's own on Android) | enables `mime` |
| `file-permissions` | Files' modes and owners, read and changed (a folder's tree with its progress) | |
| `file-links` | Symbolic links everywhere; Windows' junctions and `.lnk` shortcuts | |
| `shortcuts` | A shortcut pinned to the launcher or the desktop (Android, Linux, Windows) | enables `file-links` |
| `thumbnails` | The shared thumbnail cache of the Linux desktops | |
| `icon-theme` | The desktop's icon theme on Linux; a file's or a type's icon on Linux, Windows and macOS | enables `mime`; with `open-with`, an app's icon from the theme (`AppIcon::resolved`) |
| `archive` | Archives: zip, tar, `.tar.gz` / `.tar.xz` / `.tar.zst`, `.gz`, `.xz`, `.zst` listed, unpacked and made | `archive-zip`, `archive-tar`, `archive-gz`, `archive-xz`, `archive-zst`: each format (none without its feature); `archive-write`: the writers; each enables `archive` |
| `privileged` | A helper of the app's run as root through polkit (Linux) | |
| `file-manager-service` | The app as the desktop's file manager over D-Bus (`org.freedesktop.FileManager1`, Linux) | |
| `terminal` | A terminal opened in a folder (Linux, Windows, macOS) | |
| `wallpaper` | The wallpaper set, of the desktop or the lock screen | |
| `wake-lock` | The device kept awake | |
| `textviewer` | A huge text or code file viewed: read in pieces, line numbers, syntax colors, search | enables `material3` |
| `pdf` | PDF pages rendered: Android's `PdfRenderer` API, PDFium or Poppler loaded at run time on the desktops (none on the web) | |
| `audio-tags` | A music file's tags read and written (FLAC, MP3, MP4, Ogg Vorbis and Opus, WAV, AIFF, WavPack, Monkey's Audio, DSF, DSDIFF; CAF's read): fields, ReplayGain, covers, every other tag raw | |
| `hyphenation-patterns` | Hyphenation patterns for `Hyphens.Auto`: Android's languages and hyph-utf8's permissively licensed others, the same on every platform (each language a feature of crate kompoz-hyphenation-patterns) | |
| `preview` | Previews (`#[preview]`, `@Preview`) | |
| `video` | Video frames and their drawing | |
| `mpv` | mpv in the window (libmpv loaded at run time) | enables `video` |
| `media` | The media engine over each platform's own (on Android KompozR's own on MediaCodec: no AndroidX, no Media3), the player, the audio player, effects, the transformer; with `filekit`, the player's `open_file(PlatformFile)` | enables `video`, `audio` |
| `media-codecs-av1`, `-vpx`, `-theora`, `-opus`, `-vorbis`, `-flac`, `-mp3`, `-alac`, `-wavpack`, `-ape`, `-dsd` | KompozR's own decoders, each codec family a library of its own (AV1; VP8 and VP9; Theora; Opus; Vorbis; FLAC; MPEG audio; ALAC; WavPack; Monkey's Audio; DSD): the player decodes that codec itself where the platform has no decoder (AV1's assembly is built with nasm on x86 and the C compiler's assembler on Arm; without them AV1 builds from its Rust alone, and runs slower) | `media-codecs` all of them; each enables `media` |
| `audio-spectrum` | The spectrum of the sound a player plays, frame by frame: log-spaced bands, level, beats, FFT, waveform | enables `media` |
| `media-exoplayer` | Media3's ExoPlayer as Android's media engine: adaptive streams, offline downloads, a disk cache (nothing elsewhere) | enables `media` |
| `media-streaming` | HLS, MPEG-DASH, Smooth Streaming | enables `media`, `media-exoplayer` |
| `media-control` | The system's media controls, a playback's media session (on Android the framework's `MediaSession`: no AndroidX) | `media-session-media3`: Media3's session and its browsable library on Android (Android Auto, Wear OS), which `media-exoplayer` brings with `media-control`; enables `media-control`. `media-control` enables `media` |
| `secrets` | The secret store | |
| `folder-watch` | Watching folders | |
| `storage-volumes` | Storage volumes: listed, mounted, unmounted, ejected and unlocked | |
| `broadcast` | Android's broadcast receivers: an ordered broadcast answered from the app's state while it is on screen (nothing on the desktops and the web) | enables `intent` |
| `intent` | Android's `Intent`: another app's activity started, or resolved without starting it (nothing on the desktops and the web) | |
| `installer` | An APK installed through Android's PackageInstaller | |
| `apk` | An APK's package name, label, version, permissions and icon (Android); with `installer`, `install_apk` | |
| `content-picker` | The app answering other apps' requests for a file (`GET_CONTENT`, `OPEN_DOCUMENT`, Android) | |
| `datastore` | The app's settings and data kept in files: Jetpack DataStore (Preferences DataStore, a typed `DataStore<T>`) | `datastore-serde`: its JSON serializer of serde's types; enables `datastore`. With `http`, its `PersistentCookiesStorage` |
| `http` | Ktor's HTTP client: its plugins, cookies and authentication, WebSockets, server-sent events (part 16) | enables `json` |
| `updater` | The app updating itself from its GitHub releases (part 17; with `material3`, `AppUpdateCard`) | enables `installer`, `http`, `json`, `datastore`, `archive` |
| `json` | JSON: kotlinx.serialization.json's elements and its typed serialization (`#[derive(Serializable)]`, `Json.encodeToString`), `json_of!` | `json-serde`: an element as a serde value and back; enables `json` |
| `authentication` | The authentication prompt | |
| `haptics` | Haptics | |
| `camera` | The camera | |
| `single-instance` | A single instance | |
| `notifications` | The app's notifications and long jobs | |
| `tray` | Desktop tray icons, their menus and notifications (Linux, Windows, macOS) | enables `notifications` |
| `audio` | Sound played as it is written: Android's `AudioTrack`, `AudioFormat`, `AudioAttributes`; the output devices (`AudioManager`, `AudioDeviceInfo`), hi-res and bit-perfect output | |
| `wallpaper-color-scheme` | The wallpaper's colors, which Material 3's `wallpaperLightColorScheme` and `wallpaperDarkColorScheme` read (Android, Linux, Windows) | |
| `pip` | Picture-in-picture: Android's system window, a desktop's small window, the browser's | |
| `gles` | The OpenGL ES 3 / WebGL 2 GPU backend for old hardware and browsers without WebGPU (Linux, Android, the web) | |
| `window-frame` | A window's own frame where the desktop asks for one (`Window(ownFrame = true)`, the Yurt desktop's): its title bar, `WindowTitleBar`, and its edge | |
| `test` | The test rule, `kompoz::test` (a dev-dependency's feature) | |
| `full` | Every library above (not `test`) | |

KompozR's CI checks the core alone, each feature alone, the key combinations and `full` (`cargo xtask features`).

[The catalog](../../catalog.md) lists the core's crates and every library: its feature, its crates, its Rust paths and Kotlin packages, what it follows in Compose or AndroidX, what it turns on, whether the prelude brings its names, its submodules, its Android module and permissions, the system libraries it loads, and the chapter of this guide on it.

## Bringing names in

Each crate is a module of `kompoz` in Rust (`kompoz-material3` is `kompoz::material3`, its words joined by `_`) and a package in Kotlin (`dev.kompozr.material3`, its words joined by `.`): a Rust file brings names in with `use`, a Kotlin file with `import`, as a Compose file does.

**The prelude.** `use kompoz::prelude::*` brings what an app writes with: the core's names (the runtime, coroutines, animation, graphics, text, the UI core, foundation, lifecycles, navigation events, `App`, the Kotlin syntax's macros) and the prelude of each library your features turn on — Material 3's (`kompoz::material3::prelude`: `MaterialTheme`, `Text`, `Button`, `PullToRefreshBox`, the carousels, …) with `material3`, Navigation's with `navigation`, and so on. Where two crates have a name, the prelude means one of them, whatever else is turned on: the one a Compose app's import means there (`Surface` is Material 3's, `RepeatMode` the animations', `Alignment` the UI core's, `MediaItem` the media engine's), Kotlin's own names staying Kotlin's; the other is named by its path, or in Kotlin by its import. Where Compose has no default (`MediaInfo` is the media engine's and the UI's), the prelude has neither: a Kotlin file imports the one it means, and a bare use is an error listing the imports that say which. The catalog says, for each crate, what of it the prelude has.

**Fewer names.** A file may bring in only what it uses:

| | Rust | Kotlin |
|---|---|---|
| a library, whole | `use kompoz::material3::*;` | `import dev.kompozr.material3.*` |
| a submodule of it | `use kompoz::material3::pulltorefresh::*;` | `import dev.kompozr.material3.pulltorefresh.*` |
| one item | `use kompoz::material3::carousel::HorizontalMultiBrowseCarousel;` | `import dev.kompozr.material3.HorizontalMultiBrowseCarousel` |
| an item of a core crate's module | `use kompoz::foundation::lazy::LazyColumn;` | `import dev.kompozr.foundation.LazyColumn` |
| a type the prelude doesn't bring | `use kompoz::ui::platform::ClipboardManager;` | `import dev.kompozr.ui.platform.ClipboardManager` |

A Kotlin package has every public name of its crate, whatever Rust module it is in (a name a path from outside the crate reaches: a `pub` item of a private module that nothing re-exports, a platform backend's or a test module's, isn't one): `dev.kompozr.material3.HorizontalMultiBrowseCarousel` is `kompoz::material3::carousel::HorizontalMultiBrowseCarousel`. A Kotlin import may also name a name's Rust module, as its Rust path does, whether the prelude brings the name or not (`dev.kompozr.ui.platform.ClipboardManager`, `dev.kompozr.ui.focus.FocusRequester`, `dev.kompozr.ui.input.PointerEventType`, `dev.kompozr.ui.window.Dialog`; for a name a private module defines, the public module that makes it public), and a submodule the catalog gives a Kotlin form for (`dev.kompozr.material3.pulltorefresh.*`). Kotlin's imports are checked, not needed: an import of a package or a name that isn't there is an error naming the right one, and the names come from the Rust module that reads the `.kr` file (its `use kompoz::prelude::*`; part 14).

The same screen in both, bringing in each name it uses (the Rust file without the prelude):

<!-- example: kr/getting_started/names.kr -->
```kotlin
// A file that imports what it uses by name, as a Compose file does.

package guide.start

import dev.kompozr.foundation.LazyColumn
import dev.kompozr.foundation.height
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.material3.pulltorefresh.*
import dev.kompozr.material3.HorizontalMultiBrowseCarousel
import dev.kompozr.material3.rememberCarouselState
import dev.kompozr.runtime.Kompozable
import dev.kompozr.ui.Modifier

val books = listOf("Dune", "Emma", "Ulysses")

@Kompozable
fun Shelf() {
    PullToRefreshBox(isRefreshing = false, onRefresh = {}) {
        LazyColumn {
            item { Text("Shelf") }
            item {
                HorizontalMultiBrowseCarousel(
                    state = rememberCarouselState { books.size },
                    preferredItemWidth = 120.dp,
                    modifier = Modifier.height(80.dp),
                ) { index ->
                    Text(books[index])
                }
            }
        }
    }
}
```

<!-- example: rs/getting_started/names.rs -->
```rust
// A file that brings in what it uses by name, without the prelude.

use kompoz::foundation::layout::SizeModifiers; // a modifier's trait (`.height(…)`)
use kompoz::foundation::lazy::{LazyColumn, LazyListScope}; // items of a core crate's module
use kompoz::graphics::UnitExt; // `80.dp()`
use kompoz::kompozable;
use kompoz::material3::carousel::HorizontalMultiBrowseCarousel; // one item of a library's submodule
use kompoz::material3::carousel::{CarouselItemScope, remember_carousel_state};
use kompoz::material3::pulltorefresh::*; // a library's submodule, whole
use kompoz::material3::*; // a library, whole: Text, MaterialTheme, Button, …
use kompoz::ui::Modifier;

const BOOKS: [&str; 3] = ["Dune", "Emma", "Ulysses"];

#[kompozable]
pub fn Shelf() {
    PullToRefreshBox(
        is_refreshing = false,
        on_refresh = || {},
        content = || {
            LazyColumn(
                content = |this: &mut LazyListScope| {
                    this.item(content = || Text("Shelf"));
                    this.item(
                        content = || {
                            HorizontalMultiBrowseCarousel(
                                state = remember_carousel_state(item_count = || BOOKS.len() as i32),
                                preferred_item_width = 120.dp(),
                                modifier = Modifier.height(80.dp()),
                                content = |_: &CarouselItemScope, index: i32| Text(BOOKS[index as usize]),
                            );
                        },
                    );
                },
            );
        },
    );
}
```

**A type the prelude doesn't bring.** Some public types aren't in the prelude (`ClipboardManager`, `FocusManager`, `FocusDirection`, `PointerEventType`, …), nor are some functions and values (window's `Dialog` and `Popup`, `isRtlLanguage`, …). Rust names them by their path or a `use` of it. Kotlin code names them bare, with or without its import: the Kotlin front end writes their paths in the Rust it makes, wherever the type is written (a parameter's, a variable's, a return type, a class's supertype, an overridden method's signature) and wherever the function is called, so the Rust module reading the `.kr` file needs no `use` of them:

<!-- example: kr/getting_started/outside.kr -->
```kotlin
// A type the prelude doesn't bring into scope, imported by its module path, as its Rust path is.

package guide.start

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.AnnotatedString
import dev.kompozr.ui.platform.ClipboardManager

fun copyGreeting(clipboard: ClipboardManager, name: String) {
    clipboard.setText(AnnotatedString("Hello, $name!"))
}

@Kompozable
fun CopyGreeting(name: String) {
    val clipboard: ClipboardManager = LocalClipboardManager.current
    Button(onClick = { copyGreeting(clipboard, name) }) { Text("Copy the greeting") }
}
```

<!-- example: rs/getting_started/outside.rs -->
```rust
// A type the prelude doesn't bring into scope, named by its path.

use kompoz::prelude::*;
use kompoz::ui::platform::ClipboardManager;

pub fn copy_greeting(clipboard: &ClipboardManager, name: &str) {
    clipboard.set_text(AnnotatedString::new(format!("Hello, {name}!")));
}

#[kompozable]
pub fn CopyGreeting(name: String) {
    let clipboard: ClipboardManager = LocalClipboardManager.current();
    Button(on_click = { copy_greeting(&clipboard, &name) }, content = { Text("Copy the greeting") });
}
```

**A feature that is off.** A library whose feature is off isn't in `kompoz`: `use kompoz::material3::*` fails as an unresolved import, and a name of it the prelude has is a placeholder whose deprecation note says which feature to turn on. In Kotlin's syntax a use of its names, or an import of its package, is the error "`Surface` needs the `material3` library (feature `material3` of `kompoz`)", with the line to add. Turning the feature on is the whole fix; it changes no name you already use.

**The crates without the umbrella.** An app may depend on the crates themselves (`kompoz-runtime`, `kompoz-ui`, `kompoz-foundation`, `kompoz-material3`, …) instead of `kompoz`. Its names are then the crates' own paths (`use kompoz_material3::prelude::*`, `kompoz_ui::platform::ClipboardManager`): there is no `kompoz::prelude`, so it brings in each crate's own prelude or names. The macros' output names the crates either way (through `kompoz` where the app depends on it, else directly). A library with platform parts of its own (the media engines, the system services, …) is linked by naming it once in `main.rs`, which the umbrella does for its features (part 10, "KompozR libraries and their installers"):

```rust
kompoz_platform::link_libraries!(kompoz_media, kompoz_haptics, kompoz_camera);
```

## Versions and compatibility

KompozR is versioned as Compose is: the core and each library have their own version, by semantic versioning — a patch fixes, a minor version adds what is compatible, a major version (in 0.x, a minor one) breaks — and the umbrella `kompoz` is the list of versions that go together (Compose's BOM). Each library says which core versions it works with, and its dependencies on the core's crates ask for exactly those, so Cargo itself picks versions that fit.

A release gives a new version only to what it changed: a library nobody touched keeps its version, and a library that only fixed a bug takes a patch, whatever the core does. The core's crates (the runtime, the UI, foundation, animation …) move together under one version, and only by their own changes: a library's release, even a breaking one, doesn't move the core nor the other libraries. `kompoz` moves with every release, by its largest step, and its version is the set's number: a release's tag (`v0.7.0`) is `kompoz`'s version, not the core's. Each package's own version of that release is in the set (`kompoz-set.txt`) and in [the catalog](../../catalog.md)'s table.

- **The umbrella is the tested set.** `kompoz` with features takes the core and the libraries' versions tested together (Compose's BOM): an app that adds libraries through its features never meets an incompatibility, and `kompoz = "0.7"` is all it writes. The set is published with `kompoz` (its `kompoz-set.txt`), and so is the matrix of every library version and core version CI has built together, with which core each `kompoz` version has (`compat-matrix.txt`).
- **Libraries one by one** are allowed too, each at its own version: `kompoz-media = "0.7"` and `kompoz-mpv = "0.6"` beside `kompoz-runtime = "0.7"`. A library's manifest says which core it takes (`[package.metadata.kompoz] core = "0.7.0"`), and so do its Android module (its Maven artifacts and SDK levels), its JavaScript for the web, and the system libraries it loads at run time (libmpv 0.35 or later, GStreamer 1.22 or later, WPE WebKit 2.5x, …).
- **One core per app.** A library made for another core fails as Cargo resolves the dependencies, before anything is built: the core's runtime `links` to `kompozr-core`, and Cargo allows one package of a `links` value in a build, so Cargo's message names both packages that want a core. A library whose declaration doesn't take your core (one whose Cargo requirement is wider than what it was tested with) is an error at the first macro of the build: "`kompoz-foo 1.2.0 works with KompozR's core 0.4.0, and this app's core is 0.3.0: use …`".
- **Deprecations, then removals.** As in Compose, nothing public goes without warning: an API is marked deprecated in a release (a minor version of its package) and still works; rustc warns at each use, Rust's or the Kotlin syntax's, with what to use instead (`#[deprecated(note = "…")]` on a composable, function or method; Kotlin's `@Deprecated("…", ReplaceWith("…"))`). Only a later breaking release of that package removes or changes it, at least one minor release after; both are in the CHANGELOG. So moving to the next version is: build, follow each deprecation warning to its replacement, then take the breaking release. KompozR's CI fails a change that removes or breaks an API that wasn't deprecated in the last release (`cargo xtask api`; the rare exception is written down with why, in the CHANGELOG too). `@Suppress("DEPRECATION")` on a Kotlin function, or `#[allow(deprecated)]`, keeps a use quiet.

## The two syntaxes

The app's UI, as `kompoz new` writes it, in Kotlin's syntax: it is the Kotlin a Compose app writes, imports included.

<!-- example: kr/getting_started/app.kr -->
```kotlin
// src/app.kr: the app's UI, as a Compose app writes it.

package guide.start

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Alignment
import dev.kompozr.ui.Modifier

@Kompozable
fun App() {
    var count by remember { mutableStateOf(0) }
    MaterialTheme {
        Surface(modifier = Modifier.fillMaxSize()) {
            Column(
                modifier = Modifier.fillMaxSize().padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text("Hello, KompozR!", style = MaterialTheme.typography.headlineMedium)
                Text("Clicked $count times")
                Button(onClick = { count++ }) {
                    Text("Click me")
                }
            }
        }
    }
}
```

The program reads the `.kr` file with `kompoz_file!`, which translates it to Rust where it stands, at compile time:

<!-- example: examples/hello_kotlin.rs -->
```rust
// src/main.rs of an app whose UI is in Kotlin's syntax: the .kr file is translated where it is read.

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz_file!("kr/getting_started/app.kr");

fn main() -> ExitCode {
    // (its id is Cargo.toml's [package.metadata.kompoz] one: the one its packages have)
    App::new("Hello").id(kompoz::app_id!()).size(480.dp(), 640.dp()).run(App)
}
```

The same UI in Rust. A composable is a function marked `#[kompozable]`; Compose's functions keep their names (`Column`, `Text`), parameters and methods are in snake case (`vertical_arrangement`, `fill_max_size()`), `16.dp` is `16.dp()`. In a `#[kompozable]` body, calls take Kotlin's named arguments (`modifier = …`) and leave the others at their defaults:

<!-- example: rs/getting_started/app.rs -->
```rust
// src/app.rs: the same UI in Rust.

use kompoz::prelude::*;

#[kompozable]
pub fn App() {
    let mut count = remember(mutable_state_of(0));
    MaterialTheme(
        content = {
            Surface(
                modifier = Modifier.fill_max_size(),
                content = {
                    Column(
                        modifier = Modifier.fill_max_size().padding(24.dp()),
                        vertical_arrangement = Arrangement::spaced_by_aligned(16.dp(), Alignment::CenterVertically),
                        horizontal_alignment = Alignment::CenterHorizontally,
                        content = {
                            Text("Hello, KompozR!", style = MaterialTheme::typography().headline_medium);
                            Text(format!("Clicked {count} times"));
                            Button(on_click = count += 1, content = { Text("Click me") });
                        },
                    );
                },
            );
        },
    );
}
```

<!-- example: examples/hello_rust.rs -->
```rust
// src/main.rs of an app whose UI is in Rust.

#![allow(non_snake_case)]

#[path = "../rs/getting_started/app.rs"]
mod app;

use kompoz::prelude::*;
use std::process::ExitCode;

fn main() -> ExitCode {
    // (its id is Cargo.toml's [package.metadata.kompoz] one: the one its packages have)
    App::new("Hello").id(kompoz::app_id!()).size(480.dp(), 640.dp()).run(app::App)
}
```

Both syntaxes are the same API: a Kotlin file can call Rust composables and Rust can call Kotlin ones, in one crate. `use kompoz::prelude::*` brings everything an app writes with; `kompoz` is the one dependency an app needs.

## Running it

```bash
cargo run                                          # this computer: Wayland or X11, Windows, macOS
kompoz dev                                         # rebuilt and restarted at each save (part 13)
kompoz dev web                                     # the web, served at http://127.0.0.1:8765/
kompoz dev android                                 # Android, on a device or an emulator (adb)
kompoz package linux                               # what you ship (part 13)
```

The tool works on the app of the folder it runs in, whether the app takes KompozR from a path, from Git or from crates.io; in a workspace of several packages `-p <package>` names one (`-p showcase` in KompozR's checkout), and `--manifest-path <Cargo.toml>` names an app anywhere. Hot restart watches the app's own workspace, and `dev android` builds its own Android project (the `android/` folder `new --android` makes) or, for an app without one, a project the tool makes for it in its target directory.

Each platform is KompozR's own: Wayland and X11 (with the XDG portals and AT-SPI), Win32 (with UI Automation), AppKit (with NSAccessibility), Android (its activity, input connection and accessibility) and the web (WebGPU, the DOM's input and accessibility). The renderer draws with Vulkan, Metal or WebGPU, on Windows with Direct3D 11 too, and with the `gles` feature with OpenGL ES 3 or WebGL 2 on old hardware (part 10).
