//! (stage 21) "Open terminal here" on Windows ([`WindowsTerminal`]): Windows Terminal where it is installed
//! (`wt.exe -d <folder>`: on `PATH`, or the Store's alias in `%LOCALAPPDATA%\Microsoft\WindowsApps`), else the
//! console (`cmd.exe` in the folder, in a console of its own — which Windows 11 opens in Windows Terminal where the
//! user made it the default terminal).

use crate::{TerminalApp, TerminalBackend, TerminalError};
use std::path::{Path, PathBuf};

pub(crate) struct WindowsTerminal;

/// `wt.exe`'s file, if Windows Terminal is installed.
fn windows_terminal() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|d| d.join("wt.exe")).collect::<Vec<_>>())
        .unwrap_or_default();
    let alias = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\WindowsApps\wt.exe"));
    on_path.into_iter().chain(alias).find(|p| p.exists())
}

/// The console's: `%ComSpec%`, else `cmd.exe`.
fn console() -> String {
    std::env::var("ComSpec").ok().filter(|c| !c.is_empty()).unwrap_or_else(|| "cmd.exe".into())
}

impl TerminalBackend for WindowsTerminal {
    fn is_available(&self) -> bool {
        true
    }

    fn terminal(&self) -> Option<TerminalApp> {
        Some(match windows_terminal() {
            Some(wt) => TerminalApp { name: "Windows Terminal".into(), program: wt.to_string_lossy().into_owned() },
            None => TerminalApp { name: "Command Prompt".into(), program: console() },
        })
    }

    fn open(&self, directory: &Path) -> Result<(), TerminalError> {
        let dir = directory.to_string_lossy().into_owned();
        match windows_terminal() {
            Some(wt) => crate::spawn(&[wt.to_string_lossy().into_owned(), "-d".into(), dir], directory),
            None => crate::spawn(&[console()], directory),
        }
    }
}
