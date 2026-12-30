//! (stage 20, PLAN section 1's versioning principle) `cargo xtask versions [--check] | --set <what> <version> |
//! --propose [--base <tag>] [--write]`: what each KompozR package declares of its versions and of the core it works
//! with, written and checked (kompoz-api-index's `compat` module has the scheme and the formats); and the versions of
//! the next release, from what changed since the last ([`propose`]).
//!
//! The framework's packages are `crates/core/*` (the core: one version, the workspace's), the umbrella
//! `crates/core/kompoz` (the set's: its version the set's number, the release's tag), `crates/libs/*` (the add-on
//! libraries: each its own version, the crates of one library of `crates/core/kompoz/libraries.txt` one version) and
//! `editors/kompoz-lsp` (a tool), all but those with `publish = false`. Without `--check` the task writes what follows
//! from the manifests; with it, it fails where a file differs:
//!
//! - `[package.metadata.kompoz]`: `part` (`core`, `umbrella`, `library`, `tool`, by the folder and the name) and, for
//!   a library and a tool, `core` (the core releases it works with; kept as written, the core's version where there is
//!   none); the umbrella's, a library's and a tool's own `version` written in its manifest (not the workspace's);
//! - every normal and build dependency on a framework package has a version: a library's and a tool's on a crate of
//!   the core its `core`, any other the package's version (Cargo's `^`); a dev-dependency on one has none (Cargo
//!   leaves those out when it publishes: a test's cycle — kompoz-ui's tests use kompoz-foundation — never blocks one);
//! - `[package.metadata.kompoz.android]` from the Android module's `build.gradle.kts` beside the manifest (its
//!   namespace, SDK levels, Maven artifacts), and checks: every module's SDK levels the core's (kompoz-platform's),
//!   one version of a Maven group (`androidx.media3`) in every module;
//! - `[package.metadata.kompoz.web]`'s and `[[package.metadata.kompoz.system]]`'s files and fields are checked;
//! - the tested set, `crates/core/kompoz/kompoz-set.txt` (published with the umbrella): every package's version,
//!   part, library and core, its Android module, web module and system libraries;
//! - the compatibility matrix, `crates/core/kompoz/compat-matrix.txt` (published with the umbrella too): each
//!   (package version, core version) pair the declarations admit — the workspace's own, and those of the releases
//!   (`v*` tags whose tree has a set) crossed with the workspace —, kept with the pairs of earlier releases. `cargo
//!   xtask compat` (CI) builds them; a failure fails CI, so each pair on `main` was built. And the umbrella's row of
//!   each set (the workspace's and the releases'): its version with the set's core, which tells the tools the core
//!   of an umbrella's version;
//! - the copies of the sources two packages share (`COPIES`: kompoz-resources' XML reader in kompoz-macros), the
//!   same.
//!
//! `--set core <version>` sets the core's version (the workspace's) — a library whose `core` doesn't take it gets
//! it, said —; `--set kompoz <version>` the umbrella's (the set's number); `--set <library or crate> <version>` a
//! library's crates' (or one crate's); then writes as above.
//!
//! From 0.7.0 (the user's decisions, 2026-12-30: "like Compose") a release gives a new version only to what changed
//! since the last one, each by its own step; the others keep theirs. The core's crates move together under one
//! version; each library has its own; the umbrella `kompoz` is the set (Compose's BOM): its version, the release's
//! tag `v<its version>`, moves with every release and says which versions go together. A library's break moves that
//! library, what depends on it and the umbrella, not the core nor the other libraries. `--propose` says which and how
//! (its table), `--propose --write` sets them.

use kompoz_api_index::compat::{
    self, Android, Matrix, Part, Set, SetCrate, System, UMBRELLA, Version, VersionReq, Web,
};
use kompoz_api_index::json::{self, Json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

mod propose;

pub const SET: &str = "crates/core/kompoz/kompoz-set.txt";
pub const MATRIX: &str = "crates/core/kompoz/compat-matrix.txt";
/// Sources two published packages both compile, each with its own copy (a path out of a package isn't in it once
/// published): (the original, its copy).
const COPIES: &[(&str, &str)] =
    &[("crates/libs/kompoz-resources/src/vector/xmldom.rs", "crates/core/kompoz-macros/src/xmldom.rs")];
const PLATFORMS: &[&str] = &["linux", "windows", "macos", "android", "web"];

const SET_COMMENT: &str =
    "KompozR's tested version set (a BOM): the packages of this release, the versions tested together,
what each declares (kompoz-api-index's `compat` module reads it). Written by `cargo xtask versions` from the
manifests; `cargo xtask versions --check` (CI) fails where it differs. Don't edit it by hand.";

const MATRIX_COMMENT: &str = "KompozR's compatibility matrix: each (package, version, core version) pair built together
(`cargo xtask compat`, CI's linux job: a failure fails CI, so each pair on main was built), and the umbrella's
(kompoz's) row of each set: its version with the set's core. Written by `cargo xtask versions` from the
declarations — the workspace's and the releases' (v* tags with a set) crossed —, the pairs of earlier releases
kept. Don't edit it by hand.";

/// A workspace package, as `cargo metadata` and its manifest say.
#[derive(Clone, Debug)]
pub struct Pkg {
    pub name: String,
    pub version: String,
    pub manifest: PathBuf,
    /// A framework package's part (by its folder); `None` for the others (examples, xtask, fixtures).
    pub part: Option<Part>,
    pub publish: bool,
    /// `[package.metadata.kompoz]`'s `core`.
    pub core: Option<String>,
    /// Its normal and build dependencies' packages (any platform's), by name.
    pub deps: BTreeSet<String>,
    /// `[package.metadata.kompoz]` as `cargo metadata` has it.
    pub kompoz: Json,
    pub links: Option<String>,
    pub description: String,
    pub license: String,
}

impl Pkg {
    pub fn dir(&self) -> &Path {
        self.manifest.parent().expect("a manifest's folder")
    }

    /// A framework package that is published.
    pub fn framework(&self) -> bool {
        self.part.is_some() && self.publish
    }
}

/// The workspace's packages (`cargo metadata --no-deps`).
pub fn packages(root: &Path) -> Result<Vec<Pkg>, String> {
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps", "--offline"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let meta = json::parse(&String::from_utf8_lossy(&out.stdout))?;
    let root = fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut pkgs = Vec::new();
    for p in meta.get("packages").as_array() {
        let manifest = PathBuf::from(p.get("manifest_path").as_str().unwrap_or_default());
        let rel = manifest.strip_prefix(&root).unwrap_or(&manifest).to_string_lossy().replace('\\', "/");
        let folder = rel.rsplitn(3, '/').nth(2).unwrap_or("");
        let name = p.get("name").as_str().unwrap_or_default();
        let part = match folder {
            "crates/core" if name == UMBRELLA => Some(Part::Umbrella),
            "crates/core" => Some(Part::Core),
            "crates/libs" => Some(Part::Library),
            "editors" => Some(Part::Tool),
            _ => None,
        };
        // (`publish = false` is an empty list)
        let publish = !matches!(p.get("publish"), Json::Array(a) if a.is_empty());
        let kompoz = p.get("metadata").get("kompoz").clone();
        let deps = p
            .get("dependencies")
            .as_array()
            .iter()
            .filter(|d| d.get("kind").as_str() != Some("dev"))
            .filter_map(|d| d.get("name").as_str().map(String::from))
            .collect();
        pkgs.push(Pkg {
            name: p.get("name").as_str().unwrap_or_default().to_string(),
            version: p.get("version").as_str().unwrap_or_default().to_string(),
            manifest,
            part,
            publish,
            core: kompoz.get("core").as_str().map(String::from),
            deps,
            kompoz,
            links: p.get("links").as_str().map(String::from),
            description: p.get("description").as_str().unwrap_or_default().to_string(),
            license: p.get("license").as_str().unwrap_or_default().to_string(),
        });
    }
    pkgs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(pkgs)
}

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    match args {
        [] => write_all(root, false),
        ["--check"] => write_all(root, true),
        ["--set", what, version] => {
            Version::parse(version)?;
            set_version(root, what, version)?;
            write_all(root, false)
        }
        ["--propose", rest @ ..] => propose::run(root, rest),
        _ => {
            Err("usage: cargo xtask versions [--check] | cargo xtask versions --set <core|library|crate> <version> | \
                  cargo xtask versions --propose [--base <tag>] [--write]"
                .to_string())
        }
    }
}

/// The core's version: the workspace's (`[workspace.package] version`), what every crate of the core has.
fn core_version(pkgs: &[Pkg]) -> Result<String, String> {
    pkgs.iter()
        .find(|p| p.name == "kompoz-runtime")
        .map(|p| p.version.clone())
        .ok_or_else(|| "no kompoz-runtime in the workspace".to_string())
}

fn write_all(root: &Path, check: bool) -> Result<(), String> {
    let pkgs = packages(root)?;
    let core = core_version(&pkgs)?;
    let mut problems = Vec::new();
    let by_name: BTreeMap<&str, &Pkg> = pkgs.iter().map(|p| (p.name.as_str(), p)).collect();

    // The manifests: the metadata, the libraries' own versions, the dependencies' requirements.
    for p in pkgs.iter().filter(|p| p.framework()) {
        let text = fs::read_to_string(&p.manifest).map_err(|e| format!("{}: {e}", p.manifest.display()))?;
        let rel = rel(root, &p.manifest);
        let mut edited = text.clone();
        let part = p.part.expect("a framework package");
        // (a library and a tool declare the cores they work with; the core's crates and the umbrella none: the
        // umbrella's dependencies on the core's crates are the core's version, the set's)
        let declares = matches!(part, Part::Library | Part::Tool);
        let declared = p.core.clone().unwrap_or_else(|| core.clone());
        edited = with_metadata(&edited, part, declares.then_some(declared.as_str()), p.dir())
            .map_err(|e| format!("{rel}: {e}"))?;
        if part != Part::Core {
            edited = own_version(&edited, &p.version);
        }
        edited = with_requirements(&edited, |dep| {
            let d = by_name.get(dep)?;
            if !d.framework() {
                return None;
            }
            Some(if declares && d.part == Some(Part::Core) { declared.clone() } else { d.version.clone() })
        })
        .map_err(|e| format!("{rel}: {e}"))?;
        if edited != text {
            if check {
                problems.push(format!("{rel}: its versions differ from what `cargo xtask versions` writes"));
            } else {
                fs::write(&p.manifest, &edited).map_err(|e| format!("{rel}: {e}"))?;
                println!("versions: wrote {rel}");
            }
        }
    }
    // (what was written is read again: the set and the checks are of the manifests as they are now)
    let pkgs = if check { pkgs } else { packages(root)? };
    problems.extend(rules(root, &pkgs, &core));

    let set = set_of(root, &pkgs, &core)?;
    let set_text = set.write(SET_COMMENT);
    sync(root, SET, &set_text, check, &mut problems)?;

    let matrix = matrix_of(root, &set)?;
    sync(root, MATRIX, &matrix.write(MATRIX_COMMENT), check, &mut problems)?;

    for (original, copy) in COPIES {
        let text = fs::read_to_string(root.join(original)).map_err(|e| format!("{original}: {e}"))?;
        sync(root, copy, &text, check, &mut problems)?;
    }

    if problems.is_empty() {
        println!(
            "versions: {} packages, core {core}: the declarations, the set and the matrix agree",
            set.crates.len()
        );
        Ok(())
    } else {
        Err(format!("versions:\n  {}", problems.join("\n  ")))
    }
}

/// A file written (or, with `check`, compared: a difference a problem).
fn sync(root: &Path, file: &str, text: &str, check: bool, problems: &mut Vec<String>) -> Result<(), String> {
    let path = root.join(file);
    let old = fs::read_to_string(&path).unwrap_or_default();
    if old == text {
        return Ok(());
    }
    if check {
        problems.push(format!("{file} differs from what `cargo xtask versions` writes"));
    } else {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(&path, text).map_err(|e| format!("{file}: {e}"))?;
        println!("versions: wrote {file}");
    }
    Ok(())
}

fn rel(root: &Path, p: &Path) -> String {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    p.strip_prefix(&root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

/// The rules the manifests keep beyond what is written.
fn rules(root: &Path, pkgs: &[Pkg], core: &str) -> Vec<String> {
    let mut out = Vec::new();
    let core_v = Version::parse(core);
    let table = match crate::libraries::table(root) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    let by_name: BTreeMap<&str, &Pkg> = pkgs.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut library_versions: BTreeMap<String, BTreeSet<(String, String)>> = BTreeMap::new();
    for p in pkgs.iter().filter(|p| p.framework()) {
        let part = p.part.expect("framework");
        if p.kompoz.get("part").as_str() != Some(part.as_str()) {
            out.push(format!("{}: [package.metadata.kompoz] part isn't `{}`", p.name, part.as_str()));
        }
        match (part, &p.core) {
            (Part::Core, Some(_)) => out.push(format!("{}: a crate of the core declares no `core`", p.name)),
            (Part::Umbrella, Some(_)) => {
                out.push(format!("{}: the umbrella declares no `core` (its dependencies are the set's)", p.name))
            }
            (Part::Core, None) if p.version != core => {
                out.push(format!("{}: a crate of the core has the core's version, {core}", p.name))
            }
            (Part::Library | Part::Tool, None) => {
                out.push(format!("{}: no `core` in [package.metadata.kompoz]", p.name))
            }
            (Part::Library | Part::Tool, Some(req)) => match (VersionReq::parse(req), &core_v) {
                (Ok(r), Ok(v)) if !r.matches(v) => {
                    out.push(format!("{}: its core `{req}` doesn't take the workspace's core {core}", p.name))
                }
                (Err(e), _) => out.push(format!("{}: core: {e}", p.name)),
                _ => {}
            },
            _ => {}
        }
        if Version::parse(&p.version).is_err() {
            out.push(format!("{}: version {} isn't major.minor.patch", p.name, p.version));
        }
        if let Some(lib) = table.library_of(&p.name.replace('-', "_"))
            && part == Part::Library
        {
            library_versions.entry(lib.name.clone()).or_default().insert((p.version.clone(), p.name.clone()));
        }
        for d in &p.deps {
            if let Some(dp) = by_name.get(d.as_str())
                && !dp.framework()
            {
                out.push(format!("{}: depends on {d}, which isn't published (only its dev-dependencies may)", p.name));
            }
        }
        out.extend(android_rules(root, p, pkgs));
        out.extend(web_rules(p));
        out.extend(system_rules(p));
    }
    for (lib, versions) in library_versions {
        let distinct: BTreeSet<&String> = versions.iter().map(|(v, _)| v).collect();
        if distinct.len() > 1 {
            let list: Vec<String> = versions.iter().map(|(v, c)| format!("{c} {v}")).collect();
            out.push(format!("the `{lib}` library's crates have one version: {}", list.join(", ")));
        }
    }
    match by_name.get("kompoz-runtime").and_then(|p| p.links.as_deref()) {
        Some(compat::CORE_LINKS) => {}
        _ => out.push(format!("kompoz-runtime: links = \"{}\" (one core in an app's graph)", compat::CORE_LINKS)),
    }
    out
}

fn android_rules(root: &Path, p: &Pkg, pkgs: &[Pkg]) -> Vec<String> {
    let mut out = Vec::new();
    let a = p.kompoz.get("android");
    let module = a.get("module").as_str().unwrap_or("android");
    let gradle = p.dir().join(module).join("build.gradle.kts");
    match (gradle.is_file(), matches!(a, Json::Null)) {
        (true, true) => out.push(format!("{}: has an Android module and no [package.metadata.kompoz.android]", p.name)),
        (false, false) => {
            out.push(format!("{}: [package.metadata.kompoz.android] without {module}/build.gradle.kts", p.name))
        }
        _ => {}
    }
    if matches!(a, Json::Null) {
        return out;
    }
    // (the core's module's SDK levels are every module's: one Android build)
    if let Some(core) = pkgs.iter().find(|c| c.name == "kompoz-platform") {
        let c = core.kompoz.get("android");
        for key in ["min-sdk", "compile-sdk"] {
            if a.get(key) != c.get(key) {
                out.push(format!("{}: android {key} differs from kompoz-platform's", p.name));
            }
        }
    }
    // (a Maven group's one version in every module: one Media3 in an app)
    for m in a.get("maven").strings() {
        let parts: Vec<&str> = m.split(':').collect();
        if parts.len() != 3 {
            out.push(format!("{}: maven `{m}` isn't group:artifact:version", p.name));
            continue;
        }
        for other in pkgs.iter().filter(|o| o.framework() && o.name != p.name) {
            for om in other.kompoz.get("android").get("maven").strings() {
                let op: Vec<&str> = om.split(':').collect();
                if op.len() == 3 && op[0] == parts[0] && op[2] != parts[2] && p.name < other.name {
                    out.push(format!("{m} ({}) and {om} ({}): one version of a Maven group", p.name, other.name));
                }
            }
        }
    }
    let _ = root;
    out
}

fn web_rules(p: &Pkg) -> Vec<String> {
    let w = p.kompoz.get("web");
    if matches!(w, Json::Null) {
        return Vec::new();
    }
    let mut files = w.get("files").strings();
    match w.get("module").as_str() {
        Some(m) => files.push(m.to_string()),
        None => return vec![format!("{}: [package.metadata.kompoz.web] has no module", p.name)],
    }
    files
        .iter()
        .filter(|f| !p.dir().join(f).is_file())
        .map(|f| format!("{}: [package.metadata.kompoz.web]'s {f} isn't there", p.name))
        .collect()
}

fn system_rules(p: &Pkg) -> Vec<String> {
    let mut out = Vec::new();
    for s in p.kompoz.get("system").as_array() {
        let name = s.get("name").as_str().unwrap_or("");
        if name.is_empty() {
            out.push(format!("{}: a system library without a name", p.name));
        }
        if let Some(v) = s.get("version").as_str()
            && let Err(e) = VersionReq::parse(v)
        {
            out.push(format!("{}: system {name}: {e}", p.name));
        }
        let platforms = s.get("platforms").strings();
        if platforms.is_empty() || platforms.iter().any(|x| !PLATFORMS.contains(&x.as_str())) {
            out.push(format!("{}: system {name}: platforms are some of {}", p.name, PLATFORMS.join(", ")));
        }
        if !matches!(s.get("required"), Json::Bool(_)) {
            out.push(format!("{}: system {name}: `required` is true or false", p.name));
        }
    }
    out
}

/// The set of the workspace's packages.
pub fn set_of(root: &Path, pkgs: &[Pkg], core: &str) -> Result<Set, String> {
    let table = crate::libraries::table(root)?;
    let umbrella = pkgs.iter().find(|p| p.name == "kompoz").ok_or("no kompoz in the workspace")?;
    let mut set =
        Set { version: Some(Version::parse(&umbrella.version)?), core: Some(Version::parse(core)?), ..Set::default() };
    for p in pkgs.iter().filter(|p| p.framework()) {
        let lib = table.library_of(&p.name.replace('-', "_")).map(|l| l.name.clone()).filter(|l| l != "core");
        set.crates.push(SetCrate {
            name: p.name.clone(),
            version: Version::parse(&p.version)?,
            part: p.part.expect("framework"),
            library: lib,
            core: p.core.as_deref().map(VersionReq::parse).transpose()?,
        });
        let a = p.kompoz.get("android");
        if !matches!(a, Json::Null) {
            let num = |k: &str| {
                a.get(k)
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or(format!("{}: android {k} isn't a number", p.name))
            };
            set.android.push(Android {
                krate: p.name.clone(),
                module: a.get("module").as_str().unwrap_or("android").to_string(),
                namespace: a.get("namespace").as_str().unwrap_or_default().to_string(),
                min_sdk: num("min-sdk")?,
                compile_sdk: num("compile-sdk")?,
                maven: a.get("maven").strings(),
            });
        }
        let w = p.kompoz.get("web");
        if let Some(module) = w.get("module").as_str() {
            set.web.push(Web { krate: p.name.clone(), module: module.to_string(), files: w.get("files").strings() });
        }
        for s in p.kompoz.get("system").as_array() {
            set.system.push(System {
                krate: p.name.clone(),
                name: s.get("name").as_str().unwrap_or_default().to_string(),
                version: s.get("version").as_str().map(VersionReq::parse).transpose()?,
                required: matches!(s.get("required"), Json::Bool(true)),
                platforms: s.get("platforms").strings(),
                files: s.get("files").strings(),
                note: s.get("note").as_str().unwrap_or_default().to_string(),
            });
        }
    }
    Ok(set)
}

/// The sets of the releases: each `v*` tag whose tree has a set (oldest first). None where git can't tell (a
/// copy of the sources without its history): the workspace's pairs only.
pub fn release_sets(root: &Path) -> Vec<(String, Set)> {
    let Ok(out) = Command::new("git").args(["tag", "--list", "v*", "--sort=v:refname"]).current_dir(root).output()
    else {
        return Vec::new();
    };
    let mut sets = Vec::new();
    for tag in String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|t| !t.is_empty()) {
        let Ok(show) = Command::new("git").args(["show", &format!("{tag}:{SET}")]).current_dir(root).output() else {
            continue;
        };
        if !show.status.success() {
            continue;
        }
        if let Ok(set) = Set::parse(&String::from_utf8_lossy(&show.stdout)) {
            sets.push((tag.to_string(), set));
        }
    }
    sets
}

/// A pair to build: `krate` of the libraries' tree `libs` with the core's tree `core` (`None`: the workspace's; a
/// tag's otherwise).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    pub krate: String,
    pub version: Version,
    pub core_version: Version,
    pub libs: Option<String>,
    pub core: Option<String>,
}

/// The pairs the declarations admit: each library and tool of the workspace with its core; each one of a release
/// whose version the workspace doesn't have, with the workspace's core where it takes it; each one of the workspace
/// with a release's core where it takes it.
pub fn cells(head: &Set, releases: &[(String, Set)]) -> Vec<Cell> {
    let mut out = Vec::new();
    let Some(core) = &head.core else { return out };
    let admits = |c: &SetCrate, v: &Version| c.core.as_ref().is_some_and(|r| r.matches(v));
    let declares = |c: &SetCrate| matches!(c.part, Part::Library | Part::Tool);
    for c in head.crates.iter().filter(|c| declares(c)) {
        if admits(c, core) {
            out.push(Cell {
                krate: c.name.clone(),
                version: c.version.clone(),
                core_version: core.clone(),
                libs: None,
                core: None,
            });
        }
    }
    for (tag, set) in releases {
        let Some(rcore) = &set.core else { continue };
        for c in set.crates.iter().filter(|c| declares(c)) {
            if head.krate(&c.name).is_some_and(|h| h.version == c.version) || !admits(c, core) {
                continue;
            }
            out.push(Cell {
                krate: c.name.clone(),
                version: c.version.clone(),
                core_version: core.clone(),
                libs: Some(tag.clone()),
                core: None,
            });
        }
        if rcore == core {
            continue;
        }
        for c in head.crates.iter().filter(|c| declares(c) && admits(c, rcore)) {
            out.push(Cell {
                krate: c.name.clone(),
                version: c.version.clone(),
                core_version: rcore.clone(),
                libs: None,
                core: Some(tag.clone()),
            });
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The umbrella's row of a set: its version (the set's number) with the set's core.
fn umbrella_row(set: &Set) -> Option<(String, Version, Version)> {
    Some((UMBRELLA.to_string(), set.version.clone()?, set.core.clone()?))
}

/// The matrix: what the file has (the earlier releases' pairs), the pairs of [`cells`] and the umbrella's row of
/// each set.
fn matrix_of(root: &Path, head: &Set) -> Result<Matrix, String> {
    let mut matrix = match fs::read_to_string(root.join(MATRIX)) {
        Ok(t) => Matrix::parse(&t).map_err(|e| format!("{MATRIX}: {e}"))?,
        Err(_) => Matrix::default(),
    };
    let releases = release_sets(root);
    for c in cells(head, &releases) {
        matrix.tested.push((c.krate, c.version, c.core_version));
    }
    matrix.tested.extend(releases.iter().map(|(_, s)| s).chain([head]).filter_map(umbrella_row));
    matrix.tested.sort();
    matrix.tested.dedup();
    Ok(matrix)
}

/// `[package.metadata.kompoz]`'s `part` and `core` (`None` for the core's crates), and its `android` table from the
/// Android module beside the manifest: what `text` becomes.
fn with_metadata(text: &str, part: Part, core: Option<&str>, dir: &Path) -> Result<String, String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let header = "[package.metadata.kompoz]";
    let at = match lines.iter().position(|l| l.trim() == header) {
        Some(at) => at,
        None => {
            // (after `[package]`'s keys: before the first table after it, the blank lines and comments before that)
            let pkg = lines.iter().position(|l| l.trim() == "[package]").ok_or("no [package]")?;
            let mut next = lines[pkg + 1..]
                .iter()
                .position(|l| l.trim_start().starts_with('['))
                .map_or(lines.len(), |i| pkg + 1 + i);
            while next > pkg + 1 && (lines[next - 1].trim().is_empty() || lines[next - 1].trim_start().starts_with('#'))
            {
                next -= 1;
            }
            lines.splice(next..next, ["".to_string(), header.to_string()]);
            next + 1
        }
    };
    // (its keys: from the header to the next table)
    let end = lines[at + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| at + 1 + i);
    let key_line = |lines: &[String], key: &str| {
        (at + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key))
    };
    let part_line = format!("part = \"{}\"", part.as_str());
    match key_line(&lines, "part") {
        Some(i) => lines[i] = part_line,
        None => lines.insert(at + 1, part_line),
    }
    let end = lines[at + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| at + 1 + i);
    let core_at = (at + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == "core"));
    match (core, core_at) {
        (Some(c), Some(i)) => lines[i] = format!("core = \"{c}\""),
        (Some(c), None) => {
            let p = (at + 1..end).find(|&i| lines[i].trim_start().starts_with("part")).unwrap_or(at);
            lines.insert(p + 1, format!("core = \"{c}\""));
        }
        (None, Some(i)) => {
            lines.remove(i);
        }
        (None, None) => {}
    }
    let mut out = lines.join("\n");
    out.push('\n');
    android_table(&out, dir)
}

/// The manifest with `[package.metadata.kompoz.android]` as its Android module (`android/build.gradle.kts`) says:
/// written after `[package.metadata.kompoz]`'s keys, or replaced where it is; none without a module. The module's
/// Gradle project (`project`, with the comment before it) is the manifest's own, not the module's: kept as it is.
fn android_table(text: &str, dir: &Path) -> Result<String, String> {
    let header = "[package.metadata.kompoz.android]";
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut project: Vec<String> = Vec::new();
    // (the table as it is, removed with the blank line before it)
    if let Some(at) = lines.iter().position(|l| l.trim() == header) {
        let end =
            lines[at + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| at + 1 + i);
        // (the blank lines and comments before the next table are that table's)
        let mut end = end;
        while end > at + 1 && (lines[end - 1].trim().is_empty() || lines[end - 1].trim_start().starts_with('#')) {
            end -= 1;
        }
        if let Some(p) = (at + 1..end).find(|&i| lines[i].trim_start().starts_with("project ")) {
            let mut first = p;
            while first > at + 1 && lines[first - 1].trim_start().starts_with('#') {
                first -= 1;
            }
            project = lines[first..=p].to_vec();
        }
        let start = if at > 0 && lines[at - 1].trim().is_empty() { at - 1 } else { at };
        lines.drain(start..end);
    }
    let gradle_path = dir.join("android/build.gradle.kts");
    if gradle_path.is_file() {
        let gradle = fs::read_to_string(&gradle_path).map_err(|e| format!("{}: {e}", gradle_path.display()))?;
        let g = read_gradle(&gradle).map_err(|e| format!("android/build.gradle.kts: {e}"))?;
        let maven: Vec<String> = g.maven.iter().map(|m| format!("\"{m}\"")).collect();
        let mut table = vec![String::new(), header.to_string(), "module = \"android\"".to_string()];
        table.extend(project);
        table.extend([
            format!("namespace = \"{}\"", g.namespace),
            format!("min-sdk = {}", g.min_sdk),
            format!("compile-sdk = {}", g.compile_sdk),
        ]);
        let one_line = format!("maven = [{}]", maven.join(", "));
        if one_line.len() <= 120 {
            table.push(one_line);
        } else {
            table.push("maven = [".to_string());
            table.extend(maven.iter().map(|m| format!("    {m},")));
            table.push("]".to_string());
        }
        let at =
            lines.iter().position(|l| l.trim() == "[package.metadata.kompoz]").ok_or("no [package.metadata.kompoz]")?;
        let mut end =
            lines[at + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| at + 1 + i);
        while end > at + 1 && (lines[end - 1].trim().is_empty() || lines[end - 1].trim_start().starts_with('#')) {
            end -= 1;
        }
        lines.splice(end..end, table);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

/// What a module's `build.gradle.kts` says of it.
#[derive(Debug, PartialEq)]
struct Gradle {
    namespace: String,
    min_sdk: u32,
    compile_sdk: u32,
    maven: Vec<String>,
}

fn read_gradle(text: &str) -> Result<Gradle, String> {
    let quoted = |l: &str| l.split('"').nth(1).map(String::from);
    let mut g = Gradle { namespace: String::new(), min_sdk: 0, compile_sdk: 0, maven: Vec::new() };
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with("//")) {
        if line.starts_with("namespace") {
            g.namespace = quoted(line).ok_or("namespace isn't a string")?;
        } else if let Some(v) = line.strip_prefix("minSdk") {
            g.min_sdk = v.trim_start_matches([' ', '=']).trim().parse().map_err(|_| "minSdk isn't a number")?;
        } else if let Some(v) = line.strip_prefix("version = release(") {
            g.compile_sdk = v.trim_end_matches(')').trim().parse().map_err(|_| "compileSdk isn't release(N)")?;
        } else if ["api(\"", "implementation(\""].iter().any(|p| line.starts_with(p)) {
            g.maven.push(quoted(line).ok_or("a dependency isn't a string")?);
        }
    }
    if g.namespace.is_empty() || g.min_sdk == 0 || g.compile_sdk == 0 {
        return Err("no namespace, minSdk or compileSdk { version = release(N) }".to_string());
    }
    g.maven.sort();
    Ok(g)
}

/// A library's or a tool's `version` written in its manifest (`version.workspace = true` → `version = "…"`).
fn own_version(text: &str, version: &str) -> String {
    let mut in_package = false;
    let mut out = String::new();
    for line in text.lines() {
        if line.trim_start().starts_with('[') {
            in_package = line.trim() == "[package]";
        }
        if in_package && line.trim() == "version.workspace = true" {
            out += &format!("version = \"{version}\"\n");
        } else {
            out += line;
            out.push('\n');
        }
    }
    out
}

/// The kind of a dependencies table (`[dependencies]`, `[target.'cfg(…)'.build-dependencies]`): `Some(true)` dev,
/// `Some(false)` normal or build; `None` for any other table. A dependency's own table (`[dependencies.foo]`) is
/// `Err(kind, its key)`.
fn dep_table(header: &str) -> Option<Result<bool, (bool, String)>> {
    let mut rest = header;
    if let Some(r) = rest.strip_prefix("target.") {
        // (`target.'cfg(…)'.` or `target.x86_64-….`)
        let r = r.trim_start();
        let after = match r.chars().next()? {
            q @ ('"' | '\'') => &r[1 + r[1..].find(q)? + 1..],
            _ => &r[r.find('.')?..],
        };
        rest = after.strip_prefix('.')?;
    }
    for (kind, dev) in [("dependencies", false), ("build-dependencies", false), ("dev-dependencies", true)] {
        if rest == kind {
            return Some(Ok(dev));
        }
        if let Some(key) = rest.strip_prefix(kind).and_then(|r| r.strip_prefix('.')) {
            return Some(Err((dev, key.trim_matches(['"', '\'']).to_string())));
        }
    }
    None
}

/// A key's string value in an inline table, and where the value (its quotes included) is.
fn inline_string(line: &str, key: &str) -> Option<(String, std::ops::Range<usize>)> {
    let mut from = 0;
    while let Some(i) = line[from..].find(key).map(|i| from + i) {
        let before = line[..i].chars().next_back();
        let after = &line[i + key.len()..];
        let trimmed = after.trim_start();
        if matches!(before, Some('{' | ',' | ' ' | '\t'))
            && let Some(v) = trimmed.strip_prefix('=')
        {
            let v_start = i + key.len() + (after.len() - trimmed.len()) + 1;
            let v = v.trim_start();
            let v_start = v_start + (line[v_start..].len() - v.len());
            let q = v.chars().next()?;
            if q == '"' || q == '\'' {
                let end = v[1..].find(q)? + 1;
                return Some((v[1..end].to_string(), v_start..v_start + end + 1));
            }
        }
        from = i + key.len();
    }
    None
}

/// The manifest with each normal and build dependency on a framework package written with the version `req_of`
/// gives (its package's name: the key, or `package = …`), each dev-dependency on one without a version.
fn with_requirements(text: &str, req_of: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let header_of = |line: &str| {
        let l = line.trim().strip_prefix('[').filter(|l| !l.starts_with('['))?;
        Some(l[..l.rfind(']')?].trim().to_string())
    };
    let key_of = |line: &str| line.split_once('=').map(|(k, _)| k.trim().trim_matches(['"', '\'']).to_string());
    let mut table: Option<Result<bool, (bool, String)>> = None;
    // (the dependencies' own tables, `[dependencies.foo]`: dev, key, header's line)
    let mut own_tables = Vec::new();
    for (i, entry) in lines.iter_mut().enumerate() {
        if entry.trim_start().starts_with('[') {
            table = header_of(entry).and_then(|h| dep_table(&h));
            if let Some(Err((dev, key))) = &table {
                own_tables.push((*dev, key.clone(), i));
            }
            continue;
        }
        let Some(Ok(dev)) = table else { continue };
        let line = entry.trim().to_string();
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim().trim_matches(['"', '\'']);
        let value = value.trim();
        if key.starts_with('#') || !value.starts_with('{') {
            continue;
        }
        if !value.contains('}') {
            return Err(format!("the dependency {key} spans lines: write it on one"));
        }
        if inline_string(entry, "path").is_none() {
            continue;
        }
        let package = inline_string(entry, "package").map_or(key.to_string(), |(p, _)| p);
        let Some(req) = req_of(&package) else { continue };
        *entry = with_inline_version(entry, if dev { None } else { Some(&req) });
    }
    // (a dependency's own table: a `version` line after its `path`, none for a dev-dependency)
    for (dev, key, at) in own_tables.into_iter().rev() {
        let end = (at + 1..lines.len()).find(|&j| lines[j].trim_start().starts_with('[')).unwrap_or(lines.len());
        let find = |lines: &[String], k: &str| (at + 1..end).find(|&j| key_of(&lines[j]).as_deref() == Some(k));
        let Some(path_at) = find(&lines, "path") else { continue };
        let package = find(&lines, "package")
            .and_then(|j| inline_string(&format!("{{ {} }}", lines[j].trim()), "package"))
            .map_or(key, |(p, _)| p);
        let Some(req) = req_of(&package) else { continue };
        match (dev, find(&lines, "version")) {
            (true, Some(v)) => {
                lines.remove(v);
            }
            (true, None) => {}
            (false, Some(v)) => lines[v] = format!("version = \"{req}\""),
            (false, None) => lines.insert(path_at + 1, format!("version = \"{req}\"")),
        }
    }
    let mut s = lines.join("\n");
    s.push('\n');
    Ok(s)
}

/// An inline dependency with `version = "req"` after its `path` (or with no version, `None`).
fn with_inline_version(line: &str, req: Option<&str>) -> String {
    let mut line = line.to_string();
    if let Some((_, range)) = inline_string(&line, "version") {
        // (the key, its `=` and the value, and the comma and space after it or before it)
        let key_at = line[..range.start].rfind("version").expect("the key");
        match req {
            Some(r) => {
                line.replace_range(range, &format!("\"{r}\""));
            }
            None => {
                let mut end = range.end;
                let rest = &line[end..];
                if let Some(stripped) = rest.strip_prefix(',') {
                    end += 1 + (stripped.len() - stripped.trim_start().len());
                    line.replace_range(key_at..end, "");
                } else {
                    let before = line[..key_at].trim_end();
                    let start = if before.ends_with(',') { before.len() - 1 } else { key_at };
                    line.replace_range(start..end, "");
                }
            }
        }
        return line;
    }
    if let Some(r) = req {
        let (_, path) = inline_string(&line, "path").expect("a path dependency");
        line.insert_str(path.end, &format!(", version = \"{r}\""));
    }
    line
}

/// `--set`: the core's version (the workspace's), a library's (its crates') or a crate's.
fn set_version(root: &Path, what: &str, version: &str) -> Result<(), String> {
    let pkgs = packages(root)?;
    if what == "core" {
        let path = root.join("Cargo.toml");
        let text = fs::read_to_string(&path).map_err(|e| format!("Cargo.toml: {e}"))?;
        let mut in_ws = false;
        let mut done = false;
        let mut out = String::new();
        for line in text.lines() {
            if line.trim_start().starts_with('[') {
                in_ws = line.trim() == "[workspace.package]";
            }
            if in_ws && !done && line.split_once('=').is_some_and(|(k, _)| k.trim() == "version") {
                out += &format!("version = \"{version}\"\n");
                done = true;
            } else {
                out += line;
                out.push('\n');
            }
        }
        if !done {
            return Err("Cargo.toml: no [workspace.package] version".to_string());
        }
        fs::write(&path, out).map_err(|e| format!("Cargo.toml: {e}"))?;
        // (each library and tool whose core doesn't take the new one: the new one, said)
        let v = Version::parse(version)?;
        for p in pkgs.iter().filter(|p| p.framework() && p.part != Some(Part::Core)) {
            if let Some(req) = &p.core
                && !VersionReq::parse(req).is_ok_and(|r| r.matches(&v))
            {
                let text = fs::read_to_string(&p.manifest).map_err(|e| e.to_string())?;
                let text = text.replace(&format!("core = \"{req}\""), &format!("core = \"{version}\""));
                fs::write(&p.manifest, text).map_err(|e| e.to_string())?;
                println!("versions: {}'s core `{req}` → `{version}` (build and test it with the new core)", p.name);
            }
        }
        println!("versions: the core is {version}");
        return Ok(());
    }
    let table = crate::libraries::table(root)?;
    let crates: Vec<String> = match table.libraries.iter().find(|l| l.name == what) {
        Some(l) => l.crates.iter().map(|c| c.replace('_', "-")).collect(),
        None => vec![what.to_string()],
    };
    for c in &crates {
        let p = pkgs.iter().find(|p| &p.name == c).ok_or(format!("no package {c}"))?;
        if p.part == Some(Part::Core) {
            return Err(format!("{c} is the core's: `--set core <version>`"));
        }
        let text = fs::read_to_string(&p.manifest).map_err(|e| e.to_string())?;
        let text = own_version(&text, &p.version);
        let text = text.replacen(&format!("version = \"{}\"", p.version), &format!("version = \"{version}\""), 1);
        fs::write(&p.manifest, text).map_err(|e| e.to_string())?;
        println!("versions: {c} {} → {version}", p.version);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirements_are_written() {
        let text = "[package]\nname = \"a\"\n\n[dependencies]\nkompoz-ui = { path = \"../ui\" }\nfoo = \"1\"\nkompoz-x = { path = \"../x\", version = \"0.1.0\", features = [\"f\"] }\nrenamed = { package = \"kompoz-ui\", path = \"../ui\", optional = true }\n\n[target.'cfg(unix)'.build-dependencies]\nkompoz-ui = { path = \"../ui\" }\n\n[dev-dependencies]\nkompoz-ui = { path = \"../ui\", version = \"0.3.0\" }\nkompoz-x = { version = \"0.3.0\", path = \"../x\" }\n\n[dependencies.kompoz-x]\npath = \"../x\"\nfeatures = [\"g\"]\n";
        let req = |p: &str| match p {
            "kompoz-ui" => Some("0.3.0".to_string()),
            "kompoz-x" => Some("0.2.0".to_string()),
            _ => None,
        };
        let out = with_requirements(text, req).unwrap();
        assert!(out.contains("kompoz-ui = { path = \"../ui\", version = \"0.3.0\" }\nfoo = \"1\""), "{out}");
        assert!(out.contains("kompoz-x = { path = \"../x\", version = \"0.2.0\", features = [\"f\"] }"), "{out}");
        assert!(
            out.contains("renamed = { package = \"kompoz-ui\", path = \"../ui\", version = \"0.3.0\", optional"),
            "{out}"
        );
        assert!(out.contains("build-dependencies]\nkompoz-ui = { path = \"../ui\", version = \"0.3.0\" }"), "{out}");
        assert!(
            out.contains("[dev-dependencies]\nkompoz-ui = { path = \"../ui\" }\nkompoz-x = { path = \"../x\" }"),
            "{out}"
        );
        assert!(out.contains("[dependencies.kompoz-x]\npath = \"../x\"\nversion = \"0.2.0\"\nfeatures"), "{out}");
        assert_eq!(with_requirements(&out, req).unwrap(), out);
    }

    #[test]
    fn the_android_tables_gradle_project_is_kept() {
        let dir = std::env::temp_dir().join(format!("kompoz-versions-android-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("android")).unwrap();
        let gradle = "android {\n    namespace = \"dev.kompozr\"\n    compileSdk {\n        version = release(36)\n    }\n    defaultConfig {\n        minSdk = 29\n    }\n}\n";
        std::fs::write(dir.join("android/build.gradle.kts"), gradle).unwrap();
        let text = "[package.metadata.kompoz]\npart = \"core\"\n\n[package.metadata.kompoz.android]\nmodule = \"android\"\n# (its project)\nproject = \":kompoz\"\nnamespace = \"old\"\n\n[lints]\n";
        let out = android_table(text, &dir).unwrap();
        assert!(
            out.contains("module = \"android\"\n# (its project)\nproject = \":kompoz\"\nnamespace = \"dev.kompozr\"\n"),
            "{out}"
        );
        assert_eq!(android_table(&out, &dir).unwrap(), out);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn metadata_is_written_once() {
        let dir = std::env::temp_dir();
        let text = "[package]\nname = \"a\"\nversion.workspace = true\n\n# (its web part)\n[package.metadata.kompoz.web]\nmodule = \"m.js\"\n\n[lints]\nworkspace = true\n";
        let out = with_metadata(text, Part::Library, Some("0.3.0"), &dir).unwrap();
        assert!(out.contains("version.workspace = true\n\n[package.metadata.kompoz]\npart = \"library\"\ncore = \"0.3.0\"\n\n# (its web part)\n[package.metadata.kompoz.web]"), "{out}");
        assert_eq!(with_metadata(&out, Part::Library, Some("0.3.0"), &dir).unwrap(), out);
        assert_eq!(own_version(&out, "0.3.0").matches("version = \"0.3.0\"").count(), 1);
        let core = with_metadata(&out, Part::Core, None, &dir).unwrap();
        assert!(core.contains("[package.metadata.kompoz]\npart = \"core\"\n\n"), "{core}");
    }

    #[test]
    fn gradle_modules_are_read() {
        let g = read_gradle(
            "android {\n    namespace = \"dev.kompozr.media.hls\"\n    compileSdk {\n        version = release(36)\n    }\n    defaultConfig {\n        minSdk = 29\n    }\n}\ndependencies {\n    compileOnly(project(\":kompoz\"))\n    api(\"androidx.media3:media3-exoplayer-hls:1.11.1\")\n}\n",
        )
        .unwrap();
        assert_eq!(
            g,
            Gradle {
                namespace: "dev.kompozr.media.hls".into(),
                min_sdk: 29,
                compile_sdk: 36,
                maven: vec!["androidx.media3:media3-exoplayer-hls:1.11.1".into()],
            }
        );
    }

    #[test]
    fn the_cells_cross_releases_with_the_workspace() {
        let v = |s: &str| Version::parse(s).unwrap();
        let lib = |name: &str, version: &str, core: &str| SetCrate {
            name: name.into(),
            version: v(version),
            part: Part::Library,
            library: None,
            core: Some(VersionReq::parse(core).unwrap()),
        };
        let head = Set {
            core: Some(v("0.4.1")),
            crates: vec![lib("kompoz-media", "0.4.2", "0.4.0"), lib("kompoz-qr", "0.4.0", "0.4.1")],
            ..Set::default()
        };
        let release = Set {
            core: Some(v("0.4.0")),
            crates: vec![lib("kompoz-media", "0.4.1", "0.4.0"), lib("kompoz-qr", "0.4.0", "0.4.0")],
            ..Set::default()
        };
        let cells = cells(&head, &[("v0.4.0".into(), release)]);
        let names: Vec<String> = cells
            .iter()
            .map(|c| format!("{} {} core {} {:?} {:?}", c.krate, c.version, c.core_version, c.libs, c.core))
            .collect();
        assert_eq!(
            names,
            [
                "kompoz-media 0.4.1 core 0.4.1 Some(\"v0.4.0\") None",
                "kompoz-media 0.4.2 core 0.4.0 None Some(\"v0.4.0\")",
                "kompoz-media 0.4.2 core 0.4.1 None None",
                "kompoz-qr 0.4.0 core 0.4.1 None None",
            ]
        );
    }
}
