//! (stage 20; the core's tests/libraries.rs before) kompoz-media-control as a KompozR library an app links: as the
//! app runs on the headless platform, its start hook gives it the app's identity — the name and the MPRIS bus name it
//! is known by in the system's media controls are the app's.

use kompoz_platform::App;
use kompoz_platform::library::{self, Library};

kompoz_platform::link_libraries!(kompoz_media_control);

fn the_linked_library_takes_the_apps_identity() {
    // SAFETY: the test's one thread, before anything reads the environment.
    unsafe {
        std::env::set_var("KOMPOZ_HEADLESS", "1");
        std::env::set_var("KOMPOZ_SCRIPT", "quit");
        std::env::remove_var("FLATPAK_ID");
        std::env::remove_var("KOMPOZ_APP_ID");
    }
    let linked: Vec<&str> = library::linked().iter().map(Library::name).collect();
    assert!(linked.contains(&"kompoz-media-control"), "the library is linked: {linked:?}");
    let code =
        App::new("Libraries test").id("dev.kompozr.libraries-test").run(kompoz_runtime::kompozable_lambda!(|| {}));
    println!("the app's run: {code:?}");
    assert_eq!(kompoz_media_control::MediaControlService::default_display_name(), "Libraries test");
    assert_eq!(
        kompoz_media_control::MediaControlService::default_bus_name(),
        format!(
            "org.mpris.MediaPlayer2.{}",
            kompoz_media_control::MediaControlService::sanitize_mpris_suffix("dev.kompozr.libraries-test")
        )
    );
    println!("linked: passed");
}

fn main() {
    kompoz_test_runner::run(&[(
        "the_linked_library_takes_the_apps_identity",
        the_linked_library_takes_the_apps_identity,
    )]);
}
