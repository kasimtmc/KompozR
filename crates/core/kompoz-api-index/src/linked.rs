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
//! `[package.metadata.kompoz.web]`'s (`module`, `files`: paths in its folder).

use crate::json::Value;
use crate::libraries::Table;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The target the web's graph is read for.
pub const WEB_TARGET: &str = "wasm32-unknown-unknown";
/// The target an Android app's graph is read for (its ABIs' graphs are the same: KompozR's crates choose by OS).
pub const ANDROID_TARGET: &str = "aarch64-linux-android";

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
pub fn linked_of(metadata: &Value, tree: &str, table: &Table) -> Linked {
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let packages: BTreeMap<(String, String), &Value> = metadata
        .get("packages")
        .map_or(&[][..], Value::items)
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
        let Some(dir) = p.get("manifest_path").and_then(Value::as_str).map(Path::new).and_then(Path::parent) else {
            continue;
        };
        let kompoz = p.get("metadata").and_then(|m| m.get("kompoz"));
        let web = kompoz.and_then(|k| k.get("web"));
        let part = kompoz.and_then(|k| k.get("part")).and_then(Value::as_str);
        crates.push(LinkedCrate {
            name: name.to_string(),
            version: version.to_string(),
            dir: dir.to_path_buf(),
            library: table
                .library_of(name)
                .map(|l| l.name.clone())
                // (a library the table hasn't: a third-party one, named by its crate; `part` says only what it is)
                .or_else(|| matches!(part, Some("library" | "tool")).then(|| name.to_string())),
            web_module: web.and_then(|w| w.get("module")).and_then(Value::as_str).map(|m| dir.join(m)),
            web_files: web
                .and_then(|w| w.get("files"))
                .map_or(&[][..], Value::items)
                .iter()
                .filter_map(Value::as_str)
                .map(|f| dir.join(f))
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
                               "web":{"module":"src/web/session.js","files":["src/web/worker.js"]}}}},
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
    fn a_crates_javascript_is_in_its_folder() {
        let linked = linked();
        let session = linked.crates.iter().find(|c| c.name == "kompoz-media-session").unwrap();
        assert_eq!(session.web_module.as_deref(), Some(Path::new("/k/kompoz-media-session/src/web/session.js")));
        assert_eq!(session.web_files, [PathBuf::from("/k/kompoz-media-session/src/web/worker.js")]);
        assert!(linked.crates.iter().filter(|c| c.name != "kompoz-media-session").all(|c| c.web_module.is_none()));
    }

    #[test]
    fn metadata_that_isnt_json_is_an_error() {
        assert!(Graph { tree: TREE.into(), metadata: "{".into() }.linked(&table()).is_err());
        assert_eq!(linked_of(&Value::Null, TREE, &table()), Linked::default());
    }
}
