//! kompoz-runtime's build: nothing is built. The package `links` to `kompozr-core` (its manifest: one core in an
//! app's graph, Cargo's own check as it resolves), which Cargo takes only from a package with a build script; the
//! script says the core's version to the build scripts of the packages depending on it, as
//! `DEP_KOMPOZR_CORE_VERSION`.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::metadata=version={}", env!("CARGO_PKG_VERSION"));
}
