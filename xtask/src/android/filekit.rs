//! `cargo xtask android filekit-check`: FileKit's dialogs on Android (the system's document picker through
//! KompozFiles, its `content://` files read and written through the ContentResolver) checked on a device or an
//! emulator: examples/filekit's app (the showcase's Gradle project with `-Pkompozr.crate=filekit`:
//! dev.kompozr.showcase.filekit) installed and started with its check asked for (a file `kompoz-filekit-check` in its
//! files). As its log says a dialog is shown ("ready: save", "ready: open <name>", "ready: folder"), the picker is
//! answered as a user would, through UI Automator (its buttons found by their texts, tapped): the file saved in
//! Downloads, opened again from there, a folder of Downloads made for the check picked (and its access allowed). Its
//! log is followed until the check says "passed" or "FAILED".

use super::{Options, POLL_DEADLINE, adb, adb_output, adb_output_within, dump_ui, quoted, ui_nodes};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase.filekit";
const ACTIVITY: &str = "dev.kompozr.showcase.filekit/dev.kompozr.showcase.MainActivity";
/// The folder of Downloads the folder dialog is answered with (made for the check, removed after).
const FOLDER: &str = "kompoz-filekit-check";

/// The filekit app's debug APK for `abis` (the device's when none is given).
fn build(workspace: &Path, o: &Options, abi: &str) -> Result<PathBuf, String> {
    let project = super::project(workspace);
    let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let abis = if o.abis.is_empty() { abi.to_string() } else { o.abis.join(",") };
    let status = Command::new(&gradlew)
        .current_dir(&project)
        .args(["--offline", "--no-daemon", "assembleDebug", "-Pkompozr.crate=filekit"])
        .arg(format!("-Pkompozr.abis={abis}"))
        .env("ANDROID_HOME", super::sdk())
        .status()
        .map_err(|e| format!("{}: {e}", gradlew.display()))?;
    if !status.success() {
        return Err(format!("gradle: {status}"));
    }
    Ok(project.join("app/build/outputs/apk/debug/app-debug.apk"))
}

/// `command` run by `sh` as the filekit app, its output.
fn run_as(o: &Options, command: &str) -> Result<Vec<u8>, String> {
    adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None)
}

/// The check's result in the app's log, if it has one.
fn verdict(log: &str) -> Option<Result<(), String>> {
    if log.contains("kompoz: filekit check: passed") {
        Some(Ok(()))
    } else if log.contains("kompoz: filekit check: FAILED") || log.contains("kompoz: a panic in") {
        Some(Err("the check failed".into()))
    } else {
        None
    }
}

/// The dialogs the check showed so far (its "ready: …" lines), in order.
fn dialogs(log: &str) -> Vec<String> {
    log.lines()
        .filter_map(|l| l.split_once("kompoz: filekit check: ready: ").map(|(_, d)| d.trim().to_string()))
        .collect()
}

/// Taps the first node saying one of `texts` (a button's text in any case, or a description); whether one was there.
fn tap(o: &Options, texts: &[&str]) -> Result<bool, String> {
    // (a dump that fails — UI Automator killed on a slow emulator — finds nothing yet: tried again)
    let Ok(nodes) = dump_ui(o).and_then(|xml| ui_nodes(&xml)) else { return Ok(false) };
    let found = nodes.iter().find(|n| {
        texts.iter().any(|t| n.text.eq_ignore_ascii_case(t) || n.description.eq_ignore_ascii_case(t))
            && n.bounds[2] > n.bounds[0]
    });
    let Some(node) = found else { return Ok(false) };
    let (x, y) = node.center();
    println!("  (the picker: \"{}\" tapped)", if node.text.is_empty() { &node.description } else { &node.text });
    adb(o, &["shell", "input", "tap", &x.to_string(), &y.to_string()])?;
    std::thread::sleep(Duration::from_millis(1500));
    Ok(true)
}

/// Taps one of `texts`, trying for `seconds` (the picker may still be coming up); whether it did.
fn tap_within(o: &Options, texts: &[&str], seconds: u64) -> Result<bool, String> {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if tap(o, texts)? {
            return Ok(true);
        }
        if Instant::now() > until {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Waits (20 s at most) for the system's picker (DocumentsUI, or the photo picker) to be on the screen.
fn wait_for_picker(o: &Options) {
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        let nodes = dump_ui(o).and_then(|xml| ui_nodes(&xml)).unwrap_or_default();
        if nodes.iter().any(|n| n.package.contains("documentsui") || n.package.contains("photopicker")) {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The picker shown at Downloads (its roots' drawer opened, Downloads chosen) unless `there` is on the screen.
fn to_downloads(o: &Options, there: &[&str]) -> Result<(), String> {
    let nodes = dump_ui(o).and_then(|xml| ui_nodes(&xml)).unwrap_or_default();
    if nodes.iter().any(|n| there.iter().any(|t| n.text.eq_ignore_ascii_case(t))) {
        return Ok(());
    }
    // (a picker at the storage's top: its Download folder; else the roots' drawer's Downloads)
    if tap_within(o, &["Download"], 10)? {
        return Ok(());
    }
    tap_within(o, &["Show roots"], 10)?;
    tap_within(o, &["Downloads", "Download"], 10)?;
    Ok(())
}

/// The picker answered for `dialog` (a "ready: …" line's): as a user would.
fn answer(o: &Options, dialog: &str) -> Result<(), String> {
    wait_for_picker(o);
    if dialog == "save" {
        to_downloads(o, &["Downloads", "Download"])?;
        if !tap_within(o, &["Save"], 20)? {
            return Err("the save dialog's Save button isn't there".into());
        }
    } else if let Some(name) = dialog.strip_prefix("open ") {
        to_downloads(o, &[name])?;
        if !tap_within(o, &[name], 20)? {
            return Err(format!("{name} isn't in the open dialog"));
        }
    } else if dialog == "folder" {
        // (the tree picker may open at the storage's top, and a dump may fail while it settles: the way to
        // Downloads tried again until the folder shows)
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            to_downloads(o, &[FOLDER])?;
            if tap_within(o, &[FOLDER], 5)? {
                break;
            }
            if Instant::now() > until {
                return Err(format!("{FOLDER} isn't in the folder dialog"));
            }
        }
        if !tap_within(o, &["Use this folder"], 20)? {
            return Err("the folder dialog's \"Use this folder\" isn't there".into());
        }
        // (the system asks whether the app may reach the folder)
        tap_within(o, &["Allow"], 10)?;
    }
    Ok(())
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
    // (Downloads as the check finds it: no file of an earlier run, its folder there, empty)
    let downloads = "/sdcard/Download";
    adb(
        o,
        &[
            "shell",
            &format!("rm -rf {downloads}/kompoz-check*.txt {downloads}/{FOLDER} && mkdir -p {downloads}/{FOLDER}"),
        ],
    )?;
    run_as(o, "mkdir -p files && touch files/kompoz-filekit-check")?;
    adb(o, &["logcat", "-c"])?;
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
    let started = Instant::now();
    let timeout = o.timeout.min(Duration::from_secs(300));
    let mut answered = 0;
    let result = loop {
        // (a poll the device doesn't answer is asked again: the check's own time bounds the wait)
        let Ok(log) = adb_output_within(o, &["logcat", "-d", "-s", "kompoz:*"], None, POLL_DEADLINE) else {
            if started.elapsed() > timeout {
                break Err(format!("no verdict in {timeout:?}: the device's log stopped answering"));
            }
            continue;
        };
        let log = String::from_utf8_lossy(&log).into_owned();
        if let Some(result) = verdict(&log) {
            for line in log.lines().filter(|l| l.contains("filekit check")) {
                println!("{line}");
            }
            break result.map_err(|e| format!("{e}; its log:\n{log}"));
        }
        let shown = dialogs(&log);
        if shown.len() > answered {
            let dialog = shown[answered].clone();
            println!("filekit-check: the app shows its {dialog} dialog");
            if let Err(e) = answer(o, &dialog) {
                break Err(format!("{e}; its log:\n{log}"));
            }
            answered += 1;
            continue;
        }
        let alive = adb_output_within(o, &["shell", "pidof", PACKAGE], None, POLL_DEADLINE)
            .is_ok_and(|p| !p.trim_ascii().is_empty());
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
        let _ = std::fs::write(out.join("logcat-filekit.txt"), log);
        if result.is_err()
            && let Ok(ui) = dump_ui(o)
        {
            let _ = std::fs::write(out.join("uiautomator-filekit.xml"), ui);
        }
    }
    let _ = run_as(o, "rm -f files/kompoz-filekit-check");
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    let _ = adb(o, &["shell", &format!("rm -rf {downloads}/kompoz-check*.txt {downloads}/{FOLDER}")]);
    result
}

#[cfg(test)]
mod tests {
    use super::{dialogs, verdict};

    #[test]
    fn the_checks_log_says_what_it_shows_and_how_it_went() {
        let log = "I kompoz: filekit check: ready: save\nI kompoz: filekit check: a file saved\n\
                   I kompoz: filekit check: ready: open kompoz-check.txt\n";
        assert_eq!(dialogs(log), ["save", "open kompoz-check.txt"]);
        assert_eq!(verdict(log), None);
        assert_eq!(verdict("I kompoz: filekit check: passed\n"), Some(Ok(())));
        assert!(verdict("E kompoz: filekit check: FAILED: no\n").is_some_and(|r| r.is_err()));
    }
}
