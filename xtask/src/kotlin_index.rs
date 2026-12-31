//! `cargo xtask kotlin-index [--check]`: the API index, from the workspace's sources (read with syn, nothing
//! compiled), into files that are committed. (stage 20 WP-IDX) Each package's part is its own, a fragment in its
//! `kompoz-index/` (the format, and how a build finds the fragments of the packages it depends on:
//! crates/core/kompoz-api-index), plain text read at macro time, no Rust compiled of it:
//!
//! - `kompoz-index/macros.txt`, what the macros read (its format and its writer:
//!   `crates/core/kompoz-macros/src/api_index.rs`, shared here by `#[path]`): every `#[named]` and `#[kompozable]`
//!   function and every `#[named]` impl's method with a defaulted or `#[memoized]` parameter, of every target of every
//!   package, with which of their parameters have defaults and which are memoized;
//! - `kompoz-index/kotlin.txt`, what the Kotlin syntax's generator reads (its types:
//!   `crates/core/kompoz-kotlin/src/index/mod.rs`, read by its `load`): the public API of the crates Kotlin code calls — functions,
//!   methods, extension traits' methods, associated functions, properties (`#[derive(KotlinProperties)]`), value
//!   objects (`Modifier`, `LocalDensity`), constants and enum entries (`Color::Red`, `TextAlign::Center`) — each
//!   with its Kotlin name (Rust's in camelCase, or what a doc line ``Kotlin: `name(…)` `` says), its parameters in
//!   order (types as text, defaults: Rust's `#[default(…)]` or Kotlin's from the doc line), lambdas' arities,
//!   receivers (`impl Fn(&mut DrawScope)`) and whether they suspend, and whether it suspends (`async fn`, a
//!   future returned), is `#[kompozable]` or `#[named]` or a `const fn`, or takes Kotlin's overloads as a tuple
//!   (`Color(args: impl ColorArgs)`, each overload an `impl ColorArgs for (…)` with its own doc line); what types
//!   deref to and the interfaces they implement (`DEREFS`), the types Kotlin names otherwise (`TYPES`: a struct's
//!   doc line ``Kotlin: `Arrangement.Absolute` ``); closures' aliases written out in the parameters of their types
//!   (`Callback` → `Rc<dyn Fn()>`); the items a file's own `macro_rules!` makes of a type's name
//!   (`transforms!(DrawScope)`), expanded; the fun interfaces (a trait implemented for the closures of one signature), with the lambda their SAM
//!   constructor takes; the parameters suspending twins bound by a narrower trait than their functions do, with the
//!   types each trait is implemented for (`TWIN_BOUNDS`: Kotlin's overloads taking their lambda `crossinline`).
//!
//! - the umbrella's (`libraries`, from crates/core/kompoz/libraries.txt):
//!   `crates/core/kompoz/kompoz-index/umbrella.txt` (each crate's library and feature, the prelude's picks, every
//!   library's names), `crates/core/kompoz/src/prelude_picks.rs` and `crates/core/kompoz/src/libraries.rs` (the
//!   features' markers); the prelude checked additive.
//!
//! `--check` builds them all and fails if what is committed differs, or a fragment is left of a package that has
//! none now (CI).

use crate::api_index::{self, Entry, Kind as EntryKind, LambdaParam, LambdaShape, Scope};
use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use syn::visit::Visit;
use syn::{
    Attribute, Expr, Fields, FnArg, GenericParam, Generics, ImplItem, Item, ItemImpl, ReturnType, Signature, TraitItem,
    Type, TypeParamBound, Visibility, WherePredicate,
};

/// The crates Kotlin code calls into: their library's public API goes into the Kotlin index.
const API_CRATES: &[&str] = &[
    "kompoz-runtime",
    "kompoz-coroutines",
    "kompoz-graphics",
    "kompoz-text",
    "kompoz-ui",
    "kompoz-animation",
    "kompoz-animation-graphics",
    "kompoz-foundation",
    "kompoz-material-ripple",
    "kompoz-material3-ripple",
    "kompoz-material3",
    // (its icons are the generator's rule, `Icons.<theme>.<name>`, not items: what its `icons!` makes isn't read)
    "kompoz-material-icons-core",
    // (WP8: adaptive)
    "kompoz-material3-adaptive",
    "kompoz-material3-adaptive-navigation-suite",
    // (stage 13: lifecycles, navigation)
    "kompoz-lifecycle",
    "kompoz-navigation",
    // (stage 13 WP-E: navigation events)
    "kompoz-navigationevent",
    // (stage 13 WP-R: resources, Coil's AsyncImage)
    "kompoz-resources",
    "kompoz-coil",
    // (stage 13 WP4: Navigation 3)
    "kompoz-navigation3",
    // (stage 16 C1: mikepenz's Markdown renderer, Compose Rich Editor)
    "kompoz-markdown",
    "kompoz-richtext",
    // (stage 16 C1: ChipTextField, compose-sonner, compose-placeholder, compose-shimmer, Compose Unstyled)
    "kompoz-chiptextfield",
    "kompoz-placeholder",
    "kompoz-shimmer",
    "kompoz-sonner",
    "kompoz-unstyled",
    // (stage 16: compose-webview-multiplatform's WebView)
    "kompoz-webview",
    // (stage 16 C2: Reorderable, SplitPane, Jewel's LazyTree, compose-data-table)
    "kompoz-reorderable",
    "kompoz-splitpane",
    "kompoz-jewel",
    "kompoz-datatable",
    "kompoz-vico",
    // (stage 16 C2: telephoto's zoomable, compose-ratingbar, KotStep, compose-fluent-ui's BreadcrumbBar,
    // colorpicker-compose)
    "kompoz-zoomable",
    "kompoz-ratingbar",
    "kompoz-kotstep",
    "kompoz-fluent",
    "kompoz-colorpicker",
    // (stage 19: qrose's QR code painters, QrScanner; KompozR's own motion components, Kotlin's dev.kompozr.motion)
    "kompoz-qr",
    // (stage 19 WP-N: smooth scaling, KompozR's own)
    "kompoz-scaling",
    "kompoz-motion",
    // (stage 16: vinceglb's FileKit: file dialogs, PlatformFile)
    "kompoz-filekit",
    // (stage 20: Raf's requests — files' MIME types, a file type's icon, a text viewer, PDF pages)
    "kompoz-mime",
    "kompoz-file-icons",
    "kompoz-textviewer",
    "kompoz-pdf",
    // (stage 20: Tını's request — a music file's tags read and written)
    "kompoz-audio-tags",
    // (stage 20: Tını's request — the spectrum of the sound playing)
    "kompoz-audio-spectrum",
    // (stage 20 U4: decoded video frames, their colours and drawing)
    "kompoz-video",
    // (stage 17: Nucleus's media-engine and media-player: playback, the video player)
    "kompoz-media-engine",
    // (stage 20, the media-codecs unit: the codecs the engine names, the codec libraries' contract)
    "kompoz-media-codec",
    "kompoz-media-player",
    // (stage 18: Media3's Transformer and effects)
    "kompoz-media-effect",
    "kompoz-media-transformer",
    // (stage 17 V6b: Nucleus's media-control, media-session and audio-player)
    "kompoz-media-control",
    "kompoz-media-session",
    "kompoz-audio-player",
    // (stage 17 V6a: Nucleus's media-hls, media-dash and media-smoothstreaming: the streaming formats)
    "kompoz-media-hls",
    "kompoz-media-dash",
    "kompoz-media-smoothstreaming",
    // (stage 19: mpv in the window, libmpv loaded at run time)
    "kompoz-mpv",
    // (stage 20 WP4: the system services, each a KompozR library of its own)
    "kompoz-secrets",
    // (stage 20: the app's settings and data, Jetpack DataStore's)
    "kompoz-datastore",
    "kompoz-folder-watch",
    "kompoz-storage-volumes",
    "kompoz-open-with",
    "kompoz-trash",
    // (stage 21: s21-low's libraries)
    "kompoz-icon-theme",
    "kompoz-thumbnails",
    "kompoz-privileged",
    "kompoz-installer",
    "kompoz-apk",
    "kompoz-content-picker",
    "kompoz-shortcuts",
    "kompoz-file-manager-service",
    "kompoz-terminal",
    "kompoz-wallpaper",
    "kompoz-wake-lock",
    // (stage 21: archives listed, unpacked and made)
    "kompoz-archive",
    // (stage 21: sharing)
    "kompoz-share",
    // (stage 21: recent files, files' modes and owners, file links)
    "kompoz-recent-files",
    "kompoz-file-permissions",
    "kompoz-file-links",
    // (stage 20: Android's broadcast receivers)
    "kompoz-broadcast",
    // (stage 21: Android's intents, another app's activity started or resolved)
    "kompoz-intent",
    // (stage 20: kotlinx.serialization.json's elements)
    "kompoz-json",
    // (stage 20 H2: Ktor's HTTP client)
    "kompoz-http",
    // (stage 20 U2: the app's updates, Play's in-app update API's names)
    "kompoz-updater",
    "kompoz-authentication",
    "kompoz-haptics",
    "kompoz-camera",
    "kompoz-single-instance",
    // (stage 20 WP4b: the app's notifications and long jobs)
    "kompoz-notifications",
    // (stage 20 WP4c: the tray icons)
    "kompoz-tray",
    // (stage 20 U2: the wallpaper's colors, the activity's picture-in-picture)
    "kompoz-wallpaper-color-scheme",
    "kompoz-pip",
    // (stage 20: a window's own frame, its title bar)
    "kompoz-window-frame",
    // (stage 20: sound played as it is written, Android's AudioTrack)
    "kompoz-audio",
    "kompoz-test",
];

/// Crates of which only some modules are Kotlin's (by crate, the modules' paths): kompoz-platform's app entry
/// (stage 15: `application`, `singleWindowApplication`), not the platforms under it; (stage 19) kompoz-gpu's choice
/// of graphics API (`GpuBackend`, `GpuFallback`), not the renderer.
const API_MODULES: &[(&str, &[&str])] = &[("kompoz-platform", &["app::entry"]), ("kompoz-gpu", &["device::choice"])];

/// (stage 20) The modules of an API crate that are its platform backends, not Kotlin's API (by crate; each with the
/// modules under it): what a KompozR library carries of each platform — public where its tests drive them — left
/// out of the index, as the core platform's are.
const BACKEND_MODULES: &[(&str, &[&str])] = &[
    ("kompoz-webview", &["android", "linux", "macos", "overlay", "web", "windows"]),
    ("kompoz-filekit", &["android", "linux", "macos", "web", "windows", "windows_file_filters_tested_here"]),
    // (stage 20: the sound outputs, under its `device` module: the platforms' and the recorder)
    ("kompoz-audio", &["device"]),
    // (stage 21: the desktop shell's pieces, their Linux backends public for their tests' buses and folders)
    ("kompoz-file-manager-service", &["linux"]),
    ("kompoz-terminal", &["linux"]),
    ("kompoz-wallpaper", &["linux"]),
    ("kompoz-wake-lock", &["linux"]),
];

/// Whether `module` (a top-level module of crate `package`) is one of its platform backends ([`BACKEND_MODULES`]).
fn is_backend(package: &str, module: &str) -> bool {
    BACKEND_MODULES.iter().any(|(c, m)| *c == package && m.contains(&module))
}

/// (stage 20) Where the workspace's stand-ins for other people's packages are: a library that isn't KompozR's own
/// and an app using it, the tests of what a third party's package gets. Not KompozR's API: their index fragments
/// are written by hand, as their authors would, and only checked here ([`third_party`]).
pub(crate) const THIRD_PARTY: &str = "crates/core/kompoz/tests/third-party";

/// (stage 20) The Kotlin fragments of the stand-ins for other people's libraries ([`THIRD_PARTY`]), each checked as
/// its author checks it (`kompoz index check`: kompoz-api-index's `fragment::check`, strictly — the format KompozR
/// writes, the packages it declares by the rules, each of its names reachable).
fn third_party(root: &Path, packages: &[Package]) -> Result<(), String> {
    let mut errors = Vec::new();
    for p in packages {
        let path = p.dir.join(kompoz_api_index::DIR).join(kompoz_api_index::KOTLIN);
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let file = shown(root, &path);
        let mode = kompoz_api_index::fragment::Mode::Strict;
        if let Err(found) = kompoz_api_index::fragment::check(&text, &file, mode) {
            errors.extend(found);
        }
        // ((stage 20) its documentation for the editors, where it has one: of its fragment's items)
        let docs = p.dir.join(kompoz_api_index::DIR).join(kompoz_api_index::DOCS);
        if let Ok(docs_text) = fs::read_to_string(&docs) {
            let file = shown(root, &docs);
            if let Err(found) = kompoz_api_index::docs::check(&docs_text, &file, mode, Some(&text)) {
                errors.extend(found);
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let (others, packages): (Vec<Package>, Vec<Package>) =
        packages(root)?.into_iter().partition(|p| p.dir.starts_with(root.join(THIRD_PARTY)));
    third_party(root, &others)?;
    let index = kotlin_index(root, &packages)?;
    let mut entries = api_entries(root, &packages)?;
    // (each crate's package, by the crate's name)
    let package_of: BTreeMap<&str, &Package> =
        packages.iter().filter_map(|p| p.targets.iter().find(|t| t.lib).map(|t| (t.krate.as_str(), p))).collect();
    // (the API's supertypes, for the macros: a method call whose receiver's written type has none owning a `#[named]`
    // method of that name keeps its plain call; in the fragment of each crate saying it)
    for (ty, sup, krates) in &index.supers {
        let name_ok = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_');
        if !(name_ok(ty) && name_ok(sup)) {
            continue;
        }
        assert!(!krates.is_empty(), "the supertype {sup} of {ty} no crate's sources say");
        for k in krates {
            let package = package_of.get(k.as_str()).ok_or_else(|| format!("no package of the crate {k}"))?;
            entries.push((
                package.name.clone(),
                Entry {
                    scope: Scope::All,
                    kind: EntryKind::Super,
                    name: ty.clone(),
                    defaults: Vec::new(),
                    memoized: Vec::new(),
                    owner: sup.clone(),
                    lambdas: Vec::new(),
                    params: 0,
                    trailing: None,
                },
            ));
        }
    }
    // (a name that isn't one — a generic type's text — can't be a receiver's)
    entries.retain(|(_, e)| {
        e.kind != EntryKind::Super
            || [&e.name, &e.owner].iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_'))
    });
    let rel = |dir: &Path, file: &str| -> String {
        let dir = dir.strip_prefix(root).unwrap_or(dir);
        let mut path = dir.join(kompoz_api_index::DIR).join(file).to_string_lossy().replace('\\', "/");
        if path.starts_with('/') {
            path.remove(0);
        }
        path
    };
    let mut files: Vec<(String, String)> = Vec::new();
    // (the macros' fragments: each package's lines, its library's and its other targets')
    let mut by_package: BTreeMap<&str, Vec<Entry>> = BTreeMap::new();
    for (package, e) in entries {
        let p = packages.iter().find(|p| p.name == package).expect("a package of the workspace");
        by_package.entry(p.name.as_str()).or_default().push(e);
    }
    for (name, list) in by_package {
        let p = packages.iter().find(|p| p.name == name).expect("a package");
        files.push((rel(&p.dir, kompoz_api_index::MACROS), api_index::render(&list)));
    }
    // (the Kotlin front end's fragments)
    for (krate, text) in &index.fragments {
        let p = package_of.get(krate.as_str()).ok_or_else(|| format!("no package of the crate {krate}"))?;
        files.push((rel(&p.dir, kompoz_api_index::KOTLIN), text.clone()));
    }
    // ((stage 20) the editors' documentation, beside each fragment)
    for (krate, text) in &index.docs {
        let p = package_of.get(krate.as_str()).ok_or_else(|| format!("no package of the crate {krate}"))?;
        files.push((rel(&p.dir, kompoz_api_index::DOCS), text.clone()));
    }
    files.push((SAMPLES_TEST.to_string(), index.samples_test.clone()));
    files.extend(kotlin_names(root, &packages, &index.type_crates)?);
    // (the umbrella's table of libraries, catalog and prelude picks)
    files.extend(crate::libraries::generate(root, &index.packages, &index.renamed)?);
    // (fragments the sources no longer make: a crate without API now)
    let stale_fragments: Vec<PathBuf> = packages
        .iter()
        .flat_map(|p| [kompoz_api_index::KOTLIN, kompoz_api_index::MACROS, kompoz_api_index::DOCS].map(|f| (p, f)))
        .filter(|(p, f)| {
            let path = rel(&p.dir, f);
            root.join(&path).is_file() && !files.iter().any(|(f, _)| *f == path)
        })
        .map(|(p, f)| root.join(rel(&p.dir, f)))
        .collect();
    if check {
        let mut stale: Vec<String> = files
            .iter()
            .filter(|(path, text)| fs::read_to_string(root.join(path)).ok().as_deref() != Some(text.as_str()))
            .map(|(path, _)| path.clone())
            .collect();
        stale.extend(stale_fragments.iter().map(|p| format!("{} (to be removed)", p.display())));
        if !stale.is_empty() {
            for s in &stale {
                eprintln!("out of date: {s}");
            }
            return Err("run `cargo xtask kotlin-index` and commit what it writes".to_string());
        }
        unsampled(&index.unsampled)?;
        println!("kotlin-index: up to date");
        return Ok(());
    }
    for path in &stale_fragments {
        fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("removed {}", path.display());
    }
    for (path, text) in &files {
        let full = root.join(path);
        if fs::read_to_string(&full).ok().as_deref() != Some(text.as_str()) {
            if let Some(dir) = full.parent() {
                fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            fs::write(&full, text).map_err(|e| format!("{}: {e}", full.display()))?;
            println!("wrote {path}");
        }
    }
    unsampled(&index.unsampled)
}

/// (stage 20) The composables without a sample told, an error: every public composable has one.
fn unsampled(missing: &[String]) -> Result<(), String> {
    if missing.is_empty() {
        return Ok(());
    }
    for m in missing {
        eprintln!("no sample: {m}");
    }
    Err(format!(
        "{} composables have no sample: write one in their library's samples/*.kr, a function annotated \
         `@Sample(Name)` (kompoz-api-index's `samples`)",
        missing.len()
    ))
}

// ---- The workspace: packages, their targets, the files of each target ----

struct Package {
    name: String,
    /// (stage 20 WP-IDX) Its directory: where its index fragments go.
    dir: PathBuf,
    targets: Vec<Target>,
}

struct Target {
    /// The library (its items count everywhere), or another target.
    lib: bool,
    /// Cargo's `CARGO_CRATE_NAME`: the target's name, `-` made `_`.
    krate: String,
    root: PathBuf,
}

/// A source file of a target, parsed, with its module path in the crate and whether every module on the way is
/// public.
struct Source {
    path: PathBuf,
    module: Vec<String>,
    public: bool,
    file: syn::File,
}

/// The workspace's packages (its `members`, `dir/*` patterns expanded), in path order.
fn packages(root: &Path) -> Result<Vec<Package>, String> {
    let manifest = read(&root.join("Cargo.toml"))?;
    let mut dirs = Vec::new();
    let members = manifest.split_once("members").map(|(_, rest)| rest).unwrap_or("");
    let list = members.split_once('[').and_then(|(_, r)| r.split_once(']')).map(|(l, _)| l).unwrap_or("");
    for m in list.split(',').map(|m| m.trim().trim_matches('"')).filter(|m| !m.is_empty()) {
        match m.strip_suffix("/*") {
            Some(parent) => {
                let mut found: Vec<PathBuf> = fs::read_dir(root.join(parent))
                    .map_err(|e| format!("{parent}: {e}"))?
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.join("Cargo.toml").is_file())
                    .collect();
                found.sort();
                dirs.extend(found);
            }
            None => dirs.push(root.join(m)),
        }
    }
    dirs.sort();
    dirs.iter().map(|d| package(d)).collect()
}

/// A package's name and targets (Cargo's: what its manifest declares, and what is found where Cargo looks).
fn package(dir: &Path) -> Result<Package, String> {
    let manifest = read(&dir.join("Cargo.toml"))?;
    let mut name = String::new();
    let mut lib_name: Option<String> = None;
    let mut lib_path: Option<String> = None;
    // ([[test]], [[bin]]…: their kind, name and path)
    let mut declared: Vec<(String, String, Option<String>)> = Vec::new();
    let mut table = String::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            table = line.to_string();
            if let Some(kind) = line.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")) {
                declared.push((kind.to_string(), String::new(), None));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim(), value.trim().trim_matches('"').to_string());
        match (table.as_str(), key) {
            ("[package]", "name") => name = value,
            ("[lib]", "name") => lib_name = Some(value),
            ("[lib]", "path") => lib_path = Some(value),
            (t, "name") if t.starts_with("[[") => {
                if let Some(d) = declared.last_mut() {
                    d.1 = value;
                }
            }
            (t, "path") if t.starts_with("[[") => {
                if let Some(d) = declared.last_mut() {
                    d.2 = Some(value);
                }
            }
            _ => {}
        }
    }
    let krate = |n: &str| n.replace('-', "_");
    let mut targets = Vec::new();
    let lib = dir.join(lib_path.as_deref().unwrap_or("src/lib.rs"));
    if lib.is_file() {
        targets.push(Target { lib: true, krate: krate(lib_name.as_deref().unwrap_or(&name)), root: lib });
    }
    let mut others: BTreeMap<(String, String), PathBuf> = BTreeMap::new();
    if dir.join("src/main.rs").is_file() {
        others.insert(("bin".into(), name.clone()), dir.join("src/main.rs"));
    }
    for (kind, sub) in [("bin", "src/bin"), ("test", "tests"), ("example", "examples"), ("bench", "benches")] {
        let Ok(entries) = fs::read_dir(dir.join(sub)) else { continue };
        for e in entries.filter_map(|e| e.ok()) {
            let p = e.path();
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            if p.extension().is_some_and(|x| x == "rs") {
                others.insert((kind.into(), stem), p);
            } else if p.join("main.rs").is_file() {
                others.insert((kind.into(), stem), p.join("main.rs"));
            }
        }
    }
    for (kind, n, path) in declared {
        let sub = match kind.as_str() {
            "bin" => "src/bin",
            "test" => "tests",
            "example" => "examples",
            _ => "benches",
        };
        // (no `path`: Cargo's own inference, `<dir>/<name>.rs` or else `<dir>/<name>/main.rs`)
        let root = match path {
            Some(p) => dir.join(p),
            None if dir.join(format!("{sub}/{n}.rs")).is_file() => dir.join(format!("{sub}/{n}.rs")),
            None => dir.join(format!("{sub}/{n}/main.rs")),
        };
        others.insert((kind, n), root);
    }
    for ((_, n), root) in others {
        if root.is_file() {
            targets.push(Target { lib: false, krate: krate(&n), root });
        }
    }
    Ok(Package { name, dir: dir.to_path_buf(), targets })
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The files of a target: its root and every module file it declares (`mod x;`, `#[path]` honoured), in order.
fn sources(target: &Target) -> Result<Vec<Source>, String> {
    let mut out = Vec::new();
    let dir = target.root.parent().unwrap_or(Path::new("")).to_path_buf();
    load(&target.root, &dir, Vec::new(), true, &mut out)?;
    Ok(out)
}

fn load(path: &Path, children: &Path, module: Vec<String>, public: bool, out: &mut Vec<Source>) -> Result<(), String> {
    let text = read(path)?;
    let file = syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut pending = Vec::new();
    declared_modules(&file.items, path, children, &module, public, &mut pending);
    out.push(Source { path: path.to_path_buf(), module, public, file });
    for (p, c, m, public) in pending {
        load(&p, &c, m, public, out)?;
    }
    Ok(())
}

/// The file modules `items` declare (in inline modules too): (file, its children's directory, module path, public).
fn declared_modules(
    items: &[Item],
    file: &Path,
    children: &Path,
    module: &[String],
    public: bool,
    out: &mut Vec<(PathBuf, PathBuf, Vec<String>, bool)>,
) {
    for item in items {
        let Item::Mod(m) = item else { continue };
        let name = m.ident.to_string();
        let name = name.trim_start_matches("r#").to_string();
        let mut path = module.to_vec();
        path.push(name.clone());
        let is_pub = public && matches!(m.vis, Visibility::Public(_));
        match &m.content {
            Some((_, inner)) => declared_modules(inner, file, &children.join(&name), &path, is_pub, out),
            None => {
                let explicit = m.attrs.iter().find_map(|a| {
                    if !a.path().is_ident("path") {
                        return None;
                    }
                    match &a.meta {
                        syn::Meta::NameValue(nv) => match &nv.value {
                            Expr::Lit(l) => match &l.lit {
                                syn::Lit::Str(s) => Some(s.value()),
                                _ => None,
                            },
                            _ => None,
                        },
                        _ => None,
                    }
                });
                let found = match explicit {
                    Some(p) => {
                        let f = file.parent().unwrap_or(Path::new("")).join(p);
                        let c = f.parent().unwrap_or(Path::new("")).to_path_buf();
                        Some((f, c))
                    }
                    None => {
                        let flat = children.join(format!("{name}.rs"));
                        let nested = children.join(&name).join("mod.rs");
                        if flat.is_file() {
                            Some((flat, children.join(&name)))
                        } else if nested.is_file() {
                            Some((nested, children.join(&name)))
                        } else {
                            // (a module of another platform's, or one a build script writes: not here)
                            None
                        }
                    }
                };
                if let Some((f, c)) = found {
                    out.push((f, c, path, is_pub));
                }
            }
        }
    }
}

/// `path` relative to the workspace, with `/` separators, `..` resolved (`tests/../../x` is `x`).
fn shown(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let mut parts: Vec<String> = Vec::new();
    for c in rel.components() {
        match c {
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir => {}
            other => parts.push(other.as_os_str().to_string_lossy().into_owned()),
        }
    }
    parts.join("/")
}

// ---- What attributes say ----

/// The last segment of an attribute's path (`#[kompoz_runtime::kompozable]` is `kompozable`).
fn attr_name(a: &Attribute) -> String {
    a.path().segments.last().map(|s| s.ident.to_string()).unwrap_or_default()
}

fn has_attr(attrs: &[Attribute], name: &str) -> bool {
    attrs.iter().any(|a| attr_name(a) == name)
}

/// `#[named(trait Name)]`'s trait (`None` for a plain `#[named]`).
fn named_trait(attrs: &[Attribute]) -> Option<Option<String>> {
    let a = attrs.iter().find(|a| attr_name(a) == "named")?;
    let syn::Meta::List(list) = &a.meta else { return Some(None) };
    let mut tokens = list.tokens.clone().into_iter().skip_while(|t| !matches!(t, TokenTree::Ident(i) if i == "trait"));
    tokens.next();
    Some(tokens.next().map(|t| t.to_string()))
}

/// How many type arguments the trait `name` takes where a type names its object (`Rc<dyn Source<T>>`: one), as
/// kompoz-macros reads a `#[named(dyn)]` function's output.
fn trait_object_args(t: &Type, name: &syn::Ident) -> Option<usize> {
    let count = |s: &syn::PathSegment| match &s.arguments {
        syn::PathArguments::AngleBracketed(a) => {
            a.args.iter().filter(|g| matches!(g, syn::GenericArgument::Type(_))).count()
        }
        _ => 0,
    };
    match t {
        Type::Path(p) => p.path.segments.iter().find_map(|s| match &s.arguments {
            syn::PathArguments::AngleBracketed(a) => a.args.iter().find_map(|g| match g {
                syn::GenericArgument::Type(t) => trait_object_args(t, name),
                _ => None,
            }),
            _ => None,
        }),
        Type::TraitObject(o) => o.bounds.iter().find_map(|b| match b {
            syn::TypeParamBound::Trait(t) => t.path.segments.last().filter(|s| s.ident == *name).map(count),
            _ => None,
        }),
        Type::Reference(r) => trait_object_args(&r.elem, name),
        Type::Paren(p) => trait_object_args(&p.elem, name),
        Type::Group(g) => trait_object_args(&g.elem, name),
        _ => None,
    }
}

/// Whether `attrs` hold `#[named(dyn)]`.
fn named_dyn(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        attr_name(a) == "named" && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string().trim() == "dyn")
    })
}

/// Whether a parameter has a `#[default(…)]`, and its expression as text.
fn param_default(attrs: &[Attribute]) -> Option<String> {
    let a = attrs.iter().find(|a| a.path().is_ident("default"))?;
    match &a.meta {
        syn::Meta::List(l) => Some(text(l.tokens.clone())),
        _ => Some(String::new()),
    }
}

/// The functions among `fns` (one scope's: a module's, a trait's, an impl's) that have a suspending twin, a
/// `#[doc(hidden)] async fn <name>_async` beside them (or a `fn` giving an `impl Future`, as a `#[named]` method with
/// defaults is): Kotlin's inline functions, whose lambdas may suspend with their caller (the kt shims' convention;
/// see `kompoz_runtime::kt`). By the function's name: the twin's signature.
fn async_twins<'a>(fns: impl Iterator<Item = (&'a [Attribute], &'a Signature)>) -> BTreeMap<String, &'a Signature> {
    fns.filter(|(attrs, sig)| {
        hidden(attrs) && (sig.asyncness.is_some() || returns_future(&sig.output, &BTreeMap::new(), &BTreeSet::new()))
    })
    .filter_map(|(_, sig)| unraw(&sig.ident).strip_suffix("_async").map(|name| (name.to_string(), sig)))
    .collect()
}

/// Flags the items of the function `sig` when it has a suspending twin (`ASYNC_TWIN`), with what the twin takes
/// fewer types of ([`twin_bounds`]).
fn mark_twins(items: &mut [KItem], sig: &Signature, twins: &BTreeMap<String, &Signature>, scan: &Scan) {
    let Some(twin) = twins.get(&unraw(&sig.ident)) else { return };
    let bounds = twin_bounds(sig, twin, scan);
    for it in items.iter_mut() {
        it.flags.insert("ASYNC_TWIN");
        it.twin_bounds = bounds.clone();
    }
}

/// The parameters a suspending twin bounds by a narrower trait than its function does (`style: impl
/// SuspendingBuilderStyle` for `style: impl BuilderStyle`): Kotlin's overloads taking the types only the function
/// takes take their lambda `crossinline` (`withStyle(ParagraphStyle)`), which can't suspend. Each as its name, the
/// types the twin takes (its trait's implementors) and those only the function takes (its trait's others): known
/// where neither trait is implemented generically (a blanket impl's types can't be listed).
fn twin_bounds(plain: &Signature, twin: &Signature, scan: &Scan) -> Vec<(String, Vec<String>, Vec<String>)> {
    let typed = |sig: &Signature| -> Vec<(String, Type)> {
        sig.inputs
            .iter()
            .filter_map(|a| match a {
                FnArg::Typed(pt) => match &*pt.pat {
                    syn::Pat::Ident(pi) => Some((unraw(&pi.ident), (*pt.ty).clone())),
                    _ => None,
                },
                FnArg::Receiver(_) => None,
            })
            .collect()
    };
    let (plain_generics, twin_generics) = (bounds_of(&plain.generics), bounds_of(&twin.generics));
    let trait_of = |ty: &Type, bounds: &BTreeMap<String, Vec<TypeParamBound>>| {
        impl_trait_name(ty).or_else(|| generic_trait_name(ty, bounds))
    };
    let implementors = |name: &str| scan.implementors.get(name).cloned().flatten();
    let plain_params = typed(plain);
    let mut out = Vec::new();
    for (name, ty) in typed(twin) {
        let Some((_, plain_ty)) = plain_params.iter().find(|(n, _)| *n == name) else { continue };
        if lambda(plain_ty, &plain_generics, &scan.boxed_futures).is_some() {
            continue;
        }
        let (Some(narrow), Some(wide)) = (trait_of(&ty, &twin_generics), trait_of(plain_ty, &plain_generics)) else {
            continue;
        };
        if narrow == wide {
            continue;
        }
        let (Some(taken), Some(all)) = (implementors(&narrow), implementors(&wide)) else { continue };
        let crossinline: Vec<String> = all.difference(&taken).cloned().collect();
        if !crossinline.is_empty() {
            out.push((name, taken.into_iter().collect(), crossinline));
        }
    }
    out
}

/// Whether an item is `#[doc(hidden)]`.
fn hidden(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("doc") && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string().contains("hidden"))
    })
}

/// (stage 20) Whether an item derives `name` (`#[derive(Clone, Copy)]`, a `cfg_attr`'s too).
fn derives(attrs: &[Attribute], name: &str) -> bool {
    attrs.iter().any(|a| {
        let syn::Meta::List(l) = &a.meta else { return false };
        let text = l.tokens.to_string();
        let mut words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
        (a.path().is_ident("derive") || (a.path().is_ident("cfg_attr") && text.contains("derive")))
            && words.any(|w| w == name)
    })
}

/// The doc line ``Kotlin: `…` `` of an item, its text between the backticks.
fn kotlin_doc(attrs: &[Attribute]) -> Option<String> {
    for a in attrs.iter().filter(|a| a.path().is_ident("doc")) {
        let syn::Meta::NameValue(nv) = &a.meta else { continue };
        let Expr::Lit(l) = &nv.value else { continue };
        let syn::Lit::Str(s) = &l.lit else { continue };
        let line = s.value();
        let Some(rest) = line.trim().strip_prefix("Kotlin: `") else { continue };
        if let Some(sig) = rest.strip_suffix('`') {
            return Some(sig.to_string());
        }
    }
    None
}

/// (stage 20) An item's doc comment, as its `///` lines say it (each line's text, with its leading space).
fn doc_text(attrs: &[Attribute]) -> String {
    let mut lines = Vec::new();
    for a in attrs.iter().filter(|a| a.path().is_ident("doc")) {
        let syn::Meta::NameValue(nv) = &a.meta else { continue };
        let Expr::Lit(l) = &nv.value else { continue };
        let syn::Lit::Str(s) = &l.lit else { continue };
        lines.push(s.value());
    }
    lines.join("\n")
}

/// (stage 20) What an item's sources say for its documentation: its doc comment, and the defaults Kotlin shows of
/// its parameters that have a Rust one — a doc line's (``Kotlin: `LazyColumn(state: LazyListState =
/// rememberLazyListState())` ``: the call still gets the Rust default, `None`; the line says what that is).
#[derive(Clone, Debug, Default)]
struct RawDoc {
    text: String,
    shown: Vec<(String, String)>,
}

/// (stage 20) The documentation of the items made of one Rust item (`items`: a function's and its overloads, a
/// value's…), by the first's key: [`Scan::docs`]. A key seen already (another `cfg`'s twin) keeps its first.
fn note_docs(scan: &mut Scan, attrs: &[Attribute], items: &[KItem]) {
    let Some(it) = items.first() else { return };
    let text = doc_text(attrs);
    let doc = kotlin_doc(attrs).and_then(|d| kotlin_sig(&d));
    let shown: Vec<(String, String)> = it
        .params
        .iter()
        .filter(|p| matches!(p.default, Some((false, _))))
        .filter_map(|p| {
            let (_, _, default, _) = doc.as_ref()?.params.iter().find(|(k, _, _, _)| *k == p.kotlin)?;
            Some((p.kotlin.clone(), default.clone()?))
        })
        .collect();
    if text.trim().is_empty() && shown.is_empty() {
        return;
    }
    let key = (it.krate.clone(), it.module.clone(), it.owner.clone(), it.rust.clone());
    scan.docs.entry(key).or_insert(RawDoc { text, shown });
}

// ---- kompoz-index/macros.txt ----

/// The macros' entries of every package, each with its package (whose fragment it goes into).
fn api_entries(root: &Path, packages: &[Package]) -> Result<Vec<(String, Entry)>, String> {
    let mut tagged = Vec::new();
    for p in packages {
        let mut entries = Vec::new();
        for t in &p.targets {
            let scope =
                if t.lib { Scope::All } else { Scope::Target { package: p.name.clone(), krate: t.krate.clone() } };
            // (the public functions and methods of the API's libraries: their lambda parameters, for the macros)
            let api = t.lib && API_CRATES.contains(&p.name.as_str());
            for s in sources(t)? {
                // (not the Kotlin syntax's shims, `kt`: what its generated code calls, with closures as written —
                // their names, Kotlin's `run`, `lazy`, would be taken for a body's own functions of those names)
                let api = api && !s.module.first().is_some_and(|m| m == "kt" || is_backend(&p.name, m));
                let mut v =
                    ApiVisitor { scope: &scope, file: shown(root, &s.path), out: &mut entries, api, impls: Vec::new() };
                v.visit_file(&s.file);
            }
        }
        tagged.extend(entries.into_iter().map(|e| (p.name.clone(), e)));
    }
    // ((stage 20 WP-IDX) a `builder` line where a `method` line of its name is another package's: the macros give
    // such a method a builder where the index has its name, which a package's dependencies' fragments may not)
    let methods: BTreeSet<String> = tagged
        .iter()
        .filter(|(_, e)| e.kind == EntryKind::Method)
        .map(|(p, e)| format!("{p}\u{1}{}", e.name))
        .collect();
    let method_names: BTreeMap<&str, usize> = methods.iter().fold(BTreeMap::new(), |mut m, k| {
        *m.entry(k.split('\u{1}').nth(1).unwrap_or_default()).or_insert(0) += 1;
        m
    });
    let methods = &methods;
    tagged.retain(|(p, e)| {
        e.kind != EntryKind::Builder || {
            let own = methods.contains(&format!("{p}\u{1}{}", e.name)) as usize;
            method_names.get(e.name.as_str()).is_some_and(|n| *n > own)
        }
    });
    Ok(tagged)
}

struct ApiVisitor<'a> {
    scope: &'a Scope,
    file: String,
    out: &'a mut Vec<Entry>,
    /// A public module of an API crate's library: its public functions' and methods' lambda parameters are listed.
    api: bool,
    /// The impl blocks and traits around (innermost last): the owner of a method's line, its generics' bounds,
    /// whether its methods are listed (a `#[named]` impl's, or an API crate's inherent impl's or public trait's).
    impls: Vec<ImplCx>,
}

struct ImplCx {
    owner: String,
    generics: Generics,
    named: bool,
    listed: bool,
    /// A trait's: its methods are public.
    in_trait: bool,
}

/// The parameters of `sig` that take a lambda as it is written (`impl Fn…`, a generic `F: Fn…`, a fun interface's
/// closure, `impl Future`; not in an `Option`, `Rc` or `Box`, which a closure isn't), `outer` the generics of the
/// impl or trait around.
fn lambda_params(sig: &Signature, outer: Option<&Generics>) -> Vec<LambdaParam> {
    let mut bounds = bounds_of(&sig.generics);
    if let Some(g) = outer {
        for (k, v) in bounds_of(g) {
            bounds.entry(k).or_default().extend(v);
        }
    }
    let boxed = BoxedFutures::new();
    let mut out = Vec::new();
    let params = sig.inputs.iter().filter_map(|a| match a {
        FnArg::Typed(pt) => Some(pt),
        FnArg::Receiver(_) => None,
    });
    for (position, pt) in params.enumerate() {
        let syn::Pat::Ident(name) = &*pt.pat else { continue };
        let own: Vec<TypeParamBound> = match &*pt.ty {
            Type::ImplTrait(it) => it.bounds.iter().cloned().collect(),
            Type::Path(tp) if tp.qself.is_none() && tp.path.segments.len() == 1 => {
                match bounds.get(&tp.path.segments[0].ident.to_string()) {
                    Some(b) => b.clone(),
                    None => continue,
                }
            }
            _ => continue,
        };
        let Some(l) = lambda(&pt.ty, &bounds, &boxed) else { continue };
        let kept = own.iter().any(|b| matches!(b, TypeParamBound::Lifetime(lt) if lt.ident == "static"));
        let n = l.inputs.len();
        let shape = if l.kind == "Future" {
            LambdaShape::Future
        } else if l.suspend {
            LambdaShape::Suspend(n)
        } else if l.output == "()" {
            LambdaShape::Unit(n)
        } else {
            LambdaShape::Value(n)
        };
        out.push(LambdaParam { position, name: unraw(&name.ident), shape, kept });
    }
    out
}

fn defaults_of(sig: &Signature) -> Vec<bool> {
    sig.inputs
        .iter()
        .filter_map(|a| match a {
            FnArg::Typed(pt) => Some(param_default(&pt.attrs).is_some()),
            FnArg::Receiver(_) => None,
        })
        .collect()
}

/// (stage 20) The parameter a call's trailing closure goes to where it is one before the last (`trailing.rs`).
fn trailing_of(sig: &Signature, outer: Option<&Generics>) -> Option<usize> {
    let n = sig.inputs.iter().filter(|a| matches!(a, FnArg::Typed(_))).count();
    crate::trailing::last_lambda(sig, outer).filter(|t| t + 1 < n)
}

/// Whether each parameter is `#[memoized]`.
fn memoized_of(sig: &Signature) -> Vec<bool> {
    sig.inputs
        .iter()
        .filter_map(|a| match a {
            FnArg::Typed(pt) => Some(pt.attrs.iter().any(|a| a.path().is_ident("memoized"))),
            FnArg::Receiver(_) => None,
        })
        .collect()
}

impl<'ast> Visit<'ast> for ApiVisitor<'_> {
    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        self.function(&f.attrs, &f.sig);
        // (a public function of an API crate: its lambda parameters, whatever it is)
        if self.api && is_pub(&f.vis) && !has_attr(&f.attrs, "kompozable") && !has_attr(&f.attrs, "named") {
            self.lambdas(EntryKind::Lambdas, &f.sig, None, self.file.clone());
        }
        // (items inside a function's body are its own, not the impl's around it)
        let around = std::mem::take(&mut self.impls);
        syn::visit::visit_item_fn(self, f);
        self.impls = around;
    }

    fn visit_item_impl(&mut self, imp: &'ast ItemImpl) {
        // (what a type derefs to, of every target: the macros' supertypes, as the Kotlin index's `DEREFS` are of the
        // API's crates)
        if let Some((path, _)) = &imp.trait_
            && path.segments.last().is_some_and(|s| s.ident == "Deref")
            && let Some(target) = imp.items.iter().find_map(|i| match i {
                ImplItem::Type(t) if t.ident == "Target" => Some(type_name(&t.ty)),
                _ => None,
            })
        {
            self.out.push(Entry {
                scope: self.scope.clone(),
                kind: EntryKind::Super,
                name: type_name(&imp.self_ty),
                defaults: Vec::new(),
                memoized: Vec::new(),
                owner: target,
                lambdas: Vec::new(),
                params: 0,
                trailing: None,
            });
        }
        let named = named_trait(&imp.attrs);
        let owner = match (&named, &imp.trait_) {
            (Some(Some(t)), _) => format!("{} {} as {t}", self.file, type_name(&imp.self_ty)),
            _ => format!("{} {}", self.file, type_name(&imp.self_ty)),
        };
        self.impls.push(ImplCx {
            owner,
            generics: imp.generics.clone(),
            named: named.is_some(),
            listed: named.is_some() || (self.api && imp.trait_.is_none()),
            in_trait: false,
        });
        if let Some(ext) = named {
            // (a blanket impl's type, every type of its type parameter: `{S}`)
            let blanket = imp
                .generics
                .type_params()
                .find(|p| matches!(&*imp.self_ty, Type::Path(t) if t.path.is_ident(&p.ident)));
            let ty = match blanket {
                Some(p) => format!("{{{}}}", p.ident),
                None => type_name(&imp.self_ty),
            };
            let owner = match ext {
                Some(t) => format!("{} {ty} as {t}", self.file),
                None => format!("{} {ty}", self.file),
            };
            for item in &imp.items {
                let ImplItem::Fn(m) = item else { continue };
                let (defaults, memoized) = (defaults_of(&m.sig), memoized_of(&m.sig));
                // ((stage 20 WP-IDX) one without them and with a receiver: a `builder` line, kept by `api_entries`
                // where another package's `method` line has its name)
                let with = defaults.iter().any(|d| *d) || memoized.iter().any(|m| *m);
                let receiver = matches!(m.sig.inputs.first(), Some(FnArg::Receiver(_)));
                if with || receiver {
                    self.out.push(Entry {
                        scope: self.scope.clone(),
                        kind: if with { EntryKind::Method } else { EntryKind::Builder },
                        name: unraw(&m.sig.ident),
                        defaults: if with { defaults } else { Vec::new() },
                        memoized: if with { memoized } else { Vec::new() },
                        owner: owner.clone(),
                        lambdas: Vec::new(),
                        params: 0,
                        trailing: if with { trailing_of(&m.sig, Some(&imp.generics)) } else { None },
                    });
                }
            }
        }
        syn::visit::visit_item_impl(self, imp);
        self.impls.pop();
    }

    fn visit_item_trait(&mut self, t: &'ast syn::ItemTrait) {
        self.impls.push(ImplCx {
            owner: format!("{} {}", self.file, unraw(&t.ident)),
            generics: t.generics.clone(),
            named: false,
            listed: self.api && is_pub(&t.vis),
            in_trait: true,
        });
        syn::visit::visit_item_trait(self, t);
        self.impls.pop();
    }

    fn visit_trait_item_fn(&mut self, f: &'ast syn::TraitItemFn) {
        self.method_lambdas(true, &f.sig);
        syn::visit::visit_trait_item_fn(self, f);
    }

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        self.function(&f.attrs, &f.sig);
        self.method_lambdas(is_pub(&f.vis), &f.sig);
        syn::visit::visit_impl_item_fn(self, f);
    }

    // (what a macro invocation holds isn't read: neither are `macro_rules!` bodies nor `quote!`'s)
    fn visit_macro(&mut self, _: &'ast syn::Macro) {}
}

impl ApiVisitor<'_> {
    /// A `lambdas`/`method-lambdas` line for `sig`'s lambda parameters, if it has any.
    fn lambdas(&mut self, kind: EntryKind, sig: &Signature, outer: Option<&Generics>, owner: String) {
        let lambdas = lambda_params(sig, outer);
        if lambdas.is_empty() {
            return;
        }
        self.out.push(Entry {
            scope: self.scope.clone(),
            kind,
            name: unraw(&sig.ident),
            defaults: Vec::new(),
            memoized: Vec::new(),
            owner,
            lambdas,
            params: sig.inputs.iter().filter(|a| matches!(a, FnArg::Typed(_))).count(),
            trailing: None,
        });
    }

    /// A method's lambda parameters, if the impl or trait around lists its methods (a `#[named]` impl's every
    /// method; an API crate's public ones).
    fn method_lambdas(&mut self, public: bool, sig: &Signature) {
        let Some(cx) = self.impls.last() else { return };
        if !cx.listed || !(cx.named || cx.in_trait || public) {
            return;
        }
        let (generics, owner) = (cx.generics.clone(), cx.owner.clone());
        self.lambdas(EntryKind::MethodLambdas, sig, Some(&generics), owner);
    }

    fn function(&mut self, attrs: &[Attribute], sig: &Signature) {
        let kind = if has_attr(attrs, "kompozable") {
            EntryKind::Kompozable
        } else if has_attr(attrs, "named") {
            EntryKind::Fn
        } else {
            return;
        };
        let name = unraw(&sig.ident);
        // (a `#[named(dyn)]` function, named as the trait it makes objects of: its builder the trait object's)
        let owner = if kind == EntryKind::Fn && named_dyn(attrs) {
            // (a generic trait's arguments: `dyn Source<_>`, what its callers write)
            let args = match &sig.output {
                syn::ReturnType::Type(_, t) => trait_object_args(t, &sig.ident).unwrap_or(0),
                syn::ReturnType::Default => 0,
            };
            let holes = if args == 0 { String::new() } else { format!("<{}>", vec!["_"; args].join(",")) };
            format!("{} dyn {name}{holes}", self.file)
        } else {
            self.file.clone()
        };
        self.out.push(Entry {
            scope: self.scope.clone(),
            kind,
            name: name.clone(),
            defaults: defaults_of(sig),
            memoized: memoized_of(sig),
            owner: owner.clone(),
            lambdas: Vec::new(),
            params: 0,
            trailing: trailing_of(sig, None),
        });
        // (a method of an impl is listed by `method_lambdas`)
        if self.impls.is_empty() {
            self.lambdas(EntryKind::Lambdas, sig, None, owner);
        }
    }
}

fn unraw(i: &syn::Ident) -> String {
    i.to_string().trim_start_matches("r#").to_string()
}

/// A type's name as an owner: its path's last segment, generics left out.
fn type_name(ty: &Type) -> String {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        Type::Reference(r) => type_name(&r.elem),
        other => text(other.to_token_stream()),
    }
}

// ---- Rust as text ----

/// Tokens as Rust is written: spaces between words, after commas, around `+`, `->`, `=`, `=>`, none elsewhere
/// (`impl Fn(&mut DrawScope<'_>) + 'static`, `Option<Vec<T>>`).
fn text(ts: TokenStream) -> String {
    let mut out = String::new();
    write_tokens(ts, &mut out);
    out.trim().to_string()
}

fn write_tokens(ts: TokenStream, out: &mut String) {
    // (what the last token was: a word wants a space before the next word)
    let mut last_word = false;
    let mut joint_quote = false;
    let tokens: Vec<TokenTree> = ts.into_iter().collect();
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            TokenTree::Ident(id) => {
                if last_word && !joint_quote {
                    out.push(' ');
                }
                out.push_str(&id.to_string());
                last_word = true;
                joint_quote = false;
            }
            TokenTree::Literal(l) => {
                if last_word {
                    out.push(' ');
                }
                out.push_str(&l.to_string());
                last_word = true;
                joint_quote = false;
            }
            TokenTree::Group(g) => {
                let (open, close) = match g.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::Brace => ("{ ", " }"),
                    Delimiter::None => ("", ""),
                };
                // (a keyword before a bracket is a word of its own: `mut [u8]`, `dyn (Fn())`; not a call's `f(`)
                let keyword = last_word
                    && ["mut", "dyn", "impl", "as", "in", "move", "ref", "const", "static", "where", "for"].iter().any(
                        |k| {
                            out.ends_with(k)
                                && !out[..out.len() - k.len()].ends_with(|c: char| c.is_alphanumeric() || c == '_')
                        },
                    );
                if (g.delimiter() == Delimiter::Brace && !out.is_empty() && !out.ends_with(' ')) || keyword {
                    out.push(' ');
                }
                out.push_str(open);
                write_tokens(g.stream(), out);
                out.push_str(close);
                last_word = g.delimiter() == Delimiter::None;
                joint_quote = false;
            }
            TokenTree::Punct(p) => {
                // (a multi-character operator: its puncts joined)
                let mut op = p.as_char().to_string();
                let mut j = i;
                while matches!(&tokens[j], TokenTree::Punct(q) if q.spacing() == Spacing::Joint)
                    && j + 1 < tokens.len()
                    && matches!(&tokens[j + 1], TokenTree::Punct(_))
                {
                    j += 1;
                    if let TokenTree::Punct(q) = &tokens[j] {
                        op.push(q.as_char());
                    }
                }
                i = j;
                match op.as_str() {
                    "'" => {
                        if last_word {
                            out.push(' ');
                        }
                        out.push('\'');
                        joint_quote = true;
                        last_word = false;
                        i += 1;
                        continue;
                    }
                    "," | ";" => {
                        out.push_str(&op);
                        out.push(' ');
                    }
                    "+" | "->" | "=" | "=>" | "|" | "+=" | "-=" | "==" | "!=" | "&&" | "||" | "<=" | ">=" => {
                        out.push(' ');
                        out.push_str(&op);
                        out.push(' ');
                    }
                    ":" => out.push_str(": "),
                    _ => out.push_str(&op),
                }
                last_word = false;
                joint_quote = false;
            }
        }
        i += 1;
    }
    // (a trailing comma's space, or a doubled one)
    while out.ends_with(' ') && !out.ends_with("{ ") {
        out.pop();
    }
    let fixed = out.replace(", )", ")").replace(", >", ">").replace(", ]", "]").replace("  ", " ");
    *out = fixed;
}

// ---- The Kotlin index ----

/// What the generator gets of an item (the types of crates/core/kompoz-kotlin/src/index/mod.rs, as text).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct KItem {
    kotlin: String,
    krate: String,
    module: String,
    owner: String,
    rust: String,
    kind: &'static str,
    via: String,
    receiver: &'static str,
    params: Vec<KParam>,
    ret: String,
    flags: BTreeSet<&'static str>,
    /// Its suspending twin's narrower parameters ([`twin_bounds`]): each one's name, the types the twin takes there
    /// and those only the function takes.
    twin_bounds: Vec<(String, Vec<String>, Vec<String>)>,
    /// (stage 14 FINAL) Its type parameters' trait bounds, in order (`T: NavigatorContentKey`): what a Kotlin
    /// function's own type parameter given to it as a type argument needs ([`FN_BOUNDS`] of the Kotlin index).
    type_bounds: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct KParam {
    rust: String,
    kotlin: String,
    ty: String,
    default: Option<(bool, String)>,
    vararg: bool,
    lambda: Option<KLambda>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct KLambda {
    kind: &'static str,
    inputs: Vec<String>,
    output: String,
    receiver: String,
    suspend: bool,
    /// Its future is boxed: `Pin<Box<dyn Future<…>>>`, or an alias of one.
    boxed: bool,
}

/// A Kotlin signature from a doc line: `name(p: T = d, vararg q: U): R`.
struct KotlinSig {
    name: String,
    params: Vec<(String, String, Option<String>, bool)>,
}

fn kotlin_sig(sig: &str) -> Option<KotlinSig> {
    let open = sig.find('(')?;
    let name = sig[..open].trim().to_string();
    let mut depth = 0;
    let mut close = None;
    for (i, c) in sig.char_indices().skip(open) {
        match c {
            '(' | '<' | '[' | '{' => depth += 1,
            ')' | '>' | ']' | '}' => {
                // (`->` in a function type isn't a bracket)
                if c == '>' && sig[..i].ends_with('-') {
                    continue;
                }
                depth -= 1;
                if depth == 0 && c == ')' {
                    close = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let inner = &sig[open + 1..close?];
    let mut params = Vec::new();
    for part in split_top(inner, ',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (vararg, part) = match part.strip_prefix("vararg ") {
            Some(p) => (true, p.trim()),
            None => (false, part),
        };
        let (decl, default) = match split_top(part, '=').as_slice() {
            [d, rest @ ..] if !rest.is_empty() => (d.trim().to_string(), Some(rest.join("=").trim().to_string())),
            _ => (part.to_string(), None),
        };
        let (pname, ty) = decl.split_once(':').map(|(n, t)| (n.trim(), t.trim())).unwrap_or((decl.as_str(), ""));
        params.push((pname.to_string(), ty.to_string(), default, vararg));
    }
    Some(KotlinSig { name, params })
}

/// `s` split at `sep` outside brackets and quotes (`=` in `->` or `==` doesn't split).
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut cur = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q && chars.get(i.wrapping_sub(1)) != Some(&'\\') {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '<' | '[' | '{' => depth += 1,
            '>' if i > 0 && chars[i - 1] == '-' => {}
            ')' | '>' | ']' | '}' => depth -= 1,
            _ => {}
        }
        let lone_eq = sep != '=' || (chars.get(i + 1) != Some(&'=') && i > 0 && !"=!<>".contains(chars[i - 1]));
        if c == sep && depth == 0 && lone_eq {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    out
}

/// `snake_case` as Kotlin's `camelCase`: the generator's rule (kompoz-api-index's `kotlin_text::camel`, the one the
/// documentation's names are written by too).
fn camel(name: &str) -> String {
    kompoz_api_index::kotlin_text::camel(name)
}

/// What the scan of the API crates collects.
#[derive(Default)]
struct Scan {
    items: Vec<KItem>,
    /// (stage 21) The `pub` items of the crates' private modules that nothing re-exports, (crate, module, name)
    /// ([`unexported`]): not the API, never a name of it.
    unexported: BTreeSet<(String, String, String)>,
    /// The types that are futures (`impl Future for Delay`): a function giving one suspends.
    futures: BTreeSet<String>,
    /// (stage 20) Those futures' outputs, by name: the impl's type parameters in the type's order and its `type Output`
    /// (`impl<T> Future for WithContextBackground<T> { type Output = T; }`): what a call of a function giving one is
    /// in Kotlin, awaited (`withContext(Dispatchers.IO) { … }` a `T`).
    future_outputs: BTreeMap<String, (Vec<String>, Type)>,
    /// (stage 20, format 1.3) The types that are Kotlin exceptions (`impl KtThrowable for HttpException`, named and not
    /// generic): a function giving a `Result` of one throws it in Kotlin.
    exceptions: BTreeMap<String, String>,
    /// (stage 20, format 1.3) The types Kotlin awaits where a call gives one (`impl IntoFuture for HttpRequestBuilder`
    /// doc-lined ``Kotlin: `suspend` ``, named and not generic), with their `Output`: a function giving one suspends.
    into_futures: BTreeMap<String, String>,
    /// (stage 20, format 1.3) The associated types of the crates' own traits' impls for named types that aren't
    /// generic: (type, trait, name, target) — `HttpTimeout`, `HttpClientPlugin`, `Config`, `HttpTimeoutConfig`. The
    /// fragments have those a function's lambda names through a type parameter (`impl FnOnce(&mut P::Config)`).
    assoc_types: BTreeSet<(String, String, String, String)>,
    /// `impl XArgs for (…)`'s, by trait: the overloads of the function taking `impl XArgs`, with the impl's
    /// associated types (`type Animatable = Animatable<f32, AnimationVector1D>`: what that overload gives).
    overloads: BTreeMap<String, Vec<(Type, Option<String>, Vec<(String, Type)>)>>,
    /// The public generic types' type parameters, by name (`Animatable` → `T`, `V`): what a member's `T` is of a
    /// value's type arguments. A name two types have with other parameters: none.
    generics: BTreeMap<String, Option<Vec<String>>>,
    /// `impl Deref for X { type Target = Y; }`'s: (X, Y), what X's values have of Y's members.
    derefs: BTreeSet<(String, String)>,
    /// (stage 18) Kotlin's subtyping of an API class under an API interface Rust has as a conversion: `impl From<X>
    /// for Y` doc-lined ``Kotlin: `X : Y` `` (Media3's `HslAdjustment : Effect`): (X, Y).
    subtypes: BTreeSet<(String, String)>,
    /// The type aliases of closures (`type Callback = Rc<dyn Fn()>`), by name: a parameter of one takes a lambda
    /// (one name aliasing two types isn't).
    aliases: BTreeMap<String, Option<Type>>,
    /// The aliases of boxed futures (`type LocalFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>`), by name:
    /// their type parameters and their future's output.
    boxed_futures: BTreeMap<String, (Vec<String>, Type)>,
    /// The aliases of trait objects (`type DynTooltipScope<'a> = dyn TooltipScope + 'a`, WP5): a `#[named(trait …)]`
    /// impl of one extends every value of the trait, as a blanket impl does (its methods found through the trait).
    trait_object_aliases: BTreeSet<String>,
    /// (trait, alias) of those aliases: the macros' supertypes of a trait object's receiver.
    alias_supers: BTreeSet<(String, String)>,
    /// Kotlin's names of types that Rust names otherwise (a doc line ``Kotlin: `Arrangement.Absolute` `` on
    /// `AbsoluteArrangement`): (Kotlin, Rust).
    types: BTreeSet<(String, String)>,
    /// (stage 18) Those names by crate: (crate, Rust, Kotlin), what a value's `::class` names at run time (each
    /// crate's fragment's `type` records; (stage 20) and its `kotlin_names.rs`' `kt_renamed!`).
    type_crates: BTreeSet<(String, String, String)>,
    /// The types each trait is implemented for, by the trait's name (`impl SuspendingBuilderStyle for SpanStyle`);
    /// none for one implemented generically (`impl<T: X> Trait for T`, `impl<T> Trait for Vec<T>`), whose types
    /// can't be listed.
    implementors: BTreeMap<String, Option<BTreeSet<String>>>,
    /// The traits implemented for named types (`impl Painter for VectorPainter`: no type parameters, none on the
    /// type): (type, trait), Kotlin's subtyping where the trait is an interface ([`interface_supertypes`]).
    trait_impls: BTreeSet<(String, String)>,
    /// The API's plain `pub type` aliases (`type NavHostController = NavController`): (name, target), what Kotlin's
    /// name of the alias is as a type (its members the target's). A name two crates alias otherwise: none.
    type_aliases: BTreeMap<String, Option<String>>,
    /// (stage 14 WPA) The API's abstract and open classes Kotlin classes derive from: traits whose doc line says
    /// ``Kotlin: `abstract class ViewModel` `` (or `open class`): (Kotlin's name, the trait, open, the trait's methods
    /// without a default body).
    bases: BTreeSet<KBase>,
    /// (stage 14 FINAL-T) What the API's generic types need of their type parameters: the crates' own traits bounding
    /// them in their inherent impls (`impl<T: NavEntryKey> NavEntry<T>`, `impl<T: NavEntryKey> dyn Scene<T>`), by
    /// type, a set for each parameter — Kotlin's `T : Any` of a key, what a class of the crate holding a `NavEntry<T>`
    /// bounds its own `T` by.
    param_bounds: BTreeMap<String, Vec<BTreeSet<String>>>,
    /// (stage 16 K5) The traits that are `Send` or `Sync` themselves (a supertrait: `Shape: … + Send + Sync`): a
    /// class of the Kotlin syntax implementing one (or one of its subtraits) has a thread-safe object.
    thread_safe: BTreeSet<String>,
    /// (stage 20) The public structs and enums of each name, by crate: whether that crate's is `Copy` (derived or
    /// implemented) and not generic. A name every crate's type of is `Copy` is the fragments' `copy` record.
    copy_types: BTreeMap<String, BTreeMap<String, bool>>,
    /// (stage 18) The traits of supertraits only, nothing of their own (`StyleScope`): Kotlin's interfaces all the
    /// same, though the index has no method of theirs.
    supertraits_only: BTreeSet<String>,
    /// (stage 16 KN) The public types (structs, enums, traits, type aliases) of each crate by Kotlin's name (a doc
    /// line's first name, `Arrangement` of `Arrangement.Absolute`, else Rust's): (name, crate), what an import of the
    /// crate's package names besides its free items ([`package_names`]).
    declared: BTreeSet<(String, String)>,
    /// (stage 20) The public types that Kotlin names as Rust does (no doc line's other name): (name, crate, the module
    /// they are defined in, a private one too), those the umbrella's prelude doesn't bring into scope the fragments'
    /// `outside` records, by the public module that reaches them.
    bare_types: BTreeSet<(String, String, String)>,
    /// (stage 20) The public types Kotlin names otherwise (a doc line's name), as [`Scan::bare_types`]: by Rust's
    /// names, those the prelude doesn't bring into scope `outside` records (the generated Rust's path of
    /// `TextFieldBuffer.ChangeList`).
    renamed_types: BTreeSet<(String, String, String)>,
    /// (stage 20 WP-IDX) The crate whose files are being read ([`Scan::note`]).
    krate: String,
    /// (stage 20) The items' doc comments ([`note_docs`]), by (crate, module, owner, Rust name): what the crate's
    /// `docs.txt` says of them ([`render_docs`]).
    docs: BTreeMap<(String, String, String, String), RawDoc>,
    /// (stage 20) The types' doc comments, by (crate, module, name).
    type_docs: BTreeMap<(String, String, String), String>,
    /// (stage 20 WP-IDX) The crates whose sources say each fact of the index's tables (by table and key): the
    /// fragments the fact goes into.
    origins: BTreeMap<(&'static str, String), BTreeSet<String>>,
}

impl Scan {
    /// (stage 20 WP-IDX) The crate being read says the fact `key` of `table`.
    fn note(&mut self, table: &'static str, key: String) {
        self.origins.entry((table, key)).or_default().insert(self.krate.clone());
    }

    /// The crates that say the fact `key` of `table`.
    fn origin(&self, table: &'static str, key: &str) -> impl Iterator<Item = &String> {
        self.origins.get(&(table, key.to_string())).into_iter().flatten()
    }
}

/// A pair as an origin's key.
fn pair(a: &str, b: &str) -> String {
    format!("{a}\u{1}{b}")
}

/// The traits of Rust's standard library a bound may name: not what [`Scan::param_bounds`] records (a Kotlin value is
/// one of these, or the generator bounds it by its use).
const STD_TRAITS: &[&str] = &[
    "Clone",
    "Copy",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "Hash",
    "Debug",
    "Display",
    "Default",
    "Send",
    "Sync",
    "Sized",
    "Unpin",
    "Any",
    "Fn",
    "FnMut",
    "FnOnce",
    "Into",
    "From",
    "AsRef",
    "AsMut",
    "Iterator",
    "IntoIterator",
    "ToString",
    "ToOwned",
    "Borrow",
    "Future",
    "Deref",
    "Add",
    "Sub",
    "Mul",
    "Div",
    "Neg",
];

/// (stage 14 FINAL-T) An inherent impl's bounds of its type's parameters (see [`Scan::param_bounds`]).
fn note_param_bounds(imp: &syn::ItemImpl, scan: &mut Scan) {
    let path = match &*imp.self_ty {
        Type::Path(p) if p.qself.is_none() => &p.path,
        Type::TraitObject(o) => match o.bounds.first() {
            Some(TypeParamBound::Trait(t)) => &t.path,
            _ => return,
        },
        _ => return,
    };
    let Some(last) = path.segments.last() else { return };
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else { return };
    let bounds = bounds_of(&imp.generics);
    let types: Vec<Option<String>> = args
        .args
        .iter()
        .filter_map(|a| match a {
            syn::GenericArgument::Type(Type::Path(t)) => Some(t.path.get_ident().map(|i| i.to_string())),
            syn::GenericArgument::Type(_) => Some(None),
            _ => None,
        })
        .collect();
    scan.note("param-bounds", last.ident.to_string());
    let entry = scan.param_bounds.entry(last.ident.to_string()).or_default();
    if entry.len() < types.len() {
        entry.resize(types.len(), BTreeSet::new());
    }
    for (k, t) in types.iter().enumerate() {
        let Some(t) = t else { continue };
        for b in bounds.get(t).into_iter().flatten() {
            if let TypeParamBound::Trait(tb) = b
                && let Some(seg) = tb.path.segments.last()
                && matches!(seg.arguments, syn::PathArguments::None)
                && !STD_TRAITS.contains(&seg.ident.to_string().as_str())
            {
                entry[k].insert(seg.ident.to_string());
            }
        }
    }
}

/// (stage 14 WPA) A base class of the API (see the Kotlin index's `Base`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct KBase {
    kotlin: String,
    rust: String,
    open: bool,
    required: Vec<String>,
    /// The struct of the second kind (the doc line's class names another type than the trait), else empty.
    value: String,
    /// Kotlin's constructor's parameters' names.
    params: Vec<String>,
    /// The trait's associated types.
    assoc: Vec<String>,
}

/// (stage 20 WP-IDX) What the Kotlin index's scan gives: each crate's fragment, the supertypes the macros read (with
/// the crates saying them), `kompoz-runtime`'s table of renamed types, and every crate's package names (the
/// umbrella's catalog).
struct KotlinIndex {
    fragments: BTreeMap<String, String>,
    /// (stage 20) Each crate's documentation for the editors (`docs.txt`).
    docs: BTreeMap<String, String>,
    supers: Vec<(String, String, BTreeSet<String>)>,
    /// (stage 20) The types Kotlin names otherwise, by crate ([`Scan::type_crates`]): each crate's `kt_renamed!`.
    type_crates: BTreeSet<(String, String, String)>,
    packages: BTreeSet<(String, String)>,
    /// (stage 20) The public types Kotlin names otherwise (a doc line's name), by Rust's name: (name, crate). Rust's
    /// prelude has them by that name, which another crate's type may have too (`Posture`, the UI's
    /// `UiMediaScope.Posture` and material3-adaptive's).
    renamed: BTreeSet<(String, String)>,
    /// (stage 20) The test compiling the libraries' samples ([`SAMPLES_TEST`]).
    samples_test: String,
    /// (stage 20) The composables without a sample ([`Samples::missing`]).
    unsampled: Vec<String>,
}

fn kotlin_index(root: &Path, packages: &[Package]) -> Result<KotlinIndex, String> {
    let mut scan = Scan::default();
    let mut files = Vec::new();
    let only = |name: &str| API_MODULES.iter().find(|(c, _)| *c == name).map(|(_, m)| *m);
    for p in packages.iter().filter(|p| API_CRATES.contains(&p.name.as_str()) || only(&p.name).is_some()) {
        if let Some(lib) = p.targets.iter().find(|t| t.lib) {
            let mut all = sources(lib)?;
            for s in &mut all {
                expand_local_macros(&mut s.file.items);
            }
            // ((stage 21) only what a path from outside the crate reaches is its API: a private module's `pub` items
            // that nothing re-exports aren't names of it)
            let mut exports = crate::reachable::Exports::default();
            for s in &all {
                exports.add_file(&s.module, s.public, &s.file.items);
            }
            for s in &all {
                unexported(&exports, &lib.krate, &s.module, s.public, &s.file.items, &mut scan.unexported);
            }
            for s in all {
                if let Some(modules) = only(&p.name)
                    && !modules.contains(&s.module.join("::").as_str())
                {
                    continue;
                }
                if s.module.first().is_some_and(|top| is_backend(&p.name, top)) {
                    continue;
                }
                files.push((lib.krate.clone(), s));
            }
        }
    }
    // ((stage 20) a renamed type's Rust name that a file has from the standard library — `Range`, the text's
    // `AnnotatedString.Range` and `std::ops::Range` —: the standard one written by its path there)
    let renamed: BTreeSet<String> = files.iter().flat_map(|(_, s)| renamed_type_names(&s.file.items)).collect();
    for (_, s) in &mut files {
        std_paths(&mut s.file, &renamed);
    }
    // (first what every file says of futures and overloads, which the items then read)
    for (krate, s) in &files {
        scan.krate = krate.clone();
        prescan(&s.file.items, &mut scan);
    }
    for (krate, s) in &files {
        scan.krate = krate.clone();
        let module = s.module.join("::");
        let cx = Cx { krate, module: &module, public: s.public };
        collect(&s.file.items, &cx, &mut scan);
    }
    let mut items = std::mem::take(&mut scan.items);
    items.retain(|i| !NOT_KOTLIN.contains(&(i.krate.as_str(), i.owner.as_str(), i.rust.as_str())));
    default_constructors(&mut items, &scan.bare_types);
    items.sort();
    items.dedup();
    interface_supertypes(&items, &scan.trait_impls, &mut scan.derefs);
    let names = package_names(&items, &scan.declared, &scan.type_crates, &unnamed_types(&scan), root)?;
    // ((stage 20) the free functions and values, by Rust's names: those the prelude doesn't bring into scope are
    // `outside` records too)
    let free: BTreeSet<(String, String, String)> = items
        .iter()
        .filter(|i| i.owner.is_empty() && i.via.is_empty() && matches!(i.kind, "Function" | "Value"))
        // (not the kt shims', nor a hidden module's, nor a Kotlin object's member — `Illuminant.A`, of the module
        // `colorspace::Illuminant`, read through its qualifier —, nor a one-letter name a type parameter may have)
        .filter(|i| {
            !kt_shim(&i.krate, &i.module)
                && !i.module.split("::").any(|m| m.starts_with("__") || m.starts_with(|c: char| c.is_ascii_uppercase()))
                && i.rust.chars().nth(1).is_some()
        })
        .map(|i| (i.rust.clone(), i.krate.clone(), i.module.clone()))
        .collect();
    // ((stage 20) the types Kotlin names otherwise, by Rust's names too: the generated Rust's path of one the prelude
    // doesn't bring into scope, `TextFieldBuffer.ChangeList`'s `::kompoz::foundation::text::input::ChangeList`)
    let mut reachable = names.clone();
    reachable.extend(scan.type_crates.iter().map(|(krate, rust, _)| (rust.clone(), krate.clone())));
    let typed: BTreeSet<(String, String, String)> = scan.bare_types.union(&scan.renamed_types).cloned().collect();
    let outside = crate::libraries::outside_prelude(root, &reachable, &typed, &free)?;
    // ((stage 20) the renamed types' too, by Rust's names: the UI's `Posture` (`UiMediaScope.Posture`), by its path
    // where the prelude has material3-adaptive's)
    let reached = crate::libraries::prelude_modules(root, &reachable, &typed, &free)?;
    // (a doc line naming a type is one Kotlin type name, dotted where it is nested: what the generator reads a
    // written type as, and what the editors show of it)
    let bad: Vec<String> = scan
        .types
        .iter()
        .filter(|(kotlin, _)| !kotlin.split('.').all(kotlin_text_ident))
        .map(|(kotlin, rust)| {
            format!("the doc line ``Kotlin: `{kotlin}` `` of the type `{rust}` isn't a Kotlin type name")
        })
        .collect();
    if !bad.is_empty() {
        return Err(bad.join("\n"));
    }
    let fragments = render_fragments(&items, &scan, &names, &outside, &reached);
    let samples = collect_samples(root, packages, &items)?;
    let docs = render_docs(&items, &scan, &samples.by_item);
    let mut supers: Vec<(String, String, BTreeSet<String>)> = Vec::new();
    for (ty, sup) in &scan.derefs {
        supers.push((ty.clone(), sup.clone(), deref_origin(&scan, ty, sup)));
    }
    for (ty, sup) in &scan.alias_supers {
        supers.push((ty.clone(), sup.clone(), scan.origin("alias-super", &pair(ty, sup)).cloned().collect()));
    }
    Ok(KotlinIndex {
        fragments,
        docs,
        supers,
        type_crates: scan.type_crates.clone(),
        packages: names,
        renamed: scan.renamed_types.iter().map(|(name, krate, _)| (name.clone(), krate.clone())).collect(),
        samples_test: samples.test,
        unsampled: samples.missing,
    })
}

/// A name of Kotlin's (a segment of a qualified one): a letter or `_`, then letters, digits and `_`.
fn kotlin_text_ident(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// (stage 20) The test compiling every library's samples ([`collect_samples`]).
pub(crate) const SAMPLES_TEST: &str = "crates/core/kompoz/tests/kotlin_samples.rs";

/// (stage 20) The libraries' samples (kompoz-api-index's `samples`): each API crate's `samples/*.kr`.
struct Samples {
    /// Each item's, by (crate, [`sample_key`]): (the sample function, its body), in the files' order.
    by_item: BTreeMap<(String, String), Vec<(String, String)>>,
    /// The test compiling them all ([`SAMPLES_TEST`]), each crate's files in a module of its own.
    test: String,
    /// The composables without one: `kompoz_foundation: LazyColumn`.
    missing: Vec<String>,
}

/// (stage 20) The samples of the API crates' composables, read from each crate's `samples/` directory and checked:
/// each a function of a unique name whose `@Sample(…)` names composables of its crate (by their Kotlin names, as
/// the index has them) or (stage 20 K1) other items of it ([`sample_key`]: `HttpClient.get`); and the test that compiles them, so that none rots. The composables without a sample are
/// told ([`Samples::missing`]): every public composable has one, as Compose's do.
fn collect_samples(root: &Path, packages: &[Package], items: &[KItem]) -> Result<Samples, String> {
    let composables: BTreeSet<(&str, &str)> = items
        .iter()
        .filter(|i| i.flags.contains("KOMPOZABLE") && matches!(i.kind, "Function" | "Overload"))
        .map(|i| (i.krate.as_str(), i.kotlin.as_str()))
        .collect();
    let krates: BTreeSet<&str> = items.iter().map(|i| i.krate.as_str()).collect();
    // ((stage 20 K1) what else a sample may show: any item of its crate, a member by its type's name — a library
    // without composables, kompoz-http's `HttpClient`, `HttpClient.get` —)
    let shown_items: BTreeSet<(&str, String)> =
        items.iter().filter(|i| i.kind != "Overload").map(|i| (i.krate.as_str(), sample_key(i))).collect();
    let mut by_item: BTreeMap<(String, String), Vec<(String, String)>> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut errors = Vec::new();
    let mut modules = String::new();
    let umbrella = root.join("crates/core/kompoz");
    for p in packages {
        let Some(lib) = p.targets.iter().find(|t| t.lib && krates.contains(t.krate.as_str())) else { continue };
        let dir = p.dir.join(kompoz_api_index::samples::DIR);
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|f| f.extension().is_some_and(|x| x == "kr"))
            .collect();
        files.sort();
        if files.is_empty() {
            continue;
        }
        let module = lib.krate.strip_prefix("kompoz_").unwrap_or(&lib.krate);
        let _ = writeln!(modules, "\nmod {module} {{\n    use kompoz::prelude::*;");
        // (the resources its samples read, `Res.string.greeting`: an app's, its `samples/kompozResources`)
        let resources = dir.join("kompozResources");
        if resources.is_dir() {
            let path = pathdiff(&resources, &umbrella);
            let _ = writeln!(modules, "    kompoz_resources!(dir = {path:?});");
        }
        for f in &files {
            let file = shown(root, f);
            let text = read(f)?;
            let found = match kompoz_api_index::samples::read(&text) {
                Ok(found) => found,
                Err(e) => {
                    errors.push(format!("{file}: {e}"));
                    continue;
                }
            };
            if found.is_empty() {
                errors.push(format!("{file}: no `@Sample(…)` function"));
            }
            for s in found {
                let at = format!("{file}:{}", s.line);
                if let Some(other) = names.insert(s.name.clone(), at.clone()) {
                    errors.push(format!("{at}: a second sample `{}` (the first at {other})", s.name));
                }
                for shown in &s.shows {
                    if !composables.contains(&(lib.krate.as_str(), shown.as_str()))
                        && !shown_items.contains(&(lib.krate.as_str(), shown.clone()))
                    {
                        errors.push(format!("{at}: `{shown}` in `@Sample(…)` is no item of {}", lib.krate));
                        continue;
                    }
                    by_item
                        .entry((lib.krate.clone(), shown.clone()))
                        .or_default()
                        .push((s.name.clone(), s.code.clone()));
                }
            }
            let path = pathdiff(f, &umbrella);
            let _ = writeln!(modules, "    kompoz_file!({path:?});");
        }
        modules.push_str("}\n");
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let missing = composables
        .iter()
        .filter(|(k, n)| !by_item.contains_key(&(k.to_string(), n.to_string())))
        .map(|(k, n)| format!("{k}: {n}"))
        .collect();
    let test = format!(
        "//! @generated by `cargo xtask kotlin-index` (do not edit): the samples the editors show in the documentation of\n\
         //! the composables (each library's `samples/*.kr`, kompoz-api-index's `samples`), compiled as Compose's sample\n\
         //! functions are, so that none rots.\n\n\
         #![allow(non_snake_case, non_upper_case_globals, dead_code, unused)]\n{modules}\n\
         fn main() {{}}\n"
    );
    Ok(Samples { by_item, test, missing })
}

/// (stage 20 K1) The name a sample shows an item by: its Kotlin name, a member's with its type's (`HttpClient.get`; a
/// constructor, `HttpClient`, and a composable by their own).
fn sample_key(i: &KItem) -> String {
    let composable = i.flags.contains("KOMPOZABLE") && matches!(i.kind, "Function" | "Overload");
    // (an object's function Kotlin names with its object already, `FileKit.scanFiles`: as it is)
    let owned = i.kotlin.strip_prefix(i.owner.as_str()).is_some_and(|rest| rest.starts_with('.'));
    if i.owner.is_empty() || i.owner == i.kotlin || composable || owned {
        i.kotlin.clone()
    } else {
        format!("{}.{}", i.owner, i.kotlin)
    }
}

/// `path` relative to the directory `base` (both under the workspace's root), with `/`s: `../kompoz-foundation/
/// samples/lazy.kr` of the umbrella's.
fn pathdiff(path: &Path, base: &Path) -> String {
    let p: Vec<_> = path.components().collect();
    let b: Vec<_> = base.components().collect();
    let common = p.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let mut out: Vec<String> = vec!["..".to_string(); b.len() - common];
    out.extend(p[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    out.join("/")
}

/// (stage 20) The traits' associated types the items' parameters name through a type parameter bounded by the trait
/// (`install<P: HttpClientPlugin>(plugin: P, configure: impl FnOnce(&mut P::Config))`: `HttpClientPlugin`, `Config`):
/// those whose impls the fragments record (`assoc-type`), what Kotlin's call giving the type parameter a value makes of
/// them.
fn assoc_types_named(items: &[KItem]) -> BTreeSet<(&str, &str)> {
    let mut out = BTreeSet::new();
    for it in items {
        for (param, bounds) in &it.type_bounds {
            let traits: Vec<&str> = bounds
                .split('+')
                .map(|b| b.trim().split('<').next().unwrap_or("").rsplit("::").next().unwrap_or("").trim())
                .filter(|b| !b.is_empty())
                .collect();
            let prefix = format!("{param}::");
            let texts = it.params.iter().flat_map(|p| {
                std::iter::once(p.ty.as_str()).chain(p.lambda.iter().flat_map(|l| l.inputs.iter().map(String::as_str)))
            });
            for t in texts {
                let mut rest = t;
                while let Some(at) = rest.find(&prefix) {
                    let before = rest[..at].chars().next_back();
                    let after = &rest[at + prefix.len()..];
                    let name: &str =
                        &after[..after.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(after.len())];
                    if !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':') && !name.is_empty() {
                        for tr in &traits {
                            out.insert((*tr, name));
                        }
                    }
                    rest = after;
                }
            }
        }
    }
    out
}

/// The crates saying a type's supertype: where the `Deref`, the supertrait or the interface's impl is.
fn deref_origin(scan: &Scan, ty: &str, sup: &str) -> BTreeSet<String> {
    let key = pair(ty, sup);
    scan.origin("deref", &key).chain(scan.origin("impl", &key)).cloned().collect()
}

/// Kotlin's subtyping of an interface the API has as a trait: a type implementing it (`impl Painter for
/// VectorPainter`) has its members (`with(painter) { draw(size) }` on a `VectorPainter`), as it has a supertrait's or
/// what it derefs to (`DEREFS`). The traits read are those of the API's own methods (Kotlin's interfaces: a trait
/// declaring methods the index has), implemented for named types ([`Scan::trait_impls`]: a blanket impl's types
/// can't be listed, a generic one's — `impl X for Arc<dyn Y>` — aren't the type's every value); the kt shims' traits
/// (`KtStr`: Kotlin's standard types, found by the value's type), the overloads' `…Args` traits (no members) and a
/// sealing trait (`Sealed`, as for supertraits) aren't.
fn interface_supertypes(items: &[KItem], impls: &BTreeSet<(String, String)>, derefs: &mut BTreeSet<(String, String)>) {
    let interfaces: BTreeSet<&str> = items
        .iter()
        .filter(|i| i.kind == "Method" && i.owner.is_empty() && !i.via.is_empty())
        .map(|i| i.via.as_str())
        .collect();
    for (ty, t) in impls {
        if interfaces.contains(t.as_str()) && !t.starts_with("Kt") && !t.ends_with("Args") && t != "Sealed" && ty != t {
            derefs.insert((ty.clone(), t.clone()));
        }
    }
}

/// Public items of the API crates that Kotlin doesn't call (by crate, owner and Rust name): what Kotlin's name is
/// another crate's item, or Rust's form of what Kotlin has as overloads. kompoz-test's one-line `Text` (the lower
/// crates' tests' stand-in) is Material's `Text` in Kotlin (stage 12's D9: Compose's `Text` is material3's, 14 sp
/// outside a `MaterialTheme`). A flow's plain `collect` (WP5): Kotlin's `collect` takes a suspending collector,
/// `collect_async` (doc-lined `collect`), `Flow`'s and `AsFlow`'s. (stage 20) `Arrangement`'s spaced and aligned arrangements of either
/// axis's alignment (`spaced_by_aligned<L>`, `aligned<L>`): Kotlin's are Compose's overloads by the alignment's
/// type, `spacedBy(space, alignment: Alignment.Horizontal): Arrangement.Horizontal` and the vertical one.
const NOT_KOTLIN: &[(&str, &str, &str)] = &[
    ("kompoz_test", "", "Text"),
    ("kompoz_coroutines", "Flow", "collect"),
    ("kompoz_coroutines", "", "collect"),
    ("kompoz_foundation", "Arrangement", "spaced_by_aligned"),
    ("kompoz_foundation", "Arrangement", "aligned"),
    ("kompoz_foundation", "AbsoluteArrangement", "spaced_by_aligned"),
];

/// (stage 21) The `pub` items of the module `module` of `krate` (`public`: it and every module on the way public; its
/// inline modules' too) that a path from outside the crate doesn't reach ([`crate::reachable::Exports`]): a private
/// module's items nothing re-exports, a test module's. Not the crate's API, they are no names of the Kotlin index:
/// no free function, value, trait, type or package name of them is a candidate of the Kotlin syntax's names
/// (kompoz-trash's `recycle_info::parse`, which nothing exports, isn't what a bare `parse(…)` calls). A type's
/// members stay: a value of a type nothing names (a future a public function gives, `AwaitPointerEvent`) has them.
fn unexported(
    exports: &crate::reachable::Exports,
    krate: &str,
    module: &[String],
    public: bool,
    items: &[Item],
    out: &mut BTreeSet<(String, String, String)>,
) {
    for item in items {
        let ident = match item {
            Item::Struct(i) => &i.ident,
            Item::Enum(i) => &i.ident,
            Item::Trait(i) => &i.ident,
            Item::Type(i) => &i.ident,
            Item::Union(i) => &i.ident,
            Item::Fn(i) => &i.sig.ident,
            Item::Const(i) => &i.ident,
            Item::Static(i) => &i.ident,
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    let mut path = module.to_vec();
                    path.push(unraw(&m.ident));
                    unexported(exports, krate, &path, public && is_pub(&m.vis), inner, out);
                }
                continue;
            }
            _ => continue,
        };
        // (a public module's items are what their own visibility says; `collect` reads only the `pub` ones)
        let name = unraw(ident);
        if !public && !exports.exported(module, &name) {
            out.insert((krate.to_string(), module.join("::"), name));
        }
    }
}

/// Expands, in place, the invocations of a file's own `macro_rules!` that make items from types' names: a macro of
/// one arm taking `$name:ident`s and `$flag:literal`s, comma-separated (`transforms!(DrawScope);`, the transforms of
/// each drawing scope; `string_values!(Parameters, ParametersBuilder, false);`, Ktor's `StringValues` and its
/// builder's members), invoked with an identifier or a literal for each. What such a macro makes is the API as much
/// as what is written out; other macros' items aren't read.
fn expand_local_macros(items: &mut Vec<Item>) {
    let mut macros: BTreeMap<String, (Vec<String>, TokenStream)> = BTreeMap::new();
    for item in items.iter() {
        if let Item::Macro(m) = item
            && m.mac.path.is_ident("macro_rules")
            && let Some(name) = &m.ident
            && let Some(arm) = simple_arm(m.mac.tokens.clone())
        {
            macros.insert(name.to_string(), arm);
        }
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items.drain(..) {
        match item {
            Item::Macro(m) if m.ident.is_none() => {
                let name = m.mac.path.get_ident().map(|i| i.to_string()).unwrap_or_default();
                let expanded = macros.get(&name).and_then(|(params, body)| {
                    let args = simple_args(m.mac.tokens.clone()).filter(|a| a.len() == params.len())?;
                    let by: BTreeMap<&str, &TokenTree> = params.iter().map(String::as_str).zip(&args).collect();
                    syn::parse2::<syn::File>(substitute(body.clone(), &by)).ok()
                });
                match expanded {
                    Some(file) => out.extend(file.items),
                    None => out.push(Item::Macro(m)),
                }
            }
            Item::Mod(mut m) => {
                if let Some((_, inner)) = &mut m.content {
                    expand_local_macros(inner);
                }
                out.push(Item::Mod(m));
            }
            other => out.push(other),
        }
    }
    *items = out;
}

/// A `macro_rules!` body of one arm `($a:ident, $b:literal, …) => { … }`: the parameters' names and the arm's body.
fn simple_arm(tokens: TokenStream) -> Option<(Vec<String>, TokenStream)> {
    let tts: Vec<TokenTree> = tokens.into_iter().collect();
    let (matcher, body) = match tts.as_slice() {
        [TokenTree::Group(m), TokenTree::Punct(eq), TokenTree::Punct(gt), TokenTree::Group(b), rest @ ..]
            if eq.as_char() == '='
                && gt.as_char() == '>'
                && rest.iter().all(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ';')) =>
        {
            (m.stream(), b.stream())
        }
        _ => return None,
    };
    let m: Vec<TokenTree> = matcher.into_iter().collect();
    let mut params = Vec::new();
    for part in m.split(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ',')) {
        match part {
            [TokenTree::Punct(d), TokenTree::Ident(name), TokenTree::Punct(c), TokenTree::Ident(kind)]
                if d.as_char() == '$' && c.as_char() == ':' && (kind == "ident" || kind == "literal") =>
            {
                params.push(name.to_string())
            }
            // (a trailing comma)
            [] if !params.is_empty() => {}
            _ => return None,
        }
    }
    (!params.is_empty()).then_some((params, body))
}

/// An invocation's arguments, each one identifier or literal, comma-separated.
fn simple_args(tokens: TokenStream) -> Option<Vec<TokenTree>> {
    let tts: Vec<TokenTree> = tokens.into_iter().collect();
    let mut args = Vec::new();
    for part in tts.split(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ',')) {
        match part {
            [t @ (TokenTree::Ident(_) | TokenTree::Literal(_))] => args.push(t.clone()),
            [] if !args.is_empty() => {}
            _ => return None,
        }
    }
    Some(args)
}

/// `body` with each `$param` made what `by` gives it.
fn substitute(body: TokenStream, by: &BTreeMap<&str, &TokenTree>) -> TokenStream {
    let mut out = Vec::new();
    let mut tts = body.into_iter().peekable();
    while let Some(t) = tts.next() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '$' => {
                let arg = match tts.peek() {
                    Some(TokenTree::Ident(i)) => by.get(i.to_string().as_str()).copied(),
                    _ => None,
                };
                match arg {
                    Some(arg) => {
                        tts.next();
                        out.push(arg.clone());
                    }
                    None => out.push(TokenTree::Punct(p)),
                }
            }
            TokenTree::Group(g) => {
                let mut ng = proc_macro2::Group::new(g.delimiter(), substitute(g.stream(), by));
                ng.set_span(g.span());
                out.push(TokenTree::Group(ng));
            }
            other => out.push(other),
        }
    }
    out.into_iter().collect()
}

thread_local! {
    /// The fun interfaces found (traits implemented for the closures of a signature): the closures' bounds, and the
    /// impl's generics' (a future's, `impl<T, Fut: Future<Output = ()>, F: Fn(T) -> Fut> ResultHandler<T> for F`:
    /// a suspending lambda).
    #[allow(clippy::type_complexity)]
    static FUN_INTERFACES: std::cell::RefCell<BTreeMap<String, (Vec<TypeParamBound>, BTreeMap<String, Vec<TypeParamBound>>)>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

fn prescan(items: &[Item], scan: &mut Scan) {
    for item in items {
        match item {
            Item::Impl(imp) if imp.trait_.is_none() => note_param_bounds(imp, scan),
            Item::Impl(imp) => {
                if let Some((path, _)) = &imp.trait_ {
                    let trait_name = path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
                    // ((stage 20) `impl Copy for X`: X Copy, where neither is generic)
                    if trait_name == "Copy"
                        && imp.generics.params.is_empty()
                        && let Type::Path(p) = &*imp.self_ty
                        && let Some(seg) = p.path.segments.last()
                        && seg.arguments.is_none()
                    {
                        let entry = scan.copy_types.entry(seg.ident.to_string()).or_default();
                        entry.insert(scan.krate.clone(), true);
                    }
                    let types = scan.implementors.entry(trait_name.clone()).or_insert_with(|| Some(BTreeSet::new()));
                    match (&*imp.self_ty, types.as_mut()) {
                        (Type::Path(p), Some(types)) if imp.generics.type_params().next().is_none() => {
                            types.insert(p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default());
                        }
                        _ => *types = None,
                    }
                    // ((stage 14 WPD) a generic type's impl for its every value too: `impl<T, K> MatchResultOf<T> for
                    // BackStackMatchResult<T, K>`, its arguments the impl's own type parameters)
                    let own: Vec<String> = imp.generics.type_params().map(|t| t.ident.to_string()).collect();
                    let every_value = |args: &syn::PathArguments| match args {
                        syn::PathArguments::None => imp.generics.params.is_empty(),
                        syn::PathArguments::AngleBracketed(a) => {
                            imp.generics.const_params().next().is_none()
                                && a.args.iter().all(|g| match g {
                                    syn::GenericArgument::Type(Type::Path(t)) => {
                                        t.qself.is_none()
                                            && t.path.get_ident().is_some_and(|i| own.contains(&i.to_string()))
                                    }
                                    syn::GenericArgument::Lifetime(_) => true,
                                    _ => false,
                                })
                        }
                        _ => false,
                    };
                    if let Type::Path(p) = &*imp.self_ty
                        && p.qself.is_none()
                        && let Some(last) = p.path.segments.last()
                        && every_value(&last.arguments)
                    {
                        scan.trait_impls.insert((last.ident.to_string(), trait_name.clone()));
                        scan.note("impl", pair(&last.ident.to_string(), &trait_name));
                    }
                    // ((stage 20) a Kotlin exception; a type Kotlin awaits; a trait's associated types)
                    let plain_self = match &*imp.self_ty {
                        Type::Path(p) if p.qself.is_none() && imp.generics.type_params().next().is_none() => {
                            p.path.segments.last().filter(|s| s.arguments.is_none()).map(|s| s.ident.to_string())
                        }
                        _ => None,
                    };
                    if let Some(ty) = &plain_self {
                        // (the Kotlin classes it is thrown as: the impl's doc line, ``Kotlin: `ClientRequestException,
                        // ServerResponseException` ``)
                        if trait_name == "KtThrowable" {
                            let classes = kotlin_doc(&imp.attrs)
                                .map(|d| {
                                    d.split(',').map(str::trim).filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" ")
                                })
                                .unwrap_or_default();
                            scan.note("exception", ty.clone());
                            scan.exceptions.insert(ty.clone(), classes);
                        }
                        let output = imp.items.iter().find_map(|i| match i {
                            syn::ImplItem::Type(t) if t.ident == "Output" => Some(text(t.ty.to_token_stream())),
                            _ => None,
                        });
                        if trait_name == "IntoFuture"
                            && kotlin_doc(&imp.attrs).as_deref() == Some("suspend")
                            && let Some(output) = output
                        {
                            scan.note("into-future", ty.clone());
                            scan.into_futures.insert(ty.clone(), output);
                        }
                        if !STD_TRAITS.contains(&trait_name.as_str()) {
                            for i in &imp.items {
                                if let syn::ImplItem::Type(t) = i {
                                    let target = text(t.ty.to_token_stream());
                                    let key = (ty.clone(), trait_name.clone(), t.ident.to_string(), target);
                                    scan.note("assoc-type", format!("{}\u{1}{}\u{1}{}", key.0, key.1, key.2));
                                    scan.assoc_types.insert(key);
                                }
                            }
                        }
                    }
                    if trait_name == "Future" {
                        scan.futures.insert(type_name(&imp.self_ty));
                        let output = imp.items.iter().find_map(|i| match i {
                            syn::ImplItem::Type(t) if t.ident == "Output" => Some(t.ty.clone()),
                            _ => None,
                        });
                        // (the type's arguments, each a type parameter of the impl's: what the output names)
                        let params: Option<Vec<String>> = match &*imp.self_ty {
                            Type::Path(p) => match p.path.segments.last().map(|s| &s.arguments) {
                                Some(syn::PathArguments::AngleBracketed(a)) => a
                                    .args
                                    .iter()
                                    .filter(|g| !matches!(g, syn::GenericArgument::Lifetime(_)))
                                    .map(|g| match g {
                                        syn::GenericArgument::Type(Type::Path(t)) => {
                                            t.path.get_ident().map(|i| i.to_string())
                                        }
                                        _ => None,
                                    })
                                    .collect(),
                                _ => Some(Vec::new()),
                            },
                            _ => None,
                        };
                        if let (Some(output), Some(params)) = (output, params) {
                            scan.future_outputs.insert(type_name(&imp.self_ty), (params, output));
                        }
                    }
                    if trait_name == "Deref"
                        && let Some(target) = imp.items.iter().find_map(|i| match i {
                            syn::ImplItem::Type(t) if t.ident == "Target" => Some(type_name(&t.ty)),
                            _ => None,
                        })
                    {
                        scan.note("deref", pair(&type_name(&imp.self_ty), &target));
                        scan.derefs.insert((type_name(&imp.self_ty), target));
                    }
                    if trait_name == "From"
                        && let Some(sub) = from_source(path)
                        && let Some(doc) = kotlin_doc(&imp.attrs)
                    {
                        let sup = type_name(&imp.self_ty);
                        match doc.split_once(" : ") {
                            Some((a, b)) if a.trim() == sub && b.trim() == sup => {
                                scan.note("subtype", pair(&sub, &sup));
                                scan.subtypes.insert((sub, sup));
                            }
                            _ => panic!("`impl From<{sub}> for {sup}`'s doc line must be ``Kotlin: `{sub} : {sup}` ``"),
                        }
                    }
                    if trait_name.ends_with("Args") {
                        let assoc = imp
                            .items
                            .iter()
                            .filter_map(|i| match i {
                                syn::ImplItem::Type(t) => Some((t.ident.to_string(), t.ty.clone())),
                                _ => None,
                            })
                            .collect();
                        scan.overloads.entry(trait_name.clone()).or_default().push((
                            (*imp.self_ty).clone(),
                            kotlin_doc(&imp.attrs),
                            assoc,
                        ));
                    }
                    // A Kotlin fun interface (`fun interface FlexBoxConfig`): a trait implemented for the closures of
                    // one signature (`impl<F: Fn(&mut FlexBoxConfigScope)> FlexBoxConfig for F`) takes a lambda.
                    if let Type::Path(self_ty) = &*imp.self_ty
                        && self_ty.path.segments.len() == 1
                        && let Some(bounds) = imp.generics.params.iter().find_map(|p| match p {
                            syn::GenericParam::Type(tp) if self_ty.path.segments[0].ident == tp.ident => {
                                Some(tp.bounds.iter().cloned().collect::<Vec<_>>())
                            }
                            _ => None,
                        })
                        && bounds.iter().any(|b| matches!(b, TypeParamBound::Trait(t) if t.path.segments.last().is_some_and(|s| s.ident == "Fn")))
                    {
                        let generics = bounds_of(&imp.generics);
                        FUN_INTERFACES.with(|f| f.borrow_mut().insert(trait_name, (bounds, generics)));
                    }
                }
            }
            // (a crate's own alias of a boxed future — kompoz-coroutines' `BoxFuture`, what `Flow::collect` gives —:
            // a future, so a function giving one suspends)
            Item::Type(t)
                if !is_pub(&t.vis) && t.generics.params.is_empty() && boxed_future_output(&t.ty).is_some() =>
            {
                scan.futures.insert(t.ident.to_string());
            }
            Item::Type(t) if is_pub(&t.vis) && boxed_future_output(&t.ty).is_some() => {
                let params = t
                    .generics
                    .params
                    .iter()
                    .filter_map(|p| match p {
                        syn::GenericParam::Type(tp) => Some(tp.ident.to_string()),
                        _ => None,
                    })
                    .collect();
                let output = boxed_future_output(&t.ty).expect("a boxed future");
                scan.boxed_futures.insert(t.ident.to_string(), (params, output));
            }
            Item::Type(t) if is_pub(&t.vis) && matches!(&*t.ty, Type::TraitObject(_)) => {
                scan.trait_object_aliases.insert(t.ident.to_string());
                // (what is of the trait is of the alias: `DynTooltipScope` for a `dyn TooltipScope` receiver)
                if let Type::TraitObject(o) = &*t.ty
                    && let Some(TypeParamBound::Trait(tb)) = o.bounds.first()
                    && let Some(seg) = tb.path.segments.last()
                {
                    scan.alias_supers.insert((seg.ident.to_string(), t.ident.to_string()));
                    scan.note("alias-super", pair(&seg.ident.to_string(), &t.ident.to_string()));
                }
            }
            Item::Type(t) if t.generics.params.is_empty() && is_pub(&t.vis) => {
                let mut f = FindFn(false);
                f.visit_type(&t.ty);
                if f.0 {
                    let entry = scan.aliases.entry(t.ident.to_string()).or_insert_with(|| Some((*t.ty).clone()));
                    if entry
                        .as_ref()
                        .is_some_and(|known| known.to_token_stream().to_string() != t.ty.to_token_stream().to_string())
                    {
                        *entry = None;
                    }
                }
            }
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    prescan(inner, scan);
                }
            }
            Item::Struct(syn::ItemStruct { vis, ident, generics, .. })
            | Item::Enum(syn::ItemEnum { vis, ident, generics, .. })
            | Item::Trait(syn::ItemTrait { vis, ident, generics, .. })
                if is_pub(vis) =>
            {
                // ((stage 20) a struct's or enum's `#[derive(Copy)]`: Copy where it isn't generic)
                let attrs = match item {
                    Item::Struct(s) => Some(&s.attrs),
                    Item::Enum(e) => Some(&e.attrs),
                    _ => None,
                };
                if let Some(attrs) = attrs {
                    let copy = generics.type_params().next().is_none() && derives(attrs, "Copy");
                    let entry = scan.copy_types.entry(ident.to_string()).or_default();
                    let was = entry.entry(scan.krate.clone()).or_insert(false);
                    *was |= copy;
                }
                let params: Vec<String> = generics
                    .params
                    .iter()
                    .filter_map(|p| match p {
                        GenericParam::Type(tp) => Some(tp.ident.to_string()),
                        _ => None,
                    })
                    .collect();
                if !params.is_empty() {
                    scan.note("generics", ident.to_string());
                    let entry = scan.generics.entry(ident.to_string()).or_insert_with(|| Some(params.clone()));
                    if entry.as_ref().is_some_and(|known| *known != params) {
                        *entry = None;
                    }
                }
                // (a trait's supertraits are Kotlin's supertypes of the interface it is: their members are its too —
                // `StyleScope : BorderScope, …`; a `Deref<Target = Density>` one makes it a `Density`)
                if let Item::Trait(t) = item {
                    if t.items.is_empty() && !t.supertraits.is_empty() && matches!(t.vis, syn::Visibility::Public(_)) {
                        scan.supertraits_only.insert(ident.to_string());
                        scan.note("supertraits-only", ident.to_string());
                    }
                    for bound in &t.supertraits {
                        let TypeParamBound::Trait(tb) = bound else { continue };
                        let Some(seg) = tb.path.segments.last() else { continue };
                        let name = seg.ident.to_string();
                        if name == "Send" || name == "Sync" {
                            scan.thread_safe.insert(ident.to_string());
                            scan.note("thread-safe", ident.to_string());
                        }
                        if name == "Deref" {
                            if let syn::PathArguments::AngleBracketed(a) = &seg.arguments
                                && let Some(target) = a.args.iter().find_map(|g| match g {
                                    syn::GenericArgument::AssocType(at) if at.ident == "Target" => {
                                        Some(type_name(&at.ty))
                                    }
                                    _ => None,
                                })
                            {
                                scan.note("deref", pair(&ident.to_string(), &target));
                                scan.derefs.insert((ident.to_string(), target));
                            }
                        } else if !matches!(
                            name.as_str(),
                            "Sized"
                                | "Any"
                                | "Send"
                                | "Sync"
                                | "Unpin"
                                | "Clone"
                                | "Copy"
                                | "Debug"
                                | "Display"
                                | "Default"
                                | "PartialEq"
                                | "Eq"
                                | "PartialOrd"
                                | "Ord"
                                | "Hash"
                                | "AsRef"
                                | "AsMut"
                                | "Borrow"
                                | "Sealed"
                        ) {
                            scan.note("deref", pair(&ident.to_string(), &name));
                            scan.derefs.insert((ident.to_string(), name));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Finds a closure trait (`Fn`, `FnMut`, `FnOnce`) in a type.
struct FindFn(bool);

impl<'ast> Visit<'ast> for FindFn {
    fn visit_path_segment(&mut self, s: &'ast syn::PathSegment) {
        if matches!(s.ident.to_string().as_str(), "Fn" | "FnMut" | "FnOnce")
            && matches!(s.arguments, syn::PathArguments::Parenthesized(_))
        {
            self.0 = true;
        }
        syn::visit::visit_path_segment(self, s);
    }
}

/// `ty` with the closures' aliases it names written out (`Option<Callback>` → `Option<Rc<dyn Fn()>>`): what the
/// generator reads of a lambda parameter.
fn expand_aliases(ty: &Type, aliases: &BTreeMap<String, Option<Type>>) -> Type {
    struct Expand<'a>(&'a BTreeMap<String, Option<Type>>, u8);
    impl syn::visit_mut::VisitMut for Expand<'_> {
        fn visit_type_mut(&mut self, t: &mut Type) {
            if let Type::Path(p) = t
                && p.qself.is_none()
                && let Some(last) = p.path.segments.last()
                && last.arguments.is_empty()
                && let Some(Some(target)) = self.0.get(&last.ident.to_string())
                && self.1 < 4
            {
                *t = target.clone();
                self.1 += 1;
                self.visit_type_mut(t);
                self.1 -= 1;
                return;
            }
            syn::visit_mut::visit_type_mut(self, t);
        }
    }
    let mut out = ty.clone();
    syn::visit_mut::VisitMut::visit_type_mut(&mut Expand(aliases, 0), &mut out);
    out
}

struct Cx<'a> {
    krate: &'a str,
    module: &'a str,
    public: bool,
}

fn is_pub(v: &Visibility) -> bool {
    matches!(v, Visibility::Public(_))
}

/// (stage 21) The types nothing exports, (crate, Rust's name): of [`Scan::unexported`], those no type of the crate
/// of the name that a path reaches is.
fn unnamed_types(scan: &Scan) -> BTreeSet<(String, String)> {
    let named: BTreeSet<(&str, &str)> =
        scan.bare_types.union(&scan.renamed_types).map(|(name, krate, _)| (krate.as_str(), name.as_str())).collect();
    scan.unexported
        .iter()
        .filter(|(krate, _, name)| !named.contains(&(krate.as_str(), name.as_str())))
        .map(|(krate, _, name)| (krate.clone(), name.clone()))
        .collect()
}

/// (stage 21) Whether the item `ident` of the module of `cx` is one a path from outside its crate doesn't reach
/// ([`Scan::unexported`]): no name of the API.
fn unnamed(cx: &Cx, ident: &syn::Ident, scan: &Scan) -> bool {
    scan.unexported.contains(&(cx.krate.to_string(), cx.module.to_string(), unraw(ident)))
}

fn collect(items: &[Item], cx: &Cx, scan: &mut Scan) {
    let twins = async_twins(items.iter().filter_map(|i| match i {
        Item::Fn(f) => Some((f.attrs.as_slice(), &f.sig)),
        _ => None,
    }));
    for item in items {
        match item {
            Item::Fn(f) if is_pub(&f.vis) && !hidden(&f.attrs) && !unnamed(cx, &f.sig.ident, scan) => {
                let mut it = function(cx, &f.attrs, &f.sig, "", "", scan);
                mark_twins(&mut it, &f.sig, &twins, scan);
                note_docs(scan, &f.attrs, &it);
                scan.items.extend(it);
            }
            Item::Const(c) if is_pub(&c.vis) && !hidden(&c.attrs) && !unnamed(cx, &c.ident, scan) => {
                let it = value(cx, &c.ident, &c.ty, "Value", "");
                note_docs(scan, &c.attrs, std::slice::from_ref(&it));
                scan.items.push(it);
                // ((stage 17 K8) a doc line ``Kotlin: `VideoPlayerState.MAX_PLAYBACK_SPEED` ``: an interface's
                // companion constant too, which Rust keeps free — a trait's constant would make it no object)
                if let Some(kotlin) = kotlin_doc(&c.attrs).filter(|d| d.contains('.') && !d.contains(['(', ' '])) {
                    let mut it = value(cx, &c.ident, &c.ty, "Value", "");
                    it.kotlin = kotlin;
                    scan.items.push(it);
                }
            }
            Item::Static(s) if is_pub(&s.vis) && !hidden(&s.attrs) && !unnamed(cx, &s.ident, scan) => {
                let it = value(cx, &s.ident, &s.ty, "Value", "");
                note_docs(scan, &s.attrs, std::slice::from_ref(&it));
                scan.items.push(it);
            }
            Item::Enum(e) if is_pub(&e.vis) && !hidden(&e.attrs) && !unnamed(cx, &e.ident, scan) => {
                declare(cx, &e.attrs, &e.ident, scan);
                let owner = e.ident.to_string();
                // (WP7: carousel) an enum's doc line names it as Kotlin does too (`Path.Direction`), as a struct's
                if let Some(kotlin) = kotlin_doc(&e.attrs).filter(|d| !d.contains('(')) {
                    scan.type_crates.insert((cx.krate.to_string(), owner.clone(), kotlin.clone()));
                    scan.types.insert((kotlin, owner.clone()));
                }
                for v in &e.variants {
                    let params = match &v.fields {
                        Fields::Unit => Vec::new(),
                        Fields::Unnamed(u) => {
                            u.unnamed.iter().enumerate().map(|(i, f)| plain_param(&i.to_string(), &f.ty)).collect()
                        }
                        Fields::Named(n) => n
                            .named
                            .iter()
                            .map(|f| plain_param(&unraw(f.ident.as_ref().expect("named")), &f.ty))
                            .collect(),
                    };
                    // (an entry's doc line names it as Kotlin does: `Resumed` is `Lifecycle.State`'s `RESUMED`)
                    let rust = v.ident.to_string();
                    let kotlin = kotlin_doc(&v.attrs).filter(|d| !d.contains('(')).unwrap_or_else(|| rust.clone());
                    let mut it = base(cx, &kotlin, &rust, "Variant", &owner);
                    it.params = params;
                    it.ret = owner.clone();
                    note_docs(scan, &v.attrs, std::slice::from_ref(&it));
                    scan.items.push(it);
                }
            }
            // (a type alias's doc line names it as Kotlin does: `type VerticalArrangement = Arrangement<Vertical>` is
            // Kotlin's `Arrangement.Vertical`)
            Item::Type(ty) if is_pub(&ty.vis) && !hidden(&ty.attrs) && ty.generics.params.is_empty() => {
                declare(cx, &ty.attrs, &ty.ident, scan);
                if let Some(kotlin) = kotlin_doc(&ty.attrs).filter(|d| !d.contains('(')) {
                    scan.type_crates.insert((cx.krate.to_string(), ty.ident.to_string(), kotlin.clone()));
                    scan.types.insert((kotlin, ty.ident.to_string()));
                }
                // (an alias of a named type, not of a trait object or a closure: Kotlin's `typealias`)
                if matches!(&*ty.ty, Type::Path(_)) && boxed_future_output(&ty.ty).is_none() {
                    let target = text(ty.ty.to_token_stream());
                    scan.note("alias", ty.ident.to_string());
                    let entry = scan.type_aliases.entry(ty.ident.to_string()).or_insert_with(|| Some(target.clone()));
                    if entry.as_ref().is_some_and(|known| *known != target) {
                        *entry = None;
                    }
                }
            }
            // ((stage 20) a generic alias's doc line names it as Kotlin does, a type of no type arguments: its own are
            // Rust's alone — `type HorizontalOrVerticalArrangement<A> = Arrangement<A>`, of whichever layout's axis, is
            // Kotlin's `Arrangement.HorizontalOrVertical`)
            Item::Type(ty) if is_pub(&ty.vis) && !hidden(&ty.attrs) => {
                declare(cx, &ty.attrs, &ty.ident, scan);
                if let Some(kotlin) = kotlin_doc(&ty.attrs).filter(|d| !d.contains(['(', '<'])) {
                    scan.type_crates.insert((cx.krate.to_string(), ty.ident.to_string(), kotlin.clone()));
                    scan.types.insert((kotlin, ty.ident.to_string()));
                }
            }
            Item::Struct(s) if is_pub(&s.vis) && !hidden(&s.attrs) => {
                declare(cx, &s.attrs, &s.ident, scan);
                if let Some(kotlin) = kotlin_doc(&s.attrs).filter(|d| !d.contains('(')) {
                    scan.type_crates.insert((cx.krate.to_string(), s.ident.to_string(), kotlin.clone()));
                    scan.types.insert((kotlin, s.ident.to_string()));
                }
                properties(cx, s, scan)
            }
            Item::Trait(t) if is_pub(&t.vis) && !hidden(&t.attrs) && !unnamed(cx, &t.ident, scan) => {
                declare(cx, &t.attrs, &t.ident, scan);
                let via = t.ident.to_string();
                // (an abstract or open class of the API, Kotlin's base of a user's class: its trait's required
                // methods are what a subclass gives)
                // (a trait Kotlin names otherwise, a nested interface: `ViewModelProvider.Factory`)
                if let Some(kotlin) = kotlin_doc(&t.attrs).filter(|d| !d.contains('(') && !d.contains(' ')) {
                    scan.type_crates.insert((cx.krate.to_string(), via.clone(), kotlin.clone()));
                    scan.types.insert((kotlin, via.clone()));
                }
                if let Some(doc) = kotlin_doc(&t.attrs) {
                    let open = doc.starts_with("open class ");
                    if let Some(rest) = doc.strip_prefix("abstract class ").or_else(|| doc.strip_prefix("open class "))
                    {
                        let name = rest.split(['(', '<', ' ']).next().unwrap_or(rest).to_string();
                        let required = t
                            .items
                            .iter()
                            .filter_map(|i| match i {
                                TraitItem::Fn(f) if f.default.is_none() => Some(f.sig.ident.to_string()),
                                _ => None,
                            })
                            .collect();
                        // (the second kind: a class that is a struct of another name than the trait's, its
                        // constructor's parameters `(name: Type, …)`, the trait's associated types)
                        // ((stage 14) a nested class, `Modifier.Node`: the trait is the class, Kotlin's qualified name
                        // a type the trait is, as a nested interface's is)
                        let name = if name.contains('.') {
                            scan.type_crates.insert((cx.krate.to_string(), via.clone(), name.clone()));
                            scan.types.insert((name.clone(), via.clone()));
                            via.clone()
                        } else {
                            name
                        };
                        // ((stage 20) a class whose struct is one of its supertypes, its other name: `open class
                        // LinkedHashMap<K, V>(…) : MutableMap<K, V>`, a `MutableMap` its constructor functions make)
                        let (rest, supertype) = match rest.rsplit_once(") : ") {
                            Some((head, sup)) => {
                                (format!("{head})"), Some(sup.split(['<', ' ']).next().unwrap_or(sup).to_string()))
                            }
                            None => (rest.to_string(), None),
                        };
                        let value = match supertype {
                            Some(s) => s,
                            None if name != via => name.clone(),
                            None => String::new(),
                        };
                        let params = rest
                            .split_once('(')
                            .map(|(_, p)| {
                                p.trim_end_matches(')')
                                    .split(',')
                                    .filter_map(|x| x.split(':').next())
                                    .map(|x| x.trim().to_string())
                                    .filter(|x| !x.is_empty())
                                    .collect()
                            })
                            .unwrap_or_default();
                        let assoc = t
                            .items
                            .iter()
                            .filter_map(|i| match i {
                                TraitItem::Type(ty) => Some(ty.ident.to_string()),
                                _ => None,
                            })
                            .collect();
                        scan.note("base", via.clone());
                        scan.bases.insert(KBase {
                            kotlin: name,
                            rust: via.clone(),
                            open,
                            required,
                            value,
                            params,
                            assoc,
                        });
                    }
                }
                // (a fun interface: its SAM constructor takes the lambda its closures are; one of `Fn()` closures,
                // `Content`, stands for Kotlin's `() -> Unit`, a function type, which has none)
                if FUN_INTERFACES.with(|f| f.borrow().contains_key(&via)) {
                    let ty: Type = syn::parse_str(&format!("impl {via}")).expect("a trait's `impl` type");
                    let mut block = plain_param("block", &ty);
                    block.lambda = lambda(&ty, &BTreeMap::new(), &scan.boxed_futures);
                    if block.lambda.as_ref().is_some_and(|l| !l.inputs.is_empty() || l.output != "()" || l.suspend) {
                        let mut it = base(cx, &via, &via, "FunInterface", "");
                        it.params = vec![block];
                        it.ret = via.clone();
                        scan.items.push(it);
                    }
                }
                let twins = async_twins(t.items.iter().filter_map(|i| match i {
                    TraitItem::Fn(f) => Some((f.attrs.as_slice(), &f.sig)),
                    _ => None,
                }));
                for ti in &t.items {
                    if let TraitItem::Fn(f) = ti
                        && !hidden(&f.attrs)
                    {
                        let mut it = function(cx, &f.attrs, &f.sig, "", &via, scan);
                        mark_twins(&mut it, &f.sig, &twins, scan);
                        note_docs(scan, &f.attrs, &it);
                        scan.items.extend(it);
                    }
                }
            }
            Item::Impl(imp) if imp.trait_.is_none() => impl_block(cx, imp, scan),
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    let name = unraw(&m.ident);
                    let module = if cx.module.is_empty() { name } else { format!("{}::{name}", cx.module) };
                    let inner_cx = Cx { krate: cx.krate, module: &module, public: cx.public && is_pub(&m.vis) };
                    collect(inner, &inner_cx, scan);
                }
            }
            _ => {}
        }
    }
}

/// (stage 20) The types of `items` (their inline modules' too) Kotlin names otherwise, by a doc line's type name
/// (``Kotlin: `AnnotatedString.Range` ``): their Rust names.
fn renamed_type_names(items: &[Item]) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let (attrs, ident) = match item {
            Item::Struct(s) => (&s.attrs, &s.ident),
            Item::Enum(e) => (&e.attrs, &e.ident),
            Item::Trait(t) => (&t.attrs, &t.ident),
            Item::Type(t) => (&t.attrs, &t.ident),
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    out.extend(renamed_type_names(inner));
                }
                continue;
            }
            _ => continue,
        };
        if kotlin_doc(attrs).is_some_and(|d| !d.contains('(') && !d.contains(' ')) {
            out.push(unraw(ident));
        }
    }
    out
}

/// (stage 20) Writes, in `file`, the types it has from the standard library (`use std::ops::Range;`, `core::`,
/// `alloc::`) by their paths where the name is one of `renamed` (a type of the API's that Kotlin names otherwise):
/// `Range<usize>` → `std::ops::Range<usize>`, which the index's readers tell from the text's `Range`.
fn std_paths(file: &mut syn::File, renamed: &BTreeSet<String>) {
    use syn::visit_mut::VisitMut;
    fn uses(tree: &syn::UseTree, prefix: &mut Vec<String>, out: &mut BTreeMap<String, Vec<String>>) {
        match tree {
            syn::UseTree::Path(p) => {
                prefix.push(p.ident.to_string());
                uses(&p.tree, prefix, out);
                prefix.pop();
            }
            syn::UseTree::Name(n) => {
                let mut path = prefix.clone();
                path.push(n.ident.to_string());
                out.insert(n.ident.to_string(), path);
            }
            syn::UseTree::Group(g) => g.items.iter().for_each(|t| uses(t, prefix, out)),
            _ => {}
        }
    }
    let mut from_std: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for item in &file.items {
        if let Item::Use(u) = item {
            uses(&u.tree, &mut Vec::new(), &mut from_std);
        }
    }
    from_std.retain(|name, path| {
        renamed.contains(name) && path.first().is_some_and(|r| matches!(r.as_str(), "std" | "core" | "alloc"))
    });
    if from_std.is_empty() {
        return;
    }
    struct Qualify<'a>(&'a BTreeMap<String, Vec<String>>);
    impl VisitMut for Qualify<'_> {
        fn visit_type_path_mut(&mut self, t: &mut syn::TypePath) {
            if t.qself.is_none()
                && t.path.leading_colon.is_none()
                && t.path.segments.len() == 1
                && let Some(path) = self.0.get(&t.path.segments[0].ident.to_string())
            {
                let last = t.path.segments[0].clone();
                let mut segments: syn::punctuated::Punctuated<syn::PathSegment, syn::Token![::]> = path
                    [..path.len() - 1]
                    .iter()
                    .map(|s| syn::PathSegment::from(syn::Ident::new(s, proc_macro2::Span::call_site())))
                    .collect();
                segments.push(last);
                t.path.segments = segments;
            }
            syn::visit_mut::visit_type_path_mut(self, t);
        }
    }
    let mut q = Qualify(&from_std);
    for item in file.items.iter_mut().filter(|i| !matches!(i, Item::Use(_))) {
        q.visit_item_mut(item);
    }
}

/// (stage 20) A public type's `new` is Kotlin's constructor of it (`SaveableStateRegistry(null)`,
/// `LazyLayoutPinnedItemList()`, `SpringSpec(…)`) where the type has no other: no function of its crate is named as
/// the type in Kotlin (a doc line's ``Kotlin: `SaveableStateRegistry(restoredValues: SavedValue?)` `` names one, and
/// gives its parameters Kotlin's names and defaults). `types`: the public types of the crates' Kotlin packages named as
/// in Rust ([`Scan::bare_types`]: (name, crate, module)).
fn default_constructors(items: &mut [KItem], types: &BTreeSet<(String, String, String)>) {
    let named: BTreeSet<(String, String)> = items
        .iter()
        .filter(|i| i.kind == "Function" && i.kotlin != "new")
        .map(|i| (i.krate.clone(), i.kotlin.clone()))
        .collect();
    let public: BTreeSet<(&str, &str)> = types.iter().map(|(name, krate, _)| (krate.as_str(), name.as_str())).collect();
    for it in items.iter_mut() {
        if it.kind == "Function"
            && it.rust == "new"
            && it.kotlin == "new"
            && !it.owner.is_empty()
            && public.contains(&(it.krate.as_str(), it.owner.as_str()))
            && !named.contains(&(it.krate.clone(), it.owner.clone()))
        {
            it.kotlin = it.owner.clone();
        }
    }
}

/// (stage 16 KN) A public type of the crate, by Kotlin's name, in [`Scan::declared`]; the kt shims' types
/// (`kompoz_runtime::kt`: Kotlin's, Java's and Android's own classes) aren't KompozR's package's.
fn declare(cx: &Cx, attrs: &[Attribute], ident: &syn::Ident, scan: &mut Scan) {
    // ((stage 21) one nothing exports has no name: a value of it has its members)
    if unnamed(cx, ident, scan) {
        return;
    }
    let text = doc_text(attrs);
    if !text.trim().is_empty() {
        scan.type_docs.entry((cx.krate.to_string(), cx.module.to_string(), unraw(ident))).or_insert(text);
    }
    if kt_shim(cx.krate, cx.module) {
        return;
    }
    let doc = kotlin_doc(attrs).filter(|d| !d.contains('(') && !d.contains(' '));
    let typed = (unraw(ident), cx.krate.to_string(), cx.module.to_string());
    if doc.is_none() {
        scan.bare_types.insert(typed);
    } else {
        scan.renamed_types.insert(typed);
    }
    // (a nested type's name is its outer one's, `Arrangement` of `Arrangement.Absolute`; one named with its package,
    // `dev.kompozr.material3.WindowSizeClass` — another crate has a `WindowSizeClass` —, is its last name)
    let name = doc.as_deref().map_or_else(
        || unraw(ident),
        |d| {
            let d = d.split('<').next().unwrap_or(d);
            match d.split('.').find(|s| s.starts_with(|c: char| c.is_ascii_uppercase())) {
                Some(class) => class.to_string(),
                None => d.rsplit('.').next().unwrap_or(d).to_string(),
            }
        },
    );
    scan.declared.insert((name, cx.krate.to_string()));
}

/// (stage 16 KN) Whether a crate's module is `kompoz_runtime::kt`'s: Kotlin's standard library, Java's and Android's
/// classes (`listOf`, `java.util.Locale`, `android.os.Build`), whose Kotlin packages are their own.
fn kt_shim(krate: &str, module: &str) -> bool {
    krate == "kompoz_runtime" && (module == "kt" || module.starts_with("kt::"))
}

fn base(cx: &Cx, kotlin: &str, rust: &str, kind: &'static str, owner: &str) -> KItem {
    let mut flags = BTreeSet::new();
    if cx.public {
        flags.insert("REACHABLE");
    }
    KItem {
        kotlin: kotlin.to_string(),
        krate: cx.krate.to_string(),
        module: cx.module.to_string(),
        owner: owner.to_string(),
        rust: rust.to_string(),
        kind,
        via: String::new(),
        receiver: "None",
        params: Vec::new(),
        ret: String::new(),
        flags,
        twin_bounds: Vec::new(),
        type_bounds: Vec::new(),
    }
}

fn value(cx: &Cx, ident: &syn::Ident, ty: &Type, kind: &'static str, owner: &str) -> KItem {
    let name = unraw(ident);
    let mut it = base(cx, &name, &name, kind, owner);
    it.ret = text(ty.to_token_stream());
    it
}

fn plain_param(name: &str, ty: &Type) -> KParam {
    KParam {
        rust: name.to_string(),
        kotlin: camel(name),
        ty: text(ty.to_token_stream()),
        default: None,
        vararg: false,
        lambda: None,
    }
}

/// `#[derive(KotlinProperties)]`'s getters and setters, as the derive makes them.
fn properties(cx: &Cx, s: &syn::ItemStruct, scan: &mut Scan) {
    let derives = s.attrs.iter().any(|a| {
        a.path().is_ident("derive")
            && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string().contains("KotlinProperties"))
    });
    let Fields::Named(fields) = &s.fields else { return };
    if !derives {
        // ((stage 20) a struct without getters: its public fields Kotlin's properties read and written as themselves,
        // `field` records — Markdown's `block.level`, a `TextContextMenuAction`'s `enabled`)
        let owner = s.ident.to_string();
        for f in fields.named.iter().filter(|f| is_pub(&f.vis) && !hidden(&f.attrs)) {
            let name = unraw(f.ident.as_ref().expect("named"));
            let mut it = base(cx, &camel(&name), &name, "Field", &owner);
            it.receiver = "Ref";
            it.ret = text(f.ty.to_token_stream());
            note_docs(scan, &f.attrs, std::slice::from_ref(&it));
            scan.items.push(it);
        }
        return;
    }
    let kotlin_opt = |attrs: &[Attribute], what: &str| {
        attrs.iter().any(|a| {
            a.path().is_ident("kotlin") && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string().contains(what))
        })
    };
    let all_set = kotlin_opt(&s.attrs, "set");
    let owner = s.ident.to_string();
    for f in &fields.named {
        if !is_pub(&f.vis) || kotlin_opt(&f.attrs, "skip") {
            continue;
        }
        let name = unraw(f.ident.as_ref().expect("named"));
        let mut it = base(cx, &camel(&name), &name, "Property", &owner);
        it.receiver = "Ref";
        it.ret = text(f.ty.to_token_stream());
        if kotlin_opt(&f.attrs, "ref") {
            it.ret = format!("&{}", it.ret);
        }
        if all_set || kotlin_opt(&f.attrs, "set") {
            it.flags.insert("SETTER");
        }
        note_docs(scan, &f.attrs, std::slice::from_ref(&it));
        scan.items.push(it);
    }
}

fn impl_block(cx: &Cx, imp: &ItemImpl, scan: &mut Scan) {
    let named = named_trait(&imp.attrs);
    let via = named.clone().flatten().unwrap_or_default();
    // (a blanket impl, `impl<S: AsRef<str>> S`: of any type)
    let blanket = matches!(&*imp.self_ty, Type::Path(p) if p.path.segments.len() == 1
        && imp.generics.type_params().any(|g| g.ident == p.path.segments[0].ident))
        || scan.trait_object_aliases.contains(&type_name(&imp.self_ty));
    let owner = if blanket { String::new() } else { type_name(&imp.self_ty) };
    let twins = async_twins(imp.items.iter().filter_map(|i| match i {
        ImplItem::Fn(f) => Some((f.attrs.as_slice(), &f.sig)),
        _ => None,
    }));
    for item in &imp.items {
        match item {
            ImplItem::Fn(f) => {
                // (an extension trait's methods have no visibility of their own: the trait's)
                let visible = if named.as_ref().is_some_and(|n| n.is_some()) { true } else { is_pub(&f.vis) };
                if !visible || hidden(&f.attrs) || f.sig.ident.to_string().starts_with("__") {
                    continue;
                }
                let mut items = function(cx, &f.attrs, &f.sig, &owner, &via, scan);
                mark_twins(&mut items, &f.sig, &twins, scan);
                if named.is_some() {
                    for it in &mut items {
                        it.flags.insert("NAMED");
                    }
                }
                note_docs(scan, &f.attrs, &items);
                // (the impl's generics bound what its methods' lambdas take)
                scan.items.extend(items);
            }
            ImplItem::Const(c) if is_pub(&c.vis) && !hidden(&c.attrs) => {
                let mut it = value(cx, &c.ident, &c.ty, "Constant", &owner);
                // (a doc line ``Kotlin: `touch` `` names it as Kotlin does: a companion's lower-case `val`)
                if let Some(kotlin) = kotlin_doc(&c.attrs).filter(|d| !d.contains(['(', ' ', '.'])) {
                    it.kotlin = kotlin;
                }
                note_docs(scan, &c.attrs, std::slice::from_ref(&it));
                scan.items.push(it);
            }
            _ => {}
        }
    }
}

/// The bounds a function's generics put on each of its type parameters.
fn bounds_of(generics: &Generics) -> BTreeMap<String, Vec<TypeParamBound>> {
    let mut out: BTreeMap<String, Vec<TypeParamBound>> = BTreeMap::new();
    for p in &generics.params {
        if let GenericParam::Type(t) = p {
            out.entry(t.ident.to_string()).or_default().extend(t.bounds.iter().cloned());
        }
    }
    if let Some(w) = &generics.where_clause {
        for pred in &w.predicates {
            if let WherePredicate::Type(pt) = pred
                && let Type::Path(p) = &pt.bounded_ty
                && p.path.segments.len() == 1
            {
                out.entry(p.path.segments[0].ident.to_string()).or_default().extend(pt.bounds.iter().cloned());
            }
        }
    }
    out
}

/// A function or method as items: itself, and, for one taking Kotlin's overloads (`args: impl XArgs`), one item per
/// overload.
fn function(cx: &Cx, attrs: &[Attribute], sig: &Signature, owner: &str, via: &str, scan: &Scan) -> Vec<KItem> {
    let rust = unraw(&sig.ident);
    if rust.starts_with("__") {
        return Vec::new();
    }
    let doc = kotlin_doc(attrs).and_then(|d| kotlin_sig(&d));
    // (a doc line's reified type parameters — `popUpTo<T>(…)` — aren't the name's)
    let kotlin = doc
        .as_ref()
        .map(|d| d.name.split('<').next().unwrap_or(&d.name).trim().to_string())
        .unwrap_or_else(|| camel(&rust));
    let has_self = matches!(sig.inputs.first(), Some(FnArg::Receiver(_)));
    let kind = if has_self { "Method" } else { "Function" };
    let mut it = base(cx, &kotlin, &rust, kind, owner);
    it.via = via.to_string();
    it.receiver = match sig.inputs.first() {
        Some(FnArg::Receiver(r)) => match &r.kind {
            syn::ReceiverKind::Reference(_, _, Some(_)) => "RefMut",
            syn::ReceiverKind::Reference(_, _, None) => "Ref",
            _ => "Value",
        },
        _ => "None",
    };
    let bounds = bounds_of(&sig.generics);
    // ((stage 14 FINAL) its type parameters' trait bounds, for a Kotlin type parameter given as its type argument)
    for g in &sig.generics.params {
        let GenericParam::Type(t) = g else { continue };
        let name = t.ident.to_string();
        let traits: Vec<String> = bounds
            .get(&name)
            .into_iter()
            .flatten()
            .filter_map(|b| match b {
                TypeParamBound::Trait(tb) => Some(text(tb.to_token_stream())).filter(|t| !t.starts_with('?')),
                _ => None,
            })
            .collect();
        it.type_bounds.push((name, traits.join(" + ")));
    }
    if it.type_bounds.iter().all(|(_, b)| b.is_empty()) {
        it.type_bounds.clear();
    }
    let typed: Vec<&syn::PatType> = sig
        .inputs
        .iter()
        .filter_map(|a| match a {
            FnArg::Typed(pt) => Some(pt),
            FnArg::Receiver(_) => None,
        })
        .collect();
    for (i, pt) in typed.iter().enumerate() {
        let name = match &*pt.pat {
            syn::Pat::Ident(pi) => unraw(&pi.ident),
            other => text(other.to_token_stream()),
        };
        let ty = expand_aliases(&pt.ty, &scan.aliases);
        let mut p = plain_param(&name, &ty);
        if let Some(d) = param_default(&pt.attrs) {
            p.default = Some((false, d));
        }
        p.lambda = lambda(&ty, &bounds, &scan.boxed_futures);
        if let Some(doc) = &doc {
            // (by name where the doc names it, else by place)
            let found = doc
                .params
                .iter()
                .find(|k| k.0 == p.kotlin)
                .or_else(|| (doc.params.len() == typed.len()).then(|| &doc.params[i]));
            if let Some((kname, kty, kdefault, vararg)) = found {
                p.kotlin = kname.clone();
                p.vararg = *vararg;
                if p.default.is_none() {
                    p.default = kdefault.clone().map(|d| (true, d));
                }
                // ((updater) the doc line's function type says whether the lambda has a receiver: Ktor's
                // `webSocket(…, block: suspend DefaultClientWebSocketSession.() -> Unit)` has the session Rust gives
                // by value, `sendWithoutRequest(block: (HttpRequestBuilder) -> Boolean)` none though Rust's lends it)
                // (only where Rust's closure takes what Kotlin's lambda has: the receiver, of its name, first, then
                // the parameters; a scope Rust gives otherwise — a composable's `RowScope`, a `Saver`'s scope beside
                // the value — keeps what the closure's own types say)
                if let Some(l) = &mut p.lambda
                    && let Some((receiver, params)) = kotlin_lambda_shape(kty)
                {
                    let first = l.inputs.first().map(|t| type_base_name(t));
                    if receiver.is_empty() && l.inputs.len() == params {
                        l.receiver = String::new();
                    } else if !receiver.is_empty()
                        // (a type parameter's, `with(receiver: T, block: T.() -> R)`: the generator's scope functions)
                        && !(receiver.len() == 1 && receiver.chars().all(|c| c.is_ascii_uppercase()))
                        && l.inputs.len() == params + 1
                        && first.as_deref() == Some(receiver.as_str())
                    {
                        l.receiver = receiver;
                    }
                }
            }
        }
        it.params.push(p);
    }
    it.ret = match &sig.output {
        ReturnType::Default => "()".to_string(),
        // (a closure alias written out, as a parameter's: what a value of it fits)
        ReturnType::Type(_, t) => text(expand_aliases(t, &scan.aliases).to_token_stream()),
    };
    // (WP5: a boxed future's alias too — `LocalFuture<'static, ()>`, `BoxFuture`: `TooltipState.show()`, a flow's
    // `collect`, suspend)
    let boxed = matches!(&sig.output, ReturnType::Type(_, t) if matches!(&**t, Type::Path(p)
        if p.path.segments.last().is_some_and(|s| scan.boxed_futures.contains_key(&s.ident.to_string()))));
    // ((stage 20) a type Kotlin awaits, given by a function not of its own — `client.get(url)`'s `HttpRequestBuilder`,
    // not its builder methods' or its constructor's —: Kotlin's suspending function)
    let awaited = match &sig.output {
        ReturnType::Type(_, t) => match &**t {
            Type::Path(p) if p.qself.is_none() => p.path.segments.last().is_some_and(|s| {
                s.arguments.is_none() && s.ident != owner && scan.into_futures.contains_key(&s.ident.to_string())
            }),
            _ => false,
        },
        ReturnType::Default => false,
    };
    if sig.asyncness.is_some() || returns_future(&sig.output, &bounds, &scan.futures) || boxed || awaited {
        it.flags.insert("SUSPEND");
    }
    // ((stage 20) a named future of the crate's that is generic — `WithContextBackground<T>` —: its output, what the
    // awaited call is (a future of no type parameters, `Delay`, keeps its name, as before))
    if let ReturnType::Type(_, t) = &sig.output
        && let Type::Path(p) = &**t
        && let Some(last) = p.path.segments.last()
        && scan.future_outputs.get(&last.ident.to_string()).is_some_and(|(params, _)| !params.is_empty())
        && let Some(output) = boxed_output(t, &scan.future_outputs)
    {
        it.ret = output;
    }
    if sig.constness.is_some() {
        it.flags.insert("CONST");
    }
    // (stage 13 WP2) Type parameters no parameter's type names: Kotlin's type arguments are its turbofish
    // (`toRoute<Detail>()` → `to_route::<Detail>()`).
    let inputs_text: String = sig.inputs.iter().map(|a| a.to_token_stream().to_string()).collect::<Vec<_>>().join(" ");
    let named_in_inputs = |t: &str| inputs_text.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == t);
    // (all of them: a turbofish names each — a function with one inferred from a parameter, `map_of<K, V, I>`, takes
    // Kotlin's as its result's type)
    let type_params: Vec<String> = sig
        .generics
        .params
        .iter()
        .filter_map(|g| match g {
            syn::GenericParam::Type(t) => Some(t.ident.to_string()),
            _ => None,
        })
        .collect();
    let turbofish = !type_params.is_empty() && type_params.iter().all(|t| !named_in_inputs(t));
    if turbofish {
        it.flags.insert("TURBOFISH");
    }
    if has_attr(attrs, "kompozable") {
        it.flags.insert("KOMPOZABLE");
        let inline = attrs.iter().any(|a| {
            attr_name(a) == "kompozable" && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string() == "inline")
        });
        if inline {
            it.flags.insert("INLINE");
        }
    }
    if has_attr(attrs, "named") || it.params.iter().any(|p| p.default.as_ref().is_some_and(|d| !d.0)) {
        it.flags.insert("NAMED");
    }
    if typed.iter().any(|pt| pt.attrs.iter().any(|a| a.path().is_ident("memoized"))) {
        it.flags.insert("MEMOIZED");
    }
    let mut out = Vec::new();
    // (Kotlin's overloads, as a tuple: `fn Color(args: impl ColorArgs)`)
    if let [only] = typed.as_slice()
        && let Some(trait_name) = impl_trait_name(&only.ty).or_else(|| generic_trait_name(&only.ty, &bounds))
        && trait_name.ends_with("Args")
        && let Some(overloads) = scan.overloads.get(&trait_name)
    {
        it.flags.insert("OVERLOADED");
        // (Kotlin's are the ones a doc line names: the others are Rust's conveniences)
        for (ty, doc, assoc) in overloads.iter().filter(|(_, d, _)| d.is_some()) {
            let elems: Vec<&Type> = match ty {
                Type::Tuple(t) => t.elems.iter().collect(),
                other => vec![other],
            };
            let sig = doc.as_deref().and_then(kotlin_sig);
            let mut o = base(cx, sig.as_ref().map_or(kotlin.as_str(), |s| s.name.as_str()), &rust, "Overload", owner);
            o.via = trait_name.clone();
            // (what this overload gives: the impl's associated type the function's result names, `A::Animatable`)
            o.ret = match it.ret.split_once("::") {
                Some((_, name)) => assoc
                    .iter()
                    .find(|(n, _)| n == name.trim())
                    .map_or_else(|| it.ret.clone(), |(_, t)| text(t.to_token_stream())),
                None => it.ret.clone(),
            };
            for (i, t) in elems.iter().enumerate() {
                let kname = sig.as_ref().and_then(|s| s.params.get(i));
                let mut p = plain_param(&format!("{i}"), t);
                if let Some((n, _, d, vararg)) = kname {
                    p.kotlin = n.clone();
                    p.default = d.clone().map(|d| (true, d));
                    p.vararg = *vararg;
                }
                p.lambda = lambda(t, &BTreeMap::new(), &scan.boxed_futures);
                o.params.push(p);
            }
            out.push(o);
        }
    }
    out.insert(0, it);
    out
}

/// A generic parameter's trait: `A` of `fn f<A: AnimatableArgs>(args: A)` → `AnimatableArgs` (what an overloaded
/// function whose return type depends on its arguments takes).
fn generic_trait_name(ty: &Type, bounds: &BTreeMap<String, Vec<TypeParamBound>>) -> Option<String> {
    let Type::Path(p) = ty else { return None };
    if p.path.segments.len() != 1 {
        return None;
    }
    bounds.get(&p.path.segments[0].ident.to_string())?.iter().find_map(|b| match b {
        TypeParamBound::Trait(t) => t.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    })
}

/// `impl Name` → `Name`.
fn impl_trait_name(ty: &Type) -> Option<String> {
    let Type::ImplTrait(it) = ty else { return None };
    it.bounds.iter().find_map(|b| match b {
        TypeParamBound::Trait(t) => t.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    })
}

/// Whether a function gives a future: `impl Future<…>`, a generic one, or a type that is one.
fn returns_future(
    output: &ReturnType,
    bounds: &BTreeMap<String, Vec<TypeParamBound>>,
    futures: &BTreeSet<String>,
) -> bool {
    let ReturnType::Type(_, t) = output else { return false };
    match &**t {
        Type::ImplTrait(it) => future_output(&it.bounds.iter().cloned().collect::<Vec<_>>()).is_some(),
        Type::Path(p) => {
            let last = p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
            futures.contains(&last)
                || (p.path.segments.len() == 1 && bounds.get(&last).is_some_and(|b| future_output(b).is_some()))
                || pinned_boxed_future(t)
        }
        _ => false,
    }
}

/// (stage 19) Whether a type is a pinned boxed future written out (`Pin<Box<dyn Future<Output = T> + '_>>`: a trait's
/// suspend method, Nucleus's `VideoPlayerState.enterPip()`).
fn pinned_boxed_future(t: &Type) -> bool {
    let only_arg = |t: &Type, name: &str| -> Option<Type> {
        let Type::Path(p) = t else { return None };
        let seg = p.path.segments.last()?;
        if seg.ident != name {
            return None;
        }
        let syn::PathArguments::AngleBracketed(a) = &seg.arguments else { return None };
        a.args.iter().find_map(|g| match g {
            syn::GenericArgument::Type(t) => Some(t.clone()),
            _ => None,
        })
    };
    let Some(boxed) = only_arg(t, "Pin") else { return false };
    let Some(Type::TraitObject(dyn_future)) = only_arg(&boxed, "Box") else { return false };
    future_output(&dyn_future.bounds.iter().cloned().collect::<Vec<_>>()).is_some()
}

/// The `Output` a `Future` bound names (`()` when it names none).
fn future_output(bounds: &[TypeParamBound]) -> Option<String> {
    bounds.iter().find_map(|b| {
        let TypeParamBound::Trait(t) = b else { return None };
        let seg = t.path.segments.last()?;
        if seg.ident != "Future" {
            return None;
        }
        if let syn::PathArguments::AngleBracketed(a) = &seg.arguments {
            for arg in &a.args {
                if let syn::GenericArgument::AssocType(at) = arg
                    && at.ident == "Output"
                {
                    return Some(text(at.ty.to_token_stream()));
                }
            }
        }
        Some("()".to_string())
    })
}

/// What a parameter's type says of a lambda: `impl Fn(A) -> R`, a generic `F: FnMut(…)`, `&dyn Fn…`,
/// `Box`/`Rc`/`Arc<dyn Fn…>`, `Option<…>` of one; a future (`impl Future<Output = ()>`: a suspending block).
fn lambda(ty: &Type, bounds: &BTreeMap<String, Vec<TypeParamBound>>, boxed: &BoxedFutures) -> Option<KLambda> {
    match ty {
        Type::ImplTrait(it) => from_bounds(&it.bounds.iter().cloned().collect::<Vec<_>>(), bounds, boxed),
        Type::TraitObject(o) => from_bounds(&o.bounds.iter().cloned().collect::<Vec<_>>(), bounds, boxed),
        Type::Reference(r) => lambda(&r.elem, bounds, boxed),
        Type::Paren(p) => lambda(&p.elem, bounds, boxed),
        // (a function pointer: a lambda capturing nothing — `compositionLocalOf { … }`, a computed default's
        // `CompositionLocalAccessorScope.() -> T`)
        Type::FnPtr(f) => {
            let inputs: Vec<String> = f.inputs.iter().map(|a| text(a.ty.to_token_stream())).collect();
            let output = match &f.output {
                ReturnType::Default => "()".to_string(),
                ReturnType::Type(_, t) => text(t.to_token_stream()),
            };
            let receiver = f.inputs.first().map(|a| receiver_of(&a.ty)).unwrap_or_default();
            Some(KLambda { kind: "Fn", inputs, output, receiver, suspend: false, boxed: false })
        }
        Type::Path(p) => {
            let seg = p.path.segments.last()?;
            let name = seg.ident.to_string();
            if p.path.segments.len() == 1
                && let Some(b) = bounds.get(&name)
            {
                return from_bounds(b, bounds, boxed);
            }
            if ["Option", "Box", "Rc", "Arc"].contains(&name.as_str())
                && let syn::PathArguments::AngleBracketed(a) = &seg.arguments
                && let Some(syn::GenericArgument::Type(inner)) = a.args.first()
            {
                return lambda(inner, bounds, boxed);
            }
            None
        }
        _ => None,
    }
}

/// The aliases of boxed futures, by name: their type parameters and their future's output.
type BoxedFutures = BTreeMap<String, (Vec<String>, Type)>;

/// The output of a boxed future's type: `Pin<Box<dyn Future<Output = T> + 'a>>`'s `T`.
fn boxed_future_output(ty: &Type) -> Option<Type> {
    let Type::Path(p) = ty else { return None };
    let seg = p.path.segments.last()?;
    if seg.ident != "Pin" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(a) = &seg.arguments else { return None };
    let Some(syn::GenericArgument::Type(Type::Path(b))) = a.args.first() else { return None };
    let bseg = b.path.segments.last()?;
    if bseg.ident != "Box" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(ba) = &bseg.arguments else { return None };
    let Some(syn::GenericArgument::Type(Type::TraitObject(o))) = ba.args.first() else { return None };
    let output = future_output(&o.bounds.iter().cloned().collect::<Vec<_>>())?;
    syn::parse_str::<Type>(&output).ok()
}

/// The output of a boxed future a lambda gives (`Pin<Box<dyn Future<Output = T>>>`, or an alias of one with its
/// type arguments put in), as text.
fn boxed_output(ty: &Type, boxed: &BoxedFutures) -> Option<String> {
    if let Some(o) = boxed_future_output(ty) {
        return Some(text(o.to_token_stream()));
    }
    let Type::Path(p) = ty else { return None };
    let seg = p.path.segments.last()?;
    let (params, output) = boxed.get(&seg.ident.to_string())?;
    let args: Vec<&Type> = match &seg.arguments {
        syn::PathArguments::AngleBracketed(a) => a
            .args
            .iter()
            .filter_map(|g| match g {
                syn::GenericArgument::Type(t) => Some(t),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    // (the output a type parameter: the argument in its place)
    let out = text(output.to_token_stream());
    Some(match params.iter().position(|p| *p == out) {
        Some(i) => args.get(i).map_or(out, |a| text(a.to_token_stream())),
        None => out,
    })
}

fn from_bounds(
    bs: &[TypeParamBound],
    generic: &BTreeMap<String, Vec<TypeParamBound>>,
    boxed_futures: &BoxedFutures,
) -> Option<KLambda> {
    if let Some(output) = future_output(bs) {
        return Some(KLambda {
            kind: "Future",
            inputs: Vec::new(),
            output,
            receiver: String::new(),
            suspend: true,
            boxed: false,
        });
    }
    bs.iter().find_map(|b| {
        let TypeParamBound::Trait(t) = b else { return None };
        let seg = t.path.segments.last()?;
        let kind = match seg.ident.to_string().as_str() {
            "Fn" => "Fn",
            "FnMut" => "FnMut",
            "FnOnce" => "FnOnce",
            // (a fun interface: the lambda its closures are)
            name => {
                let (fun, own) = FUN_INTERFACES.with(|f| f.borrow().get(name).cloned())?;
                let mut generic = generic.clone();
                generic.extend(own);
                return from_bounds(&fun, &generic, boxed_futures);
            }
        };
        let syn::PathArguments::Parenthesized(args) = &seg.arguments else { return None };
        let inputs: Vec<String> = args.inputs.iter().map(|a| text(a.ty.to_token_stream())).collect();
        let (mut output, mut suspend, mut boxed) = match &args.output {
            ReturnType::Default => ("()".to_string(), false, false),
            ReturnType::Type(_, t) => (text(t.to_token_stream()), false, false),
        };
        // (a lambda giving a future suspends: `impl Fn(PointerInputScope) -> impl Future<Output = ()>`, `Fut`)
        if let ReturnType::Type(_, t) = &args.output {
            let fut = match &**t {
                Type::ImplTrait(it) => future_output(&it.bounds.iter().cloned().collect::<Vec<_>>()),
                Type::Path(p) if p.path.segments.len() == 1 => {
                    generic.get(&p.path.segments[0].ident.to_string()).and_then(|b| future_output(b))
                }
                _ => None,
            };
            if let Some(o) = fut {
                output = o;
                suspend = true;
            } else if let Some(o) = boxed_output(t, boxed_futures) {
                // (a boxed one: `-> Pin<Box<dyn Future<Output = ()>>>`, `-> LocalFuture<'static, ()>`)
                output = o;
                suspend = true;
                boxed = true;
            }
        }
        let receiver = args.inputs.first().map(|a| receiver_of(&a.ty)).unwrap_or_default();
        Some(KLambda { kind, inputs, output, receiver, suspend, boxed })
    })
}

/// (updater) What a Kotlin function type of a doc line takes: its receiver's name (`T` of `T.() -> R`, `suspend
/// T.(A) -> R`, `(T.() -> R)?`, `@Composable T.() -> Unit`; empty for `(A) -> R`) and how many parameters; none for
/// what isn't a function type.
fn kotlin_lambda_shape(ty: &str) -> Option<(String, usize)> {
    let mut t = ty.trim();
    // (a nullable one, `(T.() -> R)?`, or one in parentheses — theirs the whole type's, not a parameter list's,
    // `(A) -> R`)
    loop {
        let s = t.strip_suffix('?').unwrap_or(t).trim();
        let mut depth = 0;
        let whole = s.starts_with('(')
            && s.char_indices().find_map(|(i, c)| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                (depth == 0).then_some(i)
            }) == Some(s.len() - 1);
        if !whole {
            t = s;
            break;
        }
        t = s[1..s.len() - 1].trim();
    }
    // (its annotations and `suspend`)
    while let Some(rest) = t.strip_prefix('@') {
        t = rest.split_once(' ').map(|(_, r)| r.trim()).unwrap_or("");
    }
    let t = t.strip_prefix("suspend ").map(str::trim).unwrap_or(t);
    let arrow = t.find("->")?;
    let head = t[..arrow].trim();
    let (receiver, list) = match head.strip_prefix('(') {
        Some(_) => (String::new(), head),
        None => {
            let open = head.rfind(".(")?;
            (type_base_name(&head[..open]), &head[open + 1..])
        }
    };
    let inner = list.strip_prefix('(')?.strip_suffix(')')?;
    let params = split_top(inner, ',').iter().filter(|p| !p.trim().is_empty()).count();
    Some((receiver, params))
}

/// A Rust or Kotlin type's text without its reference, generics and path: `&mut Segment<S>` → `Segment`.
fn type_base_name(ty: &str) -> String {
    let t = ty.trim().trim_start_matches('&').trim();
    let t = t.strip_prefix("mut ").unwrap_or(t).trim();
    let t = t.strip_prefix("dyn ").unwrap_or(t).trim();
    let t = t.split('<').next().unwrap_or(t);
    t.rsplit("::").next().unwrap_or(t).rsplit('.').next().unwrap_or(t).trim().to_string()
}

/// A lambda's receiver: its first parameter's type when that is a scope (`&mut DrawScope`, `PointerInputScope`,
/// `&mut SemanticsPropertyReceiver`, a builder, `FocusProperties`, a DSL's config (`&mut KeyframesSpecConfig<T>`), an
/// `&Animatable` (its `animateTo` block); `&mut SemanticsConfiguration`, which is Compose's
/// SemanticsPropertyReceiver; `&mut TextFieldBuffer`, a text field state's `edit` and its transformations' block; a
/// transition's `&Segment<S>`, its animations' `transitionSpec`; a `&Density`, Compose's `Density.() -> R` blocks:
/// `offset { }`, a magnifier's centers, a marquee's spacing), as Kotlin's `T.() -> R` is.
fn receiver_of(first: &Type) -> String {
    let inner = match first {
        Type::Reference(r) => &*r.elem,
        other => other,
    };
    // (a scope lent as a trait object, `&mut dyn MutableTransformScope`: the trait is the receiver's type; so is
    // lifecycle's `addObserver { source, event -> }`'s, Kotlin's `LifecycleObserver.(source, event) -> Unit`)
    if let Type::TraitObject(object) = inner
        && let Some(TypeParamBound::Trait(t)) = object.bounds.first()
        && let Some(segment) = t.path.segments.last()
    {
        let name = segment.ident.to_string();
        let receiver = name.ends_with("Scope") || name == "LifecycleObserver";
        return if receiver { name } else { String::new() };
    }
    let Type::Path(p) = inner else { return String::new() };
    let mut name = p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
    // (a scope shared as a trait object, `&Rc<dyn LookaheadScope>`: the trait is the receiver's type)
    if matches!(name.as_str(), "Rc" | "Arc" | "Box")
        && let Some(syn::PathArguments::AngleBracketed(args)) = p.path.segments.last().map(|s| &s.arguments)
        && let Some(syn::GenericArgument::Type(Type::TraitObject(object))) = args.args.first()
        && let Some(TypeParamBound::Trait(t)) = object.bounds.first()
        && let Some(segment) = t.path.segments.last()
    {
        name = segment.ident.to_string();
    }
    let scope = ["Scope", "Receiver", "Builder", "Properties", "Transform", "Config"].iter().any(|s| name.ends_with(s))
        || matches!(
            name.as_str(),
            "Path"
                | "Placeable"
                | "SemanticsConfiguration"
                | "Animatable"
                | "TextFieldBuffer"
                | "Segment"
                | "Density"
                // (Kotlin's `flow { emit(…) }`: the collector is the block's receiver)
                | "FlowCollector"
                // (savedstate's `savedState { putInt(…) }`, `state.read { getInt(…) }`; viewmodel's
                // `viewModel { createSavedStateHandle() }`, `CreationExtras { set(…) }`)
                | "SavedStateWriter"
                | "SavedStateReader"
                | "CreationExtras"
                | "MutableCreationExtras"
                // ((stage 16 C1) `rememberRichTextState { setHtml(…) }`: the state its block makes it in)
                | "RichTextState"
                // (compose-webview-multiplatform's `rememberWebViewState(url) { customUserAgentString = … }`:
                // `extraSettings: WebSettings.() -> Unit`)
                | "WebSettings"
                // ((stage 17 A1) an external surface's `surface.onChanged { width, height -> }`: Android's
                // `Surface.(width: Int, height: Int) -> Unit`)
                | "AndroidSurface"
                // ((stage 18 E) Vico's `modelProducer.runTransaction { lineSeries { … } }`)
                | "CartesianChartModelTransaction"
                // ((stage 18) its pie's, `runTransaction { pieModel { … } }`)
                | "PieChartModelTransaction"
        );
    if scope { name } else { String::new() }
}

/// (stage 18) A `From` trait path's source type, a plain name (`From<HslAdjustment>`'s `HslAdjustment`).
fn from_source(path: &syn::Path) -> Option<String> {
    let syn::PathArguments::AngleBracketed(a) = &path.segments.last()?.arguments else { return None };
    match a.args.first()? {
        syn::GenericArgument::Type(Type::Path(t)) if t.qself.is_none() => Some(t.path.get_ident()?.to_string()),
        _ => None,
    }
}

// ---- The Kotlin index's fragments: kompoz-index/kotlin.txt of each crate ----

/// A record of the fragments' text format (kompoz-api-index): its fields escaped, separated by tabs.
struct Record(String);

impl Record {
    fn new(kind: &str) -> Record {
        Record(kind.to_string())
    }

    fn f(mut self, field: &str) -> Record {
        self.0.push('\t');
        self.0.push_str(&kompoz_api_index::escape(field));
        self
    }

    fn flag(self, b: bool) -> Record {
        self.f(if b { "1" } else { "0" })
    }

    /// A list: its length, then its elements.
    fn list<S: AsRef<str>>(mut self, l: &[S]) -> Record {
        self = self.f(&l.len().to_string());
        for x in l {
            self = self.f(x.as_ref());
        }
        self
    }
}

/// (stage 20 WP-IDX) Each crate's fragment of the Kotlin index: its items (in the index's order), and the facts of
/// the other tables its sources say (a fact two crates say is in both: the front end merges the fragments).
fn render_fragments(
    items: &[KItem],
    scan: &Scan,
    packages: &BTreeSet<(String, String)>,
    outside: &BTreeSet<(String, String, String)>,
    reached: &BTreeSet<(String, String, String)>,
) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for it in items {
        // ((stage 20) a public field: its own record, format 1.2's)
        if it.kind == "Field" {
            let line = Record::new("field").f(&it.kotlin).f(&it.rust).f(&it.module).f(&it.owner).f(&it.ret);
            out.entry(it.krate.clone()).or_default().push(line.0);
            continue;
        }
        let mut lines = vec![
            Record::new("item")
                .f(&it.kotlin)
                .f(&it.rust)
                .f(it.kind)
                .f(&it.module)
                .f(&it.owner)
                .f(&it.via)
                .f(it.receiver)
                .f(&it.ret)
                .f(&it.flags.iter().copied().collect::<Vec<_>>().join("|"))
                .0,
        ];
        lines.extend(it.params.iter().map(|p| param_record(p).0));
        out.entry(it.krate.clone()).or_default().extend(lines);
    }
    let mut orphans = Vec::new();
    let mut put = |krates: &mut dyn Iterator<Item = &String>, what: &str, line: Record| {
        let mut any = false;
        for k in krates {
            out.entry(k.clone()).or_default().push(line.0.clone());
            any = true;
        }
        if !any {
            orphans.push(what.to_string());
        }
    };
    for (from, to) in &scan.derefs {
        put(&mut deref_origin(scan, from, to).iter(), "deref", Record::new("deref").f(from).f(to));
    }
    for (kotlin, rust) in &scan.types {
        let krates: BTreeSet<&String> =
            scan.type_crates.iter().filter(|(_, r, k)| r == rust && k == kotlin).map(|(c, _, _)| c).collect();
        put(&mut krates.into_iter(), "type", Record::new("type").f(kotlin).f(rust));
    }
    for (name, params) in &scan.generics {
        if let Some(params) = params {
            put(&mut scan.origin("generics", name), "generics", Record::new("generics").f(name).list(params));
        }
    }
    let bounds: BTreeSet<(&KItem, &(String, Vec<String>, Vec<String>))> =
        items.iter().flat_map(|it| it.twin_bounds.iter().map(move |b| (it, b))).collect();
    let mut seen = BTreeSet::new();
    for (it, (param, taken, crossinline)) in bounds {
        if !seen.insert((&it.krate, &it.module, &it.owner, &it.rust, param)) {
            continue;
        }
        let line = Record::new("twin").f(&it.module).f(&it.owner).f(&it.rust).f(param).list(taken).list(crossinline);
        put(&mut std::iter::once(&it.krate), "twin", line);
    }
    let mut seen = BTreeSet::new();
    for it in items.iter().filter(|it| !it.type_bounds.is_empty()) {
        if !seen.insert((&it.krate, &it.module, &it.owner, &it.rust)) {
            continue;
        }
        let mut line =
            Record::new("fn-bounds").f(&it.module).f(&it.owner).f(&it.rust).f(&it.type_bounds.len().to_string());
        for (p, b) in &it.type_bounds {
            line = line.f(p).f(b);
        }
        put(&mut std::iter::once(&it.krate), "fn-bounds", line);
    }
    for (name, target) in &scan.type_aliases {
        // (not a module's own name of a nested type Kotlin names through its outer one — line_height_style's
        // `Alignment` for `LineHeightStyle.Alignment` —: Kotlin's `Alignment` is another type)
        if let Some(target) = target
            && !scan.types.iter().any(|(_, rust)| rust == target)
        {
            put(&mut scan.origin("alias", name), "alias", Record::new("alias").f(name).f(target));
        }
    }
    for b in &scan.bases {
        let line = Record::new("base")
            .f(&b.kotlin)
            .f(&b.rust)
            .flag(b.open)
            .f(&b.value)
            .list(&b.required)
            .list(&b.params)
            .list(&b.assoc);
        put(&mut scan.origin("base", &b.rust), "base", line);
    }
    for (name, params) in &scan.param_bounds {
        if params.iter().all(BTreeSet::is_empty) {
            continue;
        }
        let mut line = Record::new("param-bounds").f(name).f(&params.len().to_string());
        for p in params {
            line = line.list(&p.iter().collect::<Vec<_>>());
        }
        put(&mut scan.origin("param-bounds", name), "param-bounds", line);
    }
    for (sub, sup) in &scan.subtypes {
        put(&mut scan.origin("subtype", &pair(sub, sup)), "subtype", Record::new("subtype").f(sub).f(sup));
    }
    for name in &scan.thread_safe {
        put(&mut scan.origin("thread-safe", name), "thread-safe", Record::new("thread-safe").f(name));
    }
    // ((stage 20) a type every crate's type of its name is `Copy` of: in each of their fragments)
    for (name, crates) in &scan.copy_types {
        if crates.values().all(|c| *c) {
            put(&mut crates.keys(), "copy", Record::new("copy").f(name));
        }
    }
    for name in &scan.supertraits_only {
        put(&mut scan.origin("supertraits-only", name), "supertraits-only", Record::new("supertraits-only").f(name));
    }
    // ((stage 20, format 1.3) the Kotlin exceptions, the types Kotlin awaits, the associated types a function's lambda
    // names through a type parameter)
    for (name, classes) in &scan.exceptions {
        put(&mut scan.origin("exception", name), "exception", Record::new("exception").f(name).f(classes));
    }
    for (ty, output) in &scan.into_futures {
        put(&mut scan.origin("into-future", ty), "into-future", Record::new("into-future").f(ty).f(output));
    }
    let named = assoc_types_named(items);
    for (ty, tr, name, target) in &scan.assoc_types {
        if named.contains(&(tr.as_str(), name.as_str())) {
            let key = format!("{ty}\u{1}{tr}\u{1}{name}");
            let line = Record::new("assoc-type").f(ty).f(tr).f(name).f(target);
            put(&mut scan.origin("assoc-type", &key), "assoc-type", line);
        }
    }
    for (name, krate) in packages {
        put(&mut std::iter::once(krate), "package", Record::new("package").f(name));
    }
    for (name, krate, module) in outside {
        put(&mut std::iter::once(krate), "outside", Record::new("outside").f(name).f(module));
    }
    for (name, krate, module) in reached {
        put(&mut std::iter::once(krate), "module", Record::new("module").f(name).f(module));
    }
    assert!(orphans.is_empty(), "facts of the Kotlin index no crate's sources say: {orphans:?}");
    out.into_iter()
        .map(|(krate, lines)| {
            let mut text = format!(
                "{}\n# KompozR's API index for the Kotlin front end: {krate}'s fragment. Written by `cargo xtask kotlin-index`\n\
                 # from the sources (don't edit by hand; `--check` in CI). The format: crates/core/kompoz-api-index/src/lib.rs.\n\
                 crate\t{krate}\n",
                kompoz_api_index::fragment::header(kompoz_api_index::fragment::FORMAT)
            );
            for l in lines {
                text.push_str(&l);
                text.push('\n');
            }
            (krate, text)
        })
        .collect()
}

/// (stage 20) Kotlin's names of the API's items and types, as the index has them: what the documentation is written
/// with ([`kompoz_api_index::kotlin_text`]).
struct IndexNames {
    /// (owner, Rust name) → Kotlin name (a free item's owner empty; a trait's methods aren't free items).
    items: BTreeMap<(String, String), String>,
    /// Rust type → (crate, Kotlin's name of it), each crate's that names it otherwise.
    types: BTreeMap<String, Vec<(String, String)>>,
    /// (stage 20) The public types Kotlin names as Rust does, by Rust's name: their crates.
    bare: BTreeMap<String, BTreeSet<String>>,
    /// (stage 20) The crate of the doc being written: whose type a name colliding with another crate's is.
    krate: std::cell::RefCell<String>,
}

impl IndexNames {
    fn new(items: &[KItem], scan: &Scan) -> IndexNames {
        let mut names = BTreeMap::new();
        for it in items.iter().filter(|it| it.kind != "Overload" && !(it.owner.is_empty() && !it.via.is_empty())) {
            names.entry((it.owner.clone(), it.rust.clone())).or_insert_with(|| it.kotlin.clone());
        }
        let mut types: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for (krate, rust, kotlin) in &scan.type_crates {
            types.entry(rust.clone()).or_default().push((krate.clone(), kotlin.clone()));
        }
        let mut bare: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (name, krate, _) in &scan.bare_types {
            bare.entry(name.clone()).or_default().insert(krate.clone());
        }
        IndexNames { items: names, types, bare, krate: Default::default() }
    }
}

impl kompoz_api_index::kotlin_text::Names for IndexNames {
    fn item(&self, owner: &str, rust: &str) -> Option<String> {
        self.items.get(&(owner.to_string(), rust.to_string())).cloned()
    }

    /// Kotlin's name of the Rust type `rust`: the current crate's where it names it otherwise; a name another crate
    /// has as Rust's (the material3-adaptive `Posture` beside the UI's `UiMediaScope.Posture`) stays bare.
    fn ty(&self, rust: &str) -> Option<String> {
        let named = self.types.get(rust)?;
        let krate = self.krate.borrow();
        if let Some((_, k)) = named.iter().find(|(c, _)| *c == *krate) {
            return Some(k.clone());
        }
        if self.bare.contains_key(rust) {
            return None;
        }
        named.first().map(|(_, k)| k.clone())
    }
}

/// (stage 20) Each crate's documentation for the editors, `kompoz-index/docs.txt` (kompoz-api-index's `docs`): the
/// doc comments of its items in the index ([`Scan::docs`]) and of its types, written for a Kotlin reader
/// (kompoz-api-index's `kotlin_text::doc`), with the defaults Kotlin shows that a doc line says.
fn render_docs(
    items: &[KItem],
    scan: &Scan,
    samples: &BTreeMap<(String, String), Vec<(String, String)>>,
) -> BTreeMap<String, String> {
    use kompoz_api_index::kotlin_text;
    let names = IndexNames::new(items, scan);
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for it in items.iter().filter(|it| it.kind != "Overload") {
        let key = (it.krate.clone(), it.module.clone(), it.owner.clone(), it.rust.clone());
        if !seen.insert(key.clone()) {
            continue;
        }
        let none = RawDoc::default();
        *names.krate.borrow_mut() = it.krate.clone();
        // ((stage 20) an item's samples, the doc of one without a comment too)
        let shown_samples = samples.get(&(it.krate.clone(), sample_key(it)));
        let Some(raw) = scan.docs.get(&key).or(shown_samples.map(|_| &none)) else { continue };
        let params: Vec<kotlin_text::Param> =
            it.params.iter().map(|p| kotlin_text::Param { rust: &p.rust, kotlin: &p.kotlin, ty: &p.ty }).collect();
        let doc = kotlin_text::doc(&raw.text, &params, &names);
        // (a doc line's default that the Rust one written as Kotlin says already isn't repeated)
        let shown: Vec<&(String, String)> = raw
            .shown
            .iter()
            .filter(|(k, d)| {
                it.params.iter().find(|p| p.kotlin == *k).is_none_or(|p| match &p.default {
                    Some((false, rust)) => kotlin_text::expr(rust, &p.ty, &names) != *d,
                    _ => true,
                })
            })
            .collect();
        if doc.text.is_empty() && doc.params.is_empty() && shown.is_empty() && shown_samples.is_none() {
            continue;
        }
        let lines = out.entry(it.krate.clone()).or_default();
        lines.push(Record::new("doc").f(&it.module).f(&it.owner).f(&it.rust).f(&doc.text).0);
        lines.extend(doc.params.iter().map(|(k, t)| Record::new("param").f(k).f(t).0));
        lines.extend(shown.iter().map(|(k, d)| Record::new("default").f(k).f(d).0));
        lines.extend(shown_samples.into_iter().flatten().map(|(n, c)| Record::new("sample").f(n).f(c).0));
    }
    // (the types of the crates that have a fragment)
    let krates: BTreeSet<&String> = items.iter().map(|it| &it.krate).collect();
    for ((krate, module, name), raw) in &scan.type_docs {
        if !krates.contains(krate) {
            continue;
        }
        *names.krate.borrow_mut() = krate.clone();
        let doc = kotlin_text::doc(raw, &[], &names);
        if !doc.text.is_empty() {
            out.entry(krate.clone()).or_default().push(Record::new("type").f(module).f(name).f(&doc.text).0);
        }
    }
    out.into_iter()
        .map(|(krate, lines)| {
            let mut text = format!(
                "{}\n# KompozR's documentation for the editors: {krate}'s, for a Kotlin reader. Written by `cargo xtask\n\
                 # kotlin-index` from the doc comments (don't edit by hand). The format: crates/core/kompoz-api-index/src/docs.rs.\n\
                 crate\t{krate}\n",
                kompoz_api_index::docs::header(kompoz_api_index::docs::FORMAT)
            );
            for l in lines {
                text.push_str(&l);
                text.push('\n');
            }
            (krate, text)
        })
        .collect()
}

fn param_record(p: &KParam) -> Record {
    let (kind, default) = match &p.default {
        None => ("none", ""),
        Some((false, d)) => ("rust", d.as_str()),
        Some((true, d)) => ("kotlin", d.as_str()),
    };
    let r = Record::new("param").f(&p.rust).f(&p.kotlin).f(&p.ty).f(kind).f(default).flag(p.vararg);
    match &p.lambda {
        None => r,
        Some(l) => r.f(l.kind).list(&l.inputs).f(&l.output).f(&l.receiver).flag(l.suspend).flag(l.boxed),
    }
}

/// (stage 16 KN) Kotlin's names that are no Rust item of their crate, by crate: the annotations the generator reads
/// (`@Kompozable` is `#[kompozable]`, kompoz-runtime's; the previews' are kompoz-preview's, a crate the index doesn't
/// read). No opt-in markers (`ExperimentalMaterial3Api`): KompozR has none, the Kotlin syntax ignores a ported
/// `@OptIn(…)`.
const KOTLIN_ONLY: &[(&str, &str)] = &[
    ("Kompozable", "kompoz_runtime"),
    ("ReadOnlyKompozable", "kompoz_runtime"),
    ("NonRestartableKompozable", "kompoz_runtime"),
    ("NonSkippableKompozable", "kompoz_runtime"),
    ("ExplicitGroupsKompozable", "kompoz_runtime"),
    ("DisallowKompozableCalls", "kompoz_runtime"),
    ("KompozableTarget", "kompoz_runtime"),
    ("KompozableOpenTarget", "kompoz_runtime"),
    ("KompozableInferredTarget", "kompoz_runtime"),
    ("KompozableTargetMarker", "kompoz_runtime"),
    ("Stable", "kompoz_runtime"),
    ("Immutable", "kompoz_runtime"),
    ("StableMarker", "kompoz_runtime"),
    // (Android's resource-id annotations, of the `R` ids `painterResource(id)` takes)
    ("DrawableRes", "kompoz_resources"),
    ("StringRes", "kompoz_resources"),
    ("Preview", "kompoz_preview"),
    ("PreviewLightDark", "kompoz_preview"),
    ("PreviewFontScale", "kompoz_preview"),
    ("PreviewScreenSizes", "kompoz_preview"),
    ("PreviewDynamicColors", "kompoz_preview"),
    ("PreviewParameter", "kompoz_preview"),
    ("PreviewParameterProvider", "kompoz_preview"),
    // (types a macro of several names makes, `corner_based_shape!`, and Material's icons, which the index doesn't
    // expand)
    ("RoundedCornerShape", "kompoz_graphics"),
    ("CutCornerShape", "kompoz_graphics"),
    ("AbsoluteRoundedCornerShape", "kompoz_graphics"),
    ("AbsoluteCutCornerShape", "kompoz_graphics"),
    ("Icons", "kompoz_material_icons_core"),
];

/// (stage 16 KN) The importable names of the API by crate, Kotlin's packages (`kompoz-material3` →
/// `dev.kompozr.material3`): the free items (functions, values, fun interfaces, extension traits' methods: Kotlin's
/// top-level functions and extensions), the types ([`Scan::declared`]), the Material icons (each crate's, by name:
/// Compose imports each, `androidx.compose.material.icons.filled.Add`) and [`KOTLIN_ONLY`]. The kt shims are Kotlin's
/// own names, but Compose's state-delegate operators (`getValue`, `setValue`: `import …runtime.getValue`).
fn package_names(
    items: &[KItem],
    declared: &BTreeSet<(String, String)>,
    types: &BTreeSet<(String, String, String)>,
    unnamed: &BTreeSet<(String, String)>,
    root: &Path,
) -> Result<BTreeSet<(String, String)>, String> {
    let mut names: BTreeSet<(String, String)> = declared.clone();
    for it in items {
        let delegate = it.krate == "kompoz_runtime" && matches!(it.kotlin.as_str(), "getValue" | "setValue");
        if kt_shim(&it.krate, &it.module) && !delegate {
            continue;
        }
        // ((stage 21) a member of a type nothing exports, which a value of it has (`AwaitPointerEvent`'s), names
        // nothing: neither the type nor an extension)
        if !it.owner.is_empty() && unnamed.contains(&(it.krate.clone(), it.owner.clone())) {
            continue;
        }
        // (a method may be Kotlin's extension, imported by its name: `padding`, NavGraphBuilder's `kompozable`; a
        // qualified name of a type of another crate is an extension of its companion, `Color.VectorConverter`
        // imported as `VectorConverter`, of the crate's own type a member, its type the name)
        let free = (it.owner.is_empty() && it.kind != "Property") || it.kind == "Method";
        let name = match it.kotlin.split_once('.') {
            Some((top, _)) if declared.contains(&(top.to_string(), it.krate.clone())) => top,
            Some(_) => it.kotlin.rsplit('.').next().unwrap_or(&it.kotlin),
            None if free => &it.kotlin,
            None => continue,
        };
        if name.chars().next().is_some_and(|c| c.is_alphabetic()) {
            names.insert((name.to_string(), it.krate.clone()));
        }
        // (a property's setter is Kotlin's extension property: `paneTitle` of `setPaneTitle`)
        if it.kind == "Method"
            && let Some(rest) = it.kotlin.strip_prefix("set")
            && rest.starts_with(|c: char| c.is_ascii_uppercase())
        {
            let mut chars = rest.chars();
            let first = chars.next().expect("a name").to_ascii_lowercase();
            names.insert((format!("{first}{}", chars.as_str()), it.krate.clone()));
        }
        // (the type of an inherent item is its crate's — an impl is its type's crate's —: a type a macro makes, which
        // isn't read, is named by its members)
        if !it.owner.is_empty() && it.via.is_empty() && it.owner.chars().all(|c| c.is_alphanumeric() || c == '_') {
            // ((stage 20) the crate's own type of that name: another crate's may be named otherwise, `Interval`)
            let kotlin = types
                .iter()
                .find(|(c, r, _)| *c == it.krate && *r == it.owner)
                .map_or(it.owner.as_str(), |(_, _, k)| k.as_str());
            // (a name with KompozR's package, `dev.kompozr.vico.Fill`, is its class's: `Fill`, not `dev`)
            let kotlin =
                kotlin.strip_prefix("dev.kompozr.").map_or(kotlin, |r| r.split_once('.').map_or(r, |(_, n)| n));
            let top = kotlin.split(['.', '<']).next().unwrap_or(kotlin);
            names.insert((top.to_string(), it.krate.clone()));
        }
    }
    for (krate, dir) in [
        ("kompoz_material_icons_core", "crates/libs/kompoz-material-icons-core/src/generated"),
        ("kompoz_material_icons_extended", "crates/libs/kompoz-material-icons-extended/src/generated"),
    ] {
        let mut files: Vec<PathBuf> = fs::read_dir(root.join(dir))
            .map_err(|e| format!("{dir}: {e}"))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        files.sort();
        for f in files {
            // (`icons!`'s lines: `Name start end,`, an attribute before some)
            for line in read(&f)?.lines() {
                let words: Vec<&str> = line.trim().trim_end_matches(',').rsplitn(3, ' ').collect();
                if let [end, start, name] = words[..]
                    && end.parse::<u32>().is_ok()
                    && start.parse::<u32>().is_ok()
                {
                    let name = name.rsplit(' ').next().unwrap_or(name);
                    if name.starts_with(|c: char| c.is_ascii_uppercase()) {
                        names.insert((name.to_string(), krate.to_string()));
                    }
                }
            }
        }
    }
    for (name, krate) in KOTLIN_ONLY {
        names.insert((name.to_string(), krate.to_string()));
    }
    Ok(names)
}

// ---- kotlin_names.rs: Kotlin's toString() of the API's enums, the names of its types Kotlin names otherwise ----

/// The file of each API crate's enums' Kotlin text and its renamed types, next to its `lib.rs` (declared there:
/// `mod kotlin_names;`).
const KOTLIN_NAMES: &str = "kotlin_names.rs";

/// (stage 21) The API crates the runtime itself is built on (kompoz-runtime → kompoz-macros → kompoz-api-index →
/// kompoz-archive): they can't depend on kompoz-runtime, so they have no `kotlin_names.rs`. Their enums' Kotlin
/// text is their `Display` (the entry's name), which a string template takes (`"$format"`); a list of them in a
/// template (`formats.joinToString()`) has none, and the guide's limits say so. None of their types is renamed.
const BELOW_RUNTIME: &[&str] = &["kompoz-archive"];

/// (stage 17 K10) Each API crate's `src/kotlin_names.rs`: `KtToString` (Kotlin's `toString()`) of its public enums
/// whose entries are all plain — Kotlin's enum classes, value classes and sealed interfaces of data objects, whose
/// `toString()` is the entry's name (`RepeatMode.ALL` → `ALL`; the doc line's name where Kotlin names it otherwise:
/// `Lifecycle.State`'s `RESUMED`) — so `modes.joinToString()`, `listOf(mode).toString()` and a map's text take them
/// as Kotlin does, not only a template's `"$mode"`. Generated rather than written by hand so that every enum has it
/// with the name the Kotlin index gives it, and a new enum gets it on the next `kotlin-index` (`--check` in CI). An
/// enum the crate gives its own `KtToString` (another text) is left to it; an enum with fields is a sealed class's
/// classes in Kotlin, whose texts aren't names (a data class's `Name(a=1)`), and isn't here.
///
/// (stage 20) And the crate's types Kotlin names otherwise than Rust (`renamed`: (crate, Rust, Kotlin), its doc
/// lines' names), registered once by linking (`kompoz_runtime::kt_renamed!`): what a value's `::class` names a value
/// of one, in whichever crate asks it — the generated code carries no table, and a library added changes no other
/// crate's code.
fn kotlin_names(
    root: &Path,
    packages: &[Package],
    renamed: &BTreeSet<(String, String, String)>,
) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let api: BTreeSet<&str> = packages
        .iter()
        .filter(|p| API_CRATES.contains(&p.name.as_str()))
        .filter_map(|p| p.targets.iter().find(|t| t.lib).map(|t| t.krate.as_str()))
        .collect();
    if let Some((krate, rust, _)) = renamed.iter().find(|(krate, _, _)| !api.contains(krate.as_str())) {
        return Err(format!("the renamed type `{rust}` of `{krate}`, a crate without its kotlin_names.rs"));
    }
    for p in packages.iter().filter(|p| API_CRATES.contains(&p.name.as_str())) {
        let Some(lib) = p.targets.iter().find(|t| t.lib) else { continue };
        if BELOW_RUNTIME.contains(&p.name.as_str()) {
            if renamed.iter().any(|(krate, rust, kotlin)| *krate == lib.krate && rust != kotlin) {
                return Err(format!("{}: a crate below the runtime, whose types Kotlin can't rename", p.name));
            }
            continue;
        }
        // (not the file this writes)
        let mut sources = sources(lib)?;
        sources.retain(|s| s.module != [KOTLIN_NAMES.trim_end_matches(".rs")]);
        // (each module's own `#[cfg]`s and whether the crate's root reaches into it: pub after the first, a private
        // module of the root being the crate's)
        let mut modules: BTreeMap<Vec<String>, (Vec<String>, bool)> = BTreeMap::new();
        let mut implemented = BTreeSet::new();
        let mut impl_macros = BTreeSet::new();
        for s in &sources {
            module_decls(&s.file.items, &s.module, &mut modules);
            to_string_macros(&s.file.items, &mut impl_macros);
        }
        for s in &sources {
            own_to_strings(&s.file.items, &impl_macros, &mut implemented);
        }
        let mut enums = Vec::new();
        for s in &sources {
            unit_enums(&s.file.items, &s.module, &mut enums);
        }
        let runtime = lib.krate == "kompoz_runtime";
        let trait_path = if runtime { "crate::kt::KtToString" } else { "::kompoz_runtime::kt::KtToString" };
        let mut text = String::from(
            "//! @generated by `cargo xtask kotlin-index` (do not edit): Kotlin's `toString()` of the crate's enums —\n\
             //! an entry's name, as Kotlin writes an enum class's (`RepeatMode.ALL` → `ALL`), for what takes a value's\n\
             //! Kotlin text (`modes.joinToString()`, `listOf(mode).toString()`, `\"$mode\"`) —, and the names of its\n\
             //! types Kotlin names otherwise than Rust, what a value's `::class` names (`kt::KtRenamed`).\n",
        );
        let mut any = false;
        for (module, e) in &enums {
            let name = e.ident.to_string();
            if implemented.contains(&name) {
                continue;
            }
            let mut cfgs = Vec::new();
            let mut reachable = true;
            for i in 1..=module.len() {
                let Some((own, public)) = modules.get(&module[..i]) else {
                    reachable = false;
                    break;
                };
                cfgs.extend(own.iter().cloned());
                reachable &= i == 1 || *public;
            }
            if !reachable || cfgs.iter().any(|c| c == "#[cfg(test)]") {
                continue;
            }
            cfgs.extend(cfg_attrs(&e.attrs));
            any = true;
            text.push('\n');
            for c in &cfgs {
                let _ = writeln!(text, "{c}");
            }
            let path: String = module.iter().map(|m| format!("{m}::")).collect();
            let _ = writeln!(text, "const _: () = {{");
            let _ = writeln!(text, "    use crate::{path}{name};");
            let _ = writeln!(text, "    impl {trait_path} for {name} {{");
            let _ = writeln!(text, "        fn kt_write(&self, out: &mut String) {{");
            let _ = writeln!(text, "            out.push_str(match self {{");
            for v in &e.variants {
                let rust = v.ident.to_string();
                let kotlin = kotlin_doc(&v.attrs).filter(|d| !d.contains('(')).unwrap_or_else(|| unraw(&v.ident));
                let kotlin = kotlin.rsplit('.').next().unwrap_or(&kotlin).to_string();
                let _ = writeln!(text, "                Self::{rust} => {kotlin:?},");
            }
            let _ = writeln!(text, "            }});");
            let _ = writeln!(text, "        }}");
            let _ = writeln!(text, "    }}");
            let _ = writeln!(text, "}};");
        }
        // ((stage 20) its types Kotlin names otherwise: Rust's name => Kotlin's)
        let own: Vec<(&String, &String)> = renamed
            .iter()
            .filter(|(krate, rust, kotlin)| *krate == lib.krate && rust != kotlin)
            .map(|(_, rust, kotlin)| (rust, kotlin))
            .collect();
        if !own.is_empty() {
            any = true;
            let path = if runtime { "crate::kt_renamed" } else { "::kompoz_runtime::kt_renamed" };
            text.push_str("\n// The crate's types Kotlin names otherwise than Rust: what a value's `::class` names.\n");
            let _ = writeln!(text, "{path}!(");
            for (rust, kotlin) in own {
                let _ = writeln!(text, "    {rust:?} => {kotlin:?},");
            }
            text.push_str(");\n");
        }
        if !any {
            continue;
        }
        let dir = lib.root.parent().unwrap_or(Path::new(""));
        let lib_text = read(&lib.root)?;
        if !lib_text.contains("mod kotlin_names;") {
            return Err(format!(
                "{}: declare `mod kotlin_names;` (its enums' Kotlin text, its types' Kotlin names)",
                lib.root.display()
            ));
        }
        let file = dir.join(KOTLIN_NAMES);
        let rel = file.strip_prefix(root).unwrap_or(&file).to_string_lossy().replace('\\', "/");
        out.push((rel, text));
    }
    Ok(out)
}

/// The `#[cfg(…)]` attributes of an item, as written.
fn cfg_attrs(attrs: &[Attribute]) -> Vec<String> {
    attrs.iter().filter(|a| a.path().is_ident("cfg")).map(|a| text(a.to_token_stream())).collect()
}

/// The modules `items` declare (inline ones' too), by path: their `#[cfg]`s and whether they're public (any `pub`).
fn module_decls(items: &[Item], module: &[String], out: &mut BTreeMap<Vec<String>, (Vec<String>, bool)>) {
    for item in items {
        let Item::Mod(m) = item else { continue };
        let mut path = module.to_vec();
        path.push(unraw(&m.ident));
        out.insert(path.clone(), (cfg_attrs(&m.attrs), !matches!(m.vis, Visibility::Inherited)));
        if let Some((_, inner)) = &m.content {
            module_decls(inner, &path, out);
        }
    }
}

/// The crate's `macro_rules!` that implement `KtToString` (`kt_to_string_by_display!(LocalDate, …)`), by name.
fn to_string_macros(items: &[Item], out: &mut BTreeSet<String>) {
    for item in items {
        match item {
            Item::Macro(m) if m.ident.is_some() && m.mac.tokens.to_string().contains("KtToString") => {
                out.insert(m.ident.as_ref().expect("named").to_string());
            }
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    to_string_macros(inner, out);
                }
            }
            _ => {}
        }
    }
}

/// The types the crate gives a `KtToString` of its own (`impl KtToString for X`, or one of `macros` given their
/// names), by name.
fn own_to_strings(items: &[Item], macros: &BTreeSet<String>, out: &mut BTreeSet<String>) {
    for item in items {
        match item {
            Item::Macro(m)
                if m.ident.is_none()
                    && m.mac.path.segments.last().is_some_and(|s| macros.contains(&s.ident.to_string())) =>
            {
                for t in m.mac.tokens.clone() {
                    if let TokenTree::Ident(i) = t {
                        out.insert(i.to_string());
                    }
                }
            }
            Item::Impl(i) => {
                let is_to_string = i
                    .trait_
                    .as_ref()
                    .and_then(|(path, _)| path.segments.last())
                    .is_some_and(|s| s.ident == "KtToString");
                if let (true, Type::Path(tp)) = (is_to_string, &*i.self_ty)
                    && let Some(last) = tp.path.segments.last()
                {
                    out.insert(last.ident.to_string());
                }
            }
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    own_to_strings(inner, macros, out);
                }
            }
            Item::Const(c) => {
                if let Expr::Block(b) = &*c.expr {
                    let inner: Vec<Item> = b
                        .block
                        .stmts
                        .iter()
                        .filter_map(|s| match s {
                            syn::Stmt::Item(i) => Some(i.clone()),
                            _ => None,
                        })
                        .collect();
                    own_to_strings(&inner, macros, out);
                }
            }
            _ => {}
        }
    }
}

/// The public, not hidden, non-generic enums of `items` (inline modules' too) whose entries are all plain, with
/// their module's path.
fn unit_enums<'a>(items: &'a [Item], module: &[String], out: &mut Vec<(Vec<String>, &'a syn::ItemEnum)>) {
    for item in items {
        match item {
            Item::Enum(e)
                if is_pub(&e.vis)
                    && !hidden(&e.attrs)
                    && e.generics.params.is_empty()
                    && !e.variants.is_empty()
                    && e.variants.iter().all(|v| matches!(v.fields, Fields::Unit)) =>
            {
                out.push((module.to_vec(), e));
            }
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    let mut path = module.to_vec();
                    path.push(unraw(&m.ident));
                    unit_enums(inner, &path, out);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `[[test]]` declared without `path` is where Cargo looks for it: `tests/<name>.rs`, else
    /// `tests/<name>/main.rs` (a test split into modules).
    #[test]
    fn a_declared_target_without_a_path_is_found_as_cargo_finds_it() {
        let dir = std::env::temp_dir().join(format!("kompoz-index-targets-{}", std::process::id()));
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("tests/split")).unwrap();
        fs::write(dir.join("src/lib.rs"), "").unwrap();
        fs::write(dir.join("tests/whole.rs"), "").unwrap();
        fs::write(dir.join("tests/split/main.rs"), "").unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"p\"\n\n[[test]]\nname = \"whole\"\nharness = false\n\n[[test]]\nname = \"split\"\n\
             harness = false\n",
        )
        .unwrap();
        let p = package(&dir).unwrap();
        let roots: Vec<_> = p.targets.iter().map(|t| t.root.strip_prefix(&dir).unwrap().to_path_buf()).collect();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(roots, [PathBuf::from("src/lib.rs"), "tests/split/main.rs".into(), "tests/whole.rs".into()]);
    }

    #[test]
    fn rust_written_as_text() {
        let ty: Type = syn::parse_str("impl Fn(&mut DrawScope<'_>, i32) -> Option<Vec<T>> + 'static").unwrap();
        assert_eq!(text(ty.to_token_stream()), "impl Fn(&mut DrawScope<'_>, i32) -> Option<Vec<T>> + 'static");
        let ty: Type = syn::parse_str("&'a mut [u8; 4]").unwrap();
        assert_eq!(text(ty.to_token_stream()), "&'a mut [u8; 4]");
        let e: Expr = syn::parse_str("Arc::new(RectangleShape)").unwrap();
        assert_eq!(text(e.to_token_stream()), "Arc::new(RectangleShape)");
        let e: Expr = syn::parse_str("|t: &T| t.to_string()").unwrap();
        assert_eq!(text(e.to_token_stream()), "| t: &T | t.to_string()");
    }

    #[test]
    fn doc_lines_say_a_lambdas_receiver() {
        // ((updater) Kotlin's function type: its receiver and parameters, whatever wraps it)
        let shape = kotlin_lambda_shape;
        assert_eq!(
            shape("suspend DefaultClientWebSocketSession.() -> Unit"),
            Some(("DefaultClientWebSocketSession".into(), 0))
        );
        assert_eq!(shape("(HttpRequestBuilder) -> Boolean"), Some((String::new(), 1)));
        assert_eq!(shape("(Segment<S>.(Int, Int) -> Unit)?"), Some(("Segment".into(), 2)));
        assert_eq!(shape("@Composable RowScope.() -> Unit"), Some(("RowScope".into(), 0)));
        assert_eq!(shape("((A, B) -> R)?"), Some((String::new(), 2)));
        assert_eq!(shape("List<String>"), None);
        assert_eq!(type_base_name("&mut kompoz_ui::Segment<S>"), "Segment");
        // (Rust's closure taking what the Kotlin lambda has: the doc line decides; a scope Rust gives otherwise —
        // none of its inputs — keeps what the closure's types say)
        let file: syn::File = syn::parse_str(
            r#"
            impl Client {
                /// Kotlin: `webSocket(urlString: String, block: suspend Session.() -> Unit)`
                pub fn web_socket(&self, url: &str, block: impl FnOnce(Session)) {}
                /// Kotlin: `sendWithoutRequest(block: (RequestBuilder) -> Boolean)`
                pub fn send_without_request(&mut self, block: impl Fn(&RequestBuilder) -> bool) {}
                /// Kotlin: `row(content: @Composable RowScope.() -> Unit)`
                pub fn row(&self, content: impl Fn()) {}
            }
            "#,
        )
        .unwrap();
        let mut scan = Scan::default();
        prescan(&file.items, &mut scan);
        collect(&file.items, &Cx { krate: "k", module: "m", public: true }, &mut scan);
        let receiver = |k: &str| {
            let i = scan.items.iter().find(|i| i.kotlin == k).unwrap_or_else(|| panic!("no {k}"));
            i.params.last().and_then(|p| p.lambda.as_ref()).map(|l| l.receiver.clone()).unwrap()
        };
        assert_eq!(receiver("webSocket"), "Session");
        assert_eq!(receiver("sendWithoutRequest"), "");
        assert_eq!(receiver("row"), "");
    }

    #[test]
    fn macros_of_several_names_are_expanded() {
        // ((updater) a file's own macro taking identifiers and literals, comma-separated: kompoz-http's
        // `string_values!(Parameters, ParametersBuilder, false)`)
        let mut file: syn::File = syn::parse_str(
            r#"
            pub struct Parameters;
            pub struct ParametersBuilder;
            macro_rules! string_values {
                ($name:ident, $builder:ident, $insensitive:literal) => {
                    impl $builder {
                        pub fn append(&mut self, name: &str, value: &str) -> &mut Self { self }
                        pub fn build(&self) -> $name { let _ = $insensitive; todo!() }
                    }
                };
            }
            string_values!(Parameters, ParametersBuilder, false);
            "#,
        )
        .unwrap();
        expand_local_macros(&mut file.items);
        let mut scan = Scan::default();
        prescan(&file.items, &mut scan);
        collect(&file.items, &Cx { krate: "k", module: "m", public: true }, &mut scan);
        let append = scan.items.iter().find(|i| i.kotlin == "append").expect("append");
        assert_eq!(append.owner, "ParametersBuilder");
        let build = scan.items.iter().find(|i| i.kotlin == "build").expect("build");
        assert_eq!(build.ret, "Parameters");
        assert_eq!(simple_args("A, B, false".parse().unwrap()).map(|a| a.len()), Some(3));
        assert!(simple_args("A::B".parse().unwrap()).is_none());
    }

    #[test]
    fn a_private_modules_items_nothing_re_exports_are_no_names_of_the_api() {
        // (stage 21: kompoz-trash's private `mod recycle_info;` had a `pub fn parse`, which a bare `parse(…)` of
        // Kotlin then called instead of kompoz-markdown's `parser::parse`, the one a path reaches)
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let trash: syn::File = syn::parse_str(
            "mod recycle_info {
                 pub fn parse(bytes: &[u8]) -> Option<RecycleInfo> { None }
                 pub struct RecycleInfo { pub size: u64 }
                 impl RecycleInfo { pub fn name(&self) -> &str { \"\" } }
             }
             mod model { pub struct TrashItem; impl TrashItem { pub fn restore(&self) {} } }
             pub use model::TrashItem;
             #[cfg(test)]
             mod tests { use super::*; pub fn helper() {} }",
        )
        .unwrap();
        let markdown: syn::File =
            syn::parse_str("pub mod parser { pub fn parse(text: &str) -> Vec<String> { vec![] } }").unwrap();
        let mut scan = Scan::default();
        for (krate, file) in [("trash", &trash), ("markdown", &markdown)] {
            let mut exports = crate::reachable::Exports::default();
            exports.add_file(&[], true, &file.items);
            unexported(&exports, krate, &[], true, &file.items, &mut scan.unexported);
            scan.krate = krate.to_string();
            prescan(&file.items, &mut scan);
            collect(&file.items, &Cx { krate, module: "", public: true }, &mut scan);
        }
        let parses: Vec<_> =
            scan.items.iter().filter(|i| i.kotlin == "parse").map(|i| (i.krate.as_str(), i.module.as_str())).collect();
        assert_eq!(parses, [("markdown", "parser")]);
        assert!(!scan.items.iter().any(|i| i.kotlin == "helper"));
        // (a type nothing exports has its members, which a value of it has, but no name, nor do they)
        assert!(scan.items.iter().any(|i| i.owner == "RecycleInfo" && i.kotlin == "name"));
        let unnamed = unnamed_types(&scan);
        assert!(unnamed.contains(&("trash".to_string(), "RecycleInfo".to_string())));
        assert!(!unnamed.iter().any(|(_, name)| name == "TrashItem"));
        let names = package_names(&scan.items, &scan.declared, &scan.type_crates, &unnamed, root).unwrap();
        let has = |name: &str, krate: &str| names.contains(&(name.to_string(), krate.to_string()));
        assert!(has("parse", "markdown"));
        assert!(!has("parse", "trash"));
        assert!(!has("RecycleInfo", "trash"));
        assert!(!has("name", "trash"));
        // (a private module's type its root re-exports is the API, its members too)
        assert!(has("TrashItem", "trash"));
        assert!(has("restore", "trash"));
    }

    #[test]
    fn kotlin_signatures_from_doc_lines() {
        let s = kotlin_sig(
            "joinToString(separator: CharSequence = \", \", limit: Int = -1, transform: ((T) -> CharSequence)? = null): String",
        )
        .unwrap();
        assert_eq!(s.name, "joinToString");
        let names: Vec<_> = s.params.iter().map(|p| (p.0.as_str(), p.2.as_deref())).collect();
        assert_eq!(names, [("separator", Some("\", \"")), ("limit", Some("-1")), ("transform", Some("null"))]);
        let s = kotlin_sig("listOf(vararg elements: T): List<T>").unwrap();
        assert!(s.params[0].3);
        let s = kotlin_sig("PaddingValues.Absolute(left: Dp = 0.dp)").unwrap();
        assert_eq!(s.name, "PaddingValues.Absolute");
        assert_eq!(s.params[0].2.as_deref(), Some("0.dp"));
        assert_eq!(camel("join_to_string"), "joinToString");
        assert_eq!(camel("r#type"), "type");
        assert_eq!(camel("LaunchedEffect"), "LaunchedEffect");
        assert_eq!(camel("draggable2d"), "draggable2D");
        assert_eq!(camel("remember_scrollable2d_state"), "rememberScrollable2DState");
        assert_eq!(camel("x2y"), "x2y");
        assert_eq!(camel("is_1d"), "is1d");
    }

    #[test]
    fn a_fixture_scanned() {
        let file: syn::File = syn::parse_str(
            r#"
            #[kompozable]
            pub fn Canvas(modifier: Modifier, #[default(None)] content_description: Option<String>,
                          on_draw: impl Fn(&mut DrawScope) + 'static) {}
            #[named(trait FoundationLayoutModifiers)]
            impl Modifier {
                fn padding(self, #[default(0.dp())] start: Dp) -> Modifier { self }
                fn plain(self) -> Modifier { self }
            }
            pub fn pointer_input<K, F, Fut>(keys: K, block: F) where F: Fn(PointerInputScope) -> Fut, Fut: Future<Output = ()> {}
            pub async fn await_frame() -> i64 { 0 }
            pub fn delay(ms: i64) -> Delay { todo() }
            pub fn enter_pip(&self) -> Pin<Box<dyn Future<Output = PipResult> + '_>> { todo() }
            impl Future for Delay { type Output = (); }
            pub fn LaunchedEffect<K>(keys: K, effect: impl Future<Output = ()> + 'static) {}
            pub const Modifier: Modifier = Modifier { elements: Vec::new() };
            pub enum TextAlign { Left, Center }
            #[derive(Clone, KotlinProperties)]
            pub struct Size { pub width: f32, #[kotlin(set)] pub height: f32, private: i32 }
            /// Kotlin's.
            /// Kotlin: `Color(color: Int)`
            impl ColorArgs for i32 {}
            /// Kotlin: `Color(red: Float, green: Float, blue: Float, alpha: Float = 1f)`
            impl ColorArgs for (f32, f32, f32, f32) {}
            pub fn Color(args: impl ColorArgs) -> Color {}
            pub trait KtStr {
                /// Kotlin: `padStart(length: Int, padChar: Char = ' '): String`
                fn pad_start(&self, length: i32, pad_char: char) -> String;
                fn for_each(&self, action: impl FnMut(char)) {}
                #[doc(hidden)]
                async fn for_each_async(&self, action: impl AsyncFnMut(char)) {}
                fn map_async_like(&self) {}
            }
            pub fn repeat(times: i32, action: impl FnMut(i32)) {}
            #[doc(hidden)]
            pub async fn repeat_async(times: i32, action: impl AsyncFnMut(i32)) {}
            impl TextFieldState {
                pub fn edit(&self, block: impl FnOnce(&mut TextFieldBuffer)) {}
            }
            #[named]
            impl DrawScope {
                pub fn translate(&mut self, #[default(0.0)] left: f32, block: impl FnOnce(&mut DrawScope)) {}
                #[doc(hidden)]
                pub fn translate_async(&mut self, #[default(0.0)] left: f32, block: impl AsyncFnOnce(&mut DrawScope))
                    -> impl Future<Output = ()> { async {} }
                pub fn rotate(&mut self, degrees: f32, block: impl FnOnce(&mut DrawScope)) {}
            }
            pub fn LookaheadScope(content: impl Fn(&Rc<dyn LookaheadScope>) + 'static) {}
            pub struct Animatable<T, V> { value: T, velocity: V }
            pub struct Holder<'a, T> { held: &'a T }
            pub struct Plain;
            pub trait AnimatableArgs { type Animatable; }
            /// Kotlin: `Animatable(initialValue: Float)`
            impl AnimatableArgs for f32 { type Animatable = Animatable<f32, AnimationVector1D>; }
            pub fn Animatable<A: AnimatableArgs>(args: A) -> A::Animatable {}
            pub trait BuilderStyle {}
            impl BuilderStyle for SpanStyle {}
            impl BuilderStyle for ParagraphStyle {}
            #[doc(hidden)]
            pub trait SuspendingBuilderStyle: BuilderStyle {}
            impl SuspendingBuilderStyle for SpanStyle {}
            pub trait Blanket {}
            impl<T: BuilderStyle> Blanket for T {}
            impl AnnotatedStringBuilder {
                pub fn with_style<R>(&mut self, style: impl BuilderStyle, block: impl FnOnce(&mut Self) -> R) -> R {}
                #[doc(hidden)]
                pub async fn with_style_async<R>(&mut self, style: impl SuspendingBuilderStyle,
                    block: impl AsyncFnOnce(&mut Self) -> R) -> R {}
                pub fn with_blanket<S: BuilderStyle>(&mut self, style: S, block: impl FnOnce(&mut Self)) {}
                #[doc(hidden)]
                pub async fn with_blanket_async<S: Blanket>(&mut self, style: S, block: impl AsyncFnOnce(&mut Self)) {}
            }
            "#,
        )
        .unwrap();
        let mut scan = Scan::default();
        prescan(&file.items, &mut scan);
        collect(&file.items, &Cx { krate: "k", module: "m", public: true }, &mut scan);
        let find = |k: &str| scan.items.iter().find(|i| i.kotlin == k).unwrap_or_else(|| panic!("no {k}"));
        let canvas = find("Canvas");
        assert!(canvas.flags.contains("KOMPOZABLE"));
        assert_eq!(canvas.params[1].default, Some((false, "None".to_string())));
        let on_draw = canvas.params[2].lambda.as_ref().unwrap();
        assert_eq!((on_draw.receiver.as_str(), on_draw.inputs.len()), ("DrawScope", 1));
        let padding = find("padding");
        assert_eq!((padding.owner.as_str(), padding.via.as_str()), ("Modifier", "FoundationLayoutModifiers"));
        assert!(padding.flags.contains("NAMED"));
        let pi = find("pointerInput");
        let block = pi.params[1].lambda.as_ref().unwrap();
        assert!(block.suspend && block.receiver == "PointerInputScope");
        // A text field state's edit block: `TextFieldBuffer.() -> Unit`.
        let edit = find("edit").params[0].lambda.as_ref().unwrap();
        assert_eq!(edit.receiver, "TextFieldBuffer");
        // A scope shared as a trait object: `LookaheadScope.() -> Unit`.
        let content = find("LookaheadScope").params[0].lambda.as_ref().unwrap();
        assert_eq!(content.receiver, "LookaheadScope");
        assert!(find("awaitFrame").flags.contains("SUSPEND"));
        assert!(find("delay").flags.contains("SUSPEND"));
        assert!(find("enterPip").flags.contains("SUSPEND"), "a pinned boxed future: suspend");
        // Kotlin's inline functions with a suspending twin (`<name>_async`, hidden: not an item of its own).
        assert!(find("forEach").flags.contains("ASYNC_TWIN") && find("repeat").flags.contains("ASYNC_TWIN"));
        assert!(!find("padStart").flags.contains("ASYNC_TWIN") && !find("mapAsyncLike").flags.contains("ASYNC_TWIN"));
        assert!(scan.items.iter().all(|i| !i.rust.ends_with("_async")));
        // (a `#[named]` method's twin: a `fn` giving a future, as `#[named]` takes them)
        let translate = scan.items.iter().find(|i| i.kotlin == "translate" && i.owner == "DrawScope").unwrap();
        assert!(translate.flags.contains("ASYNC_TWIN") && !find("rotate").flags.contains("ASYNC_TWIN"));
        // A twin taking fewer types of a parameter (Kotlin's other overloads take their lambda `crossinline`): the
        // types its trait is implemented for, and the function's others; none listed where a trait is implemented
        // generically.
        let bounds = ("style".to_string(), vec!["SpanStyle".to_string()], vec!["ParagraphStyle".to_string()]);
        assert_eq!(find("withStyle").twin_bounds, vec![bounds]);
        assert!(find("withBlanket").flags.contains("ASYNC_TWIN") && find("withBlanket").twin_bounds.is_empty());
        assert!(translate.twin_bounds.is_empty());
        assert_eq!(scan.implementors.get("Blanket"), Some(&None));
        // Generic types' type parameters (lifetimes aside); an overload's result its impl's associated type.
        assert_eq!(scan.generics.get("Animatable"), Some(&Some(vec!["T".to_string(), "V".to_string()])));
        assert_eq!(scan.generics.get("Holder"), Some(&Some(vec!["T".to_string()])));
        assert!(!scan.generics.contains_key("Plain"));
        let animatable = scan.items.iter().find(|i| i.kotlin == "Animatable" && i.kind == "Overload").unwrap();
        assert_eq!(animatable.ret, "Animatable<f32, AnimationVector1D>");
        let effect = find("LaunchedEffect").params[1].lambda.as_ref().unwrap();
        assert!(effect.suspend && effect.kind == "Future");
        assert_eq!(find("Modifier").kind, "Value");
        assert_eq!(find("Center").owner, "TextAlign");
        assert!(find("height").flags.contains("SETTER"));
        assert!(scan.items.iter().all(|i| i.kotlin != "private"));
        let overloads: Vec<_> = scan.items.iter().filter(|i| i.kind == "Overload" && i.kotlin == "Color").collect();
        assert_eq!(overloads.len(), 2);
        assert_eq!(overloads[1].params[3].default, Some((true, "1f".to_string())));
        let pad = find("padStart");
        assert_eq!((pad.via.as_str(), pad.params[1].default.clone()), ("KtStr", Some((true, "' '".to_string()))));
    }

    #[test]
    fn a_function_named_as_its_trait_is_indexed_with_the_trait_object() {
        let file: syn::File = syn::parse_str(
            r#"
            pub trait TooltipState {}
            #[named(dyn)]
            pub fn TooltipState(#[default(false)] initial_is_visible: bool) -> Rc<dyn TooltipState> { todo() }
            #[named(type)]
            pub fn TextStyle(#[default(None)] color: Option<Color>) -> TextStyle { todo() }
            pub trait Source<T> {}
            #[named(dyn)]
            pub fn Source<T: Clone>(value: T, #[default(1)] times: i32) -> Box<dyn Source<T>> { todo() }
            "#,
        )
        .unwrap();
        let mut entries = Vec::new();
        let mut v = ApiVisitor {
            scope: &Scope::All,
            file: "crates/m3/src/tooltip.rs".into(),
            out: &mut entries,
            api: false,
            impls: Vec::new(),
        };
        syn::visit::Visit::visit_file(&mut v, &file);
        let owners: Vec<(&str, &str, bool)> =
            entries.iter().map(|e| (e.name.as_str(), e.owner.as_str(), e.of_trait_object())).collect();
        assert_eq!(
            owners,
            [
                ("TooltipState", "crates/m3/src/tooltip.rs dyn TooltipState", true),
                ("TextStyle", "crates/m3/src/tooltip.rs", false),
                ("Source", "crates/m3/src/tooltip.rs dyn Source<_>", true)
            ]
        );
        assert_eq!(entries[2].trait_object_args(), Some(1));
    }

    #[test]
    fn a_named_trait_impl_of_a_trait_object_alias_extends_the_trait() {
        // (WP5: `PlainTooltip` is a method of `TooltipScopeComposables`, implemented for `dyn TooltipScope`: found as
        // the trait's extension, owner empty, as a blanket impl's methods are)
        let file: syn::File = syn::parse_str(
            r#"
            pub trait TooltipScope {}
            pub type DynTooltipScope<'a> = dyn TooltipScope + 'a;
            #[named(trait TooltipScopeComposables)]
            impl<'a> DynTooltipScope<'a> {
                pub fn PlainTooltip(&self, #[default(Modifier)] modifier: Modifier, content: impl Fn() + 'static) {}
            }
            "#,
        )
        .unwrap();
        let mut scan = Scan::default();
        prescan(&file.items, &mut scan);
        collect(&file.items, &Cx { krate: "k", module: "m", public: true }, &mut scan);
        let tooltip = scan.items.iter().find(|i| i.kotlin == "PlainTooltip").unwrap();
        assert_eq!((tooltip.owner.as_str(), tooltip.via.as_str()), ("", "TooltipScopeComposables"));
    }

    #[test]
    fn derefs_nested_objects_aliases_and_local_macros() {
        let mut file: syn::File = syn::parse_str(
            r#"
            pub struct MeasureScope;
            impl std::ops::Deref for MeasureScope { type Target = Density; fn deref(&self) -> &Density { todo!() } }
            /// Kotlin: `Arrangement.Absolute`
            pub struct AbsoluteArrangement;
            pub type Callback = Rc<dyn Fn()>;
            pub type Shared = Rc<Thing>;
            pub fn clickable(on_long_click: Option<Callback>, shared: Shared) {}
            pub const fn local_of(default: fn() -> i32) -> Local { todo!() }
            macro_rules! transforms {
                ($ty:ident) => {
                    impl $ty { pub fn rotate(&mut self, degrees: f32, block: impl FnOnce(&mut $ty)) {} }
                };
            }
            transforms!(DrawScope);
            pub trait BorderScope { fn border_width(&self, value: Dp); }
            pub trait CustomScope: std::ops::Deref<Target = Density> + Clone {}
            pub trait StyleScope: CustomScope + BorderScope + Send {}
            "#,
        )
        .unwrap();
        expand_local_macros(&mut file.items);
        let mut scan = Scan::default();
        prescan(&file.items, &mut scan);
        collect(&file.items, &Cx { krate: "k", module: "m", public: true }, &mut scan);
        assert!(scan.derefs.contains(&("MeasureScope".to_string(), "Density".to_string())));
        // (a trait's supertraits, a `Deref<Target = …>` one's target, not the marker and std ones)
        let d = |a: &str, b: &str| scan.derefs.contains(&(a.to_string(), b.to_string()));
        assert!(d("StyleScope", "CustomScope") && d("StyleScope", "BorderScope") && d("CustomScope", "Density"));
        assert!(!d("StyleScope", "Send") && !d("CustomScope", "Clone") && !d("CustomScope", "Deref"));
        assert!(scan.types.contains(&("Arrangement.Absolute".to_string(), "AbsoluteArrangement".to_string())));
        let find = |k: &str| scan.items.iter().find(|i| i.kotlin == k).unwrap_or_else(|| panic!("no {k}"));
        let clickable = find("clickable");
        // (a closure's alias written out, its lambda found; another alias kept)
        assert_eq!(clickable.params[0].ty, "Option<Rc<dyn Fn()>>");
        assert!(clickable.params[0].lambda.is_some());
        assert_eq!(clickable.params[1].ty, "Shared");
        assert!(find("localOf").flags.contains("CONST"));
        let rotate = find("rotate");
        assert_eq!(
            (rotate.owner.as_str(), rotate.params[1].lambda.as_ref().unwrap().receiver.as_str()),
            ("DrawScope", "DrawScope")
        );
    }

    #[test]
    fn a_type_implementing_an_interface_has_its_members() {
        // (Kotlin's subtyping: `impl Painter for VectorPainter` makes a VectorPainter's members Painter's — the trait
        // declares methods —, a generic type's for its every value too (`impl<T> Painter for Wrapped<T>`); not a marker
        // trait's, a kt shim's, an overloads' trait's, nor for some values of a type only (`Arc<dyn Painter>`,
        // `Held<i32>`))
        let file: syn::File = syn::parse_str(
            r#"
            pub trait Painter { fn draw(&self, scope: &mut DrawScope<'_>, size: Size) {} }
            pub trait Marker {}
            pub trait KtStr { fn uppercase(&self) -> String; }
            pub trait ColorArgs { fn color(self) -> Color; }
            pub struct VectorPainter;
            impl Painter for VectorPainter {}
            impl Marker for VectorPainter {}
            impl KtStr for String { fn uppercase(&self) -> String { todo!() } }
            impl ColorArgs for Hex { fn color(self) -> Color { todo!() } }
            impl Painter for Arc<dyn Painter> {}
            impl<T> Painter for Wrapped<T> {}
            impl Painter for Held<i32> {}
            "#,
        )
        .unwrap();
        let mut scan = Scan::default();
        prescan(&file.items, &mut scan);
        collect(&file.items, &Cx { krate: "k", module: "m", public: true }, &mut scan);
        interface_supertypes(&scan.items, &scan.trait_impls, &mut scan.derefs);
        let d = |a: &str, b: &str| scan.derefs.contains(&(a.to_string(), b.to_string()));
        assert!(d("VectorPainter", "Painter"));
        assert!(!d("VectorPainter", "Marker") && !d("String", "KtStr") && !d("Hex", "ColorArgs"));
        assert!(!d("Arc", "Painter") && !d("Held", "Painter"));
        assert!(d("Wrapped", "Painter"));
    }
}
