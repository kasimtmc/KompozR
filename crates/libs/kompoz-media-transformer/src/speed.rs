//! Speed through a media item (Media3's `SpeedProvider`, `EditedMediaItem.Builder.setSpeed`): a speed (0.25 to 4)
//! at each time of the item, constant between the times it says it changes; worked out into a [`TimeMap`] from the
//! item's times (after its clipping, from 0) to the output's.

/// Media3's `C.TIME_UNSET`.
pub const TIME_UNSET: i64 = i64::MIN + 1;

/// The slowest and fastest speeds.
pub const MIN_SPEED: f32 = 0.25;
pub const MAX_SPEED: f32 = 4.0;

/// Media3's `SpeedProvider`: the speed at each time of the item (µs from its clipped start).
pub trait SpeedProvider: Send + Sync + std::fmt::Debug {
    /// Kotlin: `getSpeed(timeUs: Long): Float`
    fn get_speed(&self, time_us: i64) -> f32;
    /// The next time after `time_us` the speed changes; [`TIME_UNSET`]: never.
    ///
    /// Kotlin: `getNextSpeedChangeTimeUs(timeUs: Long): Long`
    fn get_next_speed_change_time_us(&self, time_us: i64) -> i64;
}

/// One speed all through.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ConstantSpeedProvider(pub f32);

impl SpeedProvider for ConstantSpeedProvider {
    fn get_speed(&self, _time_us: i64) -> f32 {
        self.0
    }
    fn get_next_speed_change_time_us(&self, _time_us: i64) -> i64 {
        TIME_UNSET
    }
}

/// Speeds from times on: `[(0, 1.0), (2_000_000, 0.5), (4_000_000, 1.0)]` (µs of the item, each speed until the next
/// one's time).
#[derive(Clone, PartialEq, Debug)]
pub struct SegmentSpeedProvider {
    pub segments: Vec<(i64, f32)>,
}

impl SegmentSpeedProvider {
    pub fn new(mut segments: Vec<(i64, f32)>) -> SegmentSpeedProvider {
        segments.sort_by_key(|s| s.0);
        SegmentSpeedProvider { segments }
    }
}

impl SpeedProvider for SegmentSpeedProvider {
    fn get_speed(&self, time_us: i64) -> f32 {
        self.segments.iter().rev().find(|s| s.0 <= time_us).map_or(1.0, |s| s.1)
    }
    fn get_next_speed_change_time_us(&self, time_us: i64) -> i64 {
        self.segments.iter().find(|s| s.0 > time_us).map_or(TIME_UNSET, |s| s.0)
    }
}

/// A stretch of an item at one speed: from `input_us` (of the item) and `output_us` (from the item's start in the
/// output) on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpeedSegment {
    pub input_us: i64,
    pub output_us: f64,
    pub speed: f32,
}

/// An item's times (from its clipped start) to the output's (from the item's start in it).
#[derive(Clone, PartialEq, Debug)]
pub struct TimeMap {
    pub segments: Vec<SpeedSegment>,
    pub input_duration_us: i64,
}

impl TimeMap {
    /// The map of an item `input_duration_us` long at the speeds `provider` gives (none: 1), each clamped to
    /// [`MIN_SPEED`]..[`MAX_SPEED`].
    pub fn new(provider: Option<&dyn SpeedProvider>, input_duration_us: i64) -> TimeMap {
        let input_duration_us = input_duration_us.max(0);
        let speed = |t: i64| provider.map_or(1.0, |p| p.get_speed(t)).clamp(MIN_SPEED, MAX_SPEED);
        let mut segments = vec![SpeedSegment { input_us: 0, output_us: 0.0, speed: speed(0) }];
        if let Some(p) = provider {
            let mut t = 0;
            // (a provider saying no later time, or the same one again, ends it)
            for _ in 0..100_000 {
                let next = p.get_next_speed_change_time_us(t);
                if next == TIME_UNSET || next <= t || next >= input_duration_us {
                    break;
                }
                let last = *segments.last().unwrap();
                let output_us = last.output_us + (next - last.input_us) as f64 / last.speed as f64;
                segments.push(SpeedSegment { input_us: next, output_us, speed: speed(next) });
                t = next;
            }
        }
        TimeMap { segments, input_duration_us }
    }

    fn segment(&self, input_us: i64) -> &SpeedSegment {
        let i = self.segments.partition_point(|s| s.input_us <= input_us);
        &self.segments[i.saturating_sub(1)]
    }

    /// Where `input_us` of the item is in the output (µs from the item's start there).
    pub fn output_us(&self, input_us: i64) -> i64 {
        let s = self.segment(input_us.max(0));
        (s.output_us + (input_us.max(0) - s.input_us) as f64 / s.speed as f64).round() as i64
    }

    /// (stage 20) Where `output_us` of the output (µs from the item's start there) is in the item: what
    /// [`output_us`](Self::output_us) undoes (a preview seeking into an item).
    pub fn input_us(&self, output_us: i64) -> i64 {
        let out = output_us.max(0) as f64;
        let i = self.segments.partition_point(|s| s.output_us <= out);
        let s = &self.segments[i.saturating_sub(1)];
        ((s.input_us as f64 + (out - s.output_us) * s.speed as f64).round() as i64).min(self.input_duration_us)
    }

    /// The speed at `input_us`.
    pub fn speed_at(&self, input_us: i64) -> f32 {
        self.segment(input_us).speed
    }

    /// How long the item is in the output.
    pub fn output_duration_us(&self) -> i64 {
        self.output_us(self.input_duration_us)
    }

    /// Whether it plays at 1 all through.
    pub fn is_identity(&self) -> bool {
        self.segments.iter().all(|s| (s.speed - 1.0).abs() < 1e-6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_map_times_piece_by_piece() {
        let id = TimeMap::new(None, 10_000_000);
        assert!(id.is_identity());
        assert_eq!(id.output_us(3_000_000), 3_000_000);
        assert_eq!(id.output_duration_us(), 10_000_000);
        // Twice as fast: half as long.
        let fast = TimeMap::new(Some(&ConstantSpeedProvider(2.0)), 10_000_000);
        assert_eq!(fast.output_duration_us(), 5_000_000);
        // 1× for 2 s, 0.5× for 2 s (4 s of output), then 4× for 6 s (1.5 s).
        let p = SegmentSpeedProvider::new(vec![(0, 1.0), (2_000_000, 0.5), (4_000_000, 4.0)]);
        let m = TimeMap::new(Some(&p), 10_000_000);
        assert_eq!(m.segments.len(), 3);
        assert_eq!(m.output_us(2_000_000), 2_000_000);
        assert_eq!(m.output_us(3_000_000), 4_000_000);
        assert_eq!(m.output_us(4_000_000), 6_000_000);
        assert_eq!(m.output_duration_us(), 7_500_000);
        assert_eq!(m.speed_at(3_999_999), 0.5);
        // (stage 20) And back: the output's times to the item's.
        for input in [0, 1_000_000, 2_000_000, 3_000_000, 4_000_000, 7_000_000, 10_000_000] {
            assert_eq!(m.input_us(m.output_us(input)), input);
        }
        assert_eq!(fast.input_us(2_500_000), 5_000_000);
        assert_eq!(m.input_us(99_000_000), 10_000_000);
        // Clamped to 0.25..4.
        let slow = TimeMap::new(Some(&ConstantSpeedProvider(0.01)), 1_000_000);
        assert_eq!(slow.output_duration_us(), 4_000_000);
        // A change past the end is none.
        let p = SegmentSpeedProvider::new(vec![(0, 1.0), (20_000_000, 2.0)]);
        assert_eq!(TimeMap::new(Some(&p), 10_000_000).segments.len(), 1);
    }
}
