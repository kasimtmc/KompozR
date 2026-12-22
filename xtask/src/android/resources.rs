//! `cargo xtask android resources-check --apk <apk> [--bridges <dir>] [--serial <device>]`: an APK's R classes
//! checked at run time (stage 20, the Gradle-free build's test): the showcase's debug APK (every KompozR module
//! in it; built with Gradle or without) installed and started with KompozResourcesCheck asked for (the launch
//! intent's `dev.kompozr.check.resources`: every package of the bridges that has resources — KompozR's modules and
//! the AndroidX libraries they use), its log followed to the verdict: each R field names its own resource, each
//! string of each package (kompoz-platform's 87 `values-*` among them) resolves in every locale of the APK.
//! The packages are read from the bridges' index (`cargo xtask android bridges`; target/android-bridges by
//! default): a bridge with an R.txt.

use super::{Options, adb, adb_output};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PACKAGE: &str = "dev.kompozr.showcase";
const ACTIVITY: &str = "dev.kompozr.showcase/.MainActivity";

/// The packages of the bridges with resources (an R.txt), in the index's order.
pub(super) fn packages(bridges: &Path) -> Result<Vec<String>, String> {
    let index = bridges.join(super::bridges::INDEX);
    let text = std::fs::read_to_string(&index).map_err(|e| format!("{}: {e}", index.display()))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (package, folder) = match f.as_slice() {
            ["module", _, _, package, _, folder] => (*package, *folder),
            ["artifact", _, _, package, folder] if *package != "-" => (*package, *folder),
            _ => continue,
        };
        if bridges.join(folder).join("R.txt").is_file() && !out.iter().any(|p| p == package) {
            out.push(package.to_string());
        }
    }
    Ok(out)
}

fn verdict(log: &str) -> Option<Result<(), String>> {
    if log.contains("resources check: ok") {
        Some(Ok(()))
    } else if log.contains("resources check: failed") {
        Some(Err("the check failed".into()))
    } else {
        None
    }
}

pub(super) fn run(workspace: &Path, o: &Options) -> Result<(), String> {
    let apk = o.apk.clone().ok_or("resources-check: --apk <apk>")?;
    let bridges = o.bridges.clone().unwrap_or_else(|| workspace.join("target/android-bridges"));
    let packages = packages(&bridges)?;
    if packages.is_empty() {
        return Err(format!("{}: no bridge with resources", bridges.display()));
    }
    super::ci::boot(o)?;
    let _ = adb(o, &["uninstall", PACKAGE]);
    adb(o, &["install", "-r", "-t", &apk.to_string_lossy()])?;
    adb(o, &["logcat", "-c"])?;
    let list = packages.join(",");
    adb(o, &["shell", "am", "start", "-W", "-n", ACTIVITY, "--es", "dev.kompozr.check.resources", &list])?;
    let started = Instant::now();
    let result = loop {
        let log = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-s", "KompozR:*"], None)?).into_owned();
        if let Some(result) = verdict(&log) {
            for line in log.lines().filter(|l| l.contains("resources check")) {
                println!("{line}");
            }
            break result;
        }
        if started.elapsed() > Duration::from_secs(120) {
            let all = adb_output(o, &["logcat", "-d", "-v", "threadtime", "-s", "AndroidRuntime:E", "KompozR:*"], None)
                .unwrap_or_default();
            break Err(format!("no verdict in 120 s; the log:\n{}", String::from_utf8_lossy(&all)));
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let _ = adb(o, &["shell", "am", "force-stop", PACKAGE]);
    if let Some(out) = &o.out {
        let _ = std::fs::create_dir_all(out);
        let log = adb_output(o, &["logcat", "-d", "-v", "threadtime"], None).unwrap_or_default();
        let name = apk.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let _ = std::fs::write(PathBuf::from(out).join(format!("resources-check-{name}.log")), log);
    }
    result.map(|()| println!("resources-check: {} passed ({} packages)", apk.display(), packages.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packages_with_resources_are_read_from_the_index() {
        let dir = std::env::temp_dir().join(format!("xtask-resources-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (folder, r) in
            [("modules/kompoz-platform", true), ("modules/kompoz-camera", false), ("artifacts/core", true)]
        {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            if r {
                std::fs::write(dir.join(folder).join("R.txt"), "int string a 0x7f010001\n").unwrap();
            }
        }
        std::fs::write(
            dir.join(super::super::bridges::INDEX),
            "format\t1\nmodule\tkompoz-platform\t0.3.0\tdev.kompozr\th\tmodules/kompoz-platform\n\
             module\tkompoz-camera\t0.3.0\tdev.kompozr.camera\th\tmodules/kompoz-camera\n\
             artifact\tandroidx.core:core\t1.9.0\tandroidx.core\tartifacts/core\n\
             artifact\torg.jetbrains:annotations\t23.0.0\t-\tartifacts/annotations\n",
        )
        .unwrap();
        assert_eq!(packages(&dir).unwrap(), ["dev.kompozr", "androidx.core"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(verdict("I KompozR: resources check: ok: 3 resources").unwrap().is_ok());
        assert!(verdict("E KompozR: resources check: failed: 1 of 3").unwrap().is_err());
        assert!(verdict("").is_none());
    }
}
