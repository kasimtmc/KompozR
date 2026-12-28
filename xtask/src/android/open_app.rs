//! `cargo xtask android open-app-check [--serial <device>] [--apk <apk>] [--out <dir>]`: `open_app` on Android (stage
//! 20): the showcase's APK read first (aapt2 of the SDK's build tools) — its manifest has the `<queries>` its
//! Cargo.toml's `[package.metadata.kompoz.android.queries]` names (`com.android.settings`), made by its Gradle
//! settings —, then the app installed and started with its open-app check asked for (a file `kompoz-open-app-check`
//! in its files: examples/showcase/src/open_app_check.rs), which opens a package that isn't installed (`NotFound`), a
//! name that isn't a package's (`Failed`) and Settings (`Opened`), its log followed to its verdict; Settings must
//! then be the activity resumed (`dumpsys activity activities`), brought to the front as the launcher brings it.
//! The phone is left on its home screen, the showcase stopped.

use super::{Options, adb, adb_output, quoted};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase";
const ACTIVITY: &str = "dev.kompozr.showcase/.MainActivity";
/// The app the check opens (the showcase's `open_app_check::SETTINGS`, named in its manifest's `<queries>`).
const SETTINGS: &str = "com.android.settings";

/// The app's log (its `kompoz` lines).
fn log(o: &Options) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None)?).into_owned())
}

/// Waits for the check's verdict in the app's log.
fn verdict(o: &Options) -> Result<String, String> {
    let started = Instant::now();
    loop {
        let log = log(o)?;
        if log.contains("open-app check: FAILED") || log.contains("kompoz: a panic in") {
            return Err(format!("the check failed; the log:\n{log}"));
        }
        if log.contains("kompoz: open-app check: passed") {
            return Ok(log);
        }
        if started.elapsed() > Duration::from_secs(120) {
            return Err(format!("no verdict in 120 s; the log:\n{log}"));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The packages `<queries>` names in a manifest as `aapt2 dump xmltree` prints it.
fn queried_packages(tree: &str) -> Vec<String> {
    let mut found = Vec::new();
    let (mut in_queries, mut depth) = (false, 0);
    let mut element: Option<String> = None;
    for line in tree.lines() {
        let indent = line.len() - line.trim_start().len();
        let text = line.trim_start();
        if let Some(name) = text.strip_prefix("E: ") {
            let name = name.split_whitespace().next().unwrap_or_default();
            if in_queries && indent <= depth {
                in_queries = false;
            }
            if name == "queries" {
                (in_queries, depth) = (true, indent);
            }
            element = Some(name.to_string());
        } else if in_queries
            && element.as_deref() == Some("package")
            && let Some(rest) = text
                .strip_prefix("A: http://schemas.android.com/apk/res/android:name(")
                .or_else(|| text.strip_prefix("A: android:name("))
        {
            // `A: http://schemas.android.com/apk/res/android:name(0x01010003)="com.android.settings" (Raw: "…")`
            if let Some(value) = rest.split('"').nth(1) {
                found.push(value.to_string());
            }
        }
    }
    found
}

/// The APK's manifest's `<queries>` packages.
fn apk_queries(apk: &Path) -> Result<Vec<String>, String> {
    let tools = super::newest_build_tools(&super::sdk().join("build-tools"))
        .ok_or("no Android build tools: the APK's manifest can't be read (aapt2)")?;
    let out = Command::new(tools.join("aapt2"))
        .args(["dump", "xmltree", "--file", "AndroidManifest.xml"])
        .arg(apk)
        .output()
        .map_err(|e| format!("aapt2: {e}"))?;
    if !out.status.success() {
        return Err(format!("aapt2 dump AndroidManifest.xml: {}", String::from_utf8_lossy(&out.stderr)));
    }
    Ok(queried_packages(&String::from_utf8_lossy(&out.stdout)))
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    super::ci::boot(o)?;
    let abi =
        String::from_utf8_lossy(&adb_output(o, &["shell", "getprop ro.product.cpu.abi"], None)?).trim().to_string();
    let apk = match &o.apk {
        Some(apk) => apk.clone(),
        None => super::build(workspace, &Options { abis: vec![abi], ..o.clone() })?,
    };
    let queries = apk_queries(&apk)?;
    if !queries.iter().any(|p| p == SETTINGS) {
        return Err(format!("the APK's manifest's <queries> names {queries:?}, not {SETTINGS}"));
    }
    println!("open-app-check: the APK's <queries>: {queries:?}");
    let run_as = |command: &str| adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None);
    let result = (|| {
        adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
        adb(o, &["shell", "am", "force-stop", PACKAGE])?;
        run_as("touch files/kompoz-open-app-check")?;
        adb(o, &["logcat", "-c"])?;
        adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
        let log = verdict(o)?;
        for line in log.lines().filter(|l| l.contains("open-app check")) {
            println!("{line}");
        }
        // (Settings started in a task of its own: resumed in a moment)
        let started = Instant::now();
        loop {
            let activities = adb_output(o, &["shell", "dumpsys activity activities"], None)?;
            let activities = String::from_utf8_lossy(&activities);
            let resumed: Vec<&str> =
                activities.lines().filter(|l| l.contains("ResumedActivity")).map(str::trim).collect();
            if resumed.iter().any(|l| l.contains(SETTINGS)) {
                println!("open-app-check: {SETTINGS} in front: {}", resumed.join(" | "));
                return Ok(());
            }
            if started.elapsed() > Duration::from_secs(20) {
                return Err(format!("{SETTINGS} isn't the activity resumed: {resumed:?}"));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    })();
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let _ = std::fs::write(PathBuf::from(out).join("logcat-open-app.txt"), log);
    }
    let _ = run_as("rm -f files/kompoz-open-app-check");
    let _ = adb(o, &["shell", "input", "keyevent", "KEYCODE_HOME"]);
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    result.map(|()| println!("open-app-check: passed ({})", apk.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifests_queries_are_read() {
        // (as aapt2 37's `dump xmltree` prints a manifest: attributes by their namespace's URI)
        let name = |value: &str| {
            format!("A: http://schemas.android.com/apk/res/android:name(0x01010003)=\"{value}\" (Raw: \"{value}\")")
        };
        let tree = [
            "N: android=http://schemas.android.com/apk/res/android (line=6)".to_string(),
            "  E: manifest (line=6)".into(),
            "    A: package=\"dev.kompozr.showcase\" (Raw: \"dev.kompozr.showcase\")".into(),
            "      E: uses-permission (line=27)".into(),
            format!("        {}", name("android.permission.INTERNET")),
            "      E: queries (line=30)".into(),
            "        E: package (line=31)".into(),
            format!("          {}", name("com.android.settings")),
            "        E: package (line=32)".into(),
            format!("          {}", name("com.plyg.sergi")),
            "      E: application (line=40)".into(),
            "        E: meta-data (line=41)".into(),
            format!("          {}", name("dev.kompozr.library")),
        ]
        .join("\n");
        assert_eq!(queried_packages(&tree), ["com.android.settings", "com.plyg.sergi"]);
        assert!(queried_packages("  E: manifest (line=2)\n    E: application (line=3)\n").is_empty());
    }

    #[test]
    fn the_package_is_the_showcases() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let check = std::fs::read_to_string(root.join("examples/showcase/src/open_app_check.rs")).unwrap();
        assert!(check.contains(&format!("pub const SETTINGS: &str = \"{SETTINGS}\";")));
        let manifest = std::fs::read_to_string(root.join("examples/showcase/Cargo.toml")).unwrap();
        assert!(manifest.contains(&format!("[package.metadata.kompoz.android.queries]\npackages = [\"{SETTINGS}\"]")));
    }
}
