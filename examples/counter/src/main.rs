//! KompozR's Counter: a count and a button that adds to it, from foundation's pieces (Box, Column, BasicText,
//! `clickable`, `background`), the count kept across runs with `KOMPOZ_STATE_FILE` (`remember_saveable`). Its UI is
//! the library's (lib.rs), which is also the Android app's.
//!
//! ```text
//! cargo run -p counter
//! KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT="wait 30;click 70 70;wait 30;shot shot.png;quit" cargo run -p counter
//! kompoz package android -p counter
//! ```

use counter::{Counter, TITLE};
use kompoz_graphics::UnitExt;
use kompoz_platform::App;
use std::process::ExitCode;

// (stage 20) The OpenGL ES backend, where the `gles` feature adds it (`KOMPOZ_GPU=gles`).
#[cfg(feature = "gles")]
kompoz_platform::link_libraries!(kompoz_gpu_gles);

fn main() -> ExitCode {
    App::new(TITLE).size(360.dp(), 480.dp()).run(Counter)
}
