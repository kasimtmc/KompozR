//! KompozR's FileKit: Notes on the platform's file dialogs; with `KOMPOZ_FILEKIT_CHECK=1` a check of those dialogs,
//! driven from outside, logged, the app quitting after it (see lib.rs).
//!
//! ```text
//! cargo run -p filekit
//! ```

use kompoz::prelude::*;
use std::process::ExitCode;

fn main() -> ExitCode {
    App::new("KompozR FileKit").size(720.dp(), 520.dp()).run(filekit::FileKitApp)
}
