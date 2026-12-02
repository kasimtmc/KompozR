//! The guide's examples (docs/guide/{en,tr}): each one twice, in Kotlin's syntax (`kt/<part>/<name>.kt`, read by
//! `kompoz_file!`) and in Rust (`rs/<part>/<name>.rs`), the programs of the getting-started part under `examples/`.
//! The pages quote these files between `<!-- example: … -->` markers; `cargo xtask docs` writes the quotes from the
//! files and `cargo xtask docs --check` (CI) fails when a page's copy differs, so what a reader copies is what CI
//! compiled.
//!
//! The tests (`tests/<part>.rs`, one per part) compose each example's two forms headless and check that both do
//! what its page says: the same texts, the same answers to clicks, something drawn. This library is their harness.

use kompoz::runtime::set_ui_thread;

/// Runs the examples' checks given one after the other on this thread, made the UI thread (composition is
/// single-threaded: the tests are `harness = false`); the program's arguments name the ones to run (all if none).
/// Exits with 1 if one fails.
pub fn run(checks: &[(&str, fn())]) {
    set_ui_thread();
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    let mut ran = 0;
    for (name, check) in checks {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        ran += 1;
        if std::panic::catch_unwind(check).is_err() {
            failed.push(*name);
            println!("FAILED {name}");
        } else {
            println!("ok     {name}");
        }
    }
    println!("\n{ran} run, {} failed", failed.len());
    if !failed.is_empty() {
        std::process::exit(1);
    }
}

/// `fn main` running the checks named (functions of the test file).
#[macro_export]
macro_rules! checks {
    ($($name:ident),* $(,)?) => {
        fn main() {
            $crate::run(&[$((stringify!($name), $name as fn())),*]);
        }
    };
}
