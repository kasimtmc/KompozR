//! KompozR's Counter as a library: its UI ([`Counter`]) for the desktop program (main.rs) and, on Android, the app's
//! `libcounter.so` (a cdylib: `kompoz package android -p counter`), its activity showing what the program's window
//! does.

#![allow(non_snake_case)]

mod counter;

pub use counter::Counter;

/// The app's title (its window's; its caches' and window class's name).
pub const TITLE: &str = "Sayaç";

kompoz_platform::android_app!(kompoz_platform::App::new(TITLE), Counter);
