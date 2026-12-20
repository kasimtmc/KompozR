//! (stage 20) The KompozR libraries in an app's build for a target, and their platform parts: what its packages
//! ship. An app ships only what it added — the libraries its Cargo.toml enables (the umbrella's features, or a
//! library's crate depended on directly) — never the others' Android modules, permissions, JavaScript or system
//! packages.
//!
//! The crates are the app's resolved dependency graph for the target: `cargo tree -p <app> --target <target> -e
//! normal` (cargo's own resolution for that one package: its features as its manifest enables them, not unified
//! with the rest of a workspace's, which `cargo metadata`'s resolve is), normal edges only (a build-dependency runs
//! on the build's machine and ships nothing; a dev-dependency isn't built into the app), as the program's licenses
//! are listed (windows_dist.rs). Where each is (a path's folder, a git checkout's, the registry's) and its
//! `[package.metadata.kompoz]` come from `cargo metadata`; which library a crate is part of from the umbrella's
//! table (`crates/kompoz/libraries.txt`).
//!
//! A crate's platform parts:
//! - Android: its Gradle module, `android/` beside its manifest (kompoz-platform's is `:kompoz`, the others' their
//!   crate's name, `:kompoz-camera`), with its manifest's permissions and components — merged into the app's only
//!   when the module is included. The app's Gradle settings find the same list themselves (`./gradlew` alone), by
//!   the same rule ([`ANDROID_PREFIX`]), and write it to `build/kompozr-modules.txt`, which `cargo xtask package
//!   android --check` compares with this one's.
//! - The web: its JavaScript module, `[package.metadata.kompoz.web]` (`module`, `files`).
//! - The desktops: what the libraries ask of the system (package/system.rs, package/linux.rs: GStreamer for media,
//!   WPE WebKit for the WebView, libmpv, polkit, a Flatpak's D-Bus names and devices).

use crate::package::json::{self, Json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The target an Android app's graph is read for (its ABIs' graphs are the same: KompozR's crates choose by OS).
pub(crate) const ANDROID_TARGET: &str = "aarch64-linux-android";
/// The web's.
pub(crate) const WEB_TARGET: &str = "wasm32-unknown-unknown";
/// Which crates' Android modules an app includes (the Gradle settings' rule, said in their comment): a crate of the
/// app's graph whose name starts with `kompoz` and whose folder has `android/build.gradle.kts`.
pub(crate) const ANDROID_PREFIX: &str = "kompoz";
/// The list the app's Gradle settings write (`<project>/build/kompozr-modules.txt`: a crate's name per line).
pub(crate) const GRADLE_LIST: &str = "build/kompozr-modules.txt";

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

/// A KompozR crate's Android module.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AndroidModule {
    /// Its crate's name.
    pub krate: String,
    /// Its Gradle project's path (`:kompoz`, `:kompoz-camera`).
    pub project: String,
    /// Its folder (`<crate>/android`).
    pub dir: PathBuf,
}

/// The crates of an app's build for a target, in the order `cargo tree` meets them (the app first; a crate before
/// those it links), each once.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Linked {
    pub crates: Vec<LinkedCrate>,
}

impl Linked {
    pub fn has(&self, krate: &str) -> bool {
        self.crates.iter().any(|c| c.name == krate)
    }

    /// The KompozR libraries among them (`core`, `media`, `camera`, …).
    pub fn libraries(&self) -> BTreeSet<&str> {
        self.crates.iter().filter_map(|c| c.library.as_deref()).collect()
    }

    pub fn has_library(&self, library: &str) -> bool {
        self.crates.iter().any(|c| c.library.as_deref() == Some(library))
    }

    /// Their Android modules ([`ANDROID_PREFIX`]), by project path.
    pub fn android_modules(&self) -> Vec<AndroidModule> {
        let mut modules: Vec<AndroidModule> = self
            .crates
            .iter()
            .filter(|c| c.name.starts_with(ANDROID_PREFIX) && c.dir.join("android/build.gradle.kts").is_file())
            .map(|c| AndroidModule { krate: c.name.clone(), project: project_of(&c.name), dir: c.dir.join("android") })
            .collect();
        modules.sort_by(|a, b| a.project.cmp(&b.project));
        modules
    }
}

/// A KompozR crate's Gradle project path: kompoz-platform's module is `:kompoz` (the one the libraries' modules
/// compile against), every other its crate's name.
pub(crate) fn project_of(krate: &str) -> String {
    if krate == "kompoz-platform" { ":kompoz".to_string() } else { format!(":{krate}") }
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
        crate::windows_dist::cargo_for(&cargo, root, manifest, "tree")
            .args(["-p", package, "--target", target, "-e", "normal", "--prefix", "none", "--format", "{p}"]),
        "tree",
    )?;
    let metadata = run(
        crate::windows_dist::cargo_for(&cargo, root, manifest, "metadata").args([
            "--format-version",
            "1",
            "--filter-platform",
            target,
        ]),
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

/// The permissions an Android module's manifest asks for (`<uses-permission android:name="…">`).
pub(crate) fn manifest_permissions(manifest: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for element in manifest.split('<').filter(|e| e.starts_with("uses-permission")) {
        if let Some(rest) = element.split("android:name=\"").nth(1)
            && let Some((name, _)) = rest.split_once('"')
        {
            found.insert(name.to_string());
        }
    }
    found
}

/// The permissions of the modules' own manifests (`src/main/AndroidManifest.xml`).
pub(crate) fn module_permissions(modules: &[AndroidModule]) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    for m in modules {
        let manifest = m.dir.join("src/main/AndroidManifest.xml");
        if manifest.is_file() {
            found.extend(manifest_permissions(
                &std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?,
            ));
        }
    }
    Ok(found)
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
                dir.join("Cargo.toml").display()
            )
        };
        let mut packages = vec![package(app, root.join("examples").join(app), "null")];
        let mut tree = format!("{app} v0.3.0 (/w/{app})\n");
        for c in crates {
            let manifest = std::fs::read_to_string(root.join("crates").join(c).join("Cargo.toml")).unwrap();
            let web = if manifest.contains("[package.metadata.kompoz.web]") {
                r#"{"kompoz":{"web":{"module":"src/web/x.js"}}}"#
            } else {
                "null"
            };
            packages.push(package(c, root.join("crates").join(c), web));
            tree.push_str(&format!("{c} v0.3.0 (/w/crates/{c})\n{c} v0.3.0 (/w/crates/{c}) (*)\n"));
        }
        // (a registry crate: no KompozR library's)
        packages.push(r#"{"name":"libc","version":"0.2.1","id":"libc","manifest_path":"/r/libc/Cargo.toml"}"#.into());
        tree.push_str("libc v0.2.1\n");
        let metadata = json::parse(&format!(r#"{{"packages":[{}]}}"#, packages.join(","))).unwrap();
        linked_of(&metadata, &tree, &table())
    }

    const CORE: &[&str] = &["kompoz-runtime", "kompoz-ui", "kompoz-foundation", "kompoz-platform", "kompoz-web"];

    #[test]
    fn a_core_app_gets_the_cores_module_alone() {
        let linked = fixture("counter", CORE);
        assert_eq!(linked.crates.len(), CORE.len() + 2, "each crate once");
        assert_eq!(linked.libraries(), BTreeSet::from(["core"]));
        let modules: Vec<String> = linked.android_modules().into_iter().map(|m| m.project).collect();
        assert_eq!(modules, [":kompoz"]);
        assert!(module_permissions(&linked.android_modules()).unwrap().is_empty());
        assert!(linked.crates.iter().all(|c| c.web_module.is_none()));
    }

    #[test]
    fn an_app_with_the_camera_gets_its_module_and_permission() {
        let crates: Vec<&str> = CORE.iter().copied().chain(["kompoz-camera"]).collect();
        let linked = fixture("snap", &crates);
        assert_eq!(linked.libraries(), BTreeSet::from(["camera", "core"]));
        let modules = linked.android_modules();
        assert_eq!(modules.iter().map(|m| m.project.as_str()).collect::<Vec<_>>(), [":kompoz", ":kompoz-camera"]);
        assert_eq!(module_permissions(&modules).unwrap(), BTreeSet::from(["android.permission.CAMERA".to_string()]));
    }

    #[test]
    fn the_manifests_permissions_are_read() {
        let text = "<manifest>\n  <uses-permission android:name=\"android.permission.CAMERA\" />\n  \
                    <uses-permission-sdk-23 android:name=\"a.B\"/>\n  <uses-feature android:name=\"c.D\"/>\n</manifest>";
        assert_eq!(manifest_permissions(text), BTreeSet::from(["a.B".to_string(), "android.permission.CAMERA".into()]));
    }

    /// The real examples' graphs (`cargo tree`, `cargo metadata`: offline where cargo is): the counter (the core's
    /// crates alone) and the showcase (`full`).
    #[test]
    fn the_examples_get_what_they_added() {
        let root = crate::workspace();
        let counter = linked(&root, None, "counter", ANDROID_TARGET).unwrap();
        assert_eq!(counter.libraries(), BTreeSet::from(["core"]));
        assert_eq!(counter.android_modules().iter().map(|m| m.project.as_str()).collect::<Vec<_>>(), [":kompoz"]);
        let web = linked(&root, None, "counter", WEB_TARGET).unwrap();
        assert!(web.crates.iter().all(|c| c.web_module.is_none()), "{:?}", web.crates);
        // (every library with an Android module: the crates' android/ folders)
        let showcase = linked(&root, None, "showcase", ANDROID_TARGET).unwrap();
        let all: BTreeSet<String> = std::fs::read_dir(root.join("crates"))
            .unwrap()
            .flatten()
            .filter(|e| e.path().join("android/build.gradle.kts").is_file())
            .map(|e| project_of(&e.file_name().to_string_lossy()))
            .collect();
        let modules: BTreeSet<String> = showcase.android_modules().into_iter().map(|m| m.project).collect();
        assert_eq!(modules, all);
        let table = table();
        let every: BTreeSet<&str> =
            table.libraries.iter().map(|l| l.name.as_str()).filter(|l| *l != "test").collect();
        assert!(every.is_subset(&showcase.libraries()), "{:?}", every.difference(&showcase.libraries()));
        let web = linked(&root, None, "showcase", WEB_TARGET).unwrap();
        let modules: BTreeSet<&str> =
            web.crates.iter().filter(|c| c.web_module.is_some()).map(|c| c.name.as_str()).collect();
        let declared: BTreeSet<String> = std::fs::read_dir(root.join("crates"))
            .unwrap()
            .flatten()
            .filter(|e| {
                std::fs::read_to_string(e.path().join("Cargo.toml"))
                    .is_ok_and(|m| m.contains("[package.metadata.kompoz.web]"))
            })
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(modules, declared.iter().map(String::as_str).collect());
    }
}
