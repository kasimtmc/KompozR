//! Which index fragments a crate sees: those of the packages it depends on.
//!
//! The macros and the Kotlin front end run inside rustc, for one crate at a time (cargo's `CARGO_MANIFEST_DIR`
//! names its package). The packages it depends on are cargo's resolve of its workspace: `cargo metadata
//! --all-features` (every optional dependency counted: a crate a feature leaves out is told apart where rustc
//! compiles the use, see the umbrella's library markers), from the package its normal and dev-dependencies, from
//! those their normal dependencies, transitively. Each of them that has a `kompoz-index/` directory has fragments.
//!
//! `cargo metadata` runs offline (the macros never reach the network), and it needs the manifest of every package
//! of `Cargo.lock`, every platform's: where cargo has downloaded only what one target builds (a CI runner, an app
//! built for one platform), it fails, and so may `--filter-platform` (the target compiled for). The resolve is then
//! read from `Cargo.lock` itself (its packages, their sources and dependencies): the path packages are found by
//! `cargo metadata --no-deps` (the workspace's members, their dependencies' kinds and paths, followed into the
//! workspaces those paths are in, and the root manifest's `[patch]` paths), a registry package in cargo's home
//! (`registry/src/*/<name>-<version>`), a git package in its checkout (`git/checkouts/*/<revision>`), its
//! dependencies' kinds from its manifest. A package not downloaded isn't built for this target: it is left out,
//! with what only it depends on. Where there is no `Cargo.lock` either, the workspace's own packages are found
//! (`--no-deps`), every one of them counted. A build without cargo names the packages itself: [`PATH_VAR`], the
//! directories of the packages whose fragments to read.
//!
//! The resolve is kept between the processes of a build (each rustc asks once) in the system's temporary directory,
//! one file per workspace (by its root: the nearest directory, the package's own first, whose manifest has a
//! `[workspace]`), used while `Cargo.lock`, the manifests of the workspace's path packages and cargo's configuration
//! files (`.cargo/config.toml` above the package and in cargo's home, whose `[patch]` can name another checkout of the
//! same version: stage 20) are as they were (their times and sizes; a file not there still not there), and, for a
//! resolve read from `Cargo.lock`, while nothing more is downloaded (the times of
//! cargo's `registry/src` and `git/checkouts` directories); and only for a package of it (another workspace's
//! package below this one, a test's, has its own resolve).
//!
//! Two views: what a crate depends on ([`current`]: the Kotlin front end's, whose names of a library not depended
//! on say which library they need), and every package of the resolve ([`current_graph`]: the macros', whose
//! rewriting of a method call they can't tell the receiver of goes by the names of the whole graph's methods, as a
//! library compiled before the packages using it must agree with them).

use crate::{DIR, escape, json, unescape};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

/// The environment variable that names the packages whose fragments to read (their directories, as `PATH` lists
/// them), instead of cargo's resolve: for a build without cargo, and tools.
pub const PATH_VAR: &str = "KOMPOZ_INDEX_PATH";

/// A package with index fragments.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Found {
    /// Its name, as its manifest says.
    pub package: String,
    /// Its directory (its manifest's).
    pub dir: PathBuf,
}

impl Found {
    /// The path of its fragment `name` ([`crate::KOTLIN`], [`crate::MACROS`], [`crate::UMBRELLA`]), if it has one.
    pub fn fragment(&self, name: &str) -> Option<PathBuf> {
        let p = self.dir.join(DIR).join(name);
        p.is_file().then_some(p)
    }
}

/// The packages with fragments the crate cargo is compiling sees (found once per process): [`PATH_VAR`]'s, else
/// those of the package in `CARGO_MANIFEST_DIR` ([`for_package`]).
pub fn current() -> Result<&'static [Found], &'static str> {
    static FOUND: OnceLock<Result<Vec<Found>, String>> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        if let Some(found) = explicit() {
            return Ok(found);
        }
        match std::env::var_os("CARGO_MANIFEST_DIR") {
            Some(dir) => for_package(Path::new(&dir)),
            None => Err(format!("no CARGO_MANIFEST_DIR (not built by cargo): name the packages in {PATH_VAR}")),
        }
    });
    match found {
        Ok(f) => Ok(f),
        Err(e) => Err(e),
    }
}

/// The packages [`PATH_VAR`] names, those of them with fragments; none when it isn't set.
pub fn explicit() -> Option<Vec<Found>> {
    let list = std::env::var_os(PATH_VAR)?;
    let mut found: Vec<Found> = std::env::split_paths(&list)
        .filter(|d| d.join(DIR).is_dir())
        .map(|dir| Found { package: package_name(&dir), dir })
        .collect();
    found.sort();
    found.dedup();
    Some(found)
}

/// Every package with fragments under `root` (its directory and the ones below, three levels deep; not `target`,
/// hidden ones): a workspace's own, for its tools and tests.
pub fn in_tree(root: &Path) -> Vec<Found> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<Found>) {
        if dir.join("Cargo.toml").is_file() && dir.join(DIR).is_dir() {
            out.push(Found { package: package_name(dir), dir: dir.to_path_buf() });
        }
        if depth == 0 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else { return };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .filter(|p| {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                !name.starts_with('.') && name != "target" && name != DIR && name != "node_modules"
            })
            .collect();
        dirs.sort();
        for d in dirs {
            walk(&d, depth - 1, out);
        }
    }
    let mut out = Vec::new();
    walk(root, 3, &mut out);
    out
}

/// The packages with fragments the package in `dir` depends on (itself included), from cargo's resolve of its
/// workspace.
pub fn for_package(dir: &Path) -> Result<Vec<Found>, String> {
    let graph = Graph::load(dir)?;
    Ok(graph.closure(dir))
}

/// Every package with fragments of cargo's resolve of the workspace of the package in `dir`.
pub fn in_graph(dir: &Path) -> Result<Vec<Found>, String> {
    let graph = Graph::load(dir)?;
    let mut found: Vec<Found> = graph
        .packages
        .iter()
        .filter(|p| p.dir.join(DIR).is_dir())
        .map(|p| Found { package: p.name.clone(), dir: p.dir.clone() })
        .collect();
    found.sort();
    Ok(found)
}

/// Every package with fragments of the resolve the crate cargo is compiling is in (found once per process):
/// [`PATH_VAR`]'s, else that of the package in `CARGO_MANIFEST_DIR` ([`in_graph`]).
pub fn current_graph() -> Result<&'static [Found], &'static str> {
    static FOUND: OnceLock<Result<Vec<Found>, String>> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        if let Some(found) = explicit() {
            return Ok(found);
        }
        match std::env::var_os("CARGO_MANIFEST_DIR") {
            Some(dir) => in_graph(Path::new(&dir)),
            None => Err(format!("no CARGO_MANIFEST_DIR (not built by cargo): name the packages in {PATH_VAR}")),
        }
    });
    match found {
        Ok(f) => Ok(f),
        Err(e) => Err(e),
    }
}

/// A package's name from its manifest (`[package] name = "…"`), else its directory's.
fn package_name(dir: &Path) -> String {
    let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    package_field(&manifest, "name")
        .unwrap_or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// A string of a manifest's `[package]` table (`name`, `version`); none where it isn't one (`version.workspace`).
fn package_field(manifest: &str, key: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some((k, value)) = line.split_once('=')
            && k.trim() == key
        {
            return string_value(value);
        }
    }
    None
}

/// A TOML string value's text (`"…"` or `'…'`, a comment after it), none if it isn't one.
fn string_value(value: &str) -> Option<String> {
    let value = value.trim_start();
    let q = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let end = value[1..].find(q)?;
    Some(value[1..1 + end].to_string())
}

/// What follows the first dotted segment of a TOML key or table name (`target.'cfg(…)'.dependencies` →
/// `.dependencies`), and the segment, unquoted.
fn segment(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    match s.chars().next()? {
        q @ ('"' | '\'') => {
            let end = s[1..].find(q)? + 1;
            Some((s[1..end].to_string(), s[end + 1..].trim_start()))
        }
        _ => {
            let end = s.find(['.', '=', ' ', '\t']).unwrap_or(s.len());
            Some((s[..end].to_string(), s[end..].trim_start()))
        }
    }
}

/// A table header's name (`[target.'cfg(windows)'.dependencies]` → `target.'cfg(windows)'.dependencies`); none for a
/// line that isn't one, or an array of tables (`[[bin]]`).
fn header(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('[')?;
    if inner.starts_with('[') {
        return None;
    }
    Some(inner[..inner.rfind(']')?].trim())
}

/// A key's value in an inline table (`{ package = "x", … }`'s `package`).
fn inline_value(value: &str, key: &str) -> Option<String> {
    let mut rest = value;
    while let Some(at) = rest.find(key) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + key.len()..].trim_start();
        if matches!(before, Some('{' | ',' | ' ' | '\t'))
            && let Some(v) = after.strip_prefix('=')
        {
            return string_value(v);
        }
        rest = &rest[at + key.len()..];
    }
    None
}

/// The packages a manifest depends on and how (their kinds, every platform's; a renamed one by its package's name):
/// a registry's normalized manifest, a git checkout's, one cargo can't read as a workspace's.
fn manifest_deps(manifest: &str) -> Vec<(String, u8)> {
    // (the table a line is in: a dependencies table of a kind, or one dependency's table)
    let mut table: Option<(u8, Option<String>)> = None;
    // (key, kind, package)
    let mut deps: Vec<(String, u8, String)> = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            table = header(line).and_then(dependency_table);
            if let Some((kind, Some(key))) = &table
                && !deps.iter().any(|(k, d, _)| k == key && d == kind)
            {
                deps.push((key.clone(), *kind, key.clone()));
            }
            continue;
        }
        let Some((kind, one)) = &table else { continue };
        let Some((key, rest)) = segment(line) else { continue };
        if key.is_empty() || key.starts_with('#') {
            continue;
        }
        match one {
            // (`[dependencies.foo]`: its `package = "…"`)
            Some(dep) => {
                if key == "package"
                    && let Some(value) = rest.strip_prefix('=').and_then(string_value)
                    && let Some(d) = deps.iter_mut().find(|(k, d, _)| k == dep && d == kind)
                {
                    d.2 = value;
                }
            }
            // (`foo = …`, `foo = { package = "…" }`, `foo.package = "…"`, `foo.workspace = true`)
            None => {
                let package = if let Some(dotted) = rest.strip_prefix('.') {
                    segment(dotted)
                        .filter(|(k, _)| k == "package")
                        .and_then(|(_, v)| v.strip_prefix('=').and_then(string_value))
                } else if let Some(value) = rest.strip_prefix('=') {
                    inline_value(value, "package")
                } else {
                    continue;
                };
                match deps.iter_mut().find(|(k, d, _)| *k == key && d == kind) {
                    Some(d) => {
                        if let Some(p) = package {
                            d.2 = p;
                        }
                    }
                    None => deps.push((key.clone(), *kind, package.unwrap_or(key))),
                }
            }
        }
    }
    let mut out: Vec<(String, u8)> = Vec::new();
    for (_, kind, package) in deps {
        match out.iter_mut().find(|(p, _)| *p == package) {
            Some(o) => o.1 |= kind,
            None => out.push((package, kind)),
        }
    }
    out
}

/// A dependencies table's kind (`dependencies`, `dev-dependencies`, `build-dependencies`, a `target.<platform>.`
/// one's), and the dependency it is the table of (`dependencies.foo`).
fn dependency_table(name: &str) -> Option<(u8, Option<String>)> {
    let mut rest = name;
    if let Some(r) = rest.strip_prefix("target.") {
        rest = segment(r)?.1.strip_prefix('.')?;
    }
    let (table, after) = segment(rest)?;
    let kind = match table.as_str() {
        "dependencies" => NORMAL,
        "dev-dependencies" | "dev_dependencies" => DEV,
        "build-dependencies" | "build_dependencies" => BUILD,
        _ => return None,
    };
    let one = match after.strip_prefix('.') {
        Some(key) => Some(segment(key)?.0),
        None if after.is_empty() => None,
        None => return None,
    };
    Some((kind, one))
}

/// The paths of a workspace root's manifest's `[patch.<source>]` tables (relative to it, as written).
fn patch_paths(manifest: &str) -> Vec<String> {
    // (in a `[patch.x]` table; in one patch's `[patch.x.foo]`)
    let mut table: Option<bool> = None;
    let mut out = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            table = header(line)
                .and_then(|h| h.strip_prefix("patch."))
                .and_then(segment)
                .map(|(_, after)| after.starts_with('.'));
            continue;
        }
        let Some(one) = table else { continue };
        let Some((key, rest)) = segment(line) else { continue };
        let Some(value) = rest.strip_prefix('=') else { continue };
        let path =
            if one { (key == "path").then(|| string_value(value)).flatten() } else { inline_value(value, "path") };
        out.extend(path);
    }
    out
}

/// The kinds of a dependency.
const NORMAL: u8 = 1;
const DEV: u8 = 2;
const BUILD: u8 = 4;

/// Cargo's resolve, as much of it as the closure needs.
#[derive(Debug, Default, PartialEq)]
struct Graph {
    packages: Vec<Package>,
    /// Without dependencies (`--no-deps`): every package counts.
    all: bool,
    /// The workspace's root, canonical.
    root: PathBuf,
}

#[derive(Debug, PartialEq)]
struct Package {
    name: String,
    /// Its directory, canonical.
    dir: PathBuf,
    /// Its dependencies: (their place in [`Graph::packages`], their kinds).
    deps: Vec<(usize, u8)>,
}

/// A file's time and size, what a cached resolve was made from.
#[derive(Debug, PartialEq)]
struct Stamp {
    path: PathBuf,
    nanos: u128,
    len: u64,
}

impl Stamp {
    fn of(path: &Path) -> Option<Stamp> {
        let m = fs::metadata(path).ok()?;
        let nanos = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
        Some(Stamp { path: path.to_path_buf(), nanos, len: m.len() })
    }

    /// (stage 20) A file's stamp, or that it isn't there ([`ABSENT`]): current while it still isn't.
    fn of_maybe(path: &Path) -> Stamp {
        Stamp::of(path).unwrap_or(Stamp { path: path.to_path_buf(), nanos: 0, len: ABSENT })
    }

    fn current(&self) -> bool {
        match Stamp::of(&self.path) {
            Some(s) => s.nanos == self.nanos && s.len == self.len,
            None => self.len == ABSENT,
        }
    }
}

/// The length of a [`Stamp`] of a file that isn't there (no file is that long).
const ABSENT: u64 = u64::MAX;

/// (stage 20) The stamps of cargo's configuration files the package in `dir` is built with (`.cargo/config.toml` and
/// `.cargo/config` in `dir` and every directory above it, and in cargo's `home`), there or not: a `[patch]` there
/// changes the packages built (a path to another checkout of the same version) without changing `Cargo.lock` or a
/// manifest, and a resolve kept from before it would name the old checkout's fragments.
fn config_stamps(dir: &Path, home: Option<&Path>) -> Vec<Stamp> {
    let dirs = dir.ancestors().map(|d| d.join(".cargo")).chain(home.map(Path::to_path_buf));
    dirs.flat_map(|d| [d.join("config.toml"), d.join("config")]).map(|p| Stamp::of_maybe(&p)).collect()
}

/// (stage 20: 3, cargo's configuration files stamped, those not there too)
const CACHE_HEADER: &str = "kompoz-api-index-graph 3";

impl Graph {
    fn load(dir: &Path) -> Result<Graph, String> {
        let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let cache = cache_path(&workspace_root(&canonical).join("Cargo.lock"));
        if let Ok(text) = fs::read_to_string(&cache)
            && let Some((stamps, graph)) = Graph::read(&text)
            && !stamps.is_empty()
            && stamps.iter().all(Stamp::current)
            && graph.serves(&canonical)
        {
            return Ok(graph);
        }
        let home = cargo_home();
        let (graph, mut stamps) = Graph::resolve(dir, home.as_deref())?;
        if !graph.all {
            stamps.extend(config_stamps(&canonical, home.as_deref()));
            graph.write(&stamps, &cache);
        }
        Ok(graph)
    }

    /// Cargo's resolve of the workspace of the package in `dir` (`cargo metadata`, else `Cargo.lock`'s, else its
    /// own packages: see the module's documentation), and what it was made from.
    fn resolve(dir: &Path, home: Option<&Path>) -> Result<(Graph, Vec<Stamp>), String> {
        let e = match metadata(dir, home) {
            Ok(found) => return Ok(found),
            Err(e) => e,
        };
        let e = match from_lock(dir, home) {
            Ok(found) => return Ok(found),
            Err(e2) => format!("{e}; {e2}"),
        };
        no_deps(dir, home).map(|g| (g, Vec::new())).map_err(|e3| format!("{e}; {e3}"))
    }

    /// Whether this is the resolve the package in `dir` (canonical) is in: one of its packages, or its root.
    fn serves(&self, dir: &Path) -> bool {
        self.root == dir || self.packages.iter().any(|p| p.dir == dir)
    }

    /// The packages with fragments the package in `dir` depends on, itself included; every one when it isn't
    /// one of them, or the graph has no dependencies.
    fn closure(&self, dir: &Path) -> Vec<Found> {
        let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let root = self.packages.iter().position(|p| p.dir == dir);
        let mut seen = BTreeSet::new();
        match root {
            Some(root) if !self.all => {
                let mut stack = vec![(root, true)];
                while let Some((at, is_root)) = stack.pop() {
                    if !seen.insert(at) {
                        continue;
                    }
                    for &(dep, kinds) in &self.packages[at].deps {
                        let follow = if is_root { kinds & (NORMAL | DEV) != 0 } else { kinds & NORMAL != 0 };
                        if follow {
                            stack.push((dep, false));
                        }
                    }
                }
            }
            _ => seen.extend(0..self.packages.len()),
        }
        let mut found: Vec<Found> = seen
            .into_iter()
            .map(|i| &self.packages[i])
            .filter(|p| p.dir.join(DIR).is_dir())
            .map(|p| Found { package: p.name.clone(), dir: p.dir.clone() })
            .collect();
        found.sort();
        found
    }

    fn read(text: &str) -> Option<(Vec<Stamp>, Graph)> {
        let mut lines = text.lines();
        if lines.next()? != CACHE_HEADER {
            return None;
        }
        let mut stamps = Vec::new();
        let mut graph = Graph::default();
        for line in lines {
            let f: Vec<&str> = line.split('\t').collect();
            match f[..] {
                ["root", dir] => graph.root = PathBuf::from(unescape(dir).as_ref()),
                ["stamp", path, nanos, len] => stamps.push(Stamp {
                    path: PathBuf::from(unescape(path).as_ref()),
                    nanos: nanos.parse().ok()?,
                    len: len.parse().ok()?,
                }),
                ["package", name, dir, deps] => {
                    let mut list = Vec::new();
                    for d in deps.split(',').filter(|d| !d.is_empty()) {
                        let (i, k) = d.split_once(':')?;
                        list.push((i.parse().ok()?, k.parse().ok()?));
                    }
                    graph.packages.push(Package {
                        name: unescape(name).into_owned(),
                        dir: PathBuf::from(unescape(dir).as_ref()),
                        deps: list,
                    });
                }
                _ => return None,
            }
        }
        graph.packages.iter().flat_map(|p| &p.deps).all(|(i, _)| *i < graph.packages.len()).then_some((stamps, graph))
    }

    fn render(&self, stamps: &[Stamp]) -> String {
        let mut out = format!("{CACHE_HEADER}\nroot\t{}\n", escape(&self.root.to_string_lossy()));
        for s in stamps {
            out.push_str(&format!("stamp\t{}\t{}\t{}\n", escape(&s.path.to_string_lossy()), s.nanos, s.len));
        }
        for p in &self.packages {
            let deps: Vec<String> = p.deps.iter().map(|(i, k)| format!("{i}:{k}")).collect();
            out.push_str(&format!(
                "package\t{}\t{}\t{}\n",
                escape(&p.name),
                escape(&p.dir.to_string_lossy()),
                deps.join(",")
            ));
        }
        out
    }

    /// Written for the next process (atomically: another may be writing it too); a failure only costs the next
    /// process the resolve.
    fn write(&self, stamps: &[Stamp], path: &Path) {
        let Some(parent) = path.parent() else { return };
        let _ = fs::create_dir_all(parent);
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        if fs::write(&tmp, self.render(stamps)).is_ok() && fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

/// Where the resolve of the workspace of `lock` is kept: the temporary directory, by the lock file's path.
fn cache_path(lock: &Path) -> PathBuf {
    // (FNV-1a of the path)
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in lock.to_string_lossy().bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    std::env::temp_dir().join("kompoz-api-index").join(format!("{h:016x}.txt"))
}

/// The workspace root of the package in `dir`, as cargo finds it: the nearest directory, `dir` first, whose manifest
/// has a `[workspace]`; else `dir`.
fn workspace_root(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|d| {
            fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|m| {
                m.lines().filter_map(|l| header(l.trim())).any(|h| h == "workspace" || h.starts_with("workspace."))
            })
        })
        .unwrap_or(dir)
        .to_path_buf()
}

/// Cargo's home: `CARGO_HOME`, else `.cargo` in the user's home.
fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".cargo")))
}

fn cargo(home: Option<&Path>) -> Command {
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    if let Some(home) = home {
        cmd.env("CARGO_HOME", home);
    }
    cmd
}

/// `cargo metadata --format-version 1 --offline` of `manifest`, with `args`, read.
fn cargo_metadata(manifest: &Path, args: &[&str], home: Option<&Path>) -> Result<json::Value, String> {
    cargo_metadata_in(None, manifest, args, home)
}

/// [`cargo_metadata`] run in `dir` (cargo reads its configuration from the directory it runs in, not from the
/// manifest's: a tool that isn't run in the package's folder, as an editor's language server isn't).
fn cargo_metadata_in(
    dir: Option<&Path>,
    manifest: &Path,
    args: &[&str],
    home: Option<&Path>,
) -> Result<json::Value, String> {
    let what = format!("cargo metadata {}", args.join(" "));
    let mut cargo = cargo(home);
    if let Some(dir) = dir {
        cargo.current_dir(dir);
    }
    let out = cargo
        .args(["metadata", "--format-version", "1", "--offline"])
        .args(args)
        .arg("--manifest-path")
        .arg(manifest)
        .output()
        .map_err(|e| format!("{}: {e}", what.trim_end()))?;
    if !out.status.success() {
        return Err(format!("{}: {}", what.trim_end(), String::from_utf8_lossy(&out.stderr).trim()));
    }
    json::parse(&String::from_utf8_lossy(&out.stdout))
}

/// The target rustc compiles for when it isn't the host: its `--target` (the macros run in rustc's process).
fn rustc_target() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == "--target")?;
    args.get(at + 1).cloned().or_else(|| args.iter().find_map(|a| a.strip_prefix("--target=").map(str::to_string)))
}

fn host() -> Option<String> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = Command::new(rustc).arg("-vV").output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix("host: ").map(str::to_string))
}

fn canonical(dir: &Path) -> PathBuf {
    fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

/// A dependency's kinds in `cargo metadata`'s `dependencies` (its `kind`: none for a normal one).
fn json_kind(dep: &json::Value) -> u8 {
    match dep.get("kind").and_then(json::Value::as_str) {
        Some("dev") => DEV,
        Some("build") => BUILD,
        _ => NORMAL,
    }
}

/// `cargo metadata` of the package in `dir`, offline: every feature, every platform (else, where a platform's
/// dependencies aren't downloaded, the one compiled for).
fn metadata(dir: &Path, home: Option<&Path>) -> Result<(Graph, Vec<Stamp>), String> {
    let manifest = dir.join("Cargo.toml");
    let v = match cargo_metadata(&manifest, &["--all-features"], home) {
        Ok(v) => v,
        Err(e) => match rustc_target().or_else(host) {
            Some(target) => cargo_metadata(&manifest, &["--all-features", "--filter-platform", &target], home)
                .map_err(|e2| format!("{e}; {e2}"))?,
            None => return Err(e),
        },
    };
    let packages = v.get("packages").map(json::Value::items).unwrap_or_default();
    let mut ids = Vec::new();
    let mut graph = Graph::default();
    let mut stamps = Vec::new();
    if let Some(root) = v.get("workspace_root").and_then(json::Value::as_str) {
        stamps.extend(Stamp::of(&Path::new(root).join("Cargo.lock")));
        stamps.extend(Stamp::of(&Path::new(root).join("Cargo.toml")));
        graph.root = canonical(Path::new(root));
    }
    for p in packages {
        let (Some(id), Some(name), Some(manifest)) = (
            p.get("id").and_then(json::Value::as_str),
            p.get("name").and_then(json::Value::as_str),
            p.get("manifest_path").and_then(json::Value::as_str),
        ) else {
            continue;
        };
        let manifest = Path::new(manifest);
        // (a path package's manifest can change; a registry's or a git checkout's can't)
        if p.get("source").is_none_or(|s| *s == json::Value::Null) {
            stamps.extend(Stamp::of(manifest));
        }
        ids.push(id.to_string());
        graph.packages.push(Package {
            name: name.to_string(),
            dir: canonical(manifest.parent().unwrap_or(manifest)),
            deps: Vec::new(),
        });
    }
    let nodes = v.get("resolve").and_then(|r| r.get("nodes")).map(json::Value::items).unwrap_or_default();
    for node in nodes {
        let Some(at) = node.get("id").and_then(json::Value::as_str).and_then(|id| ids.iter().position(|i| i == id))
        else {
            continue;
        };
        let mut deps = Vec::new();
        for d in node.get("deps").map(json::Value::items).unwrap_or_default() {
            let Some(to) = d.get("pkg").and_then(json::Value::as_str).and_then(|id| ids.iter().position(|i| i == id))
            else {
                continue;
            };
            let kinds =
                d.get("dep_kinds").map(json::Value::items).unwrap_or_default().iter().fold(0, |k, d| k | json_kind(d));
            deps.push((to, if kinds == 0 { NORMAL } else { kinds }));
        }
        graph.packages[at].deps = deps;
    }
    Ok((graph, stamps))
}

/// A package of `Cargo.lock`.
#[derive(Debug, Default, PartialEq)]
struct Locked {
    name: String,
    version: String,
    /// `registry+…`, `sparse+…`, `git+…#<revision>`; none for a path package.
    source: Option<String>,
    /// Its dependencies, as the lock file names them: `name`, `name version`, `name version (source)`.
    deps: Vec<String>,
}

/// The packages of a `Cargo.lock` (any of its versions).
fn parse_lock(text: &str) -> Vec<Locked> {
    fn strings(text: &str, out: &mut Vec<String>) {
        let mut rest = text;
        while let Some(start) = rest.find('"') {
            let Some(len) = rest[start + 1..].find('"') else { break };
            out.push(rest[start + 1..start + 1 + len].to_string());
            rest = &rest[start + len + 2..];
        }
    }
    let mut out = Vec::new();
    let mut current: Option<Locked> = None;
    let mut in_deps = false;
    for line in text.lines().map(str::trim) {
        if in_deps {
            let (items, end) = match line.find(']') {
                Some(at) => (&line[..at], true),
                None => (line, false),
            };
            if let Some(p) = current.as_mut() {
                strings(items, &mut p.deps);
            }
            in_deps = !end;
            continue;
        }
        if line.starts_with('[') {
            out.extend(current.take());
            if line == "[[package]]" {
                current = Some(Locked::default());
            }
            continue;
        }
        let Some(p) = current.as_mut() else { continue };
        let Some((key, value)) = line.split_once('=') else { continue };
        match key.trim() {
            "name" => p.name = string_value(value).unwrap_or_default(),
            "version" => p.version = string_value(value).unwrap_or_default(),
            "source" => p.source = string_value(value),
            "dependencies" => {
                let (items, end) = match value.find(']') {
                    Some(at) => (&value[..at], true),
                    None => (value, false),
                };
                strings(items, &mut p.deps);
                in_deps = !end;
            }
            _ => {}
        }
    }
    out.extend(current);
    out.retain(|p| !p.name.is_empty());
    out
}

/// The package of `lock` a dependency string names (`name`, `name version`, `name version (source)`).
fn locked_dep(lock: &[Locked], dep: &str) -> Option<usize> {
    let (spec, source) = match dep.split_once(" (") {
        Some((spec, source)) => (spec, Some(source.strip_suffix(')').unwrap_or(source))),
        None => (dep, None),
    };
    let mut parts = spec.split_whitespace();
    let name = parts.next()?;
    let version = parts.next();
    let named = |p: &&Locked| p.name == name && version.is_none_or(|v| p.version == v);
    lock.iter()
        .position(|p| named(&p) && source.is_none_or(|s| p.source.as_deref() == Some(s)))
        .or_else(|| lock.iter().position(|p| named(&p)))
}

/// A path package: a workspace's member, or a path dependency or patch of one.
#[derive(Debug)]
struct PathPackage {
    name: String,
    /// Its version; none where its manifest doesn't say (inherited from a workspace cargo couldn't read).
    version: Option<String>,
    /// Its directory, canonical.
    dir: PathBuf,
    /// What it depends on: (package, kinds).
    deps: Vec<(String, u8)>,
}

/// The path packages of the workspace of the package in `dir` (`cargo metadata --no-deps`, which needs no other
/// package's manifest), with the path packages theirs depend on and the root manifest patches with, in whichever
/// workspace those are; and the workspace's root.
fn path_packages(dir: &Path, home: Option<&Path>) -> Result<(PathBuf, Vec<PathPackage>), String> {
    let first = cargo_metadata(&dir.join("Cargo.toml"), &["--no-deps"], home)?;
    let root = first.get("workspace_root").and_then(json::Value::as_str).map(Path::new).unwrap_or(dir).to_path_buf();
    let mut known: Vec<PathPackage> = Vec::new();
    let mut queue: Vec<PathBuf> = Vec::new();
    let add = |v: &json::Value, known: &mut Vec<PathPackage>, queue: &mut Vec<PathBuf>| {
        for p in v.get("packages").map(json::Value::items).unwrap_or_default() {
            let (Some(name), Some(manifest)) =
                (p.get("name").and_then(json::Value::as_str), p.get("manifest_path").and_then(json::Value::as_str))
            else {
                continue;
            };
            let dir = canonical(Path::new(manifest).parent().unwrap_or(Path::new(manifest)));
            if known.iter().any(|k| k.dir == dir) {
                continue;
            }
            let mut deps: Vec<(String, u8)> = Vec::new();
            for d in p.get("dependencies").map(json::Value::items).unwrap_or_default() {
                let Some(dep) = d.get("name").and_then(json::Value::as_str) else { continue };
                let kind = json_kind(d);
                match deps.iter_mut().find(|(n, _)| n == dep) {
                    Some(e) => e.1 |= kind,
                    None => deps.push((dep.to_string(), kind)),
                }
                if let Some(path) = d.get("path").and_then(json::Value::as_str) {
                    queue.push(PathBuf::from(path));
                }
            }
            let version = p.get("version").and_then(json::Value::as_str).map(str::to_string);
            known.push(PathPackage { name: name.to_string(), version, dir, deps });
        }
    };
    add(&first, &mut known, &mut queue);
    let patches = fs::read_to_string(root.join("Cargo.toml")).map(|m| patch_paths(&m)).unwrap_or_default();
    queue.extend(patches.into_iter().map(|p| root.join(p)));
    let mut tried = BTreeSet::new();
    while let Some(dir) = queue.pop() {
        let dir = canonical(&dir);
        if known.iter().any(|k| k.dir == dir) || !tried.insert(dir.clone()) {
            continue;
        }
        match cargo_metadata(&dir.join("Cargo.toml"), &["--no-deps"], home) {
            Ok(v) => add(&v, &mut known, &mut queue),
            // (a package cargo can't read as its workspace's: its manifest's name, version, dependencies)
            Err(_) => {
                let Ok(manifest) = fs::read_to_string(dir.join("Cargo.toml")) else { continue };
                let Some(name) = package_field(&manifest, "name") else { continue };
                let version = package_field(&manifest, "version");
                known.push(PathPackage { name, version, deps: manifest_deps(&manifest), dir });
            }
        }
    }
    Ok((root, known))
}

/// Where a registry or git package of the lock file is in cargo's home, if it is downloaded.
fn downloaded(home: &Path, p: &Locked) -> Option<PathBuf> {
    let source = p.source.as_deref()?;
    let subdirs = |dir: &Path| -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
            .map(|entries| entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
            .unwrap_or_default();
        dirs.sort();
        dirs
    };
    if source.starts_with("registry+") || source.starts_with("sparse+") {
        let leaf = format!("{}-{}", p.name, p.version);
        return subdirs(&home.join("registry").join("src"))
            .into_iter()
            .map(|index| index.join(&leaf))
            .find(|d| d.join("Cargo.toml").is_file());
    }
    let revision = source.strip_prefix("git+")?.rsplit_once('#')?.1;
    for repo in subdirs(&home.join("git").join("checkouts")) {
        for checkout in subdirs(&repo) {
            let short = checkout.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if short.len() >= 7 && revision.starts_with(short) {
                // (the package's directory in the repository: breadth first, not deeper than four)
                let mut level = vec![checkout];
                for _ in 0..5 {
                    if let Some(found) = level.iter().find(|d| {
                        fs::read_to_string(d.join("Cargo.toml"))
                            .is_ok_and(|m| package_field(&m, "name").as_deref() == Some(p.name.as_str()))
                    }) {
                        return Some(found.clone());
                    }
                    level = level
                        .iter()
                        .flat_map(|d| subdirs(d))
                        .filter(|d| {
                            let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
                            !name.starts_with('.') && name != "target"
                        })
                        .collect();
                }
            }
        }
    }
    None
}

/// The resolve of the workspace of the package in `dir` read from its `Cargo.lock`, where `cargo metadata` can't
/// run offline: every package of the lock file that is here (a path package, a downloaded one), with its
/// dependencies of the lock file that are here, their kinds from `cargo metadata --no-deps` or the manifest.
fn from_lock(dir: &Path, home: Option<&Path>) -> Result<(Graph, Vec<Stamp>), String> {
    let (root, paths) = path_packages(dir, home)?;
    let lock_path = root.join("Cargo.lock");
    let lock = parse_lock(&fs::read_to_string(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?);
    let mut stamps: Vec<Stamp> = Vec::new();
    stamps.extend(Stamp::of(&lock_path));
    stamps.extend(Stamp::of(&root.join("Cargo.toml")));
    stamps.extend(paths.iter().filter_map(|p| Stamp::of(&p.dir.join("Cargo.toml"))));
    // (what is downloaded: a download changes these directories' times)
    if let Some(home) = home {
        for (parent, dir) in [("registry", "src"), ("git", "checkouts")] {
            let top = home.join(parent).join(dir);
            match fs::read_dir(&top) {
                Ok(entries) => {
                    stamps.extend(Stamp::of(&top));
                    let mut subdirs: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
                    subdirs.sort();
                    stamps.extend(subdirs.iter().filter(|d| d.is_dir()).filter_map(|d| Stamp::of(d)));
                }
                Err(_) => stamps.extend(Stamp::of(&home.join(parent))),
            }
        }
    }
    let mut graph = Graph { root: canonical(&root), ..Graph::default() };
    // (each locked package's place in the graph, and what it depends on how; none where it isn't here)
    let mut at: Vec<Option<usize>> = Vec::new();
    let mut kinds: Vec<Vec<(String, u8)>> = Vec::new();
    for p in &lock {
        let found = match &p.source {
            None => paths
                .iter()
                .find(|k| k.name == p.name && k.version.as_deref().is_none_or(|v| v == p.version))
                .map(|k| (k.dir.clone(), k.deps.clone())),
            Some(_) => home.and_then(|home| downloaded(home, p)).map(|d| {
                let deps = fs::read_to_string(d.join("Cargo.toml")).map(|m| manifest_deps(&m)).unwrap_or_default();
                (canonical(&d), deps)
            }),
        };
        match found {
            Some((dir, deps)) => {
                at.push(Some(graph.packages.len()));
                kinds.push(deps);
                graph.packages.push(Package { name: p.name.clone(), dir, deps: Vec::new() });
            }
            None => at.push(None),
        }
    }
    for (i, p) in lock.iter().enumerate() {
        let Some(from) = at[i] else { continue };
        let mut deps: Vec<(usize, u8)> = Vec::new();
        for d in &p.deps {
            let Some(to) = locked_dep(&lock, d).and_then(|j| at[j].map(|to| (to, &lock[j].name))) else { continue };
            let (to, name) = to;
            // (a dependency its manifest doesn't name, as far as it was read: a normal one)
            let kind = kinds[from].iter().find(|(n, _)| n == name).map_or(NORMAL, |(_, k)| *k);
            match deps.iter_mut().find(|(t, _)| *t == to) {
                Some(e) => e.1 |= kind,
                None => deps.push((to, kind)),
            }
        }
        graph.packages[from].deps = deps;
    }
    Ok((graph, stamps))
}

/// A package of a workspace's `Cargo.lock`, and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    /// Its directory, where it is here (a path package's; a registry's or a git one's that cargo has downloaded).
    pub dir: Option<PathBuf>,
}

/// The packages named `names` of the `Cargo.lock` of the workspace of the package in `dir`, as the lock file has
/// them — whether or not it is still what cargo would resolve —, each with its directory where it is here. Nothing
/// is resolved, downloaded or written: for what must be told of an app whose graph cargo can't resolve offline (the
/// language server's compatibility warnings, [`crate::compat::graph::load`]).
pub fn locked(dir: &Path, names: &[&str]) -> Result<Vec<LockedPackage>, String> {
    let dir = canonical(dir);
    let home = cargo_home();
    let lock_path = workspace_root(&dir).join("Cargo.lock");
    let lock = parse_lock(&fs::read_to_string(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?);
    let wanted: Vec<&Locked> = lock.iter().filter(|p| names.contains(&p.name.as_str())).collect();
    // (the path packages only where one is wanted: finding them runs `cargo metadata --no-deps`)
    let paths = match wanted.iter().any(|p| p.source.is_none()) {
        true => path_packages(&dir, home.as_deref()).map(|(_, paths)| paths).unwrap_or_default(),
        false => Vec::new(),
    };
    Ok(wanted
        .into_iter()
        .map(|p| LockedPackage {
            name: p.name.clone(),
            version: p.version.clone(),
            dir: match &p.source {
                None => paths
                    .iter()
                    .find(|k| k.name == p.name && k.version.as_deref().is_none_or(|v| v == p.version))
                    .map(|k| k.dir.clone()),
                Some(_) => home.as_deref().and_then(|home| downloaded(home, p)).map(|d| canonical(&d)),
            },
        })
        .collect())
}

/// `cargo metadata --format-version 1 --offline --locked` of `manifest`: cargo's resolve of its workspace as its
/// `Cargo.lock` has it, read without the network and without writing anything (a lock file that isn't there, or
/// isn't what the manifests ask any longer, is an error: cargo's, as it says it). Cargo runs in the manifest's
/// folder, with the configuration the package is built with (its source replacements, its registries).
pub fn locked_metadata(manifest: &Path) -> Result<json::Value, String> {
    cargo_metadata_in(manifest.parent().filter(|d| d.is_dir()), manifest, &["--locked"], cargo_home().as_deref())
}

/// The workspace's own packages (`cargo metadata --no-deps`), without their dependencies: every one counts.
fn no_deps(dir: &Path, home: Option<&Path>) -> Result<Graph, String> {
    let v = cargo_metadata(&dir.join("Cargo.toml"), &["--no-deps"], home)?;
    let mut graph = Graph { all: true, ..Graph::default() };
    if let Some(root) = v.get("workspace_root").and_then(json::Value::as_str) {
        graph.root = canonical(Path::new(root));
    }
    for p in v.get("packages").map(json::Value::items).unwrap_or_default() {
        let (Some(name), Some(manifest)) =
            (p.get("name").and_then(json::Value::as_str), p.get("manifest_path").and_then(json::Value::as_str))
        else {
            continue;
        };
        let dir = canonical(Path::new(manifest).parent().unwrap_or(Path::new(manifest)));
        graph.packages.push(Package { name: name.to_string(), dir, deps: Vec::new() });
    }
    Ok(graph)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kompoz-api-index-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn package(dir: &Path, name: &str, fragments: bool) -> PathBuf {
        let p = dir.join(name);
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("Cargo.toml"), format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n")).unwrap();
        if fragments {
            fs::create_dir_all(p.join(DIR)).unwrap();
            fs::write(p.join(DIR).join(crate::KOTLIN), "kompoz-kotlin-index 1\n").unwrap();
        }
        fs::canonicalize(p).unwrap()
    }

    #[test]
    fn the_closure_follows_normal_and_the_roots_dev_dependencies() {
        let d = tree("closure");
        let app = package(&d, "app", true);
        let lib = package(&d, "lib", true);
        let deep = package(&d, "deep", true);
        let devonly = package(&d, "devonly", true);
        let devofdep = package(&d, "devofdep", true);
        let build = package(&d, "build", true);
        let plain = package(&d, "plain", false);
        let unrelated = package(&d, "unrelated", true);
        let pkg =
            |name: &str, dir: &PathBuf, deps: Vec<(usize, u8)>| Package { name: name.into(), dir: dir.clone(), deps };
        let graph = Graph {
            packages: vec![
                pkg("app", &app, vec![(1, NORMAL), (3, DEV), (5, BUILD), (6, NORMAL)]),
                pkg("lib", &lib, vec![(2, NORMAL), (4, DEV)]),
                pkg("deep", &deep, vec![]),
                pkg("devonly", &devonly, vec![]),
                pkg("devofdep", &devofdep, vec![]),
                pkg("build", &build, vec![]),
                pkg("plain", &plain, vec![]),
                pkg("unrelated", &unrelated, vec![]),
            ],
            all: false,
            root: d.clone(),
        };
        let names: Vec<String> = graph.closure(&app).into_iter().map(|f| f.package).collect();
        assert_eq!(names, ["app", "deep", "devonly", "lib"]);
        // (a directory that isn't a package of the graph: every package with fragments)
        assert_eq!(graph.closure(&d).len(), 7);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_cache_reads_back_and_goes_stale() {
        let d = tree("cache");
        let a = package(&d, "a", true);
        let lock = d.join("Cargo.lock");
        fs::write(&lock, "# lock\n").unwrap();
        let graph = Graph {
            packages: vec![Package { name: "a\tb".into(), dir: a.clone(), deps: vec![(0, DEV)] }],
            all: false,
            root: d.clone(),
        };
        let stamps = vec![Stamp::of(&lock).unwrap()];
        let path = d.join("cache.txt");
        graph.write(&stamps, &path);
        let (read_stamps, read) = Graph::read(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((&read_stamps, &read), (&stamps, &graph));
        assert!(read_stamps.iter().all(Stamp::current));
        fs::write(&lock, "# lock, changed\n").unwrap();
        assert!(!read_stamps.iter().all(Stamp::current));
        assert!(Graph::read("something else\n").is_none());
        let _ = fs::remove_dir_all(&d);
    }

    /// (stage 20, Konrul's) A `[patch]` of `.cargo/config.toml` moved to another checkout of the same version changes
    /// neither `Cargo.lock` nor a manifest: the kept resolve goes stale by the configuration's stamp, one made before
    /// the file was there too.
    #[test]
    fn the_cache_goes_stale_with_cargos_configuration() {
        let d = tree("config");
        let app = package(&d, "app", true);
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        let before = config_stamps(&app, Some(&home));
        assert!(before.iter().any(|s| s.path == app.join(".cargo/config.toml") && s.len == ABSENT));
        assert!(before.iter().any(|s| s.path == home.join("config.toml")));
        assert!(before.iter().all(Stamp::current));
        // (written after: stale)
        fs::create_dir_all(d.join(".cargo")).unwrap();
        let config = d.join(".cargo/config.toml");
        fs::write(&config, "[patch.\"https://example.org/x\"]\nx = { path = \"/one\" }\n").unwrap();
        assert!(!before.iter().all(Stamp::current));
        // (changed: stale)
        let with = config_stamps(&app, Some(&home));
        assert!(with.iter().all(Stamp::current));
        fs::write(&config, "[patch.\"https://example.org/x\"]\nx = { path = \"/another\" }\n").unwrap();
        assert!(!with.iter().all(Stamp::current));
        // (kept and read back as they were)
        let graph = Graph { packages: Vec::new(), all: false, root: d.clone() };
        let path = d.join("cache.txt");
        graph.write(&before, &path);
        let (read, _) = Graph::read(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(read, before);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tree_and_the_explicit_list() {
        let d = tree("tree");
        package(&d.join("crates"), "one", true);
        package(&d.join("crates"), "two", false);
        package(&d.join("target"), "built", true);
        let names: Vec<String> = in_tree(&d).into_iter().map(|f| f.package).collect();
        assert_eq!(names, ["one"]);
        let found = in_tree(&d).remove(0);
        assert!(found.fragment(crate::KOTLIN).is_some() && found.fragment(crate::MACROS).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    /// The workspace's own resolve: kompoz-api-index is a package of it, its closure itself only (no dependency of
    /// it ships fragments).
    #[test]
    fn this_workspace() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let graph = Graph::load(dir).unwrap();
        assert!(graph.packages.iter().any(|p| p.name == "kompoz-api-index"));
        let found = graph.closure(dir);
        assert!(found.iter().all(|f| f.package == "kompoz-api-index"), "{found:?}");
    }

    const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

    #[test]
    fn a_lock_file() {
        let text = format!(
            "# This file is automatically @generated by Cargo.\nversion = 4\n\n[[package]]\nname = \"app\"\n\
             version = \"0.1.0\"\ndependencies = [\n \"bar 1.0.0\",\n \"bar 2.0.0\",\n \"lib\",\n]\n\n[[package]]\n\
             name = \"bar\"\nversion = \"1.0.0\"\nsource = \"{CRATES_IO}\"\nchecksum = \"00\"\n\n[[package]]\n\
             name = \"bar\"\nversion = \"2.0.0\"\nsource = \"{CRATES_IO}\"\ndependencies = [\"baz\"]\n\n\
             [[package]]\nname = \"lib\"\nversion = \"0.2.0\"\n\n[metadata]\n\"checksum x\" = \"00\"\n"
        );
        let lock = parse_lock(&text);
        assert_eq!(lock.len(), 4);
        assert_eq!(
            lock[0],
            Locked {
                name: "app".into(),
                version: "0.1.0".into(),
                source: None,
                deps: vec!["bar 1.0.0".into(), "bar 2.0.0".into(), "lib".into()]
            }
        );
        assert_eq!((lock[2].source.as_deref(), &lock[2].deps[..]), (Some(CRATES_IO), &["baz".to_string()][..]));
        assert!(lock[3].deps.is_empty());
        assert_eq!(locked_dep(&lock, "lib"), Some(3));
        assert_eq!(locked_dep(&lock, "bar 2.0.0"), Some(2));
        // (the first lock files' form: every dependency with its version and source)
        assert_eq!(locked_dep(&lock, &format!("bar 1.0.0 ({CRATES_IO})")), Some(1));
        assert_eq!(locked_dep(&lock, "nothing"), None);
    }

    #[test]
    fn a_manifests_dependencies() {
        // (a registry's normalized manifest)
        let normalized = "[package]\nname = \"bar\"\nversion = \"1.0.0\"\n\n[dependencies.baz]\nversion = \"1\"\n\n\
            [dependencies.renamed]\nversion = \"1\"\npackage = \"real\"\n\n[build-dependencies.cc]\nversion = \"1\"\n\n\
            [dev-dependencies.baz]\nversion = \"1\"\n\n[target.'cfg(target_os = \"linux\")'.dependencies.libc]\n\
            version = \"0.2\"\n\n[[bin]]\nname = \"x\"\n";
        assert_eq!(
            manifest_deps(normalized),
            [("baz".into(), NORMAL | DEV), ("real".into(), NORMAL), ("cc".into(), BUILD), ("libc".into(), NORMAL)]
        );
        // (one written by hand)
        let written = "[package]\nname = \"lib\"\nversion.workspace = true\n\n[dependencies]\n# a comment\n\
            a = \"1\"\nb = { version = \"1\", package = \"bee\" }\nc.workspace = true\nd.version = \"1\"\n\
            d.package = \"dee\"\n\n[features]\nx = [\"a\"]\n\n[target.\"cfg(windows)\".dev-dependencies]\n\
            w = { path = \"../w\" }\n\n[target.x86_64-pc-windows-msvc.build-dependencies]\nv = \"1\"\n";
        assert_eq!(
            manifest_deps(written),
            [
                ("a".into(), NORMAL),
                ("bee".into(), NORMAL),
                ("c".into(), NORMAL),
                ("dee".into(), NORMAL),
                ("w".into(), DEV),
                ("v".into(), BUILD)
            ]
        );
        assert_eq!(package_field(written, "name").as_deref(), Some("lib"));
        assert_eq!(package_field(written, "version"), None);
        let root = "[workspace]\nmembers = [\"a\"]\n\n[patch.crates-io]\nkompoz = { path = \"../kompoz/crates/core/kompoz\" }\n\
            other = \"1\"\n\n[patch.'https://example.invalid/g.git'.gitdep]\npath = 'vendor/gitdep'\n";
        assert_eq!(patch_paths(root), ["../kompoz/crates/core/kompoz", "vendor/gitdep"]);
    }

    /// The cache is the workspace's, by its root: a workspace of its own below another (a test's project in the
    /// other's `target`) has its own, and a resolve serves only its packages.
    #[test]
    fn the_cache_is_the_workspaces() {
        let d = tree("roots");
        fs::write(d.join("Cargo.toml"), "[workspace]\nmembers = [\"member\"]\n").unwrap();
        let member = package(&d, "member", false);
        let inner = package(&d.join("target"), "inner", false);
        fs::write(inner.join("Cargo.toml"), "[package]\nname = \"inner\"\nversion = \"0.1.0\"\n\n[workspace]\n")
            .unwrap();
        let d = fs::canonicalize(&d).unwrap();
        assert_eq!(workspace_root(&member), d);
        assert_eq!(workspace_root(&inner), inner);
        let graph = Graph {
            packages: vec![Package { name: "member".into(), dir: member.clone(), deps: vec![] }],
            all: false,
            root: d.clone(),
        };
        assert!(graph.serves(&member) && graph.serves(&d) && !graph.serves(&inner));
        let _ = fs::remove_dir_all(&d);
    }

    /// Where `cargo metadata` can't run offline (a package of the lock file not downloaded: another platform's),
    /// the resolve is read from `Cargo.lock`: the path packages through `cargo metadata --no-deps` (another
    /// workspace's too), a registry's and a git checkout's in cargo's home (a fake one here), the one not downloaded
    /// left out.
    #[test]
    fn a_resolve_from_the_lock_file() {
        let d = tree("lock");
        let home = d.join("home");
        let write = |dir: &Path, manifest: &str, fragments: bool| {
            fs::create_dir_all(dir.join("src")).unwrap();
            fs::write(dir.join("Cargo.toml"), manifest).unwrap();
            fs::write(dir.join("src/lib.rs"), "").unwrap();
            if fragments {
                fs::create_dir_all(dir.join(DIR)).unwrap();
                fs::write(dir.join(DIR).join(crate::KOTLIN), "kompoz-kotlin-index 1\n").unwrap();
            }
        };
        let registry = home.join("registry/src/index.crates.io-0000000000000000");
        let crate_manifest = |name: &str, deps: &str| {
            format!("[package]\nedition = \"2021\"\nname = \"{name}\"\nversion = \"1.0.0\"\n{deps}")
        };
        write(
            &registry.join("bar-1.0.0"),
            &crate_manifest(
                "bar",
                "\n[dependencies.baz]\nversion = \"1\"\n\n[build-dependencies.bb]\nversion = \"1\"\n\n\
                 [dev-dependencies.bdev]\nversion = \"1\"\n",
            ),
            true,
        );
        for name in ["baz", "bb", "devlib", "buildlib"] {
            write(&registry.join(format!("{name}-1.0.0")), &crate_manifest(name, ""), true);
        }
        let revision = "0123456789abcdef0123456789abcdef01234567";
        write(
            &home.join("git/checkouts/g-1234567890abcdef/0123456/crates/gitdep"),
            "[package]\nname = \"gitdep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            true,
        );
        let app = d.join("app");
        write(
            &app,
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n\
             lib = { path = \"../lib\" }\n\n[dev-dependencies]\ndevlib = \"1\"\n\n[build-dependencies]\n\
             buildlib = \"1\"\n\n[workspace]\n",
            true,
        );
        write(
            &d.join("lib"),
            "[package]\nname = \"lib\"\nversion = \"0.2.0\"\nedition = \"2021\"\n\n[dependencies]\nbar = \"1\"\n\
             gitdep = { git = \"https://example.invalid/g.git\" }\n\n[target.'cfg(windows)'.dependencies]\n\
             winfoo = \"1\"\n",
            true,
        );
        let registered = |name: &str, deps: &str| {
            format!("\n[[package]]\nname = \"{name}\"\nversion = \"1.0.0\"\nsource = \"{CRATES_IO}\"\n{deps}")
        };
        let mut lock = String::from(
            "version = 4\n\n[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\n \"buildlib\",\n \
             \"devlib\",\n \"lib\",\n]\n",
        );
        lock += &registered("bar", "dependencies = [\n \"baz\",\n \"bb\",\n]\n");
        for name in ["baz", "bb", "buildlib", "devlib", "winfoo"] {
            lock += &registered(name, "");
        }
        lock += &format!(
            "\n[[package]]\nname = \"gitdep\"\nversion = \"0.1.0\"\nsource = \"git+https://example.invalid/g.git#{revision}\"\n\
             \n[[package]]\nname = \"lib\"\nversion = \"0.2.0\"\ndependencies = [\n \"bar\",\n \"gitdep\",\n \"winfoo\",\n]\n"
        );
        fs::write(app.join("Cargo.lock"), lock).unwrap();
        let app = fs::canonicalize(&app).unwrap();

        assert!(metadata(&app, Some(&home)).is_err(), "cargo metadata ran offline: the test shows nothing");
        let (graph, stamps) = Graph::resolve(&app, Some(&home)).unwrap();
        assert!(!graph.all);
        assert_eq!(graph.root, app);
        assert!(stamps.iter().any(|s| s.path == app.join("Cargo.lock")));
        assert!(stamps.iter().any(|s| s.path == home.join("registry/src")));
        let names = |found: Vec<Found>| found.into_iter().map(|f| f.package).collect::<Vec<_>>();
        // (the root's normal and dev-dependencies, theirs normal; not a build dependency's, nor winfoo)
        assert_eq!(names(graph.closure(&app)), ["app", "bar", "baz", "devlib", "gitdep", "lib"]);
        assert!(graph.packages.iter().all(|p| p.name != "winfoo"));
        let mut every: Vec<&str> = graph.packages.iter().map(|p| p.name.as_str()).collect();
        every.sort();
        assert_eq!(every, ["app", "bar", "baz", "bb", "buildlib", "devlib", "gitdep", "lib"]);
        // (the cache keeps it)
        let path = d.join("cache.txt");
        graph.write(&stamps, &path);
        let (_, read) = Graph::read(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(read, graph);
        let _ = fs::remove_dir_all(&d);
    }
}
