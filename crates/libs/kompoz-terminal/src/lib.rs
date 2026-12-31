//! KompozR's "open terminal here", a KompozR library (stage 21; Raf's request): the user's terminal opened in a
//! folder ([`open_terminal`]), which one that is ([`default_terminal`]: "Open in Konsole"), and whether this platform
//! has one at all ([`is_terminal_available`]), so that a file manager shows or hides its menu item.
//!
//! ```text
//! if (isTerminalAvailable()) {
//!     DropdownMenuItem({ Text("Open ${defaultTerminal()?.name ?: "terminal"} here") }, onClick = { openTerminal(folder) })
//! }
//! ```
//!
//! What a platform does is its [`TerminalBackend`] (the process's: [`set_terminal_backend`]), this library's own
//! backends, set by its installer as the platform starts:
//! - **Linux** ([`linux`]): the first of `xdg-terminal-exec` (the freedesktop proposal's default terminal, given
//!   `--dir=`), `$TERMINAL`, the desktop's own default — KDE's `kdeglobals` (`[General] TerminalApplication`, else
//!   Konsole), GNOME's, Cinnamon's and MATE's settings (`org.gnome.desktop.default-applications.terminal`'s `exec`
//!   and theirs, else GNOME's own terminals), COSMIC's shortcuts' `Terminal` system action (else COSMIC's terminal),
//!   Xfce's `helpers.rc` (`TerminalEmulator`) —, Debian's `x-terminal-emulator`; none of them: an error
//!   ([`TerminalError::NoTerminal`]). The terminal starts in the folder (its working directory, and the flag a known
//!   terminal takes for it: Konsole's `--workdir`, GNOME Terminal's `--working-directory=` …).
//! - **Windows**: Windows Terminal (`wt.exe -d <folder>`), else the console (`cmd.exe` in a console of its own).
//! - **macOS**: Terminal.app (`open -a Terminal <folder>`).
//! - Android, the web and the headless platform have none ([`TerminalError::Unsupported`]). A test sets a backend
//!   of its own.
//!
//! The terminal is started on its own (its process group; the app's activation token not handed on) and its end
//! waited for on a thread of its own: the app neither waits for it nor leaves it a zombie.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` links it (`kompoz::terminal`, feature `terminal`); an app on
//! the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_terminal);`.

#![deny(unsafe_code)]

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

// (stage 21) The library's installer: the platform's backend set as a platform starts; none on Android, the web and
// the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => {
            set_terminal_backend(Some(Arc::new(linux::DesktopTerminal::session())))
        }
        #[cfg(windows)]
        PlatformKind::Windows => set_terminal_backend(Some(Arc::new(windows::WindowsTerminal))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_terminal_backend(Some(Arc::new(macos::AppleTerminal))),
        _ => {}
    }
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-terminal").on_start(start));

/// A terminal app: what [`open_terminal`] opens.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct TerminalApp {
    /// Its name as the user knows it (`Konsole`, `GNOME Terminal`, `Windows Terminal`, `Terminal`).
    pub name: String,
    /// The program started (`konsole`, `/usr/bin/ptyxis`, `wt.exe`, `open`).
    pub program: String,
}

/// Why no terminal was opened.
///
/// Kotlin: `TerminalError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TerminalError {
    /// This platform has none ([`is_terminal_available`] says so), or no backend was set.
    Unsupported,
    /// The folder isn't there (or isn't a folder).
    NotFound(PathBuf),
    /// No terminal was found (Linux: none of the places the module docs list names one that is installed).
    NoTerminal,
    /// It couldn't be started, in the system's words.
    Failed(String),
}

impl fmt::Display for TerminalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TerminalError::Unsupported => f.write_str("no terminal on this platform"),
            TerminalError::NotFound(p) => write!(f, "{} isn't a folder", p.display()),
            TerminalError::NoTerminal => f.write_str("no terminal was found"),
            TerminalError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for TerminalError {}

/// A platform's terminal ([`set_terminal_backend`]): asked on the caller's thread (quickly: it starts the terminal
/// and doesn't wait for it).
pub trait TerminalBackend: Send + Sync {
    /// Whether it has terminals at all (quickly: the platform, not a search).
    fn is_available(&self) -> bool;

    /// The terminal [`open`](Self::open) would start, if one is found.
    fn terminal(&self) -> Option<TerminalApp>;

    /// The terminal started in `directory` (there, absolute, a folder).
    fn open(&self, directory: &Path) -> Result<(), TerminalError>;
}

static BACKEND: RwLock<Option<Arc<dyn TerminalBackend>>> = RwLock::new(None);

/// The platform's terminal from now on (set as it starts; a test's; none: there is none).
pub fn set_terminal_backend(backend: Option<Arc<dyn TerminalBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's terminal, if it has one.
pub fn terminal_backend() -> Option<Arc<dyn TerminalBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether this platform opens terminals (module docs): what an app shows its "Open terminal here" by. Linux,
/// Windows and macOS do (where no terminal is installed, [`open_terminal`] says so); Android, the web and the
/// headless platform don't.
///
/// Kotlin: `isTerminalAvailable(): Boolean`
pub fn is_terminal_available() -> bool {
    terminal_backend().is_some_and(|b| b.is_available())
}

/// The terminal [`open_terminal`] would open (its name for a menu: "Open in Konsole"), if one is found.
///
/// Kotlin: `defaultTerminal(): TerminalApp?`
pub fn default_terminal() -> Option<TerminalApp> {
    terminal_backend().filter(|b| b.is_available())?.terminal()
}

/// Opens the user's terminal in the folder `directory` ("open terminal here"); it runs on its own, the app doesn't
/// wait for it. A folder that isn't there is [`TerminalError::NotFound`].
///
/// ```text
/// openTerminal("/home/me/Projects").onFailure { status = "No terminal: $it" }
/// ```
///
/// Kotlin: `openTerminal(directory: String): Result<Unit>`
pub fn open_terminal(directory: impl AsRef<Path>) -> Result<(), TerminalError> {
    let directory = directory.as_ref();
    let full = std::path::absolute(directory).unwrap_or_else(|_| directory.to_path_buf());
    if !full.is_dir() {
        return Err(TerminalError::NotFound(full));
    }
    let backend = terminal_backend().filter(|b| b.is_available()).ok_or(TerminalError::Unsupported)?;
    backend.open(&full)
}

/// `command` started on its own in `directory` (its process group where the platform has them; the app's activation
/// token not handed on: it is the app's), its end waited for on a thread of its own.
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn spawn(command: &[String], directory: &Path) -> Result<(), TerminalError> {
    use std::process::{Command, Stdio};
    let Some((program, args)) = command.split_first() else {
        return Err(TerminalError::Failed("an empty command".into()));
    };
    let mut c = Command::new(program);
    c.args(args)
        .current_dir(directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("XDG_ACTIVATION_TOKEN")
        .env_remove("DESKTOP_STARTUP_ID");
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    #[cfg(windows)]
    {
        // (CREATE_NEW_CONSOLE: the console's own window, not the app's)
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0000_0010);
    }
    let mut child = c.spawn().map_err(|e| TerminalError::Failed(format!("{program}: {e}")))?;
    let _ = std::thread::Builder::new().name("kompoz-terminal-child".into()).spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    #[derive(Default)]
    struct Fake {
        opened: Mutex<Vec<PathBuf>>,
    }

    impl TerminalBackend for Fake {
        fn is_available(&self) -> bool {
            true
        }
        fn terminal(&self) -> Option<TerminalApp> {
            Some(TerminalApp { name: "Konsole".into(), program: "konsole".into() })
        }
        fn open(&self, directory: &Path) -> Result<(), TerminalError> {
            self.opened.lock().unwrap().push(directory.to_path_buf());
            Ok(())
        }
    }

    /// A folder opened absolute; one that isn't there, or a file, refused before the backend is asked; no backend:
    /// none available.
    #[test]
    fn folders_are_opened_and_checked() {
        let _serial = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_terminal_backend(None);
        assert!(!is_terminal_available());
        assert_eq!(default_terminal(), None);
        assert_eq!(open_terminal(std::env::temp_dir()), Err(TerminalError::Unsupported));
        let fake = Arc::new(Fake::default());
        set_terminal_backend(Some(fake.clone()));
        assert!(is_terminal_available());
        assert_eq!(default_terminal().map(|t| t.name), Some("Konsole".to_string()));
        let dir = std::env::temp_dir();
        open_terminal(&dir).unwrap();
        let missing = dir.join("kompoz-terminal-no-such-folder");
        assert_eq!(open_terminal(&missing), Err(TerminalError::NotFound(missing)));
        let file = dir.join(format!("kompoz-terminal-{}.txt", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        assert!(matches!(open_terminal(&file), Err(TerminalError::NotFound(_))));
        let _ = std::fs::remove_file(&file);
        assert_eq!(*fake.opened.lock().unwrap(), [std::path::absolute(&dir).unwrap()]);
        set_terminal_backend(None);
    }
}
