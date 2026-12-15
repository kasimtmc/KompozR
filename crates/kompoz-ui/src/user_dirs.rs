//! (stage 19) The user's own folders — pictures, videos, music, documents, downloads, the desktop — where the system
//! says they are, in the user's language (KompozR's own: Compose has none; Android's `Environment.DIRECTORY_*`, the
//! XDG user directories, Windows' Known Folders, macOS's `NSSearchPathDirectory` are its kind).
//!
//! ```text
//! val pictures: String? = userDirectory(UserDirectory.Pictures)   // ~/Resimler on a Turkish Linux desktop
//! ```
//!
//! Each platform as its system keeps them: on Linux the XDG user directories (`$XDG_CONFIG_HOME/user-dirs.dirs`,
//! which `xdg-user-dirs-update` writes in the session's language as the user's account is made: `~/Resimler`,
//! `~/Bilder`, `~/Pictures`), read here with no platform needed; Windows' Known Folders (where the user moved them
//! too: a OneDrive's); macOS's own (the same English names whatever the language: Finder only shows them
//! translated; a sandboxed app's are its container's); Android's shared storage (`Environment
//! .getExternalStoragePublicDirectory`: what an app reads with its media permissions). The web has none. A folder
//! the system doesn't name is none ([`user_directory`] gives `None`): Linux's when `user-dirs.dirs` doesn't have it
//! (the desktop then is `~/Desktop`, as GLib has it) or sets it to the home folder (the spec's way of turning one
//! off); the desktop, the templates and the public folder on Android; the templates on macOS.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// One of the user's folders.
///
/// Kotlin: `UserDirectory`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UserDirectory {
    /// The user's home folder (Android: none).
    Home,
    Desktop,
    Documents,
    Downloads,
    Music,
    Pictures,
    /// Videos (macOS's and Android's "Movies").
    Videos,
    /// New documents' templates (Linux, Windows).
    Templates,
    /// What the user shares with the others of the machine (Linux's "Public", Windows' `C:\Users\Public`, macOS's
    /// `~/Public`).
    Public,
}

impl UserDirectory {
    /// Every one of them, in this order.
    pub const ALL: [UserDirectory; 9] = [
        UserDirectory::Home,
        UserDirectory::Desktop,
        UserDirectory::Documents,
        UserDirectory::Downloads,
        UserDirectory::Music,
        UserDirectory::Pictures,
        UserDirectory::Videos,
        UserDirectory::Templates,
        UserDirectory::Public,
    ];

    /// Its key in `user-dirs.dirs` (`XDG_PICTURES_DIR`'s `PICTURES`); none for the home folder.
    pub fn xdg_name(self) -> Option<&'static str> {
        Some(match self {
            UserDirectory::Home => return None,
            UserDirectory::Desktop => "DESKTOP",
            UserDirectory::Documents => "DOCUMENTS",
            UserDirectory::Downloads => "DOWNLOAD",
            UserDirectory::Music => "MUSIC",
            UserDirectory::Pictures => "PICTURES",
            UserDirectory::Videos => "VIDEOS",
            UserDirectory::Templates => "TEMPLATES",
            UserDirectory::Public => "PUBLICSHARE",
        })
    }
}

/// A platform's user folders ([`set_user_dirs_backend`]); called from any thread.
pub trait UserDirsBackend: Send + Sync {
    /// Where `dir` is (none: the system doesn't name it).
    fn directory(&self, dir: UserDirectory) -> Option<PathBuf>;
}

static BACKEND: RwLock<Option<Arc<dyn UserDirsBackend>>> = RwLock::new(None);

/// The platform's user folders from now on (none: Linux's XDG ones read here, else there are none); the platform
/// sets them as it starts, a test may set its own.
pub fn set_user_dirs_backend(backend: Option<Arc<dyn UserDirsBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// Where the user's `dir` folder is, as the system says (module docs); none where it names none. Read anew each
/// time (the user may move them).
///
/// Kotlin: `userDirectory(dir: UserDirectory): String?`
pub fn user_directory(dir: UserDirectory) -> Option<String> {
    user_directory_path(dir).map(|p| p.to_string_lossy().into_owned())
}

/// [`user_directory`] as a path (one that isn't UTF-8 kept as it is).
///
/// Kotlin: `userDirectoryPath(dir: UserDirectory)`
pub fn user_directory_path(dir: UserDirectory) -> Option<PathBuf> {
    let backend = BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(b) = backend {
        return b.directory(dir);
    }
    default_directory(dir)
}

/// Without a platform's: Linux's XDG folders, read from the user's files (a test rule's thread, a tool's).
#[cfg(all(target_os = "linux", not(target_os = "android")))]
fn default_directory(dir: UserDirectory) -> Option<PathBuf> {
    XdgUserDirs::from_env().directory(dir)
}

#[cfg(not(all(target_os = "linux", not(target_os = "android"))))]
fn default_directory(_: UserDirectory) -> Option<PathBuf> {
    None
}

/// The XDG user directories (freedesktop.org's xdg-user-dirs): `$XDG_CONFIG_HOME/user-dirs.dirs` (else
/// `~/.config/user-dirs.dirs`) read as the spec says — `XDG_<NAME>_DIR="$HOME/<path>"` or an absolute path, one a
/// line, `#` comments —, for Linux's platform and for any reader of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XdgUserDirs {
    home: PathBuf,
    /// The file's entries: name, path.
    entries: Vec<(String, PathBuf)>,
}

impl XdgUserDirs {
    /// The user's, as `$HOME` and `$XDG_CONFIG_HOME` say.
    pub fn from_env() -> XdgUserDirs {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        let text = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
        XdgUserDirs::parse(&home, &text)
    }

    /// `text` (a `user-dirs.dirs`) read for the user whose home is `home`.
    pub fn parse(home: &Path, text: &str) -> XdgUserDirs {
        let mut entries = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let Some(name) = key.trim().strip_prefix("XDG_").and_then(|k| k.strip_suffix("_DIR")) else { continue };
            let value = value.trim();
            let Some(quoted) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else { continue };
            let unescaped = unescape(quoted);
            let path = if let Some(rest) = unescaped.strip_prefix("$HOME") {
                match rest.strip_prefix('/') {
                    Some(rest) => home.join(rest),
                    None if rest.is_empty() => home.to_path_buf(),
                    None => continue,
                }
            } else if unescaped.starts_with('/') {
                PathBuf::from(unescaped)
            } else {
                continue; // (the spec takes only these two)
            };
            entries.retain(|(n, _): &(String, PathBuf)| n != name);
            entries.push((name.to_string(), path));
        }
        XdgUserDirs { home: home.to_path_buf(), entries }
    }

    /// Where `dir` is: the file's entry (none if it is the home folder: turned off), else the desktop's default
    /// (`~/Desktop`, GLib's), none for the others.
    pub fn directory(&self, dir: UserDirectory) -> Option<PathBuf> {
        let Some(name) = dir.xdg_name() else { return Some(self.home.clone()) };
        let home = self.home.components().collect::<PathBuf>();
        match self.entries.iter().find(|(n, _)| n == name) {
            Some((_, path)) if path.components().collect::<PathBuf>() == home => None,
            Some((_, path)) => Some(path.clone()),
            None if dir == UserDirectory::Desktop => Some(self.home.join("Desktop")),
            None => None,
        }
    }
}

/// A shell-quoted value's `\"`, `\\`, `\$` and `` \` `` unescaped (what xdg-user-dirs writes).
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_turkish_desktops_user_dirs_are_read_as_the_spec_says() {
        let text = "# This file is written by xdg-user-dirs-update\n\
                    XDG_DESKTOP_DIR=\"$HOME/Masaüstü\"\n\
                    XDG_DOWNLOAD_DIR=\"$HOME/İndirilenler\"\n\
                    XDG_TEMPLATES_DIR=\"$HOME/\"\n\
                    XDG_PUBLICSHARE_DIR=\"/srv/ortak\"\n\
                    XDG_DOCUMENTS_DIR=\"$HOME/Belgeler\"\n\
                    XDG_MUSIC_DIR=\"$HOME/M\\\"üzik\"\n\
                    XDG_PICTURES_DIR=\"$HOME/Resimler\"\n\
                    XDG_VIDEOS_DIR=relative/not/taken\n\
                    XDG_PICTURES_DIR=\"$HOME/Görseller\"\n";
        let dirs = XdgUserDirs::parse(Path::new("/home/ayse"), text);
        let at = |d| dirs.directory(d).map(|p| p.display().to_string());
        assert_eq!(at(UserDirectory::Home).as_deref(), Some("/home/ayse"));
        assert_eq!(at(UserDirectory::Desktop).as_deref(), Some("/home/ayse/Masaüstü"));
        assert_eq!(at(UserDirectory::Downloads).as_deref(), Some("/home/ayse/İndirilenler"));
        assert_eq!(at(UserDirectory::Documents).as_deref(), Some("/home/ayse/Belgeler"));
        assert_eq!(at(UserDirectory::Music).as_deref(), Some("/home/ayse/M\"üzik"));
        assert_eq!(at(UserDirectory::Pictures).as_deref(), Some("/home/ayse/Görseller"), "the last line wins");
        assert_eq!(at(UserDirectory::Public).as_deref(), Some("/srv/ortak"));
        assert_eq!(at(UserDirectory::Templates), None, "set to the home folder: turned off");
        assert_eq!(at(UserDirectory::Videos), None, "not an absolute path nor $HOME's");
        let none = XdgUserDirs::parse(Path::new("/home/ayse"), "");
        assert_eq!(none.directory(UserDirectory::Desktop), Some(PathBuf::from("/home/ayse/Desktop")));
        assert_eq!(none.directory(UserDirectory::Pictures), None);
    }
}
