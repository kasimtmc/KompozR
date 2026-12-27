//! The audio spectrum: the analysis on synthetic sound (a sine in its band, white noise rising and pink noise flat,
//! silence at 0, a click train's beats, the smoothing, the FFT's magnitudes), a player's spectrum on the scripted
//! test engine (in time with the position heard, not with what was decoded; falling to 0 when paused; nothing kept
//! unobserved), rememberAudioSpectrum read in a Canvas's drawing (drawn again each frame, not composed again; asleep
//! at rest; the tap let go with the composition), and KompozR's own engine end to end headless (a WAV played on a
//! device of the test's with a latency: the band heard is the one playing).

#![allow(non_snake_case)]

use kompoz_audio_spectrum::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_media_engine::engine::{EngineConfig, PlaybackEngine};
use kompoz_media_engine::software_video::SoftwareEngine;
use kompoz_media_engine::software_video::sound::output::{SoundDevice, SoundFeed, SoundFormat};
use kompoz_media_engine::test_engine::TestEngine;
use kompoz_media_engine::{MediaPlaybackState, create_media_playback_state, set_playback_engine_factory};
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::Modifier;
use kompoz_ui::draw::DrawScope;
use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;

fn sine(hz: f32, amplitude: f32, from: usize, n: usize) -> Vec<f32> {
    (from..from + n).map(|i| amplitude * (2.0 * PI * hz * i as f32 / RATE as f32).sin()).collect()
}

/// A deterministic white noise, uniform in -1..1.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

fn config(bands: i32, fft_size: i32) -> SpectrumConfig {
    SpectrumConfig { bands, fft_size, smoothing: SpectrumSmoothing::NONE, ..SpectrumConfig::default() }
}

/// The band whose edges hold `hz`.
fn band_of(analyzer: &SpectrumAnalyzer, hz: f32) -> usize {
    analyzer.band_edges_hz(RATE).iter().position(|(lo, hi)| hz >= *lo && hz < *hi).unwrap()
}

fn loudest(levels: &[f32]) -> usize {
    (0..levels.len()).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap()
}

// ---- the analysis ------------------------------------------------------------------------------------------------

fn a_sine_lands_in_its_band() {
    // (the bass band narrower than the window's main lobe: some of the sine in its neighbours)
    for (hz, fft, within) in
        [(60.0, 8192, 3.0), (250.0, 2048, 1.0), (1000.0, 2048, 1.0), (4000.0, 2048, 1.0), (12_000.0, 2048, 1.0)]
    {
        let mut a = SpectrumAnalyzer::new(config(32, fft));
        a.analyze(&sine(hz, 0.5, 0, fft as usize), RATE, 1.0 / 60.0);
        let levels = a.band_levels_db().to_vec();
        let band = band_of(&a, hz);
        assert_eq!(loudest(&levels), band, "{hz} Hz: {levels:?}");
        // (a sine of amplitude 0.5: -6 dB, its band holding nearly all of it)
        assert!((levels[band] + 6.0).abs() < within, "{hz} Hz: {} dB", levels[band]);
        for (b, l) in levels.iter().enumerate() {
            if b.abs_diff(band) > 3 {
                assert!(*l < -40.0, "{hz} Hz: band {b} reads {l} dB");
            }
        }
        // (mapped from -60..0 dB: 0.9)
        let v = a.frame().bands[band];
        assert!((v - 0.9).abs() < within / 60.0 + 0.005, "{hz} Hz: {v}");
        assert!((a.frame().rms - 0.5 / 2f32.sqrt()).abs() < 0.01 && (a.frame().peak - 0.5).abs() < 0.01);
    }
}

fn the_fft_reads_a_sines_amplitude_in_its_bin() {
    let mut a = SpectrumAnalyzer::new(config(16, 2048));
    // (bin 100: 100 × 48000 / 2048 Hz)
    let hz = 100.0 * RATE as f32 / 2048.0;
    a.analyze(&sine(hz, 0.25, 0, 2048), RATE, 0.0);
    let fft = &a.frame().fft;
    assert_eq!(fft.len(), 1025);
    assert!((fft[100] - 0.25).abs() < 0.005, "{}", fft[100]);
    assert!(fft[200] < 0.001 && fft[10] < 0.001);
    assert_eq!(a.frame().waveform.len(), 2048);
    assert_eq!(a.frame().rate, RATE);
}

/// Each band's level in dB averaged over `windows` windows of `make`'s noise.
fn mean_levels(make: &mut dyn FnMut() -> f32, windows: usize) -> (SpectrumAnalyzer, Vec<f32>) {
    let mut a = SpectrumAnalyzer::new(config(24, 4096));
    let mut sum = vec![0.0f64; 24];
    for _ in 0..windows {
        let w: Vec<f32> = (0..4096).map(|_| make()).collect();
        a.analyze(&w, RATE, 1.0 / 60.0);
        for (s, l) in sum.iter_mut().zip(a.band_levels_db()) {
            *s += f64::from(*l);
        }
    }
    (a, sum.into_iter().map(|s| (s / windows as f64) as f32).collect())
}

/// The slope of the band levels in dB per octave, over the bands between 150 Hz and 12 kHz.
fn slope(a: &SpectrumAnalyzer, levels: &[f32]) -> f32 {
    let points: Vec<(f32, f32)> = a
        .band_edges_hz(RATE)
        .iter()
        .zip(levels)
        .filter(|((lo, hi), _)| *lo >= 150.0 && *hi <= 12_000.0)
        .map(|((lo, hi), l)| (((lo * hi).sqrt()).log2(), *l))
        .collect();
    let n = points.len() as f32;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f32>() / n, points.iter().map(|p| p.1).sum::<f32>() / n);
    let cov: f32 = points.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
    let var: f32 = points.iter().map(|(x, _)| (x - mx) * (x - mx)).sum();
    cov / var
}

fn white_noise_rises_and_pink_noise_is_flat() {
    let mut white = Noise(7);
    let (a, levels) = mean_levels(&mut || 0.3 * white.next(), 64);
    // (white noise: equal power per Hz, so a band twice as wide holds twice the power: +3 dB an octave)
    let s = slope(&a, &levels);
    assert!((2.3..3.7).contains(&s), "white noise: {s} dB an octave ({levels:?})");
    // Pink noise (Paul Kellet's filter of white noise): equal power per octave, flat bands.
    let mut source = Noise(11);
    let mut b = [0.0f32; 7];
    let mut pink = move || {
        let w = source.next();
        b[0] = 0.99886 * b[0] + w * 0.0555179;
        b[1] = 0.99332 * b[1] + w * 0.0750759;
        b[2] = 0.96900 * b[2] + w * 0.153852;
        b[3] = 0.86650 * b[3] + w * 0.3104856;
        b[4] = 0.55000 * b[4] + w * 0.5329522;
        b[5] = -0.7616 * b[5] - w * 0.0168980;
        let out = b.iter().sum::<f32>() + w * 0.5362;
        b[6] = w * 0.115926;
        out * 0.05
    };
    let (a, levels) = mean_levels(&mut pink, 64);
    let s = slope(&a, &levels);
    assert!(s.abs() < 0.7, "pink noise: {s} dB an octave ({levels:?})");
}

fn silence_reads_zero_and_sound_falls_back_to_it() {
    let mut a = SpectrumAnalyzer::new(SpectrumConfig::default());
    let f = a.analyze(&[0.0; 2048], RATE, 1.0 / 60.0).clone();
    assert!(f.bands.iter().all(|b| *b == 0.0) && f.level == 0.0 && f.rms == 0.0 && f.peak == 0.0 && f.beat == 0.0);
    assert!(a.is_at_rest());
    a.analyze(&sine(1000.0, 0.8, 0, 2048), RATE, 1.0);
    assert!(!a.is_at_rest());
    // (a short window: padded with silence before it)
    a.analyze(&sine(1000.0, 0.8, 0, 100), RATE, 0.0);
    assert_eq!(a.frame().waveform[..1948].iter().filter(|s| **s != 0.0).count(), 0);
    // Nothing heard: everything falls to 0 by the release (250 ms), and rests there.
    let mut frames = 0;
    while !a.is_at_rest() {
        a.silence(1.0 / 60.0);
        frames += 1;
        assert!(frames < 300, "still not at rest: {:?}", a.frame().bands);
    }
    assert!(frames > 30, "fell too fast: {frames} frames");
    assert_eq!(a.frame().level, 0.0);
}

fn smoothing_rises_by_the_attack_and_falls_by_the_release() {
    let smoothing = SpectrumSmoothing { attack_ms: 20.0, release_ms: 200.0, beat_release_ms: 150.0 };
    let mut a = SpectrumAnalyzer::new(SpectrumConfig { smoothing, ..SpectrumConfig::default() });
    let band = band_of(&a, 1000.0);
    let tone = sine(1000.0, 1.0, 0, 2048);
    let full = {
        let mut instant = SpectrumAnalyzer::new(config(32, 2048));
        instant.analyze(&tone, RATE, 0.0).bands[band]
    };
    // 20 ms in: 1 - 1/e of the way up
    let v = a.analyze(&tone, RATE, 0.02).bands[band];
    assert!((v / full - 0.632).abs() < 0.02, "{v} of {full}");
    for _ in 0..30 {
        a.analyze(&tone, RATE, 0.02);
    }
    let top = a.frame().bands[band];
    assert!((top - full).abs() < 0.01);
    // 200 ms of silence: down to 1/e
    let v = a.silence(0.2).bands[band];
    assert!((v / top - 0.368).abs() < 0.02, "{v} of {top}");
}

fn a_click_train_beats_once_a_click() {
    let mut a = SpectrumAnalyzer::new(SpectrumConfig::default());
    // A click (one full-scale sample) every half second for 4 s, in silence; frames at 60 Hz.
    let total = RATE as usize * 4;
    let signal: Vec<f32> =
        (0..total).map(|i| if i % (RATE as usize / 2) == RATE as usize / 4 { 1.0 } else { 0.0 }).collect();
    let mut beat_after_click = Vec::new();
    let frames = 4 * 60;
    for f in 1..=frames {
        let end = f * total / frames;
        let from = end.saturating_sub(2048);
        let before = a.frame().beats;
        a.analyze(&signal[from..end], RATE, 1.0 / 60.0);
        if a.frame().beats > before {
            beat_after_click.push(a.frame().beat);
        }
    }
    assert_eq!(a.frame().beats, 8, "one beat a click");
    assert!(beat_after_click.iter().all(|b| *b > 0.4), "{beat_after_click:?}");
    // A steady tone: its start is an onset, nothing after.
    let mut a = SpectrumAnalyzer::new(SpectrumConfig::default());
    let tone = sine(440.0, 0.5, 0, RATE as usize * 2);
    for f in 1..=120 {
        let end = f * tone.len() / 120;
        a.analyze(&tone[end.saturating_sub(2048)..end], RATE, 1.0 / 60.0);
    }
    assert!(a.frame().beats <= 1, "{} beats in a steady tone", a.frame().beats);
    assert_eq!(a.frame().beat, 0.0, "faded");
}

fn the_configuration_is_clamped() {
    let c =
        SpectrumConfig { bands: 0, fft_size: 3000, min_hz: -5.0, max_hz: 1.0, ..SpectrumConfig::default() }.clamped();
    assert_eq!((c.bands, c.fft_size), (1, 4096));
    assert!(c.min_hz >= 1.0 && c.max_hz > c.min_hz);
    let c = SpectrumConfig { bands: 1000, fft_size: 1 << 20, ..SpectrumConfig::default() }.clamped();
    assert_eq!((c.bands, c.fft_size), (MAX_BANDS, MAX_FFT_SIZE));
    // (a range above the Nyquist frequency: the top band ends there)
    let a = SpectrumAnalyzer::new(SpectrumConfig { max_hz: 40_000.0, ..SpectrumConfig::default() });
    assert_eq!(a.band_edges_hz(22_050).last().unwrap().1, 11_025.0);
}

// ---- a player's spectrum on the test engine ----------------------------------------------------------------------

fn test_engine() -> Rc<TestEngine> {
    let engine = TestEngine::new();
    let e = engine.clone();
    set_playback_engine_factory(Some(Rc::new(move |_: &EngineConfig| e.clone() as Rc<dyn PlaybackEngine>)));
    engine
}

fn playing(rule: &KompozTestRule, engine: &Rc<TestEngine>) -> MediaPlaybackState {
    let p = rule.run_on_idle(create_media_playback_state);
    p.open_uri("https://example.org/song.flac");
    rule.wait_for_idle();
    engine.last().ready(10_000, 0, 0);
    rule.wait_for_idle();
    p.play();
    rule.wait_for_idle();
    assert!(p.is_playing());
    p
}

fn the_spectrum_follows_the_heard_position_not_the_decoded_one() {
    let engine = test_engine();
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let p = playing(&rule, &engine);
    let session = engine.last();
    // Fed before anyone observes: not kept.
    assert!(session.feed_audio(0, RATE, 1, &[0.5; 4800]));
    let mut window = [0.0f32; 1024];
    assert_eq!(p.heard_audio(&mut window), None);
    let mut spectrum = AudioSpectrum::new(&p, config(32, 2048));
    assert!(p.audio_tap().is_observed());
    // Decoded ahead, as an engine does: a second of silence, then a second of 1 kHz (stereo, 20 ms blocks).
    for block in 0..100 {
        let start = block * 960;
        let samples: Vec<f32> = if block < 50 {
            vec![0.0; 960 * 2]
        } else {
            sine(1000.0, 0.5, start, 960).into_iter().flat_map(|s| [s, s]).collect()
        };
        session.feed_audio(start as i64 * 1_000_000 / i64::from(RATE), RATE, 2, &samples);
    }
    let band = band_of(spectrum.analyzer(), 1000.0);
    // Heard: still the silence (the tone decoded already, not heard yet).
    session.set_position_ms(900);
    let f = spectrum.update(0);
    assert!(f.bands.iter().all(|b| *b == 0.0), "{:?}", f.bands);
    // A little past the tone's start: its band.
    session.set_position_ms(1_100);
    let f = spectrum.update(100_000_000);
    assert_eq!(loudest(&f.bands), band, "{:?}", f.bands);
    assert!(f.bands[band] > 0.8 && f.rate == RATE);
    // The window ends where the position is: 0.1 s in, a 2048-sample window is all tone; 40 ms in, it starts in
    // the silence.
    session.set_position_ms(1_040);
    spectrum.update(116_000_000);
    let w = &spectrum.frame().waveform;
    let zeros = w.iter().take_while(|s| **s == 0.0).count();
    assert!((2048 - 1920 - 2..=2048 - 1920 + 2).contains(&zeros), "{zeros} samples of silence first");
    // Past what was decoded (an underrun): nothing heard, falling.
    session.set_position_ms(3_000);
    let before = spectrum.frame().bands[band];
    let after = spectrum.update(132_000_000).bands[band];
    assert!(after < before);
    // Paused: nothing heard though the position is in the tone, everything falls to 0.
    session.set_position_ms(1_500);
    spectrum.update(148_000_000);
    p.pause();
    rule.wait_for_idle();
    let mut t = 148_000_000;
    while !spectrum.is_at_rest() {
        t += 16_000_000;
        spectrum.update(t);
        assert!(t < 5_000_000_000, "paused: still {:?}", spectrum.frame().bands);
    }
    drop(spectrum);
    assert!(!p.audio_tap().is_observed(), "let go with the spectrum");
    assert_eq!(p.heard_audio(&mut window), None);
    p.dispose();
    rule.wait_for_idle();
    drop(rule);
    set_playback_engine_factory(None);
}

fn remember_audio_spectrum_draws_each_frame_without_composing() {
    let engine = test_engine();
    let player = mutable_confined_state_of(None::<MediaPlaybackState>);
    let shown = mutable_state_of(true);
    let (compositions, draws) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let heights: Rc<RefCell<Vec<f32>>> = Rc::default();
    let remembered: Rc<RefCell<Option<AudioSpectrumState>>> = Rc::default();
    let (pl, c, d, h, sh, r) =
        (player.clone(), compositions.clone(), draws.clone(), heights.clone(), shown.clone(), remembered.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let Some(p) = pl.get() else { return };
        if !sh.get() {
            return;
        }
        c.set(c.get() + 1);
        let spectrum = kompoz_runtime::named_args!(remember_audio_spectrum(p, bands = 8));
        *r.borrow_mut() = Some(spectrum.clone());
        let (d, h) = (d.clone(), h.clone());
        Canvas(
            Modifier.size(40.dp()),
            on_draw = move |scope: &mut DrawScope| {
                d.set(d.get() + 1);
                let bands = spectrum.bands();
                *h.borrow_mut() = bands.iter().map(|v| v * scope.size().height).collect();
            },
        );
    }));
    rule.main_clock().set_auto_advance(false);
    let p = playing(&rule, &engine);
    player.set(Some(p.clone()));
    rule.wait_for_idle();
    rule.main_clock().advance_time_by_frame();
    rule.draw();
    assert!(p.audio_tap().is_observed(), "observed while it composes");
    let composed = compositions.get();
    // Two seconds of 1 kHz from 0 decoded; heard as the position moves.
    let session = engine.last();
    session.feed_audio(0, RATE, 1, &sine(1000.0, 0.5, 0, RATE as usize * 2));
    let mut drawn = draws.get();
    for frame in 1..=20 {
        session.set_position_ms(500 + frame * 16);
        rule.main_clock().advance_time_by_frame();
        rule.draw();
        assert!(draws.get() > drawn, "frame {frame}: drawn");
        drawn = draws.get();
    }
    assert_eq!(compositions.get(), composed, "never composed again");
    let tall = heights.borrow().clone();
    assert_eq!(tall.len(), 8);
    assert!(tall.iter().cloned().fold(0.0, f32::max) > 20.0, "a band up: {tall:?}");
    // Paused: it falls to 0, then rests — no frame asked for, nothing drawn.
    p.pause();
    rule.wait_for_idle();
    rule.main_clock().advance_time_by(3_000);
    rule.draw();
    assert!(heights.borrow().iter().all(|v| *v == 0.0), "{:?}", heights.borrow());
    let rested = remembered.borrow().clone().unwrap().frame();
    rule.main_clock().advance_time_by(500);
    let later = remembered.borrow().clone().unwrap().frame();
    assert!(Arc::ptr_eq(&rested, &later), "at rest: no frame analysed or published");
    // Playing again: it wakes.
    p.play();
    rule.wait_for_idle();
    rule.main_clock().advance_time_by(100);
    rule.draw();
    assert!(heights.borrow().iter().cloned().fold(0.0, f32::max) > 0.0, "awake: {:?}", heights.borrow());
    assert_eq!(compositions.get(), composed, "still never composed again");
    // Gone from the composition: the tap no longer observed.
    shown.set(false);
    rule.wait_for_idle();
    rule.main_clock().advance_time_by_frame();
    assert!(!p.audio_tap().is_observed());
    p.dispose();
    rule.wait_for_idle();
    drop(rule);
    set_playback_engine_factory(None);
}

// ---- KompozR's own engine, end to end ----------------------------------------------------------------------------

/// A 16-bit mono WAV at 48 kHz: 0.5 s of silence, 0.5 s of 1 kHz, 0.5 s of 6 kHz.
fn wav() -> std::path::PathBuf {
    let mut pcm: Vec<f32> = vec![0.0; RATE as usize / 2];
    pcm.extend(sine(1000.0, 0.5, 0, RATE as usize / 2));
    pcm.extend(sine(6000.0, 0.5, 0, RATE as usize / 2));
    let data: Vec<u8> = pcm.iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect();
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&(RATE * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&data);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("audio-spectrum");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tones.wav");
    std::fs::write(&path, file).unwrap();
    path
}

/// A sound device of the test's: takes 5 ms at a time at real time, its samples heard `LATENCY_US` later.
struct Device {
    format: SoundFormat,
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

const LATENCY_US: i64 = 80_000;

impl SoundDevice for Device {
    fn set_running(&mut self, running: bool) {
        self.running.store(running, Ordering::Relaxed);
    }
    fn latency_us(&self) -> i64 {
        LATENCY_US
    }
    fn format(&self) -> SoundFormat {
        self.format
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn device(format: SoundFormat, feed: Arc<SoundFeed>) -> Result<Box<dyn SoundDevice>, String> {
    let (running, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (r, s) = (running.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        let mut buf = vec![0f32; (format.rate / 200) as usize * format.channels];
        let mut next = Instant::now();
        while !s.load(Ordering::Relaxed) {
            if !r.load(Ordering::Relaxed) {
                feed.set_running(false);
                std::thread::sleep(Duration::from_millis(1));
                next = Instant::now();
                continue;
            }
            feed.set_running(true);
            feed.pull(&mut buf);
            next += Duration::from_millis(5);
            if let Some(wait) = next.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
        }
    });
    Ok(Box::new(Device { format, running, stop, thread: Some(thread) }))
}

fn kompozrs_own_engine_end_to_end() {
    let path = wav();
    set_playback_engine_factory(Some(Rc::new(|config: &EngineConfig| {
        Rc::new(SoftwareEngine::new(config).with_sound_output(Arc::new(device))) as Rc<dyn PlaybackEngine>
    })));
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    // (the engine plays at real time: the test's clock doesn't jump ahead of it)
    rule.main_clock().set_auto_advance(false);
    let p = rule.run_on_idle(create_media_playback_state);
    let mut spectrum = AudioSpectrum::new(&p, config(32, 2048));
    p.open_uri(path.to_str().unwrap());
    let start = Instant::now();
    rule.wait_for_idle();
    while !p.has_media() && p.error().is_none() {
        assert!(start.elapsed() < Duration::from_secs(20), "not opened");
        std::thread::sleep(Duration::from_millis(5));
        rule.wait_for_idle();
    }
    assert_eq!(p.error(), None);
    p.play();
    rule.wait_for_idle();
    let (b1k, b6k) = (band_of(spectrum.analyzer(), 1000.0), band_of(spectrum.analyzer(), 6000.0));
    // (each frame: its time since play, its loudest band, its highest value)
    let mut seen: Vec<(i64, usize, f32)> = Vec::new();
    let began = Instant::now();
    while began.elapsed() < Duration::from_millis(1700) {
        std::thread::sleep(Duration::from_millis(16));
        rule.wait_for_idle();
        let t = began.elapsed();
        let f = spectrum.update(t.as_nanos() as i64);
        let level = f.bands.iter().cloned().fold(0.0, f32::max);
        seen.push((t.as_millis() as i64, loudest(spectrum.analyzer().band_levels_db()), level));
    }
    // The tone is heard 0.5 s into the file, the device's latency later: drawn then, not when it was decoded or
    // handed to the device (as early as that, the engine's clock wouldn't have counted the latency).
    let first = |band: usize| seen.iter().find(|s| s.1 == band && s.2 > 0.5).map(|s| s.0);
    let (tone, high) = (first(b1k), first(b6k));
    let latency = LATENCY_US / 1000;
    let tone = tone.unwrap_or_else(|| panic!("1 kHz never drawn: {seen:?}"));
    let high = high.unwrap_or_else(|| panic!("6 kHz never drawn: {seen:?}"));
    assert!((500 + latency - 20..500 + latency + 300).contains(&tone), "1 kHz drawn at {tone} ms: {seen:?}");
    assert!((1000 + latency - 20..1000 + latency + 300).contains(&high), "6 kHz drawn at {high} ms: {seen:?}");
    assert!(seen.iter().filter(|s| s.0 < 450).all(|s| s.2 < 0.05), "the silence drawn first: {seen:?}");
    assert!(seen.iter().filter(|s| s.0 > tone + 60 && s.0 < high - 30).all(|s| s.1 == b1k), "1 kHz: {seen:?}");
    p.dispose();
    rule.wait_for_idle();
    drop(spectrum);
    drop(rule);
    set_playback_engine_factory(None);
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("a_sine_lands_in_its_band", a_sine_lands_in_its_band),
        ("the_fft_reads_a_sines_amplitude_in_its_bin", the_fft_reads_a_sines_amplitude_in_its_bin),
        ("white_noise_rises_and_pink_noise_is_flat", white_noise_rises_and_pink_noise_is_flat),
        ("silence_reads_zero_and_sound_falls_back_to_it", silence_reads_zero_and_sound_falls_back_to_it),
        (
            "smoothing_rises_by_the_attack_and_falls_by_the_release",
            smoothing_rises_by_the_attack_and_falls_by_the_release,
        ),
        ("a_click_train_beats_once_a_click", a_click_train_beats_once_a_click),
        ("the_configuration_is_clamped", the_configuration_is_clamped),
        (
            "the_spectrum_follows_the_heard_position_not_the_decoded_one",
            the_spectrum_follows_the_heard_position_not_the_decoded_one,
        ),
        (
            "remember_audio_spectrum_draws_each_frame_without_composing",
            remember_audio_spectrum_draws_each_frame_without_composing,
        ),
        ("kompozrs_own_engine_end_to_end", kompozrs_own_engine_end_to_end),
    ];
    kompoz_test_runner::run(tests);
}
