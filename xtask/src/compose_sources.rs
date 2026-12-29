//! Where the generators that convert Compose's sources (`material3-tokens`, `material3-strings`, `material-icons`,
//! `compose-ui-strings`, `adaptive-strings`) find them: a local Maven artifact (a `-sources.jar`, an `.aar`), read
//! with kompoz-archive's zip reader.
//!
//! The jars are on the machine that generates (Gradle's cache, `~/.gradle/caches/modules-2/files-2.1`, or the
//! sources downloaded by hand into `~/.cache/compose-src/<anything>/`); a generator's `--check` checks only where its
//! jar is, unless `KOMPOZ_COMPOSE_SOURCES_REQUIRED=1` makes a missing one a failure (CI, which fetches them into
//! `~/.cache/compose-src/ci/` first: [`missing`]).

use std::fs;
use std::path::{Path, PathBuf};

/// The jar of `group:artifact:version` named `<artifact>-<version><suffix>` (`-sources.jar`), in Gradle's cache or,
/// where Gradle never fetched it (a version no Gradle build here depends on), in a directory (two levels at most) of
/// `~/.cache/compose-src/`, where such sources are downloaded by hand; none where it is in neither.
pub fn find(group: &str, artifact: &str, version: &str, suffix: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let file = format!("{artifact}-{version}{suffix}");
    let named = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()) == Some(file.as_str());
    let children = |dir: &Path| -> Vec<PathBuf> {
        fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default()
    };
    let gradle = Path::new(&home).join(".gradle/caches/modules-2/files-2.1").join(group).join(artifact).join(version);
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

/// What a generator does where its sources (`what`) aren't here: `--check` says it skipped (`task: skipped (…)`),
/// unless `KOMPOZ_COMPOSE_SOURCES_REQUIRED=1` (CI, which fetched them: one not found there is a broken fetch, not a
/// machine without them); generating fails.
pub fn missing(task: &str, what: &str, check: bool) -> Result<(), String> {
    if check && !std::env::var("KOMPOZ_COMPOSE_SOURCES_REQUIRED").is_ok_and(|v| v == "1") {
        println!("{task}: skipped ({what})");
        return Ok(());
    }
    Err(format!("{task}: {what}"))
}
