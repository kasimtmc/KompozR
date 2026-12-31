//! Links made and read for real in a folder of the test's own (temporary, removed after): symbolic links on every
//! platform (on Windows where Developer Mode or the right allows, the clear error otherwise), junctions and shortcuts
//! on Windows (wine here), "unsupported" where the platform has none.

use kompoz_file_links::*;
use std::path::{Path, PathBuf};

/// A temporary folder of the test's, removed as it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("kompoz-file-links-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn symbolic_links_to_files_and_folders_are_made_and_read() {
    let s = Scratch::new("symlinks");
    std::fs::write(s.path("report.txt"), "report").unwrap();
    std::fs::create_dir(s.path("photos")).unwrap();
    if !is_link_available(LinkFeature::SymbolicLink) {
        // (Windows without Developer Mode: the clear error, nothing made)
        assert_eq!(create_symbolic_link(s.path("to-report"), "report.txt"), Err(LinkError::NeedsDeveloperMode));
        assert!(std::fs::symlink_metadata(s.path("to-report")).is_err());
        return;
    }
    create_symbolic_link(s.path("to-report"), "report.txt").unwrap();
    create_symbolic_link(s.path("to-photos"), s.path("photos")).unwrap();
    create_symbolic_link(s.path("dangling"), "not-yet.txt").unwrap();
    assert_eq!(std::fs::read_to_string(s.path("to-report")).unwrap(), "report", "the link is followed");
    assert!(s.path("to-photos").is_dir(), "a folder's link is a folder's");
    assert_eq!(read_link(s.path("to-report")).unwrap(), Path::new("report.txt"), "a relative target stays relative");
    assert_eq!(read_link(s.path("to-photos")).unwrap(), s.path("photos"));
    assert_eq!(read_link(s.path("dangling")).unwrap(), Path::new("not-yet.txt"), "a dangling link is read too");
    assert_eq!(link_kind(s.path("to-report")), Some(LinkKind::SymbolicLink));
    assert_eq!(link_kind(s.path("dangling")), Some(LinkKind::SymbolicLink));
    assert_eq!(link_kind(s.path("report.txt")), None);
    assert_eq!(link_kind(s.path("photos")), None);
    assert_eq!(link_kind(s.path("nothing")), None);
    assert_eq!(
        create_symbolic_link(s.path("to-report"), "photos"),
        Err(LinkError::AlreadyExists(s.path("to-report"))),
        "what is there is kept"
    );
    assert_eq!(read_link(s.path("report.txt")), Err(LinkError::NotALink(s.path("report.txt"))));
    assert_eq!(read_link(s.path("nothing")), Err(LinkError::NotFound(s.path("nothing"))));
}

#[cfg(unix)]
#[test]
fn a_link_in_a_folder_that_cannot_be_written_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    // (root writes anywhere: nothing to see)
    if std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(1) == 0 {
        return;
    }
    let s = Scratch::new("locked");
    std::fs::create_dir(s.path("locked")).unwrap();
    std::fs::set_permissions(s.path("locked"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let made = create_symbolic_link(s.path("locked/link"), "x");
    std::fs::set_permissions(s.path("locked"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(made, Err(LinkError::PermissionDenied(s.path("locked/link"))));
}

#[cfg(not(windows))]
#[test]
fn junctions_and_shortcuts_are_windows_own() {
    let s = Scratch::new("windows-only");
    std::fs::create_dir(s.path("folder")).unwrap();
    assert!(!is_link_available(LinkFeature::Junction));
    assert!(!is_link_available(LinkFeature::Shortcut));
    assert_eq!(create_junction(s.path("j"), s.path("folder")), Err(LinkError::Unsupported));
    assert_eq!(create_shortcut(s.path("a.lnk"), &Shortcut("/bin/sh")), Err(LinkError::Unsupported));
    assert_eq!(read_shortcut(s.path("a.lnk")), Err(LinkError::Unsupported));
    // (a .lnk file is told by its name everywhere: a file manager shows it as a shortcut)
    std::fs::write(s.path("Notes.LNK"), b"L\0\0\0").unwrap();
    assert_eq!(link_kind(s.path("Notes.LNK")), Some(LinkKind::Shortcut));
}

#[cfg(windows)]
#[test]
fn junctions_are_made_to_local_folders() {
    let s = Scratch::new("junctions");
    std::fs::create_dir(s.path("music")).unwrap();
    std::fs::write(s.path("music/a.mp3"), "a").unwrap();
    std::fs::write(s.path("file.txt"), "x").unwrap();
    assert!(is_link_available(LinkFeature::Junction));
    create_junction(s.path("to-music"), s.path("music")).unwrap();
    assert_eq!(link_kind(s.path("to-music")), Some(LinkKind::Junction));
    assert_eq!(std::fs::read_to_string(s.path("to-music/a.mp3")).unwrap(), "a", "the junction is followed");
    assert_eq!(read_link(s.path("to-music")).unwrap(), s.path("music"));
    assert_eq!(create_junction(s.path("to-music"), s.path("music")), Err(LinkError::AlreadyExists(s.path("to-music"))));
    assert_eq!(create_junction(s.path("to-file"), s.path("file.txt")), Err(LinkError::NotALink(s.path("file.txt"))));
    assert_eq!(create_junction(s.path("to-none"), s.path("none")), Err(LinkError::NotFound(s.path("none"))));
    assert!(std::fs::symlink_metadata(s.path("to-file")).is_err(), "nothing left of a junction refused");
}

#[cfg(windows)]
#[test]
fn shortcuts_are_saved_and_read_back() {
    let s = Scratch::new("shortcuts");
    std::fs::write(s.path("notes.exe"), "MZ").unwrap();
    assert!(is_link_available(LinkFeature::Shortcut));
    let made = Shortcut(s.path("notes.exe"))
        .with_arguments("--new-window \"a b.txt\"")
        .with_working_directory(s.0.clone())
        .with_icon(ShortcutIcon(s.path("notes.exe"), 2))
        .with_description("Notes, a new window");
    create_shortcut(s.path("Notes.lnk"), &made).unwrap();
    assert_eq!(link_kind(s.path("Notes.lnk")), Some(LinkKind::Shortcut));
    let read = read_shortcut(s.path("Notes.lnk")).unwrap();
    // (the shell keeps an existing target by its item: its long names, `RUNNER~1` in a temporary folder's path
    // `runneradmin`; the rest as saved)
    let long = std::fs::canonicalize(&made.target).unwrap();
    let long = PathBuf::from(long.to_string_lossy().trim_start_matches(r"\\?\"));
    assert_eq!(read, Shortcut { target: long, ..made.clone() });
    // (a shortcut saved again over one is replaced)
    create_shortcut(s.path("Notes.lnk"), &Shortcut(s.path("notes.exe"))).unwrap();
    let read = read_shortcut(s.path("Notes.lnk")).unwrap();
    assert_eq!((read.arguments.as_str(), read.icon, read.description.as_str()), ("", None, ""));
    std::fs::write(s.path("not-a.lnk"), "text").unwrap();
    assert_eq!(read_shortcut(s.path("not-a.lnk")), Err(LinkError::NotALink(s.path("not-a.lnk"))));
    assert_eq!(read_shortcut(s.path("none.lnk")), Err(LinkError::NotFound(s.path("none.lnk"))));
}
