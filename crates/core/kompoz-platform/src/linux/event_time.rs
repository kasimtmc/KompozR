//! (stage 20) The window system's own times of input events — the X server's (XInput 2's `time`) and the
//! compositor's (`wl_pointer`'s and `wl_touch`'s `time`), milliseconds on a clock of its own that wraps — as times on
//! the platform's clock (the monotonic one, nanoseconds): what the gestures measure, as Compose's take an event's
//! own time (Compose for desktop AWT's `MouseEvent.when`, Android's `MotionEvent.eventTime`), not when it was read.
//!
//! The two differ where the events are held before they are sent: libinput's tap-to-click sends a tap's release only
//! once its tap-and-drag time is over, with the second tap's press right behind it when a second tap came — read as
//! they arrive, the second press is no later than the first release, under Compose's double tap minimum time, and a
//! touchpad's double tap is two taps (the third one a double tap with the second). With their own times they are as
//! far apart as the fingers were.
//!
//! The window system's clock has a base of its own (Wayland leaves it undefined; in practice it is the monotonic
//! clock, in milliseconds), so a time is placed by the smallest delay seen between an event's time and when it was
//! read — the events' own spacing kept, never later than read —, its wrap (49.7 days) followed; and the times given
//! never go back (an event without a time of its own, a pointer's entering, is at the time it was read).
//!
//! A clock that doesn't keep up with ours isn't followed: an event timed 0 (X's `CurrentTime`, no time; a
//! compositor's for an event it made up), or timed as the last one but read [`STUCK_NS`] or more after it (a clock
//! that doesn't move: a double click's two clicks at one time, the second under the double tap's minimum time), is at
//! the time it was read; an event read [`REBASE_NS`] or more later than the smallest delay seen would place it (the
//! window system's clock gone back, or ahead once and back: every event after it held at that one's time, as the
//! times never go back) places the rest from it on.

/// How long after the last event one timed as it is must be read for the window system's clock to be one that
/// doesn't move (ns): input of one millisecond is sent together (libinput's held taps are timed as far apart as the
/// fingers were).
pub(crate) const STUCK_NS: i64 = 50_000_000;

/// How much later than the smallest delay seen an event must be read for the window system's clock to be placed
/// again from it (ns): more than any holding back of events (libinput's tap-and-drag time, 180 ms; a busy
/// compositor's frames).
pub(crate) const REBASE_NS: i64 = 1_000_000_000;

/// The window system's input times turned to the platform's clock, for one stream of events (a connection's).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EventClock {
    /// The last time seen (its milliseconds as sent, and as counted without the wrap) and when it was read (ns).
    last_stamp: Option<(u32, i64, i64)>,
    /// The smallest delay seen: the platform's time less the event's (ns).
    offset: Option<i64>,
    /// The last time given (ns on the platform's clock).
    last: Option<i64>,
}

impl EventClock {
    /// An event the window system timed `stamp_ms`, read at `now` (ns on the platform's clock): its time there (as
    /// read where the window system's time isn't one to follow: see the module's).
    pub fn stamped(&mut self, stamp_ms: u32, now: i64) -> i64 {
        if stamp_ms == 0 {
            return self.unstamped(now);
        }
        let ms = match &mut self.last_stamp {
            Some((last, _, read)) if *last == stamp_ms && now - *read >= STUCK_NS => {
                *read = now; // (the clock not moving: as read, until it moves on)
                return self.unstamped(now);
            }
            // (its distance from the last, either way, within half the wrap)
            Some((last, counted, _)) => *counted + i64::from(stamp_ms.wrapping_sub(*last) as i32),
            None => i64::from(stamp_ms),
        };
        self.last_stamp = Some((stamp_ms, ms, now));
        let ns = ms.saturating_mul(1_000_000);
        let delay = now - ns;
        let offset = match self.offset {
            Some(o) if delay - o < REBASE_NS => o.min(delay),
            _ => delay,
        };
        self.offset = Some(offset);
        self.give(ns + offset)
    }

    /// An event without a time of its own, read at `now`.
    pub fn unstamped(&mut self, now: i64) -> i64 {
        self.give(now)
    }

    /// The time of the last event given (one that closes a group of them: the wheel's frame); `now` before any.
    pub fn latest(&mut self, now: i64) -> i64 {
        self.last.unwrap_or_else(|| self.give(now))
    }

    fn give(&mut self, t: i64) -> i64 {
        let t = self.last.map_or(t, |last| t.max(last));
        self.last = Some(t);
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    #[test]
    fn the_events_own_spacing_is_kept() {
        let mut c = EventClock::default();
        // A motion read 2 ms after it was sent: the delay the others are placed by.
        let base = 5_000 * MS;
        assert_eq!(c.stamped(1_000, base + 2 * MS), base + 2 * MS);
        // libinput's double tap on a touchpad (its tap-and-drag time 180 ms): the first tap's press sent as the finger
        // lifts (its time the finger's touch), its release held until the second tap ends, the second press right
        // behind it; the second release held again.
        let press = c.stamped(1_100, base + 202 * MS); // (the finger down at 100, up at 200)
        let release = c.stamped(1_200, base + 422 * MS); // (the second finger down at 320, up at 420)
        let second_press = c.stamped(1_320, base + 422 * MS);
        let second_release = c.stamped(1_420, base + 602 * MS);
        assert_eq!(press, base + 102 * MS);
        assert_eq!(release, base + 202 * MS);
        assert_eq!(second_press - release, 120 * MS, "as far apart as the taps, not read at once");
        assert_eq!(second_release, base + 422 * MS);
    }

    #[test]
    fn a_smaller_delay_places_the_rest_and_the_times_never_go_back() {
        let mut c = EventClock::default();
        // Read late first (the app busy): placed by that delay, until a smaller one is seen.
        assert_eq!(c.stamped(100, 1_000 * MS), 1_000 * MS);
        assert_eq!(c.stamped(200, 1_050 * MS), 1_050 * MS); // (sent 100 ms after, read 50 ms after: the delay smaller)
        assert_eq!(c.stamped(300, 1_160 * MS), 1_150 * MS);
        // A pointer's entering, without a time of its own: when it was read; an event timed before it, no sooner.
        assert_eq!(c.unstamped(1_170 * MS), 1_170 * MS);
        assert_eq!(c.stamped(315, 1_171 * MS), 1_170 * MS);
        assert_eq!(c.stamped(330, 1_181 * MS), 1_180 * MS);
        // A group's closing (the wheel's frame): at the last one's time.
        assert_eq!(c.latest(1_190 * MS), 1_180 * MS);
        assert_eq!(EventClock::default().latest(7), 7);
    }

    #[test]
    fn a_time_of_zero_is_as_read() {
        let mut c = EventClock::default();
        assert_eq!(c.stamped(0, 1_000 * MS), 1_000 * MS);
        assert_eq!(c.stamped(0, 1_250 * MS), 1_250 * MS, "two clicks 250 ms apart, not at one time");
        // A compositor whose clock runs, some events of its own making timed 0 among them: those as read, the rest
        // at their own times.
        assert_eq!(c.stamped(5_000, 1_300 * MS), 1_300 * MS);
        assert_eq!(c.stamped(0, 1_320 * MS), 1_320 * MS);
        assert_eq!(c.stamped(5_100, 1_402 * MS), 1_400 * MS);
    }

    #[test]
    fn a_clock_that_doesnt_move_is_as_read() {
        let mut c = EventClock::default();
        // A double click's press and release, then the second press and release, all timed alike but read as far
        // apart as they were made: as read (at one time, the second press would be under the double tap's minimum).
        let press = c.stamped(7_000, 2_000 * MS);
        let release = c.stamped(7_000, 2_080 * MS);
        let second = c.stamped(7_000, 2_330 * MS);
        assert_eq!((press, release, second), (2_000 * MS, 2_080 * MS, 2_330 * MS));
        // Events of that millisecond read right after it (a motion and a button sent at once): its time.
        assert_eq!(c.stamped(7_000, 2_340 * MS), 2_330 * MS);
        assert_eq!(c.stamped(7_000, 2_341 * MS), 2_330 * MS);
        // The clock moving again: its times followed (never before what was given).
        assert_eq!(c.stamped(7_400, 2_402 * MS), 2_400 * MS);
        assert_eq!(c.stamped(7_450, 2_452 * MS), 2_450 * MS);
    }

    #[test]
    fn a_clock_gone_back_or_ahead_once_is_placed_again() {
        let mut c = EventClock::default();
        assert_eq!(c.stamped(10_000, 3_000 * MS), 3_000 * MS);
        // One event timed 5 s ahead (another clock's): at most as read, then the rest no longer all at its time.
        assert_eq!(c.stamped(15_100, 3_100 * MS), 3_100 * MS);
        assert_eq!(c.stamped(10_200, 3_200 * MS), 3_200 * MS, "placed again from it");
        assert_eq!(c.stamped(10_450, 3_450 * MS), 3_450 * MS);
        // The compositor's clock gone back 10 s: placed again, the events' spacing kept from there.
        assert_eq!(c.stamped(500, 3_500 * MS), 3_500 * MS);
        assert_eq!(c.stamped(750, 3_750 * MS), 3_750 * MS);
        // A tap held back 180 ms (libinput's): still its own time, not as read.
        assert_eq!(c.stamped(800, 3_980 * MS), 3_800 * MS);
    }

    #[test]
    fn the_milliseconds_wrap_is_followed() {
        let mut c = EventClock::default();
        let t = c.stamped(u32::MAX - 9, 10_000 * MS);
        assert_eq!(c.stamped(10, 10_020 * MS) - t, 20 * MS, "across the wrap: 20 ms later");
        assert_eq!(c.stamped(40, 10_050 * MS) - t, 50 * MS);
    }
}
