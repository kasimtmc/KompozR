//! (stage 20) The KompozR libraries' installers as an app runs on the headless platform: a library the program links
//! (kompoz-media-control, through the platform) has its start hook run — the app's identity it names itself by in
//! the system's media controls is the app's — and one the app added explicitly (`App::library`) has its register,
//! start and stop hooks run once each, around the app's run. With or without a GPU device (without one the app
//! fails to open its window, after its platform started: the hooks ran all the same).

use kompoz_platform::App;
use kompoz_platform::library::{self, Library, Start, Stop};
use std::sync::Mutex;

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(line: String) {
    CALLS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
}

fn register() {
    record("register".into());
}

fn start(start: &Start) {
    record(format!("start {:?}", start.platform));
}

fn stop(stop: &Stop) {
    record(format!("stop {:?}", stop.platform));
}

fn main() {
    // SAFETY: the test's one thread, before anything reads the environment.
    unsafe {
        std::env::set_var("KOMPOZ_HEADLESS", "1");
        std::env::set_var("KOMPOZ_SCRIPT", "quit");
        std::env::remove_var("FLATPAK_ID");
        std::env::remove_var("KOMPOZ_APP_ID");
    }
    let linked: Vec<&str> = library::linked().iter().map(Library::name).collect();
    assert!(linked.contains(&"kompoz-media-control"), "the platform's libraries are linked: {linked:?}");

    let code = App::new("Libraries test")
        .id("dev.kompozr.libraries-test")
        .library(Library::new("explicit").on_register(register).on_start(start).on_stop(stop))
        .run(kompoz_runtime::kompozable_lambda!(|| {}));
    println!("the app's run: {code:?}");

    assert_eq!(
        *CALLS.lock().unwrap_or_else(|e| e.into_inner()),
        ["register", "start Headless", "stop Headless"],
        "the explicit library's hooks, once each"
    );
    // kompoz-media-control's start hook: the app's identity.
    assert_eq!(kompoz_media_control::MediaControlService::default_display_name(), "Libraries test");
    assert_eq!(
        kompoz_media_control::MediaControlService::default_bus_name(),
        format!(
            "org.mpris.MediaPlayer2.{}",
            kompoz_media_control::MediaControlService::sanitize_mpris_suffix("dev.kompozr.libraries-test")
        )
    );
    println!("libraries: passed");
}
