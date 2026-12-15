//! (stage 19) The web's shell for kompoz-ui: a link opened in a new tab (`window.open`), its answer whether the
//! browser opened it (a blocked pop-up: `Failed`; a page opens links in the turn of a press, or within the moment the
//! browser gives after it). A page has no file manager and no user folders: `show_in_folder` answers `Unsupported`,
//! as folders watched do (no backend).

use super::sys;
use kompoz_ui::shell::{ShellAnswer, ShellBackend, ShellError};
use std::path::PathBuf;
use std::rc::Rc;

/// `window.open`.
struct Tabs;

impl ShellBackend for Tabs {
    fn show_in_folder(&self, _: &[PathBuf], answer: ShellAnswer) {
        answer.give(Err(ShellError::Unsupported));
    }

    fn open(&self, uri: &str, answer: ShellAnswer) {
        answer.give(if sys::open_uri(uri) {
            Ok(())
        } else {
            Err(ShellError::Failed(format!("the browser didn't open {uri} (a pop-up blocked?)")))
        });
    }
}

/// Sets the web's shell (as the page starts).
pub fn install() {
    kompoz_ui::shell::set_shell_backend(Some(Rc::new(Tabs)));
}
