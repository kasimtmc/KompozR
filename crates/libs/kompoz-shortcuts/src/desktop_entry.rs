//! (Linux) Shortcuts as desktop entries on the user's Desktop ([`DesktopShortcuts`]): `<app id>.<id>.desktop`, as
//! the Desktop Entry Specification writes an application's — `Exec` the app's program and the link (each argument
//! quoted as the specification says, `%` doubled), `Icon` the PNG given or the app's icon name, `Name` and `Comment`
//! the labels — written into a file of its own beside it and renamed over it, executable (what the desktops ask of
//! a launcher there). Plain Rust: compiled and tested on every host.

use crate::{ShortcutError, ShortcutInfo, ShortcutsBackend};
use std::path::{Path, PathBuf};

/// An `Exec` argument as the Desktop Entry Specification quotes it: as it is where it has none of the reserved
/// characters, else in double quotes with `"`, `` ` ``, `$` and `\` escaped; `%` doubled either way (a field code
/// otherwise).
pub fn exec_argument(arg: &str) -> String {
    let arg = arg.replace('%', "%%");
    const RESERVED: &[char] =
        &[' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')', '`'];
    if !arg.is_empty() && !arg.contains(RESERVED) {
        return arg;
    }
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}

/// A value of a desktop entry's key (a `string` or `localestring`): its line breaks, tabs and `\` escaped.
fn value(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('\r', "\\r")
}

/// The desktop entries of the app's shortcuts in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopShortcuts {
    /// Where they are (the user's Desktop).
    pub dir: PathBuf,
    /// The app's id (each file's name's first part).
    pub app_id: String,
    /// What starts the app: its program and the arguments before the link (`flatpak run <id>` in a Flatpak).
    pub program: Vec<String>,
    /// The icon's name without an icon of its own (the app's, as its desktop entry names it).
    pub icon_name: String,
}

impl DesktopShortcuts {
    /// The user's: the Desktop folder (XDG's user-dirs.dirs), the app's id, its program as it runs — a Flatpak's
    /// `flatpak run <id>`, an AppImage's file (`$APPIMAGE`), else the program itself. None without a Desktop folder.
    pub fn session() -> Option<DesktopShortcuts> {
        let dir = kompoz_ui::user_dirs::user_directory_path(kompoz_ui::user_dirs::UserDirectory::Desktop)?;
        let app_id = kompoz_platform_sys::system::app_id();
        let program = if let Some(id) = std::env::var_os("FLATPAK_ID").filter(|i| !i.is_empty()) {
            vec!["flatpak".into(), "run".into(), id.to_string_lossy().into_owned()]
        } else if let Some(image) = std::env::var_os("APPIMAGE").filter(|i| !i.is_empty()) {
            vec![image.to_string_lossy().into_owned()]
        } else {
            vec![std::env::current_exe().ok()?.to_string_lossy().into_owned()]
        };
        Some(DesktopShortcuts { dir, icon_name: app_id.clone(), app_id, program })
    }

    /// The file of the shortcut `id`.
    pub fn path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{}.{id}.desktop", self.app_id))
    }

    /// The desktop entry of `shortcut`.
    pub fn entry(&self, shortcut: &ShortcutInfo) -> String {
        let exec: Vec<String> =
            self.program.iter().map(String::as_str).chain([shortcut.link.as_str()]).map(exec_argument).collect();
        let icon = shortcut.icon.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or(self.icon_name.clone());
        let mut entry = String::from("[Desktop Entry]\nType=Application\nVersion=1.5\n");
        entry.push_str(&format!("Name={}\n", value(&shortcut.short_label)));
        if let Some(long) = &shortcut.long_label {
            entry.push_str(&format!("Comment={}\n", value(long)));
        }
        entry.push_str(&format!("Exec={}\n", value(&exec.join(" "))));
        entry.push_str(&format!("Icon={}\nTerminal=false\n", value(&icon)));
        // (the app's windows are the app's own: the desktop groups them under its entry)
        entry.push_str(&format!("StartupWMClass={}\n", value(&self.app_id)));
        entry.push_str(&format!("X-KompozR-Shortcut={}\n", value(&shortcut.id)));
        entry
    }
}

/// `text` written to `to` through a file of its own beside it, executable, renamed over it.
fn write_executable(to: &Path, text: &str) -> Result<(), ShortcutError> {
    let failed = |e: std::io::Error| ShortcutError::Failed(format!("{}: {e}", to.display()));
    let part = to.with_extension(format!("desktop.{}.part", std::process::id()));
    let written = std::fs::write(&part, text).and_then(|_| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&part, to)
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return Err(failed(e));
    }
    Ok(())
}

impl ShortcutsBackend for DesktopShortcuts {
    fn is_supported(&self) -> bool {
        self.dir.is_dir()
    }

    fn request_pin(&self, shortcut: &ShortcutInfo) -> Result<(), ShortcutError> {
        if !self.dir.is_dir() {
            return Err(ShortcutError::Unsupported);
        }
        write_executable(&self.path_of(&shortcut.id), &self.entry(shortcut))
    }

    fn remove(&self, id: &str) -> Result<(), ShortcutError> {
        match std::fs::remove_file(self.path_of(id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(ShortcutError::NotFound(id.to_string())),
            Err(e) => Err(ShortcutError::Failed(e.to_string())),
        }
    }
}
