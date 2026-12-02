//! (stage 16 T1) The editor's preview pane: a source's previews (`#[preview]`, Kotlin's `@Preview`) drawn headless
//! into PNGs as it is saved, for the VS Code and JetBrains panels to show, and for Kate's command
//! (`kompoz-lsp --preview FILE [LINE]`) to open.
//!
//! How a source's previews are drawn: its package's program is built (`cargo build -p <package> --bins`, the
//! workspace's own target directory and profile: what the editor's other builds already made is reused), then run
//! with `KOMPOZ_PREVIEW_RENDER` (kompoz-platform's app/preview.rs: the previews of `KOMPOZ_PREVIEW_FILE` drawn on
//! the headless platform, each a PNG, with an index) into `<target>/kompoz-previews/<package>/`. A program links its
//! crates' previews, so any of the package's binaries draws them; a package without one (a library alone) has
//! none to draw them with, and says so.
//!
//! The server (with an editor that asks for previews: `initializationOptions.previews`) draws a saved source's
//! previews on a thread of its own, one source at a time, and tells the editor with the notification
//! `kompoz/previews`: `{ uri, state: "rendering" }` as it starts, then `{ uri, state: "done", previews: [{ id,
//! name, line, png, width, height, error? }], error? }`. The request `kompoz/renderPreviews { uri }` draws them
//! now (a panel's refresh).

use crate::doc::path_to_uri;
use crate::json::Json;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A preview as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Rendered {
    pub id: String,
    pub name: String,
    pub line: u32,
    pub png: PathBuf,
    pub width: u32,
    pub height: u32,
    /// Why it wasn't drawn (none: it was).
    pub error: Option<String>,
}

/// What drawing a source's previews gave: the program that drew them, and them.
#[derive(Clone, Debug, PartialEq)]
pub struct Previews {
    pub program: PathBuf,
    pub previews: Vec<Rendered>,
}

/// Whether `text` (a source) may hold previews: only such a source's are drawn (any other's save costs nothing).
pub fn may_have_previews(text: &str) -> bool {
    text.contains("#[preview")
        || text.contains("preview]")
        || text.contains("@Preview")
        || text.contains("preview::preview")
}

/// The package (its name) whose source `file` is.
fn package_of(file: &Path) -> Result<(PathBuf, String), String> {
    let dir = crate::workspace::manifest_dir(file).ok_or_else(|| format!("{}: in no Cargo package", file.display()))?;
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some(value) = line.strip_prefix("name").map(str::trim_start).and_then(|l| l.strip_prefix('='))
        {
            return Ok((dir, value.trim().trim_matches('"').to_string()));
        }
    }
    Err(format!("{}: its package has no name", dir.display()))
}

/// The package's program built (its first binary; cargo's own output is the editor's log); its path.
fn build(dir: &Path, package: &str) -> Result<PathBuf, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut child = Command::new(cargo)
        .current_dir(dir)
        .args(["build", "-p", package, "--bins", "--message-format=json-render-diagnostics"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cargo: {e}"))?;
    let stderr = child.stderr.take();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(e) = stderr {
            for line in BufReader::new(e).lines().map_while(Result::ok) {
                eprintln!("kompoz-lsp: previews: {line}");
                if line.starts_with("error") || !text.is_empty() {
                    text.push_str(&line);
                    text.push('\n');
                }
            }
        }
        text
    });
    let manifest = dir.join("Cargo.toml");
    let mut program = None;
    for line in BufReader::new(child.stdout.take().ok_or("cargo's output")?).lines().map_while(Result::ok) {
        let Ok(m) = Json::parse(&line) else { continue };
        // (the package's own binary: its manifest's)
        if m["reason"].str() == "compiler-artifact"
            && m["target"]["kind"].array().iter().any(|k| k.str() == "bin")
            && crate::workspace::key(Path::new(m["manifest_path"].str())) == crate::workspace::key(&manifest)
            && let Some(exe) = m["executable"].as_str()
            && program.is_none()
        {
            program = Some(PathBuf::from(exe));
        }
    }
    let status = child.wait().map_err(|e| format!("cargo: {e}"))?;
    let errors = errors.join().unwrap_or_default();
    if !status.success() {
        return Err(if errors.is_empty() { format!("the build failed ({status})") } else { errors });
    }
    program.ok_or_else(|| format!("{package} has no binary to draw its previews with (a `[[bin]]`, or src/main.rs)"))
}

/// Where a package's previews are drawn: `<target>/kompoz-previews/<package>/` (the target being the program's
/// profile directory's parent).
fn out_dir(program: &Path, package: &str) -> PathBuf {
    let target = program.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    target.join("kompoz-previews").join(package)
}

/// `file`'s previews drawn by `program` into `out` at `scale` px a dp (none: each device's density).
pub fn render_with(program: &Path, file: &Path, out: &Path, scale: Option<f32>) -> Result<Vec<Rendered>, String> {
    // (what was drawn before for this file goes: a preview removed since mustn't show)
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut command = Command::new(program);
    command
        .env("KOMPOZ_PREVIEW_RENDER", out)
        .env("KOMPOZ_PREVIEW_FILE", file)
        .env_remove("KOMPOZ_PREVIEW")
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("KOMPOZ_SCRIPT")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(scale) = scale {
        command.env("KOMPOZ_PREVIEW_SCALE", scale.to_string());
    }
    let output = command.output().map_err(|e| format!("{}: {e}", program.display()))?;
    let log = String::from_utf8_lossy(&output.stderr);
    for line in log.lines() {
        eprintln!("kompoz-lsp: previews: {line}");
    }
    let index = std::fs::read_to_string(out.join("previews.tsv"))
        .map_err(|_| format!("{} drew nothing ({}): {}", program.display(), output.status, log.trim()))?;
    Ok(index
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            (f.len() >= 8).then(|| Rendered {
                id: f[0].to_string(),
                name: f[1].to_string(),
                line: f[3].parse().unwrap_or(0),
                png: out.join(f[4]),
                width: f[5].parse().unwrap_or(0),
                height: f[6].parse().unwrap_or(0),
                error: (f[7] != "ok").then(|| f[7..].join("\t")),
            })
        })
        .collect())
}

/// `file`'s previews: its package's program built and run to draw them.
pub fn render(file: &Path, scale: Option<f32>) -> Result<Previews, String> {
    let (dir, package) = package_of(file)?;
    let program = build(&dir, &package)?;
    let stem: String = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let out = out_dir(&program, &package).join(stem);
    let previews = render_with(&program, file, &out, scale)?;
    Ok(Previews { program, previews })
}

/// The `kompoz/previews` notification's parameters for `uri`'s previews (or why there are none).
pub fn notification(uri: &str, result: &Result<Previews, String>) -> Json {
    let mut params = Json::object([("uri", uri.into()), ("state", "done".into())]);
    match result {
        Ok(p) => {
            let list: Vec<Json> = p
                .previews
                .iter()
                .map(|r| {
                    let mut item = Json::object([
                        ("id", r.id.as_str().into()),
                        ("name", r.name.as_str().into()),
                        ("line", r.line.into()),
                        ("png", r.png.to_string_lossy().into_owned().into()),
                        ("pngUri", path_to_uri(&r.png).into()),
                        ("width", r.width.into()),
                        ("height", r.height.into()),
                    ]);
                    if let Some(e) = &r.error {
                        item.set("error", e.as_str());
                    }
                    item
                })
                .collect();
            params.set("previews", Json::Array(list));
        }
        Err(e) => {
            params.set("previews", Json::Array(Vec::new()));
            params.set("error", e.as_str());
        }
    }
    params
}

/// Of `previews`, the one a cursor on `line` (1-based) is in: the last starting at or above it, else the first.
pub fn at_line(previews: &[Rendered], line: u32) -> Option<&Rendered> {
    previews
        .iter()
        .filter(|p| p.error.is_none() && p.line <= line)
        .max_by_key(|p| p.line)
        .or_else(|| previews.iter().find(|p| p.error.is_none()))
}

/// `kompoz-lsp --preview FILE [LINE]` (Kate's command): `file`'s previews drawn, the one at `line` opened in the
/// system's image viewer; what to print.
pub fn open_command(file: &Path, line: Option<u32>) -> Result<String, String> {
    // (absolute, as the editor's are: a plain path, cargo run in its package's directory)
    let file = crate::doc::plain_path(&file.canonicalize().map_err(|e| format!("{}: {e}", file.display()))?);
    let previews = render(&file, None)?;
    if previews.previews.is_empty() {
        return Err(format!(
            "{}: no previews (#[preview] on a #[kompozable] function, Kotlin's @Preview on a @Kompozable one)",
            file.display()
        ));
    }
    let mut said = String::new();
    for p in &previews.previews {
        match &p.error {
            None => said.push_str(&format!("{}: {}\n", p.name, p.png.display())),
            Some(e) => said.push_str(&format!("{}: not drawn: {e}\n", p.name)),
        }
    }
    let chosen = at_line(&previews.previews, line.unwrap_or(0)).ok_or(format!("none drawn:\n{said}"))?;
    open_file(&chosen.png)?;
    Ok(said)
}

/// `path` opened by the system's viewer for its kind.
fn open_file(path: &Path) -> Result<(), String> {
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    command.arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map(|_| ()).map_err(|e| format!("can't open {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_with_previews() {
        assert!(may_have_previews("#[preview(name = \"x\")]\nfn A() {}"));
        assert!(may_have_previews("#[kompoz::preview]"));
        assert!(may_have_previews("@Preview\n@Kompozable fun A() {}"));
        assert!(may_have_previews("#[preview_light_dark]"));
        assert!(!may_have_previews("fn main() {}"));
    }

    #[test]
    fn the_preview_at_a_line() {
        let p = |line: u32, error: bool| Rendered {
            id: format!("p{line}"),
            name: String::new(),
            line,
            png: PathBuf::new(),
            width: 1,
            height: 1,
            error: error.then(|| "no".into()),
        };
        let previews = [p(10, false), p(20, true), p(30, false)];
        assert_eq!(at_line(&previews, 25).unwrap().line, 10);
        assert_eq!(at_line(&previews, 31).unwrap().line, 30);
        assert_eq!(at_line(&previews, 1).unwrap().line, 10);
    }
}
