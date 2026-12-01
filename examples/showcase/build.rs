//! The showcase's Windows resources (its icon, its manifest: per-monitor DPI, UTF-8; its version); and its
//! composeResources/ watched, so that a file added or removed there rebuilds its `Res`.

use kompoz_platform::build::{WindowsResources, windows_resources};

fn main() {
    println!("cargo:rerun-if-changed=composeResources");
    windows_resources(&WindowsResources {
        name: "KompozR Showcase",
        icon: &["windows/icon-16.png", "windows/icon-32.png", "windows/icon-48.png", "windows/icon-256.png"],
    });
}
