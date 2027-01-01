<p align="center"><img src="docs/logo/kompozr-256.png" width="160" alt="KompozR logo"></p>

<h1 align="center">KompozR</h1>

**KompozR** is a cross-platform application framework for **Rust** that brings **Jetpack Compose**'s runtime, Material 3, navigation, lifecycle, and tooling to apps written in **Rust** or in **Kotlin syntax compiled at build time**. Built without windowing or drawing middleware, it runs from a single codebase on its own Linux, Windows, macOS, Android, and web layers, backed by its own Vulkan/Metal/WebGPU renderer.

Türkçesi: [README.tr.md](README.tr.md).

- **Both syntaxes, one API.** Kotlin as Compose apps write it, in `.kr` files (`kompoz_file!`) or `kompoz! { }` blocks, translated to Rust at compile time — no JVM, no Kotlin compiler. Or Rust, with `#[kompozable]` functions taking Compose's named arguments. Both call each other in one crate.
- **Compose's behaviour.** The runtime (snapshots, slot table, recomposition scopes, effects, saved state), node-based modifiers, measure and place passes, lazy layouts, gestures, animation, Material 3 (1.6, Expressive) and its adaptive layouts, Navigation and Navigation 3, lifecycle and ViewModel, Compose Multiplatform's resources, the UI test API. The [components list](docs/components.md) has every component and API family.
- **Its own platform layers.** No windowing or drawing library in between: KompozR's own Wayland and X11 (XDG portals, AT-SPI), Win32 (UI Automation, TSF), AppKit (NSAccessibility), Android (its activity, input connection, accessibility) and web (DOM input, ARIA) code, each with its input methods, clipboard, drag and drop, file dialogs, tray, notifications and WebView; the system's own context menus, frosted glass behind a transparent window, layer windows (panels, docks, launchers) and a window frame of the app's own where the desktop asks for one, where the system has them.
- **Its own GPU renderer**, on Vulkan, Metal and WebGPU (OpenGL ES 3 and WebGL 2 as a library, for old hardware and browsers without WebGPU), its shaders written once in Slang; pure-Rust text (font reading, HarfRust shaping, full bidirectional text, emoji).
- **KompozR libraries** for what an app adds, each a feature of `kompoz` (`kompoz add <library>`; nothing an app doesn't add is built): Material 3 and its icons, Navigation, resources, charts (Vico) and other Compose libraries' components; media (a player with KompozR's own decoders, lossless and DSD sound among them, gapless playlists and crossfades, streaming, exports and a composition player, the spectrum of the sound played, music files' tags), sound played as it is written (`AudioTrack`) on the output device chosen, hi-res and bit-perfect, the camera, WebView; files (FileKit, MIME types, file icons and the icon theme, thumbnails, PDF pages, a viewer for huge text files, archives, the trash, "Open with", the share sheet, recent files, files' permissions and links, storage volumes mounted and ejected, a folder's changes watched); data (DataStore, typed JSON, secrets); the network (Ktor's HTTP client, an app's updates from its releases); hyphenation patterns; the system's services (the system's authentication prompt, notifications, the tray, intents and broadcast receivers, haptics, picture-in-picture, a single instance, the device kept awake, the wallpaper, a terminal opened in a folder, shortcuts, the desktop's file manager served, privileged helpers, Android's package installs and content requests). The [catalog](docs/catalog.md) has every one.

## A counter

In Kotlin's syntax:

<!-- example: kr/state/counter.kr -->
```kotlin
package guide.state

import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

@Kompozable
fun Counter() {
    // Remembered across recompositions; reading it in Text subscribes this scope to it.
    var count by remember { mutableStateOf(0) }
    Row {
        Text("Count: $count")
        Button(onClick = { count++ }) { Text("Add") }
    }
}
```

In Rust:

<!-- example: rs/state/counter.rs -->
```rust
use kompoz::prelude::*;

#[kompozable]
pub fn Counter() {
    // A state variable, remembered across recompositions: reading it (in `Text`) subscribes this scope to it.
    let mut count = remember(mutable_state_of(0));
    Row(content = {
        Text(format!("Count: {count}"));
        Button(on_click = count += 1, content = { Text("Add") });
    });
}
```

Both are run on every platform by the same program: `App::new("Counter").run(Counter)`.

## Getting started

```bash
scripts/install.sh --check        # Linux, macOS: what is there and what is missing (Windows: scripts\install.ps1 -Check)
scripts/install.sh my-app         # installs what is missing (asking first), then makes a new app
cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool   # the kompoz tool
kompoz new my-app                 # a new app: its UI in Kotlin's syntax (--rust: in Rust; --android, --web)
cd my-app && cargo run            # then: kompoz add <library>, kompoz dev, kompoz package <platform>
```

Then read [the guide](docs/guide/en/README.md): every example in it is shown in Kotlin's syntax and in Rust, and CI compiles and runs each of them.

## The showcase

[`examples/showcase`](examples/showcase) shows KompozR's components on every platform, in light and dark themes. CI draws its screens headless and compares them with these approved pictures.

| Light                                                                               | Dark                                                                              |
| ----------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| ![The showcase's home screen, light](examples/showcase/reference/light-1x/home.png) | ![The showcase's home screen, dark](examples/showcase/reference/dark-1x/home.png) |

```bash
cargo run -p showcase --release
cargo xtask web serve showcase          # in the browser
cargo xtask android install             # on an Android device or emulator
```

## Documentation

- [The guide](docs/guide/en/README.md) (English) · [Rehber](docs/guide/tr/README.md) (Türkçe)
- [The catalog](docs/catalog.md) (the core and every library: features, crates, paths, packages) · [Components list](docs/components.md) · [Known limits](docs/limits.md) · [Changelog](CHANGELOG.md)
- Tools: [hot restart](docs/reference/en/hot-restart.md), [previews](docs/reference/en/previews.md), the [`kompoz` tool](https://github.com/kasimtmc/kompoz-tool) (new apps, libraries, packaging, `kompoz doctor`), the editors ([VS Code](editors/vscode-kompozr/README.md), [RustRover and CLion](editors/jetbrains-kompozr/README.md), Kate through `kompoz-lsp --kate`)
- Video: [the software video decoders](docs/reference/en/software-video-decoders.md) (VP8, VP9) and [the AV1 decoder](docs/reference/en/av1-decoder.md), their licenses and patents; sound: [the software sound decoders](docs/reference/en/software-sound-decoders.md) (Opus, Vorbis, FLAC, MPEG audio), [lossless and DSD sound](docs/reference/en/lossless-sound-decoders.md) (ALAC, WavPack, Monkey's Audio, DSD), [gapless playback and crossfades](docs/reference/en/gapless-playback.md); exports: [fragmented MP4](docs/reference/en/fragmented-mp4.md) (written and streamed as it is made); data: [typed JSON](docs/reference/en/json-serialization.md) (`#[derive(Serializable)]`, serde_json's text); network: [the HTTP client](docs/reference/en/http-client.md) (Ktor's API over the platform's own client), [app updates](docs/reference/en/app-updates.md) (what a release must have, each kind of install); files: [archives](docs/reference/en/archives.md) (zip, tar, gzip, xz, KompozR's own Zstandard; listed, unpacked and made)
- Building on KompozR: [the manifest standard](docs/reference/en/manifest.md) (what an app's and a library's `Cargo.toml` say), [libraries on top of KompozR](docs/reference/en/libraries.md) (the rules a third party's library keeps; `kompoz new --library`)
- [Contributing](CONTRIBUTING.md)

KompozR builds with Rust 1.95 or newer (its MSRV; the web needs a nightly).

## Status

**0.7.0**, the seventh release (each package with its own version, the umbrella `kompoz` the tested set's number as Compose's BOM; new KompozR libraries: an HTTP client with Ktor's API, WebSockets and server-sent events, an app's updates from its GitHub releases, archives, the trash, the share sheet, "Open with", another app's intents, recent files, file permissions and links, thumbnails, icon themes, the desktop's file manager, "open terminal here", "set as wallpaper", the device kept awake, pinned shortcuts, APKs and their install, the content picker, privileged helpers, a window's own frame; ALAC, WavPack, Monkey's Audio and DSD decoders, gapless playlists, crossfades and output devices, multitrack edits exported and previewed; storage volumes mounted and unlocked; layer windows for panels and launchers; see the [CHANGELOG](CHANGELOG.md)). KompozR builds and is tested on Linux, Windows, macOS, Android and the web in CI; what is not done yet, or tested only in CI and not by hand on real hardware, is in [the known limits](docs/limits.md). It isn't published on crates.io: depend on the repository (`git = "https://github.com/kasimtmc/KompozR", tag = "v0.7.0"`) or on a checkout. KompozR is versioned as Compose is: a release's tag is its version set's number, the umbrella `kompoz`'s version (Compose's BOM); the core's crates move together under one version and each library has its own, each moving only with a release that changes it; an API is deprecated for at least one minor release before it is removed. Each package's version of a release is in its tested set (`crates/core/kompoz/kompoz-set.txt`) and in [the catalog](docs/catalog.md).

## License

Apache License 2.0: see [LICENSE](LICENSE). KompozR follows the public API and behaviour of Jetpack Compose and of the libraries named in the components list; [NOTICE](NOTICE) lists what it takes from other projects.
