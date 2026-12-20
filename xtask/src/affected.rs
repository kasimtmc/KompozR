//! (stage 20) `cargo xtask affected [--base <ref> | --files <path>… | --full] [--json] [--github-output <file>]`:
//! which packages a change touches, which packages that affects, and which of CI's jobs must run for it.
//!
//! - The touched files: `--base <ref>`'s (`git diff --name-only` from the merge base of `<ref>` and `HEAD`, the
//!   working tree's changes and untracked files included), or `--files`' list.
//! - A file belongs to the package whose folder holds it (the deepest one, `cargo metadata --offline --no-deps`), or
//!   to a package that reads it from another's folder (`#[path = "../../…"]`, `include_str!`/`include_bytes!`, a
//!   path joined to `CARGO_MANIFEST_DIR`: [`cross_reads`]). Those packages are the changed ones.
//! - Outside the packages: [`EVERYTHING`]'s files (the workflow, the root manifest and lock file, the toolchain,
//!   `.cargo/`, …) mean everything, [`DOCS`]' the docs checks only, [`NOTHING`]'s no job; a job's own files are in
//!   its [`Covers::Files`]. A file no rule names means everything (a new kind of file is tested until a rule says
//!   otherwise).
//! - The affected packages: those whose build has a changed package — the package with all its features and its
//!   dev-dependencies, its dependencies with the features they are asked for (cargo's own rule, `dep:`, `a/b`, `a?/b`
//!   and implicit features; every target's dependencies) — so a library's change affects the umbrella and the apps
//!   that enable it, not an app that doesn't.
//! - A change of the core (the umbrella's own build, no feature: [`CORE_ROOT`]) or of xtask means everything.
//! - The jobs: [`JOBS`], one table, what each covers; a job runs if one of its entries holds. A platform's job runs
//!   when a changed package carries that platform's code ([`PLATFORMS`], checked against the code by a test; the core
//!   carries every platform): code the platform doesn't gate compiles and runs alike everywhere, and the Linux jobs
//!   test it and its dependents.
//!
//! On a push to main, a tag and a run by hand (by default) CI asks for `--full`: every job, every package. The output
//! is text, or JSON (`--json`), and GitHub Actions' outputs (`--github-output "$GITHUB_OUTPUT"`): `full`, `jobs` and
//! `packages` (JSON arrays: `contains(fromJSON(needs.changes.outputs.jobs), 'linux')`), `cargo-args` (`--workspace`
//! or `-p a -p b …`) and `cargo-args-no-showcase` (the same without the showcase, which the Windows job tests apart).

use crate::package::json::{self, Json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The package whose default build is the core: a change to one of its crates is a change to everything.
pub(crate) const CORE_ROOT: &str = "kompoz";
/// Packages whose change means everything besides the core's (CI's own tasks and checks).
const EVERYTHING_PACKAGES: &[&str] = &["xtask"];

/// Files outside the packages that mean everything: how everything is built and checked.
pub(crate) const EVERYTHING: &[&str] = &[
    ".github/workflows/ci.yml",
    ".github/actions/**",
    ".github/compose-sources.sha256",
    ".cargo/**",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "clippy.toml",
    ".gitattributes",
];
/// Files outside the packages that only the docs checks read (`cargo xtask docs --check`: the guide's pages and the
/// READMEs against the guide's examples; `components-list --check`), or no check at all but the docs': the root's
/// Markdown (README, CHANGELOG, CONTRIBUTING, PLAN), docs/ (its examples are a package: guide-examples).
pub(crate) const DOCS: &[&str] = &["docs/**", "*.md", "LICENSE", "NOTICE"];
/// Files outside the packages that no job reads: the other workflows (miri-weekly.yml runs on its own schedule), the
/// install scripts (a user's, by hand).
pub(crate) const NOTHING: &[&str] =
    &[".gitignore", ".github/workflows/miri-weekly.yml", "scripts/install.sh", "scripts/install.ps1"];

/// A platform whose code a package can carry (what a platform's job builds and runs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Platform {
    Linux,
    Windows,
    Macos,
    Android,
    Web,
    /// Drawing on a GPU: the GPU crate's dependents, and the examples whose shots the gpu job compares.
    Gpu,
}

impl Platform {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Platform::Linux => "linux",
            Platform::Windows => "windows",
            Platform::Macos => "macos",
            Platform::Android => "android",
            Platform::Web => "web",
            Platform::Gpu => "gpu",
        }
    }
}

use Platform::{Android, Gpu, Linux, Macos, Web, Windows};

/// The platforms' code each package outside the core carries (the core's crates carry every platform): its
/// `cfg(target_os = …)` / `cfg(unix)` / wasm modules and dependencies, its `android/` module, its JavaScript on the web
/// (`[package.metadata.kompoz.web]`), its Windows resources (`windows/`), and for `gpu` a dependency on kompoz-gpu.
/// A package not here carries none. `platforms_are_declared` checks this against the code.
pub(crate) const PLATFORMS: &[(&str, &[Platform])] = &[
    ("kompoz-authentication", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-av1", &[Linux, Windows, Android, Web]),
    ("kompoz-camera", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-filekit", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-folder-watch", &[Linux, Windows, Macos, Android]),
    ("kompoz-haptics", &[Linux, Macos, Android, Web]),
    ("kompoz-lsp", &[Linux, Macos, Android, Gpu]),
    ("kompoz-media", &[Linux, Windows, Macos, Android, Web, Gpu]),
    ("kompoz-media-control", &[Linux, Windows, Macos]),
    ("kompoz-media-dash", &[Android]),
    ("kompoz-media-engine", &[Macos, Web]),
    ("kompoz-media-hls", &[Android]),
    ("kompoz-media-player", &[Gpu]),
    ("kompoz-media-session", &[Android, Web]),
    ("kompoz-media-smoothstreaming", &[Android]),
    ("kompoz-media-transformer", &[Gpu]),
    ("kompoz-mpv", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-notifications", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-resources", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-scaling", &[Macos, Android, Web]),
    ("kompoz-secrets", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-single-instance", &[Linux, Windows, Macos]),
    ("kompoz-storage-volumes", &[Linux, Windows, Macos, Android]),
    ("kompoz-test", &[Web]),
    ("kompoz-thread", &[Web]),
    ("kompoz-tray", &[Linux, Windows, Macos, Gpu]),
    ("kompoz-video", &[Linux, Windows, Macos, Android, Web, Gpu]),
    ("kompoz-vpx", &[Web]),
    ("kompoz-web-decoder", &[Web]),
    ("kompoz-webview", &[Linux, Windows, Macos, Android, Web]),
    // The examples: their platforms' tests (the Windows, macOS and display jobs run them), their shots (gpu).
    ("counter", &[Linux, Windows, Macos, Gpu]),
    ("counter-kotlin", &[Linux, Windows, Macos, Gpu]),
    ("showcase", &[Linux, Windows, Macos, Android, Web, Gpu]),
    ("filekit", &[Android]),
    ("videowindow", &[Android]),
    ("webview", &[Android, Web]),
];

/// What a job covers: it runs when one of its entries holds.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Covers {
    /// Every run (the selection itself, the final check).
    Always,
    /// Any affected package (the Linux job's build, tests and checks of the workspace).
    AnyPackage,
    /// A docs file touched ([`DOCS`]).
    Docs,
    /// One of these packages affected (its build has a changed package): the packages the job builds and tests.
    Packages(&'static [&'static str]),
    /// A changed package carrying the platform's code.
    Platform(Platform),
    /// One of these files touched (`dir/**`, `*.ext` at the root, or a path).
    Files(&'static [&'static str]),
}

/// A job of `.github/workflows/ci.yml` and what it covers. Every job of the workflow is here (a test says so).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Job {
    pub name: &'static str,
    pub covers: &'static [Covers],
}

const MIRI: &[&str] = &[
    "kompoz-runtime",
    "kompoz-av1",
    "kompoz-vpx",
    "kompoz-graphics",
    "kompoz-vorbis",
    "kompoz-mp3",
    "kompoz-flac",
    "kompoz-cpus",
];
/// The umbrella with every feature (every library) and the examples, each alone.
const FEATURES: &[&str] = &["kompoz", "counter", "counter-kotlin", "filekit", "videowindow", "webview", "showcase"];
const NATIVE_LAYER_SCRIPT: &str = "scripts/check-native-layer.py";

/// The jobs that wait for every other: the check branch protection requires, and the times'.
const FINAL: &[&str] = &["ci-ok", "ci-times"];

/// CI's jobs: the one table the selection is computed from.
pub(crate) const JOBS: &[Job] = &[
    Job { name: "changes", covers: &[Covers::Always] },
    // The workspace's format, generators' checks, clippy and tests (of the affected packages), budgets.
    Job { name: "linux", covers: &[Covers::AnyPackage] },
    // `docs --check` (the guide's and READMEs' quoted examples against docs/guide/examples), `components-list
    // --check` (docs/components.md against the API index, which every package's index fragments make).
    Job { name: "docs", covers: &[Covers::AnyPackage, Covers::Docs] },
    Job { name: "linux-wpe", covers: &[Covers::Packages(&["kompoz-webview"])] },
    Job { name: "linux-display", covers: &[Covers::Platform(Linux), Covers::Files(&[NATIVE_LAYER_SCRIPT])] },
    Job { name: "gpu", covers: &[Covers::Platform(Gpu)] },
    Job { name: "shaders", covers: &[Covers::Packages(&["kompoz-gpu"])] },
    Job { name: "miri", covers: &[Covers::Packages(MIRI)] },
    Job { name: "lsp", covers: &[Covers::Packages(&["kompoz-lsp"])] },
    Job { name: "features", covers: &[Covers::Packages(FEATURES)] },
    Job { name: "cross", covers: &[Covers::Platform(Windows), Covers::Platform(Macos), Covers::Platform(Android)] },
    Job { name: "android", covers: &[Covers::Platform(Android)] },
    Job { name: "android-emulator", covers: &[Covers::Platform(Android)] },
    Job {
        name: "windows",
        covers: &[Covers::Platform(Windows), Covers::Files(&[NATIVE_LAYER_SCRIPT, "LICENSE", "NOTICE"])],
    },
    Job { name: "macos", covers: &[Covers::Platform(Macos), Covers::Files(&[NATIVE_LAYER_SCRIPT])] },
    // The workspace for wasm32 (clippy): the one 32-bit target, where code no platform gates can still differ.
    Job { name: "web-check", covers: &[Covers::AnyPackage] },
    Job { name: "web-gpu", covers: &[Covers::Platform(Web), Covers::Files(&["scripts/web-native-check.py"])] },
    Job { name: "package", covers: &[Covers::Platform(Linux), Covers::Files(&["LICENSE", "NOTICE"])] },
    // (by hand only, as before: the release workflow's packages as a dry run)
    Job {
        name: "packages",
        covers: &[
            Covers::Platform(Linux),
            Covers::Platform(Windows),
            Covers::Platform(Macos),
            Covers::Platform(Android),
            Covers::Platform(Web),
            Covers::Files(&[".github/workflows/release.yml", "LICENSE", "NOTICE"]),
        ],
    },
    Job { name: "vscode", covers: &[Covers::Files(&["editors/vscode-kompozr/**"])] },
    // (by hand only, as before)
    Job { name: "jetbrains", covers: &[Covers::Files(&["editors/jetbrains-kompozr/**"])] },
    Job { name: "ci-ok", covers: &[Covers::Always] },
    // The run's times against its kind's target (xtask/ci-times.txt), after ci-ok: a warning, never a failure.
    Job { name: "ci-times", covers: &[Covers::Always] },
];

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let mut files: Option<Vec<String>> = None;
    let mut base = None;
    let mut full = false;
    let mut as_json = false;
    let mut github_output = None;
    let mut times_file = None;
    let mut kind = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match *arg {
            "--base" => base = Some(*rest.next().ok_or("affected: --base needs a ref")?),
            "--full" => full = true,
            "--check" => return check(root, &Workspace::read(root)?),
            "--json" => as_json = true,
            "--github-output" => github_output = Some(*rest.next().ok_or("affected: --github-output needs a file")?),
            "--files" => files = Some(rest.by_ref().map(|f| f.to_string()).collect()),
            "--times" => {
                times_file = Some(*rest.next().ok_or("affected: --times needs a file (gh run view --json jobs)")?)
            }
            "--kind" => kind = Some(*rest.next().ok_or("affected: --kind needs a kind")?),
            other => {
                return Err(format!(
                    "affected: unknown argument {other:?} (usage: cargo xtask affected [--base <ref> | --files \
                     <path>… | --full] [--json] [--github-output <file>] | cargo xtask affected --check | cargo xtask affected \
                     --times <jobs.json> --kind <kind>)"
                ));
            }
        }
    }
    if let Some(path) = times_file {
        let run = json::parse(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)?;
        let kind = kind.ok_or("affected: --times needs --kind")?;
        print!("{}", crate::ci_times::check_run(&crate::ci_times::Times::read(root)?, &run, kind)?);
        return Ok(());
    }
    let ws = Workspace::read(root)?;
    let selection = if full {
        ws.select_full("asked for (--full)")
    } else {
        let files = match (files, base) {
            (Some(files), None) => files,
            (None, Some(base)) => changed_files(root, base)?,
            (None, None) => changed_files(root, "origin/main")?,
            (Some(_), Some(_)) => return Err("affected: --base or --files, not both".into()),
        };
        ws.select(&files, &cross_reads(root, &ws))
    };
    if let Some(path) = github_output {
        use std::io::Write as _;
        let mut file =
            std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("{path}: {e}"))?;
        file.write_all(selection.github_output().as_bytes()).map_err(|e| format!("{path}: {e}"))?;
    }
    if as_json {
        println!("{}", selection.json());
    } else {
        print!("{}", selection.text());
        if let Ok(times) = crate::ci_times::Times::read(root) {
            let jobs: Vec<&str> = selection.jobs.keys().copied().collect();
            let (wall, runner) = times.estimate(&jobs);
            let target = times.targets.get(selection.kind());
            println!(
                "estimate (the jobs' medians before, {}): wall ~{wall:.0} min, runner ~{runner:.0} min{}",
                crate::ci_times::FILE,
                target.map_or(String::new(), |(w, r)| format!(" (the {} target: {w:.0}, {r:.0})", selection.kind()))
            );
        }
    }
    Ok(())
}

/// The files changed since the merge base of `base` and `HEAD`: committed, in the working tree, untracked.
fn changed_files(root: &Path, base: &str) -> Result<Vec<String>, String> {
    let git = |args: &[&str]| -> Result<String, String> {
        let output = Command::new("git").current_dir(root).args(args).output().map_err(|e| format!("git: {e}"))?;
        if !output.status.success() {
            return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let merge_base = git(&["merge-base", base, "HEAD"])?;
    let mut files: BTreeSet<String> = BTreeSet::new();
    files.extend(git(&["diff", "--name-only", "--no-renames", merge_base.trim()])?.lines().map(String::from));
    files.extend(git(&["ls-files", "--others", "--exclude-standard"])?.lines().map(String::from));
    Ok(files.into_iter().filter(|f| !f.is_empty()).collect())
}

/// Whether `path` (relative, `/`-separated) matches `pattern`: `dir/**` (anything under it), `*.ext` (a file at
/// the root), or the path itself.
pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    if let Some(dir) = pattern.strip_suffix("/**") {
        path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))
    } else if let Some(ext) = pattern.strip_prefix('*') {
        !path.contains('/') && path.ends_with(ext)
    } else {
        pattern == path
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Normal,
    Dev,
    Build,
}

/// A dependency on another package of the workspace.
#[derive(Clone, Debug)]
struct Dep {
    /// The package's index.
    package: usize,
    /// The name the manifest gives it (its `rename`, or the package's name): what features say.
    key: String,
    kind: Kind,
    optional: bool,
    default_features: bool,
    features: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Package {
    pub name: String,
    /// Its folder, relative to the workspace's (`crates/kompoz-sonner`).
    pub dir: String,
    features: BTreeMap<String, Vec<String>>,
    deps: Vec<Dep>,
    /// Its JavaScript on the web (`[package.metadata.kompoz.web]`).
    web_module: bool,
}

/// The workspace's packages, as `cargo metadata --no-deps` has them.
#[derive(Clone, Debug)]
pub(crate) struct Workspace {
    pub packages: Vec<Package>,
}

/// The selection: the changed and affected packages, the jobs to run and why.
#[derive(Clone, Debug, Default)]
pub(crate) struct Selection {
    /// Why everything runs, if it does.
    pub full: Option<String>,
    pub files: Vec<String>,
    pub changed: BTreeSet<String>,
    pub affected: BTreeSet<String>,
    pub docs: bool,
    /// The jobs to run, each with its reason.
    pub jobs: BTreeMap<&'static str, String>,
}

impl Workspace {
    fn read(root: &Path) -> Result<Workspace, String> {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let output = Command::new(cargo)
            .current_dir(root)
            .args(["metadata", "--offline", "--no-deps", "--format-version", "1"])
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !output.status.success() {
            return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        Workspace::parse(&json::parse(&String::from_utf8_lossy(&output.stdout))?)
    }

    pub(crate) fn parse(metadata: &Json) -> Result<Workspace, String> {
        let root = metadata.get("workspace_root").as_str().ok_or("cargo metadata: no workspace_root")?;
        let packages = metadata.get("packages").as_array();
        let index: BTreeMap<&str, usize> =
            packages.iter().enumerate().filter_map(|(i, p)| Some((p.get("name").as_str()?, i))).collect();
        let mut out = Vec::new();
        for p in packages {
            let name = p.get("name").as_str().ok_or("cargo metadata: a package without a name")?;
            let manifest = Path::new(p.get("manifest_path").as_str().ok_or("cargo metadata: no manifest_path")?);
            let dir = manifest
                .parent()
                .and_then(|d| d.strip_prefix(root).ok())
                .ok_or_else(|| format!("{name}: its folder isn't the workspace's"))?;
            let features = match p.get("features") {
                Json::Object(members) => members.iter().map(|(k, v)| (k.clone(), v.strings())).collect(),
                _ => BTreeMap::new(),
            };
            let deps = p
                .get("dependencies")
                .as_array()
                .iter()
                .filter(|d| d.get("path").as_str().is_some())
                .filter_map(|d| {
                    let dep_name = d.get("name").as_str()?;
                    Some(Dep {
                        package: *index.get(dep_name)?,
                        key: d.get("rename").as_str().unwrap_or(dep_name).to_string(),
                        kind: match d.get("kind").as_str() {
                            Some("dev") => Kind::Dev,
                            Some("build") => Kind::Build,
                            _ => Kind::Normal,
                        },
                        optional: matches!(d.get("optional"), Json::Bool(true)),
                        default_features: !matches!(d.get("uses_default_features"), Json::Bool(false)),
                        features: d.get("features").strings(),
                    })
                })
                .collect();
            out.push(Package {
                name: name.to_string(),
                dir: dir.to_string_lossy().replace('\\', "/"),
                features,
                deps,
                web_module: !matches!(p.get("metadata").get("kompoz").get("web"), Json::Null),
            });
        }
        Ok(Workspace { packages: out })
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.packages.iter().position(|p| p.name == name)
    }

    /// The workspace's packages in `root`'s build: `root` with every feature (`all_features`) or its default ones,
    /// with its dev-dependencies (`dev`), its dependencies with the features asked of them, on every target.
    pub(crate) fn build_set(&self, root: usize, all_features: bool, dev: bool) -> BTreeSet<usize> {
        let mut enabled: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        let first = &self.packages[root];
        let start: BTreeSet<String> = if all_features {
            first.features.keys().cloned().collect()
        } else {
            first.features.keys().filter(|f| *f == "default").cloned().collect()
        };
        enabled.insert(root, start);
        // The (package, dependency) pairs activated, for `a?/b`.
        let mut active: BTreeSet<(usize, usize)> = BTreeSet::new();
        loop {
            let mut changed = false;
            let included: Vec<usize> = enabled.keys().copied().collect();
            for p in included {
                let pkg = &self.packages[p];
                let allowed = |d: &Dep| d.kind != Kind::Dev || (dev && p == root);
                let mut activate: Vec<(usize, Vec<String>)> = Vec::new();
                let mut own: Vec<String> = Vec::new();
                for (i, d) in pkg.deps.iter().enumerate() {
                    if allowed(d) && !d.optional {
                        activate.push((i, Vec::new()));
                    }
                }
                let by_key = |key: &str| -> Vec<usize> {
                    pkg.deps.iter().enumerate().filter(|(_, d)| d.key == key && allowed(d)).map(|(i, _)| i).collect()
                };
                for feature in &enabled[&p] {
                    let Some(items) = pkg.features.get(feature) else {
                        // An optional dependency's implicit feature.
                        activate.extend(by_key(feature).into_iter().map(|i| (i, Vec::new())));
                        continue;
                    };
                    for item in items {
                        if let Some(key) = item.strip_prefix("dep:") {
                            activate.extend(by_key(key).into_iter().map(|i| (i, Vec::new())));
                        } else if let Some((key, feature)) = item.split_once('/') {
                            let (key, weak) = match key.strip_suffix('?') {
                                Some(key) => (key, true),
                                None => (key, false),
                            };
                            for i in by_key(key) {
                                if !weak || active.contains(&(p, i)) {
                                    activate.push((i, vec![feature.to_string()]));
                                }
                            }
                        } else if pkg.features.contains_key(item) {
                            own.push(item.clone());
                        } else {
                            activate.extend(by_key(item).into_iter().map(|i| (i, Vec::new())));
                        }
                    }
                }
                for feature in own {
                    changed |= enabled.entry(p).or_default().insert(feature);
                }
                for (i, extra) in activate {
                    let d = &pkg.deps[i];
                    changed |= active.insert((p, i));
                    let target = &self.packages[d.package];
                    let set = enabled.entry(d.package).or_insert_with(|| {
                        changed = true;
                        BTreeSet::new()
                    });
                    if d.default_features && target.features.contains_key("default") {
                        changed |= set.insert("default".to_string());
                    }
                    for feature in d.features.iter().chain(&extra) {
                        changed |= set.insert(feature.clone());
                    }
                }
            }
            if !changed {
                break;
            }
        }
        enabled.into_keys().collect()
    }

    /// The core's packages: the umbrella's build without features.
    pub(crate) fn core(&self) -> BTreeSet<String> {
        let Some(root) = self.index(CORE_ROOT) else { return BTreeSet::new() };
        self.build_set(root, false, false).into_iter().map(|i| self.packages[i].name.clone()).collect()
    }

    /// The package whose folder holds `file` (the deepest).
    fn owner(&self, file: &str) -> Option<usize> {
        self.packages
            .iter()
            .enumerate()
            .filter(|(_, p)| p.dir.is_empty() || file.strip_prefix(&p.dir).is_some_and(|rest| rest.starts_with('/')))
            .max_by_key(|(_, p)| p.dir.len())
            .map(|(i, _)| i)
    }

    /// Whether `package` carries `platform`'s code (the core carries every platform).
    fn carries(&self, core: &BTreeSet<String>, package: &str, platform: Platform) -> bool {
        core.contains(package)
            || PLATFORMS.iter().any(|(name, platforms)| *name == package && platforms.contains(&platform))
    }

    /// Everything: every job, every package.
    pub(crate) fn select_full(&self, why: &str) -> Selection {
        Selection {
            full: Some(why.to_string()),
            affected: self.packages.iter().map(|p| p.name.clone()).collect(),
            jobs: JOBS.iter().map(|j| (j.name, format!("everything: {why}"))).collect(),
            ..Selection::default()
        }
    }

    /// The selection for the touched `files` (relative to the workspace), `cross` the packages that read files of
    /// others' folders ([`cross_reads`]).
    pub(crate) fn select(&self, files: &[String], cross: &[(String, String)]) -> Selection {
        let mut changed = BTreeSet::new();
        let mut docs = false;
        let mut full = None;
        let mut job_files: BTreeMap<&'static str, String> = BTreeMap::new();
        let files: Vec<String> = files
            .iter()
            .map(|f| f.trim().trim_start_matches("./").replace('\\', "/"))
            .filter(|f| !f.is_empty())
            .collect();
        for file in &files {
            let mut claimed = false;
            for job in JOBS {
                for covers in job.covers {
                    if let Covers::Files(patterns) = covers
                        && patterns.iter().any(|p| matches(p, file))
                    {
                        claimed = true;
                        job_files.entry(job.name).or_insert_with(|| format!("its file {file}"));
                    }
                }
            }
            for (target, reader) in cross {
                if file == target || file.strip_prefix(target.as_str()).is_some_and(|rest| rest.starts_with('/')) {
                    changed.insert(reader.clone());
                }
            }
            if let Some(i) = self.owner(file) {
                changed.insert(self.packages[i].name.clone());
            } else if EVERYTHING.iter().any(|p| matches(p, file)) {
                full.get_or_insert_with(|| format!("{file} is how everything is built and checked"));
            } else if DOCS.iter().any(|p| matches(p, file)) {
                docs = true;
            } else if !claimed && !NOTHING.iter().any(|p| matches(p, file)) {
                full.get_or_insert_with(|| format!("{file} belongs to no package and no rule"));
            }
        }
        let core = self.core();
        if full.is_none()
            && let Some(p) = changed.iter().find(|p| core.contains(*p) || EVERYTHING_PACKAGES.contains(&p.as_str()))
        {
            full = Some(if core.contains(p) { format!("{p} is the core's") } else { format!("{p} checks everything") });
        }
        if let Some(why) = full {
            let mut selection = self.select_full(&why);
            selection.files = files;
            selection.changed = changed;
            return selection;
        }
        let changed_index: BTreeSet<usize> = changed.iter().filter_map(|n| self.index(n)).collect();
        let affected: BTreeSet<String> = (0..self.packages.len())
            .filter(|&i| self.build_set(i, true, true).iter().any(|p| changed_index.contains(p)))
            .map(|i| self.packages[i].name.clone())
            .collect();
        let mut jobs = BTreeMap::new();
        for job in JOBS {
            let why = job.covers.iter().find_map(|covers| match covers {
                Covers::Always => Some("always".to_string()),
                Covers::AnyPackage => changed.first().or(affected.first()).map(|p| format!("{p} affected")),
                Covers::Docs => docs.then(|| "the docs changed".to_string()),
                Covers::Packages(list) => list.iter().find(|p| affected.contains(**p)).map(|p| format!("{p} affected")),
                Covers::Platform(platform) => changed
                    .iter()
                    .find(|p| self.carries(&core, p, *platform))
                    .map(|p| format!("{p} carries {} code", platform.name())),
                Covers::Files(_) => job_files.get(job.name).cloned(),
            });
            if let Some(why) = why {
                jobs.insert(job.name, why);
            }
        }
        Selection { full: None, files, changed, affected, docs, jobs }
    }
}

impl Selection {
    /// The kind of change, as `xtask/ci-times.txt`'s targets name them: `full` (everything: the core, the build),
    /// `platform` (a platform's job runs: a package carrying its code changed), `packages` (the Linux jobs for
    /// packages that carry no platform's code), `docs` (the docs checks only), `other` (a job's own files only).
    pub(crate) fn kind(&self) -> &'static str {
        let platform_job = JOBS
            .iter()
            .any(|j| self.jobs.contains_key(j.name) && j.covers.iter().any(|c| matches!(c, Covers::Platform(_))));
        if self.full.is_some() {
            "full"
        } else if platform_job && !self.affected.is_empty() {
            "platform"
        } else if !self.affected.is_empty() {
            "packages"
        } else if self.docs {
            "docs"
        } else {
            "other"
        }
    }

    /// Cargo's package arguments: `--workspace` on a full run, else `-p` for each affected package (without
    /// `exclude`d ones).
    pub(crate) fn cargo_args(&self, exclude: &[&str]) -> String {
        if self.full.is_some() {
            let mut args = "--workspace".to_string();
            for e in exclude {
                let _ = write!(args, " --exclude {e}");
            }
            return args;
        }
        self.affected
            .iter()
            .filter(|p| !exclude.contains(&p.as_str()))
            .map(|p| format!("-p {p}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn json_list<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
        let items: Vec<String> = items.into_iter().map(|i| format!("\"{}\"", i.replace('"', "\\\""))).collect();
        format!("[{}]", items.join(","))
    }

    pub(crate) fn json(&self) -> String {
        let why = self.full.as_deref().map_or("null".to_string(), |w| format!("\"{}\"", w.replace('"', "\\\"")));
        format!(
            "{{\"kind\":\"{}\",\"full\":{},\"why\":{why},\"changed\":{},\"affected\":{},\"jobs\":{}}}",
            self.kind(),
            self.full.is_some(),
            Self::json_list(self.changed.iter().map(String::as_str)),
            Self::json_list(self.affected.iter().map(String::as_str)),
            Self::json_list(self.jobs.keys().copied()),
        )
    }

    pub(crate) fn github_output(&self) -> String {
        format!(
            "full={}\nkind={}\njobs={}\npackages={}\ncargo-args={}\ncargo-args-no-showcase={}\n",
            self.full.is_some(),
            self.kind(),
            Self::json_list(self.jobs.keys().copied()),
            Self::json_list(self.affected.iter().map(String::as_str)),
            self.cargo_args(&[]),
            self.cargo_args(&["showcase"]),
        )
    }

    pub(crate) fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "change: {}", self.kind());
        if let Some(why) = &self.full {
            let _ = writeln!(out, "everything runs: {why}");
        }
        let list = |set: &BTreeSet<String>| {
            if set.is_empty() { "-".to_string() } else { set.iter().cloned().collect::<Vec<_>>().join(" ") }
        };
        let _ = writeln!(out, "files ({}): {}", self.files.len(), self.files.join(" "));
        let _ = writeln!(out, "changed packages ({}): {}", self.changed.len(), list(&self.changed));
        if self.full.is_none() {
            let _ = writeln!(out, "affected packages ({}): {}", self.affected.len(), list(&self.affected));
        }
        let _ = writeln!(out, "jobs ({} of {}):", self.jobs.len(), JOBS.len());
        for job in JOBS {
            match self.jobs.get(job.name) {
                Some(why) => {
                    let _ = writeln!(out, "  run   {:<17} {why}", job.name);
                }
                None => {
                    let _ = writeln!(out, "  skip  {}", job.name);
                }
            }
        }
        out
    }
}

/// The packages that read files of other packages' folders (or of the workspace's): `(file or folder, reader)`,
/// relative to the workspace. Read from the readers' Rust: `#[path = "…"]`, `include_str!("…")`, `include_bytes!("…")`
/// (relative to the file), and `concat!(env!("CARGO_MANIFEST_DIR"), "/…")` or
/// `Path::new(env!("CARGO_MANIFEST_DIR")).join("…")` (relative to the package), where the path leaves the package.
pub(crate) fn cross_reads(root: &Path, ws: &Workspace) -> Vec<(String, String)> {
    let mut found = BTreeSet::new();
    let dirs: Vec<&str> = ws.packages.iter().map(|p| p.dir.as_str()).collect();
    for p in &ws.packages {
        let mut files = Vec::new();
        rust_files(root, &p.dir, &dirs, &mut files);
        for file in files {
            let Ok(text) = std::fs::read_to_string(root.join(&file)) else { continue };
            let file_dir = Path::new(&file).parent().map(Path::to_path_buf).unwrap_or_default();
            for (literal, from_manifest) in relative_literals(&text) {
                let base = if from_manifest { PathBuf::from(&p.dir) } else { file_dir.clone() };
                let Some(target) = normalize(&base.join(literal.trim_start_matches('/'))) else { continue };
                // (the workspace itself, or a folder holding the reader: too wide to mean a file it reads)
                if target.is_empty() || p.dir.starts_with(&target) {
                    continue;
                }
                if target == p.dir || target.starts_with(&format!("{}/", p.dir)) {
                    continue;
                }
                if root.join(&target).exists() {
                    found.insert((target, p.name.clone()));
                }
            }
        }
    }
    found.into_iter().collect()
}

/// A package's Rust files (its own: not those of packages in its folder), relative to the workspace.
fn rust_files(root: &Path, dir: &str, packages: &[&str], out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if !matches!(name.as_str(), "target" | "build" | "node_modules" | ".gradle" | ".git")
                && !packages.contains(&path.as_str())
            {
                rust_files(root, &path, packages, out);
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// The relative paths a Rust file names for the compiler or from its package's folder: `(path, from the manifest's
/// folder)`, those that go up (`..`).
fn relative_literals(text: &str) -> Vec<(String, bool)> {
    const FROM_FILE: &[&str] = &["#[path = \"", "include_str!(\"", "include_bytes!(\""];
    const FROM_MANIFEST: &[&str] = &["env!(\"CARGO_MANIFEST_DIR\"), \"", "env!(\"CARGO_MANIFEST_DIR\")).join(\""];
    let mut found = Vec::new();
    for (prefixes, from_manifest) in [(FROM_FILE, false), (FROM_MANIFEST, true)] {
        for prefix in prefixes {
            for (at, _) in text.match_indices(prefix) {
                let rest = &text[at + prefix.len()..];
                if let Some(end) = rest.find('"') {
                    let literal = &rest[..end];
                    if literal.contains("..") && !literal.contains('{') {
                        found.push((literal.to_string(), from_manifest));
                    }
                }
            }
        }
    }
    found
}

/// A relative path with its `.` and `..` resolved, `/`-separated; `None` if it leaves the workspace.
fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for c in path.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

/// The platforms whose code a package's sources show (`PLATFORMS` must declare at least these): its cfgs (and build
/// script's target checks), its `android/` module, its web module, its `windows/` resources, a dependency on
/// kompoz-gpu.
pub(crate) fn sniff_platforms(root: &Path, ws: &Workspace, package: &Package) -> BTreeSet<Platform> {
    let mut found = BTreeSet::new();
    let dirs: Vec<&str> = ws.packages.iter().map(|p| p.dir.as_str()).collect();
    let mut files = Vec::new();
    rust_files(root, &package.dir, &dirs, &mut files);
    files.push(format!("{}/Cargo.toml", package.dir));
    const SIGNS: &[(&str, &[Platform])] = &[
        ("target_os=\"windows\"", &[Windows]),
        ("target_family=\"windows\"", &[Windows]),
        ("cfg(windows", &[Windows]),
        ("any(windows", &[Windows]),
        ("all(windows", &[Windows]),
        ("not(windows", &[Windows]),
        (",windows)", &[Windows]),
        ("==\"windows\"", &[Windows]),
        ("target_os=\"macos\"", &[Macos]),
        ("target_os=\"ios\"", &[Macos]),
        ("target_vendor=\"apple\"", &[Macos]),
        ("==\"macos\"", &[Macos]),
        ("target_os=\"android\"", &[Android]),
        ("==\"android\"", &[Android]),
        ("target_family=\"wasm\"", &[Web]),
        ("target_arch=\"wasm32\"", &[Web]),
        ("target_os=\"linux\"", &[Linux]),
        ("==\"linux\"", &[Linux]),
        ("target_family=\"unix\"", &[Linux, Macos, Android]),
        ("cfg(unix", &[Linux, Macos, Android]),
        ("any(unix", &[Linux, Macos, Android]),
        ("all(unix", &[Linux, Macos, Android]),
        ("not(unix", &[Linux, Macos, Android]),
        (",unix)", &[Linux, Macos, Android]),
    ];
    for file in files {
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else { continue };
        let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        for (sign, platforms) in SIGNS {
            if squeezed.contains(sign) {
                found.extend(platforms.iter().copied());
            }
        }
    }
    let dir = root.join(&package.dir);
    if dir.join("android").is_dir() {
        found.insert(Android);
    }
    if dir.join("windows").is_dir() {
        found.insert(Windows);
    }
    if package.web_module {
        found.insert(Web);
    }
    if package.deps.iter().any(|d| d.kind != Kind::Dev && ws.packages[d.package].name == "kompoz-gpu") {
        found.insert(Gpu);
    }
    found
}

/// The jobs of a workflow (`jobs:`' keys) with their blocks' text.
pub(crate) fn workflow_jobs(yaml: &str) -> BTreeMap<String, String> {
    let mut blocks: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut in_jobs = false;
    for line in yaml.lines() {
        if line == "jobs:" {
            in_jobs = true;
            continue;
        }
        if !in_jobs {
            continue;
        }
        if !line.is_empty() && !line.starts_with([' ', '#']) {
            in_jobs = false;
            current = None;
            continue;
        }
        if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
            && !name.is_empty()
            && !name.starts_with([' ', '#'])
        {
            current = Some(name.to_string());
        }
        if let Some(c) = &current {
            let block = blocks.entry(c.clone()).or_default();
            block.push_str(line);
            block.push('\n');
        }
    }
    blocks
}

/// The tables checked (`--check`): every job of ci.yml is in [`JOBS`] and every job of [`JOBS`] in ci.yml; each
/// job but the selection's own needs it and asks its `jobs` output for its name; ci-ok needs every other job; the
/// tables' packages are the workspace's; [`PLATFORMS`] declares at least what the code shows ([`sniff_platforms`]).
pub(crate) fn check(root: &Path, ws: &Workspace) -> Result<(), String> {
    const WORKFLOW: &str = ".github/workflows/ci.yml";
    let mut errors = Vec::new();
    let yaml = std::fs::read_to_string(root.join(WORKFLOW)).map_err(|e| format!("{WORKFLOW}: {e}"))?;
    let blocks = workflow_jobs(&yaml);
    for name in blocks.keys().filter(|n| !JOBS.iter().any(|j| j.name == n.as_str())) {
        errors.push(format!("{WORKFLOW}'s job {name} isn't in xtask/src/affected.rs's JOBS"));
    }
    for job in JOBS.iter().filter(|j| !blocks.contains_key(j.name)) {
        errors.push(format!("JOBS' {} isn't a job of {WORKFLOW}", job.name));
    }
    for (name, block) in &blocks {
        if name == "changes" || FINAL.contains(&name.as_str()) {
            continue;
        }
        if !block.lines().any(|l| l.starts_with("    needs: ") && l.contains("changes")) {
            errors.push(format!("{WORKFLOW}: {name} doesn't need the changes job"));
        }
        if !block.contains(&format!("contains(fromJSON(needs.changes.outputs.jobs), '{name}')")) {
            errors.push(format!("{WORKFLOW}: {name}'s `if:` doesn't ask the changes job's `jobs` for '{name}'"));
        }
    }
    let ci_ok_needs: BTreeSet<String> = blocks
        .get("ci-ok")
        .and_then(|b| b.lines().find_map(|l| l.trim().strip_prefix("needs: [")))
        .and_then(|l| l.strip_suffix(']'))
        .map(|l| l.split(',').map(|n| n.trim().to_string()).collect())
        .unwrap_or_default();
    for name in blocks.keys().filter(|n| !FINAL.contains(&n.as_str()) && !ci_ok_needs.contains(*n)) {
        errors.push(format!("{WORKFLOW}: ci-ok doesn't need {name}"));
    }
    for name in FINAL.iter().filter(|n| blocks.get(**n).is_none_or(|b| !b.contains("changes"))) {
        errors.push(format!("{WORKFLOW}: {name} doesn't need the changes job"));
    }
    for (job, before) in crate::ci_times::CHAINS {
        let needs = blocks.get(*job).and_then(|b| b.lines().find(|l| l.starts_with("    needs: ")));
        if !needs.is_some_and(|l| l.contains(before)) {
            errors.push(format!("{WORKFLOW}: {job} doesn't need {before} (ci_times::CHAINS says it does)"));
        }
    }
    let names: BTreeSet<&str> = ws.packages.iter().map(|p| p.name.as_str()).collect();
    for job in JOBS {
        for covers in job.covers {
            if let Covers::Packages(list) = covers {
                for p in list.iter().filter(|p| !names.contains(**p)) {
                    errors.push(format!("JOBS' {}: no package {p}", job.name));
                }
            }
        }
    }
    for (p, _) in PLATFORMS.iter().filter(|(p, _)| !names.contains(p)) {
        errors.push(format!("PLATFORMS: no package {p}"));
    }
    let core = ws.core();
    if core.is_empty() {
        errors.push(format!("no core: no package {CORE_ROOT}"));
    }
    for p in &ws.packages {
        if core.contains(&p.name) || EVERYTHING_PACKAGES.contains(&p.name.as_str()) {
            continue;
        }
        let declared: BTreeSet<Platform> =
            PLATFORMS.iter().filter(|(n, _)| *n == p.name).flat_map(|(_, ps)| ps.iter().copied()).collect();
        let sniffed = sniff_platforms(root, ws, p);
        let undeclared: Vec<&str> = sniffed.difference(&declared).map(|x| x.name()).collect();
        if !undeclared.is_empty() {
            let all: Vec<&str> = sniffed.union(&declared).map(|x| x.name()).collect();
            errors.push(format!("PLATFORMS: {} carries {undeclared:?} code too (all: {all:?})", p.name));
        }
    }
    if errors.is_empty() {
        println!("affected: the tables are ci.yml's and the code's ({} jobs, {} packages)", JOBS.len(), names.len());
        Ok(())
    } else {
        Err(format!("affected --check:\n{}", errors.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> (PathBuf, Workspace) {
        let root = crate::workspace();
        let ws = Workspace::read(&root).unwrap();
        (root, ws)
    }

    fn select(files: &[&str]) -> Selection {
        let (root, ws) = workspace();
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        ws.select(&files, &cross_reads(&root, &ws))
    }

    fn jobs(s: &Selection) -> Vec<&'static str> {
        s.jobs.keys().copied().collect()
    }

    #[test]
    fn patterns_match() {
        assert!(matches("docs/**", "docs/guide/en/start.md"));
        assert!(!matches("docs/**", "docsx/a"));
        assert!(matches("*.md", "README.md"));
        assert!(!matches("*.md", "crates/kompoz/README.md"));
        assert!(matches("Cargo.toml", "Cargo.toml"));
        assert!(!matches("Cargo.toml", "crates/kompoz/Cargo.toml"));
    }

    /// The tables as ci.yml and the code say (`cargo xtask affected --check`, CI's linux job).
    #[test]
    fn the_tables_check() {
        let (root, ws) = workspace();
        check(&root, &ws).unwrap();
    }

    #[test]
    fn the_core_is_the_umbrellas_default_build() {
        let (_, ws) = workspace();
        let core = ws.core();
        for p in ["kompoz", "kompoz-runtime", "kompoz-ui", "kompoz-platform", "kompoz-gpu", "kompoz-macros"] {
            assert!(core.contains(p), "{p} isn't the core's: {core:?}");
        }
        for p in ["kompoz-sonner", "kompoz-material3", "kompoz-media", "kompoz-test", "showcase"] {
            assert!(!core.contains(p), "{p} is the core's");
        }
    }

    #[test]
    fn a_core_file_runs_everything() {
        let s = select(&["crates/kompoz-runtime/src/lib.rs"]);
        assert!(s.full.is_some());
        assert_eq!(s.jobs.len(), JOBS.len());
        assert_eq!(s.cargo_args(&[]), "--workspace");
        assert_eq!(s.cargo_args(&["showcase"]), "--workspace --exclude showcase");
    }

    #[test]
    fn a_library_file_runs_it_and_its_dependents() {
        let s = select(&["crates/kompoz-sonner/src/lib.rs"]);
        assert!(s.full.is_none(), "{:?}", s.full);
        assert_eq!(s.changed, BTreeSet::from(["kompoz-sonner".to_string()]));
        for p in ["kompoz-sonner", "kompoz", "showcase", "guide-examples"] {
            assert!(s.affected.contains(p), "{p} not affected: {:?}", s.affected);
        }
        // (the counters don't enable sonner; kompoz-material3 is under it, not over it)
        for p in ["counter", "counter-kotlin", "kompoz-material3", "kompoz-runtime"] {
            assert!(!s.affected.contains(p), "{p} affected");
        }
        let jobs = jobs(&s);
        for j in ["changes", "linux", "docs", "features", "web-check", "ci-ok"] {
            assert!(jobs.contains(&j), "{j} doesn't run: {jobs:?}");
        }
        for j in ["windows", "macos", "android", "android-emulator", "cross", "web-gpu", "gpu", "miri", "lsp", "vscode"]
        {
            assert!(!jobs.contains(&j), "{j} runs: {jobs:?}");
        }
        assert!(s.cargo_args(&[]).contains("-p kompoz-sonner"));
        assert!(!s.cargo_args(&["showcase"]).contains("showcase"));
    }

    #[test]
    fn a_platform_library_runs_its_platforms() {
        let s = select(&["crates/kompoz-media-dash/src/lib.rs"]);
        assert!(s.full.is_none());
        let jobs = jobs(&s);
        for j in ["android", "android-emulator", "cross", "linux"] {
            assert!(jobs.contains(&j), "{j} doesn't run: {jobs:?}");
        }
        for j in ["windows", "macos", "web-gpu", "linux-display"] {
            assert!(!jobs.contains(&j), "{j} runs: {jobs:?}");
        }
    }

    #[test]
    fn docs_run_the_docs_checks_only() {
        let s = select(&["docs/guide/en/start.md", "README.md", "CHANGELOG.md", "docs/limits.tr.md"]);
        assert!(s.full.is_none());
        assert!(s.affected.is_empty());
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "docs"]);
    }

    #[test]
    fn a_guide_example_runs_the_docs_and_its_package() {
        let s = select(&["docs/guide/examples/Cargo.toml"]);
        assert!(s.full.is_none());
        assert!(s.changed.contains("guide-examples"));
        let jobs = jobs(&s);
        assert!(jobs.contains(&"docs") && jobs.contains(&"linux"), "{jobs:?}");
    }

    #[test]
    fn the_build_files_run_everything() {
        for file in ["Cargo.lock", ".github/workflows/ci.yml", ".cargo/config.toml", "xtask/src/main.rs"] {
            assert!(select(&[file]).full.is_some(), "{file}");
        }
        // A file no rule names: everything.
        assert!(select(&["something-new.txt"]).full.is_some());
    }

    #[test]
    fn a_jobs_own_files_run_it() {
        let s = select(&["editors/vscode-kompozr/package.json"]);
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "vscode"]);
        let s = select(&["scripts/web-native-check.py"]);
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "web-gpu"]);
        let s = select(&[".github/workflows/release.yml"]);
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "packages"]);
        assert!(select(&[".gitignore"]).jobs.len() == 3);
    }

    #[test]
    fn files_read_from_another_package_change_their_reader() {
        let (root, ws) = workspace();
        let cross = cross_reads(&root, &ws);
        // kompoz-sonner's test includes kompoz-foundation's test helpers.
        assert!(
            cross.iter().any(|(t, r)| t.starts_with("crates/kompoz-foundation/tests") && r == "kompoz-sonner"),
            "{cross:?}"
        );
    }

    #[test]
    fn features_are_followed() {
        let (_, ws) = workspace();
        let name = |set: BTreeSet<usize>| -> BTreeSet<String> {
            set.into_iter().map(|i| ws.packages[i].name.clone()).collect()
        };
        let kompoz = ws.index("kompoz").unwrap();
        let bare = name(ws.build_set(kompoz, false, false));
        assert!(!bare.contains("kompoz-sonner") && !bare.contains("kompoz-material3"));
        let all = name(ws.build_set(kompoz, true, false));
        assert!(all.contains("kompoz-sonner") && all.contains("kompoz-media") && all.contains("kompoz-test"));
        let counter_kotlin = name(ws.build_set(ws.index("counter-kotlin").unwrap(), true, true));
        assert!(counter_kotlin.contains("kompoz-material3") && !counter_kotlin.contains("kompoz-sonner"));
    }

    #[test]
    fn workflow_jobs_are_read() {
        let yaml = "on:\n  push:\njobs:\n  a:\n    runs-on: x\n  # note\n  b-c:\n    steps:\n      - x:\n";
        assert_eq!(workflow_jobs(yaml).keys().collect::<Vec<_>>(), ["a", "b-c"]);
    }
}
