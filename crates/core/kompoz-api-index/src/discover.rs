//! Which index fragments a crate sees: those of the packages it depends on.
//!
//! The macros and the Kotlin front end run inside rustc, for one crate at a time (cargo's `CARGO_MANIFEST_DIR`
//! names its package). The packages a workspace's own package depends on are cargo's resolve of its workspace as
//! `Cargo.lock` has it (every optional dependency counted, as the lock file has every feature's: a crate a feature
//! leaves out is told apart where rustc compiles the use, see the umbrella's library markers), from the package its
//! normal and dev-dependencies, from those their normal dependencies, transitively. Each of them that has a
//! `kompoz-index/` directory has fragments.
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
//! (stage 20) A package that isn't a workspace's own — a registry's, a git checkout's, a directory source's (`cargo
//! vendor`'s, a Flatpak's) compiled for an app — resolves its own dependencies, transitively, never the app's lock
//! file: its build can't always find that (a target directory outside the app, the first crates of a cold build),
//! and one target directory may build it for several apps. A dependency with a path (a git checkout's workspace's
//! own, through `[workspace.dependencies]` too) is the very package there; another is the crate rustc is given
//! (`--extern`, the dep-info file beside it naming its sources), else the build's crate of its name meeting its
//! requirement (the dep-info files of rustc's `-L dependency=` directories: cargo compiles every dependency of a
//! crate before it), else, without cargo, the downloaded package on disk ([`downloaded_graph`]). So a crate's
//! fragments are the same wherever and whenever it is compiled: what it depends on, from its own files. Where there
//! is no lock file, the workspace's own packages are counted, every one of them. A build without cargo names the
//! packages itself: [`PATH_VAR`], the directories of the packages whose fragments to read.
//!
//! A workspace's resolve is kept between the processes of a build (each rustc asks once) in the system's temporary
//! directory, one file per lock file (its path the key, in the file too: another's entry is never taken), used
//! while `Cargo.lock`, the manifests of the path packages and cargo's configuration files (`.cargo/config.toml`
//! above the package and in cargo's home, whose `[patch]` can name another checkout of the same version) are as
//! they were (their content: size and hash; a file not there still not there), and while nothing more is
//! downloaded (the times of cargo's `registry/src` and `git/checkouts` directories, and of the directory sources);
//! and only for a package of it (another workspace's package below this one, a test's, has its own resolve). An
//! entry of another format, or one that doesn't read, is made anew: the cache only spares the work.
//!
//! Two views: what a crate depends on ([`current`]: the macros' and the Kotlin front end's), and every package of
//! the resolve ([`current_graph`]: the Kotlin front end's names of a library the crate doesn't depend on, which say
//! which library they need).

use crate::compat::{Version, VersionReq};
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
    /// (stage 20) Its version requirement (`foo = "1"`, `version = "…"`), as written.
    version: Option<String>,
    /// (stage 20) Its `git = "…"` repository and `rev = "…"`, as written.
    git: Option<String>,
    rev: Option<String>,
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
                deps.push(DepEntry {
                    key: key.to_string(),
                    kind,
                    package: None,
                    path: None,
                    workspace: false,
                    version: None,
                    git: None,
                    rev: None,
                });
                deps.len() - 1
            }
        }
    };
    // (one of a dependency's keys: `package`, `path`, `workspace`, `version`, `git`, `rev`)
    let set = |d: &mut DepEntry, field: &str, value: &str| match field {
        "package" => d.package = string_value(value).or(d.package.take()),
        "path" => d.path = string_value(value).or(d.path.take()),
        "workspace" => d.workspace |= value.trim() == "true",
        "version" => d.version = string_value(value).or(d.version.take()),
        "git" => d.git = string_value(value).or(d.git.take()),
        "rev" => d.rev = string_value(value).or(d.rev.take()),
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
                    match string_value(value) {
                        // (`foo = "1"`: its version requirement)
                        Some(version) => d.version = Some(version),
                        None => {
                            d.package = inline_value(value, "package").or(d.package.take());
                            d.path = inline_value(value, "path").or(d.path.take());
                            d.workspace |= inline_true(value, "workspace");
                            d.version = inline_value(value, "version").or(d.version.take());
                            d.git = inline_value(value, "git").or(d.git.take());
                            d.rev = inline_value(value, "rev").or(d.rev.take());
                        }
                    }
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

/// What a cached resolve was made from: a file's content (its size and a hash of its bytes: its time is no part of
/// it, a file rewritten as it was still serves), a directory's time (cargo's downloads change it).
#[derive(Debug, PartialEq)]
struct Stamp {
    path: PathBuf,
    /// A directory's modification time; 0 for a file.
    nanos: u128,
    len: u64,
    /// (stage 20) A file's content hash ([`content_hash`]); 0 for a directory.
    hash: u64,
}

impl Stamp {
    fn of(path: &Path) -> Option<Stamp> {
        let m = fs::metadata(path).ok()?;
        if m.is_dir() {
            let nanos = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
            return Some(Stamp { path: path.to_path_buf(), nanos, len: 0, hash: 0 });
        }
        let bytes = fs::read(path).ok()?;
        Some(Stamp { path: path.to_path_buf(), nanos: 0, len: bytes.len() as u64, hash: content_hash(&bytes) })
    }

    /// (stage 20) A file's stamp, or that it isn't there ([`ABSENT`]): current while it still isn't.
    fn of_maybe(path: &Path) -> Stamp {
        Stamp::of(path).unwrap_or(Stamp { path: path.to_path_buf(), nanos: 0, len: ABSENT, hash: 0 })
    }

    fn current(&self) -> bool {
        match Stamp::of(&self.path) {
            Some(s) => s == *self,
            None => self.len == ABSENT,
        }
    }
}

/// (stage 20) FNV-1a of `bytes`: what tells a file's content apart in a [`Stamp`] and keys the cache.
fn content_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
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

/// (stage 20: 4, made from the files alone, no `cargo metadata`; 5, its key in it, files by their content)
const CACHE_HEADER: &str = "kompoz-api-index-graph 5";

impl Graph {
    fn load(dir: &Path) -> Result<Graph, String> {
        let canonical = canonical(dir);
        let sources = Sources::of(&canonical, cargo_home());
        // (stage 20) A downloaded package: its own dependencies, never an app's lock file (see the module's
        // documentation); not kept, as what is built changes between builds.
        if sources.holds(&canonical) {
            let args: Vec<String> = std::env::args().collect();
            return downloaded_graph(&canonical, &sources, &Built::of(&args));
        }
        let lock = workspace_lock(&canonical);
        // (kept by its lock file's path, which the kept file names too: an entry of another key, a hash's
        // collision, is never taken)
        let key = match &lock {
            Some(l) => l.path.display().to_string(),
            None => workspace_root(&canonical).join("Cargo.lock").display().to_string(),
        };
        let cache = cache_path(&key);
        if let Ok(text) = fs::read_to_string(&cache)
            && let Some((kept_key, stamps, graph)) = Graph::read(&text)
            && kept_key == key
            && !stamps.is_empty()
            && stamps.iter().all(Stamp::current)
            && graph.serves(&canonical)
        {
            return Ok(graph);
        }
        let (graph, mut stamps) = Graph::resolve(&canonical, lock.as_ref(), &sources)?;
        if !graph.all {
            stamps.extend(config_stamps(&canonical, sources.home.as_deref()));
            graph.write(&key, &stamps, &cache);
        }
        Ok(graph)
    }

    /// The resolve of the path package in `dir` (canonical): its lock file's, else its workspace's own packages
    /// (see the module's documentation), and what it was made from.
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

    /// A kept resolve: its key, what it was made from and the resolve.
    fn read(text: &str) -> Option<(String, Vec<Stamp>, Graph)> {
        let mut lines = text.lines();
        if lines.next()? != CACHE_HEADER {
            return None;
        }
        let key = unescape(lines.next()?.strip_prefix("key\t")?).into_owned();
        let mut stamps = Vec::new();
        let mut graph = Graph::default();
        for line in lines {
            let f: Vec<&str> = line.split('\t').collect();
            match f[..] {
                ["root", dir] => graph.root = PathBuf::from(unescape(dir).as_ref()),
                ["stamp", path, nanos, len, hash] => stamps.push(Stamp {
                    path: PathBuf::from(unescape(path).as_ref()),
                    nanos: nanos.parse().ok()?,
                    len: len.parse().ok()?,
                    hash: hash.parse().ok()?,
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
        let whole = graph.packages.iter().flat_map(|p| &p.deps).all(|(i, _)| *i < graph.packages.len());
        whole.then_some((key, stamps, graph))
    }

    fn render(&self, key: &str, stamps: &[Stamp]) -> String {
        let mut out = format!("{CACHE_HEADER}\nkey\t{}\nroot\t{}\n", escape(key), escape(&self.root.to_string_lossy()));
        for s in stamps {
            out.push_str(&format!(
                "stamp\t{}\t{}\t{}\t{}\n",
                escape(&s.path.to_string_lossy()),
                s.nanos,
                s.len,
                s.hash
            ));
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
    fn write(&self, key: &str, stamps: &[Stamp], path: &Path) {
        let Some(parent) = path.parent() else { return };
        let _ = fs::create_dir_all(parent);
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        if fs::write(&tmp, self.render(key, stamps)).is_ok() && fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

/// Where a resolve is kept: the temporary directory, by `key` (its lock file's path, and its package's).
fn cache_path(key: &str) -> PathBuf {
    let h = content_hash(format!("{CACHE_HEADER}\n{key}").as_bytes());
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
) -> Result<json::Json, String> {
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
}

/// The lock file of the path package in `dir` (canonical): its workspace's, if there is one.
fn workspace_lock(dir: &Path) -> Option<FoundLock> {
    let root = workspace_root(dir);
    let path = root.join("Cargo.lock");
    path.is_file().then_some(FoundLock { path, root })
}

/// (stage 20) The crates of the build a rustc process is in, as its command line names them: what a downloaded
/// package's dependencies are found among ([`downloaded_graph`]).
#[derive(Debug, Default)]
struct Built {
    /// Whether rustc names the directories of its dependencies (`-L dependency=`): a build by cargo, whose crates
    /// alone count.
    by_cargo: bool,
    /// The packages of the crates `--extern` gives rustc, by the name the code uses: (that name, the package's
    /// directory, canonical).
    externs: Vec<(String, PathBuf)>,
    /// The packages of the crates in those directories (their dep-info files): (name, version, directory,
    /// canonical), each once, in order.
    crates: Vec<(String, Option<Version>, PathBuf)>,
}

impl Built {
    /// What rustc's command line `args` names (the macros run in its process).
    fn of(args: &[String]) -> Built {
        let args = &expand_argfiles(args);
        let dirs = build_dirs(args);
        let mut built = Built { by_cargo: !dirs.is_empty(), ..Built::default() };
        let mut known: Vec<(PathBuf, Option<(String, Option<Version>)>)> = Vec::new();
        let mut package_of = |source: &Path| -> Option<(String, Option<Version>, PathBuf)> {
            // (a path package's sources are relative, to a workspace this process doesn't know: not one)
            if !source.is_absolute() {
                return None;
            }
            let dir = source.ancestors().skip(1).find(|d| d.join("Cargo.toml").is_file())?;
            let dir = canonical(dir);
            let at = match known.iter().position(|(d, _)| *d == dir) {
                Some(at) => at,
                None => {
                    let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
                    let named = package_field(&manifest, "name")
                        .map(|name| (name, package_field(&manifest, "version").and_then(|v| Version::parse(&v).ok())));
                    known.push((dir.clone(), named));
                    known.len() - 1
                }
            };
            let (name, version) = known[at].1.clone()?;
            Some((name, version, dir))
        };
        for d in &dirs {
            for source in dep_info_sources(d) {
                if let Some(found) = package_of(&source)
                    && !built.crates.contains(&found)
                {
                    built.crates.push(found);
                }
            }
        }
        for (name, file) in externs(args) {
            if let Some(source) = dep_info_of(&file).and_then(|d| first_source(&d))
                && let Some((_, _, dir)) = package_of(&source)
            {
                built.externs.push((name, dir));
            }
        }
        built.crates.sort();
        built
    }
}

/// rustc's command line with its argument files read (`@<file>`, one argument a line: cargo passes a long command
/// line so, as Windows limits its length).
fn expand_argfiles(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for a in args {
        match a.strip_prefix('@').and_then(|file| fs::read_to_string(file).ok()) {
            Some(text) => out.extend(text.lines().map(String::from)),
            None => out.push(a.clone()),
        }
    }
    out
}

/// The crates rustc's command line `args` gives it by `--extern <name>=<file>`: (name, file).
fn externs(args: &[String]) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let spec = match a.strip_prefix("--extern=") {
            Some(spec) => spec,
            None if a == "--extern" => match it.next() {
                Some(spec) => spec.as_str(),
                None => break,
            },
            None => continue,
        };
        // (`name=file`; `priv:name=file` and `noprelude:name=file` with an option before it)
        if let Some((name, file)) = spec.split_once('=') {
            let name = name.rsplit(':').next().unwrap_or(name);
            out.push((name.to_string(), PathBuf::from(file)));
        }
    }
    out
}

/// The dep-info file rustc wrote beside a crate's artifact (`libfoo-0123.rmeta` → `foo-0123.d`; a proc-macro's
/// `foo-0123.dll` on Windows, without `lib`), if it is there.
fn dep_info_of(artifact: &Path) -> Option<PathBuf> {
    let dir = artifact.parent()?;
    let stem = artifact.file_stem()?.to_str()?;
    let names = [stem.strip_prefix("lib"), Some(stem)];
    names.into_iter().flatten().map(|n| dir.join(format!("{n}.d"))).find(|p| p.is_file())
}

/// The first source a dep-info file names (the crate's root).
fn first_source(file: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(file).ok()?;
    let first = text.lines().next()?;
    // (`target: source source …`, spaces in a path written `\ `)
    let (_, sources) = first.split_once(": ")?;
    dep_info_paths(sources).into_iter().next().map(PathBuf::from)
}

/// (stage 20) The resolve of a downloaded package (a registry's, a git checkout's, a directory source's): its own
/// dependencies, transitively — never an app's lock file, which its build may not be able to find (a target
/// directory outside the app, the first crates of a build) and which another app sharing the target directory
/// would have otherwise. Each dependency is found:
///
/// - by its path where its manifest gives one (`path = "…"`, or its workspace's `[workspace.dependencies]` for
///   `workspace = true`: a git checkout keeps its repository's workspace): the very package;
/// - else, for the package's own dependencies, as `--extern` gives rustc its crate (the dep-info file beside it
///   names its sources): the very package;
/// - else among the crates of the build (cargo builds every dependency of a crate, and writes its dep-info file,
///   before the crate; one not built isn't compiled for it, and is left out): the package of that name meeting
///   the dependency's version requirement (its `rev`, a git one's), the newest where several do;
/// - and without cargo (no build directories: a tool's process), the same among the downloaded packages on disk
///   (the directory sources of cargo's configuration, `registry/src`, `git/checkouts`).
///
/// Its normal dependencies alone: a downloaded package's tests and examples aren't built.
fn downloaded_graph(dir: &Path, sources: &Sources, built: &Built) -> Result<Graph, String> {
    let manifest = fs::read_to_string(dir.join("Cargo.toml")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = package_field(&manifest, "name").unwrap_or_else(|| package_name(dir));
    let mut graph = Graph { root: dir.to_path_buf(), ..Graph::default() };
    graph.packages.push(Package { name, dir: dir.to_path_buf(), deps: Vec::new() });
    let mut disk = OnDisk::default();
    let mut at = 0;
    while at < graph.packages.len() {
        let here = graph.packages[at].dir.clone();
        let Ok(manifest) = fs::read_to_string(here.join("Cargo.toml")) else {
            at += 1;
            continue;
        };
        let ws = held_workspace_root(&here, sources);
        let inherited = match ws == here {
            true => workspace_entries(&manifest),
            false => workspace_entries(&fs::read_to_string(ws.join("Cargo.toml")).unwrap_or_default()),
        };
        let mut deps: Vec<(usize, u8)> = Vec::new();
        for e in manifest_entries(&manifest, dependency_table).into_iter().filter(|e| e.kind & NORMAL != 0) {
            let from = if e.workspace { inherited.iter().find(|w| w.key == e.key) } else { None };
            let package = e.package.clone().or_else(|| from.and_then(|w| w.package.clone())).unwrap_or(e.key.clone());
            let path = match (&e.path, from.and_then(|w| w.path.as_ref())) {
                (Some(p), _) => Some(here.join(p)),
                (None, Some(p)) => Some(ws.join(p)),
                _ => None,
            };
            let found = match path {
                Some(p) => {
                    let p = canonical(&p);
                    fs::read_to_string(p.join("Cargo.toml"))
                        .ok()
                        .and_then(|m| package_field(&m, "name"))
                        .map(|n| (n, p))
                }
                None => {
                    let wanted = Wanted {
                        package: &package,
                        extern_name: (at == 0).then(|| e.key.replace('-', "_")),
                        version: e.version.as_deref().or(from.and_then(|w| w.version.as_deref())),
                        git: e.git.as_deref().or(from.and_then(|w| w.git.as_deref())),
                        rev: e.rev.as_deref().or(from.and_then(|w| w.rev.as_deref())),
                    };
                    wanted.find(built, sources, &mut disk).map(|d| (package.clone(), d))
                }
            };
            let Some((name, found)) = found else { continue };
            let to = match graph.packages.iter().position(|p| p.dir == found) {
                Some(to) => to,
                None => {
                    graph.packages.push(Package { name, dir: found, deps: Vec::new() });
                    graph.packages.len() - 1
                }
            };
            if !deps.iter().any(|(t, _)| *t == to) {
                deps.push((to, NORMAL));
            }
        }
        graph.packages[at].deps = deps;
        at += 1;
    }
    Ok(graph)
}

/// The root of the workspace a downloaded package in `dir` is in, within what is downloaded (a git checkout's
/// repository); else `dir`.
fn held_workspace_root(dir: &Path, sources: &Sources) -> PathBuf {
    let ws = workspace_root(dir);
    if ws != dir && sources.holds(&canonical(&ws)) { ws } else { dir.to_path_buf() }
}

/// A dependency of a downloaded package without a path, as its manifest wants it.
struct Wanted<'a> {
    package: &'a str,
    /// The name its crate has in the code, for a dependency of the package being compiled (rustc's `--extern`).
    extern_name: Option<String>,
    version: Option<&'a str>,
    git: Option<&'a str>,
    rev: Option<&'a str>,
}

impl Wanted<'_> {
    /// Its package's directory (see [`downloaded_graph`]).
    fn find(&self, built: &Built, sources: &Sources, disk: &mut OnDisk) -> Option<PathBuf> {
        if let Some(name) = &self.extern_name
            && let Some((_, dir)) = built.externs.iter().find(|(n, _)| n == name)
        {
            return Some(dir.clone());
        }
        let candidates: Vec<(Option<Version>, PathBuf)> = if built.by_cargo {
            built.crates.iter().filter(|(n, _, _)| n == self.package).map(|(_, v, d)| (v.clone(), d.clone())).collect()
        } else {
            disk.packages(sources, self.package, self.git)
        };
        let req = self.version.and_then(|r| VersionReq::parse(r).ok());
        candidates
            .into_iter()
            .filter(|(v, _)| match (&req, v) {
                (Some(req), Some(v)) => req.matches(v),
                _ => true,
            })
            .filter(|(_, d)| self.rev.is_none_or(|rev| in_checkout_of(d, rev)))
            // (the newest; of one version, the first by its path)
            .max_by(|(va, da), (vb, db)| va.cmp(vb).then_with(|| db.cmp(da)))
            .map(|(_, d)| d)
    }
}

/// Whether the package in `dir` is in a git checkout of revision `rev` (`git/checkouts/<repository>/<short>/…`, the
/// revision starting with the short one).
fn in_checkout_of(dir: &Path, rev: &str) -> bool {
    let parts: Vec<&str> = dir.iter().filter_map(|c| c.to_str()).collect();
    parts.windows(4).any(|w| w[0] == "git" && w[1] == "checkouts" && w[3].len() >= 7 && rev.starts_with(w[3]))
}

/// (stage 20) The downloaded packages on disk, for a tool's process (no cargo build to find them among): listed once
/// per directory.
#[derive(Default)]
struct OnDisk {
    listed: Vec<(PathBuf, Vec<PathBuf>)>,
}

impl OnDisk {
    /// The subdirectories of `dir`, sorted (listed once).
    fn list(&mut self, dir: &Path) -> &[PathBuf] {
        let at = match self.listed.iter().position(|(d, _)| d == dir) {
            Some(at) => at,
            None => {
                let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
                    .map(|entries| entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
                    .unwrap_or_default();
                dirs.sort();
                self.listed.push((dir.to_path_buf(), dirs));
                self.listed.len() - 1
            }
        };
        &self.listed[at].1
    }

    /// The downloaded packages named `package`: (version, directory, canonical) — a directory source's (`<name>`,
    /// `<name>-<version>`), `registry/src`'s, and for a git dependency (`git`: its repository) its checkouts'.
    fn packages(&mut self, sources: &Sources, package: &str, git: Option<&str>) -> Vec<(Option<Version>, PathBuf)> {
        let named = |d: &Path| {
            let manifest = fs::read_to_string(d.join("Cargo.toml")).ok()?;
            (package_field(&manifest, "name").as_deref() == Some(package))
                .then(|| (package_field(&manifest, "version").and_then(|v| Version::parse(&v).ok()), canonical(d)))
        };
        let prefix = format!("{package}-");
        let leaf_is =
            |d: &Path| d.file_name().and_then(|n| n.to_str()).is_some_and(|n| n == package || n.starts_with(&prefix));
        let mut out = Vec::new();
        let mut tops: Vec<PathBuf> = sources.vendored.clone();
        if let Some(home) = &sources.home {
            tops.extend(self.list(&home.join("registry").join("src")).to_vec());
        }
        for top in tops {
            let found: Vec<PathBuf> = self.list(&top).iter().filter(|d| leaf_is(d)).cloned().collect();
            out.extend(found.iter().filter_map(|d| named(d)));
        }
        if let (Some(url), Some(home)) = (git, &sources.home) {
            // (cargo's checkouts of a repository: `<its last path segment>-<hash>/<short revision>/`)
            let repo = url.trim_end_matches('/').rsplit('/').next().unwrap_or(url).trim_end_matches(".git");
            let repo_prefix = format!("{}-", repo.to_lowercase());
            let repos: Vec<PathBuf> = self
                .list(&home.join("git").join("checkouts"))
                .iter()
                .filter(|d| {
                    d.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_lowercase().starts_with(&repo_prefix))
                })
                .cloned()
                .collect();
            for r in repos {
                for checkout in self.list(&r).to_vec() {
                    out.extend(in_checkout(&checkout, package).and_then(|d| named(&d)));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// The directory of the package named `name` in a git checkout: breadth first, not deeper than four.
fn in_checkout(checkout: &Path, name: &str) -> Option<PathBuf> {
    let subdirs = |dir: &Path| -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
            .map(|entries| entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect())
            .unwrap_or_default();
        dirs.sort();
        dirs
    };
    let mut level = vec![checkout.to_path_buf()];
    for _ in 0..5 {
        if let Some(found) = level.iter().find(|d| {
            fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|m| package_field(&m, "name").as_deref() == Some(name))
        }) {
            return Some(found.clone());
        }
        level = level
            .iter()
            .flat_map(|d| subdirs(d))
            .filter(|d| {
                let n = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
                !n.starts_with('.') && n != "target"
            })
            .collect();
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
    files.iter().filter_map(|f| first_source(f)).collect()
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
            if short.len() >= 7
                && revision.starts_with(short)
                && let Some(found) = in_checkout(&checkout, &p.name)
            {
                return Some(found);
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
pub fn locked_metadata(manifest: &Path) -> Result<json::Json, String> {
    cargo_metadata_in(manifest.parent().filter(|d| d.is_dir()), manifest, &["--locked"], cargo_home().as_deref())
}

/// The workspace's own packages (read from the manifests: [`path_packages`]), without their dependencies: every one
/// counts.
fn no_deps(dir: &Path, sources: &Sources) -> Result<Graph, String> {
    let root = workspace_root(dir);
    let mut graph = Graph { all: true, root: canonical(&root), ..Graph::default() };
    for p in path_packages(&root, sources)? {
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
        let stamps = vec![Stamp::of(&lock).unwrap(), Stamp::of(&a).unwrap()];
        let path = d.join("cache.txt");
        graph.write("the key", &stamps, &path);
        let (key, read_stamps, read) = Graph::read(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((key.as_str(), &read_stamps, &read), ("the key", &stamps, &graph));
        assert!(read_stamps.iter().all(Stamp::current));
        // ((stage 20) a file by its content: written again as it was, it still serves; changed, even to the same
        // size, it doesn't)
        fs::write(&lock, "# lock\n").unwrap();
        assert!(read_stamps.iter().all(Stamp::current));
        fs::write(&lock, "# loch\n").unwrap();
        assert!(!read_stamps.iter().all(Stamp::current));
        assert!(Graph::read("something else\n").is_none());
        // (an older format, or a damaged entry: not taken)
        let text = fs::read_to_string(&path).unwrap();
        assert!(Graph::read(&text.replace(CACHE_HEADER, "kompoz-api-index-graph 4")).is_none());
        assert!(Graph::read(&text.replacen("stamp\t", "stamp\tx\t", 1)).is_none());
        assert!(Graph::read(&text.replace("0:2", "7:2")).is_none());
        // (each key its own file)
        assert_ne!(cache_path("/a/Cargo.lock"), cache_path("/b/Cargo.lock"));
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
        graph.write("k", &before, &path);
        let (_, read, _) = Graph::read(&fs::read_to_string(&path).unwrap()).unwrap();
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

    /// The workspace's own resolve: kompoz-api-index is a package of it, its closure kompoz-archive (the one
    /// dependency of it with a Kotlin syntax, for its zip reader) and itself.
    #[test]
    fn this_workspace() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let graph = Graph::load(dir).unwrap();
        assert!(graph.packages.iter().any(|p| p.name == "kompoz-api-index"));
        let found = graph.closure(dir);
        assert!(found.iter().any(|f| f.package == "kompoz-archive"), "{found:?}");
        let ours = ["kompoz-api-index", "kompoz-archive"];
        assert!(found.iter().all(|f| ours.contains(&f.package.as_str())), "{found:?}");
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
        let lock = workspace_lock(&app).expect("the app's lock file");
        assert!(lock.path == app.join("Cargo.lock"));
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
        graph.write("k", &stamps, &path);
        let (_, _, read) = Graph::read(&fs::read_to_string(&path).unwrap()).unwrap();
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

    /// The fragments' packages of `graph`'s closure from `dir`, by name.
    fn closure_names(graph: &Graph, dir: &Path) -> Vec<String> {
        graph.closure(dir).into_iter().map(|f| f.package).collect()
    }

    /// A dep-info file of a crate of `package` (its root `src/lib.rs`) in `deps`, as rustc writes it beside the
    /// crate's artifacts: `<crate>-<hash>.d`.
    fn dep_info(deps: &Path, krate: &str, hash: &str, package: &Path) {
        fs::create_dir_all(deps).unwrap();
        let rmeta = deps.join(format!("lib{krate}-{hash}.rmeta"));
        // (the sources joined as paths: on Windows a canonical path is a verbatim one, `\\?\C:\…`, where `/` isn't
        // a separator — rustc names the sources as cargo gives them, never so)
        let src = package.join("src");
        let (lib, more) = (src.join("lib.rs"), src.join("more.rs"));
        fs::write(
            deps.join(format!("{krate}-{hash}.d")),
            format!("{}: {} {}\n\n{}:\n", rmeta.display(), lib.display(), more.display(), lib.display()),
        )
        .unwrap();
    }

    /// (stage 20, Tını's cold build) A git checkout's crate compiled for an app (the macros in it) resolves its own
    /// dependencies — its repository's workspace's path ones, the very packages —, whatever the build has compiled
    /// so far (a cold build in a target directory outside the app: nothing), whatever another checkout of the
    /// repository built in the same target directory left, with cargo or without: never an app's lock file.
    #[test]
    fn a_git_checkouts_crate_resolves_its_own_dependencies() {
        let d = tree("checkout");
        let home = d.join("home");
        let repo = home.join("git/checkouts/kompozr-0123456789abcdef");
        let checkout = repo.join("abcdef0");
        fs::create_dir_all(&checkout).unwrap();
        fs::write(
            checkout.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"0.4.0\"\n\n\
             [workspace.dependencies]\nk-core = { path = \"crates/core\", version = \"0.4.0\" }\nparking = \"1\"\n",
        )
        .unwrap();
        write_package(&checkout.join("crates/core"), "[package]\nname = \"k-core\"\nversion.workspace = true\n", true);
        write_package(
            &checkout.join("crates/ui"),
            "[package]\nname = \"k-ui\"\nversion.workspace = true\n\n[dependencies]\nk-core.workspace = true\n\
             parking.workspace = true\n\n[dev-dependencies]\nk-test = { path = \"../test\" }\n",
            true,
        );
        write_package(
            &checkout.join("crates/m3"),
            "[package]\nname = \"k-m3\"\nversion.workspace = true\n\n[dependencies]\nui = { path = \"../ui\", package = \"k-ui\", version = \"0.4.0\" }\n",
            true,
        );
        write_package(&checkout.join("crates/test"), "[package]\nname = \"k-test\"\nversion.workspace = true\n", true);
        write_package(
            &checkout.join("crates/other"),
            "[package]\nname = \"k-other\"\nversion.workspace = true\n",
            true,
        );
        // (another revision of the repository, of the same version, built before in the same target directory)
        let old = repo.join("fedcba9");
        write_package(&old.join("crates/core"), "[package]\nname = \"k-core\"\nversion = \"0.4.0\"\n", true);
        write_package(&old.join("crates/ui"), "[package]\nname = \"k-ui\"\nversion = \"0.4.0\"\n", true);
        let registry = home.join("registry/src/index.crates.io-0000000000000000");
        write_package(&registry.join("parking-1.0.0"), "[package]\nname = \"parking\"\nversion = \"1.0.0\"\n", false);
        // (the app, its lock file and its target directory elsewhere: not read)
        let app = d.join("app");
        write_package(&app, "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[workspace]\n", true);
        fs::write(app.join("Cargo.lock"), "version = 4\n").unwrap();
        let home = fs::canonicalize(&home).unwrap();
        let checkout = fs::canonicalize(&checkout).unwrap();
        let sources = Sources { home: Some(home.clone()), ..Sources::default() };
        let m3 = checkout.join("crates/m3");
        assert!(sources.holds(&m3) && in_checkout_of(&m3, "abcdef0123") && !in_checkout_of(&m3, "fedcba9876"));
        let deps = d.join("target/debug/deps");
        fs::create_dir_all(&deps).unwrap();
        let args = vec!["rustc".to_string(), "-L".into(), format!("dependency={}", deps.display())];
        // (a cold build: nothing built yet but what m3 depends on — here not even that)
        let cold = downloaded_graph(&m3, &sources, &Built::of(&args)).unwrap();
        assert_eq!(closure_names(&cold, &m3), ["k-core", "k-m3", "k-ui"]);
        assert!(!cold.all && cold.root == m3);
        // (the same with what was built: m3's dependencies, the old checkout's crates, the third party)
        dep_info(&deps, "k_core", "1111", &checkout.join("crates/core"));
        dep_info(&deps, "k_ui", "2222", &checkout.join("crates/ui"));
        dep_info(&deps, "k_core", "3333", &fs::canonicalize(old.join("crates/core")).unwrap());
        dep_info(&deps, "k_ui", "4444", &fs::canonicalize(old.join("crates/ui")).unwrap());
        dep_info(&deps, "parking", "5555", &fs::canonicalize(registry.join("parking-1.0.0")).unwrap());
        let warm = downloaded_graph(&m3, &sources, &Built::of(&args)).unwrap();
        assert_eq!(closure_names(&warm, &m3), ["k-core", "k-m3", "k-ui"]);
        assert!(warm.closure(&m3).iter().all(|f| f.dir.starts_with(&checkout)));
        assert!(warm.packages.iter().any(|p| p.name == "parking"));
        // (without cargo: a tool's process)
        let tool = downloaded_graph(&m3, &sources, &Built::default()).unwrap();
        assert_eq!(closure_names(&tool, &m3), ["k-core", "k-m3", "k-ui"]);
        // (the same through `Graph::load`'s rules: the cache isn't involved, nothing is written)
        assert_eq!(held_workspace_root(&m3, &sources), checkout);
        let _ = fs::remove_dir_all(&d);
    }

    /// (stage 20) A registry's crate (a directory source's the same) compiled for an app: its dependencies without a
    /// path are the crates cargo gives rustc (`--extern`, by the dep-info file beside each), else the build's crates
    /// of their names meeting their requirements, the newest; without cargo the downloaded packages on disk.
    #[test]
    fn a_registry_crate_finds_its_dependencies_among_the_builds_crates() {
        let d = tree("registry");
        let home = d.join("home");
        let registry = home.join("registry/src/index.crates.io-0000000000000000");
        let lib = registry.join("lib-1.0.0");
        write_package(
            &lib,
            "[package]\nname = \"lib\"\nversion = \"1.0.0\"\n\n[dependencies.dep]\nversion = \"1\"\n\n\
             [dependencies]\nrenamed = { package = \"dep2\", version = \"0.3\" }\n\n[dev-dependencies]\ndevdep = \"1\"\n",
            true,
        );
        for (name, version) in
            [("dep", "1.0.0"), ("dep", "1.2.0"), ("dep", "2.0.0"), ("dep2", "0.3.1"), ("devdep", "1.0.0")]
        {
            write_package(
                &registry.join(format!("{name}-{version}")),
                &format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n"),
                true,
            );
        }
        let home = fs::canonicalize(&home).unwrap();
        let registry = fs::canonicalize(&registry).unwrap();
        let lib = registry.join("lib-1.0.0");
        let sources = Sources { home: Some(home.clone()), ..Sources::default() };
        let deps = d.join("target/debug/deps");
        dep_info(&deps, "dep", "aaaa", &registry.join("dep-1.0.0"));
        dep_info(&deps, "dep", "bbbb", &registry.join("dep-2.0.0"));
        dep_info(&deps, "dep2", "cccc", &registry.join("dep2-0.3.1"));
        let args = vec!["rustc".to_string(), "-L".into(), format!("dependency={}", deps.display())];
        let dirs = |g: &Graph| g.closure(&lib).into_iter().map(|f| f.dir).collect::<Vec<_>>();
        // (built: dep 1.0.0, the one meeting `1`; 1.2.0 is on disk but not built; no dev-dependency)
        let built = downloaded_graph(&lib, &sources, &Built::of(&args)).unwrap();
        assert_eq!(dirs(&built), [registry.join("dep-1.0.0"), registry.join("dep2-0.3.1"), lib.clone()]);
        // (`--extern`: the very crate, by the name the code uses)
        let mut with_extern = args.clone();
        with_extern.extend(["--extern".to_string(), format!("dep={}", deps.join("libdep-aaaa.rmeta").display())]);
        with_extern.push(format!("--extern=renamed={}", deps.join("libdep2-cccc.rmeta").display()));
        let exact = Built::of(&with_extern);
        assert_eq!(exact.externs.len(), 2);
        assert_eq!(exact.externs[1], ("renamed".to_string(), registry.join("dep2-0.3.1")));
        assert_eq!(dirs(&downloaded_graph(&lib, &sources, &exact).unwrap()), dirs(&built));
        // (without cargo: on disk, the newest meeting `1`)
        let tool = downloaded_graph(&lib, &sources, &Built::default()).unwrap();
        assert_eq!(dirs(&tool), [registry.join("dep-1.2.0"), registry.join("dep2-0.3.1"), lib.clone()]);
        // (a directory source's: `<name>`, `<name>-<version>`)
        let vendor = d.join("vendor");
        write_package(
            &vendor.join("lib"),
            "[package]\nname = \"lib\"\nversion = \"1.0.0\"\n\n[dependencies]\ndep = \"1\"\n",
            true,
        );
        write_package(&vendor.join("dep"), "[package]\nname = \"dep\"\nversion = \"1.0.0\"\n", true);
        write_package(&vendor.join("dep-2.0.0"), "[package]\nname = \"dep\"\nversion = \"2.0.0\"\n", true);
        let vendor = fs::canonicalize(&vendor).unwrap();
        let vendored = Sources { home: None, vendored: vec![vendor.clone()], patches: Vec::new() };
        let g = downloaded_graph(&vendor.join("lib"), &vendored, &Built::default()).unwrap();
        let found: Vec<PathBuf> = g.closure(&vendor.join("lib")).into_iter().map(|f| f.dir).collect();
        assert_eq!(found, [vendor.join("dep"), vendor.join("lib")]);
        let locked =
            Locked { name: "dep".into(), version: "1.0.0".into(), source: Some(CRATES_IO.into()), deps: vec![] };
        assert_eq!(downloaded(&vendored, &locked), Some(vendor.join("dep")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn rustcs_crates_and_a_dependencys_requirement() {
        let args: Vec<String> =
            ["rustc", "--extern", "a=/t/liba-1.rmeta", "--extern=noprelude:b=/t/b-2.dll", "--extern", "c"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        let d = tree("argfile");
        let file = d.join("args");
        fs::write(&file, "-L\ndependency=/t/deps\n--extern\nx=/t/libx-1.rmeta\n").unwrap();
        let expanded = expand_argfiles(&["rustc".to_string(), format!("@{}", file.display()), "-L".into()]);
        assert_eq!(build_dirs(&expanded), [PathBuf::from("/t/deps")]);
        assert_eq!(externs(&expanded), [("x".to_string(), PathBuf::from("/t/libx-1.rmeta"))]);
        let _ = fs::remove_dir_all(&d);
        assert_eq!(
            externs(&args),
            [("a".to_string(), PathBuf::from("/t/liba-1.rmeta")), ("b".to_string(), PathBuf::from("/t/b-2.dll"))]
        );
        let m = "[dependencies]\na = \"1.2\"\nb = { version = \"0.3\", features = [\"x\"] }\n\
                 g = { git = \"https://example.org/r.git\", rev = \"0123abc\" }\n\n[dependencies.t]\nversion = \"2\"\n";
        let entries = manifest_entries(m, dependency_table);
        let of = |k: &str| entries.iter().find(|e| e.key == k).unwrap();
        assert_eq!(of("a").version.as_deref(), Some("1.2"));
        assert_eq!(of("b").version.as_deref(), Some("0.3"));
        assert_eq!(
            (of("g").git.as_deref(), of("g").rev.as_deref()),
            (Some("https://example.org/r.git"), Some("0123abc"))
        );
        assert_eq!(of("t").version.as_deref(), Some("2"));
    }
}
