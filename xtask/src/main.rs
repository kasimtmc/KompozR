//! KompozR's development tasks, run as `cargo xtask <task>` (the alias in `.cargo/config.toml`):
//!
//! ```text
//! cargo xtask shaders [crate…]   compile the shaders of every crate that has them (<crate>/shaders/*.slang:
//!                                kompoz-gpu's, kompoz-video's), or of the crates named (a package or a crate's
//!                                directory), and write what they compile to (<crate>/src/shaders/generated)
//! cargo xtask shaders --check [crate…]  compile them and fail if what is committed differs (CI)
//! cargo xtask wayland            generate the Wayland protocols' Rust from their XML
//! cargo xtask wayland --check    generate it and fail if what is committed differs (CI)
//! cargo xtask kotlin-index         write the API index's fragments (each package's kompoz-index/) and the umbrella's
//!                                  libraries table, prelude picks and feature markers from the sources
//! cargo xtask kotlin-index --check build it and fail if what is committed differs (CI)
//! cargo xtask material3-tokens   convert material3's design tokens (its sources jar's tokens/*.kt) to Rust
//! cargo xtask material3-strings  convert material3's texts (Compose for desktop's l10n) to Rust data
//! cargo xtask adaptive-strings   convert material3-adaptive's layout texts (Compose for desktop's l10n) likewise
//! cargo xtask compose-ui-strings Compose ui's translated accessibility texts (its aar's res) for Android and kompoz-ui
//! cargo xtask material-icons     convert the material icons' Kotlin (core's) to their crate's data
//!                                (each of the four with --check: convert and compare where the jar is, else skip)
//! cargo xtask showcase-shots compare|reference …
//!                                the showcase's shots against its approved pictures (or written anew as
//!                                them): builds the showcase (release) and runs its showcase-shots with the rest
//!                                (examples/showcase, shots.rs)
//! cargo xtask android build|install|shots|compare|a11y|ci-emulator|foreground|latency|cold-start …
//!                                the showcase on Android: its APK built (Gradle offline, the library by
//!                                cargo-ndk), installed, run by a script on a device or emulator, its shots pulled
//!                                and compared with its headless run's on the device, its accessibility probed; CI's
//!                                emulator checks (ci.rs); the phones' foreground guard, frame latency and cold
//!                                start (phone.rs) (android.rs)
//! cargo xtask web-gpu-test [-p <package>] [--firefox|--webkit] [--gpu] [--release] [names…]
//!                                kompoz-gpu's GPU tests in a headless browser on WebGPU (Chrome's SwiftShader, the
//!                                GPU with --gpu, Firefox, WebKit), built for the web on its nightly (web_gpu_test.rs)
//! cargo xtask web test [--firefox|--webkit] [--gpu] [--release] [apps…]
//!                                the Counter's and the showcase's scripted shots in a headless browser against
//!                                their headless native runs' (web.rs)
//! cargo xtask tzdata [--check]   the web's time zone database from /usr/share/zoneinfo (tzdata.rs)
//! cargo xtask cldr-relative-time [--check]  CLDR's relative times ("5 minutes ago") from the system's ICU data, for
//!                                 kompoz-ui's DateUtils (cldr_relative_time.rs)
//! cargo xtask hyphen-patterns [--check | --import <aosp> <hyph-utf8>]
//!                                kompoz-hyphenation-patterns' minikin .hyb files (mk_hyb_file.py's conversion), its
//!                                languages' Rust, features and notices from its sources; --import copies the
//!                                sources from AOSP's hyphenation-patterns and hyph-utf8 (hyphen_patterns.rs)
//! cargo xtask new | package | windows-dist | dev | check | preview | web build|serve …
//!                                the app-facing commands: run by the kompoz tool (its own repository, pinned in
//!                                xtask/kompoz-tool.toml), each as `kompoz <command>` takes it, on this workspace's
//!                                apps (the showcase where none is named) (tool.rs)
//! cargo xtask tool install | test [cargo test's arguments]
//!                                the pinned kompoz tool installed, or its tests run on this checkout (tool.rs)
//! cargo xtask docs [--check]    the guide's pages and the READMEs: their quoted examples written from the files
//!                                CI compiles (docs/guide/examples), each example's Kotlin and Rust twins, its
//!                                pages in both languages and its use of no deprecated API checked (docs.rs)
//! cargo xtask features [--check] [--list] [--chunk K/N]
//!                                the umbrella's features: the manifests' rules (`--check`), then the matrix — the
//!                                core, each feature alone, the key combinations, `full`, the examples, a missing
//!                                feature's messages (features.rs)
//! cargo xtask budgets [--check | --size [--update] | --apk [--update]]
//!                                the budgets of xtask/budgets.txt: the crates the counter example and the core
//!                                build; with `--size` the counter's stripped release binary against its target's
//!                                budget and tolerance, the build time a failure when its excess is repeated; with
//!                                `--apk` the counter's release APKs, with Gradle and without (budgets.rs)
//! cargo xtask affected [--base <ref> | --files <path>… | --full [--why <text>]] [--json] [--github-output <file>]
//!                                change-based CI: the packages a change touches and affects, and the jobs that
//!                                must run for it, from one table of what each job covers (affected.rs)
//! cargo xtask components-list [--check]
//!                                docs/components.md (and .tr.md): every composable, modifier and state function,
//!                                from the API index (components_list.rs)
//! cargo xtask catalog [--check]  docs/catalog.md (and .tr.md): the core and every library (its feature, crates,
//!                                Rust paths and Kotlin packages, counterparts, what it turns on, the prelude, its
//!                                submodules, Android modules and permissions, system libraries, the guide's
//!                                chapter), from the manifests, the umbrella's table and sources, the API index
//!                                (catalog.rs)
//! cargo xtask android-packages [--check]
//!                                the Android parts' Kotlin packages (`dev.kompozr`, `dev.kompozr.<library>`) and
//!                                the classes the Rust side names, checked (android_packages.rs)
//! cargo xtask new <name> [--kotlin | --rust] [--path <dir>] [--git] [--android] [--web]
//!                                a new app's crate: its manifest, its UI (a .kr file or Rust), its icons and Windows
//!                                resources, its package metadata; its Android project and web page with the
//!                                options (new.rs)
//! cargo xtask check [-p <package> | <dir>]… [-- <cargo check's arguments>…]
//!                                a package's cargo check with rustc's errors and warnings on its Kotlin's lines
//!                                (.kr files, kompoz! blocks), rustc's way, the Rust's place a note; kompoz-lsp's
//!                                mapping, `kompoz-lsp --check` (check.rs)
//! cargo xtask versions [--check | --set <core|library|crate> <version> | --propose [--base <tag>] [--write]]
//!                                the packages' versions and what each declares of the core it works with
//!                                ([package.metadata.kompoz]), the requirements of their dependencies on each other,
//!                                the tested set and the compatibility matrix, written or checked (versions.rs); with
//!                                `--propose` the next release's versions: each unit (the core, each library, each
//!                                crate of no library, kompoz-lsp) changed since the last release (`--base`) and its
//!                                semver step from its files and the API checks, set with `--write`
//!                                (versions/propose.rs)
//! cargo xtask compat [--list] [--all]
//!                                the compatibility matrix's pairs built: the releases' packages with the
//!                                workspace's core and the workspace's with the releases' cores (compat.rs)
//! cargo xtask api [--base <tag>] [--list]
//!                                the API-break check: every package's public API under each feature set of the
//!                                umbrella's matrix against the last release's (rustdoc's JSON on the pinned
//!                                nightly), the breaks acknowledged in xtask/api-breaks.txt or deprecated in the
//!                                release, a breaking version for a package with breaks (api.rs)
//! cargo xtask semver [--base <tag>] [--list]
//!                                cargo-semver-checks' lints (auto traits, exhaustiveness, sealed traits, …) on the
//!                                api check's rustdoc JSON of both trees per package configuration, their breaks
//!                                acknowledged in xtask/api-breaks.txt as the api check's (needs cargo-semver-checks;
//!                                api/semver.rs)
//! cargo xtask msrv [--check]     the minimum Rust version: the workspace's `rust-version` against what its
//!                                dependencies declare, every package inheriting it, the docs saying it (msrv.rs)
//! cargo xtask manifests [--check | --keys]
//!                                every package's [package.metadata.kompoz] against the manifest standard
//!                                (kompoz-api-index's `manifest`: an app's keys, a KompozR package's), the files an
//!                                app's names, the reference's pages naming every key (manifests.rs)
//! cargo xtask publish --list | --dry-run [--verify] | --yes [--from <crate>]
//!                                the packages on crates.io in dependency order: what would be published checked
//!                                (nothing published), or published by a maintainer's decision (publish.rs)
//! cargo xtask fuzz list | run [<target>… | --group <group>… | --all] [--time <seconds>] [-- <libFuzzer's args>]
//!                                the fuzz targets of fuzz/ (cargo-fuzz on nightly) run one at a time for a bounded
//!                                time each, seeded from the test fixtures; `--check`: the list against
//!                                fuzz/Cargo.toml (fuzz.rs)
//! cargo xtask downstream [--features <a,b,…>] [--keep]
//!                                KompozR compiled as an app's downloaded dependency: its files where cargo keeps a
//!                                git checkout, an app using the umbrella there checked with an empty target
//!                                directory outside it and an empty temporary directory (downstream.rs)
//! cargo xtask local-tests [tray | webview | gradle]… [--list]
//!                                the tests CI runs on real displays, engines and build tools — the tray's, the
//!                                WebView's engine, the Android build by Gradle — run here as CI runs them where
//!                                the machine has what they need, each skipped otherwise, what is missing said
//!                                (local_tests.rs)
//! ```
//!
//! Std, and syn to read Rust sources (the workspace's own, already built for its macros): building the workspace
//! needs none of the tools a task runs, only running it does.

// (the API index's text format, shared with kompoz-macros, which reads it)
mod adaptive_strings;
mod affected;
mod android;
mod android_packages;
mod api;
#[path = "../../crates/core/kompoz-macros/src/api_index.rs"]
mod api_index;
// ((stage 20) where a call's trailing closure goes, shared with kompoz-macros, whose builders send it there)
mod bidi;
mod budget_history;
mod budgets;
mod catalog;
mod ci_times;
mod cldr_relative_time;
mod compat;
mod components_list;
mod compose_l10n;
mod compose_sources;
mod compose_ui_strings;
mod devtools;
mod docs;
mod downstream;
mod drive;
mod features;
mod fuzz;
mod hyphen_patterns;
mod kotlin_index;
mod libraries;
mod local_tests;
mod manifests;
mod material3_strings;
mod material3_tokens;
mod material_icons;
mod msrv;
mod publish;
mod reachable;
mod shaders;
mod tool;
#[path = "../../crates/core/kompoz-macros/src/trailing.rs"]
mod trailing;
mod tzdata;
mod versions;
mod wayland;
mod web;
mod web_gpu_test;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask shaders [--check] [crate…] | cargo xtask wayland [--check] | cargo xtask kotlin-index \
                     [--check] | cargo xtask material3-tokens [--check] | cargo xtask material3-strings [--check] | \
                     cargo xtask adaptive-strings [--check] | cargo xtask compose-ui-strings [--check] | cargo xtask material-icons [--check] | cargo xtask \
                     showcase-shots compare [--showcase <binary>] [--out <dir>] | cargo xtask showcase-shots reference \
                     [--note <text>] | cargo xtask docs [--check] | cargo xtask features [--check] [--list] [--chunk K/N] | cargo xtask \
                     budgets [--check | --size [--update] | --apk [--update]] | cargo xtask affected [--base <ref> | --files <path>… | --full [--why <text>]] [--json] [--github-output <file>] | cargo xtask components-list [--check] | cargo xtask catalog [--check] | cargo xtask android-packages [--check] | cargo xtask web-gpu-test [-p <package>] [--firefox|--webkit] [--gpu] [--release] \
                     [names…] | cargo xtask android build|install|shots|compare|a11y|ci-emulator|… (cargo xtask \
                     android for its usage) | cargo xtask web test [--firefox|--webkit] [--gpu] [--release] [apps…] \
                     | cargo xtask tzdata [--check] | cargo xtask cldr-relative-time [--check] | cargo xtask hyphen-patterns [--check | --import <aosp> <hyph-utf8>] | cargo xtask new|package|windows-dist|dev|check|preview|web \
                     build|serve … (the kompoz tool's commands: `kompoz <command> --help`) | cargo xtask tool \
                     install|test … | cargo xtask versions [--check | --set <what> <version> | --propose [--base <tag>] [--write]] | cargo xtask compat \
                     [--list] [--all] | cargo xtask publish --list | --dry-run [--verify] | --yes [--from <crate>] | cargo xtask fuzz list | run … | --check (cargo \
                     xtask fuzz for its usage) | cargo xtask local-tests [tray | webview | gradle]… [--list] | cargo xtask downstream \
                     [--features <a,b,…>] [--keep]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["shaders", rest @ ..] if rest.iter().filter(|a| **a == "--check").count() <= 1 => {
            let crates: Vec<&str> = rest.iter().copied().filter(|a| *a != "--check").collect();
            shaders::run(&workspace(), rest.contains(&"--check"), &crates)
        }
        ["wayland"] => wayland::run(&workspace(), false),
        ["wayland", "--check"] => wayland::run(&workspace(), true),
        ["kotlin-index"] => kotlin_index::run(&workspace(), false),
        ["kotlin-index", "--check"] => kotlin_index::run(&workspace(), true),
        ["material3-tokens"] => material3_tokens::run(&workspace(), false),
        ["material3-tokens", "--check"] => material3_tokens::run(&workspace(), true),
        ["material3-strings"] => material3_strings::run(&workspace(), false),
        ["material3-strings", "--check"] => material3_strings::run(&workspace(), true),
        ["adaptive-strings"] => adaptive_strings::run(&workspace(), false),
        ["adaptive-strings", "--check"] => adaptive_strings::run(&workspace(), true),
        ["compose-ui-strings"] => compose_ui_strings::run(&workspace(), false),
        ["compose-ui-strings", "--check"] => compose_ui_strings::run(&workspace(), true),
        ["material-icons"] => material_icons::run(&workspace(), false),
        ["material-icons", "--check"] => material_icons::run(&workspace(), true),
        ["showcase-shots", rest @ ..] => showcase_shots(rest),
        ["web-gpu-test", rest @ ..] => web_gpu_test::run(&workspace(), rest),
        ["android", rest @ ..] => android::run(&workspace(), rest),
        ["web", verb @ ("build" | "serve"), rest @ ..] => tool::run(&workspace(), "web", &[&[*verb], rest].concat()),
        ["web", rest @ ..] => web::run(&workspace(), rest),
        ["cldr-relative-time"] => cldr_relative_time::run(&workspace(), false),
        ["cldr-relative-time", "--check"] => cldr_relative_time::run(&workspace(), true),
        ["tzdata"] => tzdata::run(&workspace(), false),
        ["tzdata", "--check"] => tzdata::run(&workspace(), true),
        ["hyphen-patterns", rest @ ..] => hyphen_patterns::run(&workspace(), rest),
        ["windows-dist", rest @ ..] => tool::run(&workspace(), "windows-dist", rest),
        ["package", rest @ ..] => tool::run(&workspace(), "package", rest),
        ["new", rest @ ..] => tool::run(&workspace(), "new", rest),
        ["tool", rest @ ..] => tool::tool(&workspace(), rest),
        ["docs"] => docs::run(&workspace(), false),
        ["docs", "--check"] => docs::run(&workspace(), true),
        ["features", rest @ ..] => features::run(&workspace(), rest),
        ["affected", rest @ ..] => affected::run(&workspace(), rest),
        ["budgets", rest @ ..] => budgets::run(&workspace(), rest),
        ["components-list"] => components_list::run(&workspace(), false),
        ["components-list", "--check"] => components_list::run(&workspace(), true),
        ["catalog"] => catalog::run(&workspace(), false),
        ["catalog", "--check"] => catalog::run(&workspace(), true),
        ["android-packages"] | ["android-packages", "--check"] => android_packages::run(&workspace()),
        ["dev", rest @ ..] => tool::run(&workspace(), "dev", rest),
        ["preview", rest @ ..] => tool::run(&workspace(), "preview", rest),
        ["check", rest @ ..] => tool::run(&workspace(), "check", rest),
        ["versions", rest @ ..] => versions::run(&workspace(), rest),
        ["api", rest @ ..] => api::run(&workspace(), rest),
        ["semver", rest @ ..] => api::semver::run(&workspace(), rest),
        ["msrv", rest @ ..] => msrv::run(&workspace(), rest),
        ["manifests", rest @ ..] => manifests::run(&workspace(), rest),
        ["compat", rest @ ..] => compat::run(&workspace(), rest),
        ["publish", rest @ ..] => publish::run(&workspace(), rest),
        ["fuzz", rest @ ..] => fuzz::run(&workspace(), rest),
        ["local-tests", rest @ ..] => local_tests::run(&workspace(), rest),
        ["downstream", rest @ ..] => downstream::run(&workspace(), rest),
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// `cargo xtask showcase-shots …`: the showcase and its showcase-shots built (release: lavapipe draws hundreds of
/// pages) and run with `args`.
fn showcase_shots(args: &[&str]) -> Result<(), String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    // (both binaries: compare runs the showcase beside showcase-shots)
    let built = std::process::Command::new(&cargo)
        .current_dir(workspace())
        .args(["build", "--release", "-p", "showcase", "--bins"])
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !built.success() {
        return Err(format!("building the showcase: {built}"));
    }
    let status = std::process::Command::new(cargo)
        .current_dir(workspace())
        .args(["run", "--release", "-p", "showcase", "--bin", "showcase-shots", "--"])
        .args(args)
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("showcase-shots: {status}")) }
}

/// The workspace's root (this package is its `xtask/`).
fn workspace() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().map(PathBuf::from).unwrap_or(manifest)
}

/// The folders of KompozR's crates, relative to the workspace's root (stage 20 U13): the core every app gets and the
/// add-on libraries. (The language server is `editors/kompoz-lsp`, beside the editors' plugins that start it.)
const CRATE_GROUPS: [&str; 2] = ["crates/core", "crates/libs"];

/// Every crate's folder in [`CRATE_GROUPS`] (`root/crates/core/kompoz-ui`, …), sorted by the crate's folder name.
fn crate_dirs(root: &std::path::Path) -> Result<Vec<PathBuf>, String> {
    let mut dirs = Vec::new();
    for group in CRATE_GROUPS {
        let entries = std::fs::read_dir(root.join(group)).map_err(|e| format!("{group}: {e}"))?;
        dirs.extend(entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()));
    }
    dirs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(dirs)
}

/// Writes a generator's files (name → text) into `dir` (relative to `root`), deleting the files there it no longer
/// makes; with `check`, only compares and fails on a difference.
fn write_generated(
    root: &std::path::Path,
    dir: &str,
    files: &std::collections::BTreeMap<String, String>,
    check: bool,
    task: &str,
) -> Result<(), String> {
    use std::fs;
    let full = root.join(dir);
    let existing: Vec<String> = fs::read_dir(&full)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    let stale: Vec<&String> = existing.iter().filter(|n| !files.contains_key(*n)).collect();
    let changed: Vec<&String> = files
        .iter()
        .filter(|(n, t)| fs::read_to_string(full.join(n)).ok().as_deref() != Some(t.as_str()))
        .map(|(n, _)| n)
        .collect();
    if check {
        if stale.is_empty() && changed.is_empty() {
            println!("{task}: up to date");
            return Ok(());
        }
        for n in changed.iter().chain(&stale) {
            eprintln!("out of date: {dir}/{n}");
        }
        return Err(format!("run `cargo xtask {task}` and commit what it writes"));
    }
    fs::create_dir_all(&full).map_err(|e| format!("{}: {e}", full.display()))?;
    for n in &stale {
        fs::remove_file(full.join(n)).map_err(|e| format!("{dir}/{n}: {e}"))?;
        println!("deleted {dir}/{n}");
    }
    for n in &changed {
        fs::write(full.join(n), &files[*n]).map_err(|e| format!("{dir}/{n}: {e}"))?;
        println!("wrote {dir}/{n}");
    }
    Ok(())
}
