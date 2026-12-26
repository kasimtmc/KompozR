//! Which index fragments a crate sees: those of the packages it depends on.
//!
//! The macros and the Kotlin front end run inside rustc, for one crate at a time (cargo's `CARGO_MANIFEST_DIR`
//! names its package). The packages it depends on are cargo's resolve of its workspace as `Cargo.lock` has it (every
//! optional dependency counted, as the lock file has every feature's: a crate a feature leaves out is told apart
//! where rustc compiles the use, see the umbrella's library markers), from the package its normal and
//! dev-dependencies, from those their normal dependencies, transitively. Each of them that has a `kompoz-index/`
//! directory has fragments.
//!
//! (stage 20) Nothing is run to find them — no `cargo metadata` in rustc's process (a registry's crates offline, a
//! lock file cargo would rewrite, cargo's own lock held by the build that runs the macros): the files cargo reads
//! are read. The lock file's packages, their sources and dependencies; the path packages from the manifests (the
//! workspace's `members`, globs expanded, less its `exclude`; the path dependencies of each, `workspace = true` ones
//! through `[workspace.dependencies]`, followed into the workspaces those paths are in; the `[patch]` paths of the
//! root manifest and of cargo's configuration files), each one's version (`version.workspace` from
//! `[workspace.package]`) and dependencies' kinds; a registry package in cargo's home (`registry/src/*/<name>-<version>`)
//! or in a directory source of the configuration (`[source.*] directory`, `cargo vendor`'s), a git package in its
//! checkout (`git/checkouts/*/<revision>`), its dependencies' kinds from its manifest. A package not there isn't
//! built for this target: it is left out, with what only it depends on.
//!
//! A package that isn't a workspace's own (a registry's or a git dependency compiled for an app) is in the app's
//! lock file: found from where rustc writes (its `--out-dir`, `-L dependency=`: the target directory, usually in the
//! app's workspace), else from the dep-info files there (`*.d`, each naming the sources of a crate of the build: a
//! path package's are in the app's workspace), the nearest `Cargo.lock` above that has the package. Where there is
//! no lock file, the workspace's own packages are counted, every one of them. A build without cargo names the
//! packages itself: [`PATH_VAR`], the directories of the packages whose fragments to read.
//!
//! The resolve is kept between the processes of a build (each rustc asks once) in the system's temporary directory,
//! one file per lock file (and package, for one that isn't the workspace's own), used while `Cargo.lock`, the
//! manifests of the path packages and cargo's configuration files (`.cargo/config.toml` above the package and in
//! cargo's home, whose `[patch]` can name another checkout of the same version) are as they were (their times and
//! sizes; a file not there still not there), and while nothing more is downloaded (the times of cargo's
//! `registry/src` and `git/checkouts` directories, and of the directory sources); and only for a package of it
//! (another workspace's package below this one, a test's, has its own resolve).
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
    table_field(manifest, "package", key)
}

/// A string of a manifest's table `table` (`package`, `workspace.package`).
fn table_field(manifest: &str, table: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = header(line) == Some(table);
        } else if inside
            && let Some((k, value)) = line.split_once('=')
            && k.trim() == key
        {
            return string_value(value);
        }
    }
    None
}

/// Whether a manifest's table `table` inherits `key` from its workspace (`version.workspace = true`, `version = {
/// workspace = true }`).
fn inherits(manifest: &str, table: &str, key: &str) -> bool {
    let mut inside = false;
    for line in manifest.lines().map(strip_comment) {
        let line = line.trim();
        if line.starts_with('[') {
            inside = header(line) == Some(table);
        } else if inside
            && let Some((k, rest)) = segment(line)
            && k == key
        {
            if let Some(value) = rest.strip_prefix('=') {
                return inline_true(value, "workspace");
            }
            return rest
                .strip_prefix('.')
                .and_then(segment)
                .is_some_and(|(k, v)| k == "workspace" && v.strip_prefix('=').is_some_and(|v| v.trim() == "true"));
        }
    }
    false
}

/// The strings of an array of a manifest's table (`[workspace]`'s `members = [ … ]`, over several lines too).
fn array_value(manifest: &str, table: &str, key: &str) -> Vec<String> {
    let mut inside = false;
    let mut collecting = false;
    let mut out = Vec::new();
    for line in manifest.lines().map(strip_comment) {
        let line = line.trim();
        if collecting {
            let (items, end) = match line.find(']') {
                Some(at) => (&line[..at], true),
                None => (line, false),
            };
            out.extend(strings_in(items));
            collecting = !end;
            continue;
        }
        if line.starts_with('[') {
            inside = header(line) == Some(table);
            continue;
        }
        if inside
            && let Some((k, value)) = line.split_once('=')
            && k.trim() == key
            && let Some(rest) = value.trim_start().strip_prefix('[')
        {
            let (items, end) = match rest.find(']') {
                Some(at) => (&rest[..at], true),
                None => (rest, false),
            };
            out.extend(strings_in(items));
            collecting = !end;
        }
    }
    out
}

/// The string literals of a piece of TOML (`"a", 'b'`).
fn strings_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(['"', '\'']) {
        let q = rest[start..].chars().next().unwrap_or('"');
        let Some(len) = rest[start + 1..].find(q) else { break };
        out.push(rest[start + 1..start + 1 + len].to_string());
        rest = &rest[start + len + 2..];
    }
    out
}

/// A line without its comment (a `#` outside a string).
fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '#') => return &line[..i],
            _ => {}
        }
    }
    line
}

/// Whether an inline table (`{ workspace = true, … }`) sets `key` to `true`.
fn inline_true(value: &str, key: &str) -> bool {
    let mut rest = value;
    while let Some(at) = rest.find(key) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + key.len()..].trim_start();
        if matches!(before, Some('{' | ',' | ' ' | '\t'))
            && let Some(v) = after.strip_prefix('=')
            && v.trim_start().starts_with("true")
        {
            return true;
        }
        rest = &rest[at + key.len()..];
    }
    false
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

/// A dependency a manifest names.
#[derive(Clone, Debug, PartialEq)]
struct DepEntry {
    /// Its key (a renamed one's name in the code).
    key: String,
    kind: u8,
    /// The package it is, where its `package = "…"` says.
    package: Option<String>,
    /// Its `path = "…"`, as written.
    path: Option<String>,
    /// `workspace = true`: what the rest is comes from the workspace's `[workspace.dependencies]`.
    workspace: bool,
}

/// The dependencies a manifest names in the tables `table_of` takes (their kind, and the dependency a table is of for
/// `[dependencies.foo]`), every platform's.
fn manifest_entries(manifest: &str, table_of: fn(&str) -> Option<(u8, Option<String>)>) -> Vec<DepEntry> {
    // (the table a line is in: a dependencies table of a kind, or one dependency's table)
    let mut table: Option<(u8, Option<String>)> = None;
    let mut deps: Vec<DepEntry> = Vec::new();
    let entry = |deps: &mut Vec<DepEntry>, key: &str, kind: u8| -> usize {
        match deps.iter().position(|d| d.key == key && d.kind == kind) {
            Some(at) => at,
            None => {
                deps.push(DepEntry { key: key.to_string(), kind, package: None, path: None, workspace: false });
                deps.len() - 1
            }
        }
    };
    // (one of a dependency's keys: `package`, `path`, `workspace`)
    let set = |d: &mut DepEntry, field: &str, value: &str| match field {
        "package" => d.package = string_value(value).or(d.package.take()),
        "path" => d.path = string_value(value).or(d.path.take()),
        "workspace" => d.workspace |= value.trim() == "true",
        _ => {}
    };
    for line in manifest.lines().map(strip_comment) {
        let line = line.trim();
        if line.starts_with('[') {
            table = header(line).and_then(table_of);
            if let Some((kind, Some(key))) = &table {
                entry(&mut deps, key, *kind);
            }
            continue;
        }
        let Some((kind, one)) = &table else { continue };
        let Some((key, rest)) = segment(line) else { continue };
        if key.is_empty() {
            continue;
        }
        match one {
            // (`[dependencies.foo]`'s `package = "…"`)
            Some(dep) => {
                let at = entry(&mut deps, dep, *kind);
                if let Some(value) = rest.strip_prefix('=') {
                    set(&mut deps[at], &key, value);
                }
            }
            // (`foo = …`, `foo = { package = "…", path = "…" }`, `foo.package = "…"`, `foo.workspace = true`)
            None => {
                let at = entry(&mut deps, &key, *kind);
                if let Some(dotted) = rest.strip_prefix('.') {
                    if let Some((field, v)) = segment(dotted)
                        && let Some(value) = v.strip_prefix('=')
                    {
                        set(&mut deps[at], &field, value);
                    }
                } else if let Some(value) = rest.strip_prefix('=') {
                    let d = &mut deps[at];
                    d.package = inline_value(value, "package").or(d.package.take());
                    d.path = inline_value(value, "path").or(d.path.take());
                    d.workspace |= inline_true(value, "workspace");
                }
            }
        }
    }
    deps
}

/// The dependencies of a workspace root's `[workspace.dependencies]` (what `foo.workspace = true` takes).
fn workspace_entries(manifest: &str) -> Vec<DepEntry> {
    fn table_of(name: &str) -> Option<(u8, Option<String>)> {
        let rest = name.strip_prefix("workspace.")?;
        let (table, after) = segment(rest)?;
        if table != "dependencies" {
            return None;
        }
        match after.strip_prefix('.') {
            Some(key) => Some((NORMAL, Some(segment(key)?.0))),
            None if after.is_empty() => Some((NORMAL, None)),
            None => None,
        }
    }
    manifest_entries(manifest, table_of)
}

/// The packages a manifest depends on and how (their kinds, every platform's; a renamed one by its package's name):
/// a registry's normalized manifest, a git checkout's.
fn manifest_deps(manifest: &str) -> Vec<(String, u8)> {
    let mut out: Vec<(String, u8)> = Vec::new();
    for e in manifest_entries(manifest, dependency_table) {
        let package = e.package.unwrap_or(e.key);
        match out.iter_mut().find(|(p, _)| *p == package) {
            Some(o) => o.1 |= e.kind,
            None => out.push((package, e.kind)),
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

/// (stage 20: 4, made from the files alone, no `cargo metadata`)
const CACHE_HEADER: &str = "kompoz-api-index-graph 4";

impl Graph {
    fn load(dir: &Path) -> Result<Graph, String> {
        let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let home = cargo_home();
        let sources = Sources::of(&canonical, home);
        let args: Vec<String> = std::env::args().collect();
        let lock = find_lock(&canonical, &sources, &args);
        // (kept by the lock file, and by the package where it isn't the workspace's own: another app's lock file
        // can resolve it otherwise)
        let key = match &lock {
            Some(l) if l.foreign => format!("{}\n{}", l.path.display(), canonical.display()),
            Some(l) => l.path.display().to_string(),
            None => workspace_root(&canonical).join("Cargo.lock").display().to_string(),
        };
        let cache = cache_path(&key);
        if let Ok(text) = fs::read_to_string(&cache)
            && let Some((stamps, graph)) = Graph::read(&text)
            && !stamps.is_empty()
            && stamps.iter().all(Stamp::current)
            && graph.serves(&canonical)
        {
            return Ok(graph);
        }
        let (graph, mut stamps) = Graph::resolve(&canonical, lock.as_ref(), &sources)?;
        if !graph.all {
            stamps.extend(config_stamps(&canonical, sources.home.as_deref()));
            graph.write(&stamps, &cache);
        }
        Ok(graph)
    }

    /// The resolve of the package in `dir` (canonical): its lock file's, else its workspace's own packages (see the
    /// module's documentation), and what it was made from.
    fn resolve(dir: &Path, lock: Option<&FoundLock>, sources: &Sources) -> Result<(Graph, Vec<Stamp>), String> {
        match lock {
            Some(lock) => from_lock(&lock.root, &lock.path, sources),
            None => no_deps(dir, sources).map(|g| (g, Vec::new())),
        }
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

/// Where a resolve is kept: the temporary directory, by `key` (its lock file's path, and its package's).
fn cache_path(key: &str) -> PathBuf {
    // (FNV-1a of the key)
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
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

/// (stage 20) Cargo, for the tools' [`locked_metadata`] alone: nothing of the macros' runs it.
fn cargo(home: Option<&Path>) -> Command {
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    if let Some(home) = home {
        cmd.env("CARGO_HOME", home);
    }
    cmd
}

/// `cargo metadata --format-version 1 --offline` of `manifest` with `args`, run in `dir` (cargo reads its
/// configuration from the directory it runs in, not from the manifest's: a tool that isn't run in the package's
/// folder, as an editor's language server isn't), read.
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

fn canonical(dir: &Path) -> PathBuf {
    fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

/// (stage 20) Where the packages that aren't path packages are: cargo's home (its `registry/src`, `git/checkouts`)
/// and the directory sources of cargo's configuration (`[source.*] directory = "…"`, `cargo vendor`'s), and the
/// `[patch]` paths of that configuration.
#[derive(Debug, Default)]
struct Sources {
    home: Option<PathBuf>,
    /// The directory sources, canonical.
    vendored: Vec<PathBuf>,
    /// The `[patch]` paths of the configuration files, each resolved against the directory its `.cargo` is in.
    patches: Vec<PathBuf>,
}

impl Sources {
    /// Those the package in `dir` is built with: its configuration files' (`.cargo/config.toml` and `.cargo/config`
    /// in `dir` and every directory above it, then cargo's home's).
    fn of(dir: &Path, home: Option<PathBuf>) -> Sources {
        let mut sources = Sources { home, ..Sources::default() };
        // (each file, and the directory its paths are against: the one its `.cargo` directory is in)
        let mut files: Vec<PathBuf> = dir.ancestors().map(|d| d.join(".cargo")).collect();
        files.extend(sources.home.clone());
        for cargo_dir in files {
            let Some(base) = cargo_dir.parent() else { continue };
            for name in ["config.toml", "config"] {
                let Ok(text) = fs::read_to_string(cargo_dir.join(name)) else { continue };
                for d in config_directories(&text) {
                    let d = canonical(&base.join(d));
                    if !sources.vendored.contains(&d) {
                        sources.vendored.push(d);
                    }
                }
                sources.patches.extend(patch_paths(&text).into_iter().map(|p| base.join(p)));
            }
        }
        sources
    }

    /// Whether the package in `dir` (canonical) is a downloaded one: in cargo's home or a directory source.
    fn holds(&self, dir: &Path) -> bool {
        let home = self.home.as_deref().map(canonical);
        let in_home = home.is_some_and(|h| dir.starts_with(h.join("registry")) || dir.starts_with(h.join("git")));
        in_home || self.vendored.iter().any(|v| dir.starts_with(v))
    }
}

/// The directories of a configuration file's directory sources (`[source.<name>]`'s `directory = "…"`, as written).
fn config_directories(config: &str) -> Vec<String> {
    let mut in_source = false;
    let mut out = Vec::new();
    for line in config.lines().map(strip_comment) {
        let line = line.trim();
        if line.starts_with('[') {
            in_source = header(line).is_some_and(|h| h.starts_with("source."));
            continue;
        }
        if in_source
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "directory"
        {
            out.extend(string_value(value));
        }
    }
    out
}

/// A lock file the resolve is read from.
#[derive(Debug)]
struct FoundLock {
    /// `Cargo.lock`.
    path: PathBuf,
    /// The root of the workspace it is the lock file of.
    root: PathBuf,
    /// Whether the package isn't one of its workspace's own (an app's lock file, for a registry's crate).
    foreign: bool,
}

/// The lock file of the package in `dir` (canonical): its workspace's; for a downloaded package (a registry's, a git
/// one's, a directory source's: not a workspace's own) the app's, the nearest `Cargo.lock` that has it above where
/// rustc writes, else above a path package of the build's dep-info files (`args`: rustc's command line, the macros
/// run in its process; [`build_dirs`]).
fn find_lock(dir: &Path, sources: &Sources, args: &[String]) -> Option<FoundLock> {
    if !sources.holds(dir) {
        let root = workspace_root(dir);
        let path = root.join("Cargo.lock");
        return path.is_file().then_some(FoundLock { path, root, foreign: false });
    }
    let manifest = fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let name = package_field(&manifest, "name")?;
    let version = package_field(&manifest, "version");
    let has_it = |lock: &Path| {
        fs::read_to_string(lock).is_ok_and(|text| {
            parse_lock(&text)
                .iter()
                .any(|p| p.name == name && p.source.is_some() && version.as_deref().is_none_or(|v| v == p.version))
        })
    };
    let mut tried = BTreeSet::new();
    let mut above = |start: &Path| -> Option<FoundLock> {
        for d in start.ancestors() {
            if !tried.insert(d.to_path_buf()) {
                return None;
            }
            let path = d.join("Cargo.lock");
            if path.is_file() && has_it(&path) {
                return Some(FoundLock { path, root: d.to_path_buf(), foreign: true });
            }
        }
        None
    };
    let dirs = build_dirs(args);
    for d in &dirs {
        if let Some(found) = above(d) {
            return Some(found);
        }
    }
    for d in &dirs {
        for source in dep_info_sources(d) {
            if !sources.holds(&canonical(&source))
                && let Some(found) = above(&source)
            {
                return Some(found);
            }
        }
    }
    None
}

/// The directories rustc writes to and reads its dependencies from, as its command line `args` names them:
/// `--out-dir`, `-L dependency=` (cargo's target directory's `deps`).
fn build_dirs(args: &[String]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |p: &str| {
        let p = PathBuf::from(p);
        if !p.as_os_str().is_empty() && !out.contains(&p) {
            out.push(p);
        }
    };
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if a == "--out-dir" || a == "-L" {
            let Some(v) = it.next() else { break };
            if a == "-L" {
                if let Some(d) = v.strip_prefix("dependency=") {
                    add(d);
                }
            } else {
                add(v);
            }
        } else if let Some(v) = a.strip_prefix("--out-dir=") {
            add(v);
        } else if let Some(v) = a.strip_prefix("-Ldependency=") {
            add(v);
        }
    }
    out
}

/// The first source of each crate whose dep-info file (`*.d`) is in `dir` (cargo's `deps`): the crates of a build.
fn dep_info_sources(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> =
        entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "d")).collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let Ok(text) = fs::read_to_string(&f) else { continue };
        let Some(first) = text.lines().next() else { continue };
        // (`target: source source …`, spaces in a path written `\ `)
        let Some((_, sources)) = first.split_once(": ") else { continue };
        if let Some(source) = dep_info_paths(sources).into_iter().next() {
            out.push(PathBuf::from(source));
        }
    }
    out
}

/// The paths of a dep-info line's sources (separated by spaces; a space in a path escaped, `\ `).
fn dep_info_paths(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&' ') => {
                current.push(' ');
                chars.next();
            }
            ' ' => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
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
    /// Its version; none where its manifest doesn't say (inherited from a workspace whose root wasn't read).
    version: Option<String>,
    /// Its directory, canonical.
    dir: PathBuf,
    /// What it depends on: (package, kinds).
    deps: Vec<(String, u8)>,
}

/// The path packages of the workspace at `root` (its members: the root's own package, `members` with their globs,
/// less `exclude`), with the path packages theirs depend on and the root manifest and cargo's configuration
/// (`sources`) patch with, in whichever workspace those are: read from the manifests.
fn path_packages(root: &Path, sources: &Sources) -> Result<Vec<PathPackage>, String> {
    let manifest_path = root.join("Cargo.toml");
    let root_manifest = fs::read_to_string(&manifest_path).map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let mut queue: Vec<PathBuf> = vec![root.to_path_buf()];
    let excluded: Vec<PathBuf> =
        array_value(&root_manifest, "workspace", "exclude").iter().map(|e| canonical(&root.join(e))).collect();
    for member in array_value(&root_manifest, "workspace", "members") {
        for d in expand_glob(root, &member) {
            let d = canonical(&d);
            if !excluded.iter().any(|e| d.starts_with(e)) {
                queue.push(d);
            }
        }
    }
    queue.extend(patch_paths(&root_manifest).into_iter().map(|p| root.join(p)));
    queue.extend(sources.patches.iter().cloned());
    queue.reverse();
    let mut known: Vec<PathPackage> = Vec::new();
    let mut tried = BTreeSet::new();
    // (each workspace root's manifest, read once)
    let mut roots: Vec<(PathBuf, String)> = Vec::new();
    while let Some(dir) = queue.pop() {
        let dir = canonical(&dir);
        if !tried.insert(dir.clone()) {
            continue;
        }
        let Ok(manifest) = fs::read_to_string(dir.join("Cargo.toml")) else { continue };
        let Some(name) = package_field(&manifest, "name") else { continue };
        let ws = workspace_root(&dir);
        let ws_manifest = match roots.iter().find(|(r, _)| *r == ws) {
            Some((_, m)) => m.clone(),
            None => {
                let m = if ws == dir {
                    manifest.clone()
                } else {
                    fs::read_to_string(ws.join("Cargo.toml")).unwrap_or_default()
                };
                roots.push((ws.clone(), m.clone()));
                m
            }
        };
        let version = package_field(&manifest, "version").or_else(|| {
            inherits(&manifest, "package", "version")
                .then(|| table_field(&ws_manifest, "workspace.package", "version"))
                .flatten()
        });
        let inherited = workspace_entries(&ws_manifest);
        let mut deps: Vec<(String, u8)> = Vec::new();
        for e in manifest_entries(&manifest, dependency_table) {
            let from = if e.workspace { inherited.iter().find(|w| w.key == e.key) } else { None };
            let package = e.package.clone().or_else(|| from.and_then(|w| w.package.clone())).unwrap_or(e.key.clone());
            match deps.iter_mut().find(|(p, _)| *p == package) {
                Some(d) => d.1 |= e.kind,
                None => deps.push((package, e.kind)),
            }
            match (&e.path, from.and_then(|w| w.path.as_ref())) {
                (Some(path), _) => queue.push(dir.join(path)),
                (None, Some(path)) => queue.push(ws.join(path)),
                _ => {}
            }
        }
        known.push(PathPackage { name, version, dir, deps });
    }
    Ok(known)
}

/// The paths a workspace member pattern names (`crates/*`, `a/b?`: `*` and `?` within a part), those with a
/// manifest.
fn expand_glob(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut level = vec![root.to_path_buf()];
    for part in pattern.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        let mut next = Vec::new();
        for d in &level {
            if part.contains(['*', '?', '[']) {
                let Ok(entries) = fs::read_dir(d) else { continue };
                let mut found: Vec<PathBuf> = entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_name().to_str().is_some_and(|n| !n.starts_with('.') && wildcard(part, n)))
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                found.sort();
                next.extend(found);
            } else {
                next.push(d.join(part));
            }
        }
        level = next;
    }
    level.into_iter().filter(|d| d.join("Cargo.toml").is_file()).collect()
}

/// Whether `name` matches `pattern` (`*`: any text, `?`: a character; a `[…]` class taken as any character).
fn wildcard(pattern: &str, name: &str) -> bool {
    let mut p: Vec<char> = Vec::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '[' {
            for c in chars.by_ref() {
                if c == ']' {
                    break;
                }
            }
            p.push('?');
        } else {
            p.push(c);
        }
    }
    let n: Vec<char> = name.chars().collect();
    fn go(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|k| go(&p[1..], &n[k..])),
            Some('?') => !n.is_empty() && go(&p[1..], &n[1..]),
            Some(c) => n.first() == Some(c) && go(&p[1..], &n[1..]),
        }
    }
    go(&p, &n)
}

/// Where a registry or git package of the lock file is, if it is here: a directory source's (`<name>-<version>` or
/// `<name>` of its version, as `cargo vendor` writes them), else in cargo's home.
fn downloaded(sources: &Sources, p: &Locked) -> Option<PathBuf> {
    let source = p.source.as_deref()?;
    let version_of =
        |d: &Path| fs::read_to_string(d.join("Cargo.toml")).ok().and_then(|m| package_field(&m, "version"));
    for v in &sources.vendored {
        for d in [v.join(format!("{}-{}", p.name, p.version)), v.join(&p.name)] {
            if version_of(&d).as_deref() == Some(p.version.as_str()) {
                return Some(d);
            }
        }
    }
    let home = sources.home.as_deref()?;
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

/// The resolve of the workspace at `root` read from its lock file `lock_path`: every package of the lock file that is
/// here (a path package, a downloaded one), with its dependencies of the lock file that are here, their kinds from
/// the manifests.
fn from_lock(root: &Path, lock_path: &Path, sources: &Sources) -> Result<(Graph, Vec<Stamp>), String> {
    let root = root.to_path_buf();
    let paths = path_packages(&root, sources)?;
    let lock = parse_lock(&fs::read_to_string(lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?);
    let mut stamps: Vec<Stamp> = Vec::new();
    stamps.extend(Stamp::of(lock_path));
    stamps.extend(Stamp::of(&root.join("Cargo.toml")));
    stamps.extend(paths.iter().filter_map(|p| Stamp::of(&p.dir.join("Cargo.toml"))));
    // (what is downloaded: a download changes these directories' times)
    if let Some(home) = sources.home.as_deref() {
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
    stamps.extend(sources.vendored.iter().filter_map(|v| Stamp::of(v)));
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
            Some(_) => downloaded(sources, p).map(|d| {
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
    let sources = Sources::of(&dir, cargo_home());
    let root = workspace_root(&dir);
    let lock_path = root.join("Cargo.lock");
    let lock = parse_lock(&fs::read_to_string(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?);
    let wanted: Vec<&Locked> = lock.iter().filter(|p| names.contains(&p.name.as_str())).collect();
    // (the path packages only where one is wanted: finding them reads every manifest)
    let paths = match wanted.iter().any(|p| p.source.is_none()) {
        true => path_packages(&root, &sources).unwrap_or_default(),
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
                Some(_) => downloaded(&sources, p).map(|d| canonical(&d)),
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

/// The workspace's own packages (read from the manifests: [`path_packages`]), without their dependencies: every one
/// counts. A downloaded package with no lock file found: itself.
fn no_deps(dir: &Path, sources: &Sources) -> Result<Graph, String> {
    let root = if sources.holds(dir) { dir.to_path_buf() } else { workspace_root(dir) };
    let mut graph = Graph { all: true, root: canonical(&root), ..Graph::default() };
    let packages = if sources.holds(dir) {
        let manifest = fs::read_to_string(dir.join("Cargo.toml")).map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = package_field(&manifest, "name").unwrap_or_else(|| package_name(dir));
        vec![PathPackage { name, version: None, dir: canonical(dir), deps: Vec::new() }]
    } else {
        path_packages(&root, sources)?
    };
    for p in packages {
        graph.packages.push(Package { name: p.name, dir: p.dir, deps: Vec::new() });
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

    /// The resolve is read from `Cargo.lock`, nothing run: the path packages from their manifests (another
    /// workspace's too), a registry's and a git checkout's in cargo's home (a fake one here), the one not downloaded
    /// (another platform's) left out.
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

        let sources = Sources { home: Some(home.clone()), ..Sources::default() };
        let lock = find_lock(&app, &sources, &[]).expect("the app's lock file");
        assert!(!lock.foreign && lock.path == app.join("Cargo.lock"));
        let (graph, stamps) = Graph::resolve(&app, Some(&lock), &sources).unwrap();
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

    fn write_package(dir: &Path, manifest: &str, fragments: bool) {
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("Cargo.toml"), manifest).unwrap();
        fs::write(dir.join("src/lib.rs"), "").unwrap();
        if fragments {
            fs::create_dir_all(dir.join(DIR)).unwrap();
            fs::write(dir.join(DIR).join(crate::KOTLIN), "kompoz-kotlin-index 1\n").unwrap();
        }
    }

    /// (stage 20) A workspace's path packages from its manifests alone: `members` with globs (over several lines,
    /// comments between), less `exclude`; `version.workspace` from `[workspace.package]`; a `workspace = true`
    /// dependency's path and package from `[workspace.dependencies]`; a `[patch]` path of the root manifest and of
    /// cargo's configuration; a path dependency that isn't a member followed.
    #[test]
    fn path_packages_from_the_manifests() {
        let d = tree("members");
        fs::write(
            d.join("Cargo.toml"),
            "[workspace]\n# members\nmembers = [\n    \"crates/*\", # every crate\n    'tools/one',\n]\n\
             exclude = [\"crates/old\"]\n\n[workspace.package]\nversion = \"0.4.0\"\n\n[workspace.dependencies]\n\
             shared = { path = \"shared\", package = \"shared-lib\" }\n\n[patch.crates-io]\npatched = { path = \"patched\" }\n",
        )
        .unwrap();
        write_package(
            &d.join("crates/a"),
            "[package]\nname = \"a\"\nversion.workspace = true\n\n[dependencies]\nshared.workspace = true\n\
             outside = { path = \"../../elsewhere/outside\" }\n\n[dev-dependencies]\nb = { path = \"../b\" }\n",
            true,
        );
        write_package(&d.join("crates/b"), "[package]\nname = \"b\"\nversion = { workspace = true }\n", false);
        write_package(&d.join("crates/old"), "[package]\nname = \"old\"\nversion = \"0.1.0\"\n", false);
        fs::create_dir_all(d.join("crates/notes")).unwrap();
        write_package(&d.join("tools/one"), "[package]\nname = \"one\"\nversion = \"0.1.0\"\n", false);
        write_package(&d.join("tools/two"), "[package]\nname = \"two\"\nversion = \"0.1.0\"\n", false);
        write_package(&d.join("shared"), "[package]\nname = \"shared-lib\"\nversion = \"0.3.0\"\n", false);
        write_package(&d.join("patched"), "[package]\nname = \"patched\"\nversion = \"1.0.0\"\n", false);
        write_package(&d.join("configured"), "[package]\nname = \"configured\"\nversion = \"1.0.0\"\n", false);
        // (not a member: found as a path dependency)
        write_package(&d.join("elsewhere/outside"), "[package]\nname = \"outside\"\nversion = \"2.0.0\"\n", false);
        fs::create_dir_all(d.join(".cargo")).unwrap();
        fs::write(d.join(".cargo/config.toml"), "[patch.crates-io]\nconfigured = { path = \"configured\" }\n").unwrap();
        let root = fs::canonicalize(&d).unwrap();
        let sources = Sources::of(&root.join("crates/a"), None);
        let found = path_packages(&root, &sources).unwrap();
        let mut names: Vec<(&str, Option<&str>)> =
            found.iter().map(|p| (p.name.as_str(), p.version.as_deref())).collect();
        names.sort();
        assert_eq!(
            names,
            [
                ("a", Some("0.4.0")),
                ("b", Some("0.4.0")),
                ("configured", Some("1.0.0")),
                ("one", Some("0.1.0")),
                ("outside", Some("2.0.0")),
                ("patched", Some("1.0.0")),
                ("shared-lib", Some("0.3.0"))
            ]
        );
        let a = found.iter().find(|p| p.name == "a").unwrap();
        assert_eq!(a.deps, [("shared-lib".into(), NORMAL), ("outside".into(), NORMAL), ("b".into(), DEV)]);
        // (the workspace's own packages where there is no lock file: every one counts)
        let graph = no_deps(&root.join("crates/a"), &sources).unwrap();
        assert!(graph.all && graph.packages.iter().any(|p| p.name == "b"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn globs_and_toml_pieces() {
        assert!(wildcard("*", "abc") && wildcard("a?c", "abc") && wildcard("kompoz-*", "kompoz-ui"));
        assert!(!wildcard("a?c", "ac") && !wildcard("kompoz-*", "other") && wildcard("[ab]x", "bx"));
        assert_eq!(strip_comment("a = \"#x\" # c"), "a = \"#x\" ");
        let m =
            "[package]\nname = \"p\"\nversion.workspace = true\n\n[workspace]\nmembers = [\"a\", 'b', # c\n \"d\"]\n";
        assert!(inherits(m, "package", "version") && !inherits(m, "package", "name"));
        assert_eq!(array_value(m, "workspace", "members"), ["a", "b", "d"]);
        assert_eq!(
            config_directories("[source.crates-io]\nreplace-with = \"v\"\n[source.v]\ndirectory = \"vendor\"\n"),
            ["vendor"]
        );
        assert_eq!(dep_info_paths("/a/b\\ c/lib.rs /a/d.rs"), ["/a/b c/lib.rs", "/a/d.rs"]);
        let args: Vec<String> = [
            "rustc",
            "--out-dir",
            "/t/debug/deps",
            "-L",
            "dependency=/t/debug/deps",
            "-L",
            "native=/x",
            "-Ldependency=/u",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(build_dirs(&args), [PathBuf::from("/t/debug/deps"), PathBuf::from("/u")]);
    }

    /// (stage 20) A registry's crate compiled for an app (the macros in it): its lock file is the app's, found above
    /// where rustc writes (the target directory in the app's workspace), else from the build's dep-info files when
    /// the target directory is elsewhere; a directory source's (`cargo vendor`) crate the same; none found: itself.
    #[test]
    fn a_downloaded_packages_lock_file_is_the_apps() {
        let d = tree("foreign");
        let home = d.join("home");
        let registry = home.join("registry/src/index.crates.io-0000000000000000");
        let lib = registry.join("lib-1.0.0");
        write_package(
            &lib,
            "[package]\nname = \"lib\"\nversion = \"1.0.0\"\n\n[dependencies.dep]\nversion = \"1\"\n",
            true,
        );
        write_package(&registry.join("dep-1.0.0"), "[package]\nname = \"dep\"\nversion = \"1.0.0\"\n", true);
        // (it ships a lock file of its own: not the one)
        fs::write(lib.join("Cargo.lock"), "version = 4\n\n[[package]]\nname = \"lib\"\nversion = \"1.0.0\"\n").unwrap();
        let app = d.join("app");
        write_package(
            &app,
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nlib = \"1\"\n\n[workspace]\n",
            true,
        );
        let lock = format!(
            "version = 4\n\n[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\"lib\"]\n\n\
             [[package]]\nname = \"dep\"\nversion = \"1.0.0\"\nsource = \"{CRATES_IO}\"\n\n\
             [[package]]\nname = \"lib\"\nversion = \"1.0.0\"\nsource = \"{CRATES_IO}\"\ndependencies = [\"dep\"]\n"
        );
        fs::write(app.join("Cargo.lock"), &lock).unwrap();
        let app = fs::canonicalize(&app).unwrap();
        let lib = fs::canonicalize(&lib).unwrap();
        let sources = Sources { home: Some(fs::canonicalize(&home).unwrap()), ..Sources::default() };
        assert!(sources.holds(&lib) && !sources.holds(&app));
        let args = |deps: &Path| vec!["rustc".to_string(), "-L".into(), format!("dependency={}", deps.display())];
        // (the target directory in the app's workspace)
        let deps = app.join("target/debug/deps");
        fs::create_dir_all(&deps).unwrap();
        let found = find_lock(&lib, &sources, &args(&deps)).expect("the app's lock file");
        assert!(found.foreign && found.path == app.join("Cargo.lock") && found.root == app);
        let (graph, _) = Graph::resolve(&lib, Some(&found), &sources).unwrap();
        let names: Vec<String> = graph.closure(&lib).into_iter().map(|f| f.package).collect();
        assert_eq!(names, ["dep", "lib"]);
        // (a target directory elsewhere: the dep-info file of the app's own crate)
        let elsewhere = d.join("shared-target/debug/deps");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(
            elsewhere.join("app-0123.d"),
            format!("{}/libapp-0123.rlib: {}/src/lib.rs\n", elsewhere.display(), app.display()),
        )
        .unwrap();
        fs::write(elsewhere.join("lib-4567.d"), format!("x.rlib: {}/src/lib.rs\n", lib.display())).unwrap();
        let found = find_lock(&lib, &sources, &args(&elsewhere)).expect("found through the dep-info files");
        assert_eq!(found.path, app.join("Cargo.lock"));
        // (nothing to find it by: no lock file, the package by itself)
        assert!(find_lock(&lib, &sources, &[]).is_none());
        let alone = no_deps(&lib, &sources).unwrap();
        assert_eq!(alone.packages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["lib"]);
        // (a directory source's crate: found there, `<name>` of its version)
        let vendor = d.join("vendor");
        write_package(&vendor.join("dep"), "[package]\nname = \"dep\"\nversion = \"1.0.0\"\n", true);
        let vendored = Sources { home: None, vendored: vec![fs::canonicalize(&vendor).unwrap()], patches: Vec::new() };
        let locked =
            Locked { name: "dep".into(), version: "1.0.0".into(), source: Some(CRATES_IO.into()), deps: vec![] };
        assert_eq!(downloaded(&vendored, &locked), Some(fs::canonicalize(&vendor).unwrap().join("dep")));
        let other = Locked { version: "2.0.0".into(), ..locked };
        assert_eq!(downloaded(&vendored, &other), None);
        let _ = fs::remove_dir_all(&d);
    }
}
