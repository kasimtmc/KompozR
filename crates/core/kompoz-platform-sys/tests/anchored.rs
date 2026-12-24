//! A library the program depends on but uses nothing of — only anchored by `link_libraries!` — is linked and its
//! hooks run: the fixture's crate, of which this test names no function or type (its calls are seen in the app's log,
//! through a log sink). Run in debug and in release with LTO (`CARGO_PROFILE_RELEASE_LTO=fat cargo test --release`):
//! `--gc-sections` and LTO keep the anchored object. (`unanchored.rs` is the same program without the anchor.)

use kompoz_platform_sys::library::{self, PlatformKind, Start};
use std::sync::Mutex;

kompoz_platform_sys::link_libraries!(kompoz_platform_sys_fixture);

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn sink(line: &str) {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).push(line.to_string());
}

fn the_anchored_library_is_linked_and_run() {
    let (start, stop, slots) = library::linked_layout();
    println!("the libraries' section: {start:#x}..{stop:#x}, {slots} slots");
    let names: Vec<&str> = library::linked().iter().map(|l| l.name()).collect();
    assert_eq!(names, ["kompoz-platform-sys-fixture"], "the anchored library is linked");

    kompoz_platform_sys::system::set_log_sink(Some(sink));
    library::start_libraries(Start::new(PlatformKind::Headless));
    library::stop_libraries(PlatformKind::Headless);
    kompoz_platform_sys::system::set_log_sink(None);
    assert_eq!(
        *LOG.lock().unwrap_or_else(|e| e.into_inner()),
        [
            "kompoz-platform-sys-fixture: register",
            "kompoz-platform-sys-fixture: start Headless",
            "kompoz-platform-sys-fixture: stop Headless",
        ],
        "the anchored library's hooks"
    );
    println!("anchored: passed");
}

fn main() {
    kompoz_test_runner::run(&[("the_anchored_library_is_linked_and_run", the_anchored_library_is_linked_and_run)]);
}
