//! `cargo xtask docs [--check]`: the documentation's code kept the same as the code CI compiles.
//!
//! The guide's pages (`docs/guide/{en,tr}/*.md`) and the READMEs quote the guide's examples
//! (`docs/guide/examples`: `kr/<part>/<name>.kr`, `rs/<part>/<name>.rs`, the programs under `examples/`) by a marker
//! line right before a fenced block:
//!
//! ````text
//! <!-- example: kr/state/counter.kr -->
//! ```kotlin
//! …the file, whole…
//! ```
//! ````
//!
//! Markdown has no include, so the quote is a copy: `cargo xtask docs` writes each marked block from its file, and
//! `--check` (CI) fails when one differs, naming the page and the file. Besides the copies, `--check` (and the
//! writing run) hold the guide to what its design asks (Q6): every example is quoted by an English page and a Turkish
//! one, every Kotlin example has its Rust twin (the same part and name) and the other way round, and every example
//! file is read by one of the crate's tests or programs (`kompoz_file!("kr/…")`, `#[path = "../rs/…"]`), so none
//! is quoted without being compiled. Nor does an example use a deprecated API: CI builds the crate with warnings
//! denied, and `--check` refuses what would let a deprecated use through (`allow(deprecated)` or
//! `expect(deprecated)` in its Rust, `@Suppress("DEPRECATION")` in its Kotlin), so what the guide shows builds
//! warning-free in an app that denies warnings too.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The examples' crate, from the workspace's root.
const EXAMPLES: &str = "docs/guide/examples";
/// The marker's start and end.
const MARK_OPEN: &str = "<!-- example: ";
const MARK_CLOSE: &str = " -->";

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let examples_dir = root.join(EXAMPLES);
    let mut problems = Vec::new();
    // (every example file quoted, by language of the page: "en" or "tr")
    let mut quoted: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
    let mut rewritten = 0;
    for (page, language) in pages(root)? {
        let text = fs::read_to_string(&page).map_err(|e| format!("{}: {e}", page.display()))?;
        let shown = page.strip_prefix(root).unwrap_or(&page).display().to_string();
        let (updated, quotes) = fill(&text, &examples_dir).map_err(|e| format!("{shown}: {e}"))?;
        for quote in &quotes {
            if let Some(language) = language {
                quoted.entry(quote.file.clone()).or_default().insert(language);
            }
            if quote.stale {
                problems.push(format!("{shown}:{}: the copy of {} differs from the file", quote.line, quote.file));
            }
        }
        if updated != text && !check {
            fs::write(&page, &updated).map_err(|e| format!("{}: {e}", page.display()))?;
            rewritten += 1;
        }
    }
    problems.extend(coverage(&examples_dir, &quoted)?);
    problems.extend(deprecation_allowances(&examples_dir)?);
    if check {
        if problems.is_empty() {
            println!("docs: every quoted example is the same as its file");
            return Ok(());
        }
        return Err(format!(
            "docs: {} problem(s) (`cargo xtask docs` writes the copies from the files):\n  {}",
            problems.len(),
            problems.join("\n  ")
        ));
    }
    println!("docs: {rewritten} page(s) written");
    // (the copies are written; what writing can't fix still fails)
    let left: Vec<_> = problems.into_iter().filter(|p| !p.contains("differs from the file")).collect();
    if left.is_empty() { Ok(()) } else { Err(format!("docs:\n  {}", left.join("\n  "))) }
}

/// The pages that quote examples, with their language when they are the guide's: the guide's pages, the READMEs.
fn pages(root: &Path) -> Result<Vec<(PathBuf, Option<&'static str>)>, String> {
    let mut pages = Vec::new();
    for language in ["en", "tr"] {
        let dir = root.join("docs/guide").join(language);
        let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        files.sort();
        pages.extend(files.into_iter().map(|p| (p, Some(language))));
    }
    for readme in ["README.md", "README.tr.md"] {
        let path = root.join(readme);
        if path.exists() {
            pages.push((path, None));
        }
    }
    Ok(pages)
}

/// A marked block of a page.
#[derive(Debug, PartialEq)]
struct Quote {
    /// The example's path in the examples' crate.
    file: String,
    /// The marker's line (1-based).
    line: usize,
    /// The block differed from the file.
    stale: bool,
}

/// The page with every marked block written from its file, and the blocks found.
fn fill(text: &str, examples_dir: &Path) -> Result<(String, Vec<Quote>), String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len());
    let mut quotes = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        out.push_str(line);
        let Some(file) = marker(line) else {
            i += 1;
            continue;
        };
        let at = i + 1;
        let fence = lines.get(i + 1).map(|l| l.trim_end()).unwrap_or_default();
        let language = language_of(&file)?;
        if fence != format!("```{language}") {
            return Err(format!("line {at}: the marker of {file} must be followed by a ```{language} block"));
        }
        let end = (i + 2..lines.len())
            .find(|&j| lines[j].trim_end() == "```")
            .ok_or_else(|| format!("line {at}: the block of {file} has no end"))?;
        let path = examples_dir.join(&file);
        let content = fs::read_to_string(&path).map_err(|e| format!("line {at}: {}: {e}", path.display()))?;
        let content = content.replace("\r\n", "\n");
        let content = if content.ends_with('\n') { content } else { format!("{content}\n") };
        let copy: String = lines[i + 2..end].concat();
        quotes.push(Quote { file, line: at, stale: copy != content });
        out.push_str(lines[i + 1]);
        out.push_str(&content);
        out.push_str(lines[end]);
        i = end + 1;
    }
    Ok((out, quotes))
}

/// The example a marker line names.
fn marker(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(MARK_OPEN)?.strip_suffix(MARK_CLOSE)?;
    Some(rest.trim().to_string())
}

/// The fence's language of an example's file.
fn language_of(file: &str) -> Result<&'static str, String> {
    match Path::new(file).extension().and_then(|x| x.to_str()) {
        Some("kr") => Ok("kotlin"),
        Some("rs") => Ok("rust"),
        // (a resource an example reads: kompozResources/…)
        Some("xml") => Ok("xml"),
        _ => Err(format!("{file}: an example is a .kr, .rs or .xml file")),
    }
}

/// What the guide's design asks of the examples beyond the copies: each quoted in both languages, the Kotlin and
/// Rust twins both there, each read by a test or a program.
fn coverage(examples_dir: &Path, quoted: &BTreeMap<String, BTreeSet<&'static str>>) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    let mut files = Vec::new();
    for top in ["kr", "rs", "examples"] {
        collect(&examples_dir.join(top), top, &mut files)?;
    }
    let all: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    // (what the tests and programs read: their text)
    let mut readers = String::new();
    for top in ["tests", "examples"] {
        let mut sources = Vec::new();
        collect(&examples_dir.join(top), top, &mut sources)?;
        for source in sources {
            readers.push_str(&fs::read_to_string(examples_dir.join(&source)).map_err(|e| format!("{source}: {e}"))?);
        }
    }
    for file in &files {
        let languages = quoted.get(file);
        for language in ["en", "tr"] {
            if !languages.is_some_and(|l| l.contains(language)) {
                problems.push(format!("{file}: no page of docs/guide/{language} quotes it"));
            }
        }
        let twin = if let Some(rest) = file.strip_prefix("kr/") {
            Some(format!("rs/{}", rest.trim_end_matches(".kr").to_string() + ".rs"))
        } else {
            file.strip_prefix("rs/").map(|rest| format!("kr/{}", rest.trim_end_matches(".rs").to_string() + ".kr"))
        };
        if let Some(twin) = twin
            && !all.contains(twin.as_str())
        {
            problems.push(format!("{file}: its twin {twin} is missing (every example is in Kotlin's syntax and Rust)"));
        }
        // (a test reads `kr/…` by kompoz_file!, `rs/…` by a #[path] from tests/ or examples/: "../rs/…" or
        // "../../rs/…"; a program under examples/ is built by `cargo test` itself)
        if !file.starts_with("examples/") && !readers.contains(&format!("{file}\"")) {
            problems.push(format!("{file}: no test or program of {EXAMPLES} reads it, so it isn't compiled"));
        }
    }
    for file in quoted.keys() {
        // (the examples' resources aren't examples themselves: there only)
        let resource = file.ends_with(".xml") && examples_dir.join(file).is_file();
        if !all.contains(file.as_str()) && !resource {
            problems.push(format!("{file}: quoted, but not a file of {EXAMPLES}"));
        }
    }
    Ok(problems)
}

/// What would let a deprecated API's use through in the examples' crate (its examples, tests, programs and library):
/// a lint allowance of `deprecated` in Rust, a suppression of `DEPRECATION` in Kotlin's syntax.
fn deprecation_allowances(examples_dir: &Path) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    for top in ["kr", "rs", "examples", "tests", "src"] {
        if examples_dir.join(top).is_dir() {
            collect(&examples_dir.join(top), top, &mut files)?;
        }
    }
    let mut problems = Vec::new();
    for file in files {
        let text = fs::read_to_string(examples_dir.join(&file)).map_err(|e| format!("{file}: {e}"))?;
        for (n, line) in text.lines().enumerate() {
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            let allows = ["allow(", "expect("].iter().any(|lint| {
                compact.match_indices(lint).any(|(at, _)| {
                    let args = &compact[at + lint.len()..];
                    args[..args.find(')').unwrap_or(args.len())].split(',').any(|a| a == "deprecated")
                })
            });
            if allows
                || (file.ends_with(".kr") && compact.contains("@Suppress(") && compact.contains("\"DEPRECATION\""))
            {
                problems.push(format!(
                    "{file}:{}: lets a deprecated API's use through: the guide's examples use none (CI builds them \
                     with warnings denied)",
                    n + 1
                ));
            }
        }
    }
    Ok(problems)
}

/// The files under `dir`, as paths from the examples' crate (`prefix/…`), sorted.
fn collect(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if path.is_dir() {
            collect(&path, &format!("{prefix}/{name}"), out)?;
        } else if name.ends_with(".kr") || name.ends_with(".rs") {
            out.push(format!("{prefix}/{name}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-docs-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("kr/a")).unwrap();
        fs::write(dir.join("kr/a/b.kr"), "fun B() {}\n").unwrap();
        dir
    }

    #[test]
    fn a_marked_block_is_written_from_its_file() {
        let dir = dir("written");
        let page = "# A\n<!-- example: kr/a/b.kr -->\n```kotlin\nold\n```\ntext\n";
        let (out, quotes) = fill(page, &dir).unwrap();
        assert_eq!(out, "# A\n<!-- example: kr/a/b.kr -->\n```kotlin\nfun B() {}\n```\ntext\n");
        assert_eq!(quotes, vec![Quote { file: "kr/a/b.kr".into(), line: 2, stale: true }]);
        // (written once, the same again)
        let (again, quotes) = fill(&out, &dir).unwrap();
        assert_eq!(again, out);
        assert!(!quotes[0].stale);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_marker_needs_its_block() {
        let dir = dir("block");
        assert!(fill("<!-- example: kr/a/b.kr -->\ntext\n", &dir).unwrap_err().contains("```kotlin"));
        assert!(fill("<!-- example: kr/a/b.kr -->\n```kotlin\nx\n", &dir).unwrap_err().contains("no end"));
        assert!(fill("<!-- example: kr/a/b.txt -->\n```\n```\n", &dir).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_deprecated_use_is_not_let_through() {
        let dir = dir("deprecated");
        assert!(deprecation_allowances(&dir).unwrap().is_empty());
        fs::create_dir_all(dir.join("rs/a")).unwrap();
        fs::write(dir.join("rs/a/b.rs"), "#![allow(non_snake_case)]\n#[allow(dead_code, deprecated)]\nfn b() {}\n")
            .unwrap();
        fs::write(dir.join("kr/a/c.kr"), "@Suppress(\"DEPRECATION\")\nfun C() {}\n").unwrap();
        fs::create_dir_all(dir.join("tests")).unwrap();
        fs::write(dir.join("tests/t.rs"), "#![expect(deprecated)]\n// allow(deprecated_safe) isn't it\n").unwrap();
        let problems = deprecation_allowances(&dir).unwrap();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].starts_with("kr/a/c.kr:1: "));
        assert!(problems[1].starts_with("rs/a/b.rs:2: "));
        assert!(problems[2].starts_with("tests/t.rs:1: "));
        let _ = fs::remove_dir_all(dir);
    }
}
