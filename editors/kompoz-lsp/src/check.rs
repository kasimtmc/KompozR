//! `kompoz-lsp --check` (and `kompoz check`, which runs it): a package's `cargo check` with rustc's errors and
//! warnings on the Kotlin's lines — the `.kr` files' and the `kompoz! { … }` blocks' —, as the language server shows
//! them ([`crate::shadow`]): the package's shadow project made (its Kotlin as the generator's Rust, each token
//! remembering its Kotlin place), checked with cargo's JSON messages, each message's place taken back to the Kotlin
//! and printed rustc's way, the Rust place as a note. The exit code is 1 when there were errors (or cargo failed),
//! else 0.

use crate::json::Json;
use crate::shadow::project::{Mirror, Origin, Package, ShadowFile};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A place of a message, as printed: a file, its 1-based line and column (in characters), the line's text, how many
/// characters the place spans on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub text: String,
    pub width: usize,
}

/// A compiler message with its place taken back to the package's own sources.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapped {
    /// `error`, `warning`, …
    pub level: String,
    pub code: String,
    pub message: String,
    /// Its primary span's place: in the Kotlin when it is in generated Rust, else in the package's Rust.
    pub place: Option<Place>,
    /// The primary span's place in the shadow's Rust, where the place is the Kotlin's.
    pub rust: Option<Place>,
    /// The primary span's label (`expected `i32`, found `&str``).
    pub label: String,
    /// Its children (notes, help): level and message.
    pub children: Vec<(String, String)>,
}

/// The package's shadow, as the messages are mapped through.
pub struct Shadow {
    pub pkg_dir: PathBuf,
    pub shadow_dir: PathBuf,
    /// The shadow files with Kotlin, by path.
    pub files: HashMap<PathBuf, Arc<ShadowFile>>,
}

/// The place of a byte range of a text.
fn place_in(file: &Path, text: &str, range: std::ops::Range<usize>) -> Place {
    let start = crate::text::floor_char(text, range.start.min(text.len()));
    let end = crate::text::floor_char(text, range.end.clamp(start, text.len()));
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    Place {
        file: file.to_path_buf(),
        line: text[..start].matches('\n').count() + 1,
        column: text[line_start..start].chars().count() + 1,
        text: text[line_start..line_end].to_string(),
        width: text[start..end.min(line_end)].chars().count().max(1),
    }
}

impl Shadow {
    /// The shadow file of a span's `file_name` (relative to the shadow's workspace, or absolute).
    fn shadow_path(&self, name: &str) -> PathBuf {
        let p = Path::new(name);
        if p.is_absolute() { p.to_path_buf() } else { self.shadow_dir.join(p) }
    }

    /// The place of rustc's span (`file_name`, `byte_start`, `byte_end`, `line_start`, `column_start`) in the
    /// package's sources, and the Rust's place where that is in the Kotlin.
    pub fn map_span(&self, span: &Json) -> (Option<Place>, Option<Place>) {
        let path = self.shadow_path(span["file_name"].str());
        let (from, to) = (span["byte_start"].int().max(0) as usize, span["byte_end"].int().max(0) as usize);
        let Ok(rel) = path.strip_prefix(&self.shadow_dir) else {
            // (another crate's source: as it is)
            return (Some(self.reported(&path, span)), None);
        };
        let original = self.pkg_dir.join(rel);
        let Some(f) = self.files.get(&path) else {
            // (Rust copied as it is: the same lines)
            return (Some(self.reported(&original, span)), None);
        };
        let rust = Some(place_in(&path, &f.text, from..to));
        if let Some((origin, r)) = f.to_origin_bytes(from..to.max(from)) {
            return (Some(origin_place(origin, r)), rust);
        }
        let rs = &f.origins[0];
        if let Some(at) = f.map.to_source(from) {
            let end = f.map.to_source(to).unwrap_or(at).max(at);
            return (Some(origin_place(rs, at..end)), None);
        }
        // (in a block the generator failed on: its invocation, whose own errors the generator's are)
        match f.map.blocks.iter().find(|b| b.shadow.start <= from && from < b.shadow.end) {
            Some(b) => (Some(origin_place(rs, b.source.start..b.source.start)), rust),
            None => (rust, None),
        }
    }

    /// A span's place as rustc reports it (its line's text read from the file).
    fn reported(&self, file: &Path, span: &Json) -> Place {
        let line = span["line_start"].int().max(1) as usize;
        let text = span["text"].array().first().map(|t| t["text"].str().to_string()).unwrap_or_else(|| {
            std::fs::read_to_string(file)
                .ok()
                .and_then(|s| s.lines().nth(line - 1).map(str::to_string))
                .unwrap_or_default()
        });
        let column = span["column_start"].int().max(1) as usize;
        let width = if span["line_end"].int() == span["line_start"].int() {
            (span["column_end"].int().max(0) as usize).saturating_sub(column).max(1)
        } else {
            1
        };
        Place { file: file.to_path_buf(), line, column, text, width }
    }

    /// A compiler message (cargo's `message` of a `compiler-message`) mapped.
    pub fn map_message(&self, m: &Json) -> Mapped {
        let spans = m["spans"].array();
        let primary = spans.iter().find(|s| s["is_primary"].as_bool() == Some(true)).or(spans.first());
        let (place, rust) = primary.map_or((None, None), |s| self.map_span(s));
        let mut children = Vec::new();
        for c in m["children"].array() {
            let message = c["message"].str();
            if !message.is_empty() {
                children.push((c["level"].str().to_string(), message.to_string()));
            }
        }
        Mapped {
            level: m["level"].str().to_string(),
            code: m["code"]["code"].as_str().unwrap_or("").to_string(),
            message: m["message"].str().to_string(),
            place,
            rust,
            label: primary.map_or("", |s| s["label"].str()).to_string(),
            children,
        }
    }
}

fn origin_place(origin: &Origin, r: std::ops::Range<usize>) -> Place {
    place_in(&origin.path, &origin.norm.text, r)
}

/// A path as printed: relative to `base` when below it.
fn shown(p: &Path, base: &Path) -> String {
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().into_owned()
}

/// A mapped message printed rustc's way (`base`: what paths are shown relative to).
pub fn render(m: &Mapped, base: &Path) -> String {
    let mut out = String::new();
    let code = if m.code.is_empty() { String::new() } else { format!("[{}]", m.code) };
    out += &format!("{}{code}: {}\n", m.level, m.message);
    let gutter = m.place.as_ref().map_or(1, |p| p.line.to_string().len());
    let pad = " ".repeat(gutter);
    if let Some(p) = &m.place {
        out += &format!("{pad}--> {}:{}:{}\n", shown(&p.file, base), p.line, p.column);
        out += &format!("{pad} |\n");
        out += &format!("{} | {}\n", p.line, p.text);
        let lead: String = p.text.chars().take(p.column - 1).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        let label = if m.label.is_empty() { String::new() } else { format!(" {}", m.label) };
        out += &format!("{pad} | {lead}{}{label}\n", "^".repeat(p.width));
    }
    for (level, message) in &m.children {
        out += &format!("{pad} = {level}: {message}\n");
    }
    if let Some(r) = &m.rust {
        out += &format!("{pad} = note: the Rust made of it: {}:{}:{}\n", shown(&r.file, base), r.line, r.column);
    }
    out
}

/// The package directory a `--check` argument names: a directory or a `Cargo.toml` in it; `-p NAME`'s through
/// `cargo metadata` of the working directory's workspace; none: the working directory's package.
pub fn package_dir(path: Option<&str>, name: Option<&str>) -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    if let Some(name) = name {
        let meta = crate::shadow::project::metadata_of_workspace(&cwd)?;
        return meta["packages"]
            .array()
            .iter()
            .find(|p| p["name"].str() == name)
            .and_then(|p| Path::new(p["manifest_path"].str()).parent().map(Path::to_path_buf))
            .ok_or_else(|| format!("no package `{name}` in the workspace"));
    }
    let p = path.map_or(cwd.clone(), |p| cwd.join(p));
    let p = if p.file_name().is_some_and(|n| n == "Cargo.toml") {
        p.parent().map(Path::to_path_buf).unwrap_or(p)
    } else {
        p
    };
    if p.join("Cargo.toml").is_file() {
        return Ok(p);
    }
    crate::workspace::manifest_dir(&p.join("x")).ok_or_else(|| format!("no package at {}", p.display()))
}

/// Checks the package in `dir` (`cargo_args`: more of `cargo check`'s arguments); its exit code.
pub fn run(dir: &Path, cargo_args: &[String]) -> i32 {
    let pkg = match Package::load(dir) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("kompoz-lsp: {e}");
            return 1;
        }
    };
    if !kompoz_kotlin::index::installed() {
        let _ = kompoz_kotlin::index::install(kompoz_kotlin::index::Index::for_package(&pkg.dir));
    }
    let (pkg_dir, shadow_dir) = (pkg.dir.clone(), pkg.shadow.clone());
    let mut mirror = Mirror::new(pkg);
    let up = mirror.update(&HashMap::new());
    let shadow = Shadow { pkg_dir, shadow_dir, files: up.files.into_iter().map(|f| (f.path.clone(), f)).collect() };
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let child = std::process::Command::new(cargo)
        .current_dir(&shadow.shadow_dir)
        .args(["check", "--message-format=json", "--manifest-path"])
        .arg(shadow.shadow_dir.join("Cargo.toml"))
        .args(cargo_args)
        .stdout(std::process::Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            eprintln!("kompoz-lsp: cargo check: {e}");
            return 1;
        }
    };
    let base = std::env::current_dir().unwrap_or_default();
    let (mut errors, mut warnings) = (0, 0);
    let mut seen = HashSet::new();
    let stdout = child.stdout.take().expect("piped");
    let mut out = std::io::stdout().lock();
    for line in std::io::BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        let Ok(m) = Json::parse(&line) else { continue };
        if m["reason"].str() != "compiler-message" {
            continue;
        }
        let mapped = shadow.map_message(&m["message"]);
        // (the summaries rustc adds: cargo's own count is said at the end)
        if mapped.place.is_none()
            && (mapped.level == "failure-note"
                || mapped.message.starts_with("aborting due to")
                || mapped.message.ends_with(" emitted"))
        {
            continue;
        }
        let text = render(&mapped, &base);
        if !seen.insert(text.clone()) {
            continue;
        }
        match mapped.level.as_str() {
            "error" | "error: internal compiler error" => errors += 1,
            "warning" => warnings += 1,
            _ => {}
        }
        let _ = writeln!(out, "{text}");
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    let said = |n: usize, what: &str| if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") };
    let _ = writeln!(out, "kompoz-lsp --check: {}, {}", said(errors, "error"), said(warnings, "warning"));
    if errors > 0 || !ok { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shadow::project::shadow_source;

    /// A package's `src/main.rs` reading `src/app.kr`, its shadow made: the shadow file.
    fn shadowed(rs: &str, kt: &str) -> (Shadow, Arc<ShadowFile>) {
        let dir = PathBuf::from("/p/app");
        let pkg = Package::bare(&dir, Path::new("/p/app/target/kompoz-shadow/app"));
        let origin = Arc::new(Origin::new(&dir.join("src/main.rs"), rs.to_string()));
        let kt = kt.to_string();
        let f = Arc::new(shadow_source(&pkg, origin, None, &|_| Some(kt.clone())).expect("Kotlin in it"));
        let shadow = Shadow {
            pkg_dir: dir,
            shadow_dir: pkg.shadow.clone(),
            files: [(f.path.clone(), f.clone())].into_iter().collect(),
        };
        (shadow, f)
    }

    const RS: &str = "// the app\nkompoz_file!(\"src/app.kr\");\n\nfn main() {\n    let x = 1;\n}\n";
    const KT: &str = "fun answer(): Int {\n    val unused = 5\n    return 42\n}\n";

    /// rustc's message of a warning at the shadow's `needle`.
    fn message(f: &ShadowFile, level: &str, needle: &str) -> Json {
        let at = f.text.find(&format!(" {needle} ")).expect("in the shadow") + 1;
        let span = Json::object([
            ("file_name", "src/main.rs".into()),
            ("byte_start", (at as i64).into()),
            ("byte_end", ((at + needle.len()) as i64).into()),
            ("line_start", 1.into()),
            ("line_end", 1.into()),
            ("column_start", 1.into()),
            ("column_end", 2.into()),
            ("is_primary", true.into()),
            ("label", Json::Null),
        ]);
        let help = Json::object([
            ("level", "help".into()),
            ("message", "if this is intentional, prefix it with an underscore".into()),
        ]);
        Json::object([
            ("level", level.into()),
            ("message", format!("unused variable: `{needle}`").into()),
            ("code", Json::object([("code", "unused_variables".into())])),
            ("spans", Json::Array(vec![span])),
            ("children", Json::Array(vec![help])),
        ])
    }

    #[test]
    fn a_warning_in_the_generated_rust_on_the_kotlins_line() {
        let (shadow, f) = shadowed(RS, KT);
        let m = shadow.map_message(&message(&f, "warning", "unused"));
        let p = m.place.clone().expect("mapped");
        assert_eq!((p.file.as_path(), p.line, p.column), (Path::new("/p/app/src/app.kr"), 2, 9));
        assert_eq!((p.text.as_str(), p.width), ("    val unused = 5", 6));
        assert!(m.rust.as_ref().is_some_and(|r| r.file.ends_with("kompoz-shadow/app/src/main.rs")));
        let text = render(&m, Path::new("/p/app"));
        assert!(
            text.starts_with("warning[unused_variables]: unused variable: `unused`\n --> src/app.kr:2:9\n"),
            "{text}"
        );
        assert!(text.contains("2 |     val unused = 5\n  |         ^^^^^^\n"), "{text}");
        assert!(text.contains("= help: if this is intentional"), "{text}");
        // (the note's path is the platform's own: backslashes on Windows)
        assert!(
            text.replace('\\', "/").contains("= note: the Rust made of it: target/kompoz-shadow/app/src/main.rs:"),
            "{text}"
        );
    }

    #[test]
    fn rust_after_the_kotlin_keeps_its_own_line() {
        let (shadow, f) = shadowed(RS, KT);
        // (`x` of `let x = 1;`, after the replaced `kompoz_file!` call: back at its line in main.rs)
        let m = shadow.map_message(&message(&f, "warning", "x"));
        let p = m.place.expect("mapped");
        assert_eq!((p.file.as_path(), p.line, p.column), (Path::new("/p/app/src/main.rs"), 5, 9));
        assert!(m.rust.is_none());
    }

    #[test]
    fn a_warning_of_the_analyzer_on_the_kotlins_line() {
        let (_, f) = shadowed(RS, KT);
        let at = f.text.find(" unused ").expect("in the shadow") + 1;
        let range =
            Json::object([("start", f.lines.json(&f.text, at)), ("end", f.lines.json(&f.text, at + "unused".len()))]);
        let d = Json::object([
            ("range", range),
            ("severity", 2.into()),
            ("source", "rustc".into()),
            ("code", "unused_variables".into()),
            ("message", "unused variable: `unused`".into()),
            ("tags", Json::Array(vec![1.into()])),
        ]);
        let (uri, x) = crate::shadow::kotlin_diagnostic(&f, &d).expect("mapped");
        assert!(uri.ends_with("/p/app/src/app.kr"), "{uri}");
        assert_eq!(x["severity"].as_i64(), Some(2));
        assert_eq!(x["range"]["start"]["line"].as_i64(), Some(1));
        assert_eq!(x["range"]["start"]["character"].as_i64(), Some(8));
        assert_eq!(x["tags"].array().len(), 1);
        // (the analyzer's hints beside a warning: not repeated)
        let mut hint = d.clone();
        hint.set("severity", 4);
        assert!(crate::shadow::kotlin_diagnostic(&f, &hint).is_none());
        // (its own diagnostics: not rustc's)
        let mut own = d;
        own.set("source", "rust-analyzer");
        own.set("code", "inactive-code");
        assert!(crate::shadow::kotlin_diagnostic(&f, &own).is_none());
    }

    #[test]
    fn an_error_the_analyzer_and_rustc_both_tell_is_rustcs() {
        let at = |line: i64, message: &str| {
            let p = |c: i64| Json::object([("line", line.into()), ("character", c.into())]);
            Json::object([
                ("range", Json::object([("start", p(4)), ("end", p(9))])),
                ("severity", 1.into()),
                ("source", "rustc".into()),
                ("message", message.into()),
                ("code", "E0308".into()),
            ])
        };
        let (analyzers, rustcs) = (at(3, "expected i32, found String"), at(3, "mismatched types"));
        // (the analyzer's first, as it comes: rustc's takes its place; then the analyzer's again: not added)
        let (mut list, mut own) = (Vec::new(), Vec::new());
        crate::shadow::add_diagnostic(&mut list, &mut own, analyzers.clone(), true);
        assert_eq!(list, std::slice::from_ref(&analyzers));
        crate::shadow::add_diagnostic(&mut list, &mut own, rustcs.clone(), false);
        crate::shadow::add_diagnostic(&mut list, &mut own, analyzers.clone(), true);
        assert_eq!(list, std::slice::from_ref(&rustcs));
        // (the same error of a second shadow file: once; another line's: its own; two of rustc's at a place: both)
        crate::shadow::add_diagnostic(&mut list, &mut own, rustcs.clone(), false);
        crate::shadow::add_diagnostic(&mut list, &mut own, at(5, "expected i32, found String"), true);
        crate::shadow::add_diagnostic(&mut list, &mut own, at(3, "another of the same code"), false);
        assert_eq!(list.len(), 3);
        assert_eq!(own, [false, true, false]);
    }
}
