//! Size classes with hysteresis: a class goes up where Compose says (at its breakpoint) and back down only once the
//! value is a margin under it, so a window held on a breakpoint — or dragged back and forth across it by a pixel —
//! doesn't flip its layout every frame.

use crate::scaling::{LocalSmoothScaling, window_size_dp};
use kompoz_graphics::Dp;
use kompoz_material3_adaptive::WindowSizeClass;
use kompoz_runtime::{derived_state_of, kompozable, remember_keyed};
use std::cell::Cell;
use std::rc::Rc;

/// A value's class among ascending breakpoints, with hysteresis (KompozR's own): class `i` once the value reaches
/// breakpoint `i − 1`… as Compose counts it (0 under the first), going up as soon as the value reaches a
/// breakpoint, down only once it is `hysteresis` under the one it went up at.
#[derive(Clone, Debug)]
pub struct BreakpointHysteresis {
    breakpoints: Vec<f32>,
    hysteresis: f32,
    class: Cell<Option<usize>>,
}

impl BreakpointHysteresis {
    /// For `breakpoints` (sorted here) and a margin of `hysteresis` (its units).
    pub fn new(breakpoints: impl IntoIterator<Item = f32>, hysteresis: f32) -> BreakpointHysteresis {
        let mut breakpoints: Vec<f32> = breakpoints.into_iter().filter(|b| b.is_finite()).collect();
        breakpoints.sort_by(f32::total_cmp);
        BreakpointHysteresis { breakpoints, hysteresis: hysteresis.max(0.0), class: Cell::new(None) }
    }

    /// The class `value` is in without hysteresis: how many breakpoints it reaches.
    pub fn plain(&self, value: f32) -> usize {
        self.breakpoints.iter().take_while(|b| value >= **b).count()
    }

    /// The class for `value` now, given the class before: up to its plain class at once, down only as far as the
    /// value is `hysteresis` under each breakpoint it falls past (the first value: its plain class).
    pub fn update(&self, value: f32) -> usize {
        let plain = self.plain(value);
        let class = match self.class.get() {
            None => plain,
            Some(before) if plain >= before => plain,
            Some(before) => {
                // (down a class at a time while the value is far enough under the breakpoint of the class it's in)
                let mut class = before;
                while class > plain && value < self.breakpoints[class - 1] - self.hysteresis {
                    class -= 1;
                }
                class
            }
        };
        self.class.set(Some(class));
        class
    }

    /// The class it is in (none before the first value).
    pub fn current(&self) -> Option<usize> {
        self.class.get()
    }
}

/// The class `value` is in among `breakpoints`, with `hysteresis`, remembered (its state kept for the composition):
/// 0 under the first breakpoint, 1 from it to the next… going down only once `value` is `hysteresis` under the
/// breakpoint it went up at (KompozR's own).
///
/// Kotlin: `rememberBreakpointIndex(value: Dp, breakpoints: List<Dp>, hysteresis: Dp = 24.dp): Int`
#[kompozable]
pub fn remember_breakpoint_index(value: Dp, breakpoints: Vec<Dp>, #[default(Dp(24.0))] hysteresis: Dp) -> i32 {
    let points: Vec<f32> = breakpoints.iter().map(|d| d.0).collect();
    let keys = (points.iter().map(|p| p.to_bits()).collect::<Vec<u32>>(), hysteresis.0.to_bits());
    let state = remember_keyed(keys, move || Rc::new(BreakpointHysteresis::new(points, hysteresis.0)));
    state.update(value.0) as i32
}

/// The window's size class with hysteresis (KompozR's own): Compose's `currentWindowAdaptiveInfoV2()`'s width and
/// height classes (compact, medium 600 dp, expanded 840, large 1200, extra large 1600; heights 480 and 900), each
/// going up at its breakpoint as Compose's does but back down only once the window is the `SmoothScaling`'s
/// hysteresis (24 dp in the standard profile) under it, so a layout chosen by it doesn't flap while the window sits
/// on a breakpoint. Outside a `SmoothScaling`, the standard 24 dp.
///
/// Kotlin: `currentSmoothWindowSizeClass(): WindowSizeClass`
#[kompozable]
pub fn current_smooth_window_size_class() -> WindowSizeClass {
    let hysteresis = LocalSmoothScaling.current().map_or(24.0, |i| i.policy().hysteresis.0);
    let size = window_size_dp();
    // (made anew as the density changes — the window moved to a screen of another scale: its size in dp with it)
    let class = remember_keyed((hysteresis.to_bits(), size.clone()), move || {
        let widths = [
            WindowSizeClass::WIDTH_DP_MEDIUM_LOWER_BOUND,
            WindowSizeClass::WIDTH_DP_EXPANDED_LOWER_BOUND,
            WindowSizeClass::WIDTH_DP_LARGE_LOWER_BOUND,
            WindowSizeClass::WIDTH_DP_EXTRA_LARGE_LOWER_BOUND,
        ];
        let heights = [WindowSizeClass::HEIGHT_DP_MEDIUM_LOWER_BOUND, WindowSizeClass::HEIGHT_DP_EXPANDED_LOWER_BOUND];
        let width_classes = BreakpointHysteresis::new(widths.map(|w| w as f32), hysteresis);
        let height_classes = BreakpointHysteresis::new(heights.map(|h| h as f32), hysteresis);
        // (a derived state: what reads it is composed again as the class changes, not at every pixel of a drag)
        derived_state_of(move || {
            let (w, h) = (width_classes.update(size.width()), height_classes.update(size.height()));
            let min_width = if w == 0 { 0 } else { widths[w - 1] };
            let min_height = if h == 0 { 0 } else { heights[h - 1] };
            WindowSizeClass::new(min_width, min_height)
        })
    });
    class.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_at_the_breakpoint_down_under_it_by_the_margin() {
        let h = BreakpointHysteresis::new([600.0, 840.0], 24.0);
        assert_eq!(h.update(500.0), 0);
        assert_eq!(h.update(599.0), 0);
        assert_eq!(h.update(600.0), 1, "up at the breakpoint, as Compose");
        assert_eq!(h.update(599.0), 1, "not down a pixel under it");
        assert_eq!(h.update(577.0), 1, "nor within the margin");
        assert_eq!(h.update(575.0), 0, "down past it");
        assert_eq!(h.update(600.0), 1);
        // A drag back and forth on the breakpoint: no flapping.
        let flips = [601.0, 598.0, 602.0, 590.0, 600.0, 580.0]
            .iter()
            .map(|v| h.update(*v))
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| w[0] != w[1])
            .count();
        assert_eq!(flips, 0);
    }

    #[test]
    fn jumps_across_classes_and_starts_plain() {
        let h = BreakpointHysteresis::new([840.0, 600.0, 1200.0], 24.0);
        assert_eq!(h.current(), None);
        assert_eq!(h.update(900.0), 2, "the first value its plain class (the breakpoints sorted)");
        assert_eq!(h.update(1300.0), 3);
        assert_eq!(h.update(1190.0), 3, "within the margin of 1200");
        assert_eq!(h.update(100.0), 0, "far under all of them: down all the way");
        assert_eq!(h.update(830.0), 1, "up to its plain class at once");
        assert_eq!(h.update(820.0), 1);
        let none = BreakpointHysteresis::new([], 24.0);
        assert_eq!(none.update(5000.0), 0);
    }

    #[test]
    fn no_margin_is_compose_own() {
        let h = BreakpointHysteresis::new([600.0], 0.0);
        assert_eq!(h.update(600.0), 1);
        assert_eq!(h.update(599.9), 0);
    }
}
