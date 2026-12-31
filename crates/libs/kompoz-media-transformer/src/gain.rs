//! (stage 20) Gain automation over a sound (Media3 1.11's `androidx.media3.common.audio.GainProcessor`,
//! `DefaultGainProvider`): a gain at each sample position, fades in and out of a shape (linear, equal power) at
//! the positions given. On an item (`Effects`' audio processors) the positions are the item's own, from its start in
//! the output (after its speed): a fade in at 0, a fade out at its output length minus the fade's.
//!
//! ```ignore
//! let gain = DefaultGainProvider::Builder(1.0)
//!     .add_fade_at(0, 500_000, DefaultGainProvider::FADE_IN_LINEAR)
//!     .add_fade_at(item_len_us - 800_000, 800_000, DefaultGainProvider::FADE_OUT_LINEAR)
//!     .build();
//! let effects = Effects::new(vec![Effects::processor(GainProcessor::new(gain))], video_effects);
//! ```

use crate::audio::{AudioFormat, AudioProcessor, StreamMetadata, UnhandledAudioFormatException};
use crate::composition::TIME_END_OF_SOURCE;
use crate::speed::TIME_UNSET;
use std::sync::Arc;

/// Media3's `GainProcessor.GainProvider`: the gain (0..1) at each sample position of a stream.
pub trait GainProvider: Send + Sync {
    /// The gain at `sample_position` of a stream at `sample_rate`. The same for the same arguments, always.
    ///
    /// Kotlin: `getGainFactorAtSamplePosition(samplePosition: Long, sampleRate: Int): Float`
    fn get_gain_factor_at_sample_position(&self, sample_position: i64, sample_rate: i32) -> f32;
    /// Where the stretch of gain 1 from `sample_position` ends (exclusive), [`TIME_UNSET`] where the gain there isn't
    /// 1, [`TIME_END_OF_SOURCE`] where it is 1 to the stream's end.
    ///
    /// Kotlin: `isUnityUntil(samplePosition: Long, sampleRate: Int): Long`
    fn is_unity_until(&self, sample_position: i64, sample_rate: i32) -> i64;
}

/// Media3's `DefaultGainProvider.FadeProvider`: a fade's shape, the gain (0..1) at `index` of `duration` (any unit:
/// a numerator and its denominator).
pub trait FadeProvider: Send + Sync {
    /// Kotlin: `getGainFactorAt(index: Long, duration: Long): Float`
    fn get_gain_factor_at(&self, index: i64, duration: i64) -> f32;
}

impl<F: Fn(i64, i64) -> f32 + Send + Sync> FadeProvider for F {
    fn get_gain_factor_at(&self, index: i64, duration: i64) -> f32 {
        self(index, duration)
    }
}

fn fade_in_linear(index: i64, duration: i64) -> f32 {
    index as f32 / duration as f32
}
fn fade_out_linear(index: i64, duration: i64) -> f32 {
    (duration - index) as f32 / duration as f32
}
fn fade_in_equal_power(index: i64, duration: i64) -> f32 {
    (std::f64::consts::FRAC_PI_2 * index as f64 / duration as f64).sin() as f32
}
fn fade_out_equal_power(index: i64, duration: i64) -> f32 {
    (std::f64::consts::FRAC_PI_2 * index as f64 / duration as f64).cos() as f32
}

/// A fade: from `start_us` for `duration_us`, of `shape`.
#[derive(Clone)]
struct Fade {
    start_us: i64,
    duration_us: i64,
    shape: Arc<dyn FadeProvider>,
}

/// Media3's `DefaultGainProvider`: a gain (the default one) with fades at given positions; a fade replaces the
/// default gain where it is (its shape's gain, not the default's times it), a later fade the part of an earlier
/// one it overlaps.
#[derive(Clone)]
pub struct DefaultGainProvider {
    default_gain: f32,
    /// Ranges (start, end µs) that don't overlap, in order, each with the fade whose shape it has (what the
    /// builder's fades left of one another: a piece of a fade keeps the fade's own start and duration).
    pieces: Vec<((i64, i64), Fade)>,
}

impl std::fmt::Debug for DefaultGainProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fades: Vec<(i64, i64)> = self.pieces.iter().map(|p| p.0).collect();
        f.debug_struct("DefaultGainProvider").field("default_gain", &self.default_gain).field("fades", &fades).finish()
    }
}

/// Media3's `DefaultGainProvider.Builder`.
#[derive(Clone)]
pub struct DefaultGainProviderBuilder {
    default_gain: f32,
    /// (start, end, the fade): pieces of fades, later ones cut out of earlier ones.
    pieces: Vec<(i64, i64, Fade)>,
}

impl DefaultGainProvider {
    /// Kotlin: `DefaultGainProvider.FADE_IN_LINEAR` — 0 to 1 in a straight line.
    pub const FADE_IN_LINEAR: fn(i64, i64) -> f32 = fade_in_linear;
    /// Kotlin: `DefaultGainProvider.FADE_OUT_LINEAR` — 1 to 0 in a straight line.
    pub const FADE_OUT_LINEAR: fn(i64, i64) -> f32 = fade_out_linear;
    /// Kotlin: `DefaultGainProvider.FADE_IN_EQUAL_POWER` — 0 to 1, sin(π/2 · x): with `FADE_OUT_EQUAL_POWER` a
    /// crossfade of constant power.
    pub const FADE_IN_EQUAL_POWER: fn(i64, i64) -> f32 = fade_in_equal_power;
    /// Kotlin: `DefaultGainProvider.FADE_OUT_EQUAL_POWER` — 1 to 0, cos(π/2 · x).
    pub const FADE_OUT_EQUAL_POWER: fn(i64, i64) -> f32 = fade_out_equal_power;

    /// Kotlin: `DefaultGainProvider.Builder(defaultGain: Float)`
    #[allow(non_snake_case)]
    pub fn Builder(default_gain: f32) -> DefaultGainProviderBuilder {
        DefaultGainProviderBuilder { default_gain, pieces: Vec::new() }
    }

    /// The fade at `us`, if any.
    fn piece_at(&self, us: i64) -> Option<&Fade> {
        let i = self.pieces.partition_point(|p| p.0.0 <= us);
        self.pieces[..i].last().filter(|p| us < p.0.1).map(|p| &p.1)
    }
}

impl DefaultGainProviderBuilder {
    /// A fade of `shape` over `position_us`..`position_us + duration_us` (over what an earlier fade had there).
    ///
    /// # Panics
    /// Where `position_us` is negative or `duration_us` under 2 (Media3's IllegalArgumentException).
    ///
    /// Kotlin: `addFadeAt(positionUs: Long, durationUs: Long, shape: DefaultGainProvider.FadeProvider)`
    pub fn add_fade_at(mut self, position_us: i64, duration_us: i64, shape: impl FadeProvider + 'static) -> Self {
        assert!(position_us >= 0 && duration_us > 1, "a fade starts at 0 or later and lasts more than 1 µs");
        let fade = Fade { start_us: position_us, duration_us, shape: Arc::new(shape) };
        let (start, end) = (position_us, position_us + duration_us);
        let mut pieces = Vec::new();
        for (s, e, f) in self.pieces.drain(..) {
            if e <= start || s >= end {
                pieces.push((s, e, f));
                continue;
            }
            if s < start {
                pieces.push((s, start, f.clone()));
            }
            if e > end {
                pieces.push((end, e, f));
            }
        }
        pieces.push((start, end, fade));
        pieces.sort_by_key(|p| p.0);
        self.pieces = pieces;
        self
    }

    pub fn build(self) -> DefaultGainProvider {
        let pieces = self.pieces.into_iter().map(|(s, e, f)| ((s, e), f)).collect();
        DefaultGainProvider { default_gain: self.default_gain, pieces }
    }
}

impl GainProvider for DefaultGainProvider {
    fn get_gain_factor_at_sample_position(&self, sample_position: i64, sample_rate: i32) -> f32 {
        let rate = sample_rate.max(1) as i64;
        let us = (sample_position as i128 * 1_000_000 / rate as i128) as i64;
        match self.piece_at(us) {
            Some(f) => {
                let index = sample_position - samples(f.start_us, rate);
                f.shape.get_gain_factor_at(index, samples(f.duration_us, rate).max(1))
            }
            None => self.default_gain,
        }
    }

    fn is_unity_until(&self, sample_position: i64, sample_rate: i32) -> i64 {
        let rate = sample_rate.max(1) as i64;
        let us = (sample_position as i128 * 1_000_000 / rate as i128) as i64;
        if self.piece_at(us).is_some() {
            // (a fade's gain of 1: Media3 doesn't know for how long)
            return match self.get_gain_factor_at_sample_position(sample_position, sample_rate) == 1.0 {
                true => sample_position + 1,
                false => TIME_UNSET,
            };
        }
        if self.default_gain != 1.0 {
            return TIME_UNSET;
        }
        match self.pieces.iter().find(|(s, _)| s.0 > us) {
            Some(((s, _), _)) => samples(*s, rate),
            None => TIME_END_OF_SOURCE,
        }
    }
}

/// `us` as a count of samples at `rate` (Media3's `Util.durationUsToSampleCount`: rounded up).
fn samples(us: i64, rate: i64) -> i64 {
    ((us as i128 * rate as i128 + 999_999) / 1_000_000) as i64
}

/// Media3's `GainProcessor`: each sample multiplied by its provider's gain at its position (counted from the
/// stream's start, or from where [`flush_with`](AudioProcessor::flush_with) says it is).
pub struct GainProcessor {
    provider: Arc<dyn GainProvider>,
    format: AudioFormat,
    read_frames: i64,
    output: Vec<f32>,
    ended: bool,
}

impl GainProcessor {
    /// Kotlin: `GainProcessor(gainProvider: GainProcessor.GainProvider)`
    pub fn new(gain_provider: impl GainProvider + 'static) -> GainProcessor {
        GainProcessor {
            provider: Arc::new(gain_provider),
            format: AudioFormat::NOT_SET,
            read_frames: 0,
            output: Vec::new(),
            ended: false,
        }
    }
}

impl std::fmt::Debug for GainProcessor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GainProcessor").field("format", &self.format).field("read_frames", &self.read_frames).finish()
    }
}

impl AudioProcessor for GainProcessor {
    fn configure(&mut self, input: AudioFormat) -> Result<AudioFormat, UnhandledAudioFormatException> {
        if input.encoding != crate::audio::ENCODING_PCM_FLOAT {
            return Err(UnhandledAudioFormatException {
                input_audio_format: input,
                message: "Invalid PCM encoding. Expected 16 bit PCM or float PCM.".into(),
            });
        }
        self.format = input;
        Ok(input)
    }
    fn is_active(&self) -> bool {
        self.format != AudioFormat::NOT_SET
            && self.provider.is_unity_until(0, self.format.sample_rate) != TIME_END_OF_SOURCE
    }
    fn queue_input(&mut self, samples: &[f32]) {
        let channels = self.format.channel_count.max(1) as usize;
        let rate = self.format.sample_rate;
        for frame in samples.chunks_exact(channels) {
            let gain = self.provider.get_gain_factor_at_sample_position(self.read_frames, rate);
            self.output.extend(frame.iter().map(|s| s * gain));
            self.read_frames += 1;
        }
    }
    fn queue_end_of_stream(&mut self) {
        self.ended = true;
    }
    fn get_output(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.output)
    }
    fn is_ended(&self) -> bool {
        self.ended && self.output.is_empty()
    }
    fn flush(&mut self) {
        self.flush_with(&StreamMetadata::DEFAULT);
    }
    fn flush_with(&mut self, stream_metadata: &StreamMetadata) {
        self.output.clear();
        self.ended = false;
        self.read_frames = samples(stream_metadata.position_offset_us.max(0), self.format.sample_rate.max(1) as i64);
    }
    fn reset(&mut self) {
        self.flush();
        self.read_frames = 0;
        self.format = AudioFormat::NOT_SET;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_replace_the_default_gain_where_they_are() {
        // 1 s at 1000 Hz: a fade in over the first 0.2 s, the default 0.5, a fade out over the last 0.2 s.
        let g = DefaultGainProvider::Builder(0.5)
            .add_fade_at(0, 200_000, DefaultGainProvider::FADE_IN_LINEAR)
            .add_fade_at(800_000, 200_000, DefaultGainProvider::FADE_OUT_EQUAL_POWER)
            .build();
        assert_eq!(g.get_gain_factor_at_sample_position(0, 1000), 0.0);
        assert_eq!(g.get_gain_factor_at_sample_position(100, 1000), 0.5);
        assert_eq!(g.get_gain_factor_at_sample_position(199, 1000), 0.995);
        assert_eq!(g.get_gain_factor_at_sample_position(500, 1000), 0.5);
        assert_eq!(g.get_gain_factor_at_sample_position(800, 1000), 1.0);
        assert!((g.get_gain_factor_at_sample_position(900, 1000) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert_eq!(g.get_gain_factor_at_sample_position(1000, 1000), 0.5);
        // (a default of 0.5: never unity)
        assert_eq!(g.is_unity_until(500, 1000), TIME_UNSET);
        // A default of 1: unity until the next fade, then to the end.
        let g = DefaultGainProvider::Builder(1.0)
            .add_fade_at(500_000, 100_000, DefaultGainProvider::FADE_OUT_LINEAR)
            .build();
        assert_eq!(g.is_unity_until(0, 1000), 500);
        assert_eq!(g.is_unity_until(550, 1000), TIME_UNSET);
        assert_eq!(g.is_unity_until(600, 1000), TIME_END_OF_SOURCE);
        // A later fade over part of an earlier one: its own shape there, the earlier one's around it.
        let g = DefaultGainProvider::Builder(1.0)
            .add_fade_at(0, 1_000_000, DefaultGainProvider::FADE_IN_LINEAR)
            .add_fade_at(400_000, 200_000, |_, _| 0.25)
            .build();
        assert_eq!(g.get_gain_factor_at_sample_position(300, 1000), 0.3);
        assert_eq!(g.get_gain_factor_at_sample_position(500, 1000), 0.25);
        assert_eq!(g.get_gain_factor_at_sample_position(700, 1000), 0.7);
    }

    #[test]
    fn the_processor_counts_from_where_it_is_flushed() {
        let g =
            DefaultGainProvider::Builder(1.0).add_fade_at(0, 1_000_000, DefaultGainProvider::FADE_IN_LINEAR).build();
        let mut p = GainProcessor::new(g);
        assert!(!p.is_active());
        p.configure(AudioFormat::float(1000, 2)).unwrap();
        assert!(p.is_active());
        p.flush();
        p.queue_input(&[1.0, -1.0, 1.0, -1.0]);
        assert_eq!(p.get_output(), vec![0.0, -0.0, 0.001, -0.001]);
        p.flush_with(&StreamMetadata::Builder().set_position_offset_us(500_000).build());
        p.queue_input(&[1.0, 1.0]);
        assert_eq!(p.get_output(), vec![0.5, 0.5]);
        // (unity all through: passed by)
        let mut p = GainProcessor::new(DefaultGainProvider::Builder(1.0).build());
        p.configure(AudioFormat::float(48_000, 1)).unwrap();
        assert!(!p.is_active());
    }
}
