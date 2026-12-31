//! Unpacking an archive's entries into a folder, everything kept under it (the crate's documentation says how): the
//! engine [`crate::Archive::extract`] and the readers' own `extract` share. Each entry in the archive's order: a
//! name taken asked about, a file written under its part name and renamed when whole, its mode and time set; the
//! links made last, the folders' modes set last (the deepest first); the observer told and asked throughout.

#[cfg(any(feature = "zip", feature = "tar"))]
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::ops::{Answer, Conflict, ErrorAnswer, Failure, Observer, Part, Progress, Report, free_name, part_name};
use crate::{Entry, EntryKind, Error, check_link};

/// Where the entries' data comes from: entry `i`'s file data as a stream (asked in the archive's order, but for a
/// retry or a hard link's file, which may ask again for one before).
pub(crate) trait DataSource {
    fn reader(&mut self, index: usize) -> Result<Box<dyn Read + '_>, Error>;
}

/// How big the pieces of a file written are (progress and cancelling between them).
const PIECE: usize = 1 << 20;

/// An entry to unpack: its index among the entries, and its path under the target (`/`-separated, checked).
pub(crate) struct Item {
    pub index: usize,
    pub dest: String,
}

/// What an unpacking is asked to do beyond the items.
pub(crate) struct Run<'a> {
    pub entries: &'a [Entry],
    pub items: Vec<Item>,
    pub into: &'a Path,
    pub part_suffix: &'a str,
    pub observer: &'a dyn Observer,
    /// The readers' own `extract`: into a new or empty folder, a name taken an error (never asked about).
    pub fresh: bool,
    /// The items whose paths are the operation's own (what [`Report::placed`] lists): the selection's.
    pub roots: HashSet<usize>,
}

fn io_error(path: &Path, e: std::io::Error) -> Error {
    Error::Io(format!("{}: {e}", path.display()))
}

struct Engine<'a> {
    run: &'a Run<'a>,
    progress: Progress,
    report: Report,
    /// Answers for every later conflict: files', folders'.
    for_all: [Option<Answer>; 2],
    /// A destination's folder renamed ("keep both"): the items under it follow it.
    renamed: Vec<(String, String)>,
    /// Destinations skipped: the items under them are too.
    skipped: Vec<String>,
    /// What this run made (a folder made is merged into without asking).
    made: HashSet<PathBuf>,
    /// The files written: where each entry's went (a hard link's file is copied from there).
    written: HashMap<usize, PathBuf>,
    folders: Vec<(PathBuf, u32)>,
    links: Vec<(usize, PathBuf, String)>,
}

/// The entries `run.items` unpacked from `source`.
pub(crate) fn run(run: &Run<'_>, source: &mut dyn DataSource) -> Result<Report, Failure> {
    let entries = run.entries;
    let mut progress = Progress { items_total: run.items.len() as u64, ..Progress::default() };
    progress.bytes_total = run.items.iter().map(|i| file_size(entries, i.index)).sum();
    let mut engine = Engine {
        run,
        progress,
        report: Report::default(),
        for_all: [None, None],
        renamed: Vec::new(),
        skipped: Vec::new(),
        made: HashSet::new(),
        written: HashMap::new(),
        folders: Vec::new(),
        links: Vec::new(),
    };
    run.observer.progress(&engine.progress);
    if let Err(e) = fs::create_dir_all(run.into) {
        return Err(Failure::of(run.into, io_error(run.into, e)));
    }
    let refused = check(entries, &run.items);
    for (n, item) in run.items.iter().enumerate() {
        if run.observer.cancelled() {
            return Err(Failure::Cancelled);
        }
        let entry = &entries[item.index];
        engine.progress.current = Some(PathBuf::from(&entry.path));
        run.observer.progress(&engine.progress);
        loop {
            let result = match refused.get(&n) {
                Some(e) => Err(e.clone()),
                None => engine.unpack(item, source),
            };
            match result {
                Ok(()) => break,
                Err(Stop::Cancelled) => return Err(Failure::Cancelled),
                Err(Stop::Error(error)) => {
                    let answer =
                        if run.fresh { ErrorAnswer::Abort } else { run.observer.error(Path::new(&entry.path), &error) };
                    match answer {
                        ErrorAnswer::Retry => continue,
                        ErrorAnswer::Skip => {
                            engine.report.skipped += 1;
                            engine.progress.bytes_done += file_size(entries, item.index);
                            break;
                        }
                        ErrorAnswer::Abort => return Err(Failure::of(&entry.path, error)),
                    }
                }
            }
        }
        engine.progress.items_done += 1;
        run.observer.progress(&engine.progress);
    }
    // (the links last: nothing is written through one)
    for (index, at, target) in std::mem::take(&mut engine.links) {
        loop {
            match symlink(&target, &at) {
                Ok(()) => break,
                Err(error) => match if run.fresh {
                    ErrorAnswer::Abort
                } else {
                    run.observer.error(Path::new(&entries[index].path), &error)
                } {
                    ErrorAnswer::Retry => {}
                    ErrorAnswer::Skip => {
                        engine.report.skipped += 1;
                        engine.report.placed.retain(|p| p != &at);
                        break;
                    }
                    ErrorAnswer::Abort => return Err(Failure::of(&entries[index].path, error)),
                },
            }
        }
    }
    // (the folders' modes last, the deepest first: a folder without write permission is filled before)
    engine.folders.sort_by(|a, b| b.0.cmp(&a.0));
    for (at, mode) in std::mem::take(&mut engine.folders) {
        if let Err(error) = set_mode(&at, mode) {
            return Err(Failure::of(&at, error));
        }
    }
    engine.progress.current = None;
    run.observer.progress(&engine.progress);
    Ok(engine.report)
}

/// Why an entry stopped: the observer cancelled, or an error (asked about).
#[derive(Clone)]
enum Stop {
    Cancelled,
    Error(Error),
}

impl From<Error> for Stop {
    fn from(e: Error) -> Stop {
        Stop::Error(e)
    }
}

/// The bytes the entry `index` writes: a file's size, a hard link's file's.
fn file_size(entries: &[Entry], index: usize) -> u64 {
    match &entries[index].kind {
        EntryKind::File => entries[index].size,
        EntryKind::HardLink(target) => entries.iter().find(|e| &e.path == target).map_or(0, |e| e.size),
        _ => 0,
    }
}

/// The items' own checks before anything is written, each refused one with its reason: no device file, no
/// destination twice (but for folders), nothing under a file or a link of the archive, every link's target in the
/// folder from where it is unpacked.
fn check(entries: &[Entry], items: &[Item]) -> HashMap<usize, Stop> {
    #[derive(PartialEq)]
    enum Seen {
        Folder,
        File,
        Link,
    }
    let mut seen: BTreeMap<&str, Seen> = BTreeMap::new();
    let mut refused = HashMap::new();
    for (n, item) in items.iter().enumerate() {
        let entry = &entries[item.index];
        let path = item.dest.as_str();
        let refuse = |why: &str| Stop::Error(Error::UnsafePath(format!("{:?}: {why}", entry.path)));
        let mut at = 0;
        let mut under = false;
        while let Some(slash) = path[at..].find('/') {
            let folder = &path[..at + slash];
            if matches!(seen.get(folder), Some(Seen::File | Seen::Link)) {
                under = true;
            }
            at += slash + 1;
        }
        if under {
            refused.insert(n, refuse("under a file or a link of the archive"));
            continue;
        }
        let kind = match &entry.kind {
            EntryKind::Directory => Seen::Folder,
            EntryKind::File | EntryKind::HardLink(_) => Seen::File,
            EntryKind::Symlink(target) => match check_link(path, target) {
                Ok(()) => Seen::Link,
                Err(e) => {
                    refused.insert(n, Stop::Error(e));
                    continue;
                }
            },
            EntryKind::Special => {
                refused.insert(n, refuse("a device file or a FIFO"));
                continue;
            }
        };
        match seen.get(path) {
            None => {}
            Some(Seen::Folder) if kind == Seen::Folder => {}
            Some(_) => {
                refused.insert(n, refuse("two entries of one path"));
                continue;
            }
        }
        let mut at = 0;
        while let Some(slash) = path[at..].find('/') {
            seen.entry(&path[..at + slash]).or_insert(Seen::Folder);
            at += slash + 1;
        }
        seen.insert(path, kind);
    }
    refused
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

impl Engine<'_> {
    /// `dest` as the answers so far place it: under a folder renamed, or `None` under one skipped.
    fn placed(&self, dest: &str) -> Option<String> {
        let under = |prefix: &str| dest == prefix || dest.starts_with(&format!("{prefix}/"));
        if self.skipped.iter().any(|s| under(s)) {
            return None;
        }
        let mut dest = dest.to_string();
        for (from, to) in &self.renamed {
            if dest == *from || dest.starts_with(&format!("{from}/")) {
                dest = format!("{to}{}", &dest[from.len()..]);
            }
        }
        Some(dest)
    }

    fn unpack(&mut self, item: &Item, source: &mut dyn DataSource) -> Result<(), Stop> {
        let run = self.run;
        let entry = &run.entries[item.index];
        let Some(dest) = self.placed(&item.dest) else {
            self.report.skipped += 1;
            self.progress.bytes_done += file_size(run.entries, item.index);
            return Ok(());
        };
        make_folders(run.into, parent(&dest), &mut self.made)?;
        let mut at = run.into.join(&dest);
        let folder = entry.kind == EntryKind::Directory;
        // (a name taken: what to do with it)
        let mut replace = false;
        if let Ok(meta) = fs::symlink_metadata(&at)
            && !(folder && meta.is_dir() && self.made.contains(&at))
        {
            if run.fresh {
                if folder && !meta.is_dir() {
                    let why = format!("{}: there and not a folder (a file or a link)", at.display());
                    return Err(Error::UnsafePath(why).into());
                }
                if !folder {
                    return Err(Error::Io(format!("{}: already there", at.display())).into());
                }
            } else {
                let both = folder && meta.is_dir();
                let answer = match self.for_all[usize::from(both)] {
                    Some(answer) => answer,
                    None => {
                        let decision = run.observer.conflict(&Conflict {
                            source: PathBuf::from(&entry.path),
                            existing: at.clone(),
                            folders: both,
                        });
                        if decision.for_all {
                            self.for_all[usize::from(both)] = Some(decision.answer);
                        }
                        decision.answer
                    }
                };
                match answer {
                    Answer::Skip => {
                        self.skipped.push(dest.clone());
                        self.report.skipped += 1;
                        self.progress.bytes_done += file_size(run.entries, item.index);
                        return Ok(());
                    }
                    Answer::Merge if both => {}
                    Answer::Replace => {
                        let removed = if meta.is_dir() { fs::remove_dir_all(&at) } else { fs::remove_file(&at) };
                        removed.map_err(|e| io_error(&at, e))?;
                        replace = true;
                    }
                    // ("merge" said of a file: kept beside, nothing lost)
                    Answer::KeepBoth | Answer::Merge => {
                        let free = free_name(&at);
                        let name = free.file_name().unwrap().to_string_lossy().into_owned();
                        let renamed = match parent(&dest) {
                            "" => name,
                            p => format!("{p}/{name}"),
                        };
                        self.renamed.push((dest.clone(), renamed.clone()));
                        at = free;
                    }
                }
            }
        }
        match &entry.kind {
            EntryKind::Directory => {
                match fs::create_dir(&at) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && at.is_dir() => {}
                    Err(e) => return Err(io_error(&at, e).into()),
                }
                self.made.insert(at.clone());
                self.folders.push((at.clone(), entry.mode));
            }
            EntryKind::File => {
                let mut reader = source.reader(item.index)?;
                self.write_file(&at, &mut *reader, entry, replace)?;
                self.written.insert(item.index, at.clone());
            }
            EntryKind::HardLink(target) => {
                let Some(index) = run.entries.iter().position(|e| &e.path == target && e.kind == EntryKind::File)
                else {
                    return Err(
                        Error::UnsafePath(format!("{:?}: a hard link to {target:?}, no file", entry.path)).into()
                    );
                };
                let from = self.written.get(&index).cloned();
                match from {
                    // (the file this run made, never a link put there since: the check named it a file)
                    Some(from) => {
                        let meta = fs::symlink_metadata(&from).map_err(|e| io_error(&from, e))?;
                        if !meta.is_file() {
                            return Err(Error::UnsafePath(format!(
                                "{:?}: a hard link to what isn't a file",
                                entry.path
                            ))
                            .into());
                        }
                        let mut file = fs::File::open(&from).map_err(|e| io_error(&from, e))?;
                        self.write_file(&at, &mut file, &run.entries[index], replace)?;
                    }
                    None => {
                        let mut reader = source.reader(index)?;
                        self.write_file(&at, &mut *reader, &run.entries[index], replace)?;
                    }
                }
                self.written.insert(item.index, at.clone());
            }
            EntryKind::Symlink(target) => {
                self.links.push((item.index, at.clone(), target.clone()));
            }
            EntryKind::Special => unreachable!("refused by the check"),
        }
        if run.roots.contains(&item.index) {
            self.report.placed.push(at);
        }
        Ok(())
    }

    /// `reader`'s bytes as the file at `at`: written under its part name, its mode and time set, renamed when
    /// whole (over what is there only where the answer was to replace it).
    fn write_file(&mut self, at: &Path, reader: &mut dyn Read, entry: &Entry, replace: bool) -> Result<(), Stop> {
        let run = self.run;
        let part_path = (0..)
            .map(|n| {
                let p = part_name(at, run.part_suffix);
                if n == 0 { p } else { PathBuf::from(format!("{}-{n}", p.display())) }
            })
            .find(|p| fs::symlink_metadata(p).is_err())
            .unwrap();
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part_path)
            .map_err(|e| io_error(&part_path, e))?;
        let part = Part(part_path);
        let mut piece = vec![0u8; PIECE.min(entry.size.max(1) as usize)];
        let start = self.progress.bytes_done;
        loop {
            if run.observer.cancelled() {
                return Err(Stop::Cancelled);
            }
            let n = match reader.read(&mut piece) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) if run.observer.cancelled() => return Err(Stop::Cancelled),
                Err(e) => {
                    self.progress.bytes_done = start;
                    return Err(crate::from_io(e).within(&entry.path).into());
                }
            };
            if n == 0 {
                break;
            }
            file.write_all(&piece[..n]).map_err(|e| {
                self.progress.bytes_done = start;
                io_error(at, e)
            })?;
            self.progress.bytes_done += n as u64;
            run.observer.progress(&self.progress);
        }
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(entry.mtime);
        // (the file closed before its mode is set and it is renamed)
        {
            let file = file;
            file.set_modified(time)
        }
        .map_err(|e| io_error(at, e))?;
        set_mode(&part.0, entry.mode)?;
        // (a name taken meanwhile isn't written over: the file takes a free one)
        let to = if !replace && fs::symlink_metadata(at).is_ok() { free_name(at) } else { at.to_path_buf() };
        part.finish(&to).map_err(|e| io_error(&to, e))?;
        Ok(())
    }
}

/// The folders of `path` (relative) under `dir` made, each one a real folder (never a link: nothing is written
/// through one, though the target had it before).
fn make_folders(dir: &Path, path: &str, made: &mut HashSet<PathBuf>) -> Result<(), Error> {
    let mut at = PathBuf::from(dir);
    for part in path.split('/').filter(|p| !p.is_empty()) {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(Error::UnsafePath(format!("{}: there and not a folder (a file or a link)", at.display())));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&at).map_err(|e| io_error(&at, e))?;
                made.insert(at.clone());
            }
            Err(e) => return Err(io_error(&at, e)),
        }
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode(at: &Path, mode: u32) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(at, fs::Permissions::from_mode(mode & 0o777)).map_err(|e| io_error(at, e))
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> Result<(), Error> {
    Ok(())
}

#[cfg(unix)]
fn symlink(target: &str, at: &Path) -> Result<(), Error> {
    std::os::unix::fs::symlink(target, at).map_err(|e| io_error(at, e))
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

#[cfg(any(feature = "zip", feature = "tar"))]
/// The archive's own checks before anything is written (the readers' own `extract`, which refuses an archive with
/// one entry it wouldn't unpack): what [`check`] refuses, and a hard link to no file before it.
fn plan(entries: &[Entry]) -> Result<(), Error> {
    for entry in entries {
        if entry.path.is_empty() && entry.kind != EntryKind::Directory {
            return Err(Error::UnsafePath(format!("{:?}: an entry without a name", entry.path)));
        }
    }
    let items: Vec<Item> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.path.is_empty())
        .map(|(index, e)| Item { index, dest: e.path.clone() })
        .collect();
    let mut refused: Vec<(usize, Stop)> = check(entries, &items).into_iter().collect();
    refused.sort_by_key(|(n, _)| *n);
    if let Some((_, Stop::Error(e))) = refused.into_iter().next() {
        return Err(e);
    }
    let mut files = HashSet::new();
    for entry in entries {
        match &entry.kind {
            EntryKind::File => {
                files.insert(entry.path.as_str());
            }
            EntryKind::HardLink(target) if !files.contains(target.as_str()) => {
                return Err(Error::UnsafePath(format!(
                    "{:?}: a hard link to {target:?}, no file before it",
                    entry.path
                )));
            }
            EntryKind::HardLink(_) => {
                files.insert(entry.path.as_str());
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(any(feature = "zip", feature = "tar"))]
/// The readers' own `extract`: `entries` unpacked into `dir` (made where it isn't; new or empty), `data(i)` the
/// bytes of entry `i` (a file's); the whole archive refused before anything is written where one entry would be.
pub(crate) fn extract<'a>(
    entries: &[Entry],
    data: impl FnMut(usize) -> Result<Cow<'a, [u8]>, Error>,
    dir: &Path,
) -> Result<(), Error> {
    struct Bytes<F>(F);
    impl<'a, F: FnMut(usize) -> Result<Cow<'a, [u8]>, Error>> DataSource for Bytes<F> {
        fn reader(&mut self, index: usize) -> Result<Box<dyn Read + '_>, Error> {
            // (owned: the reader lives no longer than the call's borrow)
            Ok(Box::new(std::io::Cursor::new((self.0)(index)?.into_owned())))
        }
    }
    plan(entries)?;
    let items: Vec<Item> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.path.is_empty())
        .map(|(index, e)| Item { index, dest: e.path.clone() })
        .collect();
    let run = Run {
        entries,
        items,
        into: dir,
        part_suffix: "part",
        observer: &crate::ops::Silent,
        fresh: true,
        roots: HashSet::new(),
    };
    match self::run(&run, &mut Bytes(data)) {
        Ok(_) => Ok(()),
        Err(Failure::Failed { error, .. }) => Err(error),
        Err(Failure::Cancelled) => Err(Error::Io("cancelled".into())),
    }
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
