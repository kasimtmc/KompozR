//! What the compiler says when `#[kompozable]` code is wrong: the messages point at the call and name the problem.
//!
//! `tests/ui-1.100/` holds the cases whose messages changed with rustc 1.100 (older ones add a follow-up error, or
//! point at one place less): checked against CI's toolchain; `tests/ui-before-1.100/` the same cases as an older
//! rustc tells them (where both have one).

use std::process::Command;

/// The (major, minor) version of the rustc that builds the cases (cargo's `RUSTC`, else `rustc`).
fn rustc_version() -> Option<(u32, u32)> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = Command::new(rustc).arg("--version").output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.split_whitespace().nth(1)?.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

#[test]
fn ui() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
    match rustc_version() {
        Some(v) if v >= (1, 100) => t.compile_fail("tests/ui-1.100/*.rs"),
        _ => t.compile_fail("tests/ui-before-1.100/*.rs"),
    }
}
