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
//! `cargo xtask tool install [--from <checkout>] [--offline]` installs the pinned tool (`cargo install --locked --git …
//! --rev …`); `cargo xtask tool test [--from <checkout>] [cargo test's arguments]` runs the tool's own tests at the
//! pinned revision on this checkout (`KOMPOZR_SOURCE`): CI's `KOMPOZ_NEW_APP_TEST=1 cargo xtask tool test -p
//! kompoz-tool --test new_app` makes, builds, runs and packages new apps with it, as `cargo test -p xtask --test
//! new_app` did before the move.
//!
//! Without a network both take the pinned revision from a local clone of the tool's repository instead (`Source`):
//! `--from <checkout>`, or when offline (`--offline`, or cargo's `CARGO_NET_OFFLINE=true`) the tool's source checkout
//! as above (`KOMPOZ_TOOL_SOURCE`, else `kompoz-tool` beside KompozR's main checkout). The revision is fetched from it
//! into `target/kompoz-tool-source` (its working tree, branch and uncommitted changes left alone) and installed or
//! tested from there; the crates the tool depends on must then be in cargo's cache. Offline with no such clone, or
//! one without the revision, is an error saying so; online without `--from` nothing changes.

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

/// The tool's source checkout: `KOMPOZ_TOOL_SOURCE`, else `kompoz-tool` beside KompozR's main checkout.
fn source_checkout(root: &Path) -> PathBuf {
    std::env::var_os("KOMPOZ_TOOL_SOURCE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| main_checkout(root).with_file_name("kompoz-tool"))
}

/// The tool's command, the first found (the module's documentation).
pub(crate) fn command(root: &Path) -> Result<Command, String> {
    if let Some(program) = std::env::var_os("KOMPOZ_TOOL").filter(|v| !v.is_empty()) {
        return Ok(Command::new(program));
    }
    if let Some(program) = on_path("kompoz") {
        return Ok(Command::new(program));
    }
    let source = source_checkout(root);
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
    let mut c = self::command(root)?;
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

/// Where `tool install | test` take the pinned revision from.
#[derive(Debug, PartialEq)]
enum Source {
    /// The pin's repository, over the network (the default).
    Repository,
    /// A local clone of the tool's repository holding the revision.
    Local(PathBuf),
}

/// `--from <checkout>` and `--offline` taken out of `args` (only before the first other argument, so that cargo
/// test's own are passed on as given); the checkout, whether offline was asked for, and the rest.
fn options<'a>(args: &[&'a str]) -> Result<(Option<PathBuf>, bool, Vec<&'a str>), String> {
    let (mut from, mut offline) = (None, false);
    let mut it = args.iter().copied().peekable();
    while let Some(&a) = it.peek() {
        if a == "--from" {
            it.next();
            let path = it.next().filter(|p| !p.is_empty()).ok_or("--from needs the tool's checkout")?;
            from = Some(PathBuf::from(path));
        } else if let Some(path) = a.strip_prefix("--from=") {
            it.next();
            if path.is_empty() {
                return Err("--from needs the tool's checkout".into());
            }
            from = Some(PathBuf::from(path));
        } else if a == "--offline" {
            it.next();
            offline = true;
        } else {
            break;
        }
    }
    Ok((from, offline, it.collect()))
}

/// Whether cargo is told to stay offline (`CARGO_NET_OFFLINE`, as cargo reads it).
fn offline_env() -> bool {
    std::env::var("CARGO_NET_OFFLINE").is_ok_and(|v| v.trim() == "true")
}

/// The source of the pinned revision (the module's documentation): `--from`'s, else offline the tool's source
/// checkout (`checkout`) if it is a Git repository, else the pin's repository online.
fn source(from: Option<PathBuf>, offline: bool, checkout: PathBuf, rev: &str) -> Result<Source, String> {
    if let Some(from) = from {
        return Ok(Source::Local(from));
    }
    if !offline {
        return Ok(Source::Repository);
    }
    if checkout.join(".git").exists() {
        return Ok(Source::Local(checkout));
    }
    Err(format!(
        "offline, the kompoz tool's revision {rev} can't be fetched from its repository: give a local clone of the \
         tool's repository that has it, `--from <checkout>` or KOMPOZ_TOOL_SOURCE (there is none at {})",
        checkout.display()
    ))
}

/// The pinned revision fetched into `dest` (its own Git repository, checked out at the revision) from `source`, over
/// the network (`--depth 1`) or from a local clone, without touching that clone's working tree.
fn fetch(source: &Source, repository: &str, rev: &str, dest: &Path) -> Result<(), String> {
    // (git told its repository and work tree outright: a `.git` a cache restored only in part must never make git
    // walk up to this checkout's own repository and check the tool out over it)
    let git_dir = dest.join(".git");
    let git = |args: &[&str]| -> Result<(), String> {
        let status = Command::new("git")
            .current_dir(dest)
            .arg("--git-dir")
            .arg(&git_dir)
            .arg("--work-tree")
            .arg(dest)
            .args(args)
            .status()
            .map_err(|e| format!("git: {e}"))?;
        if status.success() { Ok(()) } else { Err(format!("git {}: {status}", args.join(" "))) }
    };
    if let Source::Local(clone) = source {
        // (the clone's own git, so that a worktree's `.git` file works; `^{commit}` refuses a tag's or a tree's name)
        let has = Command::new("git")
            .arg("-C")
            .arg(clone)
            .args(["rev-parse", "--quiet", "--verify", &format!("{rev}^{{commit}}")])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !has {
            return Err(format!(
                "{} has no commit {rev} (the pinned kompoz tool, {PIN}): fetch it into that clone first, or name \
                 another with --from",
                clone.display()
            ));
        }
    }
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    if !git_dir.join("HEAD").is_file() {
        if git_dir.exists() {
            std::fs::remove_dir_all(&git_dir).map_err(|e| format!("{}: {e}", git_dir.display()))?;
        }
        git(&["init", "-q"])?;
    }
    match source {
        Source::Repository => git(&["fetch", "-q", "--depth", "1", repository, rev])?,
        Source::Local(clone) => {
            // (the clone's absolute path: git runs in `dest`)
            let clone = std::path::absolute(clone).map_err(|e| format!("{}: {e}", clone.display()))?;
            let clone = clone.to_str().ok_or_else(|| format!("{}: not UTF-8", clone.display()))?;
            git(&["fetch", "-q", clone, rev])?
        }
    }
    git(&["checkout", "-q", "--force", "FETCH_HEAD"])
}

/// `cargo xtask tool install | test …`.
pub(crate) fn tool(root: &Path, args: &[&str]) -> Result<(), String> {
    let (repository, rev) = pin(root)?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    // (the pinned revision's source, a local clone's fetched into the target directory)
    let dest = root.join("target/kompoz-tool-source");
    match args {
        ["install", rest @ ..] => {
            let (from, offline, rest) = options(rest)?;
            if !rest.is_empty() {
                return Err(format!("cargo xtask tool install: unexpected {}", rest.join(" ")));
            }
            let offline = offline || offline_env();
            let mut install = Command::new(&cargo);
            install.args(["install", "--locked"]);
            if offline {
                install.arg("--offline");
            }
            match source(from, offline, source_checkout(root), &rev)? {
                Source::Repository => install.args(["--git", &repository, "--rev", &rev, "kompoz-tool"]),
                local => {
                    fetch(&local, &repository, &rev, &dest)?;
                    install.arg("--path").arg(dest.join("crates/kompoz-tool"))
                }
            };
            let status = install.status().map_err(|e| format!("cargo install: {e}"))?;
            if status.success() { Ok(()) } else { Err(format!("cargo install kompoz-tool: {status}")) }
        }
        ["test", rest @ ..] => {
            let (from, offline, rest) = options(rest)?;
            let offline = offline || offline_env();
            fetch(&source(from, offline, source_checkout(root), &rev)?, &repository, &rev, &dest)?;
            let mut test = Command::new(&cargo);
            test.current_dir(&dest).env("KOMPOZR_SOURCE", root).args(["test", "--locked"]);
            if offline {
                test.arg("--offline");
            }
            let status = test.args(rest).status().map_err(|e| format!("cargo test: {e}"))?;
            if status.success() { Ok(()) } else { Err(format!("the kompoz tool's tests: {status}")) }
        }
        _ => Err("usage: cargo xtask tool install [--from <checkout>] [--offline] | cargo xtask tool test [--from \
                  <checkout>] [--offline] [cargo test's arguments]"
            .into()),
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
    fn the_options_are_taken_before_the_rest() {
        let (from, offline, rest) =
            options(&["--from", "../t", "--offline", "-p", "kompoz-tool", "--offline"]).unwrap();
        assert_eq!((from, offline, rest), (Some(PathBuf::from("../t")), true, vec!["-p", "kompoz-tool", "--offline"]));
        let (from, offline, rest) = options(&["--from=/t"]).unwrap();
        assert_eq!((from, offline, rest), (Some(PathBuf::from("/t")), false, vec![]));
        assert_eq!(options(&["-p", "x", "--from", "/t"]).unwrap(), (None, false, vec!["-p", "x", "--from", "/t"]));
        assert!(options(&["--from"]).is_err());
        assert!(options(&["--from="]).is_err());
    }

    #[test]
    fn the_source_is_chosen() {
        let rev = "0123";
        let none = std::env::temp_dir().join(format!("xtask-tool-none-{}", std::process::id()));
        // (online: the repository unless --from names a clone)
        assert_eq!(source(None, false, none.clone(), rev), Ok(Source::Repository));
        assert_eq!(source(Some("/t".into()), false, none.clone(), rev), Ok(Source::Local("/t".into())));
        assert_eq!(source(Some("/t".into()), true, none.clone(), rev), Ok(Source::Local("/t".into())));
        // (offline: the source checkout when it is a Git clone, else an error naming the ways)
        let err = source(None, true, none.clone(), rev).unwrap_err();
        assert!(err.contains("offline") && err.contains("--from") && err.contains("KOMPOZ_TOOL_SOURCE"), "{err}");
        let clone = std::env::temp_dir().join(format!("xtask-tool-clone-{}", std::process::id()));
        std::fs::create_dir_all(clone.join(".git")).unwrap();
        assert_eq!(source(None, true, clone.clone(), rev), Ok(Source::Local(clone.clone())));
        std::fs::remove_dir_all(&clone).unwrap();
    }

    /// git in `dir`, its output.
    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    #[test]
    fn a_local_clones_revision_is_fetched_without_its_working_tree() {
        let base = std::env::temp_dir().join(format!("xtask-tool-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (clone, dest) = (base.join("kompoz-tool"), base.join("dest"));
        std::fs::create_dir_all(&clone).unwrap();
        git(&clone, &["init", "-q"]);
        std::fs::write(clone.join("file"), "pinned").unwrap();
        git(&clone, &["add", "file"]);
        git(&clone, &["commit", "-q", "-m", "pinned"]);
        let pinned = git(&clone, &["rev-parse", "HEAD"]);
        // (a later commit, so the pinned one is no branch's head, and uncommitted work in the clone)
        std::fs::write(clone.join("file"), "later").unwrap();
        git(&clone, &["commit", "-q", "-am", "later"]);
        std::fs::write(clone.join("file"), "uncommitted").unwrap();

        // (the repository's URL is never used: a local source works with no network)
        let local = Source::Local(clone.clone());
        fetch(&local, "https://invalid.invalid/kompoz-tool", &pinned, &dest).unwrap();
        assert_eq!(std::fs::read_to_string(dest.join("file")).unwrap(), "pinned");
        assert_eq!(git(&dest, &["rev-parse", "HEAD"]), pinned);
        assert_eq!(std::fs::read_to_string(clone.join("file")).unwrap(), "uncommitted");
        // (again over an earlier fetch, and at a newer revision)
        let later = git(&clone, &["rev-parse", "HEAD"]);
        fetch(&local, "", &later, &dest).unwrap();
        assert_eq!(std::fs::read_to_string(dest.join("file")).unwrap(), "later");

        let missing = "0".repeat(40);
        let err = fetch(&local, "", &missing, &dest).unwrap_err();
        assert!(err.contains(&missing) && err.contains("--from"), "{err}");
        let err = fetch(&Source::Local(base.join("nothing")), "", &pinned, &dest).unwrap_err();
        assert!(err.contains("has no commit"), "{err}");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_pin_is_read() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let (repository, rev) = pin(&root).unwrap();
        assert!(repository.starts_with("https://"), "{repository}");
        assert!(rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()), "{rev}");
    }
}
