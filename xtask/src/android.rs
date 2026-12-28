//! `cargo xtask android …`: the showcase on Android (examples/showcase/android, its Gradle project: KompozR's Kotlin
//! side and the showcase's library built by cargo-ndk), built, installed and run by a script on a device or an
//! emulator through adb:
//!
//! ```text
//! cargo xtask android build [--abi <abi>]… [--release]
//!     the APK (debug, or release: R8, unsigned — `install --release` signs it), its library for each ABI (arm64-v8a and x86_64; one with --abi)
//! cargo xtask android install [--serial <device>] [--abi <abi>]… [--release]
//!     built, then installed (`adb install -r`); a release APK signed first with the debug key, as Gradle's debug
//!     signingConfig would (zipalign, then apksigner, the SDK's newest build tools; ~/.android/debug.keystore,
//!     made as Gradle makes it where it isn't there yet), so that R8's build runs on a phone
//! cargo xtask android shots --out <dir> --script "<script>" [--serial <device>] [--option NAME=VALUE]…
//!                           [--headless --abi <abi>] [--timeout <seconds>]
//!     the installed app run by a script (KOMPOZ_SCRIPT and the options as files in its files: `run-as`, so a debug
//!     build), until the script quits; its shots pulled into <dir>. With --headless the showcase's own program for
//!     the device's ABI instead, pushed to /data/local/tmp and run there on the headless platform (the same GPU, the
//!     same fonts): its shots the window's, pixel for pixel, as the Windows test compares them.
//! cargo xtask android compare <dir> <dir>
//!     the shots of two runs compared (the same pictures, byte for byte: one encoder)
//! cargo xtask android a11y [--serial <device>] [--steps "<steps>"] [--autofill] [--out <dir>]
//!     the installed debug app's accessibility as a service sees it, without TalkBack: its probe (an
//!     instrumentation of the app, examples/showcase/android/app/src/debug: `am instrument`) runs the steps (dump,
//!     clicks, scrolls, texts, selections, events: A11yProbe.kt's) and reports; then `uiautomator dump`'s tree is
//!     checked (the app's virtual views there: classes, texts, states). Fails on a step that failed or a tree that
//!     lacks them. With --out: the report and the dump kept there. With --autofill the probe's own autofill
//!     service (ProbeAutofillService: it logs the structure it is given, offers "KompozR probe") is the device's
//!     for the run (an emulator has none), its log shown after.
//! cargo xtask android ci-emulator [--serial <device>] [--apk <apk>] [--out <dir>]
//!     what CI's emulator job checks, on an emulator (ci.rs): the APK installed (built for x86_64 without --apk);
//!     the app's scripted shots against its headless run's; its accessibility (`a11y`); text typed through the IME
//!     arriving in a field; a deep link, cold and to the running app; process death (HOME, `am kill`, relaunch: the
//!     state restored); rotation (the landscape layout's shots against the headless run's at that size). Logcat
//!     and the shots kept in <dir> (target/android-ci).
//! cargo xtask android webview-check [--serial <device>] [--apk <apk>] [--out <dir>]
//!     the WebView's engine checked (webview.rs): examples/webview's app (`-Pkompozr.crate=webview`, built for the
//!     device's ABI without --apk) installed and run with its check asked for, its log followed to its verdict
//! cargo xtask android filekit-check [--serial <device>] [--apk <apk>] [--out <dir>]
//!     FileKit's dialogs checked (filekit.rs): examples/filekit's app (`-Pkompozr.crate=filekit`) installed and run
//!     with its check asked for, the system's pickers it shows answered through UI Automator, its log followed to
//!     its verdict
//! cargo xtask android media-check [--serial <device>] [--apk <apk>] [--out <dir>]
//!     the media player's engine checked (media.rs): the showcase's app (built for the device's ABI without --apk)
//!     run with its media check asked for, its bundled clips played, a fixture made with ffmpeg pushed beside them
//!     (subtitle cues, key-frame seeks) and served by an HTTP server of the task's own through `adb reverse` (the
//!     headers on every request), its log followed to its verdict
//! cargo xtask android window-check [--serial <device>] [--apk <apk>] [--out <dir>]
//!     a video's window (window.rs): examples/videowindow's app, its check's steps — an external surface's picture
//!     behind the app's controls and an embedded one on the screen's pixels, the brightness, opaque again without
//!     them, landscape and immersive, picture-in-picture entered by itself as HOME is pressed, its action pressed in
//!     its menu, left and entered again —, its log followed to its verdict
//! cargo xtask android audio-check [--serial <emulator>] [--out <dir>] [--wav <file>]
//!     kompoz-audio's output on AAudio (audio.rs): its real-output test built for the emulator's ABI and run there
//!     (an AAudio stream opened, its callback pulling the track's frames at the device's pace); with --wav, the
//!     emulator's sound card captured to that file (QEMU_AUDIO_DRV=wav), the test's tone looked for in it
//! cargo xtask android bridges [--out <dir>] [--online]
//!     KompozR's prebuilt Android bridges (bridges.rs): each module's AAR and the libraries they use, dexed, laid out
//!     for the kompoz tool's build without Gradle (target/android-bridges)
//! cargo xtask android unit-tests [--online] [--max-workers <n>]
//!     the Android modules' host tests (unit_tests.rs: each `android/src/test`, JUnit on the JVM) run by Gradle's
//!     `testDebugUnitTest`, their reports read back: every module with tests ran some, none failed (CI's android job)
//! cargo xtask android resources-check --apk <apk> [--bridges <dir>] [--serial <device>] [--out <dir>]
//!     the showcase's APK's R classes checked at run time (resources.rs): every bridge package's resources and
//!     strings, in every locale, as the app's code reads them (KompozResourcesCheck's verdict in its log)
//! cargo xtask android datastore-check [--serial <device>] [--apk <apk>] [--out <dir>]
//!     kompoz-datastore checked (datastore.rs): a preferences file androidx DataStore wrote put in the showcase app's
//!     DataStore folder, the app run with its DataStore check asked for (the file read, edits from many coroutines),
//!     its log followed to its verdict, the file read back: DataStore's bytes, the check's preferences after them
//! cargo xtask android broadcast-check [--serial <device>] [--apk <apk>] [--out <dir>]
//!     kompoz-broadcast checked (broadcast.rs): the showcase app run with its broadcast check asked for (receivers
//!     registered while resumed), an ordered broadcast sent from the shell answered from the app's state (priorities,
//!     permissions, the result's extras), and once the app is paused, not answered
//! cargo xtask android open-app-check [--serial <device>] [--apk <apk>] [--out <dir>]
//!     another app opened by its package name (open_app.rs): the showcase's APK's manifest read for the `<queries>`
//!     its Cargo.toml names (com.android.settings), the app run with its open-app check asked for (a package that
//!     isn't installed: NotFound; a name that isn't one: Failed; Settings: Opened), its log followed to its verdict,
//!     Settings then the activity resumed; the phone left on its home screen
//! cargo xtask android foreground [--serial <device>]
//!     fails if the device's screen shows another app in use (phone.rs): what every task that runs the app on a
//!     phone (not an emulator) checks first, so the user's own apps are never interrupted
//! cargo xtask android latency [--serial <device>] [--seconds <s>] [--script "<script>"] [--option N=V]…
//!     SurfaceFlinger's frame latency of the app's surface (`dumpsys SurfaceFlinger --latency`): the refresh rate,
//!     the frames' intervals, the late ones (the 120 Hz check); the app as it runs for <s> seconds, or run by a script
//! cargo xtask android cold-start [--serial <device>] [--runs <n>]
//!     the app started cold <n> times (`am start -W -S`): its launch times (the activity's first frame, as the system
//!     measures it) and the first frame KompozR drew (its log's), with their median
//! ```
//!
//! Gradle runs offline without a daemon (`--offline --no-daemon`: everything it needs is in ~/.gradle). The SDK is
//! `ANDROID_HOME`'s (else ~/Android/Sdk), adb its platform-tools' one.

mod audio;
mod bridges;
mod broadcast;
mod ci;
mod datastore;
mod filekit;
pub(crate) mod media;
mod open_app;
mod phone;
mod resources;
mod unit_tests;
mod webview;
mod window;

use kompoz_api_index::xml;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// The app's package and activity.
const PACKAGE: &str = "dev.kompozr.showcase";
const ACTIVITY: &str = "dev.kompozr.showcase/.MainActivity";
/// Where the headless program runs on the device.
const DEVICE_DIR: &str = "/data/local/tmp/kompozr";
/// The app's minSdk (cargo-ndk's platform).
const MIN_SDK: &str = "29";

pub fn run(workspace: &Path, args: &[&str]) -> Result<(), String> {
    let (task, rest) = args.split_first().ok_or(USAGE)?;
    if *task == "bridges" {
        return bridges::run(workspace, rest);
    }
    if *task == "unit-tests" {
        return unit_tests::run(workspace, rest);
    }
    let options = Options::parse(rest)?;
    match *task {
        "build" => build(workspace, &options).map(|_| ()),
        "install" => {
            let apk = build(workspace, &options)?;
            let apk = if options.release { sign_with_debug_key(&apk)? } else { apk };
            phone::guard(&options)?;
            adb(&options, &["install", "-r", &apk.to_string_lossy()])
        }
        "shots" => {
            phone::guard(&options)?;
            shots(workspace, &options)
        }
        "a11y" => {
            phone::guard(&options)?;
            a11y(&options)
        }
        "ci-emulator" => ci::run(workspace, &options),
        "webview-check" => {
            phone::guard(&options)?;
            webview::run(workspace, &options)
        }
        "filekit-check" => {
            phone::guard(&options)?;
            filekit::run(workspace, &options)
        }
        "media-check" => {
            phone::guard(&options)?;
            media::run(workspace, &options)
        }
        "resources-check" => {
            phone::guard(&options)?;
            resources::run(workspace, &options)
        }
        "datastore-check" => {
            phone::guard(&options)?;
            datastore::run(workspace, &options)
        }
        "broadcast-check" => {
            phone::guard(&options)?;
            broadcast::run(workspace, &options)
        }
        "window-check" => {
            phone::guard(&options)?;
            window::run(workspace, &options)
        }
        "open-app-check" => {
            phone::guard(&options)?;
            open_app::run(workspace, &options)
        }
        "audio-check" => audio::run(workspace, &options, options.wav.as_deref()),
        "foreground" => phone::foreground(&options),
        "latency" => {
            phone::guard(&options)?;
            phone::latency(&options)
        }
        "cold-start" => {
            phone::guard(&options)?;
            phone::cold_start(&options)
        }
        "compare" => match options.free.as_slice() {
            [a, b] => compare(Path::new(a), Path::new(b)),
            _ => Err(USAGE.into()),
        },
        _ => Err(USAGE.into()),
    }
}

const USAGE: &str = "usage: cargo xtask android build|install [--abi <abi>]… [--release] [--serial <device>] | \
                     cargo xtask android shots --out <dir> --script <script> [--serial <device>] [--option N=V]… \
                     [--headless --abi <abi>] [--timeout <s>] | cargo xtask android compare <dir> <dir> | \
                     cargo xtask android a11y [--serial <device>] [--steps <steps>] [--autofill] [--out <dir>] | \
                     cargo xtask android ci-emulator [--serial <device>] [--apk <apk>] [--out <dir>] | \
                     cargo xtask android webview-check [--serial <device>] [--apk <apk>] [--out <dir>] | \
                     cargo xtask android filekit-check [--serial <device>] [--apk <apk>] [--out <dir>] | \
                     cargo xtask android media-check [--serial <device>] [--apk <apk>] [--out <dir>] [--engine \
                     exoplayer|mediacodec] | \
                     cargo xtask android window-check [--serial <device>] [--apk <apk>] [--out <dir>] | \
                     cargo xtask android audio-check [--serial <emulator>] [--out <dir>] [--wav <file>] | \
                     cargo xtask android bridges [--out <dir>] [--online] | \
                     cargo xtask android unit-tests [--online] [--max-workers <n>] | \
                     cargo xtask android resources-check --apk <apk> [--bridges <dir>] [--serial <device>] | \
                     cargo xtask android datastore-check [--serial <device>] [--apk <apk>] [--out <dir>] | \
                     cargo xtask android broadcast-check [--serial <device>] [--apk <apk>] [--out <dir>] | \
                     cargo xtask android open-app-check [--serial <device>] [--apk <apk>] [--out <dir>] | \
                     cargo xtask android foreground [--serial <device>] | cargo xtask android latency [--serial \
                     <device>] [--seconds <s>] [--script <script>] [--option N=V]… | cargo xtask android cold-start \
                     [--serial <device>] [--runs <n>]";

#[derive(Clone, Default)]
struct Options {
    abis: Vec<String>,
    release: bool,
    serial: Option<String>,
    out: Option<PathBuf>,
    script: Option<String>,
    steps: Option<String>,
    autofill: bool,
    options: Vec<(String, String)>,
    headless: bool,
    timeout: Duration,
    /// ci-emulator: the APK to install (else built).
    apk: Option<PathBuf>,
    /// resources-check: the bridges whose packages are checked (else target/android-bridges).
    bridges: Option<PathBuf>,
    /// latency: how long the app is watched.
    seconds: u64,
    /// cold-start: how many starts.
    runs: usize,
    /// media-check: the engine the check runs (stage 17 V8: `exoplayer`, `mediacodec`; none: the app's default).
    engine: Option<String>,
    /// audio-check: the emulator's sound card's capture (QEMU_AUDIO_DRV=wav's file), looked into for the test's tone.
    wav: Option<PathBuf>,
    free: Vec<String>,
}

impl Options {
    fn parse(args: &[&str]) -> Result<Options, String> {
        let mut o = Options { timeout: Duration::from_secs(600), seconds: 10, runs: 5, ..Options::default() };
        let mut it = args.iter();
        while let Some(&arg) = it.next() {
            let mut value = || it.next().map(|v| v.to_string()).ok_or(format!("{arg}: a value is missing"));
            match arg {
                "--abi" => o.abis.push(value()?),
                "--release" => o.release = true,
                "--serial" => o.serial = Some(value()?),
                "--out" => o.out = Some(PathBuf::from(value()?)),
                "--script" => o.script = Some(value()?),
                "--steps" => o.steps = Some(value()?),
                "--autofill" => o.autofill = true,
                "--option" => {
                    let v = value()?;
                    let (name, value) = v.split_once('=').ok_or(format!("--option {v}: not NAME=VALUE"))?;
                    o.options.push((name.to_string(), value.to_string()));
                }
                "--headless" => o.headless = true,
                "--apk" => o.apk = Some(PathBuf::from(value()?)),
                "--bridges" => o.bridges = Some(PathBuf::from(value()?)),
                "--wav" => o.wav = Some(PathBuf::from(value()?)),
                "--engine" => {
                    let v = value()?;
                    if !matches!(v.as_str(), "exoplayer" | "mediacodec") {
                        return Err(format!("--engine {v}: exoplayer or mediacodec"));
                    }
                    o.engine = Some(v);
                }
                "--seconds" => {
                    let v = value()?;
                    o.seconds = v.parse().map_err(|_| format!("--seconds {v}: not seconds"))?;
                }
                "--runs" => {
                    let v = value()?;
                    o.runs = v.parse().ok().filter(|&n| n > 0).ok_or(format!("--runs {v}: not a count"))?;
                }
                "--timeout" => {
                    let v = value()?;
                    o.timeout = Duration::from_secs(v.parse().map_err(|_| format!("--timeout {v}: not seconds"))?);
                }
                other if other.starts_with("--") => return Err(format!("android: unknown option {other}")),
                other => o.free.push(other.to_string()),
            }
        }
        Ok(o)
    }
}

/// The Android SDK.
pub(crate) fn sdk() -> PathBuf {
    std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Android/Sdk"))
}

/// The Gradle project.
pub(crate) fn project(workspace: &Path) -> PathBuf {
    workspace.join("examples/showcase/android")
}

/// The APK built (debug, or release), its path.
fn build(workspace: &Path, o: &Options) -> Result<PathBuf, String> {
    let project = project(workspace);
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let mut command = Command::new(&gradlew);
    command.current_dir(&project).args(["--offline", "--no-daemon"]);
    command.arg(if o.release { "assembleRelease" } else { "assembleDebug" });
    if !o.abis.is_empty() {
        command.arg(format!("-Pkompozr.abis={}", o.abis.join(",")));
    }
    let status = command.status().map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    let apk = if o.release {
        project.join("app/build/outputs/apk/release/app-release-unsigned.apk")
    } else {
        project.join("app/build/outputs/apk/debug/app-debug.apk")
    };
    println!("{}", apk.display());
    Ok(apk)
}

/// A check app the showcase's Gradle project hosts (`-Pkompozr.crate=<krate>`: examples/webview, filekit,
/// videowindow): its debug APK for `abi` (or `--abi`'s), built, then its merged manifest checked to ask for the
/// permissions of the KompozR modules its crate links alone — as a real app's — not the showcase's own
/// (app/src/showcase/AndroidManifest.xml, merged only into the showcase).
fn build_hosted(workspace: &Path, o: &Options, abi: &str, krate: &str) -> Result<PathBuf, String> {
    let project = project(workspace);
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let abis = if o.abis.is_empty() { abi.to_string() } else { o.abis.join(",") };
    let status = Command::new(&gradlew)
        .current_dir(&project)
        .args(["--offline", "--no-daemon", "assembleDebug", &format!("-Pkompozr.crate={krate}")])
        .arg(format!("-Pkompozr.abis={abis}"))
        .env("ANDROID_HOME", sdk())
        .status()
        .map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    let report_path = project.join("app/build/outputs/logs/manifest-merger-debug-report.txt");
    let report = std::fs::read_to_string(&report_path).map_err(|e| format!("{}: {e}", report_path.display()))?;
    let own = app_own_permissions(&report);
    if !own.is_empty() {
        return Err(format!(
            "{krate}'s app asks for permissions of the app project's own manifests, not its modules': {}",
            own.join(", ")
        ));
    }
    Ok(project.join("app/build/outputs/apk/debug/app-debug.apk"))
}

/// The permissions a manifest merger report (AGP's `manifest-merger-<variant>-report.txt`) says the app project's
/// own manifests (`app/src/…`) added, rather than a module's: each `uses-permission#<name>` block whose `ADDED from`
/// or `MERGED from` lines name one of them.
fn app_own_permissions(report: &str) -> Vec<String> {
    let mut own = Vec::new();
    let mut current: Option<&str> = None;
    for line in report.lines() {
        if line.starts_with(char::is_whitespace) || line.is_empty() {
            continue;
        }
        if let Some(source) = line.strip_prefix("ADDED from ").or_else(|| line.strip_prefix("MERGED from ")) {
            let source = source.replace('\\', "/");
            if let Some(name) = current
                && !source.starts_with('[')
                && source.contains("/app/src/")
                && !own.iter().any(|o| o == name)
            {
                own.push(name.to_string());
            }
            continue;
        }
        current = line.strip_prefix("uses-permission#").or_else(|| line.strip_prefix("uses-permission-sdk-23#"));
    }
    own
}

/// The debug keystore Gradle signs debug builds with (`$ANDROID_USER_HOME`, else ~/.android).
fn debug_keystore() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".android");
    std::env::var_os("ANDROID_USER_HOME").map(PathBuf::from).unwrap_or_else(home).join("debug.keystore")
}

/// The debug key's alias and passwords, as Gradle makes and reads the debug keystore.
const DEBUG_KEY_ALIAS: &str = "androiddebugkey";
const DEBUG_KEY_PASSWORD: &str = "android";

/// The newest of the SDK's build tools in `dir` (its `build-tools`: one folder a version, `37.0.0`, `36.1.0`,
/// `35.0.0-rc1`) that has zipalign and apksigner, by their versions' numbers; none if there are none.
pub(crate) fn newest_build_tools(dir: &Path) -> Option<PathBuf> {
    let version = |name: &str| -> Option<Vec<u64>> {
        let numbers = name.split('-').next()?;
        numbers.split('.').map(|n| n.parse().ok()).collect()
    };
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((version(e.file_name().to_str()?)?, e.path())))
        .filter(|(_, path)| path.join("apksigner").is_file() && path.join("zipalign").is_file())
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, path)| path)
}

/// zipalign's arguments: `unsigned` aligned into `aligned` (4 bytes; shared libraries on 16 KB pages, `-P 16`, as
/// AGP aligns them for the devices whose pages are that size).
fn zipalign_args(unsigned: &Path, aligned: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-f", "-P", "16", "4"].map(String::from).into();
    args.extend([unsigned, aligned].map(|p| p.to_string_lossy().into_owned()));
    args
}

/// apksigner's arguments: `aligned` signed with the debug key of `keystore` into `signed`.
fn apksigner_args(keystore: &Path, aligned: &Path, signed: &Path) -> Vec<String> {
    let password = format!("pass:{DEBUG_KEY_PASSWORD}");
    let mut args: Vec<String> = vec!["sign".into(), "--ks".into(), keystore.to_string_lossy().into_owned()];
    args.extend(["--ks-key-alias", DEBUG_KEY_ALIAS, "--ks-pass", &password, "--key-pass", &password].map(String::from));
    args.extend(["--out".to_string(), signed.to_string_lossy().into_owned(), aligned.to_string_lossy().into_owned()]);
    args
}

/// keytool's arguments making the debug keystore `keystore` as Gradle does where there is none (its alias,
/// passwords, name and 30 years).
fn keytool_args(keystore: &Path) -> Vec<String> {
    let mut args: Vec<String> = vec!["-genkeypair".into(), "-keystore".into(), keystore.to_string_lossy().into_owned()];
    args.extend(
        [
            "-storetype",
            "PKCS12",
            "-alias",
            DEBUG_KEY_ALIAS,
            "-storepass",
            DEBUG_KEY_PASSWORD,
            "-keypass",
            DEBUG_KEY_PASSWORD,
            "-keyalg",
            "RSA",
            "-keysize",
            "2048",
            "-validity",
            "10950",
            "-dname",
            "CN=Android Debug,O=Android,C=US",
        ]
        .map(String::from),
    );
    args
}

/// `program` with `args`; an error if it can't run or fails.
fn run_tool(program: &Path, args: &[String]) -> Result<(), String> {
    let status = Command::new(program).args(args).status().map_err(|e| format!("{}: {e}", program.display()))?;
    if status.success() { Ok(()) } else { Err(format!("{}: {status}", program.display())) }
}

/// The release APK `unsigned` (R8's, unsigned) signed with the debug key, as Gradle's debug signingConfig signs:
/// aligned by zipalign, then signed by apksigner (the schemes its minimum SDK asks for); its path
/// (`app-release.apk` beside it). The debug keystore made first where there is none yet (as Gradle makes it on a
/// first debug build).
fn sign_with_debug_key(unsigned: &Path) -> Result<PathBuf, String> {
    let all_tools = sdk().join("build-tools");
    let tools = newest_build_tools(&all_tools)
        .ok_or(format!("no build tools with zipalign and apksigner in {}", all_tools.display()))?;
    let keystore = debug_keystore();
    if !keystore.is_file() {
        if let Some(dir) = keystore.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let java_home = std::env::var_os("JAVA_HOME").map(PathBuf::from);
        let keytool = java_home.map_or_else(|| PathBuf::from("keytool"), |home| home.join("bin/keytool"));
        run_tool(&keytool, &keytool_args(&keystore))?;
    }
    let dir = unsigned.parent().ok_or("the APK has no folder")?;
    let aligned = dir.join("app-release-aligned.apk");
    let signed = dir.join("app-release.apk");
    run_tool(&tools.join("zipalign"), &zipalign_args(unsigned, &aligned))?;
    run_tool(&tools.join("apksigner"), &apksigner_args(&keystore, &aligned, &signed))?;
    let _ = std::fs::remove_file(&aligned);
    println!("{} (signed with the debug key)", signed.display());
    Ok(signed)
}

/// adb (the SDK's) with the device chosen.
fn adb_command(o: &Options) -> Command {
    let mut command = Command::new(sdk().join("platform-tools/adb"));
    if let Some(serial) = &o.serial {
        command.args(["-s", serial]);
    }
    command
}

/// The longest an adb command may take before it is taken as stuck and ended (an emulator that stopped answering:
/// a check's `uiautomator dump` or `logcat` that never returned kept a CI job waiting until its time ran out). Every
/// adb command here answers well within it — an install, a boot's `wait-for-device` included.
const ADB_DEADLINE: Duration = Duration::from_secs(600);

/// A command run, its standard output gathered (when piped), ended if it isn't done by `deadline`: its exit status
/// and output, or an error saying it was stuck.
fn finish_within(
    command: &mut Command,
    input: Option<&[u8]>,
    deadline: Duration,
) -> Result<(ExitStatus, Vec<u8>), String> {
    let mut child = command.spawn().map_err(|e| format!("{}: {e}", command.get_program().to_string_lossy()))?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        use std::io::Write;
        stdin.write_all(input).map_err(|e| format!("adb: {e}"))?;
    }
    // (read as it comes: a full pipe would hold the command up)
    let reader = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = std::io::Read::read_to_end(&mut out, &mut bytes);
            bytes
        })
    });
    let until = Instant::now() + deadline;
    let status = loop {
        match child.try_wait().map_err(|e| format!("adb: {e}"))? {
            Some(status) => break status,
            None if Instant::now() > until => {
                let _ = child.kill();
                let _ = child.wait();
                let args: Vec<String> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
                return Err(format!("adb {}: no answer in {deadline:?} (ended)", args.join(" ")));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let out = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    Ok((status, out))
}

/// adb with `args`, its output shown; an error if it fails (or is stuck: [`ADB_DEADLINE`]).
fn adb(o: &Options, args: &[&str]) -> Result<(), String> {
    let (status, _) = finish_within(adb_command(o).args(args), None, ADB_DEADLINE)?;
    if status.success() { Ok(()) } else { Err(format!("adb {}: {status}", args.join(" "))) }
}

/// adb with `args` and `input` on its standard input, its output (an error if it is stuck: [`ADB_DEADLINE`]).
fn adb_output(o: &Options, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    adb_output_within(o, args, input, ADB_DEADLINE)
}

/// [`adb_output`], ended if it isn't done by `deadline` (a poll of a device that may stop answering).
fn adb_output_within(o: &Options, args: &[&str], input: Option<&[u8]>, deadline: Duration) -> Result<Vec<u8>, String> {
    let mut command = adb_command(o);
    command.args(args).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped());
    let (status, out) = finish_within(&mut command, input, deadline)?;
    if status.success() { Ok(out) } else { Err(format!("adb {}: {status}", args.join(" "))) }
}

/// How long one poll of a device's state may take (a `uiautomator dump`, a `logcat -d`, a `pidof`): a device that
/// doesn't answer by then is asked again, or the check fails, rather than waited for.
const POLL_DEADLINE: Duration = Duration::from_secs(30);

/// A shell word quoted for `sh` ('…', a quote in it closed and escaped).
fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// The option file's name of `name` (kompoz-platform's android::configuration::option_file).
fn option_file(name: &str) -> String {
    name.chars().map(|c| if c == '_' { '-' } else { c.to_ascii_lowercase() }).collect()
}

/// `cargo xtask android shots`.
fn shots(workspace: &Path, o: &Options) -> Result<(), String> {
    let out = o.out.clone().ok_or("android shots: --out <dir> is missing")?;
    let script = o.script.clone().ok_or("android shots: --script is missing")?;
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let log = if o.headless { headless_shots(workspace, o, &script, &out)? } else { app_shots(o, &script, &out)? };
    std::fs::write(out.join("log.txt"), &log).map_err(|e| format!("{}: {e}", out.display()))?;
    let shots = pngs(&out);
    println!("{} shots in {}", shots.len(), out.display());
    if shots.is_empty() {
        return Err(format!("no shots (the run's log: {})", out.join("log.txt").display()));
    }
    Ok(())
}

/// The app run by `script`: its options written into its files, started, waited for until its script ends it;
/// its shots pulled; its log (logcat's "kompoz" lines).
fn app_shots(o: &Options, script: &str, out: &Path) -> Result<String, String> {
    start_scripted(o, script)?;
    let log = await_end(o)?;
    let listed = String::from_utf8_lossy(&run_as(o, "ls files")?).into_owned();
    for name in listed.split_whitespace().filter(|n| n.ends_with(".png")) {
        let png = adb_output(o, &["exec-out", "run-as", PACKAGE, "cat", &format!("files/{name}")], None)?;
        std::fs::write(out.join(name), png).map_err(|e| format!("{name}: {e}"))?;
    }
    if log.contains("kompoz: a panic in") {
        return Err(format!("the app panicked; its log:\n{log}"));
    }
    Ok(log)
}

/// `command` run by `sh` as the app (`run-as`: its files' directory the current one), its output.
fn run_as(o: &Options, command: &str) -> Result<Vec<u8>, String> {
    adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None)
}

/// The app started anew by `script`: its last run's shots and options deleted, the options and the script written
/// into its files (KompozR's android::configuration reads them there), logcat cleared.
fn start_scripted(o: &Options, script: &str) -> Result<(), String> {
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    // (A freshly installed app has no files folder until it first runs: the options would go nowhere, and the run
    // would be an ordinary one — the system's insets and palette — with nothing said.)
    run_as(o, "mkdir -p files && rm -f files/*.png files/kompoz-*")?;
    let mut options = o.options.clone();
    options.push(("KOMPOZ_SCRIPT".into(), script.to_string()));
    for (name, value) in &options {
        let path = format!("files/{}", option_file(name));
        // (exec-in runs its command without a shell's quoting: the redirection one argument; it says nothing of
        // the command's failure, so the file is read back)
        let write = format!("cat > {path}");
        adb_output(o, &["exec-in", "run-as", PACKAGE, "sh", "-c", &write], Some(value.as_bytes()))?;
        // (exec-in can return before the device's `cat` has written: read again for a while)
        let started = Instant::now();
        let mut written = Vec::new();
        while written != value.as_bytes() && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(100));
            written = run_as(o, &format!("cat {path}")).unwrap_or_default();
        }
        if written != value.as_bytes() {
            return Err(format!("the option {name} couldn't be written into the app's {path}"));
        }
    }
    adb(o, &["logcat", "-c"])?;
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])
}

/// Until the app's script has ended it (its log says so, or that it panicked), at most `o.timeout`; its options
/// deleted then (its next start an ordinary one); its log.
fn await_end(o: &Options) -> Result<String, String> {
    let started = Instant::now();
    let log = loop {
        let log = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None)?).into_owned();
        if log.contains("kompoz: the app ended") || log.contains("kompoz: a panic in") {
            break log;
        }
        if started.elapsed() > o.timeout {
            let _ = run_as(o, "rm -f files/kompoz-*");
            return Err(format!("the app didn't end in {:?}; its log:\n{log}", o.timeout));
        }
        std::thread::sleep(Duration::from_secs(2));
    };
    run_as(o, "rm -f files/kompoz-*")?;
    Ok(log)
}

/// The showcase's program for the device's ABI (cargo-ndk, the app's profile) run headless on the device by
/// `script` with the options as its environment; its shots pulled; its output.
fn headless_shots(workspace: &Path, o: &Options, script: &str, out: &Path) -> Result<String, String> {
    let [abi] = o.abis.as_slice() else { return Err("android shots --headless: one --abi".into()) };
    let triple = match abi.as_str() {
        "arm64-v8a" => "aarch64-linux-android",
        "x86_64" => "x86_64-linux-android",
        other => return Err(format!("android shots: no Rust target for the ABI {other}")),
    };
    let ndk = sdk().join("ndk/29.0.14206865");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(workspace)
        .env("ANDROID_NDK_HOME", &ndk)
        .args(["ndk", "-t", abi, "--platform", MIN_SDK, "build", "-p", "showcase", "--bin", "showcase"])
        .args(["--profile", "android"])
        .status()
        .map_err(|e| format!("cargo ndk: {e}"))?;
    if !status.success() {
        return Err(format!("cargo ndk: {status}"));
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| workspace.join("target"));
    let program = target.join(triple).join("android/showcase");
    adb(o, &["shell", "rm", "-rf", DEVICE_DIR])?;
    adb(o, &["shell", "mkdir", "-p", DEVICE_DIR])?;
    adb(o, &["push", &program.to_string_lossy(), &format!("{DEVICE_DIR}/showcase")])?;
    let mut run = format!("cd {DEVICE_DIR} && HOME={DEVICE_DIR} KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT={} ", quoted(script));
    for (name, value) in &o.options {
        run += &format!("{name}={} ", quoted(value));
    }
    run += "./showcase 2>&1";
    let output = adb_output(o, &["shell", &run], None)?;
    let listed = String::from_utf8_lossy(&adb_output(o, &["shell", "ls", DEVICE_DIR], None)?).into_owned();
    for name in listed.split_whitespace().filter(|n| n.ends_with(".png")) {
        let png = adb_output(o, &["exec-out", "cat", &format!("{DEVICE_DIR}/{name}")], None)?;
        std::fs::write(out.join(name), png).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// The probe's instrumentation (the debug app's).
const PROBE: &str = "dev.kompozr.showcase/.A11yProbe";

/// The probe's autofill service.
const AUTOFILL_SERVICE: &str = "dev.kompozr.showcase/.ProbeAutofillService";

/// What the probe does without `--steps`: the tree and the events of the app's start.
const DEFAULT_STEPS: &str = "dump;events";

/// `cargo xtask android a11y`.
fn a11y(o: &Options) -> Result<(), String> {
    let steps = o.steps.as_deref().unwrap_or(DEFAULT_STEPS);
    if let Some(out) = &o.out {
        std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    if o.autofill {
        adb(o, &["shell", "settings", "put", "secure", "autofill_service", AUTOFILL_SERVICE])?;
        adb(o, &["logcat", "-c"])?;
    }
    let output = adb_output(o, &["shell", &probe_command(o, steps)], None);
    if o.autofill {
        let log = adb_output(o, &["logcat", "-d", "-s", "kompoz-probe:*"], None).unwrap_or_default();
        println!("{}", String::from_utf8_lossy(&log));
        adb(o, &["shell", "settings", "delete", "secure", "autofill_service"])?;
    }
    let output = String::from_utf8_lossy(&output?).into_owned();
    if let Some(out) = &o.out {
        std::fs::write(out.join("probe.txt"), &output).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    let report = probe_report(&output)?;
    println!("{report}");
    // The tree as UI Automator dumps it (the app still shown: the probe's activity is the app's).
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
    std::thread::sleep(Duration::from_secs(3));
    let xml = dump_ui(o)?;
    if let Some(out) = &o.out {
        std::fs::write(out.join("uiautomator.xml"), &xml).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    let summary = ui_summary(&ui_nodes(&xml)?);
    println!("uiautomator: {summary:?}");
    summary.check()
}

/// The shell command that runs the probe with `steps` (until it finishes: `-w`); on an emulator, the system's
/// dialog saying the app isn't responding answered "Wait" (`anrwait`: see [`dump_ui`]).
fn probe_command(o: &Options, steps: &str) -> String {
    let anr_wait = if is_emulator(o) { "-e anrwait 1 " } else { "" };
    format!("am instrument -w {anr_wait}-e steps {} {PROBE}", quoted(steps))
}

/// The device is an emulator (its serial says so: `emulator-<port>`).
fn is_emulator(o: &Options) -> bool {
    o.serial.as_deref().is_some_and(|s| s.starts_with("emulator-"))
}

/// The probe's report in what `am instrument -w` printed (its result's bundle: `INSTRUMENTATION_RESULT: result=…`
/// lines, then its code); an error if it failed or a step of it did ("FAIL").
fn probe_report(output: &str) -> Result<String, String> {
    let report = output.split_once("result=").map_or(output, |(_, r)| r);
    let report = report.split("INSTRUMENTATION_CODE").next().unwrap_or(report).trim_end();
    if output.contains("error=") || !output.contains("INSTRUMENTATION_CODE: -1") {
        return Err(format!("the probe failed:\n{output}"));
    }
    let failed: Vec<&str> = report.lines().filter(|l| l.contains("FAIL")).collect();
    if !failed.is_empty() {
        return Err(format!("{} steps failed: {failed:?}\n{report}", failed.len()));
    }
    Ok(report.to_string())
}

/// What UI Automator sees on the screen now (`uiautomator dump`'s XML; the last dump's file deleted first: a dump
/// that fails, as on an endless animation, leaves the one before). A dump that finds no window ("null root node
/// returned by UiTestAutomationBridge": one shown a moment ago, a transition) is tried again, five times at most.
/// On an emulator, a dialog saying the app isn't responding is answered "Wait" and the screen dumped again: its
/// software GPU (lavapipe, SwiftShader) can take seconds over the app's first frame (its pipelines compiled), longer
/// than the five seconds the system waits for the window's focus event. A phone's dialog is the user's: left alone.
fn dump_ui(o: &Options) -> Result<String, String> {
    let emulator = is_emulator(o);
    let mut waited = 0;
    loop {
        let xml = dump_once(o)?;
        if emulator && waited < 5 && answer_not_responding(o, &xml)?.is_some() {
            waited += 1;
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        return Ok(xml);
    }
}

/// The system's dialog saying an app isn't responding, if `xml` (a [`dump_once`]) shows one: its "Wait" pressed, its
/// title returned (the app it names). The dialog is found by its button on the screen, not by the window with the
/// focus: CI's emulator showed one over the app while `dumpsys window` still named the launcher as focused.
fn answer_not_responding(o: &Options, xml: &str) -> Result<Option<String>, String> {
    let nodes = ui_nodes(xml).unwrap_or_default();
    let Some(wait) = nodes.iter().find(|n| n.resource_id == ANR_WAIT) else { return Ok(None) };
    let title = not_responding_title(&nodes);
    let (x, y) = wait.center();
    println!("(the system says {title}: \"Wait\")");
    adb(o, &["shell", "input", "tap", &x.to_string(), &y.to_string()])?;
    Ok(Some(title))
}

/// What the dialog saying an app isn't responding says (its title, "<app> isn't responding"), or that it says so.
fn not_responding_title(nodes: &[UiNode]) -> String {
    nodes
        .iter()
        .find(|n| n.resource_id == "android:id/alertTitle" && !n.text.is_empty())
        .map_or_else(|| "an app isn't responding".to_string(), |n| format!("\"{}\"", n.text))
}

/// The "Wait" button of the system's dialog saying an app isn't responding.
const ANR_WAIT: &str = "android:id/aerr_wait";

/// One `uiautomator dump` (see [`dump_ui`]): the whole tree, or — where that dump fails — its `--compressed` one
/// (the views that matter to accessibility only). The whole tree's dump can fail on a screen whose views change as
/// it is walked: on DocumentsUI's folder picker it threw a NullPointerException in its NAF check
/// (`AccessibilityNodeInfoDumper.childNafCheck`, a child gone) at every try on CI's emulator; the compressed tree
/// leaves those views out and still holds every text and button a check taps.
fn dump_once(o: &Options) -> Result<String, String> {
    let path = "/sdcard/kompozr-ui.xml";
    let mut why = String::new();
    for _ in 0..5 {
        for compressed in [false, true] {
            adb_output_within(o, &["shell", "rm", "-f", path], None, POLL_DEADLINE)?;
            // (a dump stuck waiting for the screen to settle is ended and tried again)
            let mut args = vec!["shell", "uiautomator", "dump"];
            if compressed {
                args.push("--compressed");
            }
            args.extend([path, "2>&1"]);
            let mut dump = adb_command(o);
            dump.args(&args).stdin(Stdio::null()).stdout(Stdio::piped());
            let dumped = match finish_within(&mut dump, None, POLL_DEADLINE) {
                Ok((_, out)) => String::from_utf8_lossy(&out).trim().to_string(),
                // (stuck, not failing: the device isn't answering — said at once, not waited for again)
                Err(e) => return Err(format!("uiautomator dump: {e}")),
            };
            let xml = adb_output_within(o, &["exec-out", "cat", path], None, POLL_DEADLINE).unwrap_or_default();
            let xml = String::from_utf8_lossy(&xml).into_owned();
            if xml.contains("<hierarchy") {
                return Ok(xml);
            }
            why = dumped;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(format!("uiautomator dump: {why}"))
}

/// A node of a `uiautomator dump`: what it is, says and does, where it is (px on the screen).
#[derive(Clone, Debug, Default, PartialEq)]
struct UiNode {
    package: String,
    resource_id: String,
    class: String,
    text: String,
    description: String,
    clickable: bool,
    checkable: bool,
    checked: bool,
    selected: bool,
    scrollable: bool,
    /// left, top, right, bottom.
    bounds: [i32; 4],
}

impl UiNode {
    /// Its text or its description is `text`.
    fn says(&self, text: &str) -> bool {
        self.text == text || self.description == text
    }

    /// Its middle (where a tap on it lands).
    fn center(&self) -> (i32, i32) {
        ((self.bounds[0] + self.bounds[2]) / 2, (self.bounds[1] + self.bounds[3]) / 2)
    }
}

/// The nodes of a `uiautomator dump` (its `<node …>` elements, depth first).
fn ui_nodes(text: &str) -> Result<Vec<UiNode>, String> {
    fn visit(e: &xml::Element, out: &mut Vec<UiNode>) {
        if e.name == "node" {
            let a = |name: &str| e.attribute(name).unwrap_or("").to_string();
            let yes = |name: &str| e.attribute(name) == Some("true");
            // ("[0,63][1080,210]")
            let numbers: Vec<i32> =
                a("bounds").split(|c: char| !(c.is_ascii_digit() || c == '-')).filter_map(|n| n.parse().ok()).collect();
            out.push(UiNode {
                package: a("package"),
                resource_id: a("resource-id"),
                class: a("class"),
                text: a("text"),
                description: a("content-desc"),
                clickable: yes("clickable"),
                checkable: yes("checkable"),
                checked: yes("checked"),
                selected: yes("selected"),
                scrollable: yes("scrollable"),
                bounds: numbers.try_into().unwrap_or_default(),
            });
        }
        for child in e.elements() {
            visit(child, out);
        }
    }
    let root = xml::parse(text).map_err(|e| format!("uiautomator's dump: {e}"))?;
    let mut out = Vec::new();
    visit(&root, &mut out);
    Ok(out)
}

/// What a `uiautomator dump` of the app shows: its nodes, their classes, those with texts, those clickable,
/// checkable and scrollable.
#[derive(Debug, Default)]
struct UiSummary {
    nodes: usize,
    classes: std::collections::BTreeMap<String, usize>,
    texts: usize,
    clickable: usize,
    checkable: usize,
    scrollable: usize,
}

impl UiSummary {
    /// The app's virtual views are there: more than the view itself, with texts, classes of their own and things
    /// to click.
    fn check(&self) -> Result<(), String> {
        let own = self.classes.keys().any(|c| c != "android.view.View" && c != "android.view.SurfaceView");
        if self.nodes > 3 && self.texts > 0 && self.clickable > 0 && own {
            Ok(())
        } else {
            Err(format!("the dump lacks the app's virtual views: {self:?}"))
        }
    }
}

/// The app's nodes in a dump, summed up.
fn ui_summary(nodes: &[UiNode]) -> UiSummary {
    let mut s = UiSummary::default();
    for node in nodes.iter().filter(|n| n.package == PACKAGE) {
        s.nodes += 1;
        *s.classes.entry(node.class.clone()).or_default() += 1;
        s.texts += !node.text.is_empty() as usize;
        s.clickable += node.clickable as usize;
        s.checkable += node.checkable as usize;
        s.scrollable += node.scrollable as usize;
    }
    s
}

/// The PNGs in `dir`, by name.
fn pngs(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".png")).collect())
        .unwrap_or_default();
    names.sort();
    names
}

/// The shots of two runs: the same names, the same pictures (one encoder: the same pixels are the same bytes).
fn compare(a: &Path, b: &Path) -> Result<(), String> {
    let (left, right) = (pngs(a), pngs(b));
    if left.is_empty() || left != right {
        return Err(format!("the runs' shots differ: {left:?} and {right:?}"));
    }
    let differ: Vec<&String> =
        left.iter().filter(|name| std::fs::read(a.join(name)).ok() != std::fs::read(b.join(name)).ok()).collect();
    if !differ.is_empty() {
        return Err(format!("these shots differ: {differ:?}"));
    }
    println!("{} shots the same: {left:?}", left.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        ANR_WAIT, UiNode, apksigner_args, app_own_permissions, keytool_args, newest_build_tools, not_responding_title,
        option_file, probe_report, quoted, ui_nodes, ui_summary, zipalign_args,
    };
    use std::path::Path;

    /// A command is waited for until its deadline, then ended (an adb poll a stuck emulator never answers: the
    /// filekit check once waited 40 minutes); one done in time gives its output.
    #[cfg(unix)]
    #[test]
    fn a_stuck_command_is_ended_at_its_deadline() {
        use super::finish_within;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        let started = Instant::now();
        let mut stuck = Command::new("sh");
        stuck.args(["-c", "sleep 30"]).stdout(Stdio::piped());
        let e = finish_within(&mut stuck, None, Duration::from_millis(300)).unwrap_err();
        assert!(e.contains("no answer") && started.elapsed() < Duration::from_secs(10), "{e}");
        let mut quick = Command::new("sh");
        quick.args(["-c", "printf abc"]).stdout(Stdio::piped());
        let (status, out) = finish_within(&mut quick, None, Duration::from_secs(10)).unwrap();
        assert!(status.success() && out == b"abc");
    }

    #[test]
    fn a_release_apk_is_signed_with_the_debug_key_as_gradle_signs_it() {
        let (unsigned, aligned, signed) =
            (Path::new("o/app-release-unsigned.apk"), Path::new("o/aligned.apk"), Path::new("o/app-release.apk"));
        assert_eq!(zipalign_args(unsigned, aligned).join(" "), "-f -P 16 4 o/app-release-unsigned.apk o/aligned.apk");
        let keystore = Path::new("/home/u/.android/debug.keystore");
        assert_eq!(
            apksigner_args(keystore, aligned, signed).join(" "),
            "sign --ks /home/u/.android/debug.keystore --ks-key-alias androiddebugkey --ks-pass pass:android \
             --key-pass pass:android --out o/app-release.apk o/aligned.apk"
        );
        let made = keytool_args(keystore).join(" ");
        assert!(made.starts_with(
            "-genkeypair -keystore /home/u/.android/debug.keystore -storetype PKCS12 -alias androiddebugkey \
             -storepass android -keypass android"
        ));
        assert!(made.ends_with("-dname CN=Android Debug,O=Android,C=US"));
        // The newest build tools having both tools, by their versions' numbers (not their names' order).
        let dir = std::env::temp_dir().join(format!("kompozr-build-tools-{}", std::process::id()));
        for (version, complete) in [("9.0.0", true), ("36.1.0", true), ("37.0.0", true), ("38.0.0-rc1", false)] {
            let tools = dir.join(version);
            std::fs::create_dir_all(&tools).unwrap();
            let names: &[&str] = if complete { &["zipalign", "apksigner"] } else { &["zipalign"] };
            for name in names {
                std::fs::write(tools.join(name), "").unwrap();
            }
        }
        assert_eq!(newest_build_tools(&dir), Some(dir.join("37.0.0")));
        std::fs::write(dir.join("38.0.0-rc1/apksigner"), "").unwrap();
        assert_eq!(newest_build_tools(&dir), Some(dir.join("38.0.0-rc1")));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(newest_build_tools(&dir), None);
    }

    #[test]
    fn uiautomators_dump_is_read() {
        let xml = "<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation=\"0\">\
                   <node index=\"0\" text=\"\" class=\"android.widget.FrameLayout\" package=\"dev.kompozr.showcase\" \
                   content-desc=\"\" clickable=\"false\" bounds=\"[0,0][1080,2400]\">\
                   <node index=\"0\" text=\"Material\" class=\"android.widget.Button\" package=\"dev.kompozr.showcase\" \
                   content-desc=\"\" checkable=\"false\" checked=\"false\" clickable=\"true\" selected=\"true\" \
                   scrollable=\"false\" bounds=\"[810,2200][1080,2337]\" />\
                   <node index=\"1\" text=\"Yakındaki &amp; yerler\" class=\"android.widget.TextView\" \
                   package=\"dev.kompozr.showcase\" content-desc=\"\" bounds=\"[40,300][600,380]\" />\
                   <node index=\"2\" text=\"\" class=\"android.widget.Switch\" package=\"dev.kompozr.showcase\" \
                   content-desc=\"Koyu\" checkable=\"true\" checked=\"true\" clickable=\"true\" \
                   bounds=\"[900,100][1040,180]\" />\
                   </node>\
                   <node index=\"1\" text=\"12:00\" class=\"android.widget.TextView\" package=\"com.android.systemui\" \
                   bounds=\"[0,0][100,60]\" /></hierarchy>";
        let nodes = ui_nodes(xml).unwrap();
        assert_eq!(nodes.len(), 5);
        let tab = &nodes[1];
        assert_eq!(
            tab,
            &UiNode {
                package: "dev.kompozr.showcase".into(),
                class: "android.widget.Button".into(),
                text: "Material".into(),
                clickable: true,
                selected: true,
                bounds: [810, 2200, 1080, 2337],
                ..UiNode::default()
            }
        );
        assert_eq!(tab.center(), (945, 2268));
        assert!(nodes[2].says("Yakındaki & yerler") && nodes[3].says("Koyu") && nodes[3].checked);
        // Only the app's nodes are summed up: four, two with texts, two clickable, one checkable.
        let summary = ui_summary(&nodes);
        assert_eq!((summary.nodes, summary.texts, summary.clickable, summary.checkable), (4, 2, 2, 1));
        assert!(summary.check().is_ok());
        assert!(ui_summary(&nodes[4..]).check().is_err());
        assert!(ui_nodes("<hierarchy><node").is_err());
    }

    #[test]
    fn the_not_responding_dialogs_title_is_read() {
        let title = UiNode {
            resource_id: "android:id/alertTitle".into(),
            text: "Pixel Launcher isn't responding".into(),
            ..UiNode::default()
        };
        let wait = UiNode { resource_id: ANR_WAIT.into(), text: "Wait".into(), ..UiNode::default() };
        assert_eq!(not_responding_title(&[title, wait.clone()]), "\"Pixel Launcher isn't responding\"");
        assert_eq!(not_responding_title(&[wait]), "an app isn't responding");
    }

    #[test]
    fn the_probes_report_is_read() {
        let ok = "INSTRUMENTATION_RESULT: result=> dump\nButton text=\"Material\"\n> click:Material\ndone Button\n\
                  INSTRUMENTATION_CODE: -1\n";
        assert_eq!(probe_report(ok).unwrap(), "> dump\nButton text=\"Material\"\n> click:Material\ndone Button");
        let failed = ok.replace("done Button", "FAIL not done Button");
        assert!(probe_report(&failed).unwrap_err().contains("1 steps failed"));
        let crashed = "INSTRUMENTATION_RESULT: error=FAIL IllegalStateException: no window\nINSTRUMENTATION_CODE: 0\n";
        assert!(probe_report(crashed).is_err());
        assert!(probe_report("").is_err());
    }

    #[test]
    fn options_and_words_are_written_as_the_device_reads_them() {
        assert_eq!(option_file("KOMPOZ_SCRIPT"), "kompoz-script");
        assert_eq!(option_file("KOMPOZ_SCALE"), "kompoz-scale");
        assert_eq!(quoted("wait 30; shot a.png"), "'wait 30; shot a.png'");
        assert_eq!(quoted("it's"), "'it'\\''s'");
    }

    /// A hosted check app's permissions are its modules' alone: one the app project's own manifests add (the
    /// showcase's microphone, under app/src/) is found; a module's (`[:kompoz-camera]`) and a non-permission aren't.
    #[test]
    fn the_app_projects_own_permissions_are_found_in_the_merger_report() {
        let report = "\
-- Merging decision tree log ---
manifest
ADDED from /w/examples/showcase/android/app/src/main/AndroidManifest.xml:2:1-90:12
uses-permission#android.permission.CAMERA
ADDED from [:kompoz-camera] /w/crates/libs/kompoz-camera/android/build/intermediates/merged_manifest/debug/processDebugManifest/AndroidManifest.xml:5:5-65
\tandroid:name
\t\tADDED from /w/examples/showcase/android/app/src/main/AndroidManifest.xml:5:22-62
uses-permission#android.permission.RECORD_AUDIO
ADDED from C:\\w\\examples\\showcase\\android\\app\\src\\showcase\\AndroidManifest.xml:4:5-71
application
ADDED from /w/examples/showcase/android/app/src/main/AndroidManifest.xml:30:5-88:19
";
        assert_eq!(app_own_permissions(report), ["android.permission.RECORD_AUDIO"]);
        let modules_only = report.replace("RECORD_AUDIO\nADDED from C:", "RECORD_AUDIO\nMERGED from [:kompoz-x] C:");
        assert!(app_own_permissions(&modules_only).is_empty());
    }
}
