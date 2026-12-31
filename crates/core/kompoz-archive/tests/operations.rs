//! [`Archive`] and [`create`] as a file manager uses them: archives made of a tree and read back (by this crate
//! and, where they are installed, by `unzip`, `bsdtar`, `7z`, `tar`, `zstd` and `xz`), listed like a folder,
//! unpacked whole, by a selection, into what is there already; progress, cancelling, the answers to errors and to
//! names taken; and what must be refused (links and paths leaving the folder, zip bombs).

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use kompoz_archive::ops::{Answer, Conflict, Decision, ErrorAnswer, Failure, Observer, Progress, Silent};
use kompoz_archive::{Archive, CreateOptions, EntryKind, Error, ExtractOptions, Format, Limits, create};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-archive-ops").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn tool(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|p| p.join(name)).find(|p| p.is_file())
}

fn big() -> Vec<u8> {
    (0..300_000u32).flat_map(|n| format!("{} ", n % 1000).into_bytes()).collect()
}

/// The tree an archive is made of: `src/project/` with a program, a text, a big file, an empty folder, a nested
/// file and (Unix) a link to the text; its files' times at 1700000000.
fn tree(root: &Path) -> PathBuf {
    let top = root.join("project");
    fs::create_dir_all(top.join("bin")).unwrap();
    fs::create_dir_all(top.join("docs/deep/er")).unwrap();
    fs::create_dir_all(top.join("empty")).unwrap();
    fs::write(top.join("bin/run"), "#!/bin/sh\necho hi\n").unwrap();
    fs::write(top.join("docs/readme.txt"), "hello\n").unwrap();
    fs::write(top.join("docs/deep/er/note.txt"), "deep\n").unwrap();
    fs::write(top.join("big.txt"), big()).unwrap();
    fs::write(top.join("empty.txt"), "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(top.join("bin/run"), fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("docs/readme.txt", top.join("link")).unwrap();
    }
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    for f in ["bin/run", "docs/readme.txt", "docs/deep/er/note.txt", "big.txt", "empty.txt"] {
        fs::File::options().write(true).open(top.join(f)).unwrap().set_modified(time).unwrap();
    }
    top
}

/// Whether `dir/project` is the tree [`tree`] makes.
fn check_tree(dir: &Path, what: &str) {
    let top = dir.join("project");
    assert_eq!(fs::read(top.join("bin/run")).unwrap(), b"#!/bin/sh\necho hi\n", "{what}");
    assert_eq!(fs::read(top.join("docs/readme.txt")).unwrap(), b"hello\n", "{what}");
    assert_eq!(fs::read(top.join("docs/deep/er/note.txt")).unwrap(), b"deep\n", "{what}");
    assert!(fs::read(top.join("big.txt")).unwrap() == big(), "{what}");
    assert_eq!(fs::read(top.join("empty.txt")).unwrap(), b"", "{what}");
    assert!(top.join("empty").is_dir(), "{what}");
    let mtime = fs::metadata(top.join("docs/readme.txt")).unwrap().modified().unwrap();
    assert_eq!(mtime.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), 1_700_000_000, "{what}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(top.join("bin/run")).unwrap().permissions().mode() & 0o777, 0o755, "{what}");
        assert_eq!(fs::read_link(top.join("link")).unwrap(), Path::new("docs/readme.txt"), "{what}");
    }
    // (no part file left)
    for entry in walk(dir) {
        assert!(!entry.file_name().unwrap().to_string_lossy().ends_with(".part"), "{what}: {}", entry.display());
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if fs::symlink_metadata(&path).unwrap().is_dir() {
            out.extend(walk(&path));
        }
        out.push(path);
    }
    out
}

const FORMATS: [(Format, &str); 5] = [
    (Format::Zip, "zip"),
    (Format::Tar, "tar"),
    (Format::TarGz, "tar.gz"),
    (Format::TarXz, "tar.xz"),
    (Format::TarZst, "tar.zst"),
];

/// An observer that records what it is told.
#[derive(Default)]
struct Recorder {
    progress: RefCell<Vec<Progress>>,
    conflicts: RefCell<Vec<Conflict>>,
    errors: RefCell<Vec<(PathBuf, Error)>>,
    answer: Cell<Option<Decision>>,
    on_error: Cell<Option<ErrorAnswer>>,
    /// Cancelled once it has been told this many progresses.
    cancel_after: Cell<Option<usize>>,
}

impl Observer for Recorder {
    fn progress(&self, progress: &Progress) {
        self.progress.borrow_mut().push(progress.clone());
    }
    fn conflict(&self, conflict: &Conflict) -> Decision {
        self.conflicts.borrow_mut().push(conflict.clone());
        self.answer.get().unwrap_or(Decision { answer: Answer::KeepBoth, for_all: false })
    }
    fn error(&self, path: &Path, error: &Error) -> ErrorAnswer {
        self.errors.borrow_mut().push((path.to_path_buf(), error.clone()));
        let answer = self.on_error.get().unwrap_or(ErrorAnswer::Abort);
        // (a retry answered once: then skipped)
        if answer == ErrorAnswer::Retry {
            self.on_error.set(Some(ErrorAnswer::Skip));
        }
        answer
    }
    fn cancelled(&self) -> bool {
        self.cancel_after.get().is_some_and(|n| self.progress.borrow().len() >= n)
    }
}

#[test]
fn archives_made_of_a_tree_are_read_back_whole() {
    let dir = scratch("round-trip");
    let top = tree(&dir.join("src"));
    for (format, ext) in FORMATS {
        assert!(format.is_available() && format.can_create(), "{ext}");
        let target = dir.join(format!("out.{ext}"));
        let observer = Recorder::default();
        let report = create(std::slice::from_ref(&top), &target, format, &CreateOptions::default(), &observer).unwrap();
        assert_eq!(report.placed, std::slice::from_ref(&target), "{ext}");
        assert_eq!(report.skipped, 0);
        let last = observer.progress.borrow().last().cloned().unwrap();
        assert_eq!((last.items_done, last.bytes_done), (last.items_total, last.bytes_total), "{ext}");
        assert!(last.bytes_total > 1_000_000);
        // (no part file left beside it)
        assert_eq!(
            fs::read_dir(&dir)
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with('.'))
                .count(),
            0
        );

        let archive = Archive::open(&target).unwrap();
        assert_eq!(archive.format(), format, "{ext}");
        let names: Vec<_> = archive.list("project").iter().map(|e| e.path.clone()).collect();
        let mut expected = vec!["project/big.txt", "project/bin", "project/docs", "project/empty", "project/empty.txt"];
        if cfg!(unix) {
            expected.push("project/link");
        }
        assert_eq!(names, expected, "{ext}");
        assert_eq!(archive.list("").len(), 1);
        assert_eq!(archive.entry("project/bin/run").unwrap().kind, EntryKind::File);
        if cfg!(unix) {
            assert_eq!(archive.entry("project/bin/run").unwrap().mode & 0o777, 0o755, "{ext}");
            assert_eq!(
                archive.entry("project/link").unwrap().kind,
                EntryKind::Symlink("docs/readme.txt".into()),
                "{ext}"
            );
        }
        assert_eq!(archive.entry("project/docs/readme.txt").unwrap().mtime, 1_700_000_000, "{ext}");
        assert_eq!(archive.size_of("project"), big().len() as u64 + 18 + 6 + 5, "{ext}");
        assert_eq!(archive.read_file("project/docs/deep/er/note.txt").unwrap(), b"deep\n");

        let into = dir.join(format!("x-{ext}"));
        let report = archive.extract(&[], &into, &ExtractOptions::default(), &Silent).unwrap();
        assert_eq!(report.placed, [into.join("project")], "{ext}");
        check_tree(&into, ext);
    }
}

#[test]
fn single_compressed_files_are_made_and_read() {
    let dir = scratch("single");
    let file = dir.join("notes.txt");
    fs::write(&file, big()).unwrap();
    for (format, ext) in [(Format::Gz, "gz"), (Format::Xz, "xz"), (Format::Zst, "zst")] {
        let target = dir.join(format!("notes.txt.{ext}"));
        create(std::slice::from_ref(&file), &target, format, &CreateOptions::default(), &Silent).unwrap();
        let archive = Archive::open(&target).unwrap();
        assert_eq!(archive.format(), format);
        assert_eq!(archive.entries().len(), 1);
        assert_eq!((archive.entries()[0].path.as_str(), archive.entries()[0].size), ("notes.txt", big().len() as u64));
        assert!(archive.read_file("notes.txt").unwrap() == big());
        // (a folder, or two files: refused)
        let refused = create(
            std::slice::from_ref(&dir),
            &dir.join(format!("no.{ext}")),
            format,
            &CreateOptions::default(),
            &Silent,
        );
        assert!(matches!(refused, Err(Failure::Failed { error: Error::Unsupported(_), .. })));
    }
}

#[test]
fn the_systems_tools_read_what_is_made() {
    let dir = scratch("tools");
    let top = tree(&dir.join("src"));
    let mut checked = Vec::new();
    for (format, ext) in FORMATS {
        let target = dir.join(format!("out.{ext}"));
        create(std::slice::from_ref(&top), &target, format, &CreateOptions::default(), &Silent).unwrap();
        let unpack = |name: &str, args: &[&str]| -> Option<PathBuf> {
            let program = tool(name)?;
            let into = dir.join(format!("{name}-{ext}"));
            fs::create_dir_all(&into).unwrap();
            let out = Command::new(program).args(args).arg(&target).current_dir(&into).output().unwrap();
            assert!(out.status.success(), "{name} {ext}: {}", String::from_utf8_lossy(&out.stderr));
            Some(into)
        };
        if format == Format::Zip {
            if let Some(into) = unpack("unzip", &["-q"]) {
                check_tree(&into, "unzip");
                checked.push("unzip");
            }
            if let Some(program) = tool("7z") {
                let out = Command::new(program).args(["t"]).arg(&target).output().unwrap();
                assert!(out.status.success(), "7z t: {}", String::from_utf8_lossy(&out.stdout));
                checked.push("7z");
            }
        } else {
            // (GNU tar runs zstd and xz itself)
            let ok = match format {
                Format::TarXz => tool("xz").is_some(),
                Format::TarZst => tool("zstd").is_some(),
                _ => true,
            };
            if ok && let Some(into) = unpack("tar", &["-xf"]) {
                check_tree(&into, "tar");
                checked.push("tar");
            }
        }
        if let Some(into) = unpack("bsdtar", &["-xf"]) {
            check_tree(&into, "bsdtar");
            checked.push("bsdtar");
        }
    }
    eprintln!("checked by: {checked:?}");
}

#[test]
fn the_fixtures_open_whatever_they_are_compressed_with() {
    for name in ["gnu.tar.gz", "gnu.tar.xz", "gnu.tar.zst", "bsdtar.tar.gz", "bsdtar.zip", "7z.zip", "bsdtar-zip64.zip"]
    {
        let archive = Archive::open(&fixture(name)).unwrap();
        assert_eq!(archive.read_file("app/share/doc/README.txt").unwrap(), b"hello\n", "{name}");
        assert!(archive.list("app").iter().any(|e| e.path == "app/lib"), "{name}");
        let into = scratch(&format!("fixture-{name}"));
        archive.extract(&["app/share/doc"], &into, &ExtractOptions::default(), &Silent).unwrap();
        assert_eq!(fs::read(into.join("doc/README.txt")).unwrap(), b"hello\n", "{name}");
    }
    let named = Format::for_name(Path::new("backup.tar.zst"));
    assert_eq!(named, Some(Format::TarZst));
}

#[test]
fn a_selection_is_placed_by_its_own_names() {
    let dir = scratch("selection");
    let top = tree(&dir.join("src"));
    let target = dir.join("a.zip");
    create(&[top], &target, Format::Zip, &CreateOptions::default(), &Silent).unwrap();
    let archive = Archive::open(&target).unwrap();
    let into = dir.join("into");
    let report =
        archive.extract(&["project/docs/deep", "project/bin/run"], &into, &ExtractOptions::default(), &Silent).unwrap();
    assert_eq!(report.placed, [into.join("run"), into.join("deep")]);
    assert_eq!(fs::read(into.join("deep/er/note.txt")).unwrap(), b"deep\n");
    assert!(into.join("run").is_file());
    let full = dir.join("full");
    let options = ExtractOptions { full_paths: true, ..ExtractOptions::default() };
    archive.extract(&["project/docs/deep/er/note.txt"], &full, &options, &Silent).unwrap();
    assert_eq!(fs::read(full.join("project/docs/deep/er/note.txt")).unwrap(), b"deep\n");
    assert!(matches!(archive.extract(&["nothing"], &full, &options, &Silent), Err(Failure::Failed { .. })));
}

#[test]
fn names_taken_are_asked_about() {
    let dir = scratch("conflicts");
    let top = tree(&dir.join("src"));
    let target = dir.join("a.tar.zst");
    create(&[top], &target, Format::TarZst, &CreateOptions::default(), &Silent).unwrap();
    let archive = Archive::open(&target).unwrap();
    let into = dir.join("into");
    archive.extract(&[], &into, &ExtractOptions::default(), &Silent).unwrap();
    fs::write(into.join("project/docs/readme.txt"), "mine\n").unwrap();

    // (keep both: the folder goes beside, under its free name)
    let observer = Recorder::default();
    let report = archive.extract(&[], &into, &ExtractOptions::default(), &observer).unwrap();
    assert_eq!(report.placed, [into.join("project (2)")]);
    assert_eq!(observer.conflicts.borrow().len(), 1);
    assert!(observer.conflicts.borrow()[0].folders);
    assert_eq!(fs::read(into.join("project (2)/docs/readme.txt")).unwrap(), b"hello\n");

    // (merge the folders, replace every file)
    let observer = Recorder::default();
    observer.answer.set(Some(Decision { answer: Answer::Merge, for_all: false }));
    let merged = archive.extract(&["project/docs"], &into.join("project"), &ExtractOptions::default(), &observer);
    assert!(merged.is_ok());
    // (merge said of a file: kept beside)
    assert_eq!(fs::read(into.join("project/docs/readme.txt")).unwrap(), b"mine\n");
    assert_eq!(fs::read(into.join("project/docs/readme (2).txt")).unwrap(), b"hello\n");

    let observer = Recorder::default();
    observer.answer.set(Some(Decision { answer: Answer::Replace, for_all: true }));
    archive
        .extract(&["project/docs/readme.txt"], &into.join("project/docs"), &ExtractOptions::default(), &observer)
        .unwrap();
    assert_eq!(fs::read(into.join("project/docs/readme.txt")).unwrap(), b"hello\n");
    assert_eq!(observer.conflicts.borrow().len(), 1);

    // (skip: nothing written, counted)
    fs::write(into.join("project/docs/readme.txt"), "mine\n").unwrap();
    let observer = Recorder::default();
    observer.answer.set(Some(Decision { answer: Answer::Skip, for_all: true }));
    let report = archive
        .extract(&["project/docs/readme.txt"], &into.join("project/docs"), &ExtractOptions::default(), &observer)
        .unwrap();
    assert_eq!((report.placed.len(), report.skipped), (0, 1));
    assert_eq!(fs::read(into.join("project/docs/readme.txt")).unwrap(), b"mine\n");
}

#[test]
fn a_target_taken_gets_a_free_name() {
    let dir = scratch("free-name");
    let top = tree(&dir.join("src"));
    let target = dir.join("backup.tar.gz");
    fs::write(&target, "taken").unwrap();
    let report = create(&[top], &target, Format::TarGz, &CreateOptions::default(), &Silent).unwrap();
    assert_eq!(report.placed, [dir.join("backup (2).tar.gz")]);
    assert_eq!(fs::read(&target).unwrap(), b"taken");
}

#[test]
fn cancelling_stops_and_leaves_no_part_file() {
    let dir = scratch("cancel");
    let top = tree(&dir.join("src"));
    let target = dir.join("a.zip");
    let observer = Recorder::default();
    observer.cancel_after.set(Some(3));
    assert_eq!(
        create(std::slice::from_ref(&top), &target, Format::Zip, &CreateOptions::default(), &observer),
        Err(Failure::Cancelled)
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "only the source is there");

    create(&[top], &target, Format::Zip, &CreateOptions::default(), &Silent).unwrap();
    let archive = Archive::open(&target).unwrap();
    let into = dir.join("into");
    let observer = Recorder::default();
    observer.cancel_after.set(Some(4));
    assert_eq!(archive.extract(&[], &into, &ExtractOptions::default(), &observer), Err(Failure::Cancelled));
    for entry in walk(&into) {
        assert!(!entry.to_string_lossy().ends_with(".part"), "{}", entry.display());
    }
}

#[cfg(unix)]
#[test]
fn errors_are_answered_retry_skip_or_abort() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("errors");
    let top = tree(&dir.join("src"));
    let locked = top.join("locked.txt");
    fs::write(&locked, "secret").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&locked).is_ok() {
        eprintln!("(run as root: the unreadable file is readable, not checked)");
        return;
    }
    // (abort: the default)
    let target = dir.join("a.tar.gz");
    let failed = create(std::slice::from_ref(&top), &target, Format::TarGz, &CreateOptions::default(), &Silent);
    assert!(matches!(&failed, Err(Failure::Failed { path, .. }) if *path == locked), "{failed:?}");
    assert!(!target.exists());
    // (retry, then skip)
    let observer = Recorder::default();
    observer.on_error.set(Some(ErrorAnswer::Retry));
    let report =
        create(std::slice::from_ref(&top), &target, Format::TarGz, &CreateOptions::default(), &observer).unwrap();
    assert_eq!(report.skipped, 1);
    assert_eq!(observer.errors.borrow().len(), 2);
    let archive = Archive::open(&target).unwrap();
    assert!(archive.entry("project/locked.txt").is_none());
    assert!(archive.entry("project/big.txt").is_some());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn links_and_paths_that_leave_are_refused() {
    for name in ["traversal.tar", "traversal.zip"] {
        assert!(matches!(Archive::open(&fixture(name)), Err(Error::UnsafePath(_))), "{name}");
    }
    for name in ["link-up.tar", "link-up.zip", "link-absolute.tar"] {
        let archive = Archive::open(&fixture(name)).unwrap();
        let into = scratch(&format!("refused-{name}"));
        let observer = Recorder::default();
        let failed = archive.extract(&[], &into, &ExtractOptions::default(), &observer);
        assert!(matches!(failed, Err(Failure::Failed { error: Error::UnsafePath(_), .. })), "{name}: {failed:?}");
        // (skipped when the observer says so: the rest unpacked, the link not)
        let observer = Recorder::default();
        observer.on_error.set(Some(ErrorAnswer::Skip));
        let report = archive.extract(&[], &into, &ExtractOptions::default(), &observer).unwrap();
        assert!(report.skipped >= 1, "{name}");
    }
}

#[test]
fn a_link_selected_alone_still_stays_in_the_folder() {
    // (`project/docs/up` -> `../link`: inside the archive, but one folder up of where it is placed when selected)
    let dir = scratch("link-depth");
    let top = tree(&dir.join("src"));
    #[cfg(unix)]
    std::os::unix::fs::symlink("../big.txt", top.join("docs/up")).unwrap();
    #[cfg(not(unix))]
    return;
    let target = dir.join("a.zip");
    create(&[top], &target, Format::Zip, &CreateOptions::default(), &Silent).unwrap();
    let archive = Archive::open(&target).unwrap();
    let into = dir.join("into");
    let failed = archive.extract(&["project/docs/up"], &into, &ExtractOptions::default(), &Silent);
    assert!(matches!(failed, Err(Failure::Failed { error: Error::UnsafePath(_), .. })), "{failed:?}");
    let options = ExtractOptions { full_paths: true, ..ExtractOptions::default() };
    archive.extract(&["project/docs/up"], &into, &options, &Silent).unwrap();
    assert_eq!(fs::read_link(into.join("project/docs/up")).unwrap(), Path::new("../big.txt"));
}

#[test]
fn zip_bombs_are_refused() {
    let dir = scratch("bombs");
    let top = tree(&dir.join("src"));
    let target = dir.join("a.zip");
    create(std::slice::from_ref(&top), &target, Format::Zip, &CreateOptions::default(), &Silent).unwrap();
    let small = Limits { max_size: 100_000, ..Limits::default() };
    assert!(matches!(
        Archive::open_with(&target, small, &Silent),
        Err(Failure::Failed { error: Error::TooLarge(_), .. })
    ));
    let few = Limits { max_entries: 3, ..Limits::default() };
    assert!(matches!(
        Archive::open_with(&target, few, &Silent),
        Err(Failure::Failed { error: Error::TooLarge(_), .. })
    ));
    // (a compressed tar: what it decodes to counted as it is listed)
    let tar = dir.join("a.tar.zst");
    create(&[top], &tar, Format::TarZst, &CreateOptions::default(), &Silent).unwrap();
    assert!(matches!(Archive::open_with(&tar, small, &Silent), Err(Failure::Failed { error: Error::TooLarge(_), .. })));
    let tight = Limits { max_window: 1 << 10, ..Limits::default() };
    assert!(matches!(Archive::open_with(&tar, tight, &Silent), Err(Failure::Failed { error: Error::TooLarge(_), .. })));

    // (two entries sharing their data: the overlapping zip bomb's way)
    let bytes = fs::read(&target).unwrap();
    let mut forged = bytes.clone();
    let end = bytes.windows(4).rposition(|w| w == [0x50, 0x4b, 0x05, 0x06]).unwrap();
    let start = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap()) as usize;
    // (every central record's local header offset set to the first's)
    let mut at = start;
    while at < end {
        let name = u16::from_le_bytes(bytes[at + 28..at + 30].try_into().unwrap()) as usize;
        let extra = u16::from_le_bytes(bytes[at + 30..at + 32].try_into().unwrap()) as usize;
        let comment = u16::from_le_bytes(bytes[at + 32..at + 34].try_into().unwrap()) as usize;
        forged[at + 42..at + 46].copy_from_slice(&0u32.to_le_bytes());
        at += 46 + name + extra + comment;
    }
    let bomb = dir.join("bomb.zip");
    fs::write(&bomb, forged).unwrap();
    assert!(matches!(Archive::open(&bomb), Err(Error::Malformed(_))));
}

#[test]
fn progress_counts_up_to_its_totals() {
    let dir = scratch("progress");
    let top = tree(&dir.join("src"));
    let target = dir.join("a.tar.xz");
    create(&[top], &target, Format::TarXz, &CreateOptions { level: Some(1), ..CreateOptions::default() }, &Silent)
        .unwrap();
    let observer = Recorder::default();
    let archive = Archive::open_with(&target, Limits::default(), &observer).unwrap();
    let opened = observer.progress.borrow().last().cloned().unwrap();
    assert_eq!(opened.bytes_done, fs::metadata(&target).unwrap().len());
    let observer = Recorder::default();
    archive.extract(&[], &dir.join("into"), &ExtractOptions::default(), &observer).unwrap();
    let all = observer.progress.borrow();
    assert!(all.windows(2).all(|w| w[0].bytes_done <= w[1].bytes_done && w[0].items_done <= w[1].items_done));
    let last = all.last().unwrap();
    assert_eq!((last.items_done, last.bytes_done), (last.items_total, last.bytes_total));
    assert_eq!(last.bytes_total, archive.size_of(""));
}
