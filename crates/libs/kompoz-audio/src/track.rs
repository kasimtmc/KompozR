//! Android's `AudioTrack` in streaming mode: PCM samples written from any thread into the track's buffer, which the
//! platform's output ([`crate::device`]) pulls at the device's pace. An underrun plays silence (the device keeps
//! running); a pause keeps what was written; a flush drops it; a stop plays what was written and stops.

use crate::device::{self, OutputConfig, OutputDevice, Render};
use crate::format::decode_bytes;
use crate::{AudioAttributes, AudioDeviceInfo, AudioFormat};
use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The device's period [`AudioTrack::min_buffer_size`] counts in: 10 ms.
const BURST_MS: usize = 10;
/// The bursts of the least buffer a streaming track works with.
const MIN_BURSTS: usize = 2;
/// The sample rate of a format that says none.
const DEFAULT_RATE: i32 = 48_000;

/// What [`AudioTrack::write`] takes (Android's `write` overloads): bytes of the track's encoding (`u8`), 16-bit
/// samples (`i16`), floats (`f32`).
pub trait AudioData: Copy + sealed::Sealed {
    /// `size` of `audio_data` from `offset` written to `track` (`write_mode`: `WRITE_BLOCKING` or
    /// `WRITE_NON_BLOCKING`); what was written, or an `ERROR_*`.
    #[doc(hidden)]
    fn write_to(track: &AudioTrack, audio_data: &[Self], offset: i32, size: i32, write_mode: i32) -> i32;
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for u8 {}
    impl Sealed for i16 {}
    impl Sealed for f32 {}
}

impl AudioData for u8 {
    fn write_to(track: &AudioTrack, audio_data: &[u8], offset: i32, size: i32, write_mode: i32) -> i32 {
        track.write_bytes(audio_data, offset, size, write_mode)
    }
}

impl AudioData for i16 {
    fn write_to(track: &AudioTrack, audio_data: &[i16], offset: i32, size: i32, write_mode: i32) -> i32 {
        track.write_shorts(audio_data, offset, size, write_mode)
    }
}

impl AudioData for f32 {
    fn write_to(track: &AudioTrack, audio_data: &[f32], offset: i32, size: i32, write_mode: i32) -> i32 {
        track.write_floats(audio_data, offset, size, write_mode)
    }
}

/// Why an [`AudioTrack`] couldn't be made (Android's `build()` throws `UnsupportedOperationException` then).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioTrackError {
    /// A setting the track can't take (its format, buffer size, transfer mode), and why.
    UnsupportedOperation(String),
    /// No sound output could be opened, and why (no sound server, no device).
    NoOutput(String),
}

impl fmt::Display for AudioTrackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioTrackError::UnsupportedOperation(why) => write!(f, "unsupported: {why}"),
            AudioTrackError::NoOutput(why) => write!(f, "no sound output: {why}"),
        }
    }
}

impl std::error::Error for AudioTrackError {}

/// Where a frame was presented, and when (Android's `AudioTimestamp`, filled by
/// [`AudioTrack::get_timestamp`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioTimestamp {
    /// The frame heard, counted as the playback head is.
    pub frame_position: i64,
    /// When it was heard, in the monotonic clock's nanoseconds (Kotlin's `System.nanoTime()`).
    pub nano_time: i64,
}

/// What the device's render and the writers share.
struct Shared {
    ring: Mutex<Ring>,
    /// Woken as frames are taken (room for a blocked write), and by a flush, a stop or the release.
    space: Condvar,
    /// The gain (f32 bits).
    volume: AtomicU32,
    underruns: AtomicI32,
    /// The output's channels (set as it opens, before it runs).
    device_channels: AtomicUsize,
}

struct Ring {
    /// Interleaved, the track's channels.
    samples: VecDeque<f32>,
    channels: usize,
    /// The most frames held (the buffer size in frames).
    limit: usize,
    /// Frames presented since the track started, a flush or a stop (the playback head).
    taken: u64,
    /// Frames have been played since it last played: a dry buffer now is an underrun.
    started: bool,
    /// In an underrun (counted once until frames come again).
    starving: bool,
    /// Stopped while playing: playing out what was written, then stopped.
    stopping: bool,
    /// What was written has played out since the stop.
    drained: bool,
    released: bool,
    /// When the device last took frames, how many, and its latency then (µs).
    last_pull: Option<(i64, u64, i64)>,
    /// The render's buffers: the frames taken, mixed into the output's channels.
    scratch: Vec<f32>,
    mixed: Vec<f32>,
}

/// The render of a track's output: the ring's frames, mixed into the output's channels, at the track's volume;
/// silence for the rest.
fn render(shared: Arc<Shared>) -> Render {
    Box::new(move |out: &mut [f32], latency_us: i64| {
        let Ok(mut guard) = shared.ring.try_lock() else {
            out.fill(0.0);
            return 0;
        };
        let r = &mut *guard;
        let to = shared.device_channels.load(Ordering::Relaxed).max(1);
        let from = r.channels;
        let want = out.len() / to;
        let frames = want.min(r.samples.len() / from);
        r.scratch.clear();
        r.scratch.extend(r.samples.drain(..frames * from));
        let volume = f32::from_bits(shared.volume.load(Ordering::Relaxed));
        if from == to {
            for (o, s) in out.iter_mut().zip(&r.scratch) {
                *o = s * volume;
            }
        } else {
            device::mix_channels(&r.scratch, from, to, &mut r.mixed);
            for (o, s) in out.iter_mut().zip(&r.mixed) {
                *o = s * volume;
            }
        }
        out[frames * to..].fill(0.0);
        r.taken += frames as u64;
        if frames > 0 {
            r.started = true;
        }
        if frames < want {
            if r.started && !r.starving && !r.stopping {
                shared.underruns.fetch_add(1, Ordering::Relaxed);
            }
            r.starving = r.started;
            if r.stopping {
                r.drained = true;
            }
        } else {
            r.starving = false;
        }
        r.last_pull = Some((kompoz_runtime::clock::monotonic_nanos(), frames as u64, latency_us));
        drop(guard);
        if frames > 0 {
            shared.space.notify_all();
        }
        frames
    })
}

/// What the track's controls hold.
struct Control {
    device: Option<Box<dyn OutputDevice>>,
    play_state: i32,
    state: i32,
}

/// What a write keeps between writes: a frame's bytes not yet whole, the samples being converted.
#[derive(Default)]
struct Writer {
    carry: Vec<u8>,
    samples: Vec<f32>,
}

/// (stage 21) The device the app chose, and what follows its coming back.
#[derive(Default)]
struct Preferred {
    device: Option<AudioDeviceInfo>,
    /// Told the outputs' changes while a device is chosen: a change sets `reroute`.
    listener: Option<crate::AudioDevicesListener>,
}

struct Inner {
    format: AudioFormat,
    channels: usize,
    attributes: AudioAttributes,
    performance_mode: i32,
    stream_name: String,
    capacity: usize,
    shared: Arc<Shared>,
    control: Mutex<Control>,
    writer: Mutex<Writer>,
    preferred: Mutex<Preferred>,
    /// (stage 21) The output is to be opened again where it plays next (another device chosen; the chosen one came
    /// back, or the default changed while the chosen one is away).
    reroute: Arc<AtomicBool>,
}

impl Inner {
    fn config(&self) -> OutputConfig {
        let mut config = OutputConfig::new(self.format.sample_rate() as u32, self.channels.min(2));
        config.name = self.stream_name.clone();
        config.usage = self.attributes.usage();
        config.content_type = self.attributes.content_type();
        config.performance_mode = self.performance_mode;
        config.device = lock(&self.preferred).device.as_ref().map(AudioDeviceInfo::output_address);
        config.encoding = self.format.encoding();
        config
    }

    /// (stage 21) The device an output opened now plays to: the chosen one where it is there (or the platform lists
    /// none), else the default.
    fn wanted_device(&self) -> Option<String> {
        let address = lock(&self.preferred).device.as_ref().map(AudioDeviceInfo::output_address)?;
        match crate::audio_devices_backend() {
            Some(b) if !b.output_devices().iter().any(|d| d.output_address() == address) => None,
            _ => Some(address),
        }
    }

    /// An output for the track, pulling from its ring.
    fn open_device(&self) -> Result<Box<dyn OutputDevice>, String> {
        let device = device::open_output(&self.config(), render(Arc::clone(&self.shared)))?;
        self.shared.device_channels.store(device.format().channels.max(1), Ordering::Relaxed);
        Ok(device)
    }

    /// The control's device, opened again where it went (the default output changed); whether there is one.
    fn ensure_device(&self, c: &mut Control) -> bool {
        if let Some(d) = c.device.as_ref()
            && !d.lost()
            && (!self.reroute.swap(false, Ordering::Relaxed) || d.format().device == self.wanted_device())
        {
            return true;
        }
        // (closed before the next opens: an exclusive device is free again)
        c.device = None;
        match self.open_device() {
            Ok(mut device) => {
                if c.play_state == AudioTrack::PLAYSTATE_PLAYING {
                    device.set_running(true);
                }
                c.device = Some(device);
                true
            }
            Err(e) => {
                kompoz_platform_sys::system::log(&format!("kompoz: audio: the track's output went: {e}"));
                false
            }
        }
    }

    /// A stopped track whose buffer played out: its output stops pulling.
    fn settle(&self, c: &mut Control) {
        let drained = {
            let mut r = lock(&self.shared.ring);
            let d = r.stopping && r.drained;
            if d {
                r.stopping = false;
                r.drained = false;
            }
            d
        };
        if drained && let Some(device) = c.device.as_mut() {
            device.set_running(false);
        }
    }

    fn release(&self) {
        let device = {
            let mut c = lock(&self.control);
            c.state = AudioTrack::STATE_UNINITIALIZED;
            c.play_state = AudioTrack::PLAYSTATE_STOPPED;
            c.device.take()
        };
        // (closed outside the lock: a closing device waits for a render in progress)
        drop(device);
        let mut r = lock(&self.shared.ring);
        r.released = true;
        r.samples.clear();
        drop(r);
        self.shared.space.notify_all();
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.release();
    }
}

/// PCM sound played as it is written (Android's `android.media.AudioTrack`, its streaming mode): made by
/// [`AudioTrackBuilder`], written to from any thread ([`write`](Self::write) and its kinds), played, paused,
/// flushed, stopped and released. A handle: its clones are the same track; the last one dropped releases it.
#[derive(Clone)]
pub struct AudioTrack {
    inner: Arc<Inner>,
}

impl fmt::Debug for AudioTrack {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioTrack")
            .field("format", &self.inner.format)
            .field("buffer_frames", &self.buffer_size_in_frames())
            .field("play_state", &self.play_state())
            .finish()
    }
}

impl AudioTrack {
    /// The data is written once and played from there (not supported: a builder of it fails).
    pub const MODE_STATIC: i32 = 0;
    /// The data is written as it plays.
    pub const MODE_STREAM: i32 = 1;

    /// A write waits until all of it is in the buffer.
    pub const WRITE_BLOCKING: i32 = 0;
    /// A write takes what fits now.
    pub const WRITE_NON_BLOCKING: i32 = 1;

    pub const PLAYSTATE_STOPPED: i32 = 1;
    pub const PLAYSTATE_PAUSED: i32 = 2;
    pub const PLAYSTATE_PLAYING: i32 = 3;

    /// Released.
    pub const STATE_UNINITIALIZED: i32 = 0;
    /// Ready.
    pub const STATE_INITIALIZED: i32 = 1;
    /// A static track waiting for its data (never: no static tracks).
    pub const STATE_NO_STATIC_DATA: i32 = 2;

    pub const SUCCESS: i32 = 0;
    pub const ERROR: i32 = -1;
    pub const ERROR_BAD_VALUE: i32 = -2;
    pub const ERROR_INVALID_OPERATION: i32 = -3;
    /// The output went and no other could be opened.
    pub const ERROR_DEAD_OBJECT: i32 = -6;

    /// The device's usual buffering.
    pub const PERFORMANCE_MODE_NONE: i32 = 0;
    /// The least delay (smaller device buffers).
    pub const PERFORMANCE_MODE_LOW_LATENCY: i32 = 1;
    /// Larger device buffers, fewer wake-ups.
    pub const PERFORMANCE_MODE_POWER_SAVING: i32 = 2;

    /// The least buffer, in bytes, a streaming track of this format works with (two of the device's 10 ms periods);
    /// [`ERROR_BAD_VALUE`](Self::ERROR_BAD_VALUE) for a format it can't play. `channel_config` is a
    /// `CHANNEL_OUT_*` mask.
    pub fn get_min_buffer_size(sample_rate_in_hz: i32, channel_config: i32, audio_format: i32) -> i32 {
        let channels = AudioFormat::channel_count_of_mask(channel_config);
        let Some(bytes) = AudioFormat::bytes_per_sample(audio_format) else { return AudioTrack::ERROR_BAD_VALUE };
        if !(AudioFormat::SAMPLE_RATE_HZ_MIN..=AudioFormat::SAMPLE_RATE_HZ_MAX).contains(&sample_rate_in_hz)
            || !(1..=8).contains(&channels)
        {
            return AudioTrack::ERROR_BAD_VALUE;
        }
        let burst = (sample_rate_in_hz as usize * BURST_MS).div_ceil(1000);
        (burst * MIN_BURSTS) as i32 * channels * bytes
    }

    fn ring(&self) -> MutexGuard<'_, Ring> {
        lock(&self.inner.shared.ring)
    }

    /// Starts playing what is written (and what will be). Nothing once released.
    pub fn play(&self) {
        let mut c = lock(&self.inner.control);
        if c.state != AudioTrack::STATE_INITIALIZED {
            return;
        }
        {
            let mut r = self.ring();
            if c.play_state == AudioTrack::PLAYSTATE_STOPPED {
                // (from a stop: the head starts again at 0)
                if !r.stopping {
                    r.taken = 0;
                }
                r.started = false;
                r.starving = false;
            }
            r.stopping = false;
            r.drained = false;
        }
        c.play_state = AudioTrack::PLAYSTATE_PLAYING;
        if self.inner.ensure_device(&mut c)
            && let Some(device) = c.device.as_mut()
        {
            device.set_running(true);
            device.service();
        }
    }

    /// Stops playing, keeping what is written (played again from there by [`play`](Self::play)).
    pub fn pause(&self) {
        let mut c = lock(&self.inner.control);
        if c.state != AudioTrack::STATE_INITIALIZED || c.play_state == AudioTrack::PLAYSTATE_STOPPED {
            return;
        }
        c.play_state = AudioTrack::PLAYSTATE_PAUSED;
        if let Some(device) = c.device.as_mut() {
            device.set_running(false);
        }
    }

    /// Stops: what was written plays out first (a playing track), or is dropped (a paused one). For a stop at once,
    /// [`pause`](Self::pause) then [`flush`](Self::flush).
    pub fn stop(&self) {
        let mut c = lock(&self.inner.control);
        if c.state != AudioTrack::STATE_INITIALIZED {
            return;
        }
        let was = std::mem::replace(&mut c.play_state, AudioTrack::PLAYSTATE_STOPPED);
        let mut r = self.ring();
        if was == AudioTrack::PLAYSTATE_PLAYING && !r.samples.is_empty() {
            r.stopping = true;
            r.drained = false;
            return;
        }
        r.samples.clear();
        r.taken = 0;
        r.stopping = false;
        drop(r);
        if let Some(device) = c.device.as_mut() {
            device.set_running(false);
            device.flush();
        }
        self.inner.shared.space.notify_all();
    }

    /// Drops what was written and not played (a paused or stopped track's; nothing while playing). The playback
    /// head starts again at 0.
    pub fn flush(&self) {
        let mut c = lock(&self.inner.control);
        if c.state != AudioTrack::STATE_INITIALIZED || c.play_state == AudioTrack::PLAYSTATE_PLAYING {
            return;
        }
        {
            let mut r = self.ring();
            r.samples.clear();
            r.taken = 0;
            r.started = false;
            r.starving = false;
            r.stopping = false;
            r.drained = false;
        }
        // (a frame's bytes kept from the last write dropped too, unless a write is waiting: it takes them)
        if let Ok(mut writer) = self.inner.writer.try_lock() {
            writer.carry.clear();
        }
        if let Some(device) = c.device.as_mut() {
            device.flush();
        }
        self.inner.shared.space.notify_all();
    }

    /// Closes the track's output: it plays nothing more, its writes fail
    /// ([`ERROR_INVALID_OPERATION`](Self::ERROR_INVALID_OPERATION)), a write waiting returns. (Its last handle
    /// dropped does the same.)
    pub fn release(&self) {
        self.inner.release();
    }

    /// Writes samples, waiting until all of them are in the buffer: bytes (`u8`) of the track's encoding
    /// (little-endian), 16-bit samples (`i16`: a [`ENCODING_PCM_16BIT`](AudioFormat::ENCODING_PCM_16BIT) track's) or
    /// floats from -1 to 1 (`f32`: a [`ENCODING_PCM_FLOAT`](AudioFormat::ENCODING_PCM_FLOAT) track's), as Android's
    /// overloads of a `ByteArray`, a `ShortArray` and a `FloatArray`; `offset` and `size` count them. What was
    /// written (in the same unit), or an `ERROR_*`
    /// ([`ERROR_INVALID_OPERATION`](Self::ERROR_INVALID_OPERATION) for samples of another encoding than the track's).
    ///
    /// Kotlin: `write(audioData: ByteArray, offsetInBytes: Int, sizeInBytes: Int): Int`
    pub fn write<T: AudioData>(&self, audio_data: &[T], offset: i32, size: i32) -> i32 {
        T::write_to(self, audio_data, offset, size, AudioTrack::WRITE_BLOCKING)
    }

    /// Writes samples as [`write`](Self::write): all of them, waiting for room
    /// ([`WRITE_BLOCKING`](Self::WRITE_BLOCKING)), or what fits now
    /// ([`WRITE_NON_BLOCKING`](Self::WRITE_NON_BLOCKING)); what was written, or an `ERROR_*`.
    ///
    /// Kotlin: `write(audioData: ByteArray, offsetInBytes: Int, sizeInBytes: Int, writeMode: Int): Int`
    pub fn write_with_mode<T: AudioData>(&self, audio_data: &[T], offset: i32, size: i32, write_mode: i32) -> i32 {
        T::write_to(self, audio_data, offset, size, write_mode)
    }

    /// Bytes of the track's encoding into the buffer.
    fn write_bytes(&self, audio_data: &[u8], offset_in_bytes: i32, size_in_bytes: i32, write_mode: i32) -> i32 {
        let Some(data) = slice(audio_data, offset_in_bytes, size_in_bytes) else { return AudioTrack::ERROR_BAD_VALUE };
        let Some(blocking) = blocking(write_mode) else { return AudioTrack::ERROR_BAD_VALUE };
        let encoding = self.inner.format.encoding();
        let frame = self.inner.format.frame_size_in_bytes() as usize;
        let mut writer = lock(&self.inner.writer);
        let w = &mut *writer;
        // (a frame's bytes not whole yet kept for the next write: taken, as a device takes bytes)
        let carried = w.carry.len();
        w.carry.extend_from_slice(data);
        let whole = w.carry.len() / frame * frame;
        w.samples.clear();
        decode_bytes(&w.carry[..whole], encoding, &mut w.samples);
        let frames = whole / frame;
        let written = match self.push(&w.samples, blocking) {
            Ok(n) => n,
            Err(e) => {
                w.carry.truncate(carried);
                return e;
            }
        };
        if written == frames {
            w.carry.drain(..whole);
            data.len() as i32
        } else {
            // (what didn't fit: its bytes not taken)
            let taken_bytes = (written * frame).saturating_sub(carried);
            w.carry.drain(..written * frame);
            let left = w.carry.len().saturating_sub(data.len() - taken_bytes);
            w.carry.truncate(left);
            taken_bytes as i32
        }
    }

    /// 16-bit samples (a 16-bit track's) into the buffer.
    fn write_shorts(&self, audio_data: &[i16], offset_in_shorts: i32, size_in_shorts: i32, write_mode: i32) -> i32 {
        if self.inner.format.encoding() != AudioFormat::ENCODING_PCM_16BIT {
            return AudioTrack::ERROR_INVALID_OPERATION;
        }
        let Some(data) = slice(audio_data, offset_in_shorts, size_in_shorts) else {
            return AudioTrack::ERROR_BAD_VALUE;
        };
        self.write_samples(data.iter().map(|&s| f32::from(s) / 32768.0), data.len(), write_mode)
    }

    /// Float samples (a float track's) into the buffer.
    fn write_floats(&self, audio_data: &[f32], offset_in_floats: i32, size_in_floats: i32, write_mode: i32) -> i32 {
        if self.inner.format.encoding() != AudioFormat::ENCODING_PCM_FLOAT {
            return AudioTrack::ERROR_INVALID_OPERATION;
        }
        let Some(data) = slice(audio_data, offset_in_floats, size_in_floats) else {
            return AudioTrack::ERROR_BAD_VALUE;
        };
        self.write_samples(data.iter().map(|&s| s.clamp(-1.0, 1.0)), data.len(), write_mode)
    }

    /// Samples (whole frames of them; a partial frame isn't taken) into the buffer.
    fn write_samples(&self, samples: impl Iterator<Item = f32>, count: usize, write_mode: i32) -> i32 {
        let Some(blocking) = blocking(write_mode) else { return AudioTrack::ERROR_BAD_VALUE };
        let c = self.inner.channels;
        let mut writer = lock(&self.inner.writer);
        writer.samples.clear();
        writer.samples.extend(samples.take(count / c * c));
        match self.push(&writer.samples, blocking) {
            Ok(frames) => (frames * c) as i32,
            Err(e) => e,
        }
    }

    /// Interleaved frames into the ring: all of them (waiting for room) or what fits; the frames taken, or an
    /// `ERROR_*`.
    fn push(&self, samples: &[f32], blocking: bool) -> Result<usize, i32> {
        {
            let mut c = lock(&self.inner.control);
            if c.state != AudioTrack::STATE_INITIALIZED {
                return Err(AudioTrack::ERROR_INVALID_OPERATION);
            }
            self.inner.settle(&mut c);
            let reopen = c.device.as_ref().is_some_and(|d| d.lost()) || self.inner.reroute.load(Ordering::Relaxed);
            if reopen && !self.inner.ensure_device(&mut c) {
                return Err(AudioTrack::ERROR_DEAD_OBJECT);
            }
        }
        let ch = self.inner.channels;
        let frames = samples.len() / ch;
        let mut done = 0;
        let mut r = self.ring();
        loop {
            if r.released {
                return if done > 0 { Ok(done) } else { Err(AudioTrack::ERROR_INVALID_OPERATION) };
            }
            let room = r.limit.saturating_sub(r.samples.len() / ch);
            let n = room.min(frames - done);
            r.samples.extend(&samples[done * ch..(done + n) * ch]);
            done += n;
            if n > 0 {
                // (frames again: an underrun over)
                r.starving = false;
                if r.stopping {
                    r.drained = false;
                }
            }
            if done == frames || !blocking {
                break;
            }
            // (the web's output is pulled as it is serviced: the module has no threads, and nothing would make room)
            if cfg!(target_family = "wasm") {
                break;
            }
            r = self.inner.shared.space.wait_timeout(r, Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
        }
        drop(r);
        // (the web's output schedules what is written now)
        if let Some(device) = lock(&self.inner.control).device.as_mut() {
            device.service();
        }
        Ok(done)
    }

    /// Frames presented since the track started, a flush or a stop (as Android's: a 32-bit count that wraps).
    pub fn playback_head_position(&self) -> i32 {
        self.ring().taken as u32 as i32
    }

    /// How many times the buffer ran dry while playing (each time silence played until frames came again).
    pub fn underrun_count(&self) -> i32 {
        self.inner.shared.underruns.load(Ordering::Relaxed)
    }

    /// The frame being heard now and when (from the device's latency); false before anything played.
    pub fn get_timestamp(&self, timestamp: &mut AudioTimestamp) -> bool {
        let r = self.ring();
        let Some((at, frames, latency_us)) = r.last_pull else { return false };
        let rate = i64::from(self.inner.format.sample_rate());
        let now = kompoz_runtime::clock::monotonic_nanos();
        // (the frames taken less those in the device, moved on by the time since the last pull, no further than it)
        let moved = ((now - at) * rate / 1_000_000_000).min(frames as i64);
        let heard = r.taken as i64 - frames as i64 + moved - latency_us * rate / 1_000_000;
        *timestamp = AudioTimestamp { frame_position: heard.max(0), nano_time: now };
        true
    }

    /// The buffer's size in frames (at most its capacity).
    pub fn buffer_size_in_frames(&self) -> i32 {
        self.ring().limit as i32
    }

    /// The buffer's capacity in frames (the builder's size).
    pub fn buffer_capacity_in_frames(&self) -> i32 {
        self.inner.capacity as i32
    }

    /// Sets how much of the buffer is used, in frames (less: less delay, sooner an underrun), at most its capacity
    /// and at least two of the device's 10 ms periods; the size now, or an `ERROR_*`.
    pub fn set_buffer_size_in_frames(&self, buffer_size_in_frames: i32) -> i32 {
        if lock(&self.inner.control).state != AudioTrack::STATE_INITIALIZED {
            return AudioTrack::ERROR_INVALID_OPERATION;
        }
        if buffer_size_in_frames < 0 {
            return AudioTrack::ERROR_BAD_VALUE;
        }
        let least = (self.inner.format.sample_rate() as usize * BURST_MS).div_ceil(1000) * MIN_BURSTS;
        let size = (buffer_size_in_frames as usize).clamp(least.min(self.inner.capacity), self.inner.capacity);
        self.ring().limit = size;
        self.inner.shared.space.notify_all();
        size as i32
    }

    /// The gain the samples are played at, 0 to 1; [`SUCCESS`](Self::SUCCESS).
    pub fn set_volume(&self, gain: f32) -> i32 {
        let gain = if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0) };
        self.inner.shared.volume.store(gain.to_bits(), Ordering::Relaxed);
        AudioTrack::SUCCESS
    }

    /// `PLAYSTATE_*`.
    pub fn play_state(&self) -> i32 {
        let mut c = lock(&self.inner.control);
        self.inner.settle(&mut c);
        c.play_state
    }

    /// `STATE_*`: initialized until released.
    pub fn state(&self) -> i32 {
        lock(&self.inner.control).state
    }

    /// The format it plays (the device's rate where its format said none).
    pub fn format(&self) -> AudioFormat {
        self.inner.format
    }

    pub fn sample_rate(&self) -> i32 {
        self.inner.format.sample_rate()
    }

    pub fn channel_count(&self) -> i32 {
        self.inner.channels as i32
    }

    /// The encoding (`AudioFormat.ENCODING_*`).
    pub fn audio_format(&self) -> i32 {
        self.inner.format.encoding()
    }

    /// The channel mask (`AudioFormat.CHANNEL_OUT_*`).
    pub fn channel_configuration(&self) -> i32 {
        self.inner.format.channel_mask()
    }

    /// The attributes it was built with.
    pub fn audio_attributes(&self) -> AudioAttributes {
        self.inner.attributes
    }

    /// `PERFORMANCE_MODE_*`.
    pub fn performance_mode(&self) -> i32 {
        self.inner.performance_mode
    }

    /// The stream's name on the desktop (empty: the app's).
    pub fn stream_name(&self) -> String {
        self.inner.stream_name.clone()
    }

    /// (stage 21) Plays to `device_info` from now on (Android's `setPreferredDevice`; none: the system's default
    /// again): the output opened on it at once. While it isn't there (unplugged) the track plays to the default
    /// output, and goes back to it as it comes back. False for a device that isn't an output.
    pub fn set_preferred_device(&self, device_info: Option<AudioDeviceInfo>) -> bool {
        if device_info.as_ref().is_some_and(|d| !d.is_sink()) {
            return false;
        }
        {
            let mut p = lock(&self.inner.preferred);
            p.listener = device_info.as_ref().map(|_| {
                let reroute = Arc::clone(&self.inner.reroute);
                crate::listen_audio_devices(move |changes| {
                    if !changes.added.is_empty() || !changes.removed.is_empty() || changes.default_changed.is_some() {
                        reroute.store(true, Ordering::Relaxed);
                    }
                })
            });
            p.device = device_info;
        }
        self.inner.reroute.store(true, Ordering::Relaxed);
        let mut c = lock(&self.inner.control);
        if c.state == AudioTrack::STATE_INITIALIZED {
            self.inner.ensure_device(&mut c);
        }
        true
    }

    /// (stage 21) The device chosen ([`set_preferred_device`](Self::set_preferred_device)); none: the default.
    pub fn preferred_device(&self) -> Option<AudioDeviceInfo> {
        lock(&self.inner.preferred).device.clone()
    }

    /// (stage 21) The device it plays to now (Android's `getRoutedDevice`): the chosen one where it opened there,
    /// else the system's default output; none where the platform lists no devices.
    pub fn routed_device(&self) -> Option<AudioDeviceInfo> {
        let opened = lock(&self.inner.control).device.as_ref().map(|d| d.format().device);
        let manager = crate::AudioManager::default();
        let devices = manager.get_devices(crate::AudioManager::GET_DEVICES_OUTPUTS);
        match opened.flatten() {
            Some(address) => devices.into_iter().find(|d| d.output_address() == address),
            None => devices.into_iter().find(AudioDeviceInfo::is_default),
        }
    }

    /// (stage 21) How its output plays (the rate the device runs at, what it is given, exclusive, bit-perfect):
    /// what a player shows as "bit-perfect, 96 kHz / 24-bit"; none while it has no output.
    pub fn output_format(&self) -> Option<crate::device::OutputFormat> {
        lock(&self.inner.control).device.as_ref().map(|d| d.format())
    }
}

/// `data[offset..offset + size]`, none where that isn't in it.
fn slice<T>(data: &[T], offset: i32, size: i32) -> Option<&[T]> {
    let (offset, size) = (usize::try_from(offset).ok()?, usize::try_from(size).ok()?);
    data.get(offset..offset.checked_add(size)?)
}

fn blocking(write_mode: i32) -> Option<bool> {
    match write_mode {
        AudioTrack::WRITE_BLOCKING => Some(true),
        AudioTrack::WRITE_NON_BLOCKING => Some(false),
        _ => None,
    }
}

/// Builds an [`AudioTrack`] (Android's `AudioTrack.Builder`).
///
/// Kotlin: `AudioTrack.Builder`
#[derive(Clone, Debug, Default)]
pub struct AudioTrackBuilder {
    attributes: Option<AudioAttributes>,
    format: Option<AudioFormat>,
    buffer_size_in_bytes: Option<i32>,
    transfer_mode: Option<i32>,
    performance_mode: i32,
    stream_name: String,
}

/// A builder of nothing set (Kotlin's `AudioTrack.Builder()`): media's attributes, 16-bit stereo at the device's
/// rate, the least buffer, streaming.
///
/// Kotlin: `AudioTrack.Builder()`
pub fn AudioTrackBuilder() -> AudioTrackBuilder {
    AudioTrackBuilder::default()
}

impl AudioTrackBuilder {
    pub fn new() -> AudioTrackBuilder {
        AudioTrackBuilder::default()
    }

    /// What the sound is (its role on the desktop, its usage on Android).
    pub fn set_audio_attributes(mut self, attributes: AudioAttributes) -> AudioTrackBuilder {
        self.attributes = Some(attributes);
        self
    }

    /// The samples' encoding, rate and channels.
    pub fn set_audio_format(mut self, format: AudioFormat) -> AudioTrackBuilder {
        self.format = Some(format);
        self
    }

    /// The buffer's size in bytes (whole frames): how much can be written ahead of what plays.
    pub fn set_buffer_size_in_bytes(mut self, buffer_size_in_bytes: i32) -> AudioTrackBuilder {
        self.buffer_size_in_bytes = Some(buffer_size_in_bytes);
        self
    }

    /// `AudioTrack.MODE_STREAM` (`MODE_STATIC` isn't supported: [`build`](Self::build) fails).
    pub fn set_transfer_mode(mut self, mode: i32) -> AudioTrackBuilder {
        self.transfer_mode = Some(mode);
        self
    }

    /// `AudioTrack.PERFORMANCE_MODE_*`: how much the device buffers.
    pub fn set_performance_mode(mut self, performance_mode: i32) -> AudioTrackBuilder {
        self.performance_mode = performance_mode;
        self
    }

    /// (KompozR's) The stream's name on the desktop: PulseAudio's and PipeWire's `media.name`, Windows' session's
    /// display name (none: the app's name). Android and the web show none.
    pub fn set_stream_name(mut self, name: &str) -> AudioTrackBuilder {
        self.stream_name = name.to_string();
        self
    }

    /// The track, its output opened (stopped, nothing written), as Android's: what can't be throws an
    /// UnsupportedOperationException (here panics; [`try_build`](Self::try_build) gives it as an error).
    ///
    /// Kotlin: `build(): AudioTrack`
    pub fn build(self) -> AudioTrack {
        self.try_build()
            .unwrap_or_else(|e| kompoz_runtime::kt::panic_kt("UnsupportedOperationException", &e.to_string()))
    }

    /// The track, its output opened (stopped, nothing written); why it can't be.
    pub fn try_build(self) -> Result<AudioTrack, AudioTrackError> {
        let unsupported = |why: String| Err(AudioTrackError::UnsupportedOperation(why));
        let mode = self.transfer_mode.unwrap_or(AudioTrack::MODE_STREAM);
        if mode != AudioTrack::MODE_STREAM {
            return unsupported(format!("transfer mode {mode}: only MODE_STREAM is supported"));
        }
        let given = self.format.unwrap_or_default();
        let encoding = match given.encoding() {
            AudioFormat::ENCODING_INVALID | AudioFormat::ENCODING_DEFAULT => AudioFormat::ENCODING_PCM_16BIT,
            e if AudioFormat::is_encoding_linear_pcm(e) => e,
            e => return unsupported(format!("encoding {e}: linear PCM only")),
        };
        let rate = match given.sample_rate() {
            AudioFormat::SAMPLE_RATE_UNSPECIFIED => DEFAULT_RATE,
            r if (AudioFormat::SAMPLE_RATE_HZ_MIN..=AudioFormat::SAMPLE_RATE_HZ_MAX).contains(&r) => r,
            r => return unsupported(format!("sample rate {r} Hz")),
        };
        let mut builder = crate::AudioFormatBuilder::new().set_encoding(encoding).set_sample_rate(rate);
        builder = match (given.channel_mask(), given.channel_index_mask()) {
            (AudioFormat::CHANNEL_INVALID, 0) | (AudioFormat::CHANNEL_OUT_DEFAULT, _) => {
                builder.set_channel_mask(AudioFormat::CHANNEL_OUT_STEREO)
            }
            (AudioFormat::CHANNEL_INVALID, index) => builder.set_channel_index_mask(index),
            (mask, _) => builder.set_channel_mask(mask),
        };
        let format = builder.build();
        let channels = format.channel_count();
        if !(1..=8).contains(&channels) {
            return unsupported(format!("{channels} channels: 1 to 8"));
        }
        let frame = format.frame_size_in_bytes();
        let bytes = match self.buffer_size_in_bytes {
            // (the least buffer: AudioTrack.getMinBufferSize's)
            None => frame * (MIN_BURSTS * (rate as usize * BURST_MS).div_ceil(1000)) as i32,
            Some(b) if b <= 0 || b % frame != 0 => {
                return unsupported(format!("a buffer of {b} bytes: whole frames of {frame} bytes"));
            }
            Some(b) => b,
        };
        let capacity = (bytes / frame) as usize;
        let attributes = self
            .attributes
            .unwrap_or_else(|| crate::AudioAttributesBuilder::new().set_usage(AudioAttributes::USAGE_MEDIA).build());
        let performance_mode = if attributes.flags() & AudioAttributes::FLAG_LOW_LATENCY != 0 {
            AudioTrack::PERFORMANCE_MODE_LOW_LATENCY
        } else {
            self.performance_mode
        };
        let channels = channels as usize;
        let inner = Arc::new(Inner {
            format,
            channels,
            attributes,
            performance_mode,
            stream_name: self.stream_name,
            capacity,
            shared: Arc::new(Shared {
                ring: Mutex::new(Ring {
                    samples: VecDeque::with_capacity(capacity * channels),
                    channels,
                    limit: capacity,
                    taken: 0,
                    started: false,
                    starving: false,
                    stopping: false,
                    drained: false,
                    released: false,
                    last_pull: None,
                    scratch: Vec::new(),
                    mixed: Vec::new(),
                }),
                space: Condvar::new(),
                volume: AtomicU32::new(1f32.to_bits()),
                underruns: AtomicI32::new(0),
                device_channels: AtomicUsize::new(channels.min(2)),
            }),
            control: Mutex::new(Control {
                device: None,
                play_state: AudioTrack::PLAYSTATE_STOPPED,
                state: AudioTrack::STATE_INITIALIZED,
            }),
            writer: Mutex::new(Writer::default()),
            preferred: Mutex::new(Preferred::default()),
            reroute: Arc::new(AtomicBool::new(false)),
        });
        let device = inner.open_device().map_err(AudioTrackError::NoOutput)?;
        lock(&inner.control).device = Some(device);
        Ok(AudioTrack { inner })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_buffer_is_two_periods_of_the_format() {
        // (48 kHz mono 16-bit: 2 × 480 frames × 2 bytes)
        assert_eq!(AudioTrack::get_min_buffer_size(48_000, AudioFormat::CHANNEL_OUT_MONO, 2), 1920);
        assert_eq!(AudioTrack::get_min_buffer_size(44_100, AudioFormat::CHANNEL_OUT_STEREO, 4), 2 * 441 * 2 * 4);
        assert_eq!(AudioTrack::get_min_buffer_size(8000, AudioFormat::CHANNEL_OUT_5POINT1, 3), 2 * 80 * 6);
        assert_eq!(
            AudioTrack::get_min_buffer_size(48_000, AudioFormat::CHANNEL_OUT_MONO, 0),
            AudioTrack::ERROR_BAD_VALUE
        );
        assert_eq!(
            AudioTrack::get_min_buffer_size(1000, AudioFormat::CHANNEL_OUT_MONO, 2),
            AudioTrack::ERROR_BAD_VALUE
        );
        assert_eq!(AudioTrack::get_min_buffer_size(48_000, 0, 2), AudioTrack::ERROR_BAD_VALUE);
    }

    #[test]
    fn slices_and_modes_are_checked() {
        assert_eq!(slice(&[1, 2, 3], 1, 2), Some(&[2, 3][..]));
        assert_eq!(slice(&[1, 2, 3], 2, 2), None);
        assert_eq!(slice(&[1, 2, 3], -1, 1), None);
        assert_eq!(slice(&[1, 2, 3], 0, -1), None);
        assert_eq!(blocking(5), None);
    }
}
