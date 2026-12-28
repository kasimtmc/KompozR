//! What the UI's tests share: a runner that runs the tests one after the other on one thread (made the UI thread),
//! as the UI does.

#![allow(dead_code)]

/// Runs the tests given one after the other on this thread, made the UI thread; the arguments name the ones to
/// run (all if none).
pub fn run(tests: &[(&str, fn())]) {
    kompoz_runtime::set_ui_thread();
    kompoz_test_runner::run(tests);
}

/// Gives this thread's fields Compose's default key mapping (Linux's) whatever the platform: the tests of keys
/// press keys (Ctrl by words and for shortcuts, Ctrl+Shift+Z redoing, Home and End by lines) to which macOS's
/// mapping (Cmd shortcuts, Option by words) gives other commands. The platforms' own mappings
/// are text_input's `key_mappings_follow_the_platform`'s.
pub fn use_the_default_key_mapping() {
    use kompoz_foundation::text::{DesktopPlatform, create_platform_default_key_mapping, set_key_mapping_override};
    set_key_mapping_override(Some(create_platform_default_key_mapping(DesktopPlatform::Linux)));
}

#[macro_export]
macro_rules! tests {
    // (the tests of keys: with Compose's default key mapping on every platform, `use_the_default_key_mapping`)
    (default_key_mapping; $($name:ident),* $(,)?) => {
        fn main() {
            use_the_default_key_mapping();
            run(&[$((stringify!($name), $name as fn())),*]);
        }
    };
    ($($name:ident),* $(,)?) => {
        fn main() {
            run(&[$((stringify!($name), $name as fn())),*]);
        }
    };
}

/// Waits for idle with the clock advancing on its own (Compose's `mainClock.autoAdvance = true; waitForIdle()`):
/// what a test stepping the clock by hand does to let every animation run its course. The clock's `auto_advance`
/// is put back as it was after.
pub fn settle(rule: &kompoz_test::KompozTestRule) {
    let clock = rule.main_clock();
    let was = clock.auto_advance();
    clock.set_auto_advance(true);
    rule.wait_for_idle();
    clock.set_auto_advance(was);
}
