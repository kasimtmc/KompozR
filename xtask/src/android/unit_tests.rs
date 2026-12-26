//! `cargo xtask android unit-tests [--online] [--max-workers <n>]`: the host tests of KompozR's Android modules
//! (each `crates/{core,libs}/<crate>/android/src/test`: plain Kotlin and Java on the JVM, JUnit, no device), run by
//! Gradle's `testDebugUnitTest` on the showcase's project (every module included, as `bridges` builds them), then
//! read back from their JUnit reports: each module with tests must have run some, none failed. CI's android job runs
//! it after the bridges are built; the build without Gradle (the kompoz tool's, from the prebuilt bridges) has no
//! test runner of its own, and the bridges' classes are these modules' own, built by the same Gradle.
//!
//! Gradle runs offline unless --online, as the other Android tasks; `--max-workers` caps its workers (a small
//! machine's).

use super::project;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A module with host tests: its crate, its Gradle path on the showcase's project, its folder.
#[derive(Debug, PartialEq)]
struct Module {
    name: String,
    path: String,
    dir: PathBuf,
}

/// The Android modules that have host tests (`android/src/test`), by crate.
fn modules(root: &Path) -> Result<Vec<Module>, String> {
    let mut found = Vec::new();
    for dir in crate::crate_dirs(root)? {
        let android = dir.join("android");
        if !android.join("build.gradle.kts").is_file() || !android.join("src/test").is_dir() {
            continue;
        }
        let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        found.push(Module { path: gradle_path(&name), name, dir: android });
    }
    Ok(found)
}

/// A crate's Android module's path on the showcase's project (its settings.gradle.kts: the core's is `:kompoz`).
fn gradle_path(name: &str) -> String {
    if name == "kompoz-platform" { ":kompoz".to_string() } else { format!(":{name}") }
}

/// What a JUnit report says (its `<testsuite>`'s counts).
#[derive(Debug, Default, PartialEq)]
struct Counts {
    tests: u64,
    failures: u64,
    errors: u64,
    skipped: u64,
}

/// A JUnit report's suite: its name and its counts.
fn suite(text: &str) -> Result<(String, Counts), String> {
    let root = kompoz_api_index::xml::parse(text)?;
    if root.name != "testsuite" {
        return Err(format!("a JUnit report's root is <{}>", root.name));
    }
    let count = |name: &str| -> Result<u64, String> {
        root.attribute(name).unwrap_or("0").parse().map_err(|_| format!("a JUnit report's {name}"))
    };
    let counts = Counts {
        tests: count("tests")?,
        failures: count("failures")?,
        errors: count("errors")?,
        skipped: count("skipped")?,
    };
    Ok((root.attribute("name").unwrap_or("?").to_string(), counts))
}

pub(super) fn run(workspace: &Path, args: &[&str]) -> Result<(), String> {
    const USAGE: &str = "usage: cargo xtask android unit-tests [--online] [--max-workers <n>]";
    let mut online = false;
    let mut workers = None;
    let mut it = args.iter();
    while let Some(&arg) = it.next() {
        match arg {
            "--online" => online = true,
            "--max-workers" => workers = Some(it.next().ok_or(USAGE)?.to_string()),
            other => return Err(format!("{other}?\n{USAGE}")),
        }
    }
    let modules = modules(workspace)?;
    if modules.is_empty() {
        return Err("no Android module has host tests (android/src/test)".into());
    }
    // (an earlier run's reports aren't this one's)
    let reports = |m: &Module| m.dir.join("build/test-results/testDebugUnitTest");
    for module in &modules {
        let _ = std::fs::remove_dir_all(reports(module));
    }
    let project = project(workspace);
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let mut gradle = Command::new(&gradlew);
    gradle.current_dir(&project).arg("--no-daemon").arg("-Pkompozr.crate=showcase");
    if !online {
        gradle.arg("--offline");
    }
    if let Some(n) = &workers {
        gradle.arg(format!("--max-workers={n}"));
    }
    gradle.args(modules.iter().map(|m| format!("{}:testDebugUnitTest", m.path))).env("ANDROID_HOME", super::sdk());
    println!("unit-tests: {}", modules.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", "));
    let status = gradle.status().map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    let mut total = Counts::default();
    let mut errors = Vec::new();
    for module in &modules {
        let dir = reports(module);
        let mut files: Vec<PathBuf> =
            std::fs::read_dir(&dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
        files.retain(|f| f.extension().is_some_and(|e| e == "xml"));
        files.sort();
        let mut ran = 0;
        for file in files {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let (name, c) = suite(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            println!(
                "  {}: {name}: {} tests, {} failed, {} skipped",
                module.name,
                c.tests,
                c.failures + c.errors,
                c.skipped
            );
            if c.failures + c.errors > 0 {
                errors.push(format!("{}: {name}: {} failed", module.name, c.failures + c.errors));
            }
            ran += c.tests - c.skipped;
            total.tests += c.tests;
            total.failures += c.failures;
            total.errors += c.errors;
            total.skipped += c.skipped;
        }
        if ran == 0 {
            errors.push(format!("{}: its host tests ran none ({} has no report)", module.name, dir.display()));
        }
    }
    println!(
        "unit-tests: {} tests in {} module{}, {} failed, {} skipped",
        total.tests,
        modules.len(),
        if modules.len() == 1 { "" } else { "s" },
        total.failures + total.errors,
        total.skipped
    );
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::{Counts, gradle_path, modules, suite};
    use std::path::Path;

    #[test]
    fn a_junit_reports_counts_are_read() {
        let report = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite \
            name=\"dev.kompozr.media.exoplayer.KompozPlayerHandoverTest\" tests=\"6\" skipped=\"1\" failures=\"0\" \
            errors=\"0\" timestamp=\"2026-12-25T12:00:00\" hostname=\"h\" time=\"0.01\">\n  <properties/>\n  \
            <testcase name=\"a\" classname=\"c\" time=\"0.0\"/>\n</testsuite>\n";
        let (name, counts) = suite(report).unwrap();
        assert_eq!(name, "dev.kompozr.media.exoplayer.KompozPlayerHandoverTest");
        assert_eq!(counts, Counts { tests: 6, failures: 0, errors: 0, skipped: 1 });
        assert!(suite("<testsuites/>").is_err());
    }

    #[test]
    fn the_modules_with_host_tests_are_found_with_their_gradle_paths() {
        assert_eq!(gradle_path("kompoz-platform"), ":kompoz");
        assert_eq!(gradle_path("kompoz-media-exoplayer"), ":kompoz-media-exoplayer");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let found = modules(root).unwrap();
        assert!(found.iter().any(|m| m.name == "kompoz-media-exoplayer" && m.path == ":kompoz-media-exoplayer"));
        assert!(found.iter().all(|m| m.dir.join("src/test").is_dir()));
    }
}
