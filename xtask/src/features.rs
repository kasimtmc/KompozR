//! (stage 20 U6/U14) `cargo xtask features [--check] [--list] [--chunk K/N]`: the umbrella's features, checked —
//! our own feature matrix, no tool to install.
//!
//! `--check` reads the manifests only (quick, CI's linux job):
//! - no KompozR crate takes another's default features (`default-features = false` on a dependency whose `default`
//!   isn't empty: the AV1 leak of stage 19, the icons' every theme);
//! - each library's feature of the umbrella enables the features of the libraries its crates depend on (`qr` →
//!   `camera`: the umbrella's re-exports of a library come with the library); a crate's optional dependency on
//!   another library (its integration with it: media's `open_file(PlatformFile)`) is turned on by that library's
//!   feature (`filekit` → `kompoz-media-engine?/filekit`) instead;
//! - every library of `crates/core/kompoz/libraries.txt` has its feature, `full` has every feature but `test`, every
//!   optional dependency of the umbrella is a feature's (`dep:…`).
//!
//! Without `--check` it also builds the matrix (CI's features job, in chunks): `cargo check -p kompoz` with no
//! feature, with each feature alone, with the key combinations (`libraries::KEY_COMBINATIONS`: the template's set
//! among them) and with `full`; each example alone (its own features, not the workspace's union); and a crate of its
//! own depending on `kompoz` without features, whose Kotlin and Rust uses of gated names must fail with the "needs the
//! `material3` library (feature `material3` of `kompoz`)" messages; and one with `icons` only, whose icons of the
//! other themes must fail with "`Icons.Outlined.Search` needs the `icons-outlined` library …" and which builds with the
//! themes' features. `--list` prints the matrix's steps; `--chunk K/N`
//! runs the steps whose index is K-1 modulo N.

use crate::libraries::{self, KEY_COMBINATIONS};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

const UMBRELLA: &str = "crates/core/kompoz/Cargo.toml";
/// The examples the matrix checks one by one (the showcase is `full`'s, checked with the workspace).
const EXAMPLES: &[&str] =
    &["counter", "counter-kotlin", "layer-panel", "window-frame", "filekit", "videowindow", "webview"];

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let mut check_only = false;
    let mut list = false;
    let mut chunk = (1, 1);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--check" => check_only = true,
            "--list" => list = true,
            "--chunk" => {
                let v = it.next().ok_or("--chunk K/N")?;
                let (k, n) = v.split_once('/').ok_or("--chunk K/N")?;
                let (k, n): (usize, usize) =
                    (k.parse().map_err(|_| "--chunk K/N")?, n.parse().map_err(|_| "--chunk K/N")?);
                if k == 0 || k > n {
                    return Err(format!("--chunk {v}: K is 1 to N"));
                }
                chunk = (k, n);
            }
            other => return Err(format!("features: unknown argument {other} (--check, --list, --chunk K/N)")),
        }
    }
    let manifest = read(root, UMBRELLA)?;
    let map = libraries::manifest_feature_map(&manifest);
    let steps = steps(&map);
    if list {
        for (i, s) in steps.iter().enumerate() {
            println!("{:3} {}", i + 1, s.name());
        }
        return Ok(());
    }
    check(root)?;
    println!("features: the manifests keep the rules");
    if check_only {
        return Ok(());
    }
    let mut failed = Vec::new();
    for (i, s) in steps.iter().enumerate().filter(|(i, _)| i % chunk.1 == chunk.0 - 1) {
        println!("features: [{}/{}] {}", i + 1, steps.len(), s.name());
        if let Err(e) = s.run(root) {
            eprintln!("features: {}: {e}", s.name());
            failed.push(s.name());
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(format!("features: failed: {}", failed.join("; "))) }
}

/// The umbrella's feature sets the matrix checks, each once: none (the core), each feature alone, the key
/// combinations, `full` (`cargo xtask api` compares the API of each).
pub fn combinations(root: &Path) -> Result<Vec<Vec<String>>, String> {
    let map = libraries::manifest_feature_map(&read(root, UMBRELLA)?);
    let mut out: Vec<Vec<String>> = Vec::new();
    for s in steps(&map) {
        if let Step::Umbrella(f) = s
            && !out.contains(&f)
        {
            out.push(f);
        }
    }
    Ok(out)
}

fn read(root: &Path, p: &str) -> Result<String, String> {
    fs::read_to_string(root.join(p)).map_err(|e| format!("{p}: {e}"))
}

/// A step of the matrix.
enum Step {
    /// `cargo check -p kompoz` with these features (none: the core).
    Umbrella(Vec<String>),
    /// `cargo check -p <example>`.
    Example(&'static str),
    /// The crate without features whose gated names must fail with the messages.
    Missing,
    /// The crate with `icons` whose icons of other themes must fail with the messages, and build with the themes.
    MissingIconTheme,
}

impl Step {
    fn name(&self) -> String {
        match self {
            Step::Umbrella(f) if f.is_empty() => "kompoz (the core)".to_string(),
            Step::Umbrella(f) => format!("kompoz --features {}", f.join(",")),
            Step::Example(e) => format!("example {e}"),
            Step::Missing => "a missing feature's messages".to_string(),
            Step::MissingIconTheme => "a missing icon theme's messages".to_string(),
        }
    }

    fn run(&self, root: &Path) -> Result<(), String> {
        match self {
            Step::Umbrella(f) => {
                let mut args = vec!["check", "-p", "kompoz"];
                let joined = f.join(",");
                if !f.is_empty() {
                    args.extend(["--features", &joined]);
                }
                cargo(root, &args)
            }
            Step::Example(e) => cargo(root, &["check", "-p", e]),
            Step::Missing => missing_feature(root),
            Step::MissingIconTheme => missing_icon_theme(root),
        }
    }
}

fn cargo(root: &Path, args: &[&str]) -> Result<(), String> {
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("cargo {} failed", args.join(" "))) }
}

/// The matrix: the core, each feature alone, the key combinations, `full`, the examples, the messages.
fn steps(map: &BTreeMap<String, Vec<String>>) -> Vec<Step> {
    let mut out = vec![Step::Umbrella(Vec::new())];
    out.extend(
        map.keys().filter(|f| !matches!(f.as_str(), "default" | "full")).map(|f| Step::Umbrella(vec![f.clone()])),
    );
    out.extend(KEY_COMBINATIONS.iter().map(|c| Step::Umbrella(c.iter().map(|f| f.to_string()).collect())));
    out.push(Step::Umbrella(vec!["full".to_string()]));
    out.extend(EXAMPLES.iter().map(|e| Step::Example(e)));
    out.push(Step::Missing);
    out.push(Step::MissingIconTheme);
    out
}

/// The messages of a missing feature, from a crate of its own (in the workspace's target directory) depending on
/// `kompoz` without features: Kotlin's syntax naming `Text` (material3) and `VideoPlayerSurface` (media), Rust's
/// prelude naming `Surface` (its placeholder's deprecation, denied).
fn missing_feature(root: &Path) -> Result<(), String> {
    let probe = Probe::write(
        root,
        "features-probe",
        "",
        "",
        "@Kompozable\n    fun Probe() {\n        Text(\"x\")\n        VideoPlayerSurface()\n    }",
        "fn main() {}",
        "let _surface = Surface;",
    )?;
    probe.fails_with(
        "the crate without features",
        &[],
        &[
            "`Text` needs the `material3` library (feature `material3` of `kompoz`)",
            "`VideoPlayerSurface` needs the `media` library (feature `media` of `kompoz`)",
            "`Surface` needs the `material3` library (feature `material3` of `kompoz`)",
        ],
        &[],
    )?;
    probe.remove();
    Ok(())
}

/// The messages of a missing icon theme, from a crate of its own depending on `kompoz` with `icons` (the core set's
/// filled icons): Kotlin's `Icons.Outlined.Search` (`icons-outlined`) and `Icons.Filled.Alarm` (an extended icon,
/// `icons-filled`), Rust's `Icons::Outlined::Search()` (its theme's placeholder's deprecation, denied) and (stage 20)
/// `Icons::Filled::Alarm`, `Icons::AutoMirrored::Filled::Article` (extended icons: their placeholders', denied); none
/// for the core set's `Icons.Filled.Add` nor Kotlin's `List`, and the crate builds with the themes' features (no
/// false positive: Rust's core icon `Icons::Filled::Add()` beside the extended ones).
fn missing_icon_theme(root: &Path) -> Result<(), String> {
    let probe = Probe::write(
        root,
        "features-probe-icons",
        ", features = [\"icons\"]",
        "\n[features]\nthemes = [\"kompoz/icons-outlined\", \"kompoz/icons-filled\"]\n",
        "fun icons(): List<ImageVector> = listOf(Icons.Outlined.Search, Icons.Filled.Alarm, Icons.Filled.Add)\n    \
         fun sizes(): Int = List(3) { it }.size",
        "fn main() {\n    let _ = (icons(), sizes());\n}",
        "let _search = Icons::Outlined::Search();\n    \
         let _icons: [ImageVector; 3] = [Icons::Filled::Alarm(), Icons::AutoMirrored::Filled::Article(), \
         Icons::Filled::Add()];",
    )?;
    probe.fails_with(
        "the crate with `icons` only",
        &[],
        &[
            "`Icons.Outlined.Search` needs the `icons-outlined` library (feature `icons-outlined` of `kompoz`)",
            "`Icons.Filled.Alarm` needs the `icons-filled` library (feature `icons-filled` of `kompoz`)",
            "`Icons::Outlined` needs the `icons-outlined` library (feature `icons-outlined` of `kompoz`)",
            "an extended icon of `Icons::Filled` needs the `icons-filled` library (feature `icons-filled` of `kompoz`)",
            "an extended icon of `Icons::AutoMirrored::Filled` needs the `icons-filled` library (feature \
             `icons-filled` of `kompoz`)",
        ],
        &["`Icons.Filled.Add` needs", "`List` needs"],
    )?;
    let out = probe.check(&["--features", "themes"])?;
    if !out.status.success() {
        return Err(format!("the crate with the themes failed:\n{}", tail(&String::from_utf8_lossy(&out.stderr))));
    }
    probe.remove();
    Ok(())
}

/// A crate of its own in the workspace's target directory, depending on `kompoz`: a Kotlin bin and a Rust bin.
struct Probe {
    dir: std::path::PathBuf,
    target: std::path::PathBuf,
}

impl Probe {
    /// `kompoz` the dependency's extra keys (`, features = [...]`), `features` the crate's own `[features]`, `kotlin`
    /// the `kompoz! {}` block's text and `kotlin_main` its bin's `main`, `rust` the Rust bin's `main`'s body (with
    /// the prelude, `deprecated` denied).
    fn write(
        root: &Path,
        name: &str,
        kompoz: &str,
        features: &str,
        kotlin: &str,
        kotlin_main: &str,
        rust: &str,
    ) -> Result<Probe, String> {
        let dir = root.join("target").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/bin")).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = root.join("crates/core/kompoz").to_string_lossy().replace('\\', "/");
        let files = [
            (
                "Cargo.toml",
                format!(
                    "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n\
                     [dependencies]\nkompoz = {{ path = \"{path}\"{kompoz} }}\n{features}\n[workspace]\n"
                ),
            ),
            (
                "src/bin/kotlin.rs",
                format!("use kompoz::prelude::*;\n\nkompoz! {{\n    {kotlin}\n}}\n\n{kotlin_main}\n"),
            ),
            (
                "src/bin/rust.rs",
                format!("#![deny(deprecated)]\nuse kompoz::prelude::*;\n\nfn main() {{\n    {rust}\n}}\n"),
            ),
        ];
        for (file, text) in &files {
            fs::write(dir.join(file), text).map_err(|e| format!("{file}: {e}"))?;
        }
        // (the workspace's lock: the same versions, nothing fetched)
        fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?;
        Ok(Probe { dir, target: root.join("target") })
    }

    fn check(&self, args: &[&str]) -> Result<std::process::Output, String> {
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["check", "--keep-going", "--bins", "--manifest-path"])
            .arg(self.dir.join("Cargo.toml"))
            .args(args)
            .env("CARGO_TARGET_DIR", &self.target)
            .output()
            .map_err(|e| format!("cargo: {e}"))
    }

    /// `cargo check` with `args` must fail, saying each of `expected` and none of `unexpected`.
    fn fails_with(&self, what: &str, args: &[&str], expected: &[&str], unexpected: &[&str]) -> Result<(), String> {
        let out = self.check(args)?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        let missing: Vec<&str> = expected.iter().copied().filter(|e| !stderr.contains(e)).collect();
        let wrong: Vec<&str> = unexpected.iter().copied().filter(|e| stderr.contains(e)).collect();
        if out.status.success() || !missing.is_empty() || !wrong.is_empty() {
            return Err(format!(
                "{what} {}; missing: {missing:?}; said wrongly: {wrong:?}\n{}",
                if out.status.success() { "built" } else { "failed otherwise" },
                tail(&stderr)
            ));
        }
        Ok(())
    }

    fn remove(&self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// The last 40 lines of a command's output.
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(40)..].join("\n")
}

/// The manifests' rules (see the module's docs).
pub fn check(root: &Path) -> Result<(), String> {
    let table = libraries::table(root)?;
    let manifest = read(root, UMBRELLA)?;
    let map = libraries::manifest_feature_map(&manifest);
    let crates = workspace_crates(root)?;
    let mut errors = Vec::new();
    // (no crate takes another's defaults)
    for c in crates.values() {
        for d in &c.deps {
            if let Some(dep) = crates.get(&d.name)
                && !dep.default.is_empty()
                && !d.no_default
            {
                errors.push(format!(
                    "{}/Cargo.toml: `{}` takes its default features ({}): `default-features = false`, and \
                     the features it needs named",
                    c.dir,
                    d.name,
                    dep.default.join(", ")
                ));
            }
        }
    }
    // (each library's feature enables those of the libraries its crates depend on)
    for l in &table.libraries {
        let Some(f) = &l.feature else { continue };
        if !map.contains_key(f) {
            errors.push(format!("{UMBRELLA}: the library {} has no feature `{f}`", l.name));
            continue;
        }
        let on = libraries::closure(&map, &[f]);
        for k in &l.crates {
            let Some(c) = crates.get(&k.replace('_', "-")) else { continue };
            for d in &c.deps {
                let Some(other) = table.library_of(&d.name.replace('-', "_")) else { continue };
                // (stage 20) An optional dependency on another library is the crate's integration with it, there only
                // where the app adds both (media's `open_file(PlatformFile)` with FileKit): the other library's
                // feature turns it on (`kompoz-media-engine?/filekit`), this one doesn't enable it.
                if d.optional {
                    if let Some(g) = &other.feature
                        && other.name != l.name
                        && !map
                            .get(g)
                            .is_some_and(|items| items.iter().any(|i| i.starts_with(&format!("{}?/", c.name))))
                    {
                        errors.push(format!(
                            "{UMBRELLA}: `{g}` must turn on {}'s integration with it (`{}?/<its feature>`: {} \
                             depends on {} optionally)",
                            c.name, c.name, c.name, d.name
                        ));
                    }
                    continue;
                }
                if let Some(g) = &other.feature
                    && other.name != l.name
                    && !on.contains(g.as_str())
                {
                    errors.push(format!(
                        "{UMBRELLA}: `{f}` must enable `{g}` ({} depends on {}, the {} library)",
                        c.name, d.name, other.name
                    ));
                }
            }
        }
    }
    // (`full` is every feature but `test`; every optional dependency a feature's)
    let all: BTreeSet<&str> = map.keys().map(String::as_str).filter(|f| !matches!(*f, "default" | "test")).collect();
    let full = libraries::closure(&map, &["full"]);
    for f in all.difference(&full) {
        errors.push(format!("{UMBRELLA}: `full` doesn't enable `{f}`"));
    }
    if full.contains("test") {
        errors.push(format!("{UMBRELLA}: `full` enables `test` (a dev-dependency's feature)"));
    }
    if map.get("default").is_some_and(|d| !d.is_empty()) {
        errors.push(format!("{UMBRELLA}: `default` must be the core alone (empty)"));
    }
    let named: BTreeSet<&str> = map.values().flatten().filter_map(|i| i.strip_prefix("dep:")).collect();
    if let Some(umbrella) = crates.get("kompoz") {
        for d in umbrella.deps.iter().filter(|d| d.optional) {
            if !named.contains(d.name.as_str()) {
                errors.push(format!("{UMBRELLA}: the optional {} is no feature's (`dep:{}`)", d.name, d.name));
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

/// A workspace crate's manifest, as the checks read it.
struct Crate {
    name: String,
    dir: String,
    /// Its `default` feature's list.
    default: Vec<String>,
    /// Its KompozR dependencies (normal and build, any target's).
    deps: Vec<Dep>,
}

struct Dep {
    name: String,
    no_default: bool,
    optional: bool,
}

/// KompozR's crates (`crates/core/*`, `crates/libs/*` and the language server's `editors/kompoz-lsp`), by package name.
fn workspace_crates(root: &Path) -> Result<BTreeMap<String, Crate>, String> {
    let mut out = BTreeMap::new();
    let mut dirs = crate::crate_dirs(root)?;
    dirs.push(root.join("editors/kompoz-lsp"));
    for d in dirs {
        let Ok(text) = fs::read_to_string(d.join("Cargo.toml")) else { continue };
        let shown = d.strip_prefix(root).unwrap_or(&d).to_string_lossy().replace('\\', "/");
        let c = parse_crate(&text, &shown);
        out.insert(c.name.clone(), c);
    }
    Ok(out)
}

fn parse_crate(text: &str, dir: &str) -> Crate {
    let mut name = dir.rsplit('/').next().unwrap_or(dir).to_string();
    let mut section = String::new();
    let mut deps = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.trim_matches(|c| c == '[' || c == ']').to_string();
            continue;
        }
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if section == "package"
            && let Some(v) = line.strip_prefix("name = ")
        {
            name = v.trim_matches('"').to_string();
        }
        let deps_section = section == "dependencies"
            || section == "build-dependencies"
            || (section.starts_with("target.")
                && (section.ends_with(".dependencies") || section.ends_with(".build-dependencies")));
        if deps_section
            && let Some((key, value)) = line.split_once('=')
            && key.trim().starts_with("kompoz")
        {
            let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
            deps.push(Dep {
                name: key.trim().to_string(),
                no_default: compact.contains("default-features=false"),
                optional: compact.contains("optional=true"),
            });
        }
    }
    let default = libraries::manifest_feature_map(text).remove("default").unwrap_or_default();
    Crate { name, dir: dir.to_string(), default, deps }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_reads() {
        let c = parse_crate(
            "[package]\nname = \"kompoz-x\"\n[features]\ndefault = [\"a\"]\na = []\n[dependencies]\n\
             kompoz-y = { path = \"../y\", default-features = false, optional = true }\nsyn = \"2\"\n\
             [target.'cfg(unix)'.dependencies]\nkompoz-z = { path = \"../z\" }\n[dev-dependencies]\n\
             kompoz-w = { path = \"../w\" }\n",
            "kompoz-x",
        );
        assert_eq!(c.name, "kompoz-x");
        assert_eq!(c.default, ["a"]);
        let deps: Vec<(&str, bool, bool)> =
            c.deps.iter().map(|d| (d.name.as_str(), d.no_default, d.optional)).collect();
        assert_eq!(deps, [("kompoz-y", true, true), ("kompoz-z", false, false)]);
    }

    #[test]
    fn the_matrix_has_each_feature_alone() {
        let map = BTreeMap::from([
            ("default".to_string(), vec![]),
            ("full".to_string(), vec!["a".to_string()]),
            ("a".to_string(), vec![]),
        ]);
        let names: Vec<String> = steps(&map).iter().map(Step::name).collect();
        assert_eq!(names[0], "kompoz (the core)");
        assert_eq!(names[1], "kompoz --features a");
        assert!(names.contains(&"kompoz --features full".to_string()));
        assert!(names.contains(&"kompoz --features material3".to_string()));
        assert!(names.contains(&"a missing feature's messages".to_string()));
        assert_eq!(names.last().map(String::as_str), Some("a missing icon theme's messages"));
    }
}
