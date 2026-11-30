//! KompozR's WebView: a browser as compose-webview-multiplatform's sample writes one, on the platform's engine; with
//! `KOMPOZ_WEBVIEW_CHECK=1` a check of that engine, logged, the app quitting after it (see lib.rs).
//!
//! ```text
//! cargo run -p webview
//! KOMPOZ_WEBVIEW_CHECK=1 cargo run -p webview
//! ```

use kompoz::prelude::*;
use std::process::ExitCode;

fn main() -> ExitCode {
    App::new("KompozR WebView").size(800.dp(), 600.dp()).run(webview::WebViewApp)
}
