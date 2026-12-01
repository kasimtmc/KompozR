//! The fixture's program: its swatch in a window; `KOMPOZ_PREVIEW=<name>` (and kompoz-lsp's renders) show its
//! previews instead, as any KompozR app's do.

use kompoz_platform::App;
use std::process::ExitCode;

fn main() -> ExitCode {
    App::new("Previews").run(kompoz_preview_fixture::Swatch)
}
