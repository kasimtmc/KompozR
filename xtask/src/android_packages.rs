//! `cargo xtask android-packages [--check]` (stage 20): the Android parts' Kotlin packages, one scheme for all, and
//! the Rust side's names of their classes. Nothing is written: both forms check (CI runs `--check`).
//!
//! The scheme: the core's Android part (`crates/core/kompoz-platform/android`, every crate of the `core` library of
//! `crates/core/kompoz/libraries.txt`) is `dev.kompozr`; a library's crate is `dev.kompozr.<crate>`, its name without
//! `kompoz-` and with a dot for each `-` (`kompoz-webview`: `dev.kompozr.webview`, `kompoz-storage-volumes`:
//! `dev.kompozr.storage.volumes`, `kompoz-media-dash`, part of `media-streaming`: `dev.kompozr.media.dash`), which
//! for a library's own crate is `dev.kompozr.<library>`; a part of the core that isn't the umbrella's always-there
//! core (a `crates/core` crate outside the table, in an app only through what needs it: kompoz-net, the core HTTP
//! layer) is named as a library's crate (`dev.kompozr.net`). What it checks:
//!
//! - each `crates/{core,libs}/<crate>/android` module: the crate is in the table; its Gradle `namespace` is its
//!   package; every Kotlin and Java file of its source sets declares that package (or one under it) and sits in its
//!   folder;
//! - its manifest: each component it names under `dev.kompozr` (`android:name="dev.kompozr.filekit.KompozFiles"`)
//!   is a class of the module; its R8 keep rules: a class kept is the module's, a package kept (`….**`) its own;
//! - the Rust side (`crates/`, `examples/`): each class it names (`find_class(c"dev/kompozr/filekit/KompozFiles")`,
//!   a JNI signature's `Ldev/kompozr/KompozView;`, a `Java_dev_kompozr_…` symbol) is a class of a Kotlin or Java
//!   file of the Android parts (the crates' modules, the examples' apps).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::libraries::{TABLE, Table};

const ROOT: &str = "dev.kompozr";

pub fn run(root: &Path) -> Result<(), String> {
    let table = crate::libraries::table(root)?;
    let mut errors = Vec::new();
    let mut classes = BTreeSet::new();
    // (stage 21) Another module's classes a manifest removes from the app's (`tools:node="remove"`): checked once
    // every module's classes are known.
    let mut removed = Vec::new();
    let mut modules = 0;

    for dir in crate::crate_dirs(root)? {
        let android = dir.join("android");
        let Some(gradle) = ["build.gradle.kts", "build.gradle"].iter().map(|f| android.join(f)).find(|f| f.is_file())
        else {
            continue;
        };
        modules += 1;
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let shown = format!("{}/android", dir.strip_prefix(root).unwrap_or(&dir).display());
        let in_core = dir.parent().is_some_and(|p| p.ends_with("crates/core"));
        let Some(package) = package_of(&table, &name, in_core) else {
            errors.push(format!("{shown}: the crate {name} isn't in {TABLE} (nor a part of the core)"));
            continue;
        };
        let gradle_text = read(&gradle)?;
        match namespace(&gradle_text) {
            Some(ns) if ns == package => {}
            Some(ns) => errors.push(format!("{shown}: namespace \"{ns}\", the scheme's is \"{package}\"")),
            None => errors.push(format!("{shown}: no `namespace = \"…\"` (the scheme's is \"{package}\")")),
        }
        let mut own = BTreeSet::new();
        for file in source_files(&android.join("src"))? {
            let text = read(&file)?;
            let shown_file = file.strip_prefix(root).unwrap_or(&file).display().to_string();
            let Some(declared) = package_line(&text) else {
                errors.push(format!("{shown_file}: no `package` line (the scheme's is {package})"));
                continue;
            };
            if declared != package && !declared.starts_with(&format!("{package}.")) {
                errors.push(format!("{shown_file}: package {declared}, the scheme's is {package}"));
            }
            let folder = file.parent().unwrap_or(&file);
            if !folder.ends_with(declared.replace('.', "/")) {
                errors.push(format!("{shown_file}: package {declared} isn't its folder's"));
            }
            for class in declared_classes(&text) {
                own.insert(format!("{declared}.{class}"));
            }
        }
        let manifest = android.join("src/main/AndroidManifest.xml");
        if manifest.is_file() {
            let (kept, gone) = removed_elements(&read(&manifest)?);
            for value in attribute_values(&kept, "android:name=\"") {
                let last = value.rsplit('.').next().unwrap_or("");
                if value.starts_with(&format!("{ROOT}."))
                    && last.starts_with(|c: char| c.is_ascii_uppercase())
                    && !own.contains(&value)
                {
                    errors.push(format!("{shown}/src/main/AndroidManifest.xml: {value} isn't a class of the module"));
                }
            }
            removed.extend(attribute_values(&gone, "android:name=\"").into_iter().map(|v| (shown.clone(), v)));
        }
        for rules in ["consumer-rules.pro", "proguard-rules.pro"].map(|f| android.join(f)) {
            if !rules.is_file() {
                continue;
            }
            for kept in attribute_values(&read(&rules)?, "-keep class ") {
                let kept = kept.split_whitespace().next().unwrap_or("").to_string();
                if !kept.starts_with(&format!("{ROOT}.")) && kept != ROOT {
                    continue;
                }
                let ok = match kept.strip_suffix(".**") {
                    Some(prefix) => prefix == package,
                    None => own.contains(&kept),
                };
                if !ok {
                    errors.push(format!("{shown}/{}: `-keep class {kept}` isn't the module's", file_name(&rules)));
                }
            }
        }
        classes.extend(own);
    }
    if modules == 0 {
        return Err("android-packages: no crates/{core,libs}/*/android module found".into());
    }
    for (shown, value) in removed {
        if value.starts_with(&format!("{ROOT}.")) && !classes.contains(&value) {
            errors.push(format!("{shown}/src/main/AndroidManifest.xml: removes {value}, which is no module's class"));
        }
    }
    // (the examples' apps: classes the Rust side may name too)
    let mut examples: Vec<PathBuf> = read_dir(&root.join("examples"))?.into_iter().filter(|d| d.is_dir()).collect();
    examples.sort();
    for example in examples {
        for file in source_files(&example.join("android"))? {
            let text = read(&file)?;
            if let Some(declared) = package_line(&text) {
                classes.extend(declared_classes(&text).into_iter().map(|c| format!("{declared}.{c}")));
            }
        }
    }

    let mut rust = Vec::new();
    rust_files(&root.join("crates"), &mut rust)?;
    rust_files(&root.join("editors/kompoz-lsp"), &mut rust)?;
    rust_files(&root.join("examples"), &mut rust)?;
    rust.sort();
    let mut references = 0;
    for file in rust {
        let text = read(&file)?;
        let shown_file = file.strip_prefix(root).unwrap_or(&file).display().to_string();
        for (line, class) in class_references(&text) {
            references += 1;
            if !classes.contains(&class) {
                errors.push(format!("{shown_file}:{line}: {class} isn't a class of the Android parts"));
            }
        }
    }

    if errors.is_empty() {
        println!(
            "android-packages: {modules} modules as the scheme says, {references} class names of the Rust side found"
        );
        Ok(())
    } else {
        Err(format!("android-packages:\n  {}", errors.join("\n  ")))
    }
}

/// The scheme's package of a crate's Android part (`None`: the crate isn't in the table, nor of `crates/core`).
fn package_of(table: &Table, dir: &str, in_core: bool) -> Option<String> {
    match table.library_of(&dir.replace('-', "_")) {
        Some(library) if library.feature.is_none() => return Some(ROOT.to_string()),
        Some(_) => {}
        // (a part of the core outside the always-there core: named as a library's crate)
        None if in_core => {}
        None => return None,
    }
    let words = dir.strip_prefix("kompoz-").unwrap_or(dir);
    Some(format!("{ROOT}.{}", words.replace('-', ".")))
}

/// A Gradle file's `namespace = "…"`.
fn namespace(gradle: &str) -> Option<String> {
    gradle.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("namespace")?.trim_start().strip_prefix('=')?.trim();
        Some(rest.trim_matches(|c| c == '"' || c == '\'').to_string())
    })
}

/// A Kotlin or Java file's `package` line.
fn package_line(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("package ")?;
        Some(rest.trim().trim_end_matches(';').trim().to_string())
    })
}

/// The classes a Kotlin or Java file declares, as the JVM names them (`KompozNotifications$JobService` for a
/// nested one): each `class`, `object` or `interface`, nested by its indentation's depth.
fn declared_classes(text: &str) -> Vec<String> {
    const KEYWORDS: &[&str] = &["class", "object", "interface"];
    let mut out = Vec::new();
    // (indentation, name) of the classes open around the line
    let mut open: Vec<(usize, String)> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
            continue;
        }
        let indent = line.len() - trimmed.len();
        let words: Vec<&str> = trimmed.split(|c: char| c.is_whitespace() || c == '(' || c == ':' || c == '<').collect();
        let Some(at) = words.iter().position(|w| KEYWORDS.contains(w)) else {
            continue;
        };
        // (only modifiers before the keyword: not `val x = object : …`, not `fun interface`'s use as a word)
        let modifiers_only = words[..at].iter().all(|w| {
            matches!(
                *w,
                "" | "public"
                    | "internal"
                    | "private"
                    | "protected"
                    | "abstract"
                    | "open"
                    | "final"
                    | "sealed"
                    | "data"
                    | "enum"
                    | "inner"
                    | "companion"
                    | "annotation"
                    | "static"
                    | "fun"
                    | "value"
            ) || w.starts_with('@')
        });
        if !modifiers_only {
            continue;
        }
        let companion = words[..at].contains(&"companion");
        let name = match words.get(at + 1) {
            Some(n) if n.starts_with(|c: char| c.is_ascii_alphabetic()) => n.to_string(),
            _ if companion => "Companion".to_string(),
            _ => continue,
        };
        while open.last().is_some_and(|(i, _)| *i >= indent) {
            open.pop();
        }
        let full = open.iter().map(|(_, n)| n.as_str()).chain([name.as_str()]).collect::<Vec<_>>().join("$");
        out.push(full);
        open.push((indent, name));
    }
    out
}

/// The values after `prefix` up to a closing `"` (or the line's end).
/// A manifest split into what it declares and the elements it removes from the app's (`tools:node="remove"`: another
/// module's, merged below it).
fn removed_elements(text: &str) -> (String, String) {
    let (mut kept, mut gone) = (String::new(), String::new());
    for (i, element) in text.split('<').enumerate() {
        let to = if element.contains("tools:node=\"remove\"") { &mut gone } else { &mut kept };
        if i > 0 {
            to.push('<');
        }
        to.push_str(element);
    }
    (kept, gone)
}

fn attribute_values(text: &str, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some(at) = rest.find(prefix) {
            rest = &rest[at + prefix.len()..];
            let end = rest.find(['"', '{']).unwrap_or(rest.len());
            out.push(rest[..end].trim().to_string());
            rest = &rest[end..];
        }
    }
    out
}

/// The classes a Rust file names (line, `dev.kompozr.filekit.KompozFiles`): `"dev/kompozr/…"` (a class name or a
/// signature's start), `Ldev/kompozr/…;` in a signature, and the classes of `Java_dev_kompozr_…` symbols.
fn class_references(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let bytes = line.as_bytes();
        let mut from = 0;
        while let Some(at) = line[from..].find("dev/kompozr/").map(|i| i + from) {
            from = at + 1;
            let before = at.checked_sub(1).map(|i| bytes[i]);
            let signature =
                before == Some(b'L') && at.checked_sub(2).is_none_or(|i| !(bytes[i] as char).is_ascii_alphanumeric());
            if before != Some(b'"') && !signature {
                continue;
            }
            let end = line[at..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '/' || c == '$' || c == '_'));
            let name = &line[at..at + end.unwrap_or(line.len() - at)];
            out.push((n + 1, name.replace('/', ".")));
        }
        let mut from = 0;
        while let Some(at) = line[from..].find("Java_dev_kompozr_").map(|i| i + from) {
            from = at + 1;
            let end = line[at..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
            let symbol = &line[at + "Java_".len()..at + end.unwrap_or(line.len() - at)];
            if let Some(class) = jni_class(symbol) {
                out.push((n + 1, class));
            }
        }
    }
    out
}

/// A JNI symbol's class (`dev_kompozr_media_KompozX_nativeY` → `dev.kompozr.media.KompozX`), its escapes undone
/// (`_1` `_`, `_0xxxx` a character; `__…` an overload's signature, dropped).
fn jni_class(symbol: &str) -> Option<String> {
    let symbol = symbol.split("__").next()?;
    let mut parts = vec![String::new()];
    let mut chars = symbol.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '_' {
            parts.last_mut()?.push(c);
            continue;
        }
        match chars.peek() {
            Some('1') => {
                chars.next();
                parts.last_mut()?.push('_');
            }
            Some('0') => {
                chars.next();
                let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                parts.last_mut()?.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            _ => parts.push(String::new()),
        }
    }
    parts.pop()?;
    Some(parts.join("."))
}

/// The Kotlin and Java files under `dir` (none if it isn't there; a build's output skipped).
fn source_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    walk(dir, &mut |p| {
        if p.extension().is_some_and(|e| e == "kt" || e == "java") {
            out.push(p.to_path_buf());
        }
    })?;
    out.sort();
    Ok(out)
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    walk(dir, &mut |p| {
        if p.extension().is_some_and(|e| e == "rs") {
            out.push(p.to_path_buf());
        }
    })
}

fn walk(dir: &Path, f: &mut dyn FnMut(&Path)) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in read_dir(dir)? {
        let name = file_name(&entry);
        if entry.is_dir() {
            if !matches!(name.as_str(), "target" | "build" | ".gradle" | "node_modules" | ".git") {
                walk(&entry, f)?;
            }
        } else {
            f(&entry);
        }
    }
    Ok(())
}

fn read_dir(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(entries.filter_map(|e| e.ok().map(|e| e.path())).collect())
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_removed_element_is_told_apart() {
        let manifest = "<manifest>\n<service android:name=\"dev.kompozr.a.Own\" />\n<service\n    android:name=\"dev.kompozr.b.Other\"\n    tools:node=\"remove\" />\n</manifest>";
        let (kept, gone) = removed_elements(manifest);
        assert_eq!(attribute_values(&kept, "android:name=\""), ["dev.kompozr.a.Own"]);
        assert_eq!(attribute_values(&gone, "android:name=\""), ["dev.kompozr.b.Other"]);
    }

    use super::*;

    fn table() -> Table {
        Table::parse(
            "format 1.1\nlibrary core - kompoz_platform kompoz_ui\nlibrary webview webview kompoz_webview\n\
             library storage-volumes storage-volumes kompoz_storage_volumes\n\
             library media-streaming media-streaming kompoz_media_hls kompoz_media_dash\n",
            TABLE,
            kompoz_api_index::libraries::Mode::Strict,
        )
        .unwrap()
    }

    #[test]
    fn the_scheme() {
        let t = table();
        assert_eq!(package_of(&t, "kompoz-platform", true).as_deref(), Some("dev.kompozr"));
        assert_eq!(package_of(&t, "kompoz-webview", false).as_deref(), Some("dev.kompozr.webview"));
        assert_eq!(package_of(&t, "kompoz-storage-volumes", false).as_deref(), Some("dev.kompozr.storage.volumes"));
        assert_eq!(package_of(&t, "kompoz-media-dash", false).as_deref(), Some("dev.kompozr.media.dash"));
        assert_eq!(package_of(&t, "kompoz-unknown", false), None);
        // (a part of the core outside the table: kompoz-net, the core HTTP layer)
        assert_eq!(package_of(&t, "kompoz-net", true).as_deref(), Some("dev.kompozr.net"));
        assert_eq!(package_of(&t, "kompoz-net-websocket", true).as_deref(), Some("dev.kompozr.net.websocket"));
    }

    /// The real graphs on Android (`cargo tree`, `cargo metadata`: offline where cargo is): what fetches without
    /// WebSockets (kompoz-coil's network images) has kompoz-net's Gradle module and not KompozWebSocket's; kompoz-http
    /// (with WebSockets) both; the counter neither.
    #[test]
    fn kompozwebsocket_ships_only_with_websockets() {
        use kompoz_api_index::linked::{ANDROID_TARGET, Graph};
        let root = crate::workspace();
        let table = crate::libraries::table(&root).unwrap();
        let modules = |package: &str| -> Vec<String> {
            let linked = Graph::of(&root, None, package, ANDROID_TARGET).unwrap().linked(&table).unwrap();
            let projects = linked.android_modules().into_iter().filter_map(|c| c.android.as_ref());
            projects.map(|m| m.project.clone()).filter(|p| p.starts_with(":kompoz-net")).collect()
        };
        assert_eq!(modules("kompoz-coil"), [":kompoz-net"]);
        assert_eq!(modules("kompoz-http"), [":kompoz-net", ":kompoz-net-websocket"]);
        assert!(modules("counter").is_empty());
    }

    #[test]
    fn gradle_and_sources() {
        assert_eq!(
            namespace("android {\n    namespace = \"dev.kompozr.media\"\n}").as_deref(),
            Some("dev.kompozr.media")
        );
        assert_eq!(
            package_line("// x\npackage dev.kompozr.webview\n\nimport a.b").as_deref(),
            Some("dev.kompozr.webview")
        );
        let kotlin = "package p\n\n/** A class here. */\ninternal class KompozNotifications private constructor() {\n    \
                      class JobService : JobService() {\n        companion object {\n        }\n    }\n    \
                      internal object Receiver {\n        val x = object : Runnable {}\n    }\n}\n\
                      fun interface Callback {\n}\n";
        assert_eq!(
            declared_classes(kotlin),
            [
                "KompozNotifications",
                "KompozNotifications$JobService",
                "KompozNotifications$JobService$Companion",
                "KompozNotifications$Receiver",
                "Callback"
            ]
        );
    }

    #[test]
    fn rust_references() {
        let rust = "let c = env.find_class(c\"dev/kompozr/filekit/KompozFiles\")?;\n\
                    native(c\"nativeInsets\", c\"(Ldev/kompozr/KompozView;[I[F)V\", f);\n\
                    format!(\"/dev/kompozr/track/{}\", n);\n\
                    pub extern \"C\" fn Java_dev_kompozr_media_Kompoz_1X_nativeY__J() {}\n";
        assert_eq!(
            class_references(rust),
            [
                (1, "dev.kompozr.filekit.KompozFiles".to_string()),
                (2, "dev.kompozr.KompozView".to_string()),
                (4, "dev.kompozr.media.Kompoz_X".to_string()),
            ]
        );
        assert_eq!(jni_class("dev_kompozr_KompozView_nativeFrame").as_deref(), Some("dev.kompozr.KompozView"));
    }

    #[test]
    fn manifest_and_rules() {
        assert_eq!(
            attribute_values("<activity\n  android:name=\"dev.kompozr.filekit.KompozFiles\" />", "android:name=\""),
            ["dev.kompozr.filekit.KompozFiles"]
        );
        assert_eq!(attribute_values("-keep class dev.kompozr.media.** {", "-keep class "), ["dev.kompozr.media.**"]);
    }
}
