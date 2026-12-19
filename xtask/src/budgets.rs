//! (stage 20, the design's budgets) `cargo xtask budgets [--check]`: what an app built on KompozR costs, held to the
//! numbers of `xtask/budgets.txt`.
//!
//! A `crates` line is a hard budget: the distinct crates a package builds (`cargo tree -p <package> -e normal,build
//! --prefix none`, the host's; its features after the package, `-` for none) — the counter example on the crates
//! directly, the umbrella's core. `--check` fails when one is over (a dependency added to the core, a default
//! feature leaking in), and says so when one is under (lower the number: a budget only goes down by a commit). Without
//! `--check` the file's numbers are written from what is measured.
//!
//! A `record` line is a measurement kept for comparison, not checked here: a release binary's size, a clean build's
//! time (noisy on a loaded runner: a threshold with a margin, failing only when exceeded again, is the plan).

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

const BUDGETS: &str = "xtask/budgets.txt";

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let text = fs::read_to_string(root.join(BUDGETS)).map_err(|e| format!("{BUDGETS}: {e}"))?;
    let mut out = String::new();
    let mut over = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            ["crates", package, features, most] => {
                let most: usize = most.parse().map_err(|_| format!("{BUDGETS}: {line}: not a number"))?;
                let n = crate_count(root, package, features)?;
                println!("budgets: {package} ({features}) builds {n} crates (budget {most})");
                if n > most {
                    over.push(format!("{package} ({features}) builds {n} crates, over its budget of {most}"));
                } else if n < most && check {
                    println!(
                        "budgets: {package} ({features}) is under its budget: lower it to {n} (`cargo xtask budgets`)"
                    );
                }
                let _ = writeln!(out, "crates {package} {features} {}", if check { most } else { n });
            }
            _ => {
                if !line.trim().is_empty() && !line.starts_with('#') && !line.starts_with("record ") {
                    return Err(format!("{BUDGETS}: neither `crates …` nor `record …`: {line}"));
                }
                let _ = writeln!(out, "{line}");
            }
        }
    }
    if !check && out != text {
        fs::write(root.join(BUDGETS), &out).map_err(|e| format!("{BUDGETS}: {e}"))?;
        println!("wrote {BUDGETS}");
    }
    if over.is_empty() { Ok(()) } else { Err(over.join("\n")) }
}

/// The distinct crates `cargo tree` lists for a package (normal and build dependencies, the host's).
fn crate_count(root: &Path, package: &str, features: &str) -> Result<usize, String> {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cmd.args(["tree", "-p", package, "-e", "normal,build", "--prefix", "none"]).current_dir(root);
    if features != "-" {
        cmd.args(["--features", features]);
    }
    let out = cmd.output().map_err(|e| format!("cargo tree: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo tree -p {package}: {}", String::from_utf8_lossy(&out.stderr)));
    }
    Ok(count(&String::from_utf8_lossy(&out.stdout)))
}

fn count(tree: &str) -> usize {
    let names: std::collections::BTreeSet<&str> = tree.lines().filter_map(|l| l.split_whitespace().next()).collect();
    names.len()
}

#[cfg(test)]
mod tests {
    #[test]
    fn crates_are_counted_once() {
        let tree = "counter v0.3.0 (/w/examples/counter)\nlibc v0.2.1\nkompoz-ui v0.3.0 (/w/crates/kompoz-ui)\n\
                    libc v0.2.1\nlibc v0.2.1 (*)\n";
        assert_eq!(super::count(tree), 3);
    }
}
