//! KompozR's Layer Panel: a panel along an edge of the screen that keeps the other windows out of its way, and a
//! launcher in the middle (Escape closes it). The environment sets the layer (README.md); `LAYER_SYNTAX=kotlin` runs
//! the Kotlin form of the same windows.
//!
//! ```text
//! cargo run -p layer-panel
//! LAYER_ANCHOR=bottom LAYER_RESERVE=0 LAYER_LEVEL=overlay cargo run -p layer-panel
//! ```

use kompoz::prelude::*;
use layer_panel::{ApplicationScopeKotlinShellExt, Config, Shell};
use std::process::ExitCode;

fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("layer-panel: {message}");
            return ExitCode::from(2);
        }
    };
    let kotlin = std::env::var("LAYER_SYNTAX").is_ok_and(|v| v == "kotlin");
    application(kompozable_lambda!(move |app: &ApplicationScope| {
        if kotlin {
            app.KotlinShell(config.layer, config.transparent, config.corner, config.shadow, config.label());
        } else {
            Shell(app.clone(), config.layer, config.transparent, config.corner, config.shadow, config.label());
        }
    }))
}
