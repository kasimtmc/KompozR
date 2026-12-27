//! The analysis itself, the same for every engine: a window of samples into band magnitudes, level and beats.

use crate::fft::RealFft;
use kompoz_runtime::KotlinProperties;
use std::collections::VecDeque;

/// The most bands a spectrum has.
pub const MAX_BANDS: i32 = 256;

/// The smallest and largest FFT ([`SpectrumConfig::fft_size`]).
pub const MIN_FFT_SIZE: i32 = 256;
pub const MAX_FFT_SIZE: i32 = 32768;

/// How the values follow the sound (each a time constant: how long a change takes to get about two thirds of the
/// way; 0: at once): rising by `attack_ms`, falling by `release_ms`, and the beat's accent fading by
/// `beat_release_ms`. KompozR's own.
///
/// Kotlin: `SpectrumSmoothing(attackMs: Float = 20f, releaseMs: Float = 250f, beatReleaseMs: Float = 150f)`
#[derive(Clone, Copy, Debug, PartialEq, KotlinProperties)]
pub struct SpectrumSmoothing {
    pub attack_ms: f32,
    pub release_ms: f32,
    pub beat_release_ms: f32,
}

impl Default for SpectrumSmoothing {
    fn default() -> Self {
        SpectrumSmoothing { attack_ms: 20.0, release_ms: 250.0, beat_release_ms: 150.0 }
    }
}

impl SpectrumSmoothing {
    /// No smoothing: every value is the last window's (the beat's accent still fades, by its default).
    pub const NONE: SpectrumSmoothing = SpectrumSmoothing { attack_ms: 0.0, release_ms: 0.0, beat_release_ms: 150.0 };
}

/// The smoothing (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn SpectrumSmoothing(
    #[default(20.0)] attack_ms: f32,
    #[default(250.0)] release_ms: f32,
    #[default(150.0)] beat_release_ms: f32,
) -> SpectrumSmoothing {
    SpectrumSmoothing { attack_ms, release_ms, beat_release_ms }
}

/// What a spectrum measures: `bands` bands spaced evenly on a logarithmic scale from `min_hz` to `max_hz` (bass
/// first; the top one ends at the sound's Nyquist frequency if that is lower), measured over `fft_size` samples
/// (a power of two: 2048 at 48 kHz is 43 ms, bins 23 Hz apart; larger resolves the bass better and smears the
/// beats), each band's level in dB (0: a full-scale sine wave in it) mapped from `floor_db..ceiling_db` to 0..1;
/// followed by `smoothing`. Values out of range are clamped. KompozR's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectrumConfig {
    pub bands: i32,
    pub min_hz: f32,
    pub max_hz: f32,
    pub fft_size: i32,
    pub floor_db: f32,
    pub ceiling_db: f32,
    pub smoothing: SpectrumSmoothing,
}

impl Default for SpectrumConfig {
    fn default() -> Self {
        SpectrumConfig {
            bands: 32,
            min_hz: 20.0,
            max_hz: 20_000.0,
            fft_size: 2048,
            floor_db: -60.0,
            ceiling_db: 0.0,
            smoothing: SpectrumSmoothing::default(),
        }
    }
}

impl SpectrumConfig {
    /// The configuration as it is used: the counts clamped, the FFT's size a power of two, the range ordered.
    pub fn clamped(self) -> SpectrumConfig {
        let bands = self.bands.clamp(1, MAX_BANDS);
        let fft_size =
            (self.fft_size.clamp(MIN_FFT_SIZE, MAX_FFT_SIZE) as u32).next_power_of_two().min(MAX_FFT_SIZE as u32);
        let min_hz = if self.min_hz.is_finite() { self.min_hz.max(1.0) } else { 20.0 };
        let max_hz = if self.max_hz.is_finite() { self.max_hz.max(min_hz * 1.01) } else { 20_000.0 };
        let floor_db = if self.floor_db.is_finite() { self.floor_db } else { -60.0 };
        let ceiling_db =
            if self.ceiling_db.is_finite() && self.ceiling_db > floor_db { self.ceiling_db } else { floor_db + 60.0 };
        let fix = |ms: f32| if ms.is_finite() { ms.max(0.0) } else { 0.0 };
        let smoothing = SpectrumSmoothing {
            attack_ms: fix(self.smoothing.attack_ms),
            release_ms: fix(self.smoothing.release_ms),
            beat_release_ms: fix(self.smoothing.beat_release_ms),
        };
        SpectrumConfig { bands, min_hz, max_hz, fft_size: fft_size as i32, floor_db, ceiling_db, smoothing }
    }
}

/// One frame of a spectrum: what an app draws. KompozR's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpectrumFrame {
    /// Each band's magnitude, 0..1, bass first, smoothed.
    pub bands: Vec<f32>,
    /// The overall level, 0..1 (the RMS level in dB, mapped and smoothed as the bands are).
    pub level: f32,
    /// The window's RMS and peak, linear (1: full scale), unsmoothed.
    pub rms: f32,
    pub peak: f32,
    /// The beat's accent, 0..1: the strength of the last onset (a sudden rise of energy: a drum's hit), fading.
    pub beat: f32,
    /// How many onsets there were (each one new in the frame it is counted).
    pub beats: i64,
    /// The FFT's magnitude of each bin (`fft_size / 2 + 1`, from 0 Hz to the Nyquist frequency), linear (1: a
    /// full-scale sine wave centred on the bin), unsmoothed.
    pub fft: Vec<f32>,
    /// The window's samples (mono, oldest first), as analysed.
    pub waveform: Vec<f32>,
    /// The samples' rate (0 before any): bin `k` of `fft` is at `k * rate / fft_size` Hz.
    pub rate: u32,
}

/// The onset detector: the spectral flux (the bands' rises, summed) against its own recent statistics.
#[derive(Clone, Debug, Default)]
struct Onsets {
    /// The last second's flux, with each one's time (s).
    history: VecDeque<(f64, f32)>,
    last_onset: Option<f64>,
}

/// How far back the flux's statistics look.
const ONSET_HISTORY_S: f64 = 1.0;
/// The least time between two onsets.
const ONSET_GAP_S: f64 = 0.1;
/// An onset's flux is at least this many standard deviations over the mean, and at least [`ONSET_MIN_FLUX`].
const ONSET_SIGMAS: f32 = 1.5;
const ONSET_MIN_FLUX: f32 = 0.02;

impl Onsets {
    /// The flux at `now`: an onset's strength (0..1), if it is one.
    fn feed(&mut self, now: f64, flux: f32) -> Option<f32> {
        while self.history.front().is_some_and(|(t, _)| now - t > ONSET_HISTORY_S) {
            self.history.pop_front();
        }
        let n = self.history.len().max(1) as f32;
        let mean = self.history.iter().map(|(_, f)| f).sum::<f32>() / n;
        let var = self.history.iter().map(|(_, f)| (f - mean) * (f - mean)).sum::<f32>() / n;
        self.history.push_back((now, flux));
        let threshold = (mean + ONSET_SIGMAS * var.sqrt()).max(mean + ONSET_MIN_FLUX);
        let apart = self.last_onset.is_none_or(|t| now - t >= ONSET_GAP_S);
        if flux > threshold && apart {
            self.last_onset = Some(now);
            Some(((flux - mean) / (2.0 * (threshold - mean)).max(0.05)).clamp(0.0, 1.0))
        } else {
            None
        }
    }
}

/// Analyses windows of samples into [`SpectrumFrame`]s, the same for every engine (KompozR's own): a Hann window, a
/// real FFT, each band's power integrated over its frequencies (the bins' power density interpolated between them,
/// so a band narrower than a bin still reads what is there), dB, mapped to 0..1 and smoothed; the RMS and the peak;
/// onsets from the spectral flux. Feed it one window a frame ([`analyze`](Self::analyze)) or none when nothing is
/// heard ([`silence`](Self::silence): everything falls to 0 by the smoothing).
#[derive(Clone, Debug)]
pub struct SpectrumAnalyzer {
    config: SpectrumConfig,
    fft: RealFft,
    window: Vec<f32>,
    window_power: f32,
    window_sum: f32,
    scratch: Vec<f32>,
    power: Vec<f32>,
    /// Each band's edges in bins, for `edges_rate`.
    edges: Vec<(f32, f32)>,
    edges_rate: u32,
    /// The last window's band levels in dB, and their values 0..1 before smoothing (the last and the one before).
    band_db: Vec<f32>,
    raw: Vec<f32>,
    raw_before: Vec<f32>,
    level_raw: f32,
    onsets: Onsets,
    /// The time analysed so far (s): the onsets' clock.
    time: f64,
    frame: SpectrumFrame,
}

impl SpectrumAnalyzer {
    pub fn new(config: SpectrumConfig) -> SpectrumAnalyzer {
        let config = config.clamped();
        let n = config.fft_size as usize;
        let window: Vec<f32> =
            (0..n).map(|i| (std::f64::consts::PI * i as f64 / n as f64).sin().powi(2) as f32).collect();
        let window_power = window.iter().map(|w| w * w).sum();
        let window_sum = window.iter().sum();
        let bands = config.bands as usize;
        SpectrumAnalyzer {
            config,
            fft: RealFft::new(n),
            window,
            window_power,
            window_sum,
            scratch: vec![0.0; n],
            power: vec![0.0; n / 2 + 1],
            edges: Vec::new(),
            edges_rate: 0,
            band_db: vec![f32::NEG_INFINITY; bands],
            raw: vec![0.0; bands],
            raw_before: vec![0.0; bands],
            level_raw: 0.0,
            onsets: Onsets::default(),
            time: 0.0,
            frame: SpectrumFrame {
                bands: vec![0.0; bands],
                fft: vec![0.0; n / 2 + 1],
                waveform: vec![0.0; n],
                ..SpectrumFrame::default()
            },
        }
    }

    /// The configuration, as clamped.
    pub fn config(&self) -> &SpectrumConfig {
        &self.config
    }

    /// How many samples a window has: [`SpectrumConfig::fft_size`].
    pub fn window_size(&self) -> usize {
        self.fft.len()
    }

    /// The last frame.
    pub fn frame(&self) -> &SpectrumFrame {
        &self.frame
    }

    /// Each band's lower and upper edge in Hz at `rate` (log-spaced from `min_hz` to `max_hz`, the top cut at the
    /// Nyquist frequency).
    pub fn band_edges_hz(&self, rate: u32) -> Vec<(f32, f32)> {
        let nyquist = rate as f32 / 2.0;
        let (lo, hi) = (self.config.min_hz.min(nyquist * 0.99), self.config.max_hz.min(nyquist));
        let n = self.config.bands as usize;
        let ratio = (hi / lo).max(1.0);
        (0..n).map(|i| (lo * ratio.powf(i as f32 / n as f32), lo * ratio.powf((i + 1) as f32 / n as f32))).collect()
    }

    /// The last window's band levels in dB (0: a full-scale sine wave in the band), unsmoothed.
    pub fn band_levels_db(&self) -> &[f32] {
        &self.band_db
    }

    /// Analyses `samples` (the latest [`window_size`](Self::window_size) of them at `rate`: fewer are padded with
    /// silence before them, more are cut to the newest), `dt_s` seconds after the last frame.
    pub fn analyze(&mut self, samples: &[f32], rate: u32, dt_s: f32) -> &SpectrumFrame {
        let n = self.fft.len();
        let rate = rate.max(1);
        if self.edges_rate != rate {
            let bin = rate as f32 / n as f32;
            self.edges = self.band_edges_hz(rate).into_iter().map(|(lo, hi)| (lo / bin, hi / bin)).collect();
            self.edges_rate = rate;
        }
        let pad = n.saturating_sub(samples.len());
        let newest = &samples[samples.len().saturating_sub(n)..];
        self.frame.waveform[..pad].fill(0.0);
        self.frame.waveform[pad..].copy_from_slice(newest);
        let (mut sum, mut peak) = (0.0f64, 0.0f32);
        for &s in &self.frame.waveform {
            sum += f64::from(s) * f64::from(s);
            peak = peak.max(s.abs());
        }
        let rms = (sum / n as f64).sqrt() as f32;
        for ((o, s), w) in self.scratch.iter_mut().zip(&self.frame.waveform).zip(&self.window) {
            *o = s * w;
        }
        self.fft.power(&self.scratch, &mut self.power);
        // (amplitude: a sine of amplitude A centred on a bin reads A there — the window's coherent gain undone)
        let gain = 2.0 / self.window_sum;
        for (k, (m, p)) in self.frame.fft.iter_mut().zip(&self.power).enumerate() {
            let edge = if k == 0 || k == n / 2 { 0.5 } else { 1.0 };
            *m = p.sqrt() * gain * edge;
        }
        // One-sided power density: Σ over the bins is the window's mean square (a sine of amplitude A: A²/2).
        let half = n / 2;
        let norm = 1.0 / (n as f32 * self.window_power);
        for (k, p) in self.power.iter_mut().enumerate() {
            *p *= if k == 0 || k == half { norm } else { 2.0 * norm };
        }
        let (floor, ceiling) = (self.config.floor_db, self.config.ceiling_db);
        let map = |db: f32| ((db - floor) / (ceiling - floor)).clamp(0.0, 1.0);
        std::mem::swap(&mut self.raw, &mut self.raw_before);
        for (b, &(lo, hi)) in self.edges.iter().enumerate() {
            let p = integrate(&self.power, lo, hi);
            let db = if p > 0.0 { 10.0 * (2.0 * p).log10() } else { f32::NEG_INFINITY };
            self.band_db[b] = db;
            self.raw[b] = map(db);
        }
        let level_db = if rms > 0.0 { 20.0 * (rms * std::f32::consts::SQRT_2).log10() } else { f32::NEG_INFINITY };
        self.level_raw = map(level_db);
        self.frame.rms = rms;
        self.frame.peak = peak;
        self.frame.rate = rate;
        self.step(dt_s, true)
    }

    /// A frame with nothing heard (paused, stopped, seeking, nothing decoded there yet): every value falls toward 0
    /// by the smoothing, `dt_s` seconds after the last frame.
    pub fn silence(&mut self, dt_s: f32) -> &SpectrumFrame {
        std::mem::swap(&mut self.raw, &mut self.raw_before);
        self.raw.fill(0.0);
        self.band_db.fill(f32::NEG_INFINITY);
        self.level_raw = 0.0;
        self.frame.rms = 0.0;
        self.frame.peak = 0.0;
        self.frame.fft.fill(0.0);
        self.frame.waveform.fill(0.0);
        self.step(dt_s, false)
    }

    /// Whether every value is 0 (nothing heard for a while: nothing to draw again).
    pub fn is_at_rest(&self) -> bool {
        self.frame.level == 0.0 && self.frame.beat == 0.0 && self.frame.bands.iter().all(|b| *b == 0.0)
    }

    /// The smoothing and the onsets, `dt_s` on.
    fn step(&mut self, dt_s: f32, heard: bool) -> &SpectrumFrame {
        let dt = if dt_s.is_finite() { dt_s.clamp(0.0, 1.0) } else { 0.0 };
        self.time += f64::from(dt);
        let s = self.config.smoothing;
        let follow = |current: f32, target: f32| -> f32 {
            let tau = if target > current { s.attack_ms } else { s.release_ms } / 1000.0;
            let next = if tau <= 0.0 { target } else { current + (target - current) * (1.0 - (-dt / tau).exp()) };
            // (what is too small to see is 0: at rest)
            if next < 1e-4 && target == 0.0 { 0.0 } else { next }
        };
        for (v, &t) in self.frame.bands.iter_mut().zip(&self.raw) {
            *v = follow(*v, t);
        }
        self.frame.level = follow(self.frame.level, self.level_raw);
        let fade = if s.beat_release_ms <= 0.0 { 0.0 } else { (-dt * 1000.0 / s.beat_release_ms).exp() };
        self.frame.beat *= fade;
        if self.frame.beat < 1e-4 {
            self.frame.beat = 0.0;
        }
        if heard {
            let n = self.raw.len().max(1) as f32;
            let flux = self.raw.iter().zip(&self.raw_before).map(|(a, b)| (a - b).max(0.0)).sum::<f32>() / n;
            if let Some(strength) = self.onsets.feed(self.time, flux) {
                self.frame.beat = self.frame.beat.max(strength);
                self.frame.beats += 1;
            }
        } else {
            // (the statistics start again with the sound)
            self.onsets.history.clear();
        }
        &self.frame
    }
}

/// The integral of the power density over `lo..hi` (in bins), the density linear between the bins.
fn integrate(power: &[f32], lo: f32, hi: f32) -> f32 {
    let last = (power.len() - 1) as f32;
    let (lo, hi) = (lo.clamp(0.0, last), hi.clamp(0.0, last));
    if hi <= lo {
        return 0.0;
    }
    let at = |x: f32| -> f32 {
        let k = (x.floor() as usize).min(power.len() - 2);
        let f = x - k as f32;
        power[k] * (1.0 - f) + power[k + 1] * f
    };
    let mut sum = 0.0;
    let mut a = lo;
    while a < hi {
        let b = (a.floor() + 1.0).min(hi);
        sum += (b - a) * (at(a) + at(b)) * 0.5;
        a = b;
    }
    sum
}
