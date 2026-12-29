//! The swap step of the Windows zip's install: the verified zip copied into `<dir>\.update\` and checked against
//! its SHA256SUMS digest again (the copy is where only who may write the folder writes), unpacked there with
//! kompoz-archive (every path kept under it), then each of its files and folders moved into the program's folder:
//! what is there renamed `<name>.old` first (a running `.exe` or a loaded DLL can be renamed, not replaced), the new
//! one renamed in (`MoveFileExW`'s replace, through `std::fs::rename`). A step that fails undoes the ones before
//! it, the last first, so the folder is the old version again. What was renamed aside is listed in
//! `.update\displaced.txt` and removed at the next start ([`clean`]), once the old process ended.
//!
//! The app runs this itself where it can write the folder; in a folder that needs elevation (`Program Files`) the
//! running program is started again elevated with `--kompoz-update-apply <zip> <sha256> <dir>` ([`arguments`]),
//! which the library's register hook runs before anything else of the app ([`elevated_step`]): the swap only, its
//! exit code what the unelevated app reads ([`code`]), a failure's text in `.update\apply-error.txt`.
//!
//! Plain Rust, the same on every platform (the tests run it on Linux): Windows' own parts are `elevate.rs`.
//! Files of the old version that the new one doesn't have are kept (the zip lists nothing of the old one's, and
//! the folder may hold the user's own files).

use kompoz_crypto::sha256::Sha256;
use std::ffi::{OsStr, OsString};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

/// The argument the elevated step is started with.
pub(crate) const APPLY_ARGUMENT: &str = "--kompoz-update-apply";
/// The folder the step works in, in the program's folder (on its volume: the files are renamed, not copied).
pub(crate) const UPDATE_FOLDER: &str = ".update";
/// What was renamed aside, one path a line, relative to the program's folder, `/`-separated.
const RECORD: &str = "displaced.txt";
/// The elevated step's failure, for the unelevated app.
const ERROR_FILE: &str = "apply-error.txt";
/// The zip's copy in the update folder.
const ZIP_COPY: &str = "update.zip";
/// Where the copy is unpacked.
const UNPACKED: &str = "unpacked";
/// What a displaced file's name gets.
const OLD: &str = ".old";

/// The elevated step's exit codes.
pub(crate) mod code {
    /// The new version is in place.
    pub(crate) const DONE: u32 = 0;
    /// It failed, nothing changed: why in `.update\apply-error.txt`.
    pub(crate) const FAILED: u32 = 1;
    /// The zip's copy isn't the verified file.
    pub(crate) const MISMATCH: u32 = 2;
    /// Not the arguments it takes, or another folder than the program's.
    pub(crate) const USAGE: u32 = 64;
}

/// Why the step didn't swap.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ApplyError {
    /// The zip's copy isn't the file SHA256SUMS vouches for.
    Mismatch,
    /// The folder can't be written by this process (before anything changed): the step goes elevated.
    NotWritable(PathBuf),
    /// Anything else, nothing changed (each step undone): what.
    Failed(String),
}

/// One swap: the verified zip, its SHA-256, the program's folder and the program's file name (`raf.exe`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Apply {
    pub zip: PathBuf,
    pub sha256: [u8; 32],
    pub dir: PathBuf,
    pub program: OsString,
}

/// The new version from `a.zip` swapped into `a.dir`. Nothing changed unless it ends well.
pub(crate) fn apply(a: &Apply) -> Result<(), ApplyError> {
    let update = a.dir.join(UPDATE_FOLDER);
    // (what the last update left, where it can go now; what can't stays listed)
    let left = clean(&a.dir);
    let early = |path: &Path, e: std::io::Error| match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => ApplyError::NotWritable(a.dir.clone()),
        _ => ApplyError::Failed(format!("{}: {e}", path.display())),
    };
    match std::fs::symlink_metadata(&update) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&update).map_err(|e| early(&update, e))?,
        Ok(_) => std::fs::remove_file(&update).map_err(|e| early(&update, e))?,
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(early(&update, e)),
    }
    std::fs::create_dir(&update).map_err(|e| early(&update, e))?;
    write_record(&a.dir, &left)?;

    let copy = update.join(ZIP_COPY);
    std::fs::copy(&a.zip, &copy).map_err(|e| failed(&a.zip, e))?;
    if file_sha256(&copy).map_err(|e| failed(&copy, e))? != a.sha256 {
        let _ = std::fs::remove_file(&copy);
        return Err(ApplyError::Mismatch);
    }
    let unpacked = update.join(UNPACKED);
    let zip = kompoz_archive::zip::ZipReader::open(&copy).map_err(|e| ApplyError::Failed(e.to_string()))?;
    zip.extract(&unpacked).map_err(|e| ApplyError::Failed(e.to_string()))?;
    drop(zip);
    let root = root_of(&unpacked, &a.program)?;
    let displaced = swap(&root, &a.dir)?;
    let mut all = left;
    all.extend(displaced);
    write_record(&a.dir, &all)?;
    // (what is left of the staging: the folders the files were moved out of, the copy)
    let _ = std::fs::remove_dir_all(&unpacked);
    let _ = std::fs::remove_file(&copy);
    Ok(())
}

fn failed(path: &Path, e: std::io::Error) -> ApplyError {
    ApplyError::Failed(format!("{}: {e}", path.display()))
}

/// The SHA-256 of the file at `path`, read a mebibyte at a time.
pub(crate) fn file_sha256(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(hash.digest());
        }
        hash.update(&buffer[..n]);
    }
}

/// The folder of the unpacked zip that is the new version: the one holding `program` — the zip's top (the
/// packager's `<pkg>-<v>-windows-<arch>\`), or the zip itself where its files are at its top.
fn root_of(unpacked: &Path, program: &OsStr) -> Result<PathBuf, ApplyError> {
    if unpacked.join(program).is_file() {
        return Ok(unpacked.to_path_buf());
    }
    let entries: Vec<_> = std::fs::read_dir(unpacked).map_err(|e| failed(unpacked, e))?.flatten().collect();
    if let [one] = entries.as_slice()
        && one.file_type().is_ok_and(|t| t.is_dir())
        && one.path().join(program).is_file()
    {
        return Ok(one.path());
    }
    Err(ApplyError::Failed(format!("the zip has no {} at its top or in its one folder", program.to_string_lossy())))
}

/// One step of a swap, as it is undone.
enum Step {
    /// What was at `at` renamed to `old`.
    Displaced { at: PathBuf, old: PathBuf },
    /// The new `from` renamed to `to`.
    Placed { from: PathBuf, to: PathBuf },
}

/// The new version's tree `root` moved into `dir`, file by file (a folder new to `dir` at once); what was there
/// renamed aside. Each step undone where one fails. The displaced paths, relative to `dir`.
fn swap(root: &Path, dir: &Path) -> Result<Vec<String>, ApplyError> {
    let mut done = Vec::new();
    match place(root, dir, "", &mut done) {
        Ok(()) => Ok(done
            .iter()
            .filter_map(|step| match step {
                Step::Displaced { old, .. } => relative(dir, old),
                Step::Placed { .. } => None,
            })
            .collect()),
        Err(why) => {
            let undone = undo(&done);
            Err(ApplyError::Failed(match undone {
                Ok(()) => why,
                Err(also) => format!("{why}; undoing it: {also}"),
            }))
        }
    }
}

/// `src`'s entries moved into `dst` (`rel` its path under the program's folder).
fn place(src: &Path, dst: &Path, rel: &str, done: &mut Vec<Step>) -> Result<(), String> {
    let mut entries: Vec<_> =
        std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        if rel.is_empty() && name.to_string_lossy().eq_ignore_ascii_case(UPDATE_FOLDER) {
            return Err(format!("the zip has a {UPDATE_FOLDER} of its own"));
        }
        let from = entry.path();
        let to = dst.join(&name);
        let child = if rel.is_empty() {
            name.to_string_lossy().into_owned()
        } else {
            format!("{rel}/{}", name.to_string_lossy())
        };
        let is_dir = std::fs::symlink_metadata(&from).map_err(|e| format!("{}: {e}", from.display()))?.is_dir();
        match std::fs::symlink_metadata(&to) {
            // (a folder in both: its entries one by one)
            Ok(there) if is_dir && there.is_dir() => place(&from, &to, &child, done)?,
            Ok(_) => {
                let old = free_old_name(&to)?;
                std::fs::rename(&to, &old).map_err(|e| format!("{}: renamed aside: {e}", to.display()))?;
                done.push(Step::Displaced { at: to.clone(), old });
                std::fs::rename(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
                done.push(Step::Placed { from, to });
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                std::fs::rename(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
                done.push(Step::Placed { from, to });
            }
            Err(e) => return Err(format!("{}: {e}", to.display())),
        }
    }
    Ok(())
}

/// A name to rename `at` aside to: `<name>.old`, removing an earlier one where it can go, else `<name>.old1` …
fn free_old_name(at: &Path) -> Result<PathBuf, String> {
    let name = at.file_name().unwrap_or_default().to_string_lossy().into_owned();
    for n in 0..100 {
        let suffix = if n == 0 { OLD.to_string() } else { format!("{OLD}{n}") };
        let old = at.with_file_name(format!("{name}{suffix}"));
        match std::fs::symlink_metadata(&old) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(old),
            Err(_) => continue,
            Ok(meta) => {
                let removed = if meta.is_dir() { std::fs::remove_dir_all(&old) } else { std::fs::remove_file(&old) };
                if removed.is_ok() {
                    return Ok(old);
                }
            }
        }
    }
    Err(format!("{}: no free name to rename it aside to", at.display()))
}

/// The steps undone, the last first.
fn undo(done: &[Step]) -> Result<(), String> {
    let mut errors = Vec::new();
    for step in done.iter().rev() {
        let (from, to) = match step {
            Step::Placed { from, to } => (to, from),
            Step::Displaced { at, old } => (old, at),
        };
        if let Err(e) = std::fs::rename(from, to) {
            errors.push(format!("{} back to {}: {e}", from.display(), to.display()));
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

/// `path` relative to `dir`, `/`-separated.
fn relative(dir: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(dir).ok()?;
    let parts: Vec<String> = rest.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A line of the record that is a displaced path under the folder: relative, no `..`, no drive, a name with
/// `.old` in it (nothing else is ever removed).
fn record_line_ok(line: &str) -> bool {
    let parts: Vec<&str> = line.split('/').collect();
    !line.is_empty()
        && !line.contains(['\\', ':', '\0'])
        && parts.iter().all(|p| !p.is_empty() && *p != "." && *p != "..")
        && parts.last().is_some_and(|last| last.contains(OLD))
}

fn record_path(dir: &Path, line: &str) -> PathBuf {
    line.split('/').fold(dir.to_path_buf(), |path, part| path.join(part))
}

fn write_record(dir: &Path, lines: &[String]) -> Result<(), ApplyError> {
    let record = dir.join(UPDATE_FOLDER).join(RECORD);
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&record, text).map_err(|e| failed(&record, e))
}

/// What earlier updates left in the program's folder `dir` removed, as far as it can be (the old version's files
/// once its process ended; nothing where this process can't write the folder): the record's paths, then the update
/// folder. What is still there, listed again.
pub(crate) fn clean(dir: &Path) -> Vec<String> {
    let update = dir.join(UPDATE_FOLDER);
    let record = update.join(RECORD);
    let text = match std::fs::read_to_string(&record) {
        Ok(text) => text,
        Err(_) => {
            // (an update that ended before its record: its staging only)
            if update.is_dir() {
                let _ = std::fs::remove_dir_all(&update);
            }
            return Vec::new();
        }
    };
    let mut left = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| record_line_ok(l)) {
        let path = record_path(dir, line);
        let removed = match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
        if removed.is_err() {
            left.push(line.to_string());
        }
    }
    if left.is_empty() {
        let _ = std::fs::remove_dir_all(&update);
    } else {
        let _ = write_record(dir, &left);
    }
    left
}

/// The elevated step's arguments (after the program): `--kompoz-update-apply <zip> <sha256 in hex> <dir>`.
pub(crate) fn arguments(a: &Apply) -> Vec<OsString> {
    vec![APPLY_ARGUMENT.into(), a.zip.clone().into(), hex(&a.sha256).into(), a.dir.clone().into()]
}

/// The step's zip, digest and folder from the program's arguments (after the program itself); none where they
/// aren't the step's.
pub(crate) fn parse(args: &[OsString]) -> Option<(PathBuf, [u8; 32], PathBuf)> {
    let [flag, zip, digest, dir] = args else { return None };
    if flag != APPLY_ARGUMENT {
        return None;
    }
    let digest = unhex(digest.to_str()?)?;
    let (zip, dir) = (PathBuf::from(zip), PathBuf::from(dir));
    (zip.is_absolute() && dir.is_absolute()).then_some((zip, digest, dir))
}

/// Whether the program's arguments ask for the elevated step.
pub(crate) fn asks_for_step(args: &[OsString]) -> bool {
    args.first().is_some_and(|a| a == APPLY_ARGUMENT)
}

/// The elevated step, as the program started with `args` (after itself) at `program` runs it: its exit code. The
/// folder must be the program's own (it swaps nothing else).
pub(crate) fn elevated_step(args: &[OsString], program: &Path) -> u32 {
    let Some((zip, sha256, dir)) = parse(args) else { return code::USAGE };
    let (Some(own), Some(name)) = (program.parent(), program.file_name()) else { return code::USAGE };
    let same = match (std::fs::canonicalize(own), std::fs::canonicalize(&dir)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same {
        return code::USAGE;
    }
    let step = Apply { zip, sha256, dir: dir.clone(), program: name.to_os_string() };
    let (code, message) = match apply(&step) {
        Ok(()) => return code::DONE,
        Err(ApplyError::Mismatch) => (code::MISMATCH, "the zip's copy isn't the verified file".to_string()),
        Err(ApplyError::NotWritable(p)) => (code::FAILED, format!("{}: not writable, elevated too", p.display())),
        Err(ApplyError::Failed(m)) => (code::FAILED, m),
    };
    let update = dir.join(UPDATE_FOLDER);
    let _ = std::fs::create_dir_all(&update);
    let _ = std::fs::write(update.join(ERROR_FILE), message);
    code
}

/// The elevated step's failure as it wrote it (none where it wrote none).
pub(crate) fn step_error(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(UPDATE_FOLDER).join(ERROR_FILE)).ok().filter(|m| !m.trim().is_empty())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in bytes.chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

/// One argument written for Windows' command line as `CommandLineToArgvW` (and the C runtime) reads it back:
/// as it is where it has no space, tab or quote, else quoted, a quote and the backslashes before it escaped.
pub(crate) fn quote_argument(arg: &[u16], out: &mut Vec<u16>) {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    let plain = !arg.is_empty() && !arg.iter().any(|&c| matches!(c, 0x20 | 0x09 | 0x0a | 0x0b | QUOTE));
    if plain {
        out.extend_from_slice(arg);
        return;
    }
    out.push(QUOTE);
    let mut backslashes = 0usize;
    for &c in arg {
        match c {
            BACKSLASH => backslashes += 1,
            QUOTE => {
                out.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2 + 1));
                out.push(QUOTE);
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n(BACKSLASH, backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
    out.push(QUOTE);
}

/// The arguments as one command line (UTF-16, no NUL), each quoted as [`quote_argument`] says.
pub(crate) fn command_line(args: &[Vec<u16>]) -> Vec<u16> {
    let mut out = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            out.push(b' ' as u16);
        }
        quote_argument(arg, &mut out);
    }
    out
}

/// A path as Windows' shell and `CreateProcessW` take it: a canonical path's `\\?\C:\…` as `C:\…`, its
/// `\\?\UNC\server\share\…` as `\\server\share\…` (others as they are).
pub(crate) fn plain_path(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else { return path.to_path_buf() };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kompoz_archive::write::{Entry, Kind};

    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub(crate) fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("kompoz-updater-win-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }

        pub(crate) fn write(&self, rel: &str, text: &str) {
            let at = self.0.join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }

        pub(crate) fn read(&self, rel: &str) -> Option<String> {
            std::fs::read_to_string(self.0.join(rel)).ok()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            #[cfg(unix)]
            for dir in [self.0.join("app"), self.0.join("app/zz")] {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The packager's zip of the new version (`raf-0.2.0-windows-x86_64\` at its top): its files, and its digest.
    pub(crate) fn zip_of(at: &Path, files: &[(&str, &str)]) -> [u8; 32] {
        let top = "raf-0.2.0-windows-x86_64";
        let mut entries = vec![Entry { path: top.into(), kind: Kind::Dir }];
        let mut folders = std::collections::BTreeSet::new();
        for (path, _) in files {
            let mut parts: Vec<&str> = path.split('/').collect();
            parts.pop();
            for n in 1..=parts.len() {
                folders.insert(parts[..n].join("/"));
            }
        }
        for folder in folders {
            entries.push(Entry { path: format!("{top}/{folder}"), kind: Kind::Dir });
        }
        for (path, text) in files {
            entries.push(Entry {
                path: format!("{top}/{path}"),
                kind: Kind::Bytes { mode: 0o644, data: text.as_bytes().to_vec() },
            });
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let bytes = kompoz_archive::write::zip(&entries).unwrap();
        std::fs::write(at, &bytes).unwrap();
        kompoz_crypto::sha256::sha256(&bytes)
    }

    /// The old version in `<folder>\app\`, the user's file beside it.
    pub(crate) fn old_version(f: &Folder) {
        f.write("app/raf.exe", "old exe");
        f.write("app/kompoz.dll", "old dll");
        f.write("app/data/a.txt", "old a");
        f.write("app/data/gone.txt", "only in the old");
        f.write("app/notes", "a file the new one makes a folder");
        f.write("app/user.cfg", "the user's");
    }

    pub(crate) const NEW: [(&str, &str); 6] = [
        ("raf.exe", "new exe"),
        ("kompoz.dll", "new dll"),
        ("data/a.txt", "new a"),
        ("data/b.txt", "new b"),
        ("notes/readme.txt", "now a folder"),
        ("licenses/LICENSE", "new license"),
    ];

    fn step(f: &Folder, sha256: [u8; 32]) -> Apply {
        Apply { zip: f.0.join("raf.zip"), sha256, dir: f.0.join("app"), program: "raf.exe".into() }
    }

    #[test]
    fn the_new_version_is_swapped_in_and_the_old_ones_files_go_at_the_next_start() {
        let f = Folder::new("swap");
        old_version(&f);
        let sha = zip_of(&f.0.join("raf.zip"), &NEW);
        apply(&step(&f, sha)).unwrap();
        for (path, text) in NEW {
            assert_eq!(f.read(&format!("app/{path}")).as_deref(), Some(text), "{path}");
        }
        // The old one's renamed aside, listed; the user's file and the old one's own kept.
        assert_eq!(f.read("app/raf.exe.old").as_deref(), Some("old exe"));
        assert_eq!(f.read("app/notes.old").as_deref(), Some("a file the new one makes a folder"));
        assert_eq!(f.read("app/user.cfg").as_deref(), Some("the user's"));
        assert_eq!(f.read("app/data/gone.txt").as_deref(), Some("only in the old"));
        let record = f.read("app/.update/displaced.txt").unwrap();
        let mut lines: Vec<&str> = record.lines().collect();
        lines.sort();
        assert_eq!(lines, ["data/a.txt.old", "kompoz.dll.old", "notes.old", "raf.exe.old"]);
        assert!(!f.0.join("app/.update/unpacked").exists() && !f.0.join("app/.update/update.zip").exists());

        // The next start: the old files and the update folder gone.
        assert!(clean(&f.0.join("app")).is_empty());
        for gone in ["raf.exe.old", "kompoz.dll.old", "data/a.txt.old", "notes.old", ".update"] {
            assert!(!f.0.join("app").join(gone).exists(), "{gone}");
        }
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("new exe"));
        assert_eq!(f.read("app/user.cfg").as_deref(), Some("the user's"));

        // A second update over it: the same again (no `.old` left from before to be in the way).
        let sha = zip_of(&f.0.join("raf.zip"), &[("raf.exe", "newer exe")]);
        apply(&step(&f, sha)).unwrap();
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("newer exe"));
        assert_eq!(f.read("app/raf.exe.old").as_deref(), Some("new exe"));
    }

    #[test]
    fn a_copy_that_isnt_the_verified_file_or_a_zip_without_the_program_changes_nothing() {
        let f = Folder::new("refused");
        old_version(&f);
        let mut sha = zip_of(&f.0.join("raf.zip"), &NEW);
        sha[0] ^= 1;
        assert_eq!(apply(&step(&f, sha)), Err(ApplyError::Mismatch));
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("old exe"));
        assert!(!f.0.join("app/raf.exe.old").exists());

        let sha = zip_of(&f.0.join("raf.zip"), &[("other.exe", "x")]);
        let Err(ApplyError::Failed(why)) = apply(&step(&f, sha)) else { panic!("applied") };
        assert!(why.contains("no raf.exe"), "{why}");
        let sha = zip_of(&f.0.join("raf.zip"), &[("raf.exe", "x"), (".update/x", "y")]);
        let Err(ApplyError::Failed(why)) = apply(&step(&f, sha)) else { panic!("applied") };
        assert!(why.contains(".update of its own"), "{why}");
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("old exe"));
        // (nothing was displaced: the next start removes the staging only)
        assert!(clean(&f.0.join("app")).is_empty());
        assert!(!f.0.join("app/.update").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_step_that_fails_undoes_the_ones_before_it() {
        use std::os::unix::fs::PermissionsExt;
        let f = Folder::new("undo");
        old_version(&f);
        f.write("app/zz/locked.txt", "old locked");
        let zz = f.0.join("app/zz");
        std::fs::set_permissions(&zz, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(zz.join("probe"), "").is_ok() {
            // (run as root: the folder can't be locked)
            return;
        }
        let mut files = NEW.to_vec();
        files.push(("zz/locked.txt", "new locked"));
        let sha = zip_of(&f.0.join("raf.zip"), &files);
        let Err(ApplyError::Failed(why)) = apply(&step(&f, sha)) else { panic!("applied") };
        assert!(why.contains("locked.txt"), "{why}");
        // Everything before it back as it was (`raf.exe` and the rest came before `zz/`).
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("old exe"));
        assert_eq!(f.read("app/kompoz.dll").as_deref(), Some("old dll"));
        assert_eq!(f.read("app/data/a.txt").as_deref(), Some("old a"));
        assert_eq!(f.read("app/notes").as_deref(), Some("a file the new one makes a folder"));
        assert!(!f.0.join("app/data/b.txt").exists() && !f.0.join("app/licenses").exists());
        assert!(!f.0.join("app/raf.exe.old").exists() && !f.0.join("app/notes.old").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_this_process_cant_write_is_the_elevated_steps() {
        use std::os::unix::fs::PermissionsExt;
        let f = Folder::new("elevated");
        old_version(&f);
        let app = f.0.join("app");
        let sha = zip_of(&f.0.join("raf.zip"), &NEW);
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(app.join("probe"), "").is_ok() {
            return;
        }
        assert_eq!(apply(&step(&f, sha)), Err(ApplyError::NotWritable(app.clone())));
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("old exe"));

        // The step elevated ("an administrator": the folder writable again), from its command line.
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        let args = arguments(&step(&f, sha));
        assert_eq!(elevated_step(&args, &app.join("raf.exe")), code::DONE);
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("new exe"));
        // Not the program's own folder, or not its arguments: refused.
        let elsewhere = f.0.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        assert_eq!(elevated_step(&args, &elsewhere.join("raf.exe")), code::USAGE);
        assert_eq!(elevated_step(&args[..3], &app.join("raf.exe")), code::USAGE);
        // Its failure told through the folder.
        let mut bad = sha;
        bad[31] ^= 1;
        assert_eq!(elevated_step(&arguments(&step(&f, bad)), &app.join("raf.exe")), code::MISMATCH);
        assert!(step_error(&app).unwrap().contains("isn't the verified file"));
    }

    #[test]
    fn the_record_removes_only_displaced_paths_under_the_folder() {
        let f = Folder::new("record");
        f.write("app/raf.exe", "new");
        f.write("app/raf.exe.old", "old");
        f.write("app/sub/x.dll.old", "old");
        f.write("outside.old", "not ours");
        f.write("app/keep.txt", "not displaced");
        f.write(
            "app/.update/displaced.txt",
            "raf.exe.old\nsub/x.dll.old\n../outside.old\n/etc/x.old\nkeep.txt\nC:/x.old\nsub\\y.old\n\n",
        );
        assert!(clean(&f.0.join("app")).is_empty());
        assert!(!f.0.join("app/raf.exe.old").exists() && !f.0.join("app/sub/x.dll.old").exists());
        assert_eq!(f.read("outside.old").as_deref(), Some("not ours"));
        assert_eq!(f.read("app/keep.txt").as_deref(), Some("not displaced"));
        assert!(!f.0.join("app/.update").exists());
        // Nothing to clean: nothing done.
        assert!(clean(&f.0.join("app")).is_empty());
    }

    #[test]
    fn the_steps_arguments_round_trip_through_a_command_line() {
        let base = std::env::temp_dir();
        let a = Apply {
            zip: base.join("Ayşe Kaya").join("AppData").join("raf-0.2.0-windows-x86_64.zip"),
            sha256: [0xab; 32],
            dir: base.join("Program Files").join("Raf"),
            program: "raf.exe".into(),
        };
        let args = arguments(&a);
        assert!(asks_for_step(&args));
        assert_eq!(parse(&args), Some((a.zip.clone(), a.sha256, a.dir.clone())));
        let wide: Vec<Vec<u16>> = args.iter().map(|a| a.to_str().unwrap().encode_utf16().collect()).collect();
        let line = String::from_utf16(&command_line(&wide)).unwrap();
        let back: Vec<OsString> = command_line_to_argv(&line).into_iter().map(OsString::from).collect();
        assert_eq!(back, args);
        // Not the step's.
        assert_eq!(parse(&["--open".into()]), None);
        assert!(!asks_for_step(&["--open".into()]));
        let mut short = args.clone();
        short[2] = "abcd".into();
        assert_eq!(parse(&short), None);
        let mut relative = args.clone();
        relative[3] = "Raf".into();
        assert_eq!(parse(&relative), None);
    }

    /// `CommandLineToArgvW`'s rules (for the arguments after the program), as Microsoft documents them.
    fn command_line_to_argv(line: &str) -> Vec<String> {
        let mut out = Vec::new();
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
                i += 1;
            }
            if i >= chars.len() {
                break;
            }
            let mut arg = String::new();
            let mut quoted = false;
            while i < chars.len() && (quoted || (chars[i] != ' ' && chars[i] != '\t')) {
                let mut backslashes = 0;
                while i < chars.len() && chars[i] == '\\' {
                    backslashes += 1;
                    i += 1;
                }
                if i < chars.len() && chars[i] == '"' {
                    arg.extend(std::iter::repeat_n('\\', backslashes / 2));
                    if backslashes % 2 == 1 {
                        arg.push('"');
                    } else if quoted && i + 1 < chars.len() && chars[i + 1] == '"' {
                        arg.push('"');
                        i += 1;
                    } else {
                        quoted = !quoted;
                    }
                    i += 1;
                } else {
                    arg.extend(std::iter::repeat_n('\\', backslashes));
                    if i < chars.len() && (quoted || (chars[i] != ' ' && chars[i] != '\t')) {
                        arg.push(chars[i]);
                        i += 1;
                    }
                }
            }
            out.push(arg);
        }
        out
    }

    #[test]
    fn arguments_are_quoted_as_windows_reads_them() {
        let quoted = |a: &str| {
            let mut out = Vec::new();
            quote_argument(&a.encode_utf16().collect::<Vec<_>>(), &mut out);
            String::from_utf16(&out).unwrap()
        };
        assert_eq!(quoted(r"C:\Raf\raf.zip"), r"C:\Raf\raf.zip");
        assert_eq!(quoted(r"C:\Program Files\Raf"), r#""C:\Program Files\Raf""#);
        assert_eq!(quoted(r"C:\Program Files\Raf\"), r#""C:\Program Files\Raf\\""#);
        assert_eq!(quoted(r#"a "b" c"#), r#""a \"b\" c""#);
        assert_eq!(quoted(r#"x\"y z"#), r#""x\\\"y z""#);
        assert_eq!(quoted(""), r#""""#);
        for arg in [r"C:\Program Files\Raf\", r#"a "b" c"#, r#"x\"y z"#, "", r"\\server\share\x y", "tab\there"] {
            assert_eq!(command_line_to_argv(&quoted(arg)), vec![arg.to_string()], "{arg:?}");
        }
    }

    #[test]
    fn canonical_paths_are_written_plainly() {
        assert_eq!(
            plain_path(Path::new(r"\\?\C:\Program Files\Raf\raf.exe")),
            Path::new(r"C:\Program Files\Raf\raf.exe")
        );
        assert_eq!(plain_path(Path::new(r"\\?\UNC\server\share\Raf")), Path::new(r"\\server\share\Raf"));
        assert_eq!(plain_path(Path::new(r"\\?\Volume{x}\Raf")), Path::new(r"\\?\Volume{x}\Raf"));
        assert_eq!(plain_path(Path::new(r"C:\Raf")), Path::new(r"C:\Raf"));
    }

    #[test]
    fn digests_in_hex_both_ways() {
        let digest: [u8; 32] = std::array::from_fn(|i| i as u8 * 7);
        assert_eq!(unhex(&hex(&digest)), Some(digest));
        assert_eq!(unhex(&"g".repeat(64)), None);
        assert_eq!(unhex("00"), None);
    }

    /// (What the next test runs as its "app": a process that runs a while from its `.exe`.)
    #[test]
    #[ignore = "the running program of the_running_exe_is_renamed_aside_and_replaced"]
    fn a_running_program() {
        std::thread::sleep(std::time::Duration::from_secs(30));
    }

    /// Windows: the running `.exe` (its image mapped by a live process) renamed aside and replaced.
    #[cfg(windows)]
    #[test]
    fn the_running_exe_is_renamed_aside_and_replaced() {
        let f = Folder::new("running");
        old_version(&f);
        std::fs::copy(std::env::current_exe().unwrap(), f.0.join("app/raf.exe")).unwrap();
        let mut running = std::process::Command::new(f.0.join("app/raf.exe"))
            .args(["--ignored", "--exact", "install::windows::apply::tests::a_running_program"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        // (replacing it in place is refused while it runs: what the rename aside is for)
        assert!(std::fs::write(f.0.join("app/raf.exe"), "x").is_err(), "the running .exe was writable");
        let sha = zip_of(&f.0.join("raf.zip"), &NEW);
        let result = apply(&step(&f, sha));
        let _ = running.kill();
        let _ = running.wait();
        result.unwrap();
        assert_eq!(f.read("app/raf.exe").as_deref(), Some("new exe"));
        assert!(f.0.join("app/raf.exe.old").is_file());
        // Its process ended: the next start removes it.
        assert!(clean(&f.0.join("app")).is_empty());
        assert!(!f.0.join("app/raf.exe.old").exists());
    }
}
