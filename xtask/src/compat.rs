//! (stage 20) `cargo xtask compat [--list] [--all]`: the compatibility matrix's pairs built — each (library or tool
//! version, core version) pair its declaration admits (`versions::cells`), as `crates/core/kompoz/compat-matrix.txt`
//! lists them.
//!
//! A pair of the workspace's own library with the workspace's core is what the linux job's clippy and tests build
//! (`--all` builds them here too, `cargo check --all-targets` of each); the pairs crossed with a release (a `v*` tag
//! whose tree has a set, `git fetch --tags` first) are built in a tree of their own: the core's side's tree (the
//! workspace's commit or the tag's, a git worktree under `target/compat/`) with the other side's `crates/libs` and
//! `editors/kompoz-lsp` put in its place, then `cargo check --all-targets` of the pairs' packages there. A pair that
//! fails is said with what to do (its `core` narrowed, or it fixed), and fails the task: CI's linux job runs it, so
//! every pair on `main` was built.

use crate::versions::{self, Cell};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let mut list = false;
    let mut all = false;
    for a in args {
        match *a {
            "--list" => list = true,
            "--all" => all = true,
            other => return Err(format!("compat: unknown argument {other} (--list, --all)")),
        }
    }
    let pkgs = versions::packages(root)?;
    let core =
        pkgs.iter().find(|p| p.name == "kompoz-runtime").map(|p| p.version.clone()).ok_or("no kompoz-runtime")?;
    let head = versions::set_of(root, &pkgs, &core)?;
    let releases = versions::release_sets(root);
    let cells = versions::cells(&head, &releases);
    // (the trees: (the libraries' side, the core's side), `None` the workspace)
    let mut trees: BTreeMap<(Option<String>, Option<String>), Vec<Cell>> = BTreeMap::new();
    for c in cells {
        trees.entry((c.libs.clone(), c.core.clone())).or_default().push(c);
    }
    println!(
        "compat: core {core}, {} release(s) with a set{}",
        releases.len(),
        if releases.is_empty() { "" } else { ":" }
    );
    for (tag, set) in &releases {
        println!("  {tag}: core {}", set.core.as_ref().map(|v| v.to_string()).unwrap_or_default());
    }
    if list {
        for ((libs, core_side), cells) in &trees {
            println!("{} with the core of {}:", side(libs), side(core_side));
            for c in cells {
                println!("  {} {} × core {}", c.krate, c.version, c.core_version);
            }
        }
        return Ok(());
    }
    let mut failed = Vec::new();
    for ((libs, core_side), cells) in &trees {
        if libs.is_none() && core_side.is_none() {
            if !all {
                println!(
                    "compat: {} pairs of the workspace's packages with its core: the linux job's clippy and tests build \
                     them (--all builds them here)",
                    cells.len()
                );
                continue;
            }
            failed.extend(build(root, root, cells)?);
            continue;
        }
        let dir = tree(root, libs.as_deref(), core_side.as_deref())?;
        let result = build(root, &dir, cells);
        let _ = remove_worktrees(root);
        failed.extend(result?);
    }
    if failed.is_empty() {
        println!("compat: every pair built");
        Ok(())
    } else {
        Err(format!(
            "compat: these pairs fail — narrow the package's `core` in its [package.metadata.kompoz] (then `cargo \
             xtask versions`) or fix it:\n  {}",
            failed.join("\n  ")
        ))
    }
}

fn side(r: &Option<String>) -> String {
    r.clone().unwrap_or_else(|| "the workspace".to_string())
}

/// `cargo check --all-targets` of the cells' packages in `dir` (one run; where it fails, each one alone to say
/// which): the failing ones.
fn build(root: &Path, dir: &Path, cells: &[Cell]) -> Result<Vec<String>, String> {
    let target = root.join("target/compat-target");
    let check = |packages: &[&Cell]| -> Result<bool, String> {
        let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
        cmd.args(["check", "--all-targets"]).current_dir(dir).env("CARGO_TARGET_DIR", &target);
        for c in packages {
            cmd.args(["-p", &format!("{}@{}", c.krate, c.version)]);
        }
        Ok(cmd.status().map_err(|e| format!("cargo: {e}"))?.success())
    };
    println!("compat: {} pair(s) in {}", cells.len(), dir.display());
    if check(&cells.iter().collect::<Vec<_>>())? {
        return Ok(Vec::new());
    }
    let mut failed = Vec::new();
    for c in cells {
        if !check(&[c])? {
            failed.push(format!("{} {} with core {}", c.krate, c.version, c.core_version));
        }
    }
    Ok(failed)
}

/// The tree of a cross pair: the core's side's (a worktree of the tag, or of the workspace's commit) with the
/// libraries' side's `crates/libs` and `editors/kompoz-lsp`.
fn tree(root: &Path, libs: Option<&str>, core: Option<&str>) -> Result<PathBuf, String> {
    let base = root.join("target/compat");
    fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
    let core_dir = worktree(root, &base.join("core"), core.unwrap_or("HEAD"))?;
    let libs_dir = worktree(root, &base.join("libs"), libs.unwrap_or("HEAD"))?;
    for part in ["crates/libs", "editors/kompoz-lsp"] {
        let to = core_dir.join(part);
        if to.exists() {
            fs::remove_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        }
        copy_tree(&libs_dir.join(part), &to)?;
    }
    Ok(core_dir)
}

/// A detached worktree of `rev` at `dir` (one there before removed).
fn worktree(root: &Path, dir: &Path, rev: &str) -> Result<PathBuf, String> {
    if dir.exists() {
        let _ = git(root, &["worktree", "remove", "--force", &dir.to_string_lossy()]);
        let _ = fs::remove_dir_all(dir);
    }
    git(root, &["worktree", "add", "--detach", &dir.to_string_lossy(), rev])?;
    Ok(dir.to_path_buf())
}

fn remove_worktrees(root: &Path) -> Result<(), String> {
    for name in ["core", "libs"] {
        let dir = root.join("target/compat").join(name);
        if dir.exists() {
            git(root, &["worktree", "remove", "--force", &dir.to_string_lossy()])?;
        }
    }
    git(root, &["worktree", "prune"])
}

fn git(root: &Path, args: &[&str]) -> Result<(), String> {
    let status = Command::new("git").args(args).current_dir(root).status().map_err(|e| format!("git: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("git {} failed", args.join(" "))) }
}

/// `from` copied to `to`, a folder with everything in it (the packaging's helper, which moved to the kompoz tool).
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    if from.is_dir() {
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let entries = std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
        for entry in entries.flatten() {
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::copy(from, to).map(|_| ()).map_err(|e| format!("{} → {}: {e}", from.display(), to.display()))
    }
}
