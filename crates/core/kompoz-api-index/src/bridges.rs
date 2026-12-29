//! (stage 20) KompozR's prebuilt Android bridges: each Android module of KompozR's (kompoz-platform's, each
//! library's) and each AndroidX, Media3, Kotlin or Guava library they use, built once with each KompozR release
//! (`cargo xtask android bridges`, with Gradle and d8) so that the `kompoz` tool builds an app without Gradle, Kotlin
//! or a JDK.
//!
//! This module is the one model of the bridges' index, its writer and its parser, and the one hash of a module's
//! sources: KompozR's xtask writes the index and the hashes through here, the `kompoz` tool reads the index and
//! compares the hashes through here.
//!
//! # The index
//!
//! A folder of bridges has its index, [`INDEX`] (`kompozr-android-bridges.txt`): text, one record a line, its
//! fields separated by tabs; `#` starts a comment line.
//!
//! ```text
//! format    <major>[.<minor>]                                      the index's format: the first record ([`FORMAT`])
//! kompozr   <KompozR's version the modules are of>
//! min-sdk   <the SDK level the classes are dexed for>
//! module    <crate>  <version>  <package>  <sources' hash>  <folder>   a KompozR module (`kompoz-platform`, …)
//! uses      <crate>  <group:artifact>                              a library the module (above it) runs with
//! artifact  <group:artifact>  <version>  <package | ->  <folder>   a library (one version each)
//! ```
//!
//! A bridge's folder: `classes.dex` (`classes2.dex`, …: d8's, release mode, the index's min SDK; never an R class),
//! and where it has them `AndroidManifest.xml`, `res/` (as the AAR has it, compiled by aapt2 with the app), `R.txt`
//! (the resources its code reads through its package's R: the ids are the app's link's), `assets/`, `jni/<abi>/`
//! (native libraries), `resources/` (a JAR's other files: `META-INF/services/…`).
//!
//! # The format's version
//!
//! The rule is [`crate::format`]'s: a new kind of record a parser can leave out is a new minor, anything else a new
//! major; a strict parse (KompozR's own) takes [`FORMAT`] exactly and nothing unknown, a reader (the tool) leaves out
//! a newer minor's unknown kinds and refuses a newer major, saying to update the tool.
//!
//! - **1.0**: the records above. Written `format 1`, as the bridges of KompozR 0.4.0 have it (the tools released
//!   before this module read that whole number only: a minor is written from 1.1 on).
//!
//! # The sources' hash
//!
//! [`sources_hash`] of a module's `android/` folder is in its `module` record: where the app's graph has the
//! module's sources (a path or Git dependency on KompozR, a checkout), the tool checks the bridges are of those
//! sources.

pub use crate::format::{Format, Mode};
use kompoz_crypto::sha256::Sha256;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The index's file, in the bridges' folder.
pub const INDEX: &str = "kompozr-android-bridges.txt";
/// The format this parser and writer are of.
pub const FORMAT: Format = Format::new(1, 0);

/// A KompozR module's bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    /// Its crate (`kompoz-platform`, `kompoz-camera`).
    pub krate: String,
    /// The crate's version.
    pub version: String,
    /// Its Android package (`dev.kompozr`, `dev.kompozr.camera`).
    pub package: String,
    /// Its sources' hash ([`sources_hash`]).
    pub hash: String,
    /// Its folder in the bridges' (`modules/kompoz-platform`).
    pub folder: String,
    /// The libraries it runs with (`group:artifact`), each an [`Artifact`] of the index.
    pub uses: Vec<String>,
}

/// A library's bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    /// `group:artifact`.
    pub id: String,
    pub version: String,
    /// Its Android package (an AAR's; none: a JAR's).
    pub package: Option<String>,
    /// Its folder in the bridges' (`artifacts/androidx.core/core`).
    pub folder: String,
}

/// The bridges' index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    /// The format the index says.
    pub format: Format,
    /// KompozR's version the modules are of.
    pub kompozr: String,
    pub min_sdk: u32,
    pub modules: Vec<Module>,
    pub artifacts: Vec<Artifact>,
    /// The kinds of the records a reader left out (a newer minor's), with their lines; none in a strict parse.
    pub skipped: Vec<(usize, String)>,
}

impl Index {
    /// The index of `text`. `file` is what the errors call it: each is `<file>:<line>: …`.
    pub fn parse(text: &str, file: &str, mode: Mode) -> Result<Index, String> {
        const WHAT: &str = "the Android bridges' index";
        let mut index = Index {
            format: FORMAT,
            kompozr: String::new(),
            min_sdk: 0,
            modules: Vec::new(),
            artifacts: Vec::new(),
            skipped: Vec::new(),
        };
        let mut skip_unknown = None;
        for (n, line) in text.lines().enumerate().map(|(n, l)| (n + 1, l)) {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = || format!("{file}:{n}: this record doesn't read: `{line}`");
            let f: Vec<&str> = line.split('\t').collect();
            let Some(skip) = skip_unknown else {
                let ["format", version] = f[..] else {
                    return Err(format!("{file}:{n}: the index's first record is `format`, not `{line}`"));
                };
                index.format = Format::parse(version).ok_or_else(bad)?;
                skip_unknown = Some(FORMAT.admits(index.format, mode, WHAT).map_err(|e| format!("{file}:{n}: {e}"))?);
                continue;
            };
            match f[..] {
                ["format", ..] => return Err(format!("{file}:{n}: `format` is the index's first record")),
                ["kompozr", v] => index.kompozr = v.to_string(),
                ["min-sdk", v] => index.min_sdk = v.parse().map_err(|_| bad())?,
                ["module", krate, version, package, hash, folder] => index.modules.push(Module {
                    krate: krate.to_string(),
                    version: version.to_string(),
                    package: package.to_string(),
                    hash: hash.to_string(),
                    folder: folder.to_string(),
                    uses: Vec::new(),
                }),
                ["uses", krate, id] => {
                    let module = index.modules.iter_mut().find(|m| m.krate == krate);
                    module
                        .ok_or_else(|| format!("{file}:{n}: no module {krate} above: `{line}`"))?
                        .uses
                        .push(id.into());
                }
                ["artifact", id, version, package, folder] => index.artifacts.push(Artifact {
                    id: id.to_string(),
                    version: version.to_string(),
                    package: (package != "-").then(|| package.to_string()),
                    folder: folder.to_string(),
                }),
                ["kompozr" | "min-sdk" | "module" | "uses" | "artifact", ..] => return Err(bad()),
                [kind, ..] if skip => index.skipped.push((n, kind.to_string())),
                _ => return Err(format!("{file}:{n}: an unknown kind of record (format {}): `{line}`", index.format)),
            }
        }
        if skip_unknown.is_none() {
            return Err(format!("{file}: the index's first record is `format`: it has no record"));
        }
        Ok(index)
    }

    /// The index of the bridges in `dir` (its [`INDEX`]), as a reader takes it.
    pub fn read(dir: &Path) -> Result<Index, String> {
        let path = dir.join(INDEX);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Index::parse(&text, &path.display().to_string(), Mode::Reader)
    }

    /// The index's text, in [`FORMAT`] (what [`Index::parse`] reads back strictly).
    pub fn write(&self) -> String {
        let mut out = String::from("# KompozR's prebuilt Android bridges (`cargo xtask android bridges`; the format: ");
        out.push_str("kompoz-api-index's `bridges` module)\n");
        // (`1`, not `1.0`: what the tools released before the minor read)
        let _ = match FORMAT.minor {
            0 => writeln!(out, "format\t{}", FORMAT.major),
            _ => writeln!(out, "format\t{FORMAT}"),
        };
        let _ = writeln!(out, "kompozr\t{}\nmin-sdk\t{}", self.kompozr, self.min_sdk);
        for m in &self.modules {
            let _ = writeln!(out, "module\t{}\t{}\t{}\t{}\t{}", m.krate, m.version, m.package, m.hash, m.folder);
            for id in &m.uses {
                let _ = writeln!(out, "uses\t{}\t{id}", m.krate);
            }
        }
        for a in &self.artifacts {
            let package = a.package.as_deref().unwrap_or("-");
            let _ = writeln!(out, "artifact\t{}\t{}\t{package}\t{}", a.id, a.version, a.folder);
        }
        out
    }

    pub fn module(&self, krate: &str) -> Option<&Module> {
        self.modules.iter().find(|m| m.krate == krate)
    }

    pub fn artifact(&self, id: &str) -> Option<&Artifact> {
        self.artifacts.iter().find(|a| a.id == id)
    }
}

/// A module's sources' hash: its `android/` folder's files (not its top `build/`, `.gradle/`, `.cxx/`), by their
/// paths relative to it (`/`-separated, sorted), each its path, a newline, its size (8 bytes, little-endian) and its
/// bytes (carriage returns left out of both: a Git checkout on Windows may have CRLF where the bridges' had LF), in
/// one SHA-256, in hexadecimal.
pub fn sources_hash(dir: &Path) -> Result<String, String> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, PathBuf>) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if path.is_dir() {
                if dir == base && matches!(name, "build" | ".gradle" | ".cxx") {
                    continue;
                }
                walk(&path, base, out)?;
            } else if let Ok(relative) = path.strip_prefix(base) {
                out.insert(relative.to_string_lossy().replace('\\', "/"), path);
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    walk(dir, dir, &mut files)?;
    let mut h = Sha256::new();
    for (relative, path) in files {
        let mut bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        bytes.retain(|&b| b != b'\r');
        h.update(relative.as_bytes());
        h.update(b"\n");
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    Ok(h.digest().iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "bridges/kompozr-android-bridges.txt";

    /// An index as `cargo xtask android bridges` wrote it for KompozR 0.4.0.
    const TEXT: &str = "# KompozR's prebuilt Android bridges\n\
                        format\t1\nkompozr\t0.4.0\nmin-sdk\t29\n\
                        module\tkompoz-platform\t0.4.0\tdev.kompozr\tabc\tmodules/kompoz-platform\n\
                        uses\tkompoz-platform\torg.jetbrains.kotlin:kotlin-stdlib\n\
                        module\tkompoz-media\t0.4.0\tdev.kompozr.media\tdef\tmodules/kompoz-media\n\
                        uses\tkompoz-media\torg.jetbrains.kotlin:kotlin-stdlib\n\
                        uses\tkompoz-media\tandroidx.core:core\n\
                        artifact\torg.jetbrains.kotlin:kotlin-stdlib\t2.4.21\t-\tartifacts/kotlin-stdlib\n\
                        artifact\tandroidx.core:core\t1.9.0\tandroidx.core\tartifacts/core\n";

    #[test]
    fn an_index_is_read_and_written_back() {
        for mode in [Mode::Strict, Mode::Reader] {
            let i = Index::parse(TEXT, FILE, mode).unwrap();
            assert_eq!((i.format, i.kompozr.as_str(), i.min_sdk), (FORMAT, "0.4.0", 29));
            assert_eq!(i.modules.len(), 2);
            let media = i.module("kompoz-media").unwrap();
            assert_eq!((media.package.as_str(), media.hash.as_str()), ("dev.kompozr.media", "def"));
            assert_eq!(media.folder, "modules/kompoz-media");
            assert_eq!(media.uses, ["org.jetbrains.kotlin:kotlin-stdlib", "androidx.core:core"]);
            assert_eq!(i.artifact("org.jetbrains.kotlin:kotlin-stdlib").unwrap().package, None);
            assert_eq!(i.artifact("androidx.core:core").unwrap().package.as_deref(), Some("androidx.core"));
            assert!(i.module("kompoz-camera").is_none() && i.skipped.is_empty());
            let written = i.write();
            assert!(written.contains("\nformat\t1\nkompozr\t0.4.0\nmin-sdk\t29\n"), "{written}");
            assert_eq!(written.lines().skip(1).collect::<Vec<_>>(), TEXT.lines().skip(1).collect::<Vec<_>>());
            assert_eq!(Index::parse(&written, FILE, Mode::Strict).unwrap(), i);
        }
    }

    #[test]
    fn the_format_is_the_first_record() {
        let e = Index::parse("kompozr\t0.4.0\nformat\t1\n", FILE, Mode::Reader).unwrap_err();
        assert!(e.starts_with("bridges/kompozr-android-bridges.txt:1: the index's first record is `format`"), "{e}");
        assert!(Index::parse("# nothing\n", FILE, Mode::Reader).unwrap_err().contains("no record"));
        let e = Index::parse("format\t1\nformat\t1\n", FILE, Mode::Reader).unwrap_err();
        assert!(e.starts_with("bridges/kompozr-android-bridges.txt:2: "), "{e}");
        assert!(Index::parse("format\tone\n", FILE, Mode::Reader).is_err());
    }

    #[test]
    fn a_reader_leaves_out_a_newer_minors_kinds_and_refuses_a_newer_major() {
        let newer = TEXT.replace("format\t1\n", "format\t1.2\nbuilt-with\td8 9.0\n");
        let i = Index::parse(&newer, FILE, Mode::Reader).unwrap();
        assert_eq!((i.format, i.modules.len(), i.artifacts.len()), (Format::new(1, 2), 2, 2));
        assert_eq!(i.skipped, [(3, "built-with".to_string())]);
        assert!(Index::parse(&newer, FILE, Mode::Strict).unwrap_err().contains("newer"));
        let e = Index::parse(&TEXT.replace("format\t1\n", "format\t2\n"), FILE, Mode::Reader).unwrap_err();
        assert_eq!(
            e,
            "bridges/kompozr-android-bridges.txt:2: the Android bridges' index (format 2.0) is newer than this \
             kompoz tool understands (format 1.0): update the tool"
        );
    }

    #[test]
    fn what_doesnt_read_is_an_error_at_its_line() {
        // an unknown kind in an index that isn't newer, in both modes
        for mode in [Mode::Strict, Mode::Reader] {
            let e = Index::parse(&format!("{TEXT}built-with\td8\n"), FILE, mode).unwrap_err();
            assert!(e.starts_with("bridges/kompozr-android-bridges.txt:12: an unknown kind of record"), "{e}");
        }
        for bad in ["module\tkompoz-x\t0.4.0", "min-sdk\ttwenty", "uses\tkompoz-camera\ta:b", "artifact\ta:b\t1"] {
            let e = Index::parse(&format!("format\t1.5\n{bad}\n"), FILE, Mode::Reader).unwrap_err();
            assert!(e.starts_with("bridges/kompozr-android-bridges.txt:2: "), "{e}");
        }
    }

    #[test]
    fn a_modules_hash_is_its_sources() {
        let dir = std::env::temp_dir().join(format!("kompoz-bridges-hash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("build")).unwrap();
        std::fs::create_dir_all(dir.join("src/main/build")).unwrap();
        std::fs::write(dir.join("build.gradle.kts"), "plugins {}\n").unwrap();
        std::fs::write(dir.join("src/main/A.kt"), "class A\n").unwrap();
        let before = sources_hash(&dir).unwrap();
        // (fixed: the tool and xtask of any commit agree on a folder's hash)
        assert_eq!(before, "30a54deb2fa95706ae7f74ba4ab7c494a8739bac77f88d095933816eaa4a459c");
        // what the build writes at the top isn't the module's sources; a folder named `build` deeper is
        std::fs::write(dir.join("build/x"), "x").unwrap();
        assert_eq!(sources_hash(&dir).unwrap(), before);
        std::fs::write(dir.join("src/main/build/x"), "x").unwrap();
        let deeper = sources_hash(&dir).unwrap();
        assert_ne!(deeper, before);
        // a checkout with CRLF is the same sources
        std::fs::write(dir.join("src/main/A.kt"), "class A\r\n").unwrap();
        assert_eq!(sources_hash(&dir).unwrap(), deeper);
        std::fs::write(dir.join("src/main/A.kt"), "class B\n").unwrap();
        assert_ne!(sources_hash(&dir).unwrap(), deeper);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(sources_hash(&dir).is_err());
    }
}
