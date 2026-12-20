//! `cargo xtask new <name> [--kotlin | --rust] [--path <dir>] [--id <id>] [--title <text>] [--git] [--android]
//! [--web] [--force]`: a new KompozR app's crate, `<dir>/<name>/` (the current folder's unless `--path`), that builds
//! and runs as it is:
//!
//! ```text
//! Cargo.toml        kompoz (a path to this checkout, or with --git KompozR's repository at this version's tag) and
//!                   kompoz-platform's build helper; [package.metadata.kompoz] (name, id, icons: what
//!                   `cargo xtask package` reads); outside KompozR a workspace of its own (with its profile for
//!                   Android and this checkout's Cargo.lock: the crates' versions KompozR is tested with)
//! src/lib.rs        the app (TITLE, its composable `App`, `android_app!`: the library Android loads)
//! src/app.kt        its UI in Kotlin's syntax (the default, --kotlin; Compose's own words), or in lib.rs in Rust's
//!                   (--rust)
//! src/main.rs       the desktop's and the web's program: a window showing `App`
//! build.rs          Windows' resources (icon, manifest, version)
//! icons/            its icon (16, 32, 48, 256 pixels: drawn here; replace them with your own)
//! README.md, .gitignore
//! android/          with --android: its Gradle project (KompozR's Android side found through `cargo metadata`, its
//!                   library built by cargo-ndk), as the showcase's
//! .cargo/config.toml  `cargo kompoz …` (this checkout's xtask, for its packages) where kompoz is a path;
//!                   with --web the web's check (`cargo +nightly check-web`)
//! ```
//!
//! Under KompozR's examples/ an app is a member of its workspace (as the examples are); elsewhere its own workspace.
//! The id (reverse DNS) is `--id`, else `com.example.<name>`: change it to yours before shipping.

use crate::png::{self, Picture};
use std::path::{Path, PathBuf};

const CARGO_TOML: &str = include_str!("../templates/new/Cargo.toml.in");
const BUILD_RS: &str = include_str!("../templates/new/build.rs.in");
const MAIN_RS: &str = include_str!("../templates/new/main.rs.in");
const LIB_KOTLIN: &str = include_str!("../templates/new/lib-kotlin.rs.in");
const APP_KT: &str = include_str!("../templates/new/app.kt.in");
const LIB_RUST: &str = include_str!("../templates/new/lib-rust.rs.in");
const SETTINGS_GRADLE: &str = include_str!("../templates/new/android/settings.gradle.kts.in");
const MANIFEST_XML: &str = include_str!("../templates/new/android/AndroidManifest.xml.in");
const MAIN_ACTIVITY: &str = include_str!("../templates/new/android/MainActivity.kt.in");
// (the showcase's Gradle project is the one kept up to date: the new one is made of its files)
const ROOT_GRADLE: &str = include_str!("../../examples/showcase/android/build.gradle.kts");
const SHOWCASE_SETTINGS: &str = include_str!("../../examples/showcase/android/settings.gradle.kts");
const APP_GRADLE: &str = include_str!("../../examples/showcase/android/app/build.gradle.kts");
const GRADLE_PROPERTIES: &str = include_str!("../../examples/showcase/android/gradle.properties");
const THEMES: &str = include_str!("../../examples/showcase/android/app/src/main/res/values/themes.xml");
const THEMES_NIGHT: &str = include_str!("../../examples/showcase/android/app/src/main/res/values-night/themes.xml");

const USAGE: &str = "usage: cargo xtask new <name> [--kotlin | --rust] [--path <dir>] [--id <reverse DNS>] [--title \
                     <text>] [--git] [--android] [--web] [--force]";

#[derive(Debug, Clone, PartialEq)]
struct Options {
    name: String,
    kotlin: bool,
    path: Option<PathBuf>,
    id: Option<String>,
    title: Option<String>,
    git: bool,
    android: bool,
    web: bool,
    force: bool,
}

fn parse_options(args: &[&str]) -> Result<Options, String> {
    let mut o = Options {
        name: String::new(),
        kotlin: true,
        path: None,
        id: None,
        title: None,
        git: false,
        android: false,
        web: false,
        force: false,
    };
    let mut it = args.iter();
    while let Some(&arg) = it.next() {
        let mut value = || it.next().map(|v| v.to_string()).ok_or_else(|| format!("{arg}: a value is missing"));
        match arg {
            "--kotlin" => o.kotlin = true,
            "--rust" => o.kotlin = false,
            "--path" => o.path = Some(PathBuf::from(value()?)),
            "--id" => o.id = Some(value()?),
            "--title" => o.title = Some(value()?),
            "--git" => o.git = true,
            "--android" => o.android = true,
            "--web" => o.web = true,
            "--force" => o.force = true,
            a if a.starts_with('-') => return Err(format!("{a}?\n{USAGE}")),
            a if o.name.is_empty() => o.name = a.to_string(),
            a => return Err(format!("{a}?\n{USAGE}")),
        }
    }
    if o.name.is_empty() {
        return Err(USAGE.into());
    }
    check_name(&o.name)?;
    Ok(o)
}

/// A crate's name as Cargo takes one, which is also a program's and a library's: ASCII letters, digits, `-`, `_`,
/// starting with a letter; not a name Rust or the platforms keep.
fn check_name(name: &str) -> Result<(), String> {
    let ok = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && name.len() <= 64;
    let kept = ["test", "std", "core", "alloc", "proc_macro", "kompoz", "self", "crate", "super", "build", "main"];
    if !ok || kept.contains(&name) || name.starts_with("kompoz-") {
        return Err(format!(
            "{name}: not an app's name (lowercase ASCII letters, digits, - and _, starting with a letter; not a \
             name Rust or KompozR keeps)"
        ));
    }
    Ok(())
}

/// A title from a name (`my-notes` → `My Notes`).
fn title_of(name: &str) -> String {
    name.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A TOML basic string's content (its escapes).
fn toml_text(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `template` with each `{{key}}` replaced; a key left over is an error (a template and its values out of step).
fn fill(template: &str, values: &[(&str, &str)]) -> Result<String, String> {
    let mut text = template.to_string();
    for (key, value) in values {
        text = text.replace(&format!("{{{{{key}}}}}"), value);
    }
    match text.find("{{") {
        Some(at) => Err(format!("a template's value missing: {}", &text[at..text.len().min(at + 30)])),
        None => Ok(text),
    }
}

/// `text` with `from` replaced by `to`, which must be in it (the showcase's Gradle files changed: this says where).
fn replaced(text: &str, from: &str, to: &str) -> Result<String, String> {
    if !text.contains(from) {
        return Err(format!("the showcase's Gradle files no longer hold `{from}`: xtask/src/new.rs follows them"));
    }
    Ok(text.replace(from, to))
}

/// The app's icon at `size` pixels: a rounded square of KompozR's purple, lighter at the top, with a white ring
/// (4×4 samples a pixel). Meant to be replaced; the packages need one from the start.
fn icon(size: usize) -> Picture {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let s = size as f32;
    let radius = s * 0.22;
    for y in 0..size {
        for x in 0..size {
            let (mut inside, mut ring) = (0.0f32, 0.0f32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    // (the rounded square: the distance past its corners' circles)
                    let qx = (px - s / 2.0).abs() - (s / 2.0 - radius);
                    let qy = (py - s / 2.0).abs() - (s / 2.0 - radius);
                    let outside = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
                    if outside <= 0.0 {
                        inside += 1.0 / 16.0;
                        let d = (px - s / 2.0).hypot(py - s / 2.0);
                        if (d - s * 0.26).abs() <= s * 0.07 {
                            ring += 1.0 / 16.0;
                        }
                    }
                }
            }
            let t = y as f32 / s;
            let base = [0x7f as f32 - 40.0 * t, 0x67 as f32 - 40.0 * t, 0xbe as f32 - 30.0 * t];
            let mix = |c: f32| if inside > 0.0 { (c * (inside - ring) + 255.0 * ring) / inside } else { 0.0 };
            rgba.extend([mix(base[0]), mix(base[1]), mix(base[2])].map(|c| c.round().clamp(0.0, 255.0) as u8));
            rgba.push((inside * 255.0).round() as u8);
        }
    }
    Picture { width: size, height: size, rgba }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Where `path` is relative to `base` (`../../crates/core/kompoz`), both absolute.
fn relative(path: &Path, base: &Path) -> PathBuf {
    let (p, b): (Vec<_>, Vec<_>) = (path.components().collect(), base.components().collect());
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &p[common..] {
        out.push(c);
    }
    out
}

/// The workspace's repository URL and version (its Cargo.toml's `[workspace.package]`).
fn workspace_facts(root: &Path) -> Result<(String, String), String> {
    let text = std::fs::read_to_string(root.join("Cargo.toml")).map_err(|e| format!("Cargo.toml: {e}"))?;
    let field = |key: &str| {
        text.lines()
            .find_map(|l| {
                l.strip_prefix(key)?.trim_start().strip_prefix('=').map(|v| v.trim().trim_matches('"').to_string())
            })
            .ok_or_else(|| format!("KompozR's Cargo.toml has no {key}"))
    };
    Ok((field("repository")?, field("version")?))
}

/// The umbrella's features the new app enables: its template uses Material 3 (`kompoz` alone is the core; each
/// library is its feature, the guide's "Features" table).
pub const APP_FEATURES: &str = "[\"material3\"]";

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let o = parse_options(args)?;
    // (without Windows' verbatim prefix: a path dependency written `//?/D:/…` is no URL cargo takes)
    let root = crate::app_crate::canonical(root)?;
    let parent = match &o.path {
        Some(p) => p.clone(),
        None => std::env::current_dir().map_err(|e| format!("the current folder: {e}"))?,
    };
    std::fs::create_dir_all(&parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let parent = crate::app_crate::canonical(&parent)?;
    let dir = parent.join(&o.name);
    if dir.exists() && !o.force && std::fs::read_dir(&dir).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{}: there already (--force writes over its files)", dir.display()));
    }
    // (under KompozR's examples/: a member of its workspace, as the examples are; crates/ is its library's own;
    // anywhere else, KompozR's checkout too, a workspace of its own)
    let member = parent == root.join("examples");
    if parent == root.join("crates") || crate::CRATE_GROUPS.iter().any(|g| parent == root.join(g)) {
        return Err(format!("{}: crates/ holds KompozR's own crates: an app goes elsewhere", dir.display()));
    }
    let crate_name = o.name.replace('-', "_");
    let title = o.title.clone().unwrap_or_else(|| title_of(&o.name));
    let id = o.id.clone().unwrap_or_else(|| format!("com.example.{crate_name}"));
    crate::package::app::validate_id(&id)?;
    // (Android's package and Kotlin's: each part an identifier)
    if id.split('.').any(|p| p.contains('-')) {
        return Err(format!("{id}: Android's and Kotlin's package names have no `-`: use `_`"));
    }
    let (repository, version) = workspace_facts(&root)?;
    let (kompoz, platform) = if o.git {
        let source = format!("git = \"{repository}\", tag = \"v{version}\"");
        (format!("{{ {source}, features = {APP_FEATURES} }}"), format!("{{ {source}, default-features = false }}"))
    } else {
        // (`kompoz` and `kompoz-platform`: the core's crates)
        let crates = if member { relative(&root.join("crates/core"), &dir) } else { root.join("crates/core") };
        let path = |c: &str| toml_text(&crates.join(c).to_string_lossy().replace('\\', "/"));
        (
            format!("{{ path = \"{}\", features = {APP_FEATURES} }}", path("kompoz")),
            format!("{{ path = \"{}\", default-features = false }}", path("kompoz-platform")),
        )
    };
    let workspace = if member {
        String::new()
    } else {
        "\n# A workspace of its own (not a member of a workspace above it).\n[workspace]\n\n# Android's library (cargo-ndk's \
         build, `android/`): optimized as a release build, its line tables kept for the backtraces a panic logs.\n\
         [profile.android]\ninherits = \"release\"\ndebug = \"line-tables-only\"\n"
            .to_string()
    };
    let kotlin_package = id.clone();
    let values: [(&str, &str); 9] = [
        ("name", &o.name),
        ("crate", &crate_name),
        ("title", &toml_text(&title)),
        ("id", &id),
        ("kotlin_package", &kotlin_package),
        ("kompoz", &kompoz),
        ("kompoz_platform", &platform),
        ("workspace", &workspace),
        ("version", &version),
    ];
    write(&dir.join("Cargo.toml"), fill(CARGO_TOML, &values)?.as_bytes())?;
    write(&dir.join("build.rs"), fill(BUILD_RS, &values)?.as_bytes())?;
    write(&dir.join("src/main.rs"), fill(MAIN_RS, &values)?.as_bytes())?;
    if o.kotlin {
        write(&dir.join("src/lib.rs"), fill(LIB_KOTLIN, &values)?.as_bytes())?;
        write(&dir.join("src/app.kt"), fill(APP_KT, &values)?.as_bytes())?;
    } else {
        write(&dir.join("src/lib.rs"), fill(LIB_RUST, &values)?.as_bytes())?;
    }
    for size in [16, 32, 48, 256] {
        write(&dir.join(format!("icons/icon-{size}.png")), &png::encode(&icon(size)))?;
    }
    write(
        &dir.join(".gitignore"),
        b"/target\n/android/.gradle\n/android/build\n/android/app/build\n/android/local.properties\n",
    )?;
    if !member && !o.git && root.join("Cargo.lock").is_file() {
        std::fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?;
    }
    let mut config = String::new();
    if !member && !o.git {
        config.push_str(&format!(
            "[alias]\n# KompozR's tasks for this app (its packages: `cargo kompoz package linux --manifest-path Cargo.toml`).\n\
             kompoz = [\"run\", \"--manifest-path\", \"{}\", \"--\"]\n",
            toml_text(&root.join("xtask/Cargo.toml").to_string_lossy().replace('\\', "/"))
        ));
    }
    if o.web && !member {
        if config.is_empty() {
            config.push_str("[alias]\n");
        }
        config.push_str(
            "# The web's check (wasm32-unknown-unknown), as KompozR's: std rebuilt with unwinding (Kotlin's exceptions and\n\
             # jumps unwind), the standard exception-handling instructions: `cargo +nightly check-web`.\n\
             check-web = [\"check\", \"--target\", \"wasm32-unknown-unknown\", \"-Zbuild-std=std,panic_unwind\", \"--config\", \
             \"target.wasm32-unknown-unknown.rustflags = ['-Cpanic=unwind', '-Cllvm-args=-wasm-use-legacy-eh=false']\"]\n",
        );
    }
    if !config.is_empty() {
        write(&dir.join(".cargo/config.toml"), config.as_bytes())?;
    }
    if o.android {
        android_project(&root, &dir, &values, &o.name, &id)?;
    }
    write(&dir.join("README.md"), readme(&o, &title, &id, &root, member).as_bytes())?;
    println!("new: {} ({}, {id}) in {}", title, if o.kotlin { "Kotlin's syntax" } else { "Rust's" }, dir.display());
    println!("new: cd {} && cargo run", dir.display());
    Ok(())
}

/// The Android Gradle project (android/): the showcase's, its workspace the app's folder and its crate the app's.
fn android_project(root: &Path, dir: &Path, values: &[(&str, &str)], package: &str, id: &str) -> Result<(), String> {
    let android = dir.join("android");
    let showcase = root.join("examples/showcase/android");
    // (the template's head, then the showcase's KompozR modules block: the app's crate its own, its manifest beside)
    let at = SHOWCASE_SETTINGS.find("// The app's crate").ok_or(
        "the showcase's settings.gradle.kts no longer holds `// The app's crate`: xtask/src/new.rs follows it",
    )?;
    let mut modules = replaced(&SHOWCASE_SETTINGS[at..], ".orElse(\"showcase\")", &format!(".orElse(\"{package}\")"))?;
    modules = replaced(&modules, "rootDir.resolve(\"../../../Cargo.toml\")", "rootDir.resolve(\"../Cargo.toml\")")?;
    modules = replaced(&modules, "KompozR's\n// workspace, three folders up.", "the app's,\n// beside this folder.")?;
    modules = replaced(
        &modules,
        " The same block is in the settings `cargo xtask new --android` writes.",
        " (KompozR's examples' settings have the same block.)",
    )?;
    let settings = fill(SETTINGS_GRADLE, values)? + &modules;
    write(&android.join("settings.gradle.kts"), settings.as_bytes())?;
    write(&android.join("build.gradle.kts"), ROOT_GRADLE.as_bytes())?;
    // (cargo-ndk's profile `android`: KompozR's, or the app's own [profile.android] where it is a workspace)
    write(&android.join("gradle.properties"), GRADLE_PROPERTIES.as_bytes())?;
    let mut app = replaced(APP_GRADLE, "rootProject.file(\"../../..\")", "rootProject.file(\"..\")")?;
    // (the package's name: cargo's `-p` takes it as it is, `my-app`; its library is `libmy_app.so`)
    app = replaced(&app, ".orElse(\"showcase\")", &format!(".orElse(\"{package}\")"))?;
    app = replaced(&app, "namespace = \"dev.kompozr.showcase\"", &format!("namespace = \"{id}\""))?;
    app = replaced(&app, "appId ?: \"dev.kompozr.showcase\"", &format!("appId ?: \"{id}\""))?;
    app = replaced(
        &app,
        "if (appId == null && rustCrate != \"showcase\") applicationIdSuffix = \".$rustLibrary\"\n",
        "",
    )?;
    app = replaced(
        &app,
        ".orElse(\"KompozR\")",
        &format!(".orElse(\"{}\")", values.iter().find(|(k, _)| *k == "title").map_or("", |(_, v)| v)),
    )?;
    write(&android.join("app/build.gradle.kts"), app.as_bytes())?;
    let main = android.join("app/src/main");
    write(&main.join("AndroidManifest.xml"), fill(MANIFEST_XML, values)?.as_bytes())?;
    let kotlin_dir = id.split('.').fold(main.join("kotlin"), |d, p| d.join(p));
    write(&kotlin_dir.join("MainActivity.kt"), fill(MAIN_ACTIVITY, values)?.as_bytes())?;
    write(&main.join("res/values/themes.xml"), THEMES.as_bytes())?;
    write(&main.join("res/values-night/themes.xml"), THEMES_NIGHT.as_bytes())?;
    for (folder, size) in [
        ("mipmap-mdpi", 48),
        ("mipmap-hdpi", 72),
        ("mipmap-xhdpi", 96),
        ("mipmap-xxhdpi", 144),
        ("mipmap-xxxhdpi", 192),
    ] {
        write(&main.join("res").join(folder).join("ic_launcher.png"), &png::encode(&icon(size)))?;
    }
    // (the Gradle wrapper: the showcase's, its jar copied as it is)
    for file in
        ["gradlew", "gradlew.bat", "gradle/wrapper/gradle-wrapper.jar", "gradle/wrapper/gradle-wrapper.properties"]
    {
        crate::package::copy(&showcase.join(file), &android.join(file))?;
    }
    Ok(())
}

fn readme(o: &Options, title: &str, id: &str, root: &Path, member: bool) -> String {
    let ui = if o.kotlin { "src/app.kt (Kotlin's syntax, as Compose writes it)" } else { "src/lib.rs (Rust's syntax)" };
    let mut text = format!(
        "# {title}\n\nA KompozR app. Its UI: {ui}; its program: src/main.rs.\n\n```sh\ncargo run\n\
         KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT=\"wait 30; shot shot.png; quit\" cargo run   # without a display\n```\n\n\
         ## Packages\n\nIts id is `{id}` (Cargo.toml's `[package.metadata.kompoz]`, with its name, icons and menu \
         categories): make it yours before you ship. From KompozR's checkout{}:\n\n```sh\n",
        if member { "" } else { " (or `cargo kompoz …` here, where kompoz is a path)" }
    );
    let manifest =
        if member { format!("--package {}", o.name) } else { "--manifest-path <this folder>/Cargo.toml".into() };
    for platform in ["linux", "windows", "macos", "android", "web"] {
        text.push_str(&format!("cargo xtask package {platform} {manifest}\n"));
    }
    text.push_str(&format!(
        "```\n\nLinux: a .tar.gz, an AppImage, a Flatpak; Windows: a .zip; macOS: a .app (zip, dmg); Android: an APK{}; \
         the web: a static page (zip). KompozR: {}\n",
        if o.android { " (android/, its Gradle project)" } else { " (`cargo xtask new --android` writes its Gradle project)" },
        root.display()
    ));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_read() {
        let o = parse_options(&["my-app", "--rust", "--path", "/tmp/x", "--android", "--git"]).unwrap();
        assert_eq!(o.name, "my-app");
        assert!(!o.kotlin && o.android && o.git && !o.web);
        assert_eq!(o.path, Some(PathBuf::from("/tmp/x")));
        assert!(parse_options(&["My App"]).is_err());
        assert!(parse_options(&["kompoz"]).is_err());
        assert!(parse_options(&["1app"]).is_err());
        assert!(parse_options(&[]).is_err());
        assert!(parse_options(&["a", "b"]).is_err());
    }

    #[test]
    fn templates_are_filled() {
        assert_eq!(fill("{{a}}-{{b}}", &[("a", "1"), ("b", "2")]).unwrap(), "1-2");
        assert!(fill("{{a}}{{c}}", &[("a", "1")]).is_err());
        assert_eq!(title_of("my-notes_app"), "My Notes App");
        assert_eq!(relative(Path::new("/w/crates"), Path::new("/w/examples/app")), PathBuf::from("../../crates"));
    }

    #[test]
    fn the_showcases_gradle_files_are_still_as_new_reads_them() {
        let root = crate::workspace();
        let dir = std::env::temp_dir().join(format!("kompoz-new-android-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let values =
            [("name", "my-app"), ("crate", "my_app"), ("title", "My App"), ("kotlin_package", "com.example.my_app")];
        android_project(&root, &dir, &values, "my-app", "com.example.my_app").unwrap();
        let app = std::fs::read_to_string(dir.join("android/app/build.gradle.kts")).unwrap();
        assert!(app.contains("namespace = \"com.example.my_app\"") && app.contains(".orElse(\"my-app\")"));
        let settings = std::fs::read_to_string(dir.join("android/settings.gradle.kts")).unwrap();
        assert!(settings.contains("rootProject.name = \"my-app\"") && settings.contains(".orElse(\"my-app\")"));
        assert!(settings.contains("rootDir.resolve(\"../Cargo.toml\")") && settings.contains("kompozrModules"));
        assert!(!settings.contains("showcase"), "{settings}");
        assert!(dir.join("android/app/src/main/kotlin/com/example/my_app/MainActivity.kt").is_file());
        assert!(dir.join("android/gradle/wrapper/gradle-wrapper.jar").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_icon_is_a_rounded_square() {
        let picture = icon(32);
        let alpha = |x: usize, y: usize| picture.rgba[(y * 32 + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(16, 2), 255);
        // (the ring white, the middle the purple)
        assert_eq!(&picture.rgba[(16 * 32 + 16) * 4..(16 * 32 + 16) * 4 + 1], &[0x7f - 20]);
    }
}
