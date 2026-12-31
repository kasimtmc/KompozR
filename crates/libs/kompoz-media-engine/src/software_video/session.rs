//! An engine of KompozR's own: its demuxer, its decoders, the platform's sound output, where the platform can't open
//! a container at all (the headless platform; the fallback of the platforms whose system reads no Ogg or WebM). The
//! picture follows the sound heard (the sound is the master clock, as ExoPlayer's); a media without sound KompozR
//! decodes (AAC, AC-3: the platform's) shows its picture on a clock of its own, its sound tracks listed as not
//! playable.

use super::demux::{Demuxed, VideoDemuxer};
use super::presenter::{PresentationClock, PresenterEvent, SoftwareVideo};
use super::sound::{
    MediaClock, NextSound, SoftwareSound, SoundCodec, SoundDecoder, SoundEvent, SoundOutput, SoundSettings, SoundTiming,
};
use super::{SoftwareVideoDecoder, VideoCodec};
use crate::audio::{AudioEffects, AudioTap, SilenceSkipper};
use crate::engine::{
    EngineConfig, FrameDecoder, MediaInfo, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener,
    VideoFrame, VideoOutput, unplayable_sound,
};
use crate::types::{
    EqualizerBand, ExtensionRendererMode, MediaCrossfade, MediaTrack, PlaybackStats, SeekMode, TrackType,
};
use kompoz_video::container::ByteSource;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Where a session's file comes from: its bytes, read at will, or why it can't be read — the kind of error the
/// session fails with (ExoPlayer's: [`local_file_error`](crate::http::local_file_error)'s for a file,
/// [`get_media`](crate::http::get_media)'s for an http(s) URL) and its message.
pub type SourceOpener = Arc<
    dyn Fn(&str, &BTreeMap<String, String>) -> Result<Box<dyn ByteSource + Send>, (SessionErrorKind, String)>
        + Send
        + Sync,
>;

/// The engine of KompozR's own (module docs).
#[derive(Clone)]
pub struct SoftwareEngine {
    opener: SourceOpener,
    mode: ExtensionRendererMode,
    audio_only: bool,
    sound: SoundOutput,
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
        SoftwareEngine {
            opener,
            mode: config.extension_renderer_mode,
            audio_only: config.audio_only,
            sound: SoundOutput::default(),
        }
    }

    /// The engine playing its sound on `opener`'s output (by default, the platform's:
    /// [`set_sound_device_opener`](super::sound::set_sound_device_opener)).
    pub fn with_sound_output(mut self, opener: super::sound::SoundDeviceOpener) -> SoftwareEngine {
        self.sound = SoundOutput(Some(opener));
        self
    }

    /// Whether this engine plays a file: a container it reads whose video or a sound KompozR decodes.
    pub fn plays_file(source: Box<dyn ByteSource + Send>) -> bool {
        VideoDemuxer::open(source).is_some_and(|d| {
            let info = d.info();
            info.video.as_ref().and_then(|v| v.codec).is_some_and(VideoCodec::decodes) || default_sound(info).is_some()
        })
    }
}

/// A file or an HTTP(S) URL — read by ranges, or (stage 20) as it arrives where its server tells no length or
/// serves no ranges (a live stream: [`crate::progressive`]) —; or why not, as ExoPlayer's data sources say it.
fn open_uri(
    uri: &str,
    headers: &BTreeMap<String, String>,
) -> Result<Box<dyn ByteSource + Send>, (SessionErrorKind, String)> {
    open_uri_with(crate::http::media_http(), uri, headers)
}

/// [`open_uri`] with `client` as the HTTP client (none: no network).
pub(super) fn open_uri_with(
    client: Option<Arc<dyn crate::http::MediaHttp>>,
    uri: &str,
    headers: &BTreeMap<String, String>,
) -> Result<Box<dyn ByteSource + Send>, (SessionErrorKind, String)> {
    if let Some(path) = crate::http::local_path(uri) {
        return match std::fs::File::open(&path) {
            Ok(file) if !path.is_dir() => Ok(Box::new(file)),
            _ => Err(crate::http::local_file_error(&path)
                .unwrap_or_else(|| (SessionErrorKind::Source, format!("{uri}: can't be read")))),
        };
    }
    if crate::http::is_http(uri) {
        let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let client = client.ok_or_else(|| crate::http::no_network(uri))?;
        return match crate::progressive::open_http_by(Arc::clone(&client), uri, &headers, BLOCK as usize)? {
            crate::progressive::HttpOpened::Progressive(reader) => Ok(Box::new(reader)),
            crate::progressive::HttpOpened::Ranged { total_length, first } => Ok(Box::new(HttpSource {
                client,
                url: uri.into(),
                headers,
                len: total_length,
                blocks: vec![(0, first)],
            })),
        };
    }
    Err((SessionErrorKind::Source, format!("{uri}: can't be read (neither a file nor an http(s) URL)")))
}

/// An HTTP resource read by ranges, a few blocks of it kept.
struct HttpSource {
    client: Arc<dyn crate::http::MediaHttp>,
    url: String,
    headers: Vec<(String, String)>,
    len: u64,
    blocks: Vec<(u64, Vec<u8>)>,
}

const BLOCK: u64 = 1 << 20;

impl HttpSource {
    fn block(&mut self, index: u64) -> Option<&[u8]> {
        if let Some(i) = self.blocks.iter().position(|b| b.0 == index) {
            let b = self.blocks.remove(i);
            self.blocks.push(b);
        } else {
            let first = index * BLOCK;
            let last = (first + BLOCK).min(self.len).checked_sub(1)?;
            let r = self.client.get(&self.url, &self.headers, Some((first, Some(last)))).ok().filter(|r| r.ok())?;
            // (a server ignoring the range sends the whole body: the block cut out of it)
            let body = if r.status == 200 && first > 0 {
                let from = usize::try_from(first).ok()?;
                let to = usize::try_from(last + 1).ok()?.min(r.body.len());
                r.body.get(from..to)?.to_vec()
            } else {
                r.body
            };
            if self.blocks.len() >= 8 {
                self.blocks.remove(0);
            }
            self.blocks.push((index, body));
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

/// The tracks as the contract lists them: the video and the sound tracks (playable where KompozR decodes them;
/// `sound` the one played), subtitles (not played by this engine).
pub fn tracks_of(info: &Demuxed, sound: Option<u64>) -> Vec<MediaTrack> {
    info.tracks
        .iter()
        .map(|t| {
            let (selected, playable) = match t.kind {
                TrackType::VIDEO => {
                    let chosen = info.video.as_ref().is_some_and(|v| v.id == t.id);
                    (chosen, chosen && info.video.as_ref().and_then(|v| v.codec).is_some_and(VideoCodec::decodes))
                }
                TrackType::AUDIO => {
                    let decodes = info.sound.iter().any(|s| s.id == t.id && s.codec.is_some_and(SoundCodec::decodes));
                    (sound == Some(t.id), decodes)
                }
                _ => (false, false),
            };
            MediaTrack {
                id: format!("{}", t.id),
                r#type: t.kind,
                label: t.label.clone(),
                language: t.language.clone(),
                width: t.width,
                height: t.height,
                bitrate: 0,
                selected,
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
        let session = Rc::new(SoftwareSession::new());
        let o = Opening {
            opener: Arc::clone(&self.opener),
            uri: uri.to_string(),
            headers: headers.clone(),
            mode: self.mode,
            audio_only: self.audio_only,
            sound_output: self.sound.clone(),
            listener,
            shared: Arc::clone(&session.shared),
            clock: Arc::clone(&session.clock),
            output: session.output.clone(),
            effects: Arc::clone(&session.effects),
            skipper: Arc::clone(&session.skipper),
        };
        if cfg!(target_family = "wasm") {
            open_session(o);
        } else {
            // (the opening is background work until it is ready or failed, its events queued: what a test's idle and
            // a headless script's next frame wait for, so a run sees it ready at the same frame on any machine)
            let opening = kompoz_coroutines::BackgroundWork::begin();
            let work = move || {
                open_session(o);
                drop(opening);
            };
            std::thread::Builder::new().name("kompoz-video-open".into()).spawn(work).ok();
        }
        session
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        let opener = Arc::clone(&self.opener);
        Some(Arc::new(move |uri, position_ms, mode, headers| {
            let source = opener(uri, headers).ok()?;
            decode_frame(source, position_ms.max(0) * 1000, mode)
        }))
    }
}

/// How many coded frames past a key frame [`nearest_key_frame`] reads (no decoding) for the next one: a long
/// group of pictures' worth.
const KEY_FRAME_SEARCH: usize = 2_000;

/// The time of the key frame nearest `us` in `source` (the one before it on a tie; the first frame's where none is
/// at or before it), its coded frames read but not decoded; none where it has no key frame. `source` is left
/// anywhere: seek it again.
pub(super) fn nearest_key_frame(source: &mut dyn super::presenter::CodedSource, us: i64) -> Option<i64> {
    use super::presenter::SourceNext;
    source.seek(us);
    let (mut before, mut after) = (None, None);
    for _ in 0..KEY_FRAME_SEARCH {
        match source.next() {
            SourceNext::Frame(f) if f.key => {
                if f.pts_us <= us {
                    before = Some(f.pts_us);
                } else {
                    after = Some(f.pts_us);
                    break;
                }
            }
            SourceNext::Frame(_) | SourceNext::Pending => continue,
            SourceNext::End => break,
        }
    }
    match (before, after) {
        (Some(b), Some(a)) => Some(if us - b <= a - us { b } else { a }),
        (b, a) => b.or(a),
    }
}

/// The time (µs) of the video's key frame nearest `us` in a file KompozR's demuxer reads (MP4, Matroska/WebM, IVF,
/// Ogg), read from its coded frames whatever its index says (a WebM whose one cue point is its start, too); none
/// where it doesn't read the file or the file has no video. What a platform's thumbnail then decodes exactly.
pub fn key_frame_near(source: Box<dyn ByteSource + Send>, us: i64) -> Option<i64> {
    // (stage 20: a stream read as it arrives has no time to go to)
    let mut demuxer = VideoDemuxer::open(source).filter(|d| !d.is_progressive())?;
    demuxer.info().video.as_ref()?;
    nearest_key_frame(&mut demuxer, us)
}

/// The frame shown at `us` of a file ([`SeekMode::EXACT`]), or its key frame nearest `us`
/// ([`SeekMode::CLOSEST_SYNC`]: [`nearest_key_frame`], that frame alone decoded), made RGBA on the CPU as it is
/// shown (its pixels' aspect ratio applied, turned as the container says: a thumbnail), if KompozR decodes its video.
pub fn decode_frame(source: Box<dyn ByteSource + Send>, us: i64, mode: SeekMode) -> Option<VideoFrame> {
    use super::presenter::{CodedSource, SourceNext};
    // (stage 20: a stream read as it arrives has no time to go to: no thumbnail of it)
    let mut demuxer = VideoDemuxer::open(source).filter(|d| !d.is_progressive())?;
    let stream = demuxer.info().video.clone()?;
    let mut decoder = SoftwareVideoDecoder::new(stream.codec?, &stream.config, stream.hints, 0).ok()?;
    let us = match mode {
        SeekMode::CLOSEST_SYNC => nearest_key_frame(&mut demuxer, us)?,
        SeekMode::EXACT => us,
    };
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
                let _ = decoder.decode_coded(&f, &mut out);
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
    let (w, h, rgba) = kompoz_video::cpu::to_rgba(&frame, kompoz_video::cpu::SdrTarget::default())?;
    Some(VideoFrame::new(w, h, rgba))
}

#[derive(Default)]
struct Shared {
    listener: Option<SessionListener>,
    video: Option<Arc<SoftwareVideo>>,
    sound: Option<Arc<SoftwareSound>>,
    /// What the file is (for a sound track chosen later), and the opener's arguments.
    info: Option<Demuxed>,
    reopen: Option<(SourceOpener, String, BTreeMap<String, String>)>,
    /// (stage 20) A stream read as it arrives (one that can't be opened again but by asking its server anew): a
    /// reader of it kept, of which the sound's is made, closed as the session is released or restarts.
    stream: Option<Box<dyn ByteSource + Send>>,
    /// (stage 20) The progressive stream is being opened anew (a seek in it: Media3's restart from its start).
    restarting: bool,
    audio_only: bool,
    output: SoundOutput,
    /// The sound track played, and the one chosen by the app (none: the default).
    sound_track: Option<u64>,
    chosen_sound: Option<u64>,
    released: bool,
    ready: bool,
    playing: bool,
    duration_us: i64,
    /// The seek waiting for its first frame: its number, where it was asked to, whether to the key frame before.
    seek: Option<(u64, i64, bool)>,
    /// The seek waiting for its sound (a media without a picture): its number, where.
    sound_seek: Option<(u64, i64)>,
    video_ended: bool,
    sound_ended: bool,
    mode: SeekMode,
    volume: f32,
    rate: f32,
    keep_pitch: bool,
    /// (stage 21) The next item of a gapless playlist being opened (the number of the latest request: an older
    /// one's opening is dropped), and the one queued in the sound, by the sound's number for it.
    next_request: u64,
    queued: Option<(u64, QueuedItem)>,
    crossfade: Option<MediaCrossfade>,
    /// (stage 21) The output device the sound is heard on (its address; none: the default).
    audio_device: Option<String>,
}

/// (stage 21) What the session becomes as the next item queued starts being heard.
struct QueuedItem {
    info: Demuxed,
    uri: String,
    sound_id: u64,
    media: MediaInfo,
}

/// A session of the engine of KompozR's own.
struct SoftwareSession {
    shared: Arc<Mutex<Shared>>,
    clock: Arc<MediaClock>,
    output: VideoOutput,
    effects: Arc<AudioEffects>,
    skipper: Arc<SilenceSkipper>,
}

fn lock(m: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a session needs to play.
struct Opening {
    opener: SourceOpener,
    uri: String,
    headers: BTreeMap<String, String>,
    mode: ExtensionRendererMode,
    audio_only: bool,
    sound_output: SoundOutput,
    listener: SessionListener,
    shared: Arc<Mutex<Shared>>,
    clock: Arc<MediaClock>,
    output: VideoOutput,
    effects: Arc<AudioEffects>,
    skipper: Arc<SilenceSkipper>,
}

/// The sound track played by default: the container's default one KompozR decodes, else the first it decodes.
fn default_sound(info: &Demuxed) -> Option<u64> {
    let decodes = |id: u64| info.sound.iter().any(|s| s.id == id && s.codec.is_some_and(SoundCodec::decodes));
    let listed = info.tracks.iter().filter(|t| t.kind == TrackType::AUDIO);
    listed.clone().find(|t| t.default && decodes(t.id)).or_else(|| listed.clone().find(|t| decodes(t.id))).map(|t| t.id)
}

/// Starts the sound of track `id` at `at_us` (none where it can't be read or decoded).
fn start_sound(
    shared: &Arc<Mutex<Shared>>,
    clock: &Arc<MediaClock>,
    effects: &Arc<AudioEffects>,
    skipper: &Arc<SilenceSkipper>,
    id: u64,
    at_us: i64,
) -> Option<Arc<SoftwareSound>> {
    let (opener, uri, headers, stream, same) = {
        let s = lock(shared);
        let (opener, uri, headers) = s.reopen.clone()?;
        let stream = s.info.as_ref()?.sound.iter().find(|t| t.id == id)?.clone();
        // (the player's settings from the sound's first sample: its decoding starts at once)
        let settings = SoundSettings { volume: s.volume, speed: s.rate, keep_pitch: s.keep_pitch };
        let device = s.audio_device.clone();
        // (stage 20: a stream read as it arrives is read again on its connection, not asked of its server anew)
        let same = s.stream.as_ref().map(|k| k.another_reader());
        (opener, uri, headers, (stream, s.output.clone(), settings, device), same)
    };
    let (stream, output, settings, device) = stream;
    let codec = stream.codec.filter(|c| c.decodes())?;
    let source = match same {
        Some(reader) => reader?,
        None => opener(&uri, &headers).ok()?,
    };
    let demuxer = VideoDemuxer::open_sound(source, id)?;
    let decoder = match SoundDecoder::new(codec, &stream.config, stream.rate, stream.channels) {
        Ok(d) => d,
        Err(e) => {
            crate::util::TaggedLogger::new("SoftwareSound").w(|| format!("decoder: {e}"));
            return None;
        }
    };
    let timing = SoundTiming { preroll_us: codec.preroll_us(), end_us: stream.end_us };
    let events = {
        let (shared, clock, effects, skipper) =
            (Arc::clone(shared), Arc::clone(clock), Arc::clone(effects), Arc::clone(skipper));
        move |event: SoundEvent| match event {
            SoundEvent::Seeked(n) => {
                let mut s = lock(&shared);
                if let Some((m, target)) = s.sound_seek
                    && m == n
                {
                    s.sound_seek = None;
                    if let Some(l) = s.listener.as_ref().filter(|_| !s.released) {
                        l.on_seek_completed(target / 1000);
                    }
                }
            }
            SoundEvent::Ended => {
                let mut s = lock(&shared);
                s.sound_ended = true;
                if s.video.is_none() || s.video_ended {
                    end(&mut s, &clock);
                }
            }
            SoundEvent::Skip(to_us) => {
                let mut s = lock(&shared);
                if !s.released {
                    seek_all(&mut s, &clock, to_us, true, false);
                }
            }
            SoundEvent::Error(e) => {
                crate::util::TaggedLogger::new("SoftwareSound").w(|| format!("decoder: {e}"));
                let _ = (&effects, &skipper);
            }
            SoundEvent::Next(n) => {
                let mut s = lock(&shared);
                next_heard(&mut s, &clock, n);
            }
        }
    };
    let sound = Arc::new(SoftwareSound::start(
        Box::new(demuxer),
        decoder,
        timing,
        Arc::clone(clock),
        Arc::clone(effects),
        Arc::clone(skipper),
        output,
        settings,
        Box::new(events),
    ));
    // (stage 21) The crossfade into a next item queued.
    sound.set_crossfade(lock(shared).crossfade);
    // (its device paused yet: opened again on the one preferred before it plays)
    if device.is_some() {
        sound.set_preferred_device(device);
    }
    if at_us > 0 {
        sound.seek(at_us);
    }
    Some(sound)
}

/// (stage 21) The next item queued (the sound's number `n`) is being heard: the session is its from now on.
fn next_heard(s: &mut Shared, clock: &MediaClock, n: u64) {
    let Some((_, item)) = s.queued.take_if(|(m, _)| *m == n) else { return };
    if s.released {
        return;
    }
    clock.set_end_us((item.info.duration_us > 0).then_some(item.info.duration_us));
    s.duration_us = item.info.duration_us;
    if let Some(reopen) = s.reopen.as_mut() {
        reopen.1 = item.uri;
    }
    s.sound_track = Some(item.sound_id);
    s.chosen_sound = None;
    s.sound_ended = false;
    s.sound_seek = None;
    let tracks = tracks_of(&item.info, s.sound_track);
    s.info = Some(item.info);
    if let Some(l) = &s.listener {
        l.on_item_transition(item.media);
        l.on_tracks(tracks);
    }
}

/// (stage 21) Opens `uri` as the next item of a gapless playlist (in the background) and queues its sound after the
/// current one's: where it is sound alone that KompozR decodes (a picture to show isn't joined: the state opens it
/// at the end as it would).
fn open_next(shared: &Arc<Mutex<Shared>>, request: u64, uri: String) {
    let log = crate::util::TaggedLogger::new("SoftwareSound");
    let Some((opener, _, headers)) = lock(shared).reopen.clone() else { return };
    let audio_only = lock(shared).audio_only;
    let Ok(source) = opener(&uri, &headers) else { return log.w(|| format!("next item {uri}: not opened")) };
    let Some(demuxer) = VideoDemuxer::open(source) else {
        return log.w(|| format!("next item {uri}: not a container KompozR reads"));
    };
    let info = demuxer.info().clone();
    drop(demuxer);
    if !audio_only && info.video.as_ref().and_then(|v| v.codec).is_some_and(VideoCodec::decodes) {
        return log.d(|| format!("next item {uri}: a picture, opened at the end"));
    }
    let Some(id) = default_sound(&info) else { return log.w(|| format!("next item {uri}: no sound decoded")) };
    let Some(stream) = info.sound.iter().find(|t| t.id == id).cloned() else { return };
    let Some(codec) = stream.codec.filter(|c| c.decodes()) else { return };
    let Ok(source) = opener(&uri, &headers) else { return };
    let Some(sound_demuxer) = VideoDemuxer::open_sound(source, id) else { return };
    let decoder = match SoundDecoder::new(codec, &stream.config, stream.rate, stream.channels) {
        Ok(d) => d,
        Err(e) => return log.w(|| format!("next item {uri}: decoder: {e}")),
    };
    let next = NextSound {
        source: Box::new(sound_demuxer),
        decoder,
        timing: SoundTiming { preroll_us: codec.preroll_us(), end_us: stream.end_us },
    };
    let mut media = MediaInfo::new(info.duration_us / 1000, 0, 0);
    media.mime_type = Some(info.container.sound_mime(info.webm).into());
    media.has_audio = true;
    let mut s = lock(shared);
    if s.released || s.next_request != request {
        return;
    }
    let Some(sound) = s.sound.clone() else { return };
    let n = sound.queue_next(next);
    s.queued = Some((n, QueuedItem { info, uri, sound_id: id, media }));
}

/// The media has ended: told once, the clock stopped at its end.
fn end(s: &mut Shared, clock: &MediaClock) {
    if s.seek.is_some() || s.sound_seek.is_some() || s.released {
        return;
    }
    clock.set_playing(false);
    if s.duration_us > 0 {
        clock.set_position_us(s.duration_us);
    }
    if let Some(l) = &s.listener {
        l.on_ended();
    }
}

/// Seeks the picture and the sound to `us` (`exact`: not the key frame before); `told`: the session reports it
/// done (a jump over a silence isn't).
fn seek_all(s: &mut Shared, clock: &MediaClock, us: i64, exact: bool, told: bool) {
    let us = us.max(0);
    let us = if s.duration_us > 0 { us.min(s.duration_us) } else { us };
    clock.set_position_us(us);
    s.video_ended = false;
    s.sound_ended = false;
    if let Some(v) = s.video.clone() {
        let n = v.seek(us, exact);
        s.seek = told.then_some((n, us, !exact));
    }
    if let Some(sound) = s.sound.clone() {
        let n = sound.seek(us);
        s.sound_seek = (told && s.video.is_none()).then_some((n, us));
    }
    if told
        && s.video.is_none()
        && s.sound.is_none()
        && let Some(l) = &s.listener
    {
        l.on_seek_completed(us / 1000);
    }
}

/// What the picture's presenter tells, for the session: its size, a seek's first frame shown, its end.
fn presenter_events(
    shared: &Arc<Mutex<Shared>>,
    listener: &SessionListener,
    clock: &Arc<MediaClock>,
) -> impl Fn(PresenterEvent) + Send + 'static {
    let (shared, listener, clock) = (Arc::clone(shared), listener.clone(), Arc::clone(clock));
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
                    // (to the key frame: the sound goes there too)
                    if to_key
                        && at != target
                        && let Some(sound) = &s.sound
                    {
                        sound.seek(at);
                    }
                    listener.on_seek_completed(at / 1000);
                }
            }
            PresenterEvent::Ended => {
                s.video_ended = true;
                if s.sound.is_none() || s.sound_ended {
                    end(&mut s, &clock);
                }
            }
            PresenterEvent::Error(e) => {
                crate::util::TaggedLogger::new("SoftwareVideo").w(|| format!("decoder: {e}"));
            }
        }
    }
}

/// What the media's picture is played with: its presenter, started on a demuxer (none without a picture KompozR
/// decodes, or for a session of sound alone), and what is told of the media as it gets ready.
type StartedVideo = (Option<Arc<SoftwareVideo>>, MediaInfo);

/// Starts the picture of `demuxer` (what [`open_session`] and a restart share): its presenter where KompozR decodes
/// it, the media's info; the decoder's error where it can't be made.
fn start_video(
    demuxer: VideoDemuxer,
    audio_only: bool,
    shared: &Arc<Mutex<Shared>>,
    listener: &SessionListener,
    clock: &Arc<MediaClock>,
    output: VideoOutput,
) -> Result<StartedVideo, String> {
    let info = demuxer.info().clone();
    let stream = info.video.clone().filter(|_| !audio_only);
    let video_codec = stream.as_ref().and_then(|v| v.codec).filter(|c| c.decodes());
    let mut media = MediaInfo::new(info.duration_us / 1000, 0, 0);
    let (Some(codec), Some(stream)) = (video_codec, stream.as_ref()) else {
        media.mime_type = Some(info.container.sound_mime(info.webm).into());
        return Ok((None, media));
    };
    let decoder = SoftwareVideoDecoder::new(codec, &stream.config, stream.hints, 0)?;
    let presenter = SoftwareVideo::start(
        Box::new(demuxer),
        decoder,
        output,
        Arc::clone(clock) as Arc<dyn PresentationClock>,
        Box::new(presenter_events(shared, listener, clock)),
    );
    let (w, h) = stream.display_size();
    media = MediaInfo {
        mime_type: Some(info.container.mime(info.webm).into()),
        frame_rate: stream.frame_rate,
        ..MediaInfo::new(info.duration_us / 1000, w, h)
    };
    Ok((Some(Arc::new(presenter)), media))
}

fn open_session(o: Opening) {
    let Opening {
        opener,
        uri,
        headers,
        mode,
        audio_only,
        sound_output,
        listener,
        shared,
        clock,
        output,
        effects,
        skipper,
    } = o;
    let fail = |kind, message: String| {
        let s = lock(&shared);
        if !s.released {
            listener.on_error(kind, message);
        }
    };
    // (a file that doesn't open, a URL not fetched: ExoPlayer's kinds of why)
    let source = match opener(&uri, &headers) {
        Ok(source) => source,
        Err((kind, why)) => return fail(kind, why),
    };
    // (stage 20: a stream read as it arrives: a reader of it kept for the sound, and to close it by — kept before its
    // header is read, so a release meanwhile, a stop() of the state's, closes its connection at once)
    let stream = source.is_progressive().then(|| source.another_reader()).flatten();
    let progressive = stream.is_some();
    {
        let mut s = lock(&shared);
        if s.released {
            drop(s);
            if let Some(k) = stream {
                k.close();
            }
            return;
        }
        s.stream = stream;
    }
    let Some(demuxer) = VideoDemuxer::open(source) else {
        return fail(SessionErrorKind::Source, "format not supported: not a container KompozR reads".into());
    };
    let info = demuxer.info().clone();
    if mode == ExtensionRendererMode::OFF {
        return fail(
            SessionErrorKind::Codec,
            "format not supported: KompozR's own decoders are off (ExtensionRendererMode.OFF)".into(),
        );
    }
    let picture = info.video.clone().filter(|_| !audio_only);
    let video_codec = picture.as_ref().and_then(|v| v.codec).filter(|c| c.decodes());
    let sound_id = default_sound(&info);
    {
        let mut s = lock(&shared);
        s.info = Some(info.clone());
        s.reopen = Some((Arc::clone(&opener), uri.clone(), headers.clone()));
        s.output = sound_output;
        s.audio_only = audio_only;
    }
    if video_codec.is_none() && sound_id.is_none() {
        let tracks = tracks_of(&info, None);
        if let Some(why) = unplayable_sound(&tracks, false).filter(|_| !info.sound.is_empty()) {
            return fail(SessionErrorKind::Codec, why);
        }
        let what = picture
            .as_ref()
            .and_then(|v| info.tracks.iter().find(|t| t.id == v.id))
            .and_then(|t| t.mime.clone())
            .unwrap_or_else(|| "an unknown format".into());
        return fail(SessionErrorKind::Codec, format!("format not supported: no decoder for the video ({what})"));
    }
    clock.set_end_us((info.duration_us > 0).then_some(info.duration_us));
    let (video, mut media) = match start_video(demuxer, audio_only, &shared, &listener, &clock, output) {
        Ok(started) => started,
        Err(e) => return fail(SessionErrorKind::Codec, e),
    };
    // (stage 20: a stream read as it arrives can't be sought in: Media3's isCurrentMediaItemSeekable false)
    media.seekable = !progressive;
    let sound = sound_id.and_then(|id| start_sound(&shared, &clock, &effects, &skipper, id, 0));
    media.has_audio = sound.is_some();
    let mut s = lock(&shared);
    if s.released {
        drop(s);
        if let Some(v) = video {
            v.release();
        }
        if let Some(a) = sound {
            a.release();
        }
        return;
    }
    if video.is_none() && sound.is_none() {
        drop(s);
        return fail(SessionErrorKind::Codec, "format not supported: the media's sound can't be decoded".into());
    }
    s.duration_us = info.duration_us;
    s.ready = true;
    clock.set_playing(s.playing);
    if let Some(a) = &sound {
        a.set_volume(s.volume);
        a.set_speed(s.rate, s.keep_pitch);
        if s.playing {
            a.play();
        }
    }
    s.sound_track = sound.as_ref().and(sound_id);
    s.video = video.clone();
    s.sound = sound.clone();
    s.listener = Some(listener.clone());
    // (the tracks with ready, first: ExoPlayer's onTracksChanged before STATE_READY)
    listener.on_tracks_and_ready(tracks_of(&info, s.sound_track), media);
    #[cfg(target_family = "wasm")]
    {
        if let Some(v) = &video {
            pumped::add(v);
        }
        if let Some(a) = &sound {
            pumped::add_sound(a);
        }
    }
    let _ = (&video, &sound);
}

/// (stage 20) What a progressive stream's restart needs: the session's parts.
struct Restart {
    shared: Arc<Mutex<Shared>>,
    clock: Arc<MediaClock>,
    output: VideoOutput,
    effects: Arc<AudioEffects>,
    skipper: Arc<SilenceSkipper>,
    listener: SessionListener,
}

/// (stage 20) A progressive stream opened anew from its start (a seek in it, its end looped or played again: Media3
/// treats every seek into an unseekable media as one to its start, and loads it again from there): its server asked
/// again, the picture and the sound started on the new connection, the seek told done at 0.
fn restart_streams(r: Restart) {
    let Restart { shared, clock, output, effects, skipper, listener } = r;
    let fail = |kind, message: String| {
        let mut s = lock(&shared);
        s.restarting = false;
        if !s.released {
            listener.on_error(kind, message);
        }
    };
    let Some((opener, uri, headers)) = lock(&shared).reopen.clone() else { return };
    let source = match opener(&uri, &headers) {
        Ok(source) => source,
        Err((kind, why)) => return fail(kind, why),
    };
    let stream = source.is_progressive().then(|| source.another_reader()).flatten();
    let Some(demuxer) = VideoDemuxer::open(source) else {
        return fail(SessionErrorKind::Source, "format not supported: not a container KompozR reads".into());
    };
    let info = demuxer.info().clone();
    let (audio_only, wanted) = {
        let mut s = lock(&shared);
        s.info = Some(info.clone());
        s.stream = stream;
        (s.audio_only, s.chosen_sound.or_else(|| default_sound(&info)))
    };
    let video = match start_video(demuxer, audio_only, &shared, &listener, &clock, output) {
        Ok((video, _)) => video,
        Err(e) => return fail(SessionErrorKind::Codec, e),
    };
    let sound = wanted.and_then(|id| start_sound(&shared, &clock, &effects, &skipper, id, 0));
    let mut s = lock(&shared);
    s.restarting = false;
    if s.released {
        let stream = s.stream.take();
        drop(s);
        if let Some(k) = stream {
            k.close();
        }
        if let Some(v) = video {
            v.release();
        }
        if let Some(a) = sound {
            a.release();
        }
        return;
    }
    clock.set_position_us(0);
    clock.set_playing(s.playing);
    if let Some(a) = &sound {
        a.set_volume(s.volume);
        a.set_speed(s.rate, s.keep_pitch);
        if s.playing {
            a.play();
        }
        #[cfg(target_family = "wasm")]
        pumped::add_sound(a);
    }
    #[cfg(target_family = "wasm")]
    if let Some(v) = &video {
        pumped::add(v);
    }
    s.sound_track = sound.as_ref().and(wanted);
    s.video = video;
    s.sound = sound;
    s.video_ended = false;
    s.sound_ended = false;
    listener.on_seek_completed(0);
}

impl SoftwareSession {
    fn new() -> SoftwareSession {
        SoftwareSession {
            shared: Arc::new(Mutex::new(Shared { volume: 1.0, rate: 1.0, keep_pitch: true, ..Shared::default() })),
            clock: Arc::new(MediaClock::new()),
            output: VideoOutput::new(),
            effects: AudioEffects::new(),
            skipper: SilenceSkipper::new(),
        }
    }

    /// (stage 20) Opens the progressive stream anew from its start ([`restart_streams`], in the background): the
    /// connection read now closed, the picture and the sound on it released.
    fn restart(&self) {
        let (listener, stream, video, sound) = {
            let mut s = lock(&self.shared);
            if s.released || !s.ready || s.restarting {
                return;
            }
            let Some(listener) = s.listener.clone() else { return };
            s.restarting = true;
            s.seek = None;
            s.sound_seek = None;
            (listener, s.stream.take(), s.video.take(), s.sound.take())
        };
        if let Some(stream) = stream {
            stream.close();
        }
        if let Some(v) = video {
            v.release();
        }
        if let Some(a) = sound {
            a.release();
        }
        self.clock.set_position_us(0);
        let r = Restart {
            shared: Arc::clone(&self.shared),
            clock: Arc::clone(&self.clock),
            output: self.output.clone(),
            effects: Arc::clone(&self.effects),
            skipper: Arc::clone(&self.skipper),
            listener,
        };
        if cfg!(target_family = "wasm") {
            restart_streams(r);
        } else {
            let opening = kompoz_coroutines::BackgroundWork::begin();
            let work = move || {
                restart_streams(r);
                drop(opening);
            };
            std::thread::Builder::new().name("kompoz-video-open".into()).spawn(work).ok();
        }
    }

    /// Plays sound track `id` (none: the default) from where the media is.
    fn switch_sound(&self, id: Option<u64>) {
        let (old, wanted, at, playing) = {
            let mut s = lock(&self.shared);
            s.chosen_sound = id;
            let Some(info) = s.info.as_ref() else { return };
            let wanted = id.or_else(|| default_sound(info));
            if wanted == s.sound_track || !s.ready {
                return;
            }
            (s.sound.take(), wanted, self.clock.position_us(), s.playing)
        };
        if let Some(old) = old {
            old.release();
        }
        let sound = wanted.and_then(|w| start_sound(&self.shared, &self.clock, &self.effects, &self.skipper, w, at));
        let mut s = lock(&self.shared);
        if let Some(a) = &sound {
            a.set_volume(s.volume);
            a.set_speed(s.rate, s.keep_pitch);
            if playing {
                a.play();
            }
            #[cfg(target_family = "wasm")]
            pumped::add_sound(a);
        }
        s.sound_track = sound.as_ref().and(wanted);
        s.sound = sound;
        s.sound_ended = false;
        if let (Some(info), Some(l)) = (s.info.as_ref(), s.listener.as_ref()) {
            l.on_tracks(tracks_of(info, s.sound_track));
        }
    }
}

impl PlaybackSession for SoftwareSession {
    fn play(&self) {
        let mut s = lock(&self.shared);
        s.playing = true;
        if s.ready {
            self.clock.set_playing(true);
        }
        if let Some(a) = &s.sound {
            a.play();
        }
        if let Some(v) = &s.video {
            v.wake();
        }
    }

    fn pause(&self) {
        let mut s = lock(&self.shared);
        s.playing = false;
        self.clock.set_playing(false);
        if let Some(a) = &s.sound {
            a.pause();
        }
        if let Some(v) = &s.video {
            v.wake();
        }
    }

    fn seek_to(&self, position_ms: i64) {
        let mut s = lock(&self.shared);
        // (stage 20: a stream read as it arrives: from its start again, asked of its server anew)
        if s.stream.is_some() {
            drop(s);
            return self.restart();
        }
        let exact = s.mode != SeekMode::CLOSEST_SYNC;
        seek_all(&mut s, &self.clock, position_ms.saturating_mul(1000), exact, true);
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        lock(&self.shared).mode = mode;
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, volume: f32) {
        let mut s = lock(&self.shared);
        s.volume = volume;
        if let Some(a) = &s.sound {
            a.set_volume(volume);
        }
    }

    fn set_preferred_audio_device(&self, device: Option<&kompoz_audio::AudioDeviceInfo>) -> bool {
        // (the platform's output opened on it: kompoz-media's opener follows the feed's device)
        let address = device.map(kompoz_audio::AudioDeviceInfo::output_address);
        let mut s = lock(&self.shared);
        s.audio_device = address.clone();
        if let Some(a) = &s.sound {
            a.set_preferred_device(address);
        }
        true
    }

    fn set_rate(&self, rate: f32) {
        let mut s = lock(&self.shared);
        s.rate = rate;
        self.clock.set_rate(f64::from(rate));
        if let Some(a) = &s.sound {
            a.set_speed(rate, s.keep_pitch);
        }
        if let Some(v) = &s.video {
            v.wake();
        }
    }

    /// (stage 21) A media of sound alone, not read as it arrives, goes on into the next one gaplessly.
    fn queues_next(&self) -> bool {
        let s = lock(&self.shared);
        s.ready && s.video.is_none() && s.sound.is_some() && s.stream.is_none()
    }

    fn queue_next(&self, uri: &str) {
        let request = {
            let mut s = lock(&self.shared);
            s.next_request += 1;
            s.queued = None;
            if let Some(a) = &s.sound {
                a.clear_next();
            }
            s.next_request
        };
        let (shared, uri) = (Arc::clone(&self.shared), uri.to_string());
        if cfg!(target_family = "wasm") {
            open_next(&shared, request, uri);
        } else {
            let opening = kompoz_coroutines::BackgroundWork::begin();
            let work = move || {
                open_next(&shared, request, uri);
                drop(opening);
            };
            std::thread::Builder::new().name("kompoz-next-open".into()).spawn(work).ok();
        }
    }

    fn clear_next(&self) {
        let mut s = lock(&self.shared);
        s.next_request += 1;
        s.queued = None;
        if let Some(a) = &s.sound {
            a.clear_next();
        }
    }

    /// (stage 21) The items overlap in the sound itself, mixed sample by sample.
    fn set_crossfade(&self, crossfade: Option<MediaCrossfade>) -> bool {
        let mut s = lock(&self.shared);
        s.crossfade = crossfade;
        if let Some(a) = &s.sound {
            a.set_crossfade(crossfade);
        }
        true
    }

    fn set_preserves_pitch(&self, preserves: bool) {
        let mut s = lock(&self.shared);
        s.keep_pitch = preserves;
        if let Some(a) = &s.sound {
            a.set_speed(s.rate, preserves);
        }
    }

    fn set_skip_silence(&self, skip: bool) {
        self.skipper.set_enabled(skip);
    }

    fn skips_silence(&self) -> bool {
        true
    }

    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        self.effects.set(loudness_gain_db, bands);
    }

    fn output_level_db(&self) -> Option<f32> {
        self.effects.level_db()
    }

    fn set_audio_tap(&self, tap: Arc<AudioTap>) -> bool {
        self.effects.set_tap(tap);
        true
    }

    fn heard_time_us(&self) -> Option<i64> {
        Some(self.clock.position_us())
    }

    fn select_track(&self, id: &str) {
        let Ok(id) = id.parse::<u64>() else { return };
        let is_sound = {
            let s = lock(&self.shared);
            s.info.as_ref().is_some_and(|i| i.sound.iter().any(|t| t.id == id))
        };
        if is_sound {
            self.switch_sound(Some(id));
        }
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        if r#type == TrackType::AUDIO {
            self.switch_sound(None);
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
        let (video, sound) = {
            let mut s = lock(&self.shared);
            s.released = true;
            s.listener = None;
            // (stage 20: a stream read as it arrives closed first: what waits for its bytes ends at once)
            if let Some(stream) = s.stream.take() {
                stream.close();
            }
            (s.video.take(), s.sound.take())
        };
        if let Some(v) = video {
            v.release();
        }
        if let Some(a) = sound {
            a.release();
        }
        self.clock.set_playing(false);
    }
}

/// The web's decoding, pumped by the platform's loop (a module there has no threads).
#[cfg(target_family = "wasm")]
pub(crate) mod pumped {
    use super::{SoftwareSound, SoftwareVideo};
    use std::sync::{Arc, Weak};

    kompoz_runtime::tls::thread_local! {
        static LIVE: std::cell::RefCell<Vec<Weak<SoftwareVideo>>> = const { std::cell::RefCell::new(Vec::new()) };
        static SOUND: std::cell::RefCell<Vec<Weak<SoftwareSound>>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    pub(crate) fn add(video: &Arc<SoftwareVideo>) {
        LIVE.with(|l| l.borrow_mut().push(Arc::downgrade(video)));
    }

    pub(crate) fn add_sound(sound: &Arc<SoftwareSound>) {
        SOUND.with(|l| l.borrow_mut().push(Arc::downgrade(sound)));
    }

    /// Runs the decoding of every session for up to `budget` each.
    pub fn pump(budget: std::time::Duration) {
        // (the sound first: what is heard must not run dry)
        let sound: Vec<Arc<SoftwareSound>> = SOUND.with(|l| {
            let mut l = l.borrow_mut();
            l.retain(|w| w.strong_count() > 0);
            l.iter().filter_map(Weak::upgrade).collect()
        });
        for a in sound {
            a.pump(budget);
        }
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
