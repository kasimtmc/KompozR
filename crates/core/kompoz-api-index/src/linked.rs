//! (stage 20) The crates in an app's build for a target, and what each is to KompozR: the library it is part of and
//! its JavaScript on the web. What an app's packages ship follows from here — an app ships only what it added (the
//! libraries its Cargo.toml enables: the umbrella's features, or a library's crate depended on directly), never the
//! others' Android modules, permissions, JavaScript or system packages.
//!
//! One reading for every tool: the `kompoz` tool's packaging (`kompoz package`, `kompoz web`, `kompoz dev`, `kompoz
//! doctor`) and KompozR's own web tests (`cargo xtask web test`) take the graph from here.
//!
//! The crates are the app's resolved dependency graph for the target: `cargo tree -p <app> --target <target> -e
//! normal` (cargo's own resolution for that one package: its features as its manifest enables them, not unified
//! with the rest of a workspace's, which `cargo metadata`'s resolve is), normal edges only (a build-dependency runs
//! on the build's machine and ships nothing; a dev-dependency isn't built into the app). Where each is (a path's
//! folder, a git checkout's, the registry's) and its `[package.metadata.kompoz]` come from `cargo metadata`
//! ([`Graph`] is the two outputs). Which library a crate is part of is the umbrella's table's
//! ([`crate::libraries`]), else — a third-party library, which no table has — the crate's own name where its
//! `[package.metadata.kompoz]` says `part = "library"` or `"tool"`. A crate's JavaScript is
//! `[package.metadata.kompoz.web]`'s (`module`, `files`: paths in its folder); its Android module
//! `[package.metadata.kompoz.android]`'s (`module`: its folder, a Gradle module's; `project`: its Gradle project's
//! path, else `:<crate>`) — what the app's Gradle settings include too, from the same keys of `cargo metadata`'s
//! packages, and list in [`GRADLE_LIST`] for `kompoz package android --check` to compare with this reading.

use crate::json::Json;
use crate::libraries::Table;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The target the web's graph is read for.
pub const WEB_TARGET: &str = "wasm32-unknown-unknown";
/// The target an Android app's graph is read for (its ABIs' graphs are the same: KompozR's crates choose by OS).
pub const ANDROID_TARGET: &str = "aarch64-linux-android";

/// The list of the crates whose Android modules an app's Gradle settings include (`<project>/build/
/// kompozr-modules.txt`: a crate's name per line).
pub const GRADLE_LIST: &str = "build/kompozr-modules.txt";

/// A crate's Android module (`[package.metadata.kompoz.android]`), where it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidModule {
    /// Its Gradle project's path (`project`, else `:<crate>`: kompoz-platform's is `:kompoz`, the one the
    /// libraries' modules compile against).
    pub project: String,
    /// Its folder (`module`, in the crate's; a Gradle module: its `build.gradle.kts` there).
    pub dir: PathBuf,
}

/// A crate of the app's build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedCrate {
    /// Its package's name (`kompoz-media`).
    pub name: String,
    /// Its version (`0.4.0`).
    pub version: String,
    /// Its folder (its manifest's).
    pub dir: PathBuf,
    /// The KompozR library it is part of (the umbrella's table: `core` for the core's crates; a third-party
    /// library's is its crate's name), if it is one's.
    pub library: Option<String>,
    /// Its JavaScript on the web (`[package.metadata.kompoz.web]`'s `module`), in its folder.
    pub web_module: Option<PathBuf>,
    /// The other files its module loads (`files`).
    pub web_files: Vec<PathBuf>,
    /// Its Android module, where it declares one whose folder is a Gradle module.
    pub android: Option<AndroidModule>,
    /// The kompoz tool's prebuilt packages it needs, by platform (`[package.metadata.kompoz.prebuilt]`: `linux`,
    /// `windows`, `macos`, `android`, `web`).
    pub prebuilt: Vec<(String, Vec<String>)>,
    /// The system libraries it loads (`[[package.metadata.kompoz.system]]`).
    pub system: Vec<SystemLibrary>,
}

/// A system library a crate loads, as its manifest says: what the packaging reads of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemLibrary {
    /// What it is (`libmpv`, `GStreamer`).
    pub name: String,
    /// Where it is loaded (`linux`, `windows`, …).
    pub platforms: Vec<String>,
    /// The files loaded (`libmpv.so.2`).
    pub files: Vec<String>,
    /// Its licence (SPDX), where the manifest says.
    pub license: Option<String>,
    /// The prebuilt package that has it (one of the crate's `prebuilt`), shipped with the app where installed; none:
    /// the system's alone.
    pub shipped: Option<String>,
}

/// The crates of an app's build for a target, in the order `cargo tree` meets them (the app first; a crate before
/// those it links), each once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Linked {
    pub crates: Vec<LinkedCrate>,
}

impl Linked {
    /// The KompozR libraries among them (`core`, `media`, `camera`, …).
    pub fn libraries(&self) -> BTreeSet<&str> {
        self.crates.iter().filter_map(|c| c.library.as_deref()).collect()
    }

    pub fn has_library(&self, library: &str) -> bool {
        self.crates.iter().any(|c| c.library.as_deref() == Some(library))
    }

    /// The prebuilt packages the crates need on `os` (`linux`, `windows`, …; a target's OS), in the crates' order,
    /// each once.
    pub fn prebuilt(&self, os: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for names in self.crates.iter().flat_map(|c| c.prebuilt.iter().filter(|(o, _)| o == os).map(|(_, n)| n)) {
            for name in names {
                if !out.contains(name) {
                    out.push(name.clone());
                }
            }
        }
        out
    }

    /// The system libraries the crates load on `os`, with the library each is for (its crate's, else the crate's
    /// name), each once.
    pub fn system_libraries(&self, os: &str) -> Vec<(&SystemLibrary, &str)> {
        let mut out: Vec<(&SystemLibrary, &str)> = Vec::new();
        for c in &self.crates {
            for s in c.system.iter().filter(|s| s.platforms.iter().any(|p| p == os)) {
                if !out.iter().any(|(o, _)| o.name == s.name) {
                    out.push((s, c.library.as_deref().unwrap_or(&c.name)));
                }
            }
        }
        out
    }

    /// The crates with an Android module, by its project's path.
    pub fn android_modules(&self) -> Vec<&LinkedCrate> {
        let mut crates: Vec<&LinkedCrate> = self.crates.iter().filter(|c| c.android.is_some()).collect();
        crates.sort_by(|a, b| a.android.as_ref().map(|m| &m.project).cmp(&b.android.as_ref().map(|m| &m.project)));
        crates
    }
}

/// The Android module a package of `cargo metadata` declares (`[package.metadata.kompoz.android]`: `module`, a
/// folder beside its manifest that is a Gradle module; `project`, else `:<crate>`), where it declares one.
pub fn android_module(package: &Json) -> Option<AndroidModule> {
    let android = package.get("metadata").get("kompoz").get("android");
    let dir = Path::new(package.get("manifest_path").as_str()?).parent()?.join(android.get("module").as_str()?);
    let project = match android.get("project").as_str() {
        Some(project) => project.to_string(),
        None => format!(":{}", package.get("name").as_str()?),
    };
    dir.join("build.gradle.kts").is_file().then_some(AndroidModule { project, dir })
}

/// What cargo says of an app's build for a target: [`linked_of`]'s inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graph {
    /// `cargo tree --prefix none --format {p}`'s lines.
    pub tree: String,
    /// `cargo metadata --format-version 1 --filter-platform <target>`'s JSON.
    pub metadata: String,
}

/// `cargo <subcommand>` for a package: `--manifest-path` its manifest's, run in its folder (`manifest`: an app's
/// own), else in the workspace at `root`.
pub fn cargo_for(cargo: &std::ffi::OsStr, root: &Path, manifest: Option<&Path>, subcommand: &str) -> Command {
    let mut command = Command::new(cargo);
    command.current_dir(manifest.and_then(Path::parent).unwrap_or(root)).arg(subcommand);
    if let Some(manifest) = manifest {
        command.arg("--manifest-path").arg(manifest);
    }
    command
}

impl Graph {
    /// `cargo tree` and `cargo metadata` run for the package (`manifest`: its own; else `package` of the workspace
    /// at `root`) and `target`. (Not `--offline` here: cargo's own offline setting holds.)
    pub fn of(root: &Path, manifest: Option<&Path>, package: &str, target: &str) -> Result<Graph, String> {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let run = |command: &mut Command, what: &str| -> Result<String, String> {
            let output = command.output().map_err(|e| format!("cargo {what}: {e}"))?;
            if !output.status.success() {
                return Err(format!("cargo {what}: {}", String::from_utf8_lossy(&output.stderr).trim()));
            }
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        };
        let tree = run(
            cargo_for(&cargo, root, manifest, "tree")
                .args(["-p", package, "--target", target, "-e", "normal", "--prefix", "none", "--format", "{p}"]),
            "tree",
        )?;
        let metadata = run(
            cargo_for(&cargo, root, manifest, "metadata").args(["--format-version", "1", "--filter-platform", target]),
            "metadata",
        )?;
        Ok(Graph { tree, metadata })
    }

    /// Its crates, their libraries by `table` (the table of the app's `kompoz`).
    pub fn linked(&self, table: &Table) -> Result<Linked, String> {
        Ok(linked_of(&crate::json::parse(&self.metadata)?, &self.tree, table))
    }
}

/// The crates of `cargo tree --prefix none --format {p}`'s lines (`name vX.Y.Z (source)`, ` (*)` after one met
/// again), each with what `cargo metadata`'s packages say of it and its library by `table`.
pub fn linked_of(metadata: &Json, tree: &str, table: &Table) -> Linked {
    let text = |v: &Json, key: &str| v.get(key).as_str().map(str::to_string);
    let packages: BTreeMap<(String, String), &Json> = metadata
        .get("packages")
        .as_array()
        .iter()
        .filter_map(|p| Some(((text(p, "name")?, text(p, "version")?), p)))
        .collect();
    let mut seen = BTreeSet::new();
    let mut crates = Vec::new();
    for line in tree.lines() {
        let mut words = line.split_whitespace();
        let (Some(name), Some(version)) = (words.next(), words.next()) else { continue };
        let version = version.trim_start_matches('v');
        if !seen.insert((name, version)) {
            continue;
        }
        let Some(p) = packages.get(&(name.to_string(), version.to_string())) else { continue };
        let Some(dir) = p.get("manifest_path").as_str().map(Path::new).and_then(Path::parent) else {
            continue;
        };
        let kompoz = p.get("metadata").get("kompoz");
        let web = kompoz.get("web");
        let part = kompoz.get("part").as_str();
        crates.push(LinkedCrate {
            name: name.to_string(),
            version: version.to_string(),
            dir: dir.to_path_buf(),
            library: table
                .library_of(name)
                .map(|l| l.name.clone())
                // (a library the table hasn't: a third-party one, named by its crate; `part` says only what it is)
                .or_else(|| matches!(part, Some("library" | "tool")).then(|| name.to_string())),
            web_module: web.get("module").as_str().map(|m| dir.join(m)),
            web_files: web.get("files").as_array().iter().filter_map(Json::as_str).map(|f| dir.join(f)).collect(),
            android: android_module(p),
            prebuilt: kompoz
                .get("prebuilt")
                .members()
                .iter()
                .map(|(os, names)| (os.clone(), names.strings()))
                .collect(),
            system: kompoz
                .get("system")
                .as_array()
                .iter()
                .map(|s| SystemLibrary {
                    name: s.get("name").as_str().unwrap_or_default().to_string(),
                    platforms: s.get("platforms").strings(),
                    files: s.get("files").strings(),
                    license: s.get("license").as_str().map(String::from),
                    shipped: s.get("shipped").as_str().map(String::from),
                })
                .collect(),
        });
    }
    Linked { crates }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libraries::Mode;

    fn table() -> Table {
        Table::parse(
            "library core - kompoz_runtime kompoz_ui\nlibrary media-control media-control kompoz_media_session\n",
            "libraries.txt",
            Mode::Reader,
        )
        .unwrap()
    }

    const METADATA: &str = r#"{"packages":[
        {"name":"app","version":"0.1.0","manifest_path":"/a/Cargo.toml","metadata":null},
        {"name":"kompoz-runtime","version":"0.4.0","manifest_path":"/k/kompoz-runtime/Cargo.toml",
         "metadata":{"kompoz":{"part":"core"}}},
        {"name":"kompoz-ui","version":"0.4.0","manifest_path":"/k/kompoz-ui/Cargo.toml"},
        {"name":"kompoz-ui","version":"0.3.0","manifest_path":"/old/kompoz-ui/Cargo.toml"},
        {"name":"kompoz-web","version":"0.4.0","manifest_path":"/k/kompoz-web/Cargo.toml",
         "metadata":{"kompoz":{"part":"core"}}},
        {"name":"kompoz-media-session","version":"0.4.0","manifest_path":"/k/kompoz-media-session/Cargo.toml",
         "metadata":{"kompoz":{"part":"library","core":"0.4.0",
                               "web":{"module":"src/web/session.js","files":["src/web/worker.js"]},
                               "prebuilt":{"linux":["gstreamer-core","gstreamer-base"],"windows":["x"]},
                               "system":[{"name":"GStreamer","platforms":["linux"],"files":["libgstreamer-1.0.so.0"],"license":"LGPL-2.1-or-later"},
                                         {"name":"Other","platforms":["windows"],"shipped":"x"}]}}},
        {"name":"kompoz-maps","version":"1.0.0","manifest_path":"/m/Cargo.toml",
         "metadata":{"kompoz":{"part":"library","core":"0.4"}}},
        {"name":"libc","version":"0.2.1","manifest_path":"/r/libc/Cargo.toml"},
        {"name":"unlinked","version":"1.0.0","manifest_path":"/r/unlinked/Cargo.toml"}]}"#;

    const TREE: &str = "app v0.1.0 (/a)\n\
                        kompoz-runtime v0.4.0 (/k/kompoz-runtime)\n\
                        kompoz-ui v0.4.0 (/k/kompoz-ui)\n\
                        kompoz-runtime v0.4.0 (/k/kompoz-runtime) (*)\n\
                        kompoz-web v0.4.0 (/k/kompoz-web)\n\
                        kompoz-media-session v0.4.0 (/k/kompoz-media-session)\n\
                        kompoz-maps v1.0.0\n\
                        libc v0.2.1\n\
                        not-in-metadata v1.0.0\n\
                        \n";

    fn linked() -> Linked {
        Graph { tree: TREE.into(), metadata: METADATA.into() }.linked(&table()).unwrap()
    }

    #[test]
    fn the_trees_crates_each_once_in_its_order() {
        let names: Vec<String> = linked().crates.into_iter().map(|c| c.name).collect();
        let expected =
            ["app", "kompoz-runtime", "kompoz-ui", "kompoz-web", "kompoz-media-session", "kompoz-maps", "libc"];
        assert_eq!(names, expected);
    }

    #[test]
    fn a_crate_is_the_version_the_tree_has() {
        let linked = linked();
        let ui = linked.crates.iter().find(|c| c.name == "kompoz-ui").unwrap();
        assert_eq!((ui.version.as_str(), ui.dir.as_path()), ("0.4.0", Path::new("/k/kompoz-ui")));
    }

    #[test]
    fn a_library_is_the_tables_else_a_third_partys_own_crate() {
        let linked = linked();
        let library = |name: &str| linked.crates.iter().find(|c| c.name == name).unwrap().library.clone();
        assert_eq!(library("kompoz-runtime").as_deref(), Some("core"));
        assert_eq!(library("kompoz-media-session").as_deref(), Some("media-control"));
        // (a third-party library: no table has it, its `part` says it is one)
        assert_eq!(library("kompoz-maps").as_deref(), Some("kompoz-maps"));
        // (a crate of the core the umbrella doesn't have, an app, a registry crate: no library's)
        assert_eq!(library("kompoz-web"), None);
        assert_eq!(library("app"), None);
        assert_eq!(library("libc"), None);
        assert_eq!(linked.libraries(), BTreeSet::from(["core", "kompoz-maps", "media-control"]));
        assert!(linked.has_library("core") && !linked.has_library("media"));
        // (without a table every KompozR library is named by its crate, the core's crates by nothing)
        let bare = linked_of(&crate::json::parse(METADATA).unwrap(), TREE, &Table::default());
        assert_eq!(bare.libraries(), BTreeSet::from(["kompoz-maps", "kompoz-media-session"]));
    }

    #[test]
    fn the_prebuilt_packages_and_system_libraries_are_the_crates_own() {
        let linked = linked();
        assert_eq!(linked.prebuilt("linux"), ["gstreamer-core", "gstreamer-base"]);
        assert_eq!(linked.prebuilt("windows"), ["x"]);
        assert!(linked.prebuilt("macos").is_empty());
        let linux = linked.system_libraries("linux");
        assert_eq!(linux.len(), 1);
        assert_eq!(
            (linux[0].0.name.as_str(), linux[0].0.license.as_deref(), linux[0].1),
            ("GStreamer", Some("LGPL-2.1-or-later"), "media-control")
        );
        assert_eq!(linux[0].0.files, ["libgstreamer-1.0.so.0"]);
        assert_eq!(linked.system_libraries("windows")[0].0.shipped.as_deref(), Some("x"));
    }

    #[test]
    fn a_crates_javascript_is_in_its_folder() {
        let linked = linked();
        let session = linked.crates.iter().find(|c| c.name == "kompoz-media-session").unwrap();
        assert_eq!(session.web_module.as_deref(), Some(Path::new("/k/kompoz-media-session/src/web/session.js")));
        assert_eq!(session.web_files, [PathBuf::from("/k/kompoz-media-session/src/web/worker.js")]);
        assert!(linked.crates.iter().filter(|c| c.name != "kompoz-media-session").all(|c| c.web_module.is_none()));
    }

    #[test]
    fn a_crates_android_module_is_the_gradle_module_it_declares() {
        let root = std::env::temp_dir().join(format!("kompoz-linked-android-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["kompoz-platform/android", "kompoz-camera/android", "kompoz-empty/android"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("kompoz-platform/android/build.gradle.kts"), "").unwrap();
        std::fs::write(root.join("kompoz-camera/android/build.gradle.kts"), "").unwrap();
        let package = |name: &str, android: &str| {
            let manifest = crate::json::quote(&root.join(name).join("Cargo.toml").display().to_string());
            format!(
                r#"{{"name":"{name}","version":"0.4.0","manifest_path":{manifest},"metadata":{{"kompoz":{{"part":"library","android":{android}}}}}}}"#
            )
        };
        let metadata = format!(
            r#"{{"packages":[{},{},{},{}]}}"#,
            package("kompoz-platform", r#"{"module":"android","project":":kompoz"}"#),
            package("kompoz-camera", r#"{"module":"android"}"#),
            // (a folder that isn't a Gradle module; a crate that declares none)
            package("kompoz-empty", r#"{"module":"android"}"#),
            package("kompoz-ui", "null"),
        );
        let tree = "kompoz-ui v0.4.0\nkompoz-camera v0.4.0\nkompoz-empty v0.4.0\nkompoz-platform v0.4.0\n";
        let linked = linked_of(&crate::json::parse(&metadata).unwrap(), tree, &Table::default());
        let modules: Vec<(&str, &AndroidModule)> =
            linked.android_modules().into_iter().map(|c| (c.name.as_str(), c.android.as_ref().unwrap())).collect();
        assert_eq!(modules.len(), 2);
        assert_eq!((modules[0].0, modules[0].1.project.as_str()), ("kompoz-platform", ":kompoz"));
        assert_eq!((modules[1].0, modules[1].1.project.as_str()), ("kompoz-camera", ":kompoz-camera"));
        assert_eq!(modules[1].1.dir, root.join("kompoz-camera/android"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn metadata_that_isnt_json_is_an_error() {
        assert!(Graph { tree: TREE.into(), metadata: "{".into() }.linked(&table()).is_err());
        assert_eq!(linked_of(&Json::Null, TREE, &table()), Linked::default());
    }
}
