//! (stage 20) [`AudioTap`]: the sound an engine plays, kept for a while by the time it is heard at, for what
//! analyses it (kompoz-audio-spectrum's spectrum, level and beats: a seek bar drawn of the music, a visualiser).
//!
//! Engines hand it their samples where they process them — the decoded audio the effects run on, on the audio or
//! decoding thread, ahead of what is heard by the engine's buffering — each block stamped with its time on the
//! session's heard clock ([`PlaybackSession::heard_time_us`](crate::engine::PlaybackSession::heard_time_us): the
//! media's position for most engines). Whoever analyses asks, once a frame, for the samples that end where that clock
//! is now ([`heard`](AudioTap::heard)): what the listener hears at that moment, the output's latency accounted for by
//! the engine's own clock, whatever the engine's buffering.
//!
//! It costs nothing until it is observed ([`observe`](AudioTap::observe)): its buffer is made by the first observer
//! and dropped with the last, and an engine's `feed` returns at once meanwhile (one atomic read). The samples are kept
//! mixed to mono, at most at [`MAX_RATE`] (a faster stream is decimated by an integer factor, its samples averaged);
//! [`RING_FRAMES`] of them, some seconds — more than any engine decodes ahead. The reader holds the buffer only to
//! copy its window (microseconds): a decoding thread's `feed` waits that long at most; a real-time thread's
//! ([`feed_buffers`](AudioTap::feed_buffers): Core Audio's) never waits, its block left out then.

use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The fastest rate the samples are kept at: a faster stream is decimated by an integer factor (96 kHz to 48 kHz,
/// 88.2 kHz to 44.1 kHz, 192 kHz to 48 kHz).
pub const MAX_RATE: u32 = 48_000;

/// How many (mono) samples are kept: about 5.5 s at 48 kHz.
pub const RING_FRAMES: usize = 1 << 18;

/// How many blocks' stamps are kept (an engine's blocks are some milliseconds each: thousands cover the ring).
const MAX_ANCHORS: usize = 4096;

/// A gap between two blocks this short (a block a real-time thread left out, times rounded) is read across: the
/// time in it reads the samples where the block before ends.
const MAX_GAP_US: i64 = 50_000;

/// A block's place in the ring and its time.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    /// The index (of all samples ever kept) of its first sample.
    at: u64,
    /// How many samples of it were kept.
    frames: u64,
    /// Its time on the heard clock, and the time it covers (µs).
    start_us: i64,
    duration_us: i64,
    /// The rate its samples were kept at.
    rate: u32,
}

struct Ring {
    samples: Box<[f32]>,
    /// How many samples were ever kept.
    written: u64,
    anchors: VecDeque<Anchor>,
    /// The decimation's sum and count carried over from the last block (a factor's samples averaged into one).
    carry: (f32, u32),
}

impl Ring {
    fn new() -> Ring {
        Ring {
            samples: vec![0.0; RING_FRAMES].into_boxed_slice(),
            written: 0,
            anchors: VecDeque::with_capacity(MAX_ANCHORS),
            carry: (0.0, 0),
        }
    }

    fn push(&mut self, sample: f32) {
        let at = (self.written % RING_FRAMES as u64) as usize;
        self.samples[at] = sample;
        self.written += 1;
    }

    /// The sample at index `i` of all ever kept, 0 where it isn't kept (overwritten, or not yet written).
    fn at(&self, i: i64) -> f32 {
        if i < 0 || i as u64 >= self.written || self.written - i as u64 > RING_FRAMES as u64 {
            return 0.0;
        }
        self.samples[(i as u64 % RING_FRAMES as u64) as usize]
    }
}

/// The sound an engine plays, kept by the time it is heard at (module docs). Shared between the engine's threads and
/// its reader: [`MediaPlaybackState`](crate::MediaPlaybackState) has one, handed to each session it opens.
pub struct AudioTap {
    observers: AtomicUsize,
    ring: Mutex<Option<Ring>>,
}

impl std::fmt::Debug for AudioTap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AudioTap(observers: {})", self.observers.load(Ordering::Relaxed))
    }
}

/// An observer of an [`AudioTap`]: while one lives the tap keeps what engines feed it ([`AudioTap::observe`]).
#[must_use = "the tap keeps samples only while its observer lives"]
pub struct AudioTapObserver(Arc<AudioTap>);

impl AudioTapObserver {
    /// The tap observed.
    pub fn tap(&self) -> &Arc<AudioTap> {
        &self.0
    }
}

impl Drop for AudioTapObserver {
    fn drop(&mut self) {
        if self.0.observers.fetch_sub(1, Ordering::AcqRel) == 1 {
            let mut ring = self.0.ring.lock();
            // (observed again meanwhile: kept)
            if self.0.observers.load(Ordering::Acquire) == 0 {
                *ring = None;
            }
        }
    }
}

impl std::fmt::Debug for AudioTapObserver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AudioTapObserver({:?})", self.0)
    }
}

impl AudioTap {
    pub fn new() -> Arc<AudioTap> {
        Arc::new(AudioTap { observers: AtomicUsize::new(0), ring: Mutex::new(None) })
    }

    /// Observes the tap: from now until the observer is dropped, what engines feed is kept (the buffer made now,
    /// on the caller's thread, by the first observer).
    pub fn observe(self: &Arc<Self>) -> AudioTapObserver {
        let mut ring = self.ring.lock();
        if ring.is_none() {
            *ring = Some(Ring::new());
        }
        self.observers.fetch_add(1, Ordering::AcqRel);
        AudioTapObserver(self.clone())
    }

    /// Whether anyone observes it: what an engine asks before preparing samples for it.
    pub fn is_observed(&self) -> bool {
        self.observers.load(Ordering::Acquire) > 0
    }

    /// Forgets what was kept (a new media opened: what is heard next is none of it).
    pub fn clear(&self) {
        if let Some(ring) = self.ring.lock().as_mut() {
            ring.anchors.clear();
            ring.carry = (0.0, 0);
        }
    }

    /// Interleaved 32-bit float samples of `channels` at `rate`, the first frame heard at `start_us`.
    pub fn feed_f32(&self, start_us: i64, rate: u32, channels: usize, samples: &[f32]) {
        let c = channels.max(1);
        self.feed_frames(start_us, None, rate, samples.len() / c, |f| {
            samples[f * c..f * c + c].iter().sum::<f32>() / c as f32
        });
    }

    /// Interleaved 16-bit samples.
    pub fn feed_i16(&self, start_us: i64, rate: u32, channels: usize, samples: &[i16]) {
        let c = channels.max(1);
        self.feed_frames(start_us, None, rate, samples.len() / c, |f| {
            samples[f * c..f * c + c].iter().map(|&s| f32::from(s)).sum::<f32>() / (32768.0 * c as f32)
        });
    }

    /// Non-interleaved 32-bit float samples (Core Audio's way), from a real-time thread (never waiting: left out
    /// while the reader copies its window): `buffers` each holding `buffer.1` channels interleaved, `frames` of them;
    /// `duration_us` the time they cover where it isn't `frames` at `rate` (after a time stretcher: more or less).
    pub fn feed_buffers(
        &self,
        start_us: i64,
        duration_us: Option<i64>,
        rate: u32,
        frames: usize,
        buffers: &[(&[f32], usize)],
    ) {
        let channels: usize = buffers.iter().map(|b| b.1.max(1)).sum();
        if channels == 0 {
            return;
        }
        self.feed(false, start_us, duration_us, rate, frames, |f| {
            let mut sum = 0.0;
            for (data, stride) in buffers {
                let stride = (*stride).max(1);
                if let Some(s) = data.get(f * stride..f * stride + stride) {
                    sum += s.iter().sum::<f32>();
                }
            }
            sum / channels as f32
        });
    }

    /// `frames` frames at `rate`, `mono(i)` frame `i` mixed to one channel, the first heard at `start_us`;
    /// `duration_us` the time they cover (none: `frames` at `rate`). Kept only while observed.
    pub fn feed_frames(
        &self,
        start_us: i64,
        duration_us: Option<i64>,
        rate: u32,
        frames: usize,
        mono: impl Fn(usize) -> f32,
    ) {
        self.feed(true, start_us, duration_us, rate, frames, mono);
    }

    fn feed(
        &self,
        wait: bool,
        start_us: i64,
        duration_us: Option<i64>,
        rate: u32,
        frames: usize,
        mono: impl Fn(usize) -> f32,
    ) {
        if !self.is_observed() || frames == 0 || rate == 0 {
            return;
        }
        let mut guard = if wait {
            self.ring.lock()
        } else {
            let Some(guard) = self.ring.try_lock() else { return };
            guard
        };
        let Some(ring) = guard.as_mut() else { return };
        let factor = rate.div_ceil(MAX_RATE).max(1);
        let kept_rate = rate / factor;
        let duration_us = duration_us.unwrap_or((frames as f64 * 1e6 / rate as f64).round() as i64);
        let at = ring.written;
        if factor == 1 {
            ring.carry = (0.0, 0);
            for f in 0..frames {
                ring.push(mono(f));
            }
        } else {
            let (mut sum, mut n) = ring.carry;
            for f in 0..frames {
                sum += mono(f);
                n += 1;
                if n == factor {
                    ring.push(sum / factor as f32);
                    (sum, n) = (0.0, 0);
                }
            }
            ring.carry = (sum, n);
        }
        let kept = ring.written - at;
        if kept == 0 {
            return;
        }
        if ring.anchors.len() == MAX_ANCHORS {
            ring.anchors.pop_front();
        }
        ring.anchors.push_back(Anchor { at, frames: kept, start_us, duration_us, rate: kept_rate });
    }

    /// The last `out.len()` samples heard when the heard clock is at `at_us` (mono, oldest first), and their rate;
    /// none when nothing kept is heard then (not observed, not decoded yet, long gone). Samples older than what is
    /// kept read 0, as do those kept before a seek (or a new media) the window reaches back across: what was kept
    /// then had been decoded ahead and was never heard.
    pub fn heard(&self, at_us: i64, out: &mut [f32]) -> Option<u32> {
        let guard = self.ring.lock();
        let ring = guard.as_ref()?;
        let anchors = &ring.anchors;
        // (newest first: after a seek back the media's new samples, not the old ones of the same times)
        let found = anchors.iter().rposition(|a| at_us >= a.start_us && at_us < a.start_us + a.duration_us);
        let (pos, into) = match found {
            Some(i) => (i, (at_us - anchors[i].start_us) as f64 / anchors[i].duration_us.max(1) as f64),
            None => {
                // (in a short gap before a later block: where the block before it ends)
                let newest = anchors.back()?;
                let i = anchors.iter().rposition(|a| {
                    let end = a.start_us + a.duration_us;
                    at_us >= end && at_us < end + MAX_GAP_US && newest.start_us > at_us
                })?;
                (i, 1.0)
            }
        };
        let anchor = anchors[pos];
        // (overwritten already)
        if ring.written - anchor.at > RING_FRAMES as u64 {
            return None;
        }
        let end = anchor.at as i64 + (into * anchor.frames as f64).round() as i64;
        let first = end - out.len() as i64;
        // (where the run of blocks following on in time that this one ends goes back to: a block not starting where
        // the one before it ended (a seek), or the first kept since a clear, begins it)
        let mut floor = anchor.at as i64;
        for i in (0..pos).rev() {
            if floor <= first {
                break;
            }
            let (before, after) = (&anchors[i], &anchors[i + 1]);
            if (after.start_us - (before.start_us + before.duration_us)).abs() > MAX_GAP_US {
                break;
            }
            floor = before.at as i64;
        }
        for (i, o) in out.iter_mut().enumerate() {
            let at = first + i as i64;
            *o = if at < floor { 0.0 } else { ring.at(at) };
        }
        Some(anchor.rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(from: usize, n: usize) -> Vec<f32> {
        (from..from + n).map(|i| i as f32).collect()
    }

    #[test]
    fn nothing_is_kept_unobserved_and_the_buffer_goes_with_the_last_observer() {
        let tap = AudioTap::new();
        tap.feed_f32(0, 1000, 1, &ramp(0, 100));
        let mut out = [0.0; 4];
        assert_eq!(tap.heard(50_000, &mut out), None, "fed while nobody observed it");
        let a = tap.observe();
        let b = tap.observe();
        tap.feed_f32(0, 1000, 1, &ramp(0, 100));
        assert_eq!(tap.heard(50_000, &mut out), Some(1000));
        assert_eq!(out, [46.0, 47.0, 48.0, 49.0], "the 4 samples before 50 ms");
        drop(a);
        assert_eq!(tap.heard(50_000, &mut out), Some(1000), "one observer still");
        drop(b);
        assert!(!tap.is_observed());
        assert_eq!(tap.heard(50_000, &mut out), None, "dropped with the last");
    }

    #[test]
    fn the_window_ends_at_the_heard_time_across_blocks_and_mixes_to_mono() {
        let tap = AudioTap::new();
        let _o = tap.observe();
        // (stereo, both channels the ramp)
        let block = |from: usize| -> Vec<f32> { (from..from + 10).flat_map(|i| [i as f32, i as f32]).collect() };
        tap.feed_f32(0, 1000, 2, &block(0));
        tap.feed_f32(10_000, 1000, 2, &block(10));
        let mut out = [0.0; 5];
        assert_eq!(tap.heard(12_000, &mut out), Some(1000));
        assert_eq!(out, [7.0, 8.0, 9.0, 10.0, 11.0]);
        // (before what was kept: zeros)
        assert_eq!(tap.heard(2_000, &mut out), Some(1000));
        assert_eq!(out, [0.0, 0.0, 0.0, 0.0, 1.0]);
        // (past what was decoded: none)
        assert_eq!(tap.heard(20_000, &mut out), None);
    }

    #[test]
    fn after_a_seek_back_the_newest_samples_of_a_time_win() {
        let tap = AudioTap::new();
        let _o = tap.observe();
        tap.feed_f32(0, 1000, 1, &vec![1.0; 100]);
        tap.feed_f32(0, 1000, 1, &vec![2.0; 100]);
        let mut out = [0.0; 3];
        tap.heard(50_000, &mut out);
        assert_eq!(out, [2.0; 3]);
        tap.clear();
        assert_eq!(tap.heard(50_000, &mut out), None, "cleared: a new media");
    }

    #[test]
    fn a_window_never_reaches_back_across_a_seek_or_a_new_media() {
        let tap = AudioTap::new();
        let _o = tap.observe();
        // (decoded ahead to 100 ms, then sought back to 0: the new blocks follow in the ring)
        tap.feed_f32(0, 1000, 1, &vec![9.0; 100]);
        tap.feed_f32(0, 1000, 1, &ramp(1, 10));
        tap.feed_f32(10_000, 1000, 1, &ramp(11, 10));
        let mut out = [0.0; 5];
        assert_eq!(tap.heard(3_000, &mut out), Some(1000));
        assert_eq!(out, [0.0, 0.0, 1.0, 2.0, 3.0], "before the seek's first block: nothing heard");
        assert_eq!(tap.heard(12_000, &mut out), Some(1000));
        assert_eq!(out, [8.0, 9.0, 10.0, 11.0, 12.0], "across blocks following on: read");
        // (sought forward)
        tap.feed_f32(500_000, 1000, 1, &ramp(501, 10));
        assert_eq!(tap.heard(502_000, &mut out), Some(1000));
        assert_eq!(out, [0.0, 0.0, 0.0, 501.0, 502.0]);
        // (a new media)
        tap.clear();
        tap.feed_f32(0, 1000, 1, &ramp(1, 10));
        assert_eq!(tap.heard(2_000, &mut out), Some(1000));
        assert_eq!(out, [0.0, 0.0, 0.0, 1.0, 2.0]);
    }

    #[test]
    fn a_short_gap_between_blocks_reads_where_the_block_before_ends() {
        let tap = AudioTap::new();
        let _o = tap.observe();
        tap.feed_f32(0, 1000, 1, &ramp(0, 10));
        // (a block left out: 10..20 ms)
        tap.feed_f32(20_000, 1000, 1, &ramp(20, 10));
        let mut out = [0.0; 3];
        assert_eq!(tap.heard(15_000, &mut out), Some(1000));
        assert_eq!(out, [7.0, 8.0, 9.0]);
        // (past the newest block: not decoded yet, none)
        assert_eq!(tap.heard(35_000, &mut out), None);
    }

    #[test]
    fn a_fast_stream_is_decimated_and_a_stretched_block_maps_its_own_duration() {
        let tap = AudioTap::new();
        let _o = tap.observe();
        // 96 kHz: kept at 48 kHz, pairs averaged (the carry across an odd block)
        tap.feed_f32(0, 96_000, 1, &ramp(0, 9));
        tap.feed_f32(93, 96_000, 1, &ramp(9, 9));
        let mut out = [0.0; 4];
        assert_eq!(tap.heard(120, &mut out), Some(48_000));
        assert_eq!(out, [2.5, 4.5, 6.5, 8.5]);
        // a block covering twice its frames' time (played at twice the speed, its pitch kept)
        let tap = AudioTap::new();
        let _o = tap.observe();
        tap.feed_frames(0, Some(200_000), 1000, 100, |i| i as f32);
        assert_eq!(tap.heard(100_000, &mut out), Some(1000));
        assert_eq!(out, [46.0, 47.0, 48.0, 49.0], "half way through the block: its 50th sample");
    }

    #[test]
    fn planar_and_16_bit_samples_mix_the_same() {
        let tap = AudioTap::new();
        let _o = tap.observe();
        let left = [0.5f32; 10];
        let right = [0.25f32; 10];
        tap.feed_buffers(0, None, 1000, 10, &[(&left, 1), (&right, 1)]);
        let mut out = [0.0; 2];
        tap.heard(5_000, &mut out);
        assert_eq!(out, [0.375; 2]);
        let tap = AudioTap::new();
        let _o = tap.observe();
        tap.feed_i16(0, 1000, 2, &[16384, 0, 16384, 0, 16384, 0, 16384, 0]);
        tap.heard(3_000, &mut out);
        assert_eq!(out, [0.25; 2]);
    }
}
