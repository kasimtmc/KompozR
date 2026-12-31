//! The shared MIME database read from the test's own databases (tests/fixtures/shared-mime-info: their packages'
//! XML and what `update-mime-database` made of them, its README says how), each of its two forms, the cache and the
//! text files, answering the same; and, where this machine has one, the system's database read both ways.

use super::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shared-mime-info").join(name)
}

/// A temporary directory of the test's own, gone when dropped.
struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str) -> Temp {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("kompoz-mime-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A copy of a database's text files alone (no `mime.cache`: what is read then).
fn text_copy(dir: &Path, into: &Temp, name: &str) -> PathBuf {
    let to = into.0.join(name);
    std::fs::create_dir_all(&to).unwrap();
    for f in ["globs2", "globs", "magic", "aliases", "subclasses"] {
        if let Ok(b) = std::fs::read(dir.join(f)) {
            std::fs::write(to.join(f), b).unwrap();
        }
    }
    to
}

fn from_cache(dir: &Path) -> DirData {
    cache::parse(&std::fs::read(dir.join("mime.cache")).unwrap()).unwrap()
}

fn sorted(mut v: Vec<&str>) -> Vec<&str> {
    v.sort();
    v
}

/// What the lower test database answers, whichever way it was read.
fn check_low(db: &Database) {
    // ---- globs: weights, the longest suffix, literals, case, patterns
    assert_eq!(sorted(db.globs("a.kdoc")), ["application/x-kompoz-doc", "text/x-kompoz-doc"]);
    assert_eq!(db.type_of_name("x.kw"), Some("application/x-kompoz-heavy"));
    assert_eq!(db.globs("x.kw"), ["application/x-kompoz-heavy", "application/x-kompoz-light"]);
    assert_eq!(db.globs("a.ktar.kgz"), ["application/x-kompoz-tar-gz"]);
    assert_eq!(db.globs("a.kgz"), ["application/x-kompoz-gz"]);
    for n in ["Kompozfile", "kompozfile", "KOMPOZFILE"] {
        assert_eq!(db.globs(n), ["text/x-kompozfile"], "{n}");
    }
    assert_eq!(db.globs("myozfile"), ["text/x-kompoz-anyfile"]);
    assert_eq!(db.globs("x.Kcs"), ["text/x-kompoz-cs"]);
    assert!(db.globs("x.kcs").is_empty() && db.globs("X.KCS").is_empty());
    assert_eq!(db.globs("Kompoz1.cfg"), ["text/x-kompoz-cfg"]);
    assert_eq!(db.globs("KOMPOZA.CFG"), ["text/x-kompoz-cfg"]);
    assert!(db.globs("kompoz12.cfg").is_empty());
    assert_eq!(db.globs("a.KONE"), ["application/x-kompoz-one"]);
    assert!(db.globs("kone").is_empty() && db.globs(".kone").is_empty());
    // (the database says nothing: the table's)
    assert_eq!(db.type_of_name("photo.png"), Some("image/png"));
    assert_eq!(db.type_of_name("x.kcs"), None);
    // ---- magic: priorities, nested, ranges, masks, words
    let m = |b: &[u8]| db.magic(b).map(|(t, _)| t);
    assert_eq!(db.magic(b"PRIO...."), Some(("application/x-kompoz-high", 70)));
    assert_eq!(m(b"KNST....v2"), Some("application/x-kompoz-nested"));
    assert_eq!(m(b"KNST....v3"), Some("application/x-kompoz-nested"));
    assert_eq!(m(b"KNST....v4"), None);
    assert_eq!(m(b"KNST"), None);
    assert_eq!(m(b"....MARK"), Some("application/x-kompoz-ranged"));
    assert_eq!(m(b"................MARK"), Some("application/x-kompoz-ranged"));
    assert_eq!(m(b".................MARK"), None);
    assert_eq!(m(b"Km"), Some("application/x-kompoz-masked"));
    assert_eq!(m(b"KM"), Some("application/x-kompoz-masked"));
    assert_eq!(m(b"Kn"), None);
    assert_eq!(m(b"KZWR"), Some("application/x-kompoz-word"));
    assert_eq!(db.magic(b"KOMPOZ!"), Some(("application/x-kompoz-strong", 90)));
    assert_eq!(m(b"\xd0\xcf\x11\xe0rest"), Some("application/x-kompoz-ole"));
    assert_eq!(db.type_of_bytes(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some("image/png"));
    assert!(db.max_extent() >= 20);
    // ---- aliases and parents
    assert_eq!(db.canonical("Application/X-Kompoz-Alias; x=1"), "application/x-kompoz-doc");
    assert_eq!(db.canonical("application/x-zip-compressed"), "application/zip");
    assert_eq!(db.parents_of("application/x-kompoz-alias"), ["application/x-kompoz-ole"]);
    assert_eq!(db.parents_of("application/x-kompoz-ole"), ["application/octet-stream"]);
    assert_eq!(db.parents_of("text/x-kompoz-doc"), ["text/plain"]);
    assert_eq!(db.parents_of("text/x-kompozfile"), ["text/x-kompoz-anyfile", "text/plain"]);
    assert_eq!(db.parents_of("text/plain"), ["application/octet-stream"]);
    assert!(db.parents_of("inode/directory").is_empty() && db.parents_of("application/octet-stream").is_empty());
    assert!(db.is_a("application/x-kompoz-alias", "application/x-kompoz-ole"));
    assert!(db.is_a("application/x-kompoz-alias", "application/octet-stream"));
    assert!(db.is_a("application/x-kompoz-tar-gz", "application/x-kompoz-gz"));
    assert!(db.is_a("text/x-kompozfile", "text/*") && db.is_a("text/x-kompozfile", "text/plain"));
    assert!(!db.is_a("application/x-kompoz-doc", "text/plain"));
    assert!(db.has_type("application/x-kompoz-strong") && !db.has_type("application/x-kompoz-alias"));
    // ---- extensions
    assert_eq!(db.by_extension("kw"), Some("application/x-kompoz-heavy"));
    assert_eq!(db.by_extension("KW"), Some("application/x-kompoz-heavy"));
    assert_eq!(db.by_extension("Kcs"), Some("text/x-kompoz-cs"));
    assert_eq!(db.by_extension("kcs"), None);
    assert_eq!(db.extension_of("application/x-kompoz-gz"), Some("kgz"));
    assert_eq!(db.extension_of("application/x-kompoz-tar-gz"), Some("ktar.kgz"));
    assert_eq!(db.extension_of("application/x-kompoz-strong"), None);
}

#[test]
fn the_cache_and_the_text_files_answer_the_same() {
    let temp = Temp::new("forms");
    let from_text = Database::merge(vec![text::read(&text_copy(&fixture("low"), &temp, "low")).unwrap()]);
    check_low(&from_text);
    let cached = Database::merge(vec![from_cache(&fixture("low"))]);
    check_low(&cached);
    // (a host-order word: written big-endian in both, swapped on a little-endian machine)
    let host: &[u8] = if cfg!(target_endian = "little") { b"HK" } else { b"KH" };
    assert_eq!(from_text.magic(host).map(|(t, _)| t), Some("application/x-kompoz-host"));
    assert_eq!(cached.magic(host).map(|(t, _)| t), Some("application/x-kompoz-host"));
    // (a directory is read by its cache where it has one)
    let loaded = Database::load(&[fixture("low")]).unwrap();
    check_low(&loaded);
}

#[test]
fn a_higher_directory_takes_a_types_globs_and_magic_away() {
    let temp = Temp::new("merge");
    let both_text = [text_copy(&fixture("high"), &temp, "high"), text_copy(&fixture("low"), &temp, "low")];
    let both_cache = [fixture("high"), fixture("low")];
    for dirs in [&both_text[..], &both_cache[..]] {
        let db = Database::load(dirs).unwrap();
        assert!(db.globs("a.kold").is_empty(), "{dirs:?}");
        assert_eq!(db.globs("a.knew"), ["application/x-kompoz-old"]);
        assert_eq!(db.magic(b"KOLD"), None);
        assert_eq!(db.globs("a.khigh"), ["application/x-kompoz-higher"]);
        assert_eq!(db.canonical("application/x-kompoz-other-name"), "application/x-kompoz-higher");
        // (the lower directory's own answers stay)
        assert_eq!(db.type_of_name("x.kw"), Some("application/x-kompoz-heavy"));
        assert_eq!(db.canonical("application/x-kompoz-alias"), "application/x-kompoz-doc");
    }
    // (without the higher one, the old type has its own)
    let low = Database::load(&[fixture("low")]).unwrap();
    assert_eq!(low.globs("a.kold"), ["application/x-kompoz-old"]);
    assert_eq!(low.magic(b"KOLD").map(|(t, _)| t), Some("application/x-kompoz-old"));
    // (no database in any directory: none)
    assert!(Database::load(&[temp.0.join("nothing")]).is_none());
}

#[test]
fn a_files_type_its_name_then_its_bytes_as_gio_decides() {
    let db = Database::load(&[fixture("low")]).unwrap();
    let temp = Temp::new("files");
    let file = |name: &str, bytes: &[u8]| {
        let p = temp.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };
    // (two types by the name: the bytes decide — a name type that is a kind of the sniffed one)
    assert_eq!(db.type_of_file(&file("a.kdoc", b"\xd0\xcf\x11\xe0\xa1\xb1")), Some("application/x-kompoz-doc"));
    assert_eq!(db.type_of_file(&file("b.kdoc", b"plain words, a text\n")), Some("text/x-kompoz-doc"));
    // (a magic of priority 80 or more wins over the name)
    assert_eq!(db.type_of_file(&file("c.kdoc", b"KOMPOZ!")), Some("application/x-kompoz-strong"));
    // (nothing decides: the first of the name's)
    let d = db.type_of_file(&file("d.kdoc", b"\0\x01\x02\x03\0\0\x07")).unwrap();
    assert!(d == db.globs("d.kdoc")[0], "{d}");
    // (one type by the name: it, whatever the bytes)
    assert_eq!(db.type_of_file(&file("e.kone", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")), Some("application/x-kompoz-one"));
    // (none by the name: the magic's, else the table's by the name, else by the bytes)
    assert_eq!(db.type_of_file(&file("noglob", b"PRIO")), Some("application/x-kompoz-high"));
    assert_eq!(db.type_of_file(&file("main.rs", b"fn main() {}\n")), Some("text/rust"));
    assert_eq!(db.type_of_file(&file("notes", b"some words\n")), Some("text/plain"));
    assert_eq!(db.type_of_file(&file("blob", b"\0\x01\x02\x03\0\0\x07")), None);
    assert_eq!(db.type_of_file(&temp.0), Some(crate::MIME_TYPE_DIR));
    assert_eq!(db.type_of_file(&temp.0.join("gone.kone")), Some("application/x-kompoz-one"));
    assert_eq!(db.type_of_file(&temp.0.join("gone")), None);
    assert_eq!(db.type_of_file(Path::new("/dev/null")), Some("inode/chardevice"));
}

#[test]
fn shell_patterns_as_fnmatch() {
    assert!(fnmatch("*.txt", "a.txt") && fnmatch("*", "") && fnmatch("a*b*c", "aXXbYYc"));
    assert!(!fnmatch("*.txt", "a.txt.gz") && !fnmatch("a?c", "ac"));
    assert!(fnmatch("[Kk]ompoz?.cfg", "kompozX.cfg") && !fnmatch("[Kk]ompoz?.cfg", "Lompoz1.cfg"));
    assert!(fnmatch("x[!0-9]", "xa") && !fnmatch("x[!0-9]", "x5") && fnmatch("x[^a]", "xb"));
    assert!(fnmatch("[]a]", "]") && fnmatch("a[", "a[") && fnmatch("\\*x", "*x") && !fnmatch("\\*x", "ax"));
    assert!(fnmatch("README*", "README.md") && fnmatch("*/x", "a/b/x"));
}

#[test]
fn a_cache_that_isnt_one_is_refused() {
    let good = std::fs::read(fixture("low").join("mime.cache")).unwrap();
    assert!(cache::parse(&good).is_ok());
    for cut in [0, 3, 20, 40, good.len() / 2, good.len() - 1] {
        let _ = cache::parse(&good[..cut]);
    }
    assert!(cache::parse(&good[..10]).is_err());
    let mut wrong = good.clone();
    wrong[1] = 2;
    assert!(cache::parse(&wrong).is_err());
    // (offsets pointing anywhere are errors, never a panic)
    let mut garbage = good.clone();
    for (i, b) in garbage.iter_mut().enumerate().skip(4) {
        *b = (i * 37) as u8;
    }
    let _ = cache::parse(&garbage);
    assert_eq!(text::parse_magic(b"not magic"), Vec::new());
    // (a line it can't read is left out, the rest kept)
    let magic = text::parse_magic(b"MIME-Magic\0\n[50:a/b]\n>x=nonsense\n>0=\0\x02AB\n");
    assert_eq!(magic.len(), 1);
    assert_eq!(magic[0].matchlets.len(), 1);
}

/// The system's database (where this machine has one): its cache and its text files answer the same for every simple
/// glob's names and every magic rule's first test.
#[test]
fn the_systems_database_read_both_ways_answers_the_same() {
    let dir = Path::new("/usr/share/mime");
    if !dir.join("mime.cache").exists() || !dir.join("globs2").exists() {
        println!("  (no system database: skipped)");
        return;
    }
    let cached = Database::merge(vec![from_cache(dir)]);
    let text = Database::merge(vec![text::read(dir).unwrap()]);
    let globs = text::parse_globs2(&std::fs::read_to_string(dir.join("globs2")).unwrap());
    let mut names = 0;
    for g in globs.iter().filter(|g| g.pattern != NOGLOBS) {
        let name = g.pattern.replace('*', "name").replace('?', "x");
        if name.contains('[') {
            continue;
        }
        assert_eq!(sorted(cached.globs(&name)), sorted(text.globs(&name)), "{name}");
        names += 1;
    }
    assert!(names > 100, "{names}");
    for rule in &text.magic {
        let Some(first) = rule.matchlets.first() else { continue };
        let mut data = vec![b' '; first.start];
        data.extend_from_slice(&first.value);
        assert_eq!(cached.magic(&data), text.magic(&data), "{}", rule.mime);
    }
    assert_eq!(cached.aliases, text.aliases);
    assert_eq!(cached.globs("x.png").first(), Some(&"image/png"));
    assert_eq!(cached.type_of_name("backup.tar.gz"), Some("application/x-compressed-tar"));
    assert_eq!(cached.magic(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").map(|(t, _)| t), Some("image/png"));
    assert!(cached.is_a("image/svg+xml", "application/xml"));
}
