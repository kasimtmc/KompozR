//! A video window as a KompozR app on Android has one (see lib.rs). On a desktop it lays out the same and shows no
//! picture: the external surfaces are Android's.
//!
//! ```text
//! cargo run -p videowindow
//! ```

use kompoz::prelude::*;
use std::process::ExitCode;

fn main() -> ExitCode {
    App::new("KompozR Video Window").size(480.dp(), 720.dp()).run(videowindow::VideoWindowApp)
}
