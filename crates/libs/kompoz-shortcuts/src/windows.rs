//! (Windows) Shortcuts as shell links on the user's Desktop ([`DesktopLinks`]): `<label>.lnk` (the characters a
//! file's name can't have left out), its target the app's program, its arguments the link (quoted as Windows'
//! command lines are), its icon the `.ico` given or the program's, its description the long label; made by
//! kompoz-file-links' `create_shortcut` (IShellLinkW and IPersistFile).

use crate::{ShortcutError, ShortcutInfo, ShortcutsBackend};
use kompoz_file_links::{LinkError, Shortcut, ShortcutIcon, create_shortcut};
use std::path::{Path, PathBuf};

fn failed(e: LinkError) -> ShortcutError {
    ShortcutError::Failed(e.to_string())
}

/// A label as a file's name: the characters Windows' names can't have, and those at its end it drops, left out.
fn file_name(label: &str) -> String {
    let name: String = label
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control())
        .collect();
    let name = name.trim_end_matches(['.', ' ']).trim();
    if name.is_empty() { "Shortcut".to_string() } else { name.to_string() }
}

/// An argument as Windows' command lines quote it (CommandLineToArgvW's rules).
fn quoted(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// The shell links of the app's shortcuts on the user's Desktop.
pub(crate) struct DesktopLinks;

impl DesktopLinks {
    fn desktop() -> Option<PathBuf> {
        kompoz_ui::user_dirs::user_directory_path(kompoz_ui::user_dirs::UserDirectory::Desktop)
    }

    /// Which link is which shortcut's: its name is its label's, so the ids are kept beside the app's settings
    /// (`%APPDATA%\<app id>\kompoz-shortcuts.txt`: an id and its link's name a line).
    fn index() -> Option<PathBuf> {
        let roaming = std::env::var_os("APPDATA").filter(|a| !a.is_empty())?;
        Some(PathBuf::from(roaming).join(kompoz_platform_sys::system::app_id()).join("kompoz-shortcuts.txt"))
    }

    fn read_index() -> Vec<(String, String)> {
        let Some(index) = Self::index() else { return Vec::new() };
        let text = std::fs::read_to_string(index).unwrap_or_default();
        text.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    fn write_index(entries: &[(String, String)]) {
        let Some(index) = Self::index() else { return };
        if let Some(dir) = index.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text: String = entries.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect();
        let _ = std::fs::write(index, text);
    }

    fn save(at: &Path, shortcut: &ShortcutInfo) -> Result<(), ShortcutError> {
        let program = std::env::current_exe().map_err(|e| ShortcutError::Failed(e.to_string()))?;
        let mut link = Shortcut::new(&program)
            .with_arguments(quoted(&shortcut.link))
            .with_description(shortcut.long_label.as_deref().unwrap_or(&shortcut.short_label));
        if let Some(icon) = &shortcut.icon {
            link = link.with_icon(ShortcutIcon(icon, 0));
        }
        create_shortcut(at, &link).map_err(failed)
    }
}

impl ShortcutsBackend for DesktopLinks {
    fn is_supported(&self) -> bool {
        Self::desktop().is_some_and(|d| d.is_dir())
    }

    fn request_pin(&self, shortcut: &ShortcutInfo) -> Result<(), ShortcutError> {
        let desktop = Self::desktop().ok_or(ShortcutError::Unsupported)?;
        let mut index = Self::read_index();
        let name = format!("{}.lnk", file_name(&shortcut.short_label));
        // (the same id's link of another label taken away: it is replaced)
        if let Some((_, old)) = index.iter().find(|(id, _)| *id == shortcut.id)
            && *old != name
        {
            let _ = std::fs::remove_file(desktop.join(old));
        }
        Self::save(&desktop.join(&name), shortcut)?;
        index.retain(|(id, _)| *id != shortcut.id);
        index.push((shortcut.id.clone(), name));
        Self::write_index(&index);
        Ok(())
    }

    fn remove(&self, id: &str) -> Result<(), ShortcutError> {
        let desktop = Self::desktop().ok_or(ShortcutError::Unsupported)?;
        let mut index = Self::read_index();
        let Some((_, name)) = index.iter().find(|(i, _)| i == id).cloned() else {
            return Err(ShortcutError::NotFound(id.to_string()));
        };
        index.retain(|(i, _)| i != id);
        Self::write_index(&index);
        match std::fs::remove_file(desktop.join(name)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(ShortcutError::NotFound(id.to_string())),
            Err(e) => Err(ShortcutError::Failed(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_arguments() {
        assert_eq!(file_name("Downloads: mine?"), "Downloads mine");
        assert_eq!(file_name("..."), "Shortcut");
        assert_eq!(quoted("raf://folder/Downloads"), "raf://folder/Downloads");
        assert_eq!(quoted("raf://folder/My Files"), "\"raf://folder/My Files\"");
        assert_eq!(quoted("a\"b"), "\"a\\\"b\"");
    }
}
