//! (stage 20) `cargo xtask publish --list | --dry-run [--verify] | --yes [--from <crate>]`: KompozR's packages on
//! crates.io, in the order their dependencies need (each after every framework package it depends on: normal and
//! build dependencies, any platform's; dev-dependencies are left out of a published manifest).
//!
//! - `--list` prints the order.
//! - `--dry-run` (CI's linux job) checks what would be published, publishing nothing: each package's files
//!   (`cargo package --list`: its API index fragments, its Android module, its web JavaScript, the umbrella's set and
//!   matrix are in it), its description and licence, then every package made into its `.crate` together (`cargo
//!   package --no-verify`, the packages not yet published resolved from each other as Cargo does), each under
//!   crates.io's 10 MiB; with `--verify` each is built from its `.crate` too (`cargo package`'s verification: what
//!   `cargo publish` does first — long, every package built again).
//! - `--yes` publishes (`cargo publish -p …` one by one in the order; a version crates.io already has is passed over,
//!   so a run stopped by crates.io's rate limit for new crates goes on where it stopped, or `--from <crate>`). Only
//!   from a clean tree; only ever run by a maintainer who decided to publish (never by CI or a script).

use crate::versions::{self, Pkg};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// crates.io's largest `.crate` (its default upload limit).
const MAX_CRATE: u64 = 10 * 1024 * 1024;

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let pkgs = versions::packages(root)?;
    let order = order(&pkgs)?;
    match args {
        ["--list"] => {
            for (i, p) in order.iter().enumerate() {
                println!("{:3} {} {}", i + 1, p.name, p.version);
            }
            Ok(())
        }
        ["--dry-run"] => dry_run(root, &order, false),
        ["--dry-run", "--verify"] | ["--verify", "--dry-run"] => dry_run(root, &order, true),
        ["--yes"] => publish(root, &order, None),
        ["--yes", "--from", from] => publish(root, &order, Some(from)),
        _ => Err("usage: cargo xtask publish --list | --dry-run [--verify] | --yes [--from <crate>]".to_string()),
    }
}

/// The framework's published packages in dependency order (alphabetical among those ready together).
pub fn order(pkgs: &[Pkg]) -> Result<Vec<&Pkg>, String> {
    let framework: BTreeMap<&str, &Pkg> = pkgs.iter().filter(|p| p.framework()).map(|p| (p.name.as_str(), p)).collect();
    let mut done: BTreeSet<&str> = BTreeSet::new();
    let mut out = Vec::new();
    while out.len() < framework.len() {
        let ready: Vec<&str> = framework
            .iter()
            .filter(|(n, p)| {
                !done.contains(*n)
                    && p.deps.iter().all(|d| !framework.contains_key(d.as_str()) || done.contains(d.as_str()))
            })
            .map(|(n, _)| *n)
            .collect();
        if ready.is_empty() {
            let left: Vec<&str> = framework.keys().filter(|n| !done.contains(*n)).copied().collect();
            return Err(format!("publish: a dependency cycle among {}", left.join(", ")));
        }
        for n in ready {
            done.insert(n);
            out.push(framework[n]);
        }
    }
    Ok(out)
}

fn cargo() -> Command {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
}

fn dry_run(root: &Path, order: &[&Pkg], verify: bool) -> Result<(), String> {
    let mut problems = Vec::new();
    for p in order {
        let out = cargo()
            .args(["package", "--list", "--allow-dirty", "-p", &p.name])
            .current_dir(root)
            .output()
            .map_err(|e| format!("cargo package: {e}"))?;
        if !out.status.success() {
            problems.push(format!("{}: cargo package --list: {}", p.name, String::from_utf8_lossy(&out.stderr).trim()));
            continue;
        }
        let listed: BTreeSet<String> =
            String::from_utf8_lossy(&out.stdout).lines().map(|l| l.replace('\\', "/")).collect();
        for want in wanted(p) {
            if !listed.contains(&want) {
                problems.push(format!("{}: {want} isn't in its package (its manifest's `include`/`exclude`?)", p.name));
            }
        }
        if p.description.trim().is_empty() || p.license.trim().is_empty() {
            problems.push(format!("{}: crates.io wants a description and a licence", p.name));
        }
    }
    if !problems.is_empty() {
        return Err(format!("publish --dry-run:\n  {}", problems.join("\n  ")));
    }
    println!("publish: {} packages' files are as they must be; making their .crate files", order.len());
    let mut cmd = cargo();
    cmd.args(["package", "--allow-dirty"]).current_dir(root);
    if !verify {
        cmd.arg("--no-verify");
    }
    for p in order {
        cmd.args(["-p", &p.name]);
    }
    if !cmd.status().map_err(|e| format!("cargo package: {e}"))?.success() {
        return Err("publish --dry-run: cargo package failed".to_string());
    }
    let dir = root.join("target/package");
    for p in order {
        let file = dir.join(format!("{}-{}.crate", p.name, p.version));
        match std::fs::metadata(&file) {
            Ok(m) if m.len() > MAX_CRATE => {
                problems.push(format!("{}: its .crate is {} bytes, over crates.io's {MAX_CRATE}", p.name, m.len()))
            }
            Ok(_) => {}
            Err(e) => problems.push(format!("{}: {}: {e}", p.name, file.display())),
        }
    }
    if problems.is_empty() {
        println!(
            "publish --dry-run: {} packages ready, in order (`cargo xtask publish --list`){}; nothing published",
            order.len(),
            if verify { ", each built from its .crate" } else { "" }
        );
        Ok(())
    } else {
        Err(format!("publish --dry-run:\n  {}", problems.join("\n  ")))
    }
}

/// The files a package must have published, relative to its folder: its index fragments, its Android module, its
/// web JavaScript, the umbrella's set and matrix.
fn wanted(p: &Pkg) -> Vec<String> {
    let dir = p.dir();
    let mut out = Vec::new();
    let walk = |sub: &str, out: &mut Vec<String>| {
        let mut stack = vec![dir.join(sub)];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    // (a Gradle build's own output and caches aren't the module's)
                    if !matches!(name.as_str(), "build" | ".gradle" | ".cxx") {
                        stack.push(path);
                    }
                } else if let Ok(rel) = path.strip_prefix(dir) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    };
    walk("kompoz-index", &mut out);
    let android = p.kompoz.get("android");
    if let Some(module) = android.get("module").as_str() {
        walk(module, &mut out);
    }
    let web = p.kompoz.get("web");
    if let Some(m) = web.get("module").as_str() {
        out.push(m.to_string());
    }
    out.extend(web.get("files").strings());
    if p.name == "kompoz" {
        for f in [versions::SET, versions::MATRIX] {
            out.push(f.trim_start_matches("crates/core/kompoz/").to_string());
        }
    }
    out.sort();
    out
}

fn publish(root: &Path, order: &[&Pkg], from: Option<&str>) -> Result<(), String> {
    let status = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("git status: {e}"))?;
    if !String::from_utf8_lossy(&status.stdout).trim().is_empty() {
        return Err("publish: the tree has changes; publish only a commit (a release's tag)".to_string());
    }
    let start = match from {
        Some(f) => order.iter().position(|p| p.name == f).ok_or(format!("publish: no package {f}"))?,
        None => 0,
    };
    for p in &order[start..] {
        println!("publish: {} {}", p.name, p.version);
        let out = cargo()
            .args(["publish", "-p", &p.name])
            .current_dir(root)
            .output()
            .map_err(|e| format!("cargo publish: {e}"))?;
        let err = String::from_utf8_lossy(&out.stderr);
        if out.status.success() {
            continue;
        }
        if err.contains("already exists") {
            println!("publish: {} {} is on crates.io already", p.name, p.version);
            continue;
        }
        return Err(format!(
            "publish: {} failed (go on with `cargo xtask publish --yes --from {}`):\n{}",
            p.name,
            p.name,
            err.trim()
        ));
    }
    println!("publish: done");
    Ok(())
}
