//! `cargo xtask android datastore-check [--serial <device>] [--apk <apk>] [--out <dir>]`: kompoz-datastore on Android
//! (stage 20): the showcase's app installed, a preferences file androidx DataStore 1.2.1 wrote (kompoz-datastore's
//! test fixture) put in DataStore's own folder of the app (`files/datastore/kompoz-check.preferences_pb`), the app
//! started with its DataStore check asked for (a file `kompoz-datastore-check` in its files:
//! examples/showcase/src/datastore_check.rs), its log followed to the verdict; then the file read back from the
//! device: androidx DataStore's bytes as they were, the check's two preferences after them in DataStore's format, no
//! scratch file beside it.

use super::{Options, adb, adb_output, quoted};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase";
const ACTIVITY: &str = "dev.kompozr.showcase/.MainActivity";
const FIXTURE: &str = "crates/libs/kompoz-datastore/tests/data/datastore-1.2.1.preferences_pb";
const STORE: &str = "files/datastore/kompoz-check.preferences_pb";

/// What the check leaves after androidx DataStore's preferences: `runs` = 10 (an int), `checked` = true, each a
/// PreferenceMap entry as DataStore writes it.
const ADDED: &[u8] = &[
    0x0a, 0x0a, 0x0a, 0x04, b'r', b'u', b'n', b's', 0x12, 0x02, 0x18, 0x0a, // runs: integer 10
    0x0a, 0x0d, 0x0a, 0x07, b'c', b'h', b'e', b'c', b'k', b'e', b'd', 0x12, 0x02, 0x08, 0x01, // checked: true
];

/// `command` run by `sh` as the showcase app, its output.
fn run_as(o: &Options, command: &str) -> Result<Vec<u8>, String> {
    adb_output(o, &["shell", "run-as", PACKAGE, "sh", "-c", &quoted(command)], None)
}

/// The check's result in the app's log, if it has one.
fn verdict(log: &str) -> Option<Result<(), String>> {
    if log.contains("kompoz: datastore check: passed") {
        Some(Ok(()))
    } else if log.contains("kompoz: datastore check: FAILED") || log.contains("kompoz: a panic in") {
        Some(Err("the check failed".into()))
    } else {
        None
    }
}

/// What the store's file should hold after the check.
fn expected(fixture: &[u8]) -> Vec<u8> {
    [fixture, ADDED].concat()
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    super::ci::boot(o)?;
    let abi =
        String::from_utf8_lossy(&adb_output(o, &["shell", "getprop ro.product.cpu.abi"], None)?).trim().to_string();
    let apk = match &o.apk {
        Some(apk) => apk.clone(),
        None => super::build(workspace, &Options { abis: vec![abi], ..o.clone() })?,
    };
    let fixture_path = workspace.join(FIXTURE);
    let fixture = std::fs::read(&fixture_path).map_err(|e| format!("{}: {e}", fixture_path.display()))?;
    let result = (|| {
        adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
        adb(o, &["shell", "am", "force-stop", PACKAGE])?;
        adb(o, &["push", &fixture_path.to_string_lossy(), "/data/local/tmp/kompoz-datastore-fixture"])?;
        run_as(
            o,
            &format!(
                "rm -rf files/datastore && mkdir -p files/datastore && \
                 cp /data/local/tmp/kompoz-datastore-fixture {STORE} && touch files/kompoz-datastore-check"
            ),
        )?;
        adb(o, &["logcat", "-c"])?;
        adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY])?;
        let started = Instant::now();
        let outcome = loop {
            let log = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "kompoz:*"], None)?).into_owned();
            if let Some(outcome) = verdict(&log) {
                for line in log.lines().filter(|l| l.contains("datastore check")) {
                    println!("{line}");
                }
                break outcome;
            }
            if started.elapsed() > Duration::from_secs(120) {
                break Err(format!("no verdict in 120 s; the log:\n{log}"));
            }
            std::thread::sleep(Duration::from_millis(500));
        };
        outcome?;
        let written = run_as(o, &format!("cat {STORE}"))?;
        if written != expected(&fixture) {
            return Err(format!(
                "{STORE} holds {} bytes, not androidx DataStore's {} and the check's {}: {written:02x?}",
                written.len(),
                fixture.len(),
                ADDED.len()
            ));
        }
        let listed = String::from_utf8_lossy(&run_as(o, "ls files/datastore")?).into_owned();
        if listed.split_whitespace().any(|f| f.ends_with(".tmp")) {
            return Err(format!("a scratch file left in files/datastore: {listed}"));
        }
        Ok(())
    })();
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let _ = std::fs::write(PathBuf::from(out).join("logcat-datastore.txt"), log);
    }
    let _ = run_as(o, "rm -rf files/datastore files/kompoz-datastore-check");
    let _ = adb(o, &["shell", "rm", "-f", "/data/local/tmp/kompoz-datastore-fixture"]);
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    result.map(|()| println!("datastore-check: passed ({})", apk.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verdict_is_read_from_the_log() {
        assert_eq!(verdict("I kompoz: datastore check: passed\n"), Some(Ok(())));
        assert!(verdict("E kompoz: datastore check: FAILED: no file\n").is_some_and(|r| r.is_err()));
        assert!(verdict("I kompoz: datastore check: read 11 preferences\n").is_none());
    }

    #[test]
    fn the_check_adds_its_preferences_after_androidxs() {
        let fixture = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(FIXTURE)).unwrap();
        let all = expected(&fixture);
        assert_eq!(all.len(), fixture.len() + 27);
        assert!(all.ends_with(b"\x0a\x0d\x0a\x07checked\x12\x02\x08\x01"));
    }
}
