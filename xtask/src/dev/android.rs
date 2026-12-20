//! `cargo xtask dev android`: hot restart on a device or an emulator. The app is its own Gradle project's — android/
//! beside its manifest, as `cargo xtask new --android` makes it (its id its `[package.metadata.kompoz]` id) —, else,
//! for KompozR's own packages, the showcase's with `-Pkompozr.crate=<package>` (its id
//! `dev.kompozr.showcase.<package>`, the showcase's own without a suffix); a debug build for the device's ABI. A change of the Rust (or of the Kotlin syntax's `.kt` files, which are its
//! sources) rebuilds the library alone with cargo-ndk, as the Gradle build does, and pushes it into the app's own
//! files (`run-as`: a debuggable app's), where KompozActivity loads it before the APK's; then the app goes through
//! a process death — HOME (its state saved: `onSaveInstanceState`), `am kill`, started again — and comes back with
//! the state it saved, as after any process death. A change of a Gradle project's own files (its Kotlin, its
//! manifest, its resources: a directory named `android` with a Gradle build in it) builds and installs the APK again
//! instead (an install ends the app: its state starts afresh).

use super::{Options, said, start_watching};
use crate::android::{project, sdk};
use crate::app_crate::AppCrate;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The NDK the Gradle project builds with (its `ndkRelease`).
const NDK: &str = "29.0.14206865";
/// The app's minSdk (cargo-ndk's platform).
const MIN_SDK: &str = "29";
/// Where a library is pushed before the app copies it into its files.
const PUSHED: &str = "/data/local/tmp/kompozr-dev";

/// The app of `package` as Gradle names it.
#[derive(Debug, PartialEq)]
pub(crate) struct AndroidApp {
    pub package: String,
    pub id: String,
    pub activity: String,
    /// Its library's file name (`lib<package>.so`, `-` as `_`: as cargo-ndk builds it and the APK holds it).
    pub library: String,
    /// The Gradle project building it.
    pub project: PathBuf,
    /// Whether that is the showcase's, told which crate (`-Pkompozr.crate`).
    pub showcase: bool,
}

impl AndroidApp {
    /// A package of KompozR's workspace in the showcase's project (`workspace` KompozR's).
    pub fn of(workspace: &Path, package: &str) -> AndroidApp {
        let library = package.replace('-', "_");
        let id = if package == "showcase" {
            "dev.kompozr.showcase".to_string()
        } else {
            format!("dev.kompozr.showcase.{library}")
        };
        AndroidApp {
            activity: format!("{id}/dev.kompozr.showcase.MainActivity"),
            id,
            package: package.to_string(),
            library: format!("lib{library}.so"),
            project: project(workspace),
            showcase: true,
        }
    }

    /// The app crate's: in its own project where it has one (its `[package.metadata.kompoz]` id the application's,
    /// its activity `<id>.MainActivity` as `new` writes it), else a package of KompozR's in the showcase's.
    pub fn of_crate(workspace: &Path, app: &AppCrate) -> Result<AndroidApp, String> {
        let Some(own) = app.own_android_project() else {
            if app.manifest.is_some() {
                return Err(format!(
                    "dev: {} has no Android project (android/settings.gradle.kts beside its manifest: \
                     `cargo xtask new --android` makes one)",
                    app.package
                ));
            }
            return Ok(AndroidApp::of(workspace, &app.package));
        };
        let id = app.id.clone().ok_or(format!(
            "dev: {}'s Cargo.toml has no [package.metadata.kompoz] id (its Android project's application id)",
            app.package
        ))?;
        Ok(AndroidApp {
            activity: format!("{id}/{id}.MainActivity"),
            id,
            package: app.package.clone(),
            library: format!("lib{}.so", app.package.replace('-', "_")),
            project: own,
            showcase: false,
        })
    }
}

/// What a change needs: the APK built and installed again, or the library alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Rebuild {
    Library,
    Install,
}

/// What `paths` changing needs (a Gradle project's file: the APK; else the library).
pub(crate) fn rebuild_for(paths: &[PathBuf]) -> Rebuild {
    let gradle = |p: &Path| {
        p.ancestors().any(|a| {
            a.file_name().is_some_and(|n| n == "android")
                && (a.join("build.gradle.kts").is_file()
                    || a.join("settings.gradle.kts").is_file()
                    || a.join("src/main/AndroidManifest.xml").is_file())
        })
    };
    if paths.iter().any(|p| gradle(p)) { Rebuild::Install } else { Rebuild::Library }
}

/// The device's ABI and its Rust target.
fn abi_triple(abi: &str) -> Option<&'static str> {
    Some(match abi {
        "arm64-v8a" => "aarch64-linux-android",
        "x86_64" => "x86_64-linux-android",
        "armeabi-v7a" => "armv7-linux-androideabi",
        "x86" => "i686-linux-android",
        _ => return None,
    })
}

struct Adb<'a> {
    serial: Option<&'a str>,
}

impl Adb<'_> {
    fn command(&self) -> Command {
        let mut command = Command::new(sdk().join("platform-tools/adb"));
        if let Some(serial) = self.serial {
            command.args(["-s", serial]);
        }
        command
    }

    fn run(&self, args: &[&str]) -> Result<(), String> {
        let status = self.command().args(args).status().map_err(|e| format!("adb: {e}"))?;
        if status.success() { Ok(()) } else { Err(format!("adb {}: {status}", args.join(" "))) }
    }

    fn output(&self, args: &[&str]) -> Result<String, String> {
        let out = self.command().args(args).stderr(Stdio::inherit()).output().map_err(|e| format!("adb: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(format!("adb {}: {}", args.join(" "), out.status))
        }
    }

    /// `command` run by `sh` as the app (its data directory the current one).
    fn run_as(&self, app: &AndroidApp, command: &str) -> Result<String, String> {
        self.output(&["shell", "run-as", &app.id, "sh", "-c", &format!("'{}'", command.replace('\'', "'\\''"))])
    }
}

/// The APK built for `abi` and installed (`-r`: the app's data kept); the library pushed before removed (the
/// APK's is newer).
fn install(adb: &Adb, app: &AndroidApp, abi: &str) -> Result<(), String> {
    let project = &app.project;
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    println!("dev: building the APK ({abi}) in {}…", project.display());
    let mut gradle = Command::new(&gradlew);
    gradle.current_dir(project).args(["--offline", "--no-daemon", "assembleDebug"]);
    if app.showcase {
        gradle.arg(format!("-Pkompozr.crate={}", app.package));
    }
    let status =
        gradle.arg(format!("-Pkompozr.abis={abi}")).status().map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    let apk = project.join("app/build/outputs/apk/debug/app-debug.apk");
    adb.run(&["install", "-r", &apk.to_string_lossy()])?;
    let _ = adb.run_as(app, "rm -rf files/kompoz-dev");
    adb.run(&["shell", "am", "start", "-W", "-n", &app.activity])
}

/// cargo-ndk's build of the library for `abi` (the Gradle build's way: the `android` profile), in the app crate's
/// workspace (its manifest given where it has one).
fn library_command(app_crate: &AppCrate, abi: &str) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command
        .current_dir(&app_crate.workspace)
        .env("ANDROID_NDK_HOME", sdk().join("ndk").join(NDK))
        .args(["ndk", "-t", abi, "--platform", MIN_SDK, "rustc", "-p", &app_crate.package, "--lib"])
        .args(["--crate-type", "cdylib", "--profile", "android"]);
    if let Some(manifest) = &app_crate.manifest {
        command.arg("--manifest-path").arg(manifest);
    }
    command
}

/// The library built by cargo-ndk for `abi`; its path (in the app crate's target directory).
fn build_library(app_crate: &AppCrate, app: &AndroidApp, abi: &str) -> Result<PathBuf, String> {
    let triple = abi_triple(abi).ok_or(format!("dev: no Rust target for the ABI {abi}"))?;
    println!("dev: building {} ({abi})…", app.library);
    let status = library_command(app_crate, abi).status().map_err(|e| format!("cargo ndk: {e}"))?;
    if !status.success() {
        return Err("the build failed".into());
    }
    Ok(app_crate.target_dir.join(triple).join("android").join(&app.library))
}

/// The library pushed into the app's files and the app brought back through a process death.
fn push_and_restart(adb: &Adb, app: &AndroidApp, library: &Path) -> Result<(), String> {
    let pushed = format!("{PUSHED}-{}", app.library);
    adb.run(&["push", &library.to_string_lossy(), &pushed])?;
    adb.run_as(app, &format!("mkdir -p files/kompoz-dev && cp {pushed} files/kompoz-dev/{}", app.library))?;
    let _ = adb.run(&["shell", "rm", "-f", &pushed]);
    // Its state saved as it stops (HOME), its process killed, started again: restored.
    adb.run(&["shell", "input", "keyevent", "KEYCODE_HOME"])?;
    std::thread::sleep(Duration::from_millis(1500));
    adb.run(&["shell", "am", "kill", &app.id])?;
    let started = Instant::now();
    while !adb.output(&["shell", "pidof", &app.id]).unwrap_or_default().trim().is_empty() {
        if started.elapsed() > Duration::from_secs(10) {
            return Err("am kill: the app's process is still there".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    adb.run(&["shell", "am", "start", "-W", "-n", &app.activity])
}

pub(super) fn session(workspace: &Path, app_crate: &AppCrate, o: &Options) -> Result<(), String> {
    let app = AndroidApp::of_crate(workspace, app_crate)?;
    let adb = Adb { serial: o.serial.as_deref() };
    let abi = adb.output(&["shell", "getprop", "ro.product.cpu.abi"])?.trim().to_string();
    if abi_triple(&abi).is_none() {
        return Err(format!("dev: the device's ABI {abi:?} has no Rust target"));
    }
    let changes = start_watching(
        app_crate,
        o,
        &[
            app.project.clone(),
            workspace.join("crates/core/kompoz-platform/android"),
            workspace.join("crates/libs/kompoz-media/android"),
            workspace.join("crates/libs/kompoz-webview/android"),
            workspace.join("crates/libs/kompoz-filekit/android"),
            workspace.join("crates/libs/kompoz-secrets/android"),
            workspace.join("crates/libs/kompoz-storage-volumes/android"),
            workspace.join("crates/libs/kompoz-authentication/android"),
            workspace.join("crates/libs/kompoz-haptics/android"),
            workspace.join("crates/libs/kompoz-camera/android"),
            workspace.join("crates/libs/kompoz-notifications/android"),
        ],
    )?;
    let mut installed = false;
    let mut pending = Some(Rebuild::Install);
    loop {
        if let Some(rebuild) = pending.take() {
            let done = match rebuild {
                Rebuild::Install => install(&adb, &app, &abi).map(|()| installed = true),
                Rebuild::Library if !installed => install(&adb, &app, &abi).map(|()| installed = true),
                Rebuild::Library => {
                    build_library(app_crate, &app, &abi).and_then(|library| push_and_restart(&adb, &app, &library))
                }
            };
            match done {
                Ok(()) => println!(
                    "dev: {} on the device",
                    match rebuild {
                        Rebuild::Install => "installed and started",
                        Rebuild::Library => "restarted, its state kept",
                    }
                ),
                Err(why) => println!("dev: {why}; the app goes on as it was"),
            }
        }
        let paths = loop {
            if let Some(paths) = changes.next(Duration::from_secs(3600)).map_err(|()| "dev: the watcher stopped")? {
                break paths;
            }
        };
        println!("dev: changed: {}", said(&paths, &app_crate.workspace));
        pending = Some(rebuild_for(&paths));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_by_package() {
        let workspace = crate::workspace();
        let showcase = AndroidApp::of(&workspace, "showcase");
        assert_eq!((showcase.id.as_str(), showcase.library.as_str()), ("dev.kompozr.showcase", "libshowcase.so"));
        assert_eq!((showcase.project, showcase.showcase), (workspace.join("examples/showcase/android"), true));
        let webview = AndroidApp::of(&workspace, "webview");
        assert_eq!(webview.activity, "dev.kompozr.showcase.webview/dev.kompozr.showcase.MainActivity");
        // (an application id takes no `-`: the package's `_`, as the Gradle build's suffix)
        let kotlin = AndroidApp::of(&workspace, "counter-kotlin");
        assert_eq!(
            (kotlin.id.as_str(), kotlin.library.as_str()),
            ("dev.kompozr.showcase.counter_kotlin", "libcounter_kotlin.so")
        );
    }

    /// An app `cargo xtask new --android` made outside KompozR's workspace: its own Gradle project, its own id and
    /// activity, its library built in its own workspace; one without an Android project is told how to make one.
    #[test]
    fn an_app_made_elsewhere_uses_its_own_android_project() {
        let root = crate::workspace();
        let place = root.join("target/xtask-tests").join(format!("dev-android-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        let place_text = place.to_string_lossy().into_owned();
        crate::new::run(&root, &["my-app", "--path", &place_text, "--android"]).unwrap();
        crate::new::run(&root, &["no-android", "--path", &place_text]).unwrap();
        let app_crate = AppCrate::find(&root, None, Some(Path::new("my-app")), &place).unwrap();
        let app = AndroidApp::of_crate(&root, &app_crate).unwrap();
        let dir = crate::app_crate::canonical(&place.join("my-app")).unwrap();
        assert_eq!(app.project, dir.join("android"));
        assert!(!app.showcase);
        assert_eq!(app.id, "com.example.my_app");
        assert_eq!(app.activity, "com.example.my_app/com.example.my_app.MainActivity");
        assert_eq!(app.library, "libmy_app.so");
        // (the activity `new` wrote is the one started)
        let activity = dir.join("android/app/src/main/kotlin/com/example/my_app/MainActivity.kt");
        assert!(std::fs::read_to_string(activity).unwrap().starts_with("package com.example.my_app\n"));
        let ndk = library_command(&app_crate, "x86_64");
        let args: Vec<String> = ndk.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(args.windows(2).any(|w| w == ["-p", "my-app"]), "{args:?}");
        assert_eq!(
            args[args.len() - 2..],
            ["--manifest-path".to_string(), dir.join("Cargo.toml").to_string_lossy().into_owned()]
        );
        assert_eq!(ndk.get_current_dir(), Some(app_crate.workspace.as_path()));
        let without = AppCrate::find(&root, None, Some(Path::new("no-android")), &place).unwrap();
        assert!(AndroidApp::of_crate(&root, &without).unwrap_err().contains("new --android"));
        // (KompozR's own package: the showcase's project)
        let counter = AppCrate::find(&root, Some("counter"), None, &root).unwrap();
        assert!(AndroidApp::of_crate(&root, &counter).unwrap().showcase);
        std::fs::remove_dir_all(&place).unwrap();
    }

    #[test]
    fn a_gradle_project_s_change_reinstalls() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let kotlin =
            workspace.join("crates/core/kompoz-platform/android/src/main/kotlin/dev/kompozr/KompozActivity.kt");
        assert_eq!(rebuild_for(&[kotlin]), Rebuild::Install);
        let manifest = workspace.join("examples/showcase/android/app/src/main/AndroidManifest.xml");
        assert_eq!(rebuild_for(&[manifest]), Rebuild::Install);
        // The Kotlin syntax's .kt files are the Rust's sources.
        let rust =
            [workspace.join("examples/showcase/src/main.rs"), workspace.join("examples/counter-kotlin/src/counter.kt")];
        assert_eq!(rebuild_for(&rust), Rebuild::Library);
        // (the platform's Rust for Android isn't a Gradle project's)
        assert_eq!(rebuild_for(&[workspace.join("crates/core/kompoz-platform/src/android/app.rs")]), Rebuild::Library);
    }
}
