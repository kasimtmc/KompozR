//! `cargo xtask android filekit-check`: FileKit's dialogs on Android (the system's document picker through
//! KompozFiles, its `content://` files read and written through the ContentResolver) checked on a device or an
//! emulator: examples/filekit's app (the showcase's Gradle project with `-Pkompozr.crate=filekit`:
//! dev.kompozr.showcase.filekit) installed and started with its check asked for (a file `kompoz-filekit-check` in its
//! files). As its log says a dialog is shown ("ready: save", "ready: open <name>", "ready: folder"), the picker is
//! answered as a user would, through UI Automator (its buttons found by their texts, tapped; its list scrolled to an
//! entry not on the screen): the file saved in
//! Downloads, opened again from there, a folder of Downloads made for the check picked (and its access allowed), its
//! bookmark taken. Its log is followed until the check says "passed" or "FAILED"; then, the app ended, the system's
//! URI grants (`dumpsys activity permissions`) must hold the folder's tree grant persisted (a bookmark kept for later
//! runs: the grant a folder picker gives is on the tree's URI, not the folder's document URI).

use super::{Options, POLL_DEADLINE, UiNode, adb, adb_output, adb_output_within, dump_ui, quoted, ui_nodes};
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

/// Taps `name` in the picker's list as a user finds it: on the screen, or the list scrolled to it. A small display,
/// or one turned to landscape, shows a row or two of it (CI's emulator is 320x640: in landscape its collapsing header
/// leaves one row, the check's folder, folders listed first; the file below it not on the screen, and not in UI
/// Automator's dump either, which only has the rows laid out). The list is swiped up while each swipe still moves
/// what the screen shows; at its end (a swipe that moved nothing) it is looked at again each second while it loads,
/// for `seconds` at most. Whether `name` was tapped.
fn tap_in_list(o: &Options, name: &str, seconds: u64) -> Result<bool, String> {
    let until = Instant::now() + Duration::from_secs(seconds);
    // (what the screen showed before the last swipe: the same after it, the list is at its end)
    let mut before_swipe: Option<Vec<(String, [i32; 4])>> = None;
    loop {
        // (a dump that fails — UI Automator killed on a slow emulator — finds nothing yet: tried again)
        let nodes = dump_ui(o).and_then(|xml| ui_nodes(&xml)).unwrap_or_default();
        if let Some(node) = nodes.iter().find(|n| n.text.eq_ignore_ascii_case(name) && n.bounds[2] > n.bounds[0]) {
            let (x, y) = node.center();
            println!("  (the picker: \"{}\" tapped)", node.text);
            adb(o, &["shell", "input", "tap", &x.to_string(), &y.to_string()])?;
            std::thread::sleep(Duration::from_millis(1500));
            return Ok(true);
        }
        if Instant::now() > until {
            return Ok(false);
        }
        let shown: Vec<(String, [i32; 4])> =
            nodes.iter().filter(|n| !n.text.is_empty()).map(|n| (n.text.clone(), n.bounds)).collect();
        match scrolled_list(&nodes) {
            Some([left, top, right, bottom]) if before_swipe.as_ref() != Some(&shown) => {
                let (x, from, to) = ((left + right) / 2, top + (bottom - top) * 3 / 4, top + (bottom - top) / 4);
                println!("  (the picker: {name} not on the screen, its list swiped up)");
                let (x, from, to) = (x.to_string(), from.to_string(), to.to_string());
                adb(o, &["shell", "input", "swipe", &x, &from, &x, &to, "400"])?;
                before_swipe = Some(shown);
            }
            _ => std::thread::sleep(Duration::from_secs(1)),
        }
    }
}

/// The bounds of what a swipe in the picker scrolls: its largest scrollable view (DocumentsUI's list, or the layout
/// holding the list and its collapsing header).
fn scrolled_list(nodes: &[UiNode]) -> Option<[i32; 4]> {
    nodes
        .iter()
        .filter(|n| n.scrollable && n.bounds[2] > n.bounds[0] && n.bounds[3] > n.bounds[1])
        .max_by_key(|n| (n.bounds[2] - n.bounds[0]) * (n.bounds[3] - n.bounds[1]))
        .map(|n| n.bounds)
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
        if !tap_in_list(o, name, 20)? {
            return Err(format!("{name} isn't in the open dialog"));
        }
    } else if dialog == "folder" {
        // (the tree picker may open at the storage's top, and a dump may fail while it settles: the way to
        // Downloads tried again until the folder shows)
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            to_downloads(o, &[FOLDER])?;
            if tap_in_list(o, FOLDER, 5)? {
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

/// The system's URI grants as `dumpsys activity permissions` lists them (the app's ended by then: its persisted
/// ones are the system's to keep).
fn persisted_grants(o: &Options) -> Result<String, String> {
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    let out = adb_output(o, &["shell", "dumpsys", "activity", "permissions"], None)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// The persisted flags of the grant on the check's folder's tree (`…/tree/primary%3ADownload%2Fkompoz-filekit-check
/// [prefix]`, its flags on a line below: `persistable=0x3 persisted=0x3`); none if there is no such grant.
fn folder_grant(grants: &str) -> Option<u32> {
    let mut lines = grants.lines();
    while let Some(line) = lines.next() {
        let tree = line.contains("/tree/") && !line.contains("/document/");
        if !(tree && line.contains(&format!("%2F{FOLDER}"))) {
            continue;
        }
        // (its flags on this line or the next few, before the next grant)
        for l in std::iter::once(line).chain(lines.clone().take(4)) {
            if let Some(at) = l.find("persisted=0x") {
                let hex: String = l[at + "persisted=0x".len()..].chars().take_while(char::is_ascii_hexdigit).collect();
                return u32::from_str_radix(&hex, 16).ok();
            }
        }
        return Some(0);
    }
    None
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
            // The picked folder's bookmark kept its access: the system holds the tree's grant persisted, after the
            // app ended (what a later run opens the folder by).
            let result = result.and_then(|()| {
                let grants = persisted_grants(o)?;
                match folder_grant(&grants) {
                    Some(flags) if flags != 0 => {
                        println!("filekit-check: the folder's tree grant is persisted (0x{flags:x})");
                        Ok(())
                    }
                    Some(_) => Err("the folder's tree grant isn't persisted (persisted=0x0)".to_string()),
                    None => Err(format!("no grant of the folder's tree among the system's:\n{grants}")),
                }
            });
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
    use super::{dialogs, folder_grant, scrolled_list, verdict};

    /// `dumpsys activity permissions` with the check's folder picked (Android 15's form; the Xiaomi phone of the
    /// report had the tree's grant with `persisted=0x0`: the document's URI was what was asked to be kept).
    #[test]
    fn the_folders_tree_grant_is_found_with_its_persisted_flags() {
        let kept = "ACTIVITY MANAGER URI PERMISSIONS (dumpsys activity permissions)\n  Granted Uri Permissions:\n  \
                    * UID 10190 holds:\n    UriPermission{5d3f3a1 0 content://com.android.externalstorage.documents/\
                    tree/primary%3ADownload%2Fkompoz-filekit-check [prefix]}\n      mode=0x3 owned=[]\n      \
                    persistable=0x3 persisted=0x3\n";
        assert_eq!(folder_grant(kept), Some(3));
        let lost = kept.replace("persisted=0x3", "persisted=0x0");
        assert_eq!(folder_grant(&lost), Some(0));
        // (a document's grant inside the tree isn't the tree's)
        let document = kept.replace("check [prefix]", "check/document/primary%3ADownload%2Fkompoz-filekit-check");
        assert_eq!(folder_grant(&document), None);
        assert_eq!(folder_grant("  Granted Uri Permissions:\n"), None);
    }
    use crate::android::ui_nodes;

    /// CI's emulator in landscape (run 51749051221, attempt 3; cut): the open dialog at Downloads, one row of its
    /// list on the screen (the check's folder), the file below it not in the dump; the layout holding the header
    /// and the list is what scrolls.
    #[test]
    fn the_pickers_list_is_scrolled_where_it_scrolls() {
        let xml = "<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation=\"1\">\
            <node text=\"\" resource-id=\"com.google.android.documentsui:id/drawer_layout\" scrollable=\"false\" \
            bounds=\"[0,24][640,320]\"><node text=\"\" resource-id=\"\" class=\"android.widget.ScrollView\" \
            scrollable=\"true\" bounds=\"[0,24][640,320]\"><node text=\"\" class=\"android.widget.ScrollView\" \
            scrollable=\"false\" bounds=\"[0,24][640,228]\"><node text=\"Files in Download\" scrollable=\"false\" \
            bounds=\"[24,168][568,228]\" /></node><node text=\"\" \
            resource-id=\"com.google.android.documentsui:id/dir_list\" scrollable=\"false\" \
            bounds=\"[0,24][640,320]\"><node text=\"kompoz-filekit-check\" resource-id=\"android:id/title\" \
            scrollable=\"false\" bounds=\"[71,246][198,265]\" /></node></node></node></hierarchy>";
        let nodes = ui_nodes(xml).unwrap();
        assert!(!nodes.iter().any(|n| n.text == "kompoz-check.txt"));
        assert_eq!(scrolled_list(&nodes), Some([0, 24, 640, 320]));
        assert_eq!(scrolled_list(&nodes[..1]), None);
    }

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
