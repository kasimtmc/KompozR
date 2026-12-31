//! A sound stream decoded by KompozR's decoders and played on the platform's output: a thread of its own (the
//! web's loop pumps it), reading packets, decoding them, and taking them through what the player applies — the
//! times before a seek's target (and before the stream's start: Opus's pre-skip, MP3's encoder delay) and after its
//! end dropped, silences watched for skipping, the equalizer and loudness gain, the speed (the pitch kept by
//! [`TimeStretch`], or following it), the volume, surround mixed into what the device has — into the device's
//! [`SoundFeed`]. The feed's clock ([`MediaClock`]) is what the picture follows.

use super::codec::SoundDecoder;
use super::output::{
    MediaClock, SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat, mix_to_stereo, open_sound_device,
};
use crate::audio::{AudioEffects, EffectsProcessor, SilenceSkipper};
use crate::software_video::demux::UNKNOWN_US;
use crate::software_video::presenter::{CodedSource, SourceNext};
use crate::time_stretch::TimeStretch;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// How much sound the feed holds ahead of what is heard.
const FEED_MS: u32 = 400;
/// A packet whose time is this far from where the stream got to starts the time again (a gap, a jump).
const RESYNC_US: i64 = 200_000;

/// What the sound's thread tells its session.
#[derive(Clone, Debug, PartialEq)]
pub enum SoundEvent {
    /// The seek of this number has been done (its first sound is being written).
    Seeked(u64),
    /// The stream's last sound has been heard.
    Ended,
    /// A silence long enough to skip is being heard: the session seeks to this time (µs).
    Skip(i64),
    /// The decoder refused a packet (passed over).
    Error(String),
}

/// What the stream needs besides its packets.
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundTiming {
    /// How long before a seek's target decoding starts ([`SoundCodec::preroll_us`](super::SoundCodec::preroll_us)).
    pub preroll_us: i64,
    /// Where the stream's sound ends (what is decoded past it dropped).
    pub end_us: Option<i64>,
}

/// Where a stream is heard: the output a [`SoundDeviceOpener`] opens (none: the platform's).
#[derive(Clone, Default)]
pub struct SoundOutput(pub Option<SoundDeviceOpener>);

impl std::fmt::Debug for SoundOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "SoundOutput(own)" } else { "SoundOutput(platform's)" })
    }
}

/// What the player's settings are as a sound starts and as they change: its volume (0 to 1), its speed (0.25 to 4)
/// and whether the pitch stays as it is at another speed (else it follows the speed, as a tape played faster).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundSettings {
    pub volume: f32,
    pub speed: f32,
    pub keep_pitch: bool,
}

impl Default for SoundSettings {
    /// The full volume, the normal speed, the pitch kept.
    fn default() -> SoundSettings {
        SoundSettings { volume: 1.0, speed: 1.0, keep_pitch: true }
    }
}

impl SoundSettings {
    /// Within their ranges.
    fn clamped(self) -> SoundSettings {
        SoundSettings { volume: self.volume.clamp(0.0, 1.0), speed: self.speed.clamp(0.25, 4.0), ..self }
    }
}

struct Control {
    seek: Option<(i64, u64)>,
    seeks: u64,
    stop: bool,
    playing: bool,
}

struct Shared {
    control: Mutex<Control>,
    wake: Condvar,
    settings: Mutex<SoundSettings>,
    feed: Mutex<Arc<SoundFeed>>,
    device: Mutex<Option<Box<dyn SoundDevice>>>,
    clock: Arc<MediaClock>,
    skipper: Arc<SilenceSkipper>,
    ended: AtomicBool,
    decoded: AtomicU64,
    output: SoundOutput,
    /// (stage 21) The output device to be heard on (each feed made told of it).
    preferred: Mutex<Option<String>>,
}

/// The decoding side's state.
struct Pipeline {
    source: Box<dyn CodedSource>,
    decoder: SoundDecoder,
    timing: SoundTiming,
    events: Box<dyn Fn(SoundEvent) + Send>,
    /// The format sound is processed in (the decoder's), and the device's.
    format: SoundFormat,
    device_format: SoundFormat,
    processor: EffectsProcessor,
    stretch: TimeStretch,
    applied: (f32, bool),
    /// Where the next decoded sample is, in media µs (none: not known yet).
    next_us: Option<f64>,
    /// Samples before this are dropped (a seek's target; the stream's start).
    from_us: i64,
    decoded: Vec<f32>,
    stretched: Vec<f32>,
    out: Vec<f32>,
    /// Sound processed and not yet taken by the feed: its samples, first frame's time, media µs a frame.
    pending: Vec<f32>,
    pending_us: i64,
    pending_per: f64,
    /// The source has ended (the stretcher drained, the feed told).
    finished: bool,
    ended_told: bool,
    seek_told: Option<u64>,
}

/// A sound stream played by KompozR (module docs).
pub struct SoftwareSound {
    shared: Arc<Shared>,
    pipeline: Arc<Mutex<Option<Pipeline>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl std::fmt::Debug for SoftwareSound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SoftwareSound({} packets)", self.shared.decoded.load(Ordering::Relaxed))
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl SoftwareSound {
    /// Starts playing `source`'s packets through `decoder` (paused until [`play`](Self::play)) on `clock` (it
    /// follows this sound from now on), with the session's effects and silence skipper, and the player's
    /// `settings` from its first sample (its decoding starts at once, filling the feed ahead: settings set after it
    /// started apply from what is decoded next).
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        source: Box<dyn CodedSource>,
        decoder: SoundDecoder,
        timing: SoundTiming,
        clock: Arc<MediaClock>,
        effects: Arc<AudioEffects>,
        skipper: Arc<SilenceSkipper>,
        output: SoundOutput,
        settings: SoundSettings,
        events: Box<dyn Fn(SoundEvent) + Send>,
    ) -> SoftwareSound {
        let format = SoundFormat { rate: decoder.sample_rate().max(8000), channels: decoder.channels() };
        let feed = SoundFeed::new(format, FEED_MS);
        feed.flush(0);
        let device = open_sound_device(format, &feed, output.0.as_ref());
        let device_format = device.format();
        feed.set_latency_us(device.latency_us());
        clock.set_feed(Some(Arc::clone(&feed)));
        let mut processor = effects.processor();
        processor.set_format(format.channels, format.rate);
        let shared = Arc::new(Shared {
            control: Mutex::new(Control { seek: None, seeks: 0, stop: false, playing: false }),
            wake: Condvar::new(),
            settings: Mutex::new(settings.clamped()),
            feed: Mutex::new(feed),
            device: Mutex::new(Some(device)),
            clock,
            skipper,
            ended: AtomicBool::new(false),
            decoded: AtomicU64::new(0),
            output,
            preferred: Mutex::new(None),
        });
        let pipeline = Pipeline {
            source,
            decoder,
            timing,
            events,
            format,
            device_format,
            processor,
            stretch: TimeStretch::new(format.channels, format.rate),
            applied: (1.0, true),
            next_us: None,
            from_us: 0,
            decoded: Vec::new(),
            stretched: Vec::new(),
            out: Vec::new(),
            pending: Vec::new(),
            pending_us: 0,
            pending_per: 0.0,
            finished: false,
            ended_told: false,
            seek_told: None,
        };
        let pipeline = Arc::new(Mutex::new(Some(pipeline)));
        let sound = SoftwareSound { shared, pipeline, thread: Mutex::new(None) };
        if !cfg!(target_family = "wasm") {
            let (shared, pipeline) = (Arc::clone(&sound.shared), Arc::clone(&sound.pipeline));
            let thread = std::thread::Builder::new()
                .name("kompoz-sound".into())
                .spawn(move || {
                    loop {
                        let wait = {
                            let mut p = lock(&pipeline);
                            let Some(p) = p.as_mut() else { return };
                            match step(&shared, p) {
                                Some(wait) => wait,
                                None => return,
                            }
                        };
                        if !wait.is_zero() {
                            let feed = Arc::clone(&lock(&shared.feed));
                            if lock(&pipeline).as_ref().is_some_and(|p| !p.pending.is_empty()) {
                                feed.wait_for_space(wait);
                            } else {
                                let c = lock(&shared.control);
                                if c.seek.is_none() && !c.stop {
                                    let _ = shared.wake.wait_timeout(c, wait);
                                }
                            }
                        }
                    }
                })
                .ok();
            *lock(&sound.thread) = thread;
        }
        sound
    }

    pub fn play(&self) {
        lock(&self.shared.control).playing = true;
        if let Some(d) = lock(&self.shared.device).as_mut() {
            d.set_running(true);
        }
        lock(&self.shared.feed).set_running(true);
        self.shared.wake.notify_all();
    }

    pub fn pause(&self) {
        lock(&self.shared.control).playing = false;
        if let Some(d) = lock(&self.shared.device).as_mut() {
            d.set_running(false);
        }
        lock(&self.shared.feed).set_running(false);
    }

    /// Goes to `us` (exactly: what is before it decoded and not heard); the seek's number
    /// ([`SoundEvent::Seeked`]).
    pub fn seek(&self, us: i64) -> u64 {
        let n = {
            let mut c = lock(&self.shared.control);
            c.seeks += 1;
            c.seek = Some((us.max(0), c.seeks));
            // (the clock stands at the target at once, as the session says the position is; flushed with the
            // control held: the decoding thread takes the seek, and writes what follows it, only after)
            let feed = Arc::clone(&lock(&self.shared.feed));
            feed.interrupt();
            feed.flush(us.max(0));
            c.seeks
        };
        self.shared.ended.store(false, Ordering::Relaxed);
        self.shared.wake.notify_all();
        n
    }

    pub fn set_volume(&self, volume: f32) {
        lock(&self.shared.settings).volume = volume.clamp(0.0, 1.0);
    }

    /// (stage 21) The output device to be heard on (its address; none: the default): the device is opened again on
    /// it (where the opener follows [`SoundFeed::device`]).
    pub fn set_preferred_device(&self, device: Option<String>) {
        *lock(&self.shared.preferred) = device.clone();
        lock(&self.shared.feed).set_device(device);
    }

    /// The speed, and whether the pitch stays as it is (else it follows the speed, as a tape played faster).
    pub fn set_speed(&self, speed: f32, keep_pitch: bool) {
        let mut s = lock(&self.shared.settings);
        s.speed = speed.clamp(0.25, 4.0);
        s.keep_pitch = keep_pitch;
    }

    /// Whether the stream's last sound has been heard.
    pub fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Relaxed)
    }

    /// Packets decoded so far.
    pub fn decoded(&self) -> u64 {
        self.shared.decoded.load(Ordering::Relaxed)
    }

    /// Runs the decoding for up to `budget` (the web, where it has no thread).
    pub fn pump(&self, budget: Duration) {
        let start = kompoz_runtime::clock::Instant::now();
        while start.elapsed() < budget {
            let mut p = lock(&self.pipeline);
            let Some(p) = p.as_mut() else { return };
            match step(&self.shared, p) {
                Some(wait) if wait.is_zero() => {}
                _ => return,
            }
        }
    }

    /// Stops: the thread ends, the device closes.
    pub fn release(&self) {
        lock(&self.shared.control).stop = true;
        lock(&self.shared.feed).interrupt();
        self.shared.wake.notify_all();
        if let Some(t) = lock(&self.thread).take() {
            let _ = t.join();
        }
        *lock(&self.pipeline) = None;
        lock(&self.shared.device).take();
        self.shared.clock.set_feed(None);
    }
}

impl Drop for SoftwareSound {
    fn drop(&mut self) {
        self.release();
    }
}

/// One turn of the decoding: none when stopped, else how long to wait before the next (zero: go on at once).
fn step(shared: &Shared, p: &mut Pipeline) -> Option<Duration> {
    let seek = {
        let mut c = lock(&shared.control);
        if c.stop {
            return None;
        }
        c.seek.take()
    };
    if let Some((us, n)) = seek {
        p.seek(us, n);
        shared.skipper.discontinuity();
        // (again: what was written while the seek waited for this turn is the media left behind; and what the
        // device holds, where it holds much (the web's))
        lock(&shared.feed).flush(us);
        if let Some(d) = lock(&shared.device).as_mut() {
            d.flush();
        }
    }
    // (the device: lost ones opened again, the web's fed)
    {
        let mut device = lock(&shared.device);
        if device.as_ref().is_some_and(|d| d.lost()) {
            let feed = Arc::clone(&lock(&shared.feed));
            let mut d = open_sound_device(p.format, &feed, shared.output.0.as_ref());
            d.set_running(lock(&shared.control).playing);
            *device = Some(d);
        }
        if let Some(d) = device.as_mut() {
            d.service();
            lock(&shared.feed).set_latency_us(d.latency_us());
        }
    }
    let feed = Arc::clone(&lock(&shared.feed));
    if let Some(n) = p.seek_told.take() {
        (p.events)(SoundEvent::Seeked(n));
    }
    // (skipping silences: from where it is heard)
    if feed.is_running()
        && let Some(to) = shared.skipper.jump_from(shared.clock.position_us() / 1000)
    {
        (p.events)(SoundEvent::Skip(to * 1000));
    }
    if !p.pending.is_empty() {
        let c = p.format_out();
        // (never once a seek is asked for: the seek flushes the feed as it is asked, and what is pending is media
        // left behind, which a playing device would take before this thread flushed again; the control held so that
        // a seek asked for meanwhile comes after the write, and its flush drops it)
        let n = {
            let control = lock(&shared.control);
            if control.seek.is_some() || control.stop {
                return Some(Duration::ZERO);
            }
            feed.write(&p.pending, p.pending_us, p.pending_per)
        };
        p.pending.drain(..n * c);
        p.pending_us += (n as f64 * p.pending_per).round() as i64;
        if p.pending.is_empty() && p.finished {
            feed.finish();
        }
        return Some(if p.pending.is_empty() { Duration::ZERO } else { Duration::from_millis(10) });
    }
    if p.finished {
        if feed.ended() && !p.ended_told {
            p.ended_told = true;
            shared.ended.store(true, Ordering::Relaxed);
            (p.events)(SoundEvent::Ended);
        }
        return Some(Duration::from_millis(if p.ended_told { 50 } else { 5 }));
    }
    let settings = *lock(&shared.settings);
    match p.source.next() {
        SourceNext::Frame(f) => {
            shared.decoded.fetch_add(1, Ordering::Relaxed);
            p.decoded.clear();
            let frames = match p.decoder.decode(&f.data, &mut p.decoded) {
                Ok(n) => n,
                Err(e) => {
                    (p.events)(SoundEvent::Error(e));
                    return Some(Duration::ZERO);
                }
            };
            p.reformat(shared, &feed);
            // (padding at the packet's end, dropped)
            let discard =
                ((p.source.discard_us() * i64::from(p.format.rate) + 500_000) / 1_000_000).clamp(0, frames as i64);
            let frames = frames - discard as usize;
            p.decoded.truncate(frames * p.format.channels.max(1));
            p.place(f.pts_us, frames);
            p.process(shared, settings, false);
        }
        SourceNext::Pending => return Some(Duration::from_millis(10)),
        SourceNext::End => {
            p.decoded.clear();
            p.process(shared, settings, true);
            p.finished = true;
            if p.pending.is_empty() {
                feed.finish();
            }
        }
    }
    Some(Duration::ZERO)
}

impl Pipeline {
    fn format_out(&self) -> usize {
        self.device_format.channels.max(1)
    }

    fn seek(&mut self, us: i64, n: u64) {
        self.source.seek((us - self.timing.preroll_us).max(0));
        self.decoder.reset();
        self.processor.reset();
        self.stretch.clear();
        self.next_us = None;
        self.from_us = us;
        self.pending.clear();
        self.finished = false;
        self.ended_told = false;
        self.seek_told = Some(n);
    }

    /// The decoder's format changed (MPEG audio's first frame, a chained stream): the processing and the device
    /// follow.
    fn reformat(&mut self, shared: &Shared, feed: &Arc<SoundFeed>) {
        let format = SoundFormat { rate: self.decoder.sample_rate(), channels: self.decoder.channels() };
        if format == self.format || format.rate == 0 {
            return;
        }
        self.format = format;
        self.processor.set_format(format.channels, format.rate);
        self.stretch = TimeStretch::new(format.channels, format.rate);
        self.applied = (1.0, true);
        if format.rate == feed.format().rate && format.channels <= feed.format().channels {
            return;
        }
        // (a device for the new format; the clock follows its feed from where the old one was)
        let at = shared.clock.position_us();
        let new = SoundFeed::new(format, FEED_MS);
        new.set_device(lock(&shared.preferred).clone());
        new.flush(at);
        new.set_running(feed.is_running());
        let mut device = open_sound_device(format, &new, shared.output.0.as_ref());
        device.set_running(feed.is_running());
        self.device_format = device.format();
        new.set_latency_us(device.latency_us());
        *lock(&shared.device) = Some(device);
        *lock(&shared.feed) = Arc::clone(&new);
        shared.clock.set_feed(Some(new));
    }

    /// Where the samples just decoded are in time; those before the start (or the seek's target) and after the
    /// stream's end dropped.
    fn place(&mut self, pts_us: i64, frames: usize) {
        let rate = i64::from(self.format.rate.max(1));
        // (the time counted on in samples (exactly, not in whole µs) from the last time taken from a packet)
        if pts_us != UNKNOWN_US
            && frames > 0
            && self.next_us.is_none_or(|n| (n - pts_us as f64).abs() > RESYNC_US as f64)
        {
            self.next_us = Some(pts_us as f64);
        }
        let Some(start) = self.next_us else {
            // (no time known yet: the decoder warms up, nothing heard)
            self.decoded.clear();
            return;
        };
        let us_per_frame = 1_000_000.0 / rate as f64;
        self.next_us = Some(start + frames as f64 * us_per_frame);
        let c = self.format.channels.max(1);
        let mut keep_from = 0usize;
        // (times to the nearest sample: a container's µs are a sample's time rounded)
        if start < self.from_us as f64 {
            keep_from = ((self.from_us as f64 - start) / us_per_frame).round() as usize;
        }
        let mut keep_to = frames;
        if let Some(end) = self.timing.end_us
            && start + frames as f64 * us_per_frame > end as f64
        {
            keep_to = ((end as f64 - start).max(0.0) / us_per_frame).round() as usize;
        }
        let keep_from = keep_from.min(frames);
        let keep_to = keep_to.clamp(keep_from, frames);
        self.decoded.truncate(keep_to * c);
        self.decoded.drain(..keep_from * c);
        self.pending_us = (start + keep_from as f64 * us_per_frame).round() as i64;
    }

    /// The samples kept through the effects, the speed, the volume and the device's channels, into `pending`.
    fn process(&mut self, shared: &Shared, settings: SoundSettings, end: bool) {
        let c = self.format.channels.max(1);
        let rate = f64::from(self.format.rate.max(1));
        let start_us = self.pending_us;
        if !self.decoded.is_empty() {
            shared.skipper.feed_f32(start_us, self.format.rate, c, &self.decoded);
            self.processor.process_f32(&mut self.decoded);
            // (stage 20) What is heard, after the effects and before the volume, by its media time (the clock's)
            self.processor.tap_f32(start_us, None, &self.decoded);
        }
        if self.applied != (settings.speed, settings.keep_pitch) {
            self.applied = (settings.speed, settings.keep_pitch);
            self.stretch.set(settings.speed, settings.keep_pitch);
        }
        self.stretched.clear();
        let speed = self.stretch.speed();
        let per = speed * 1_000_000.0 / rate;
        let first_us = if end {
            // (what the stretcher held, from where its output got to)
            let held = self.stretch.latency_frames();
            self.stretch.drain(&mut self.stretched);
            (self.next_us.unwrap_or(start_us as f64) - held * 1_000_000.0 / rate) as i64
        } else {
            self.stretch.process(&self.decoded, &mut self.stretched);
            let in_end = start_us as f64 + (self.decoded.len() / c) as f64 * 1_000_000.0 / rate;
            let out = (self.stretched.len() / c) as f64;
            (in_end - self.stretch.latency_frames() * 1_000_000.0 / rate - out * per) as i64
        };
        if self.stretched.is_empty() {
            return;
        }
        let volume = settings.volume;
        if volume != 1.0 {
            for s in &mut self.stretched {
                *s *= volume;
            }
        }
        let out_c = self.device_format.channels.max(1);
        self.out.clear();
        if out_c == c {
            self.out.extend_from_slice(&self.stretched);
        } else if out_c == 2 {
            mix_to_stereo(&self.stretched, c, &mut self.out);
        } else {
            // (a device of another count: the first channels, the rest silent)
            for frame in self.stretched.chunks_exact(c) {
                for i in 0..out_c {
                    self.out.push(frame.get(i).copied().unwrap_or(0.0));
                }
            }
        }
        self.pending.append(&mut self.out);
        self.pending_us = first_us;
        self.pending_per = per;
    }
}
