// src/main.rs of an app whose UI is in Kotlin's syntax: the .kt file is translated where it is read.

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz_file!("kt/getting_started/app.kt");

fn main() -> ExitCode {
    // (its id is Cargo.toml's [package.metadata.kompoz] one: the one its packages have)
    App::new("Hello").id(kompoz::app_id!()).size(480.dp(), 640.dp()).run(App)
}
