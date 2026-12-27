//! (stage 20) `cargo xtask downstream [--features <a,b,…>] [--keep]`: KompozR compiled as an app's downloaded
//! dependency is, from a cold start, as KompozR's own workspace compiles it.
//!
//! An app depending on KompozR by git (Tını, a template's app, a Flatpak's vendored sources) compiles KompozR's crates
//! from cargo's checkout (`$CARGO_HOME/git/checkouts/<repository>/<revision>/`) — packages that aren't the app's
//! workspace's own —, possibly in a target directory outside the app and with nothing built yet. The macros' index
//! of such a crate is what it depends on, found from its checkout and the build's crates (kompoz-api-index's
//! `discover`); a crate whose index lacks what it calls fails to compile (a call given more arguments than its
//! callee's plain form takes). This check makes that build: the checkout's files (git's tracked ones, as they are
//! in the working tree) where cargo keeps a checkout, in a cargo home of its own (sharing the real one's registry
//! and configuration), a small app depending on the umbrella there (by its path: the same crates, the same
//! command lines, and no network: the workspace's `Cargo.lock` seeds the app's), checked (`cargo check`: the macros
//! run as in a build) with an empty target directory outside the app and an empty temporary directory (the index
//! resolve's cache). Everything is made in `target/xtask-downstream/` and deleted afterwards (kept with `--keep`).
//!
//! CI's package job runs it (its Linux runner). Unix only (the cargo home's links).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The umbrella's features the app turns on (the material3 library and the resources, which bring the foundation,
/// animation, animated vector graphics and the rest of the core): `--features` names others.
const FEATURES: &str = "material3,resources";

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let mut features = FEATURES.to_string();
    let mut keep = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--keep" => keep = true,
            "--features" => features = it.next().ok_or("downstream: --features <a,b,…>")?.to_string(),
            _ => return Err("downstream: [--features <a,b,…>] [--keep]".into()),
        }
    }
    let work = root.join("target").join("xtask-downstream");
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    }
    let result = check(root, &work, &features);
    if keep {
        eprintln!("downstream: kept in {}", work.display());
    } else {
        let _ = fs::remove_dir_all(&work);
    }
    result
}

fn check(root: &Path, work: &Path, features: &str) -> Result<(), String> {
    let home = work.join("home");
    let real_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".cargo")))
        .ok_or("downstream: no cargo home (CARGO_HOME, or the user's home)")?;
    share_cargo_home(&real_home, &home)?;
    // (cargo's checkout directory: `<repository>-<hash>/<short revision>`)
    let checkout = home.join("git").join("checkouts").join("kompozr-0000000000000000").join("downstr");
    copy_tracked(root, &checkout)?;
    let app = work.join("app");
    fs::create_dir_all(app.join("src")).map_err(|e| format!("{}: {e}", app.display()))?;
    let features: Vec<String> =
        features.split(',').map(str::trim).filter(|f| !f.is_empty()).map(|f| format!("\"{f}\"")).collect();
    let umbrella = checkout.join("crates/core/kompoz");
    fs::write(
        app.join("Cargo.toml"),
        format!(
            "[package]\nname = \"kompoz-downstream-check\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n\
             [dependencies]\nkompoz = {{ path = \"{}\", features = [{}] }}\n\n[workspace]\n",
            umbrella.display().to_string().replace('\\', "/"),
            features.join(", ")
        ),
    )
    .map_err(|e| format!("{}: {e}", app.display()))?;
    fs::write(app.join("src/main.rs"), "use kompoz as _;\n\nfn main() {}\n").map_err(|e| e.to_string())?;
    // (the workspace's lock file: the same versions, nothing to fetch)
    fs::copy(root.join("Cargo.lock"), app.join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?;
    let target = work.join("target");
    let tmp = work.join("tmp");
    fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    println!("downstream: cargo check of an app with KompozR from a checkout ({}), cold", checkout.display());
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&app)
        .args(["check", "--message-format", "short"])
        .env("CARGO_HOME", &home)
        .env("CARGO_TARGET_DIR", &target)
        .env("TMPDIR", &tmp)
        .env_remove("KOMPOZ_INDEX_PATH")
        .env_remove("RUSTC_WRAPPER")
        // (an app's dependency's warnings never fail its build: what fails here is an error, as in an app's
        // build, whatever RUSTFLAGS CI gives its own jobs)
        .env("RUSTFLAGS", "--cap-lints=warn")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if status.success() {
        println!("downstream: ok");
        Ok(())
    } else {
        Err(format!("downstream: KompozR compiled as a downloaded dependency failed ({status})"))
    }
}

/// A cargo home at `home` sharing `real`'s downloads and configuration (links to its `registry` and configuration
/// files), with a `git` directory of its own.
fn share_cargo_home(real: &Path, home: &Path) -> Result<(), String> {
    fs::create_dir_all(home.join("git").join("checkouts")).map_err(|e| format!("{}: {e}", home.display()))?;
    let registry = real.join("registry");
    fs::create_dir_all(&registry).map_err(|e| format!("{}: {e}", registry.display()))?;
    link(&registry, &home.join("registry"))?;
    for name in ["config.toml", "config"] {
        if real.join(name).is_file() {
            link(&real.join(name), &home.join(name))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(from, to).map_err(|e| format!("{} → {}: {e}", to.display(), from.display()))
}

#[cfg(not(unix))]
fn link(_from: &Path, _to: &Path) -> Result<(), String> {
    Err("downstream: Unix only (the cargo home's links)".into())
}

/// The files git tracks in `root`, as the working tree has them, copied to `to` (what cargo's checkout of the
/// revision holds).
fn copy_tracked(root: &Path, to: &Path) -> Result<(), String> {
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--cached"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!("git ls-files: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    for name in out.stdout.split(|b| *b == 0).filter(|n| !n.is_empty()) {
        let name = String::from_utf8_lossy(name);
        let from = root.join(name.as_ref());
        // (a tracked file deleted in the working tree: not in the copy)
        if !from.is_file() {
            continue;
        }
        let dest = to.join(name.as_ref());
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::copy(&from, &dest).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    Ok(())
}
