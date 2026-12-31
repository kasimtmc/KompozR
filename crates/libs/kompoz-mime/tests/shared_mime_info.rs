//! (stage 21) The library's answers on Linux with the feature `shared-mime-info`, from the XDG data directories as
//! an app has them: this test runs itself again with `XDG_DATA_HOME` and `XDG_DATA_DIRS` its own (the higher test
//! database as the home's, by its cache; the lower one as the system's, by its text files alone), nothing of the
//! machine's read.

#![cfg(all(target_os = "linux", feature = "shared-mime-info"))]

use kompoz_mime::*;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shared-mime-info").join(name)
}

fn copy(from: &Path, to: &Path, files: &[&str]) {
    std::fs::create_dir_all(to).unwrap();
    for f in files {
        std::fs::copy(from.join(f), to.join(f)).unwrap();
    }
}

#[test]
fn the_desktops_database_answers_first() {
    let root = std::env::temp_dir().join(format!("kompoz-mime-xdg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    copy(&fixture("high"), &root.join("home/mime"), &["mime.cache"]);
    copy(&fixture("low"), &root.join("system/mime"), &["globs2", "magic", "aliases", "subclasses"]);
    std::fs::write(root.join("a.kdoc"), b"\xd0\xcf\x11\xe0\xa1\xb1").unwrap();
    std::fs::write(root.join("b.kdoc"), b"plain words\n").unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "answers_from_the_test_databases", "--ignored", "--nocapture", "--test-threads=1"])
        .env("XDG_DATA_HOME", root.join("home"))
        .env("XDG_DATA_DIRS", format!("relative/left/out:{}", root.join("system").display()))
        .env("KOMPOZ_MIME_FILES", &root)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains("1 passed"), "{text}{}", String::from_utf8_lossy(&out.stderr));
}

/// Run by the test above with its own data directories (alone, it does nothing).
#[test]
#[ignore]
fn answers_from_the_test_databases() {
    let Some(files) = std::env::var_os("KOMPOZ_MIME_FILES").map(PathBuf::from) else { return };
    assert!(uses_shared_mime_info());
    // (names: the databases' globs, the higher one's deleting the lower one's; the table where they say nothing)
    assert_eq!(guess_content_type_from_name("x.kw"), Some("application/x-kompoz-heavy"));
    assert_eq!(guess_content_type_from_name("/a/b/KOMPOZFILE"), Some("text/x-kompozfile"));
    assert_eq!(guess_content_type_from_name("https://x.org/a.knew?dl=1"), Some("application/x-kompoz-old"));
    assert_eq!(guess_content_type_from_name("a.kold"), None);
    assert_eq!(guess_content_type_from_name("a.khigh"), Some("application/x-kompoz-higher"));
    assert_eq!(guess_content_type_from_name("photo.png"), Some("image/png"));
    // (bytes: the magic, else the table's)
    assert_eq!(guess_content_type_from_bytes(b"PRIO"), Some("application/x-kompoz-high"));
    // (the old magic taken away: the table reads it as text)
    assert_eq!(guess_content_type_from_bytes(b"KOLD"), Some("text/plain"));
    assert_eq!(guess_content_type_from_bytes(b"%PDF-1.7\n"), Some("application/pdf"));
    // (files: the name's types decided by the bytes)
    assert_eq!(guess_content_type_from_file(files.join("a.kdoc")), Some("application/x-kompoz-doc"));
    assert_eq!(guess_content_type_from_file(files.join("b.kdoc")), Some("text/x-kompoz-doc"));
    assert_eq!(guess_content_type_from_file(&files), Some(MIME_TYPE_DIR));
    // (names of types, parents)
    assert_eq!(canonical_mime_type("application/x-kompoz-other-name"), "application/x-kompoz-higher");
    assert_eq!(canonical_mime_type("Application/X-Kompoz-Alias"), "application/x-kompoz-doc");
    assert!(compare_mime_types("application/x-kompoz-alias", "application/x-kompoz-doc"));
    assert_eq!(mime_type_parents("application/x-kompoz-alias"), ["application/x-kompoz-ole"]);
    assert_eq!(mime_type_parents("text/x-kompozfile"), ["text/x-kompoz-anyfile", "text/plain"]);
    assert!(is_mime_type_a("application/x-kompoz-tar-gz", "application/x-kompoz-gz"));
    assert!(is_mime_type_a("text/x-kompozfile", "text/plain") && is_mime_type_a("text/x-kompozfile", "*/*"));
    assert!(!is_mime_type_a("application/x-kompoz-doc", "text/*"));
    // (extensions)
    let map = MimeTypeMap::get_singleton();
    assert_eq!(map.get_mime_type_from_extension(".KW"), Some("application/x-kompoz-heavy"));
    assert_eq!(map.get_mime_type_from_extension("pdf"), Some("application/pdf"));
    assert_eq!(map.get_extension_from_mime_type("application/x-kompoz-tar-gz"), Some("ktar.kgz"));
    assert_eq!(map.get_extension_from_mime_type("image/jpeg"), Some("jpg"));
    assert!(map.has_mime_type("application/x-kompoz-strong") && map.has_mime_type("image/png"));
}
