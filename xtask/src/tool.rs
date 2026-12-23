//! (stage 20) The app-facing commands are the `kompoz` tool's (its own repository, kompoz-tool): `cargo xtask new |
//! package | windows-dist | dev | check | preview | web build|serve` run it on this workspace's apps, as KompozR's CI
//! and release run them, so there is one implementation of each (the tool's), and the framework's own harnesses (web
//! test, media and WebView checks, the Android device checks, web-gpu-test) keep theirs.
//!
//! The tool, the first found:
//! - `KOMPOZ_TOOL`: its program's path;
//! - `kompoz` on PATH (`cargo install` puts it in cargo's bin folder): CI's, installed by `cargo xtask tool install`
//!   at the revision [`PIN`] names;
//! - its source checkout, `KOMPOZ_TOOL_SOURCE` or `kompoz-tool` beside KompozR's main checkout, run with `cargo run`
//!   (a developer working on both).
//!
//! What xtask's commands meant in this workspace is kept: `package` and `web build|serve` without an app are the
//! showcase's (the tool's default is the current folder's crate), `web build|serve <app>` names a package as `-p`
//! does, `new` takes KompozR from this checkout by path unless told otherwise.
//!
//! `cargo xtask tool install` installs the pinned tool (`cargo install --locked --git … --rev …`); `cargo xtask tool
//! test [cargo test's arguments]` runs the tool's own tests at the pinned revision on this checkout (`KOMPOZR_SOURCE`):
//! CI's `KOMPOZ_NEW_APP_TEST=1 cargo xtask tool test -p kompoz-tool --test new_app` makes, builds, runs and packages
//! new apps with it, as `cargo test -p xtask --test new_app` did before the move.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The file pinning the tool's repository and revision.
pub(crate) const PIN: &str = "xtask/kompoz-tool.toml";

/// The pin's repository and revision.
pub(crate) fn pin(root: &Path) -> Result<(String, String), String> {
    let text = std::fs::read_to_string(root.join(PIN)).map_err(|e| format!("{PIN}: {e}"))?;
    let value = |key: &str| {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().trim_matches('"').to_string())
            .ok_or_else(|| format!("{PIN}: no `{key}`"))
    };
    Ok((value("repository")?, value("rev")?))
}

/// A program on PATH (or in cargo's bin folder).
fn on_path(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let cargo_bin = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| Path::new(&h).join(".cargo"))
        })
        .map(|c| c.join("bin"));
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .chain(cargo_bin)
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
}

/// KompozR's main checkout (a worktree's is the one its `.git` file points into), where the tool's source may be
/// beside.
fn main_checkout(root: &Path) -> PathBuf {
    let git = root.join(".git");
    std::fs::read_to_string(&git)
        .ok()
        .and_then(|t| t.trim().strip_prefix("gitdir:").map(|d| PathBuf::from(d.trim())))
        // (`<main>/.git/worktrees/<name>`)
        .and_then(|d| d.ancestors().nth(3).map(Path::to_path_buf))
        .unwrap_or_else(|| root.to_path_buf())
}

/// The tool's command, the first found (the module's documentation).
pub(crate) fn command(root: &Path) -> Result<Command, String> {
    if let Some(program) = std::env::var_os("KOMPOZ_TOOL").filter(|v| !v.is_empty()) {
        return Ok(Command::new(program));
    }
    if let Some(program) = on_path("kompoz") {
        return Ok(Command::new(program));
    }
    let source = std::env::var_os("KOMPOZ_TOOL_SOURCE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| main_checkout(root).with_file_name("kompoz-tool"));
    if source.join("crates/kompoz-tool/Cargo.toml").is_file() {
        let mut c = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        c.args(["run", "--quiet", "-p", "kompoz-tool", "--bin", "kompoz", "--manifest-path"])
            .arg(source.join("Cargo.toml"))
            .arg("--");
        return Ok(c);
    }
    let (repository, rev) = pin(root).unwrap_or_default();
    Err(format!(
        "no kompoz tool: `cargo xtask tool install` installs the pinned one (cargo install --locked --git {repository} \
         --rev {rev} kompoz-tool), or KOMPOZ_TOOL names its program, or KOMPOZ_TOOL_SOURCE its checkout"
    ))
}

/// The arguments as the tool takes them for xtask's `command` (the module's documentation).
pub(crate) fn arguments(root: &Path, command: &str, args: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = vec![command.to_string()];
    let names_app = |args: &[&str]| args.iter().any(|a| ["-p", "--package", "--manifest-path"].contains(a));
    match command {
        "package" => {
            out.extend(args.iter().map(|a| a.to_string()));
            if !names_app(args) {
                out.extend(["-p".to_string(), "showcase".to_string()]);
            }
        }
        "web" => {
            // (`web build|serve <app>[:<binary>]`: the app as `-p`)
            let mut it = args.iter();
            if let Some(verb) = it.next() {
                out.push(verb.to_string());
            }
            let mut named = names_app(args);
            let mut rest = it.peekable();
            while let Some(a) = rest.next() {
                if a.starts_with('-') {
                    out.push(a.to_string());
                    if *a == "--port"
                        && let Some(v) = rest.next()
                    {
                        out.push(v.to_string());
                    }
                } else if !named {
                    out.extend(["-p".to_string(), a.to_string()]);
                    named = true;
                } else {
                    out.push(a.to_string());
                }
            }
            if !named {
                out.extend(["-p".to_string(), "showcase".to_string()]);
            }
        }
        "new" => {
            out.extend(args.iter().map(|a| a.to_string()));
            if !args.iter().any(|a| ["--framework", "--git", "--help", "-h"].contains(a)) {
                out.extend(["--framework".to_string(), format!("path:{}", root.display())]);
            }
        }
        _ => out.extend(args.iter().map(|a| a.to_string())),
    }
    out
}

/// xtask's `command` run by the tool, in the workspace (this checkout its KompozR: `KOMPOZR_SOURCE`).
pub(crate) fn run(root: &Path, command: &str, args: &[&str]) -> Result<(), String> {
    run_with(root, command, args, &[])
}

/// [`run`] with these environment variables set for the tool.
pub(crate) fn run_with(
    root: &Path,
    command: &str,
    args: &[&str],
    vars: &[(&str, &std::ffi::OsStr)],
) -> Result<(), String> {
    let mut c = self::command(root)?;
    c.envs(vars.iter().copied());
    // (`new` is run in the caller's folder: its `--path` is relative to it, as `cargo xtask new` took it)
    let cwd = if command == "new" { std::env::current_dir().map_err(|e| e.to_string())? } else { root.to_path_buf() };
    let status = c
        .current_dir(cwd)
        .env("KOMPOZR_SOURCE", root)
        .args(arguments(root, command, args))
        .status()
        .map_err(|e| format!("kompoz: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("kompoz {command}: {status}")) }
}

/// `cargo xtask tool install | test …`.
pub(crate) fn tool(root: &Path, args: &[&str]) -> Result<(), String> {
    let (repository, rev) = pin(root)?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    match args {
        ["install"] => {
            let status = Command::new(&cargo)
                .args(["install", "--locked", "--git", &repository, "--rev", &rev, "kompoz-tool"])
                .status()
                .map_err(|e| format!("cargo install: {e}"))?;
            if status.success() { Ok(()) } else { Err(format!("cargo install kompoz-tool: {status}")) }
        }
        ["test", rest @ ..] => {
            // (the tool's source at the pin, fetched into the target directory)
            let source = root.join("target/kompoz-tool-source");
            // (git told its repository and work tree outright: a `.git` a cache restored only in part must never
            // make git walk up to this checkout's own repository and check the tool out over it)
            let git_dir = source.join(".git");
            let git = |args: &[&str]| -> Result<(), String> {
                let status = Command::new("git")
                    .current_dir(&source)
                    .arg("--git-dir")
                    .arg(&git_dir)
                    .arg("--work-tree")
                    .arg(&source)
                    .args(args)
                    .status()
                    .map_err(|e| format!("git: {e}"))?;
                if status.success() { Ok(()) } else { Err(format!("git {}: {status}", args.join(" "))) }
            };
            std::fs::create_dir_all(&source).map_err(|e| format!("{}: {e}", source.display()))?;
            if !git_dir.join("HEAD").is_file() {
                if git_dir.exists() {
                    std::fs::remove_dir_all(&git_dir).map_err(|e| format!("{}: {e}", git_dir.display()))?;
                }
                git(&["init", "-q"])?;
            }
            git(&["fetch", "-q", "--depth", "1", &repository, &rev])?;
            git(&["checkout", "-q", "--force", "FETCH_HEAD"])?;
            let status = Command::new(&cargo)
                .current_dir(&source)
                .env("KOMPOZR_SOURCE", root)
                .args(["test", "--locked"])
                .args(rest)
                .status()
                .map_err(|e| format!("cargo test: {e}"))?;
            if status.success() { Ok(()) } else { Err(format!("the kompoz tool's tests: {status}")) }
        }
        _ => Err("usage: cargo xtask tool install | cargo xtask tool test [cargo test's arguments]".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xtasks_meaning_is_kept() {
        let root = Path::new("/k");
        assert_eq!(
            arguments(root, "package", &["linux", "--check"]),
            ["package", "linux", "--check", "-p", "showcase"]
        );
        assert_eq!(arguments(root, "package", &["web", "-p", "counter"]), ["package", "web", "-p", "counter"]);
        assert_eq!(
            arguments(root, "web", &["serve", "showcase", "--port", "8799"]),
            ["web", "serve", "-p", "showcase", "--port", "8799"]
        );
        assert_eq!(arguments(root, "web", &["build", "--release"]), ["web", "build", "--release", "-p", "showcase"]);
        assert_eq!(arguments(root, "new", &["my-app"]), ["new", "my-app", "--framework", "path:/k"]);
        assert_eq!(arguments(root, "new", &["my-app", "--git"]), ["new", "my-app", "--git"]);
        assert_eq!(arguments(root, "dev", &["-p", "counter"]), ["dev", "-p", "counter"]);
    }

    #[test]
    fn the_pin_is_read() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let (repository, rev) = pin(&root).unwrap();
        assert!(repository.starts_with("https://"), "{repository}");
        assert!(rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()), "{rev}");
    }
}
