//! kompoz-platform's build: on macOS, `src/macos/exception.m` — the catch of Objective-C exceptions before they
//! reach Rust (macos/exception.rs; Rust can't catch them itself) — compiled into the crate with the `cc` crate.
//!
//! On an Apple host (any real macOS build: `cargo build`, `cargo test`, an app's) it must compile, and a failure
//! fails the build. A non-Apple host only checks the macOS target (CI's cross clippy: nothing is linked there), and
//! usually has no compiler set up for it: there the file is compiled where that works and left out where it
//! doesn't — then nothing defines `kompoz_objc_try`, so a link of the macOS target from that host fails on it
//! instead of running without the catch.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/macos/exception.m");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    // (the platforms only: without the `platform` feature the crate is its `build` module, with no macos module)
    if target_os != "macos" || std::env::var_os("CARGO_FEATURE_PLATFORM").is_none() {
        return;
    }
    let mut build = cc::Build::new();
    build.file("src/macos/exception.m").flag("-fobjc-exceptions").flag("-fno-objc-arc").flag("-fexceptions");
    let host_is_apple = std::env::var("HOST").is_ok_and(|h| h.contains("-apple-"));
    if host_is_apple {
        build.compile("kompoz_objc_try");
    } else {
        // (left out quietly where it can't be compiled: a check of the macOS target links nothing)
        let _ = build.cargo_warnings(false).try_compile("kompoz_objc_try");
    }
}
