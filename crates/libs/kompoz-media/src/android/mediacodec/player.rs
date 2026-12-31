//! A MediaCodec session's player thread: its extractors (one per track it plays, each at its own pace), its
//! decoders, its sound and its clock. Commands come from the session (the UI thread) through a channel; what happens
//! goes to the session's listener and its frames to its output.
//!
//! Synchronization: the clock is the sound's (the media time AAudio presents now); without sound — or once the
//! sound has ended before the picture — a monotonic clock at the playback rate. Each decoded picture is held until
//! its time comes on the clock, then rendered (into the ImageReader whose images go to the output, or the native
//! layer's window); a picture already more than [`LATE_US`] behind is dropped (counted). Paused, the picture of the
//! last seek stays shown; a seek shows the frame whose interval contains its target (exact) or the key frame before
//! it (closest sync) even while paused.

#![allow(unsafe_code)]

use super::audio::AudioOut;
use super::ffi::*;
use super::frames;
use super::own_sound::{AudioCodec, OwnSound};
use super::software::{ExtractorSource, SoftVideo};
use super::source::{Source, SourceReader};
use crate::android::ndk_media::{
    self, CONTAINER_TRACK, GaplessTrim, SoundDecoder, TrackFormat, VideoDecoderChoice, VideoPath,
};
use crate::android::wire::VideoDescription;
use kompoz_media_engine::audio::{EffectsProcessor, SilenceSkipper};
use kompoz_media_engine::engine::{SessionErrorKind, SessionListener, VideoOutput, unplayable_sound};
use kompoz_media_engine::probe::{Budget, ProbeOutcome, probe_source};
use kompoz_media_engine::progressive::ProgressiveStream;
use kompoz_media_engine::software_video::demux::{Container, VideoDemuxer};
use kompoz_media_engine::software_video::{CodedFrame, CodedSource, SoftwareVideoDecoder, SourceNext, VideoCodec};
use kompoz_media_engine::sound::{ContainerSound, SoundContainer, SoundNext, SoundReader, container_sound, dts_core};
use kompoz_media_engine::time_stretch::TimeStretch;
use kompoz_media_engine::{
    ColorTransfer, DynamicHdr, ExtensionRendererMode, LogCurve, MediaInfo, MediaTrack, TrackType,
};
use kompoz_video::container::Seekable;
use kompoz_video::dynamic::{SampleCodec, hdr10plus_in_sample};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A picture this far behind the clock is dropped rather than shown.
const LATE_US: i64 = 40_000;
/// How much decoded sound is kept queued ahead of the output.
const AUDIO_AHEAD_US: i64 = 250_000;

/// What the session asks of its thread.
pub enum Command {
    Play,
    Pause,
    Seek {
        position_ms: i64,
        exact: bool,
    },
    Volume(f32),
    /// (stage 21) The output device (an `AudioDeviceInfo` id; 0: the media route).
    AudioDevice(i32),
    Rate {
        rate: f32,
        keep_pitch: bool,
    },
    Looping(bool),
    SkipSilence(bool),
    Effects(Arc<Mutex<EffectsProcessor>>),
    Select(TrackType, usize),
    Clear(TrackType),
    /// The native layer's window (none: frames to the output again).
    Surface(Option<Window>),
    /// The audio focus or the route: 0 lost, 1 lost for a while, 2 duck, 3 back, 4 headphones unplugged.
    Interruption(i32),
    /// (stage 21) The playlist's next item, played after this one in the same sound stream (a gapless join).
    QueueNext(String),
    ClearNext,
    Release,
}

/// What the session reads of its thread without asking (cheap, any rate).
#[derive(Default)]
pub struct Status {
    /// The clock: media µs at a monotonic ns, moving at `rate_milli` / 1000 while playing.
    pub base_us: AtomicI64,
    pub base_ns: AtomicI64,
    pub rate_milli: AtomicI64,
    pub playing: AtomicBool,
    pub displayed_us: AtomicI64,
    pub rendered: AtomicI64,
    pub dropped: AtomicI64,
    pub buffered_us: AtomicI64,
    /// The session was released: no frame goes to its output any more.
    pub released: AtomicBool,
    /// (stage 18) The picture is decoded by KompozR's own decoder: it goes to the output, or to a layer of
    /// KompozR's in a native layer's window (`video_layer`).
    pub software: AtomicBool,
    /// (stage 20) The stream the media is read through as it arrives (an http(s) live stream's), closed as the
    /// session is released: what waits for its bytes on the player's thread ends at once.
    pub stream: Mutex<Option<Arc<ProgressiveStream>>>,
    /// (stage 21) The media is sound alone (or its picture isn't played), read whole (not as it arrives): the next
    /// item of a playlist joins it gaplessly ([`Command::QueueNext`]).
    pub joins: AtomicBool,
}

impl Status {
    /// (stage 20) Keeps `source`'s stream (one read as it arrives) for the release to close; false when the session
    /// was released already (the caller drops the source, which closes its connection). Under the stream's lock, which
    /// the release takes after it marks the session released: either it finds the stream, or this finds it released.
    pub fn keep_stream(&self, source: &Source) -> bool {
        let mut slot = self.stream.lock().unwrap_or_else(|e| e.into_inner());
        if self.released.load(Ordering::Acquire) {
            return false;
        }
        *slot = source.stream().cloned();
        true
    }

    /// The position now, in µs.
    pub fn position_us(&self) -> i64 {
        let base = self.base_us.load(Ordering::Relaxed);
        if !self.playing.load(Ordering::Relaxed) {
            return base;
        }
        let since = (monotonic_ns() - self.base_ns.load(Ordering::Relaxed)).max(0);
        base + since / 1000 * self.rate_milli.load(Ordering::Relaxed) / 1000
    }
}

/// The video track being played.
struct Video {
    index: usize,
    extractor: Extractor,
    codec: Codec,
    format: TrackFormat,
    desc: VideoDescription,
    /// The colours Dolby Vision's base layer is in (its decoder doesn't say them), if decoded so.
    forced: Option<(ColorTransfer, kompoz_media_engine::ColorPrimaries, kompoz_media_engine::YCbCrMatrix)>,
    log: Option<LogCurve>,
    reader: Option<Arc<ImageReader>>,
    reader_format: i32,
    native: Option<Window>,
    input_done: bool,
    output_done: bool,
    held: Option<(usize, AMediaCodecBufferInfo)>,
    /// A seek's target (µs) and whether it is exact, until its picture is shown.
    seeking: Option<(i64, bool)>,
    /// Show the next picture whatever the clock says (the first after opening or a seek).
    show_next: bool,
    /// A picture's duration: as the format's frame rate says (30 fps where it says none — a WebM's), then as the
    /// decoder's pictures are apart (stage 18: an exact seek's picture is the one whose interval holds the target).
    frame_us: i64,
    /// The time of the decoder's last picture since the last seek.
    last_out_us: Option<i64>,
    codec_kind: Option<SampleCodec>,
    /// HDR10+ metadata by the presentation time of the sample it came with.
    dynamic: BTreeMap<i64, DynamicHdr>,
}

/// (stage 18) The first number of the sound tracks of an Ogg file whose picture is Theora's (MediaExtractor reads
/// nothing of it): read by KompozR's demuxer, decoded by KompozR's decoders (`OFF`: not played).
const OWN_SOUND: usize = 2000;

/// Where a sound track's coded frames come from.
enum SoundInput {
    Extractor(Extractor),
    /// One MediaExtractor doesn't list, read from the container itself.
    Container(Box<SoundReader<Seekable<SourceReader>>>),
    /// (stage 18) One KompozR's demuxer reads ([`OWN_SOUND`]), the packet it is at.
    Own(Box<VideoDemuxer>, Option<CodedFrame>),
}

/// What a [`SoundInput`] is at.
enum Coded {
    /// A frame, heard at this time (µs).
    At(i64),
    /// More of the file has to be read first.
    Pending,
    End,
}

impl SoundInput {
    fn seek(&mut self, us: i64) {
        match self {
            SoundInput::Extractor(e) => e.seek(us, AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC),
            SoundInput::Container(r) => r.seek(us),
            SoundInput::Own(d, at) => {
                *at = None;
                d.seek(us);
            }
        }
    }

    fn at(&mut self) -> Coded {
        match self {
            SoundInput::Extractor(e) => e.sample().map_or(Coded::End, |(time, _, _)| Coded::At(time)),
            SoundInput::Container(r) => match r.sample() {
                SoundNext::Sample(s) => Coded::At(s.time_us),
                SoundNext::Pending => Coded::Pending,
                SoundNext::End => Coded::End,
            },
            SoundInput::Own(d, at) => {
                if at.is_none() {
                    match d.next() {
                        SourceNext::Frame(f) => *at = Some(f),
                        SourceNext::Pending => return Coded::Pending,
                        SourceNext::End => return Coded::End,
                    }
                }
                at.as_ref().map_or(Coded::End, |f| Coded::At(f.pts_us))
            }
        }
    }

    /// The frame it is at into `buffer`, going past it: its size (0 where it doesn't fit).
    fn take(&mut self, buffer: &mut [u8]) -> usize {
        match self {
            SoundInput::Extractor(e) => {
                let n = e.read(buffer).max(0) as usize;
                e.advance();
                n
            }
            SoundInput::Container(r) => {
                let mut n = 0;
                if let SoundNext::Sample(s) = r.sample()
                    && let Some(to) = buffer.get_mut(..s.data.len())
                {
                    to.copy_from_slice(&s.data);
                    n = s.data.len();
                }
                r.advance();
                n
            }
            SoundInput::Own(_, at) => {
                let mut n = 0;
                if let Some(f) = at.take()
                    && let Some(to) = buffer.get_mut(..f.data.len())
                {
                    to.copy_from_slice(&f.data);
                    n = f.data.len();
                }
                n
            }
        }
    }
}

/// The audio track being played.
struct Audio {
    index: usize,
    input: SoundInput,
    /// The decoder plays DTS-HD's core alone: it is given nothing else.
    core_only: bool,
    codec: AudioCodec,
    out: Option<AudioOut>,
    stretch: TimeStretch,
    channels: usize,
    rate: u32,
    float: bool,
    input_done: bool,
    output_done: bool,
    /// Samples before this media time (µs) are dropped (a seek's target).
    trim_before: Option<i64>,
    /// The last decoded buffer's time.
    last_pts: i64,
    /// The media time the sound given to the output ends at, µs.
    out_end_us: f64,
    /// (stage 21) Its encoder's delay and padding, dropped sample-exactly.
    trim: GaplessTrim,
    scratch: Vec<f32>,
    stretched: Vec<f32>,
}

/// The subtitle track shown: one MediaExtractor lists (read ahead as playback goes), or one of the container's own
/// (`index` past [`CONTAINER_TRACK`]: its cues read whole on a thread of their own, then shown by the clock).
struct Text {
    index: usize,
    extractor: Option<Extractor>,
    pending: Option<std::sync::mpsc::Receiver<Vec<(i64, i64, String)>>>,
    mime: String,
    /// Cues read ahead: (start µs, end µs, text); an open end until the next one starts.
    cues: Vec<(i64, i64, String)>,
    shown: Vec<String>,
    done: bool,
}

pub struct Player {
    listener: SessionListener,
    /// Why a decoder failed on the way (told at the end of the round), and that one did: nothing plays any more.
    broken: Option<String>,
    failed: bool,
    output: Option<VideoOutput>,
    status: Arc<Status>,
    source: Source,
    formats: Vec<TrackFormat>,
    /// The sound tracks (ndk_media's `sound_tracks`): their indices, what they are.
    sounds: Vec<(usize, TrackFormat)>,
    /// What the container itself says of them.
    sound: Option<ContainerSound>,
    /// Where MediaExtractor's clock starts in an MPEG-TS file's, once sound read from the file itself needed it.
    clock_zero: Option<i64>,
    container_mime: Option<String>,
    video: Option<Video>,
    /// (stage 18) The picture decoded by KompozR's own decoder instead (`video` none then).
    soft: Option<SoftVideo>,
    /// (stage 18) The native layer's window, where KompozR's decoder's frames go while it decodes the picture.
    layer: Option<Arc<Mutex<super::video_layer::LayerHolder>>>,
    /// Which decoders a picture KompozR decodes gets (EngineConfig's extension renderer mode).
    mode: ExtensionRendererMode,
    /// (stage 18) A video track MediaExtractor doesn't list (Theora's, in Ogg or Matroska), read by KompozR's own
    /// demuxer: the contract's `v:1000`.
    own_video: Option<TrackFormat>,
    audio: Option<Audio>,
    text: Option<Text>,
    selected_audio: Option<usize>,
    /// The container's own subtitle tracks (where MediaExtractor lists none: Matroska's), read once as it opens.
    container_text: Vec<crate::text::TextStream>,
    audio_only: bool,
    playing: bool,
    looping: bool,
    rate: f32,
    keep_pitch: bool,
    volume: f32,
    /// (stage 21) The output device the sound plays to (an `AudioDeviceInfo` id; 0: the media route).
    audio_device: i32,
    duck: bool,
    skip_silence: bool,
    skipper: Arc<SilenceSkipper>,
    effects: Option<Arc<Mutex<EffectsProcessor>>>,
    ended: bool,
    /// The audio clock was given up (the sound ended before the picture): the monotonic one runs on.
    audio_clock_done: bool,
    seek_reported: bool,
    /// The audio clock's last value and when it was seen to move (a stream whose device never asks for data —
    /// no audio device — gives up being the clock).
    audio_seen: (i64, i64),
    session: i64,
    interruption_mode: i32,
    /// (stage 20) What it was opened with (a source read as it arrives is opened anew from its start: a seek in it).
    uri: String,
    headers: Vec<u8>,
    /// (stage 21) Opened as a playlist's next item ([`Command::QueueNext`]): its failures logged, not told; what it
    /// would tell as it gets ready kept for when it is heard (`opened`); no sound stream of its own.
    queued: bool,
    opened: Option<(Vec<MediaTrack>, MediaInfo)>,
    /// The next item queued, open, its sound decoder started, waiting for this one's sound to end.
    next: Option<Box<Player>>,
    /// The next item whose sound is being given to the stream behind this one's, until it is heard: then it is the
    /// player's media (`adopt_joined`), told as the item's transition.
    joined: Option<Box<Player>>,
    /// The items joined so far (what the sound stream's samples are told apart by).
    item: u64,
}

/// A track's format read.
pub fn read_format_public(f: &Format) -> TrackFormat {
    read_format(f)
}

fn read_format(f: &Format) -> TrackFormat {
    let mime = f.string(c"mime").unwrap_or_default();
    let csd0 = f.buffer(c"csd-0");
    // (an avcC/hvcC record's length size: avcC byte 4's low 2 bits + 1, hvcC byte 21's; else 4 — Annex B is found
    // by its start codes)
    let nal_length_size = match (mime.as_str(), &csd0) {
        ("video/avc", Some(c)) if c.len() > 4 && c[0] == 1 => (c[4] & 3) as usize + 1,
        ("video/hevc", Some(c)) if c.len() > 21 && c[0] == 1 => (c[21] & 3) as usize + 1,
        _ => 4,
    };
    TrackFormat {
        language: f.string(c"language"),
        title: f.string(c"title"),
        duration_us: f.long(c"durationUs"),
        width: f.int(c"width").unwrap_or(0),
        height: f.int(c"height").unwrap_or(0),
        frame_rate: f.float(c"frame-rate"),
        bitrate: f.int(c"bitrate"),
        channels: f.int(c"channel-count"),
        sample_rate: f.int(c"sample-rate"),
        rotation: f.int(c"rotation-degrees").unwrap_or(0),
        sar: f.int(c"sar-width").zip(f.int(c"sar-height")),
        color_standard: f.int(c"color-standard"),
        color_range: f.int(c"color-range"),
        color_transfer: f.int(c"color-transfer"),
        hdr_static_info: f.buffer(c"hdr-static-info"),
        profile: f.int(c"profile"),
        dolby_vision_record: if mime == "video/dolby-vision" { f.buffer(c"csd-2") } else { None },
        is_default: f.int(c"is-default").unwrap_or(0) != 0,
        track_id: f.int(c"track-id"),
        nal_length_size,
        configuration: csd0,
        mime,
    }
}

/// How a session opens: its HTTP headers (NUL-ended texts), whether only its sound plays, its id, its interruption
/// mode (0 exclusive focus, 1 mixing, 2 ducking others).
pub struct Opening {
    pub headers: Vec<u8>,
    pub audio_only: bool,
    pub session: i64,
    pub interruption_mode: i32,
    /// (stage 18) Which decoders a video KompozR decodes gets.
    pub extension_renderer_mode: ExtensionRendererMode,
    /// (stage 21) A playlist's next item, opened ahead ([`Player::queued`]).
    pub queued: bool,
}

impl Player {
    /// Opens `uri` (on this, the player's thread), reports ready or an error; none on an error.
    pub fn open(
        uri: &str,
        listener: SessionListener,
        output: Option<VideoOutput>,
        status: Arc<Status>,
        opening: Opening,
    ) -> Option<Player> {
        let Opening { headers, audio_only, session, interruption_mode, extension_renderer_mode, queued } = opening;
        let fail = |kind: SessionErrorKind, message: String| {
            super::super::log_error(&format!("kompoz: MediaCodec engine: {message}"));
            if !queued {
                listener.on_error(kind, message);
            }
        };
        let source = match Source::open(uri, &headers) {
            Ok(s) => s,
            Err((kind, message)) => {
                fail(kind, message);
                return None;
            }
        };
        // (stage 20: released while the source opened — a stop() of the state's —: the source dropped, its connection
        // closed at once rather than once the extractor has read the header for nothing; under the stream's lock, as
        // the release takes it after it is marked released)
        if !status.keep_stream(&source) {
            return None;
        }
        // (a file whose end isn't known is the extractor's alone: seeking in it reads it again from its start)
        let budget =
            if matches!(source, Source::Http(_) | Source::Live { .. }) { Budget::REMOTE } else { Budget::LOCAL };
        let whole = || source.reader().and_then(|r| r.len().filter(|n| *n > 0).map(|n| Seekable(r, n)));
        let sound = whole().and_then(|mut file| container_sound(&mut file, budget));
        let (mut formats, mut container_mime) = (Vec::new(), None);
        match source.extractor() {
            Ok(probe) => {
                let format = |i| probe.track_format(i).map(|f| read_format(&f)).unwrap_or_default();
                formats = (0..probe.track_count()).map(format).collect();
                container_mime = probe.file_format().and_then(|f| f.string(c"mime"));
            }
            // (a file with nothing but sound it doesn't know, or with a picture KompozR reads itself: Theora's)
            Err(_) if sound.as_ref().is_some_and(|s| s.tracks.iter().any(|t| t.coding.is_some())) => {}
            Err(_) if own_video_format(&source).is_some() => {}
            // (stage 21) (an AIFF, CAF, WavPack, Monkey's Audio or DSD file: KompozR's to read)
            Err(_) if !own_sounds(&source, &OWN_SOUND_CONTAINERS[1..]).is_empty() => {}
            Err((kind, message)) => {
                // (what KompozR's own reader finds there too, logged: an Ogg Theora file only it reads, failing once
                // on CI's emulator, says why)
                super::super::log_error(&format!(
                    "kompoz: MediaCodec engine: KompozR's reader: {}",
                    own_reading(&source)
                ));
                fail(kind, message);
                return None;
            }
        }
        let mut sounds = ndk_media::sound_tracks(&formats, sound.as_ref());
        if formats.iter().all(|f| f.duration_us.is_none())
            && !sounds.is_empty()
            && let Some(ProbeOutcome::Known(known)) = whole().map(|mut file| probe_source(&mut file, budget))
        {
            container_mime = container_mime.or(known.mime_type);
            sounds.iter_mut().for_each(|s| s.1.duration_us = known.duration_ms.map(|ms| ms * 1000));
        }
        status.rate_milli.store(1000, Ordering::Relaxed);
        status.base_ns.store(monotonic_ns(), Ordering::Relaxed);
        let mut player = Player {
            listener: listener.clone(),
            broken: None,
            failed: false,
            output,
            status,
            source,
            formats,
            sounds,
            sound,
            clock_zero: None,
            container_mime,
            video: None,
            soft: None,
            layer: None,
            mode: extension_renderer_mode,
            own_video: None,
            audio: None,
            text: None,
            selected_audio: None,
            container_text: Vec::new(),
            audio_only,
            playing: false,
            looping: false,
            rate: 1.0,
            keep_pitch: true,
            volume: 1.0,
            audio_device: 0,
            duck: false,
            skip_silence: false,
            skipper: SilenceSkipper::new(),
            effects: None,
            ended: false,
            audio_clock_done: false,
            seek_reported: true,
            audio_seen: (i64::MIN, 0),
            session,
            interruption_mode,
            uri: uri.to_string(),
            headers,
            queued,
            opened: None,
            next: None,
            joined: None,
            item: 0,
        };
        let pick = |kind: TrackType| {
            let of_kind: Vec<usize> = (0..player.formats.len())
                .filter(|&i| ndk_media::track_kind(&player.formats[i].mime) == Some(kind))
                .collect();
            of_kind.iter().copied().find(|&i| player.formats[i].is_default).or(of_kind.first().copied())
        };
        let (mut video_index, mut audio_index) = (pick(TrackType::VIDEO), player.default_sound());
        // (stage 18: a picture MediaExtractor doesn't list — Theora's —, read by KompozR's own demuxer)
        if video_index.is_none() && !audio_only {
            player.own_video = own_video_format(&player.source);
            video_index = player.own_video.as_ref().map(|_| CONTAINER_TRACK);
        }
        // (stage 18: an Ogg file's sound beside Theora's picture, of which MediaExtractor reads nothing)
        // (and a FLAC file's sound where KompozR's decoder is wanted: MediaExtractor gives it decoded, `audio/raw`)
        let flac_ours = !player.sounds.is_empty()
            && player.sounds.iter().all(|(_, f)| f.mime == "audio/raw")
            && kompoz_media_engine::software_video::sound::uses_ours_for_sound(player.mode, "audio/flac", true);
        if flac_ours
            && let sounds = own_sounds(&player.source, &[Container::Flac])
            && !sounds.is_empty()
        {
            player.sounds = sounds;
            audio_index = player.default_sound();
        }
        if player.sounds.is_empty() {
            // (stage 21: and the sound files MediaExtractor doesn't read — AIFF, CAF, WavPack, Monkey's Audio, DSD)
            player.sounds = own_sounds(&player.source, &OWN_SOUND_CONTAINERS);
            audio_index = player.default_sound();
            // (`OFF`: neither its picture nor its sound KompozR's; said as the picture's, as for a Matroska's Theora)
            if let Some(format) = &player.own_video
                && let VideoPath::Unsupported(why) = super::video_path(format, player.mode)
                && !player.sounds.is_empty()
                && audio_index.is_none()
            {
                fail(SessionErrorKind::Codec, why);
                return None;
            }
        }
        // (subtitles MediaExtractor doesn't list — all of Matroska's —: read from the container itself)
        if pick(TrackType::TEXT).is_none()
            && let Some(reader) = player.source.reader()
            && let Ok(found) = crate::text::read(reader, false)
        {
            player.container_text = found.streams;
        }
        // (sound no decoder plays and no picture: the error ExoPlayer's engine gives too — the common rule)
        if let Some(message) = unplayable_sound(&player.tracks(), !audio_only) {
            fail(SessionErrorKind::Codec, message);
            return None;
        }
        if audio_index.is_none() && (video_index.is_none() || (audio_only && !player.sounds.is_empty())) {
            fail(SessionErrorKind::Source, "the media has no track this device plays".into());
            return None;
        }
        if audio_index.is_none()
            && let Some((_, f)) = player.sounds.first()
        {
            super::super::log_error(&format!("kompoz: MediaCodec engine: no sound: no decoder for {}", f.mime));
        }
        if let Some(i) = video_index.filter(|_| !audio_only)
            && let Err((kind, message)) = player.start_video(i, 0)
        {
            fail(kind, message);
            return None;
        }
        if let Some(i) = audio_index {
            match player.start_audio(i, 0) {
                Ok(()) => player.selected_audio = Some(i),
                // (a picture without its sound plays: the sound's failure is logged)
                Err((_, message)) if player.video.is_some() => {
                    super::super::log_error(&format!("kompoz: MediaCodec engine: no sound: {message}"))
                }
                Err((kind, message)) => {
                    fail(kind, message);
                    return None;
                }
            }
        }
        // (the subtitles the media shows by default — its default or forced track —, as ExoPlayer's track selector
        // shows them: the first such track MediaExtractor lists, else the first of the container's own)
        let default_text = (0..player.formats.len())
            .find(|&i| {
                ndk_media::track_kind(&player.formats[i].mime) == Some(TrackType::TEXT) && player.formats[i].is_default
            })
            .or_else(|| player.container_text.iter().position(|t| t.default).map(|i| CONTAINER_TRACK + i));
        if let Some(i) = default_text
            && let Err((_, message)) = player.start_text(i)
        {
            super::super::log_error(&format!("kompoz: MediaCodec engine: no subtitles: {message}"));
        }
        let video = player.video.as_ref().map(|v| &v.format).or(player.soft.as_ref().map(|s| &s.format));
        let audio = audio_index.and_then(|i| player.sounds.iter().find(|s| s.0 == i)).map(|s| &s.1);
        let mut info =
            ndk_media::media_info(video, audio.filter(|_| player.audio.is_some()), player.container_mime.clone());
        // (stage 20: a stream read as it arrives can't be sought in — Media3's isCurrentMediaItemSeekable false —, and
        // its readers' waits for its bytes are the engine's buffering)
        info.seekable = player.source.stream().is_none();
        player.watch_stream();
        // (stage 21: sound alone, read whole: a playlist's next item may join it)
        let joins = player.audio.is_some() && player.video.is_none() && player.soft.is_none() && info.seekable;
        player.status.joins.store(joins, Ordering::Relaxed);
        if queued {
            player.opened = Some((player.tracks(), info));
            return Some(player);
        }
        // The tracks first, then ready, as ExoPlayer's onTracksChanged comes before STATE_READY: a player ready knows
        // them (queued together: the UI thread never sees it ready without them).
        listener.on_tracks_and_ready(player.tracks(), info);
        Some(player)
    }

    /// The tracks as the contract lists them.
    fn tracks(&self) -> Vec<MediaTrack> {
        let selected = |kind: TrackType, i: usize| match kind {
            TrackType::VIDEO => {
                self.video.as_ref().is_some_and(|v| v.index == i) || self.soft.as_ref().is_some_and(|s| s.index == i)
            }
            TrackType::AUDIO => self.audio.as_ref().is_some_and(|a| a.index == i),
            TrackType::TEXT => self.text.as_ref().is_some_and(|t| t.index == i),
        };
        // (the pictures, the sound in the file's order, the subtitles)
        let of = |kind: TrackType| {
            let listed = self.formats.iter().enumerate();
            listed.filter(move |(_, f)| ndk_media::track_kind(&f.mime) == Some(kind)).map(move |(i, f)| (i, f, kind))
        };
        let sounds = self.sounds.iter().map(|(i, f)| (*i, f, TrackType::AUDIO));
        let own = self.own_video.iter().map(|f| (CONTAINER_TRACK, f, TrackType::VIDEO));
        let mut tracks: Vec<MediaTrack> = of(TrackType::VIDEO)
            .chain(own)
            .chain(sounds)
            .chain(of(TrackType::TEXT))
            .filter_map(|(i, f, kind)| {
                let mut track = ndk_media::media_track(i, f, selected(kind, i))?;
                track.playable = match kind {
                    TrackType::AUDIO => self.sound_decoder(i, f).is_some(),
                    // (stage 18: KompozR's own decoder counted, as the mode lets it)
                    TrackType::VIDEO => ndk_media::video_playable(&super::video_path(f, self.mode), super::has_decoder),
                    TrackType::TEXT => true,
                };
                Some(track)
            })
            .collect();
        for (i, stream) in self.container_text.iter().enumerate() {
            let index = CONTAINER_TRACK + i;
            let mut track = MediaTrack::new(ndk_media::track_id(TrackType::TEXT, index), TrackType::TEXT);
            track.language = stream.language.clone();
            track.label = stream.label.clone();
            track.selected = selected(TrackType::TEXT, index);
            track.sample_mime_type = Some(stream.codec.mime().to_string());
            tracks.push(track);
        }
        tracks
    }

    /// How the sound track `index` is decoded, if this device can.
    fn sound_decoder(&self, index: usize, format: &TrackFormat) -> Option<SoundDecoder> {
        if index >= OWN_SOUND {
            let ours = kompoz_media_engine::software_video::sound::uses_ours_for_sound(self.mode, &format.mime, false);
            return ours.then(|| SoundDecoder { mime: format.mime.clone(), core_only: false });
        }
        // (stage 18) KompozR's decoders for a track MediaExtractor reads, as the mode says (as for the picture)
        let ours = index < CONTAINER_TRACK && self.sound_is_ours(index, &format.mime);
        if ours {
            return Some(SoundDecoder { mime: format.mime.clone(), core_only: false });
        }
        ndk_media::sound_decoder(index, format, self.sound.as_ref(), super::has_decoder)
    }

    /// Whether KompozR decodes the sound track `index` (else the device's MediaCodec).
    /// (PCM — WAV's, a FLAC file's as MediaExtractor gives it — is played as it is: no decoder of KompozR's for it
    /// here, `PREFER` too.)
    fn sound_is_ours(&self, index: usize, mime: &str) -> bool {
        use kompoz_media_engine::software_video::sound::{SoundCodec, uses_ours_for_sound};
        let pcm = matches!(SoundCodec::of_mime(mime), Some(SoundCodec::Pcm(_)));
        index >= OWN_SOUND
            || index < CONTAINER_TRACK && !pcm && uses_ours_for_sound(self.mode, mime, super::has_decoder(mime))
    }

    /// The sound track played unless another is chosen.
    fn default_sound(&self) -> Option<usize> {
        ndk_media::default_sound(&self.sounds, |i, f| self.sound_decoder(i, f).is_some())
    }

    /// The sound track `index` read from the container itself.
    fn container_input(&mut self, index: usize) -> Option<SoundInput> {
        let open = |source: &Source| source.reader().and_then(|r| r.len().map(|n| Seekable(r, n)));
        let sound = self.sound.as_ref()?;
        let zero = match self.clock_zero {
            Some(zero) => zero,
            None if sound.container() != SoundContainer::MpegTs => 0,
            // (the first picture MediaExtractor gives, else its first sound, found in the file again)
            None => {
                let of = |kind| self.formats.iter().position(|f| ndk_media::track_kind(&f.mime) == Some(kind));
                let video = of(TrackType::VIDEO);
                let first = video.or(of(TrackType::AUDIO)).and_then(|i| {
                    let extractor = self.source.extractor().ok()?;
                    extractor.select(i);
                    let (time, _, size) = extractor.sample()?;
                    // (more than any picture's: damage)
                    let mut data = vec![0; size.min(32 << 20)];
                    let n = extractor.read(&mut data).max(0) as usize;
                    data.truncate(n);
                    Some((time, data))
                });
                let first = first.as_ref().map(|(time, data)| (*time, &data[..]));
                sound.clock_zero(&mut open(&self.source)?, video.is_some(), first)
            }
        };
        self.clock_zero = Some(zero);
        let reader = SoundReader::new(open(&self.source)?, sound, index - CONTAINER_TRACK, zero)?;
        Some(SoundInput::Container(Box::new(reader)))
    }

    fn start_video(&mut self, index: usize, at_us: i64) -> Result<(), (SessionErrorKind, String)> {
        let format = match index.checked_sub(CONTAINER_TRACK) {
            Some(_) => self.own_video.clone(),
            None => self.formats.get(index).cloned(),
        };
        let format = format.ok_or((SessionErrorKind::Source, format!("no video track {index}")))?;
        let (mime, forced) = match super::video_path(&format, self.mode) {
            VideoPath::Device(VideoDecoderChoice::Mime { mime, colors }) => (mime, colors),
            VideoPath::Ours(codec) => return self.start_soft(index, format, codec, at_us),
            VideoPath::Device(VideoDecoderChoice::Unsupported(why)) | VideoPath::Unsupported(why) => {
                return Err((SessionErrorKind::Codec, why));
            }
        };
        self.status.software.store(false, Ordering::Relaxed);
        let extractor = self.source.extractor()?;
        extractor.select(index);
        extractor.seek(at_us, AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
        let codec =
            Codec::decoder(&mime).ok_or((SessionErrorKind::Codec, format!("no decoder for {mime} on this device")))?;
        let track_format = extractor.track_format(index).ok_or((SessionErrorKind::Source, "no track format".into()))?;
        if mime != format.mime {
            // (Dolby Vision's base layer: its codec's MIME type for the decoder)
            track_format.set_string(c"mime", &mime);
        }
        let ten_bit = ndk_media::high_depth(&format) || forced.is_some_and(|f| f.0.is_hdr());
        let hardware = kompoz_video::video_imports().android_hardware_buffers && !kompoz_video::import_failed();
        let (reader_format, usage) = if hardware {
            (AIMAGE_FORMAT_PRIVATE, AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE)
        } else if ten_bit && super::super::ndk::api_level() >= 31 {
            (frames::AIMAGE_FORMAT_YCBCR_P010, AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN)
        } else {
            (AIMAGE_FORMAT_YUV_420_888, AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN)
        };
        let (w, h) = (format.width.max(16), format.height.max(16));
        let reader = ImageReader::new(w, h, reader_format, usage, 8).map(Arc::new);
        // (the native layer's window: the decoder's, KompozR's layer gone from it)
        let native = self.video.as_mut().and_then(|v| v.native.take()).or_else(|| self.layer_window());
        self.update_layer(false);
        let window = native.as_ref().map(|n| n.0).or(reader.as_ref().map(|r| r.window)).unwrap_or(std::ptr::null_mut());
        if !codec.start(&track_format, window) {
            return Err((SessionErrorKind::Codec, format!("the {mime} decoder ({}) refused the stream", codec.name())));
        }
        // (stage 17 V9: MP4 and Matroska metadata read as every engine reads them)
        let log = self.source.reader().and_then(|r| {
            let len = r.len().unwrap_or(0);
            kompoz_video::container::probe(&mut kompoz_video::container::Seekable(r, len)).log
        });
        let mut desc = format.video_description(if ten_bit { 10 } else { 8 });
        apply_forced(&mut desc, forced, log);
        let fps = format.frame_rate.filter(|f| *f > 0.0).unwrap_or(30.0);
        let codec_kind = match mime.as_str() {
            "video/hevc" => Some(SampleCodec::Hevc),
            "video/avc" => Some(SampleCodec::H264),
            "video/av01" => Some(SampleCodec::Av1),
            _ => None,
        };
        self.video = Some(Video {
            index,
            extractor,
            codec,
            format,
            desc,
            forced,
            log,
            reader,
            reader_format,
            native,
            input_done: false,
            output_done: false,
            held: None,
            seeking: Some((at_us, true)),
            show_next: true,
            frame_us: (1_000_000.0 / fps) as i64,
            last_out_us: None,
            codec_kind,
            dynamic: BTreeMap::new(),
        });
        Ok(())
    }

    /// (stage 18) The video track `index` decoded by KompozR's own decoder (`codec`), from `at_us`: its frames from
    /// KompozR's demuxer where it reads the container's video — a track MediaExtractor doesn't list, a Matroska or
    /// WebM file's (MediaExtractor gives no HDR10+ of WebM's BlockAdditional on some devices, and lands key-frame
    /// seeks on the cue point) —, else from an extractor of its own.
    fn start_soft(
        &mut self,
        index: usize,
        format: TrackFormat,
        codec: VideoCodec,
        at_us: i64,
    ) -> Result<(), (SessionErrorKind, String)> {
        let output = self.output.clone().ok_or((SessionErrorKind::Unknown, "no video output".to_string()))?;
        let (source, config, hints): (Box<dyn CodedSource>, Vec<u8>, _) = if index >= CONTAINER_TRACK {
            let demuxer =
                open_demuxer(&self.source).ok_or((SessionErrorKind::Source, "the media can't be read".into()))?;
            let stream = demuxer.info().video.clone().ok_or((SessionErrorKind::Source, "no video stream".into()))?;
            (Box::new(demuxer), stream.config, stream.hints)
        } else if let Some(demuxer) = open_demuxer(&self.source).filter(|d| {
            d.info().container == Container::Matroska && d.info().video.as_ref().is_some_and(|v| v.codec == Some(codec))
        }) {
            let stream = demuxer.info().video.clone().ok_or((SessionErrorKind::Source, "no video stream".into()))?;
            (Box::new(demuxer), stream.config, stream.hints)
        } else {
            let extractor = self.source.extractor()?;
            extractor.select(index);
            let config = format.configuration.clone().unwrap_or_default();
            let hints = ndk_media::stream_hints(&format);
            (Box::new(ExtractorSource { extractor, codec, buffer: Vec::new() }), config, hints)
        };
        let decoder = SoftwareVideoDecoder::new(codec, &config, hints, 0).map_err(|e| (SessionErrorKind::Codec, e))?;
        self.video = None;
        self.status.software.store(true, Ordering::Relaxed);
        self.soft = Some(SoftVideo::start(index, format, source, decoder, output, self.status.clone(), at_us));
        // (a native layer's window: the frames shown there)
        self.update_layer(true);
        Ok(())
    }

    fn start_audio(&mut self, index: usize, at_us: i64) -> Result<(), (SessionErrorKind, String)> {
        let no_track = || (SessionErrorKind::Source, format!("no sound track {index}"));
        let format = self.sounds.iter().find(|s| s.0 == index).map(|s| s.1.clone()).ok_or_else(no_track)?;
        let no_decoder = || (SessionErrorKind::Codec, format!("no decoder for {}", format.mime));
        let SoundDecoder { mime, core_only } = self.sound_decoder(index, &format).ok_or_else(no_decoder)?;
        if index >= OWN_SOUND {
            let config = format.configuration.clone().unwrap_or_default();
            let (rate, channels) = (
                format.sample_rate.unwrap_or(48_000).max(8000) as u32,
                format.channels.unwrap_or(2).clamp(1, 8) as usize,
            );
            let mut input = own_sound_input(&self.source, index - OWN_SOUND).ok_or_else(no_track)?;
            input.seek(at_us);
            let own = OwnSound::with_config(&mime, &config, rate, channels).ok_or_else(no_decoder)?;
            // (stage 21: its delay before its first packet's time — the demuxer's times start below 0 —, its end
            // where the container says)
            let trim = GaplessTrim::new(0, 0, own_sound_end(&self.source, index - OWN_SOUND));
            let codec = AudioCodec::Ours(Box::new(own));
            return self.start_audio_with(index, input, core_only, codec, at_us, format, trim);
        }
        let (mut input, listed) = if index >= CONTAINER_TRACK {
            (self.container_input(index).ok_or_else(no_track)?, None)
        } else {
            let extractor = self.source.extractor()?;
            extractor.select(index);
            let listed = extractor.track_format(index);
            (SoundInput::Extractor(extractor), listed)
        };
        // (stage 21) The encoder's delay and padding, as MediaExtractor reads them (LAME's or Xing's header, MP4's
        // iTunSMPB or edit list), dropped here sample-exactly — the decoder told neither, not to drop them too
        let gapless =
            |key: &std::ffi::CStr| listed.as_ref().and_then(|f| f.int(key)).filter(|n| *n > 0).unwrap_or(0) as u64;
        let trim = GaplessTrim::new(gapless(c"encoder-delay"), gapless(c"encoder-padding"), None);
        if let Some(f) = &listed {
            f.set_int(c"encoder-delay", 0);
            f.set_int(c"encoder-padding", 0);
        }
        input.seek(at_us);
        let channels = format.channels.unwrap_or(2).clamp(1, 8) as usize;
        let rate = format.sample_rate.unwrap_or(48_000).max(8000) as u32;
        let ours = self.sound_is_ours(index, &mime);
        if ours {
            let own = OwnSound::new(&mime, listed.as_ref(), rate, channels).ok_or_else(no_decoder)?;
            let codec = AudioCodec::Ours(Box::new(own));
            return self.start_audio_with(index, input, core_only, codec, at_us, format, trim);
        }
        let codec = Codec::decoder(&mime).ok_or_else(no_decoder)?;
        // (the extractor's format where it names the codec rightly; what else is in one that doesn't is wrong too)
        let track_format = match listed.filter(|f| f.string(c"mime").as_deref() == Some(&mime)) {
            Some(f) => f,
            None => {
                let f = Format::new().ok_or((SessionErrorKind::Unknown, "no MediaFormat".to_string()))?;
                f.set_string(c"mime", &mime);
                f.set_int(c"channel-count", format.channels.unwrap_or(2));
                f.set_int(c"sample-rate", format.sample_rate.unwrap_or(48_000));
                // (a DTS-HD frame's size and more)
                f.set_int(c"max-input-size", 64 * 1024);
                let track = index.checked_sub(CONTAINER_TRACK).and_then(|n| self.sound.as_ref()?.tracks.get(n));
                if let Some(t) = track.filter(|t| !t.config.is_empty()) {
                    f.set_buffer(c"csd-0", &t.config);
                }
                f
            }
        };
        if !codec.start(&track_format, std::ptr::null_mut()) {
            return Err((SessionErrorKind::Codec, format!("the {mime} decoder refused the stream")));
        }
        self.start_audio_with(index, input, core_only, AudioCodec::Platform(codec), at_us, format, trim)
    }

    /// The sound track `index` played from `input` through `codec` from `at_us`, `trim` dropping its encoder's delay
    /// and padding.
    #[allow(clippy::too_many_arguments)]
    fn start_audio_with(
        &mut self,
        index: usize,
        input: SoundInput,
        core_only: bool,
        codec: AudioCodec,
        at_us: i64,
        format: TrackFormat,
        mut trim: GaplessTrim,
    ) -> Result<(), (SessionErrorKind, String)> {
        let channels = format.channels.unwrap_or(2).clamp(1, 8) as usize;
        let rate = format.sample_rate.unwrap_or(48_000).max(8000) as u32;
        // (a playlist's next item opened ahead: its sound goes to the stream of the item before, not one of its own)
        let out = if self.queued { None } else { AudioOut::open(rate, channels, self.audio_device) };
        if out.is_none() && !self.queued {
            super::super::log_error("kompoz: MediaCodec engine: AAudio couldn't open a stream");
        }
        // (from the start: the delay dropped by its frames, not by their times — which MediaExtractor gives with an
        // edit list's shift or without —; from elsewhere: by the seek's target)
        trim.restart(at_us == 0);
        let trim_before = if at_us == 0 && trim.skips() { None } else { Some(at_us) };
        let mut stretch = TimeStretch::new(channels, rate);
        stretch.set(self.rate, self.keep_pitch);
        // (the samples as the decoder gives them: 16 bits unless it says floats — none is asked for floats: WAV's raw
        // decoder echoes such a request and still gives 16 bits)
        let float = codec.output_shape().is_some_and(|s| s.2);
        let mut audio = Audio {
            index,
            input,
            core_only,
            codec,
            out,
            stretch,
            channels,
            rate,
            float,
            input_done: false,
            output_done: false,
            trim_before,
            last_pts: at_us,
            out_end_us: at_us as f64,
            trim,
            scratch: Vec::new(),
            stretched: Vec::new(),
        };
        if let Some(out) = &mut audio.out {
            out.set_volume(self.gain());
            if self.playing {
                out.play();
            }
        }
        if let Some(effects) = &self.effects {
            effects.lock().unwrap_or_else(|e| e.into_inner()).set_format(channels, rate);
        }
        self.audio = Some(audio);
        Ok(())
    }

    fn start_text(&mut self, index: usize) -> Result<(), (SessionErrorKind, String)> {
        if index >= CONTAINER_TRACK {
            let stream = index - CONTAINER_TRACK;
            if stream >= self.container_text.len() {
                return Err((SessionErrorKind::Source, format!("no subtitle track {index}")));
            }
            let reader = self.source.reader().ok_or((SessionErrorKind::Source, "the media can't be read".into()))?;
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = std::thread::Builder::new().name("kompoz-subtitles".into()).spawn(move || {
                let _ = super::super::thread_env();
                let cues = crate::text::read(reader, true)
                    .map(|found| {
                        found
                            .cues
                            .into_iter()
                            .filter(|c| c.stream == stream)
                            .map(|c| (c.start_ms * 1000, c.end_ms * 1000, c.text))
                            .collect()
                    })
                    .unwrap_or_default();
                let _ = tx.send(cues);
            });
            self.text = Some(Text {
                index,
                extractor: None,
                pending: Some(rx),
                mime: String::new(),
                cues: Vec::new(),
                shown: Vec::new(),
                done: true,
            });
            return Ok(());
        }
        let extractor = self.source.extractor()?;
        extractor.select(index);
        // (a little before now: a cue already showing is read too)
        extractor.seek((self.clock_us() - 10_000_000).max(0), AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
        self.text = Some(Text {
            index,
            extractor: Some(extractor),
            pending: None,
            mime: self.formats[index].mime.clone(),
            cues: Vec::new(),
            shown: Vec::new(),
            done: false,
        });
        Ok(())
    }

    fn gain(&self) -> f32 {
        self.volume * if self.duck { 0.2 } else { 1.0 }
    }

    /// The clock, µs.
    fn clock_us(&self) -> i64 {
        // (paused: where it was paused — a paused AAudio stream's timestamp is the last one taken while playing, and
        // what it says was presented by then put the position up to its age back: a frame or two before the one on
        // screen, stage 18 on a phone)
        if !self.playing {
            return self.status.position_us();
        }
        if !self.audio_clock_done
            && let Some(position) = self.audio.as_ref().and_then(|a| a.out.as_ref()).and_then(AudioOut::position_us)
        {
            return position;
        }
        self.status.position_us()
    }

    /// Sets the monotonic clock to `us` now.
    fn set_clock(&self, us: i64) {
        self.status.base_us.store(us, Ordering::Relaxed);
        self.status.base_ns.store(monotonic_ns(), Ordering::Relaxed);
    }

    /// Runs until released.
    pub fn run(mut self, commands: Receiver<Command>) {
        loop {
            let wait = self.wait();
            match commands.recv_timeout(wait) {
                Ok(Command::Release) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(command) => {
                    self.command(command);
                    // (every command waiting, then the media)
                    while let Ok(c) = commands.try_recv() {
                        if matches!(c, Command::Release) {
                            self.release();
                            return;
                        }
                        self.command(c);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.step();
        }
        self.release();
    }

    fn release(&mut self) {
        if self.interruption_mode != 1 {
            super::abandon_focus(self.session);
        }
        // (the decoders first: they stop writing into the reader before it goes)
        self.video = None;
        self.layer = None;
        self.update_layer(false);
        // (KompozR's decoder's thread stopped: a frame it handed over as the session was released goes too)
        if self.soft.take().is_some()
            && self.status.released.load(Ordering::Relaxed)
            && let Some(output) = &self.output
        {
            output.clear();
        }
        self.audio = None;
        self.text = None;
    }

    /// How long to wait for a command before stepping again.
    fn wait(&self) -> Duration {
        let busy = self.video.as_ref().is_some_and(|v| v.seeking.is_some() || v.show_next)
            || self.soft.as_ref().is_some_and(|s| s.seeking.is_some())
            || (self.playing && !self.ended);
        Duration::from_millis(if busy { 4 } else { 50 })
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Play => {
                if self.interruption_mode != 1 && !super::request_focus(self.session, self.interruption_mode) {
                    self.listener.on_paused_by_engine();
                    return;
                }
                self.playing = true;
                if self.ended {
                    // (play after the end: from the start, as the contract's state asks by seeking first anyway)
                    self.ended = false;
                }
                let now = self.clock_us();
                self.set_clock(now);
                self.status.playing.store(true, Ordering::Relaxed);
                if let Some(out) = self.audio.as_mut().and_then(|a| a.out.as_mut()) {
                    out.play();
                }
                self.wake_soft();
            }
            Command::Pause => self.pause(),
            Command::Seek { position_ms, exact } => self.seek(position_ms * 1000, exact),
            Command::AudioDevice(id) => {
                self.audio_device = id;
                if let Some(out) = self.audio.as_mut().and_then(|a| a.out.as_mut()) {
                    out.set_device(id);
                }
            }
            Command::Volume(v) => {
                self.volume = v;
                let gain = self.gain();
                if let Some(out) = self.audio.as_ref().and_then(|a| a.out.as_ref()) {
                    out.set_volume(gain);
                }
            }
            Command::Rate { rate, keep_pitch } => {
                let now = self.clock_us();
                self.rate = rate;
                self.keep_pitch = keep_pitch;
                self.set_clock(now);
                self.status.rate_milli.store((rate * 1000.0) as i64, Ordering::Relaxed);
                if let Some(a) = &mut self.audio {
                    a.stretch.set(rate, keep_pitch);
                }
                self.wake_soft();
            }
            Command::Looping(l) => self.looping = l,
            Command::SkipSilence(s) => {
                self.skip_silence = s;
                self.skipper.set_enabled(s);
            }
            Command::Effects(e) => {
                if let Some(a) = &self.audio {
                    e.lock().unwrap_or_else(|e| e.into_inner()).set_format(a.channels, a.rate);
                }
                self.effects = Some(e);
            }
            Command::Select(kind, index) => self.select(kind, Some(index)),
            Command::Clear(kind) => self.select(kind, None),
            Command::Surface(window) => self.set_surface(window),
            Command::Interruption(kind) => match kind {
                2 => self.set_duck(true),
                3 => self.set_duck(false),
                _ => {
                    if self.playing {
                        self.pause();
                        self.listener.on_paused_by_engine();
                    }
                }
            },
            Command::QueueNext(uri) => self.queue_next(&uri),
            Command::ClearNext => self.next = None,
            Command::Release => {}
        }
    }

    /// (stage 21) Opens `uri` as the next item, its sound decoder started, to follow this one's sound in the same
    /// stream; none where it can't join: a remote source (its opening would hold this thread while the sound plays:
    /// the player opens it in a session of its own), one with a picture played, one of no sound decoded.
    fn queue_next(&mut self, uri: &str) {
        self.next = None;
        if uri.starts_with("http://") || uri.starts_with("https://") {
            return;
        }
        let opening = Opening {
            headers: self.headers.clone(),
            audio_only: true,
            session: self.session,
            interruption_mode: self.interruption_mode,
            extension_renderer_mode: self.mode,
            queued: true,
        };
        let Some(next) = Player::open(uri, self.listener.clone(), None, Arc::new(Status::default()), opening) else {
            return;
        };
        let picture = next.formats.iter().any(|f| ndk_media::track_kind(&f.mime) == Some(TrackType::VIDEO))
            || own_video_format(&next.source).is_some();
        if next.audio.is_some() && (self.audio_only || !picture) {
            self.next = Some(Box::new(next));
        }
    }

    /// (stage 21) This item's sound all given to the stream: the next one's decoder goes on into it (a stream of
    /// another rate or channels opened once this one's is heard out).
    fn join_next(&mut self) {
        if self.looping || self.next.is_none() || !self.audio.as_ref().is_some_and(|a| a.output_done) {
            return;
        }
        let mut out = self.audio.as_mut().and_then(|a| a.out.take());
        let shape = self.next.as_ref().and_then(|n| n.audio.as_ref()).map(|a| (a.rate, a.channels));
        if let (Some(o), Some((rate, channels))) = (&out, shape)
            && (o.rate != rate || o.channels != channels)
        {
            if !o.heard() {
                if let Some(a) = &mut self.audio {
                    a.out = out;
                }
                return;
            }
            out = None;
        }
        let Some(mut next) = self.next.take() else { return };
        let Some(mut audio) = next.audio.take() else { return };
        self.item += 1;
        if out.is_none() {
            // (the device the player was told of: a playlist's next item is heard where the one before was)
            out = AudioOut::open(audio.rate, audio.channels, self.audio_device);
            if let Some(o) = &mut out {
                o.set_volume(self.gain());
                if self.playing {
                    o.play();
                }
            }
        }
        if let Some(o) = &mut out {
            o.set_item(self.item);
        }
        audio.out = out;
        audio.stretch = TimeStretch::new(audio.channels, audio.rate);
        audio.stretch.set(self.rate, self.keep_pitch);
        if let Some(e) = &self.effects {
            e.lock().unwrap_or_else(|e| e.into_inner()).set_format(audio.channels, audio.rate);
        }
        self.audio = Some(audio);
        self.joined = Some(next);
    }

    /// (stage 21) The next item joined is heard: the player's media from now on, told as the item's transition
    /// (then its tracks).
    fn heard_joined(&mut self) {
        let heard = self.audio.as_ref().and_then(|a| a.out.as_ref()).is_none_or(|o| o.heard_item() == self.item);
        if self.joined.is_some() && heard {
            self.adopt_joined();
        }
    }

    fn adopt_joined(&mut self) {
        let Some(mut next) = self.joined.take() else { return };
        std::mem::swap(&mut self.source, &mut next.source);
        self.formats = std::mem::take(&mut next.formats);
        self.sounds = std::mem::take(&mut next.sounds);
        self.sound = next.sound.take();
        self.clock_zero = next.clock_zero;
        self.container_mime = next.container_mime.take();
        self.own_video = None;
        self.container_text = std::mem::take(&mut next.container_text);
        self.selected_audio = next.selected_audio;
        self.text = next.text.take();
        self.uri = std::mem::take(&mut next.uri);
        self.audio_clock_done = false;
        self.skipper.discontinuity();
        if let Some((tracks, info)) = next.opened.take() {
            self.listener.on_item_transition(info);
            self.listener.on_tracks(tracks);
        }
    }

    fn set_duck(&mut self, duck: bool) {
        self.duck = duck;
        let gain = self.gain();
        if let Some(out) = self.audio.as_ref().and_then(|a| a.out.as_ref()) {
            out.set_volume(gain);
        }
    }

    fn pause(&mut self) {
        let now = self.clock_us();
        self.playing = false;
        self.set_clock(now);
        self.status.playing.store(false, Ordering::Relaxed);
        if let Some(out) = self.audio.as_mut().and_then(|a| a.out.as_mut()) {
            out.pause();
        }
        self.wake_soft();
    }

    /// KompozR's decoder's presenter told the clock changed (played, paused, its rate).
    fn wake_soft(&self) {
        if let Some(s) = &self.soft {
            s.video.wake();
        }
    }

    /// (stage 20) The buffering of a source read as it arrives told as its readers wait for its bytes.
    fn watch_stream(&self) {
        if let Some(stream) = self.source.stream() {
            let listener = self.listener.clone();
            stream.set_waiting_hook(Some(Arc::new(move |waiting| listener.on_buffering(waiting))));
        }
    }

    /// (stage 20) A source read as it arrives opened anew from its start (a seek in it, its end looped or played
    /// again: Media3 treats every seek into an unseekable media as one to its start, and loads it again from there):
    /// its server asked again, the tracks playing started over on the new connection, the seek told done at 0.
    fn restart(&mut self) {
        let video_index = self.video.as_ref().map(|v| v.index).or(self.soft.as_ref().map(|s| s.index));
        let (audio_index, text_index) = (self.audio.as_ref().map(|a| a.index), self.text.as_ref().map(|t| t.index));
        self.video = None;
        self.soft = None;
        self.audio = None;
        self.text = None;
        let source = match Source::open(&self.uri, &self.headers) {
            Ok(source) => source,
            Err((kind, message)) => {
                super::super::log_error(&format!("kompoz: MediaCodec engine: {message}"));
                self.failed = true;
                self.listener.on_error(kind, message);
                return;
            }
        };
        // (released meanwhile: the new source dropped, its connection closed)
        if !self.status.keep_stream(&source) {
            return;
        }
        // (the connection read until now closed with its source)
        self.source = source;
        self.watch_stream();
        self.ended = false;
        self.audio_clock_done = false;
        self.seek_reported = true;
        self.set_clock(0);
        if let Some(i) = video_index.filter(|_| !self.audio_only)
            && let Err((kind, message)) = self.start_video(i, 0)
        {
            self.failed = true;
            self.listener.on_error(kind, message);
            return;
        }
        if let Some(i) = audio_index
            && let Err((_, message)) = self.start_audio(i, 0)
        {
            super::super::log_error(&format!("kompoz: MediaCodec engine: no sound: {message}"));
        }
        if let Some(i) = text_index
            && let Err((_, message)) = self.start_text(i)
        {
            super::super::log_error(&format!("kompoz: MediaCodec engine: no subtitles: {message}"));
        }
        self.wake_soft();
        self.listener.on_seek_completed(0);
    }

    fn seek(&mut self, target_us: i64, exact: bool) {
        // (stage 21: the next item's sound already following this one's in the stream, not heard yet: it is the media
        // sought in — what is left of this one is no more than the stream holds)
        self.adopt_joined();
        // (stage 20: a source read as it arrives: from its start again, asked of its server anew)
        if self.source.stream().is_some() {
            return self.restart();
        }
        let target_us = target_us.max(0);
        self.ended = false;
        self.audio_clock_done = false;
        self.seek_reported = false;
        let mut landed = target_us;
        if let Some(s) = &mut self.soft {
            // (not exact: the key frame at or before the target, where the sound goes too; the clock there first, as
            // the presenter reads it)
            landed = s.landing(target_us, exact);
            self.status.base_us.store(landed, Ordering::Relaxed);
            self.status.base_ns.store(monotonic_ns(), Ordering::Relaxed);
            s.seek(landed, exact);
        }
        if let Some(v) = &mut self.video {
            // (a held output buffer is void after the flush: not released)
            v.held = None;
            v.codec.flush();
            v.extractor.seek(
                target_us,
                if exact { AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC } else { AMEDIAEXTRACTOR_SEEK_CLOSEST_SYNC },
            );
            if !exact && let Some((t, _, _)) = v.extractor.sample() {
                landed = t;
            }
            v.input_done = false;
            v.output_done = false;
            v.seeking = Some((landed, exact));
            v.last_out_us = None;
            v.show_next = true;
            v.dynamic.clear();
        }
        if let Some(a) = &mut self.audio {
            a.codec.flush();
            a.input.seek(landed);
            a.input_done = false;
            a.output_done = false;
            a.trim.restart(landed == 0);
            a.trim_before = if landed == 0 && a.trim.skips() { None } else { Some(landed) };
            a.last_pts = landed;
            a.out_end_us = landed as f64;
            a.stretch.clear();
            if let Some(out) = &mut a.out {
                out.flush();
            }
        }
        if let Some(t) = &mut self.text
            && let Some(extractor) = &t.extractor
        {
            extractor.seek((landed - 10_000_000).max(0), AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC);
            t.cues.clear();
            t.done = false;
        }
        self.skipper.discontinuity();
        self.set_clock(landed);
        self.wake_soft();
        if self.video.is_none() && self.soft.is_none() {
            self.seek_reported = true;
            self.listener.on_seek_completed(landed / 1000);
        }
    }

    fn select(&mut self, kind: TrackType, index: Option<usize>) {
        let now = self.clock_us();
        if let (TrackType::AUDIO, Some(i)) = (kind, index)
            && !self.sounds.iter().any(|(n, f)| *n == i && self.sound_decoder(i, f).is_some())
        {
            super::super::log_error(&format!("kompoz: MediaCodec engine: sound track {i} can't be played here"));
            return;
        }
        let result = match (kind, index) {
            (TrackType::AUDIO, Some(i)) => {
                self.audio = None;
                let r = self.start_audio(i, now);
                if r.is_ok() {
                    self.selected_audio = Some(i);
                }
                r
            }
            (TrackType::AUDIO, None) => {
                // (back to the one that plays by default)
                self.audio = None;
                self.default_sound().map_or(Ok(()), |i| self.start_audio(i, now))
            }
            (TrackType::TEXT, Some(i)) => self.start_text(i),
            (TrackType::TEXT, None) => {
                self.text = None;
                self.listener.on_cues(Vec::new());
                Ok(())
            }
            (TrackType::VIDEO, Some(i)) if !self.audio_only => {
                let native = self.video.as_mut().and_then(|v| v.native.take());
                self.video = None;
                self.soft = None;
                let r = self.start_video(i, now);
                if let (Some(v), Some(n)) = (&mut self.video, native) {
                    v.codec.set_surface(n.0);
                    v.native = Some(n);
                }
                r
            }
            (TrackType::VIDEO, _) => Ok(()),
        };
        if let Err((kind, message)) = result {
            self.listener.on_error(kind, message);
            return;
        }
        if kind == TrackType::AUDIO || kind == TrackType::VIDEO {
            // (the new track's decoder from where playback is)
            self.seek(now, true);
        }
        self.listener.on_tracks(self.tracks());
    }

    /// (stage 18) KompozR's decoder's frames to the native layer's window while it decodes the picture
    /// (`ours`) and there is one, to the output otherwise.
    fn update_layer(&mut self, ours: bool) {
        let Some(output) = &self.output else { return };
        match &self.layer {
            Some(holder) if ours => output.set_sink(Some(super::video_layer::sink(holder.clone()))),
            _ => {
                if output.has_sink() {
                    output.set_sink(None);
                }
                if let Some(holder) = &self.layer {
                    holder.lock().unwrap_or_else(|e| e.into_inner()).hide();
                }
            }
        }
    }

    /// Another reference to the native layer's window, for a decoder of the device's.
    fn layer_window(&self) -> Option<Window> {
        self.layer.as_ref().map(|h| h.lock().unwrap_or_else(|e| e.into_inner()).window())
    }

    fn set_surface(&mut self, window: Option<Window>) {
        // (stage 18) KompozR's decoder's frames: to the window's layer of KompozR's
        let previous = self.layer.take();
        if let Some(holder) = previous {
            holder.lock().unwrap_or_else(|e| e.into_inner()).hide();
        }
        self.layer = window.as_ref().map(|w| Arc::new(Mutex::new(super::video_layer::LayerHolder::new(w.0))));
        if self.soft.is_some() {
            self.update_layer(true);
            return;
        }
        let Some(v) = &mut self.video else { return };
        let target = window.as_ref().map(|w| w.0).or(v.reader.as_ref().map(|r| r.window));
        if let Some(target) = target
            && v.codec.set_surface(target)
        {
            v.native = window;
            // (the last picture again, in its new place)
            let now = self.clock_us();
            self.seek(now, true);
        }
    }

    /// The sound's output given up when it doesn't move while playing for a second with sound to be heard (no device
    /// takes it): the monotonic clock goes on, the sound decoded and dropped at its pace.
    fn watch_audio_clock(&mut self) {
        if self.audio_clock_done || !self.playing {
            self.audio_seen = (i64::MIN, monotonic_ns());
            return;
        }
        let Some(out) = self.audio.as_ref().and_then(|a| a.out.as_ref()) else { return };
        let now = out.position_us().unwrap_or(i64::MIN);
        if now != self.audio_seen.0 || out.heard() {
            self.audio_seen = (now, monotonic_ns());
        } else if monotonic_ns() - self.audio_seen.1 > 1_000_000_000 {
            super::super::log_error(
                "kompoz: MediaCodec engine: the sound's output doesn't play: the clock goes on without it",
            );
            let position = self.clock_us();
            self.audio_clock_done = true;
            self.set_clock(position);
            if let Some(a) = &mut self.audio {
                a.out = None;
            }
        }
    }

    /// One round: sound, picture, subtitles, the end.
    fn step(&mut self) {
        if self.failed {
            return;
        }
        self.watch_audio_clock();
        if let Some(out) = self.audio.as_mut().and_then(|a| a.out.as_mut()) {
            out.reopen_if_disconnected();
        }
        self.pump_audio();
        self.join_next();
        self.heard_joined();
        self.pump_video();
        self.pump_images();
        self.pump_soft();
        if let Some(message) = self.broken.take() {
            // (a decoder that failed on the way decodes no more: told once, the sound stopped)
            self.failed = true;
            if let Some(out) = self.audio.as_mut().and_then(|a| a.out.as_mut()) {
                out.pause();
            }
            super::super::log_error(&format!("kompoz: MediaCodec engine: {message}"));
            self.listener.on_error(SessionErrorKind::Codec, message);
            return;
        }
        self.pump_text();
        self.check_end();
        self.skip_silences();
        self.publish_status();
    }

    fn publish_status(&self) {
        let now = self.clock_us();
        self.set_clock(now);
        let buffered = self.audio.as_ref().and_then(|a| a.out.as_ref()).map_or(0, AudioOut::queued_us);
        self.status.buffered_us.store(buffered, Ordering::Relaxed);
    }

    /// Over a silence the sound is in, when silences are skipped (as ExoPlayer's position jumps over it).
    fn skip_silences(&mut self) {
        if self.skip_silence
            && self.playing
            && let Some(jump) = self.skipper.jump_from(self.clock_us() / 1000)
        {
            self.seek(jump * 1000, false);
        }
    }

    fn pump_audio(&mut self) {
        let clock = self.clock_us();
        // (silences skipped: the skipper sees a silence go on far enough ahead to jump — what it keeps of it and the
        // shortest jump — only in sound decoded; a packet of 20 ms at a time came no further than the queue's 250 ms:
        // an Opus file's silences went on playing, stage 18)
        let ahead = if self.skip_silence {
            AUDIO_AHEAD_US
                + (kompoz_media_engine::audio::SKIP_KEPT_MS + kompoz_media_engine::audio::SKIP_MIN_JUMP_MS) * 1000
        } else {
            AUDIO_AHEAD_US
        };
        let Some(a) = &mut self.audio else { return };
        // Samples in.
        for _ in 0..8 {
            if a.input_done {
                break;
            }
            // (looked at first: an input buffer taken must be given back with something)
            let next = a.input.at();
            if matches!(next, Coded::Pending) {
                break;
            }
            let Some((index, buffer)) = a.codec.input(0) else { break };
            match next {
                Coded::At(time) => {
                    let mut n = a.input.take(buffer);
                    if a.core_only {
                        n = dts_core(&buffer[..n]).unwrap_or(0);
                    }
                    a.codec.queue(index, n, time, 0);
                }
                _ => {
                    a.codec.queue(index, 0, 0, AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM);
                    a.input_done = true;
                }
            }
        }
        // Sound out, while the output wants more.
        for _ in 0..8 {
            if a.output_done || a.out.as_ref().is_some_and(|o| o.queued_us() > ahead) {
                break;
            }
            // (no output: decoded no further ahead of the clock than an output would hold)
            if a.out.is_none() && a.last_pts > clock + ahead {
                break;
            }
            let (index, info) = a.codec.output(0);
            if index == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED {
                if let Some((channels, rate, float)) = a.codec.output_shape() {
                    let channels = channels.clamp(1, 8) as usize;
                    let rate = rate.max(8000) as u32;
                    a.float = float;
                    if channels != a.channels || rate != a.rate {
                        a.channels = channels;
                        a.rate = rate;
                        a.out = AudioOut::open(rate, channels, self.audio_device);
                        if let Some(out) = &mut a.out {
                            // (stage 21: still the playlist's item it was, as heard)
                            out.set_item(self.item);
                            out.set_volume(self.volume * if self.duck { 0.2 } else { 1.0 });
                            if self.playing {
                                out.play();
                            }
                        }
                        a.stretch = TimeStretch::new(channels, rate);
                        a.stretch.set(self.rate, self.keep_pitch);
                        if let Some(e) = &self.effects {
                            e.lock().unwrap_or_else(|e| e.into_inner()).set_format(channels, rate);
                        }
                    }
                }
                continue;
            }
            if index <= AMEDIA_ERROR_BASE {
                self.broken = Some(format!("the decoder ({}) failed ({index})", a.codec.name()));
                break;
            }
            if index < 0 {
                break;
            }
            let index = index as usize;
            let bytes = a.codec.output_bytes(index, &info);
            a.scratch.clear();
            if a.float {
                a.scratch.extend(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
            } else {
                a.scratch.extend(bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0));
            }
            a.codec.release(index);
            let eos = info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0;
            let mut pts = info.presentation_time_us;
            a.last_pts = pts;
            let c = a.channels;
            // (stage 21: the encoder's delay and padding out — the padding held back until the end, then dropped)
            pts = a.trim.take(&mut a.scratch, pts, c, a.rate);
            // (before a seek's target: dropped)
            if let Some(trim) = a.trim_before {
                let frames = (a.scratch.len() / c) as i64;
                let end = pts + frames * 1_000_000 / i64::from(a.rate);
                if end <= trim {
                    a.scratch.clear();
                } else if pts < trim {
                    let skip = ((trim - pts) * i64::from(a.rate) / 1_000_000) as usize;
                    a.scratch.drain(..(skip * c).min(a.scratch.len()));
                    pts = trim;
                    a.trim_before = None;
                } else {
                    a.trim_before = None;
                }
            }
            if !a.scratch.is_empty() {
                if let Some(e) = &self.effects
                    && let Ok(mut p) = e.try_lock()
                    && p.wants()
                {
                    if p.is_active() {
                        p.process_f32(&mut a.scratch);
                    }
                    // (stage 20) What is heard, at its media time (the stretcher comes after: the frames at the
                    // stream's rate)
                    if let Some(tap) = p.tapped() {
                        tap.feed_f32(pts, a.rate, c, &a.scratch);
                    }
                }
                if self.skip_silence {
                    self.skipper.feed_f32(pts, a.rate, c, &a.scratch);
                }
                let in_frames = (a.scratch.len() / c) as i64;
                a.stretched.clear();
                a.stretch.process(&a.scratch, &mut a.stretched);
                let speed = a.stretch.speed();
                let per = speed * 1_000_000.0 / f64::from(a.rate);
                let out_frames = (a.stretched.len() / c) as f64;
                // (the output's first frame: what the input's end is, less what the stretcher still holds and what
                // came out)
                let end_us = pts as f64 + in_frames as f64 * 1_000_000.0 / f64::from(a.rate)
                    - a.stretch.latency_frames() * 1_000_000.0 / f64::from(a.rate);
                let start_us = end_us - out_frames * per;
                a.out_end_us = end_us.max(0.0);
                if let Some(out) = &a.out {
                    out.push(&a.stretched, start_us.max(0.0) as i64, per);
                }
            }
            if eos {
                // (what the stretcher held, from where its output got to; the silence behind it is no media time)
                let held = (a.stretch.latency_frames() / a.stretch.speed()).max(0.0) as usize;
                let per = a.stretch.speed() * 1_000_000.0 / f64::from(a.rate);
                a.stretched.clear();
                a.stretch.drain(&mut a.stretched);
                if let Some(out) = &a.out {
                    let held = held.min(a.stretched.len() / c);
                    let (sound, silence) = a.stretched.split_at(held * c);
                    out.push(sound, a.out_end_us as i64, per);
                    out.push(silence, (a.out_end_us + held as f64 * per) as i64, 0.0);
                }
                a.output_done = true;
            }
        }
    }

    fn pump_video(&mut self) {
        let clock = self.clock_us();
        let playing = self.playing;
        let Some(v) = &mut self.video else { return };
        // Samples in.
        for _ in 0..4 {
            if v.input_done {
                break;
            }
            let Some((index, buffer)) = v.codec.input(0) else { break };
            match v.extractor.sample() {
                Some((time, _, size)) => {
                    let n = v.extractor.read(buffer).max(0) as usize;
                    if let Some(kind) = v.codec_kind
                        && n > 0
                        && size > 0
                    {
                        // (HDR10+ metadata the sample carries: with its picture when it is shown)
                        if let Some(h) = hdr10plus_in_sample(&buffer[..n], kind, v.format.nal_length_size) {
                            v.dynamic.insert(time, h.dynamic());
                        }
                    }
                    v.codec.queue(index, n, time, 0);
                    v.extractor.advance();
                }
                None => {
                    v.codec.queue(index, 0, 0, AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM);
                    v.input_done = true;
                }
            }
        }
        // A picture out, held until its time.
        for _ in 0..4 {
            if v.held.is_none() && !v.output_done {
                let (index, info) = v.codec.output(0);
                if index == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED {
                    if let Some(f) = v.codec.output_format() {
                        refresh_description(v, &f);
                    }
                    continue;
                }
                if index <= AMEDIA_ERROR_BASE {
                    self.broken = Some(format!("the decoder ({}) failed ({index})", v.codec.name()));
                    break;
                }
                if index < 0 {
                    break;
                }
                if info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0 && info.size <= 0 {
                    v.codec.release(index as usize, false);
                    v.output_done = true;
                    if let Some((target, _)) = v.seeking.take() {
                        // (a seek past the last picture: done there)
                        self.seek_reported = true;
                        self.listener.on_seek_completed(target / 1000);
                    }
                    break;
                }
                // (some decoders mark the last picture itself as the end)
                v.output_done = info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM != 0;
                v.held = Some((index as usize, info));
                let pts = info.presentation_time_us;
                if let Some(apart) = v.last_out_us.map(|last| pts - last).filter(|d| (1..1_000_000).contains(d)) {
                    v.frame_us = apart;
                }
                v.last_out_us = Some(pts);
            }
            let Some((index, info)) = v.held else { break };
            let pts = info.presentation_time_us;
            if let Some((target, exact)) = v.seeking {
                // (exact: the picture whose interval holds the target; earlier ones decoded and dropped)
                if exact && pts + v.frame_us <= target && !v.output_done {
                    v.codec.release(index, false);
                    v.held = None;
                    continue;
                }
                v.codec.release(index, true);
                v.held = None;
                v.seeking = None;
                v.show_next = false;
                self.status.rendered.fetch_add(1, Ordering::Relaxed);
                if v.native.is_some() {
                    self.status.displayed_us.store(pts, Ordering::Relaxed);
                }
                if !self.seek_reported {
                    self.seek_reported = true;
                    // (closest sync: where the key frame is; exact: the target — the shown frame's interval holds it)
                    let at = if exact { target } else { pts };
                    self.listener.on_seek_completed(at / 1000);
                }
                break;
            }
            if v.show_next {
                v.codec.release(index, true);
                v.held = None;
                v.show_next = false;
                self.status.rendered.fetch_add(1, Ordering::Relaxed);
                break;
            }
            if !playing {
                break;
            }
            let ahead = pts - clock;
            if ahead > 2_000 {
                break;
            }
            if ahead < -LATE_US {
                v.codec.release(index, false);
                self.status.dropped.fetch_add(1, Ordering::Relaxed);
            } else {
                v.codec.release(index, true);
                self.status.rendered.fetch_add(1, Ordering::Relaxed);
                if v.native.is_some() {
                    self.status.displayed_us.store(pts, Ordering::Relaxed);
                }
            }
            v.held = None;
        }
    }

    /// The reader's new images to the output (each after the decoder's fence: never half a picture).
    fn pump_images(&mut self) {
        let Some(v) = &mut self.video else { return };
        let Some(reader) = v.reader.clone() else { return };
        while let Some((image, fence)) = reader.next() {
            wait_fence(fence, 1000);
            let pts = image.timestamp_ns() / 1000;
            self.status.displayed_us.store(pts, Ordering::Relaxed);
            if v.native.is_some() {
                // (frames left over from before the switch: not shown)
                continue;
            }
            let Some(output) = self.output.as_ref().filter(|_| !self.status.released.load(Ordering::Relaxed)) else {
                continue;
            };
            let dynamic = v.dynamic.range(..=pts).next_back().map(|(_, d)| *d);
            // (metadata of pictures already shown: forgotten)
            if let Some(&first) = v.dynamic.keys().next()
                && first < pts - 5_000_000
            {
                v.dynamic = v.dynamic.split_off(&(pts - 5_000_000));
            }
            let frame = if v.reader_format == AIMAGE_FORMAT_PRIVATE {
                frames::hardware_frame(image, reader.clone(), &v.desc)
            } else {
                frames::planes_frame(&image, v.reader_format, &v.desc)
            };
            if let Some(mut frame) = frame {
                frame.dynamic_hdr = dynamic;
                output.publish_video(Arc::new(frame));
            }
        }
    }

    /// (stage 18) What KompozR's decoder's presenter told: a seek's first frame shown, an error (logged: it goes on
    /// from the next key frame); its counts and the frame shown into the status.
    fn pump_soft(&mut self) {
        let Some(s) = &mut self.soft else { return };
        if let Some(why) = s.told.error.lock().unwrap_or_else(|e| e.into_inner()).take() {
            super::super::log_error(&format!("kompoz: MediaCodec engine: KompozR's video decoder: {why}"));
        }
        if let Some(target) = s.seek_done()
            && !self.seek_reported
        {
            self.seek_reported = true;
            self.listener.on_seek_completed(target / 1000);
        }
        let stats = s.video.stats();
        self.status.rendered.store(stats.shown as i64, Ordering::Relaxed);
        self.status.dropped.store(stats.dropped as i64, Ordering::Relaxed);
        if let Some(us) = s.video.displayed_us() {
            self.status.displayed_us.store(us, Ordering::Relaxed);
        }
    }

    fn pump_text(&mut self) {
        let clock = self.clock_us();
        let Some(t) = &mut self.text else { return };
        // The container's cues, once its reader has them all.
        if let Some(rx) = &t.pending
            && let Ok(cues) = rx.try_recv()
        {
            t.cues = cues;
            t.pending = None;
        }
        // MediaExtractor's cues, read up to a second ahead.
        while !t.done {
            let Some(extractor) = &t.extractor else { break };
            let Some((time, _, size)) = extractor.sample() else {
                t.done = true;
                break;
            };
            if time > clock + 1_000_000 {
                break;
            }
            let mut buf = vec![0u8; size.max(1)];
            let n = extractor.read(&mut buf).max(0) as usize;
            buf.truncate(n);
            // (the previous cue ends where this one starts, if it said no end)
            if let Some(last) = t.cues.last_mut()
                && last.1 == i64::MAX
            {
                last.1 = time;
            }
            // (an empty sample only ends the cue before it: 3GPP timed text's way)
            if let Some(text) = ndk_media::cue_text(&t.mime, &buf) {
                t.cues.push((time, i64::MAX, text));
            }
            extractor.advance();
        }
        if t.extractor.is_some() {
            t.cues.retain(|c| c.1 > clock - 1_000_000);
        }
        let showing: Vec<String> =
            t.cues.iter().filter(|c| c.0 <= clock && clock < c.1.min(c.0 + 10_000_000)).map(|c| c.2.clone()).collect();
        if showing != t.shown {
            t.shown = showing.clone();
            self.listener.on_cues(showing);
        }
    }

    fn check_end(&mut self) {
        // (stage 21: a next item queued goes on from this one's end: `join_next`)
        if self.ended || !self.playing || (self.next.is_some() && !self.looping) {
            return;
        }
        let video_done = self.video.as_ref().is_none_or(|v| v.output_done && v.held.is_none())
            && self.soft.as_ref().is_none_or(SoftVideo::ended);
        let audio_done =
            self.audio.as_ref().is_none_or(|a| a.output_done && a.out.as_ref().is_none_or(AudioOut::drained));
        if audio_done && !video_done && !self.audio_clock_done && self.audio.is_some() {
            // (the sound ended first: the picture goes on by the monotonic clock from there)
            let now = self.clock_us();
            self.audio_clock_done = true;
            self.set_clock(now);
        }
        if !(video_done && audio_done) {
            return;
        }
        // (what AAudio still holds heard out: not by the duration, which a container may give longer than its sound)
        if !self.audio_clock_done && self.audio.as_ref().and_then(|a| a.out.as_ref()).is_some_and(|o| !o.heard()) {
            return;
        }
        if self.looping {
            self.seek(0, false);
            self.listener.on_looped();
        } else {
            self.ended = true;
            self.pause();
            self.listener.on_ended();
        }
    }
}

/// (stage 18) KompozR's own demuxer over the whole source (a file, a descriptor, memory, HTTP of a known length).
fn open_demuxer(source: &Source) -> Option<VideoDemuxer> {
    let reader = source.reader()?;
    let len = reader.len().filter(|n| *n > 0)?;
    VideoDemuxer::open(Box::new(Seekable(reader, len)))
}

/// The containers whose sound KompozR's demuxer reads where MediaExtractor reads none: an Ogg's beside Theora's
/// picture; (stage 21) AIFF, CAF, WavPack, Monkey's Audio, DSF, DSDIFF.
const OWN_SOUND_CONTAINERS: [Container; 7] = [
    Container::Ogg,
    Container::Aiff,
    Container::Caf,
    Container::WavPack,
    Container::Ape,
    Container::Dsf,
    Container::Dff,
];

/// (stage 18) The sound tracks of a file of one of `containers` KompozR's demuxer reads (MediaExtractor reads none of
/// an Ogg whose picture is Theora's, gives a FLAC file's decoded, and (stage 21) reads no AIFF, CAF, WavPack, Monkey's
/// Audio or DSD file), numbered from [`OWN_SOUND`]: their formats, each decoder's configuration as KompozR's demuxer
/// gives it.
fn own_sounds(source: &Source, containers: &[Container]) -> Vec<(usize, TrackFormat)> {
    let Some(demuxer) = open_demuxer(source) else { return Vec::new() };
    let info = demuxer.info();
    if !containers.contains(&info.container) {
        return Vec::new();
    }
    let duration_us = Some(info.duration_us).filter(|us| *us > 0);
    info.sound
        .iter()
        .enumerate()
        .filter_map(|(n, s)| {
            let format = TrackFormat {
                mime: s.codec?.mime().to_string(),
                duration_us,
                channels: Some(s.channels as i32).filter(|c| *c > 0),
                sample_rate: Some(s.rate as i32).filter(|r| *r > 0),
                is_default: n == 0,
                configuration: Some(s.config.clone()),
                ..TrackFormat::default()
            };
            Some((OWN_SOUND + n, format))
        })
        .collect()
}

/// The source's `n`th sound stream, read by KompozR's demuxer.
/// (stage 21) Where the sound of KompozR's demuxer's sound track `n` ends, where its container says (Ogg's last
/// granule, MP3's encoder padding, an MP4's edit list, a FLAC file's samples).
fn own_sound_end(source: &Source, n: usize) -> Option<i64> {
    open_demuxer(source)?.info().sound.get(n)?.end_us
}

fn own_sound_input(source: &Source, n: usize) -> Option<SoundInput> {
    let id = open_demuxer(source)?.info().sound.get(n)?.id;
    let reader = source.reader()?;
    let len = reader.len().filter(|n| *n > 0)?;
    let demuxer = VideoDemuxer::open_sound(Box::new(Seekable(reader, len)), id)?;
    Some(SoundInput::Own(Box::new(demuxer), None))
}

/// What KompozR's own reader finds of a source MediaExtractor can't read: its length, its first bytes, what its
/// demuxer reads of it.
fn own_reading(source: &Source) -> String {
    let Some(mut reader) = source.reader() else { return "no reader of its own".into() };
    let len = reader.len();
    let mut head = [0u8; 8];
    let read = std::io::Read::read(&mut reader, &mut head);
    let first = &head[..*read.as_ref().unwrap_or(&0)];
    let demuxed = open_demuxer(source).map(|d| {
        let info = d.info();
        (info.container, info.video.as_ref().map(|v| v.codec), info.sound.len())
    });
    format!("{len:?} bytes, the first {first:02x?} ({read:?}); its demuxer (container, video, sounds): {demuxed:?}")
}

/// (stage 18) A video track of the source MediaExtractor doesn't list and KompozR reads itself: Theora's (in Ogg or
/// Matroska, said in the file's first bytes before the whole file is indexed), its format.
pub(super) fn own_video_format(source: &Source) -> Option<TrackFormat> {
    let mut reader = source.reader()?;
    let mut head = vec![0; 64 * 1024];
    let n = std::io::Read::read(&mut reader, &mut head).ok()?;
    let head = &head[..n];
    let says = |what: &[u8]| head.windows(what.len()).any(|w| w == what);
    if !says(b"\x80theora") && !says(b"V_THEORA") {
        return None;
    }
    let demuxer = open_demuxer(source)?;
    let info = demuxer.info();
    let stream = info.video.as_ref()?;
    let codec = stream.codec?;
    Some(TrackFormat {
        mime: codec.mime().to_string(),
        width: stream.width,
        height: stream.height,
        frame_rate: stream.frame_rate,
        duration_us: Some(info.duration_us).filter(|us| *us > 0),
        rotation: stream.hints.quarter_turns * 90,
        sar: stream.hints.pixel_aspect.map(|(w, h)| (w as i32, h as i32)),
        ..TrackFormat::default()
    })
}

/// The colours, turn and depth a decoder's output format says (the description follows it), Dolby Vision's base
/// layer's colours and a log curve kept over what it says.
fn refresh_description(v: &mut Video, f: &Format) {
    v.desc = followed_description(&v.format, f, v.desc.high_depth, v.forced, v.log);
}

/// (stage 18) `format` as a decoder's output format `f` says it is now, described (the export's decoders follow it
/// as the engine's do).
pub(super) fn followed_description(
    format: &TrackFormat,
    f: &Format,
    high_depth: bool,
    forced: Option<(ColorTransfer, kompoz_media_engine::ColorPrimaries, kompoz_media_engine::YCbCrMatrix)>,
    log: Option<LogCurve>,
) -> VideoDescription {
    let mut format = format.clone();
    if let Some(s) = f.int(c"color-standard") {
        format.color_standard = Some(s);
    }
    if let Some(r) = f.int(c"color-range") {
        format.color_range = Some(r);
    }
    if let Some(t) = f.int(c"color-transfer") {
        format.color_transfer = Some(t);
    }
    if let Some(h) = f.buffer(c"hdr-static-info") {
        format.hdr_static_info = Some(h);
    }
    let ten_bit = matches!(format.color_transfer, Some(6 | 7)) || high_depth;
    let mut desc = format.video_description(if ten_bit { 10 } else { 8 });
    apply_forced(&mut desc, forced, log);
    desc
}

/// Dolby Vision's base layer's colours (`forced`) and a camera's log curve (`log`, on SDR-tagged footage) over a
/// description.
pub(super) fn apply_forced(
    desc: &mut VideoDescription,
    forced: Option<(ColorTransfer, kompoz_media_engine::ColorPrimaries, kompoz_media_engine::YCbCrMatrix)>,
    log: Option<LogCurve>,
) {
    desc.high_depth |= forced.is_some_and(|f| f.0.is_hdr());
    // (as every engine does: kompoz-graphics' container colours)
    kompoz_video::container::apply_colors(&mut desc.color, forced, log);
}
