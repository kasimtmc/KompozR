//! What a long archive operation (unpacking, making an archive) tells and asks as it runs: its [`Progress`], a name
//! taken where an entry goes ([`Conflict`], answered with a [`Decision`]), an entry that can't be read or written
//! ([`ErrorAnswer`]: retry, skip, abort), and whether to stop ([`Observer::cancelled`]); how it ended ([`Report`],
//! [`Failure`]). The same shapes as a file manager's copy and move (Raf's `raf-ops`), so one observer serves both.
//!
//! A file is written under a hidden part name beside where it goes (`.<name>.<suffix>`, [`part_name`]) and given its
//! name only when whole, so an operation cut short (cancelled, failed) leaves nothing half written behind; a name
//! taken is never replaced unless the observer says so, and "keep both" is the first free "name (2)"
//! ([`free_name`]).

use std::fmt;
use std::path::{Path, PathBuf};

use crate::Error;

/// How far an operation is: entries (files, folders, links) and bytes done of all, and the entry it is at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// The entry it is at: its path in the archive (unpacking) or on disk (making one).
    pub current: Option<PathBuf>,
}

/// A name taken where an entry goes: the entry (its path in the archive), what is there already, and whether both
/// are folders (then they can be merged).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub source: PathBuf,
    pub existing: PathBuf,
    pub folders: bool,
}

/// What to do with a name taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// What is there goes, the entry takes its place.
    Replace,
    /// The entry (and what is under it) isn't unpacked.
    Skip,
    /// The entry goes under a free name ("name (2)").
    KeepBoth,
    /// (folders) The entry's contents go into the folder there, each name taken asked about in its turn.
    Merge,
}

/// An [`Answer`], and whether it is the answer to every conflict of its kind (files, folders) from now on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub answer: Answer,
    pub for_all: bool,
}

/// What to do when an entry can't be read or written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorAnswer {
    /// Try it again.
    Retry,
    /// Leave it, go on with the others.
    Skip,
    /// Stop the operation.
    Abort,
}

/// What an operation tells and asks while it runs (on the thread that runs it). Every method has a default: no
/// progress shown, a name taken kept beside ("keep both"), an error stops the operation, never cancelled.
pub trait Observer {
    /// How far it is: after each entry, and as a file's bytes are read or written.
    fn progress(&self, progress: &Progress) {
        let _ = progress;
    }
    /// What to do with a name taken.
    fn conflict(&self, conflict: &Conflict) -> Decision {
        let _ = conflict;
        Decision { answer: Answer::KeepBoth, for_all: false }
    }
    /// What to do with an entry that can't be read or written (`path`: the entry's path in the archive when
    /// unpacking, the file's on disk when making one).
    fn error(&self, path: &Path, error: &Error) -> ErrorAnswer {
        let _ = (path, error);
        ErrorAnswer::Abort
    }
    /// Whether to stop; asked between entries and between a file's pieces.
    fn cancelled(&self) -> bool {
        false
    }
}

/// The observer of every default ([`Observer`]'s): no progress, conflicts kept beside, the first error stops.
pub struct Silent;

impl Observer for Silent {}

/// A shared observer is one (Kotlin's `object : Observer { … }` and a class's instance are shared).
impl<T: Observer + ?Sized> Observer for std::rc::Rc<T> {
    fn progress(&self, progress: &Progress) {
        (**self).progress(progress);
    }
    fn conflict(&self, conflict: &Conflict) -> Decision {
        (**self).conflict(conflict)
    }
    fn error(&self, path: &Path, error: &Error) -> ErrorAnswer {
        (**self).error(path, error)
    }
    fn cancelled(&self) -> bool {
        (**self).cancelled()
    }
}

/// An observer shared between threads is one.
impl<T: Observer + ?Sized> Observer for std::sync::Arc<T> {
    fn progress(&self, progress: &Progress) {
        (**self).progress(progress);
    }
    fn conflict(&self, conflict: &Conflict) -> Decision {
        (**self).conflict(conflict)
    }
    fn error(&self, path: &Path, error: &Error) -> ErrorAnswer {
        (**self).error(path, error)
    }
    fn cancelled(&self) -> bool {
        (**self).cancelled()
    }
}

/// Its name, as Kotlin writes the entry (`"$answer"`: `KeepBoth`).
impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Its name, as Kotlin writes the entry (`"$answer"`: `Retry`).
impl fmt::Display for ErrorAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// How an operation ended short.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The observer stopped it.
    Cancelled,
    /// Something couldn't be read or written, and the observer said to stop (or the archive itself can't be read):
    /// the entry's or the file's path, and why.
    Failed { path: PathBuf, error: Error },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Cancelled => f.write_str("cancelled"),
            Failure::Failed { path, error } if path.as_os_str().is_empty() => write!(f, "{error}"),
            Failure::Failed { path, error } => write!(f, "{}: {error}", path.display()),
        }
    }
}

impl std::error::Error for Failure {}

impl Failure {
    pub(crate) fn of(path: impl Into<PathBuf>, error: Error) -> Failure {
        Failure::Failed { path: path.into(), error }
    }
}

/// What an operation did: where each entry it was given went (those skipped aside; the archive it made), and how
/// many entries it skipped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub placed: Vec<PathBuf>,
    pub skipped: u64,
}

/// The first free name beside `path` (which is taken): "name (2).ext", "name (3).ext" …, a folder's without an
/// extension, an archive's double extension kept whole ("backup (2).tar.gz").
pub fn free_name(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let is_dir = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    let (stem, ext) = split_name(&name, is_dir);
    (2..)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|candidate| std::fs::symlink_metadata(candidate).is_err())
        .expect("a free name")
}

/// A name's stem and its extension with its dot ("" for a folder, a dot file, a name without one).
fn split_name(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    let lower = name.to_lowercase();
    for double in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"] {
        if lower.ends_with(double) && name.len() > double.len() {
            return name.split_at(name.len() - double.len());
        }
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// The hidden name a file is written under beside `dest` until it is whole: `.<name>.<suffix>`.
pub fn part_name(dest: &Path, suffix: &str) -> PathBuf {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dest.with_file_name(format!(".{name}.{suffix}"))
}

/// The part file being written, removed unless it was given its name.
pub(crate) struct Part(pub PathBuf);

impl Part {
    /// Renamed to `to` (replacing a file there): it is whole.
    pub(crate) fn finish(self, to: &Path) -> std::io::Result<()> {
        std::fs::rename(&self.0, to)?;
        std::mem::forget(self);
        Ok(())
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_split_as_a_file_manager_shows_them() {
        assert_eq!(split_name("photo.jpg", false), ("photo", ".jpg"));
        assert_eq!(split_name("backup.TAR.GZ", false), ("backup", ".TAR.GZ"));
        assert_eq!(split_name(".bashrc", false), (".bashrc", ""));
        assert_eq!(split_name("v1.2", true), ("v1.2", ""));
        assert_eq!(split_name(".tar.gz", false), (".tar", ".gz"));
        assert_eq!(part_name(Path::new("/a/b.zip"), "part"), Path::new("/a/.b.zip.part"));
    }

    #[test]
    fn free_names_skip_what_is_taken() {
        let dir = std::env::temp_dir().join(format!("kompoz-archive-free-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        for taken in ["a.tar.gz", "a (2).tar.gz"] {
            std::fs::write(dir.join(taken), b"").unwrap();
        }
        assert_eq!(free_name(&dir.join("a.tar.gz")), dir.join("a (3).tar.gz"));
        assert_eq!(free_name(&dir.join("folder")), dir.join("folder (2)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
