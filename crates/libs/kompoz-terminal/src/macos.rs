//! (stage 21) "Open terminal here" on macOS ([`AppleTerminal`]): Terminal.app opened on the folder
//! (`open -a Terminal <folder>`: a new window in it, as the Finder's "New Terminal at Folder" does). macOS has no
//! setting of a default terminal: another terminal app isn't looked for.

use crate::{TerminalBackend, TerminalError};
use std::path::Path;

pub(crate) struct AppleTerminal;

impl TerminalBackend for AppleTerminal {
    fn is_available(&self) -> bool {
        true
    }

    fn terminal(&self) -> Option<crate::TerminalApp> {
        Some(crate::TerminalApp { name: "Terminal".into(), program: "/usr/bin/open".into() })
    }

    fn open(&self, directory: &Path) -> Result<(), TerminalError> {
        let dir = directory.to_string_lossy().into_owned();
        crate::spawn(&["/usr/bin/open".into(), "-a".into(), "Terminal".into(), dir], directory)
    }
}
