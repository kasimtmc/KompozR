//! What the compiler says when `#[kompozable]` code is wrong: the messages point at the call and name the problem.
//!
//! `tests/ui-by-rustc/` holds the cases whose messages depend on the rustc telling them (its own follow-up errors
//! and their wording change between versions), one directory per version that changed some: `1.100/` has the cases
//! as rustc 1.100 and later tell them, `1.101/` the ones 1.101 changed again, `older/` as the ones before the first
//! numbered directory do (where they have one). A case is checked in the newest directory not newer than the rustc
//! building it; a rustc changing a message again gets a directory of its own, with the cases it changed.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

/// The (major, minor) version of the rustc that builds the cases (cargo's `RUSTC`, else `rustc`).
fn rustc_version() -> Option<(u32, u32)> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = Command::new(rustc).arg("--version").output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.split_whitespace().nth(1)?.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// The cases of `tests/ui-by-rustc/` for rustc `version`, each from the newest directory not newer than it.
fn cases_by_rustc(version: (u32, u32)) -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/ui-by-rustc");
    // (case name → the version of the directory taken, the file relative to the package)
    let mut found: BTreeMap<String, ((u32, u32), PathBuf)> = BTreeMap::new();
    for dir in std::fs::read_dir(&root).expect("tests/ui-by-rustc").flatten() {
        let name = dir.file_name().to_string_lossy().into_owned();
        let since = match name.split_once('.') {
            Some((major, minor)) => (major.parse().expect("a version"), minor.parse().expect("a version")),
            None => {
                assert_eq!(name, "older", "tests/ui-by-rustc/{name}: a version or `older`");
                (0, 0)
            }
        };
        if since > version {
            continue;
        }
        for file in std::fs::read_dir(dir.path()).expect("a directory of cases").flatten() {
            let file = file.file_name().to_string_lossy().into_owned();
            let Some(case) = file.strip_suffix(".rs") else { continue };
            if found.get(case).is_none_or(|(at, _)| *at < since) {
                found.insert(case.to_string(), (since, PathBuf::from(format!("tests/ui-by-rustc/{name}/{file}"))));
            }
        }
    }
    found.into_values().map(|(_, path)| path).collect()
}

#[test]
fn ui() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
    let version = rustc_version().expect("rustc --version");
    for case in cases_by_rustc(version) {
        t.compile_fail(case);
    }
}

#[test]
fn each_case_from_its_newest_directory() {
    let names = |v| cases_by_rustc(v).into_iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>();
    assert_eq!(names((1, 99)), ["tests/ui-by-rustc/older/lambda_given_a_unit_call.rs"]);
    assert_eq!(
        names((1, 100)),
        ["tests/ui-by-rustc/1.100/lambda_given_a_unit_call.rs", "tests/ui-by-rustc/1.100/named_dyn_needed.rs"]
    );
    assert_eq!(
        names((1, 101)),
        ["tests/ui-by-rustc/1.101/lambda_given_a_unit_call.rs", "tests/ui-by-rustc/1.100/named_dyn_needed.rs"]
    );
}
