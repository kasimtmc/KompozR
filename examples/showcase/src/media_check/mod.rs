//! A check of the platform's media engine (`KOMPOZ_MEDIA_CHECK=1`, or a file `kompoz-media-check` in the app's files
//! on Android), on the showcase's bundled clips: each step logged ("kompoz: media check: …"), then "passed" or
//! "FAILED", and the app quits. Two checks, of what each platform's tool can see: on the web ([`picture`], `cargo
//! xtask web media-check [--firefox]`) the picture as drawn — the GPU's copy of the `<video>`'s frame read back from a
//! graphics layer — with what the browser's server steps need; elsewhere ([`engine`], `cargo xtask android
//! media-check`, or `KOMPOZ_MEDIA_CHECK=1 cargo run -p showcase`) the engine as an app's `MediaPlaybackState` drives
//! it, with a fixture and a header-checking server where the xtask gives them. (stage 18) A third, of the media
//! transformer ([`transformer`]: `KOMPOZ_TRANSFORMER_CHECK=<file>`, or a file `kompoz-transformer-check` in the app's
//! files): the exports and previews its lines ask for.

pub mod engine;
pub mod native;
pub mod own;
pub mod picture;
pub mod session;
pub mod software;
pub mod streams;
pub mod transformer;

use kompoz::prelude::*;

/// Whether the check was asked for.
pub fn asked() -> bool {
    kompoz::runtime::environment::var("KOMPOZ_MEDIA_CHECK")
        .is_some_and(|v| v == "1" || v == "native" || v == "software")
        || std::path::Path::new("kompoz-media-check").exists()
        || transformer::asked()
}

fn say(what: &str) {
    kompoz::platform::system::log(&format!("kompoz: media check: {what}"));
}

/// The check of this platform.
#[kompozable]
pub fn MediaCheck() {
    if transformer::asked() {
        transformer::TransformerCheck();
    } else if kompoz::runtime::environment::var("KOMPOZ_MEDIA_CHECK").is_some_and(|v| v == "native") {
        native::MediaCheck();
    } else if cfg!(all(target_family = "wasm", target_os = "unknown")) {
        picture::MediaCheck();
    } else {
        engine::MediaCheck();
    }
}
