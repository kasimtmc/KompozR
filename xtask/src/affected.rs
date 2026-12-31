//! (stage 20) `cargo xtask affected [--base <ref> | --files <path>… | --full [--why <text>]] [--json]
//! [--github-output <file>]`: which packages a change touches, which packages that affects, and which of CI's jobs
//! must run for it.
//!
//! - The touched files: `--base <ref>`'s (`git diff --name-only` from the merge base of `<ref>` and `HEAD`, the
//!   working tree's changes and untracked files included), or `--files`' list.
//! - A file belongs to the package whose folder holds it (the deepest one, `cargo metadata --offline --no-deps`), or
//!   to a package that reads it from another's folder (`#[path = "../../…"]`, `include_str!`/`include_bytes!`, a
//!   path joined to `CARGO_MANIFEST_DIR`: [`cross_reads`]). Those packages are the changed ones.
//! - Outside the packages: [`EVERYTHING`]'s files (the workflow, the root manifest and lock file, the toolchain,
//!   `.cargo/`, …) mean everything, [`DOCS`]' the docs checks only, [`NOTHING`]'s no job; a job's own files are in
//!   its [`Covers::Files`]. A file no rule names means everything (a new kind of file is tested until a rule says
//!   otherwise).
//! - The affected packages: those whose build has a changed package — the package with all its features and its
//!   dev-dependencies, its dependencies with the features they are asked for (cargo's own rule, `dep:`, `a/b`, `a?/b`
//!   and implicit features; every target's dependencies) — so a library's change affects the umbrella and the apps
//!   that enable it, not an app that doesn't.
//! - A change of the core (the umbrella's own build, no feature: [`CORE_ROOT`]) or of xtask means everything.
//! - The jobs: [`JOBS`], one table, what each tests or builds (from its steps in ci.yml: every `-p`, example and
//!   xtask command that builds an app; `--check` holds the table to them); a job runs if one of its entries holds.
//!   - A job runs when a package it tests or builds is affected, on the job's own platform (its build of the package
//!     follows that target's dependencies: [`cfg_holds`]). The gpu and web-gpu jobs render the showcase, which shows
//!     every library: a library's change runs them, and their approved pictures catch its broken look.
//!   - The OS jobs (Windows, macOS, Android and its emulator, cross, the Linux display, the packages) are selected by
//!     their platform instead ([`Covers::Carries`]): a changed package carrying that OS's code ([`PLATFORMS`], checked
//!     against the code by `--check`; the core carries every one), or a file of their own. Their tested sets are still
//!     declared and checked, but don't select them. A library without an OS's code compiles to the same code on
//!     every OS (the linux job tests it, the gpu and web-gpu jobs render it); what differs by OS — fonts, the GPU
//!     backend, windowing — is the core's or a platform library's, and a change there runs these jobs.
//!   - A step over the affected packages on another platform (`$CARGO_ARGS`: [`Covers::Workspace`]) tests them all
//!     when its job runs.
//!
//! - A change of the CI's Rust toolchain ([`TOOLCHAIN_PINS`]: ci.yml's `RUST_STABLE`, `RUST_NIGHTLY`, the MSRV and
//!   the jobs' own nightlies) means everything, said as such (with `--base`: the pins at the merge base against the
//!   working tree's). `--check` holds every toolchain step of every workflow to those pins ([`toolchain_errors`]):
//!   `dtolnay/rust-toolchain@master` with `toolchain: ${{ env.<pin> }}`, one nightly everywhere, the other
//!   workflows' pins ci.yml's (release.yml's, the weekly Miri's and fuzzing's), xtask's own nightlies the same.
//!
//! (the user's decision of 2026-12-30) The full CI runs before a release (a run by hand with `selection=full`), on the
//! weekly schedule, on a tag and on a toolchain change; a branch's run, a pull request's and a push to main's are
//! their change's. CI asks for `--full --why <text>` then: every job, every package. The output
//! is text, or JSON (`--json`), and GitHub Actions' outputs (`--github-output "$GITHUB_OUTPUT"`): `full`, `jobs` and
//! `packages` (JSON arrays: `contains(fromJSON(needs.changes.outputs.jobs), 'linux')`), `cargo-args` (`--workspace`
//! or `-p a -p b …`) and `cargo-args-no-showcase` (the same without the showcase, which the Windows job tests apart).

use kompoz_api_index::json::{self, Json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The package whose default build is the core: a change to one of its crates is a change to everything.
pub(crate) const CORE_ROOT: &str = "kompoz";
/// Packages whose change means everything besides the core's (CI's own tasks and checks).
const EVERYTHING_PACKAGES: &[&str] = &["xtask"];

/// Files outside the packages that mean everything: how everything is built and checked.
pub(crate) const EVERYTHING: &[&str] = &[
    ".github/workflows/ci.yml",
    ".github/actions/**",
    ".github/compose-sources.sha256",
    ".cargo/**",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "clippy.toml",
    ".gitattributes",
];
/// The workflow whose jobs [`JOBS`] are.
pub(crate) const CI: &str = ".github/workflows/ci.yml";
/// The release's workflow, built with CI's toolchain (both of its pins).
const RELEASE: &str = ".github/workflows/release.yml";
/// The CI's Rust toolchains: ci.yml's environment keys that pin them (its workflow's `RUST_STABLE` and
/// `RUST_NIGHTLY`, the msrv job's `MSRV` — the workspace's `rust-version`, `cargo xtask msrv --check` —, the api and
/// web jobs' names of the nightly). A change of one is a change of everything's compiler: the full CI.
pub(crate) const TOOLCHAIN_PINS: &[&str] =
    &["RUST_STABLE", "RUST_NIGHTLY", "MSRV", "KOMPOZ_API_TOOLCHAIN", "WEB_NIGHTLY", "KOMPOZ_WEB_TOOLCHAIN"];
/// The pins that name the one nightly (`RUST_NIGHTLY`'s value).
const NIGHTLY_PINS: &[&str] = &["RUST_NIGHTLY", "KOMPOZ_API_TOOLCHAIN", "WEB_NIGHTLY", "KOMPOZ_WEB_TOOLCHAIN"];
/// xtask's own nightlies, `RUST_NIGHTLY`'s too: the API check's, the web's, fuzzing's.
const XTASK_NIGHTLIES: &[(&str, &str)] = &[
    ("xtask/src/api.rs's TOOLCHAIN", crate::api::TOOLCHAIN),
    ("xtask/src/web_gpu_test.rs's WEB_NIGHTLY", crate::web_gpu_test::WEB_NIGHTLY),
    ("xtask/src/fuzz.rs's TOOLCHAIN", crate::fuzz::TOOLCHAIN),
];

/// Files outside the packages that only the docs checks read (`cargo xtask docs --check`: the guide's pages and the
/// READMEs against the guide's examples; `components-list --check`; `catalog --check`, whose chapter links read the
/// guide's pages), or no check at all but the docs': the root's
/// Markdown (README, CHANGELOG, CONTRIBUTING, PLAN), docs/ (its examples are a package: guide-examples).
pub(crate) const DOCS: &[&str] = &["docs/**", "*.md", "LICENSE", "NOTICE"];
/// Files outside the packages that no job reads: the other workflows (miri-weekly.yml and fuzz-weekly.yml run on their
/// own schedules), the fuzz targets (fuzz/: a workspace of its own, which fuzz-weekly.yml builds and runs), the install
/// scripts (a user's, by hand).
pub(crate) const NOTHING: &[&str] = &[
    ".gitignore",
    ".github/workflows/miri-weekly.yml",
    ".github/workflows/fuzz-weekly.yml",
    "fuzz/**",
    "scripts/install.sh",
    "scripts/install.ps1",
];

/// A platform: a target a job builds for, and whose code a package can carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Platform {
    Linux,
    Windows,
    Macos,
    Android,
    Web,
}

impl Platform {
    pub(crate) const ALL: [Platform; 5] = [Linux, Windows, Macos, Android, Web];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Linux => "linux",
            Windows => "windows",
            Macos => "macos",
            Android => "android",
            Web => "web",
        }
    }

    /// A `cfg` key's value on the platform's targets; `None` where they differ (the Android ABIs' arch, Windows' gnu
    /// and msvc) or for a key not known here.
    fn cfg(self, key: &str) -> Option<&'static str> {
        match (self, key) {
            (Linux, "target_os") => Some("linux"),
            (Windows, "target_os") => Some("windows"),
            (Macos, "target_os") => Some("macos"),
            (Android, "target_os") => Some("android"),
            (Web, "target_os") => Some("unknown"),
            (Windows, "target_family") => Some("windows"),
            (Web, "target_family") => Some("wasm"),
            (_, "target_family") => Some("unix"),
            (Macos, "target_vendor") => Some("apple"),
            (Web, "target_arch") => Some("wasm32"),
            _ => None,
        }
    }
}

use Platform::{Android, Linux, Macos, Web, Windows};

/// Whether a dependency's `target` (`cfg(…)` or a target triple) holds on `platform`'s targets; one it can't tell
/// (a key not known, an arch the platform's targets differ in) holds, as the dependency may be built there.
pub(crate) fn cfg_holds(target: &str, platform: Platform) -> bool {
    let target = target.trim();
    match target.strip_prefix("cfg(").and_then(|t| t.strip_suffix(')')) {
        Some(expr) => cfg_eval(expr, platform).unwrap_or(true),
        None => match platform {
            Linux => target.contains("-linux-") && !target.contains("android"),
            Windows => target.contains("-windows"),
            Macos => target.contains("-apple-"),
            Android => target.contains("android"),
            Web => target.starts_with("wasm32"),
        },
    }
}

/// A `cfg` predicate's value on the platform: `None` if not known.
fn cfg_eval(expr: &str, platform: Platform) -> Option<bool> {
    let expr = expr.trim();
    for (op, all) in [("all(", true), ("any(", false)] {
        if let Some(inner) = expr.strip_prefix(op).and_then(|e| e.strip_suffix(')')) {
            let mut unknown = false;
            for part in split_cfg_list(inner) {
                match cfg_eval(part, platform) {
                    Some(v) if v != all => return Some(v),
                    None => unknown = true,
                    _ => {}
                }
            }
            return if unknown { None } else { Some(all) };
        }
    }
    if let Some(inner) = expr.strip_prefix("not(").and_then(|e| e.strip_suffix(')')) {
        return cfg_eval(inner, platform).map(|v| !v);
    }
    match expr.split_once('=') {
        Some((key, value)) => platform.cfg(key.trim()).map(|v| v == value.trim().trim_matches('"')),
        None => match expr {
            "unix" => Some(platform.cfg("target_family") == Some("unix")),
            "windows" => Some(platform == Windows),
            _ => None,
        },
    }
}

/// A `cfg` list's predicates (`a, b(c, d), e`): split at the top level's commas.
fn split_cfg_list(list: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (i, c) in list.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&list[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&list[start..]);
    parts.into_iter().filter(|p| !p.trim().is_empty()).collect()
}

/// The platforms' code each package outside the core carries (the core's crates carry every platform; the
/// umbrella, the core's root, what is said here): its `cfg(target_os = …)` / `cfg(unix)` / wasm modules and dependencies,
/// its `android/` module, its JavaScript on the web (`[package.metadata.kompoz.web]`), its Windows resources
/// (`windows/`). A package not here carries none. `--check` checks this against the code ([`sniff_platforms`]).
pub(crate) const PLATFORMS: &[(&str, &[Platform])] = &[
    // (the umbrella: its Kotlin desktop test's shortcuts, macOS' own)
    ("kompoz", &[Macos]),
    // (unpacking: Unix's modes and links, Windows' links)
    ("kompoz-archive", &[Linux, Windows, Macos, Android]),
    ("kompoz-authentication", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-audio-tags", &[Linux, Macos, Android]),
    ("kompoz-av1", &[Linux, Windows, Android, Web]),
    ("kompoz-broadcast", &[Android]),
    // (stage 21: an intent started or resolved: Android's; the desktops and the web say they have none)
    ("kompoz-intent", &[Android]),
    ("kompoz-camera", &[Linux, Windows, Macos, Android, Web]),
    // (stage 20: the core HTTP layer brought in for its network images everywhere but the web, whose browser fetches)
    ("kompoz-coil", &[Web]),
    // (stage 20: the system's randomness — getrandom, SecRandomCopyBytes, BCryptGenRandom; not in an app's default
    // build since its WebSockets and the macros' key check are features)
    ("kompoz-crypto", &[Linux, Windows, Macos, Android]),
    ("kompoz-datastore", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-filekit", &[Linux, Windows, Macos, Android, Web]),
    // (stage 21: Unix's symbolic links, Windows' links, junctions and shortcuts)
    ("kompoz-file-links", &[Linux, Windows, Macos, Android]),
    // (stage 21: Unix's modes and owners, Windows' attribute and security descriptor)
    ("kompoz-file-permissions", &[Linux, Windows, Macos, Android]),
    ("kompoz-folder-watch", &[Linux, Windows, Macos, Android]),
    ("kompoz-gpu-gles", &[Linux, Android, Web]),
    ("kompoz-haptics", &[Linux, Macos, Android, Web]),
    // (stage 20 H2: its platform engine is each OS's client in the core, its tests run against it on each; fetch on
    // the web)
    ("kompoz-http", &[Linux, Windows, Macos, Android, Web]),
    // (stage 20 U2: each desktop's kinds and Android's; on the web its manager says it isn't supported)
    ("kompoz-updater", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-audio", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-lsp", &[Linux, Windows, Macos, Android]),
    ("kompoz-media", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-media-control", &[Linux, Windows, Macos]),
    // (the web counts a decoder's threads by the worker pool: kompoz-thread)
    ("kompoz-media-codec", &[Web]),
    ("kompoz-media-dash", &[Android]),
    // (its unit test of a file without permission: unix's modes)
    ("kompoz-media-engine", &[Linux, Macos, Android, Web]),
    ("kompoz-media-exoplayer", &[Android]),
    ("kompoz-media-hls", &[Android]),
    // (its video_surface test through OpenGL ES: kompoz-gpu-gles, a dev-dependency on Linux and Android)
    ("kompoz-media-player", &[Linux, Android]),
    ("kompoz-media-session", &[Android, Web]),
    ("kompoz-media-session-media3", &[Android]),
    ("kompoz-media-smoothstreaming", &[Android]),
    // (stage 21: its `shared-mime-info` feature reads Linux's desktop database; the table everywhere)
    ("kompoz-mime", &[Linux]),
    ("kompoz-mpv", &[Linux, Windows, Macos, Android, Web]),
    // (stage 20: the core HTTP layer and WebSockets — libcurl, WinHTTP, NSURLSession, KompozHttp and KompozWebSocket;
    // not in an app's default build, only in one that fetches)
    ("kompoz-net", &[Linux, Windows, Macos, Android]),
    // (KompozWebSocket's Gradle module, no Rust: Android's, with kompoz-net's `websocket`)
    ("kompoz-net-websocket", &[Android]),
    ("kompoz-notifications", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-open-with", &[Linux, Windows, Macos, Android]),
    // (stage 21: the desktop shell's pieces; the file manager service is Linux's session bus alone, its URIs' paths
    // Unix's bytes; the terminal spawns a Unix process group)
    ("kompoz-file-manager-service", &[Linux, Macos, Android]),
    ("kompoz-terminal", &[Linux, Windows, Macos, Android]),
    ("kompoz-wallpaper", &[Linux, Windows, Macos, Android]),
    ("kompoz-wake-lock", &[Linux, Windows, Macos, Android]),
    ("kompoz-pdf", &[Linux, Windows, Macos, Android, Web]),
    // (stage 21: the XBEL list's code everywhere, its backends Linux's, Windows', macOS's and Android's)
    ("kompoz-recent-files", &[Linux, Windows, Macos, Android]),
    ("kompoz-resources", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-scaling", &[Macos, Android, Web]),
    ("kompoz-secrets", &[Linux, Windows, Macos, Android, Web]),
    // (stage 21: no Linux backend — Linux has no share sheet —, the rest of the crate the same on every host)
    ("kompoz-share", &[Windows, Macos, Android]),
    ("kompoz-single-instance", &[Linux, Windows, Macos]),
    ("kompoz-storage-volumes", &[Linux, Windows, Macos, Android]),
    ("kompoz-test", &[Web]),
    // (a hung test's threads read: the tasks and their signals on Linux and Android, Mach's on macOS; no watchdog
    // on the web)
    ("kompoz-test-runner", &[Linux, Macos, Android, Web]),
    ("kompoz-thread", &[Web]),
    ("kompoz-trash", &[Linux, Windows, Macos, Android]),
    // (stage 21: the icon theme's lookups on Linux, a file type's icon on Windows and macOS too)
    ("kompoz-icon-theme", &[Linux, Windows, Macos]),
    // (stage 21: the shared thumbnail cache, Linux's, with code of macOS's and Android's saying they have none and
    // Windows' file URIs as GLib writes them there; the privileged helper, Linux's)
    ("kompoz-thumbnails", &[Linux, Windows, Macos, Android]),
    ("kompoz-privileged", &[Linux]),
    // (stage 21: Android's package installer, APK files and content requests)
    ("kompoz-installer", &[Android]),
    ("kompoz-apk", &[Android]),
    ("kompoz-content-picker", &[Android]),
    // (stage 21: pinned shortcuts: Android's launcher, Linux's and Windows' desktops; macOS's says it has none)
    ("kompoz-shortcuts", &[Linux, Windows, Macos, Android]),
    ("kompoz-tray", &[Linux, Windows, Macos]),
    ("kompoz-wallpaper-color-scheme", &[Linux, Windows, Android]),
    ("kompoz-pip", &[Android, Web]),
    ("kompoz-video", &[Linux, Windows, Macos, Android, Web]),
    ("kompoz-vpx", &[Web]),
    ("kompoz-web-decoder", &[Web]),
    ("kompoz-webview", &[Linux, Windows, Macos, Android, Web]),
    // The examples: their platforms' tests (the Windows, macOS and display jobs run them).
    ("counter", &[Linux, Windows, Macos]),
    ("counter-kotlin", &[Linux, Windows, Macos]),
    ("layer-panel", &[Linux, Windows, Macos]),
    ("window-frame", &[Linux, Windows, Macos]),
    ("showcase", &[Linux, Windows, Macos, Android, Web]),
    ("filekit", &[Android]),
    ("videowindow", &[Android]),
    ("webview", &[Android, Web]),
];

/// What a job tests or builds: it runs when one of its entries holds.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Covers {
    /// Every run (the selection itself, the final check).
    Always,
    /// Any affected package: the job's steps over the affected packages on Linux (or wasm32, the one 32-bit target).
    AnyPackage,
    /// A docs file touched ([`DOCS`]).
    Docs,
    /// The packages the job's steps build or test on the platform (`-p`, an example, an xtask command's app): one
    /// of them affected there (its build for the platform, with every feature and its dev-dependencies, has a changed
    /// package).
    Packages(Platform, &'static [&'static str]),
    /// The job's steps over the affected packages on the platform (`$CARGO_ARGS`, or `--workspace`), every affected
    /// package tested there when the job runs. Only OS jobs have it, selected by their [`Covers::Carries`]: this says
    /// what their steps build (`--check`).
    Workspace(Platform),
    /// An OS job's selection: a changed package carrying the platform's code ([`PLATFORMS`]; the core's crates every
    /// platform's). A job with this entry is selected by it and its [`Covers::Files`] alone: its
    /// [`Covers::Packages`], [`Covers::Workspace`] and [`Covers::Core`] say what its steps build (`--check` holds them
    /// to the steps), not when it runs. A library without the OS's code compiles to the same code on every OS (the
    /// linux job tests it, the gpu and web-gpu jobs render it); what differs by OS — fonts, the GPU backend,
    /// windowing — is the core's or a platform library's, which carry the OS's code and run the job.
    Carries(Platform),
    /// The umbrella's core alone (`-p kompoz` without features): a change to it runs everything, so this entry never
    /// selects a job by itself; it says what the steps build (`--check`).
    Core,
    /// One of these files touched (`dir/**`, `*.ext` at the root, or a path).
    Files(&'static [&'static str]),
}

/// A job of `.github/workflows/ci.yml` and what it covers. Every job of the workflow is here (a test says so).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Job {
    pub name: &'static str,
    pub covers: &'static [Covers],
}

const MIRI: &[&str] = &[
    "kompoz-runtime",
    "kompoz-av1",
    "kompoz-vpx",
    "kompoz-graphics",
    "kompoz-vorbis",
    "kompoz-mp3",
    "kompoz-flac",
    "kompoz-cpus",
];
/// The umbrella with every feature (every library) and the examples, each alone.
const FEATURES: &[&str] = &[
    "kompoz",
    "counter",
    "counter-kotlin",
    "layer-panel",
    "window-frame",
    "filekit",
    "videowindow",
    "webview",
    "showcase",
];
const NATIVE_LAYER_SCRIPT: &str = "scripts/check-native-layer.py";
const WINDOWS_CLEAR_DESKTOP: &str = "scripts/windows-clear-desktop.ps1";
/// The crates with shaders of their own (`shaders/*.slang`, compiled by `cargo xtask shaders`): the renderer's and
/// the video plug-in's.
pub(crate) const SHADER_CRATES: &[&str] = &["kompoz-gpu", "kompoz-video"];
/// The gpu job's: the renderer's and the video plug-in's goldens, the app core, the single instance's headless
/// handover and the video surface, the Counters' and the showcase's headless runs (the showcase shows every library:
/// its pages against their approved pictures).
const GPU: &[&str] = &[
    "kompoz-gpu",
    "kompoz-gpu-gles",
    "kompoz-video",
    "kompoz-platform",
    "kompoz-single-instance",
    "kompoz-media-player",
    "counter",
    "counter-kotlin",
    "showcase",
];
/// The system-facing crates the cross job checks on the other ABIs (Android's x86_64, Intel macOS).
const CROSS_ABIS: &[&str] = &[
    "kompoz-runtime",
    "kompoz-text",
    "kompoz-gpu",
    "kompoz-platform",
    "kompoz-webview",
    "kompoz-filekit",
    "kompoz-secrets",
    "kompoz-folder-watch",
    "kompoz-storage-volumes",
    "kompoz-open-with",
    "kompoz-share",
    "kompoz-trash",
    "kompoz-icon-theme",
    "kompoz-thumbnails",
    "kompoz-privileged",
    "kompoz-installer",
    "kompoz-apk",
    "kompoz-content-picker",
    "kompoz-shortcuts",
    "kompoz-terminal",
    "kompoz-wallpaper",
    "kompoz-wake-lock",
    "kompoz-recent-files",
    "kompoz-file-permissions",
    "kompoz-file-links",
    "kompoz-broadcast",
    "kompoz-intent",
    "kompoz-authentication",
    "kompoz-haptics",
    "kompoz-camera",
    "kompoz-single-instance",
    "kompoz-notifications",
    "kompoz-tray",
    "kompoz-wallpaper-color-scheme",
    "kompoz-pip",
    "kompoz-audio",
    "kompoz-datastore",
    "kompoz-pdf",
];
/// The Android apps the android job builds (Gradle: the showcase's APK, the WebView's, FileKit's and the video
/// window's checks) and the emulator runs.
const ANDROID_APPS: &[&str] = &["showcase", "webview", "filekit", "videowindow"];
/// The windows-display job's: the renderer and the video plug-in on WARP, the Counters, the showcase (its window, its
/// native video layer), the platform's windows, the media player on Media Foundation, the media controls, the
/// WebView, the file dialogs.
const WINDOWS_DISPLAY: &[&str] = &[
    "showcase",
    "kompoz-gpu",
    "kompoz-video",
    "counter",
    "counter-kotlin",
    "kompoz-platform",
    "kompoz-media",
    "kompoz-media-control",
    "kompoz-webview",
    "kompoz-filekit",
];
/// The macos-tests job's (with the affected packages): as Windows' on Metal, the video surface too.
const MACOS_TESTS: &[&str] = &[
    "kompoz-gpu",
    "kompoz-video",
    "kompoz-platform",
    "kompoz-media-player",
    "counter",
    "counter-kotlin",
    "showcase",
    "kompoz-media",
    "kompoz-media-control",
    "kompoz-webview",
    "kompoz-filekit",
];
/// The macos-display job's: the packages with display tests on macOS (the platform's windows, its assistive
/// access, the Counter's and the showcase's windows, the showcase's native video layer, the WebView, the file panels).
const MACOS_DISPLAY: &[&str] = &["kompoz-platform", "counter", "showcase", "kompoz-webview", "kompoz-filekit"];
/// The web-gpu job's in the browser: the renderer's and the video plug-in's GPU tests, the Counter and the showcase
/// (`web test`, `media-check`: its threaded decoder, kompoz-web-decoder), the WebView's check (examples/webview).
const WEB_GPU: &[&str] = &["kompoz-gpu", "kompoz-video", "counter", "showcase", "webview", "kompoz-web-decoder"];
/// What `web test` compares the browser's shots with: the same apps run natively, headless (lavapipe).
const WEB_GPU_NATIVE: &[&str] = &["counter", "showcase"];

/// The jobs that wait for every other: the check branch protection requires, and the times'.
const FINAL: &[&str] = &["ci-ok", "ci-times"];

/// CI's jobs: the one table the selection is computed from. Each says what its steps test or build (`--check` holds
/// it to ci.yml's steps: [`step_packages`]); a job runs when one of those is affected, but an OS job (one with
/// [`Covers::Carries`]) runs when a changed package carries its OS's code, or a file of its own changed.
pub(crate) const JOBS: &[Job] = &[
    Job { name: "changes", covers: &[Covers::Always] },
    // The workspace's format, generators' checks, clippy and tests (of the affected packages), budgets (the
    // counter's size: its step runs if the counter is affected).
    Job { name: "linux", covers: &[Covers::AnyPackage] },
    // `docs --check` (the guide's and READMEs' quoted examples against docs/guide/examples), `components-list
    // --check` (docs/components.md against the API index, which every package's index fragments make), `catalog
    // --check` (docs/catalog.md against every package's manifest, sources and fragment, the umbrella's table and the
    // guide's headings).
    Job { name: "docs", covers: &[Covers::AnyPackage, Covers::Docs] },
    Job { name: "linux-wpe", covers: &[Covers::Packages(Linux, &["kompoz-webview"])] },
    // (the Counter and the Kotlin Counter on Weston and Xvfb, the showcase's native video layer, the platform's display tests)
    Job {
        name: "linux-display",
        covers: &[
            Covers::Carries(Linux),
            Covers::Packages(Linux, &["counter", "counter-kotlin", "showcase", "kompoz-platform"]),
            Covers::Files(&[NATIVE_LAYER_SCRIPT]),
        ],
    },
    Job { name: "gpu", covers: &[Covers::Packages(Linux, GPU)] },
    // (the crates with .slang sources: xtask/src/shaders.rs compiles each crate's shaders/)
    Job { name: "shaders", covers: &[Covers::Packages(Linux, SHADER_CRATES)] },
    Job { name: "miri", covers: &[Covers::Packages(Linux, MIRI)] },
    // (the language server's tests; the Kotlin Counter's `cargo xtask check`, through its shadow project)
    Job { name: "lsp", covers: &[Covers::Packages(Linux, &["kompoz-lsp", "counter-kotlin"])] },
    // (the affected packages checked with the MSRV's compiler)
    Job { name: "msrv", covers: &[Covers::AnyPackage] },
    // (every package's public API against the last release's, under the umbrella's feature sets, then
    // cargo-semver-checks' lints on the same rustdoc JSON: a change to any package may change it)
    Job { name: "api", covers: &[Covers::AnyPackage] },
    Job { name: "features", covers: &[Covers::Packages(Linux, FEATURES)] },
    Job {
        name: "cross",
        covers: &[
            Covers::Carries(Windows),
            Covers::Carries(Android),
            Covers::Carries(Macos),
            Covers::Workspace(Windows),
            Covers::Workspace(Android),
            Covers::Workspace(Macos),
            Covers::Core,
            Covers::Packages(Android, CROSS_ABIS),
            Covers::Packages(Macos, CROSS_ABIS),
        ],
    },
    Job {
        name: "android",
        covers: &[
            Covers::Carries(Android),
            Covers::Workspace(Android),
            Covers::Packages(Android, ANDROID_APPS),
            // (the budgets' APKs: the counter's, with Gradle and without)
            Covers::Packages(Android, &["counter"]),
            // (the Android modules' host tests, `android unit-tests`, run with them: a module's Kotlin, its tests
            // included, is its package's, which carries Android code)
        ],
    },
    // (the android job's APKs on the emulator, the showcase's headless program for x86_64, xtask driving it)
    Job {
        name: "android-emulator",
        covers: &[
            Covers::Carries(Android),
            Covers::Packages(Android, ANDROID_APPS),
            Covers::Packages(Linux, &["xtask"]),
            // (stage 20: kompoz-audio's device test run on the emulator's AAudio, `android audio-check`)
            Covers::Packages(Android, &["kompoz-audio"]),
        ],
    },
    // Windows in four jobs side by side: clippy; the workspace's tests in three shards (the showcase's headless
    // pictures in one; the exports on Media Foundation in another); the app in real windows and Direct3D 11's WARP;
    // the showcase packaged by windows-dist.
    Job { name: "windows-clippy", covers: &[Covers::Carries(Windows), Covers::Workspace(Windows)] },
    Job {
        name: "windows-tests",
        covers: &[
            Covers::Carries(Windows),
            Covers::Workspace(Windows),
            Covers::Packages(Windows, &["showcase", "kompoz-media"]),
        ],
    },
    Job {
        name: "windows-display",
        covers: &[
            Covers::Carries(Windows),
            Covers::Packages(Windows, WINDOWS_DISPLAY),
            Covers::Files(&[NATIVE_LAYER_SCRIPT, WINDOWS_CLEAR_DESKTOP]),
        ],
    },
    Job {
        name: "windows-dist",
        covers: &[
            Covers::Carries(Windows),
            Covers::Packages(Windows, &["showcase"]),
            Covers::Files(&[WINDOWS_CLEAR_DESKTOP, "LICENSE", "NOTICE"]),
        ],
    },
    // macOS in two jobs side by side: the workspace's tests in three shards (the showcase's headless pictures in
    // one; the exports on VideoToolbox and the keychain in another); the app in real windows.
    Job {
        name: "macos-tests",
        covers: &[Covers::Carries(Macos), Covers::Workspace(Macos), Covers::Packages(Macos, MACOS_TESTS)],
    },
    Job {
        name: "macos-display",
        covers: &[
            Covers::Carries(Macos),
            Covers::Packages(Macos, MACOS_DISPLAY),
            Covers::Files(&[NATIVE_LAYER_SCRIPT, "scripts/macos-voiceover-setup.sh"]),
        ],
    },
    // The workspace for wasm32 (clippy): the one 32-bit target, where code no platform gates can still differ.
    Job { name: "web-check", covers: &[Covers::AnyPackage] },
    Job {
        name: "web-gpu",
        covers: &[
            Covers::Packages(Web, WEB_GPU),
            Covers::Packages(Linux, WEB_GPU_NATIVE),
            Covers::Files(&["scripts/web-native-check.py"]),
        ],
    },
    // (the showcase's Linux packages; `kompoz new`'s apps — the umbrella with material3, which the showcase's `full`
    // has: the showcase stands for them — made by the kompoz tool's test; the tool's pin, xtask/kompoz-tool.toml;
    // KompozR as an app's downloaded dependency from a cold start, `cargo xtask downstream`: the umbrella with
    // material3, which the showcase stands for too)
    Job {
        name: "package",
        covers: &[
            Covers::Carries(Linux),
            Covers::Packages(Linux, &["showcase"]),
            Covers::Files(&["LICENSE", "NOTICE", "xtask/kompoz-tool.toml"]),
        ],
    },
    // (by hand only, as before: the release workflow's packages, the showcase's on each platform, as a dry run)
    Job {
        name: "packages",
        covers: &[
            Covers::Carries(Linux),
            Covers::Carries(Windows),
            Covers::Carries(Macos),
            Covers::Carries(Android),
            Covers::Carries(Web),
            Covers::Packages(Linux, &["showcase"]),
            Covers::Packages(Windows, &["showcase"]),
            Covers::Packages(Macos, &["showcase"]),
            Covers::Packages(Android, &["showcase"]),
            Covers::Packages(Web, &["showcase"]),
            Covers::Files(&[".github/workflows/release.yml", "LICENSE", "NOTICE"]),
        ],
    },
    // (editors/server-lookup.json: how both editors find kompoz-lsp, the cases their tests run)
    Job { name: "vscode", covers: &[Covers::Files(&["editors/vscode-kompozr/**", "editors/server-lookup.json"])] },
    // (by hand only, as before)
    Job {
        name: "jetbrains",
        covers: &[Covers::Files(&["editors/jetbrains-kompozr/**", "editors/server-lookup.json"])],
    },
    Job { name: "ci-ok", covers: &[Covers::Always] },
    // The run's times against its kind's target (xtask/ci-times.txt), after ci-ok: a warning, a failure when repeated.
    Job { name: "ci-times", covers: &[Covers::Always] },
];

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let mut files: Option<Vec<String>> = None;
    let mut base = None;
    let mut full = false;
    let mut why_full = None;
    let mut as_json = false;
    let mut github_output = None;
    let mut times_file = None;
    let mut kind = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match *arg {
            "--base" => base = Some(*rest.next().ok_or("affected: --base needs a ref")?),
            "--full" => full = true,
            "--why" => why_full = Some(*rest.next().ok_or("affected: --why needs a text")?),
            "--check" => return check(root, &Workspace::read(root)?),
            "--json" => as_json = true,
            "--github-output" => github_output = Some(*rest.next().ok_or("affected: --github-output needs a file")?),
            "--files" => files = Some(rest.by_ref().map(|f| f.to_string()).collect()),
            "--times" => {
                times_file = Some(*rest.next().ok_or("affected: --times needs a file (gh run view --json jobs)")?)
            }
            "--kind" => kind = Some(*rest.next().ok_or("affected: --kind needs a kind")?),
            other => {
                return Err(format!(
                    "affected: unknown argument {other:?} (usage: cargo xtask affected [--base <ref> | --files \
                     <path>… | --full [--why <text>]] [--json] [--github-output <file>] | cargo xtask affected --check | cargo xtask affected \
                     --times <jobs.json> --kind <kind>)"
                ));
            }
        }
    }
    if let Some(path) = times_file {
        let run = json::parse(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)?;
        let kind = kind.ok_or("affected: --times needs --kind")?;
        let times = crate::ci_times::Times::read(root)?;
        let (report, failures) = crate::ci_times::check_run(&times, &run, kind, crate::budget_history::judge)?;
        print!("{report}");
        return if failures.is_empty() { Ok(()) } else { Err(failures.join("\n")) };
    }
    let ws = Workspace::read(root)?;
    let selection = if full {
        ws.select_full(why_full.unwrap_or("asked for (--full)"))
    } else {
        if why_full.is_some() {
            return Err("affected: --why is --full's".into());
        }
        let (files, base) = match (files, base) {
            (Some(files), None) => (files, None),
            (None, Some(base)) => (changed_files(root, base)?, Some(base)),
            (None, None) => (changed_files(root, "origin/main")?, Some("origin/main")),
            (Some(_), Some(_)) => return Err("affected: --base or --files, not both".into()),
        };
        let selection = ws.select(&files, &cross_reads(root, &ws));
        // (the toolchain's pins at the merge base against the working tree's)
        let toolchain = match base {
            Some(base) if files.iter().any(|f| f == CI) => {
                let old = git_show(root, &merge_base(root, base)?, CI).unwrap_or_default();
                let new = std::fs::read_to_string(root.join(CI)).map_err(|e| format!("{CI}: {e}"))?;
                toolchain_change(&old, &new)
            }
            _ => None,
        };
        match toolchain {
            Some(why) => Selection { files: selection.files, changed: selection.changed, ..ws.select_full(&why) },
            None => selection,
        }
    };
    if let Some(path) = github_output {
        use std::io::Write as _;
        let mut file =
            std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("{path}: {e}"))?;
        file.write_all(selection.github_output().as_bytes()).map_err(|e| format!("{path}: {e}"))?;
    }
    if as_json {
        println!("{}", selection.json());
    } else {
        print!("{}", selection.text());
        if let Ok(times) = crate::ci_times::Times::read(root) {
            let jobs: Vec<&str> = selection.jobs.keys().copied().collect();
            let (wall, runner) = times.estimate(&jobs);
            let target = times.targets.get(selection.kind());
            println!(
                "estimate (the jobs' medians before, {}): wall ~{wall:.0} min, runner ~{runner:.0} min{}",
                crate::ci_times::FILE,
                target.map_or(String::new(), |(w, r)| format!(" (the {} target: {w:.0}, {r:.0})", selection.kind()))
            );
        }
    }
    Ok(())
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git").current_dir(root).args(args).output().map_err(|e| format!("git: {e}"))?;
    if !output.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The merge base of `base` and `HEAD`.
fn merge_base(root: &Path, base: &str) -> Result<String, String> {
    Ok(git(root, &["merge-base", base, "HEAD"])?.trim().to_string())
}

/// A file as a commit has it (`None` where it hasn't the file).
fn git_show(root: &Path, commit: &str, file: &str) -> Option<String> {
    git(root, &["show", &format!("{commit}:{file}")]).ok()
}

/// The files changed since the merge base of `base` and `HEAD`: committed, in the working tree, untracked.
pub(crate) fn changed_files(root: &Path, base: &str) -> Result<Vec<String>, String> {
    let merge_base = merge_base(root, base)?;
    let mut files: BTreeSet<String> = BTreeSet::new();
    files.extend(git(root, &["diff", "--name-only", "--no-renames", &merge_base])?.lines().map(String::from));
    files.extend(git(root, &["ls-files", "--others", "--exclude-standard"])?.lines().map(String::from));
    Ok(files.into_iter().filter(|f| !f.is_empty()).collect())
}

/// A workflow's toolchain pins ([`TOOLCHAIN_PINS`]): each `<pin>: <value>` line's value (unquoted), every one of a
/// key in the order written.
pub(crate) fn toolchain_pins(yaml: &str) -> BTreeMap<&'static str, Vec<String>> {
    let mut out: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for line in yaml.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        for pin in TOOLCHAIN_PINS {
            if let Some(v) = line.strip_prefix(pin).and_then(|r| r.strip_prefix(':')) {
                out.entry(pin).or_default().push(v.trim().trim_matches(['"', '\'']).to_string());
            }
        }
    }
    out
}

/// What of the toolchain changed from one ci.yml to another: why everything runs, or `None`.
pub(crate) fn toolchain_change(old: &str, new: &str) -> Option<String> {
    let (o, n) = (toolchain_pins(old), toolchain_pins(new));
    let changes: Vec<String> = TOOLCHAIN_PINS
        .iter()
        .filter(|p| o.get(*p) != n.get(*p))
        .map(|p| {
            let v = |m: &BTreeMap<&str, Vec<String>>| m.get(p).map_or("(none)".to_string(), |v| v.join(", "));
            format!("{p} {} → {}", v(&o), v(&n))
        })
        .collect();
    (!changes.is_empty()).then(|| format!("the CI's Rust toolchain changed ({CI}: {})", changes.join("; ")))
}

/// What is wrong with the toolchain steps of ci.yml (`ci`) and the other workflows (`others`: each file's name and
/// text; release.yml, the weekly Miri's and fuzzing's): each `dtolnay/rust-toolchain` is `@master` with `toolchain:
/// ${{ env.<pin> }}` of a [`TOOLCHAIN_PINS`] key (a stable one with clippy and rustfmt: a pinned toolchain is
/// installed minimal), each `rustup default` names `$RUST_STABLE` or `$RUST_NIGHTLY`; the nightly's pins have
/// `RUST_NIGHTLY`'s value, xtask's own (`nightly`) too; another workflow's pins are ci.yml's, each one its steps
/// name its own (release.yml has both).
pub(crate) fn toolchain_errors(ci: &str, others: &[(&str, &str)], nightly: &[(&str, &str)]) -> Vec<String> {
    let mut errors = Vec::new();
    let pins = toolchain_pins(ci);
    for &(file, yaml) in std::iter::once(&(CI, ci)).chain(others) {
        let lines: Vec<&str> = yaml.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let t = line.trim().trim_start_matches("- ");
            if let Some(r) = t.strip_prefix("uses: dtolnay/rust-toolchain@") {
                let indent = line.len() - line.trim_start().len();
                // (its `with:` keys: the lines indented more than the step's)
                let toolchain = lines[i + 1..]
                    .iter()
                    .take_while(|l| l.trim().is_empty() || l.len() - l.trim_start().len() > indent)
                    .find_map(|l| l.trim().strip_prefix("toolchain:").map(str::trim));
                let pinned = toolchain
                    .and_then(|t| t.strip_prefix("${{ env.")?.strip_suffix(" }}"))
                    .is_some_and(|k| TOOLCHAIN_PINS.contains(&k));
                // (a pinned stable is installed minimal: the tools the runner's own stable had, which the steps and
                // the tests run — rustfmt formats generated code, clippy lints)
                let components = lines[i + 1..]
                    .iter()
                    .take_while(|l| l.trim().is_empty() || l.len() - l.trim_start().len() > indent)
                    .find_map(|l| l.trim().strip_prefix("components:"))
                    .unwrap_or("");
                if toolchain == Some("${{ env.RUST_STABLE }}")
                    && !["rustfmt", "clippy"].iter().all(|c| components.split(',').any(|x| x.trim() == *c))
                {
                    errors.push(format!("{file}:{}: a RUST_STABLE step without `components: clippy, rustfmt`", i + 1));
                }
                // (another workflow's pin is its own `env`'s: a workflow sees no other's)
                if let Some(k) = toolchain.and_then(|t| t.strip_prefix("${{ env.")?.strip_suffix(" }}"))
                    && file != CI
                    && pinned
                    && !toolchain_pins(yaml).contains_key(k)
                {
                    errors.push(format!("{file}:{}: no {k} in its `env` (ci.yml's)", i + 1));
                }
                if r != "master" || !pinned {
                    errors.push(format!(
                        "{file}:{}: a toolchain step isn't pinned (`dtolnay/rust-toolchain@master` with `toolchain: \
                         ${{{{ env.RUST_STABLE }}}}`, or another of {})",
                        i + 1,
                        TOOLCHAIN_PINS.join(", ")
                    ));
                }
            }
            if t.contains("rustup default") && !t.contains("$RUST_STABLE") && !t.contains("$RUST_NIGHTLY") {
                errors.push(format!("{file}:{}: `rustup default` of a toolchain not pinned ($RUST_STABLE)", i + 1));
            }
        }
    }
    let one = |k: &str| pins.get(k).and_then(|v| v.first()).cloned();
    match one("RUST_STABLE") {
        None => errors.push(format!("{CI}: no RUST_STABLE (the stable Rust every job builds with)")),
        Some(v) if !rust_release(&v) => {
            errors.push(format!("{CI}: RUST_STABLE `{v}` isn't a release (major.minor.patch)"))
        }
        Some(_) => {}
    }
    let Some(nightly_pin) = one("RUST_NIGHTLY") else {
        errors.push(format!("{CI}: no RUST_NIGHTLY (the nightly of the web's jobs, the API check and Miri)"));
        return errors;
    };
    for k in NIGHTLY_PINS {
        for v in pins.get(k).into_iter().flatten().filter(|v| **v != nightly_pin) {
            errors.push(format!("{CI}: {k} is {v}, RUST_NIGHTLY {nightly_pin}: one nightly"));
        }
    }
    for (what, v) in nightly.iter().filter(|(_, v)| *v != nightly_pin) {
        errors.push(format!("{what} is {v}, {CI}'s RUST_NIGHTLY {nightly_pin}: one nightly"));
    }
    for &(file, yaml) in others {
        let theirs = toolchain_pins(yaml);
        let why = if file == RELEASE {
            "a release is built with the CI's toolchain"
        } else {
            "built with the CI's toolchain"
        };
        for (k, vs) in &theirs {
            let want = if NIGHTLY_PINS.contains(k) { Some(nightly_pin.clone()) } else { one(k) };
            for v in vs.iter().filter(|v| Some(*v) != want.as_ref()) {
                errors.push(format!("{file}: {k} is {v}, {CI}'s {}: {why}", want.as_deref().unwrap_or("(none)")));
            }
        }
        if file == RELEASE {
            for k in ["RUST_STABLE", "RUST_NIGHTLY"].iter().filter(|k| !theirs.contains_key(*k)) {
                errors.push(format!("{RELEASE}: no {k} (ci.yml's)"));
            }
        }
    }
    errors
}

/// Whether `v` is a Rust release's number (`1.101.0`).
fn rust_release(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `path` (relative, `/`-separated) matches `pattern`: `dir/**` (anything under it), `*.ext` (a file at
/// the root), or the path itself.
pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    if let Some(dir) = pattern.strip_suffix("/**") {
        path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))
    } else if let Some(ext) = pattern.strip_prefix('*') {
        !path.contains('/') && path.ends_with(ext)
    } else {
        pattern == path
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Normal,
    Dev,
    Build,
}

/// A dependency on another package of the workspace.
#[derive(Clone, Debug)]
struct Dep {
    /// The package's index.
    package: usize,
    /// The name the manifest gives it (its `rename`, or the package's name): what features say.
    key: String,
    kind: Kind,
    /// The platforms it is built on (`target = …`; every one without it).
    target: Option<String>,
    optional: bool,
    default_features: bool,
    features: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Package {
    pub name: String,
    /// Its folder, relative to the workspace's (`crates/libs/kompoz-sonner`).
    pub dir: String,
    features: BTreeMap<String, Vec<String>>,
    deps: Vec<Dep>,
    /// Its JavaScript on the web (`[package.metadata.kompoz.web]`).
    web_module: bool,
}

/// The workspace's packages, as `cargo metadata --no-deps` has them.
#[derive(Clone, Debug)]
pub(crate) struct Workspace {
    pub packages: Vec<Package>,
}

/// The selection: the changed and affected packages, the jobs to run and why.
#[derive(Clone, Debug, Default)]
pub(crate) struct Selection {
    /// Why everything runs, if it does.
    pub full: Option<String>,
    pub files: Vec<String>,
    pub changed: BTreeSet<String>,
    pub affected: BTreeSet<String>,
    pub docs: bool,
    /// The jobs to run, each with its reason.
    pub jobs: BTreeMap<&'static str, String>,
}

impl Workspace {
    pub(crate) fn read(root: &Path) -> Result<Workspace, String> {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let output = Command::new(cargo)
            .current_dir(root)
            .args(["metadata", "--offline", "--no-deps", "--format-version", "1"])
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !output.status.success() {
            return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        Workspace::parse(&json::parse(&String::from_utf8_lossy(&output.stdout))?)
    }

    pub(crate) fn parse(metadata: &Json) -> Result<Workspace, String> {
        let root = metadata.get("workspace_root").as_str().ok_or("cargo metadata: no workspace_root")?;
        let packages = metadata.get("packages").as_array();
        let index: BTreeMap<&str, usize> =
            packages.iter().enumerate().filter_map(|(i, p)| Some((p.get("name").as_str()?, i))).collect();
        let mut out = Vec::new();
        for p in packages {
            let name = p.get("name").as_str().ok_or("cargo metadata: a package without a name")?;
            let manifest = Path::new(p.get("manifest_path").as_str().ok_or("cargo metadata: no manifest_path")?);
            let dir = manifest
                .parent()
                .and_then(|d| d.strip_prefix(root).ok())
                .ok_or_else(|| format!("{name}: its folder isn't the workspace's"))?;
            let features = match p.get("features") {
                Json::Object(members) => members.iter().map(|(k, v)| (k.clone(), v.strings())).collect(),
                _ => BTreeMap::new(),
            };
            let deps = p
                .get("dependencies")
                .as_array()
                .iter()
                .filter(|d| d.get("path").as_str().is_some())
                .filter_map(|d| {
                    let dep_name = d.get("name").as_str()?;
                    Some(Dep {
                        package: *index.get(dep_name)?,
                        key: d.get("rename").as_str().unwrap_or(dep_name).to_string(),
                        kind: match d.get("kind").as_str() {
                            Some("dev") => Kind::Dev,
                            Some("build") => Kind::Build,
                            _ => Kind::Normal,
                        },
                        target: d.get("target").as_str().map(String::from),
                        optional: matches!(d.get("optional"), Json::Bool(true)),
                        default_features: !matches!(d.get("uses_default_features"), Json::Bool(false)),
                        features: d.get("features").strings(),
                    })
                })
                .collect();
            out.push(Package {
                name: name.to_string(),
                dir: dir.to_string_lossy().replace('\\', "/"),
                features,
                deps,
                web_module: !matches!(p.get("metadata").get("kompoz").get("web"), Json::Null),
            });
        }
        Ok(Workspace { packages: out })
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.packages.iter().position(|p| p.name == name)
    }

    /// The workspace's packages in `root`'s build: `root` with every feature (`all_features`) or its default ones,
    /// with its dev-dependencies (`dev`), its dependencies with the features asked of them, on `platform`'s targets
    /// (every target's dependencies if `None`).
    pub(crate) fn build_set(
        &self,
        root: usize,
        all_features: bool,
        dev: bool,
        platform: Option<Platform>,
    ) -> BTreeSet<usize> {
        let mut enabled: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        let first = &self.packages[root];
        let start: BTreeSet<String> = if all_features {
            first.features.keys().cloned().collect()
        } else {
            first.features.keys().filter(|f| *f == "default").cloned().collect()
        };
        enabled.insert(root, start);
        // The (package, dependency) pairs activated, for `a?/b`.
        let mut active: BTreeSet<(usize, usize)> = BTreeSet::new();
        loop {
            let mut changed = false;
            let included: Vec<usize> = enabled.keys().copied().collect();
            for p in included {
                let pkg = &self.packages[p];
                let allowed = |d: &Dep| {
                    (d.kind != Kind::Dev || (dev && p == root))
                        && match (platform, &d.target) {
                            (Some(platform), Some(target)) => cfg_holds(target, platform),
                            _ => true,
                        }
                };
                let mut activate: Vec<(usize, Vec<String>)> = Vec::new();
                let mut own: Vec<String> = Vec::new();
                for (i, d) in pkg.deps.iter().enumerate() {
                    if allowed(d) && !d.optional {
                        activate.push((i, Vec::new()));
                    }
                }
                let by_key = |key: &str| -> Vec<usize> {
                    pkg.deps.iter().enumerate().filter(|(_, d)| d.key == key && allowed(d)).map(|(i, _)| i).collect()
                };
                for feature in &enabled[&p] {
                    let Some(items) = pkg.features.get(feature) else {
                        // An optional dependency's implicit feature.
                        activate.extend(by_key(feature).into_iter().map(|i| (i, Vec::new())));
                        continue;
                    };
                    for item in items {
                        if let Some(key) = item.strip_prefix("dep:") {
                            activate.extend(by_key(key).into_iter().map(|i| (i, Vec::new())));
                        } else if let Some((key, feature)) = item.split_once('/') {
                            let (key, weak) = match key.strip_suffix('?') {
                                Some(key) => (key, true),
                                None => (key, false),
                            };
                            for i in by_key(key) {
                                if !weak || active.contains(&(p, i)) {
                                    activate.push((i, vec![feature.to_string()]));
                                }
                            }
                        } else if pkg.features.contains_key(item) {
                            own.push(item.clone());
                        } else {
                            activate.extend(by_key(item).into_iter().map(|i| (i, Vec::new())));
                        }
                    }
                }
                for feature in own {
                    changed |= enabled.entry(p).or_default().insert(feature);
                }
                for (i, extra) in activate {
                    let d = &pkg.deps[i];
                    changed |= active.insert((p, i));
                    let target = &self.packages[d.package];
                    let set = enabled.entry(d.package).or_insert_with(|| {
                        changed = true;
                        BTreeSet::new()
                    });
                    if d.default_features && target.features.contains_key("default") {
                        changed |= set.insert("default".to_string());
                    }
                    for feature in d.features.iter().chain(&extra) {
                        changed |= set.insert(feature.clone());
                    }
                }
            }
            if !changed {
                break;
            }
        }
        enabled.into_keys().collect()
    }

    /// The core's packages: the umbrella's build without features.
    pub(crate) fn core(&self) -> BTreeSet<String> {
        let Some(root) = self.index(CORE_ROOT) else { return BTreeSet::new() };
        self.build_set(root, false, false, None).into_iter().map(|i| self.packages[i].name.clone()).collect()
    }

    /// The package whose folder holds `file` (the deepest).
    pub(crate) fn owner(&self, file: &str) -> Option<usize> {
        self.packages
            .iter()
            .enumerate()
            .filter(|(_, p)| p.dir.is_empty() || file.strip_prefix(&p.dir).is_some_and(|rest| rest.starts_with('/')))
            .max_by_key(|(_, p)| p.dir.len())
            .map(|(i, _)| i)
    }

    /// Whether `package` carries `platform`'s code (the core's crates every platform's; the umbrella, its root,
    /// [`PLATFORMS`]' as any other package).
    fn carries(core: &BTreeSet<String>, package: &str, platform: Platform) -> bool {
        (core.contains(package) && package != CORE_ROOT)
            || PLATFORMS.iter().any(|(name, platforms)| *name == package && platforms.contains(&platform))
    }

    /// Everything: every job, every package.
    pub(crate) fn select_full(&self, why: &str) -> Selection {
        Selection {
            full: Some(why.to_string()),
            affected: self.packages.iter().map(|p| p.name.clone()).collect(),
            jobs: JOBS.iter().map(|j| (j.name, format!("everything: {why}"))).collect(),
            ..Selection::default()
        }
    }

    /// The selection for the touched `files` (relative to the workspace), `cross` the packages that read files of
    /// others' folders ([`cross_reads`]).
    pub(crate) fn select(&self, files: &[String], cross: &[(String, String)]) -> Selection {
        let mut changed = BTreeSet::new();
        let mut docs = false;
        let mut full = None;
        let mut job_files: BTreeMap<&'static str, String> = BTreeMap::new();
        let files: Vec<String> = files
            .iter()
            .map(|f| f.trim().trim_start_matches("./").replace('\\', "/"))
            .filter(|f| !f.is_empty())
            .collect();
        for file in &files {
            let mut claimed = false;
            for job in JOBS {
                for covers in job.covers {
                    if let Covers::Files(patterns) = covers
                        && patterns.iter().any(|p| matches(p, file))
                    {
                        claimed = true;
                        job_files.entry(job.name).or_insert_with(|| format!("its file {file}"));
                    }
                }
            }
            for (target, reader) in cross {
                if file == target || file.strip_prefix(target.as_str()).is_some_and(|rest| rest.starts_with('/')) {
                    changed.insert(reader.clone());
                }
            }
            if let Some(i) = self.owner(file) {
                changed.insert(self.packages[i].name.clone());
            } else if EVERYTHING.iter().any(|p| matches(p, file)) {
                full.get_or_insert_with(|| format!("{file} is how everything is built and checked"));
            } else if DOCS.iter().any(|p| matches(p, file)) {
                docs = true;
            } else if !claimed && !NOTHING.iter().any(|p| matches(p, file)) {
                full.get_or_insert_with(|| format!("{file} belongs to no package and no rule"));
            }
        }
        let core = self.core();
        if full.is_none()
            && let Some(p) = changed.iter().find(|p| core.contains(*p) || EVERYTHING_PACKAGES.contains(&p.as_str()))
        {
            full = Some(if core.contains(p) { format!("{p} is the core's") } else { format!("{p} checks everything") });
        }
        if let Some(why) = full {
            let mut selection = self.select_full(&why);
            selection.files = files;
            selection.changed = changed;
            return selection;
        }
        let changed_index: BTreeSet<usize> = changed.iter().filter_map(|n| self.index(n)).collect();
        let affected_on = |platform: Option<Platform>| -> BTreeSet<String> {
            (0..self.packages.len())
                .filter(|&i| self.build_set(i, true, true, platform).iter().any(|p| changed_index.contains(p)))
                .map(|i| self.packages[i].name.clone())
                .collect()
        };
        let affected = affected_on(None);
        // (each platform's: the packages whose build for it has a changed package)
        let on: BTreeMap<Platform, BTreeSet<String>> =
            Platform::ALL.iter().map(|&p| (p, affected_on(Some(p)))).collect();
        let mut jobs = BTreeMap::new();
        for job in JOBS {
            // (an OS job: selected by its platforms' code and its files; what it builds is declared, not selecting)
            let os = job.covers.iter().any(|c| matches!(c, Covers::Carries(_)));
            let why = job.covers.iter().find_map(|covers| match covers {
                Covers::Always => Some("always".to_string()),
                Covers::AnyPackage => changed.first().or(affected.first()).map(|p| format!("{p} affected")),
                Covers::Docs => docs.then(|| "the docs changed".to_string()),
                Covers::Packages(platform, list) if !os => list
                    .iter()
                    .find(|p| on[platform].contains(**p))
                    .map(|p| format!("{p} affected (its {} build)", platform.name())),
                Covers::Carries(platform) => changed
                    .iter()
                    .find(|p| Self::carries(&core, p, *platform))
                    .map(|p| format!("{p} carries {} code", platform.name())),
                // (an OS job's declarations; the core's change is a full run)
                Covers::Packages(..) | Covers::Workspace(_) | Covers::Core => None,
                Covers::Files(_) => job_files.get(job.name).cloned(),
            });
            if let Some(why) = why {
                jobs.insert(job.name, why);
            }
        }
        Selection { full: None, files, changed, affected, docs, jobs }
    }
}

impl Selection {
    /// The kind of change, as `xtask/ci-times.txt`'s targets name them: `full` (everything: the core, the build),
    /// `platform` (an OS job runs: a changed package carries an OS's code), `packages` (affected packages without an
    /// OS job: a library's change, the Linux jobs and the showcase's pictures — gpu, web-gpu), `docs` (the docs
    /// checks only), `other` (a job's own files only).
    pub(crate) fn kind(&self) -> &'static str {
        let platform_job = JOBS
            .iter()
            .any(|j| self.jobs.contains_key(j.name) && j.covers.iter().any(|c| matches!(c, Covers::Carries(_))));
        if self.full.is_some() {
            "full"
        } else if platform_job && !self.affected.is_empty() {
            "platform"
        } else if !self.affected.is_empty() {
            "packages"
        } else if self.docs {
            "docs"
        } else {
            "other"
        }
    }

    /// Cargo's package arguments: `--workspace` on a full run, else `-p` for each affected package (without
    /// `exclude`d ones).
    pub(crate) fn cargo_args(&self, exclude: &[&str]) -> String {
        if self.full.is_some() {
            let mut args = "--workspace".to_string();
            for e in exclude {
                let _ = write!(args, " --exclude {e}");
            }
            return args;
        }
        self.affected
            .iter()
            .filter(|p| !exclude.contains(&p.as_str()))
            .map(|p| format!("-p {p}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn json_list<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
        let items: Vec<String> = items.into_iter().map(|i| format!("\"{}\"", i.replace('"', "\\\""))).collect();
        format!("[{}]", items.join(","))
    }

    pub(crate) fn json(&self) -> String {
        let why = self.full.as_deref().map_or("null".to_string(), |w| format!("\"{}\"", w.replace('"', "\\\"")));
        format!(
            "{{\"kind\":\"{}\",\"full\":{},\"why\":{why},\"changed\":{},\"affected\":{},\"jobs\":{}}}",
            self.kind(),
            self.full.is_some(),
            Self::json_list(self.changed.iter().map(String::as_str)),
            Self::json_list(self.affected.iter().map(String::as_str)),
            Self::json_list(self.jobs.keys().copied()),
        )
    }

    pub(crate) fn github_output(&self) -> String {
        format!(
            "full={}\nkind={}\njobs={}\npackages={}\ncargo-args={}\ncargo-args-no-showcase={}\n",
            self.full.is_some(),
            self.kind(),
            Self::json_list(self.jobs.keys().copied()),
            Self::json_list(self.affected.iter().map(String::as_str)),
            self.cargo_args(&[]),
            self.cargo_args(&["showcase"]),
        )
    }

    pub(crate) fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "change: {}", self.kind());
        if let Some(why) = &self.full {
            let _ = writeln!(out, "everything runs: {why}");
        }
        let list = |set: &BTreeSet<String>| {
            if set.is_empty() { "-".to_string() } else { set.iter().cloned().collect::<Vec<_>>().join(" ") }
        };
        let _ = writeln!(out, "files ({}): {}", self.files.len(), self.files.join(" "));
        let _ = writeln!(out, "changed packages ({}): {}", self.changed.len(), list(&self.changed));
        if self.full.is_none() {
            let _ = writeln!(out, "affected packages ({}): {}", self.affected.len(), list(&self.affected));
        }
        let _ = writeln!(out, "jobs ({} of {}):", self.jobs.len(), JOBS.len());
        for job in JOBS {
            match self.jobs.get(job.name) {
                Some(why) => {
                    let _ = writeln!(out, "  run   {:<17} {why}", job.name);
                }
                None => {
                    let _ = writeln!(out, "  skip  {}", job.name);
                }
            }
        }
        out
    }
}

/// The packages that read files of other packages' folders (or of the workspace's): `(file or folder, reader)`,
/// relative to the workspace. Read from the readers' Rust: `#[path = "…"]`, `include_str!("…")`, `include_bytes!("…")`
/// (relative to the file), and `concat!(env!("CARGO_MANIFEST_DIR"), "/…")` or
/// `Path::new(env!("CARGO_MANIFEST_DIR")).join("…")` (relative to the package), where the path leaves the package.
pub(crate) fn cross_reads(root: &Path, ws: &Workspace) -> Vec<(String, String)> {
    let mut found = BTreeSet::new();
    let dirs: Vec<&str> = ws.packages.iter().map(|p| p.dir.as_str()).collect();
    for p in &ws.packages {
        let mut files = Vec::new();
        rust_files(root, &p.dir, &dirs, &mut files);
        for file in files {
            let Ok(text) = std::fs::read_to_string(root.join(&file)) else { continue };
            let file_dir = Path::new(&file).parent().map(Path::to_path_buf).unwrap_or_default();
            for (literal, from_manifest) in relative_literals(&text) {
                let base = if from_manifest { PathBuf::from(&p.dir) } else { file_dir.clone() };
                let Some(target) = normalize(&base.join(literal.trim_start_matches('/'))) else { continue };
                // (the workspace itself, or a folder holding the reader: too wide to mean a file it reads)
                if target.is_empty() || p.dir.starts_with(&target) {
                    continue;
                }
                if target == p.dir || target.starts_with(&format!("{}/", p.dir)) {
                    continue;
                }
                if root.join(&target).exists() {
                    found.insert((target, p.name.clone()));
                }
            }
        }
    }
    found.into_iter().collect()
}

/// A package's Rust files (its own: not those of packages in its folder), relative to the workspace.
fn rust_files(root: &Path, dir: &str, packages: &[&str], out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if !matches!(name.as_str(), "target" | "build" | "node_modules" | ".gradle" | ".git")
                && !packages.contains(&path.as_str())
            {
                rust_files(root, &path, packages, out);
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// The relative paths a Rust file names for the compiler or from its package's folder: `(path, from the manifest's
/// folder)`, those that go up (`..`).
fn relative_literals(text: &str) -> Vec<(String, bool)> {
    const FROM_FILE: &[&str] = &["#[path = \"", "include_str!(\"", "include_bytes!(\""];
    const FROM_MANIFEST: &[&str] = &["env!(\"CARGO_MANIFEST_DIR\"), \"", "env!(\"CARGO_MANIFEST_DIR\")).join(\""];
    let mut found = Vec::new();
    for (prefixes, from_manifest) in [(FROM_FILE, false), (FROM_MANIFEST, true)] {
        for prefix in prefixes {
            for (at, _) in text.match_indices(prefix) {
                let rest = &text[at + prefix.len()..];
                if let Some(end) = rest.find('"') {
                    let literal = &rest[..end];
                    if literal.contains("..") && !literal.contains('{') {
                        found.push((literal.to_string(), from_manifest));
                    }
                }
            }
        }
    }
    found
}

/// A relative path with its `.` and `..` resolved, `/`-separated; `None` if it leaves the workspace.
fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for c in path.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

/// The platforms whose code a package's sources show (`PLATFORMS` must declare at least these): its cfgs (and build
/// script's target checks), its `android/` module, its web module, its `windows/` resources.
pub(crate) fn sniff_platforms(root: &Path, ws: &Workspace, package: &Package) -> BTreeSet<Platform> {
    let mut found = BTreeSet::new();
    let dirs: Vec<&str> = ws.packages.iter().map(|p| p.dir.as_str()).collect();
    let mut files = Vec::new();
    rust_files(root, &package.dir, &dirs, &mut files);
    files.push(format!("{}/Cargo.toml", package.dir));
    const SIGNS: &[(&str, &[Platform])] = &[
        ("target_os=\"windows\"", &[Windows]),
        ("target_family=\"windows\"", &[Windows]),
        ("cfg(windows", &[Windows]),
        ("any(windows", &[Windows]),
        ("all(windows", &[Windows]),
        ("not(windows", &[Windows]),
        (",windows)", &[Windows]),
        ("==\"windows\"", &[Windows]),
        ("target_os=\"macos\"", &[Macos]),
        ("target_os=\"ios\"", &[Macos]),
        ("target_vendor=\"apple\"", &[Macos]),
        ("==\"macos\"", &[Macos]),
        ("target_os=\"android\"", &[Android]),
        ("==\"android\"", &[Android]),
        ("target_family=\"wasm\"", &[Web]),
        ("target_arch=\"wasm32\"", &[Web]),
        ("target_os=\"linux\"", &[Linux]),
        ("==\"linux\"", &[Linux]),
        ("target_family=\"unix\"", &[Linux, Macos, Android]),
        ("cfg(unix", &[Linux, Macos, Android]),
        ("any(unix", &[Linux, Macos, Android]),
        ("all(unix", &[Linux, Macos, Android]),
        ("not(unix", &[Linux, Macos, Android]),
        (",unix)", &[Linux, Macos, Android]),
    ];
    for file in files {
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else { continue };
        let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        for (sign, platforms) in SIGNS {
            if squeezed.contains(sign) {
                found.extend(platforms.iter().copied());
            }
        }
    }
    let dir = root.join(&package.dir);
    if dir.join("android").is_dir() {
        found.insert(Android);
    }
    if dir.join("windows").is_dir() {
        found.insert(Windows);
    }
    if package.web_module {
        found.insert(Web);
    }
    found
}

/// The jobs of a workflow (`jobs:`' keys) with their blocks' text.
pub(crate) fn workflow_jobs(yaml: &str) -> BTreeMap<String, String> {
    let mut blocks: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut in_jobs = false;
    for line in yaml.lines() {
        if line == "jobs:" {
            in_jobs = true;
            continue;
        }
        if !in_jobs {
            continue;
        }
        if !line.is_empty() && !line.starts_with([' ', '#']) {
            in_jobs = false;
            current = None;
            continue;
        }
        if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
            && !name.is_empty()
            && !name.starts_with([' ', '#'])
        {
            current = Some(name.to_string());
        }
        if let Some(c) = &current {
            let block = blocks.entry(c.clone()).or_default();
            block.push_str(line);
            block.push('\n');
        }
    }
    blocks
}

/// The least a job's `timeout-minutes` may be (a slow runner or a cold cache is no hang), and the most: under the
/// six hours after which GitHub cancels a job by itself.
const TIMEOUT_MINUTES: std::ops::RangeInclusive<u32> = 15..=300;

/// What is wrong with the jobs' time limits in a workflow's text: each job that runs steps (`runs-on`) has a
/// `timeout-minutes` within [`TIMEOUT_MINUTES`], so one that stops answering ends in its own time and not after
/// GitHub's six hours. (A job that calls a workflow can't have one: the called workflow's jobs have theirs.)
pub(crate) fn timeout_errors(workflow: &str, yaml: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, block) in workflow_jobs(yaml) {
        if !block.lines().any(|l| l.starts_with("    runs-on:")) {
            continue;
        }
        match block.lines().find_map(|l| l.strip_prefix("    timeout-minutes:")) {
            None => errors.push(format!(
                "{workflow}: {name} has no `timeout-minutes` (a job that hangs would run for GitHub's six hours)"
            )),
            Some(minutes) => match minutes.trim().parse::<u32>() {
                Ok(m) if TIMEOUT_MINUTES.contains(&m) => {}
                _ => errors.push(format!(
                    "{workflow}: {name}'s `timeout-minutes:{minutes}` isn't a number of minutes from {} to {}",
                    TIMEOUT_MINUTES.start(),
                    TIMEOUT_MINUTES.end()
                )),
            },
        }
    }
    errors
}

/// The workflows' files (`.github/workflows/*.yml`), by name.
fn workflows(root: &Path) -> Result<Vec<(String, String)>, String> {
    const DIR: &str = ".github/workflows";
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root.join(DIR)).map_err(|e| format!("{DIR}: {e}"))? {
        let path = entry.map_err(|e| format!("{DIR}: {e}"))?.path();
        if path.extension().is_some_and(|e| e == "yml" || e == "yaml") {
            let name = format!("{DIR}/{}", path.file_name().unwrap_or_default().to_string_lossy());
            found.push((name, std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?));
        }
    }
    found.sort();
    Ok(found)
}

/// The apps xtask's commands build, as ci.yml's steps run them: a command's default app (a step naming none with
/// `-p`).
const STEP_APPS: &[(&str, &[&str])] = &[
    ("cargo xtask web-gpu-test", &["kompoz-gpu"]),
    ("cargo xtask web test", WEB_GPU_NATIVE),
    ("cargo xtask web webview-check", &["webview"]),
    ("cargo xtask web media-check", &["showcase", "kompoz-web-decoder"]),
    ("cargo xtask web serve showcase", &["showcase"]),
    ("cargo xtask windows-dist showcase", &["showcase"]),
    ("cargo xtask package ", &["showcase"]),
    ("cargo xtask features --chunk", FEATURES),
    ("cargo xtask shaders", SHADER_CRATES),
    ("cargo xtask budgets --size", &["counter"]),
    ("cargo xtask budgets --apk", &["counter"]),
    ("cargo xtask android ci-emulator", &["showcase"]),
    ("cargo xtask android media-check", &["showcase"]),
    ("cargo xtask android webview-check", &["webview"]),
    ("cargo xtask android filekit-check", &["filekit"]),
    ("cargo xtask android window-check", &["videowindow"]),
];

/// What a job's steps (a workflow's block, comments and step names left out) build or test: the packages they name
/// (`-p`, `--package`, an xtask command's app: [`STEP_APPS`], Gradle's `-Pkompozr.crate=`, the showcase without it;
/// (stage 20) those an environment's `CARGO_ARGS:` adds to the affected ones, its value on the lines under it too,
/// which the steps' `$CARGO_ARGS` builds), and whether a step runs over the affected packages or the workspace
/// (`$CARGO_ARGS`, `--workspace`).
pub(crate) fn step_packages(block: &str, names: &BTreeSet<&str>) -> (BTreeSet<String>, bool) {
    let mut lines: Vec<String> = Vec::new();
    let mut joined = String::new();
    // (a `CARGO_ARGS:` value being read: its key's indentation, the value so far)
    let mut env_args: Option<(usize, String)> = None;
    for line in block.lines() {
        let t = line.trim();
        let indent = line.len() - line.trim_start().len();
        if let Some((key_indent, value)) = &mut env_args {
            if !t.is_empty() && indent > *key_indent && !t.starts_with('#') {
                value.push(' ');
                value.push_str(t);
                continue;
            }
            // (read as a cargo command's arguments)
            lines.push(format!("cargo {}", value.trim()));
            env_args = None;
        }
        if let Some(value) = t.strip_prefix("CARGO_ARGS:") {
            env_args = Some((indent, value.trim().trim_start_matches(">-").to_string()));
            continue;
        }
        if t.starts_with('#') || t.starts_with("- name:") || t.starts_with("name:") {
            continue;
        }
        match t.strip_suffix('\\') {
            Some(start) => {
                joined.push_str(start);
                joined.push(' ');
            }
            None => {
                joined.push_str(t);
                lines.push(std::mem::take(&mut joined));
            }
        }
    }
    if let Some((_, value)) = env_args {
        lines.push(format!("cargo {}", value.trim()));
    }
    let mut found = BTreeSet::new();
    let mut wide = false;
    for line in lines.iter().filter(|l| l.contains("cargo ") || l.contains("gradlew")) {
        wide |= line.contains("$CARGO_ARGS") || line.contains(" --workspace");
        let words: Vec<&str> = line.split_whitespace().collect();
        let named: Vec<&str> = words
            .windows(2)
            .filter(|w| matches!(w[0], "-p" | "--package") && names.contains(w[1]))
            .map(|w| w[1])
            .collect();
        found.extend(named.iter().map(|n| n.to_string()));
        if named.is_empty() {
            for (command, apps) in STEP_APPS {
                if line.contains(command) {
                    found.extend(apps.iter().map(|a| a.to_string()));
                }
            }
        }
        if line.contains("gradlew") && line.contains("assemble") {
            let app = words.iter().find_map(|w| w.strip_prefix("-Pkompozr.crate=")).unwrap_or("showcase");
            found.insert(app.to_string());
        }
    }
    (found, wide)
}

/// The tables checked (`--check`): every job of ci.yml is in [`JOBS`] and every job of [`JOBS`] in ci.yml; each
/// job but the selection's own needs it and asks its `jobs` output for its name; ci-ok needs every other job; the
/// tables' packages are the workspace's; each job's packages ([`Covers::Packages`], [`Covers::Core`]) are what its
/// steps build or test ([`step_packages`]: every package a step names is declared, every one declared a step names),
/// and a job with a step over the affected packages says so ([`Covers::Workspace`], [`Covers::AnyPackage`]), and
/// back; [`PLATFORMS`] declares at least what the code shows ([`sniff_platforms`]); every job of every workflow
/// has its time limit ([`timeout_errors`]).
pub(crate) fn check(root: &Path, ws: &Workspace) -> Result<(), String> {
    const WORKFLOW: &str = CI;
    let mut errors = Vec::new();
    let yaml = std::fs::read_to_string(root.join(WORKFLOW)).map_err(|e| format!("{WORKFLOW}: {e}"))?;
    let all = workflows(root)?;
    if !all.iter().any(|(f, _)| f == RELEASE) {
        errors.push(format!("{RELEASE}: missing (the release's workflow)"));
    }
    let others: Vec<(&str, &str)> =
        all.iter().filter(|(f, _)| f != CI).map(|(f, t)| (f.as_str(), t.as_str())).collect();
    errors.extend(toolchain_errors(&yaml, &others, XTASK_NIGHTLIES));
    let blocks = workflow_jobs(&yaml);
    for (workflow, text) in &all {
        errors.extend(timeout_errors(workflow, text));
    }
    for name in blocks.keys().filter(|n| !JOBS.iter().any(|j| j.name == n.as_str())) {
        errors.push(format!("{WORKFLOW}'s job {name} isn't in xtask/src/affected.rs's JOBS"));
    }
    for job in JOBS.iter().filter(|j| !blocks.contains_key(j.name)) {
        errors.push(format!("JOBS' {} isn't a job of {WORKFLOW}", job.name));
    }
    for (name, block) in &blocks {
        if name == "changes" || FINAL.contains(&name.as_str()) {
            continue;
        }
        if !block.lines().any(|l| l.starts_with("    needs: ") && l.contains("changes")) {
            errors.push(format!("{WORKFLOW}: {name} doesn't need the changes job"));
        }
        if !block.contains(&format!("contains(fromJSON(needs.changes.outputs.jobs), '{name}')")) {
            errors.push(format!("{WORKFLOW}: {name}'s `if:` doesn't ask the changes job's `jobs` for '{name}'"));
        }
    }
    let ci_ok_needs: BTreeSet<String> = blocks
        .get("ci-ok")
        .and_then(|b| b.lines().find_map(|l| l.trim().strip_prefix("needs: [")))
        .and_then(|l| l.strip_suffix(']'))
        .map(|l| l.split(',').map(|n| n.trim().to_string()).collect())
        .unwrap_or_default();
    for name in blocks.keys().filter(|n| !FINAL.contains(&n.as_str()) && !ci_ok_needs.contains(*n)) {
        errors.push(format!("{WORKFLOW}: ci-ok doesn't need {name}"));
    }
    for name in FINAL.iter().filter(|n| blocks.get(**n).is_none_or(|b| !b.contains("changes"))) {
        errors.push(format!("{WORKFLOW}: {name} doesn't need the changes job"));
    }
    for (job, before) in crate::ci_times::CHAINS {
        let needs = blocks.get(*job).and_then(|b| b.lines().find(|l| l.starts_with("    needs: ")));
        if !needs.is_some_and(|l| l.contains(before)) {
            errors.push(format!("{WORKFLOW}: {job} doesn't need {before} (ci_times::CHAINS says it does)"));
        }
    }
    let names: BTreeSet<&str> = ws.packages.iter().map(|p| p.name.as_str()).collect();
    for job in JOBS {
        let mut declared: BTreeSet<String> = BTreeSet::new();
        for covers in job.covers {
            match covers {
                Covers::Packages(_, list) => {
                    for p in list.iter().filter(|p| !names.contains(**p)) {
                        errors.push(format!("JOBS' {}: no package {p}", job.name));
                    }
                    declared.extend(list.iter().map(|p| p.to_string()));
                }
                Covers::Core => {
                    declared.insert(CORE_ROOT.to_string());
                }
                _ => {}
            }
        }
        let Some(block) = blocks.get(job.name) else { continue };
        // (a job that calls a workflow: that workflow's steps)
        let mut text = block.clone();
        for called in block.lines().filter_map(|l| l.trim().strip_prefix("uses: ./")).filter(|u| u.ends_with(".yml")) {
            text.push_str(&std::fs::read_to_string(root.join(called)).map_err(|e| format!("{called}: {e}"))?);
        }
        let (stepped, wide) = step_packages(&text, &names);
        let any = job.covers.iter().any(|c| matches!(c, Covers::AnyPackage));
        let workspace = job.covers.iter().any(|c| matches!(c, Covers::Workspace(_)));
        if wide && !any && !workspace {
            errors.push(format!(
                "JOBS' {}: a step runs over the affected packages ($CARGO_ARGS, --workspace), its entry doesn't say \
                 so (Workspace or AnyPackage)",
                job.name
            ));
        }
        if workspace && !wide {
            errors.push(format!("JOBS' {}: Workspace, but no step runs over the affected packages", job.name));
        }
        // (Workspace and Core select nothing: an OS job's, selected by its platforms' Carries)
        let carries: BTreeSet<Platform> =
            job.covers.iter().filter_map(|c| if let Covers::Carries(p) = c { Some(*p) } else { None }).collect();
        for c in job.covers {
            match c {
                Covers::Workspace(p) if !carries.contains(p) => errors.push(format!(
                    "JOBS' {}: Workspace({p:?}) without Carries({p:?}): the job would never run for it",
                    job.name
                )),
                Covers::Core if carries.is_empty() => {
                    errors.push(format!("JOBS' {}: Core outside an OS job (one with Carries)", job.name))
                }
                _ => {}
            }
        }
        if any {
            continue;
        }
        for p in stepped.difference(&declared) {
            errors.push(format!("JOBS' {}: a step of {WORKFLOW}'s builds or tests {p}, its entries don't", job.name));
        }
        for p in declared.difference(&stepped) {
            errors.push(format!("JOBS' {}: declares {p}, no step of {WORKFLOW}'s builds or tests it", job.name));
        }
    }
    for (p, _) in PLATFORMS.iter().filter(|(p, _)| !names.contains(p)) {
        errors.push(format!("PLATFORMS: no package {p}"));
    }
    let core = ws.core();
    if core.is_empty() {
        errors.push(format!("no core: no package {CORE_ROOT}"));
    }
    for p in &ws.packages {
        // (the core's crates carry every platform; the umbrella's re-exports none: checked as any other)
        if (core.contains(&p.name) && p.name != CORE_ROOT) || EVERYTHING_PACKAGES.contains(&p.name.as_str()) {
            continue;
        }
        let declared: BTreeSet<Platform> =
            PLATFORMS.iter().filter(|(n, _)| *n == p.name).flat_map(|(_, ps)| ps.iter().copied()).collect();
        let sniffed = sniff_platforms(root, ws, p);
        let undeclared: Vec<&str> = sniffed.difference(&declared).map(|x| x.name()).collect();
        if !undeclared.is_empty() {
            let all: Vec<&str> = sniffed.union(&declared).map(|x| x.name()).collect();
            errors.push(format!("PLATFORMS: {} carries {undeclared:?} code too (all: {all:?})", p.name));
        }
    }
    if errors.is_empty() {
        println!("affected: the tables are ci.yml's and the code's ({} jobs, {} packages)", JOBS.len(), names.len());
        Ok(())
    } else {
        Err(format!("affected --check:\n{}", errors.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> (PathBuf, Workspace) {
        let root = crate::workspace();
        let ws = Workspace::read(&root).unwrap();
        (root, ws)
    }

    fn select(files: &[&str]) -> Selection {
        let (root, ws) = workspace();
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        ws.select(&files, &cross_reads(&root, &ws))
    }

    fn jobs(s: &Selection) -> Vec<&'static str> {
        s.jobs.keys().copied().collect()
    }

    #[test]
    fn patterns_match() {
        assert!(matches("docs/**", "docs/guide/en/start.md"));
        assert!(!matches("docs/**", "docsx/a"));
        assert!(matches("*.md", "README.md"));
        assert!(!matches("*.md", "crates/core/kompoz/README.md"));
        assert!(matches("Cargo.toml", "Cargo.toml"));
        assert!(!matches("Cargo.toml", "crates/core/kompoz/Cargo.toml"));
    }

    /// The tables as ci.yml and the code say (`cargo xtask affected --check`, CI's linux job).
    #[test]
    fn the_tables_check() {
        let (root, ws) = workspace();
        check(&root, &ws).unwrap();
    }

    #[test]
    fn a_job_without_a_time_limit_is_refused() {
        let yaml = "on: push\njobs:\n  limited:\n    runs-on: ubuntu-latest\n    timeout-minutes: 30\n    steps: []\n  \
                    endless:\n    runs-on: ubuntu-latest\n    steps: []\n  short:\n    runs-on: ubuntu-latest\n    \
                    timeout-minutes: 5\n  worded:\n    runs-on: ubuntu-latest\n    timeout-minutes: ${{ inputs.t }}\n  \
                    calls:\n    uses: ./.github/workflows/other.yml\n";
        let errors = timeout_errors("w.yml", yaml);
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert!(errors[0].contains("endless has no `timeout-minutes`"), "{errors:?}");
        assert!(errors[1].contains("short's `timeout-minutes: 5`"), "{errors:?}");
        assert!(errors[2].contains("worded's"), "{errors:?}");
        // (the workflows here: every one read, each with jobs)
        let (root, _) = workspace();
        let all = workflows(&root).unwrap();
        assert!(all.iter().any(|(name, _)| name == ".github/workflows/release.yml"), "the workflows are read");
        for (name, text) in &all {
            assert!(!workflow_jobs(text).is_empty(), "{name}'s jobs are read");
            assert_eq!(timeout_errors(name, text), Vec::<String>::new());
        }
    }

    #[test]
    fn the_core_is_the_umbrellas_default_build() {
        let (_, ws) = workspace();
        let core = ws.core();
        for p in ["kompoz", "kompoz-runtime", "kompoz-ui", "kompoz-platform", "kompoz-gpu", "kompoz-macros"] {
            assert!(core.contains(p), "{p} isn't the core's: {core:?}");
        }
        for p in ["kompoz-sonner", "kompoz-material3", "kompoz-media", "kompoz-test", "showcase"] {
            assert!(!core.contains(p), "{p} is the core's");
        }
    }

    #[test]
    fn a_core_file_runs_everything() {
        let s = select(&["crates/core/kompoz-runtime/src/lib.rs"]);
        assert!(s.full.is_some());
        assert_eq!(s.jobs.len(), JOBS.len());
        assert_eq!(s.cargo_args(&[]), "--workspace");
        assert_eq!(s.cargo_args(&["showcase"]), "--workspace --exclude showcase");
    }

    #[test]
    fn a_library_file_runs_it_and_its_dependents() {
        let s = select(&["crates/libs/kompoz-sonner/src/lib.rs"]);
        assert!(s.full.is_none(), "{:?}", s.full);
        assert_eq!(s.changed, BTreeSet::from(["kompoz-sonner".to_string()]));
        for p in ["kompoz-sonner", "kompoz", "showcase", "guide-examples"] {
            assert!(s.affected.contains(p), "{p} not affected: {:?}", s.affected);
        }
        // (the counters don't enable sonner; kompoz-material3 is under it, not over it)
        for p in ["counter", "counter-kotlin", "kompoz-material3", "kompoz-runtime"] {
            assert!(!s.affected.contains(p), "{p} affected");
        }
        // (the showcase shows sonner: the jobs comparing its pictures run; sonner carries no OS's code: no OS job)
        assert_eq!(
            jobs(&s),
            ["api", "changes", "ci-ok", "ci-times", "docs", "features", "gpu", "linux", "msrv", "web-check", "web-gpu"]
        );
        assert_eq!(s.kind(), "packages");
        assert!(s.cargo_args(&[]).contains("-p kompoz-sonner"));
        assert!(!s.cargo_args(&["showcase"]).contains("showcase"));
    }

    #[test]
    fn a_package_no_other_platforms_job_reaches_runs_the_linux_jobs() {
        let s = select(&["docs/guide/examples/src/lib.rs"]);
        assert!(s.full.is_none());
        assert_eq!(jobs(&s), ["api", "changes", "ci-ok", "ci-times", "docs", "linux", "msrv", "web-check"]);
        assert_eq!(s.kind(), "packages");
    }

    #[test]
    fn a_job_runs_for_what_it_builds_on_its_platform() {
        // The web's decoder module: the browsers' showcase builds it, no native build does.
        let web = jobs(&select(&["crates/libs/kompoz-web-decoder/src/lib.rs"]));
        assert!(web.contains(&"web-gpu"), "{web:?}");
        for j in [
            "gpu",
            "windows-clippy",
            "windows-tests",
            "windows-display",
            "windows-dist",
            "macos-tests",
            "macos-display",
            "android",
            "cross",
            "linux-display",
            "package",
        ] {
            assert!(!web.contains(&j), "{j} runs: {web:?}");
        }
    }

    #[test]
    fn the_web_platform_and_its_tests_harness_run_the_browsers() {
        // (stage 20) The web platform's page and its Rust (what `web test` drives: the IME, the clipboard, the
        // session's storage) run the browsers' job; the harness, xtask (drive.rs, devtools.rs, bidi.rs), every job.
        for file in [
            "crates/core/kompoz-platform/src/web/page/app.js",
            "crates/core/kompoz-platform/src/web/web.js",
            "crates/core/kompoz-platform/src/web/ime.rs",
        ] {
            let s = select(&[file]);
            assert!(jobs(&s).contains(&"web-gpu"), "{file}: {:?}", jobs(&s));
        }
        for file in ["xtask/src/drive.rs", "xtask/src/devtools.rs", "xtask/src/bidi.rs", "xtask/src/web.rs"] {
            assert!(select(&[file]).full.is_some(), "{file}");
        }
    }

    #[test]
    fn an_os_job_runs_for_its_code() {
        // kompoz-lsp carries Linux's, Windows' (its paths), macOS' and Android's code, nothing the GPU's.
        let lsp = jobs(&select(&["editors/kompoz-lsp/src/lib.rs"]));
        for j in [
            "lsp",
            "windows-clippy",
            "windows-tests",
            "windows-display",
            "windows-dist",
            "macos-tests",
            "macos-display",
            "android",
            "android-emulator",
            "cross",
            "linux-display",
            "package",
        ] {
            assert!(lsp.contains(&j), "{j} doesn't run: {lsp:?}");
        }
        for j in ["gpu", "web-gpu"] {
            assert!(!lsp.contains(&j), "{j} runs: {lsp:?}");
        }
        // A platform library: its OS jobs, and the showcase's pictures.
        let s = select(&["crates/libs/kompoz-media-dash/src/lib.rs"]);
        assert_eq!(s.kind(), "platform");
        let dash = jobs(&s);
        for j in ["android", "android-emulator", "cross", "gpu", "web-gpu", "packages"] {
            assert!(dash.contains(&j), "{j} doesn't run: {dash:?}");
        }
        for j in [
            "windows-clippy",
            "windows-tests",
            "windows-display",
            "windows-dist",
            "macos-tests",
            "macos-display",
            "linux-display",
            "package",
        ] {
            assert!(!dash.contains(&j), "{j} runs: {dash:?}");
        }
    }

    #[test]
    fn cfgs_are_evaluated() {
        let wasm = "cfg(target_family = \"wasm\")";
        assert!(cfg_holds(wasm, Web) && !cfg_holds(wasm, Linux));
        let not_wasm = "cfg(not(target_family = \"wasm\"))";
        assert!(!cfg_holds(not_wasm, Web) && cfg_holds(not_wasm, Android));
        let mac_or_web = "cfg(any(target_os = \"macos\", target_family = \"wasm\"))";
        assert!(cfg_holds(mac_or_web, Macos) && cfg_holds(mac_or_web, Web) && !cfg_holds(mac_or_web, Windows));
        let web = "cfg(all(target_family = \"wasm\", target_os = \"unknown\"))";
        assert!(cfg_holds(web, Web) && !cfg_holds(web, Linux));
        assert!(cfg_holds("cfg(windows)", Windows) && !cfg_holds("cfg(windows)", Macos));
        assert!(cfg_holds("cfg(unix)", Android) && !cfg_holds("cfg(unix)", Windows));
        // (what can't be told holds: the Android ABIs' arch)
        assert!(cfg_holds("cfg(target_arch = \"aarch64\")", Android));
        assert!(!cfg_holds("cfg(all(target_arch = \"aarch64\", windows))", Linux));
        assert!(cfg_holds("x86_64-pc-windows-msvc", Windows) && !cfg_holds("x86_64-pc-windows-msvc", Linux));
        assert!(cfg_holds("aarch64-linux-android", Android) && !cfg_holds("aarch64-linux-android", Linux));
    }

    #[test]
    fn the_steps_packages_are_read() {
        let names = BTreeSet::from(["a", "b", "c", "showcase", "webview", "kompoz-gpu", "counter"]);
        let block = "  j:\n    steps:\n      # cargo test -p c (a comment)\n      - name: cargo test -p c\n        \
                     run: |\n          mkdir -p a\n          cargo test -p a --test x\n          cargo clippy -p b \\\n            \
                     -p counter --target t\n          cargo xtask web-gpu-test --firefox\n          \
                     ./gradlew assembleDebug -Pkompozr.crate=webview\n";
        let (found, wide) = step_packages(block, &names);
        assert_eq!(found, ["a", "b", "counter", "kompoz-gpu", "webview"].map(String::from).into());
        assert!(!wide);
        let (found, wide) = step_packages("run: cargo test $CARGO_ARGS\nrun: ./gradlew assembleDebug\n", &names);
        assert_eq!(found, ["showcase".to_string()].into());
        assert!(wide);
        // (an environment's CARGO_ARGS, folded over lines: its packages the steps' `$CARGO_ARGS` builds)
        let block = "  j:\n    env:\n      CARGO_ARGS: >-\n        ${{ x }} -p a\n        -p counter\n    steps:\n      \
                     - run: cargo test $CARGO_ARGS\n";
        assert_eq!(step_packages(block, &names), (["a", "counter"].map(String::from).into(), true));
        let block = "    env:\n      CARGO_ARGS: ${{ x }} -p b\n";
        assert_eq!(step_packages(block, &names), (["b".to_string()].into(), false));
        // The gpu job's, as ci.yml has it.
        let (root, ws) = workspace();
        let names: BTreeSet<&str> = ws.packages.iter().map(|p| p.name.as_str()).collect();
        let yaml = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
        let (found, wide) = step_packages(&workflow_jobs(&yaml)["gpu"], &names);
        assert_eq!(found, GPU.iter().map(|p| p.to_string()).collect());
        assert!(!wide);
        for j in ["windows-clippy", "windows-tests", "macos-tests"] {
            assert!(step_packages(&workflow_jobs(&yaml)[j], &names).1, "{j}");
        }
        for j in ["windows-display", "macos-display"] {
            assert!(!step_packages(&workflow_jobs(&yaml)[j], &names).1, "{j}");
        }
    }

    #[test]
    fn builds_follow_their_platform() {
        let (_, ws) = workspace();
        let av1 = ws.index("kompoz-av1").unwrap();
        let cpus = ws.index("kompoz-cpus").unwrap();
        assert!(ws.build_set(av1, true, false, Some(Linux)).contains(&cpus));
        assert!(!ws.build_set(av1, true, false, Some(Web)).contains(&cpus));
        assert!(ws.build_set(av1, true, false, None).contains(&cpus));
    }

    #[test]
    fn docs_run_the_docs_checks_only() {
        let s = select(&["docs/guide/en/start.md", "README.md", "CHANGELOG.md", "docs/limits.tr.md"]);
        assert!(s.full.is_none());
        assert!(s.affected.is_empty());
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "docs"]);
    }

    #[test]
    fn a_guide_example_runs_the_docs_and_its_package() {
        let s = select(&["docs/guide/examples/Cargo.toml"]);
        assert!(s.full.is_none());
        assert!(s.changed.contains("guide-examples"));
        let jobs = jobs(&s);
        assert!(jobs.contains(&"docs") && jobs.contains(&"linux"), "{jobs:?}");
    }

    #[test]
    fn the_build_files_run_everything() {
        for file in ["Cargo.lock", ".github/workflows/ci.yml", ".cargo/config.toml", "xtask/src/main.rs"] {
            assert!(select(&[file]).full.is_some(), "{file}");
        }
        // A file no rule names: everything.
        assert!(select(&["something-new.txt"]).full.is_some());
    }

    #[test]
    fn a_jobs_own_files_run_it() {
        let s = select(&["editors/vscode-kompozr/package.json"]);
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "vscode"]);
        let s = select(&["scripts/web-native-check.py"]);
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "web-gpu"]);
        let s = select(&[".github/workflows/release.yml"]);
        assert_eq!(jobs(&s), ["changes", "ci-ok", "ci-times", "packages"]);
        assert!(select(&[".gitignore"]).jobs.len() == 3);
    }

    #[test]
    fn files_read_from_another_package_change_their_reader() {
        let (root, ws) = workspace();
        let cross = cross_reads(&root, &ws);
        // kompoz-sonner's test includes kompoz-foundation's test helpers.
        assert!(
            cross.iter().any(|(t, r)| t.starts_with("crates/core/kompoz-foundation/tests") && r == "kompoz-sonner"),
            "{cross:?}"
        );
    }

    #[test]
    fn features_are_followed() {
        let (_, ws) = workspace();
        let name = |set: BTreeSet<usize>| -> BTreeSet<String> {
            set.into_iter().map(|i| ws.packages[i].name.clone()).collect()
        };
        let kompoz = ws.index("kompoz").unwrap();
        let bare = name(ws.build_set(kompoz, false, false, None));
        assert!(!bare.contains("kompoz-sonner") && !bare.contains("kompoz-material3"));
        let all = name(ws.build_set(kompoz, true, false, None));
        assert!(all.contains("kompoz-sonner") && all.contains("kompoz-media") && all.contains("kompoz-test"));
        let counter_kotlin = name(ws.build_set(ws.index("counter-kotlin").unwrap(), true, true, None));
        assert!(counter_kotlin.contains("kompoz-material3") && !counter_kotlin.contains("kompoz-sonner"));
    }

    #[test]
    fn workflow_jobs_are_read() {
        let yaml = "on:\n  push:\njobs:\n  a:\n    runs-on: x\n  # note\n  b-c:\n    steps:\n      - x:\n";
        assert_eq!(workflow_jobs(yaml).keys().collect::<Vec<_>>(), ["a", "b-c"]);
    }

    const CI_YAML: &str = "env:\n  RUST_STABLE: \"1.101.0\"\n  RUST_NIGHTLY: nightly-2026-11-13\njobs:\n  a:\n    steps:\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: ${{ env.RUST_STABLE }}\n          components: clippy, rustfmt\n      - run: cargo test\n  msrv:\n    env:\n      MSRV: \"1.95\"\n    steps:\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: ${{ env.MSRV }}\n  web:\n    env:\n      WEB_NIGHTLY: nightly-2026-11-13\n";
    const RELEASE_YAML: &str = "env:\n  RUST_STABLE: \"1.101.0\"\n  RUST_NIGHTLY: nightly-2026-11-13\njobs:\n  a:\n    steps:\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: ${{ env.RUST_STABLE }}\n          components: rustfmt, clippy\n";

    #[test]
    fn a_toolchain_change_runs_everything() {
        assert_eq!(toolchain_change(CI_YAML, CI_YAML), None);
        let other_job = CI_YAML.replace("cargo test", "cargo test --release");
        assert_eq!(toolchain_change(CI_YAML, &other_job), None, "the pins are the same");
        let newer = CI_YAML.replace("\"1.101.0\"", "\"1.102.0\"");
        assert_eq!(
            toolchain_change(CI_YAML, &newer).as_deref(),
            Some("the CI's Rust toolchain changed (.github/workflows/ci.yml: RUST_STABLE 1.101.0 → 1.102.0)")
        );
        let nightly = CI_YAML.replace("nightly-2026-11-13", "nightly-2027-01-05");
        let why = toolchain_change(CI_YAML, &nightly).unwrap();
        assert!(why.contains("RUST_NIGHTLY nightly-2026-11-13 → nightly-2027-01-05; WEB_NIGHTLY"), "{why}");
        let msrv = CI_YAML.replace("\"1.95\"", "\"1.96\"");
        assert!(toolchain_change(CI_YAML, &msrv).unwrap().ends_with("MSRV 1.95 → 1.96)"));
    }

    #[test]
    fn toolchain_steps_are_pinned() {
        let xtask = [("xtask's", "nightly-2026-11-13")];
        let release = [(RELEASE, RELEASE_YAML)];
        assert_eq!(toolchain_errors(CI_YAML, &release, &xtask), Vec::<String>::new());
        let floating = CI_YAML.replacen(
            "dtolnay/rust-toolchain@master\n        with:\n          toolchain: ${{ env.RUST_STABLE }}\n",
            "dtolnay/rust-toolchain@stable\n        with:\n",
            1,
        );
        let e = toolchain_errors(&floating, &release, &xtask);
        assert!(e.len() == 1 && e[0].starts_with(".github/workflows/ci.yml:7: a toolchain step isn't pinned"), "{e:?}");
        let bare = CI_YAML.replace("          components: clippy, rustfmt\n", "");
        assert_eq!(
            toolchain_errors(&bare, &release, &xtask),
            [".github/workflows/ci.yml:7: a RUST_STABLE step without `components: clippy, rustfmt`"]
        );
        let rustup = CI_YAML.replace("cargo test", "rustup default stable");
        assert_eq!(toolchain_errors(&rustup, &release, &xtask).len(), 1);
        let two = CI_YAML.replace("WEB_NIGHTLY: nightly-2026-11-13", "WEB_NIGHTLY: nightly-2026-12-01");
        assert_eq!(
            toolchain_errors(&two, &release, &[("xtask's", "nightly-2026-10-01")]),
            [
                ".github/workflows/ci.yml: WEB_NIGHTLY is nightly-2026-12-01, RUST_NIGHTLY nightly-2026-11-13: one nightly",
                "xtask's is nightly-2026-10-01, .github/workflows/ci.yml's RUST_NIGHTLY nightly-2026-11-13: one nightly",
            ]
        );
        let older = RELEASE_YAML.replace("\"1.101.0\"", "\"1.100.1\"");
        let e = toolchain_errors(CI_YAML, &[(RELEASE, &older)], &xtask);
        assert_eq!(
            e,
            [
                ".github/workflows/release.yml: RUST_STABLE is 1.100.1, .github/workflows/ci.yml's 1.101.0: a release is \
              built with the CI's toolchain"
            ]
        );
        // (a weekly workflow: its nightly pinned as ci.yml's, in its own `env`)
        const WEEKLY: &str = ".github/workflows/miri-weekly.yml";
        let weekly = "env:\n  RUST_NIGHTLY: nightly-2026-11-13\njobs:\n  miri:\n    steps:\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: ${{ env.RUST_NIGHTLY }}\n          components: miri, rust-src\n";
        let both = [(RELEASE, RELEASE_YAML), (WEEKLY, weekly)];
        assert_eq!(toolchain_errors(CI_YAML, &both, &xtask), Vec::<String>::new());
        let floating = weekly.replace(
            "@master\n        with:\n          toolchain: ${{ env.RUST_NIGHTLY }}\n",
            "@nightly\n        with:\n",
        );
        let e = toolchain_errors(CI_YAML, &[(WEEKLY, &floating)], &xtask);
        assert!(
            e.len() == 1 && e[0].starts_with(".github/workflows/miri-weekly.yml:6: a toolchain step isn't pinned"),
            "{e:?}"
        );
        let other = weekly.replace("RUST_NIGHTLY: nightly-2026-11-13", "RUST_NIGHTLY: nightly-2026-12-01");
        assert_eq!(
            toolchain_errors(CI_YAML, &[(WEEKLY, &other)], &xtask),
            [".github/workflows/miri-weekly.yml: RUST_NIGHTLY is nightly-2026-12-01, .github/workflows/ci.yml's \
              nightly-2026-11-13: built with the CI's toolchain"]
        );
        let unset = weekly.replace("env:\n  RUST_NIGHTLY: nightly-2026-11-13\n", "");
        assert_eq!(
            toolchain_errors(CI_YAML, &[(WEEKLY, &unset)], &xtask),
            [".github/workflows/miri-weekly.yml:4: no RUST_NIGHTLY in its `env` (ci.yml's)"]
        );
    }

    #[test]
    fn the_workflows_toolchains_are_pinned() {
        let root = crate::workspace();
        let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        let all = workflows(&root).unwrap();
        let others: Vec<(&str, &str)> =
            all.iter().filter(|(f, _)| f != CI).map(|(f, t)| (f.as_str(), t.as_str())).collect();
        assert!(others.iter().any(|(f, _)| *f == RELEASE) && others.len() >= 3, "{others:?}");
        assert_eq!(toolchain_errors(&read(CI), &others, XTASK_NIGHTLIES), Vec::<String>::new());
    }
}
