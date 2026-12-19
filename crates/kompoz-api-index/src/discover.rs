//! Which index fragments a crate sees: those of the packages it depends on.
//!
//! The macros and the Kotlin front end run inside rustc, for one crate at a time (cargo's `CARGO_MANIFEST_DIR`
//! names its package). The packages it depends on are cargo's resolve of its workspace: `cargo metadata
//! --all-features` (every optional dependency counted: a crate a feature leaves out is told apart where rustc
//! compiles the use, see the umbrella's library markers), from the package its normal and dev-dependencies, from
//! those their normal dependencies, transitively. Each of them that has a `kompoz-index/` directory has fragments.
//!
//! The resolve is kept between the processes of a build (each rustc asks once) in the system's temporary directory,
//! one file per workspace, used while `Cargo.lock` and the manifests of the workspace's path packages are as they
//! were (their times and sizes). Where `cargo metadata` can't run offline (a dependency not downloaded), the
//! workspace's own packages are found (`--no-deps`), every one of them counted. A build without cargo names the
//! packages itself: [`PATH_VAR`], the directories of the packages whose fragments to read.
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
    let mut in_package = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some(rest) = line.strip_prefix("name")
            && let Some(value) = rest.trim_start().strip_prefix('=')
        {
            return value.trim().trim_matches('"').to_string();
        }
    }
    dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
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

    fn current(&self) -> bool {
        Stamp::of(&self.path).is_some_and(|s| s.nanos == self.nanos && s.len == self.len)
    }
}

const CACHE_HEADER: &str = "kompoz-api-index-graph 1";

impl Graph {
    fn load(dir: &Path) -> Result<Graph, String> {
        let lock = dir.ancestors().map(|d| d.join("Cargo.lock")).find(|l| l.is_file());
        let cache = lock.as_ref().map(|l| cache_path(l));
        if let Some(cache) = &cache
            && let Ok(text) = fs::read_to_string(cache)
            && let Some((stamps, graph)) = Graph::read(&text)
            && !stamps.is_empty()
            && stamps.iter().all(Stamp::current)
        {
            return Ok(graph);
        }
        match metadata(dir) {
            Ok((graph, stamps)) => {
                if let Some(cache) = &cache {
                    graph.write(&stamps, cache);
                }
                Ok(graph)
            }
            Err(e) => no_deps(dir).map_err(|e2| format!("{e}; {e2}")),
        }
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
        let mut out = format!("{CACHE_HEADER}\n");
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

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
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

/// `cargo metadata` of the package in `dir`, offline: every feature, every platform (else, where a platform's
/// dependencies aren't downloaded, the one compiled for).
fn metadata(dir: &Path) -> Result<(Graph, Vec<Stamp>), String> {
    let manifest = dir.join("Cargo.toml");
    let run = |platform: Option<&str>| -> Result<String, String> {
        let mut cmd = cargo();
        cmd.args(["metadata", "--format-version", "1", "--all-features", "--offline", "--manifest-path"]);
        cmd.arg(&manifest);
        if let Some(p) = platform {
            cmd.args(["--filter-platform", p]);
        }
        let out = cmd.output().map_err(|e| format!("cargo metadata: {e}"))?;
        if !out.status.success() {
            return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        String::from_utf8(out.stdout).map_err(|e| format!("cargo metadata: {e}"))
    };
    let text = match run(None) {
        Ok(t) => t,
        Err(e) => match rustc_target().or_else(host) {
            Some(target) => run(Some(&target)).map_err(|e2| format!("{e}; {e2}"))?,
            None => return Err(e),
        },
    };
    let v = json::parse(&text)?;
    let packages = v.get("packages").map(json::Value::items).unwrap_or_default();
    let mut ids = Vec::new();
    let mut graph = Graph::default();
    let mut stamps = Vec::new();
    if let Some(root) = v.get("workspace_root").and_then(json::Value::as_str) {
        stamps.extend(Stamp::of(&Path::new(root).join("Cargo.lock")));
        stamps.extend(Stamp::of(&Path::new(root).join("Cargo.toml")));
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
        let dir = manifest.parent().unwrap_or(manifest);
        let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        ids.push(id.to_string());
        graph.packages.push(Package { name: name.to_string(), dir, deps: Vec::new() });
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
            let mut kinds = 0;
            for k in d.get("dep_kinds").map(json::Value::items).unwrap_or_default() {
                kinds |= match k.get("kind").and_then(json::Value::as_str) {
                    Some("dev") => DEV,
                    Some("build") => BUILD,
                    _ => NORMAL,
                };
            }
            deps.push((to, if kinds == 0 { NORMAL } else { kinds }));
        }
        graph.packages[at].deps = deps;
    }
    Ok((graph, stamps))
}

/// The workspace's own packages (`cargo metadata --no-deps`), without their dependencies: every one counts.
fn no_deps(dir: &Path) -> Result<Graph, String> {
    let out = cargo()
        .args(["metadata", "--format-version", "1", "--no-deps", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .map_err(|e| format!("cargo metadata --no-deps: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata --no-deps: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let v = json::parse(&String::from_utf8_lossy(&out.stdout))?;
    let mut graph = Graph { all: true, ..Graph::default() };
    for p in v.get("packages").map(json::Value::items).unwrap_or_default() {
        let (Some(name), Some(manifest)) =
            (p.get("name").and_then(json::Value::as_str), p.get("manifest_path").and_then(json::Value::as_str))
        else {
            continue;
        };
        let dir = Path::new(manifest).parent().unwrap_or(Path::new(manifest));
        let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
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
        let graph = Graph { packages: vec![Package { name: "a\tb".into(), dir: a, deps: vec![(0, DEV)] }], all: false };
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
}
