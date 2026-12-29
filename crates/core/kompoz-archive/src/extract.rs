//! Unpacking an archive's entries into a folder, everything kept under it (the crate's documentation says how).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::{Entry, EntryKind, Error, check_link};

/// `entries` unpacked into `dir` (made where it isn't), `data(i)` the bytes of entry `i` (a file's).
pub(crate) fn extract<'a>(
    entries: &[Entry],
    mut data: impl FnMut(usize) -> Result<Cow<'a, [u8]>, Error>,
    dir: &Path,
) -> Result<(), Error> {
    plan(entries)?;
    let io = |path: &Path, e: std::io::Error| Error::Io(format!("{}: {e}", path.display()));
    fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    let mut folders = Vec::new();
    let mut links = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        if entry.path.is_empty() {
            continue;
        }
        let at = dir.join(&entry.path);
        match &entry.kind {
            EntryKind::Directory => {
                make_folders(dir, &entry.path)?;
                folders.push((at, entry.mode));
            }
            EntryKind::File => {
                make_folders(dir, parent(&entry.path))?;
                let bytes = data(i)?;
                write_new(&at, &bytes, entry)?;
            }
            EntryKind::HardLink(target) => {
                make_folders(dir, parent(&entry.path))?;
                let from = dir.join(target);
                // (the file the archive made, never a link put there since: `plan` named it a file before this)
                let meta = fs::symlink_metadata(&from).map_err(|e| io(&from, e))?;
                if !meta.is_file() {
                    return Err(Error::UnsafePath(format!("{:?}: a hard link to what isn't a file", entry.path)));
                }
                let bytes = fs::read(&from).map_err(|e| io(&from, e))?;
                write_new(&at, &bytes, entry)?;
            }
            EntryKind::Symlink(target) => {
                make_folders(dir, parent(&entry.path))?;
                links.push((at, target.clone()));
            }
            EntryKind::Special => unreachable!("refused by plan"),
        }
    }
    for (at, target) in links {
        symlink(&target, &at)?;
    }
    // (the folders' modes last, the deepest first: a folder without write permission is filled before)
    folders.sort_by(|a, b| b.0.cmp(&a.0));
    for (at, mode) in folders {
        set_mode(&at, mode)?;
    }
    Ok(())
}

/// The archive's own checks before anything is written: no device file, no path twice (but for folders), a folder
/// and a file never at one path, nothing under a file or a link, every link's target in the folder, every hard
/// link to a file before it.
fn plan(entries: &[Entry]) -> Result<(), Error> {
    #[derive(PartialEq)]
    enum Seen {
        Folder,
        File,
        Link,
    }
    let mut seen: BTreeMap<&str, Seen> = BTreeMap::new();
    let refuse = |path: &str, why: &str| Err(Error::UnsafePath(format!("{path:?}: {why}")));
    for entry in entries {
        let path = entry.path.as_str();
        if path.is_empty() {
            if entry.kind != EntryKind::Directory {
                return refuse(path, "an entry without a name");
            }
            continue;
        }
        // (each folder above it: a folder of the archive or none yet, never a file or a link)
        let mut at = 0;
        while let Some(slash) = path[at..].find('/') {
            let folder = &path[..at + slash];
            match seen.get(folder) {
                Some(Seen::Folder) | None => {}
                Some(_) => return refuse(path, "under a file or a link of the archive"),
            }
            seen.entry(folder).or_insert(Seen::Folder);
            at += slash + 1;
        }
        let kind = match &entry.kind {
            EntryKind::Directory => Seen::Folder,
            EntryKind::File => Seen::File,
            EntryKind::HardLink(target) => {
                if seen.get(target.as_str()) != Some(&Seen::File) {
                    return refuse(path, &format!("a hard link to {target:?}, no file before it"));
                }
                Seen::File
            }
            EntryKind::Symlink(target) => {
                check_link(path, target)?;
                Seen::Link
            }
            EntryKind::Special => return refuse(path, "a device file or a FIFO"),
        };
        match seen.get(path) {
            None => {}
            Some(Seen::Folder) if kind == Seen::Folder => {}
            Some(_) => return refuse(path, "two entries of one path"),
        }
        seen.insert(path, kind);
    }
    Ok(())
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

/// The folders of `path` (relative) under `dir` made, each one a real folder (never a link: nothing is written
/// through one, though the target had it before).
fn make_folders(dir: &Path, path: &str) -> Result<(), Error> {
    let mut at = PathBuf::from(dir);
    for part in path.split('/').filter(|p| !p.is_empty()) {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(Error::UnsafePath(format!("{}: there and not a folder (a file or a link)", at.display())));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&at).map_err(|e| Error::Io(format!("{}: {e}", at.display())))?;
            }
            Err(e) => return Err(Error::Io(format!("{}: {e}", at.display()))),
        }
    }
    Ok(())
}

/// A file created anew (`create_new`: never an existing one, never through a link), its bytes, mode and time.
fn write_new(at: &Path, bytes: &[u8], entry: &Entry) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", at.display()));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(at).map_err(io)?;
    file.write_all(bytes).map_err(io)?;
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(entry.mtime);
    file.set_modified(time).map_err(io)?;
    drop(file);
    set_mode(at, entry.mode)
}

#[cfg(unix)]
fn set_mode(at: &Path, mode: u32) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(at, fs::Permissions::from_mode(mode & 0o777))
        .map_err(|e| Error::Io(format!("{}: {e}", at.display())))
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> Result<(), Error> {
    Ok(())
}

#[cfg(unix)]
fn symlink(target: &str, at: &Path) -> Result<(), Error> {
    std::os::unix::fs::symlink(target, at).map_err(|e| Error::Io(format!("{}: {e}", at.display())))
}

/// (Windows) A file's or a folder's link, as what it leads to is (the links are made after everything else), with
/// Windows' separators; made where the user may make links (Developer Mode, or an administrator), else an error.
#[cfg(windows)]
fn symlink(target: &str, at: &Path) -> Result<(), Error> {
    let target = target.replace('/', "\\");
    let folder = at.parent().is_some_and(|p| p.join(&target).is_dir());
    let made = if folder {
        std::os::windows::fs::symlink_dir(&target, at)
    } else {
        std::os::windows::fs::symlink_file(&target, at)
    };
    made.map_err(|e| Error::Io(format!("{}: a symbolic link: {e}", at.display())))
}

#[cfg(not(any(unix, windows)))]
fn symlink(target: &str, at: &Path) -> Result<(), Error> {
    Err(Error::Unsupported(format!("{}: a symbolic link (to {target}) isn't unpacked here", at.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, kind: EntryKind) -> Entry {
        Entry { path: path.into(), kind, mode: 0o644, size: 0, mtime: 0 }
    }

    #[test]
    fn the_plan_refuses_what_would_leave_or_clash() {
        let file = |p: &str| entry(p, EntryKind::File);
        let dir = |p: &str| entry(p, EntryKind::Directory);
        let link = |p: &str, t: &str| entry(p, EntryKind::Symlink(t.into()));
        let hard = |p: &str, t: &str| entry(p, EntryKind::HardLink(t.into()));
        assert_eq!(plan(&[dir(""), dir("a"), file("a/b"), dir("a"), link("a/l", "b"), hard("c", "a/b")]), Ok(()));
        for bad in [
            vec![file("a"), file("a")],
            vec![file("a"), dir("a")],
            vec![dir("a"), file("a")],
            vec![file("a"), file("a/b")],
            vec![link("a", "b"), file("a/b")],
            vec![link("d", "."), link("d/x", "y")],
            vec![link("l", "../x")],
            vec![hard("a", "b")],
            vec![link("b", "x"), hard("a", "b")],
            vec![entry("dev", EntryKind::Special)],
            vec![file("")],
        ] {
            assert!(matches!(plan(&bad), Err(Error::UnsafePath(_))), "{bad:?}");
        }
    }
}
