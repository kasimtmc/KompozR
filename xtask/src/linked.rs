//! (stage 20) The KompozR libraries in an app's build for the web, and their JavaScript: what `cargo xtask web test`
//! and the web checks put beside the page (the kompoz tool's linked.rs is the whole of it: the Android modules and
//! the desktops' system packages too).
//!
//! The crates are the app's resolved dependency graph for the target: `cargo tree -p <app> --target <target> -e
//! normal` (cargo's own resolution for that one package: its features as its manifest enables them, not unified
//! with the rest of a workspace's, which `cargo metadata`'s resolve is), normal edges only. Where each is and its
//! `[package.metadata.kompoz]` come from `cargo metadata`; which library a crate is part of from the umbrella's
//! table (`crates/core/kompoz/libraries.txt`). A crate's JavaScript is `[package.metadata.kompoz.web]`'s (`module`,
//! `files`).

use crate::json::{self, Json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The web's.
pub(crate) const WEB_TARGET: &str = "wasm32-unknown-unknown";
/// A crate of the app's build.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LinkedCrate {
    /// Its package's name (`kompoz-media`).
    pub name: String,
    /// Its folder (its manifest's).
    pub dir: PathBuf,
    /// The KompozR library it is part of (the umbrella's table; `core` for the core's crates), if it is one's.
    pub library: Option<String>,
    /// Its JavaScript on the web (`[package.metadata.kompoz.web]`'s `module`, `files`), in its folder.
    pub web_module: Option<PathBuf>,
    pub web_files: Vec<PathBuf>,
}

/// The crates of an app's build for a target, in the order `cargo tree` meets them (the app first; a crate before
/// those it links), each once.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Linked {
    pub crates: Vec<LinkedCrate>,
}

/// Cargo's `subcommand` for the workspace at `root`, or for the crate of `manifest` (run in its folder).
fn cargo_for(cargo: &std::ffi::OsStr, root: &Path, manifest: Option<&Path>, subcommand: &str) -> Command {
    let mut command = Command::new(cargo);
    command.current_dir(manifest.and_then(Path::parent).unwrap_or(root)).arg(subcommand);
    if let Some(manifest) = manifest {
        command.arg("--manifest-path").arg(manifest);
    }
    command
}

/// The app's crates for `target`: `cargo tree` and `cargo metadata` run for the package (`manifest`: an app outside
/// KompozR's workspace; else `package` of the workspace at `root`), the libraries from `root`'s table. (Not
/// `--offline` here: cargo's own offline setting holds, as for every task's cargo.)
pub(crate) fn linked(root: &Path, manifest: Option<&Path>, package: &str, target: &str) -> Result<Linked, String> {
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
    let table = crate::libraries::Table::parse(
        &std::fs::read_to_string(root.join(crate::libraries::TABLE))
            .map_err(|e| format!("{}: {e}", crate::libraries::TABLE))?,
    )?;
    Ok(linked_of(&json::parse(&metadata)?, &tree, &table))
}

/// [`linked`] of `cargo tree --prefix none --format {p}`'s lines (`name vX.Y.Z (source)`, ` (*)` after one met
/// again) and `cargo metadata`'s packages.
pub(crate) fn linked_of(metadata: &Json, tree: &str, table: &crate::libraries::Table) -> Linked {
    let packages: BTreeMap<(&str, &str), &Json> = metadata
        .get("packages")
        .as_array()
        .iter()
        .filter_map(|p| Some(((p.get("name").as_str()?, p.get("version").as_str()?), p)))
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
        let Some(p) = packages.get(&(name, version)) else { continue };
        let Some(dir) = p.get("manifest_path").as_str().map(Path::new).and_then(Path::parent) else { continue };
        let web = p.get("metadata").get("kompoz").get("web");
        crates.push(LinkedCrate {
            name: name.to_string(),
            dir: dir.to_path_buf(),
            library: table.library_of(&name.replace('-', "_")).map(|l| l.name.clone()),
            web_module: web.get("module").as_str().map(|m| dir.join(m)),
            web_files: web.get("files").strings().iter().map(|f| dir.join(f)).collect(),
        });
    }
    Linked { crates }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> crate::libraries::Table {
        let root = crate::workspace();
        crate::libraries::Table::parse(&std::fs::read_to_string(root.join(crate::libraries::TABLE)).unwrap()).unwrap()
    }

    /// A graph of KompozR's own crates (their real folders), as `cargo tree` and `cargo metadata` say it.
    fn fixture(app: &str, crates: &[&str]) -> Linked {
        let root = crate::workspace();
        let package = |name: &str, dir: PathBuf, web: &str| {
            format!(
                r#"{{"name":"{name}","version":"0.3.0","id":"{name}","manifest_path":"{}","metadata":{web}}}"#,
                // (JSON's string: a Windows path's backslashes escaped)
                dir.join("Cargo.toml").display().to_string().replace('\\', "\\\\")
            )
        };
        let mut packages = vec![package(app, root.join("examples").join(app), "null")];
        let mut tree = format!("{app} v0.3.0 (/w/{app})\n");
        for c in crates {
            let rel = crate::crate_dir(&root, c).unwrap();
            let manifest = std::fs::read_to_string(root.join(&rel).join("Cargo.toml")).unwrap();
            let web = if manifest.contains("[package.metadata.kompoz.web]") {
                r#"{"kompoz":{"web":{"module":"src/web/x.js"}}}"#
            } else {
                "null"
            };
            packages.push(package(c, root.join(&rel), web));
            tree.push_str(&format!("{c} v0.3.0 (/w/{rel})\n{c} v0.3.0 (/w/{rel}) (*)\n"));
        }
        // (a registry crate: no KompozR library's)
        packages.push(r#"{"name":"libc","version":"0.2.1","id":"libc","manifest_path":"/r/libc/Cargo.toml"}"#.into());
        tree.push_str("libc v0.2.1\n");
        let metadata = json::parse(&format!(r#"{{"packages":[{}]}}"#, packages.join(","))).unwrap();
        linked_of(&metadata, &tree, &table())
    }

    const CORE: &[&str] = &["kompoz-runtime", "kompoz-ui", "kompoz-foundation", "kompoz-platform", "kompoz-web"];

    #[test]
    fn a_core_app_has_no_libraries_javascript() {
        let linked = fixture("counter", CORE);
        assert_eq!(linked.crates.len(), CORE.len() + 2, "each crate once");
        assert!(linked.crates.iter().filter(|c| c.library.is_some()).all(|c| c.library.as_deref() == Some("core")));
        assert!(linked.crates.iter().all(|c| c.web_module.is_none()));
    }

    /// The real examples' graphs for the web (`cargo tree`, `cargo metadata`: offline where cargo is): the counter
    /// (the core's crates alone) and the showcase (`full`: every library's JavaScript).
    #[test]
    fn the_examples_get_what_they_added() {
        let root = crate::workspace();
        let web = linked(&root, None, "counter", WEB_TARGET).unwrap();
        assert!(web.crates.iter().all(|c| c.web_module.is_none()), "{:?}", web.crates);
        let web = linked(&root, None, "showcase", WEB_TARGET).unwrap();
        let modules: BTreeSet<&str> =
            web.crates.iter().filter(|c| c.web_module.is_some()).map(|c| c.name.as_str()).collect();
        let declared: BTreeSet<String> = crate::crate_dirs(&root)
            .unwrap()
            .into_iter()
            .filter(|d| {
                std::fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|m| m.contains("[package.metadata.kompoz.web]"))
            })
            .map(|d| d.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(modules, declared.iter().map(String::as_str).collect());
    }
}
