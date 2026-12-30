//! (stage 20, the user's decision of 2026-12-30) `cargo xtask versions --propose [--base <tag>] [--write]`: the
//! versions of the next release, from what changed since the last one (`--base`, by default the newest `v*` tag
//! HEAD has: its tree's tested set, `kompoz-set.txt`, has every package's version then). Only what changed gets a
//! new version, by semantic versioning; what didn't keeps its own.
//!
//! The packages are released as units, each with one version (Compose's way): the core (`crates/core/*` but the
//! umbrella, the workspace's version), each library of `crates/core/kompoz/libraries.txt` (its crates), each crate of
//! `crates/libs/*` that is in no library, the tool (`editors/kompoz-lsp`), and the umbrella `kompoz` (the set: its
//! version the set's number, the release's tag). A unit's step:
//!
//! - **changed** (a patch at least): a file of one of its crates changed since the base — the crate's folder, which
//!   has its Android module, its web JavaScript and its generated files (the API index's fragments, compiled shaders,
//!   …); a file another package's folder holds that the crate reads (`#[path]`, `include_str!`, … : `cargo xtask
//!   affected`'s rule); not its `tests/`, `benches/` and `examples/` (not what a user gets), nor the umbrella's
//!   `kompoz-set.txt` and `compat-matrix.txt` (the set's, which this writes). A key the crate inherits from the
//!   root's `[workspace.package]` or `[workspace.dependencies]` changed too (`rust-version` raised: a breaking step,
//!   CONTRIBUTING's MSRV promise);
//! - **minor** where one of its crates has public paths the base hadn't, **major** where one has breaks: `cargo xtask
//!   api`'s and `cargo xtask semver`'s comparison of the public API with the base (the same documentation, kept under
//!   `target/api/`), every break counted (acknowledged in `xtask/api-breaks.txt` or not, and a path deprecated in the
//!   base and removed: the breaking step the deprecation announced); a path deprecated since the base is a **minor**
//!   step (its removal is a later release's);
//! - a unit with a normal or build dependency on a unit that takes the breaking step takes it too (a dependency
//!   whose types are in its API: its users built with the older one may not build); a dependency on the core is the
//!   exception, said by the last rule;
//! - the umbrella takes the largest step any unit takes (it re-exports them, and its set changes): a library's break
//!   is a breaking `kompoz`, never a breaking core; the core moves only by its own changes;
//! - a library or the tool whose `core` requirement doesn't take the core's proposed version gets a patch at least,
//!   its `core` the new one (as `--set core` writes it). One core is in an app's graph (`links`): an app on the
//!   older core keeps the library's older version, Cargo's resolver choosing it.
//!
//! The step is Cargo's (as the compat module and the api check read versions): from 1.0, major `x+1.0.0`, minor
//! `x.y+1.0`, patch `x.y.z+1`; before 1.0 the breaking step is `0.y+1.0` and both compatible ones `0.y.z+1`; in 0.0.z
//! every step is `0.0.z+1`. A unit whose version was set since the base keeps it where it is at least the proposal.
//! `--write` applies the table through `--set` (the core first: the `core` requirements that don't take it are
//! written), then writes everything as `cargo xtask versions` does. The table ends with how many units take each
//! step.

use super::{Pkg, SET, packages, set_version, write_all};
use crate::affected::{self, Workspace};
use kompoz_api_index::compat::{Part, Set, UMBRELLA, Version, VersionReq};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

/// A step of a version, from the smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Patch,
    Minor,
    Major,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Step::Patch => "patch",
            Step::Minor => "minor",
            Step::Major => "major",
        }
    }
}

/// `v` after `step`, as Cargo reads compatibility (the leftmost non-zero part is the breaking one).
pub fn bump(v: &Version, step: Step) -> Version {
    match (v.major, v.minor, step) {
        (0, 0, _) => Version::new(0, 0, v.patch + 1),
        (0, m, Step::Major) => Version::new(0, m + 1, 0),
        (0, m, _) => Version::new(0, m, v.patch + 1),
        (x, _, Step::Major) => Version::new(x + 1, 0, 0),
        (x, m, Step::Minor) => Version::new(x, m + 1, 0),
        (x, m, Step::Patch) => Version::new(x, m, v.patch + 1),
    }
}

/// A unit released with one version, as the proposal reads it.
#[derive(Clone, Debug)]
pub struct Unit {
    /// `core`, a library's name, a crate's (what `--set` takes).
    pub name: String,
    pub part: Part,
    pub crates: Vec<String>,
    /// Its version in the base's set (`None`: new since the base).
    pub base: Option<Version>,
    pub current: Version,
    /// A library's and the tool's `core` requirement.
    pub core_req: Option<VersionReq>,
    /// The units its crates' normal and build dependencies are of (not itself).
    pub deps: BTreeSet<String>,
    /// Its own steps, each with why: its files, the API, the workspace's keys.
    pub own: Vec<(Step, String)>,
}

/// A unit's line of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub name: String,
    pub part: Part,
    pub base: Option<Version>,
    pub current: Version,
    pub step: Option<Step>,
    /// The version proposed (the current one where nothing changed, or where it was set to as much already).
    pub version: Version,
    pub why: Vec<String>,
    /// A library's or the tool's `core` requirement to write (it doesn't take the proposed core).
    pub core_req: Option<Version>,
}

/// The proposal for `units` (the core's named `core`).
pub fn propose(units: &[Unit]) -> Vec<Proposal> {
    let mut step: BTreeMap<String, Step> = BTreeMap::new();
    let mut why: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut core_req: BTreeMap<String, Version> = BTreeMap::new();
    // (a unit's step raised to `s` at least, said why; whether it was raised)
    fn lift(
        step: &mut BTreeMap<String, Step>,
        why: &mut BTreeMap<String, Vec<String>>,
        name: &str,
        s: Step,
        reason: String,
    ) -> bool {
        let reasons = why.entry(name.to_string()).or_default();
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
        if step.get(name).is_some_and(|c| *c >= s) {
            return false;
        }
        step.insert(name.to_string(), s);
        true
    }
    for u in units {
        for (s, reason) in &u.own {
            lift(&mut step, &mut why, &u.name, *s, reason.clone());
        }
    }
    let core = units.iter().find(|u| u.name == "core");
    // (to a fixed point: each rule only raises a step; the umbrella's, which nothing depends on, after it)
    loop {
        let mut changed = false;
        for u in units.iter().filter(|u| u.part != Part::Umbrella) {
            for d in u.deps.iter().filter(|d| *d != "core" || u.part == Part::Core) {
                if step.get(d) == Some(&Step::Major) && step.get(&u.name) != Some(&Step::Major) {
                    let reason = format!("it depends on {d}, which takes a breaking version");
                    changed |= lift(&mut step, &mut why, &u.name, Step::Major, reason);
                }
            }
        }
        let Some(core) = core else { break };
        if let Some(s) = step.get("core").copied() {
            let next = next_version(core, s);
            for u in units.iter().filter(|u| matches!(u.part, Part::Library | Part::Tool)) {
                if let Some(req) = &u.core_req
                    && !req.matches(&next)
                    && core_req.get(&u.name) != Some(&next)
                {
                    core_req.insert(u.name.clone(), next.clone());
                    let reason = format!("its core `{req}` doesn't take the core's {next}: `{next}`");
                    lift(&mut step, &mut why, &u.name, Step::Patch, reason);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    // (the umbrella: the largest step of the set's units, said with the units that take it)
    for u in units.iter().filter(|u| u.part == Part::Umbrella) {
        let others: Vec<(&String, Step)> = units
            .iter()
            .filter(|o| o.part != Part::Umbrella && o.base.is_some())
            .filter_map(|o| Some((&o.name, *step.get(&o.name)?)))
            .collect();
        let Some(largest) = others.iter().map(|(_, s)| *s).max() else { continue };
        let at: Vec<&str> = others.iter().filter(|(_, s)| *s == largest).map(|(n, _)| n.as_str()).collect();
        let named = match at.len() {
            n if n > 3 => format!("{} and {} more", at[..3].join(", "), n - 3),
            _ => at.join(", "),
        };
        let reason =
            format!("the set: {named} {} a {} step", if at.len() == 1 { "takes" } else { "take" }, largest.name());
        lift(&mut step, &mut why, &u.name, largest, reason);
    }
    units
        .iter()
        .map(|u| {
            let s = step.get(&u.name).copied().filter(|_| u.base.is_some());
            let mut reasons = why.get(&u.name).cloned().unwrap_or_default();
            if u.base.is_none() {
                reasons.insert(0, "new since the base: its first release".to_string());
            }
            Proposal {
                name: u.name.clone(),
                part: u.part,
                base: u.base.clone(),
                current: u.current.clone(),
                step: s,
                version: s.map_or(u.current.clone(), |s| next_version(u, s)),
                why: reasons,
                core_req: core_req.get(&u.name).cloned(),
            }
        })
        .collect()
}

/// A unit's version after `step` from its base's: the version it has where that is as much already.
fn next_version(u: &Unit, step: Step) -> Version {
    let next = u.base.as_ref().map_or(u.current.clone(), |b| bump(b, step));
    if u.current > next { u.current.clone() } else { next }
}

/// The table printed.
pub fn table(base: &str, proposals: &[Proposal]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "versions --propose: against {base}");
    let w = proposals.iter().map(|p| p.name.len()).max().unwrap_or(4).max(4);
    let _ = writeln!(out, "  {:<w$}  {:<7}  {:<8}  {:<5}  {:<8}  why", "unit", "part", base, "step", "proposed");
    for p in proposals {
        let was = p.base.as_ref().map_or("-".to_string(), |v| v.to_string());
        let step = p.step.map_or("-", Step::name);
        let mut why = if p.why.is_empty() { "unchanged".to_string() } else { p.why.join("; ") };
        if p.base.as_ref().is_some_and(|b| *b != p.current) {
            let _ = write!(why, " (now {})", p.current);
        }
        let _ = writeln!(
            out,
            "  {:<w$}  {:<7}  {:<8}  {:<5}  {:<8}  {why}",
            p.name,
            p.part.as_str(),
            was,
            step,
            p.version.to_string()
        );
    }
    let count = |s: Option<Step>| proposals.iter().filter(|p| p.base.is_some() && p.step == s).count();
    let new = proposals.iter().filter(|p| p.base.is_none()).count();
    let _ = writeln!(
        out,
        "{} major, {} minor, {} patch, {} unchanged{}",
        count(Some(Step::Major)),
        count(Some(Step::Minor)),
        count(Some(Step::Patch)),
        count(None),
        if new > 0 { format!(", {new} new") } else { String::new() }
    );
    let n = proposals.iter().filter(|p| p.version != p.current).count();
    let _ = writeln!(out, "{n} to set (`--write` sets them)");
    out
}

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let mut base = None;
    let mut write = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--base" => base = Some(it.next().ok_or("versions --propose: --base <tag>")?.to_string()),
            "--write" => write = true,
            other => return Err(format!("versions --propose: unknown argument {other} (--base <tag>, --write)")),
        }
    }
    let base = match base {
        Some(b) => b,
        None => newest_release(root)?,
    };
    let units = units(root, &base)?;
    let proposals = propose(&units);
    print!("{}", table(&base, &proposals));
    if !write {
        return Ok(());
    }
    let mut order: Vec<&Proposal> = proposals.iter().filter(|p| p.version != p.current).collect();
    // (the core first: `--set core` writes the `core` requirements that don't take it)
    order.sort_by_key(|p| p.part != Part::Core);
    for p in order {
        set_version(root, &p.name, &p.version.to_string())?;
    }
    write_all(root, false)
}

/// The newest `v*` tag (by version) HEAD has.
fn newest_release(root: &Path) -> Result<String, String> {
    let out = Command::new("git")
        .args(["tag", "--merged", "HEAD", "--list", "v*", "--sort=-v:refname"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .find(|t| !t.is_empty())
        .map(String::from)
        .ok_or_else(|| "versions --propose: HEAD has no release (a v* tag): `git fetch --tags`, or --base <tag>".into())
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git").args(args).current_dir(root).output().map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The units of the workspace with their steps against `base`.
fn units(root: &Path, base: &str) -> Result<Vec<Unit>, String> {
    let pkgs = packages(root)?;
    let table = crate::libraries::table(root)?;
    let set = Set::parse(&git(root, &["show", &format!("{base}:{SET}")])?)
        .map_err(|e| format!("versions --propose: {base}'s {SET}: {e}"))?;
    let framework: Vec<&Pkg> = pkgs.iter().filter(|p| p.framework()).collect();
    let unit_of = |p: &Pkg| -> String {
        match p.part {
            Some(Part::Core) => "core".to_string(),
            Some(Part::Umbrella) => UMBRELLA.to_string(),
            _ => table
                .library_of(&p.name.replace('-', "_"))
                .map(|l| l.name.clone())
                .filter(|l| l != "core")
                .unwrap_or_else(|| p.name.clone()),
        }
    };
    let unit_by_crate: BTreeMap<&str, String> = framework.iter().map(|p| (p.name.as_str(), unit_of(p))).collect();

    // (the files changed since the base, by crate)
    let ws = Workspace::read(root)?;
    let files = affected::changed_files(root, base)?;
    let cross = affected::cross_reads(root, &ws);
    let mut touched: BTreeMap<String, usize> = BTreeMap::new();
    for file in files.iter().filter(|f| *f != SET && *f != super::MATRIX) {
        let mut owners = BTreeSet::new();
        if let Some(i) = ws.owner(file) {
            let pkg = &ws.packages[i];
            let rest = file.strip_prefix(&pkg.dir).unwrap_or(file).trim_start_matches('/');
            if !["tests/", "benches/", "examples/"].iter().any(|d| rest.starts_with(d)) {
                owners.insert(pkg.name.clone());
            }
        }
        for (target, reader) in &cross {
            if file == target || file.strip_prefix(target.as_str()).is_some_and(|r| r.starts_with('/')) {
                owners.insert(reader.clone());
            }
        }
        for o in owners {
            *touched.entry(o).or_default() += 1;
        }
    }
    let inherited = if files.iter().any(|f| f == "Cargo.toml") {
        let old = git(root, &["show", &format!("{base}:Cargo.toml")])?;
        let new = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| format!("Cargo.toml: {e}"))?;
        workspace_changes(&old, &new)
    } else {
        Vec::new()
    };

    // (the public API against the base, where anything changed)
    let api = if touched.keys().any(|c| unit_by_crate.contains_key(c.as_str())) || !inherited.is_empty() {
        crate::api::changes(root, base)?
    } else {
        crate::api::Changes::default()
    };

    let mut units: BTreeMap<String, Unit> = BTreeMap::new();
    for p in &framework {
        let name = unit_of(p);
        let u = units.entry(name.clone()).or_insert_with(|| Unit {
            name: name.clone(),
            part: p.part.expect("framework"),
            crates: Vec::new(),
            base: None,
            current: Version::new(0, 0, 0),
            core_req: None,
            deps: BTreeSet::new(),
            own: Vec::new(),
        });
        u.crates.push(p.name.clone());
        let current = Version::parse(&p.version)?;
        if current > u.current {
            u.current = current;
        }
        let was = if p.part == Some(Part::Core) {
            set.core.clone().filter(|_| set.krate(&p.name).is_some())
        } else {
            set.krate(&p.name).map(|c| c.version.clone())
        };
        if let Some(was) = was
            && u.base.as_ref().is_none_or(|b| was > *b)
        {
            u.base = Some(was);
        }
        if let Some(req) = &p.core {
            u.core_req = Some(VersionReq::parse(req)?);
        }
        for d in &p.deps {
            if let Some(du) = unit_by_crate.get(d.as_str())
                && *du != name
            {
                u.deps.insert(du.clone());
            }
        }
        if let Some(n) = touched.get(&p.name) {
            u.own.push((Step::Patch, format!("{}: {n} files changed", p.name)));
        }
        let manifest = fs::read_to_string(&p.manifest).map_err(|e| format!("{}: {e}", p.manifest.display()))?;
        for (key, old, new) in &inherited {
            if inherits(&manifest, key) {
                let s = if key == "package.rust-version" { Step::Major } else { Step::Patch };
                u.own.push((s, format!("{}: the workspace's {key} {old} → {new}", p.name)));
            }
        }
        if let Some(n) = api.breaks.get(&p.name) {
            let of_deprecated = match api.deprecated_broken.get(&p.name) {
                Some(d) if d == n => format!(" (each deprecated in {base}: removed as announced)"),
                Some(d) => format!(" ({d} of them deprecated in {base}: removed as announced)"),
                None => String::new(),
            };
            u.own.push((Step::Major, format!("{}: {n} breaks of its API{of_deprecated}", p.name)));
        }
        if let Some(n) = api.added.get(&p.name) {
            u.own.push((Step::Minor, format!("{}: {n} new public paths", p.name)));
        }
        if let Some(n) = api.deprecated.get(&p.name) {
            u.own.push((Step::Minor, format!("{}: {n} public paths deprecated (removed in a later release)", p.name)));
        }
    }
    Ok(units.into_values().collect())
}

/// The keys of the root manifest's `[workspace.package]` (`package.<key>`, its `version` left out: the core's own)
/// and `[workspace.dependencies]` (`dependencies.<name>`) whose value differs from `old` to `new`: (key, old, new).
pub fn workspace_changes(old: &str, new: &str) -> Vec<(String, String, String)> {
    let read = |text: &str| {
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        let mut table = None;
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with('[') {
                table = match t {
                    "[workspace.package]" => Some("package"),
                    "[workspace.dependencies]" => Some("dependencies"),
                    _ => None,
                };
                continue;
            }
            let (Some(table), Some((k, v))) = (table, t.split_once('=')) else { continue };
            let k = k.trim().trim_matches('"');
            if t.starts_with('#') || (table == "package" && k == "version") {
                continue;
            }
            out.insert(format!("{table}.{k}"), v.trim().to_string());
        }
        out
    };
    let (o, n) = (read(old), read(new));
    let keys: BTreeSet<&String> = o.keys().chain(n.keys()).collect();
    keys.into_iter()
        .filter(|k| o.get(*k) != n.get(*k))
        .map(|k| {
            let v = |m: &BTreeMap<String, String>| m.get(k).cloned().unwrap_or_else(|| "(none)".to_string());
            (k.clone(), v(&o), v(&n))
        })
        .collect()
}

/// Whether a manifest inherits the workspace's `key` (`package.<key>`: `<key>.workspace = true` in `[package]`;
/// `dependencies.<name>`: a normal or build dependency `<name>.workspace = true` or `<name> = { workspace = true …`).
pub fn inherits(manifest: &str, key: &str) -> bool {
    let (table, name) = key.split_once('.').unwrap_or(("", key));
    let mut current = String::new();
    for line in manifest.lines() {
        let t = line.trim();
        if let Some(h) = t.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            current = h.trim().to_string();
            continue;
        }
        let here = match table {
            "package" => current == "package",
            _ => {
                let c = current.rsplit_once("'.").map_or(current.as_str(), |(_, rest)| rest);
                let c = c.strip_prefix("target.").map_or(c, |r| r.rsplit('.').next().unwrap_or(r));
                c == "dependencies" || c == "build-dependencies"
            }
        };
        if !here {
            continue;
        }
        let squeezed: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        if squeezed.starts_with(&format!("{name}.workspace=true"))
            || (squeezed.starts_with(&format!("{name}={{")) && squeezed.contains("workspace=true"))
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn unit(name: &str, part: Part, base: &str, deps: &[&str], own: &[Step]) -> Unit {
        Unit {
            name: name.into(),
            part,
            crates: vec![format!("kompoz-{name}")],
            base: Some(v(base)),
            current: v(base),
            core_req: (part != Part::Core).then(|| VersionReq::parse("0.6.0").unwrap()),
            deps: deps.iter().map(|d| d.to_string()).collect(),
            own: own.iter().map(|s| (*s, format!("{} change", s.name()))).collect(),
        }
    }

    fn lines(p: &[Proposal]) -> Vec<String> {
        p.iter()
            .map(|p| format!("{} {} {} {:?}", p.name, p.step.map_or("-", Step::name), p.version, p.core_req))
            .collect()
    }

    #[test]
    fn steps_are_cargos() {
        assert_eq!(bump(&v("0.6.0"), Step::Major), v("0.7.0"));
        assert_eq!(bump(&v("0.6.3"), Step::Minor), v("0.6.4"));
        assert_eq!(bump(&v("0.6.3"), Step::Patch), v("0.6.4"));
        assert_eq!(bump(&v("0.0.3"), Step::Major), v("0.0.4"));
        assert_eq!(bump(&v("1.2.3"), Step::Major), v("2.0.0"));
        assert_eq!(bump(&v("1.2.3"), Step::Minor), v("1.3.0"));
        assert_eq!(bump(&v("1.2.3"), Step::Patch), v("1.2.4"));
    }

    fn umbrella(deps: &[&str]) -> Unit {
        let mut u = unit(UMBRELLA, Part::Umbrella, "0.6.0", deps, &[]);
        u.core_req = None;
        u
    }

    #[test]
    fn only_what_changed_gets_a_version() {
        let units = [
            unit("core", Part::Core, "0.6.0", &[], &[]),
            unit("media", Part::Library, "0.6.0", &["core"], &[Step::Patch, Step::Minor]),
            unit("qr", Part::Library, "0.6.0", &["core"], &[]),
            umbrella(&["core", "media", "qr"]),
        ];
        let p = propose(&units);
        assert_eq!(
            lines(&p),
            ["core - 0.6.0 None", "media minor 0.6.1 None", "qr - 0.6.0 None", "kompoz minor 0.6.1 None"],
            "an addition is 0.x's compatible step; the core keeps its version, the umbrella (the set) moves"
        );
        assert_eq!(p[3].why, ["the set: media takes a minor step"]);
        let nothing = [
            unit("core", Part::Core, "0.6.0", &[], &[]),
            unit("qr", Part::Library, "0.6.0", &[], &[]),
            umbrella(&["core", "qr"]),
        ];
        assert_eq!(lines(&propose(&nothing)), ["core - 0.6.0 None", "qr - 0.6.0 None", "kompoz - 0.6.0 None"]);
    }

    #[test]
    fn a_librarys_break_moves_it_its_dependents_and_the_umbrella_only() {
        let units = [
            unit("core", Part::Core, "0.6.0", &[], &[]),
            unit("media", Part::Library, "0.6.0", &["core"], &[Step::Major]),
            unit("markdown", Part::Library, "0.6.2", &["core", "media"], &[]),
            unit("qr", Part::Library, "0.6.0", &["core"], &[]),
            umbrella(&["core", "media", "qr", "markdown"]),
        ];
        let p = propose(&units);
        assert_eq!(
            lines(&p),
            [
                "core - 0.6.0 None",
                "media major 0.7.0 None",
                "markdown major 0.7.0 None",
                "qr - 0.6.0 None",
                "kompoz major 0.7.0 None",
            ]
        );
        assert_eq!(p[4].why, ["the set: media, markdown take a major step"]);
        let t = table("v0.6.0", &p);
        assert!(t.contains("\n3 major, 0 minor, 0 patch, 2 unchanged\n"), "{t}");
    }

    #[test]
    fn the_cores_break_reaches_the_core_requirements() {
        let units = [
            unit("core", Part::Core, "0.6.0", &[], &[Step::Major]),
            unit("media", Part::Library, "0.6.0", &["core"], &[]),
            unit("qr", Part::Library, "0.6.0", &["core"], &[]),
            umbrella(&["core", "media", "qr"]),
        ];
        let next = "Some(Version { major: 0, minor: 7, patch: 0, pre: [] })";
        assert_eq!(
            lines(&propose(&units)),
            [
                "core major 0.7.0 None".to_string(),
                format!("media patch 0.6.1 {next}"),
                format!("qr patch 0.6.1 {next}"),
                "kompoz major 0.7.0 None".to_string(),
            ]
        );
    }

    #[test]
    fn a_version_set_already_is_kept_where_it_is_enough() {
        let mut media = unit("media", Part::Library, "0.6.0", &["core"], &[Step::Major]);
        media.current = v("0.8.0");
        let mut qr = unit("qr", Part::Library, "0.6.0", &["core"], &[Step::Major]);
        qr.current = v("0.6.1");
        let mut lsp = unit("kompoz-lsp", Part::Tool, "0.1.0", &["core"], &[]);
        lsp.base = None;
        let p = propose(&[unit("core", Part::Core, "0.6.0", &[], &[Step::Patch]), media, qr, lsp]);
        assert_eq!(
            lines(&p),
            ["core patch 0.6.1 None", "media major 0.8.0 None", "qr major 0.7.0 None", "kompoz-lsp - 0.1.0 None"]
        );
        assert_eq!(p[3].why[0], "new since the base: its first release");
        let t = table("v0.6.0", &p);
        assert!(t.contains("media       library  0.6.0     major  0.8.0     major change (now 0.8.0)"), "{t}");
        assert!(t.ends_with("2 major, 0 minor, 1 patch, 0 unchanged, 1 new\n2 to set (`--write` sets them)\n"), "{t}");
    }

    #[test]
    fn the_workspaces_keys_are_compared_and_inherited() {
        let old = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.6.0\"\nrust-version = \"1.95\"\nlicense = \"Apache-2.0\"\n\n[workspace.dependencies]\nsyn = { version = \"3\" }\nquote = \"1\"\n";
        let new = "[workspace]\nmembers = [\"x\"]\n\n[workspace.package]\nversion = \"0.7.0\"\nrust-version = \"1.96\"\nlicense = \"Apache-2.0\"\n\n[workspace.dependencies]\nsyn = { version = \"3.1\" }\nquote = \"1\"\n";
        assert_eq!(
            workspace_changes(old, new),
            [
                (
                    "dependencies.syn".to_string(),
                    "{ version = \"3\" }".to_string(),
                    "{ version = \"3.1\" }".to_string()
                ),
                ("package.rust-version".to_string(), "\"1.95\"".to_string(), "\"1.96\"".to_string()),
            ]
        );
        let manifest = "[package]\nname = \"a\"\nrust-version.workspace = true\n\n[dependencies]\nsyn = { workspace = true, features = [\"full\"] }\n\n[dev-dependencies]\nquote.workspace = true\n\n[target.'cfg(unix)'.build-dependencies]\nproc-macro2.workspace = true\n";
        assert!(inherits(manifest, "package.rust-version"));
        assert!(!inherits(manifest, "package.license"));
        assert!(inherits(manifest, "dependencies.syn"));
        assert!(!inherits(manifest, "dependencies.quote"), "a dev-dependency isn't published");
        assert!(inherits(manifest, "dependencies.proc-macro2"));
    }
}
