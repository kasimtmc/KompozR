//! The spectrum of what a player plays: frame by frame ([`AudioSpectrum`]) and in a composition
//! ([`remember_audio_spectrum`]).

use crate::analyzer::{SpectrumAnalyzer, SpectrumConfig, SpectrumFrame, SpectrumSmoothing};
use kompoz_coroutines::{LaunchedEffect, snapshot_flow, with_frame_nanos};
use kompoz_media_engine::MediaPlaybackState;
use kompoz_media_engine::audio::AudioTapObserver;
use kompoz_runtime::{MutableState, kompozable, never_equal_policy, remember_keyed};
use std::sync::Arc;

/// The longest time step a frame is smoothed by (a frame late after a stall doesn't jump to the end).
const MAX_STEP_S: f32 = 0.1;

/// The spectrum of what `playback` plays, one frame at a time, without a composition (KompozR's own): observes the
/// player's tap while it lives, and each [`update`](Self::update) analyses the samples heard at that moment — the
/// output's latency accounted for by the engine's clock —, or lets the values fall to 0 while nothing plays (paused,
/// stopped, seeking, not decoded there yet). The same numbers on every engine for the same sound.
///
/// ```ignore
/// let mut spectrum = AudioSpectrum::new(&playback, SpectrumConfig { bands: 16, ..SpectrumConfig::default() });
/// // each frame:
/// let frame = spectrum.update(frame_time_nanos);
/// draw_bars(&frame.bands, frame.beat);
/// ```
pub struct AudioSpectrum {
    playback: MediaPlaybackState,
    _observer: AudioTapObserver,
    analyzer: SpectrumAnalyzer,
    window: Vec<f32>,
    last_nanos: Option<i64>,
}

impl std::fmt::Debug for AudioSpectrum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioSpectrum").field("config", self.analyzer.config()).finish()
    }
}

impl AudioSpectrum {
    pub fn new(playback: &MediaPlaybackState, config: SpectrumConfig) -> AudioSpectrum {
        let analyzer = SpectrumAnalyzer::new(config);
        AudioSpectrum {
            playback: playback.clone(),
            _observer: playback.audio_tap().observe(),
            window: vec![0.0; analyzer.window_size()],
            analyzer,
            last_nanos: None,
        }
    }

    /// The frame at `frame_time_nanos` (a frame clock's time: the time since the last update is what the values are
    /// smoothed by; the first update smooths by none).
    pub fn update(&mut self, frame_time_nanos: i64) -> &SpectrumFrame {
        let dt = match self.last_nanos {
            Some(last) => ((frame_time_nanos - last) as f64 / 1e9) as f32,
            None => 0.0,
        }
        .clamp(0.0, MAX_STEP_S);
        self.last_nanos = Some(frame_time_nanos);
        let heard = if self.playback.is_playing() { self.playback.heard_audio(&mut self.window) } else { None };
        match heard {
            Some(rate) => self.analyzer.analyze(&self.window, rate, dt),
            None => self.analyzer.silence(dt),
        }
    }

    /// The last frame.
    pub fn frame(&self) -> &SpectrumFrame {
        self.analyzer.frame()
    }

    /// Whether every value is 0 (nothing heard for a while).
    pub fn is_at_rest(&self) -> bool {
        self.analyzer.is_at_rest()
    }

    /// The analysis (its configuration, its bands' edges, their levels in dB).
    pub fn analyzer(&self) -> &SpectrumAnalyzer {
        &self.analyzer
    }
}

/// The spectrum of what a player plays, as a composition reads it ([`remember_audio_spectrum`]; KompozR's own): each
/// read is a snapshot state's, so reading it in a draw (a `Canvas`'s, `Modifier.drawBehind`'s) draws again every
/// frame the sound changes, without composing again; reading it in a composable composes that again each frame.
/// A class: clones are the same state.
///
/// Kotlin: `AudioSpectrumState`
#[derive(Clone, Debug)]
pub struct AudioSpectrumState {
    frame: MutableState<Arc<SpectrumFrame>>,
}

impl PartialEq for AudioSpectrumState {
    fn eq(&self, other: &Self) -> bool {
        self.frame == other.frame
    }
}

impl AudioSpectrumState {
    fn new(bands: usize) -> AudioSpectrumState {
        let frame = SpectrumFrame { bands: vec![0.0; bands], ..SpectrumFrame::default() };
        AudioSpectrumState { frame: MutableState::new(Arc::new(frame), never_equal_policy()) }
    }

    /// The whole frame (nothing copied).
    pub fn frame(&self) -> Arc<SpectrumFrame> {
        self.frame.get()
    }
    /// Each band's magnitude, 0..1, bass first.
    pub fn bands(&self) -> Vec<f32> {
        self.frame.with(|f| f.bands.clone())
    }
    /// The overall level, 0..1.
    pub fn level(&self) -> f32 {
        self.frame.with(|f| f.level)
    }
    /// The window's RMS, linear (unsmoothed).
    pub fn rms(&self) -> f32 {
        self.frame.with(|f| f.rms)
    }
    /// The window's peak, linear (unsmoothed).
    pub fn peak(&self) -> f32 {
        self.frame.with(|f| f.peak)
    }
    /// The beat's accent, 0..1: the last onset's strength, fading.
    pub fn beat(&self) -> f32 {
        self.frame.with(|f| f.beat)
    }
    /// How many onsets there were.
    pub fn beats(&self) -> i64 {
        self.frame.with(|f| f.beats)
    }
    /// The FFT's magnitude of each bin, linear ([`SpectrumFrame::fft`]).
    pub fn fft(&self) -> Vec<f32> {
        self.frame.with(|f| f.fft.clone())
    }
    /// The samples analysed, mono, oldest first.
    pub fn waveform(&self) -> Vec<f32> {
        self.frame.with(|f| f.waveform.clone())
    }
}

/// The spectrum of what `playback` plays (an [`AudioPlayer`]'s `playback()`, a video player's), remembered while
/// this composes and analysed every frame (KompozR's own): `bands` bands log-spaced from `min_hz` to `max_hz`, 0..1,
/// following the sound by `smoothing`, the overall level and a beat's accent, in time with what the listener hears;
/// everything falls to 0 when playback pauses, stops or seeks. Nothing runs while nothing plays and everything is 0,
/// and nothing is analysed or kept by the engine once this leaves the composition. `fft_size` (a power of two):
/// see [`SpectrumConfig`].
///
/// [`AudioPlayer`]: https://docs.rs/kompoz-audio-player
///
/// Kotlin: `rememberAudioSpectrum(playback: MediaPlaybackState, bands: Int = 32, minHz: Float = 20f, maxHz: Float = 20000f, smoothing: SpectrumSmoothing = SpectrumSmoothing(), fftSize: Int = 2048): AudioSpectrumState`
#[kompozable]
pub fn remember_audio_spectrum(
    playback: MediaPlaybackState,
    #[default(32)] bands: i32,
    #[default(20.0)] min_hz: f32,
    #[default(20_000.0)] max_hz: f32,
    #[default(SpectrumSmoothing::default())] smoothing: SpectrumSmoothing,
    #[default(2048)] fft_size: i32,
) -> AudioSpectrumState {
    let config = SpectrumConfig { bands, min_hz, max_hz, fft_size, smoothing, ..SpectrumConfig::default() }.clamped();
    let state = remember_keyed(config.bands, || AudioSpectrumState::new(config.bands as usize));
    let published = state.clone();
    LaunchedEffect((playback.clone(), config), async move {
        let mut spectrum = AudioSpectrum::new(&playback, config);
        loop {
            if spectrum.is_at_rest() && !playback.is_playing() {
                // (asleep until it plays: no frame asked for, nothing drawn again)
                let p = playback.clone();
                snapshot_flow(move || p.is_playing()).filter(|playing| *playing).first().await;
                spectrum.last_nanos = None;
            }
            with_frame_nanos(|t| {
                let frame = spectrum.update(t).clone();
                published.frame.set(Arc::new(frame));
            })
            .await;
        }
    });
    state
}
