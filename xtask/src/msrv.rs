//! (stage 20) `cargo xtask msrv [--check]`: KompozR's minimum Rust version (MSRV), the workspace's
//! `[workspace.package] rust-version`, held to what decides it.
//!
//! - Every workspace package inherits it (`rust-version.workspace = true`): one MSRV for the framework.
//! - No dependency the workspace resolves (every target's: `cargo metadata` without a platform filter) asks for a
//!   newer Rust than it (its own `rust-version`): the dependency with the newest is the floor, and the task says
//!   which it is.
//! - CI's msrv job builds the workspace with that very version (`MSRV` in .github/workflows/ci.yml): the language
//!   features and standard library APIs our own code uses (clippy's `incompatible_msrv`, which every clippy run
//!   checks against `rust-version`, sees the library's; only a build with that compiler sees the language's).
//! - The docs say it: the guide's getting started (both languages), CONTRIBUTING (both), the READMEs.
//!
//! Raising it is a minor release's change (0.x: a minor one), never a patch's (CONTRIBUTING, "The stable API").

use crate::json::{self, Json};
use std::fs;
use std::path::Path;
use std::process::Command;

/// The files that say the MSRV (as `Rust <version>`).
const DOCS: &[&str] = &[
    "docs/guide/en/01-getting-started.md",
    "docs/guide/tr/01-getting-started.md",
    "CONTRIBUTING.md",
    "CONTRIBUTING.tr.md",
    "README.md",
    "README.tr.md",
];
const CI: &str = ".github/workflows/ci.yml";

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let check = match args {
        [] => false,
        ["--check"] => true,
        _ => return Err("msrv: [--check]".into()),
    };
    let manifest = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| format!("Cargo.toml: {e}"))?;
    let msrv = workspace_rust_version(&manifest).ok_or("Cargo.toml: no [workspace.package] rust-version")?;
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--offline", "--locked"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let meta = json::parse(&String::from_utf8_lossy(&out.stdout))?;
    let members: Vec<&str> = meta.get("workspace_members").as_array().iter().filter_map(Json::as_str).collect();
    let mut problems = Vec::new();
    let mut floor: Option<((u64, u64, u64), String)> = None;
    for p in meta.get("packages").as_array() {
        let name = p.get("name").as_str().unwrap_or_default();
        let version = p.get("version").as_str().unwrap_or_default();
        let declared = p.get("rust_version").as_str();
        if members.contains(&p.get("id").as_str().unwrap_or_default()) {
            if declared != Some(msrv.as_str()) {
                problems.push(format!(
                    "{name}: rust-version {} isn't the workspace's {msrv}: `rust-version.workspace = true`",
                    declared.unwrap_or("(none)")
                ));
            }
            continue;
        }
        if let Some(d) = declared {
            let v = triple(d);
            if floor.as_ref().is_none_or(|(f, _)| v > *f) {
                floor = Some((v, format!("{name} {version} (rust-version {d})")));
            }
        }
    }
    let ours = triple(&msrv);
    match &floor {
        Some((v, who)) if *v > ours => {
            problems.push(format!(
                "{who} needs a newer Rust than the workspace's {msrv}: raise rust-version, or keep the older dependency"
            ));
        }
        Some((_, who)) => println!("msrv: Rust {msrv}; the newest any dependency needs: {who}"),
        None => println!("msrv: Rust {msrv}; no dependency declares one"),
    }
    let ci = fs::read_to_string(root.join(CI)).map_err(|e| format!("{CI}: {e}"))?;
    if !ci.lines().any(|l| l.trim() == format!("MSRV: \"{msrv}\"")) {
        problems.push(format!("{CI}: the msrv job's `MSRV: \"{msrv}\"` isn't there"));
    }
    for doc in DOCS {
        let text = fs::read_to_string(root.join(doc)).map_err(|e| format!("{doc}: {e}"))?;
        if !text.contains(&format!("Rust {msrv}")) {
            problems.push(format!("{doc}: doesn't say `Rust {msrv}` (the MSRV)"));
        }
    }
    if problems.is_empty() {
        if check {
            println!(
                "msrv: every package inherits Rust {msrv}, no dependency needs a newer one, CI and the docs say it"
            );
        }
        Ok(())
    } else {
        Err(format!("msrv:\n  {}", problems.join("\n  ")))
    }
}

/// `rust-version = "…"` of the root manifest's `[workspace.package]`.
fn workspace_rust_version(manifest: &str) -> Option<String> {
    let mut inside = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[workspace.package]";
            continue;
        }
        if inside
            && let Some(v) = line.strip_prefix("rust-version")
            && let Some(v) = v.trim_start().strip_prefix('=')
        {
            return Some(v.trim().trim_matches('"').to_string());
        }
    }
    None
}

fn triple(v: &str) -> (u64, u64, u64) {
    let mut it = v.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_version_is_read() {
        let m = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.3.0\"\nrust-version = \"1.95\"\n";
        assert_eq!(workspace_rust_version(m).as_deref(), Some("1.95"));
        assert_eq!(workspace_rust_version("[package]\nrust-version = \"1.80\"\n"), None);
        assert!(triple("1.95") > triple("1.88.0"));
    }
}
