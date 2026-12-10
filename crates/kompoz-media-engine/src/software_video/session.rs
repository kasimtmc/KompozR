//! An engine of KompozR's own: its demuxer, its decoders and a clock of its own, where the platform can't open a
//! container at all (the headless platform; the fallback of the platforms whose system reads no Ogg or WebM). The
//! picture only: KompozR has no audio decoders, so a media's sound tracks are listed as not playable and the picture
//! follows the session's own clock.

use super::demux::{Demuxed, VideoDemuxer};
use super::presenter::{PresenterEvent, SoftwareVideo, WallClock};
use super::{SoftwareVideoDecoder, VideoCodec};
use crate::engine::{
    EngineConfig, FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener,
    VideoFrame, VideoOutput,
};
use crate::types::{ExtensionRendererMode, MediaTrack, PlaybackStats, SeekMode, TrackType};
use kompoz_graphics::video::container::ByteSource;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Where a session's file comes from: its bytes, read at will (none: the URI can't be read this way).
pub type SourceOpener =
    Arc<dyn Fn(&str, &BTreeMap<String, String>) -> Option<Box<dyn ByteSource + Send>> + Send + Sync>;

/// The engine of KompozR's own (module docs).
#[derive(Clone)]
pub struct SoftwareEngine {
    opener: SourceOpener,
    mode: ExtensionRendererMode,
}

impl std::fmt::Debug for SoftwareEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SoftwareEngine({:?})", self.mode)
    }
}

impl SoftwareEngine {
    /// An engine for `config` reading files (paths and `file:` URIs) and, where the platform has an HTTP client
    /// ([`media_http`](crate::http::media_http)), HTTP(S) by ranges.
    pub fn new(config: &EngineConfig) -> SoftwareEngine {
        SoftwareEngine::with_opener(config, Arc::new(open_uri))
    }

    /// An engine reading through `opener` (the web: a fetched file's bytes).
    pub fn with_opener(config: &EngineConfig, opener: SourceOpener) -> SoftwareEngine {
        SoftwareEngine { opener, mode: config.extension_renderer_mode }
    }

    /// Whether this engine plays a file: a container it reads whose video KompozR decodes (none: not looked into).
    pub fn plays_file(source: Box<dyn ByteSource + Send>) -> bool {
        VideoDemuxer::open(source)
            .and_then(|d| d.info().video.as_ref().and_then(|v| v.codec))
            .is_some_and(VideoCodec::decodes)
    }
}

/// A file or an HTTP(S) URL, read by ranges.
fn open_uri(uri: &str, headers: &BTreeMap<String, String>) -> Option<Box<dyn ByteSource + Send>> {
    if let Some(path) = crate::http::local_path(uri) {
        return Some(Box::new(std::fs::File::open(path).ok()?));
    }
    if uri.starts_with("http://") || uri.starts_with("https://") {
        return HttpSource::open(uri, headers).map(|s| Box::new(s) as Box<dyn ByteSource + Send>);
    }
    None
}

/// An HTTP resource read by ranges, a few blocks of it kept.
struct HttpSource {
    url: String,
    headers: Vec<(String, String)>,
    len: u64,
    blocks: Vec<(u64, Vec<u8>)>,
}

const BLOCK: u64 = 1 << 20;

impl HttpSource {
    fn open(url: &str, headers: &BTreeMap<String, String>) -> Option<HttpSource> {
        let client = crate::http::media_http()?;
        let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let r = client.get(url, &headers, Some((0, Some(BLOCK - 1)))).ok().filter(|r| r.ok())?;
        let len = r.total_length.unwrap_or(r.body.len() as u64);
        Some(HttpSource { url: url.into(), headers, len, blocks: vec![(0, r.body)] })
    }

    fn block(&mut self, index: u64) -> Option<&[u8]> {
        if let Some(i) = self.blocks.iter().position(|b| b.0 == index) {
            let b = self.blocks.remove(i);
            self.blocks.push(b);
        } else {
            let first = index * BLOCK;
            let last = (first + BLOCK).min(self.len).checked_sub(1)?;
            let client = crate::http::media_http()?;
            let r = client.get(&self.url, &self.headers, Some((first, Some(last)))).ok().filter(|r| r.ok())?;
            if self.blocks.len() >= 8 {
                self.blocks.remove(0);
            }
            self.blocks.push((index, r.body));
        }
        self.blocks.last().map(|b| b.1.as_slice())
    }
}

impl ByteSource for HttpSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let mut n = 0;
        while n < buf.len() {
            let pos = at + n as u64;
            if pos >= self.len {
                break;
            }
            let Some(block) = self.block(pos / BLOCK) else { break };
            let off = (pos % BLOCK) as usize;
            let Some(rest) = block.get(off..) else { break };
            if rest.is_empty() {
                break;
            }
            let k = rest.len().min(buf.len() - n);
            buf[n..n + k].copy_from_slice(&rest[..k]);
            n += k;
        }
        n
    }
}

/// The tracks as the contract lists them: the video (playable where KompozR decodes it), the sound and subtitles
/// (not played by this engine).
pub fn tracks_of(info: &Demuxed) -> Vec<MediaTrack> {
    info.tracks
        .iter()
        .map(|t| {
            let chosen = info.video.as_ref().is_some_and(|v| v.id == t.id) && t.kind == TrackType::VIDEO;
            let playable = chosen && info.video.as_ref().and_then(|v| v.codec).is_some_and(VideoCodec::decodes);
            MediaTrack {
                id: format!("{}", t.id),
                r#type: t.kind,
                label: t.label.clone(),
                language: t.language.clone(),
                width: t.width,
                height: t.height,
                bitrate: 0,
                selected: chosen,
                playable,
                sample_mime_type: t.mime.clone(),
            }
        })
        .collect()
}

impl PlaybackEngine for SoftwareEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        let session = Rc::new(SoftwareSession {
            shared: Arc::new(Mutex::new(Shared::default())),
            clock: Arc::new(WallClock::new()),
            output: VideoOutput::new(),
        });
        let (opener, uri, headers) = (Arc::clone(&self.opener), uri.to_string(), headers.clone());
        let (shared, clock, output) = (Arc::clone(&session.shared), Arc::clone(&session.clock), session.output.clone());
        let mode = self.mode;
        let work = move || open_session(&opener, &uri, &headers, mode, listener, &shared, clock, output);
        if cfg!(target_family = "wasm") {
            work();
        } else {
            std::thread::Builder::new().name("kompoz-video-open".into()).spawn(work).ok();
        }
        session
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        let opener = Arc::clone(&self.opener);
        Some(Arc::new(move |uri, position_ms, headers| {
            let source = opener(uri, headers)?;
            decode_frame(source, position_ms.max(0) * 1000)
        }))
    }
}

/// The frame shown at `us` of a file, made RGBA on the CPU (a thumbnail), if KompozR decodes its video.
pub fn decode_frame(source: Box<dyn ByteSource + Send>, us: i64) -> Option<VideoFrame> {
    use super::presenter::{CodedSource, SourceNext};
    let mut demuxer = VideoDemuxer::open(source)?;
    let stream = demuxer.info().video.clone()?;
    let mut decoder = SoftwareVideoDecoder::new(stream.codec?, &stream.config, stream.hints, 0).ok()?;
    demuxer.seek(us);
    let mut out = Vec::new();
    let mut last = None;
    let mut started = false;
    let mut done = false;
    for _ in 0..100_000 {
        match demuxer.next() {
            SourceNext::Frame(f) => {
                if !started && !f.key {
                    continue;
                }
                started = true;
                let _ = decoder.decode(&f.data, f.pts_us, &mut out);
            }
            SourceNext::Pending => continue,
            SourceNext::End => {
                decoder.drain(&mut out);
                if out.is_empty() {
                    break;
                }
            }
        }
        for f in out.drain(..) {
            // (the frame on screen at `us`: the last one at or before it, the first after it where none is)
            if f.pts_us > us && last.is_some() {
                done = true;
                break;
            }
            let past = f.pts_us >= us;
            last = Some(f);
            if past {
                done = true;
                break;
            }
        }
        if done {
            break;
        }
    }
    let frame = last?.frame;
    let (w, h, rgba) = kompoz_graphics::video::cpu::to_rgba(&frame, kompoz_graphics::video::cpu::SdrTarget::default())?;
    Some(VideoFrame::new(w, h, rgba))
}

#[derive(Default)]
struct Shared {
    listener: Option<SessionListener>,
    video: Option<Arc<SoftwareVideo>>,
    released: bool,
    ready: bool,
    playing: bool,
    duration_us: i64,
    /// The seek waiting for its first frame: its number, where it was asked to, whether to the key frame before.
    seek: Option<(u64, i64, bool)>,
    mode: SeekMode,
}

/// A session of the engine of KompozR's own.
struct SoftwareSession {
    shared: Arc<Mutex<Shared>>,
    clock: Arc<WallClock>,
    output: VideoOutput,
}

fn lock(m: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[allow(clippy::too_many_arguments)]
fn open_session(
    opener: &SourceOpener,
    uri: &str,
    headers: &BTreeMap<String, String>,
    mode: ExtensionRendererMode,
    listener: SessionListener,
    shared: &Arc<Mutex<Shared>>,
    clock: Arc<WallClock>,
    output: VideoOutput,
) {
    let fail = |kind, message: String| {
        let s = lock(shared);
        if !s.released {
            listener.on_error(kind, message);
        }
    };
    let Some(source) = opener(uri, headers) else {
        return fail(SessionErrorKind::Source, format!("{uri}: can't be read"));
    };
    let Some(demuxer) = VideoDemuxer::open(source) else {
        return fail(SessionErrorKind::Source, "format not supported: not a container KompozR reads".into());
    };
    let info = demuxer.info().clone();
    let Some(stream) = info.video.clone() else {
        return fail(SessionErrorKind::Codec, "format not supported: no video KompozR decodes".into());
    };
    let codec = match stream.codec.filter(|c| c.decodes()) {
        Some(c) if mode != ExtensionRendererMode::OFF => c,
        _ => {
            let what = info.tracks.iter().find(|t| t.id == stream.id).and_then(|t| t.mime.clone());
            let what = what.unwrap_or_else(|| "an unknown format".into());
            return fail(SessionErrorKind::Codec, format!("format not supported: no decoder for the video ({what})"));
        }
    };
    let decoder = match SoftwareVideoDecoder::new(codec, &stream.config, stream.hints, 0) {
        Ok(d) => d,
        Err(e) => return fail(SessionErrorKind::Codec, e),
    };
    clock.set_end_us((info.duration_us > 0).then_some(info.duration_us));
    let events = {
        let (shared, listener, clock) = (Arc::clone(shared), listener.clone(), Arc::clone(&clock));
        move |event: PresenterEvent| {
            let mut s = lock(&shared);
            if s.released {
                return;
            }
            match event {
                PresenterEvent::Size(w, h) => listener.on_video_size(w, h),
                PresenterEvent::Shown { pts_us, seek } => {
                    if let Some((n, target, to_key)) = s.seek
                        && n == seek
                    {
                        s.seek = None;
                        let at = if to_key { pts_us } else { target };
                        clock.set_position_us(at);
                        listener.on_seek_completed(at / 1000);
                    }
                }
                PresenterEvent::Ended => {
                    if s.seek.is_none() {
                        clock.set_playing(false);
                        if s.duration_us > 0 {
                            clock.set_position_us(s.duration_us);
                        }
                        listener.on_ended();
                    }
                }
                PresenterEvent::Error(e) => {
                    crate::util::TaggedLogger::new("SoftwareVideo").w(|| format!("decoder: {e}"));
                }
            }
        }
    };
    let video = Arc::new(SoftwareVideo::start(Box::new(demuxer), decoder, output, clock.clone(), Box::new(events)));
    let (w, h) = stream.display_size();
    let media = MediaInfo {
        mime_type: Some(info.container.mime(info.webm).into()),
        frame_rate: stream.frame_rate,
        has_audio: false,
        ..MediaInfo::new(info.duration_us / 1000, w, h)
    };
    let mut s = lock(shared);
    if s.released {
        drop(s);
        video.release();
        return;
    }
    s.duration_us = info.duration_us;
    s.ready = true;
    clock.set_playing(s.playing);
    s.video = Some(Arc::clone(&video));
    s.listener = Some(listener.clone());
    listener.on_tracks(tracks_of(&info));
    listener.on_ready(media);
    #[cfg(target_family = "wasm")]
    pumped::add(&video);
}

impl PlaybackSession for SoftwareSession {
    fn play(&self) {
        let mut s = lock(&self.shared);
        s.playing = true;
        if s.ready {
            self.clock.set_playing(true);
        }
        if let Some(v) = &s.video {
            v.wake();
        }
    }

    fn pause(&self) {
        let mut s = lock(&self.shared);
        s.playing = false;
        self.clock.set_playing(false);
        if let Some(v) = &s.video {
            v.wake();
        }
    }

    fn seek_to(&self, position_ms: i64) {
        let mut s = lock(&self.shared);
        let us = position_ms.max(0).saturating_mul(1000);
        let us = if s.duration_us > 0 { us.min(s.duration_us) } else { us };
        self.clock.set_position_us(us);
        let to_key = s.mode == SeekMode::CLOSEST_SYNC;
        if let Some(v) = s.video.clone() {
            let n = v.seek(us, !to_key);
            s.seek = Some((n, us, to_key));
        } else if let Some(l) = &s.listener {
            l.on_seek_completed(position_ms);
        }
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        lock(&self.shared).mode = mode;
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, _: f32) {}

    fn set_rate(&self, rate: f32) {
        self.clock.set_rate(f64::from(rate));
        if let Some(v) = &lock(&self.shared).video {
            v.wake();
        }
    }

    fn position_ms(&self) -> i64 {
        self.clock.position_us() / 1000
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        lock(&self.shared).video.as_ref()?.displayed_us().map(|us| us / 1000)
    }

    fn stats(&self) -> PlaybackStats {
        let Some(v) = lock(&self.shared).video.clone() else { return PlaybackStats::default() };
        let st = v.stats();
        PlaybackStats { rendered_frames: st.shown as i64, dropped_frames: st.dropped as i64, buffered_ahead_ms: 0 }
    }

    fn video_output(&self) -> Option<VideoOutput> {
        Some(self.output.clone())
    }

    fn release(&self) {
        let video = {
            let mut s = lock(&self.shared);
            s.released = true;
            s.listener = None;
            s.video.take()
        };
        if let Some(v) = video {
            v.release();
        }
        self.clock.set_playing(false);
    }
}

/// The web's decoding, pumped by the platform's loop (a module there has no threads).
#[cfg(target_family = "wasm")]
pub(crate) mod pumped {
    use super::SoftwareVideo;
    use std::sync::{Arc, Weak};

    kompoz_runtime::tls::thread_local! {
        static LIVE: std::cell::RefCell<Vec<Weak<SoftwareVideo>>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    pub(crate) fn add(video: &Arc<SoftwareVideo>) {
        LIVE.with(|l| l.borrow_mut().push(Arc::downgrade(video)));
    }

    /// Runs the decoding of every session for up to `budget` each.
    pub fn pump(budget: std::time::Duration) {
        let live: Vec<Arc<SoftwareVideo>> = LIVE.with(|l| {
            let mut l = l.borrow_mut();
            l.retain(|w| w.strong_count() > 0);
            l.iter().filter_map(Weak::upgrade).collect()
        });
        for v in live {
            v.pump(budget);
        }
    }
}

/// Runs the decoding of every session of KompozR's own decoders for up to `budget` each: the web platform's loop
/// calls it at each animation frame (a module there has no threads). Nothing elsewhere.
pub fn pump(budget: std::time::Duration) {
    #[cfg(target_family = "wasm")]
    pumped::pump(budget);
    #[cfg(not(target_family = "wasm"))]
    let _ = budget;
}
