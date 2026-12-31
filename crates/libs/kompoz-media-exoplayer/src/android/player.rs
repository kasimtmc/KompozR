//! The media player's ExoPlayer engine on Android (Nucleus's AndroidPlaybackEngine): Media3's ExoPlayer, one player
//! per opened source, through KompozMediaPlayer — a Kotlin class of this library's `android` Gradle module
//! (`:kompoz-media-exoplayer`, its own so that an app with the media library but not this one carries no ExoPlayer).
//! Registered with kompoz-media as the library's JNI hook finds the class (`AndroidEngine::ExoPlayer` and `Auto`
//! play through it then). The engine contract's session calls its methods on the
//! UI thread (Java's main thread, ExoPlayer's application looper: no posting); what the player does comes back as its
//! natives, by the session's id, into the session's [`SessionListener`] (from the main thread) and its
//! [`VideoOutput`] (frames, from the session's GL thread). A session released is out of the sessions' table before
//! its player goes: what Java reports for it afterwards finds nothing. (stage 18) Opening and releasing don't hold
//! the UI thread: KompozMediaPlayer builds its ExoPlayer on a worker and lets a released one go on its playback
//! thread first (KompozPlayerHandover).
//!
//! Frames (stage 17 V7): where the renderer imports Android's hardware buffers, ExoPlayer decodes into an ImageReader
//! of the decoder's private format (KompozVideoBuffers) and each image's AHardwareBuffer is handed to the output as
//! it is — imported by the Vulkan renderer through a YCbCr conversion, its colors (media3's ColorInfo), crop,
//! rotation and pixels' aspect said with it —, the image closed only once the renderer is done with it. Elsewhere
//! (or once the renderer said it couldn't import one), ExoPlayer decodes into a SurfaceTexture drawn by GLES into an
//! ImageReader of the picture's displayed size (KompozVideoFrames), each image's RGBA rows copied here. The
//! decisions and the wire format are `media3`'s (plain Rust, tested on every host).
//!
//! Without `:kompoz-media-exoplayer` in the app (its Gradle project doesn't include it) nothing is registered: the
//! MediaCodec engine plays, and asking for ExoPlayer fails saying so; without a format's module (`:kompoz-media-hls`,
//! `-dash`, `-smoothstreaming`) opening a media of that format fails, naming it. A media downloaded whole
//! (media_downloads) is read from its stored copy, network or not.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::VM;
use super::jni::{Env, Global, JNIEnv, JObject, Local, MethodId, jboolean, jfloat, jint, jlong, jvalue, native};
use super::{log_error, log_line};
use crate::media3;
use kompoz_media::android::shared::{self as mediacodec, LayerHolder};
use kompoz_media::color::MediaColor;
use kompoz_media_engine::audio::{AudioEffects, AudioTap, EffectsProcessor};
use kompoz_media_engine::engine::{
    EngineConfig, FrameDecoder, MediaProber, PlaybackEngine, PlaybackSession, SessionErrorKind, SessionListener,
    SessionThread, VideoOutput, unplayable_sound,
};
use kompoz_media_engine::{EqualizerBand, InterruptionMode, PlaybackStats, SeekMode, TrackType};
use kompoz_platform_sys::android::{env, guard};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{CStr, c_void};
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// KompozMediaPlayer's class and its methods.
struct Java {
    class: Global,
    attach: MethodId,
    open: MethodId,
    clear_cache: MethodId,
    thumbnail: MethodId,
    play: MethodId,
    pause: MethodId,
    seek_to: MethodId,
    set_seek_mode: MethodId,
    frame_rate: MethodId,
    set_volume: MethodId,
    set_preferred_audio_device: MethodId,
    set_playback: MethodId,
    set_skip_silence: MethodId,
    set_looping: MethodId,
    queue_next: MethodId,
    clear_next: MethodId,
    select_track: MethodId,
    clear_track_selection: MethodId,
    position: MethodId,
    snapshot: MethodId,
    release: MethodId,
    /// (stage 17 V7) The static `releaseImage(session, id)`: a hardware frame's image closed.
    release_image: MethodId,
    /// (stage 17 V7) `setNativeSurface(Surface?)`: the video into a SurfaceView's surface, or frames again.
    set_native_surface: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads"),
// this one the process's for good (a static, never dropped); the method ids are plain identifiers. The UI thread
// calls the instance methods; the thumbnails' worker threads the static `thumbnail`, through their own envs.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// What a session's natives reach: its listener and its frames' output. Shared with the threads Java reports on.
struct Shared {
    listener: SessionListener,
    output: Option<VideoOutput>,
    /// The audio effects run on ExoPlayer's playback thread (KompozAudioEffects' natives).
    audio: Arc<Mutex<EffectsProcessor>>,
    /// (stage 20) The audio sink's position while the tap is observed (KompozAudioSink's).
    heard: Arc<HeardClock>,
    /// (stage 17 V7) What the decoder's buffers are (their colors, turns, pixels' shape), as the player last said.
    video: Arc<Mutex<media3::VideoDescription>>,
    /// (stage 17 V9) What the media's container says of its colours (read on a thread for HTTP sources).
    color: Arc<Mutex<MediaColor>>,
    /// (stage 18) The native SurfaceView's window KompozR's decoders' frames go to (a layer of KompozR's in it).
    layer: Option<Arc<Mutex<LayerHolder>>>,
}

/// (stage 20) The audio sink's position (µs, the renderer's clock: the tap's buffers' time base), when it was said
/// and the speed it moves at: what is heard now, between the playback thread's reports.
#[derive(Default)]
struct HeardClock(Mutex<Option<(i64, Instant, f32)>>);

impl HeardClock {
    /// The longest a report is moved on (the playback thread reports every few ms while it plays).
    const MAX_AHEAD: Duration = Duration::from_millis(50);

    fn set(&self, position_us: i64, speed: f32) {
        *lock(&self.0) = Some((position_us, Instant::now(), speed));
    }

    fn clear(&self) {
        *lock(&self.0) = None;
    }

    fn now_us(&self) -> Option<i64> {
        let (position, at, speed) = (*lock(&self.0))?;
        let ahead = at.elapsed().min(Self::MAX_AHEAD).as_micros() as f64 * f64::from(speed);
        Some(position + ahead as i64)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sessions open now, by their ids (what KompozMediaPlayer's natives are given).
static SESSIONS: Mutex<Option<HashMap<jlong, Shared>>> = Mutex::new(None);
static NEXT: AtomicI64 = AtomicI64::new(1);

fn sessions<R>(f: impl FnOnce(&mut HashMap<jlong, Shared>) -> R) -> R {
    let mut s = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(HashMap::new))
}

/// KompozMediaPlayer found and its natives registered (JNI_OnLoad, on the UI thread, where the app's classes are):
/// whether it was (else, an app whose Gradle project leaves `:kompoz-media-exoplayer` out, nothing is registered).
pub(super) fn load(env: &Env<'_>) -> bool {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/media/exoplayer/KompozMediaPlayer")?;
        let m = |name: &CStr, signature: &CStr| env.method(&class, name, signature);
        let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            attach: s(c"attach", c"(Landroid/content/Context;)V")?,
            open: s(c"open", c"(J[B[BZIJI)Ldev/kompozr/media/exoplayer/KompozMediaPlayer;")?,
            clear_cache: s(c"clearCache", c"(J)V")?,
            thumbnail: s(c"thumbnail", c"([BJZ[B)[I")?,
            play: m(c"play", c"()V")?,
            pause: m(c"pause", c"()V")?,
            seek_to: m(c"seekTo", c"(J)V")?,
            set_seek_mode: m(c"setSeekMode", c"(Z)V")?,
            frame_rate: m(c"frameRate", c"()F")?,
            set_volume: m(c"setVolume", c"(F)V")?,
            set_preferred_audio_device: m(c"setPreferredAudioDevice", c"(I)V")?,
            set_playback: m(c"setPlayback", c"(FF)V")?,
            set_skip_silence: m(c"setSkipSilence", c"(Z)V")?,
            set_looping: m(c"setLooping", c"(Z)V")?,
            queue_next: m(c"queueNext", c"([B)V")?,
            clear_next: m(c"clearNext", c"()V")?,
            select_track: m(c"selectTrack", c"(II)V")?,
            clear_track_selection: m(c"clearTrackSelection", c"(I)V")?,
            position: m(c"position", c"()J")?,
            snapshot: m(c"snapshot", c"()[J")?,
            release: m(c"release", c"()V")?,
            release_image: s(c"releaseImage", c"(JJ)V")?,
            set_native_surface: m(c"setNativeSurface", c"(Landroid/view/Surface;)V")?,
            class: env.new_global(class.object())?,
        };
        env.register_natives(&class, &natives()).then_some(java)
    })();
    match found {
        Some(java) => {
            let _ = JAVA.set(java);
            // (stage 18: KompozR's own video decoders as ExoPlayer's KompozVideoRenderer)
            if !super::media3_video::load(env) {
                log_line(
                    "kompoz: no KompozVideoDecoder in :kompoz-media-exoplayer: ExoPlayer decodes video with MediaCodec \
                     alone",
                );
            }
            // (stage 18: KompozR's own sound decoders as ExoPlayer's KompozAudioRenderer)
            if !super::media3_sound::load(env) {
                log_line(
                    "kompoz: no KompozAudioDecoder in :kompoz-media-exoplayer: ExoPlayer decodes sound with MediaCodec \
                     alone",
                );
            }
            // (the offline downloads: Media3's DownloadManager, KompozMediaDownloads of the same module)
            super::downloads::load(env);
            true
        }
        None => {
            log_line(
                "kompoz: no KompozMediaPlayer (the app's Gradle project doesn't include :kompoz-media-exoplayer): \
                 media plays through KompozR's MediaCodec engine",
            );
            false
        }
    }
}

/// ExoPlayer's engine for one configuration (what kompoz-media's engine maker calls once it is registered).
pub(super) fn engine(config: &EngineConfig) -> Rc<dyn PlaybackEngine> {
    Rc::new(ExoPlayerEngine { config: *config })
}

/// The players' context: the activity's application (as each activity's app is made).
pub(super) fn attach(env: &Env<'_>, activity: JObject) {
    if let Some(java) = JAVA.get() {
        env.call_static_void(java.class.object(), java.attach, &[activity.into()]);
    }
}

/// The UI thread's env and KompozMediaPlayer.
fn java() -> Option<(Env<'static>, &'static Java)> {
    Some((VM.get()?.env()?, JAVA.get()?))
}

/// An optional local as an argument (null for none).
fn object(local: &Option<Local<'_>>) -> jvalue {
    local.as_ref().map_or(JObject::null(), |l| l.object()).into()
}

/// The engine for one configuration (Nucleus's AndroidPlaybackEngine).
struct ExoPlayerEngine {
    config: EngineConfig,
}

impl ExoPlayerEngine {
    /// The disk cache's size, 0 when off.
    fn cache_bytes(&self) -> jlong {
        let c = self.config.cache_config;
        if c.enabled { c.max_cache_size_bytes.max(1) } else { 0 }
    }
}

impl PlaybackEngine for ExoPlayerEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        // (stage 18) A picture Media3 doesn't read — Theora's: no extractor of Media3's lists it — played by the
        // MediaCodec engine, whose reader is KompozR's own (local media by its first bytes, HTTP by the name `.ogv`).
        // With `OFF` too: its codec error says why (Media3's would be an unsupported container's, a source error);
        // and for an audio-only player, which plays an Ogg's sound beside it there.
        if mediacodec::has_own_video(uri, &media3::headers_bytes(headers)) {
            log_line(
                "kompoz: media player: Theora video: played by KompozR's MediaCodec engine (Media3 doesn't read it)",
            );
            return mediacodec::mediacodec_engine(&self.config).open(uri, listener, headers);
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let output = (!self.config.audio_only).then(VideoOutput::new);
        let effects = AudioEffects::new();
        let audio = Arc::new(Mutex::new(effects.processor()));
        let heard = Arc::new(HeardClock::default());
        // (stage 17 V9) What the container says of the colours, read through the NDK engine's sources (files,
        // content and fd URIs, assets: now — a Dolby Vision stream this device can't show right is refused before
        // ExoPlayer starts —; HTTP on a thread of its own). Dolby Vision as every engine decides it: the device's
        // decoder, else its base layer (as Media3 picks it), profile 5 refused.
        let color = Arc::new(Mutex::new(MediaColor::default()));
        if !self.config.audio_only {
            let lower = uri.to_ascii_lowercase();
            let header_bytes = media3::headers_bytes(headers);
            if lower.starts_with("http://") || lower.starts_with("https://") {
                let (uri, color, listener) = (uri.to_string(), color.clone(), listener.clone());
                let _ = std::thread::Builder::new().name("kompoz-media-color".into()).spawn(move || {
                    let Some(vm) = VM.get() else { return };
                    if vm.attach().is_none() {
                        return;
                    }
                    let read = mediacodec::container_color(&uri, &header_bytes);
                    vm.detach();
                    if let Some(why) = read.refused.clone() {
                        listener.on_error(SessionErrorKind::Codec, why);
                    }
                    *lock(&color) = read;
                });
            } else {
                let read = mediacodec::container_color(uri, &header_bytes);
                if let Some(why) = read.refused.clone() {
                    listener.on_error(SessionErrorKind::Codec, why);
                    return Rc::new(kompoz_media_engine::engine::FailedSession);
                }
                *lock(&color) = read;
            }
        }
        sessions(|s| {
            s.insert(
                id,
                Shared {
                    listener: listener.clone(),
                    output: output.clone(),
                    audio,
                    heard: heard.clone(),
                    video: Arc::default(),
                    color,
                    layer: None,
                },
            )
        });
        let player = java().and_then(|(env, java)| {
            let u = env.new_bytes(uri.as_bytes());
            let h = env.new_bytes(&media3::headers_bytes(headers));
            let interruption: jint = match self.config.audio_mode.interruption_mode {
                InterruptionMode::DoNotMix => 0,
                InterruptionMode::MixWithOthers => 1,
                InterruptionMode::DuckOthers => 2,
            };
            let args = [
                jvalue::from(id),
                object(&u),
                object(&h),
                self.config.audio_only.into(),
                interruption.into(),
                self.cache_bytes().into(),
                media3::extension_renderer_mode(self.config.extension_renderer_mode).into(),
            ];
            let made = env.call_static_object(java.class.object(), java.open, &args)?;
            env.new_global(made.object())
        });
        let Some(player) = player else {
            sessions(|s| s.remove(&id));
            listener.on_error(SessionErrorKind::Unknown, "ExoPlayer couldn't be made (no application context)");
            return Rc::new(kompoz_media_engine::engine::FailedSession);
        };
        Rc::new(AndroidSession {
            id,
            player,
            output,
            seek_mode: Cell::new(SeekMode::EXACT),
            rate: Cell::new(1.0),
            preserves_pitch: Cell::new(true),
            released: Cell::new(false),
            effects,
            heard,
        })
    }

    /// The APK's assets, as Media3 reads them.
    fn asset_uri(&self, file_name: &str) -> Option<String> {
        Some(format!("asset:///{}", file_name.trim_start_matches('/')))
    }

    fn clear_cache(&self) {
        if !self.config.cache_config.enabled {
            return;
        }
        if let Some((env, java)) = java() {
            env.call_static_void(java.class.object(), java.clear_cache, &[self.cache_bytes().into()]);
        }
    }

    /// (the same on both engines: KompozR's own reader, then the NDK's MediaExtractor)
    fn media_prober(&self) -> Option<MediaProber> {
        Some(mediacodec::prober())
    }

    /// (stage 20) Java's main thread, ExoPlayer's application looper: a session opened off the UI thread (a probe on a
    /// thread of the app's own) is opened, called and released there.
    fn session_thread(&self) -> Option<SessionThread> {
        Some(mediacodec::main_thread())
    }

    /// The frame at the position (the frame containing it) as the MediaCodec engine's thumbnails decode it — the
    /// device's decoder, else KompozR's —, else MediaMetadataRetriever's (aimed at the frame's middle). (Stage 18:
    /// MediaMetadataRetriever's "closest" frame of a WebM whose one cue point is its start was its first frame, on
    /// Android 16; the two engines' thumbnails are now the same.) (Stage 20) [`SeekMode::CLOSEST_SYNC`]: the key
    /// frame nearest the position (MediaMetadataRetriever's `OPTION_CLOSEST_SYNC`).
    fn frame_decoder(&self) -> Option<FrameDecoder> {
        JAVA.get()?;
        Some(Arc::new(|uri: &str, position_ms: i64, mode: SeekMode, headers: &BTreeMap<String, String>| {
            mediacodec::frame_at(uri, position_ms, mode, &media3::headers_bytes(headers)).or_else(|| {
                let java = JAVA.get()?;
                let env = super::thread_env()?;
                let u = env.new_bytes(uri.as_bytes())?;
                let h = env.new_bytes(&media3::headers_bytes(headers))?;
                let closest_sync = mode == SeekMode::CLOSEST_SYNC;
                let args =
                    [jvalue::from(u.object()), position_ms.into(), closest_sync.into(), jvalue::from(h.object())];
                let ints = env.call_static_object(java.class.object(), java.thumbnail, &args);
                ints.and_then(|ints| media3::frame_of_argb(&env.ints(ints.object())))
            })
        }))
    }
}

/// One opened source: a KompozMediaPlayer.
struct AndroidSession {
    id: jlong,
    player: Global,
    output: Option<VideoOutput>,
    seek_mode: Cell<SeekMode>,
    rate: Cell<f32>,
    preserves_pitch: Cell<bool>,
    released: Cell<bool>,
    /// The loudness and equalizer asked for, and the level measured (KompozAudioEffects runs them).
    effects: Arc<AudioEffects>,
    /// (stage 20) The audio sink's position, while the tap is observed.
    heard: Arc<HeardClock>,
}

impl AndroidSession {
    /// `player.method(args)` (nothing once released).
    fn call(&self, method: impl FnOnce(&Java) -> MethodId, args: &[jvalue]) {
        if self.released.get() {
            return;
        }
        if let Some((env, java)) = java() {
            env.call_void(self.player.object(), method(java), args);
        }
    }

    /// `[rendered, dropped, bufferedAhead, displayedFrame, seekableStart, seekableEnd]` (none once released).
    fn snapshot(&self) -> Option<Vec<i64>> {
        if self.released.get() {
            return None;
        }
        let (env, java) = java()?;
        let longs = env.call_object(self.player.object(), java.snapshot, &[])?;
        let v = env.longs(longs.object());
        (v.len() == 6).then_some(v)
    }

    fn apply_playback(&self) {
        let rate = self.rate.get();
        let pitch = media3::pitch(rate, self.preserves_pitch.get());
        self.call(|j| j.set_playback, &[rate.into(), pitch.into()]);
    }
}

impl PlaybackSession for AndroidSession {
    fn play(&self) {
        self.call(|j| j.play, &[]);
    }

    fn set_native_surface(&self, surface: Option<kompoz_media_engine::NativeVideoSurface>) -> bool {
        // (A SurfaceView's surface, a reference its composable holds while it lives: ExoPlayer decodes into it.)
        let object = match surface {
            // SAFETY: the surface's global reference, which its composable holds until the surface is destroyed (the
            // session told then, before it goes).
            Some(kompoz_media_engine::NativeVideoSurface::Android { surface }) => unsafe {
                JObject::from_held(surface as super::jni::jobject)
            },
            None => JObject::null(),
            // (the desktops' and the web's layers: not Android's)
            Some(_) => return false,
        };
        self.call(|j| j.set_native_surface, &[object.into()]);
        // (stage 18) KompozR's decoders' frames (KompozVideoRenderer's: never into ExoPlayer's surface) to a layer
        // of KompozR's in the same window
        let holder = (!object.is_null())
            .then(|| java().and_then(|(env, _)| mediacodec::holder_of_surface(&env, object)))
            .flatten()
            .map(|h| Arc::new(Mutex::new(h)));
        if let Some(output) = &self.output {
            output.set_sink(holder.clone().map(mediacodec::layer_sink));
        }
        sessions(|s| {
            if let Some(shared) = s.get_mut(&self.id)
                && let Some(old) = std::mem::replace(&mut shared.layer, holder)
            {
                lock(&old).hide();
            }
        });
        true
    }

    fn pause(&self) {
        super::media_trace(|| "kompoz-media: media3 engine pause".into());
        self.call(|j| j.pause, &[]);
    }

    /// Key frames: ExoPlayer's CLOSEST_SYNC (the key frame's position comes back as the seek's adjustment). Exact:
    /// aimed just before the start of the frame containing the position (ExoPlayer shows the first at or after).
    fn seek_to(&self, position_ms: i64) {
        let target = if self.seek_mode.get() == SeekMode::CLOSEST_SYNC {
            position_ms
        } else {
            let fps = java()
                .filter(|_| !self.released.get())
                .and_then(|(env, java)| env.call_float(self.player.object(), java.frame_rate, &[]))
                .unwrap_or(0.0);
            media3::frame_aligned_target(position_ms, fps)
        };
        self.call(|j| j.seek_to, &[target.into()]);
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        self.seek_mode.set(mode);
        self.call(|j| j.set_seek_mode, &[(mode == SeekMode::CLOSEST_SYNC).into()]);
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, volume: f32) {
        self.call(|j| j.set_volume, &[volume.into()]);
    }

    fn set_preferred_audio_device(&self, device: Option<&kompoz_media_engine::AudioDeviceInfo>) -> bool {
        // (stage 21) Media3's `setPreferredAudioDevice`, the device found by its id
        let id = device.map_or(0, kompoz_media_engine::AudioDeviceInfo::id);
        self.call(|j| j.set_preferred_audio_device, &[id.into()]);
        true
    }

    fn set_rate(&self, rate: f32) {
        self.rate.set(rate);
        self.apply_playback();
    }

    fn set_preserves_pitch(&self, preserves: bool) {
        self.preserves_pitch.set(preserves);
        self.apply_playback();
    }

    fn set_skip_silence(&self, skip: bool) {
        self.call(|j| j.set_skip_silence, &[skip.into()]);
    }

    fn skips_silence(&self) -> bool {
        true
    }

    /// Run by KompozAudioEffects in ExoPlayer's audio chain (from its next buffer).
    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        self.effects.set(loudness_gain_db, bands);
    }

    fn output_level_db(&self) -> Option<f32> {
        self.effects.level_db()
    }

    /// (stage 20) KompozAudioEffects hands the tap its buffers at their presentation time (the audio sink's).
    fn set_audio_tap(&self, tap: Arc<AudioTap>) -> bool {
        self.effects.set_tap(tap);
        true
    }

    /// (stage 20) The audio sink's position (the buffers' time base, the device's latency counted).
    fn heard_time_us(&self) -> Option<i64> {
        self.heard.now_us()
    }

    /// REPEAT_MODE_ONE: ExoPlayer wraps gaplessly, reported as a position discontinuity within the item.
    fn loops_natively(&self) -> bool {
        true
    }

    fn set_looping(&self, looping: bool) {
        self.call(|j| j.set_looping, &[looping.into()]);
    }

    /// The next item in the same player's list: ExoPlayer goes on into it gaplessly.
    fn queues_next(&self) -> bool {
        true
    }

    fn queue_next(&self, uri: &str) {
        let Some((env, _)) = java() else { return };
        let u = env.new_bytes(uri.as_bytes());
        self.call(|j| j.queue_next, &[object(&u)]);
    }

    fn clear_next(&self) {
        self.call(|j| j.clear_next, &[]);
    }

    /// An override of ExoPlayer's track selection for the track's group (its type enabled again).
    fn select_track(&self, id: &str) {
        if let Some((group, track)) = media3::track_indices(id) {
            self.call(|j| j.select_track, &[group.into(), track.into()]);
        }
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        self.call(|j| j.clear_track_selection, &[media3::track_type_code(r#type).into()]);
    }

    fn position_ms(&self) -> i64 {
        if self.released.get() {
            return 0;
        }
        java().and_then(|(env, java)| env.call_long(self.player.object(), java.position, &[])).unwrap_or(0)
    }

    fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
        let s = self.snapshot()?;
        (s[4] >= 0 && s[5] > s[4]).then(|| s[4]..=s[5])
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        self.snapshot().and_then(|s| (s[3] >= 0).then_some(s[3]))
    }

    fn stats(&self) -> PlaybackStats {
        self.snapshot().map_or_else(PlaybackStats::default, |s| PlaybackStats {
            rendered_frames: s[0],
            dropped_frames: s[1],
            buffered_ahead_ms: s[2].max(0),
        })
    }

    fn video_output(&self) -> Option<VideoOutput> {
        self.output.clone()
    }

    fn release(&self) {
        if self.released.get() {
            return;
        }
        // (out of the table first: what Java reports from now on finds nothing)
        sessions(|s| s.remove(&self.id));
        if let Some((env, java)) = java() {
            env.call_void(self.player.object(), java.release, &[]);
        }
        self.released.set(true);
        if let Some(output) = &self.output {
            output.clear();
        }
    }
}

impl Drop for AndroidSession {
    fn drop(&mut self) {
        self.release();
    }
}

// ---- KompozMediaPlayer's natives ---------------------------------------------------------------------------------

/// Each native method, by name and JNI signature (KompozMediaPlayer.kt's `external fun`s).
fn natives() -> Vec<super::jni::JNINativeMethod> {
    vec![
        native(c"nativeReady", c"(J[J[B[B[B)V", native_ready as *mut c_void),
        native(c"nativeItemTransition", c"(J[J[B[B[B)V", native_item_transition as *mut c_void),
        native(c"nativeBuffering", c"(JZ)V", native_buffering as *mut c_void),
        native(c"nativeSeekCompleted", c"(JJ)V", native_seek_completed as *mut c_void),
        native(c"nativeEnded", c"(J)V", native_ended as *mut c_void),
        native(c"nativeLooped", c"(J)V", native_looped as *mut c_void),
        native(c"nativePausedByEngine", c"(J)V", native_paused_by_engine as *mut c_void),
        native(c"nativeVideoSize", c"(JII)V", native_video_size as *mut c_void),
        native(c"nativeTracks", c"(J[B)V", native_tracks as *mut c_void),
        native(c"nativeCues", c"(J[B)V", native_cues as *mut c_void),
        native(c"nativeMetadata", c"(J[BJJ)V", native_metadata as *mut c_void),
        native(c"nativeError", c"(JI[B)V", native_error as *mut c_void),
        native(c"nativeFrame", c"(JLjava/nio/ByteBuffer;III)V", native_frame as *mut c_void),
        native(c"nativeUsesHardwareBuffers", c"()Z", native_uses_hardware_buffers as *mut c_void),
        native(c"nativeImportFailed", c"()Z", native_import_failed as *mut c_void),
        native(
            c"nativeHardwareFrame",
            c"(JJJLandroid/hardware/HardwareBuffer;IIIIII)V",
            native_hardware_frame as *mut c_void,
        ),
        native(c"nativeVideoColor", c"(JIIIIIF[B)V", native_video_color as *mut c_void),
        native(c"nativeAudioFormat", c"(JII)V", native_audio_format as *mut c_void),
        native(c"nativeAudio", c"(JLjava/nio/ByteBuffer;IZJ)Z", native_audio as *mut c_void),
        native(c"nativeAudioFlush", c"(J)V", native_audio_flush as *mut c_void),
        native(c"nativeHeard", c"(JJF)V", native_heard as *mut c_void),
    ]
}

/// `f` with session `id`'s listener (while it is open).
fn with_listener(id: jlong, f: impl FnOnce(&SessionListener)) {
    sessions(|s| {
        if let Some(shared) = s.get(&id) {
            f(&shared.listener);
        }
    });
}

/// The media's description a native was given.
fn info_of(env: &Env<'_>, numbers: JObject, title: JObject, mime: JObject) -> kompoz_media_engine::MediaInfo {
    media3::media_info(&env.longs(numbers), env.utf8(title), env.utf8(mime))
}

/// The media (the first, or a queued one that started) described with its tracks: ready, else the error of sound no
/// decoder plays without a picture (the MediaCodec engine's too: [`unplayable_sound`]; ExoPlayer itself would play it
/// silent).
fn opened(env: &Env<'_>, id: jlong, described: [JObject; 4], first: bool) {
    let [info, title, mime, tracks] = described;
    let info = info_of(env, info, title, mime);
    let tracks = media3::tracks(&env.bytes(tracks).unwrap_or_default());
    if let Some(message) = unplayable_sound(&tracks, info.has_video) {
        log_error(&format!("kompoz: media player: {message}"));
        with_listener(id, |l| l.on_error(SessionErrorKind::Codec, message));
        return;
    }
    with_listener(id, |l| media3::report_opened(l, info, tracks, first));
}

extern "system" fn native_ready(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    info: JObject,
    title: JObject,
    mime: JObject,
    tracks: JObject,
) {
    guard("KompozMediaPlayer.nativeReady", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        opened(&env, id, [info, title, mime, tracks], true);
    });
}

extern "system" fn native_item_transition(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    info: JObject,
    title: JObject,
    mime: JObject,
    tracks: JObject,
) {
    guard("KompozMediaPlayer.nativeItemTransition", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        opened(&env, id, [info, title, mime, tracks], false);
    });
}

extern "system" fn native_buffering(_: *mut JNIEnv, _: JObject, id: jlong, buffering: jboolean) {
    guard("KompozMediaPlayer.nativeBuffering", (), || with_listener(id, |l| l.on_buffering(buffering != 0)));
}

extern "system" fn native_seek_completed(_: *mut JNIEnv, _: JObject, id: jlong, position: jlong) {
    guard("KompozMediaPlayer.nativeSeekCompleted", (), || with_listener(id, |l| l.on_seek_completed(position)));
}

extern "system" fn native_ended(_: *mut JNIEnv, _: JObject, id: jlong) {
    guard("KompozMediaPlayer.nativeEnded", (), || with_listener(id, |l| l.on_ended()));
}

extern "system" fn native_looped(_: *mut JNIEnv, _: JObject, id: jlong) {
    guard("KompozMediaPlayer.nativeLooped", (), || with_listener(id, |l| l.on_looped()));
}

extern "system" fn native_paused_by_engine(_: *mut JNIEnv, _: JObject, id: jlong) {
    guard("KompozMediaPlayer.nativePausedByEngine", (), || with_listener(id, |l| l.on_paused_by_engine()));
}

extern "system" fn native_video_size(_: *mut JNIEnv, _: JObject, id: jlong, width: jint, height: jint) {
    guard("KompozMediaPlayer.nativeVideoSize", (), || with_listener(id, |l| l.on_video_size(width, height)));
}

extern "system" fn native_tracks(raw: *mut JNIEnv, _: JObject, id: jlong, tracks: JObject) {
    guard("KompozMediaPlayer.nativeTracks", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let tracks = media3::tracks(&env.bytes(tracks).unwrap_or_default());
        with_listener(id, |l| l.on_tracks(tracks));
    });
}

extern "system" fn native_cues(raw: *mut JNIEnv, _: JObject, id: jlong, cues: JObject) {
    guard("KompozMediaPlayer.nativeCues", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let cues = media3::texts(&env.bytes(cues).unwrap_or_default());
        with_listener(id, |l| l.on_cues(cues));
    });
}

extern "system" fn native_metadata(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    fields: JObject,
    presentation_ms: jlong,
    duration_ms: jlong,
) {
    guard("KompozMediaPlayer.nativeMetadata", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let fields = env.bytes(fields).unwrap_or_default();
        if let Some(metadata) = media3::timed_metadata(&fields, presentation_ms, duration_ms) {
            with_listener(id, |l| l.on_timed_metadata(metadata));
        }
    });
}

extern "system" fn native_error(raw: *mut JNIEnv, _: JObject, id: jlong, code: jint, message: JObject) {
    guard("KompozMediaPlayer.nativeError", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let message = env.utf8(message).unwrap_or_default();
        log_error(&format!("kompoz: media player: {message}"));
        with_listener(id, |l| l.on_error(media3::classify(code), message));
    });
}

/// A frame from the session's GL thread: its rows copied out of the image's buffer (the image is closed once this
/// returns), then handed to the output if the session is still open (under the table's lock: never after release).
extern "system" fn native_frame(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    pixels: JObject,
    width: jint,
    height: jint,
    stride: jint,
) {
    guard("KompozMediaPlayer.nativeFrame", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let Some(data) = env.direct_buffer(pixels) else { return };
        let Some(frame) = media3::frame_of_rows(data, width, height, stride) else { return };
        sessions(|s| {
            if let Some(output) = s.get(&id).and_then(|shared| shared.output.as_ref()) {
                output.publish(frame);
            }
        });
    });
}

/// (stage 18) KompozVideoRenderer of session `id` off (another renderer shows the picture now): KompozR's layer
/// taken off the native window.
pub(super) fn renderer_off(id: jlong) {
    sessions(|s| {
        if let Some(layer) = s.get(&id).and_then(|shared| shared.layer.as_ref()) {
            lock(layer).hide();
        }
    });
}

/// (stage 18) A frame KompozR's decoder decoded in ExoPlayer (KompozVideoRenderer rendered it) to session `id`'s
/// output, the container's colours applied as to the decoders' buffers.
pub(super) fn publish_frame(id: jlong, mut frame: kompoz_media_engine::GpuVideoFrame, pts_us: i64) {
    sessions(|s| {
        let Some(shared) = s.get(&id) else { return };
        let Some(output) = &shared.output else { return };
        lock(&shared.color).apply(&mut frame, Some(pts_us));
        output.publish_video(Arc::new(frame));
    });
}

/// Whether the renderer imports the decoders' hardware buffers (its Vulkan device has the extension and YCbCr
/// conversions): the players then decode into KompozVideoBuffers.
extern "system" fn native_uses_hardware_buffers(_: *mut JNIEnv, _: JObject) -> jboolean {
    guard("KompozMediaPlayer.nativeUsesHardwareBuffers", 0, || {
        jboolean::from(kompoz_video::video_imports().android_hardware_buffers)
    })
}

/// Whether the renderer couldn't import a buffer it was handed (the players then draw frames into memory).
extern "system" fn native_import_failed(_: *mut JNIEnv, _: JObject) -> jboolean {
    guard("KompozMediaPlayer.nativeImportFailed", 0, || jboolean::from(kompoz_video::import_failed()))
}

/// What the decoder's buffers are, as the player says with each new video size: media3's ColorInfo (space, range,
/// transfer, bit depth, HDR static info), the rotation and the pixels' aspect ratio.
#[allow(clippy::too_many_arguments)]
extern "system" fn native_video_color(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    space: jint,
    range: jint,
    transfer: jint,
    bits: jint,
    rotation: jint,
    pixel_ratio: f32,
    hdr: JObject,
) {
    guard("KompozMediaPlayer.nativeVideoColor", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let hdr = if hdr.is_null() { None } else { env.bytes(hdr) };
        let description =
            media3::VideoDescription::of(space, range, transfer, bits, rotation, pixel_ratio, hdr.as_deref());
        sessions(|s| {
            if let Some(shared) = s.get(&id) {
                *shared.video.lock().unwrap_or_else(|e| e.into_inner()) = description;
            }
        });
    });
}

#[allow(non_camel_case_types)]
type AHardwareBuffer = c_void;

#[link(name = "android")]
unsafe extern "C" {
    fn AHardwareBuffer_fromHardwareBuffer(env: *mut JNIEnv, buffer: super::jni::jobject) -> *mut AHardwareBuffer;
    fn AHardwareBuffer_acquire(buffer: *mut AHardwareBuffer);
    fn AHardwareBuffer_release(buffer: *mut AHardwareBuffer);
}

/// A hardware frame's references: its buffer (one of our own) and its image (closed through Java), let go of when the
/// renderer is done with the frame.
struct HeldImage {
    buffer: *mut AHardwareBuffer,
    session: jlong,
    id: jlong,
}

// SAFETY: an AHardwareBuffer reference (refcounted atomically, let go of from any thread) and plain ids.
unsafe impl Send for HeldImage {}

impl Drop for HeldImage {
    fn drop(&mut self) {
        // SAFETY: the reference acquired for the frame, let go of once.
        unsafe { AHardwareBuffer_release(self.buffer) };
        // The image back to its reader, through Java (the render thread attached for the call if it wasn't: ART
        // aborts on a thread that ends attached).
        let (Some(vm), Some(java)) = (VM.get(), JAVA.get()) else { return };
        let attached = vm.env().is_some();
        if let Some(env) = vm.attach() {
            env.call_static_void(java.class.object(), java.release_image, &[self.session.into(), self.id.into()]);
            if !attached {
                vm.detach();
            }
        }
    }
}

/// A decoder's buffer from the session's reader thread: referenced, described as the player said, handed to the
/// output (under the table's lock: never after release).
#[allow(clippy::too_many_arguments)]
extern "system" fn native_hardware_frame(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    image: jlong,
    presentation_us: jlong,
    buffer: JObject,
    width: jint,
    height: jint,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) {
    guard("KompozMediaPlayer.nativeHardwareFrame", (), || {
        // SAFETY: the HardwareBuffer object this call was given, alive through it; its AHardwareBuffer referenced.
        let ahb = unsafe { AHardwareBuffer_fromHardwareBuffer(raw, buffer.raw()) };
        if ahb.is_null() {
            return;
        }
        // SAFETY: as above.
        unsafe { AHardwareBuffer_acquire(ahb) };
        let held = HeldImage { buffer: ahb, session: id, id: image };
        sessions(|s| {
            let Some(shared) = s.get(&id) else { return };
            let Some(output) = &shared.output else { return };
            let description = *shared.video.lock().unwrap_or_else(|e| e.into_inner());
            let mut frame =
                description.frame(ahb as usize, image as u64, (width, height), (left, top, right, bottom), held);
            // (stage 17 V9) The container's colours: a camera's log, each frame's HDR10+ (ExoPlayer hands none).
            lock(&shared.color).apply(&mut frame, (presentation_us >= 0).then_some(presentation_us));
            output.publish_video(Arc::new(frame));
        });
    });
}

/// Session `id`'s audio effects (while it is open), taken out of the table: run outside its lock.
fn audio_of(id: jlong) -> Option<Arc<Mutex<EffectsProcessor>>> {
    sessions(|s| s.get(&id).map(|shared| shared.audio.clone()))
}

extern "system" fn native_audio_format(_: *mut JNIEnv, _: JObject, id: jlong, channels: jint, rate: jint) {
    guard("KompozMediaPlayer.nativeAudioFormat", (), || {
        if let Some(audio) = audio_of(id) {
            let mut p = audio.lock().unwrap_or_else(|e| e.into_inner());
            p.set_format(channels.max(0) as usize, rate.max(0) as u32);
        }
    });
}

/// A buffer of ExoPlayer's audio chain (KompozAudioEffects' output buffer), processed in place; (stage 20) handed to
/// the tap at its presentation time `time_us` (none: `C.TIME_UNSET`) while it is observed — whether it is, answered.
extern "system" fn native_audio(
    raw: *mut JNIEnv,
    _: JObject,
    id: jlong,
    samples: JObject,
    count: jint,
    float: jboolean,
    time_us: jlong,
) -> jboolean {
    guard("KompozMediaPlayer.nativeAudio", 0, || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let Some(audio) = audio_of(id) else { return 0 };
        let mut p = audio.lock().unwrap_or_else(|e| e.into_inner());
        if !p.wants() {
            return 0;
        }
        let count = count.max(0) as usize;
        let time = (time_us != i64::MIN + 1).then_some(time_us);
        // (the buffer: the processor's own direct output buffer, which nothing else touches while queueInput waits for
        // this call; Java's direct buffers are allocated aligned)
        if float != 0 {
            // SAFETY: as above.
            if let Some(s) = unsafe { env.direct_buffer_mut::<f32>(samples, count) } {
                p.process_f32(s);
                if let Some(t) = time {
                    p.tap_f32(t, None, s);
                }
            }
        // SAFETY: as above.
        } else if let Some(s) = unsafe { env.direct_buffer_mut::<i16>(samples, count) } {
            p.process_i16(s);
            if let Some(t) = time {
                p.tap_i16(t, None, s);
            }
        }
        p.tapped().is_some().into()
    })
}

/// (stage 20) The audio sink's position and speed (KompozAudioSink's, while the tap is observed).
extern "system" fn native_heard(_: *mut JNIEnv, _: JObject, id: jlong, position_us: jlong, speed: jfloat) {
    guard("KompozMediaPlayer.nativeHeard", (), || {
        if let Some(heard) = sessions(|s| s.get(&id).map(|shared| shared.heard.clone())) {
            heard.set(position_us, speed);
        }
    });
}

extern "system" fn native_audio_flush(_: *mut JNIEnv, _: JObject, id: jlong) {
    guard("KompozMediaPlayer.nativeAudioFlush", (), || {
        if let Some(audio) = audio_of(id) {
            audio.lock().unwrap_or_else(|e| e.into_inner()).reset();
        }
        // (stage 20) A seek's or a new item's: the position the sink said is no more
        if let Some(heard) = sessions(|s| s.get(&id).map(|shared| shared.heard.clone())) {
            heard.clear();
        }
    });
}
