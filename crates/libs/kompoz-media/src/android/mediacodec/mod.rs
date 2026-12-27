//! KompozR's own media engine on Android (stage 17 V8): the NDK's MediaExtractor and MediaCodec, AAudio for the
//! sound — no ExoPlayer, no Google or AndroidX library in the app (`AndroidEngine::MediaCodec`, and what
//! `AndroidEngine::Auto` means for an app without kompoz-media-exoplayer: the `media` feature alone).
//!
//! One thread per session ([`player`]) demuxes, decodes, plays the sound and shows each picture at its time on the
//! sound's clock; the session (the contract's calls, on the UI thread) sends it commands and reads its clock
//! without waiting. Pictures go to the output as V7's frames — the decoder's AHardwareBuffers where the renderer
//! imports them, else its images in memory — or straight into a native layer's window (a SurfaceView's). The little
//! of the framework's Java it needs (a `content://` URI's descriptor, the audio focus) is KompozMediaCodecSupport's,
//! in this library's own Gradle module (`:kompoz-media`, which carries no AndroidX and no Media3).
//!
//! What it plays: what the device's MediaExtractor reads (MP4/MOV, Matroska/WebM, MPEG-TS, Ogg, MP3, FLAC, WAV,
//! AAC/ADTS, AMR, 3GP…) and its decoders decode (H.264, HEVC with HDR10/HLG/HDR10+, VP8, VP9, AV1, Dolby Vision
//! through its decoder or its compatible base layer; AAC, Opus, Vorbis, FLAC, MP3, …; AC-3, E-AC-3 and DTS where the
//! device decodes them, read from Matroska and MPEG-TS by KompozR itself: the extractor leaves such tracks out), from
//! files, descriptors,
//! `content://` URIs, the APK's assets and http(s) URLs (read range by range through Java's HttpURLConnection with the
//! session's headers; no disk cache). Adaptive streams (HLS, DASH, Smooth Streaming) and offline downloads are
//! ExoPlayer's (kompoz-media-exoplayer): without it opening one fails and a download is refused, each saying so. The
//! media session (kompoz-media-session) shows this engine's playback as any other's.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

mod audio;
mod export;
mod ffi;
mod frames;
mod own_sound;
mod player;
mod probe;
mod software;
mod source;
mod thumbnail;
pub(super) mod video_layer;

use super::VM;
use super::guard;
use super::jni::{Env, Global, JNIEnv, JObject, MethodId, jint, jlong, jvalue, native};
use kompoz_media_engine::audio::{AudioEffects, AudioTap};
use kompoz_media_engine::engine::{
    EngineConfig, FrameDecoder, MediaProber, PlaybackEngine, PlaybackSession, SessionListener, VideoOutput,
};
use kompoz_media_engine::{EqualizerBand, InterruptionMode, NativeVideoSurface, PlaybackStats, SeekMode, TrackType};
use player::{Command, Player, Status};
pub use probe::prober;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

/// KompozMediaCodecSupport's class and methods (`:kompoz-media`'s, there wherever this library is: an app without
/// the module, its Gradle project leaving it out, has no `content://` media nor audio focus, as `load` logs).
struct Java {
    class: Global,
    open_content: MethodId,
    http_open: MethodId,
    http_stream_read: MethodId,
    http_close: MethodId,
    http_read: MethodId,
    http_part: MethodId,
    request_focus: MethodId,
    abandon_focus: MethodId,
    has_decoder: MethodId,
    /// (stage 18) `hasDecoderProfile(mime, profiles)`: a decoder of the type listing one of the profiles.
    has_decoder_profile: MethodId,
    has_encoder: MethodId,
}

// SAFETY: a global reference (valid on every thread) and method ids; static for the process.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// The sessions' command channels, by their ids (what the interruptions from Java find them by).
static SESSIONS: Mutex<Option<HashMap<i64, Sender<Command>>>> = Mutex::new(None);
static NEXT: AtomicI64 = AtomicI64::new(1);

fn sessions<R>(f: impl FnOnce(&mut HashMap<i64, Sender<Command>>) -> R) -> R {
    let mut s = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(HashMap::new))
}

/// Whether the device has a decoder for `mime` (MediaCodecList's, asked once per type; no codec made).
fn has_decoder(mime: &str) -> bool {
    static KNOWN: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());
    if let Some(&known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(mime) {
        return known;
    }
    let found = (|| {
        let java = JAVA.get()?;
        let env = super::thread_env()?;
        let m = env.new_bytes(mime.as_bytes())?;
        Some(env.call_static_boolean(java.class.object(), java.has_decoder, &[jvalue::from(m.object())]))
    })();
    let Some(found) = found else { return false };
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).insert(mime.to_string(), found);
    found
}

/// (stage 18) Whether one of the device's decoders of `mime` lists one of `profiles` (MediaCodecInfo.CodecProfileLevel's)
/// or lists none (it says nothing of them), asked once per type and profiles.
fn has_decoder_profile(mime: &str, profiles: &[i32]) -> bool {
    static KNOWN: Mutex<BTreeMap<(String, Vec<i32>), bool>> = Mutex::new(BTreeMap::new());
    let key = (mime.to_string(), profiles.to_vec());
    if let Some(&known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return known;
    }
    let found = (|| {
        let java = JAVA.get()?;
        let env = super::thread_env()?;
        let m = env.new_bytes(mime.as_bytes())?;
        let p = env.new_ints(profiles)?;
        Some(env.call_static_boolean(
            java.class.object(),
            java.has_decoder_profile,
            &[jvalue::from(m.object()), jvalue::from(p.object())],
        ))
    })();
    let Some(found) = found else { return false };
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).insert(key, found);
    found
}

/// Whether the device decodes the video track `format` (its codec, and the profile and depth its configuration
/// says).
fn device_decodes(format: &super::ndk_media::TrackFormat) -> bool {
    super::ndk_media::device_decodes(format, has_decoder, has_decoder_profile)
}

/// How the video track `format` plays under `mode`.
fn video_path(
    format: &super::ndk_media::TrackFormat,
    mode: kompoz_media_engine::ExtensionRendererMode,
) -> super::ndk_media::VideoPath {
    super::ndk_media::video_path(format, mode, has_decoder, has_decoder_profile)
}

/// (stage 18) The frame at `position_ms` of `uri` (or, stage 20, its key frame nearest it, by `mode`) as this
/// engine's thumbnails decode it (the device's decoder, else KompozR's own): the ExoPlayer engine's too, where
/// MediaMetadataRetriever can't decode it.
pub fn frame_at(
    uri: &str,
    position_ms: i64,
    mode: SeekMode,
    headers: &[u8],
) -> Option<kompoz_media_engine::engine::VideoFrame> {
    thumbnail::frame_at(uri, position_ms, mode, headers)
}

/// (stage 18) Whether `uri` has a video only KompozR's own reader lists (Theora's): local media by its first bytes,
/// HTTP by its name (`.ogv`: nothing read on the calling thread, the UI thread).
pub fn has_own_video(uri: &str, headers: &[u8]) -> bool {
    let lower = uri.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return super::wire::named_ogg_video(uri);
    }
    source::Source::open(uri, headers).is_ok_and(|s| player::own_video_format(&s).is_some())
}

/// Whether the device has an encoder of `mime` (`hdr`: HEVC Main 10's), asked once per type.
pub(super) fn has_encoder(mime: &str, hdr: bool) -> bool {
    static KNOWN: Mutex<BTreeMap<(String, bool), bool>> = Mutex::new(BTreeMap::new());
    let key = (mime.to_string(), hdr);
    if let Some(&known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return known;
    }
    let found = (|| {
        let java = JAVA.get()?;
        let env = super::thread_env()?;
        let m = env.new_bytes(mime.as_bytes())?;
        Some(env.call_static_boolean(
            java.class.object(),
            java.has_encoder,
            &[jvalue::from(m.object()), jvalue::from(hdr)],
        ))
    })();
    let Some(found) = found else { return false };
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).insert(key, found);
    found
}

/// (stage 17 V9) What the container of `uri` says of its video's colours, read through this engine's sources (files,
/// content and fd URIs, assets, HTTP with `headers`), the device's decoders deciding Dolby Vision as every engine
/// does: for ExoPlayer's engine too. Opened on the calling thread (attached to the VM).
pub fn container_color(uri: &str, headers: &[u8]) -> crate::color::MediaColor {
    let Some(reader) = source::Source::open(uri, headers).ok().and_then(|s| s.reader()) else {
        return crate::color::MediaColor::default();
    };
    let len = reader.len().unwrap_or(0);
    crate::color::MediaColor::of_source(
        Box::new(kompoz_video::container::Seekable(reader, len)),
        has_decoder("video/dolby-vision"),
        has_decoder,
    )
}

/// KompozMediaCodecSupport found and its native registered (JNI_OnLoad, on the UI thread).
pub(super) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/media/KompozMediaCodecSupport")?;
        let s = |name: &std::ffi::CStr, signature: &std::ffi::CStr| env.static_method(&class, name, signature);
        let java = Java {
            open_content: s(c"openContent", c"([B)[J")?,
            http_open: s(c"httpOpen", c"([B[B)[J")?,
            http_stream_read: s(c"httpStreamRead", c"(JI)[B")?,
            http_close: s(c"httpClose", c"(J)V")?,
            http_read: s(c"httpRead", c"([B[BJI)[B")?,
            http_part: s(c"httpPart", c"([B[BJI)[B")?,
            request_focus: s(c"requestFocus", c"(JI)Z")?,
            abandon_focus: s(c"abandonFocus", c"(J)V")?,
            has_decoder: s(c"hasDecoder", c"([B)Z")?,
            has_decoder_profile: s(c"hasDecoderProfile", c"([B[I)Z")?,
            has_encoder: s(c"hasEncoder", c"([BZ)Z")?,
            class: env.new_global(class.object())?,
        };
        let natives = [native(c"nativeInterruption", c"(JI)V", native_interruption as *mut c_void)];
        env.register_natives(&class, &natives).then_some(java)
    })();
    match found {
        Some(java) => {
            let _ = JAVA.set(java);
            // (the media transformer's side: MediaCodec's decoders and encoders, MediaMuxer)
            kompoz_media_engine::export::set_export_platform(Some(std::sync::Arc::new(export::AndroidExport)));
        }
        None => super::log_error("kompoz: KompozMediaCodecSupport isn't there: no content:// media nor audio focus"),
    }
}

/// (stage 20) The offline downloads without ExoPlayer's engine (whose DownloadManager stores them): refused, saying
/// what to add, rather than the desktop's quiet "no downloads on this platform".
pub(super) fn no_downloads() {
    struct NoDownloads;
    const WHY: &str = "offline downloads on Android are ExoPlayer's: add the kompoz-media-exoplayer library (the \
                       `media-exoplayer` feature of `kompoz`)";
    impl kompoz_media_engine::downloads::DownloadsBackend for NoDownloads {
        fn downloads(&self) -> kompoz_coroutines::StateFlow<Vec<kompoz_media_engine::MediaDownload>> {
            static NONE: OnceLock<kompoz_coroutines::MutableStateFlow<Vec<kompoz_media_engine::MediaDownload>>> =
                OnceLock::new();
            NONE.get_or_init(|| kompoz_coroutines::MutableStateFlow::new(Vec::new())).as_state_flow()
        }
        fn download(&self, uri: &str, _headers: &BTreeMap<String, String>) {
            super::log_error(&format!("kompoz: media downloads: {uri}: {WHY}"));
        }
        fn pause(&self, _uri: &str) {}
        fn resume(&self, _uri: &str) {}
        fn remove(&self, _uri: &str) {}
    }
    kompoz_media_engine::downloads::set_downloads_backend(Some(Arc::new(NoDownloads)));
}

/// The APK's asset manager for the engine's `asset:///` sources (the app's, as it starts).
pub(super) fn set_assets(env: &Env<'_>, manager: JObject) {
    if manager.is_null() {
        return;
    }
    // SAFETY: a live AssetManager; its native manager lives as long as the application's.
    let native = unsafe { ffi::AAssetManager_fromJava(env.raw(), manager.raw()) };
    source::set_asset_manager(native);
}

/// A `content://` URI opened by its provider: `(fd, offset, length)` (length -1: to its end).
fn open_content(uri: &str) -> Option<(i32, i64, i64)> {
    let java = JAVA.get()?;
    let env = super::thread_env()?;
    let bytes = env.new_bytes(uri.as_bytes())?;
    let result = env.call_static_object(java.class.object(), java.open_content, &[jvalue::from(bytes.object())])?;
    let v = env.longs(result.object());
    (v.len() == 3 && v[0] >= 0).then(|| (v[0] as i32, v[1], v[2]))
}

/// (stage 20) What a request of an http(s) media with `headers` (NUL-ended texts) and no range was answered:
/// its connection's handle (0: none, for a status that isn't 2xx), its status, its body's length (none: unknown, a
/// live stream's) and what its `Accept-Ranges` says (`bytes` true, `none` false); none if there was no answer.
fn http_open(url: &str, headers: &[u8]) -> Option<(i64, u16, Option<u64>, Option<bool>)> {
    let java = JAVA.get()?;
    let env = super::thread_env()?;
    let (u, h) = (env.new_bytes(url.as_bytes())?, env.new_bytes(headers)?);
    let args = [jvalue::from(u.object()), jvalue::from(h.object())];
    let answer = env.call_static_object(java.class.object(), java.http_open, &args)?;
    let v = env.longs(answer.object());
    let (handle, status, length, ranges) = (*v.first()?, *v.get(1)?, *v.get(2)?, *v.get(3)?);
    let status = u16::try_from(status).unwrap_or(0);
    Some((handle, status, u64::try_from(length).ok(), (ranges >= 0).then_some(ranges == 1)))
}

/// (stage 20) The next bytes of [`http_open`]'s body `handle`, no more than `max`: waits for some; empty at the
/// body's end, none if the connection failed or was closed.
fn http_stream_read(handle: i64, max: i32) -> Option<Vec<u8>> {
    let java = JAVA.get()?;
    let env = super::thread_env()?;
    let bytes = env.call_static_object(java.class.object(), java.http_stream_read, &[handle.into(), max.into()])?;
    env.bytes(bytes.object())
}

/// (stage 20) Closes [`http_open`]'s connection `handle` (a read waiting on it fails at once).
fn http_close(handle: i64) {
    if let (Some(java), Some(env)) = (JAVA.get(), super::thread_env()) {
        env.call_static_void(java.class.object(), java.http_close, &[handle.into()]);
    }
}

/// `length` bytes of an http(s) media from `offset` (fewer at its end), none if the request failed.
fn http_read(url: &str, headers: &[u8], offset: i64, length: i32) -> Option<Vec<u8>> {
    let java = JAVA.get()?;
    let env = super::thread_env()?;
    let (u, h) = (env.new_bytes(url.as_bytes())?, env.new_bytes(headers)?);
    let args = [jvalue::from(u.object()), jvalue::from(h.object()), offset.into(), length.into()];
    let bytes = env.call_static_object(java.class.object(), java.http_read, &args)?;
    env.bytes(bytes.object())
}

/// The answer to a request for `length` bytes of `url` from `offset` on, whatever its status: its status, the whole
/// media's length (-1 unknown) and the bytes, no more than asked for; none if there was no answer.
fn http_part(url: &str, headers: &[u8], offset: i64, length: i32) -> Option<(i32, i64, Vec<u8>)> {
    let java = JAVA.get()?;
    let env = super::thread_env()?;
    let (u, h) = (env.new_bytes(url.as_bytes())?, env.new_bytes(headers)?);
    let args = [jvalue::from(u.object()), jvalue::from(h.object()), offset.into(), length.into()];
    let bytes = env.call_static_object(java.class.object(), java.http_part, &args)?;
    let mut bytes = env.bytes(bytes.object())?;
    let status = i32::from_be_bytes(bytes.get(..4)?.try_into().ok()?);
    let total = i64::from_be_bytes(bytes.get(4..12)?.try_into().ok()?);
    Some((status, total, bytes.split_off(12)))
}

/// Asks the audio focus for session `id` as its interruption mode says; false if refused.
fn request_focus(id: i64, mode: i32) -> bool {
    let (Some(java), Some(env)) = (JAVA.get(), super::thread_env()) else { return true };
    env.call_static_boolean(java.class.object(), java.request_focus, &[id.into(), mode.into()])
}

/// Gives session `id`'s audio focus back.
fn abandon_focus(id: i64) {
    if let (Some(java), Some(env)) = (JAVA.get(), super::thread_env()) {
        env.call_static_void(java.class.object(), java.abandon_focus, &[id.into()]);
    }
}

extern "system" fn native_interruption(_: *mut JNIEnv, _: JObject, id: jlong, kind: jint) {
    guard("KompozMediaCodecSupport.nativeInterruption", (), || {
        sessions(|s| {
            if let Some(tx) = s.get(&id) {
                let _ = tx.send(Command::Interruption(kind));
            }
        });
    });
}

/// The engine for one configuration.
pub fn engine(config: &EngineConfig) -> Rc<dyn PlaybackEngine> {
    Rc::new(MediaCodecEngine { config: *config })
}

struct MediaCodecEngine {
    config: EngineConfig,
}

impl PlaybackEngine for MediaCodecEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        // (stage 20) An adaptive stream is ExoPlayer's (Media3's HLS, DASH and Smooth Streaming modules): said, rather
        // than a manifest read as a media and refused as an unknown container.
        if let Some(stream) = super::wire::adaptive_stream(uri) {
            let why = if super::exoplayer_engine_registered() {
                format!("{stream} plays through ExoPlayer's engine on Android, not KompozR's MediaCodec engine")
            } else {
                format!(
                    "{stream} plays through ExoPlayer on Android: add the kompoz-media-exoplayer library (the \
                     `media-exoplayer` feature of `kompoz`; `media-streaming` brings it)"
                )
            };
            super::log_error(&format!("kompoz: media player: {why}"));
            listener.on_error(kompoz_media_engine::engine::SessionErrorKind::Source, why);
            return Rc::new(kompoz_media_engine::engine::FailedSession);
        }
        let headers = super::wire::headers_bytes(headers);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let output = (!self.config.audio_only).then(VideoOutput::new);
        let status = Arc::new(Status::default());
        let (tx, rx) = channel();
        sessions(|s| s.insert(id, tx.clone()));
        let effects = AudioEffects::new();
        let processor = Arc::new(Mutex::new(effects.processor()));
        let _ = tx.send(Command::Effects(processor));
        let mode: i32 = match self.config.audio_mode.interruption_mode {
            InterruptionMode::DoNotMix => 0,
            InterruptionMode::MixWithOthers => 1,
            InterruptionMode::DuckOthers => 2,
        };
        let (uri, out, st, audio_only) = (uri.to_string(), output.clone(), status.clone(), self.config.audio_only);
        let open = player::Opening {
            headers,
            audio_only,
            session: id,
            interruption_mode: mode,
            extension_renderer_mode: self.config.extension_renderer_mode,
        };
        let spawned = std::thread::Builder::new().name("kompoz-mediacodec".into()).spawn(move || {
            // (attached to the VM for the thread's life: MediaExtractor's HTTP and the Java calls need it)
            let _ = super::thread_env();
            if let Some(player) = Player::open(&uri, listener, out, st, open) {
                player.run(rx);
            }
            sessions(|s| s.remove(&id));
        });
        if spawned.is_err() {
            sessions(|s| s.remove(&id));
            return Rc::new(kompoz_media_engine::engine::FailedSession);
        }
        Rc::new(MediaCodecSession {
            tx,
            status,
            output,
            effects,
            seek_mode: Cell::new(SeekMode::EXACT),
            rate: Cell::new(1.0),
            keep_pitch: Cell::new(true),
            released: Cell::new(false),
        })
    }

    /// The APK's assets (`asset:///name`: read through the NDK's asset manager).
    fn asset_uri(&self, file_name: &str) -> Option<String> {
        Some(format!("asset:///{}", file_name.trim_start_matches('/')))
    }

    fn media_prober(&self) -> Option<MediaProber> {
        Some(prober())
    }

    /// A frame at a time, decoded by its own extractor and decoder (off the UI thread).
    fn frame_decoder(&self) -> Option<FrameDecoder> {
        Some(Arc::new(|uri: &str, position_ms: i64, mode: SeekMode, headers: &BTreeMap<String, String>| {
            let _ = super::thread_env();
            thumbnail::frame_at(uri, position_ms, mode, &super::wire::headers_bytes(headers))
        }))
    }
}

/// One opened source: its player thread.
struct MediaCodecSession {
    tx: Sender<Command>,
    status: Arc<Status>,
    output: Option<VideoOutput>,
    effects: Arc<AudioEffects>,
    seek_mode: Cell<SeekMode>,
    rate: Cell<f32>,
    keep_pitch: Cell<bool>,
    released: Cell<bool>,
}

impl MediaCodecSession {
    fn send(&self, command: Command) {
        if !self.released.get() {
            let _ = self.tx.send(command);
        }
    }

    fn send_rate(&self) {
        self.send(Command::Rate { rate: self.rate.get(), keep_pitch: self.keep_pitch.get() });
    }
}

impl PlaybackSession for MediaCodecSession {
    fn play(&self) {
        self.send(Command::Play);
    }

    fn pause(&self) {
        super::media_trace(|| "kompoz-media: mediacodec engine pause".into());
        self.send(Command::Pause);
    }

    fn seek_to(&self, position_ms: i64) {
        self.send(Command::Seek { position_ms, exact: self.seek_mode.get() != SeekMode::CLOSEST_SYNC });
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        self.seek_mode.set(mode);
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, volume: f32) {
        self.send(Command::Volume(volume));
    }

    fn set_rate(&self, rate: f32) {
        self.rate.set(rate);
        self.send_rate();
    }

    fn set_preserves_pitch(&self, preserves: bool) {
        self.keep_pitch.set(preserves);
        self.send_rate();
    }

    fn set_skip_silence(&self, skip: bool) {
        self.send(Command::SkipSilence(skip));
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
        Some(self.status.position_us())
    }

    fn set_native_surface(&self, surface: Option<NativeVideoSurface>) -> bool {
        // (stage 18: a picture KompozR's own decoder decodes goes to the window's layer of KompozR's)
        let window = match surface {
            Some(NativeVideoSurface::Android { surface }) => {
                let Some(env) = VM.get().and_then(|vm| vm.env()) else { return false };
                // SAFETY: the surface's global reference, held by its composable until the surface is destroyed (the
                // session told then, before it goes); the window referenced on its own.
                let object = unsafe { JObject::from_held(surface as super::jni::jobject) };
                match ffi::Window::from_surface(&env, object) {
                    Some(w) => Some(w),
                    None => return false,
                }
            }
            None => None,
            Some(_) => return false,
        };
        self.send(Command::Surface(window));
        true
    }

    /// A gapless loop on the player thread: seeks to the start at the end, reports each wrap.
    fn loops_natively(&self) -> bool {
        true
    }

    fn set_looping(&self, looping: bool) {
        self.send(Command::Looping(looping));
    }

    fn select_track(&self, id: &str) {
        if let Some((kind, index)) = super::ndk_media::parse_track_id(id) {
            self.send(Command::Select(kind, index));
        }
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        self.send(Command::Clear(r#type));
    }

    fn position_ms(&self) -> i64 {
        self.status.position_us() / 1000
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        let us = self.status.displayed_us.load(Ordering::Relaxed);
        (self.status.rendered.load(Ordering::Relaxed) > 0).then_some((us + 999) / 1000)
    }

    fn stats(&self) -> PlaybackStats {
        PlaybackStats {
            rendered_frames: self.status.rendered.load(Ordering::Relaxed),
            dropped_frames: self.status.dropped.load(Ordering::Relaxed),
            buffered_ahead_ms: self.status.buffered_us.load(Ordering::Relaxed) / 1000,
        }
    }

    fn video_output(&self) -> Option<VideoOutput> {
        self.output.clone()
    }

    fn release(&self) {
        if self.released.replace(true) {
            return;
        }
        // (nothing of it reaches the output from now on: the thread checks before it hands a frame over)
        self.status.released.store(true, Ordering::Relaxed);
        // (stage 20: a stream read as it arrives closed: the player's thread, waiting for its bytes, goes on at once)
        if let Some(stream) = self.status.stream.lock().unwrap_or_else(|e| e.into_inner()).take() {
            stream.close();
        }
        let _ = self.tx.send(Command::Release);
        if let Some(output) = &self.output {
            output.clear();
        }
    }
}

impl Drop for MediaCodecSession {
    fn drop(&mut self) {
        self.release();
    }
}
