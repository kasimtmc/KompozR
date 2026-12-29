//! The readers against archives other programs made, the writers' round trips, and what must be refused.
//!
//! The fixtures (`tests/fixtures/`) were made of one tree (`app/`: a program, a link to it, a text, a path too long
//! for ustar's fields, a name of 110 bytes, a deflatable file), with its times at 1700000000 (2023-11-14 22:13:20
//! UTC):
//!
//! - `gnu.tar.gz`: GNU tar 1.35, `tar --format=gnu --owner=0 --group=0 --mtime=@1700000000 --sort=name -czf`
//!   (GNU's `././@LongLink` records).
//! - `gnu-pax.tar.gz`: the same with `--format=posix --pax-option=delete=atime,delete=ctime`, then `gzip -9n`
//!   (pax `path` records).
//! - `bsdtar.tar.gz`: bsdtar 3.8.11 (libarchive), `bsdtar --uid 0 --gid 0 -czf` (its restricted pax).
//! - `bsdtar.zip`, `bsdtar-zip64.zip`: bsdtar's `--format zip`, the second with `--options zip:zip64` (zip64's end
//!   records and extra fields on a small archive).
//! - `7z.zip`: 7-Zip, `7z a -tzip -snl` (the link kept as a link).
//! - `python-zip64.zip`: Python's zipfile, one deflated entry written with `force_zip64=True` (zip64's local extra).
//! - `traversal.tar`, `traversal.zip`: an entry `../evil.txt` (GNU tar `-P --transform`; Python's zipfile).
//! - `link-absolute.tar`, `link-up.tar`, `link-up.zip`: a link to `/etc/passwd`, and one to `../../outside`.
//!
//! Info-ZIP's `zip` wasn't on the machine the fixtures were made on: its way (the Unix mode in the external
//! attributes' upper half, `UT` times) is bsdtar's and 7-Zip's too, which are here.

use std::fs;
use std::path::{Path, PathBuf};

use kompoz_archive::tar::TarReader;
use kompoz_archive::zip::ZipReader;
use kompoz_archive::{Entry, EntryKind, Error};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// A new, empty folder of the test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kompoz-archive").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const LONG_DIR: &str = "app/share/dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

fn long_file() -> String {
    format!("{LONG_DIR}/{}.txt", "f".repeat(60))
}

fn long_name() -> String {
    format!("app/share/{}", "n".repeat(110))
}

fn numbers() -> Vec<u8> {
    (1..=2000).map(|n| format!("{n}\n")).collect::<String>().into_bytes()
}

/// The fixtures' tree: each file's path and bytes.
fn files() -> Vec<(String, Vec<u8>)> {
    vec![
        ("app/lib/app/app".into(), b"#!/bin/sh\necho hi\n".to_vec()),
        ("app/share/doc/README.txt".into(), b"hello\n".to_vec()),
        (long_file(), b"long name\n".to_vec()),
        (long_name(), b"longer name\n".to_vec()),
        ("app/share/numbers.txt".into(), numbers()),
    ]
}

fn find<'a>(entries: &'a [Entry], path: &str) -> &'a Entry {
    entries.iter().find(|e| e.path == path).unwrap_or_else(|| panic!("no {path} in {entries:#?}"))
}

/// The listing as the fixtures' tree has it: the folders, the files with their modes, the link.
fn check_listing(entries: &[Entry], what: &str) {
    for folder in ["app", "app/bin", "app/lib", "app/lib/app", "app/share", "app/share/doc", LONG_DIR] {
        assert_eq!(find(entries, folder).kind, EntryKind::Directory, "{what}: {folder}");
    }
    for (path, bytes) in files() {
        let entry = find(entries, &path);
        assert_eq!((entry.kind.clone(), entry.size), (EntryKind::File, bytes.len() as u64), "{what}: {path}");
    }
    assert_eq!(find(entries, "app/lib/app/app").mode, 0o755, "{what}");
    assert_eq!(find(entries, "app/share/doc/README.txt").mode, 0o644, "{what}");
    assert_eq!(find(entries, "app/bin/app").kind, EntryKind::Symlink("../lib/app/app".into()), "{what}");
    assert_eq!(find(entries, "app/share/doc/README.txt").mtime, 1_700_000_000, "{what}");
    assert_eq!(entries.len(), 13, "{what}: {entries:#?}");
}

/// The tree unpacked at `dir`: each file's bytes, the program's mode, the link.
fn check_tree(dir: &Path, what: &str) {
    for (path, bytes) in files() {
        assert_eq!(fs::read(dir.join(&path)).unwrap(), bytes, "{what}: {path}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &str| fs::metadata(dir.join(p)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode("app/lib/app/app"), 0o755, "{what}");
        assert_eq!(mode("app/share/doc/README.txt"), 0o644, "{what}");
        assert_eq!(fs::read_link(dir.join("app/bin/app")).unwrap(), Path::new("../lib/app/app"), "{what}");
        assert_eq!(fs::read(dir.join("app/bin/app")).unwrap(), b"#!/bin/sh\necho hi\n", "{what}");
        let modified = fs::metadata(dir.join("app/share/numbers.txt")).unwrap().modified().unwrap();
        assert_eq!(modified.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), 1_700_000_000, "{what}");
    }
}

/// Whether an archive was unpacked: on Windows a link is made only where the user may make links (Developer Mode, or
/// an administrator, as CI's runners are), so elsewhere its failure is said and the tree left unchecked.
fn unpacked(result: Result<(), Error>, what: &str) -> bool {
    match result {
        Ok(()) => true,
        Err(Error::Io(m)) if cfg!(windows) && m.contains("a symbolic link") => {
            eprintln!("{what}: links can't be made here, the tree isn't checked ({m})");
            false
        }
        Err(e) => panic!("{what}: {e}"),
    }
}

#[test]
fn tars_by_gnu_tar_and_bsdtar_are_read_and_unpacked() {
    for name in ["gnu.tar.gz", "gnu-pax.tar.gz", "bsdtar.tar.gz"] {
        let tar = TarReader::open(&fixture(name), 1 << 20).unwrap();
        check_listing(tar.entries(), name);
        assert_eq!(tar.file("app/share/numbers.txt").unwrap(), numbers());
        let dir = scratch(name);
        if unpacked(tar.extract(&dir), name) {
            check_tree(&dir, name);
        }
        // (from the gzip's bytes too)
        let from = TarReader::from_gzip(&fs::read(fixture(name)).unwrap(), 1 << 20).unwrap();
        assert_eq!(from.entries(), tar.entries());
    }
}

#[test]
fn zips_by_bsdtar_and_7zip_are_read_and_unpacked() {
    for name in ["bsdtar.zip", "bsdtar-zip64.zip", "7z.zip"] {
        let zip = ZipReader::open(&fixture(name)).unwrap();
        // (7-Zip and bsdtar keep the time as an extended timestamp)
        check_listing(zip.entries(), name);
        assert_eq!(zip.bytes("app/share/numbers.txt").unwrap(), numbers(), "{name}");
        assert!(zip.names("app/", "/").contains(&"app/bin/".to_string()), "{name}: {:?}", zip.all_names());
        let dir = scratch(name);
        if unpacked(zip.extract(&dir), name) {
            check_tree(&dir, name);
        }
    }
    let zip = ZipReader::open(&fixture("python-zip64.zip")).unwrap();
    let expected: String = (0..3000).map(|n| format!("{n}\n")).collect();
    assert_eq!(zip.text("big/numbers.txt").unwrap(), expected);
    assert!(zip.deflated("big/numbers.txt"));
    assert_eq!(zip.entries()[0].mode, 0o600);
}

#[test]
fn traversal_is_refused_when_opened() {
    let tar = TarReader::open(&fixture("traversal.tar"), 1 << 20);
    assert!(matches!(tar, Err(Error::UnsafePath(ref m)) if m.contains("../evil.txt")), "{:?}", tar.err());
    let zip = ZipReader::open(&fixture("traversal.zip"));
    assert!(matches!(zip, Err(Error::UnsafePath(ref m)) if m.contains("../evil.txt")), "{:?}", zip.err());
}

#[test]
fn links_leaving_the_folder_are_refused_when_unpacked() {
    for name in ["link-absolute.tar", "link-up.tar"] {
        let tar = TarReader::open(&fixture(name), 1 << 20).unwrap();
        let dir = scratch(name).join("in");
        assert!(matches!(tar.extract(&dir), Err(Error::UnsafePath(_))), "{name}");
        // (refused before anything was written)
        assert!(!dir.exists(), "{name}");
    }
    let zip = ZipReader::open(&fixture("link-up.zip")).unwrap();
    assert_eq!(zip.entries()[0].kind, EntryKind::Symlink("../../outside".into()));
    let dir = scratch("link-up.zip").join("in");
    assert!(matches!(zip.extract(&dir), Err(Error::UnsafePath(_))));
    assert!(!dir.exists());
}

#[cfg(unix)]
#[test]
fn nothing_is_written_through_a_link_already_there() {
    let root = scratch("through-a-link");
    let (target, elsewhere) = (root.join("target"), root.join("elsewhere"));
    fs::create_dir_all(&target).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, target.join("app")).unwrap();
    let tar = TarReader::open(&fixture("gnu.tar.gz"), 1 << 20).unwrap();
    assert!(matches!(tar.extract(&target), Err(Error::UnsafePath(_))));
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    // (and a file already there isn't written over)
    let again = scratch("over-a-file");
    tar.extract(&again).unwrap();
    assert!(matches!(tar.extract(&again), Err(Error::Io(_))));
}

#[test]
fn damaged_zip_data_is_refused() {
    let mut bytes = fs::read(fixture("7z.zip")).unwrap();
    // (README.txt's stored bytes: "hello\n" changed)
    let at = bytes.windows(6).position(|w| w == b"hello\n").unwrap();
    bytes[at] = b'j';
    let zip = ZipReader::new(bytes).unwrap();
    assert!(matches!(zip.bytes("app/share/doc/README.txt"), Err(Error::Malformed(ref m)) if m.contains("CRC")));
    let mut cut = fs::read(fixture("bsdtar.zip")).unwrap();
    cut.truncate(cut.len() - 30);
    assert!(matches!(ZipReader::new(cut), Err(Error::Malformed(_))));
    let tar = TarReader::open(&fixture("gnu.tar.gz"), 1000);
    assert!(matches!(tar, Err(Error::TooLarge(_))), "{:?}", tar.err());
}

#[cfg(feature = "write")]
mod writers {
    use super::*;
    use kompoz_archive::write::{self, Kind};

    fn sample() -> Vec<write::Entry> {
        let long = format!("app/{}/{}", "d".repeat(80), "f".repeat(60));
        let entry = |path: String, kind: Kind| write::Entry { path, kind };
        vec![
            entry("app".into(), Kind::Dir),
            entry("app/bin".into(), Kind::Dir),
            entry("app/bin/run".into(), Kind::Bytes { mode: 0o755, data: b"#!/bin/sh\necho hi\n".to_vec() }),
            entry("app/link".into(), Kind::Symlink("bin/run".into())),
            entry(long, Kind::Bytes { mode: 0o644, data: vec![7; 3000] }),
            entry(format!("app/{}", "x".repeat(170)), Kind::Bytes { mode: 0o644, data: b"long".to_vec() }),
        ]
    }

    fn check_sample(entries: &[Entry], what: &str) {
        assert_eq!(entries.len(), 6, "{what}");
        assert_eq!(find(entries, "app/bin/run").mode, 0o755, "{what}");
        assert_eq!(find(entries, "app/link").kind, EntryKind::Symlink("bin/run".into()), "{what}");
        assert_eq!(find(entries, &format!("app/{}", "x".repeat(170))).size, 4, "{what}");
        assert!(entries.iter().all(|e| e.mtime == 1_700_000_000), "{what}");
    }

    #[test]
    fn what_the_writers_write_the_readers_read() {
        let tar = write::tar_at(&sample(), 1_700_000_000).unwrap();
        assert_eq!(tar, write::tar_at(&sample(), 1_700_000_000).unwrap(), "the same bytes each time");
        let gz = write::gzip_at(&tar, 1_700_000_000);
        let read = TarReader::from_gzip(&gz, 1 << 20).unwrap();
        check_sample(read.entries(), "tar.gz");
        assert_eq!(read.file(&format!("app/{}/{}", "d".repeat(80), "f".repeat(60))).unwrap(), vec![7; 3000]);
        let zip = write::zip_at(&sample(), 1_700_000_000).unwrap();
        assert_eq!(zip, write::zip_at(&sample(), 1_700_000_000).unwrap(), "the same bytes each time");
        let read = ZipReader::new(zip).unwrap();
        check_sample(read.entries(), "zip");
        assert_eq!(read.bytes("app/bin/run").unwrap(), b"#!/bin/sh\necho hi\n");
        assert!(read.deflated(&format!("app/{}/{}", "d".repeat(80), "f".repeat(60))));
        assert!(!read.deflated("app/bin/run"));
    }

    /// A folder written and unpacked again is the folder: its files, modes and link.
    #[test]
    fn a_tree_written_and_unpacked_is_the_same() {
        let tree = scratch("tree");
        let source = tree.join("source");
        for (path, bytes) in files() {
            fs::create_dir_all(source.join(&path).parent().unwrap()).unwrap();
            fs::write(source.join(&path), bytes).unwrap();
        }
        fs::create_dir_all(source.join("app/bin")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(source.join("app/lib/app/app"), fs::Permissions::from_mode(0o755)).unwrap();
            fs::set_permissions(source.join("app/share/doc/README.txt"), fs::Permissions::from_mode(0o644)).unwrap();
            std::os::unix::fs::symlink("../lib/app/app", source.join("app/bin/app")).unwrap();
        }
        let entries = write::entries_of(&source, "").unwrap();
        let tar_gz =
            TarReader::from_gzip(&write::gzip_at(&write::tar_at(&entries, 1_700_000_000).unwrap(), 0), 1 << 20);
        let zip = ZipReader::new(write::zip_at(&entries, 1_700_000_000).unwrap()).unwrap();
        #[cfg(unix)]
        {
            let tar_gz = tar_gz.unwrap();
            check_listing(tar_gz.entries(), "tar.gz");
            check_listing(zip.entries(), "zip");
            tar_gz.extract(&tree.join("from-tar")).unwrap();
            check_tree(&tree.join("from-tar"), "tar.gz");
            zip.extract(&tree.join("from-zip")).unwrap();
            check_tree(&tree.join("from-zip"), "zip");
            // (the files written by path)
            write::write_tar_gz(&source.join("app"), "top/", &tree.join("out.tar.gz")).unwrap();
            let read = TarReader::open(&tree.join("out.tar.gz"), 1 << 20).unwrap();
            assert_eq!(read.entries()[0].path, "top");
            assert_eq!(read.file("top/share/doc/README.txt").unwrap(), b"hello\n");
            write::write_zip(&source.join("app"), "top/", &tree.join("out.zip")).unwrap();
            assert_eq!(
                ZipReader::open(&tree.join("out.zip")).unwrap().text("top/share/doc/README.txt").unwrap(),
                "hello\n"
            );
        }
        #[cfg(not(unix))]
        let _ = (tar_gz, zip);
    }

    /// The archives read back by the system's own tools, where it has them: what they hold, the modes, the link.
    #[test]
    fn the_systems_tools_read_them() {
        let dir = scratch("system-tools");
        let entries = sample();
        fs::write(dir.join("a.tar.gz"), write::gzip(&write::tar(&entries).unwrap())).unwrap();
        fs::write(dir.join("a.zip"), write::zip(&entries).unwrap()).unwrap();
        let tools: [(&str, &[&str], &str); 2] =
            [("tar", &["-xzf", "a.tar.gz", "-C", "t"], "t"), ("unzip", &["-q", "a.zip", "-d", "z"], "z")];
        for (tool, args, out) in tools {
            fs::create_dir_all(dir.join(out)).unwrap();
            let Ok(status) = std::process::Command::new(tool).args(args).current_dir(&dir).status() else {
                eprintln!("no {tool}: not checked");
                continue;
            };
            assert!(status.success(), "{tool}");
            let root = dir.join(out).join("app");
            assert_eq!(fs::read(root.join("bin/run")).unwrap(), b"#!/bin/sh\necho hi\n");
            assert_eq!(fs::read(root.join(format!("{}/{}", "d".repeat(80), "f".repeat(60)))).unwrap(), vec![7; 3000]);
            assert_eq!(fs::read(root.join("x".repeat(170))).unwrap(), b"long");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = fs::metadata(root.join("bin/run")).unwrap().permissions().mode();
                assert_eq!(mode & 0o111, 0o111, "{tool}: the program isn't executable");
                assert_eq!(fs::read_link(root.join("link")).unwrap(), Path::new("bin/run"), "{tool}");
            }
        }
    }
}
