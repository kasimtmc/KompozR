//! The audio processing the native engines run on decoded audio (kompoz-platform's: GStreamer's audio filter,
//! Media Foundation's audio effect, AVFoundation's audio tap, ExoPlayer's audio processor), one implementation for
//! all of them so every platform sounds and measures the same:
//!
//! - [`AudioEffects`] / [`EffectsProcessor`]: Nucleus's audio effects (`audio_effects.h`, `audio_effect.h`,
//!   `EffectsAudioProcessor.kt`): one RBJ peaking biquad per [`EqualizerBand`] (Q 1.41, about an octave; transposed
//!   direct form II, a state per channel), then the loudness gain, then the RMS level of the result in dBFS
//!   ([`PlaybackSession::output_level_db`](crate::engine::PlaybackSession::output_level_db)). The parameters are set
//!   from any thread and taken by the audio thread at its next buffer, through a try-lock: the audio thread never
//!   waits (Core Audio's is real-time).
//! - [`SilenceSkipper`]: skipping silences (`MediaPlaybackState.skipSilence`) where the engine has no such setting
//!   (only ExoPlayer has: Nucleus skips them there alone). The audio is watched as it is decoded — ahead of what is
//!   heard by the engine's buffering — and silent stretches are kept by their media times; the engine asks
//!   [`jump_from`](SilenceSkipper::jump_from) with its position and seeks over a silence it is in: the position
//!   jumps over it as ExoPlayer's does, a little silence kept on each side. ExoPlayer instead shortens every
//!   silence of 100 ms and more to a fifth; a seek costs more than dropping samples, so only silences long enough to
//!   be worth one are skipped here ([`SKIP_MIN_SILENCE_MS`]).
//! - (stage 20) [`AudioTap`]: the processed sound kept by the time it is heard at, for a spectrum (the [`tap`]
//!   module). A session's tap is its effects' ([`AudioEffects::set_tap`]): each engine hands a processor's samples
//!   to it with their time ([`EffectsProcessor::tap_f32`]), only while someone observes it.

use crate::types::EqualizerBand;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

pub mod tap;
pub use tap::{AudioTap, AudioTapObserver};

/// The level reported for digital silence (and the floor of every level), in dBFS.
pub const SILENCE_DB: f32 = -100.0;

/// The peaking filters' Q: about an octave (Nucleus's, the web's `BiquadFilterNode` gets the same).
pub const EQUALIZER_Q: f64 = 1.41;

/// The effects asked for: set from any thread, taken by an [`EffectsProcessor`] on the audio thread.
pub struct AudioEffects {
    wanted: Mutex<(f32, Vec<EqualizerBand>)>,
    /// 0 until the first [`set`](Self::set): nothing is processed or measured before.
    generation: AtomicU64,
    /// The last buffer's level (`f32` bits; NaN before any).
    level: AtomicU32,
    /// (stage 20) Where the processed samples go for a spectrum (the session's player's tap, set once).
    tap: OnceLock<Arc<AudioTap>>,
}

impl Default for AudioEffects {
    fn default() -> Self {
        AudioEffects {
            wanted: Mutex::new((0.0, Vec::new())),
            generation: AtomicU64::new(0),
            level: AtomicU32::new(f32::NAN.to_bits()),
            tap: OnceLock::new(),
        }
    }
}

impl AudioEffects {
    pub fn new() -> Arc<AudioEffects> {
        Arc::new(AudioEffects::default())
    }

    /// From the next buffer on: a gain of `loudness_gain_db` and a peaking filter per band (a band of 0 dB, or
    /// outside the media's frequencies, is left out). Measuring starts with the first call.
    pub fn set(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        *self.wanted.lock() = (loudness_gain_db, bands.to_vec());
        self.generation.fetch_add(1, Ordering::Release);
    }

    /// Whether effects were asked for (the processing and the level run from then on).
    pub fn is_active(&self) -> bool {
        self.generation.load(Ordering::Acquire) != 0
    }

    /// The RMS level of the last buffer processed, in dBFS ([`SILENCE_DB`] at the least); none before any.
    pub fn level_db(&self) -> Option<f32> {
        let level = f32::from_bits(self.level.load(Ordering::Relaxed));
        (!level.is_nan()).then_some(level)
    }

    /// Forgets the level (a new media: none measured yet).
    pub fn clear_level(&self) {
        self.level.store(f32::NAN.to_bits(), Ordering::Relaxed);
    }

    /// (stage 20) The tap the processed samples are handed to ([`PlaybackSession::set_audio_tap`]: the player's);
    /// the first one set stays.
    ///
    /// [`PlaybackSession::set_audio_tap`]: crate::engine::PlaybackSession::set_audio_tap
    pub fn set_tap(&self, tap: Arc<AudioTap>) {
        let _ = self.tap.set(tap);
    }

    /// The tap, while someone observes it (what the samples are prepared for).
    pub fn tap(&self) -> Option<&Arc<AudioTap>> {
        self.tap.get().filter(|t| t.is_observed())
    }

    /// A processor of these effects (one per audio stream; owned by the thread that runs it).
    pub fn processor(self: &Arc<Self>) -> EffectsProcessor {
        EffectsProcessor { effects: self.clone(), applied: 0, channels: 0, rate: 0, gain: 1.0, filters: Vec::new() }
    }
}

/// A peaking filter's coefficients (normalized by a0) and its history, per channel.
#[derive(Clone, Debug)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: Vec<f64>,
    z2: Vec<f64>,
}

impl Biquad {
    /// The RBJ cookbook's peaking filter for `band` at `rate`; none when it would do nothing.
    fn peaking(band: &EqualizerBand, rate: u32, channels: usize) -> Option<Biquad> {
        let (hz, db) = (band.frequency_hz as f64, band.gain_db as f64);
        if db == 0.0 || !hz.is_finite() || hz <= 0.0 || hz >= rate as f64 / 2.0 {
            return None;
        }
        let a = 10f64.powf(db / 40.0);
        let w0 = 2.0 * PI * hz / rate as f64;
        let alpha = w0.sin() / (2.0 * EQUALIZER_Q);
        let a0 = 1.0 + alpha / a;
        Some(Biquad {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * w0.cos()) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * w0.cos()) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: vec![0.0; channels],
            z2: vec![0.0; channels],
        })
    }

    #[inline]
    fn run(&mut self, x: f64, c: usize) -> f64 {
        let y = self.b0 * x + self.z1[c];
        self.z1[c] = self.b1 * x - self.a1 * y + self.z2[c];
        self.z2[c] = self.b2 * x - self.a2 * y;
        y
    }
}

/// Runs [`AudioEffects`] on one stream's samples, on the audio thread.
pub struct EffectsProcessor {
    effects: Arc<AudioEffects>,
    applied: u64,
    channels: usize,
    rate: u32,
    gain: f64,
    filters: Vec<Biquad>,
}

impl EffectsProcessor {
    /// The stream's format (filters rebuilt when it changes).
    pub fn set_format(&mut self, channels: usize, rate: u32) {
        if channels != self.channels || rate != self.rate {
            self.channels = channels;
            self.rate = rate;
            self.applied = 0;
        }
    }

    /// A flush (a seek): the filters' history belongs to the media left behind.
    pub fn reset(&mut self) {
        for f in &mut self.filters {
            f.z1.fill(0.0);
            f.z2.fill(0.0);
        }
    }

    /// Whether the next buffer is processed (effects asked for and a format known).
    pub fn is_active(&self) -> bool {
        self.effects.is_active() && self.channels > 0 && self.rate > 0
    }

    /// (stage 20) Whether the samples are wanted at all: effects to run ([`is_active`](Self::is_active)) or a tap
    /// observed ([`tapped`](Self::tapped)).
    pub fn wants(&self) -> bool {
        self.is_active() || (self.tapped().is_some() && self.channels > 0 && self.rate > 0)
    }

    /// (stage 20) The effects' tap, while observed.
    pub fn tapped(&self) -> Option<&Arc<AudioTap>> {
        self.effects.tap()
    }

    /// (stage 20) Interleaved float samples of the stream's format (processed already) handed to the tap, the first
    /// frame heard at `start_us` on the session's heard clock, covering `duration_us` of it (none: their frames at
    /// the stream's rate; after a time stretcher, more or less); nothing when no one observes it.
    pub fn tap_f32(&self, start_us: i64, duration_us: Option<i64>, samples: &[f32]) {
        if let Some(tap) = self.tapped() {
            let c = self.channels.max(1);
            tap.feed_frames(start_us, duration_us, self.rate, samples.len() / c, |f| {
                samples[f * c..f * c + c].iter().sum::<f32>() / c as f32
            });
        }
    }

    /// (stage 20) The same of 16-bit samples.
    pub fn tap_i16(&self, start_us: i64, duration_us: Option<i64>, samples: &[i16]) {
        if let Some(tap) = self.tapped() {
            let c = self.channels.max(1);
            tap.feed_frames(start_us, duration_us, self.rate, samples.len() / c, |f| {
                samples[f * c..f * c + c].iter().map(|&s| f32::from(s)).sum::<f32>() / (32768.0 * c as f32)
            });
        }
    }

    /// Takes new parameters when they changed and their lock is free (otherwise this buffer keeps the old ones).
    fn update(&mut self) -> bool {
        let generation = self.effects.generation.load(Ordering::Acquire);
        if generation == 0 || self.channels == 0 || self.rate == 0 {
            return false;
        }
        if generation != self.applied
            && let Some(wanted) = self.effects.wanted.try_lock()
        {
            self.gain = 10f64.powf(wanted.0 as f64 / 20.0);
            self.filters = wanted.1.iter().filter_map(|b| Biquad::peaking(b, self.rate, self.channels)).collect();
            self.applied = self.effects.generation.load(Ordering::Acquire);
        }
        true
    }

    fn publish(&self, sum: f64, count: usize) {
        if count == 0 {
            return;
        }
        let rms = (sum / count as f64).sqrt();
        let level = if rms > 0.0 { (20.0 * rms.log10()).max(SILENCE_DB as f64) as f32 } else { SILENCE_DB };
        self.effects.level.store(level.to_bits(), Ordering::Relaxed);
    }

    #[inline]
    fn sample(&mut self, x: f64, c: usize) -> f64 {
        let mut x = x;
        for f in &mut self.filters {
            x = f.run(x, c);
        }
        x * self.gain
    }

    /// Interleaved 32-bit float samples, in place: filters, gain, then the level of the result.
    pub fn process_f32(&mut self, samples: &mut [f32]) {
        if !self.update() {
            return;
        }
        let channels = self.channels;
        let mut sum = 0.0;
        for (i, s) in samples.iter_mut().enumerate() {
            let y = self.sample(*s as f64, i % channels);
            *s = y as f32;
            sum += y * y;
        }
        self.publish(sum, samples.len());
    }

    /// Interleaved 16-bit samples, in place (clipped to their range).
    pub fn process_i16(&mut self, samples: &mut [i16]) {
        if !self.update() {
            return;
        }
        let channels = self.channels;
        let mut sum = 0.0;
        for (i, s) in samples.iter_mut().enumerate() {
            let y = self.sample(*s as f64 / 32768.0, i % channels);
            *s = (y * 32768.0).clamp(i16::MIN as f64, i16::MAX as f64) as i16;
            sum += y * y;
        }
        self.publish(sum, samples.len());
    }

    /// Non-interleaved 32-bit float samples (Core Audio's way): `buffers` in channel order, each holding
    /// `buffer.1` channels interleaved; in place.
    pub fn process_buffers(&mut self, buffers: &mut [(&mut [f32], usize)]) {
        if !self.start() {
            return;
        }
        let (mut sum, mut count, mut first) = (0.0, 0, 0);
        for (data, stride) in buffers.iter_mut() {
            sum += self.run(data, *stride, first);
            count += data.len();
            first += (*stride).max(1);
        }
        self.finish(sum, count);
    }

    /// The buffer-by-buffer form of [`process_buffers`](Self::process_buffers) (nothing allocated: what a real-time
    /// thread calls): whether to process this round (the parameters taken first).
    pub fn start(&mut self) -> bool {
        self.update()
    }

    /// One buffer of `stride` channels interleaved, the first being channel `first`, in place: its sum of squares.
    pub fn run(&mut self, data: &mut [f32], stride: usize, first: usize) -> f64 {
        let stride = stride.max(1);
        let mut sum = 0.0;
        for (i, s) in data.iter_mut().enumerate() {
            let c = (first + i % stride).min(self.channels.max(1) - 1);
            let y = self.sample(*s as f64, c);
            *s = y as f32;
            sum += y * y;
        }
        sum
    }

    /// The round's level: `sum` of squares of `count` samples.
    pub fn finish(&self, sum: f64, count: usize) {
        self.publish(sum, count);
    }
}

/// A silence shorter than this isn't skipped (a seek costs more than it saves).
pub const SKIP_MIN_SILENCE_MS: i64 = 2 * SKIP_KEPT_MS + SKIP_MIN_JUMP_MS;
/// What is kept of a silence skipped, at each end (speech isn't clipped, pauses still read as pauses).
pub const SKIP_KEPT_MS: i64 = 100;
/// The shortest jump made.
pub const SKIP_MIN_JUMP_MS: i64 = 250;
/// How long a silence plays before it is played fast, where it can't be jumped over (see
/// [`SilenceSkipper::silent_now`]).
pub const SKIP_FAST_AFTER_MS: i64 = 100;
/// How much faster than asked a silence plays where it can't be jumped over: ExoPlayer keeps about a fifth of a
/// silence; above 4× players mute or refuse.
pub const SKIP_FAST_RATE: f32 = 4.0;
/// How far behind the position the audio seen may end and still be the silence going on (an engine renders in
/// slices of some tens of milliseconds, a little behind what its clock says).
const SKIP_FAST_SLACK_US: i64 = 150_000;
/// A sample quieter than this is silent: ExoPlayer's silence threshold (1024 of 32767, about -30 dBFS).
pub const SILENCE_THRESHOLD: f32 = 1024.0 / 32767.0;
/// The block the audio is judged in: silent when none of its samples reaches the threshold.
const BLOCK_US: i64 = 10_000;
/// How many silences are remembered (the oldest dropped).
const MAX_SPANS: usize = 256;

/// A silent stretch of the media, in microseconds of media time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: i64,
    end: i64,
}

#[derive(Default)]
struct SkipState {
    /// Silences seen, in media order (merged where they touch).
    spans: VecDeque<Span>,
    /// The silence going on at the end of what was seen: where it started.
    run_start: Option<i64>,
    /// The media time the audio seen ends at (none: nothing seen since the last discontinuity).
    head: Option<i64>,
    /// How many blocks with sound were seen, and how many when the silence played fast started.
    sounds: u64,
    fast_sounds: Option<u64>,
    /// How many blocks with sound were seen when the last jump was asked for: until the next one, playback is in
    /// the end of the silence the jump kept.
    jumped_sounds: Option<u64>,
}

impl SkipState {
    fn add(&mut self, span: Span) {
        if span.end <= span.start {
            return;
        }
        // Kept sorted; a span touching or overlapping others is merged with them.
        let mut merged = span;
        self.spans.retain(|s| {
            if s.end >= merged.start && s.start <= merged.end {
                merged = Span { start: merged.start.min(s.start), end: merged.end.max(s.end) };
                false
            } else {
                true
            }
        });
        let at = self.spans.iter().position(|s| s.start > merged.start).unwrap_or(self.spans.len());
        self.spans.insert(at, merged);
        while self.spans.len() > MAX_SPANS {
            self.spans.pop_front();
        }
    }

    /// The audio stops being continuous (a flush, a gap): the silence going on is kept as far as it was seen.
    fn break_run(&mut self) {
        if let (Some(start), Some(head)) = (self.run_start.take(), self.head) {
            self.add(Span { start, end: head });
        }
        self.head = None;
    }

    /// One block of `duration` µs at `start`, silent or not.
    fn block(&mut self, start: i64, duration: i64, silent: bool) {
        if silent {
            if self.run_start.is_none() {
                // A silence starting inside one already known continues it (seen again after a jump into it).
                let known = self.spans.iter().find(|s| s.start <= start && start <= s.end).map(|s| s.start);
                self.run_start = Some(known.unwrap_or(start));
            }
        } else {
            self.sounds += 1;
            if let Some(run) = self.run_start.take() {
                self.add(Span { start: run, end: start });
            }
        }
        self.head = Some(start + duration);
    }
}

/// Skips silences where the engine can't (see the module's notes): fed with the audio as it is decoded, asked where
/// to jump as the position moves.
#[derive(Default)]
pub struct SilenceSkipper {
    enabled: AtomicBool,
    state: Mutex<SkipState>,
}

impl SilenceSkipper {
    pub fn new() -> Arc<SilenceSkipper> {
        Arc::new(SilenceSkipper::default())
    }

    /// Turns skipping on or off (what was seen is forgotten either way).
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
        *self.state.lock() = SkipState::default();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// Forgets everything seen (a new media).
    pub fn clear(&self) {
        *self.state.lock() = SkipState::default();
    }

    /// The audio stops being continuous here (a flush): what follows starts a new run.
    pub fn discontinuity(&self) {
        if self.is_enabled() {
            self.state.lock().break_run();
        }
    }

    /// `frames` frames of audio at `rate` starting at media time `start_us`; `silent(range)` says whether the frames
    /// in `range` are all below [`SILENCE_THRESHOLD`] (the caller reads its own layout).
    pub fn feed(&self, start_us: i64, rate: u32, frames: usize, silent: impl Fn(std::ops::Range<usize>) -> bool) {
        if !self.is_enabled() || rate == 0 || frames == 0 || start_us < 0 {
            return;
        }
        let mut state = self.state.lock();
        // Not where the last buffer ended (a seek, a gap of more than a block): a new run.
        if state.head.is_some_and(|h| (start_us - h).abs() > BLOCK_US) {
            state.break_run();
        }
        let block = ((rate as i64 * BLOCK_US / 1_000_000) as usize).max(1);
        let mut at = 0;
        while at < frames {
            let end = (at + block).min(frames);
            let t = start_us + at as i64 * 1_000_000 / rate as i64;
            let duration = (end - at) as i64 * 1_000_000 / rate as i64;
            state.block(t, duration, silent(at..end));
            at = end;
        }
    }

    /// Interleaved float samples of `channels` channels (a convenience over [`feed`](Self::feed)).
    pub fn feed_f32(&self, start_us: i64, rate: u32, channels: usize, samples: &[f32]) {
        let channels = channels.max(1);
        self.feed(start_us, rate, samples.len() / channels, |r| {
            samples[r.start * channels..r.end * channels].iter().all(|s| s.abs() < SILENCE_THRESHOLD)
        });
    }

    /// Whether playback at `position_ms` is in a silence that has lasted [`SKIP_FAST_AFTER_MS`] — where the engine
    /// sees the audio only as it is heard (no lookahead: AVFoundation's tap), so no silence is known ahead to jump
    /// over: it then plays fast ([`SKIP_FAST_RATE`] times the rate) until the sound comes back. The silence going on
    /// counts while the audio seen reaches the position, give or take what the engine renders at once; once playing
    /// fast (`fast`), until a sound is seen (the position then runs ahead of the audio seen by the engine's latency
    /// times the speed, and the engine may render a stretch again as its speed changes).
    ///
    /// After a jump ([`jump_from`](Self::jump_from)), not until a sound is seen: the end of the silence the jump
    /// kept plays as it is (on landing the engine's position may still be the target for a while, then it plays it).
    pub fn silent_now(&self, position_ms: i64, fast: bool) -> bool {
        if !self.is_enabled() {
            return false;
        }
        let mut state = self.state.lock();
        if state.jumped_sounds.is_some_and(|sounds| sounds == state.sounds) {
            state.fast_sounds = None;
            return false;
        }
        if fast && let Some(sounds) = state.fast_sounds {
            return state.sounds == sounds;
        }
        // (the silence going on only: one whose end is known is jumped over, or plays out)
        let position = position_ms * 1000;
        let after = SKIP_FAST_AFTER_MS * 1000;
        let silent = state
            .run_start
            .zip(state.head)
            .is_some_and(|(start, end)| position >= start + after && position < end + SKIP_FAST_SLACK_US);
        state.fast_sounds = silent.then_some(state.sounds);
        silent
    }

    /// Where to seek to from `position_ms` when it is inside a silence worth skipping: near its end, or as far as
    /// the audio seen goes when it hasn't ended yet. None otherwise (and while skipping is off). The engine seeks
    /// there when told one.
    pub fn jump_from(&self, position_ms: i64) -> Option<i64> {
        if !self.is_enabled() {
            return None;
        }
        let mut state = self.state.lock();
        let position = position_ms * 1000;
        let (kept, min_jump) = (SKIP_KEPT_MS * 1000, SKIP_MIN_JUMP_MS * 1000);
        let open = state.run_start.zip(state.head).map(|(start, end)| Span { start, end });
        let target = state.spans.iter().copied().chain(open).find_map(|s| {
            let landing = s.end - kept;
            (s.end - s.start >= SKIP_MIN_SILENCE_MS * 1000
                && position >= s.start + kept
                && landing - position >= min_jump)
                .then_some(landing)
        })?;
        state.jumped_sounds = Some(state.sounds);
        Some(target / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn sine(hz: f64, amplitude: f64, frames: usize, channels: usize) -> Vec<f32> {
        (0..frames * channels)
            .map(|i| (amplitude * (2.0 * PI * hz * (i / channels) as f64 / RATE as f64).sin()) as f32)
            .collect()
    }

    fn rms_db(samples: &[f32]) -> f32 {
        let sum: f64 = samples.iter().map(|s| (*s as f64) * (*s as f64)).sum();
        (20.0 * (sum / samples.len() as f64).sqrt().log10()) as f32
    }

    #[test]
    fn nothing_is_touched_before_effects_are_asked_for() {
        let fx = AudioEffects::new();
        let mut p = fx.processor();
        p.set_format(2, RATE);
        let mut s = sine(440.0, 0.5, 480, 2);
        let before = s.clone();
        p.process_f32(&mut s);
        assert_eq!(s, before);
        assert_eq!(fx.level_db(), None);
    }

    #[test]
    fn flat_effects_measure_the_level_only() {
        let fx = AudioEffects::new();
        fx.set(0.0, &[]);
        let mut p = fx.processor();
        p.set_format(2, RATE);
        let mut s = sine(440.0, 0.5, 4800, 2);
        let before = s.clone();
        p.process_f32(&mut s);
        assert_eq!(s, before);
        // A sine's RMS is its amplitude over √2: 0.5 → -9.03 dBFS.
        let level = fx.level_db().unwrap();
        assert!((level - -9.03).abs() < 0.05, "{level}");
    }

    #[test]
    fn the_loudness_gain_raises_the_level_by_its_decibels() {
        let fx = AudioEffects::new();
        fx.set(6.0, &[]);
        let mut p = fx.processor();
        p.set_format(1, RATE);
        let mut s = sine(440.0, 0.1, 4800, 1);
        let before = rms_db(&s);
        p.process_f32(&mut s);
        assert!((rms_db(&s) - before - 6.0).abs() < 0.01);
        assert!((fx.level_db().unwrap() - rms_db(&s)).abs() < 0.01);
    }

    #[test]
    fn a_band_boosts_its_frequency_and_leaves_far_ones() {
        let fx = AudioEffects::new();
        fx.set(0.0, &[EqualizerBand { frequency_hz: 1000.0, gain_db: 12.0 }]);
        let measure = |hz: f64| {
            let mut p = fx.processor();
            p.set_format(2, RATE);
            let mut s = sine(hz, 0.05, 48_000, 2);
            let before = rms_db(&s[48_000..]);
            p.process_f32(&mut s);
            // (the first half left out: the filter settles)
            rms_db(&s[48_000..]) - before
        };
        let centre = measure(1000.0);
        assert!((centre - 12.0).abs() < 0.2, "centre {centre}");
        let far = measure(60.0);
        assert!(far.abs() < 0.5, "far {far}");
    }

    #[test]
    fn sixteen_bit_samples_are_clipped_not_wrapped() {
        let fx = AudioEffects::new();
        fx.set(20.0, &[]);
        let mut p = fx.processor();
        p.set_format(1, RATE);
        let mut s = vec![20_000i16, -20_000, 100];
        p.process_i16(&mut s);
        assert_eq!(s, vec![i16::MAX, i16::MIN, 1000]);
    }

    #[test]
    fn planar_buffers_keep_a_history_per_channel() {
        let fx = AudioEffects::new();
        fx.set(0.0, &[EqualizerBand { frequency_hz: 1000.0, gain_db: -12.0 }]);
        let mut interleaved = fx.processor();
        interleaved.set_format(2, RATE);
        let mut planar = fx.processor();
        planar.set_format(2, RATE);
        let left = sine(1000.0, 0.3, 960, 1);
        let right = sine(250.0, 0.3, 960, 1);
        let mut mixed: Vec<f32> = left.iter().zip(&right).flat_map(|(l, r)| [*l, *r]).collect();
        interleaved.process_f32(&mut mixed);
        let (mut l, mut r) = (left.clone(), right.clone());
        planar.process_buffers(&mut [(&mut l, 1), (&mut r, 1)]);
        for i in 0..960 {
            assert!((mixed[2 * i] - l[i]).abs() < 1e-6 && (mixed[2 * i + 1] - r[i]).abs() < 1e-6);
        }
    }

    #[test]
    fn parameters_changed_while_running_apply_from_the_next_buffer() {
        let fx = AudioEffects::new();
        fx.set(0.0, &[]);
        let mut p = fx.processor();
        p.set_format(1, RATE);
        let mut s = sine(440.0, 0.1, 480, 1);
        p.process_f32(&mut s);
        let flat = fx.level_db().unwrap();
        fx.set(10.0, &[]);
        let mut s = sine(440.0, 0.1, 480, 1);
        p.process_f32(&mut s);
        assert!((fx.level_db().unwrap() - flat - 10.0).abs() < 0.01);
    }

    /// `pattern`: (milliseconds, loud) pieces, fed in 20 ms buffers from 0.
    fn fed(pattern: &[(i64, bool)]) -> Arc<SilenceSkipper> {
        let skipper = SilenceSkipper::new();
        skipper.set_enabled(true);
        let mut samples = Vec::new();
        for (ms, loud) in pattern {
            let n = (*ms as usize) * RATE as usize / 1000;
            samples.extend((0..n).map(|i| if *loud { 0.5 * ((i as f32) * 0.06).sin() + 0.2 } else { 0.001 }));
        }
        for (k, chunk) in samples.chunks(960).enumerate() {
            skipper.feed_f32(k as i64 * 20_000, RATE, 1, chunk);
        }
        skipper
    }

    #[test]
    fn a_long_silence_is_jumped_over_keeping_its_ends() {
        let s = fed(&[(1000, true), (2000, false), (1000, true)]);
        assert_eq!(s.jump_from(500), None);
        assert_eq!(s.jump_from(1050), None, "the head of the silence plays");
        assert_eq!(s.jump_from(1100), Some(2900));
        assert_eq!(s.jump_from(2900), None, "landed: the tail plays");
        assert_eq!(s.jump_from(3500), None);
    }

    #[test]
    fn short_silences_play() {
        let s = fed(&[(1000, true), (400, false), (1000, true)]);
        assert_eq!(s.jump_from(1200), None);
    }

    #[test]
    fn a_silence_still_going_is_jumped_as_far_as_seen() {
        let s = fed(&[(1000, true), (3000, false)]);
        assert_eq!(s.jump_from(1100), Some(3900));
        // After the jump (a flush) the audio is seen again from the landing on, still silent: it continues the
        // silence known, so the next jump goes on from there.
        s.discontinuity();
        let quiet = vec![0.001f32; 960];
        for k in 0..50 {
            s.feed_f32(3_900_000 + k * 20_000, RATE, 1, &quiet);
        }
        assert_eq!(s.jump_from(3900), Some(4800));
    }

    #[test]
    fn without_lookahead_a_silence_is_told_as_it_goes_on() {
        // The audio seen up to 4.5 s (a silence from 1 s), the position there: nothing to jump over, played fast.
        let s = fed(&[(1000, true), (3500, false)]);
        assert_eq!(s.jump_from(4400), None);
        assert!(!s.silent_now(1050, false), "the first 100 ms of a silence play as they are");
        assert!(s.silent_now(1200, false));
        assert!(!s.silent_now(4700, false));
        assert!(s.silent_now(4600, false), "a little behind the position still counts");
        assert!(s.silent_now(5200, true), "playing fast, until a sound is seen");
        s.discontinuity();
        assert!(s.silent_now(5300, true), "whatever the engine renders again meanwhile");
        assert!(!s.silent_now(500, false));
        // The sound back: the silence is over, and isn't played fast again.
        let loud: Vec<f32> = (0..960).map(|i| 0.5 * (i as f32 * 0.06).sin()).collect();
        s.feed_f32(4_500_000, RATE, 1, &loud);
        assert!(!s.silent_now(4550, true));
        assert!(!s.silent_now(4400, false));
    }

    #[test]
    fn the_end_of_a_silence_jumped_over_plays_as_it_is() {
        // Seen ahead (an engine at 4×): the silence from 1 s to 3 s and the sound after it; jumped to 2.9 s.
        let s = fed(&[(1000, true), (2000, false), (1000, true)]);
        assert_eq!(s.jump_from(1100), Some(2900));
        // The flush, then the audio seen again from before the landing: still the silence known.
        s.discontinuity();
        let quiet = vec![0.001f32; 960];
        for k in 0..5 {
            s.feed_f32(2_800_000 + k * 20_000, RATE, 1, &quiet);
        }
        assert!(!s.silent_now(2900, false), "landed: the end kept isn't played fast");
        assert!(!s.silent_now(2950, false));
        // The sound back, then another long silence: told as it goes on again.
        let loud: Vec<f32> = (0..960).map(|i| 0.5 * (i as f32 * 0.06).sin()).collect();
        s.feed_f32(2_900_000, RATE, 1, &loud);
        for k in 0..50 {
            s.feed_f32(2_920_000 + k * 20_000, RATE, 1, &quiet);
        }
        assert!(s.silent_now(3200, false));
    }

    #[test]
    fn nothing_is_jumped_while_off_and_turning_it_on_forgets() {
        let s = fed(&[(1000, true), (2000, false), (1000, true)]);
        s.set_enabled(false);
        assert_eq!(s.jump_from(1100), None);
        s.set_enabled(true);
        assert_eq!(s.jump_from(1100), None);
    }
}
