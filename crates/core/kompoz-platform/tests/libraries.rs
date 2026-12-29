//! (stage 20) The KompozR libraries' installers as an app runs on the headless platform: a library the program links
//! (this test's own, `library!`) has its start hook run, and one the app added explicitly (`App::library`) has its
//! register, start and stop hooks run once each, around the app's run. (A real library's: kompoz-media-control's
//! tests/linked.rs.) With or without a GPU device (without one the app
//! fails to open its window, after its platform started: the hooks ran all the same).
//!
//! (stage 20 U2) The order the hooks keep with the app's single-instance claim: register before the claim, start
//! after it — what kompoz-updater's restart relies on (the new version waits for the old one to end in its register
//! hook, so that its claim finds no other running and it is the first).

use kompoz_platform::App;
use kompoz_platform::library::{self, Library, Start, Stop};
use std::sync::Mutex;

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LINKED_STARTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn linked_start(start: &Start) {
    LINKED_STARTS.lock().unwrap_or_else(|e| e.into_inner()).push(format!("{:?}", start.platform));
}

// (a library the program links: registered at link time, as a KompozR library's crate does)
kompoz_platform_sys::library!(Library::new("libraries-test-linked").on_start(linked_start));

fn record(line: String) {
    CALLS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
}

fn register() {
    record("register".into());
    // (as kompoz-single-instance does: the claim set as the library registers)
    kompoz_platform::single_instance::set_single_instance_claim(Some(|_app_id, _launch| {
        record("claim".into());
        kompoz_platform::single_instance::Claim::First
    }));
}

fn start(start: &Start) {
    record(format!("start {:?}", start.platform));
}

fn stop(stop: &Stop) {
    record(format!("stop {:?}", stop.platform));
}

fn an_apps_libraries_run_their_hooks_once() {
    // SAFETY: the test's one thread, before anything reads the environment.
    unsafe {
        std::env::set_var("KOMPOZ_HEADLESS", "1");
        std::env::set_var("KOMPOZ_SCRIPT", "quit");
        // (a headless run of a single-instance app claims only where it names a group)
        std::env::set_var("KOMPOZ_HEADLESS_SINGLE_INSTANCE", "libraries-test");
        std::env::remove_var("FLATPAK_ID");
        std::env::remove_var("KOMPOZ_APP_ID");
    }
    let linked: Vec<&str> = library::linked().iter().map(Library::name).collect();
    assert!(linked.contains(&"libraries-test-linked"), "the program's libraries are linked: {linked:?}");

    let code = App::new("Libraries test")
        .id("dev.kompozr.libraries-test")
        .single_instance(true)
        .library(Library::new("explicit").on_register(register).on_start(start).on_stop(stop))
        .run(kompoz_runtime::kompozable_lambda!(|| {}));
    println!("the app's run: {code:?}");

    assert_eq!(
        *CALLS.lock().unwrap_or_else(|e| e.into_inner()),
        ["register", "claim", "start Headless", "stop Headless"],
        "the explicit library's hooks, once each: register before the single-instance claim, start after it"
    );
    // The linked library's start hook, once.
    assert_eq!(*LINKED_STARTS.lock().unwrap_or_else(|e| e.into_inner()), ["Headless"], "the linked library's start");
    println!("libraries: passed");
}

fn main() {
    kompoz_test_runner::run(&[("an_apps_libraries_run_their_hooks_once", an_apps_libraries_run_their_hooks_once)]);
}
