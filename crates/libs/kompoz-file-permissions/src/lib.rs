//! KompozR's file permissions and owners, a KompozR library (stage 21; Raf's request): a file's mode bits read and
//! changed (octal, or `chmod`'s symbolic clauses: [`ModeEdit`]), its owner and group read (with their names) and
//! changed by id or by name, and a folder's whole tree changed at once with its progress and a cancel
//! ([`change_permissions`]), the same API on every platform with a query of what this platform can do
//! ([`is_permissions_available`]) so that a file manager's "Properties" shows what it can change.
//!
//! ```text
//! val p = permissionsOf(path).getOrThrow()
//! Text("${modeToString(p.mode)}  ${ownerOf(path).getOrNull()?.user ?: p.userId}")
//! scope.launch {
//!     val change = PermissionChange().withMode(ModeEdit.parse("u+rwX,go-w").getOrThrow()).withRecursive(true)
//!     val report = changePermissions(folder, change) { progress -> bar = progress.done.toFloat() / progress.total; true }
//! }
//! ```
//!
//! What each platform does:
//! - **Linux and macOS**: Unix's modes (`stat`, `chmod`), owners and groups (`chown`, `lchown`), the accounts' names
//!   through the system's user database (`getpwuid_r`, `getgrgid_r`, `getpwnam_r`, `getgrnam_r`: LDAP's and
//!   systemd's users too). Giving a file to another user needs root (`CAP_CHOWN`): the error says
//!   [`PermissionsError::PermissionDenied`]; a group the user is in is theirs to give.
//! - **Android**: the same, in the app's own storage (its files and cache folders): the shared storage's file system
//!   has fixed modes and owners. An app can't change an owner or a group ([`PermissionsFeature::ChangeOwner`],
//!   [`PermissionsFeature::ChangeGroup`] aren't available).
//! - **Windows**: a file's mode is its read-only attribute alone: [`FilePermissions::mode`] is `0o444` or `0o666`
//!   (`0o555`, `0o777` for a folder), and a mode set or an edit applied changes the attribute by the owner's write
//!   bit (`0o200`); the other bits have no meaning there ([`PermissionsFeature::Mode`] isn't available,
//!   [`PermissionsFeature::ReadOnly`] is). The owner and the group are the security descriptor's
//!   (`GetNamedSecurityInfoW`: their SIDs, their accounts' `DOMAIN\name`); an owner is changed by an account's name
//!   only, and only by a process with the right to restore files or take their ownership (an elevated
//!   administrator's: [`PermissionsFeature::ChangeOwner`] says) — Windows lets no one else give a file away. The
//!   access control lists themselves aren't this library's.
//! - The web has no files: [`PermissionsError::Unsupported`].
//!
//! Single changes are quick system calls, made where they are called; a tree's change runs on a worker thread, its
//! progress told on the coroutine's.
//!
//! (stage 21) A KompozR library with no installer: the umbrella `kompoz` has it as `kompoz::file_permissions`
//! (feature `file-permissions`); an app on the crates directly depends on `kompoz-file-permissions`. See
//! docs/limits.md.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

mod mode;
mod tree;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

pub use mode::{ModeEdit, mode_to_string};
pub use tree::{ChangeFailure, ChangeProgress, ChangeReport, PermissionChange, change_permissions};

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// What [`is_permissions_available`] is asked about.
///
/// Kotlin: `PermissionsFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PermissionsFeature {
    /// Unix's mode bits read and set as they are ([`FilePermissions::mode`], [`set_mode`]).
    Mode,
    /// The read-only flag read and set ([`FilePermissions::is_read_only`], [`set_read_only`]).
    ReadOnly,
    /// A file's owner and group read, with their names ([`owner_of`]).
    Owner,
    /// A file given to another user ([`set_owner`] with a user).
    ChangeOwner,
    /// A file given to another group ([`set_owner`] with a group).
    ChangeGroup,
}

/// Why it couldn't be done.
///
/// Kotlin: `PermissionsError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PermissionsError {
    /// This platform can't do it ([`is_permissions_available`] says so).
    Unsupported,
    /// The file isn't there.
    NotFound(PathBuf),
    /// The system refused: the file isn't the user's, or another owner needs root (an administrator's right on
    /// Windows).
    PermissionDenied(PathBuf),
    /// No user of that name or id.
    NoSuchUser(String),
    /// No group of that name or id.
    NoSuchGroup(String),
    /// A mode [`ModeEdit::parse`] doesn't take, as it was given.
    InvalidMode(String),
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for PermissionsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PermissionsError::Unsupported => f.write_str("not possible on this platform"),
            PermissionsError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            PermissionsError::PermissionDenied(p) => write!(f, "not allowed at {}", p.display()),
            PermissionsError::NoSuchUser(u) => write!(f, "no user {u}"),
            PermissionsError::NoSuchGroup(g) => write!(f, "no group {g}"),
            PermissionsError::InvalidMode(m) => write!(f, "{m:?} isn't a mode (755, u+x,go-w)"),
            PermissionsError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for PermissionsError {}

impl PermissionsError {
    /// An I/O error at `path` as this library's.
    pub(crate) fn of_io(e: &io::Error, path: &Path) -> PermissionsError {
        match e.kind() {
            io::ErrorKind::NotFound => PermissionsError::NotFound(path.to_path_buf()),
            io::ErrorKind::PermissionDenied => PermissionsError::PermissionDenied(path.to_path_buf()),
            io::ErrorKind::Unsupported => PermissionsError::Unsupported,
            _ => PermissionsError::Failed(format!("{}: {e}", path.display())),
        }
    }
}

/// A user or a group, by its id (Unix's uid or gid) or by its name (`ali`, `wheel`; on Windows an account's,
/// `DOMAIN\name` or `name`).
///
/// Kotlin: `Account`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Account {
    Id(u32),
    Name(String),
}

/// A file's mode and owner as its metadata has them ([`permissions_of`]): quick, no names looked up.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct FilePermissions {
    /// Its permission bits, setuid, setgid and sticky (`0o7777` of Unix's `st_mode`; on Windows made of its
    /// read-only attribute: module docs).
    pub mode: u32,
    /// Whether no one may write it: no write bit at all on Unix, the read-only attribute on Windows.
    pub is_read_only: bool,
    /// Its owner's uid (Unix; none on Windows).
    pub user_id: Option<u32>,
    /// Its group's gid (Unix; none on Windows).
    pub group_id: Option<u32>,
}

/// A file's owner and group with their names ([`owner_of`]).
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct FileOwner {
    /// The owner's name (`ali`; on Windows `DOMAIN\name`), none where no account has its id.
    pub user: Option<String>,
    /// The group's name, likewise.
    pub group: Option<String>,
    /// The owner's uid (Unix).
    pub user_id: Option<u32>,
    /// The group's gid (Unix).
    pub group_id: Option<u32>,
    /// The owner's SID (Windows: `S-1-5-21-…`).
    pub user_sid: Option<String>,
    /// The group's SID (Windows).
    pub group_sid: Option<String>,
}

/// Whether this platform can do `feature` (module docs): what a file manager's "Properties" shows its controls by.
///
/// Kotlin: `isPermissionsAvailable(feature: PermissionsFeature): Boolean`
pub fn is_permissions_available(feature: PermissionsFeature) -> bool {
    match feature {
        PermissionsFeature::Mode => cfg!(unix),
        PermissionsFeature::ReadOnly | PermissionsFeature::Owner => cfg!(any(unix, windows)),
        PermissionsFeature::ChangeOwner => {
            #[cfg(windows)]
            return windows::can_change_owner();
            #[cfg(not(windows))]
            return cfg!(all(unix, not(target_os = "android")));
        }
        PermissionsFeature::ChangeGroup => cfg!(all(unix, not(target_os = "android"))),
    }
}

/// The mode and owner ids of the file or folder at `path` (a link followed).
///
/// Kotlin: `permissionsOf(path: String): Result<FilePermissions>`
pub fn permissions_of(path: impl AsRef<Path>) -> Result<FilePermissions, PermissionsError> {
    let path = path.as_ref();
    let meta = std::fs::metadata(path).map_err(|e| PermissionsError::of_io(&e, path))?;
    Ok(permissions_of_metadata(&meta))
}

/// What [`permissions_of`] says of a file's metadata.
pub(crate) fn permissions_of_metadata(meta: &std::fs::Metadata) -> FilePermissions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mode = meta.mode() & 0o7777;
        FilePermissions { mode, is_read_only: mode & 0o222 == 0, user_id: Some(meta.uid()), group_id: Some(meta.gid()) }
    }
    #[cfg(not(unix))]
    {
        let is_read_only = meta.permissions().readonly();
        let mut mode = if is_read_only { 0o444 } else { 0o666 };
        if meta.is_dir() {
            mode |= 0o111;
        }
        FilePermissions { mode, is_read_only, user_id: None, group_id: None }
    }
}

/// The owner and group of the file or folder at `path` (a link followed), with their names.
///
/// Kotlin: `ownerOf(path: String): Result<FileOwner>`
pub fn owner_of(path: impl AsRef<Path>) -> Result<FileOwner, PermissionsError> {
    let path = path.as_ref();
    #[cfg(unix)]
    {
        let p = permissions_of(path)?;
        let (uid, gid) = (p.user_id.unwrap_or(0), p.group_id.unwrap_or(0));
        Ok(FileOwner {
            user: user_name(uid),
            group: group_name(gid),
            user_id: Some(uid),
            group_id: Some(gid),
            user_sid: None,
            group_sid: None,
        })
    }
    #[cfg(windows)]
    return windows::owner_of(path);
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Err(PermissionsError::Unsupported)
    }
}

/// Sets the mode of the file or folder at `path` (a link followed) to `mode` (`0o7777` of it); on Windows its
/// read-only attribute by the owner's write bit (`0o200`).
///
/// Kotlin: `setMode(path: String, mode: UInt): Result<Unit>`
pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> Result<(), PermissionsError> {
    let path = path.as_ref();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o7777))
            .map_err(|e| PermissionsError::of_io(&e, path))
    }
    #[cfg(not(unix))]
    set_read_only(path, mode & 0o200 == 0)
}

/// Makes the file or folder at `path` read-only, or writable again: on Unix every write bit taken away, or the
/// owner's given back (the group's and the others' left as they are, as a file manager's "read-only" box does);
/// on Windows its read-only attribute.
///
/// Kotlin: `setReadOnly(path: String, readOnly: Boolean): Result<Unit>`
pub fn set_read_only(path: impl AsRef<Path>, read_only: bool) -> Result<(), PermissionsError> {
    let path = path.as_ref();
    let meta = std::fs::metadata(path).map_err(|e| PermissionsError::of_io(&e, path))?;
    #[cfg(unix)]
    {
        let mode = permissions_of_metadata(&meta).mode;
        set_mode(path, if read_only { mode & !0o222 } else { mode | 0o200 })
    }
    #[cfg(not(unix))]
    {
        let mut permissions = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(read_only);
        std::fs::set_permissions(path, permissions).map_err(|e| PermissionsError::of_io(&e, path))
    }
}

/// Gives the file or folder at `path` (a link followed) to `user` and/or `group` (none: left as it is), by id or by
/// name. Another user needs root on Unix (an administrator's right on Windows, by name only): else
/// [`PermissionsError::PermissionDenied`]. An unknown name is [`PermissionsError::NoSuchUser`] or
/// [`PermissionsError::NoSuchGroup`].
///
/// Kotlin: `setOwner(path: String, user: Account?, group: Account? = null): Result<Unit>`
pub fn set_owner(
    path: impl AsRef<Path>,
    user: Option<Account>,
    group: Option<Account>,
) -> Result<(), PermissionsError> {
    let path = path.as_ref();
    if user.is_none() && group.is_none() {
        return std::fs::metadata(path).map(|_| ()).map_err(|e| PermissionsError::of_io(&e, path));
    }
    #[cfg(target_os = "android")]
    {
        std::fs::metadata(path).map_err(|e| PermissionsError::of_io(&e, path))?;
        Err(PermissionsError::Unsupported)
    }
    #[cfg(all(unix, not(target_os = "android")))]
    {
        let (uid, gid) = resolve_accounts(user.as_ref(), group.as_ref())?;
        unix::chown(path, uid, gid, true)
    }
    #[cfg(windows)]
    return windows::set_owner(path, user.as_ref(), group.as_ref());
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (user, group);
        Err(PermissionsError::Unsupported)
    }
}

/// The uid and gid accounts name (by id as they are, by name looked up).
#[cfg(all(unix, not(target_os = "android")))]
pub(crate) fn resolve_accounts(
    user: Option<&Account>,
    group: Option<&Account>,
) -> Result<(Option<u32>, Option<u32>), PermissionsError> {
    let uid = match user {
        None => None,
        Some(Account::Id(id)) => Some(*id),
        Some(Account::Name(name)) => Some(user_id(name).ok_or_else(|| PermissionsError::NoSuchUser(name.clone()))?),
    };
    let gid = match group {
        None => None,
        Some(Account::Id(id)) => Some(*id),
        Some(Account::Name(name)) => Some(group_id(name).ok_or_else(|| PermissionsError::NoSuchGroup(name.clone()))?),
    };
    Ok((uid, gid))
}

/// The name of the user `uid` (Unix's user database; kept for the process once looked up), none where no user has
/// it (and on Windows, which has no uids).
///
/// Kotlin: `userName(uid: UInt): String?`
pub fn user_name(uid: u32) -> Option<String> {
    #[cfg(unix)]
    return unix::user_name(uid);
    #[cfg(not(unix))]
    {
        let _ = uid;
        None
    }
}

/// The name of the group `gid`, likewise.
///
/// Kotlin: `groupName(gid: UInt): String?`
pub fn group_name(gid: u32) -> Option<String> {
    #[cfg(unix)]
    return unix::group_name(gid);
    #[cfg(not(unix))]
    {
        let _ = gid;
        None
    }
}

/// The uid of the user named `name`, none where there is none (and on Windows).
///
/// Kotlin: `userId(name: String): UInt?`
pub fn user_id(name: &str) -> Option<u32> {
    #[cfg(unix)]
    return unix::user_id(name);
    #[cfg(not(unix))]
    {
        let _ = name;
        None
    }
}

/// The gid of the group named `name`, likewise.
///
/// Kotlin: `groupId(name: String): UInt?`
pub fn group_id(name: &str) -> Option<u32> {
    #[cfg(unix)]
    return unix::group_id(name);
    #[cfg(not(unix))]
    {
        let _ = name;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_say_what_went_wrong() {
        assert_eq!(
            PermissionsError::of_io(&io::Error::from(io::ErrorKind::NotFound), Path::new("/a")),
            PermissionsError::NotFound("/a".into())
        );
        assert_eq!(
            PermissionsError::of_io(&io::Error::from(io::ErrorKind::PermissionDenied), Path::new("/a")),
            PermissionsError::PermissionDenied("/a".into())
        );
        assert!(PermissionsError::InvalidMode("x".into()).to_string().contains("755"));
    }

    #[test]
    fn what_each_platform_can_do() {
        assert_eq!(is_permissions_available(PermissionsFeature::Mode), cfg!(unix));
        assert_eq!(is_permissions_available(PermissionsFeature::ReadOnly), cfg!(any(unix, windows)));
        assert_eq!(is_permissions_available(PermissionsFeature::Owner), cfg!(any(unix, windows)));
        if cfg!(target_os = "linux") || cfg!(target_os = "macos") {
            assert!(is_permissions_available(PermissionsFeature::ChangeOwner));
            assert!(is_permissions_available(PermissionsFeature::ChangeGroup));
        }
    }
}
