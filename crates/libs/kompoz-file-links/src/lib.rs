//! KompozR's file links, a KompozR library (stage 21; Raf's request): symbolic links made and read on every platform,
//! Windows' folder junctions, and Windows' `.lnk` shortcuts made and read, the same API everywhere with a query of
//! what this platform can make ([`is_link_available`]) so that a file manager shows or hides its "Make link" items.
//!
//! ```text
//! if (isLinkAvailable(LinkFeature.SymbolicLink)) {
//!     createSymbolicLink("/home/me/Desktop/Report", "/home/me/Documents/report.pdf").getOrThrow()
//! }
//! val shortcut = readShortcut("C:\\Users\\me\\Desktop\\Notes.lnk").getOrNull()   // its target, arguments, icon…
//! ```
//!
//! What each platform does:
//! - **Linux, macOS, Android**: symbolic links (`symlink(2)`, `readlink(2)`); on Android in the app's own storage
//!   (the shared storage's file system has none). Junctions and `.lnk` shortcuts are Windows' own:
//!   [`LinkError::Unsupported`].
//! - **Windows**: symbolic links through `CreateSymbolicLinkW` with `SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE`
//!   (a folder's link made as one: `SYMBOLIC_LINK_FLAG_DIRECTORY`, by what its target is), which needs Developer Mode
//!   (Settings, "For developers") or the administrator's right to make them (`SeCreateSymbolicLinkPrivilege`):
//!   without either the error is [`LinkError::NeedsDeveloperMode`], and [`is_link_available`] says beforehand.
//!   Junctions (a folder's mount point: no rights needed, local folders only, an absolute target) through a reparse
//!   point set with `FSCTL_SET_REPARSE_POINT`. Shortcuts through the shell's `IShellLinkW` and `IPersistFile`.
//! - The web has no files: [`LinkError::Unsupported`] for everything.
//!
//! The calls are quick file system calls, made where they are called (no thread of their own).
//!
//! (stage 21) A KompozR library with no installer: the umbrella `kompoz` has it as `kompoz::file_links` (feature
//! `file-links`); an app on the crates directly depends on `kompoz-file-links`. See docs/limits.md.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// What [`is_link_available`] is asked about.
///
/// Kotlin: `LinkFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LinkFeature {
    /// Symbolic links made: [`create_symbolic_link`] (read everywhere: [`read_link`]).
    SymbolicLink,
    /// Windows' folder junctions made: [`create_junction`].
    Junction,
    /// Windows' `.lnk` shortcuts made and read: [`create_shortcut`], [`read_shortcut`].
    Shortcut,
}

/// What a path is, as a link: [`link_kind`].
///
/// Kotlin: `LinkKind`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LinkKind {
    /// A symbolic link (to a file or a folder, there or not).
    SymbolicLink,
    /// A Windows junction (a folder's mount point).
    Junction,
    /// A Windows shell shortcut: a file named `*.lnk` (on every platform: what its name says; read on Windows).
    Shortcut,
}

/// Why it couldn't be done.
///
/// Kotlin: `LinkError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LinkError {
    /// This platform can't do it ([`is_link_available`] says so).
    Unsupported,
    /// Windows makes symbolic links only with Developer Mode on (Settings, "For developers") or for an administrator.
    NeedsDeveloperMode,
    /// The path (a link to read, a junction's target) isn't there.
    NotFound(PathBuf),
    /// Something is at the link's path already.
    AlreadyExists(PathBuf),
    /// The path isn't a link of the kind asked (a file that isn't a symbolic link or a junction, a file that isn't a
    /// shortcut, a junction's target that isn't a local folder).
    NotALink(PathBuf),
    /// The system refused (rights: the folder isn't writable).
    PermissionDenied(PathBuf),
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::Unsupported => f.write_str("not possible on this platform"),
            LinkError::NeedsDeveloperMode => {
                f.write_str("Windows makes symbolic links only with Developer Mode on or for an administrator")
            }
            LinkError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            LinkError::AlreadyExists(p) => write!(f, "{} is there already", p.display()),
            LinkError::NotALink(p) => write!(f, "{} isn't a link of that kind", p.display()),
            LinkError::PermissionDenied(p) => write!(f, "not allowed at {}", p.display()),
            LinkError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for LinkError {}

impl LinkError {
    /// An I/O error at `path` as a link's error.
    pub(crate) fn of_io(e: &io::Error, path: &Path) -> LinkError {
        match e.kind() {
            io::ErrorKind::NotFound => LinkError::NotFound(path.to_path_buf()),
            io::ErrorKind::AlreadyExists => LinkError::AlreadyExists(path.to_path_buf()),
            io::ErrorKind::PermissionDenied => LinkError::PermissionDenied(path.to_path_buf()),
            io::ErrorKind::Unsupported => LinkError::Unsupported,
            _ => LinkError::Failed(format!("{}: {e}", path.display())),
        }
    }
}

/// Whether this platform can make `feature` (module docs): what a file manager shows its "Make link" items by.
/// Windows' symbolic links are available with Developer Mode on or with the right to make them (an elevated
/// administrator's), as the process is now.
///
/// Kotlin: `isLinkAvailable(feature: LinkFeature): Boolean`
pub fn is_link_available(feature: LinkFeature) -> bool {
    match feature {
        LinkFeature::SymbolicLink => {
            #[cfg(windows)]
            return windows::can_make_symbolic_links();
            #[cfg(unix)]
            return true;
            #[cfg(not(any(windows, unix)))]
            return false;
        }
        LinkFeature::Junction | LinkFeature::Shortcut => cfg!(windows),
    }
}

/// Makes a symbolic link at `link` to `target` (absolute, or relative to the link's folder, there or not yet).
/// Something at `link` already is [`LinkError::AlreadyExists`]. On Windows a link to a folder is made as a folder's
/// link (by what `target` is now; a target that isn't there yet makes a file's link), and without Developer Mode or
/// the right to make links it is [`LinkError::NeedsDeveloperMode`].
///
/// ```text
/// createSymbolicLink("/home/me/Desktop/Photos", "../Pictures/2026")
/// ```
///
/// Kotlin: `createSymbolicLink(link: String, target: String): Result<Unit>`
pub fn create_symbolic_link(link: impl AsRef<Path>, target: impl AsRef<Path>) -> Result<(), LinkError> {
    let (link, target) = (link.as_ref(), target.as_ref());
    if std::fs::symlink_metadata(link).is_ok() {
        return Err(LinkError::AlreadyExists(link.to_path_buf()));
    }
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, link).map_err(|e| LinkError::of_io(&e, link));
    #[cfg(windows)]
    return windows::create_symbolic_link(link, target);
    #[cfg(not(any(windows, unix)))]
    {
        let _ = target;
        Err(LinkError::Unsupported)
    }
}

/// Where the symbolic link or the junction at `link` points, as it was made (a relative target stays relative);
/// [`LinkError::NotALink`] for a path that is neither.
///
/// Kotlin: `readLink(link: String): Result<String>`
pub fn read_link(link: impl AsRef<Path>) -> Result<PathBuf, LinkError> {
    let link = link.as_ref();
    match std::fs::symlink_metadata(link) {
        Err(e) => return Err(LinkError::of_io(&e, link)),
        Ok(_) if link_kind(link).is_none_or(|k| k == LinkKind::Shortcut) => {
            return Err(LinkError::NotALink(link.to_path_buf()));
        }
        Ok(_) => {}
    }
    let target = std::fs::read_link(link).map_err(|e| LinkError::of_io(&e, link))?;
    Ok(strip_verbatim(target))
}

/// What the path is as a link: a symbolic link, a Windows junction, a shortcut (a file named `*.lnk`), or none of
/// them (`null`: a file, a folder, nothing there). A link isn't followed.
///
/// Kotlin: `linkKind(path: String): LinkKind?`
pub fn link_kind(path: impl AsRef<Path>) -> Option<LinkKind> {
    let path = path.as_ref();
    let meta = std::fs::symlink_metadata(path).ok()?;
    // (Rust's `is_symlink` is true of a junction too on Windows: its reparse tag tells them apart)
    #[cfg(windows)]
    if windows::is_junction(path) {
        return Some(LinkKind::Junction);
    }
    if meta.file_type().is_symlink() {
        return Some(LinkKind::SymbolicLink);
    }
    let is_lnk = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
    (meta.is_file() && is_lnk).then_some(LinkKind::Shortcut)
}

/// Makes a Windows junction at `link` (a new folder) to the folder `target` (there; a local folder: Windows' junctions
/// are to the machine's own disks, a relative path taken from the working folder). No rights are needed, as for
/// Explorer's `mklink /J`. Elsewhere [`LinkError::Unsupported`] (a symbolic link is what those systems have).
///
/// Kotlin: `createJunction(link: String, target: String): Result<Unit>`
pub fn create_junction(link: impl AsRef<Path>, target: impl AsRef<Path>) -> Result<(), LinkError> {
    #[cfg(windows)]
    return windows::create_junction(link.as_ref(), target.as_ref());
    #[cfg(not(windows))]
    {
        let _ = (link, target);
        Err(LinkError::Unsupported)
    }
}

/// A shortcut's icon: an icon in a file (an `.ico`, or one of an `.exe`'s or a `.dll`'s by its index).
///
/// Kotlin: `ShortcutIcon(path: String, index: Int = 0)`
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct ShortcutIcon {
    pub path: PathBuf,
    /// Which of the file's icons (0 the first; a negative one is a resource's id, as Windows takes it).
    pub index: i32,
}

/// [`ShortcutIcon`] as Kotlin writes it: `ShortcutIcon(path, index)`.
#[allow(non_snake_case)]
pub fn ShortcutIcon(path: impl Into<PathBuf>, index: i32) -> ShortcutIcon {
    ShortcutIcon { path: path.into(), index }
}

/// A Windows shell shortcut (a `.lnk` file): what it opens and how ([`create_shortcut`], [`read_shortcut`]).
///
/// Kotlin: `Shortcut(target: String)`, changed as `Shortcut(target).withArguments("--new-window")`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct Shortcut {
    /// The file or folder it opens (empty for a shortcut read whose target isn't a file: a Control Panel item's).
    pub target: PathBuf,
    /// What the target is started with (a program's command line after its name), empty for none.
    pub arguments: String,
    /// The folder the target is started in, if it says.
    pub working_directory: Option<PathBuf>,
    /// Its icon, where it has one of its own (the target's otherwise).
    pub icon: Option<ShortcutIcon>,
    /// Its comment: the tooltip Explorer shows, empty for none.
    pub description: String,
}

/// A shortcut to `target`, nothing else said: [`Shortcut`]'s constructor as Kotlin writes it.
#[allow(non_snake_case)]
pub fn Shortcut(target: impl Into<PathBuf>) -> Shortcut {
    Shortcut::new(target)
}

impl Shortcut {
    /// A shortcut to `target`, nothing else said.
    pub fn new(target: impl Into<PathBuf>) -> Shortcut {
        Shortcut {
            target: target.into(),
            arguments: String::new(),
            working_directory: None,
            icon: None,
            description: String::new(),
        }
    }

    /// This shortcut with [`Shortcut::arguments`] set.
    pub fn with_arguments(self, arguments: impl Into<String>) -> Shortcut {
        Shortcut { arguments: arguments.into(), ..self }
    }

    /// This shortcut with [`Shortcut::working_directory`] set.
    pub fn with_working_directory(self, working_directory: impl Into<PathBuf>) -> Shortcut {
        Shortcut { working_directory: Some(working_directory.into()), ..self }
    }

    /// This shortcut with [`Shortcut::icon`] set.
    pub fn with_icon(self, icon: ShortcutIcon) -> Shortcut {
        Shortcut { icon: Some(icon), ..self }
    }

    /// This shortcut with [`Shortcut::description`] set.
    pub fn with_description(self, description: impl Into<String>) -> Shortcut {
        Shortcut { description: description.into(), ..self }
    }
}

/// Makes a Windows shortcut at `at` (a `.lnk` file; one there already is replaced, as the shell's save does) to
/// `shortcut`'s target, with its arguments, working folder, icon and description. A relative target is taken from
/// the working folder (the shell keeps an absolute one). Elsewhere [`LinkError::Unsupported`].
///
/// ```text
/// createShortcut("C:\\Users\\me\\Desktop\\Notes.lnk", Shortcut("C:\\Tools\\notes.exe").withArguments("--new"))
/// ```
///
/// Kotlin: `createShortcut(at: String, shortcut: Shortcut): Result<Unit>`
pub fn create_shortcut(at: impl AsRef<Path>, shortcut: &Shortcut) -> Result<(), LinkError> {
    #[cfg(windows)]
    return windows::create_shortcut(at.as_ref(), shortcut);
    #[cfg(not(windows))]
    {
        let _ = (at, shortcut);
        Err(LinkError::Unsupported)
    }
}

/// The Windows shortcut at `at` (a `.lnk` file): its target, arguments, working folder, icon and description, as
/// saved (not resolved: a target moved since is where it was; a target that was there when it was saved is in its
/// long names, as the shell keeps it: `C:\Users\RUNNER~1\a.exe` read back as `C:\Users\runneradmin\a.exe`). A file
/// that isn't a shortcut is
/// [`LinkError::NotALink`]. Elsewhere [`LinkError::Unsupported`].
///
/// Kotlin: `readShortcut(at: String): Result<Shortcut>`
pub fn read_shortcut(at: impl AsRef<Path>) -> Result<Shortcut, LinkError> {
    #[cfg(windows)]
    return windows::read_shortcut(at.as_ref());
    #[cfg(not(windows))]
    {
        let _ = at;
        Err(LinkError::Unsupported)
    }
}

/// A Windows path without its verbatim prefix (`\\?\C:\x` → `C:\x`, `\\?\UNC\host\share` → `\\host\share`), as
/// Windows' links keep their targets; others as they are.
pub(crate) fn strip_verbatim(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else { return path };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\").or_else(|| text.strip_prefix(r"\??\")) {
        return PathBuf::from(rest);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefixes_are_taken_off() {
        assert_eq!(strip_verbatim(PathBuf::from(r"\\?\C:\Users\me")), PathBuf::from(r"C:\Users\me"));
        assert_eq!(strip_verbatim(PathBuf::from(r"\??\D:\data")), PathBuf::from(r"D:\data"));
        assert_eq!(strip_verbatim(PathBuf::from(r"\\?\UNC\nas\share")), PathBuf::from(r"\\nas\share"));
        assert_eq!(strip_verbatim(PathBuf::from("../Pictures")), PathBuf::from("../Pictures"));
    }

    #[test]
    fn a_shortcut_is_built_as_kotlin_writes_it() {
        let s = Shortcut("C:\\Tools\\notes.exe")
            .with_arguments("--new")
            .with_working_directory("C:\\Tools")
            .with_icon(ShortcutIcon("C:\\Tools\\notes.exe", 1))
            .with_description("Notes");
        assert_eq!(s.target, PathBuf::from("C:\\Tools\\notes.exe"));
        assert_eq!(s.arguments, "--new");
        assert_eq!(s.working_directory, Some(PathBuf::from("C:\\Tools")));
        assert_eq!(s.icon, Some(ShortcutIcon { path: PathBuf::from("C:\\Tools\\notes.exe"), index: 1 }));
        assert_eq!(s.description, "Notes");
        assert_eq!(
            Shortcut::new("x"),
            Shortcut {
                target: "x".into(),
                arguments: String::new(),
                working_directory: None,
                icon: None,
                description: String::new()
            }
        );
    }

    #[test]
    fn errors_say_what_went_wrong() {
        assert_eq!(
            LinkError::of_io(&io::Error::from(io::ErrorKind::NotFound), Path::new("/a")),
            LinkError::NotFound("/a".into())
        );
        assert_eq!(
            LinkError::of_io(&io::Error::from(io::ErrorKind::AlreadyExists), Path::new("/a")),
            LinkError::AlreadyExists("/a".into())
        );
        assert_eq!(
            LinkError::of_io(&io::Error::from(io::ErrorKind::PermissionDenied), Path::new("/a")),
            LinkError::PermissionDenied("/a".into())
        );
        assert!(LinkError::NeedsDeveloperMode.to_string().contains("Developer Mode"));
    }
}
