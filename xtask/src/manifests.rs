//! (stage 20) `cargo xtask manifests [--check | --keys]`: the manifest standard (kompoz-api-index's `manifest`) kept.
//!
//! - Every workspace package's `[package.metadata.kompoz]` keeps it: an app's (the examples, the guide's) its keys
//!   and values, the files it names there (its icons, licences, included files); a KompozR package's (`part`) its
//!   own. A key the standard doesn't have fails (a typo isn't silently ignored).
//! - The reference's pages on it (`docs/reference/{en,tr}/manifest.md`) name every key of the standard (as
//!   `` `android.min-sdk` ``), so a new key is documented in both languages.
//!
//! `--keys` prints the standard's keys (what the pages' tables are written from).

use kompoz_api_index::manifest::{self, APP, Key, PACKAGE};
use kompoz_api_index::{JsonValue, parse_json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The reference's pages on the standard.
pub const PAGES: &[&str] = &["docs/reference/en/manifest.md", "docs/reference/tr/manifest.md"];

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    match args {
        [] | ["--check"] => {}
        ["--keys"] => {
            for (title, keys) in [("an app's", APP), ("a KompozR package's", PACKAGE)] {
                println!("{title}:");
                for k in keys {
                    println!(
                        "  {:22} {:22} {}{}",
                        k.path,
                        format!("{:?}", k.ty),
                        if k.required { "(required) " } else { "" },
                        k.doc
                    );
                }
            }
            return Ok(());
        }
        _ => return Err("manifests: [--check | --keys]".into()),
    }
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps", "--offline"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let meta = parse_json(&String::from_utf8_lossy(&out.stdout))?;
    let mut problems = Vec::new();
    let (mut apps, mut packages) = (0, 0);
    for p in meta.get("packages").map(JsonValue::items).unwrap_or_default() {
        let name = p.get("name").and_then(JsonValue::as_str).unwrap_or_default();
        let Some(table) = p.get("metadata").and_then(|m| m.get("kompoz")) else { continue };
        problems.extend(manifest::check(name, table));
        if table.get("part").is_some() {
            packages += 1;
            continue;
        }
        apps += 1;
        let dir = PathBuf::from(p.get("manifest_path").and_then(JsonValue::as_str).unwrap_or_default());
        let dir = dir.parent().unwrap_or(Path::new("."));
        for key in ["icons", "licenses", "include"] {
            for f in table.get(key).map(JsonValue::items).unwrap_or_default().iter().filter_map(JsonValue::as_str) {
                if !dir.join(f).exists() {
                    problems.push(format!("{name}: `{key}`: {f} isn't there (beside its Cargo.toml)"));
                }
            }
        }
    }
    for page in PAGES {
        let text = fs::read_to_string(root.join(page)).map_err(|e| format!("{page}: {e}"))?;
        for k in APP.iter().chain(PACKAGE) {
            if !documents(&text, k) {
                problems.push(format!("{page}: doesn't name `{}` (the standard's key: {})", k.path, k.doc));
            }
        }
    }
    if problems.is_empty() {
        println!(
            "manifests: {apps} apps and {packages} KompozR packages keep the manifest standard; {} name its {} keys",
            PAGES.join(" and "),
            APP.len() + PACKAGE.len()
        );
        Ok(())
    } else {
        Err(format!("manifests:\n  {}", problems.join("\n  ")))
    }
}

/// Whether a page names the key by its whole path (`` `android.min-sdk` ``).
fn documents(text: &str, k: &Key) -> bool {
    text.contains(&format!("`{}`", k.path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_names_the_keys() {
        let k = &PACKAGE[3];
        assert!(documents(&format!("| `{}` | …", k.path), k));
        assert!(!documents("| min-sdk | …", k));
    }
}
