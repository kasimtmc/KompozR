//! (stage 20) Whether an app's KompozR packages go together, and what to do where they don't: the one rule every
//! tool says in the same words — `kompoz doctor`'s report, `kompoz add` checking a library before keeping it, and
//! the language server's warnings on a Cargo.toml's dependency lines with their quick fixes.
//!
//! # What is read
//!
//! An app's resolved graph, `cargo metadata`'s JSON ([`check`]): the core every app has (the version of the core's
//! crates in the graph, [`CORE_CRATE`]'s; `kompoz-runtime`'s `links = "kompozr-core"` makes cargo refuse two cores
//! as it resolves, and an older graph with two is the first problem reported), each package's
//! `[package.metadata.kompoz]` (`part`, and the cores it works with: `core`), its requirements of the graph's other
//! KompozR packages (its Cargo dependencies'), and the tested set and the compatibility matrix the umbrella crate
//! ships beside its manifest ([`Tested`]: [`SET_FILE`], [`MATRIX_FILE`]). A library's name is the set's (its crate
//! record's library field); a third-party library, absent from the set, is named by its crate. A package that
//! declares no `core` is "undeclared": neither compatible nor not.
//!
//! Where cargo can't resolve the graph (the very dependency that doesn't fit: two cores are refused; or a manifest
//! edited since the lock file was written), a dependency's requirement is checked as it is written, against the
//! core and the matrix alone ([`declared`]): the same problem, the same words.
//!
//! # What a problem says
//!
//! A [`Problem`] has what is wrong and what to do as text (the words every tool prints), and as data ([`Kind`]: the
//! package, the version of it that goes with the app's core — the one `kompoz add` chooses, [`Tested::version_for`]
//! —, the cores it was tested with), which an editor's quick fix is made from.
//!
//! # An app read offline
//!
//! [`load`] reads what the language server needs of an app without the network and without writing anything:
//! `cargo metadata --locked --offline` where the lock file is what the manifests ask (the whole graph checked),
//! else the lock file itself (the core it has, and the umbrella's set and matrix where cargo has them), with which
//! the requirements of the manifest are checked as written.

pub use super::UMBRELLA;
use super::{Finding, Matrix, Part, Resolved, SET_FILE, Set, Version, VersionReq};
use crate::json::{Json, quote};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The compatibility matrix's file, beside the umbrella's manifest (with [`SET_FILE`]).
pub const MATRIX_FILE: &str = "compat-matrix.txt";

/// The crate whose version is the core's.
pub const CORE_CRATE: &str = "kompoz-runtime";

fn text<'a>(v: &'a Json, key: &str) -> Option<&'a str> {
    v.get(key).as_str()
}

fn items<'a>(v: &'a Json, key: &str) -> &'a [Json] {
    v.get(key).as_array()
}

/// A package's `[package.metadata.kompoz]` string of `key`.
fn declares<'a>(p: &'a Json, key: &str) -> Option<&'a str> {
    text(p.get("metadata").get("kompoz"), key)
}

/// KompozR's tested set and compatibility matrix, as far as an app's KompozR has them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tested {
    pub set: Option<Set>,
    pub matrix: Option<Matrix>,
}

impl Tested {
    /// The set and the matrix of the umbrella's folder `dir`, each where it is there; what couldn't be read said in
    /// `notes`.
    pub fn read(dir: &Path, notes: &mut Vec<String>) -> Tested {
        let mut read = |file: &str| -> Option<String> {
            let path = dir.join(file);
            if !path.is_file() {
                return None;
            }
            std::fs::read_to_string(&path).map_err(|e| notes.push(format!("{}: {e}", path.display()))).ok()
        };
        let (set, matrix) = (read(SET_FILE), read(MATRIX_FILE));
        let set = set.and_then(|t| {
            Set::parse(&t).map_err(|e| notes.push(format!("{}: {e}", dir.join(SET_FILE).display()))).ok()
        });
        let matrix = matrix.and_then(|t| {
            Matrix::parse(&t).map_err(|e| notes.push(format!("{}: {e}", dir.join(MATRIX_FILE).display()))).ok()
        });
        Tested { set, matrix }
    }

    /// The version of KompozR's `krate` that goes with the core `core` — the one `kompoz add` chooses and an
    /// editor's quick fix sets —: the newest the matrix has tested with it, else the set's where the set is of that
    /// core.
    pub fn version_for(&self, krate: &str, core: &Version) -> Option<Version> {
        if let Some(v) = self.matrix.as_ref().and_then(|m| m.newest_for_core(krate, core)) {
            return Some(v.clone());
        }
        let set = self.set.as_ref().filter(|s| s.core.as_ref() == Some(core))?;
        set.krate(krate).map(|c| c.version.clone())
    }

    /// The cores known here (the matrix's, the set's), oldest first.
    pub fn cores(&self) -> Vec<Version> {
        let of_matrix = self.matrix.iter().flat_map(|m| m.cores()).cloned();
        let cores: BTreeSet<Version> = of_matrix.chain(self.set.iter().flat_map(|s| s.core.clone())).collect();
        cores.into_iter().collect()
    }

    /// The core an app asking `req` of the core's crates has: `locked` (the one its lock file has) where `req`
    /// takes it, else the newest known core `req` takes (what cargo resolves to); none where that can't be told.
    pub fn core_for(&self, req: &VersionReq, locked: Option<&Version>) -> Option<Version> {
        match locked {
            Some(core) if req.matches(core) => Some(core.clone()),
            _ => self.cores().into_iter().rfind(|core| req.matches(core)),
        }
    }

    /// Whether `krate` is one of the core's crates (released with the core, its version the core's): the set's
    /// record of it, else — without a set — [`CORE_CRATE`] by its name. The umbrella is one in a set of format 1
    /// (KompozR up to 0.6.0, its version the core's), not since: [`Tested::chooses_core`] is both.
    pub fn is_core(&self, krate: &str) -> bool {
        match self.set.as_ref().and_then(|s| s.krate(krate)) {
            Some(record) => record.part == Part::Core,
            None => krate == CORE_CRATE,
        }
    }

    /// Whether a dependency on `krate` chooses the app's core: a crate of the core, or the umbrella (whose version
    /// is a set's, of one core).
    pub fn chooses_core(&self, krate: &str) -> bool {
        krate == UMBRELLA || self.is_core(krate)
    }

    /// The umbrella's versions known here, each with its set's core: the matrix's rows of it and the set's own.
    /// None where KompozR's umbrella had the core's version (a matrix without its rows, a set of format 1).
    fn umbrella_pairs(&self) -> Option<Vec<(Version, Version)>> {
        let mut pairs: Vec<(Version, Version)> =
            self.matrix.iter().flat_map(|m| m.umbrella_cores()).map(|(v, k)| (v.clone(), k.clone())).collect();
        if let Some(set) = &self.set
            && let (Some(v), Some(core)) = (&set.version, &set.core)
            && set.krate(UMBRELLA).is_some_and(|c| c.part == Part::Umbrella)
        {
            pairs.push((v.clone(), core.clone()));
        }
        pairs.sort();
        pairs.dedup();
        (!pairs.is_empty()).then_some(pairs)
    }

    /// The core an app asking `req` of the umbrella has: `locked` where a version of the umbrella `req` takes is of
    /// that core, else the core of the newest one `req` takes (what cargo resolves to); none where that can't be told.
    /// Where the umbrella had the core's version, [`Tested::core_for`].
    pub fn core_of_umbrella(&self, req: &VersionReq, locked: Option<&Version>) -> Option<Version> {
        let Some(pairs) = self.umbrella_pairs() else { return self.core_for(req, locked) };
        let takes: Vec<&(Version, Version)> = pairs.iter().filter(|(v, _)| req.matches(v)).collect();
        if let Some(core) = locked
            && takes.iter().any(|(_, k)| k == core)
        {
            return Some(core.clone());
        }
        takes.iter().max_by(|a, b| a.0.cmp(&b.0)).map(|(_, k)| k.clone())
    }

    /// The umbrella's version for the core `core`: the newest known of a set of that core (where the umbrella had
    /// the core's version, the core's own).
    pub fn umbrella_for(&self, core: &Version) -> Option<Version> {
        match self.umbrella_pairs() {
            None => Some(core.clone()),
            Some(pairs) => pairs.into_iter().filter(|(_, k)| k == core).map(|(v, _)| v).max(),
        }
    }
}

/// What a KompozR package of the graph says of itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub version: Version,
    /// What it is (`part`), where it says.
    pub part: Option<Part>,
    /// The library it is part of: the tested set's, else (a third-party library) its crate's name; none for the
    /// core's crates.
    pub library: Option<String>,
    /// The cores it works with, where it says.
    pub core: Option<VersionReq>,
    /// Its requirements of the graph's other KompozR packages (its Cargo dependencies': name, requirement).
    pub wants: Vec<(String, VersionReq)>,
    /// Its folder.
    pub dir: PathBuf,
}

/// What a problem is, as data: what an editor's quick fix is made from.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Two or more cores in one app.
    Cores { cores: Vec<Version> },
    /// `krate` `version` works with other cores than the app's `core`.
    OtherCore {
        krate: String,
        version: Version,
        /// The cores it declares, where that is known (a package of the graph; the tested set's version).
        wants: Option<VersionReq>,
        core: Version,
        /// The version of it that goes with the app's core ([`Tested::version_for`]), if there is one.
        newest: Option<Version>,
        /// The cores `version` was tested with (the matrix's), oldest first.
        cores: Vec<Version>,
    },
    /// A sibling library in two or more versions in one app.
    Versions { krate: String, versions: Vec<Version> },
}

/// A problem of the graph, with what solves it.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// The package that has it.
    pub package: String,
    pub what: String,
    /// What to do.
    pub fix: String,
    pub kind: Kind,
}

impl Problem {
    /// The problem as one message (an editor's diagnostic): `kompoz doctor`'s two lines of it.
    pub fn message(&self) -> String {
        format!("{}: {}\n→ {}", self.package, self.what, self.fix)
    }
}

/// The graph's KompozR packages and how they go together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// The core's versions in the graph (one, where all is well).
    pub cores: Vec<Version>,
    pub packages: Vec<Package>,
    pub problems: Vec<Problem>,
    /// Packages that declare nothing of the cores they work with (no `core`): neither compatible nor not.
    pub undeclared: Vec<String>,
    /// Packages declared compatible with the app's core but never built with it (the matrix hasn't the pair).
    pub untested: Vec<Finding>,
    /// The tested set and the matrix, where the graph's umbrella has them.
    pub tested: Tested,
    /// Packages whose version isn't the tested set's (package, version, tested).
    pub off_the_set: Vec<(String, Version, Version)>,
    /// What couldn't be read (a set or matrix of another format).
    pub notes: Vec<String>,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Whether a package is one of KompozR's (its name `kompoz` or `kompoz-…`), or declares a KompozR part or core.
fn is_kompozr(p: &Json) -> bool {
    text(p, "name").is_some_and(|n| n == UMBRELLA || n.starts_with("kompoz-"))
        || declares(p, "part").is_some()
        || declares(p, "core").is_some()
}

/// The newest package of `name` in `cargo metadata`'s JSON.
fn newest<'a>(metadata: &'a Json, name: &str) -> Option<&'a Json> {
    items(metadata, "packages")
        .iter()
        .filter(|p| text(p, "name") == Some(name))
        .filter_map(|p| Some((Version::parse(text(p, "version")?).ok()?, p)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, p)| p)
}

/// A package's folder.
fn dir_of(p: &Json) -> Option<PathBuf> {
    Path::new(text(p, "manifest_path")?).parent().map(Path::to_path_buf)
}

/// The umbrella's folder beside the core's crate where cargo has it, if it has the tested set: a KompozR checkout's
/// or a Git source's `kompoz`; in the registry's sources the newest `kompoz-<version>` whose set is of the core's
/// version (the umbrella's version is the set's number, not the core's).
fn beside(core_dir: &Path, core_version: &str) -> Option<PathBuf> {
    let parent = core_dir.parent()?;
    let own = parent.join(UMBRELLA);
    if own.join(SET_FILE).is_file() {
        return Some(own);
    }
    let core = Version::parse(core_version).ok()?;
    let prefix = format!("{UMBRELLA}-");
    std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let version = Version::parse(name.strip_prefix(&prefix)?).ok()?;
            let dir = e.path();
            let set = Set::parse(&std::fs::read_to_string(dir.join(SET_FILE)).ok()?).ok()?;
            (set.core.as_ref() == Some(&core)).then_some((version, dir))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, dir)| dir)
}

/// The folder with the tested set and the matrix: the graph's umbrella's (the newest), else — an app depending on
/// KompozR's crates directly — the umbrella's folder beside the core's crate where cargo has it.
pub fn tested_dir(metadata: &Json) -> Option<PathBuf> {
    if let Some(dir) = newest(metadata, UMBRELLA).and_then(dir_of) {
        return Some(dir);
    }
    let core = newest(metadata, CORE_CRATE)?;
    beside(&dir_of(core)?, text(core, "version")?)
}

/// The tested set and the matrix of the folder [`tested_dir`] finds, each where it is there; what couldn't be read
/// said in `notes`.
pub fn tested(metadata: &Json, notes: &mut Vec<String>) -> Tested {
    match tested_dir(metadata) {
        Some(dir) => Tested::read(&dir, notes),
        None => Tested::default(),
    }
}

/// The KompozR packages of `cargo metadata`'s JSON (all of its packages: an app's whole graph), their libraries
/// named by `set`'s records where it has them.
pub fn packages_of(metadata: &Json, set: Option<&Set>) -> Vec<Package> {
    let all = items(metadata, "packages");
    let names: BTreeSet<&str> = all.iter().filter(|p| is_kompozr(p)).filter_map(|p| text(p, "name")).collect();
    let mut out: Vec<Package> = all
        .iter()
        .filter(|p| is_kompozr(p))
        .filter_map(|p| {
            let name = text(p, "name")?.to_string();
            let part = declares(p, "part").and_then(|s| Part::parse(s).ok());
            let core = declares(p, "core").and_then(|r| VersionReq::parse(r).ok());
            let library = match (part, set.and_then(|s| s.krate(&name))) {
                (Some(Part::Core | Part::Umbrella), _) => None,
                (_, Some(record)) => record.library.clone(),
                (Some(_), None) => Some(name.clone()),
                (None, None) => core.as_ref().map(|_| name.clone()),
            };
            let wants = items(p, "dependencies")
                .iter()
                .filter(|d| text(d, "kind") != Some("dev"))
                .filter_map(|d| {
                    let n = text(d, "name").filter(|n| names.contains(n))?;
                    Some((n.to_string(), VersionReq::parse(text(d, "req")?).ok()?))
                })
                .collect();
            Some(Package {
                version: Version::parse(text(p, "version")?).ok()?,
                dir: dir_of(p)?,
                name,
                part,
                library,
                core,
                wants,
            })
        })
        .collect();
    out.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    out
}

/// The problem of `krate` `version` working with other cores than the app's `core`: what every tool says of it.
fn other_core(krate: &str, version: &Version, wants: Option<&VersionReq>, core: &Version, tested: &Tested) -> Problem {
    let newest = tested.version_for(krate, core);
    let cores: Vec<Version> =
        tested.matrix.as_ref().map(|m| m.cores_of(krate, version)).unwrap_or_default().into_iter().cloned().collect();
    let listed = cores.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ");
    Problem {
        package: format!("{krate} {version}"),
        what: match wants {
            Some(wants) => format!("works with KompozR's core {wants}, the app's is {core}"),
            None => format!("was tested with KompozR's core {listed}, the app's is {core}"),
        },
        fix: suggestion(krate, wants, core, newest.as_ref(), &listed),
        kind: Kind::OtherCore {
            krate: krate.to_string(),
            version: version.clone(),
            wants: wants.cloned(),
            core: core.clone(),
            newest,
            cores,
        },
    }
}

/// What to do about a library that wants other cores than the app's: the version of it that goes with the app's
/// core, else the cores its own version takes (`wants`: as it declares them; `tested`: those it was tested with).
fn suggestion(
    krate: &str,
    wants: Option<&VersionReq>,
    core: &Version,
    newest: Option<&Version>,
    tested: &str,
) -> String {
    let takes = wants.map_or(tested.to_string(), |w| w.to_string());
    if let Some(n) = newest {
        return format!(
            "use {krate} {n}, the newest one tested with core {core} (`cargo update -p {krate} --precise {n}`, its \
             requirement in Cargo.toml changed where it doesn't take {n}), or a core it takes ({takes})"
        );
    }
    let tested = match wants {
        Some(_) if !tested.is_empty() => format!(" (it was tested with {tested})"),
        _ => String::new(),
    };
    format!(
        "no version of {krate} was tested with core {core}: use a core it takes, {takes}{tested} — KompozR's core \
         and libraries together (`kompoz` and its libraries: `cargo update -p kompoz`) — or wait for a {krate} for \
         core {core}"
    )
}

/// How the graph's KompozR packages go together.
pub fn check(metadata: &Json) -> Report {
    let mut report = Report::default();
    let tested = tested(metadata, &mut report.notes);
    let packages = packages_of(metadata, tested.set.as_ref());
    let cores: BTreeSet<Version> =
        packages.iter().filter(|p| p.name == CORE_CRATE).map(|p| p.version.clone()).collect();
    report.cores = cores.into_iter().collect();
    if report.cores.len() > 1 {
        let all: Vec<String> = report.cores.iter().map(|v| v.to_string()).collect();
        report.problems.push(Problem {
            package: CORE_CRATE.into(),
            what: format!("two or more cores in one app: {}", all.join(", ")),
            fix: "make every KompozR library depend on the same core: `kompoz doctor` lists who wants which; update \
                  the older libraries (`cargo update -p <library>`) or keep the core they share"
                .into(),
            kind: Kind::Cores { cores: report.cores.clone() },
        });
    }
    // The cores each library declares, against the app's (the newest, where there are several).
    if let Some(core) = report.cores.last().cloned() {
        let resolved: Vec<Resolved> = packages
            .iter()
            .map(|p| Resolved { name: p.name.clone(), version: p.version.clone(), core: p.core.clone() })
            .collect();
        for finding in super::check(&resolved, &core, tested.matrix.as_ref()) {
            match &finding {
                Finding::NeedsOtherCore { krate, version, wants, core, .. } => {
                    report.problems.push(other_core(krate, version, Some(wants), core, &tested));
                }
                Finding::Untested { .. } => report.untested.push(finding),
            }
        }
    }
    // A sibling library in two versions (Cargo keeps semver-incompatible ones apart): who wants which.
    let mut versions: BTreeMap<&str, BTreeSet<&Version>> = BTreeMap::new();
    for p in &packages {
        versions.entry(p.name.as_str()).or_default().insert(&p.version);
    }
    for (sibling, have) in versions.iter().filter(|(n, v)| v.len() > 1 && **n != CORE_CRATE) {
        let mut who = Vec::new();
        for v in have {
            let by: Vec<String> = packages
                .iter()
                .filter_map(|p| {
                    let (_, req) = p.wants.iter().find(|(n, r)| n == sibling && r.matches(v))?;
                    Some(format!("{} {} ({req})", p.name, p.version))
                })
                .collect();
            who.push(if by.is_empty() { v.to_string() } else { format!("{v} for {}", by.join(", ")) });
        }
        report.problems.push(Problem {
            package: sibling.to_string(),
            what: format!("two or more versions in one app: {}", who.join("; ")),
            fix: format!(
                "the libraries wanting the older {sibling} want an update (`cargo update -p <library>`; `kompoz \
                 doctor` after it), or take a {sibling} every one of them takes"
            ),
            kind: Kind::Versions { krate: sibling.to_string(), versions: have.iter().map(|v| (*v).clone()).collect() },
        });
    }
    for p in &packages {
        if p.core.is_none()
            && p.name != CORE_CRATE
            && p.name != UMBRELLA
            && !matches!(p.part, Some(Part::Core | Part::Umbrella))
        {
            report.undeclared.push(format!("{} {}", p.name, p.version));
        }
        if let Some(record) = tested.set.as_ref().and_then(|s| s.krate(&p.name))
            && record.version != p.version
        {
            report.off_the_set.push((p.name.clone(), p.version.clone(), record.version.clone()));
        }
    }
    report.undeclared.dedup();
    report.packages = packages;
    report.tested = tested;
    report
}

/// A dependency as a manifest writes it — KompozR's `krate`, any version `req` takes — against the app's core, by
/// the matrix alone: the problem [`check`] reports of the version cargo would take (the newest the matrix has that
/// `req` takes), where none `req` takes was tested with `core`. None where it goes with the core, and where that
/// can't be told (no matrix; a package or versions the matrix doesn't have: a third-party library, a release newer
/// than the app's KompozR knows).
pub fn declared(krate: &str, req: &VersionReq, core: &Version, tested: &Tested) -> Option<Problem> {
    let matrix = tested.matrix.as_ref()?;
    let takes: Vec<&Version> = matrix.versions_of(krate).into_iter().filter(|v| req.matches(v)).collect();
    let version = *takes.last()?;
    if takes.iter().any(|v| matrix.tested(krate, v, core)) {
        return None;
    }
    let wants = tested.set.as_ref().and_then(|s| s.krate(krate)).filter(|c| c.version == *version);
    Some(other_core(krate, version, wants.and_then(|c| c.core.as_ref()), core, tested))
}

/// The report as text (`kompoz doctor`'s part).
pub fn to_text(r: &Report) -> String {
    let mut t = String::new();
    let set = r.tested.set.as_ref().and_then(|s| s.version.as_ref()).map(|v| format!(" (KompozR {v}'s tested set)"));
    match r.cores.as_slice() {
        [] => t.push_str("  no KompozR core in the app's graph\n"),
        [one] => t.push_str(&format!("  core {one}{}\n", set.unwrap_or_default())),
        many => t.push_str(&format!("  cores {}\n", many.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", "))),
    }
    let libraries: BTreeSet<String> = r
        .packages
        .iter()
        .filter(|p| !matches!(p.part, Some(Part::Core | Part::Umbrella)) && p.name != CORE_CRATE && p.name != UMBRELLA)
        .filter_map(|p| match &p.library {
            Some(l) if *l != p.name => Some(format!("{} {} ({l})", p.name, p.version)),
            Some(_) => Some(format!("{} {}", p.name, p.version)),
            None => p.core.as_ref().map(|_| format!("{} {}", p.name, p.version)),
        })
        .collect();
    for l in &libraries {
        t.push_str(&format!("  {l}\n"));
    }
    if r.problems.is_empty() {
        t.push_str("  the app's KompozR packages go together\n");
    }
    for p in &r.problems {
        t.push_str(&format!("  ✗ {}: {}\n    → {}\n", p.package, p.what, p.fix));
    }
    for u in &r.untested {
        t.push_str(&format!("  ! {u}\n"));
    }
    if !r.undeclared.is_empty() {
        t.push_str(&format!(
            "  {} package(s) say nothing of the cores they work with (no [package.metadata.kompoz] core): {}\n",
            r.undeclared.len(),
            r.undeclared.join(", ")
        ));
    }
    for (name, have, tested) in &r.off_the_set {
        t.push_str(&format!("  {name} {have}: the tested set has {tested}\n"));
    }
    for n in &r.notes {
        t.push_str(&format!("  ! {n}\n"));
    }
    t
}

/// The report as JSON.
pub fn to_json(r: &Report) -> String {
    let q = quote;
    let strings = |v: &[String]| v.iter().map(|s| q(s)).collect::<Vec<_>>().join(",");
    let problems: Vec<String> = r
        .problems
        .iter()
        .map(|p| format!("{{\"package\":{},\"what\":{},\"fix\":{}}}", q(&p.package), q(&p.what), q(&p.fix)))
        .collect();
    let packages: Vec<String> = r
        .packages
        .iter()
        .map(|p| {
            format!(
                "{{\"name\":{},\"version\":{},\"part\":{},\"library\":{},\"core\":{}}}",
                q(&p.name),
                q(&p.version.to_string()),
                p.part.map_or("null".into(), |x| q(x.as_str())),
                p.library.as_deref().map_or("null".into(), q),
                p.core.as_ref().map_or("null".into(), |c| q(c.as_str()))
            )
        })
        .collect();
    let untested: Vec<String> = r.untested.iter().map(|u| u.to_string()).collect();
    let off: Vec<String> = r
        .off_the_set
        .iter()
        .map(|(n, v, t)| {
            format!("{{\"name\":{},\"version\":{},\"tested\":{}}}", q(n), q(&v.to_string()), q(&t.to_string()))
        })
        .collect();
    format!(
        "{{\"cores\":[{}],\"ok\":{},\"set\":{},\"matrix\":{},\"packages\":[{}],\"problems\":[{}],\"untested\":[{}],\
         \"undeclared\":[{}],\"offTheSet\":[{}],\"notes\":[{}]}}",
        r.cores.iter().map(|v| q(&v.to_string())).collect::<Vec<_>>().join(","),
        r.is_ok(),
        r.tested.set.as_ref().and_then(|s| s.version.as_ref()).map_or("null".into(), |v| q(&v.to_string())),
        r.tested.matrix.is_some(),
        packages.join(","),
        problems.join(","),
        strings(&untested),
        strings(&r.undeclared),
        off.join(","),
        strings(&r.notes)
    )
}

/// An app's resolved graph with its report, and what an editor asks of it about one manifest's dependency lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    /// `cargo metadata`'s JSON.
    pub metadata: Json,
    pub report: Report,
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

impl Graph {
    pub fn new(metadata: Json) -> Graph {
        let report = check(&metadata);
        Graph { metadata, report }
    }

    fn package_at(&self, manifest: &Path) -> Option<&Json> {
        items(&self.metadata, "packages")
            .iter()
            .find(|p| text(p, "manifest_path").is_some_and(|m| same_file(Path::new(m), manifest)))
    }

    fn id_of(&self, krate: &str, version: &Version) -> Option<&str> {
        items(&self.metadata, "packages")
            .iter()
            .find(|p| {
                text(p, "name") == Some(krate)
                    && text(p, "version").and_then(|v| Version::parse(v).ok()).as_ref() == Some(version)
            })
            .and_then(|p| text(p, "id"))
    }

    fn name_of(&self, id: &str) -> Option<&str> {
        items(&self.metadata, "packages").iter().find(|p| text(p, "id") == Some(id)).and_then(|p| text(p, "name"))
    }

    /// The ids of what the package `id` depends on.
    fn deps_of(&self, id: &str) -> Vec<&str> {
        let nodes = items(self.metadata.get("resolve"), "nodes");
        nodes
            .iter()
            .find(|n| text(n, "id") == Some(id))
            .map(|n| items(n, "deps").iter().filter_map(|d| text(d, "pkg")).collect())
            .unwrap_or_default()
    }

    /// The workspace's root folder.
    pub fn workspace_root(&self) -> Option<PathBuf> {
        text(&self.metadata, "workspace_root").map(PathBuf::from)
    }

    /// The requirements the graph was resolved with of the dependency on `package` of the package whose manifest is
    /// `manifest` (every table's: normal, dev, build, a platform's) — or, `manifest` being the workspace's root
    /// with no package asking it there, of every member's (its `[workspace.dependencies]`). A manifest's line
    /// that asks the same still is what the report is about.
    pub fn requirements(&self, manifest: &Path, package: &str) -> Vec<VersionReq> {
        let of = |p: &Json| -> Vec<VersionReq> {
            items(p, "dependencies")
                .iter()
                .filter(|d| text(d, "name") == Some(package))
                .filter_map(|d| VersionReq::parse(text(d, "req")?).ok())
                .collect()
        };
        let own = self.package_at(manifest).map(of).unwrap_or_default();
        if !own.is_empty() {
            return own;
        }
        let members: BTreeSet<&str> =
            items(&self.metadata, "workspace_members").iter().filter_map(Json::as_str).collect();
        items(&self.metadata, "packages")
            .iter()
            .filter(|p| text(p, "id").is_some_and(|id| members.contains(id)))
            .flat_map(of)
            .collect()
    }

    /// The dependencies (their packages' names) of the package whose manifest is `manifest` that bring `krate`
    /// `version` into the graph: itself where the package depends on it directly, else each one it comes through.
    /// For a manifest that is no package's (a workspace's root alone): the same of its members' dependencies.
    pub fn brought_by(&self, manifest: &Path, krate: &str, version: &Version) -> Vec<String> {
        let Some(target) = self.id_of(krate, version) else { return Vec::new() };
        let roots: Vec<&str> = match self.package_at(manifest).and_then(|p| text(p, "id")) {
            Some(id) => vec![id],
            None => items(&self.metadata, "workspace_members").iter().filter_map(Json::as_str).collect(),
        };
        let direct: BTreeSet<&str> = roots.iter().flat_map(|id| self.deps_of(id)).collect();
        if direct.contains(target) {
            return vec![krate.to_string()];
        }
        let mut out = BTreeSet::new();
        for first in direct {
            let mut seen = BTreeSet::from([first]);
            let mut todo = vec![first];
            while let Some(id) = todo.pop() {
                if id == target {
                    out.extend(self.name_of(first).map(String::from));
                    break;
                }
                todo.extend(self.deps_of(id).into_iter().filter(|d| seen.insert(d)));
            }
        }
        out.into_iter().collect()
    }

    /// Whether `krate` `version` comes from a registry: where versions are what an app chooses (a path's or a Git
    /// repository's package is whatever is there).
    pub fn from_registry(&self, krate: &str, version: &Version) -> bool {
        let id = self.id_of(krate, version);
        items(&self.metadata, "packages")
            .iter()
            .find(|p| id.is_some() && text(p, "id") == id)
            .and_then(|p| text(p, "source"))
            .is_some_and(|s| s.starts_with("registry+") || s.starts_with("sparse+"))
    }

    /// Whether `krate` is one of the core's crates in this graph (its `part`), else by the set ([`Tested::is_core`]).
    pub fn is_core(&self, krate: &str) -> bool {
        match self.report.packages.iter().find(|p| p.name == krate).and_then(|p| p.part) {
            Some(part) => part == Part::Core,
            None => self.report.tested.is_core(krate),
        }
    }
}

/// What is known of an app's KompozR without the network and without writing anything ([`load`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// The app's core: the resolved graph's (the newest, where it has several), else the lock file's.
    pub core: Option<Version>,
    /// The tested set and the matrix of the app's KompozR.
    pub tested: Tested,
    /// The umbrella's folder where cargo has it: the set, the matrix and the table of libraries are its files.
    pub umbrella: Option<PathBuf>,
    /// The resolved graph and its report, where the lock file is what the manifests ask and its packages are here.
    pub graph: Option<Graph>,
    /// Why there is no graph, and what else couldn't be read.
    pub notes: Vec<String>,
}

/// The app whose manifest (or whose workspace's) is `manifest`, read offline: its graph as its `Cargo.lock` has it
/// (`cargo metadata --locked --offline`: nothing fetched, nothing written) with the whole report; else — the lock
/// file older than the manifests, packages not downloaded, a graph cargo refuses — the lock file's core and the set
/// and matrix of the umbrella where cargo has it, for [`declared`]. Before an app's first build (no lock file,
/// nothing downloaded) there is neither, and nothing is said until cargo has resolved it once.
pub fn load(manifest: &Path) -> App {
    match crate::discover::locked_metadata(manifest) {
        Ok(metadata) => {
            let graph = Graph::new(metadata);
            App {
                core: graph.report.cores.last().cloned(),
                tested: graph.report.tested.clone(),
                umbrella: tested_dir(&graph.metadata),
                notes: graph.report.notes.clone(),
                graph: Some(graph),
            }
        }
        Err(why) => {
            let mut app = App { notes: vec![why], ..App::default() };
            let dir = manifest.parent().unwrap_or(Path::new("."));
            match crate::discover::locked(dir, &[UMBRELLA, CORE_CRATE]) {
                Ok(found) => {
                    let newest = |name: &str| {
                        found
                            .iter()
                            .filter(|p| p.name == name)
                            .filter_map(|p| Some((Version::parse(&p.version).ok()?, p)))
                            .max_by(|a, b| a.0.cmp(&b.0))
                    };
                    let core = newest(CORE_CRATE);
                    let dir = newest(UMBRELLA).and_then(|(_, p)| p.dir.clone()).or_else(|| {
                        let (_, p) = core.as_ref()?;
                        beside(p.dir.as_deref()?, &p.version)
                    });
                    if let Some(dir) = dir {
                        app.tested = Tested::read(&dir, &mut app.notes);
                        app.umbrella = Some(dir);
                    }
                    app.core = core.map(|(v, _)| v);
                }
                Err(why) => app.notes.push(why),
            }
            app
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo metadata`'s JSON of `packages`: (name, version, metadata, dependencies as (name, req)), in `root`;
    /// each package's node depends on the packages its dependencies name (the newest their requirement takes), the
    /// first package the workspace's member.
    fn metadata(root: &str, packages: &[(&str, &str, &str, &[(&str, &str)])]) -> Json {
        let id = |name: &str, version: &str| format!("registry+https://example.org/index#{name}@{version}");
        let items: Vec<String> = packages
            .iter()
            .map(|(name, version, meta, deps)| {
                let deps: Vec<String> =
                    deps.iter().map(|(n, r)| format!(r#"{{"name":"{n}","req":"{r}","kind":null}}"#)).collect();
                format!(
                    r#"{{"name":"{name}","version":"{version}","id":"{}","source":"registry+https://example.org/index","manifest_path":"{root}/{name}-{version}/Cargo.toml","metadata":{meta},"dependencies":[{}]}}"#,
                    id(name, version),
                    deps.join(",")
                )
            })
            .collect();
        let nodes: Vec<String> = packages
            .iter()
            .map(|(name, version, _, deps)| {
                let to: Vec<String> = deps
                    .iter()
                    .filter_map(|(n, r)| {
                        let req = VersionReq::parse(r).ok()?;
                        let (_, v, _, _) = packages
                            .iter()
                            .filter(|(pn, pv, _, _)| pn == n && req.matches(&Version::parse(pv).unwrap()))
                            .max_by_key(|(_, pv, _, _)| Version::parse(pv).unwrap())?;
                        Some(format!(r#"{{"name":"{n}","pkg":"{}"}}"#, id(n, v)))
                    })
                    .collect();
                format!(r#"{{"id":"{}","deps":[{}]}}"#, id(name, version), to.join(","))
            })
            .collect();
        let member = packages.first().map(|(n, v, _, _)| id(n, v)).unwrap_or_default();
        crate::json::parse(&format!(
            r#"{{"packages":[{}],"workspace_members":["{member}"],"workspace_root":"{root}","resolve":{{"nodes":[{}]}}}}"#,
            items.join(","),
            nodes.join(",")
        ))
        .unwrap()
    }

    const LIBRARY: &str = r#"{"kompoz":{"part":"library","core":"0.3"}}"#;
    const CORE: &str = r#"{"kompoz":{"part":"core"}}"#;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn req(s: &str) -> VersionReq {
        VersionReq::parse(s).unwrap()
    }

    fn tested_fixture() -> Tested {
        Tested {
            set: Some(
                Set::parse(
                    "kompoz-set 1\nset\t0.4.0\ncore\t0.4.0\ncrate\tkompoz\t0.4.0\tcore\t-\t-\n\
                     crate\tkompoz-runtime\t0.4.0\tcore\t-\t-\ncrate\tkompoz-camera\t0.4.0\tlibrary\tcamera\t0.4.0\n\
                     crate\tkompoz-qr\t0.4.1\tlibrary\tqr\t0.4.0\n",
                )
                .unwrap(),
            ),
            matrix: Some(
                Matrix::parse(
                    "kompoz-compat-matrix 1\ntested\tkompoz-camera\t0.3.0\t0.3.0\ntested\tkompoz-camera\t0.3.1\t0.3.0\n\
                     tested\tkompoz-camera\t0.4.0\t0.4.0\ntested\tkompoz-media\t0.3.2\t0.3.0\n\
                     tested\tkompoz-media\t0.3.2\t0.4.0\ntested\tkompoz-old\t0.2.0\t0.2.0\n",
                )
                .unwrap(),
            ),
        }
    }

    #[test]
    fn a_library_for_another_core_is_a_problem_with_a_fix() {
        let m = metadata(
            "/r",
            &[
                ("kompoz-runtime", "0.3.2", CORE, &[]),
                ("kompoz-media", "0.4.0", r#"{"kompoz":{"part":"library","core":">=0.4, <0.6"}}"#, &[]),
                ("kompoz-camera", "0.3.1", LIBRARY, &[]),
                ("kompoz-maps", "1.0.0", r#"{"kompoz":{"part":"library"}}"#, &[]),
                ("libc", "0.2.1", "null", &[]),
            ],
        );
        let r = check(&m);
        assert_eq!(r.cores, [Version::new(0, 3, 2)]);
        assert_eq!(r.problems.len(), 1);
        assert_eq!(r.problems[0].package, "kompoz-media 0.4.0");
        assert_eq!(r.problems[0].what, "works with KompozR's core >=0.4, <0.6, the app's is 0.3.2");
        assert!(r.problems[0].fix.starts_with("no version of kompoz-media was tested with core 0.3.2: use a core"));
        assert!(
            r.problems[0].fix.contains("use a core it takes, >=0.4, <0.6 — KompozR's core"),
            "{}",
            r.problems[0].fix
        );
        assert!(matches!(&r.problems[0].kind, Kind::OtherCore { krate, newest: None, .. } if krate == "kompoz-media"));
        assert_eq!(r.undeclared, ["kompoz-maps 1.0.0"]);
        assert_eq!(r.packages.len(), 4);
        // (no set: a library is named by its crate, never by its part)
        let text = to_text(&r);
        assert!(text.contains("core 0.3.2") && text.contains("✗ kompoz-media 0.4.0"), "{text}");
        assert!(text.contains("  kompoz-camera 0.3.1\n") && !text.contains("(library)"), "{text}");
        let json = crate::json::parse(&to_json(&r)).unwrap();
        assert_eq!(json.get("ok"), &Json::Bool(false));
        assert_eq!(json.get("packages").as_array()[1].get("part").as_str(), Some("library"));
        assert_eq!(
            r.problems[0].message(),
            format!("kompoz-media 0.4.0: {}\n→ {}", r.problems[0].what, r.problems[0].fix)
        );
    }

    #[test]
    fn two_cores_and_a_sibling_in_two_versions() {
        let m = metadata(
            "/r",
            &[
                ("kompoz-runtime", "0.5.0", CORE, &[]),
                ("kompoz-runtime", "0.4.0", CORE, &[]),
                ("kompoz-webview", "0.3.0", LIBRARY, &[("kompoz-video", "^0.3"), ("kompoz-runtime", "^0.4")]),
                ("kompoz-player", "0.5.0", LIBRARY, &[("kompoz-video", "^0.5")]),
                ("kompoz-video", "0.3.0", LIBRARY, &[]),
                ("kompoz-video", "0.5.0", LIBRARY, &[]),
            ],
        );
        let r = check(&m);
        assert_eq!(r.cores.len(), 2);
        let what: Vec<&str> = r.problems.iter().map(|p| p.what.as_str()).collect();
        assert!(what[0].starts_with("two or more cores"));
        assert!(matches!(&r.problems[0].kind, Kind::Cores { cores } if cores.len() == 2));
        assert!(what.iter().any(|w| w.starts_with("works with KompozR's core 0.3")), "{what:?}");
        let sibling = r.problems.iter().find(|p| p.package == "kompoz-video").unwrap();
        assert_eq!(
            sibling.what,
            "two or more versions in one app: 0.3.0 for kompoz-webview 0.3.0 (^0.3); 0.5.0 for kompoz-player 0.5.0 \
             (^0.5)"
        );
        assert_eq!(
            sibling.kind,
            Kind::Versions { krate: "kompoz-video".into(), versions: vec![v("0.3.0"), v("0.5.0")] }
        );
    }

    #[test]
    fn the_set_names_libraries_and_the_matrix_suggests_versions() {
        let root = std::env::temp_dir().join(format!("kompoz-compat-graph-{}", std::process::id()));
        let umbrella = root.join("kompoz-0.3.0");
        std::fs::create_dir_all(&umbrella).unwrap();
        std::fs::write(
            umbrella.join(SET_FILE),
            "kompoz-set 1\nset\t0.3.0\ncore\t0.3.0\ncrate\tkompoz-runtime\t0.3.0\tcore\t-\t-\n\
             crate\tkompoz-media-hls\t0.3.0\tlibrary\tmedia-streaming\t0.3.0\n\
             crate\tkompoz-av1\t0.3.0\tlibrary\t-\t0.3.0\ncrate\tkompoz-lsp\t0.3.0\ttool\t-\t0.3.0\n\
             crate\tkompoz-camera\t0.3.0\tlibrary\tcamera\t0.3.0\n",
        )
        .unwrap();
        std::fs::write(
            umbrella.join(MATRIX_FILE),
            "kompoz-compat-matrix 1\ntested\tkompoz-media-hls\t0.3.0\t0.3.0\ntested\tkompoz-av1\t0.3.0\t0.3.0\n\
             tested\tkompoz-camera\t0.3.0\t0.3.0\ntested\tkompoz-camera\t0.3.1\t0.3.0\n\
             tested\tkompoz-camera\t0.4.0\t0.4.0\n",
        )
        .unwrap();
        let root_text = root.to_string_lossy().replace('\\', "/");
        let m = metadata(
            &root_text,
            &[
                ("kompoz", "0.3.0", CORE, &[]),
                ("kompoz-runtime", "0.3.0", CORE, &[]),
                ("kompoz-media-hls", "0.3.0", LIBRARY, &[]),
                ("kompoz-av1", "0.3.0", LIBRARY, &[]),
                ("kompoz-camera", "0.4.0", r#"{"kompoz":{"part":"library","core":"0.4"}}"#, &[]),
                ("kompoz-maps", "1.2.0", LIBRARY, &[]),
                ("kompoz-extra", "0.3.5", LIBRARY, &[]),
            ],
        );
        let r = check(&m);
        let _ = std::fs::remove_dir_all(&root);
        assert!(r.notes.is_empty(), "{:?}", r.notes);
        assert!(r.tested.matrix.is_some() && r.tested.set.is_some());
        let library = |n: &str| r.packages.iter().find(|p| p.name == n).unwrap().library.clone();
        assert_eq!(library("kompoz-media-hls").as_deref(), Some("media-streaming"));
        assert_eq!(library("kompoz-av1"), None);
        assert_eq!(library("kompoz-maps").as_deref(), Some("kompoz-maps"));
        assert_eq!(library("kompoz-runtime"), None);
        let camera = r.problems.iter().find(|p| p.package == "kompoz-camera 0.4.0").unwrap();
        assert!(
            camera.fix.starts_with(
                "use kompoz-camera 0.3.1, the newest one tested with core 0.3.0 (`cargo update -p kompoz-camera \
                 --precise 0.3.1`, its requirement in Cargo.toml changed where it doesn't take 0.3.1), or a core it \
                 takes (0.4)"
            ),
            "{}",
            camera.fix
        );
        assert_eq!(
            camera.kind,
            Kind::OtherCore {
                krate: "kompoz-camera".into(),
                version: v("0.4.0"),
                wants: Some(req("0.4")),
                core: v("0.3.0"),
                newest: Some(v("0.3.1")),
                cores: vec![v("0.4.0")],
            }
        );
        // (declared compatible, never built with the core: the matrix hasn't the pair)
        let untested: Vec<String> = r.untested.iter().map(|u| u.to_string()).collect();
        assert_eq!(untested.len(), 2, "{untested:?}");
        assert!(untested[0].starts_with("kompoz-extra 0.3.5"), "{untested:?}");
        assert_eq!(r.off_the_set, [("kompoz-camera".to_string(), Version::new(0, 4, 0), Version::new(0, 3, 0))]);
        let text = to_text(&r);
        assert!(text.contains("core 0.3.0 (KompozR 0.3.0's tested set)"), "{text}");
        assert!(text.contains("kompoz-media-hls 0.3.0 (media-streaming)") && text.contains("  kompoz-av1 0.3.0\n"));
        assert!(!text.contains("(library)") && !text.contains("(tool)"), "{text}");
    }

    #[test]
    fn a_graph_that_goes_together() {
        let m = metadata(
            "/r",
            &[("kompoz-runtime", "0.3.0", CORE, &[]), ("kompoz-media", "0.3.0", LIBRARY, &[("kompoz-runtime", "0.3")])],
        );
        let r = check(&m);
        assert!(r.is_ok() && r.undeclared.is_empty() && r.untested.is_empty());
        assert!(to_text(&r).contains("go together"));
    }

    #[test]
    fn the_version_that_goes_with_a_core() {
        let t = tested_fixture();
        // (the newest the matrix tested with the core, else the set's of that core)
        assert_eq!(t.version_for("kompoz-camera", &v("0.3.0")), Some(v("0.3.1")));
        assert_eq!(t.version_for("kompoz-camera", &v("0.4.0")), Some(v("0.4.0")));
        assert_eq!(t.version_for("kompoz-qr", &v("0.4.0")), Some(v("0.4.1")));
        assert_eq!(t.version_for("kompoz-qr", &v("0.3.0")), None);
        assert_eq!(t.cores(), [v("0.2.0"), v("0.3.0"), v("0.4.0")]);
        // (the core an app has: the locked one its requirement takes, else the newest known that it takes)
        assert_eq!(t.core_for(&req("0.3"), Some(&v("0.3.0"))), Some(v("0.3.0")));
        assert_eq!(t.core_for(&req("0.4"), Some(&v("0.3.0"))), Some(v("0.4.0")));
        assert_eq!(t.core_for(&req(">=0.2"), None), Some(v("0.4.0")));
        assert_eq!(t.core_for(&req("0.9"), Some(&v("0.3.0"))), None);
        // (a set of format 1: the umbrella a crate of the core, its version the core's)
        assert!(t.is_core("kompoz") && t.is_core("kompoz-runtime") && !t.is_core("kompoz-camera"));
        assert!(!Tested::default().is_core("kompoz") && Tested::default().chooses_core("kompoz"));
        assert!(Tested::default().is_core("kompoz-runtime") && !Tested::default().is_core("kompoz-ui"));
        assert_eq!(t.core_of_umbrella(&req("0.4"), None), Some(v("0.4.0")));
        assert_eq!(t.umbrella_for(&v("0.3.0")), Some(v("0.3.0")));
    }

    #[test]
    fn the_umbrella_has_the_sets_version() {
        // (format 2: the umbrella's version is the set's number; the matrix has a row of it for each set)
        let t = Tested {
            set: Some(
                Set::parse(
                    "kompoz-set 2\nset\t0.8.0\ncore\t0.6.1\ncrate\tkompoz\t0.8.0\tumbrella\t-\t-\n\
                     crate\tkompoz-runtime\t0.6.1\tcore\t-\t-\ncrate\tkompoz-camera\t0.7.0\tlibrary\tcamera\t0.6.0\n",
                )
                .unwrap(),
            ),
            matrix: Some(
                Matrix::parse(
                    "kompoz-compat-matrix 1\ntested\tkompoz\t0.6.0\t0.6.0\ntested\tkompoz\t0.7.0\t0.6.0\n\
                     tested\tkompoz-camera\t0.7.0\t0.6.1\n",
                )
                .unwrap(),
            ),
        };
        assert!(!t.is_core("kompoz") && t.chooses_core("kompoz") && t.is_core("kompoz-runtime"));
        assert_eq!(t.core_of_umbrella(&req("0.8"), None), Some(v("0.6.1")));
        assert_eq!(t.core_of_umbrella(&req("0.7"), Some(&v("0.6.0"))), Some(v("0.6.0")));
        assert_eq!(t.core_of_umbrella(&req("0.6"), None), Some(v("0.6.0")));
        assert_eq!(t.core_of_umbrella(&req("0.9"), None), None);
        assert_eq!(t.umbrella_for(&v("0.6.0")), Some(v("0.7.0")));
        assert_eq!(t.umbrella_for(&v("0.6.1")), Some(v("0.8.0")));
        assert_eq!(t.umbrella_for(&v("0.5.0")), None);

        // (the registry's sources: the umbrella whose set is of the core's version, not the one named by it)
        let root = std::env::temp_dir().join(format!("kompoz-compat-beside-{}", std::process::id()));
        let set = |core: &str| format!("kompoz-set 2\nset\t0.0.0\ncore\t{core}\n");
        for (dir, core) in [("kompoz-0.7.0", "0.6.0"), ("kompoz-0.8.0", "0.6.1"), ("kompoz-0.6.1", "0.6.0")] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(root.join(dir).join(SET_FILE), set(core)).unwrap();
        }
        std::fs::create_dir_all(root.join("kompoz-runtime-0.6.0")).unwrap();
        let found = beside(&root.join("kompoz-runtime-0.6.0"), "0.6.0");
        let found_newer = beside(&root.join("kompoz-runtime-0.6.0"), "0.6.1");
        let none = beside(&root.join("kompoz-runtime-0.6.0"), "0.5.0");
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(found, Some(root.join("kompoz-0.7.0")));
        assert_eq!(found_newer, Some(root.join("kompoz-0.8.0")));
        assert_eq!(none, None);
    }

    #[test]
    fn a_requirement_is_checked_as_written() {
        let t = tested_fixture();
        // (a version it takes was tested with the core: nothing to say)
        assert_eq!(declared("kompoz-camera", &req("0.3"), &v("0.3.0"), &t), None);
        assert_eq!(declared("kompoz-media", &req("0.3.2"), &v("0.4.0"), &t), None);
        // (what the matrix doesn't have: a third-party library, a newer release)
        assert_eq!(declared("kompoz-maps", &req("1"), &v("0.3.0"), &t), None);
        assert_eq!(declared("kompoz-camera", &req("0.9"), &v("0.3.0"), &t), None);
        assert_eq!(declared("kompoz-camera", &req("0.4"), &v("0.3.0"), &Tested::default()), None);
        // (the set's version: the cores it declares; the words are the resolved graph's)
        let newer = declared("kompoz-camera", &req("0.4"), &v("0.3.0"), &t).unwrap();
        assert_eq!(newer.package, "kompoz-camera 0.4.0");
        assert_eq!(newer.what, "works with KompozR's core 0.4.0, the app's is 0.3.0");
        assert!(
            newer.fix.starts_with("use kompoz-camera 0.3.1, the newest one tested with core 0.3.0"),
            "{}",
            newer.fix
        );
        assert!(newer.fix.ends_with("or a core it takes (0.4.0)"), "{}", newer.fix);
        // (another version: the cores it was tested with)
        let older = declared("kompoz-camera", &req("0.3"), &v("0.4.0"), &t).unwrap();
        assert_eq!(older.package, "kompoz-camera 0.3.1");
        assert_eq!(older.what, "was tested with KompozR's core 0.3.0, the app's is 0.4.0");
        assert!(
            older.fix.starts_with("use kompoz-camera 0.4.0, the newest one tested with core 0.4.0"),
            "{}",
            older.fix
        );
        assert!(older.fix.ends_with("or a core it takes (0.3.0)"), "{}", older.fix);
        assert_eq!(
            older.kind,
            Kind::OtherCore {
                krate: "kompoz-camera".into(),
                version: v("0.3.1"),
                wants: None,
                core: v("0.4.0"),
                newest: Some(v("0.4.0")),
                cores: vec![v("0.3.0")],
            }
        );
        // (no version for the core)
        let none = declared("kompoz-old", &req("0.2"), &v("0.4.0"), &t).unwrap();
        assert_eq!(
            none.fix,
            "no version of kompoz-old was tested with core 0.4.0: use a core it takes, 0.2.0 — KompozR's core and \
             libraries together (`kompoz` and its libraries: `cargo update -p kompoz`) — or wait for a kompoz-old \
             for core 0.4.0"
        );
    }

    #[test]
    fn a_manifests_lines_in_the_graph() {
        let m = metadata(
            "/r",
            &[
                ("app", "0.1.0", "null", &[("kompoz", "^0.3"), ("maps", "1"), ("kompoz-camera", ">=0.3, <0.5")]),
                ("kompoz", "0.3.0", CORE, &[("kompoz-runtime", "0.3")]),
                ("kompoz-runtime", "0.3.0", CORE, &[]),
                ("maps", "1.0.0", r#"{"kompoz":{"part":"library","core":"0.3"}}"#, &[("kompoz-video", "0.4")]),
                ("kompoz-video", "0.4.0", r#"{"kompoz":{"part":"library","core":"0.4"}}"#, &[]),
                ("kompoz-camera", "0.4.0", r#"{"kompoz":{"part":"library","core":"0.4"}}"#, &[]),
            ],
        );
        let g = Graph::new(m);
        let app = Path::new("/r/app-0.1.0/Cargo.toml");
        assert_eq!(g.report.problems.len(), 2);
        assert_eq!(g.brought_by(app, "kompoz-camera", &v("0.4.0")), ["kompoz-camera"]);
        assert_eq!(g.brought_by(app, "kompoz-video", &v("0.4.0")), ["maps"]);
        assert_eq!(g.brought_by(app, "kompoz-runtime", &v("0.3.0")), ["kompoz"]);
        assert!(g.brought_by(app, "kompoz-video", &v("0.5.0")).is_empty());
        // (the workspace's root, no package's manifest: what a member depends on directly)
        assert_eq!(g.brought_by(Path::new("/r/Cargo.toml"), "kompoz-camera", &v("0.4.0")), ["kompoz-camera"]);
        assert!(g.requirements(app, "kompoz")[0].same(&req("0.3")));
        assert!(!g.requirements(app, "kompoz-camera")[0].same(&req("0.4")));
        assert!(g.requirements(Path::new("/r/Cargo.toml"), "maps")[0].same(&req("^1")));
        assert!(g.requirements(app, "serde").is_empty());
        assert!(g.from_registry("kompoz-camera", &v("0.4.0")) && !g.from_registry("kompoz-camera", &v("0.1.0")));
        assert!(g.is_core("kompoz") && !g.is_core("maps") && !g.is_core("kompoz-video"));
        assert_eq!(g.workspace_root(), Some(PathBuf::from("/r")));
    }
}
