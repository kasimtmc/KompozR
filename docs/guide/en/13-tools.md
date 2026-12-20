# 13. Tools

## Hot restart

`cargo xtask dev -p <package>` (an app elsewhere: `cargo kompoz dev` in its folder, or `--manifest-path`) watches the app's sources and, at each save, rebuilds the app and starts it again in place of the old one, with its saved state (`rememberSaveable`, `SavedStateHandle`, the navigation back stack) and its window's place kept; on the web the page reloads, on Android the new library is pushed to the device. The whole reference: [hot restart](../../reference/en/hot-restart.md).

## Previews

A preview shows one composable on its own, with the size, theme, font scale and locale you give it: Compose's `@Preview`, `#[preview]` in Rust.

<!-- example: kt/tools/preview.kt -->
```kotlin
package guide.tools

import plyg.kompozr.material3.*
import plyg.kompozr.preview.Preview
import plyg.kompozr.preview.PreviewParameter
import plyg.kompozr.preview.PreviewParameterProvider
import plyg.kompozr.runtime.*

@Kompozable
fun Badge(count: Int) {
    Text(if (count > 99) "99+" else "$count")
}

// Previews: drawn by the editor's preview pane on save, or opened with `cargo xtask preview`.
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

// Previews: drawn by the editor's preview pane on save, or opened with `cargo xtask preview`.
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

A parameter marked `@PreviewParameter` (`#[preview_parameter]`) takes its values from a provider, and each value is a preview of its own, named as Android Studio names it. The editors draw a source's previews each time it is saved; `cargo xtask preview -p <package>` lists them and opens one in a window, and `KOMPOZ_PREVIEW=BadgePreview cargo run` shows one instead of the app. The whole reference: [previews](../../reference/en/previews.md).

## The editors

The Kotlin syntax has its language server, `kompoz-lsp`: errors on the Kotlin's own lines (the translation's and rustc's), hovers, completion, going to definitions, in `.kt` files and in `kompoz! { }` blocks. It stands in front of rust-analyzer, which answers for the Rust around the Kotlin.

- **VS Code**: the extension in [`editors/vscode-kompozr`](../../../editors/vscode-kompozr/README.md): highlighting (the Kotlin inside `kompoz!` too), the language server, the previews beside the source.
- **RustRover and CLion**: the plugin in [`editors/jetbrains-kompozr`](../../../editors/jetbrains-kompozr/README.md): the language server for the Kotlin, `.kt` highlighting, the KompozR Previews tool window.
- **Kate**: `kompoz-lsp --kate` installs its language server settings and a command that opens a source's previews.

Build the server with `cargo install --path editors/kompoz-lsp` in KompozR's checkout.

## Packaging

`cargo xtask package <platform>` makes what you ship, from the app's `[package.metadata.kompoz]` (its name, id, icons, menu categories), and `--check` runs each package as a user would get it:

```bash
cargo xtask package linux --package my-app     # .tar.gz, AppImage, Flatpak, .deb, .rpm, an AUR package
cargo xtask package windows --package my-app   # .zip (the program, its files, the Vulkan loader and lavapipe for computers without a GPU driver, libmpv where it plays with mpv)
cargo xtask package macos --package my-app     # .app, ad hoc signed, as .zip and .dmg
cargo xtask package android --package my-app   # an APK signed with the debug key
cargo xtask package web --package my-app       # the page and its files, as .zip
```

What's packaged follows your features: an app ships only the KompozR libraries it added. `cargo xtask package` reads the libraries from the app's own dependency graph for the platform (`cargo tree -p my-app --target …`: the `kompoz` features its Cargo.toml enables, or a library's crate it depends on directly), and each library brings its platform parts only when it is there:

- Android: its Gradle module (`:kompoz-camera` with `camera`, `:kompoz-media` and the streaming formats' with `media`, …) and, merged from the module's manifest, its permissions and components (CAMERA only with `camera`; POST_NOTIFICATIONS and the job service only with `notifications`). The app's `android/settings.gradle.kts` (the one `cargo xtask new --android` writes) finds the modules itself by running `cargo tree` and `cargo metadata`, so `./gradlew assembleDebug` alone builds the same APK; adding a feature to Cargo.toml adds its module at the next build. It writes the list to `android/build/kompozr-modules.txt`, which `package android --check` compares with its own, and checks that no left-out module's permission is in the merged manifest.
- The web: the library's JavaScript (`[package.metadata.kompoz.web]`: the media library's decoding worker, the WebView's, …) beside the page.
- Linux: what the .deb, .rpm and AUR package ask of the system (GStreamer recommended with `media`, WPE WebKit with `webview`, libmpv with `mpv`, polkit with `authentication`) and the Flatpak's permissions (the Secret Service with `secrets`, the tray's D-Bus names with `tray`, the MPRIS name with `media-control`, feedbackd with `haptics`, every device with `camera`).
- macOS: the Info.plist's `NSCameraUsageDescription` with `camera`. Windows: libmpv only with `mpv`.

The counter (the core alone) gets `:kompoz` (the core's Android half), no library's module, script or system package; the showcase (`full`) gets all of them.

On Linux the .deb (dpkg-deb), the .rpm (rpmbuild) and the AUR's package (its PKGBUILD and .SRCINFO, built by makepkg on Arch) install the app under /usr and say what it needs of the system: the Vulkan loader, the display's libraries, libmpv where it plays with mpv. Each is made where its tool is (`--deb`, `--rpm`, `--aur` require it; `--no-deb` … leave it out). The desktop entry says what the app opens and how it is given several files at once ("Open with"), from the manifest:

```toml
[package.metadata.kompoz]
mime_types = ["image/png", "image/jpeg", "x-scheme-handler/myapp"]
opens = "uris"   # Exec=my-app %U; "files": %F (the default without a scheme among the types)
```

An app that plays with libmpv (`kompoz::mpv`) ships it in its AppImage and Flatpak, with the libraries it needs that a desktop doesn't have, beside its program (`lib/<package>/mpv/`, which KompozR loads first); the .deb, .rpm and AUR package depend on the system's (`mpv = true` or `false` in the manifest overrides what the program says).

Windows has no libmpv, so its folder (`cargo xtask windows-dist`) and zip (`package windows`) ship one beside the program, where Windows loads it from. Nothing is downloaded: give it with `--mpv <libmpv-2.dll or the folder holding it>` (or `KOMPOZ_MPV_WINDOWS`), from shinchiro's [mpv-winbuild-cmake releases](https://github.com/shinchiro/mpv-winbuild-cmake/releases) (`mpv-dev-x86_64-<date>-git-<commit>.7z`, extracted: `libmpv-2.dll`). An app that plays with mpv is refused without it, saying where to get it; `--no-mpv` makes a package without it (its mpv player then says mpv isn't there). That build is under the GPL (version 2 or later: mpv's and FFmpeg's GPL parts), and its notice is shipped with it (`licenses/mpv/libmpv.txt`, naming its source): whoever passes the package on passes libmpv on under the GPL.

They are made as the distributions' linters want them: the program stripped of its symbol table (an optimized build's; a `--profile dev` build's is kept as built), its manual page, the .deb's Debian copyright and changelog, the .rpm's group and changelog. Their maintainer is the manifest's `maintainer = "Name <mail@example.com>"` (else the crate's first author with an address): Debian's tools want an address. Where lintian and rpmlint are installed, `--check` runs them on the .deb (lintian's Debian profile) and the .rpm, and their errors fail it; what they flag that is a choice, not a fault, is said in the packages themselves (the .deb's lintian overrides, the .rpm's rpmlint filters beside its spec).

No package is signed with a developer's identity: sign them with yours before publishing them in a store.

## Profiling and scripts

- `KOMPOZ_PROFILE=1`: where frame time goes (each slow frame logged: input, composition, layout, drawing, the GPU).
- `KOMPOZ_TRACE=1`: what each recomposition ran.
- `KOMPOZ_HEADLESS=1`: the app without a display; `KOMPOZ_SCRIPT="wait 30; click 70 70; shot a.png; quit"` drives it, on the headless platform and on the real ones.
- `KOMPOZ_STATE_FILE=<file>`: the app's saved state written there when it ends and read back when it starts.
