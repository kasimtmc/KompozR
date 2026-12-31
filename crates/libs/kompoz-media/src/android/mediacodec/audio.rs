//! The MediaCodec engine's sound: an AAudio stream (float samples, the media's rate and channels — AAudio converts
//! to the device's; surround sound given with its speakers named, or mixed into two channels here) pulling from a
//! ring the player thread fills, and the clock playback is synchronized to: which media time the frame being heard is
//! (AAudio's presentation timestamp, mapped back through the frames handed over: [`AudioTimeline`]).
//!
//! An FFI module: its `unsafe` is here, each block saying why it holds.

#![allow(unsafe_code)]

use super::ffi::*;
use crate::android::ndk_media::{AudioTimeline, UnheardAudio, mix_to_stereo};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// What the stream's callback and the player thread share.
struct Shared {
    ring: Mutex<Ring>,
    /// The output gain (f32 bits), applied as samples go out: a volume change heard at once.
    volume: AtomicU32,
    /// The device went (headphones unplugged, a route change): the stream must be opened again.
    disconnected: AtomicBool,
}

#[derive(Default)]
struct Ring {
    samples: VecDeque<f32>,
    /// What the queued samples are: (media µs of the first frame, frames, media µs per frame, (stage 21) the
    /// playlist's item, counted from the first joined: [`AudioOut::set_item`]), in order.
    pieces: VecDeque<(i64, i64, f64, u64)>,
    timeline: AudioTimeline,
    /// The media time the last frame handed out ended at (silence holds it).
    last_end_us: i64,
    /// The item the last frame handed out was of.
    last_item: u64,
}

/// An AAudio output stream.
pub struct AudioOut {
    stream: *mut AAudioStream,
    shared: Box<Shared>,
    pub rate: u32,
    pub channels: usize,
    /// The channels the stream itself has: `channels`, or 2 where they are mixed here.
    heard: usize,
    playing: bool,
    /// What of what was written hasn't been heard (from AAudio's counts and timestamps).
    unheard: Mutex<UnheardAudio>,
    /// (stage 21) The item what is pushed is of.
    item: u64,
    /// (stage 21) The output device the stream plays to (its `AudioDeviceInfo` id; 0: Android's media route).
    device: i32,
}

// SAFETY: the stream is driven by its player thread alone; the callback reaches only `shared` (synchronized).
unsafe impl Send for AudioOut {}

unsafe extern "C" fn error_callback(_: *mut AAudioStream, user: *mut c_void, _error: i32) {
    // SAFETY: as above.
    let shared = unsafe { &*(user as *const Shared) };
    shared.disconnected.store(true, Ordering::Relaxed);
}

impl AudioOut {
    /// A stream of `channels` × `rate` Hz (paused), none if AAudio can't open one.
    pub fn open(rate: u32, channels: usize, device: i32) -> Option<AudioOut> {
        let shared = Box::new(Shared {
            ring: Mutex::new(Ring { last_end_us: -1, ..Ring::default() }),
            volume: AtomicU32::new(1f32.to_bits()),
            disconnected: AtomicBool::new(false),
        });
        let mut out = AudioOut {
            stream: std::ptr::null_mut(),
            shared,
            rate,
            channels,
            heard: channels,
            playing: false,
            unheard: Mutex::new(UnheardAudio::default()),
            item: 0,
            device,
        };
        out.make_stream().then_some(out)
    }

    /// A stream with the sound's channels, else one of two it is mixed into.
    fn make_stream(&mut self) -> bool {
        // (a stream told only how many there are drops those the device hasn't: on a phone 5.1's centre, the voices)
        let opened = match self.channels {
            0..=2 => self.make_stream_of(self.channels, None),
            n => speakers(n).is_some_and(|m| self.make_stream_of(n, Some(m))) || self.make_stream_of(2, None),
        };
        self.shared.disconnected.store(!opened, Ordering::Relaxed);
        opened
    }

    fn make_stream_of(&mut self, channels: usize, speakers: Option<(SetChannelMask, u32)>) -> bool {
        if channels != self.heard {
            // (what is queued is laid out for the other stream)
            if let Ok(mut ring) = self.shared.ring.lock() {
                ring.samples.clear();
                ring.pieces.clear();
            }
            self.heard = channels;
        }
        let user = &*self.shared as *const Shared as *mut c_void;
        // SAFETY: a builder made, set, used and deleted here; the callbacks' user pointer outlives the stream.
        unsafe {
            let mut builder = std::ptr::null_mut();
            if AAudio_createStreamBuilder(&mut builder) != AAUDIO_OK {
                return false;
            }
            AAudioStreamBuilder_setSampleRate(builder, self.rate as i32);
            match speakers {
                Some((set, mask)) => set(builder, mask),
                None => AAudioStreamBuilder_setChannelCount(builder, channels as i32),
            }
            AAudioStreamBuilder_setFormat(builder, AAUDIO_FORMAT_PCM_FLOAT);
            AAudioStreamBuilder_setSharingMode(builder, AAUDIO_SHARING_MODE_SHARED);
            if self.device > 0 {
                AAudioStreamBuilder_setDeviceId(builder, self.device);
            }
            AAudioStreamBuilder_setPerformanceMode(builder, AAUDIO_PERFORMANCE_MODE_POWER_SAVING);
            AAudioStreamBuilder_setUsage(builder, AAUDIO_USAGE_MEDIA);
            AAudioStreamBuilder_setContentType(builder, AAUDIO_CONTENT_TYPE_MOVIE);
            AAudioStreamBuilder_setDataCallback(builder, callback_for(channels), user);
            AAudioStreamBuilder_setErrorCallback(builder, error_callback, user);
            let mut stream = std::ptr::null_mut();
            let opened = AAudioStreamBuilder_openStream(builder, &mut stream);
            AAudioStreamBuilder_delete(builder);
            if opened != AAUDIO_OK || stream.is_null() {
                return false;
            }
            self.stream = stream;
        }
        true
    }

    /// (stage 21) The stream sent to the device `id` (0: the media route): opened again there (the ring kept).
    pub fn set_device(&mut self, id: i32) {
        if id != self.device {
            self.device = id;
            self.shared.disconnected.store(true, Ordering::Relaxed);
            self.reopen_if_disconnected();
        }
    }

    /// Opens the stream again after its device went (the ring kept), playing again if it was.
    pub fn reopen_if_disconnected(&mut self) {
        if !self.shared.disconnected.load(Ordering::Relaxed) {
            return;
        }
        self.close_stream();
        if self.make_stream() && self.playing {
            // SAFETY: a live stream.
            unsafe { AAudioStream_requestStart(self.stream) };
        }
    }

    fn close_stream(&mut self) {
        if !self.stream.is_null() {
            // SAFETY: our stream, closed once (its callback no longer runs once this returns).
            unsafe {
                AAudioStream_requestStop(self.stream);
                AAudioStream_close(self.stream);
            }
            self.stream = std::ptr::null_mut();
        }
        // (another device's, learned anew)
        if let Ok(mut u) = self.unheard.lock() {
            u.reset();
        }
    }

    pub fn play(&mut self) {
        self.playing = true;
        if !self.stream.is_null() {
            // SAFETY: a live stream.
            unsafe { AAudioStream_requestStart(self.stream) };
        }
    }

    pub fn pause(&mut self) {
        self.playing = false;
        if !self.stream.is_null() {
            // SAFETY: a live stream.
            unsafe { AAudioStream_requestPause(self.stream) };
        }
    }

    /// Everything queued dropped (a seek): paused, flushed, the ring and its timeline emptied.
    pub fn flush(&mut self) {
        let was = self.playing;
        self.pause();
        if !self.stream.is_null() {
            // AAudio flushes only a paused stream, and a pause is asked for, not done: a flush while it is still
            // pausing is refused, and what it held is heard after the seek (the position going back meanwhile —
            // long on Bluetooth, whose buffers are large). So it waits for the pause first (a few ms; at most 200).
            // SAFETY: a live stream; `next` ours.
            unsafe {
                let mut state = AAudioStream_getState(self.stream);
                let mut waited = 0;
                while state == AAUDIO_STREAM_STATE_PAUSING && waited < 20 {
                    let mut next = state;
                    if AAudioStream_waitForStateChange(self.stream, state, &mut next, 10_000_000) != AAUDIO_OK
                        && next == state
                    {
                        waited += 1;
                        continue;
                    }
                    state = next;
                    waited += 1;
                }
                if state == AAUDIO_STREAM_STATE_PAUSED
                    && AAudioStream_requestFlush(self.stream) == AAUDIO_OK
                    && let Ok(mut u) = self.unheard.lock()
                {
                    u.flushed();
                }
            }
        }
        if let Ok(mut ring) = self.shared.ring.lock() {
            ring.samples.clear();
            ring.pieces.clear();
            ring.timeline.clear();
            ring.last_end_us = -1;
            ring.last_item = self.item;
        }
        if was {
            self.play();
        }
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared.volume.store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Queues `samples` (interleaved, `channels` of them a frame), the first frame media time `media_us`, each frame
    /// `us_per_frame` of media.
    pub fn push(&self, samples: &[f32], media_us: i64, us_per_frame: f64) {
        let frames = (samples.len() / self.channels) as i64;
        if frames == 0 {
            return;
        }
        let mut mixed = Vec::new();
        if self.heard != self.channels {
            mix_to_stereo(samples, self.channels, &mut mixed);
        }
        let samples = if self.heard != self.channels { &mixed[..] } else { samples };
        if let Ok(mut ring) = self.shared.ring.lock() {
            ring.samples.extend(samples.iter().copied());
            ring.pieces.push_back((media_us, frames, us_per_frame, self.item));
        }
    }

    /// (stage 21) What is pushed from now on is of the playlist's item `item` (a gapless join: the next item's
    /// sound in the same stream, after the last one's), told apart as it is heard ([`heard_item`](Self::heard_item)).
    pub fn set_item(&mut self, item: u64) {
        self.item = item;
        if let Ok(mut ring) = self.shared.ring.lock()
            && ring.pieces.is_empty()
            && ring.timeline.handed() == 0
        {
            ring.last_item = item;
        }
    }

    /// (stage 21) The item being heard now: the last one handed to AAudio until something was.
    pub fn heard_item(&self) -> u64 {
        let frame = self.heard_frame();
        let Ok(ring) = self.shared.ring.lock() else { return self.item };
        frame.and_then(|f| ring.timeline.item(f)).unwrap_or(ring.last_item)
    }

    /// How much is queued and not yet handed to AAudio, in µs of output.
    pub fn queued_us(&self) -> i64 {
        let frames = self.shared.ring.lock().map_or(0, |r| r.samples.len() / self.heard);
        frames as i64 * 1_000_000 / i64::from(self.rate.max(1))
    }

    /// The media time being heard now (none before anything was heard since the last flush).
    pub fn position_us(&self) -> Option<i64> {
        let frame = self.heard_frame()?;
        self.shared.ring.lock().ok()?.timeline.media_us(frame)
    }

    /// The running index of the frame being heard now.
    fn heard_frame(&self) -> Option<i64> {
        let handed = self.shared.ring.lock().ok()?.timeline.handed();
        // The frames AAudio has but hasn't presented: by its timestamp (moved on to now while playing), else by
        // what it has read (`UnheardAudio`).
        let latency = if self.stream.is_null() {
            0
        } else {
            let (mut frame, mut time) = (0i64, 0i64);
            // SAFETY: a live stream.
            let ok = unsafe { AAudioStream_getTimestamp(self.stream, CLOCK_MONOTONIC, &mut frame, &mut time) };
            // SAFETY: as above.
            let (written, read) =
                unsafe { (AAudioStream_getFramesWritten(self.stream), AAudioStream_getFramesRead(self.stream)) };
            let timestamp = (ok == AAUDIO_OK).then_some((frame, time));
            self.unheard
                .lock()
                .map_or(0, |mut u| u.frames(written, read, timestamp, monotonic_ns(), self.playing, self.rate))
        };
        Some((handed - latency).max(0))
    }

    /// Whether everything queued was handed to AAudio (which may not have played it all yet).
    pub fn drained(&self) -> bool {
        self.queued_us() == 0
    }

    /// Whether everything queued has been heard.
    pub fn heard(&self) -> bool {
        let position = self.position_us();
        let Ok(ring) = self.shared.ring.lock() else { return true };
        ring.samples.is_empty() && position.is_none_or(|p| p >= ring.last_end_us)
    }
}

impl Drop for AudioOut {
    fn drop(&mut self) {
        self.close_stream();
    }
}

/// `AAudioStreamBuilder_setChannelMask` (API 32).
type SetChannelMask = unsafe extern "C" fn(*mut AAudioStreamBuilder, u32);

/// The speakers `channels` channels are for, in Android's order, and what tells a stream so; none before API 32.
fn speakers(channels: usize) -> Option<(SetChannelMask, u32)> {
    // (AAUDIO_CHANNEL_TRI, _QUAD, _PENTA, _5POINT1, _6POINT1, _7POINT1)
    let mask = *[0x7, 0x33, 0x37, 0x3F, 0x13F, 0x63F].get(channels.checked_sub(3)?)?;
    // SAFETY: a NUL-ended name looked up in the libraries the process has (libaaudio is linked).
    let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"AAudioStreamBuilder_setChannelMask".as_ptr()) };
    // SAFETY: the function of that name, as AAudio.h declares it.
    (!found.is_null()).then(|| (unsafe { std::mem::transmute::<*mut c_void, SetChannelMask>(found) }, mask))
}

/// The data callback for `channels`-channel streams (the count baked in: the callback reads no state but the ring).
fn callback_for(channels: usize) -> AAudioDataCallback {
    match channels {
        1 => fill::<1>,
        2 => fill::<2>,
        3 => fill::<3>,
        4 => fill::<4>,
        5 => fill::<5>,
        6 => fill::<6>,
        7 => fill::<7>,
        _ => fill::<8>,
    }
}

/// Hands `frames` frames to AAudio from the ring (silence where it runs out), the timeline told which media times
/// they are.
unsafe extern "C" fn fill<const C: usize>(
    _: *mut AAudioStream,
    user: *mut c_void,
    data: *mut c_void,
    frames: i32,
) -> i32 {
    // SAFETY: `user` is the stream's Shared (boxed, outliving the stream); `data` holds `frames` × C floats.
    let (shared, out) = unsafe {
        (&*(user as *const Shared), std::slice::from_raw_parts_mut(data as *mut f32, frames.max(0) as usize * C))
    };
    let volume = f32::from_bits(shared.volume.load(Ordering::Relaxed));
    let Ok(mut ring) = shared.ring.lock() else {
        out.fill(0.0);
        return AAUDIO_CALLBACK_RESULT_CONTINUE;
    };
    let mut at = 0usize;
    let wanted = frames.max(0) as usize;
    while at < wanted {
        let Some(&mut (media, count, per, item)) = ring.pieces.front_mut() else { break };
        let take = (count as usize).min(wanted - at);
        for (i, s) in ring.samples.drain(..take * C).enumerate() {
            out[at * C + i] = s * volume;
        }
        ring.timeline.hand_of(take as i64, media, per, item);
        let end = media + (take as f64 * per) as i64;
        ring.last_end_us = end;
        ring.last_item = item;
        if take as i64 == count {
            ring.pieces.pop_front();
        } else if let Some(front) = ring.pieces.front_mut() {
            *front = (end, count - take as i64, per, item);
        }
        at += take;
    }
    if at < wanted {
        out[at * C..].fill(0.0);
        let (end, item) = (ring.last_end_us, ring.last_item);
        // (silence before anything of the media since a flush: no media time yet)
        if end < 0 {
            ring.timeline.skip((wanted - at) as i64)
        } else {
            ring.timeline.hand_of((wanted - at) as i64, end, 0.0, item)
        }
    }
    AAUDIO_CALLBACK_RESULT_CONTINUE
}
