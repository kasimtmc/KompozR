//! KompozR's Window Frame example: a window drawing its own frame and title bar where the desktop asks apps for one
//! (the Yurt desktop's sessions, or `KOMPOZ_OWN_FRAME=1`), the system's frame elsewhere. `FRAME_SYNTAX=kotlin` runs
//! the Kotlin form of the same window; `FRAME_TABBED=1` starts it with the content's own bar and its tabs.
//!
//! ```text
//! cargo run -p window-frame                                  (the system's frame, outside Yurt)
//! KOMPOZ_OWN_FRAME=1 cargo run -p window-frame               (its own frame, as in Yurt)
//! XDG_CURRENT_DESKTOP=Yurt FRAME_TABBED=1 cargo run -p window-frame
//! ```

use kompoz::prelude::*;
use std::process::ExitCode;
use window_frame::{ApplicationScopeKotlinFrameWindowExt, FrameWindow};

fn main() -> ExitCode {
    let kotlin = std::env::var("FRAME_SYNTAX").is_ok_and(|v| v == "kotlin");
    let tabbed = std::env::var("FRAME_TABBED").is_ok_and(|v| v == "1" || v == "true");
    application(kompozable_lambda!(move |app: &ApplicationScope| {
        if kotlin {
            app.KotlinFrameWindow(tabbed);
        } else {
            FrameWindow(app.clone(), tabbed);
        }
    }))
}
