//! (stage 18) A video track decoded by KompozR's own decoders (AV1, VP9, VP8, Theora: kompoz-media-engine's
//! `software_video`) in the MediaCodec engine, where the extension renderer mode asks for them: the device has no
//! decoder of the track's codec, profile or depth (ON), or always (PREFER).
//!
//! The coded frames come from an extractor of the track's own (MediaExtractor's: its times are the sound's), or —
//! for a track MediaExtractor doesn't list (Theora, in Ogg or Matroska) — from KompozR's own demuxer over the file;
//! [`SoftwareVideo`] decodes them on a thread of its own and shows each frame on the session's output when the
//! session's clock (the sound's, else the monotonic one: [`Status`]) reaches it. What it tells (a seek's first frame
//! shown, the stream's end, an error) is kept here and read by the player's thread, which tells the listener.

use super::ffi::{AMEDIAEXTRACTOR_SAMPLE_FLAG_SYNC, AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC, Extractor};
use super::player::Status;
use kompoz_media_engine::engine::VideoOutput;
use kompoz_media_engine::software_video::{
    CodedFrame, CodedSource, PresentationClock, PresenterEvent, SoftwareVideo, SoftwareVideoDecoder, SourceNext,
    VideoCodec,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The session's clock as KompozR's presenter reads it: the player's thread keeps [`Status`] on the sound's clock
/// each round (a few ms), the monotonic clock moving it in between.
pub struct StatusClock(pub Arc<Status>);

impl PresentationClock for StatusClock {
    fn now_us(&self) -> Option<i64> {
        Some(self.0.position_us())
    }

    fn rate(&self) -> f64 {
        if self.0.playing.load(Ordering::Relaxed) {
            self.0.rate_milli.load(Ordering::Relaxed) as f64 / 1000.0
        } else {
            0.0
        }
    }
}

/// A video track's coded frames as MediaExtractor reads them (an extractor of its own, the track alone selected).
pub struct ExtractorSource {
    pub extractor: Extractor,
    pub codec: VideoCodec,
    /// (a frame bigger than any picture's: damage)
    pub buffer: Vec<u8>,
}

impl CodedSource for ExtractorSource {
    fn next(&mut self) -> SourceNext {
        let Some((time, flags, size)) = self.extractor.sample() else { return SourceNext::End };
        if self.buffer.len() < size {
            self.buffer.resize(size.min(64 << 20), 0);
        }
        let n = self.extractor.read(&mut self.buffer).max(0) as usize;
        self.extractor.advance();
        let data = self.buffer[..n.min(self.buffer.len())].to_vec();
        // (an extractor that marks no key frame — some Matroska files' —: the bitstream says)
        let key = flags & AMEDIAEXTRACTOR_SAMPLE_FLAG_SYNC != 0 || self.codec.is_key_frame(&data);
        SourceNext::Frame(CodedFrame { pts_us: time, key, data, t35: None })
    }

    /// (stage 18) To the last key frame at or before `us`, as the bitstream says. MediaExtractor's Matroska reader
    /// lands a "previous sync" seek where the cue point is — the cluster's start, a key frame before others that are
    /// nearer (seen on Android 16: a WebM's frame 0, not its frame 10) —; and an extractor that marks no key frame,
    /// on any frame. From where it lands the frames up to `us` are read for the last key frame; none: from further
    /// back each time.
    fn seek(&mut self, us: i64) -> Option<i64> {
        /// (frames read from one landing at most: a cluster's)
        const SCAN: usize = 2000;
        let us = us.max(0);
        self.extractor.seek(us, AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
        let (landed, _, _) = self.extractor.sample()?;
        let mut from = us;
        let mut back = 1_000_000i64;
        loop {
            let mut key = None;
            let mut n = 0;
            while let Some((time, flags, _)) = self.extractor.sample()
                && time <= us
                && n < SCAN
            {
                if self.is_key(flags) {
                    key = Some(time);
                }
                n += 1;
                if !self.extractor.advance() {
                    break;
                }
            }
            self.extractor.seek(from, AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
            if let Some(key) = key {
                while let Some((time, _, _)) = self.extractor.sample()
                    && time < key
                    && self.extractor.advance()
                {}
                return Some(key);
            }
            if from == 0 {
                // (no key frame before it: where MediaExtractor put it)
                self.extractor.seek(us, AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
                return Some(landed);
            }
            from = (us - back).max(0);
            back = back.saturating_mul(2);
            self.extractor.seek(from, AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
        }
    }
}

impl ExtractorSource {
    /// Whether the frame the extractor is at is a key frame: as its bitstream says (AV1's in MP4 without its sequence
    /// header in the frame: as the extractor says too).
    fn is_key(&mut self, flags: u32) -> bool {
        let Some((_, _, size)) = self.extractor.sample() else { return false };
        if self.buffer.len() < size {
            self.buffer.resize(size.min(64 << 20), 0);
        }
        let n = self.extractor.read(&mut self.buffer).max(0) as usize;
        let data = &self.buffer[..n.min(self.buffer.len())];
        self.codec.is_key_frame(data)
            || (self.codec == VideoCodec::Av1 && flags & AMEDIAEXTRACTOR_SAMPLE_FLAG_SYNC != 0)
    }
}

/// A source the player's thread reaches too (to find where a key-frame seek lands before the sound is moved there),
/// the presenter's thread reading it the rest of the time.
#[derive(Clone)]
pub struct SharedSource(pub Arc<Mutex<Box<dyn CodedSource>>>);

impl CodedSource for SharedSource {
    fn next(&mut self) -> SourceNext {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).next()
    }

    fn seek(&mut self, us: i64) -> Option<i64> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).seek(us)
    }
}

/// What the presenter told, for the player's thread.
#[derive(Default)]
pub struct Told {
    /// The number of the last seek whose first frame is shown (0: the start's).
    pub shown_seek: AtomicU64,
    /// Where that frame is (µs).
    pub shown_us: std::sync::atomic::AtomicI64,
    /// The stream was shown to its end after the seek [`shown_seek`](Self::shown_seek) names.
    pub ended: AtomicBool,
    pub ended_seek: AtomicU64,
    /// The picture's size as shown, changed.
    pub size: Mutex<Option<(i32, i32)>>,
    /// The decoder refused a frame (logged; the presenter goes on from the next key frame).
    pub error: Mutex<Option<String>>,
}

/// The video track being played by KompozR's decoder.
pub struct SoftVideo {
    pub index: usize,
    pub format: crate::android::ndk_media::TrackFormat,
    pub source: SharedSource,
    pub video: SoftwareVideo,
    pub told: Arc<Told>,
    /// The seek waiting for its first frame: its number, its target (µs) and whether it is exact; none once told.
    pub seeking: Option<(u64, i64, bool)>,
    /// The seek's number the presenter's current frames are of.
    pub seek_n: u64,
}

impl SoftVideo {
    /// Starts decoding `source` with `decoder` from `at_us` (exactly), its frames to `output` on `status`'s clock.
    pub fn start(
        index: usize,
        format: crate::android::ndk_media::TrackFormat,
        source: Box<dyn CodedSource>,
        decoder: SoftwareVideoDecoder,
        output: VideoOutput,
        status: Arc<Status>,
        at_us: i64,
    ) -> SoftVideo {
        crate::android::log_line(&format!(
            "kompoz: media player: KompozR's {} decoder (MediaCodec engine)",
            format.mime
        ));
        let source = SharedSource(Arc::new(Mutex::new(source)));
        let told = Arc::new(Told::default());
        let events = {
            let told = told.clone();
            Box::new(move |event: PresenterEvent| match event {
                PresenterEvent::Shown { pts_us, seek } => {
                    told.shown_us.store(pts_us, Ordering::Relaxed);
                    told.shown_seek.store(seek, Ordering::Release);
                }
                PresenterEvent::Ended => {
                    told.ended_seek.store(told.shown_seek.load(Ordering::Acquire), Ordering::Relaxed);
                    told.ended.store(true, Ordering::Release);
                }
                PresenterEvent::Size(w, h) => *told.size.lock().unwrap_or_else(|e| e.into_inner()) = Some((w, h)),
                PresenterEvent::Error(why) => *told.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(why),
            })
        };
        let video =
            SoftwareVideo::start(Box::new(source.clone()), decoder, output, Arc::new(StatusClock(status)), events);
        let mut soft = SoftVideo { index, format, source, video, told, seeking: None, seek_n: 0 };
        soft.seek(at_us, true);
        soft
    }

    /// Where a seek to `us` lands (µs): `us` when exact, else the key frame's time at or before it (the sound goes
    /// there too).
    pub fn landing(&mut self, us: i64, exact: bool) -> i64 {
        if exact {
            return us;
        }
        let mut source = self.source.clone();
        source.seek(us).unwrap_or(us)
    }

    /// Goes to `landed` ([`landing`](Self::landing)'s), the clock already there: the presenter shows the frames due
    /// by the clock once the seek's first is shown, so a clock still at the place left would show those up to it.
    pub fn seek(&mut self, landed: i64, exact: bool) {
        self.told.ended.store(false, Ordering::Relaxed);
        self.seek_n = self.video.seek(landed, true);
        self.seeking = Some((self.seek_n, landed, exact));
    }

    /// Whether every frame since the last seek has been shown.
    pub fn ended(&self) -> bool {
        self.told.ended.load(Ordering::Acquire)
            && self.told.ended_seek.load(Ordering::Relaxed) == self.seek_n
            && self.seeking.is_none()
    }

    /// The seek whose first frame was just shown: its target (µs), once.
    pub fn seek_done(&mut self) -> Option<i64> {
        let (n, target, _) = self.seeking?;
        if self.told.shown_seek.load(Ordering::Acquire) < n {
            return None;
        }
        self.seeking = None;
        Some(target)
    }
}
