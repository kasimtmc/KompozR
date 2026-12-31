//! (stage 18) The picture of a media the browser doesn't decode, decoded by KompozR: the web's media engine keeps a
//! `<video>` per session for what the browser plays, and where its video is one the browser can't decode (Theora in
//! Ogg on Chrome, VP9 and AV1 on a Safari without them, WebM on an old Safari, any IVF file) — or the session's
//! [`ExtensionRendererMode`] is `PREFER` — the picture is decoded here instead:
//!
//! - **What decides**: the file's container and video, read by KompozR's demuxer from its first and last MiB (a URL's,
//!   fetched as for its colours) or its bytes (a file the app holds); the browser asked whether its elements play that
//!   container with that codec (`canPlayType`). An element that fails to decode a media (`MediaError` 3, or 4 from a
//!   server that answered) has its file tried the same way before the failure is told.
//! - **Which decoder**: WebCodecs' `VideoDecoder` where the browser has one for the codec (`isConfigSupported`), its
//!   `VideoFrame`s copied into the canvas as an element's frames are (`copyExternalImageToTexture`); else KompozR's own
//!   decoders (AV1, VP9, VP8, Theora) in the app's module, their planes drawn by the renderer as on every platform.
//!   `KOMPOZ_WEB_VIDEO_DECODER=wasm` (or `webcodecs`) picks one of the two where both could.
//! - **The sound**: the element still plays the file where the browser plays its sound (a WebM's Opus, an Ogg's
//!   Vorbis on Chrome), and the picture follows the element's time; where it plays none (an Ogg on Safari), KompozR
//!   decodes it (Opus, Vorbis, FLAC, MPEG audio, PCM: kompoz-media-engine's `SoftwareSound`, on an `AudioContext`)
//!   and the picture follows the sound heard; a sound KompozR doesn't decode either (or none), a clock of its own
//!   (the session's sound tracks then listed as not playable). `KOMPOZ_WEB_SOUND_DECODER=wasm` has KompozR play a
//!   sound it decodes even where the browser could (the checks').
//! - **Sound alone**: a file with no video (an Ogg Vorbis or Opus file on Safari, a FLAC or MP3 file on a browser
//!   without their decoders), or any file of an audio-only player, whose sound the browser can't play (`canPlayType`
//!   of its container and codec, or the element's failure) — or every sound KompozR decodes under `PREFER` — is played
//!   by KompozR alone on an `AudioContext`, the element let go.
//! - **Off the page's thread**: the picture and KompozR's sound are decoded by the decoding worker
//!   ([`decoder_worker`](super::decoder_worker)), which reads the file by ranges (HTTP `Range` requests, a blob's
//!   slices, a stored download's): its frames sent to the page and shown at their times; the sound's samples sent as
//!   they are decoded (a second or two ahead of what the page took), the page's `SoftwareSound` taking them as its
//!   packets (`SoundDecoder::decoded`) — its effects, its speed, its silence skipping, its clock and the
//!   `AudioContext`'s scheduling as before, its seeks the worker's. Where the page can have no worker, on the page's
//!   thread, from the whole file, in the platform's loop at each animation frame for a few milliseconds
//!   ([`SoftwareVideo::pump`](kompoz_media_engine::software_video::SoftwareVideo::pump)); a sound-only file then
//!   only from bytes the app holds.
//! - **An adaptive stream** (HLS, DASH): its segments fed to the worker by the stream player (media_stream).

use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::software_video::VideoCodec;
use kompoz_media_engine::software_video::demux::Container;
use kompoz_media_engine::software_video::sound::SoundCodec;
use kompoz_video::container::ByteSource;
use std::sync::Arc;

/// What a decoder of the browser's showed at a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// A frame, of this time (µs).
    Frame(i64),
    /// None now.
    Nothing,
    /// Every frame of the stream has been shown.
    End,
    /// The decoder failed.
    Failed,
}

impl Shown {
    /// As media.js's `codecsShow` returns it.
    pub(crate) fn of(got: f64) -> Shown {
        match got {
            t if t >= 0.0 => Shown::Frame(t as i64),
            -2.0 => Shown::End,
            -3.0 => Shown::Failed,
            _ => Shown::Nothing,
        }
    }
}

/// Which of KompozR's decoding paths a picture takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decoder {
    /// WebCodecs' `VideoDecoder`.
    WebCodecs,
    /// KompozR's own decoders in the module.
    Wasm,
}

/// The path `KOMPOZ_WEB_VIDEO_DECODER` asks for, if any.
pub(crate) fn forced_decoder(value: Option<&str>) -> Option<Decoder> {
    match value?.trim() {
        "wasm" | "kompoz" => Some(Decoder::Wasm),
        "webcodecs" => Some(Decoder::WebCodecs),
        _ => None,
    }
}

/// A file's bytes, shared by its sessions' demuxers (a thumbnail's, a decoder's fallback).
#[derive(Clone)]
pub(crate) struct SharedBytes(pub Arc<Vec<u8>>);

impl ByteSource for SharedBytes {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let Some(rest) = usize::try_from(at).ok().and_then(|at| self.0.get(at..)) else { return 0 };
        let n = rest.len().min(buf.len());
        buf[..n].copy_from_slice(&rest[..n]);
        n
    }
}

/// Bits read MSB first (a VP9 frame's uncompressed header).
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> {
        let b = self.data.get(self.at / 8)?;
        let v = (b >> (7 - self.at % 8)) & 1;
        self.at += 1;
        Some(v as u32)
    }

    fn bits(&mut self, n: u32) -> Option<u32> {
        (0..n).try_fold(0, |v, _| Some(v << 1 | self.bit()?))
    }
}

/// A VP9 key frame's profile and bit depth (VP9 bitstream 6.2: frame marker, profile, show_existing_frame,
/// frame_type, show_frame, error_resilient_mode, the sync code, then color_config's ten_or_twelve_bit).
fn vp9_profile(key_frame: &[u8]) -> Option<(u32, u32)> {
    let mut b = Bits { data: key_frame, at: 0 };
    if b.bits(2)? != 2 {
        return None;
    }
    let low = b.bit()?;
    let profile = (b.bit()? << 1) | low;
    if profile == 3 {
        b.bit()?;
    }
    if b.bit()? == 1 || b.bit()? != 0 {
        // (a frame shown again, or not a key frame: the depth not said)
        return Some((profile, 8));
    }
    b.bits(2)?;
    if b.bits(24)? != 0x49_83_42 {
        return Some((profile, 8));
    }
    let depth = if profile >= 2 { if b.bit()? == 1 { 12 } else { 10 } } else { 8 };
    Some((profile, depth))
}

/// The codec string WebCodecs and `canPlayType` take for a video (RFC 6381's, as the WebCodecs codec registry
/// names them): VP9's profile and depth from its first key frame, AV1's from its `av1C` record (Matroska's
/// CodecPrivate, MP4's `av1C`) where the container has one; none for Theora (no browser's WebCodecs decodes it).
pub(crate) fn codec_string(codec: VideoCodec, config: &[u8], first_key_frame: &[u8]) -> Option<String> {
    Some(match codec {
        VideoCodec::Vp8 => "vp8".to_string(),
        VideoCodec::Vp9 => {
            let (profile, depth) = vp9_profile(first_key_frame).unwrap_or((0, 8));
            format!("vp09.{profile:02}.10.{depth:02}")
        }
        VideoCodec::Av1 => match config {
            // (AV1-ISOBMFF 2.3: marker and version 0x81; seq_profile, seq_level_idx_0; seq_tier_0, high_bitdepth,
            // twelve_bit)
            [0x81, a, b, ..] => {
                let depth = match (b >> 6 & 1, b >> 5 & 1) {
                    (1, 1) => 12,
                    (1, _) => 10,
                    _ => 8,
                };
                let tier = if b >> 7 == 1 { 'H' } else { 'M' };
                format!("av01.{}.{:02}{tier}.{depth:02}", a >> 5, a & 31)
            }
            // (no record: Main, level 4.0, 8 bits — a stream WebCodecs refuses then falls back to KompozR's decoder)
            _ => "av01.0.08M.08".to_string(),
        },
        VideoCodec::Theora => return None,
    })
}

/// The types an element of the page's is asked about (`canPlayType`) for a video of `codec` (its codec string
/// `codecs`, as [`codec_string`] gives it) in `container`: any it plays, it plays the file. None: no browser plays
/// that container (IVF).
pub(crate) fn element_types(container: Container, webm: bool, codec: VideoCodec, codecs: Option<&str>) -> Vec<String> {
    let codecs = match (codec, codecs) {
        (VideoCodec::Theora, _) => "theora",
        (_, Some(c)) => c,
        (VideoCodec::Vp8, None) => "vp8",
        (VideoCodec::Vp9, None) => "vp9",
        (VideoCodec::Av1, None) => "av01.0.08M.08",
    };
    let with = |mime: &str| format!("{mime}; codecs=\"{codecs}\"");
    match container {
        // (Chrome and Firefox read a Matroska file as WebM; Safari reads none that isn't WebM)
        Container::Matroska if webm => vec![with("video/webm")],
        Container::Matroska => vec![with("video/x-matroska"), with("video/webm")],
        Container::Mp4 => vec![with("video/mp4")],
        Container::Ogg => vec![with("video/ogg")],
        // (sound-only containers: no video to ask about)
        Container::Ivf
        | Container::Flac
        | Container::Mpa
        | Container::Wav
        | Container::Aiff
        | Container::Caf
        | Container::WavPack
        | Container::Ape
        | Container::Dsf
        | Container::Dff => Vec::new(),
    }
}

/// (stage 18) The types an element of the page's is asked about (`canPlayType`) for a sound of `codec` in `container`
/// (the file's sound alone): any it plays, it plays the sound. None: no browser plays that container (IVF; (stage 21)
/// WavPack's, Monkey's Audio's, DSF, DSDIFF: KompozR's own engine plays them).
pub(crate) fn sound_types(container: Container, webm: bool, codec: SoundCodec) -> Vec<String> {
    let name = match codec {
        SoundCodec::Opus => "opus",
        SoundCodec::Vorbis => "vorbis",
        SoundCodec::Flac => "flac",
        SoundCodec::Mpeg { .. } => "mp3",
        SoundCodec::Pcm(_) => "1",
        SoundCodec::Alac => "alac",
        SoundCodec::WavPack => "wavpack",
        SoundCodec::Ape => "ape",
        SoundCodec::Dsd => "dsd",
    };
    let with = |mime: &str, codecs: &str| format!("{mime}; codecs=\"{codecs}\"");
    match container {
        Container::Matroska if webm => vec![with("audio/webm", name)],
        Container::Matroska => vec![with("audio/x-matroska", name), with("audio/webm", name)],
        Container::Mp4 => vec![with(
            "audio/mp4",
            match codec {
                SoundCodec::Flac => "fLaC",
                SoundCodec::Mpeg { .. } => "mp4a.6B",
                _ => name,
            },
        )],
        Container::Ogg => vec![with("audio/ogg", name)],
        Container::Flac => vec!["audio/flac".into()],
        Container::Mpa => vec!["audio/mpeg".into()],
        Container::Wav => vec![with("audio/wav", name)],
        // (stage 21: Safari's; AIFF's PCM, CAF's PCM or ALAC)
        Container::Aiff => vec!["audio/aiff".into()],
        Container::Caf => vec![with("audio/x-caf", name)],
        Container::Ivf | Container::WavPack | Container::Ape | Container::Dsf | Container::Dff => Vec::new(),
    }
}

/// Whether KompozR decodes a video of `codec` (none: no video, or one it doesn't decode) under `mode`, the browser
/// playing it or not.
pub(crate) fn uses_ours(mode: ExtensionRendererMode, codec: Option<VideoCodec>, browser_plays: bool) -> bool {
    codec.is_some_and(|c| mode.uses_ours(browser_plays, c.decodes()))
}

/// A picture of `w` × `h` fitted to `max` on its longer side (a thumbnail's size; never made larger).
pub(crate) fn fit(w: i32, h: i32, max: i32) -> (i32, i32) {
    let longer = w.max(h);
    if longer <= max || max <= 0 {
        return (w, h);
    }
    let scale = max as f64 / longer as f64;
    (((w as f64 * scale).round() as i32).max(1), ((h as f64 * scale).round() as i32).max(1))
}

/// RGBA of `w` × `h` made `to_w` × `to_h` (smaller), each pixel the mean of those it covers.
pub(crate) fn shrink(rgba: &[u8], w: i32, h: i32, to_w: i32, to_h: i32) -> Vec<u8> {
    let (w, h, to_w, to_h) = (w as usize, h as usize, to_w.max(1) as usize, to_h.max(1) as usize);
    let mut out = vec![0u8; to_w * to_h * 4];
    for y in 0..to_h {
        let (y0, y1) = (y * h / to_h, ((y + 1) * h / to_h).max(y * h / to_h + 1).min(h));
        for x in 0..to_w {
            let (x0, x1) = (x * w / to_w, ((x + 1) * w / to_w).max(x * w / to_w + 1).min(w));
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy * w + sx) * 4;
                    for (c, total) in sum.iter_mut().enumerate() {
                        *total += rgba.get(i + c).copied().unwrap_or(0) as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)).max(1) as u32;
            let o = (y * to_w + x) * 4;
            for c in 0..4 {
                out[o + c] = (sum[c] / n) as u8;
            }
        }
    }
    out
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) use page::{
    RemoteOrigin, Soft, StreamPicture, decode_thumbnail, open_remote, open_remote_sound, start, start_sound,
};

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod page {
    use super::{Decoder, SharedBytes, Shown};
    use crate::web::decoder_worker::FrameHeader;
    use crate::web::sys;
    use kompoz_media_engine::audio::{AudioEffects, AudioTap, SilenceSkipper};
    use kompoz_media_engine::software_video::demux::{Demuxed, VideoDemuxer};
    use kompoz_media_engine::software_video::sound::{
        MediaClock, SoftwareSound, SoundDecoder, SoundEvent, SoundOutput, SoundSettings, SoundTiming,
    };
    use kompoz_media_engine::software_video::{
        CodedFrame, CodedSource, PresentationClock, PresenterEvent, SoftwareVideo, SoftwareVideoDecoder, SourceNext,
        WallClock,
    };
    use kompoz_media_engine::{
        ColorRange, ColorTransfer, GpuVideoFrame, MediaInfo, MediaTrack, PlaybackStats, SessionListener, TrackType,
        VideoBuffer, VideoColor, VideoFrame, VideoOutput, VideoPixelFormat,
    };
    use kompoz_video::software::StreamHints;
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// How long KompozR's decoders may run at a turn of the loop (an animation frame's 16 ms shared with the app).
    const BUDGET: Duration = Duration::from_millis(8);
    /// How many frames WebCodecs is given ahead (decoding and decoded, not shown yet).
    const CODECS_AHEAD: u32 = 6;

    /// The time a picture follows: the element's while it plays the media's sound, else a clock of its own.
    pub(crate) struct SoundClock {
        /// The element whose time it is; 0: the wall clock's.
        element: AtomicU32,
        wall: WallClock,
        playing: AtomicBool,
        rate: AtomicU64,
        /// (stage 18) The sound KompozR plays (the element playing none): its clock.
        own: Mutex<Option<Arc<MediaClock>>>,
    }

    impl SoundClock {
        fn new(element: u32, end_us: i64) -> SoundClock {
            let wall = WallClock::new();
            wall.set_end_us((end_us > 0).then_some(end_us));
            SoundClock {
                element: AtomicU32::new(element),
                wall,
                playing: AtomicBool::new(false),
                rate: AtomicU64::new(1f64.to_bits()),
                own: Mutex::new(None),
            }
        }

        fn own(&self) -> Option<Arc<MediaClock>> {
            self.own.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }

        fn element(&self) -> Option<u32> {
            Some(self.element.load(Ordering::Acquire)).filter(|h| *h != 0)
        }

        fn set_playing(&self, playing: bool) {
            self.playing.store(playing, Ordering::Release);
            self.wall.set_playing(playing);
            if let Some(own) = self.own() {
                own.set_playing(playing);
            }
        }

        fn set_rate(&self, rate: f64) {
            self.rate.store(rate.to_bits(), Ordering::Release);
            self.wall.set_rate(rate);
            if let Some(own) = self.own() {
                own.set_rate(rate);
            }
        }

        fn set_position_us(&self, us: i64) {
            self.wall.set_position_us(us);
            if let Some(own) = self.own() {
                own.set_position_us(us);
            }
        }

        /// The element no longer plays the sound: the clock its own from where the element was.
        fn lose_element(&self) {
            if let Some(h) = self.element() {
                self.wall.set_position_us((sys::media_time(h) * 1000.0) as i64);
                self.element.store(0, Ordering::Release);
            }
        }
    }

    impl PresentationClock for SoundClock {
        fn now_us(&self) -> Option<i64> {
            if let Some(own) = self.own() {
                return own.now_us();
            }
            match self.element() {
                Some(h) => Some((sys::media_time(h) * 1000.0) as i64),
                None => self.wall.now_us(),
            }
        }

        fn rate(&self) -> f64 {
            if let Some(own) = self.own() {
                return PresentationClock::rate(&*own);
            }
            match self.element() {
                Some(_) if self.playing.load(Ordering::Acquire) => f64::from_bits(self.rate.load(Ordering::Acquire)),
                Some(_) => 0.0,
                None => PresentationClock::rate(&self.wall),
            }
        }
    }

    /// A picture decoded by WebCodecs, shown against a clock: the demuxer's frames fed to it a few ahead, the frame
    /// due shown at each turn (as [`SoftwareVideo`]'s presenter does for KompozR's decoders).
    struct Codecs {
        decoder: u32,
        source: VideoDemuxer,
        fed_end: bool,
        to_key: bool,
        /// The seek waiting for its first frame (0: the start).
        seeking: Option<u64>,
        seeks: u64,
        ended_told: bool,
        size: Option<(i32, i32)>,
        shown: u64,
        shown_us: Option<i64>,
        passed_over: u64,
    }

    impl Codecs {
        fn seek(&mut self, us: i64, exact: bool) -> u64 {
            self.seeks += 1;
            let key = self.source.seek(us);
            sys::codecs_reset(self.decoder, exact.then_some(us).or(key.map(|k| k.min(us))));
            self.fed_end = false;
            self.to_key = true;
            self.ended_told = false;
            self.seeking = Some(self.seeks);
            self.seeks
        }

        /// A turn: frames fed, the one due shown. Whether the decoder failed.
        fn pump(
            &mut self,
            clock: &dyn PresentationClock,
            output: &VideoOutput,
            events: &mut Vec<PresenterEvent>,
        ) -> bool {
            for _ in 0..64 {
                if self.fed_end || sys::codecs_queued(self.decoder) >= CODECS_AHEAD {
                    break;
                }
                match self.source.next() {
                    SourceNext::Frame(f) => {
                        if self.to_key && !f.key {
                            self.passed_over += 1;
                            continue;
                        }
                        self.to_key = false;
                        sys::codecs_decode(self.decoder, f.key, f.pts_us, &f.data);
                    }
                    SourceNext::Pending => break,
                    SourceNext::End => {
                        sys::codecs_flush(self.decoder);
                        self.fed_end = true;
                    }
                }
            }
            let now = clock.now_us().unwrap_or(0);
            match sys::codecs_show(self.decoder, now, self.seeking.is_some()) {
                Shown::Frame(us) => {
                    let [picture, w, h, _, _] = sys::codecs_info(self.decoder);
                    let (w, h) = (w as i32, h as i32);
                    if w > 0 && h > 0 {
                        if self.size != Some((w, h)) {
                            self.size = Some((w, h));
                            events.push(PresenterEvent::Size(w, h));
                        }
                        output.publish_video(web_frame(w, h, picture as u32));
                    }
                    self.shown += 1;
                    self.shown_us = Some(us);
                    if let Some(n) = self.seeking.take() {
                        events.push(PresenterEvent::Shown { pts_us: us, seek: n });
                    }
                }
                Shown::End => {
                    self.seeking = None;
                    if !self.ended_told {
                        self.ended_told = true;
                        events.push(PresenterEvent::Ended);
                    }
                }
                Shown::Nothing => {}
                Shown::Failed => return true,
            }
            false
        }

        fn stats(&self) -> (u64, u64) {
            let [_, _, _, _, dropped] = sys::codecs_info(self.decoder);
            (self.shown, dropped as u64 + self.passed_over)
        }
    }

    impl Drop for Codecs {
        fn drop(&mut self) {
            sys::codecs_drop(self.decoder);
        }
    }

    /// A frame of the page's (a WebCodecs `VideoFrame`, the object of handle `source`), copied by the renderer.
    fn web_frame(w: i32, h: i32, source: u32) -> Arc<GpuVideoFrame> {
        Arc::new(GpuVideoFrame::new(
            w,
            h,
            VideoPixelFormat::Rgba8,
            VideoColor { range: ColorRange::Full, transfer: ColorTransfer::Sdr, ..Default::default() },
            VideoBuffer::Web { source },
            None,
        ))
    }

    /// Where the decoding worker reads a session's file (web/decoder_worker.rs), kept to open it again (WebCodecs
    /// failing there: KompozR's decoders).
    #[derive(Clone)]
    pub(crate) enum RemoteOrigin {
        Url { url: String, headers: String, length: u64 },
        Bytes(Arc<Vec<u8>>),
        Cached(String),
    }

    impl RemoteOrigin {
        pub(crate) fn source(&self) -> sys::RemoteSource<'_> {
            match self {
                RemoteOrigin::Url { url, headers, length } => sys::RemoteSource::Url { url, headers, length: *length },
                RemoteOrigin::Bytes(b) => sys::RemoteSource::Bytes(b),
                RemoteOrigin::Cached(key) => sys::RemoteSource::Cached(key),
            }
        }
    }

    /// What `force` asks of the worker (`KOMPOZ_WEB_VIDEO_DECODER`).
    fn force_code(force: Option<Decoder>) -> u32 {
        match force {
            Some(Decoder::Wasm) => 1,
            Some(Decoder::WebCodecs) => 2,
            None => 0,
        }
    }

    /// The picture of `origin` decoded by the decoding worker, once it opened it: its handle and the decoder it
    /// decodes with. None where the page has no worker or it can't decode it (KompozR then decodes on the page's
    /// thread).
    pub(crate) async fn open_remote(origin: &RemoteOrigin, force: Option<Decoder>) -> Option<(u32, Decoder)> {
        let handle = sys::remote_new(origin.source(), force_code(force), 0);
        if handle == 0 {
            return None;
        }
        // (the worker reads the file's start and asks WebCodecs: a few turns)
        for _ in 0..4000 {
            match sys::remote_state(handle) {
                None => kompoz_coroutines::delay_ms(5).await,
                Some(1) => return Some((handle, Decoder::Wasm)),
                Some(2) => return Some((handle, Decoder::WebCodecs)),
                Some(_) => break,
            }
        }
        sys::remote_drop(handle);
        None
    }

    /// (stage 18) The sound track `track` of `origin` decoded by the decoding worker, once it opened it: its handle.
    /// None where the page has no worker or it can't decode it.
    pub(crate) async fn open_remote_sound(origin: &RemoteOrigin, track: u64) -> Option<u32> {
        let handle = sys::remote_sound_new(origin.source(), track);
        if handle == 0 {
            return None;
        }
        for _ in 0..4000 {
            match sys::remote_sound_state(handle) {
                None => kompoz_coroutines::delay_ms(5).await,
                Some(0) => break,
                Some(_) => return Some(handle),
            }
        }
        sys::remote_drop(handle);
        None
    }

    /// (stage 18) The packets of a sound the decoding worker decodes (read there by ranges), as the sound KompozR
    /// plays reads them: each its samples already decoded ([`SoundDecoder::decoded`]'s), none while the worker hasn't
    /// sent the next (it decodes a second or two ahead of what was taken). A seek goes to the worker.
    struct RemoteSound {
        handle: u32,
        failed: Arc<AtomicBool>,
    }

    impl CodedSource for RemoteSound {
        fn next(&mut self) -> SourceNext {
            if let Some((pts_us, data)) = sys::remote_sound_next(self.handle) {
                return SourceNext::Frame(CodedFrame { pts_us, key: true, data, t35: None });
            }
            match sys::remote_sound_state(self.handle) {
                None | Some(1) => SourceNext::Pending,
                Some(2) => SourceNext::End,
                _ => {
                    self.failed.store(true, Ordering::Relaxed);
                    SourceNext::End
                }
            }
        }

        fn seek(&mut self, us: i64) -> Option<i64> {
            sys::remote_sound_seek(self.handle, us);
            None
        }
    }

    impl Drop for RemoteSound {
        fn drop(&mut self) {
            sys::remote_drop(self.handle);
        }
    }

    /// A picture decoded by the decoding worker (web/decoder_worker.rs), shown against a clock: the frames it sent
    /// (a WebCodecs `VideoFrame` copied as an element's, or planes the renderer converts) the one due at each turn.
    struct Remote {
        handle: u32,
        /// Which decoder decodes it there.
        path: Decoder,
        hints: StreamHints,
        /// The seek waiting for its first frame (0: the start).
        seeking: Option<u64>,
        ended_told: bool,
        size: Option<(i32, i32)>,
        shown: u64,
        shown_us: Option<i64>,
        /// The worker can't decode a new one opened (a fallback's) after all.
        failed: bool,
        /// Planes that didn't fit their description were told (once).
        failed_planes: bool,
    }

    impl Remote {
        fn new(handle: u32, path: Decoder, hints: StreamHints) -> Remote {
            Remote {
                handle,
                path,
                hints,
                seeking: Some(0),
                ended_told: false,
                size: None,
                shown: 0,
                shown_us: None,
                failed: false,
                failed_planes: false,
            }
        }

        fn seek(&mut self, us: i64, exact: bool) -> u64 {
            let n = u64::from(sys::remote_seek(self.handle, us, exact));
            self.seeking = Some(n);
            self.ended_told = false;
            n
        }

        /// A turn: the frame due shown. Whether the decoder failed.
        fn pump(
            &mut self,
            clock: &dyn PresentationClock,
            output: &VideoOutput,
            events: &mut Vec<PresenterEvent>,
        ) -> bool {
            match sys::remote_state(self.handle) {
                None => return false,
                Some(0) => return true,
                Some(_) => {}
            }
            let now = clock.now_us().unwrap_or(0);
            match sys::remote_show(self.handle, now, clock.rate(), self.seeking.is_some()) {
                Shown::Frame(us) => {
                    let [picture, w, h, _, _, planes] = sys::remote_info(self.handle);
                    let frame = if planes == 1 {
                        sys::remote_planes(self.handle).and_then(|(header, data)| {
                            let len = data.len();
                            let head = FrameHeader::decode(&header);
                            let described = format!("{head:?}, {len} bytes");
                            let frame = head?.into_frame(data, &self.hints).map(Arc::new);
                            if frame.is_none() && !self.failed_planes {
                                self.failed_planes = true;
                                kompoz_platform_sys::system::log(&format!(
                                    "kompoz: media: planes that don't fit: {described}"
                                ));
                            }
                            frame
                        })
                    } else if w > 0 && h > 0 {
                        Some(web_frame(w as i32, h as i32, picture as u32))
                    } else {
                        None
                    };
                    if let Some(frame) = frame {
                        let size = frame.display_size;
                        if self.size != Some(size) {
                            self.size = Some(size);
                            events.push(PresenterEvent::Size(size.0, size.1));
                        }
                        output.publish_video(frame);
                    }
                    self.shown += 1;
                    self.shown_us = Some(us);
                    if let Some(n) = self.seeking.take() {
                        events.push(PresenterEvent::Shown { pts_us: us, seek: n });
                    }
                }
                Shown::End => {
                    self.seeking = None;
                    if !self.ended_told {
                        self.ended_told = true;
                        events.push(PresenterEvent::Ended);
                    }
                }
                Shown::Nothing => {}
                Shown::Failed => return true,
            }
            false
        }

        fn stats(&self) -> (u64, u64) {
            let [_, _, _, _, dropped, _] = sys::remote_info(self.handle);
            (self.shown, dropped as u64)
        }
    }

    impl Drop for Remote {
        fn drop(&mut self) {
            sys::remote_drop(self.handle);
        }
    }

    enum Picture {
        Wasm(Arc<SoftwareVideo>),
        Codecs(Box<Codecs>),
        Remote(Box<Remote>),
        None,
    }

    /// A session's picture decoded by KompozR (module docs), its element kept for the sound.
    pub(crate) struct Soft {
        element: u32,
        /// Whether the element plays the media's sound (the picture following its time).
        sound: Cell<bool>,
        clock: Arc<SoundClock>,
        picture: RefCell<Picture>,
        events: Arc<Mutex<Vec<PresenterEvent>>>,
        listener: SessionListener,
        output: VideoOutput,
        info: Demuxed,
        /// The file's bytes, where the module holds them (KompozR's decoding on the page's thread needs them).
        bytes: Option<Arc<Vec<u8>>>,
        /// Where the decoding worker reads it (a fallback's worker opened from it).
        origin: Option<RemoteOrigin>,
        /// A key-frame seek of the worker's waiting for the key frame's time (its number): the sound goes there.
        key_wait: Cell<Option<u64>>,
        playing: Cell<bool>,
        looping: Cell<bool>,
        to_key: Cell<bool>,
        /// The seek waiting for its first frame: its number, where it was asked to, whether to the key frame.
        seek: Cell<Option<(u64, i64, bool)>>,
        first_shown: Cell<bool>,
        released: Cell<bool>,
        which: Cell<Decoder>,
        /// A demuxer of its own finding key frames' times (key-frame seeks).
        keys: RefCell<Option<VideoDemuxer>>,
        /// (stage 18) The sound KompozR plays where the element plays none.
        own: RefCell<Option<OwnSound>>,
        /// (stage 20) Its processing (the session's tap: what a spectrum analyses of it).
        effects: Arc<AudioEffects>,
        /// The picture has ended (the media ends once the sound KompozR plays has too).
        picture_ended: Cell<bool>,
        /// (stage 18) The sound alone (no picture: a sound-only file, an audio-only player).
        sound_only: bool,
        /// The volume of the sound KompozR plays (kept for one started later).
        volume: Cell<f32>,
        /// A sound the decoding worker opened for the sound KompozR plays (a sound-only file's), not taken yet.
        sound_remote: Cell<Option<u32>>,
    }

    /// The sound KompozR decodes and plays for a session, and what it told.
    struct OwnSound {
        /// Its track's id.
        id: u64,
        sound: SoftwareSound,
        events: Arc<Mutex<Vec<SoundEvent>>>,
        /// The decoding worker's sound failed (it decodes there; else on the page's thread, from the file's bytes).
        failed: Option<Arc<AtomicBool>>,
    }

    /// The session's picture decoded by KompozR — by the decoding worker where `remote` is one it opened (from
    /// `origin`), else on the page's thread from `bytes` — (the file `info` tells of), on `output`, the element
    /// `element` playing its sound where it has some (else stopped); `decoder` the path. Told to `listener` as an
    /// engine's media are: its tracks, then ready.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start(
        bytes: Option<Arc<Vec<u8>>>,
        origin: Option<RemoteOrigin>,
        remote: Option<(u32, Decoder)>,
        info: Demuxed,
        decoder: Decoder,
        codecs: Option<String>,
        element: u32,
        state: (bool, f32, bool, bool),
        output: VideoOutput,
        listener: SessionListener,
    ) -> Option<Soft> {
        let (playing, rate, looping, to_key) = state;
        // (KOMPOZ_WEB_SOUND_DECODER=wasm: the sound KompozR's where it decodes it, the element let go)
        let ours_forced = kompoz_runtime::environment::var("KOMPOZ_WEB_SOUND_DECODER").is_some_and(|v| v == "wasm")
            && info.sound.iter().any(|s| s.codec.is_some_and(|c| c.decodes()));
        let has_sound = !ours_forced && info.tracks.iter().any(|t| t.kind == TrackType::AUDIO);
        if has_sound {
            // (the element's own picture unused: its sound alone, an audio element's)
            sys::media_audio_only(element);
        } else {
            sys::media_detach(element);
        }
        let clock = Arc::new(SoundClock::new(if has_sound { element } else { 0 }, info.duration_us));
        clock.set_rate(rate as f64);
        clock.set_playing(playing);
        let soft = Soft {
            element,
            sound: Cell::new(has_sound),
            clock,
            picture: RefCell::new(Picture::None),
            events: Arc::default(),
            listener,
            output,
            info,
            bytes,
            origin,
            key_wait: Cell::new(None),
            playing: Cell::new(playing),
            looping: Cell::new(looping),
            to_key: Cell::new(to_key),
            seek: Cell::new(None),
            first_shown: Cell::new(false),
            released: Cell::new(false),
            which: Cell::new(decoder),
            keys: RefCell::new(None),
            own: RefCell::new(None),
            effects: AudioEffects::new(),
            picture_ended: Cell::new(false),
            sound_only: false,
            volume: Cell::new(1.0),
            sound_remote: Cell::new(None),
        };
        let started = match (remote, decoder, codecs) {
            (Some((handle, path)), _, _) => {
                let hints = soft.info.video.as_ref().map(|v| v.hints).unwrap_or_default();
                *soft.picture.borrow_mut() = Picture::Remote(Box::new(Remote::new(handle, path, hints)));
                soft.which.set(path);
                true
            }
            (None, Decoder::WebCodecs, Some(codec)) => soft.start_codecs(&codec),
            _ => false,
        };
        if !started && !soft.start_wasm() {
            return None;
        }
        if ours_forced {
            soft.start_own_sound();
        }
        let stream = soft.info.video.as_ref()?;
        let (w, h) = stream.display_size();
        let media = MediaInfo {
            mime_type: Some(soft.info.container.mime(soft.info.webm).into()),
            frame_rate: stream.frame_rate,
            has_audio: has_sound || soft.own.borrow().is_some(),
            ..MediaInfo::new(soft.info.duration_us / 1000, w, h)
        };
        kompoz_platform_sys::system::log(&format!(
            "kompoz: media: {}x{} {:?} decoded by {}{}, {}",
            w,
            h,
            stream.codec,
            match soft.which.get() {
                Decoder::WebCodecs => "WebCodecs",
                Decoder::Wasm => "KompozR's decoder",
            },
            if matches!(*soft.picture.borrow(), Picture::Remote(_)) { " in the decoding worker" } else { "" },
            if has_sound {
                "its sound the browser's"
            } else if soft.own.borrow().is_some() {
                "its sound KompozR's"
            } else {
                "no sound played"
            }
        ));
        // (its tracks, then ready: ExoPlayer's onTracksChanged before STATE_READY)
        soft.listener.on_tracks_and_ready(soft.tracks(), media);
        Some(soft)
    }

    /// (stage 18) The session's sound (the file `info` tells of) decoded and played by KompozR alone — decoded by the
    /// decoding worker where `remote` is the sound it opened ([`open_remote_sound`]), else on the page's thread from
    /// the `bytes` the app holds —, the element `element` let go (its sound the browser can't play:
    /// [`super::sound_types`]). Told to `listener` as an engine's media are: its tracks, then ready. None: KompozR
    /// decodes none of its sounds.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_sound(
        remote: Option<u32>,
        bytes: Option<Arc<Vec<u8>>>,
        info: Demuxed,
        element: u32,
        state: (bool, f32, bool, bool),
        output: VideoOutput,
        listener: SessionListener,
    ) -> Option<Soft> {
        let (playing, rate, looping, to_key) = state;
        let clock = Arc::new(SoundClock::new(0, info.duration_us));
        clock.set_rate(rate as f64);
        clock.set_playing(playing);
        let soft = Soft {
            element,
            sound: Cell::new(false),
            clock,
            picture: RefCell::new(Picture::None),
            events: Arc::default(),
            listener,
            output,
            info,
            bytes,
            origin: None,
            key_wait: Cell::new(None),
            playing: Cell::new(playing),
            looping: Cell::new(looping),
            to_key: Cell::new(to_key),
            seek: Cell::new(None),
            first_shown: Cell::new(true),
            released: Cell::new(false),
            which: Cell::new(Decoder::Wasm),
            keys: RefCell::new(None),
            own: RefCell::new(None),
            effects: AudioEffects::new(),
            picture_ended: Cell::new(true),
            sound_only: true,
            volume: Cell::new(1.0),
            sound_remote: Cell::new(remote),
        };
        if !soft.start_own_sound() {
            if let Some(h) = soft.sound_remote.take() {
                sys::remote_drop(h);
            }
            return None;
        }
        sys::media_detach(element);
        let mime = soft.info.container.mime(soft.info.webm).replace("video/", "audio/");
        let media =
            MediaInfo { mime_type: Some(mime), has_audio: true, ..MediaInfo::new(soft.info.duration_us / 1000, 0, 0) };
        // (its tracks, then ready: ExoPlayer's onTracksChanged before STATE_READY)
        soft.listener.on_tracks_and_ready(soft.tracks(), media);
        Some(soft)
    }

    impl Soft {
        fn start_codecs(&self, codec: &str) -> bool {
            let Some(stream) = self.info.video.as_ref() else { return false };
            let Some(bytes) = self.bytes.clone() else { return false };
            let Some(source) = VideoDemuxer::open(Box::new(SharedBytes(bytes))) else { return false };
            let decoder = sys::codecs_new(codec, stream.width.max(1) as u32, stream.height.max(1) as u32);
            if decoder == 0 {
                return false;
            }
            *self.picture.borrow_mut() = Picture::Codecs(Box::new(Codecs {
                decoder,
                source,
                fed_end: false,
                to_key: true,
                seeking: Some(0),
                seeks: 0,
                ended_told: false,
                size: None,
                shown: 0,
                shown_us: None,
                passed_over: 0,
            }));
            self.which.set(Decoder::WebCodecs);
            true
        }

        fn start_wasm(&self) -> bool {
            let Some(bytes) = self.bytes.clone() else { return false };
            let Some(demuxer) = VideoDemuxer::open(Box::new(SharedBytes(bytes))) else { return false };
            let Some(stream) = demuxer.info().video.clone() else { return false };
            let Some(codec) = stream.codec.filter(|c| c.decodes()) else { return false };
            let decoder = match SoftwareVideoDecoder::new(codec, &stream.config, stream.hints, 0) {
                Ok(d) => d,
                Err(e) => {
                    kompoz_platform_sys::system::log(&format!("kompoz: media: KompozR's decoder of {codec:?}: {e}"));
                    return false;
                }
            };
            let events = self.events.clone();
            let video = SoftwareVideo::start(
                Box::new(demuxer),
                decoder,
                self.output.clone(),
                self.clock.clone() as Arc<dyn PresentationClock>,
                Box::new(move |e| events.lock().unwrap_or_else(|e| e.into_inner()).push(e)),
            );
            *self.picture.borrow_mut() = Picture::Wasm(Arc::new(video));
            self.which.set(Decoder::Wasm);
            true
        }

        /// (stage 18) The media's first sound KompozR decodes, played by KompozR from where the clock is (the element
        /// playing none): whether it plays. The decoding worker decodes it, reading the file by ranges (the sound it
        /// opened, or one opened now from where it reads the picture); the page's thread only where the module holds
        /// the file's bytes and the page has no worker.
        fn start_own_sound(&self) -> bool {
            if self.own.borrow().is_some() {
                return true;
            }
            let Some(stream) = self.info.sound.iter().find(|s| s.codec.is_some_and(|c| c.decodes())).cloned() else {
                return false;
            };
            let codec = stream.codec.expect("a codec");
            let remote = self.sound_remote.take().or_else(|| {
                let handle = self.origin.as_ref().map_or(0, |o| sys::remote_sound_new(o.source(), stream.id));
                (handle != 0).then_some(handle)
            });
            let (source, decoder, failed): (Box<dyn CodedSource>, _, _) = match (remote, self.bytes.clone()) {
                (Some(handle), _) => {
                    let failed = Arc::new(AtomicBool::new(false));
                    let source = RemoteSound { handle, failed: failed.clone() };
                    (Box::new(source), Ok(SoundDecoder::decoded(codec, stream.rate, stream.channels)), Some(failed))
                }
                (None, Some(bytes)) => {
                    let Some(source) = VideoDemuxer::open_sound(Box::new(SharedBytes(bytes)), stream.id) else {
                        return false;
                    };
                    (Box::new(source), SoundDecoder::new(codec, &stream.config, stream.rate, stream.channels), None)
                }
                (None, None) => {
                    kompoz_platform_sys::system::log(
                        "kompoz: media: no decoding worker for the sound KompozR would play",
                    );
                    return false;
                }
            };
            let Ok(decoder) = decoder else { return false };
            let at = self.clock.now_us().unwrap_or(0);
            let clock = Arc::new(MediaClock::new());
            clock.set_rate(f64::from_bits(self.clock.rate.load(Ordering::Acquire)));
            clock.set_position_us(at);
            clock.set_playing(self.playing.get());
            let events = Arc::new(Mutex::new(Vec::new()));
            let e = events.clone();
            let sound = SoftwareSound::start(
                source,
                decoder,
                SoundTiming { preroll_us: codec.preroll_us(), end_us: stream.end_us },
                clock.clone(),
                self.effects.clone(),
                SilenceSkipper::new(),
                SoundOutput::default(),
                SoundSettings {
                    volume: self.volume.get(),
                    speed: f64::from_bits(self.clock.rate.load(Ordering::Acquire)) as f32,
                    keep_pitch: true,
                },
                Box::new(move |ev| e.lock().unwrap_or_else(|e| e.into_inner()).push(ev)),
            );
            sound.seek(at);
            if self.playing.get() {
                sound.play();
            }
            *self.clock.own.lock().unwrap_or_else(|e| e.into_inner()) = Some(clock);
            let worker = failed.is_some();
            *self.own.borrow_mut() = Some(OwnSound { id: stream.id, sound, events, failed });
            kompoz_platform_sys::system::log(&format!(
                "kompoz: media: its sound ({}) KompozR's, decoded {}",
                codec.mime(),
                if worker { "in the decoding worker" } else { "on the page's thread" }
            ));
            true
        }

        /// The sound KompozR plays's turn: decoded, scheduled; what it told handled.
        fn tick_own_sound(&self) {
            // (the decoding worker couldn't decode it: no sound then)
            if self.own.borrow().as_ref().is_some_and(|o| o.failed.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)))
            {
                kompoz_platform_sys::system::log(
                    "kompoz: media: the decoding worker couldn't decode the sound KompozR plays",
                );
                if let Some(own) = self.own.borrow_mut().take() {
                    own.sound.release();
                }
                self.tell_tracks();
                if self.sound_only {
                    self.listener.on_error(
                        kompoz_media_engine::SessionErrorKind::Codec,
                        "the decoding worker couldn't decode the sound".to_string(),
                    );
                } else if self.picture_ended.get() {
                    self.media_ended();
                }
                return;
            }
            let events = {
                let own = self.own.borrow();
                let Some(own) = own.as_ref() else { return };
                own.sound.pump(BUDGET / 2);
                std::mem::take(&mut *own.events.lock().unwrap_or_else(|e| e.into_inner()))
            };
            for event in events {
                match event {
                    SoundEvent::Ended if self.picture_ended.get() => self.media_ended(),
                    SoundEvent::Error(e) => {
                        kompoz_platform_sys::system::log(&format!("kompoz: media: sound decoder: {e}"))
                    }
                    _ => {}
                }
            }
        }

        /// Whether the sound KompozR plays has ended (none: it has).
        fn own_sound_ended(&self) -> bool {
            self.own.borrow().as_ref().is_none_or(|o| o.sound.ended())
        }

        fn tell_tracks(&self) {
            self.listener.on_tracks(self.tracks());
        }

        /// Its tracks: the one KompozR plays chosen; the element's as it was.
        fn tracks(&self) -> Vec<MediaTrack> {
            let own = self.own.borrow().as_ref().map(|o| o.id);
            let sound = self.sound.get() || own.is_some();
            kompoz_media_engine::software_video::tracks_of(&self.info, own)
                .into_iter()
                .map(|mut t| {
                    if t.r#type == TrackType::AUDIO && own.is_none() {
                        t.playable = sound;
                        t.selected = sound && t.selected;
                    }
                    t
                })
                .collect()
        }

        /// A turn of the loop: the decoding's due work done, the frames due shown, what happened told. Whether it
        /// wants the next animation frame (playing, or a frame still to show).
        pub(crate) fn tick(&self) -> bool {
            if self.released.get() {
                return false;
            }
            let failed = {
                let mut picture = self.picture.borrow_mut();
                match &mut *picture {
                    Picture::Wasm(v) => {
                        v.pump(BUDGET);
                        false
                    }
                    Picture::Codecs(c) => {
                        let mut got = Vec::new();
                        let failed = c.pump(&*self.clock, &self.output, &mut got);
                        self.events.lock().unwrap_or_else(|e| e.into_inner()).extend(got);
                        failed
                    }
                    Picture::Remote(r) => {
                        // (a key-frame seek: the sound to the key frame once the worker found it)
                        if let Some(n) = self.key_wait.get()
                            && let Some(key) = sys::remote_key(r.handle, n as u32)
                        {
                            self.key_wait.set(None);
                            self.move_sound(key);
                        }
                        let mut got = Vec::new();
                        let failed = !r.failed && r.pump(&*self.clock, &self.output, &mut got);
                        self.events.lock().unwrap_or_else(|e| e.into_inner()).extend(got);
                        failed
                    }
                    Picture::None => false,
                }
            };
            if failed {
                self.fall_back();
            }
            self.tick_own_sound();
            let events: Vec<PresenterEvent> =
                std::mem::take(&mut *self.events.lock().unwrap_or_else(|e| e.into_inner()));
            for event in events {
                self.handle(event);
            }
            self.playing.get() || self.seek.get().is_some() || !self.first_shown.get()
        }

        /// WebCodecs failed (or the worker): KompozR's decoder from where the picture was — the worker's where
        /// WebCodecs failed there, else the page's thread's.
        fn fall_back(&self) {
            let at = self.displayed_us().or_else(|| self.clock.now_us()).unwrap_or(0);
            let was = std::mem::replace(&mut *self.picture.borrow_mut(), Picture::None);
            let worker = match &was {
                Picture::Remote(r) => Some(r.path),
                _ => None,
            };
            drop(was);
            let started = match (worker, &self.origin) {
                (Some(Decoder::WebCodecs), Some(origin)) => {
                    kompoz_platform_sys::system::log(
                        "kompoz: media: WebCodecs' decoder failed: KompozR's decoder goes on in the worker",
                    );
                    let handle = sys::remote_new(origin.source(), force_code(Some(Decoder::Wasm)), 0);
                    let hints = self.info.video.as_ref().map(|v| v.hints).unwrap_or_default();
                    if handle != 0 {
                        *self.picture.borrow_mut() =
                            Picture::Remote(Box::new(Remote::new(handle, Decoder::Wasm, hints)));
                        self.which.set(Decoder::Wasm);
                    }
                    handle != 0
                }
                _ => {
                    kompoz_platform_sys::system::log(
                        "kompoz: media: the decoder failed: KompozR's decoder goes on on the page's thread",
                    );
                    self.start_wasm()
                }
            };
            if started {
                // (a seek of the app's waiting goes on as this one)
                match self.seek.get() {
                    Some((_, target, key)) => {
                        let n = self.seek_picture(target, !key);
                        self.seek.set(Some((n, target, key)));
                    }
                    None => {
                        self.seek_picture(at, true);
                    }
                }
            } else {
                self.listener.on_error(
                    kompoz_media_engine::SessionErrorKind::Codec,
                    "the video's decoder failed, and KompozR has none for it".to_string(),
                );
            }
        }

        fn handle(&self, event: PresenterEvent) {
            match event {
                PresenterEvent::Size(w, h) => self.listener.on_video_size(w, h),
                PresenterEvent::Shown { pts_us, seek } => {
                    self.first_shown.set(true);
                    if let Some((n, target, to_key)) = self.seek.get()
                        && n == seek
                    {
                        self.seek.set(None);
                        let at = if to_key { pts_us } else { target };
                        if self.key_wait.get() == Some(seek) {
                            // (the worker's key frame shown before its time was told: the sound goes there now)
                            self.key_wait.set(None);
                            self.move_sound(at);
                        } else if !self.sound.get() {
                            self.clock.set_position_us(at);
                        }
                        self.listener.on_seek_completed(at / 1000);
                    }
                }
                PresenterEvent::Ended => {
                    self.first_shown.set(true);
                    // (with the sound, the element's end is the media's: told by its record)
                    if self.sound.get() || self.seek.get().is_some() {
                        return;
                    }
                    // (the sound KompozR plays: the media ends with the later of the two)
                    self.picture_ended.set(true);
                    if !self.own_sound_ended() {
                        return;
                    }
                    self.media_ended();
                }
                PresenterEvent::Error(e) => kompoz_platform_sys::system::log(&format!("kompoz: media: decoder: {e}")),
            }
        }

        /// The media has ended (on a clock of its own, or the sound KompozR plays): looped, or told.
        fn media_ended(&self) {
            if self.looping.get() {
                self.picture_ended.set(self.sound_only);
                self.clock.set_position_us(0);
                self.seek_picture(0, true);
                if let Some(own) = self.own.borrow().as_ref() {
                    own.sound.seek(0);
                }
                self.listener.on_looped();
                return;
            }
            self.playing.set(false);
            self.clock.set_playing(false);
            if let Some(own) = self.own.borrow().as_ref() {
                own.sound.pause();
            }
            if self.info.duration_us > 0 {
                self.clock.set_position_us(self.info.duration_us);
            }
            self.listener.on_ended();
        }

        /// The picture to `us` (exactly, or to the key frame before): the seek's number.
        fn seek_picture(&self, us: i64, exact: bool) -> u64 {
            match &mut *self.picture.borrow_mut() {
                Picture::Wasm(v) => v.seek(us, exact),
                Picture::Codecs(c) => c.seek(us, exact),
                Picture::Remote(r) => r.seek(us, exact),
                Picture::None => 0,
            }
        }

        /// The sound (or the clock) to `us`: where a seek of the picture went.
        fn move_sound(&self, us: i64) {
            if self.sound.get() {
                sys::media_seek(self.element, (us / 1000) as f64, false);
            } else {
                self.clock.set_position_us(us);
            }
            // (KompozR's own sound, where it plays it)
            if let Some(own) = self.own.borrow().as_ref() {
                own.sound.seek(us);
            }
        }

        /// What the element told (its `media` record), as this session takes it.
        pub(crate) fn record(&self, told: super::super::player::MediaRecord) {
            use super::super::player::MediaRecord as R;
            if self.released.get() || !self.sound.get() {
                return;
            }
            match told {
                R::Buffering(on) => self.listener.on_buffering(on),
                R::Looped => {
                    self.seek_picture(0, true);
                    self.listener.on_looped();
                }
                R::Ended => {
                    self.playing.set(false);
                    self.clock.set_playing(false);
                    self.listener.on_ended();
                }
                R::PausedByBrowser => {
                    self.playing.set(false);
                    self.clock.set_playing(false);
                    self.listener.on_paused_by_engine();
                }
                R::Error(_, message) => {
                    // (the browser plays none of it: KompozR's, else the picture alone, on a clock of its own)
                    kompoz_platform_sys::system::log(&format!("kompoz: media: the element plays no sound ({message})"));
                    self.clock.lose_element();
                    self.sound.set(false);
                    self.start_own_sound();
                    self.tell_tracks();
                }
                R::Cues(cues) => self.listener.on_cues(cues),
                R::Metadata(m) => self.listener.on_timed_metadata(m),
                R::Ready(_) | R::Seeked(_) | R::Resize(..) | R::Tracks(_) | R::PictureInPicture(_) | R::Done => {}
            }
        }

        /// Whether the element plays the sound (what it is told of the sound goes to it).
        pub(crate) fn sound(&self) -> bool {
            self.sound.get()
        }

        pub(crate) fn play(&self) {
            self.playing.set(true);
            self.clock.set_playing(true);
            if self.sound.get() {
                sys::media_play(self.element);
            }
            if let Some(own) = self.own.borrow().as_ref() {
                own.sound.play();
            }
            self.wake();
        }

        pub(crate) fn pause(&self) {
            self.playing.set(false);
            self.clock.set_playing(false);
            if self.sound.get() {
                sys::media_pause(self.element);
            }
            if let Some(own) = self.own.borrow().as_ref() {
                own.sound.pause();
            }
            self.wake();
        }

        fn wake(&self) {
            if let Picture::Wasm(v) = &*self.picture.borrow() {
                v.wake();
            }
            sys::request_frame();
        }

        pub(crate) fn seek_to(&self, ms: i64) {
            let us = ms.max(0).saturating_mul(1000);
            let us = if self.info.duration_us > 0 { us.min(self.info.duration_us) } else { us };
            let to_key = self.to_key.get();
            self.picture_ended.set(self.sound_only);
            if self.sound_only {
                // (no picture: the sound goes on from there, nothing to wait for)
                self.move_sound(us);
                self.listener.on_seek_completed(us / 1000);
                self.wake();
                return;
            }
            // (the worker's: the picture to the key frame, the sound following once its time is known)
            if to_key && matches!(*self.picture.borrow(), Picture::Remote(_)) {
                let n = self.seek_picture(us, false);
                self.seek.set(Some((n, us, true)));
                self.key_wait.set(Some(n));
                self.wake();
                return;
            }
            self.key_wait.set(None);
            // (to the key frame: its time found first, the sound and the picture both going there)
            let us = if to_key { self.key_frame_before(us) } else { us };
            self.move_sound(us);
            let n = self.seek_picture(us, true);
            self.seek.set(Some((n, us, false)));
            self.wake();
        }

        /// The time of the key frame at or before `us` (`us` where none is known).
        fn key_frame_before(&self, us: i64) -> i64 {
            let mut keys = self.keys.borrow_mut();
            if keys.is_none()
                && let Some(bytes) = self.bytes.clone()
            {
                *keys = VideoDemuxer::open(Box::new(SharedBytes(bytes)));
            }
            keys.as_mut().and_then(|d| d.seek(us)).map_or(us, |k| k.clamp(0, us))
        }

        pub(crate) fn set_seek_to_key(&self, to_key: bool) {
            self.to_key.set(to_key);
        }

        pub(crate) fn set_rate(&self, rate: f32) {
            self.clock.set_rate(rate as f64);
            if self.sound.get() {
                sys::media_set(self.element, 1, rate as f64);
            }
            if let Some(own) = self.own.borrow().as_ref() {
                own.sound.set_speed(rate, true);
            }
            self.wake();
        }

        /// (stage 20) The session's tap, fed by the sound KompozR plays (the element's has its own graph's).
        pub(crate) fn set_audio_tap(&self, tap: Arc<AudioTap>) {
            self.effects.set_tap(tap);
        }

        /// (stage 21) The output device of the sound KompozR plays (its deviceId; none: the default).
        pub(crate) fn set_audio_device(&self, device: Option<String>) {
            if let Some(own) = self.own.borrow().as_ref() {
                own.sound.set_preferred_device(device);
            }
        }

        /// (stage 18) The volume of the sound KompozR plays (the element's is set by the session).
        pub(crate) fn set_volume(&self, volume: f32) {
            self.volume.set(volume);
            if let Some(own) = self.own.borrow().as_ref() {
                own.sound.set_volume(volume);
            }
        }

        pub(crate) fn set_looping(&self, looping: bool) {
            self.looping.set(looping);
            if self.sound.get() {
                sys::media_set(self.element, 2, looping as u32 as f64);
            }
        }

        pub(crate) fn position_ms(&self) -> i64 {
            self.clock.now_us().unwrap_or(0) / 1000
        }

        fn displayed_us(&self) -> Option<i64> {
            match &*self.picture.borrow() {
                Picture::Wasm(v) => v.displayed_us(),
                Picture::Codecs(c) => c.shown_us,
                Picture::Remote(r) => r.shown_us,
                Picture::None => None,
            }
        }

        pub(crate) fn displayed_frame_ms(&self) -> Option<i64> {
            self.displayed_us().map(|us| us / 1000)
        }

        pub(crate) fn stats(&self) -> PlaybackStats {
            let (shown, dropped) = match &*self.picture.borrow() {
                Picture::Wasm(v) => {
                    let s = v.stats();
                    (s.shown, s.dropped)
                }
                Picture::Codecs(c) => c.stats(),
                Picture::Remote(r) => r.stats(),
                Picture::None => (0, 0),
            };
            PlaybackStats { rendered_frames: shown as i64, dropped_frames: dropped as i64, buffered_ahead_ms: 0 }
        }

        /// The decoding stopped, its decoder and frames let go of (the element is the session's to drop).
        pub(crate) fn release(&self) {
            if self.released.replace(true) {
                return;
            }
            self.clock.set_playing(false);
            let picture = std::mem::replace(&mut *self.picture.borrow_mut(), Picture::None);
            if let Picture::Wasm(v) = &picture {
                v.release();
            }
            drop(picture);
            if let Some(own) = self.own.borrow_mut().take() {
                own.sound.release();
            }
        }
    }

    /// (stage 18) The picture of an adaptive stream's video decoded by KompozR (media_stream's player feeding the
    /// decoding worker its segments: a codec the browser's Media Source Extensions take no buffer of, or the mode
    /// preferring KompozR's), shown against the element's time where it plays the stream's sound (its audio
    /// rendition's buffer), else a clock of its own — the session's play, pause, seeks and rate then this one's.
    pub(crate) struct StreamPicture {
        remote: RefCell<Remote>,
        clock: Arc<SoundClock>,
        /// Whether the element plays the sound (its time the picture's): no longer once it failed to.
        sound: Cell<bool>,
        /// The element failed to play the stream's sound: its lane no longer fed.
        sound_lost: Cell<bool>,
        output: VideoOutput,
        listener: SessionListener,
        duration_us: Cell<i64>,
        playing: Cell<bool>,
        looping: Cell<bool>,
        /// A seek of the app's waiting for its first frame: its number and where it went.
        seek: Cell<Option<(u64, i64)>>,
        first_shown: Cell<bool>,
        ready_told: Cell<bool>,
    }

    impl StreamPicture {
        /// A stream's picture decoded by the worker's fed stream `handle`; `element` the session's (its sound's
        /// where `sound`).
        pub(crate) fn new(
            handle: u32,
            path: Decoder,
            element: u32,
            sound: bool,
            output: VideoOutput,
            listener: SessionListener,
            duration_us: i64,
        ) -> StreamPicture {
            let clock = Arc::new(SoundClock::new(if sound { element } else { 0 }, duration_us));
            StreamPicture {
                remote: RefCell::new(Remote::new(handle, path, StreamHints::default())),
                clock,
                sound: Cell::new(sound),
                sound_lost: Cell::new(false),
                output,
                listener,
                duration_us: Cell::new(duration_us),
                playing: Cell::new(false),
                looping: Cell::new(false),
                seek: Cell::new(None),
                first_shown: Cell::new(false),
                ready_told: Cell::new(false),
            }
        }

        /// The picture's size, once a frame told it.
        pub(crate) fn size(&self) -> Option<(i32, i32)> {
            self.remote.borrow().size
        }

        /// The worker's stream's handle (the stream player feeds it).
        pub(crate) fn handle(&self) -> u32 {
            self.remote.borrow().handle
        }

        /// Whether the element plays the sound (else this picture's clock is the session's).
        pub(crate) fn sound(&self) -> bool {
            self.sound.get()
        }

        /// Whether the element failed to play the stream's sound (its lane no longer fed).
        pub(crate) fn sound_lost(&self) -> bool {
            self.sound_lost.get()
        }

        /// The element failed to play the stream's sound (a browser with no sound output fails a media of sound
        /// alone — Firefox's `OnMediaSinkAudioError` —, as its buffers are only the sound's): the picture goes on
        /// alone, on a clock of its own from the frame it shows (a failed element's time isn't the picture's),
        /// playing as the session asked it to, at `rate`; the session's play, pause, seeks and rate then this one's,
        /// its end told by it. Whether it plays.
        pub(crate) fn lose_sound(&self, rate: f32, looping: bool) -> bool {
            if !self.sound.replace(false) {
                return self.playing.get();
            }
            self.sound_lost.set(true);
            let shown = self.remote.borrow().shown_us;
            self.clock.lose_element();
            if let Some(us) = shown {
                self.clock.set_position_us(us);
            }
            self.clock.set_rate(rate as f64);
            self.looping.set(looping);
            self.clock.set_playing(self.playing.get());
            // (an end the worker told while the element had the sound was the element's to tell: told again now)
            self.remote.borrow_mut().ended_told = false;
            // (an element that failed before it was ready never told it: the picture does, once it knows its size)
            if let Some((w, h)) = self.size()
                && !self.ready_told.replace(true)
            {
                let media = MediaInfo { has_audio: false, ..MediaInfo::new(self.duration_us.get() / 1000, w, h) };
                self.listener.on_ready(media);
            }
            sys::request_frame();
            self.playing.get()
        }

        /// The element told the session it is ready (the picture's size its): the picture tells it no more.
        pub(crate) fn element_ready(&self) {
            self.ready_told.set(true);
        }

        /// A turn: the frame due shown, what happened told. Whether it wants the next animation frame.
        pub(crate) fn tick(&self) -> bool {
            let mut events = Vec::new();
            let failed = self.remote.borrow_mut().pump(&*self.clock, &self.output, &mut events);
            if failed {
                self.listener.on_error(
                    kompoz_media_engine::SessionErrorKind::Codec,
                    "KompozR's decoder of the stream's video failed".to_string(),
                );
                self.playing.set(false);
                self.clock.set_playing(false);
                return false;
            }
            for e in events {
                match e {
                    PresenterEvent::Size(w, h) => {
                        // (no sound: the element never gets ready — the picture tells it)
                        if !self.sound.get() && !self.ready_told.replace(true) {
                            let media =
                                MediaInfo { has_audio: false, ..MediaInfo::new(self.duration_us.get() / 1000, w, h) };
                            self.listener.on_ready(media);
                        }
                        self.listener.on_video_size(w, h);
                    }
                    PresenterEvent::Shown { pts_us, seek } => {
                        self.first_shown.set(true);
                        if let Some((n, at)) = self.seek.get()
                            && n == seek
                        {
                            self.seek.set(None);
                            if !self.sound.get() {
                                self.clock.set_position_us(at);
                                self.listener.on_seek_completed(at / 1000);
                            }
                        }
                        let _ = pts_us;
                    }
                    PresenterEvent::Ended => {
                        if self.sound.get() || self.seek.get().is_some() {
                            continue;
                        }
                        if self.looping.get() {
                            self.seek_to(0, true);
                            self.listener.on_looped();
                            continue;
                        }
                        self.playing.set(false);
                        self.clock.set_playing(false);
                        self.listener.on_ended();
                    }
                    PresenterEvent::Error(e) => {
                        kompoz_platform_sys::system::log(&format!("kompoz: media: decoder: {e}"))
                    }
                }
            }
            self.playing.get() || self.sound.get() || self.seek.get().is_some() || !self.first_shown.get()
        }

        /// The picture to `us` (exactly, or the key frame before): the stream player feeds it from there.
        pub(crate) fn seek_to(&self, us: i64, exact: bool) {
            let n = self.remote.borrow_mut().seek(us, exact);
            self.seek.set(Some((n, us)));
            if !self.sound.get() {
                self.clock.set_position_us(us);
            }
            sys::request_frame();
        }

        pub(crate) fn play(&self) {
            self.playing.set(true);
            self.clock.set_playing(true);
            sys::request_frame();
        }

        pub(crate) fn pause(&self) {
            self.playing.set(false);
            self.clock.set_playing(false);
        }

        /// The session played or paused while the element plays the sound (its time the picture's): kept, for the
        /// picture to go on as asked should the element fail to.
        pub(crate) fn asked_to_play(&self, playing: bool) {
            self.playing.set(playing);
        }

        pub(crate) fn set_rate(&self, rate: f32) {
            self.clock.set_rate(rate as f64);
        }

        pub(crate) fn set_looping(&self, looping: bool) {
            self.looping.set(looping);
        }

        /// The time the picture follows, µs.
        pub(crate) fn position_us(&self) -> i64 {
            self.clock.now_us().unwrap_or(0)
        }

        pub(crate) fn displayed_frame_ms(&self) -> Option<i64> {
            self.remote.borrow().shown_us.map(|us| us / 1000)
        }

        pub(crate) fn stats(&self) -> PlaybackStats {
            let (shown, dropped) = self.remote.borrow().stats();
            PlaybackStats { rendered_frames: shown as i64, dropped_frames: dropped as i64, buffered_ahead_ms: 0 }
        }
    }

    /// The frame at `us` of a file's bytes (or its key frame nearest it, by `mode`) decoded by KompozR's decoders,
    /// fitted to `max` (a thumbnail).
    pub(crate) fn decode_thumbnail(
        bytes: Arc<Vec<u8>>,
        us: i64,
        mode: kompoz_media_engine::SeekMode,
        max: i32,
    ) -> Option<VideoFrame> {
        let frame = kompoz_media_engine::software_video::decode_frame(Box::new(SharedBytes(bytes)), us, mode)?;
        let (w, h) = super::fit(frame.width, frame.height, max);
        if (w, h) == (frame.width, frame.height) {
            return Some(frame);
        }
        Some(VideoFrame::new(w, h, super::shrink(&frame.rgba, frame.width, frame.height, w, h)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_strings_as_webcodecs_names_them() {
        // (a VP9 key frame of profile 0: marker 2, profile 0, shown, key, …, the sync code)
        let vp9_p0 = [0b1000_0010, 0x49, 0x83, 0x42, 0];
        assert_eq!(codec_string(VideoCodec::Vp9, &[], &vp9_p0).as_deref(), Some("vp09.00.10.08"));
        // (profile 2: low bit 0, high bit 1; ten_or_twelve_bit 0: 10 bits)
        let vp9_p2 = [0b1001_0010, 0x49, 0x83, 0x42, 0];
        assert_eq!(codec_string(VideoCodec::Vp9, &[], &vp9_p2).as_deref(), Some("vp09.02.10.10"));
        assert_eq!(codec_string(VideoCodec::Vp8, &[], &[]).as_deref(), Some("vp8"));
        // (av1C: Main, level 8 (4.0), Main tier, 10 bits)
        assert_eq!(codec_string(VideoCodec::Av1, &[0x81, 0x08, 0x40, 0], &[]).as_deref(), Some("av01.0.08M.10"));
        assert_eq!(codec_string(VideoCodec::Av1, &[0x81, 0x2d, 0x80, 0], &[]).as_deref(), Some("av01.1.13H.08"));
        assert_eq!(codec_string(VideoCodec::Av1, &[], &[]).as_deref(), Some("av01.0.08M.08"));
        assert_eq!(codec_string(VideoCodec::Theora, &[], &[]), None);
    }

    #[test]
    fn the_element_is_asked_of_the_container_and_the_codec() {
        assert_eq!(
            element_types(Container::Matroska, true, VideoCodec::Vp9, Some("vp09.00.10.08")),
            ["video/webm; codecs=\"vp09.00.10.08\""]
        );
        assert_eq!(
            element_types(Container::Matroska, false, VideoCodec::Av1, None),
            ["video/x-matroska; codecs=\"av01.0.08M.08\"", "video/webm; codecs=\"av01.0.08M.08\""]
        );
        assert_eq!(element_types(Container::Ogg, false, VideoCodec::Theora, None), ["video/ogg; codecs=\"theora\""]);
        assert!(element_types(Container::Ivf, false, VideoCodec::Vp8, Some("vp8")).is_empty());
    }

    #[test]
    fn ours_where_the_mode_says() {
        use ExtensionRendererMode as M;
        assert!(uses_ours(M::ON, Some(VideoCodec::Theora), false));
        assert!(!uses_ours(M::ON, Some(VideoCodec::Vp9), true));
        assert!(uses_ours(M::PREFER, Some(VideoCodec::Vp9), true));
        assert!(!uses_ours(M::OFF, Some(VideoCodec::Theora), false));
        assert!(!uses_ours(M::PREFER, None, false));
    }

    #[test]
    fn what_a_decoder_of_the_browsers_showed() {
        assert_eq!(Shown::of(40_000.0), Shown::Frame(40_000));
        assert_eq!(Shown::of(0.0), Shown::Frame(0));
        assert_eq!(Shown::of(-1.0), Shown::Nothing);
        assert_eq!(Shown::of(-2.0), Shown::End);
        assert_eq!(Shown::of(-3.0), Shown::Failed);
        assert_eq!(forced_decoder(Some("wasm")), Some(Decoder::Wasm));
        assert_eq!(forced_decoder(Some("webcodecs")), Some(Decoder::WebCodecs));
        assert_eq!(forced_decoder(Some("")), None);
    }

    #[test]
    fn thumbnails_fitted_and_shrunk() {
        assert_eq!(fit(480, 270, 160), (160, 90));
        assert_eq!(fit(100, 50, 160), (100, 50));
        assert_eq!(fit(90, 160, 80), (45, 80));
        // (2 × 2 of white and black to 1 × 1: their mean)
        let rgba = [255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255];
        assert_eq!(shrink(&rgba, 2, 2, 1, 1), [127, 127, 127, 255]);
        let mut bytes = SharedBytes(Arc::new(vec![1, 2, 3]));
        let mut buf = [0; 4];
        assert_eq!(bytes.read_at(1, &mut buf), 2);
        assert_eq!(&buf[..2], &[2, 3]);
        assert_eq!(bytes.read_at(9, &mut buf), 0);
    }
}
