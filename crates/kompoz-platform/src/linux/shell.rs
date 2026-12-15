//! (stage 19) Linux's file manager and handlers with their answer (kompoz-ui's [`ShellBackend`]): a file shown in its
//! folder, selected, by the file manager's D-Bus interface (`org.freedesktop.FileManager1.ShowItems`, which Dolphin,
//! Nautilus, Nemo, Thunar, Caja, PCManFM and others serve: activated by the bus if it isn't running), else its
//! folder opened (`xdg-open`, unselected); a link or a file opened by `xdg-open` (inside a Flatpak, its own
//! `xdg-open` asks the desktop portal's OpenURI), its exit telling whether something opened it (xdg-utils' codes: 3
//! no tool for it, 4 the opener failed). Each on a thread of its own: the UI thread never waits for another app.

use super::dbus::{Connection, Type, Value};
use kompoz_ui::shell::{ShellAnswer, ShellBackend, ShellError};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

const FILE_MANAGER: &str = "org.freedesktop.FileManager1";
const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";
/// How long the file manager may take (the bus may start it).
const TIMEOUT: Duration = Duration::from_secs(25);

/// The desktop's file manager on a bus (the session's, or a test's), and the opener (`xdg-open`, or a test's).
#[derive(Clone, Debug)]
pub struct DesktopShell {
    address: Option<String>,
    opener: Vec<String>,
}

impl DesktopShell {
    /// The session bus's file manager, `xdg-open`.
    pub fn session() -> DesktopShell {
        DesktopShell { address: None, opener: vec!["xdg-open".into()] }
    }

    /// The file manager on the bus at `address`, `opener` (a command: what it opens is its last argument).
    pub fn at(address: impl Into<String>, opener: &[&str]) -> DesktopShell {
        DesktopShell { address: Some(address.into()), opener: opener.iter().map(|s| s.to_string()).collect() }
    }

    fn bus(&self) -> Result<Connection, String> {
        let bus = match &self.address {
            Some(a) => Connection::open(a),
            None => Connection::session(),
        };
        bus.map_err(|e| e.to_string())
    }

    /// `paths` shown selected by the file manager (blocking), else the folder of the first opened.
    pub fn show_items(&self, paths: &[PathBuf]) -> Result<(), ShellError> {
        let uris: Vec<Value> =
            paths.iter().map(|p| Value::str(kompoz_ui::clipboard::file_uri(&p.to_string_lossy()))).collect();
        let asked = self.bus().and_then(|mut bus| {
            bus.call_method(
                FILE_MANAGER,
                FILE_MANAGER_PATH,
                FILE_MANAGER,
                "ShowItems",
                vec![Value::array(Type::String, uris), Value::str(startup_id())],
                TIMEOUT,
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        });
        match asked {
            Ok(()) => Ok(()),
            Err(why) => {
                // (no file manager serves it: its folder, unselected)
                let folder = paths.first().and_then(|p| p.parent()).unwrap_or(Path::new("/"));
                self.open(&folder.to_string_lossy()).map_err(|e| match e {
                    ShellError::NoHandler(more) => ShellError::NoHandler(format!("{why}; {more}")),
                    other => other,
                })
            }
        }
    }

    /// `uri` opened by the opener (blocking until it ends): whether it did.
    pub fn open(&self, uri: &str) -> Result<(), ShellError> {
        let Some((program, args)) = self.opener.split_first() else { return Err(ShellError::Unsupported) };
        let status = Command::new(program)
            .args(args)
            .arg(uri)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(match s.code() {
                Some(2) => ShellError::NotFound(PathBuf::from(uri)),
                Some(3) => ShellError::NoHandler(format!("{program}: no tool opens {uri}")),
                Some(4) => ShellError::NoHandler(format!("{program} couldn't open {uri}")),
                code => ShellError::Failed(format!("{program} ended with {code:?}")),
            }),
            Err(e) => Err(ShellError::NoHandler(format!("{program}: {e}"))),
        }
    }
}

/// The activation token the app was started with (`XDG_ACTIVATION_TOKEN`, `DESKTOP_STARTUP_ID`), so the file
/// manager's window may come to the front; empty without one.
fn startup_id() -> String {
    std::env::var("XDG_ACTIVATION_TOKEN").or_else(|_| std::env::var("DESKTOP_STARTUP_ID")).unwrap_or_default()
}

/// Runs `work` on a thread of its own, its result the answer.
fn answered(answer: ShellAnswer, work: impl FnOnce() -> Result<(), ShellError> + Send + 'static) {
    let spawned = std::thread::Builder::new().name("kompoz-shell".into()).spawn(move || answer.give(work()));
    if let Err(e) = spawned {
        eprintln!("kompoz: shell: no thread: {e}");
    }
}

impl ShellBackend for DesktopShell {
    fn show_in_folder(&self, paths: &[PathBuf], answer: ShellAnswer) {
        let (shell, paths) = (self.clone(), paths.to_vec());
        answered(answer, move || shell.show_items(&paths));
    }

    fn open(&self, uri: &str, answer: ShellAnswer) {
        let (shell, uri) = (self.clone(), uri.to_string());
        answered(answer, move || DesktopShell::open(&shell, &uri));
    }
}

/// Sets the desktop's services of the platform (on the UI thread): the file manager and handlers, folder watching
/// (inotify); the user's folders are XDG's, read by kompoz-ui itself.
pub fn install() {
    kompoz_ui::shell::set_shell_backend(Some(Rc::new(DesktopShell::session())));
    crate::unix::folder_watch::install();
}
