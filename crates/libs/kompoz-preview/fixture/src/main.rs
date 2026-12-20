//! The fixture's program: its swatch in a window; `KOMPOZ_PREVIEW=<name>` (and kompoz-lsp's renders) show its
//! previews instead, as any KompozR app's do (kompoz-preview linked: its entry hook).

use kompoz_platform::App;
use std::process::ExitCode;

kompoz_platform::link_libraries!(kompoz_preview);

fn main() -> ExitCode {
    App::new("Previews").run(kompoz_preview_fixture::Swatch)
}
