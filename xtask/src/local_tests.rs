//! (stage 20) `cargo xtask local-tests [tray | webview | gradle]… [--list]`: the tests CI runs on real displays,
//! engines and build tools — the tray's, the WebView's engine, the Android build by Gradle — run on this machine
//! where it has what they need, each skipped otherwise with what is missing said. No group named: all three.
//!
//! What runs is CI's own command for this system (its job's step, the same test targets and filters), with the
//! test's `…_REQUIRED` switch on: a tool that is found but doesn't work fails the run instead of skipping it.
//!
//! - tray: on Linux the StatusNotifierItem backend on a D-Bus of its own (dbus-daemon), then the tray icon's panel on
//!   a real compositor (kwin_wayland's virtual output, else Weston's headless backend; lavapipe); on Windows the
//!   tray icons in the notification area and the panel (win32_windows); on macOS the status bar's items and the
//!   panel (macos_display). The display tests take the screen's focus while they run.
//! - webview: on Linux WPE WebKit (libWPEWebKit-2.0, dlopened as the app does: wpe_webview, no display needed); on
//!   Windows WebView2 and on macOS WKWebView in a real window (webview_display).
//! - gradle: the showcase's APK built by Gradle offline (`cargo xtask android build`: both ABIs, the library by
//!   cargo-ndk) and the Android modules' host tests (`cargo xtask android unit-tests`), where the SDK (ANDROID_HOME,
//!   else ~/Android/Sdk) has the app's NDK, Java and cargo-ndk are on the PATH and Gradle's distribution of the
//!   wrapper is in ~/.gradle (nothing is downloaded: Gradle runs `--offline`).
//!
//! The run fails if a test that ran failed; it says at its end what ran, what passed and what was skipped and why.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The groups, in the order they run.
const GROUPS: &[&str] = &["tray", "webview", "gradle"];

/// One thing to run: what it is, why it can't run here (none: it can), how.
struct Step {
    what: String,
    missing: Option<String>,
    run: Run,
}

enum Run {
    /// `cargo <args>` with these variables.
    Cargo(Vec<String>, Vec<(String, String)>),
    /// One of this tool's own tasks (`cargo xtask android …`).
    Android(Vec<String>),
}

pub fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let list = args.contains(&"--list");
    let mut groups: Vec<&str> = args.iter().copied().filter(|a| *a != "--list").collect();
    if let Some(unknown) = groups.iter().find(|g| !GROUPS.contains(g)) {
        return Err(format!("local-tests: no group `{unknown}` (tray, webview, gradle)"));
    }
    if groups.is_empty() {
        groups = GROUPS.to_vec();
    }
    let steps: Vec<(&str, Step)> =
        groups.iter().flat_map(|g| steps(root, g).into_iter().map(move |s| (*g, s))).collect();
    if list {
        for (group, s) in &steps {
            match &s.missing {
                None => println!("{group}: {} — {}", s.what, describe(&s.run)),
                Some(why) => println!("{group}: {} — skipped here: {why}", s.what),
            }
        }
        return Ok(());
    }
    let mut outcome = Vec::new();
    for (group, s) in &steps {
        if let Some(why) = &s.missing {
            println!("local-tests: {group}: skipped {}: {why}", s.what);
            outcome.push(format!("skipped  {group}: {} ({why})", s.what));
            continue;
        }
        println!("local-tests: {group}: {} — {}", s.what, describe(&s.run));
        let result = match &s.run {
            Run::Cargo(args, env) => {
                let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
                c.current_dir(root).args(args).envs(env.iter().map(|(k, v)| (k, v)));
                match c.status() {
                    Ok(status) if status.success() => Ok(()),
                    Ok(status) => Err(format!("{status}")),
                    Err(e) => Err(format!("cargo: {e}")),
                }
            }
            Run::Android(args) => {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                crate::android::run(root, &args)
            }
        };
        outcome.push(match result {
            Ok(()) => format!("passed   {group}: {}", s.what),
            Err(e) => format!("FAILED   {group}: {} ({e})", s.what),
        });
    }
    println!("\nlocal-tests:");
    for line in &outcome {
        println!("  {line}");
    }
    let failed = outcome.iter().filter(|l| l.starts_with("FAILED")).count();
    if failed > 0 { Err(format!("local-tests: {failed} failed")) } else { Ok(()) }
}

fn describe(run: &Run) -> String {
    match run {
        Run::Cargo(args, env) => {
            let env: Vec<String> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!("{}cargo {}", env.iter().map(|e| format!("{e} ")).collect::<String>(), args.join(" "))
        }
        Run::Android(args) => format!("cargo xtask android {}", args.join(" ")),
    }
}

fn cargo(args: &str, env: &[(&str, &str)]) -> Run {
    Run::Cargo(
        args.split_whitespace().map(String::from).collect(),
        env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    )
}

/// A program of this name on the PATH.
fn on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(program)).find(|p| p.is_file())
}

/// `None` if `program` is on the PATH, else what is missing.
fn needs(program: &str) -> Option<String> {
    on_path(program).is_none().then(|| format!("no `{program}` on the PATH"))
}

fn steps(root: &Path, group: &str) -> Vec<Step> {
    let os = std::env::consts::OS;
    match (group, os) {
        ("tray", "linux") => {
            let compositor = ["kwin_wayland", "weston"].into_iter().find(|c| on_path(c).is_some());
            let lavapipe = ["lvp_icd.json", &format!("lvp_icd.{}.json", std::env::consts::ARCH)]
                .iter()
                .any(|f| Path::new("/usr/share/vulkan/icd.d").join(f).exists());
            vec![
                Step {
                    what: "the StatusNotifierItem backend on a D-Bus of its own".into(),
                    missing: needs("dbus-daemon"),
                    run: cargo("test -p kompoz-tray --test tray_bus", &[("KOMPOZ_DBUS_REQUIRED", "1")]),
                },
                Step {
                    what: format!("the tray icon's panel on {}", compositor.unwrap_or("a compositor")),
                    missing: match (compositor, lavapipe) {
                        (None, _) => Some("neither kwin_wayland nor weston on the PATH".into()),
                        (_, false) => Some("no lavapipe (Mesa's lvp_icd.json in /usr/share/vulkan/icd.d)".into()),
                        _ => None,
                    },
                    run: cargo(
                        "test -p kompoz-platform --test wayland_display panel",
                        &[
                            ("KOMPOZ_DISPLAY_TESTS", "1"),
                            ("KOMPOZ_TEST_COMPOSITOR", if compositor == Some("weston") { "weston" } else { "kwin" }),
                            ("KOMPOZ_XKB_REQUIRED", "1"),
                        ],
                    ),
                },
            ]
        }
        ("tray", "windows") => vec![Step {
            what: "the tray icons in the notification area, their panel".into(),
            missing: None,
            run: cargo(
                "test -p kompoz-platform --test win32_windows",
                &[("KOMPOZ_DISPLAY_TESTS", "1"), ("KOMPOZ_GPU_REQUIRED", "1")],
            ),
        }],
        ("tray", "macos") => vec![Step {
            what: "the tray icons in the status bar, their panel".into(),
            missing: None,
            run: cargo(
                "test -p kompoz-platform --test macos_display",
                &[("KOMPOZ_DISPLAY_TESTS", "1"), ("KOMPOZ_GPU_REQUIRED", "1")],
            ),
        }],
        ("webview", "linux") => vec![Step {
            what: "the WebView on WPE WebKit".into(),
            missing: (!has_library("libWPEWebKit-2.0.so.1"))
                .then(|| "no WPE WebKit 2 (libWPEWebKit-2.0.so.1: the wpewebkit package)".into()),
            run: cargo("test -p kompoz-webview --test wpe_webview", &[("KOMPOZ_WPE_REQUIRED", "1")]),
        }],
        ("webview", "windows" | "macos") => vec![Step {
            what: format!("the WebView on {} in a real window", if os == "windows" { "WebView2" } else { "WKWebView" }),
            missing: None,
            run: cargo("test -p kompoz-webview --test webview_display", &[("KOMPOZ_DISPLAY_TESTS", "1")]),
        }],
        ("gradle", _) => {
            let missing = gradle_missing(root);
            vec![
                Step {
                    what: "the showcase's APK by Gradle (both ABIs)".into(),
                    missing: missing.clone(),
                    run: Run::Android(vec!["build".into()]),
                },
                Step {
                    what: "the Android modules' host tests by Gradle".into(),
                    missing,
                    run: Run::Android(vec!["unit-tests".into()]),
                },
            ]
        }
        (group, os) => vec![Step {
            what: format!("the {group} tests"),
            missing: Some(format!("none on {os}")),
            run: cargo("", &[]),
        }],
    }
}

/// Whether the dynamic linker finds `name` (the directories it searches by default and LD_LIBRARY_PATH's).
fn has_library(name: &str) -> bool {
    let mut dirs: Vec<PathBuf> =
        std::env::var_os("LD_LIBRARY_PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    dirs.extend(
        ["/usr/lib", "/usr/lib64", "/lib", "/usr/local/lib", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu"]
            .map(PathBuf::from),
    );
    dirs.iter().any(|d| d.join(name).exists())
}

/// What the Gradle build lacks here, if anything: the SDK with the app's NDK, Java, cargo-ndk, the wrapper's
/// distribution already in ~/.gradle (Gradle runs offline).
fn gradle_missing(root: &Path) -> Option<String> {
    let sdk = std::env::var_os("ANDROID_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Android/Sdk")))
        .filter(|p| p.is_dir());
    let Some(sdk) = sdk else { return Some("no Android SDK (ANDROID_HOME, or ~/Android/Sdk)".into()) };
    let project = root.join("examples/showcase/android");
    let ndk = std::fs::read_to_string(project.join("app/build.gradle.kts")).ok().and_then(|s| ndk_release(&s));
    match ndk {
        Some(v) if !sdk.join("ndk").join(&v).is_dir() => return Some(format!("the SDK has no NDK {v} (the app's)")),
        None => return Some("the app's NDK version not found (ndkRelease in app/build.gradle.kts)".into()),
        _ => {}
    }
    if let Some(why) = needs("java").or_else(|| needs("cargo-ndk")) {
        return Some(why);
    }
    let wrapper = std::fs::read_to_string(project.join("gradle/wrapper/gradle-wrapper.properties")).unwrap_or_default();
    let Some(dist) = wrapper_distribution(&wrapper) else {
        return Some("the Gradle wrapper's distribution not found".into());
    };
    let home = std::env::var_os("GRADLE_USER_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".gradle")))
        .unwrap_or_default();
    (!home.join("wrapper/dists").join(&dist).is_dir())
        .then(|| format!("Gradle's {dist} isn't in {} (it would be downloaded)", home.join("wrapper/dists").display()))
}

/// The app's NDK version in its `app/build.gradle.kts` (`val ndkRelease = "…"`).
fn ndk_release(build_script: &str) -> Option<String> {
    build_script.lines().find_map(|l| Some(l.split_once("ndkRelease =")?.1.trim().trim_matches('"').to_string()))
}

/// The directory name Gradle's wrapper unpacks its distribution under (`gradle-9.8.2-bin`), from its properties.
fn wrapper_distribution(properties: &str) -> Option<String> {
    properties
        .lines()
        .find_map(|l| l.strip_prefix("distributionUrl="))
        .and_then(|u| u.rsplit('/').next())
        .map(|f| f.trim().trim_end_matches(".zip").to_string())
        .filter(|f| !f.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_group_is_refused() {
        let e = run(Path::new("."), &["tray", "gpu"]).unwrap_err();
        assert!(e.contains("no group `gpu`"), "{e}");
    }

    #[test]
    fn every_group_has_a_step_here_that_runs_or_says_why_not() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        for group in GROUPS {
            let steps = steps(root, group);
            assert!(!steps.is_empty(), "{group}");
            for s in steps {
                match (&s.missing, &s.run) {
                    (Some(why), _) => assert!(!why.is_empty(), "{group}: {}", s.what),
                    (None, Run::Cargo(args, _)) => {
                        assert_eq!(args.first().map(String::as_str), Some("test"), "{group}")
                    }
                    (None, Run::Android(args)) => assert!(!args.is_empty(), "{group}"),
                }
            }
        }
    }

    #[test]
    fn a_step_is_described_as_it_is_run() {
        let run = cargo("test -p kompoz-tray --test tray_bus", &[("KOMPOZ_DBUS_REQUIRED", "1")]);
        assert_eq!(describe(&run), "KOMPOZ_DBUS_REQUIRED=1 cargo test -p kompoz-tray --test tray_bus");
        assert_eq!(describe(&Run::Android(vec!["unit-tests".into()])), "cargo xtask android unit-tests");
    }

    #[test]
    fn the_gradle_builds_needs_are_read_from_the_project() {
        assert_eq!(ndk_release("android {\nval ndkRelease = \"29.0.14206865\"\n}").as_deref(), Some("29.0.14206865"));
        assert_eq!(ndk_release("ndkVersion = \"27\""), None);
        let properties = "distributionBase=GRADLE_USER_HOME\n\
                          distributionUrl=https\\://services.gradle.org/distributions/gradle-9.8.2-bin.zip\n";
        assert_eq!(wrapper_distribution(properties).as_deref(), Some("gradle-9.8.2-bin"));
        assert_eq!(wrapper_distribution("distributionBase=x"), None);
        // (the project's own files read so)
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("examples/showcase/android");
        let script = std::fs::read_to_string(root.join("app/build.gradle.kts")).unwrap();
        assert!(ndk_release(&script).is_some_and(|v| v.split('.').count() == 3), "{:?}", ndk_release(&script));
        let wrapper = std::fs::read_to_string(root.join("gradle/wrapper/gradle-wrapper.properties")).unwrap();
        assert!(wrapper_distribution(&wrapper).is_some_and(|d| d.starts_with("gradle-")));
    }
}
