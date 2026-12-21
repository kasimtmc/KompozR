//! KompozR's Counter in Kotlin's syntax as a library: its UI (`src/counter.kt`, read by `kompoz_file!`) for the
//! desktop program (main.rs) and, on Android, the app's `libcounter_kotlin.so` (a cdylib: `kompoz package android -p
//! counter-kotlin`), its activity showing what the program's window does.

use kompoz::prelude::*;

kompoz_file!("src/counter.kt");

/// The app's title (its window's; its caches' and window class's name).
pub const TITLE: &str = "Sayaç";

kompoz::android_app!(kompoz::platform::App::new(TITLE), Counter);
