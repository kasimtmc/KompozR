//! (stage 21) The trash as the freedesktop.org Trash specification (1.0) has it — what GNOME's, KDE's and the other
//! Linux file managers share —, as Raf's file manager kept it (its `raf-ops` trash, the same functions and the same
//! behaviour, so that it moves to this one as it is): the home trash (`$XDG_DATA_HOME/Trash`,
//! `~/.local/share/Trash`) for what is on the home trash's file system, a trash at the top of another file system for
//! what is on that one (`$topdir/.Trash/$uid` where `.Trash` is the administrator's — a folder, not a link, its
//! sticky bit set —, else `$topdir/.Trash-$uid`), so that putting something in the trash is always a rename. A trash
//! holds the entries under `files/` and, for each, `info/NAME.trashinfo` saying where it was (a path percent-encoded
//! as a URI's, relative to the top for a trash at a top) and when it was put there (the local time); a folder's size
//! is kept in its `directorysizes` cache (each line `size mtime name`, the mtime its info's), filled as it is listed.
//!
//! Plain Rust over the file system: the tests put things in a trash of a fake home and of a top of their own.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// A trash folder: `files/` and `info/` in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Trash {
    pub dir: PathBuf,
    /// The top of the file system the trash is at, for a trash there: its entries' paths are kept relative to it.
    /// None for the home trash (paths kept whole).
    top: Option<PathBuf>,
}

/// An entry in a trash.
#[derive(Clone, Debug, PartialEq)]
pub struct Trashed {
    /// The trash it is in.
    pub trash: Trash,
    /// Its name in the trash (its file under `files/`, its info `info/NAME.trashinfo`).
    pub name: String,
    /// Where it was.
    pub original: PathBuf,
    /// When it was put there, as the info writes it (`2026-12-26T14:32:05`, the local time).
    pub deleted: String,
    /// (stage 21) Its size in bytes: a file's, a folder's of all it holds (the trash's `directorysizes`); none where
    /// it couldn't be read.
    pub size: Option<u64>,
    /// (stage 21) Whether it is a folder (not a link to one).
    pub is_dir: bool,
}

impl Trashed {
    /// The entry itself, under the trash's `files/`.
    pub fn file(&self) -> PathBuf {
        self.trash.dir.join("files").join(&self.name)
    }

    fn info(&self) -> PathBuf {
        info_of(&self.trash.dir, &self.name)
    }
}

impl Trash {
    /// The home trash: `$XDG_DATA_HOME/Trash`, or `~/.local/share/Trash`. Made when something is put in it.
    pub fn home() -> Option<Trash> {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
        Some(Trash::at(data.join("Trash")))
    }

    /// The home trash at `dir` (a test's own).
    pub fn at(dir: PathBuf) -> Trash {
        Trash { dir, top: None }
    }

    /// The `files/` folder: what a list of the trash shows.
    pub fn files(&self) -> PathBuf {
        self.dir.join("files")
    }

    /// (stage 21) The top of the file system it is at; none for the home trash.
    pub fn top(&self) -> Option<&Path> {
        self.top.as_deref()
    }
}

/// The trashes there are: `home`, and the ones at the tops of the file systems mounted at `mounts` that exist
/// (`.Trash/$uid`, `.Trash-$uid`).
pub fn trashes(home: &Trash, mounts: &[PathBuf]) -> Vec<Trash> {
    let mut all = vec![home.clone()];
    for top in mounts {
        for dir in top_trash_dirs(top) {
            if dir.join("files").is_dir() && is_own_dir(&dir) && !all.iter().any(|t| t.dir == dir) {
                all.push(Trash { dir, top: Some(top.clone()) });
            }
        }
    }
    all
}

/// Puts `path` in the trash for its file system (the home trash for the home folder's, the one at its top for
/// another's), its info saying it was there and put there `deleted` (`YYYY-MM-DDThh:mm:ss`, the local time); its
/// place in the trash.
pub fn move_to_trash(path: &Path, home: &Trash, deleted: &str) -> io::Result<PathBuf> {
    move_to_trash_among(path, home, deleted, &[])
}

/// (stage 21) [`move_to_trash`] with the file systems' tops known: a path's top the deepest of `mounts` (the mount
/// points: [`mount_points`]) above it on its file system, else (none of them is) its highest folder still on its
/// file system.
pub fn move_to_trash_among(path: &Path, home: &Trash, deleted: &str, mounts: &[PathBuf]) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let trash = trash_for(&path, home, mounts)?;
    let files = trash.dir.join("files");
    let info = trash.dir.join("info");
    create_private_dirs(&files)?;
    create_private_dirs(&info)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| io::Error::other("no name"))?;
    let shown = match &trash.top {
        Some(top) => path.strip_prefix(top).unwrap_or(&path).to_path_buf(),
        None => path.clone(),
    };
    let is_dir = fs::symlink_metadata(&path)?.is_dir();
    let (stem, ext) = split_name(&name, is_dir);
    // (the info made first, with a name no other has: two things of one name put in the trash at once never take
    // the same place)
    for n in 1.. {
        let candidate = if n == 1 { name.clone() } else { format!("{stem} ({n}){ext}") };
        let info_path = info_of(&trash.dir, &candidate);
        let target = files.join(&candidate);
        if fs::symlink_metadata(&target).is_ok() {
            continue;
        }
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&info_path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        file.write_all(format!("[Trash Info]\nPath={}\nDeletionDate={deleted}\n", encode(&shown)).as_bytes())?;
        drop(file);
        if let Err(e) = fs::rename(&path, &target) {
            let _ = fs::remove_file(&info_path);
            return Err(e);
        }
        if is_dir {
            // (its size kept now, as the specification asks of an implementation that trashes a folder)
            let mut sizes = DirectorySizes::read(&trash.dir);
            sizes.set(&candidate, size_of(&target), mtime_of(&info_path));
            let _ = sizes.write(&trash.dir);
        }
        return Ok(target);
    }
    unreachable!()
}

/// What is in `trashes`, each entry with where it was and when it was put there (an entry without its info, or an
/// info without its entry, left out); the latest first. (stage 21) Each with its size: a folder's from the trash's
/// `directorysizes`, which is brought up to date (a folder's size counted where its line is missing or older than its
/// info, the lines of folders no longer there dropped).
pub fn list(trashes: &[Trash]) -> Vec<Trashed> {
    let mut all = Vec::new();
    for trash in trashes {
        let Ok(items) = fs::read_dir(trash.dir.join("files")) else { continue };
        let mut sizes = DirectorySizes::read(&trash.dir);
        let before = sizes.clone();
        let mut folders = Vec::new();
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let info = info_of(&trash.dir, &name);
            let Ok(text) = fs::read_to_string(&info) else { continue };
            let Some((original, deleted)) = parse_info(&text) else { continue };
            let original = match &trash.top {
                Some(top) if original.is_relative() => top.join(original),
                _ => original,
            };
            let file = item.path();
            let is_dir = fs::symlink_metadata(&file).is_ok_and(|m| m.is_dir());
            let size = if is_dir {
                folders.push(name.clone());
                let mtime = mtime_of(&info);
                match sizes.get(&name) {
                    Some((size, at)) if at >= mtime => Some(size),
                    _ => {
                        let size = size_of(&file);
                        sizes.set(&name, size, mtime);
                        size
                    }
                }
            } else {
                fs::symlink_metadata(&file).ok().map(|m| m.len())
            };
            all.push(Trashed { trash: trash.clone(), name, original, deleted, size, is_dir });
        }
        sizes.keep_only(&folders);
        if sizes != before {
            let _ = sizes.write(&trash.dir);
        }
    }
    all.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.name.cmp(&b.name)));
    all
}

/// The entry of `file` (a path under a trash's `files/`) in `trashes`, if it is one.
pub fn find(trashes: &[Trash], file: &Path) -> Option<Trashed> {
    list(trashes).into_iter().find(|t| t.file() == file)
}

/// Puts `item` back where it was (its folders made again if they are gone); fails with `AlreadyExists` when
/// something of its name is there now, leaving both as they are. Where it is.
pub fn restore(item: &Trashed) -> io::Result<PathBuf> {
    restore_to(item, &item.original)
}

/// (stage 21) Puts `item` at `path` instead (another name the user chose where its own is taken; its folders made
/// if they aren't there), as [`restore`] does: `AlreadyExists` when something is at `path`. Where it is.
pub fn restore_to(item: &Trashed, path: &Path) -> io::Result<PathBuf> {
    if fs::symlink_metadata(path).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, path.display().to_string()));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(item.file(), path)?;
    let _ = fs::remove_file(item.info());
    forget_size(item);
    Ok(path.to_path_buf())
}

/// Removes `item` for good, the entry and its info.
pub fn erase(item: &Trashed) -> io::Result<()> {
    let file = item.file();
    match fs::symlink_metadata(&file) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(&file)?,
        Ok(_) => fs::remove_file(&file)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    forget_size(item);
    match fs::remove_file(item.info()) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// (stage 21) Empties `trashes`: every entry removed for good with its info, and what a trash holds besides (an entry
/// without its info, an info without its entry, the `directorysizes` cache) too.
pub fn empty(trashes: &[Trash]) -> io::Result<()> {
    for item in list(trashes) {
        erase(&item)?;
    }
    for trash in trashes {
        for sub in ["files", "info"] {
            let Ok(entries) = fs::read_dir(trash.dir.join(sub)) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                match fs::symlink_metadata(&path) {
                    Ok(m) if m.is_dir() => fs::remove_dir_all(&path)?,
                    Ok(_) => fs::remove_file(&path)?,
                    Err(_) => {}
                }
            }
        }
        match fs::remove_file(trash.dir.join("directorysizes")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// (stage 21) The mount points of this process's file systems (`/proc/self/mountinfo`'s, their `\040` escapes
/// read), the root first; none where it can't be read.
pub fn mount_points() -> Vec<PathBuf> {
    fs::read_to_string("/proc/self/mountinfo").map(|t| mount_points_in(&t)).unwrap_or_default()
}

/// The mount points a `mountinfo` lists (its fifth field), each once.
pub fn mount_points_in(mountinfo: &str) -> Vec<PathBuf> {
    let mut points: Vec<PathBuf> = Vec::new();
    for line in mountinfo.lines() {
        let Some(field) = line.split(' ').nth(4) else { continue };
        let point = PathBuf::from(unescape_octal(field));
        if !points.contains(&point) {
            points.push(point);
        }
    }
    points
}

/// `\NNN` (octal) escapes read: what mountinfo writes a space, a tab, a line break and a backslash as.
fn unescape_octal(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 4 <= bytes.len()
            && bytes[i + 1..i + 4].iter().all(|b| (b'0'..=b'7').contains(b))
            && let Ok(v) = u8::from_str_radix(&field[i + 1..i + 4], 8)
        {
            out.push(v);
            i += 4;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// (stage 21) Now in the local time as an info writes it (`2026-12-26T14:32:05`).
pub fn now() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let t = t as libc::time_t;
    // SAFETY: `tm` is plain data, filled by localtime_r from `t` (both ours, alive across the call).
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        tm
    };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

/// (stage 21) An info's `DeletionDate` (`YYYY-MM-DDThh:mm:ss`, the local time) as milliseconds since 1970 (UTC);
/// none where it isn't one.
pub fn deletion_millis(deleted: &str) -> Option<i64> {
    let b = deleted.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| deleted.get(r)?.parse::<i32>().ok();
    // SAFETY: `tm` is plain data; mktime reads and normalizes it (ours, alive across the call).
    let secs = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tm.tm_year = n(0..4)? - 1900;
        tm.tm_mon = n(5..7)? - 1;
        tm.tm_mday = n(8..10)?;
        tm.tm_hour = n(11..13)?;
        tm.tm_min = n(14..16)?;
        tm.tm_sec = n(17..19)?;
        tm.tm_isdst = -1;
        libc::mktime(&mut tm)
    };
    (secs != -1).then_some(secs as i64 * 1000)
}

fn info_of(trash: &Path, name: &str) -> PathBuf {
    trash.join("info").join(format!("{name}.trashinfo"))
}

/// A name's stem and extension, as a copy's "(2)" goes between them: a folder's whole, a double extension
/// (`.tar.gz`) kept whole, a dot file's (`.bashrc`) all stem. (Raf's.)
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

/// The trash for `path` (absolute): the home trash when it is on the home trash's file system, otherwise the one at
/// the top of its own.
fn trash_for(path: &Path, home: &Trash, mounts: &[PathBuf]) -> io::Result<Trash> {
    let dev = fs::symlink_metadata(path)?.dev();
    // (the home trash's file system: of its folder, or the nearest folder above it that there is)
    let home_dev = home.dir.ancestors().find_map(|p| fs::metadata(p).ok()).map(|m| m.dev());
    if home_dev == Some(dev) {
        return Ok(home.clone());
    }
    let top = top_of(path, dev, mounts);
    for dir in top_trash_dirs(&top) {
        let usable =
            if fs::symlink_metadata(&dir).is_ok() { is_own_dir(&dir) } else { create_private_dir(&dir).is_ok() };
        if usable {
            return Ok(Trash { dir, top: Some(top) });
        }
    }
    Err(io::Error::new(io::ErrorKind::PermissionDenied, NoTrashOn(top)))
}

/// (stage 21) Why a move to the trash failed when the file system has no trash the user can use (inside the
/// `PermissionDenied` error, as Raf's had it: "no trash on /media/k/USB"): the top of that file system.
#[derive(Debug)]
pub struct NoTrashOn(pub PathBuf);

impl std::fmt::Display for NoTrashOn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "no trash on {}", self.0.display())
    }
}

impl std::error::Error for NoTrashOn {}

/// The top of the file system `path` (of device `dev`) is on: the deepest of `mounts` above it on that device, else
/// its highest folder still on that device.
fn top_of(path: &Path, dev: u64, mounts: &[PathBuf]) -> PathBuf {
    let mounted = mounts
        .iter()
        .filter(|m| path.starts_with(m) && fs::metadata(m).is_ok_and(|md| md.dev() == dev))
        .max_by_key(|m| m.components().count());
    if let Some(top) = mounted {
        return top.clone();
    }
    let mut top = path.to_path_buf();
    for p in path.ancestors().skip(1) {
        match fs::metadata(p) {
            Ok(m) if m.dev() == dev => top = p.to_path_buf(),
            _ => break,
        }
    }
    top
}

/// This user's id (`$uid` of the trashes' names).
fn uid() -> u32 {
    // SAFETY: getuid has no preconditions and can't fail.
    unsafe { libc::getuid() }
}

/// A file system top's trash folders for this user, as the specification tries them: `.Trash/$uid` when `.Trash` is
/// the administrator's (a folder, not a link, sticky), then `.Trash-$uid`.
fn top_trash_dirs(top: &Path) -> Vec<PathBuf> {
    let uid = uid();
    let mut dirs = Vec::new();
    let shared = top.join(".Trash");
    if let Ok(m) = fs::symlink_metadata(&shared)
        && m.is_dir()
        && m.permissions().mode() & 0o1000 != 0
    {
        dirs.push(shared.join(uid.to_string()));
    }
    dirs.push(top.join(format!(".Trash-{uid}")));
    dirs
}

/// (stage 21) Whether `dir` is a folder of this user's (not a link, not another user's: what another put there under
/// this user's name, on a stick shared with others, isn't used).
fn is_own_dir(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.uid() == uid())
}

/// A folder only its user reaches (0700, as the specification's trashes are made).
fn create_private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new().mode(0o700).create(dir)
}

/// `dir` and the folders above it that aren't there, made only their user's.
fn create_private_dirs(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new().mode(0o700).recursive(true).create(dir)
}

/// An info's `Path` and `DeletionDate`.
fn parse_info(text: &str) -> Option<(PathBuf, String)> {
    let mut lines = text.lines().map(str::trim);
    if lines.next()? != "[Trash Info]" {
        return None;
    }
    let (mut path, mut date) = (None, String::new());
    for line in lines {
        if let Some(value) = line.strip_prefix("Path=") {
            path = Some(decode(value));
        } else if let Some(value) = line.strip_prefix("DeletionDate=") {
            date = value.to_string();
        }
    }
    Some((PathBuf::from(path?), date))
}

/// A path as an info writes it: a URI's path, bytes other than letters, digits, `/` and `-_.~` as `%XX`.
fn encode(path: &Path) -> String {
    let mut out = String::new();
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => out.push(*byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A path as an info writes it, read back (`%XX` as its byte; a `%` not before two hex digits as it is).
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // (the two after a % read as bytes: they may be the start of a letter written as it is, not hex)
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(byte) =
                std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---- A trash's directorysizes ------------------------------------------------------------------------------------

/// A trash's `directorysizes` (the specification's 1.0 cache of its folders' sizes): per line a folder's size in
/// bytes, its info's mtime (seconds since 1970) when the size was counted, and its name in `files/` percent-encoded.
#[derive(Clone, Default, PartialEq, Debug)]
struct DirectorySizes(Vec<(u64, u64, String)>);

impl DirectorySizes {
    fn read(trash: &Path) -> DirectorySizes {
        let text = fs::read_to_string(trash.join("directorysizes")).unwrap_or_default();
        DirectorySizes(
            text.lines()
                .filter_map(|line| {
                    let mut parts = line.splitn(3, ' ');
                    let size = parts.next()?.parse().ok()?;
                    let mtime = parts.next()?.parse().ok()?;
                    Some((size, mtime, decode(parts.next()?)))
                })
                .collect(),
        )
    }

    /// Written whole: to a file beside it, renamed over it (a reader never sees half of it).
    fn write(&self, trash: &Path) -> io::Result<()> {
        let text: String = self.0.iter().map(|(s, m, n)| format!("{s} {m} {}\n", encode(Path::new(n)))).collect();
        let part = trash.join(format!("directorysizes.{}", std::process::id()));
        fs::write(&part, text)?;
        fs::rename(&part, trash.join("directorysizes"))
    }

    fn get(&self, name: &str) -> Option<(u64, u64)> {
        self.0.iter().find(|(_, _, n)| n == name).map(|(s, m, _)| (*s, *m))
    }

    fn set(&mut self, name: &str, size: Option<u64>, mtime: u64) {
        self.0.retain(|(_, _, n)| n != name);
        if let Some(size) = size {
            self.0.push((size, mtime, name.to_string()));
        }
    }

    fn keep_only(&mut self, names: &[String]) {
        self.0.retain(|(_, _, n)| names.contains(n));
    }
}

/// `item`'s line taken out of its trash's `directorysizes` (gone from the trash).
fn forget_size(item: &Trashed) {
    if !item.is_dir {
        return;
    }
    let mut sizes = DirectorySizes::read(&item.trash.dir);
    if sizes.get(&item.name).is_some() {
        sizes.set(&item.name, None, 0);
        let _ = sizes.write(&item.trash.dir);
    }
}

/// A file's mtime, seconds since 1970 (0 where it can't be read).
fn mtime_of(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.mtime().max(0) as u64).unwrap_or(0)
}

/// What `path` holds in bytes: a file's (or a link's own) length, a folder's of everything in it, links not followed;
/// none where it can't be read.
fn size_of(path: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_dir() {
        return Some(meta.len());
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).ok()?.flatten() {
            let Ok(m) = entry.metadata() else { continue };
            if m.is_dir() {
                stack.push(entry.path());
            } else {
                total += m.len();
            }
        }
    }
    Some(total)
}

// ---- The library's backend ---------------------------------------------------------------------------------------

/// (stage 21) The Linux backend of [`crate`]'s API: the user's home trash and the trashes at the tops of the file
/// systems mounted (as the process sees them now, read each time), each item's id its file in its trash,
/// percent-encoded ([`encode`]).
pub struct FreedesktopTrash {
    home: Trash,
    /// The file systems' tops; none: the process's mount points each time.
    mounts: Option<Vec<PathBuf>>,
}

impl FreedesktopTrash {
    /// The session's: the home trash [`Trash::home`] (none without `$XDG_DATA_HOME` and `$HOME`), every file system
    /// mounted.
    pub fn session() -> Option<FreedesktopTrash> {
        Some(FreedesktopTrash { home: Trash::home()?, mounts: None })
    }

    /// A test's: this home trash, these tops of file systems.
    pub fn at(home: Trash, mounts: Vec<PathBuf>) -> FreedesktopTrash {
        FreedesktopTrash { home, mounts: Some(mounts) }
    }

    fn mounts(&self) -> Vec<PathBuf> {
        self.mounts.clone().unwrap_or_else(mount_points)
    }

    fn all(&self) -> Vec<Trash> {
        trashes(&self.home, &self.mounts())
    }

    /// The entries of `items`, by their ids, from what the trashes hold now.
    fn entries(&self, items: &[crate::TrashItem]) -> Result<Vec<Trashed>, crate::TrashError> {
        let listed = list(&self.all());
        items
            .iter()
            .map(|i| {
                listed
                    .iter()
                    .find(|t| encode(&t.file()) == i.id)
                    .cloned()
                    .ok_or_else(|| crate::TrashError::NoSuchItem(i.id.clone()))
            })
            .collect()
    }
}

/// An io error as the API's, about `path`.
fn error_of(e: io::Error, path: &Path) -> crate::TrashError {
    match e.kind() {
        io::ErrorKind::NotFound => crate::TrashError::NotFound(path.to_path_buf()),
        io::ErrorKind::AlreadyExists => crate::TrashError::AlreadyExists(path.to_path_buf()),
        _ => crate::TrashError::Failed(format!("{}: {e}", path.display())),
    }
}

/// An entry as the API lists it.
pub fn item_of(t: &Trashed) -> crate::TrashItem {
    crate::TrashItem {
        id: encode(&t.file()),
        name: t.original.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| t.name.clone()),
        original_path: Some(t.original.clone()),
        deleted_at: deletion_millis(&t.deleted),
        size: t.size,
        is_directory: t.is_dir,
    }
}

impl crate::TrashBackend for FreedesktopTrash {
    fn is_available(&self, _: crate::TrashFeature) -> bool {
        true
    }

    fn move_to_trash(&self, paths: &[PathBuf]) -> Result<(), crate::TrashError> {
        let mounts = self.mounts();
        for path in paths {
            move_to_trash_among(path, &self.home, &now(), &mounts).map_err(|e| {
                // (no trash on its file system: none could be made there, or the one there is another's)
                if e.get_ref().is_some_and(|inner| inner.is::<NoTrashOn>()) {
                    crate::TrashError::NoTrash(path.clone())
                } else {
                    error_of(e, path)
                }
            })?;
        }
        Ok(())
    }

    fn items(&self) -> Result<Vec<crate::TrashItem>, crate::TrashError> {
        Ok(list(&self.all()).iter().map(item_of).collect())
    }

    fn restore(&self, item: &crate::TrashItem, to: Option<&Path>) -> Result<PathBuf, crate::TrashError> {
        let entry = self.entries(std::slice::from_ref(item))?.remove(0);
        let to = to.unwrap_or(&entry.original);
        restore_to(&entry, to).map_err(|e| error_of(e, to))
    }

    fn delete_permanently(&self, items: &[crate::TrashItem]) -> Result<(), crate::TrashError> {
        for entry in self.entries(items)? {
            erase(&entry).map_err(|e| error_of(e, &entry.file()))?;
        }
        Ok(())
    }

    fn empty(&self) -> Result<(), crate::TrashError> {
        empty(&self.all()).map_err(|e| crate::TrashError::Failed(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own under `base`.
    fn scratch_in(base: &Path) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let dir = base.join(format!("kompoz-trash-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn scratch() -> PathBuf {
        scratch_in(&std::env::temp_dir())
    }

    /// A folder on another file system than [`scratch`]'s (the temporary folder): the crate's own target folder, as
    /// a top of a file system of the test's own (a "mount point" it names), the system's own tops never touched.
    fn other_file_system() -> Option<PathBuf> {
        // (the test's own executable is in the target folder: target/debug/deps)
        let base = std::env::current_exe().ok()?.parent()?.to_path_buf();
        let tmp_dev = fs::metadata(std::env::temp_dir()).ok()?.dev();
        (fs::metadata(&base).ok()?.dev() != tmp_dev).then(|| scratch_in(&base))
    }

    #[test]
    fn paths_are_kept_as_uris_write_them() {
        let path = Path::new("/home/ali/Ödev notları/a&b.txt");
        assert_eq!(encode(path), "/home/ali/%C3%96dev%20notlar%C4%B1/a%26b.txt");
        assert_eq!(decode(&encode(path)), path.to_str().unwrap());
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%ğx"), "%ğx", "not hex after it: kept as it is");
    }

    #[test]
    fn an_entry_goes_to_the_trash_and_back() {
        let dir = scratch();
        let home = Trash::at(dir.join("Trash"));
        let file = dir.join("not defteri.txt");
        fs::write(&file, "x").unwrap();
        let placed = move_to_trash(&file, &home, "2026-12-26T14:32:05").unwrap();
        assert!(!file.exists());
        assert_eq!(placed, dir.join("Trash/files/not defteri.txt"));
        let info = fs::read_to_string(dir.join("Trash/info/not defteri.txt.trashinfo")).unwrap();
        assert!(
            info.contains("Path=")
                && info.contains("not%20defteri.txt")
                && info.contains("DeletionDate=2026-12-26T14:32:05")
        );
        assert_eq!(fs::metadata(dir.join("Trash/files")).unwrap().permissions().mode() & 0o777, 0o700);

        let items = list(std::slice::from_ref(&home));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].original, file);
        assert_eq!((items[0].size, items[0].is_dir), (Some(1), false));
        assert_eq!(restore(&items[0]).unwrap(), file);
        assert_eq!(fs::read_to_string(&file).unwrap(), "x");
        assert!(list(&[home]).is_empty(), "its info is gone too");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn two_of_one_name_take_two_places() {
        let dir = scratch();
        let home = Trash::at(dir.join("Trash"));
        for (folder, when) in [("a", "2026-12-26T10:00:00"), ("b", "2026-12-26T11:00:00")] {
            let file = dir.join(folder).join("rapor.txt");
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, folder).unwrap();
            move_to_trash(&file, &home, when).unwrap();
        }
        let archive = dir.join("yedek.tar.gz");
        fs::write(&archive, "").unwrap();
        move_to_trash(&archive, &home, "2026-12-26T09:00:00").unwrap();
        fs::write(&archive, "").unwrap();
        move_to_trash(&archive, &home, "2026-12-26T09:00:00").unwrap();
        let items = list(&[home]);
        let names: Vec<_> = items.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["rapor (2).txt", "rapor.txt", "yedek (2).tar.gz", "yedek.tar.gz"], "the latest first");
        assert_eq!(items[0].original, dir.join("b/rapor.txt"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_taken_place_is_not_restored_over_and_erasing_removes_a_folder() {
        let dir = scratch();
        let home = Trash::at(dir.join("Trash"));
        let folder = dir.join("Proje");
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::write(folder.join("src/main.rs"), "fn main() {}").unwrap();
        move_to_trash(&folder, &home, "2026-12-26T12:00:00").unwrap();
        fs::create_dir(&folder).unwrap();
        let item = list(std::slice::from_ref(&home)).remove(0);
        assert_eq!(restore(&item).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(item.file().join("src/main.rs").exists(), "left as it was");
        erase(&item).unwrap();
        assert!(!item.file().exists());
        assert!(list(&[home]).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_taken_place_is_restored_under_another_name() {
        let dir = scratch();
        let home = Trash::at(dir.join("Trash"));
        let file = dir.join("a.txt");
        fs::write(&file, "eski").unwrap();
        move_to_trash(&file, &home, "2026-12-26T12:00:00").unwrap();
        fs::write(&file, "yeni").unwrap();
        let item = list(std::slice::from_ref(&home)).remove(0);
        assert_eq!(restore(&item).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        let other = dir.join("a (eski).txt");
        assert_eq!(restore_to(&item, &other).unwrap(), other);
        assert_eq!(
            (fs::read_to_string(&file).unwrap(), fs::read_to_string(&other).unwrap()),
            ("yeni".into(), "eski".into())
        );
        assert!(list(&[home]).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_restored_entry_gets_its_folders_back() {
        let dir = scratch();
        let home = Trash::at(dir.join("Trash"));
        let file = dir.join("x/y/z.txt");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "z").unwrap();
        move_to_trash(&file, &home, "2026-12-26T12:00:00").unwrap();
        fs::remove_dir_all(dir.join("x")).unwrap();
        let item = list(&[home]).remove(0);
        restore(&item).unwrap();
        assert!(file.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folders_size_is_kept_in_directorysizes() {
        let dir = scratch();
        let home = Trash::at(dir.join("Trash"));
        let folder = dir.join("Fotoğraflar");
        fs::create_dir_all(folder.join("2026")).unwrap();
        fs::write(folder.join("a.jpg"), [0u8; 1000]).unwrap();
        fs::write(folder.join("2026/b.jpg"), [0u8; 234]).unwrap();
        std::os::unix::fs::symlink("/nowhere/at/all", folder.join("link")).unwrap();
        move_to_trash(&folder, &home, "2026-12-26T12:00:00").unwrap();
        let info_mtime = mtime_of(&dir.join("Trash/info/Fotoğraflar.trashinfo"));
        let link_len = "/nowhere/at/all".len() as u64;
        let sizes = fs::read_to_string(dir.join("Trash/directorysizes")).unwrap();
        assert_eq!(sizes, format!("{} {info_mtime} Foto%C4%9Fraflar\n", 1234 + link_len), "counted as it was trashed");
        let item = list(std::slice::from_ref(&home)).remove(0);
        assert_eq!((item.size, item.is_dir), (Some(1234 + link_len), true));
        // A line missing (another file manager's trash) is counted and written as the trash is listed; a stale one
        // (older than the info) counted again; a folder no longer there dropped.
        fs::write(dir.join("Trash/directorysizes"), "1 0 Foto%C4%9Fraflar\n9 9 gitti\n").unwrap();
        assert_eq!(list(std::slice::from_ref(&home))[0].size, Some(1234 + link_len));
        assert_eq!(fs::read_to_string(dir.join("Trash/directorysizes")).unwrap(), sizes);
        // Its line goes with it.
        erase(&item).unwrap();
        assert_eq!(fs::read_to_string(dir.join("Trash/directorysizes")).unwrap(), "");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_on_another_file_system_goes_to_the_trash_at_its_top() {
        let Some(top) = other_file_system() else {
            println!("(the temporary folder and the target folder are on one file system: skipped)");
            return;
        };
        let home_dir = scratch();
        let home = Trash::at(home_dir.join("Trash"));
        let mounts = vec![top.clone()];
        let uid = uid();

        // No `.Trash` at the top: `.Trash-$uid`, made only the user's, the path kept relative to the top.
        let file = top.join("Belgeler/plan.txt");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "p").unwrap();
        let placed = move_to_trash_among(&file, &home, "2026-12-26T12:00:00", &mounts).unwrap();
        let own = top.join(format!(".Trash-{uid}"));
        assert_eq!(placed, own.join("files/plan.txt"));
        assert_eq!(fs::metadata(&own).unwrap().permissions().mode() & 0o777, 0o700);
        let info = fs::read_to_string(own.join("info/plan.txt.trashinfo")).unwrap();
        assert!(info.contains("\nPath=Belgeler/plan.txt\n"), "relative to the top: {info}");
        assert!(!home.dir.exists(), "the home trash untouched");

        // The administrator's `.Trash` (sticky): `.Trash/$uid` from now on.
        let shared = top.join(".Trash");
        fs::create_dir(&shared).unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
        let second = top.join("Belgeler/ikinci.txt");
        fs::write(&second, "i").unwrap();
        let placed = move_to_trash_among(&second, &home, "2026-12-26T13:00:00", &mounts).unwrap();
        assert_eq!(placed, shared.join(format!("{uid}/files/ikinci.txt")));

        // Both listed, their places whole; the latest first.
        let all = trashes(&home, &mounts);
        assert_eq!(all.len(), 3, "home, .Trash/$uid, .Trash-$uid: {all:?}");
        let items = list(&all);
        assert_eq!(items.iter().map(|t| t.original.clone()).collect::<Vec<_>>(), [second.clone(), file.clone()]);
        assert_eq!(items[1].trash.top(), Some(top.as_path()));
        restore(&items[1]).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "p");

        // A `.Trash` that isn't sticky, or is a link, is no one's: `.Trash-$uid` again.
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(top_trash_dirs(&top), std::slice::from_ref(&own));
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
        fs::rename(&shared, top.join("gercek")).unwrap();
        std::os::unix::fs::symlink(top.join("gercek"), &shared).unwrap();
        assert_eq!(top_trash_dirs(&top), std::slice::from_ref(&own));
        let placed = move_to_trash_among(&file, &home, "2026-12-26T14:00:00", &mounts).unwrap();
        assert_eq!(placed, own.join("files/plan.txt"));

        // Emptied: every trash's entries, infos and sizes gone, the trashes themselves kept.
        empty(&trashes(&home, &mounts)).unwrap();
        assert!(list(&trashes(&home, &mounts)).is_empty());
        assert_eq!(fs::read_dir(own.join("files")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(own.join("info")).unwrap().count(), 0);
        fs::remove_dir_all(top).unwrap();
        fs::remove_dir_all(home_dir).unwrap();
    }

    #[test]
    fn the_top_is_the_deepest_mount_point_above_on_its_file_system() {
        let dir = scratch();
        let deep = dir.join("a/b");
        fs::create_dir_all(&deep).unwrap();
        let dev = fs::metadata(&deep).unwrap().dev();
        let mounts = vec![PathBuf::from("/"), dir.clone(), dir.join("a"), dir.join("elsewhere")];
        assert_eq!(top_of(&deep.join("c.txt"), dev, &mounts), dir.join("a"));
        // None named: its highest folder on its file system (Raf's way).
        let top = top_of(&deep, dev, &[]);
        assert!(deep.starts_with(&top) && fs::metadata(&top).unwrap().dev() == dev);
        assert_eq!(
            mount_points_in(
                "22 1 0:21 / / rw - ext4 /dev/x rw\n36 22 8:1 / /media/k/USB\\040Bellek rw - vfat /dev/sdb1 rw\n"
            ),
            [PathBuf::from("/"), PathBuf::from("/media/k/USB Bellek")]
        );
        assert!(mount_points().contains(&PathBuf::from("/")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn deletion_dates_are_the_local_time() {
        let now = now();
        let millis = deletion_millis(&now).unwrap();
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        assert!((since - millis).abs() < 5_000, "{now} is {millis}, now is {since}");
        assert_eq!(deletion_millis("2026-12-26"), None);
        assert_eq!(deletion_millis("yesterday at noon"), None);
    }

    #[test]
    fn another_users_trash_of_this_ones_name_is_not_used() {
        // (made by this user, so its owner can't be another here: the check of a link instead)
        let dir = scratch();
        let real = dir.join("real");
        fs::create_dir(&real).unwrap();
        let link = dir.join(format!(".Trash-{}", uid()));
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(!is_own_dir(&link));
        assert!(is_own_dir(&real));
        fs::remove_dir_all(dir).unwrap();
    }
}
