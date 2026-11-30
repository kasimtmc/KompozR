//! `cargo xtask android webview-check`: the WebView's engine on Android (android.webkit.WebView through
//! KompozWebView) checked on a device or an emulator: examples/webview's app (the showcase's Gradle project with
//! `-Pkompozr.crate=webview`: dev.kompozr.showcase.webview) installed and started with its check asked for (a file
//! `kompoz-webview-check` in its files), its log followed until the check says "passed" or "FAILED" (a page given as
//! HTML, its title, a script's result, the JS bridge both ways, back and forward, cookies, the interceptor).

use super::{Options, adb, adb_output, quoted, sdk};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase.webview";
const ACTIVITY: &str = "dev.kompozr.showcase.webview/dev.kompozr.showcase.MainActivity";

/// The webview app's debug APK for `abis` (the device's when none is given).
fn build(workspace: &Path, o: &Options, abi: &str) -> Result<PathBuf, String> {
    let project = super::project(workspace);
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let abis = if o.abis.is_empty() { abi.to_string() } else { o.abis.join(",") };
    let status = Command::new(&gradlew)
        .current_dir(&project)
        .args(["--offline", "--no-daemon", "assembleDebug", "-Pkompozr.crate=webview"])
        .arg(format!("-Pkompozr.abis={abis}"))
        .env("ANDROID_HOME", sdk())
        .status()
        .map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    Ok(project.join("app/build/outputs/apk/debug/app-debug.apk"))
}

/// `command` run by `sh` as the webview app, its output.
fn run_as(o: &Options, command: &str) -> Result<Vec<u8>, String> {
    adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None)
}

/// The check's result in the app's log, if it has one: Ok(log) when it passed.
fn verdict(log: &str) -> Option<Result<(), String>> {
    if log.contains("kompoz: webview check: passed") {
        Some(Ok(()))
    } else if log.contains("kompoz: webview check: FAILED") || log.contains("kompoz: a panic in") {
        Some(Err("the check failed".into()))
    } else {
        None
    }
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    super::ci::boot(o)?;
    super::ci::prepare(o)?;
    let abi =
        String::from_utf8_lossy(&adb_output(o, &["shell", "getprop ro.product.cpu.abi"], None)?).trim().to_string();
    let apk = match &o.apk {
        Some(apk) => apk.clone(),
        None => build(workspace, o, &abi)?,
    };
    let _ = adb(o, &["uninstall", PACKAGE]);
    adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    run_as(o, "mkdir -p files && touch files/kompoz-webview-check")?;
    adb(o, &["logcat", "-c"])?;
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
    let started = Instant::now();
    let timeout = o.timeout.min(Duration::from_secs(300));
    let result = loop {
        let log = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None)?).into_owned();
        if let Some(result) = verdict(&log) {
            for line in log.lines().filter(|l| l.contains("webview check")) {
                println!("{line}");
            }
            break result.map_err(|e| format!("{e}; its log:\n{log}"));
        }
        // (the app gone without a verdict: it crashed)
        let alive = adb_output(o, &["shell", "pidof", PACKAGE], None).is_ok_and(|p| !p.trim_ascii().is_empty());
        if !alive && started.elapsed() > Duration::from_secs(5) {
            let all = adb_output(o, &["logcat", "-d", "-v", "threadtime", "-s", "AndroidRuntime:E", "kompoz:*"], None)
                .unwrap_or_default();
            break Err(format!("the app ended without a verdict; its log:\n{}", String::from_utf8_lossy(&all)));
        }
        if started.elapsed() > timeout {
            break Err(format!("no verdict in {timeout:?}; its log:\n{log}"));
        }
        std::thread::sleep(Duration::from_secs(2));
    };
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let _ = std::fs::write(out.join("logcat-webview.txt"), log);
    }
    let _ = run_as(o, "rm -f files/kompoz-webview-check");
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    result
}

#[cfg(test)]
mod tests {
    use super::verdict;

    #[test]
    fn the_checks_log_says_how_it_went() {
        assert_eq!(verdict("I kompoz: webview check: a script's result\n"), None);
        assert_eq!(verdict("I kompoz: webview check: passed\n"), Some(Ok(())));
        assert!(verdict("E kompoz: webview check: FAILED: timed out\n").is_some_and(|r| r.is_err()));
    }
}
