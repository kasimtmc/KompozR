//! (stage 18 H) Haptics on the web: the Vibration API, which switches a phone's motor on and off. A pattern is given to
//! the browser in parts it takes ([`vibration`]); a loop is played anew each round. The plain Rust of it is tested on
//! the host.

use crate::HapticStretch;
use crate::shared::{render, switched};

// (the page's Vibration API: haptics.js's imports)
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod sys;

/// The most numbers of a vibration and the longest of each (Chromium's limits; browsers cut off the rest).
const MAX_NUMBERS: usize = 99;
const MAX_MILLIS: i32 = 10_000;

/// `stretch` as `navigator.vibrate` takes it (on, off, on, … in milliseconds; empty: nothing to feel), and where in the
/// pattern it ends.
pub fn vibration(stretch: &HapticStretch) -> (Vec<i32>, i32) {
    let mut numbers: Vec<i32> = Vec::new();
    let mut at = 0;
    for (on, off) in switched(&render(stretch)) {
        // (the first number is on: 0 before a rest; a longer number in parts, 0 of the other between them)
        let mut more = Vec::new();
        let mut add = |mut millis: i32| {
            while millis > MAX_MILLIS {
                more.extend([MAX_MILLIS, 0]);
                millis -= MAX_MILLIS;
            }
            more.push(millis);
        };
        if numbers.is_empty() && on > 0 {
            add(0);
        }
        if on > at {
            add(on - at);
        }
        add(off - on);
        if numbers.len() + more.len() > MAX_NUMBERS {
            return (numbers, stretch.from_millis + on);
        }
        numbers.append(&mut more);
        at = off;
    }
    (numbers, stretch.pattern.duration_millis())
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) use page::haptics;

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod page {
    use super::{sys, vibration};
    use crate::{HapticCapabilities, HapticEffect, HapticStretch, PlatformHaptics, PreparedHaptic};
    use std::rc::Rc;

    struct WebHaptics;

    kompoz_runtime::tls::thread_local! {
        static HAPTICS: Rc<WebHaptics> = Rc::new(WebHaptics);
    }

    /// The page's haptics.
    pub(crate) fn haptics() -> Option<Rc<dyn PlatformHaptics>> {
        Some(HAPTICS.with(Rc::clone))
    }

    impl PlatformHaptics for WebHaptics {
        fn capabilities(&self) -> HapticCapabilities {
            let there = sys::can_vibrate();
            HapticCapabilities { has_vibrator: there, has_effects: there, ..HapticCapabilities::default() }
        }

        fn perform(&self, effect: HapticEffect, intensity: f32) -> bool {
            let stretch = HapticStretch::new(effect.pattern(intensity));
            sys::vibrate_pattern(&vibration(&stretch).0)
        }

        fn prepare(&self, stretch: &HapticStretch) -> PreparedHaptic {
            let (numbers, until) = vibration(stretch);
            PreparedHaptic { play: Box::new(move || sys::vibrate_pattern(&numbers)), until_millis: Some(until) }
        }

        fn cancel(&self) {
            sys::vibrate_pattern(&[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::tests::{hum, stretch, tap};

    #[test]
    fn a_pattern_is_on_and_off() {
        let mut s = stretch(&[tap(0, 1.0, 0.5), tap(100, 0.5, 1.0), hum(200, 40, 0.5, 0.5)], vec![], Some(500));
        assert_eq!(vibration(&s), (vec![20, 80, 5, 95, 10, 10, 10], 500));
        s.from_millis = 50;
        assert_eq!(vibration(&s), (vec![0, 50, 5, 95, 10, 10, 10], 500));
        s.from_millis = 300;
        assert_eq!(vibration(&s), (vec![], 500));
    }

    #[test]
    fn it_goes_in_parts_the_browser_takes() {
        let long = stretch(&[hum(0, 25_000, 1.0, 0.5), tap(40_000, 1.0, 1.0)], vec![], None);
        assert_eq!(vibration(&long), (vec![10_000, 0, 10_000, 0, 5000, 10_000, 0, 5000, 10], 40_030));
        let mut half = stretch(&[hum(0, 2000, 0.5, 0.5)], vec![], None);
        let (first, until) = vibration(&half);
        assert_eq!((first.len(), until), (99, 1000));
        half.from_millis = until;
        assert_eq!(vibration(&half), (first, 2000));
    }
}
