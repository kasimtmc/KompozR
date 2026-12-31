//! Where KompozR's decoded sound goes: a [`SoundFeed`] the decoding side fills and the platform's [`SoundDevice`]
//! pulls from at the device's pace (Core Audio's output unit on macOS, WASAPI on Windows, an `AudioContext` on the
//! web, AAudio on Android; none headless: [`NullDevice`] takes the samples at real time), and the clock the picture
//! follows: the media time of the frame being heard ([`SoundFeed::now_us`]), as ExoPlayer's audio clock is.
//!
//! The feed is a ring of interleaved `f32` samples and a timeline saying which media time each frame handed to the
//! device is (a frame covers `speed / rate` seconds of the media: a sped-up stream's frames cover more). The device
//! side never waits: it takes the ring's lock with `try_lock` and hands out silence when it can't, or when the ring
//! is empty (an underrun: the clock stands still meanwhile).

use super::super::presenter::{PresentationClock, WallClock};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// The samples a device is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundFormat {
    pub rate: u32,
    pub channels: usize,
}

/// A platform's sound output, pulling from a [`SoundFeed`] (its own thread or callback calls
/// [`SoundFeed::pull`]). Dropping it closes it.
pub trait SoundDevice: Send {
    /// Starts or stops taking samples (play / pause).
    fn set_running(&mut self, running: bool);
    /// How long a frame taken from the feed takes to be heard, in µs (the device's buffers).
    fn latency_us(&self) -> i64;
    /// The format the device was opened with (the channels may be fewer than asked for: then the feed mixes them
    /// down).
    fn format(&self) -> SoundFormat;
    /// Called by the decoding side now and then (the web's device schedules what the feed holds then; devices with
    /// a thread of their own do nothing).
    fn service(&mut self) {}
    /// Drops what the device holds and hasn't played (a seek), where that is much (the web's scheduled buffers).
    fn flush(&mut self) {}
    /// The device went (unplugged, route changed): it is opened again.
    fn lost(&self) -> bool {
        false
    }
}

/// Opens the platform's sound output for a format, feeding from a feed (none: no output, the sound is decoded and
/// not heard, on a clock of its own).
pub type SoundDeviceOpener =
    Arc<dyn Fn(SoundFormat, Arc<SoundFeed>) -> Result<Box<dyn SoundDevice>, String> + Send + Sync>;

static OPENER: Mutex<Option<SoundDeviceOpener>> = Mutex::new(None);

/// Sets the platform's sound output (the platform as it starts; a test's own).
pub fn set_sound_device_opener(opener: Option<SoundDeviceOpener>) {
    *OPENER.lock().unwrap_or_else(|e| e.into_inner()) = opener;
}

/// The platform's sound output, if it has set one.
pub fn sound_device_opener() -> Option<SoundDeviceOpener> {
    OPENER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Opens a device for `format`: `opener`'s (an engine's own), else the platform's, else a [`NullDevice`].
pub fn open_sound_device(
    format: SoundFormat,
    feed: &Arc<SoundFeed>,
    opener: Option<&SoundDeviceOpener>,
) -> Box<dyn SoundDevice> {
    if let Some(open) = opener.cloned().or_else(sound_device_opener) {
        match open(format, Arc::clone(feed)) {
            Ok(d) => {
                // (a device of fewer channels: the feed holds what it takes, mixed down by the decoding side)
                feed.set_channels(d.format().channels);
                return d;
            }
            Err(e) => crate::util::TaggedLogger::new("SoftwareSound").w(|| format!("no sound output: {e}")),
        }
    }
    Box::new(NullDevice::new(format, Arc::clone(feed)))
}

/// Frames handed to the device and what media time they are.
#[derive(Debug, Default)]
struct Timeline {
    pieces: VecDeque<Piece>,
}

/// A run of frames handed to the device: the running index of its first frame, its media µs, how many, the media
/// µs of each, and (stage 21) which item of a gapless playlist they are of ([`SoundFeed::set_item`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    first: i64,
    media_us: i64,
    frames: i64,
    per: f64,
    item: u64,
}

impl Piece {
    fn end_us(&self) -> i64 {
        self.media_us + (self.frames as f64 * self.per).round() as i64
    }
}

impl Timeline {
    fn add(&mut self, piece: Piece) {
        if let Some(last) = self.pieces.back_mut()
            && last.first + last.frames == piece.first
            && (last.per - piece.per).abs() < 1e-9
            && (last.end_us() - piece.media_us).abs() <= 1
            && last.item == piece.item
        {
            last.frames += piece.frames;
            return;
        }
        self.pieces.push_back(piece);
        while self.pieces.len() > 512 {
            self.pieces.pop_front();
        }
    }

    /// The piece `frame` is in (the first one before them all).
    fn piece(&self, frame: i64) -> Option<&Piece> {
        let first = self.pieces.front()?;
        if frame < first.first {
            return Some(first);
        }
        self.pieces.iter().rev().find(|p| p.first <= frame)
    }

    /// The media time of `frame`, and its item; never past what was written of that item (an underrun holds the
    /// time).
    fn media_us(&self, frame: i64) -> Option<(i64, u64)> {
        let p = self.piece(frame)?;
        let into = if frame < p.first { 0 } else { (frame - p.first).min(p.frames) };
        let at = p.media_us + (into as f64 * p.per).round() as i64;
        let end = self.pieces.iter().rev().find(|q| q.item == p.item).map_or(at, Piece::end_us);
        Some((at.min(end), p.item))
    }
}

#[derive(Debug)]
struct Ring {
    channels: usize,
    rate: u32,
    samples: VecDeque<f32>,
    /// Frames written into the ring since it was made (the running index of the next frame written).
    written: i64,
    /// Frames the device took (running index of the next frame taken).
    taken: i64,
    timeline: Timeline,
    /// When the device last took frames and how many: the clock moves on between pulls.
    last_pull: Option<(kompoz_runtime::clock::Instant, i64)>,
    /// The decoding side has written the stream's last samples.
    finished: bool,
    /// The most frames held.
    capacity: usize,
    /// (stage 21) The item of a gapless playlist the frames written now are of.
    item: u64,
}

/// The ring between the decoding side and a device (module docs).
#[derive(Debug)]
pub struct SoundFeed {
    ring: Mutex<Ring>,
    space: Condvar,
    /// The device's latency (µs), as it last said.
    latency_us: AtomicI64,
    running: AtomicBool,
    /// Set to wake a writer waiting for space (a seek, a release).
    interrupt: AtomicBool,
    /// (stage 21) The output device the sound is to be heard on (its address; none: the default): a device opened
    /// on another is lost (opened again on it).
    device: Mutex<Option<String>>,
}

impl SoundFeed {
    /// A feed of `channels` × `rate` Hz, holding up to `capacity_ms` of sound.
    pub fn new(format: SoundFormat, capacity_ms: u32) -> Arc<SoundFeed> {
        let capacity = (format.rate as usize * capacity_ms as usize / 1000).max(1024);
        Arc::new(SoundFeed {
            ring: Mutex::new(Ring {
                channels: format.channels.max(1),
                rate: format.rate.max(1),
                samples: VecDeque::with_capacity(capacity * format.channels.max(1)),
                written: 0,
                taken: 0,
                timeline: Timeline::default(),
                last_pull: None,
                finished: false,
                capacity,
                item: 0,
            }),
            space: Condvar::new(),
            latency_us: AtomicI64::new(0),
            running: AtomicBool::new(false),
            interrupt: AtomicBool::new(false),
            device: Mutex::new(None),
        })
    }

    /// (stage 21) The output device the sound is to be heard on (its address; none: the default).
    pub fn device(&self) -> Option<String> {
        self.device.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Sets it ([`device`](Self::device)): an opener's device on another is lost, opened again.
    pub fn set_device(&self, device: Option<String>) {
        *self.device.lock().unwrap_or_else(|e| e.into_inner()) = device;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn format(&self) -> SoundFormat {
        let r = self.lock();
        SoundFormat { rate: r.rate, channels: r.channels }
    }

    /// The channels of each frame (the device's, as it opens): what the ring held is dropped.
    pub fn set_channels(&self, channels: usize) {
        let mut r = self.lock();
        if r.channels != channels.max(1) {
            r.channels = channels.max(1);
            r.samples.clear();
        }
    }

    /// The device's side: fills `out` (interleaved, the feed's channels) with what the ring holds, silence for the
    /// rest; the frames of the stream it took. Never waits.
    pub fn pull(&self, out: &mut [f32]) -> usize {
        let Ok(mut r) = self.ring.try_lock() else {
            out.fill(0.0);
            return 0;
        };
        let c = r.channels;
        let frames = (out.len() / c).min(r.samples.len() / c);
        for (o, s) in out.iter_mut().zip(r.samples.drain(..frames * c)) {
            *o = s;
        }
        out[frames * c..].fill(0.0);
        r.taken += frames as i64;
        if frames > 0 {
            r.last_pull = Some((kompoz_runtime::clock::Instant::now(), frames as i64));
        }
        drop(r);
        if frames > 0 {
            self.space.notify_all();
        }
        frames
    }

    /// [`pull`](Self::pull) for a device that schedules ahead (the web's): `ahead` frames still to play before
    /// what is taken now, so the clock moves on from now through them and these.
    pub fn pull_scheduled(&self, out: &mut [f32], ahead: i64) -> usize {
        let n = self.pull(out);
        if n > 0
            && let Some(last) = self.lock().last_pull.as_mut()
        {
            last.1 += ahead.max(0);
        }
        n
    }

    /// The device's latency now (it says so as it learns it).
    pub fn set_latency_us(&self, us: i64) {
        self.latency_us.store(us.max(0), Ordering::Relaxed);
    }

    /// Whether the device takes samples (played, not paused): the clock moves only then.
    pub fn set_running(&self, running: bool) {
        let mut r = self.lock();
        self.running.store(running, Ordering::Relaxed);
        // (the time between pulls counts only while running)
        r.last_pull = None;
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    /// The decoding side: writes what fits of `samples` (interleaved, the feed's channels), the first frame media
    /// time `media_us`, each frame `per_frame_us` of media; the frames written (never waits: see
    /// [`wait_for_space`](Self::wait_for_space)).
    pub fn write(&self, samples: &[f32], media_us: i64, per_frame_us: f64) -> usize {
        let mut r = self.lock();
        let c = r.channels;
        let room = r.capacity.saturating_sub(r.samples.len() / c);
        let frames = room.min(samples.len() / c);
        if frames == 0 {
            return 0;
        }
        let first = r.written;
        r.samples.extend(&samples[..frames * c]);
        r.written += frames as i64;
        let item = r.item;
        r.timeline.add(Piece { first, media_us, frames: frames as i64, per: per_frame_us, item });
        frames
    }

    /// Waits until the ring has room, the time is up, or the writer is interrupted ([`interrupt`](Self::interrupt)).
    pub fn wait_for_space(&self, timeout: std::time::Duration) {
        let r = self.lock();
        if self.interrupt.load(Ordering::Relaxed) || r.samples.len() / r.channels < r.capacity {
            return;
        }
        let _ = self.space.wait_timeout(r, timeout);
    }

    /// Frames written and not taken yet.
    pub fn queued_frames(&self) -> usize {
        let r = self.lock();
        r.samples.len() / r.channels
    }

    /// The writer waiting for space stops waiting (a seek or a release coming).
    pub fn interrupt(&self) {
        self.interrupt.store(true, Ordering::Relaxed);
        self.space.notify_all();
    }

    /// Everything queued dropped (a seek); the clock starts again at `media_us` with the next written frame.
    pub fn flush(&self, media_us: i64) {
        let mut r = self.lock();
        r.samples.clear();
        r.timeline.pieces.clear();
        r.written = r.taken;
        let first = r.written;
        // (a zero-length piece: the time stands at the seek's until the first frame is heard)
        let item = r.item;
        r.timeline.pieces.push_back(Piece { first, media_us, frames: 0, per: 0.0, item });
        r.finished = false;
        r.last_pull = None;
        self.interrupt.store(false, Ordering::Relaxed);
    }

    /// The decoding side has written the stream's end.
    pub fn finish(&self) {
        self.lock().finished = true;
    }

    /// (stage 21) More is written after all (the next item of a gapless playlist queued after the end was).
    pub(crate) fn go_on(&self) {
        self.lock().finished = false;
    }

    /// Whether the stream's last frame has been heard.
    pub fn ended(&self) -> bool {
        let r = self.lock();
        if !r.finished || !r.samples.is_empty() {
            return false;
        }
        // (the last frames taken played, and the device's latency gone by)
        let latency = self.latency_us.load(Ordering::Relaxed);
        r.last_pull.is_none_or(|(t, frames)| {
            t.elapsed().as_micros() as i64 >= latency + frames * 1_000_000 / i64::from(r.rate.max(1))
        })
    }

    /// The media time being heard now (none before anything was written since the start).
    pub fn now_us(&self) -> Option<i64> {
        self.now().map(|(us, _)| us)
    }

    /// (stage 21) Which item of a gapless playlist is being heard now (none before anything was written).
    pub(crate) fn heard_item(&self) -> Option<u64> {
        self.now().map(|(_, item)| item)
    }

    /// (stage 21) The frames written from now on are of item `item` of a gapless playlist: their media time starts
    /// anew (the item's own), and the time heard is theirs once the first of them is heard.
    pub(crate) fn set_item(&self, item: u64) {
        self.lock().item = item;
    }

    fn now(&self) -> Option<(i64, u64)> {
        let r = self.lock();
        let rate = i64::from(r.rate);
        let latency_frames = self.latency_us.load(Ordering::Relaxed) * rate / 1_000_000;
        // (the frames heard: those taken less those still in the device, moved on by the time since the last pull,
        // no further than that pull's frames)
        let mut heard = r.taken - latency_frames;
        if self.is_running()
            && let Some((t, frames)) = r.last_pull
        {
            let moved = (t.elapsed().as_micros() as i64 * rate / 1_000_000).min(frames);
            heard += moved - frames;
        }
        r.timeline.media_us(heard)
    }
}

/// A session's clock: the sound heard while KompozR plays a sound ([`SoundFeed::now_us`]), else (no sound, or its
/// end heard while the picture goes on) a [`WallClock`] kept at the sound's time.
pub struct MediaClock {
    wall: WallClock,
    feed: Mutex<Option<Arc<SoundFeed>>>,
}

impl Default for MediaClock {
    fn default() -> Self {
        MediaClock { wall: WallClock::new(), feed: Mutex::new(None) }
    }
}

impl std::fmt::Debug for MediaClock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MediaClock({} µs)", self.position_us())
    }
}

impl MediaClock {
    pub fn new() -> MediaClock {
        MediaClock::default()
    }

    /// Follows a feed's sound (none: its own time).
    pub fn set_feed(&self, feed: Option<Arc<SoundFeed>>) {
        *self.feed.lock().unwrap_or_else(|e| e.into_inner()) = feed;
    }

    fn feed(&self) -> Option<Arc<SoundFeed>> {
        self.feed.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The time now, in µs.
    pub fn position_us(&self) -> i64 {
        if let Some(feed) = self.feed()
            && !feed.ended()
            && let Some(t) = feed.now_us()
        {
            // (the wall clock kept at the sound's time: where it goes on from when the sound ends)
            self.wall.set_position_us(t);
            return t;
        }
        self.wall.position_us()
    }

    pub fn set_playing(&self, playing: bool) {
        self.wall.set_playing(playing);
    }

    pub fn is_playing(&self) -> bool {
        self.wall.is_playing()
    }

    pub fn set_rate(&self, rate: f64) {
        self.wall.set_rate(rate);
    }

    pub fn set_position_us(&self, us: i64) {
        self.wall.set_position_us(us);
    }

    pub fn set_end_us(&self, end: Option<i64>) {
        self.wall.set_end_us(end);
    }
}

impl PresentationClock for MediaClock {
    fn now_us(&self) -> Option<i64> {
        Some(self.position_us())
    }

    fn rate(&self) -> f64 {
        PresentationClock::rate(&self.wall)
    }
}

/// An output of no device: takes the feed's samples at real time on a thread of its own (the headless platform,
/// a machine with no sound output), so the clock runs as it would with a device.
pub struct NullDevice {
    format: SoundFormat,
    feed: Arc<SoundFeed>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl NullDevice {
    pub fn new(format: SoundFormat, feed: Arc<SoundFeed>) -> NullDevice {
        NullDevice { format, feed, stop: Arc::new(AtomicBool::new(false)), thread: None }
    }
}

impl SoundDevice for NullDevice {
    fn set_running(&mut self, running: bool) {
        self.feed.set_running(running);
        if running && self.thread.is_none() && !cfg!(target_family = "wasm") {
            self.stop.store(false, Ordering::Relaxed);
            let (feed, stop, format) = (Arc::clone(&self.feed), Arc::clone(&self.stop), self.format);
            self.thread = std::thread::Builder::new()
                .name("kompoz-sound-null".into())
                .spawn(move || {
                    let step = 10u64;
                    let frames = (format.rate as usize * step as usize / 1000).max(1);
                    let mut buf = vec![0f32; frames * format.channels.max(1)];
                    let start = kompoz_runtime::clock::Instant::now();
                    let mut n = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        feed.pull(&mut buf);
                        n += 1;
                        let due = std::time::Duration::from_millis(n * step);
                        if let Some(wait) = due.checked_sub(start.elapsed()) {
                            std::thread::sleep(wait);
                        }
                    }
                })
                .ok();
        } else if !running && let Some(t) = self.thread.take() {
            self.stop.store(true, Ordering::Relaxed);
            let _ = t.join();
        }
    }

    fn latency_us(&self) -> i64 {
        0
    }

    fn format(&self) -> SoundFormat {
        self.format
    }

    fn service(&mut self) {
        // (the web, headless: no thread; nothing pulls, the samples are dropped as time passes)
        #[cfg(target_family = "wasm")]
        {
            let _ = &self.feed;
        }
    }
}

impl Drop for NullDevice {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Surround sound mixed into two channels (WAVE order in), for a device of two.
pub fn mix_to_stereo(samples: &[f32], channels: usize, out: &mut Vec<f32>) {
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    if channels == 1 {
        out.extend(samples.iter().flat_map(|&s| [s, s]));
        return;
    }
    let gains: &[(f32, f32)] = match channels {
        2 => &[(1.0, 0.0), (0.0, 1.0)],
        3 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF)],
        4 => &[(1.0, 0.0), (0.0, 1.0), (HALF, 0.0), (0.0, HALF)],
        5 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (HALF, 0.0), (0.0, HALF)],
        6 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF)],
        7 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF), (0.5, 0.5)],
        _ => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF), (HALF, 0.0), (0.0, HALF)],
    };
    let whole: f32 = gains.iter().map(|g| g.0).sum();
    for frame in samples.chunks_exact(channels.max(1)) {
        let (l, r) = frame.iter().zip(gains).fold((0.0, 0.0), |(l, r), (s, g)| (l + s * g.0, r + s * g.1));
        out.extend([l / whole, r / whole]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_is_the_frame_heard() {
        let feed = SoundFeed::new(SoundFormat { rate: 1000, channels: 1 }, 1000);
        feed.flush(5_000_000);
        assert_eq!(feed.now_us(), Some(5_000_000));
        // (100 frames at 2x: each 2 ms of media)
        assert_eq!(feed.write(&[0.5; 100], 5_000_000, 2000.0), 100);
        let mut out = [0f32; 40];
        assert_eq!(feed.pull(&mut out), 40);
        // (not running: no time moves between pulls)
        assert_eq!(feed.now_us(), Some(5_080_000));
        feed.set_latency_us(10_000);
        assert_eq!(feed.now_us(), Some(5_060_000));
        assert_eq!(feed.pull(&mut [0f32; 100]), 60);
        // (an underrun holds the end written)
        feed.set_latency_us(0);
        assert_eq!(feed.now_us(), Some(5_200_000));
        feed.finish();
        // (ended once the last frames taken have played: 60 ms)
        assert!(!feed.ended());
        std::thread::sleep(std::time::Duration::from_millis(70));
        assert!(feed.ended());
        feed.flush(1000);
        assert_eq!(feed.now_us(), Some(1000));
        assert!(!feed.ended());
    }

    #[test]
    fn a_full_ring_takes_no_more_until_interrupted() {
        let feed = SoundFeed::new(SoundFormat { rate: 1000, channels: 2 }, 1000);
        feed.flush(0);
        assert_eq!(feed.write(&vec![0.0; 2 * 3000], 0, 1000.0), 1024);
        assert_eq!(feed.write(&[0.0; 2], 0, 1000.0), 0);
        let f = Arc::clone(&feed);
        let t = std::thread::spawn(move || f.wait_for_space(std::time::Duration::from_secs(10)));
        std::thread::sleep(std::time::Duration::from_millis(20));
        feed.interrupt();
        t.join().unwrap();
    }

    #[test]
    fn surround_is_mixed_into_two() {
        let mut out = Vec::new();
        mix_to_stereo(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 6, &mut out);
        assert!(out[0] > 0.0 && out[1] == 0.0);
        out.clear();
        mix_to_stereo(&[0.25], 1, &mut out);
        assert_eq!(out, [0.25, 0.25]);
    }
}
