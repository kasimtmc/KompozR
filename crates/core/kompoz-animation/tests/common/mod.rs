//! What the animation tests share: a runner that runs the tests one after the other on one thread (made the UI
//! thread), as the UI does, and closeness checks.

#![allow(dead_code)]

/// Runs the tests given one after the other on this thread, made the UI thread; the arguments name the ones to
/// run (all if none).
pub fn run(tests: &[(&str, fn())]) {
    kompoz_runtime::set_ui_thread();
    kompoz_test_runner::run(tests);
}

#[macro_export]
macro_rules! tests {
    ($($name:ident),* $(,)?) => {
        fn main() {
            common::run(&[$((stringify!($name), $name as fn())),*]);
        }
    };
}

/// Whether `a` is within `tolerance` of `b`.
pub fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

/// Asserts `a` is within `tolerance` of `b`, saying what they were.
#[track_caller]
pub fn assert_near(a: f32, b: f32, tolerance: f32) {
    assert!(near(a, b, tolerance), "{a} is not within {tolerance} of {b}");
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
