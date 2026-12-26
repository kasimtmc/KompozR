//! `cargo xtask android broadcast-check [--serial <device>] [--apk <apk>] [--out <dir>]`: kompoz-broadcast on Android
//! (stage 20): the showcase's app installed and started with its broadcast check asked for (a file
//! `kompoz-broadcast-check` in its files: examples/showcase/src/broadcast_check.rs), which registers three receivers
//! of `dev.kompozr.check.BROADCAST` while resumed. The shell then sends that ordered broadcast (`am broadcast`, which
//! waits for the result): the receiver of a permission nobody holds isn't reached, the one of a permission the shell
//! holds answers `RESULT_OK` with the app's selection as it is then and the file the intent names in the result's
//! extras, the last puts those extras' URIs as the result's data — read back from `am`'s "Broadcast completed"
//! line. Then the app goes to the background (HOME: paused, its receivers unregistered) and the same broadcast comes
//! back with its own result, 0 and no data.

use super::{Options, adb, adb_output, quoted};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase";
const ACTIVITY: &str = "dev.kompozr.showcase/.MainActivity";
const ACTION: &str = "dev.kompozr.check.BROADCAST";
const NAME: &str = "dev.kompozr.check.extra.NAME";
/// What the receivers answer while resumed: the selection (changed after they were registered) and the intent's file.
const ANSWER: &str = "file:///sdcard/a.txt,file:///sdcard/b.png,file:///sdcard/ş c.txt";

/// `command` run by `sh` as the showcase app, its output.
fn run_as(o: &Options, command: &str) -> Result<Vec<u8>, String> {
    adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None)
}

/// A broadcast's result as `am broadcast` prints it ("Broadcast completed: result=-1, data=\"…\""): its code and
/// data.
fn completed(output: &str) -> Option<(i32, Option<String>)> {
    let line = output.lines().find_map(|l| l.trim().strip_prefix("Broadcast completed: result="))?;
    let code_end = line.find(|c: char| c != '-' && !c.is_ascii_digit()).unwrap_or(line.len());
    let code = line[..code_end].parse().ok()?;
    let data = line.find("data=\"").map(|i| {
        let rest = &line[i + 6..];
        // (the data ends at its closing quote, before ", extras" or the line's end)
        let end = rest.rfind("\", extras:").or_else(|| rest.rfind('"')).unwrap_or(rest.len());
        rest[..end].to_string()
    });
    Some((code, data))
}

/// The ordered broadcast sent from the shell, its result.
fn send(o: &Options) -> Result<(i32, Option<String>), String> {
    let output = adb_output(
        o,
        &["shell", &format!("am broadcast -a {ACTION} -p {PACKAGE} --es {NAME} {}", quoted("ş c.txt"))],
        None,
    )?;
    let output = String::from_utf8_lossy(&output).into_owned();
    completed(&output).ok_or_else(|| format!("no result in am broadcast's output:\n{output}"))
}

/// The app's log (its `kompoz` lines).
fn log(o: &Options) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None)?).into_owned())
}

/// Waits until the app's log has every line of `lines`.
fn wait_for(o: &Options, lines: &[&str]) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let log = log(o)?;
        if log.contains("FAILED") || log.contains("kompoz: a panic in") {
            return Err(format!("the check failed; the log:\n{log}"));
        }
        if lines.iter().all(|l| log.contains(l)) {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(120) {
            return Err(format!("no {lines:?} in 120 s; the log:\n{log}"));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    super::ci::boot(o)?;
    let abi =
        String::from_utf8_lossy(&adb_output(o, &["shell", "getprop ro.product.cpu.abi"], None)?).trim().to_string();
    let apk = match &o.apk {
        Some(apk) => apk.clone(),
        None => super::build(workspace, &Options { abis: vec![abi], ..o.clone() })?,
    };
    let result = (|| {
        adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
        adb(o, &["shell", "am", "force-stop", PACKAGE])?;
        run_as(o, "touch files/kompoz-broadcast-check")?;
        adb(o, &["logcat", "-c"])?;
        adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
        wait_for(
            o,
            &[
                "kompoz: broadcast check: resumed: receivers registered",
                "kompoz: broadcast check: the selection changed",
            ],
        )?;
        let resumed = send(o)?;
        println!("broadcast-check: resumed: {resumed:?}");
        if resumed != (-1, Some(ANSWER.to_string())) {
            return Err(format!("resumed, the broadcast's result is {resumed:?}, not (-1, {ANSWER:?})"));
        }
        adb(o, &["shell", "input", "keyevent", "KEYCODE_HOME"])?;
        wait_for(o, &["kompoz: broadcast check: paused: receivers unregistered"])?;
        let paused = send(o)?;
        println!("broadcast-check: paused: {paused:?}");
        if paused != (0, None) {
            return Err(format!("paused, the broadcast's result is {paused:?}, not its own (0, no data)"));
        }
        let log = log(o)?;
        for line in log.lines().filter(|l| l.contains("broadcast check")) {
            println!("{line}");
        }
        Ok(())
    })();
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let _ = std::fs::write(PathBuf::from(out).join("logcat-broadcast.txt"), log);
    }
    let _ = run_as(o, "rm -f files/kompoz-broadcast-check");
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    result.map(|()| println!("broadcast-check: passed ({})", apk.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn am_broadcasts_result_is_read() {
        let out = "Broadcasting: Intent { act=dev.kompozr.check.BROADCAST flg=0x400000 pkg=dev.kompozr.showcase (has \
                   extras) }\nBroadcast completed: result=-1, data=\"file:///sdcard/a.txt,file:///sdcard/ş c.txt\", \
                   extras: Bundle[mParcelledData.dataSize=180]\n";
        assert_eq!(completed(out), Some((-1, Some("file:///sdcard/a.txt,file:///sdcard/ş c.txt".into()))));
        assert_eq!(completed("Broadcasting: Intent { }\nBroadcast completed: result=0\n"), Some((0, None)));
        assert_eq!(completed("Broadcast completed: result=5, data=\"x\"\n"), Some((5, Some("x".into()))));
        assert_eq!(completed("Broadcasting: Intent { }\n"), None);
    }

    #[test]
    fn the_answer_is_the_showcases() {
        let check = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/showcase/src/broadcast_check.rs"),
        )
        .unwrap();
        for part in ["file:///sdcard/a.txt", "file:///sdcard/b.png", ACTION, NAME] {
            assert!(check.contains(part), "{part}");
        }
        assert!(ANSWER.ends_with("file:///sdcard/ş c.txt"));
    }
}
