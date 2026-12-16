# 1. Getting started

## Installing

KompozR needs Rust's stable toolchain and, for each platform you build for, that platform's own pieces (the Vulkan loader on Linux and Windows, Xcode's command-line tools on macOS, the Android SDK and NDK for Android, a nightly toolchain with `rust-src` for the web). The install scripts check what is there and install what is missing, asking before each step; what needs root is printed in full and run only after you say yes:

```bash
scripts/install.sh --check      # Linux and macOS: only says what is there and what is missing
scripts/install.sh my-app       # installs what is missing, then makes a new app called my-app
```

```powershell
scripts\install.ps1 -Check      # Windows
```

Their messages are in English or Turkish, as your locale is.

## A new app

From a KompozR checkout:

```bash
cargo xtask new my-app                    # its UI in Kotlin's syntax (src/app.kt)
cargo xtask new my-app --rust             # its UI in Rust (src/lib.rs)
cargo xtask new my-app --android --web    # with its Android project and its web page
```

The app is made in the current folder, or in `--path <dir>`. Made in the checkout's `examples/` (`--path examples`), it is a package of KompozR's workspace, and the tasks below find it by its name; anywhere else it is a workspace of its own.

The new crate has its manifest (with `[package.metadata.kompoz]`: the app's name, its id, its icons, what the packages say of it), its icons and Windows resources, and a UI that counts clicks. Run it with `cargo run`; without a display, `KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT="wait 30; shot shot.png; quit" cargo run` draws it into a PNG.

## The two syntaxes

The app's UI, as `cargo xtask new` writes it, in Kotlin's syntax: it is the Kotlin a Compose app writes, imports included.

<!-- example: kt/getting_started/app.kt -->
```kotlin
// src/app.kt: the app's UI, as a Compose app writes it.

package guide.start

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Alignment
import plyg.kompozr.ui.Modifier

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

The program reads the `.kt` file with `kompoz_file!`, which translates it to Rust where it stands, at compile time:

<!-- example: examples/hello_kotlin.rs -->
```rust
// src/main.rs of an app whose UI is in Kotlin's syntax: the .kt file is translated where it is read.

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz_file!("kt/getting_started/app.kt");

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
cargo xtask dev -p my-app                          # rebuilt and restarted at each save (part 13)
cargo xtask dev web -p my-app                      # the web, served at http://127.0.0.1:8765/
cargo xtask dev android -p my-app                  # Android, on a device or an emulator (adb)
cargo xtask package linux --package my-app         # what you ship (part 13)
```

`-p` and `--package` name a package of KompozR's workspace: an app made with `--path examples`. An app made anywhere
else gets `cargo kompoz …` in its own folder (the checkout's tasks, where it depends on the checkout by path), and the
tasks take it by its manifest: run there, `cargo kompoz dev`, `cargo kompoz dev web`, `cargo kompoz dev android` and
`cargo kompoz preview` take the folder's own app (`--manifest-path <Cargo.toml>` names another), and its packages are
made with `cargo kompoz package linux --manifest-path Cargo.toml`. Hot restart watches the app's own workspace, and
`dev android` builds its own Android project (the `android/` folder `new --android` makes).

Each platform is KompozR's own: Wayland and X11 (with the XDG portals and AT-SPI), Win32 (with UI Automation), AppKit (with NSAccessibility), Android (its activity, input connection and accessibility) and the web (WebGPU, the DOM's input and accessibility). The renderer draws with Vulkan, Metal or WebGPU, and on Windows with Direct3D 11 too (part 10).
