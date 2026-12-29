//! (deprecated: kompoz-archive's `zip::ZipReader`, kept here for one release) Reading a zip's entries, as the
//! generators read the Kotlin sources of a local Maven artifact (a `-sources.jar`) and the kompoz tool an APK.
//!
//! The reader is kompoz-archive's `zip::ZipReader` now (zip64, Unix modes, symbolic links, CRC-32 checked, every
//! path checked as it is opened): [`Jar`] is a wrapper of it with its old methods. [`Jar::find`] and [`missing`], the
//! generators' own rules for where Compose's sources are, moved to KompozR's xtask.

#![allow(deprecated)]

use std::fs;
use std::path::{Path, PathBuf};

use kompoz_archive::zip::ZipReader;

/// A zip's entries, read from its bytes.
#[deprecated(since = "0.6.0", note = "use kompoz-archive's `zip::ZipReader`")]
pub struct Jar(ZipReader);

/// What a generator does where its sources (`what`) aren't here: `--check` says it skipped (`task: skipped (…)`),
/// unless `KOMPOZ_COMPOSE_SOURCES_REQUIRED=1` (CI, which fetched them: one not found there is a broken fetch, not a
/// machine without them); generating fails.
#[deprecated(since = "0.6.0", note = "KompozR's generators' own rule, in its xtask now")]
pub fn missing(task: &str, what: &str, check: bool) -> Result<(), String> {
    if check && !std::env::var("KOMPOZ_COMPOSE_SOURCES_REQUIRED").is_ok_and(|v| v == "1") {
        println!("{task}: skipped ({what})");
        return Ok(());
    }
    Err(format!("{task}: {what}"))
}

impl Jar {
    /// The jar of `group:artifact:version` named `<artifact>-<version><suffix>` (`-sources.jar`), in Gradle's cache
    /// or, where Gradle never fetched it (a version no Gradle build here depends on), in a directory (two levels at
    /// most) of `~/.cache/compose-src/`, where such sources are downloaded by hand; none where it is in neither.
    #[deprecated(since = "0.6.0", note = "KompozR's generators' own rule, in its xtask now")]
    pub fn find(group: &str, artifact: &str, version: &str, suffix: &str) -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        let file = format!("{artifact}-{version}{suffix}");
        let named = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()) == Some(file.as_str());
        let children = |dir: &Path| -> Vec<PathBuf> {
            fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default()
        };
        let gradle =
            Path::new(&home).join(".gradle/caches/modules-2/files-2.1").join(group).join(artifact).join(version);
        let mut found: Vec<PathBuf> =
            children(&gradle).iter().flat_map(|hash| children(hash)).filter(|p| named(p)).collect();
        if found.is_empty() {
            let cache = Path::new(&home).join(".cache/compose-src");
            for dir in children(&cache).into_iter().filter(|d| d.is_dir()) {
                found.extend(children(&dir).iter().filter(|p| named(p)).cloned());
                for sub in children(&dir).into_iter().filter(|d| d.is_dir()) {
                    found.extend(children(&sub).into_iter().filter(|p| named(p)));
                }
            }
        }
        found.sort();
        found.into_iter().next()
    }

    pub fn open(path: &Path) -> Result<Jar, String> {
        Ok(Jar(ZipReader::open(path)?))
    }

    /// The names of its entries under `prefix` ending in `suffix`, sorted.
    pub fn names(&self, prefix: &str, suffix: &str) -> Vec<String> {
        self.0.names(prefix, suffix)
    }

    /// Every entry's name, in the archive's order.
    pub fn all_names(&self) -> Vec<String> {
        self.0.all_names()
    }

    /// Whether an entry is compressed (deflated) in the archive.
    pub fn deflated(&self, name: &str) -> bool {
        self.0.deflated(name)
    }

    /// An entry's text (UTF-8).
    pub fn text(&self, name: &str) -> Result<String, String> {
        Ok(self.0.text(name)?)
    }

    /// An entry's bytes, inflated.
    pub fn bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        Ok(self.0.bytes(name)?)
    }
}
