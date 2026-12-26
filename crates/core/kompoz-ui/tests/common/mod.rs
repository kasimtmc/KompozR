//! What the UI's tests share: a runner that runs the tests one after the other on one thread (made the UI thread),
//! as the UI does.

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

/// A shape's shadow (dp) that draws as `s` (px) at the tests' density, 1.
pub fn dp_shadow(s: &kompoz_graphics::Shadow) -> kompoz_graphics::ShapeShadow {
    use kompoz_graphics::{Dp, DpOffset, ShapeShadow};
    ShapeShadow::new(
        Dp(s.blur_radius),
        Dp(s.spread),
        DpOffset::new(Dp(s.offset.x), Dp(s.offset.y)),
        s.color,
        s.brush.clone(),
        s.alpha,
        s.blend_mode,
    )
}
