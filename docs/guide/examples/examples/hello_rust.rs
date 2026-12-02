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
