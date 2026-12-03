//! `cargo xtask dev android`: hot restart on a device or an emulator. The app is the showcase's Gradle project's
//! with `-Pkompozr.crate=<package>` (its id `dev.kompozr.showcase.<package>`, the showcase's own without a suffix),
//! a debug build for the device's ABI. A change of the Rust (or of the Kotlin syntax's `.kt` files, which are its
//! sources) rebuilds the library alone with cargo-ndk, as the Gradle build does, and pushes it into the app's own
//! files (`run-as`: a debuggable app's), where KompozActivity loads it before the APK's; then the app goes through
//! a process death — HOME (its state saved: `onSaveInstanceState`), `am kill`, started again — and comes back with
//! the state it saved, as after any process death. A change of a Gradle project's own files (its Kotlin, its
//! manifest, its resources: a directory named `android` with a Gradle build in it) builds and installs the APK again
//! instead (an install ends the app: its state starts afresh).

use super::{Options, said, start_watching};
use crate::android::{project, sdk};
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
pub(crate) struct AndroidApp {
    pub package: String,
    pub id: String,
    pub activity: String,
    /// Its library's file name (`lib<package>.so`, as cargo-ndk builds it and the APK holds it).
    pub library: String,
}

impl AndroidApp {
    pub fn of(package: &str) -> AndroidApp {
        let id = if package == "showcase" {
            "dev.kompozr.showcase".to_string()
        } else {
            format!("dev.kompozr.showcase.{package}")
        };
        AndroidApp {
            activity: format!("{id}/dev.kompozr.showcase.MainActivity"),
            id,
            package: package.to_string(),
            library: format!("lib{}.so", package.replace('-', "_")),
        }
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
fn install(workspace: &Path, adb: &Adb, app: &AndroidApp, abi: &str) -> Result<(), String> {
    let project = project(workspace);
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    println!("dev: building the APK ({abi})…");
    let status = Command::new(&gradlew)
        .current_dir(&project)
        .args(["--offline", "--no-daemon", "assembleDebug"])
        .arg(format!("-Pkompozr.crate={}", app.package))
        .arg(format!("-Pkompozr.abis={abi}"))
        .status()
        .map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    let apk = project.join("app/build/outputs/apk/debug/app-debug.apk");
    adb.run(&["install", "-r", &apk.to_string_lossy()])?;
    let _ = adb.run_as(app, "rm -rf files/kompoz-dev");
    adb.run(&["shell", "am", "start", "-W", "-n", &app.activity])
}

/// The library built by cargo-ndk for `abi` (the Gradle build's way: the `android` profile); its path.
fn build_library(workspace: &Path, app: &AndroidApp, abi: &str) -> Result<PathBuf, String> {
    let triple = abi_triple(abi).ok_or(format!("dev: no Rust target for the ABI {abi}"))?;
    println!("dev: building {} ({abi})…", app.library);
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(workspace)
        .env("ANDROID_NDK_HOME", sdk().join("ndk").join(NDK))
        .args(["ndk", "-t", abi, "--platform", MIN_SDK, "rustc", "-p", &app.package, "--lib"])
        .args(["--crate-type", "cdylib", "--profile", "android"])
        .status()
        .map_err(|e| format!("cargo ndk: {e}"))?;
    if !status.success() {
        return Err("the build failed".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| workspace.join("target"));
    Ok(target.join(triple).join("android").join(&app.library))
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

pub(super) fn session(workspace: &Path, o: &Options) -> Result<(), String> {
    let app = AndroidApp::of(o.package()?);
    let adb = Adb { serial: o.serial.as_deref() };
    let abi = adb.output(&["shell", "getprop", "ro.product.cpu.abi"])?.trim().to_string();
    if abi_triple(&abi).is_none() {
        return Err(format!("dev: the device's ABI {abi:?} has no Rust target"));
    }
    let changes = start_watching(
        workspace,
        o,
        &[
            project(workspace),
            workspace.join("crates/kompoz-platform/android"),
            workspace.join("crates/kompoz-platform/android-media"),
        ],
    )?;
    let mut installed = false;
    let mut pending = Some(Rebuild::Install);
    loop {
        if let Some(rebuild) = pending.take() {
            let done = match rebuild {
                Rebuild::Install => install(workspace, &adb, &app, &abi).map(|()| installed = true),
                Rebuild::Library if !installed => install(workspace, &adb, &app, &abi).map(|()| installed = true),
                Rebuild::Library => {
                    build_library(workspace, &app, &abi).and_then(|library| push_and_restart(&adb, &app, &library))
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
        println!("dev: changed: {}", said(&paths, workspace));
        pending = Some(rebuild_for(&paths));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_by_package() {
        let showcase = AndroidApp::of("showcase");
        assert_eq!((showcase.id.as_str(), showcase.library.as_str()), ("dev.kompozr.showcase", "libshowcase.so"));
        let webview = AndroidApp::of("webview");
        assert_eq!(webview.activity, "dev.kompozr.showcase.webview/dev.kompozr.showcase.MainActivity");
    }

    #[test]
    fn a_gradle_project_s_change_reinstalls() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let kotlin = workspace.join("crates/kompoz-platform/android/src/main/kotlin/dev/kompozr/KompozActivity.kt");
        assert_eq!(rebuild_for(&[kotlin]), Rebuild::Install);
        let manifest = workspace.join("examples/showcase/android/app/src/main/AndroidManifest.xml");
        assert_eq!(rebuild_for(&[manifest]), Rebuild::Install);
        // The Kotlin syntax's .kt files are the Rust's sources.
        let rust =
            [workspace.join("examples/showcase/src/main.rs"), workspace.join("examples/counter-kotlin/src/counter.kt")];
        assert_eq!(rebuild_for(&rust), Rebuild::Library);
        // (the platform's Rust for Android isn't a Gradle project's)
        assert_eq!(rebuild_for(&[workspace.join("crates/kompoz-platform/src/android/app.rs")]), Rebuild::Library);
    }
}
