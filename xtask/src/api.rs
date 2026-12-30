//! (stage 20) `cargo xtask api [--base <tag>] [--list]`: the API-break check — the public API of every KompozR
//! package, under each feature set of the umbrella's matrix (`features::combinations`: the core, each feature alone,
//! the key combinations, `full`), compared with the last release's (the newest `v*` tag that isn't this commit's).
//! Our own, with no tool to install: rustdoc's JSON (`--output-format json`, on the pinned nightly the web's jobs use,
//! [`TOOLCHAIN`]) read into each public path's signature ([`render`]), the re-exports resolved across the crates
//! ([`flatten`]), and the two compared path by path.
//!
//! A break is a path the release had and this tree hasn't (removed; behind a feature it didn't need: "gated"), or one
//! whose signature changed (a function's parameters, a struct's private fields, a trait impl's bounds …). The promise
//! (CONTRIBUTING.md, "The stable API"; Compose's: nothing goes without a deprecation first): what a release has stays
//! until a breaking release (0.x: the next minor one), and goes only after it was `#[deprecated]` in a release. So:
//! - a path `#[deprecated]` in the release (it, or the item it is a member of) may be removed, gated or changed:
//!   counted as "deprecated in the release", the breaking step its deprecation announced;
//! - any other break fails the check unless it is acknowledged in [`BREAKS`] (`xtask/api-breaks.txt`): a pattern of
//!   the paths (naming at least one segment: no pattern of wildcards alone) and why, reviewed with the change — the
//!   escape for a real case (a platform's API gone, a layer moved), not for skipping the deprecation; the file names
//!   the release it is against and is started anew after each release;
//! - a path deprecated since the release is counted too ([`Changes::deprecated`]: a minor step of its package's for
//!   `cargo xtask versions --propose`, its removal a later release's);
//! - a package with breaks must take a breaking version when it is released (`cargo xtask versions --propose`
//!   proposes it from this comparison, [`changes`]; `--set` sets one): while its version is still the release's, it
//!   is said ("its next release breaks: 0.4.0"); once it isn't, a version the release's is compatible with (0.3.1
//!   after 0.3.0) fails.
//!
//! Each tree (this one, and the release's, extracted from the tag under `target/api/<tag>/src`) is documented once
//! per distinct package configuration: the packages without features of their own in one `cargo doc`, the umbrella
//! and the packages with features (icons' themes, media's codecs, the GPU's backends …) per feature set, as the
//! umbrella's feature set resolves them with those packages selected beside it (`cargo tree`, the same packages and
//! features as the `cargo doc`: each selected package also has its default features). Their JSON is kept under the
//! tree's target directory (`target/api/<tree>/json`) by package, features and the package's files' stamp: a later
//! run documents a package again only when its sources or features changed. The whole report is written to `target/api/report.txt`; CI's api job runs it (the history's tags
//! fetched). The API checked is Linux's (the host's cfg): what only another OS has is not compared.

mod render;
pub mod semver;

use kompoz_api_index::json::{self, Json};
use render::{Entry, Node, RawCrate, Reexport};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

/// The acknowledged breaks since the last release.
pub const BREAKS: &str = "xtask/api-breaks.txt";
/// The toolchain rustdoc's JSON is made with (the web's pinned nightly: CI installs it for the web's jobs);
/// `KOMPOZ_API_TOOLCHAIN` names another.
pub(crate) const TOOLCHAIN: &str = "nightly-2026-11-13";
/// The JSON format [`render`] reads (rustdoc's `format_version`).
const FORMAT: f64 = 61.0;
const UMBRELLA: &str = "kompoz";

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let Some(p) = Prepared::new(root, args, "api")? else { return Ok(()) };
    let mut report = Report::default();
    compare(&p.head, &p.cur, &p.release, &p.old, &mut report)?;
    report.finish(root, &p.acks, &p.head, &p.release, &p.combos, &root.join("target/api/report.txt"))
}

/// Both trees documented under the feature sets (`api` and `semver` share it, and its kept JSON).
struct Prepared {
    combos: Vec<Vec<String>>,
    acks: Acks,
    head: Tree,
    cur: Docs,
    release: Tree,
    old: Docs,
}

impl Prepared {
    /// `None` when there is nothing to compare (no release; `--list` printed the feature sets).
    fn new(root: &Path, args: &[&str], task: &str) -> Result<Option<Prepared>, String> {
        let mut base = None;
        let mut list = false;
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match *a {
                "--base" => base = Some(it.next().ok_or("--base <tag>")?.to_string()),
                "--list" => list = true,
                other => return Err(format!("{task}: unknown argument {other} (--base <tag>, --list)")),
            }
        }
        let Some(tag) = base.or_else(|| last_release(root)) else {
            println!("{task}: no release (a v* tag) to compare with: `git fetch --tags`");
            return Ok(None);
        };
        if list {
            let combos = crate::features::combinations(root)?;
            println!("{task}: this tree's API against {tag}'s, under {} feature sets of the umbrella", combos.len());
            for (i, c) in combos.iter().enumerate() {
                println!("{:3} {}", i + 1, combo_name(c));
            }
            return Ok(None);
        }
        // (the acknowledgements are of the last release's breaks: judged before anything is documented)
        let acks = Acks::read(root)?;
        if acks.base != tag {
            return Err(format!(
                "{task}: {BREAKS} acknowledges the breaks since {}, and the last release is {tag}: those were its \
                 breaks — start the file anew (`base {tag}`, no entries)",
                acks.base
            ));
        }
        Prepared::open(root, &tag, task).map(Some)
    }

    /// Both trees documented, this one and `tag`'s (the acknowledgements read, not judged).
    fn open(root: &Path, tag: &str, task: &str) -> Result<Prepared, String> {
        let combos = crate::features::combinations(root)?;
        let acks = Acks::read(root)?;
        println!("{task}: this tree's API against {tag}'s, under {} feature sets of the umbrella", combos.len());
        let toolchain = std::env::var("KOMPOZ_API_TOOLCHAIN").unwrap_or_else(|_| TOOLCHAIN.to_string());
        let api = root.join("target/api");
        let head = Tree::open(root.to_path_buf(), api.join("head"), "this tree", &toolchain)?;
        let release_dir = extract(root, tag, &api.join(tag))?;
        let release = Tree::open(release_dir, api.join(tag).join("target"), tag, &toolchain)?;

        let cur = head.document(&combos)?;
        let release_features = release.umbrella_features();
        let release_combos: Vec<Vec<String>> =
            combos.iter().map(|c| c.iter().filter(|f| release_features.contains(*f)).cloned().collect()).collect();
        let old = release.document(&release_combos)?;
        Ok(Prepared { combos, acks, head, cur, release, old })
    }
}

/// (stage 20) What `cargo xtask versions --propose` reads of the public API against a release, by package name: each
/// package's breaks (the api check's and cargo-semver-checks', acknowledged or not, a deprecated path's removal too:
/// each needs a breaking version) and how many of them are of paths deprecated in the release, how many paths it has
/// that the release hadn't, and how many it deprecated since. A package the release hadn't is in none.
#[derive(Debug, Default)]
pub struct Changes {
    pub breaks: BTreeMap<String, usize>,
    pub deprecated_broken: BTreeMap<String, usize>,
    pub added: BTreeMap<String, usize>,
    pub deprecated: BTreeMap<String, usize>,
}

/// [`Changes`] of this tree against `tag`, both trees documented as `cargo xtask api` and `semver` document them
/// (their JSON kept under `target/api/`: after those tasks nothing is documented again).
pub fn changes(root: &Path, tag: &str) -> Result<Changes, String> {
    let p = Prepared::open(root, tag, "versions")?;
    let mut report = Report::default();
    compare(&p.head, &p.cur, &p.release, &p.old, &mut report)?;
    let mut out = Changes { added: report.added, deprecated: report.deprecated, ..Changes::default() };
    for (path, what) in report.breaks.keys() {
        let package = path[0].replace('_', "-");
        *out.breaks.entry(package.clone()).or_default() += 1;
        if what.deprecated() {
            *out.deprecated_broken.entry(package).or_default() += 1;
        }
    }
    let (breaks, deprecated) = semver::breaks(root, &p)?;
    for (package, n) in breaks {
        *out.breaks.entry(package).or_default() += n;
    }
    for (package, n) in deprecated {
        *out.deprecated_broken.entry(package).or_default() += n;
    }
    Ok(out)
}

fn combo_name(c: &[String]) -> String {
    if c.is_empty() { "kompoz (the core)".into() } else { format!("kompoz --features {}", c.join(",")) }
}

/// The newest `v*` tag (by version) that isn't on this commit.
fn last_release(root: &Path) -> Option<String> {
    let out = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    };
    let here: BTreeSet<String> = out(&["tag", "--points-at", "HEAD"])?.lines().map(String::from).collect();
    out(&["tag", "--list", "v*", "--sort=-v:refname"])?
        .lines()
        .map(str::trim)
        .find(|t| !t.is_empty() && !here.contains(*t))
        .map(String::from)
}

/// The tag's tree under `dir/src` (`git archive`), made once per commit.
fn extract(root: &Path, tag: &str, dir: &Path) -> Result<PathBuf, String> {
    let commit = Command::new("git")
        .args(["rev-parse", &format!("{tag}^{{commit}}")])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !commit.status.success() {
        return Err(format!("api: no tag {tag} (`git fetch --tags`)"));
    }
    let commit = String::from_utf8_lossy(&commit.stdout).trim().to_string();
    let src = dir.join("src");
    let marker = dir.join("src.commit");
    if src.is_dir() && fs::read_to_string(&marker).is_ok_and(|m| m.trim() == commit) {
        return Ok(src);
    }
    let _ = fs::remove_dir_all(&src);
    fs::create_dir_all(&src).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut archive = Command::new("git")
        .args(["archive", "--format=tar", &commit])
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git archive: {e}"))?;
    let stdout = archive.stdout.take().ok_or("git archive: no output")?;
    let tar = Command::new("tar").arg("-x").arg("-C").arg(&src).stdin(stdout).status();
    let archived = archive.wait().map_err(|e| format!("git archive: {e}"))?;
    match tar {
        Ok(s) if s.success() && archived.success() => {}
        Ok(_) | Err(_) => return Err(format!("api: extracting {tag} into {} failed", src.display())),
    }
    fs::write(&marker, &commit).map_err(|e| format!("{}: {e}", marker.display()))?;
    Ok(src)
}

/// A workspace package of a tree.
struct Pkg {
    version: String,
    /// It has features of its own (documented per feature set).
    features: bool,
    /// Its API is promised: a published library or core package with a library target (not a tool, an example,
    /// xtask).
    api: bool,
    umbrella_features: BTreeSet<String>,
    /// Its folder (its manifest's).
    dir: PathBuf,
}

/// A tree documented: this checkout or a release's.
struct Tree {
    dir: PathBuf,
    target: PathBuf,
    label: String,
    toolchain: String,
    pkgs: BTreeMap<String, Pkg>,
}

/// A package's configuration in a feature set: its features, comma-joined.
type Config = BTreeMap<String, String>;

/// What a tree's documentation gave: each feature set's packages and their configuration, and each configuration's
/// API.
struct Docs {
    graphs: Vec<Config>,
    raws: HashMap<(String, String), Rc<Raw>>,
    /// Each configuration's JSON (what `semver` gives cargo-semver-checks).
    files: HashMap<(String, String), PathBuf>,
}

/// A package's own API with its items shared (a re-export shares a node).
struct Raw {
    items: BTreeMap<Vec<String>, Rc<Node>>,
    reexports: Vec<Reexport>,
    public_of: HashMap<Vec<String>, Vec<String>>,
}

impl From<RawCrate> for Raw {
    fn from(r: RawCrate) -> Raw {
        Raw {
            items: r.items.into_iter().map(|(k, v)| (k, Rc::new(v))).collect(),
            reexports: r.reexports,
            public_of: r.public_of,
        }
    }
}

impl Tree {
    fn open(dir: PathBuf, target: PathBuf, label: &str, toolchain: &str) -> Result<Tree, String> {
        let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .args(["metadata", "--format-version", "1", "--no-deps", "--offline"])
            .current_dir(&dir)
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !out.status.success() {
            return Err(format!("{label}: cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        let meta = json::parse(&String::from_utf8_lossy(&out.stdout))?;
        let mut pkgs = BTreeMap::new();
        for p in meta.get("packages").as_array() {
            let name = p.get("name").as_str().unwrap_or_default().to_string();
            let manifest = p.get("manifest_path").as_str().unwrap_or_default().replace('\\', "/");
            let publish = !matches!(p.get("publish"), Json::Array(a) if a.is_empty());
            let lib = p
                .get("targets")
                .as_array()
                .iter()
                .any(|t| t.get("kind").strings().iter().any(|k| k == "lib" || k == "proc-macro" || k == "rlib"));
            let tool = p.get("metadata").get("kompoz").get("part").as_str() == Some("tool")
                || manifest.contains("/editors/")
                || manifest.contains("/examples/")
                || name == "xtask";
            let features = match p.get("features") {
                Json::Object(m) => m.iter().map(|(k, _)| k.clone()).collect::<BTreeSet<String>>(),
                _ => BTreeSet::new(),
            };
            pkgs.insert(
                name,
                Pkg {
                    version: p.get("version").as_str().unwrap_or_default().to_string(),
                    features: !features.is_empty(),
                    api: publish && lib && !tool,
                    umbrella_features: features,
                    dir: Path::new(&manifest).parent().map(Path::to_path_buf).unwrap_or_default(),
                },
            );
        }
        if !pkgs.contains_key(UMBRELLA) {
            return Err(format!("{label}: no {UMBRELLA} package"));
        }
        Ok(Tree { dir, target, label: label.to_string(), toolchain: toolchain.to_string(), pkgs })
    }

    fn umbrella_features(&self) -> BTreeSet<String> {
        self.pkgs.get(UMBRELLA).map(|p| p.umbrella_features.clone()).unwrap_or_default()
    }

    fn cargo(&self) -> Command {
        // (rustup's cargo for the toolchain, not the one running this task)
        let mut c = Command::new("cargo");
        c.current_dir(&self.dir)
            .env_remove("RUSTUP_TOOLCHAIN")
            .env_remove("CARGO")
            .env_remove("RUSTC")
            .env_remove("RUSTDOC")
            // (CI's `-D warnings` is its builds', not this documentation's: rustdoc reads the code as it is)
            .env_remove("RUSTFLAGS")
            .env("CARGO_TERM_COLOR", "never")
            .arg(format!("+{}", self.toolchain));
        c
    }

    /// The workspace packages the umbrella's feature set builds, with their features (`cargo tree`).
    fn graph(&self, features: &[String], roots: &[String]) -> Result<Config, String> {
        let mut c = self.cargo();
        c.args(["tree", "-p", UMBRELLA, "-e", "normal", "--prefix", "none", "-f", "{p}|{f}"]);
        for p in roots {
            c.args(["-p", p]);
        }
        if !features.is_empty() {
            c.args(["--features", &features.join(",")]);
        }
        let out = c.output().map_err(|e| format!("cargo tree: {e}"))?;
        if !out.status.success() {
            return Err(format!("{}: cargo tree: {}", self.label, String::from_utf8_lossy(&out.stderr).trim()));
        }
        let mut graph = Config::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((p, f)) = line.split_once('|') else { continue };
            let name = p.split_whitespace().next().unwrap_or_default();
            if self.pkgs.get(name).is_some_and(|p| p.api) {
                graph.insert(name.to_string(), f.trim_end_matches(" (*)").trim().to_string());
            }
        }
        Ok(graph)
    }

    /// Every feature set's packages documented and read.
    fn document(&self, combos: &[Vec<String>]) -> Result<Docs, String> {
        let mut graphs = Vec::new();
        for c in combos {
            // (resolved as cargo doc resolves it: the umbrella and its packages with features selected together,
            // each of those a root with its default features)
            let first = self.graph(c, &[])?;
            let roots: Vec<String> =
                first.keys().filter(|n| self.pkgs[*n].features && *n != UMBRELLA).cloned().collect();
            graphs.push(self.graph(c, &roots)?);
        }
        let mut raws: HashMap<(String, String), Rc<Raw>> = HashMap::new();
        let mut files: HashMap<(String, String), PathBuf> = HashMap::new();
        let store = self.target.join("json");
        fs::create_dir_all(&store).map_err(|e| format!("{}: {e}", store.display()))?;
        // (the packages without features of their own: one configuration each, one cargo doc)
        let plain: BTreeSet<String> =
            graphs.iter().flat_map(|g| g.keys()).filter(|n| !self.pkgs[*n].features).cloned().collect();
        println!("api: {}: documenting {} packages without features", self.label, plain.len());
        self.doc(&plain.iter().cloned().collect::<Vec<_>>(), &[])?;
        for name in &plain {
            raws.insert((name.clone(), String::new()), Rc::new(self.read(&self.json(name))?));
            files.insert((name.clone(), String::new()), self.json(name));
        }
        // (the umbrella and the packages with features: per feature set, each configuration once)
        let stamps: HashMap<&str, u64> =
            self.pkgs.iter().filter(|(_, p)| p.features).map(|(n, p)| (n.as_str(), stamp(&p.dir))).collect();
        // (a configuration's JSON is kept by its package, its features and its folder's files' sizes and times: an
        // earlier run's is used while the package's sources are as they were; by a hash of the features, as `full`'s
        // list is longer than a file name may be)
        let kept = |name: &str, f: &str| store.join(format!("{name}@{:016x}-{:016x}.json", fnv(f), stamps[name]));
        for (i, (c, g)) in combos.iter().zip(&graphs).enumerate() {
            let featured: Vec<(String, String)> =
                g.iter().filter(|(n, _)| self.pkgs[*n].features).map(|(n, f)| (n.clone(), f.clone())).collect();
            let missing: Vec<&(String, String)> = featured
                .iter()
                .filter(|(n, f)| !raws.contains_key(&(n.clone(), f.clone())) && !kept(n, f).is_file())
                .collect();
            if !missing.is_empty() {
                println!("api: {}: [{}/{}] {}", self.label, i + 1, combos.len(), combo_name(c));
                // (the same packages and features the graph was resolved with; a missing configuration's JSON
                // removed first, so that cargo documents it whatever configuration its last output was)
                for (name, _) in &missing {
                    let _ = fs::remove_file(self.json(name));
                }
                let roots: Vec<String> = featured.iter().map(|(n, _)| n.clone()).collect();
                self.doc(&roots, c)?;
                for (name, f) in &missing {
                    let kept = kept(name, f);
                    fs::copy(self.json(name), &kept).map_err(|e| format!("{}: {e}", kept.display()))?;
                }
            }
            for k in featured {
                if let std::collections::hash_map::Entry::Vacant(e) = raws.entry(k) {
                    let file = kept(&e.key().0, &e.key().1);
                    let raw = self.read(&file)?;
                    files.insert(e.key().clone(), file);
                    e.insert(Rc::new(raw));
                }
            }
        }
        Ok(Docs { graphs, raws, files })
    }

    fn json(&self, name: &str) -> PathBuf {
        self.target.join("doc").join(format!("{}.json", name.replace('-', "_")))
    }

    /// `cargo doc` of these packages (their libraries, as JSON) with the umbrella's features; the packages it
    /// documented (the others were up to date).
    fn doc(&self, packages: &[String], features: &[String]) -> Result<BTreeSet<String>, String> {
        if packages.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut c = self.cargo();
        c.args(["doc", "--no-deps", "--lib", "--locked"])
            .env("CARGO_TARGET_DIR", &self.target)
            .env("RUSTDOCFLAGS", "-Zunstable-options --output-format json --cap-lints allow");
        for p in packages {
            c.args(["-p", p]);
        }
        if !features.is_empty() {
            c.args(["--features", &features.join(",")]);
        }
        let out = c.stdout(Stdio::inherit()).output().map_err(|e| format!("cargo doc: {e}"))?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            return Err(format!("{}: cargo doc failed:\n{stderr}", self.label));
        }
        Ok(stderr
            .lines()
            .filter_map(|l| l.trim().strip_prefix("Documenting "))
            .filter_map(|l| l.split_whitespace().next())
            .map(String::from)
            .collect())
    }

    fn read(&self, path: &Path) -> Result<Raw, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc = json::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(v) = doc.get("format_version").as_f64()
            && v != FORMAT
        {
            println!(
                "api: {}: rustdoc's JSON format {v}, this reader's is {FORMAT} (toolchain {}): check what it reads",
                path.display(),
                self.toolchain
            );
        }
        Ok(render::read(&doc).map_err(|e| format!("{}: {e}", path.display()))?.into())
    }
}

/// A package's sources' stamp: its folder's files (but `target/` and hidden ones), their paths, sizes and times.
fn stamp(dir: &Path) -> u64 {
    let mut files = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let path = e.path();
            if name.starts_with('.') || name == "target" {
                continue;
            }
            match e.metadata() {
                Ok(m) if m.is_dir() => todo.push(path),
                Ok(m) => {
                    let time = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                    files.push(format!("{}|{}|{:?}", path.display(), m.len(), time));
                }
                Err(_) => {}
            }
        }
    }
    files.sort();
    fnv(&files.join("\n"))
}

/// FNV-1a of a text: a configuration's file name.
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// A package's public paths with what each re-export resolved to: (node, borrowed) — borrowed where it is another
/// package's item re-exported (its signature is checked where it is defined; here only that it is there).
type Flat = BTreeMap<Vec<String>, (Rc<Node>, bool)>;

/// Flattens packages of one feature set: each package's own items and its re-exports resolved, memoized by the
/// configurations they read.
struct Flattener<'a> {
    docs: &'a Docs,
    /// A package's Rust name (`kompoz_ui`) → its package name.
    names: HashMap<String, String>,
    memo: HashMap<String, Rc<Flat>>,
    pub unresolved: BTreeSet<String>,
}

impl<'a> Flattener<'a> {
    fn new(docs: &'a Docs, tree: &Tree) -> Flattener<'a> {
        Flattener {
            docs,
            names: tree.pkgs.keys().map(|n| (n.replace('-', "_"), n.clone())).collect(),
            memo: HashMap::new(),
            unresolved: BTreeSet::new(),
        }
    }

    fn raw(&self, name: &str, config: &Config) -> Option<Rc<Raw>> {
        let f = config.get(name)?;
        self.docs.raws.get(&(name.to_string(), f.clone())).cloned()
    }

    /// The configurations a package's flattening reads: its own and those of the packages it re-exports from.
    fn key(&self, name: &str, config: &Config) -> String {
        let mut seen = BTreeSet::new();
        let mut todo = vec![name.to_string()];
        while let Some(n) = todo.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            if let Some(raw) = self.raw(&n, config) {
                for r in &raw.reexports {
                    if let Some(p) = self.names.get(&r.krate)
                        && config.contains_key(p)
                    {
                        todo.push(p.clone());
                    }
                }
            }
        }
        seen.iter()
            .map(|n| format!("{n}@{}", config.get(n).map(String::as_str).unwrap_or("")))
            .collect::<Vec<_>>()
            .join(";")
    }

    fn flatten(&mut self, name: &str, config: &Config, stack: &mut Vec<String>) -> Rc<Flat> {
        let key = self.key(name, config);
        if let Some(f) = self.memo.get(&key) {
            return f.clone();
        }
        let Some(raw) = self.raw(name, config) else { return Rc::new(Flat::new()) };
        stack.push(name.to_string());
        let mut flat: Flat = raw.items.iter().map(|(k, v)| (k.clone(), (v.clone(), false))).collect();
        let (named, globs): (Vec<&Reexport>, Vec<&Reexport>) = raw.reexports.iter().partition(|r| !r.glob);
        // (the names a module has of its own or by name: a glob's never shadow them)
        let mut own: BTreeSet<Vec<String>> = flat.keys().cloned().collect();
        own.extend(named.iter().map(|r| r.at.clone()));
        for r in named.into_iter().chain(globs) {
            let target = self.names.get(&r.krate).filter(|p| config.contains_key(*p) && !stack.contains(*p)).cloned();
            let Some(target) = target else {
                // (a crate outside KompozR's API, or one this feature set doesn't build: what it is, by name)
                let mut at = r.at.clone();
                if r.glob {
                    at.push("*".into());
                }
                let sig = format!("{}::{}{}", r.krate, r.source.join("::"), if r.glob { "::*" } else { "" });
                let node = Node { entry: Entry { kind: "use", sig, deprecated: false }, members: BTreeMap::new() };
                flat.entry(at).or_insert((Rc::new(node), true));
                continue;
            };
            let tf = self.flatten(&target, config, stack);
            let traw = self.raw(&target, config);
            let src = if r.source.is_empty() || tf.contains_key(&r.source) {
                r.source.clone()
            } else if let Some(p) = traw.as_ref().and_then(|t| t.public_of.get(&r.definition)) {
                p.clone()
            } else if tf.contains_key(&r.definition) {
                r.definition.clone()
            } else {
                r.source.clone()
            };
            let whole = r.glob || src.is_empty() || tf.get(&src).is_some_and(|(n, _)| n.entry.kind == "mod");
            if !whole {
                match tf.get(&src) {
                    Some((n, _)) => {
                        flat.entry(r.at.clone()).or_insert((n.clone(), true));
                    }
                    None => {
                        self.unresolved.insert(format!(
                            "{name}: {} = {}::{}",
                            r.at.join("::"),
                            r.krate,
                            src.join("::")
                        ));
                    }
                }
                continue;
            }
            if !r.glob && !r.at.is_empty() {
                let module = Node {
                    entry: Entry { kind: "mod", sig: String::new(), deprecated: false },
                    members: BTreeMap::new(),
                };
                flat.entry(r.at.clone()).or_insert((Rc::new(module), true));
            }
            for (p, (n, _)) in tf.range(src.clone()..).take_while(|(p, _)| p.starts_with(&src)) {
                if p.len() == src.len() {
                    continue;
                }
                let mut at = r.at.clone();
                at.extend(p[src.len()..].iter().cloned());
                if r.glob && own.contains(&at[..r.at.len() + 1]) {
                    continue;
                }
                flat.entry(at).or_insert((n.clone(), true));
            }
        }
        stack.pop();
        let flat = Rc::new(flat);
        self.memo.insert(key, flat.clone());
        flat
    }
}

/// What changed at a path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    /// It is gone (it was `deprecated` in the release, or not).
    Removed {
        kind: String,
        deprecated: bool,
    },
    /// It is there only with more features of the umbrella (it is with `full`).
    Gated {
        kind: String,
        deprecated: bool,
    },
    Changed {
        old: String,
        new: String,
        deprecated: bool,
    },
    /// The whole package is gone.
    Package,
}

impl What {
    fn class(&self) -> &'static str {
        match self {
            What::Removed { .. } => "removed",
            What::Gated { .. } => "gated",
            What::Changed { .. } => "changed",
            What::Package => "removed",
        }
    }

    /// Whether the path was `#[deprecated]` in the release (it, or the item it is a member of): its break is the
    /// one its deprecation announced.
    fn deprecated(&self) -> bool {
        match self {
            What::Removed { deprecated, .. } | What::Gated { deprecated, .. } | What::Changed { deprecated, .. } => {
                *deprecated
            }
            What::Package => false,
        }
    }

    fn describe(&self) -> String {
        let was = if self.deprecated() { ", deprecated in the release" } else { "" };
        match self {
            What::Removed { kind, .. } => format!("removed ({kind}{was})"),
            What::Gated { kind, .. } => format!("needs a feature now ({kind}: there with `full`{was})"),
            What::Changed { old, new, .. } => format!("changed{was}: {old}  →  {new}"),
            What::Package => "the package is gone".into(),
        }
    }
}

#[derive(Default)]
struct Report {
    /// Each break and the feature sets (indexes) it is in.
    breaks: BTreeMap<(Vec<String>, What), BTreeSet<usize>>,
    /// Each package's feature sets (where it is compared).
    compared: BTreeMap<String, BTreeSet<usize>>,
    /// Packages with paths the release hadn't.
    added: BTreeMap<String, usize>,
    /// Packages with paths `#[deprecated]` since the release.
    deprecated: BTreeMap<String, usize>,
    unresolved: BTreeSet<String>,
}

fn entry_sig(e: &Entry) -> String {
    if e.sig.is_empty() { e.kind.to_string() } else { format!("{} {}", e.kind, e.sig) }
}

/// The release's paths against this tree's, per feature set and package.
fn compare(head: &Tree, cur: &Docs, release: &Tree, old: &Docs, report: &mut Report) -> Result<(), String> {
    let mut fc = Flattener::new(cur, head);
    let mut fo = Flattener::new(old, release);
    let full = cur.graphs.last().cloned().unwrap_or_default();
    // (each package's paths with every feature: a path gone from a feature set but there is gated)
    let mut with_full: HashMap<String, Rc<Flat>> = HashMap::new();
    for name in full.keys() {
        with_full.insert(name.clone(), fc.flatten(name, &full, &mut Vec::new()));
    }
    let mut done: HashMap<(String, String), Vec<(Vec<String>, What)>> = HashMap::new();
    let mut members_memo: HashMap<(usize, usize), Vec<(String, What)>> = HashMap::new();
    for (i, (gc, go)) in cur.graphs.iter().zip(&old.graphs).enumerate() {
        for name in gc.keys().filter(|n| go.contains_key(*n)) {
            report.compared.entry(name.clone()).or_default().insert(i);
            let pair = (fc.key(name, gc), fo.key(name, go));
            if !done.contains_key(&pair) {
                let c = fc.flatten(name, gc, &mut Vec::new());
                let o = fo.flatten(name, go, &mut Vec::new());
                let all = with_full.get(name).cloned().unwrap_or_else(|| c.clone());
                let Diff { breaks, added, deprecated } = diff(&o, &c, &all, &mut members_memo);
                if added > 0 {
                    *report.added.entry(name.clone()).or_default() += added;
                }
                if deprecated > 0 {
                    *report.deprecated.entry(name.clone()).or_default() += deprecated;
                }
                let crate_name = name.replace('-', "_");
                let breaks = breaks
                    .into_iter()
                    .map(|(p, w)| {
                        let mut full = vec![crate_name.clone()];
                        full.extend(p);
                        (full, w)
                    })
                    .collect();
                done.insert(pair.clone(), breaks);
            }
            for b in &done[&pair] {
                report.breaks.entry(b.clone()).or_default().insert(i);
            }
        }
    }
    // (packages of the release no feature set of this tree has)
    let now: BTreeSet<&String> = cur.graphs.iter().flat_map(|g| g.keys()).collect();
    let then: BTreeSet<&String> = old.graphs.iter().flat_map(|g| g.keys()).collect();
    for gone in then.difference(&now) {
        if head.pkgs.get(*gone).is_some_and(|p| p.api) {
            continue;
        }
        report.breaks.entry((vec![gone.replace('-', "_")], What::Package)).or_default().insert(0);
        report.compared.entry((*gone).clone()).or_default().insert(0);
    }
    report.unresolved.extend(fc.unresolved);
    report.unresolved.extend(fo.unresolved.into_iter().map(|u| format!("(release) {u}")));
    Ok(())
}

/// What [`diff`] found.
struct Diff {
    breaks: Vec<(Vec<String>, What)>,
    /// How many paths (and members) are new.
    added: usize,
    /// How many paths (and members of items that weren't) are `#[deprecated]` now and weren't.
    deprecated: usize,
}

/// The breaks from `old` to `new` (`all`: the package's paths with every feature), how many paths are new and how
/// many were deprecated.
fn diff(old: &Flat, new: &Flat, all: &Flat, memo: &mut HashMap<(usize, usize), Vec<(String, What)>>) -> Diff {
    let mut out = Vec::new();
    let mut deprecated = 0;
    for (path, (o, o_borrowed)) in old {
        let was = o.entry.deprecated;
        let Some((n, n_borrowed)) = new.get(path) else {
            let kind = o.entry.kind.to_string();
            out.push((
                path.clone(),
                if all.contains_key(path) {
                    What::Gated { kind, deprecated: was }
                } else {
                    What::Removed { kind, deprecated: was }
                },
            ));
            continue;
        };
        if o.entry.kind != n.entry.kind {
            out.push((
                path.clone(),
                What::Changed { old: entry_sig(&o.entry), new: entry_sig(&n.entry), deprecated: was },
            ));
            continue;
        }
        // (a re-export of another package's item on both sides: compared where it is defined)
        if *o_borrowed && *n_borrowed {
            continue;
        }
        if o.entry.sig != n.entry.sig {
            out.push((
                path.clone(),
                What::Changed { old: entry_sig(&o.entry), new: entry_sig(&n.entry), deprecated: was },
            ));
        }
        let newly = !was && n.entry.deprecated;
        if newly {
            deprecated += 1;
        }
        // (a member deprecated by itself; one of an item deprecated now is the item's)
        if !newly {
            deprecated += o
                .members
                .iter()
                .filter(|(name, oe)| !oe.deprecated && n.members.get(*name).is_some_and(|ne| ne.deprecated))
                .count();
        }
        let key = (Rc::as_ptr(o) as usize, Rc::as_ptr(n) as usize);
        let members = memo.entry(key).or_insert_with(|| {
            let mut m = Vec::new();
            for (name, oe) in &o.members {
                let deprecated = oe.deprecated || was;
                match n.members.get(name) {
                    None => m.push((name.clone(), What::Removed { kind: oe.kind.to_string(), deprecated })),
                    Some(ne) if ne.kind != oe.kind || ne.sig != oe.sig => {
                        m.push((name.clone(), What::Changed { old: entry_sig(oe), new: entry_sig(ne), deprecated }))
                    }
                    Some(_) => {}
                }
            }
            m
        });
        for (name, w) in members.iter() {
            let mut p = path.clone();
            p.push(name.clone());
            out.push((p, w.clone()));
        }
    }
    let added = new.keys().filter(|p| !old.contains_key(*p)).count()
        + new
            .iter()
            .filter_map(|(p, (n, _))| {
                old.get(p).map(|(o, _)| n.members.keys().filter(|m| !o.members.contains_key(*m)).count())
            })
            .sum::<usize>();
    Diff { breaks: out, added, deprecated }
}

/// `xtask/api-breaks.txt`: the release it is against and the acknowledged breaks.
struct Acks {
    base: String,
    entries: Vec<Ack>,
}

struct Ack {
    class: String,
    pattern: Vec<String>,
    reason: String,
    line: usize,
}

impl Acks {
    fn read(root: &Path) -> Result<Acks, String> {
        let text = fs::read_to_string(root.join(BREAKS)).map_err(|e| format!("{BREAKS}: {e}"))?;
        Acks::parse(&text)
    }

    fn parse(text: &str) -> Result<Acks, String> {
        let mut base = None;
        let mut entries = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut words = line.splitn(3, char::is_whitespace);
            let first = words.next().unwrap_or_default();
            if first == "base" {
                base = words.next().map(String::from);
                continue;
            }
            let (Some(pattern), Some(reason)) = (words.next(), words.next().map(str::trim).filter(|r| !r.is_empty()))
            else {
                return Err(format!("{BREAKS}:{}: `<class> <pattern> <reason>`", i + 1));
            };
            if !matches!(first, "removed" | "gated" | "changed" | "any")
                && !first.strip_prefix(semver::CLASS).is_some_and(|lint| !lint.is_empty())
            {
                return Err(format!(
                    "{BREAKS}:{}: {first}? (removed, gated, changed, any or {}<lint>)",
                    i + 1,
                    semver::CLASS
                ));
            }
            let pattern: Vec<String> = pattern.split("::").map(String::from).collect();
            if pattern.iter().all(|s| s.chars().all(|c| c == '*')) {
                return Err(format!(
                    "{BREAKS}:{}: `{}` names no path: a pattern names what it acknowledges (a crate, a module …), \
                     wildcards alone would let any break through",
                    i + 1,
                    pattern.join("::")
                ));
            }
            entries.push(Ack { class: first.to_string(), pattern, reason: reason.to_string(), line: i + 1 });
        }
        Ok(Acks { base: base.ok_or_else(|| format!("{BREAKS}: no `base <tag>` line"))?, entries })
    }

    /// The first entry that acknowledges this break.
    fn find(&self, path: &[String], what: &What) -> Option<usize> {
        self.entries.iter().position(|a| (a.class == "any" || a.class == what.class()) && matches(&a.pattern, path))
    }
}

/// A path pattern: `*` in a segment any text, a `**` segment any number of segments.
fn matches(pattern: &[String], path: &[String]) -> bool {
    match pattern.first() {
        None => path.is_empty(),
        Some(p) if p == "**" => (0..=path.len()).any(|i| matches(&pattern[1..], &path[i..])),
        Some(p) => !path.is_empty() && segment(p, &path[0]) && matches(&pattern[1..], &path[1..]),
    }
}

fn segment(p: &str, s: &str) -> bool {
    match p.split_once('*') {
        None => p == s,
        Some((head, rest)) => {
            let Some(s) = s.strip_prefix(head) else { return false };
            (0..=s.len()).filter(|i| s.is_char_boundary(*i)).any(|i| segment(rest, &s[i..]))
        }
    }
}

/// (major, minor, patch) of a version (its pre-release left out).
fn triple(v: &str) -> (u64, u64, u64) {
    let mut it = v.split(['.', '-', '+']).map(|p| p.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// Whether Cargo takes `new` for a requirement of `old` (the leftmost non-zero part the same).
fn compatible(old: &str, new: &str) -> bool {
    let (o, n) = (triple(old), triple(new));
    if o.0 > 0 {
        o.0 == n.0
    } else if o.1 > 0 {
        n.0 == 0 && o.1 == n.1
    } else {
        n == o
    }
}

/// A package with breaks takes a breaking version when it is released: said while its version is still the
/// release's, an error once it is one Cargo takes for the release's (`what`: what the count is of).
fn versions(
    task: &str,
    breaking: &BTreeMap<String, usize>,
    head: &Tree,
    release: &Tree,
    what: &str,
    errors: &mut Vec<String>,
) {
    for (package, n) in breaking {
        let Some(was) = release.pkgs.get(package).map(|p| p.version.clone()) else { continue };
        let Some(now) = head.pkgs.get(package).map(|p| p.version.clone()) else {
            println!("{task}: {package} {was}: gone ({n} {what})");
            continue;
        };
        if now == was {
            let (a, b, _) = triple(&was);
            let next = if a > 0 { format!("{}.0.0", a + 1) } else { format!("0.{}.0", b + 1) };
            println!("{task}: {package} {was}: {n} {what}: its next release is a breaking one ({next})");
        } else if compatible(&was, &now) {
            errors.push(format!(
                "{package} {now}: {n} {what} against {was} ({}), and Cargo takes {now} for {was}: give it a breaking \
                 version (`cargo xtask versions --set …`)",
                release.label
            ));
        }
    }
}

impl Report {
    fn finish(
        self,
        root: &Path,
        acks: &Acks,
        head: &Tree,
        release: &Tree,
        combos: &[Vec<String>],
        out: &Path,
    ) -> Result<(), String> {
        let mut text = String::new();
        let mut used = vec![0usize; acks.entries.len()];
        let mut unacknowledged = Vec::new();
        let mut breaking: BTreeMap<String, usize> = BTreeMap::new();
        let mut deprecated_removals = 0;
        for ((path, what), sets) in &self.breaks {
            let package = path[0].replace('_', "-");
            *breaking.entry(package.clone()).or_default() += 1;
            let compared = self.compared.get(&package).map(BTreeSet::len).unwrap_or(0);
            let where_ = if sets.len() >= compared {
                String::new()
            } else {
                let names: Vec<String> = sets.iter().take(4).map(|i| combo_name(&combos[*i])).collect();
                let more = if sets.len() > 4 { format!(" and {} more", sets.len() - 4) } else { String::new() };
                format!(" [with {}{more}]", names.join("; "))
            };
            let line = format!("{} {}{where_}", path.join("::"), what.describe());
            let verdict = if what.deprecated() {
                deprecated_removals += 1;
                "deprecated".to_string()
            } else if let Some(a) = acks.find(path, what) {
                used[a] += 1;
                format!("{BREAKS}:{}", acks.entries[a].line)
            } else {
                unacknowledged.push(line.clone());
                "NOT ACKNOWLEDGED".to_string()
            };
            let _ = writeln!(text, "{line}    ({verdict})");
        }
        let _ = writeln!(text, "\nUnresolved re-exports:");
        for u in &self.unresolved {
            let _ = writeln!(text, "  {u}");
        }
        if let Some(dir) = out.parent() {
            let _ = fs::create_dir_all(dir);
        }
        fs::write(out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
        let rel = out.strip_prefix(root).unwrap_or(out).display().to_string();
        println!(
            "api: {} breaks against {} ({} acknowledged, {} deprecated in the release and removed or changed, {} \
             not acknowledged); every one in {rel}",
            self.breaks.len(),
            release.label,
            self.breaks.len() - unacknowledged.len() - deprecated_removals,
            deprecated_removals,
            unacknowledged.len()
        );
        if !self.unresolved.is_empty() {
            println!("api: {} re-exports not resolved (listed in {rel})", self.unresolved.len());
        }
        let mut errors = Vec::new();
        versions("api", &breaking, head, release, "breaks", &mut errors);
        // (a package of 1.0 or later with new paths takes a minor version at least)
        for (package, n) in &self.added {
            let (Some(was), Some(now)) = (release.pkgs.get(package), head.pkgs.get(package)) else { continue };
            let (o, v) = (triple(&was.version), triple(&now.version));
            if o.0 > 0 && v != o && (v.0, v.1) == (o.0, o.1) {
                errors.push(format!(
                    "{package} {}: {n} new paths since {} ({}): a minor version at least",
                    now.version, was.version, release.label
                ));
            }
        }
        // (a cargo-semver-checks lint's entries are `semver`'s to check)
        for (a, n) in acks.entries.iter().zip(&used).filter(|(a, _)| !a.class.starts_with(semver::CLASS)) {
            if *n == 0 {
                errors.push(format!(
                    "{BREAKS}:{}: `{} {}` acknowledges nothing: remove it ({})",
                    a.line,
                    a.class,
                    a.pattern.join("::"),
                    a.reason
                ));
            }
        }
        if !unacknowledged.is_empty() {
            let shown = 200.min(unacknowledged.len());
            errors.push(format!(
                "{} breaks against {} not acknowledged, of paths that weren't deprecated in it: keep the API and \
                 deprecate it first (`#[deprecated(note = \"use …\")]`: released deprecated, it may go in a later \
                 breaking release), or, for a real case only, acknowledge them in {BREAKS} with why \
                 (`<removed|gated|changed|any> <path pattern> <why>`) for a breaking release:\n  {}{}",
                unacknowledged.len(),
                release.label,
                unacknowledged[..shown].join("\n  "),
                if shown < unacknowledged.len() {
                    format!("\n  … and {} more ({rel})", unacknowledged.len() - shown)
                } else {
                    String::new()
                }
            ));
        }
        if errors.is_empty() { Ok(()) } else { Err(format!("api:\n{}", errors.join("\n"))) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Vec<String> {
        s.split("::").map(String::from).collect()
    }

    #[test]
    fn patterns_match_paths() {
        assert!(matches(&p("kompoz_platform::media::**"), &p("kompoz_platform::media::player::Player::play")));
        assert!(matches(&p("kompoz_platform::media::**"), &p("kompoz_platform::media")));
        assert!(!matches(&p("kompoz_platform::media::**"), &p("kompoz_platform::mediax")));
        assert!(matches(&p("kompoz::prelude::Media*"), &p("kompoz::prelude::MediaPlayer")));
        assert!(!matches(&p("kompoz::prelude::Media*"), &p("kompoz::prelude::MediaPlayer::play")));
        assert!(matches(&p("**::impl Send"), &p("kompoz_ui::Modifier::impl Send")));
    }

    #[test]
    fn versions_compatible_as_cargo_takes_them() {
        assert!(compatible("0.3.0", "0.3.1"));
        assert!(!compatible("0.3.0", "0.4.0"));
        assert!(compatible("1.2.0", "1.9.0"));
        assert!(!compatible("1.2.0", "2.0.0"));
        assert!(!compatible("0.0.1", "0.0.2"));
    }

    #[test]
    fn acknowledgements_parse_and_find() {
        let a = Acks::parse(
            "# comment\nbase v0.3.0\nremoved kompoz_platform::media::** the media moved to kompoz-media\n\
             gated kompoz::** the libraries are features\n",
        )
        .unwrap();
        assert_eq!(a.base, "v0.3.0");
        let removed = What::Removed { kind: "fn".into(), deprecated: false };
        assert_eq!(a.find(&p("kompoz_platform::media::play"), &removed), Some(0));
        assert_eq!(a.find(&p("kompoz::prelude::Button"), &removed), None, "gated only");
        assert_eq!(
            a.find(&p("kompoz::prelude::Button"), &What::Gated { kind: "fn".into(), deprecated: false }),
            Some(1)
        );
        assert!(Acks::parse("base v1\nremoved a::b\n").is_err(), "a reason is required");
        assert!(Acks::parse("base v1\nany ** everything\n").err().unwrap().contains("names no path"));
        assert!(Acks::parse("base v1\nchanged *::** everything\n").is_err());
    }

    #[test]
    fn a_diff_finds_removals_changes_and_gated_paths() {
        let node = |kind: &'static str, sig: &str, members: &[(&str, &str)]| {
            Rc::new(Node {
                entry: Entry { kind, sig: sig.into(), deprecated: false },
                members: members
                    .iter()
                    .map(|(n, s)| (n.to_string(), Entry { kind: "fn", sig: s.to_string(), deprecated: false }))
                    .collect(),
            })
        };
        let mut old = Flat::new();
        old.insert(p("A"), (node("struct", "{ }", &[("f", "(&Self)"), ("g", "(&Self)")]), false));
        old.insert(p("b"), (node("fn", "(u8)", &[]), false));
        old.insert(p("C"), (node("struct", "{ }", &[]), false));
        let mut new = Flat::new();
        new.insert(p("A"), (node("struct", "{ }", &[("f", "(&Self, u8)"), ("h", "(&Self)")]), false));
        new.insert(p("b"), (node("fn", "(u8)", &[]), false));
        let mut all = new.clone();
        all.insert(p("C"), (node("struct", "{ }", &[]), false));
        let d = diff(&old, &new, &all, &mut HashMap::new());
        let got: Vec<(String, &'static str)> = d.breaks.iter().map(|(p, w)| (p.join("::"), w.class())).collect();
        assert_eq!(got, [("A::f".to_string(), "changed"), ("A::g".into(), "removed"), ("C".into(), "gated")]);
        assert!(d.breaks.iter().all(|(_, w)| !w.deprecated()));
        assert_eq!((d.added, d.deprecated), (1, 0));
    }

    #[test]
    fn what_was_deprecated_may_break_and_a_deprecation_is_counted() {
        let entry = |kind: &'static str, sig: &str, deprecated: bool| Entry { kind, sig: sig.into(), deprecated };
        let node = |sig: &str, deprecated: bool, members: &[(&str, &str, bool)]| {
            Rc::new(Node {
                entry: entry("fn", sig, deprecated),
                members: members.iter().map(|(n, s, d)| (n.to_string(), entry("fn", s, *d))).collect(),
            })
        };
        let mut old = Flat::new();
        old.insert(p("gone"), (node("()", true, &[]), false));
        old.insert(p("changed"), (node("(u8)", true, &[]), false));
        old.insert(p("Kept"), (node("()", false, &[("m", "()", true), ("n", "()", false), ("o", "()", false)]), false));
        old.insert(p("now"), (node("()", false, &[("x", "()", false)]), false));
        old.insert(p("plain"), (node("()", false, &[]), false));
        let mut new = Flat::new();
        new.insert(p("changed"), (node("(u16)", false, &[]), false));
        new.insert(p("Kept"), (node("()", false, &[("n", "(u8)", false), ("o", "()", true)]), false));
        new.insert(p("now"), (node("()", true, &[("x", "()", true)]), false));
        let all = new.clone();
        let d = diff(&old, &new, &all, &mut HashMap::new());
        let got: Vec<(String, &'static str, bool)> =
            d.breaks.iter().map(|(p, w)| (p.join("::"), w.class(), w.deprecated())).collect();
        assert_eq!(
            got,
            [
                ("Kept::m".to_string(), "removed", true),
                ("Kept::n".into(), "changed", false),
                ("changed".into(), "changed", true),
                ("gone".into(), "removed", true),
                ("plain".into(), "removed", false),
            ]
        );
        // (deprecated since the release: `now` (its member with it) and `Kept::o`)
        assert_eq!(d.deprecated, 2);
        assert_eq!(
            What::Changed { old: "fn (u8)".into(), new: "fn (u16)".into(), deprecated: true }.describe(),
            "changed, deprecated in the release: fn (u8)  →  fn (u16)"
        );
    }
}
