//! (stage 18) KompozR's own video decoders (AV1, VP9, VP8, Theora: kompoz-media-engine's `software_video`) in
//! ExoPlayer, the natives of `:kompoz-media-exoplayer`'s KompozVideoDecoder — the decoder of KompozVideoRenderer, a
//! Media3 DecoderVideoRenderer the renderers' factory adds as the extension renderer mode says (OFF: none; ON: after
//! MediaCodec's, chosen where it can't decode the track; PREFER: before it).
//!
//! KompozVideoDecoder decodes on a thread of its own: each sample goes to [`SoftwareVideoDecoder::decode`] and the
//! frames it gives wait here, in order, until the decoder hands them to the renderer as output buffers (an id each:
//! the buffer's `decoderPrivate`). The renderer times them; the one it renders goes to the session's output
//! (`nativePublish`: [`super::player::publish_frame`]), the ones it drops are let go. A frame the decoder
//! refuses is passed over to the next key frame (logged), as KompozR's presenter does on every platform.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::jni::{JNIEnv, JObject, Local, jboolean, jint, jlong, native};
use super::{log_error, log_line};
use kompoz_media::android::ndk_media::{TrackFormat, stream_hints};
use kompoz_media_engine::software_video::{DecodedFrame, SoftwareVideoDecoder, VideoCodec, decodes_mime};
use kompoz_platform_sys::android::{env, guard};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::Mutex;

/// One KompozVideoDecoder's native half: its decoder (held by its thread while it decodes) apart from its frames
/// (which ExoPlayer's playback thread takes meanwhile).
struct Handle {
    decoding: Mutex<Decoding>,
    frames: Mutex<Frames>,
}

struct Decoding {
    decoder: SoftwareVideoDecoder,
    codec: VideoCodec,
    /// Samples are passed over until a key frame (the start, a flush, a frame the decoder refused).
    to_key: bool,
    out: Vec<DecodedFrame>,
}

#[derive(Default)]
struct Frames {
    /// Decoded, in order, not handed to the renderer yet.
    ready: VecDeque<DecodedFrame>,
    /// Handed to the renderer (in an output buffer), by id.
    handed: HashMap<jlong, DecodedFrame>,
    next: jlong,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The decoder a handle is.
///
/// # Safety
/// `handle` must be one `nativeOpen` returned and `nativeRelease` hasn't been given yet (KompozVideoDecoder keeps
/// to it: every native call but `nativeRelease` is made before it, under its lock or from its thread joined first).
unsafe fn native_of<'a>(handle: jlong) -> Option<&'a Handle> {
    // SAFETY: (the caller's) a live Box<Handle>'s pointer.
    (handle != 0).then(|| unsafe { &*(handle as *const Handle) })
}

/// KompozVideoDecoder's natives (KompozVideoDecoder.kt's `external fun`s), by name and JNI signature.
pub(super) fn natives() -> Vec<super::jni::JNINativeMethod> {
    vec![
        native(c"nativeDecodes", c"([B)Z", native_decodes as *mut c_void),
        native(c"nativeOpen", c"([B[B[I[B)J", native_open as *mut c_void),
        native(c"nativeDecode", c"(JLjava/nio/ByteBuffer;IIJ[B)V", native_decode as *mut c_void),
        native(c"nativeDrain", c"(J)V", native_drain as *mut c_void),
        native(c"nativeReset", c"(J)V", native_reset as *mut c_void),
        native(c"nativePending", c"(J)I", native_pending as *mut c_void),
        native(c"nativeNextFrame", c"(J)J", native_next_frame as *mut c_void),
        native(c"nativeFrameTime", c"(JJ)J", native_frame_time as *mut c_void),
        native(c"nativeFrameSize", c"(JJ)J", native_frame_size as *mut c_void),
        native(c"nativeDropFrame", c"(JJ)V", native_drop_frame as *mut c_void),
        native(c"nativePublish", c"(JJJJ)V", native_publish as *mut c_void),
        native(c"nativeRelease", c"(J)V", native_release as *mut c_void),
        native(c"nativeRendererOff", c"(J)V", native_renderer_off as *mut c_void),
    ]
}

/// Whether KompozR decodes video of a MIME type (Media3's sample MIME type: `video/av01`, `video/x-vnd.on2.vp9`…).
extern "system" fn native_decodes(raw: *mut JNIEnv, _: JObject, mime: JObject) -> jboolean {
    guard("KompozVideoDecoder.nativeDecodes", 0, || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        jboolean::from(env.utf8(mime).is_some_and(|m| decodes_mime(&m)))
    })
}

/// A decoder of `mime`, made with `config` (Media3's Format.initializationData's first: AV1's `av1C`) and what the
/// format says of the picture: `numbers` its colour space, range and transfer (media3's constants, -1 unknown), its
/// rotation in degrees and its pixel ratio × 1000, `hdr` its HDR static info (null: none). 0 if it can't be made.
extern "system" fn native_open(
    raw: *mut JNIEnv,
    _: JObject,
    mime: JObject,
    config: JObject,
    numbers: JObject,
    hdr: JObject,
) -> jlong {
    guard("KompozVideoDecoder.nativeOpen", 0, || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let Some(mime) = env.utf8(mime) else { return 0 };
        let Some(codec) = VideoCodec::of_mime(&mime).filter(|c| c.decodes()) else { return 0 };
        let config = env.bytes(config).unwrap_or_default();
        let n = env.ints(numbers);
        let at = |i: usize| n.get(i).copied().filter(|v| *v >= 0);
        let ratio = at(4).filter(|r| *r > 0).unwrap_or(1000);
        let format = TrackFormat {
            mime,
            color_standard: at(0),
            color_range: at(1),
            color_transfer: at(2),
            rotation: at(3).unwrap_or(0),
            sar: (ratio != 1000).then_some((ratio, 1000)),
            hdr_static_info: env.bytes(hdr),
            ..TrackFormat::default()
        };
        match SoftwareVideoDecoder::new(codec, &config, stream_hints(&format), 0) {
            Ok(decoder) => {
                log_line(&format!("kompoz: media player: KompozR's {} decoder (ExoPlayer)", format.mime));
                let handle = Handle {
                    decoding: Mutex::new(Decoding { decoder, codec, to_key: true, out: Vec::new() }),
                    frames: Mutex::new(Frames { next: 1, ..Frames::default() }),
                };
                Box::into_raw(Box::new(handle)) as jlong
            }
            Err(why) => {
                log_error(&format!("kompoz: KompozR's video decoder for ExoPlayer: {why}"));
                0
            }
        }
    })
}

/// The sample of `size` bytes at `offset` in `data` (a direct buffer), shown at `time_us`, decoded.
extern "system" fn native_decode(
    raw: *mut JNIEnv,
    _: JObject,
    handle: jlong,
    data: JObject,
    offset: jint,
    size: jint,
    time_us: jlong,
    supplemental: JObject,
) {
    guard("KompozVideoDecoder.nativeDecode", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        // SAFETY: a handle of a decoder not released (KompozVideoDecoder's thread, before it is).
        let Some(native) = (unsafe { native_of(handle) }) else { return };
        let Some(bytes) = env.direct_buffer(data) else { return };
        let start = (offset.max(0) as usize).min(bytes.len());
        let sample = &bytes[start..(start + size.max(0) as usize).min(bytes.len())];
        let mut d = lock(&native.decoding);
        let d = &mut *d;
        if d.to_key {
            if !d.codec.is_key_frame(sample) {
                return;
            }
            d.to_key = false;
        }
        // (stage 18) the frame's supplemental data: Matroska's BlockAdditional ID 4 beside a VP9 frame (WebM's
        // HDR10+), which Media3's extractor hands over with the sample
        let beside = env.bytes(supplemental).and_then(|t35| kompoz_media_engine::software_video::dynamic_of_t35(&t35));
        if let Err(why) = d.decoder.decode_with(sample, time_us, beside, &mut d.out) {
            log_error(&format!("kompoz: KompozR's video decoder (ExoPlayer): {why}: on from the next key frame"));
            d.to_key = true;
        }
        lock(&native.frames).ready.extend(d.out.drain(..));
    });
}

/// The frames the decoder still holds (the stream's end).
extern "system" fn native_drain(_: *mut JNIEnv, _: JObject, handle: jlong) {
    guard("KompozVideoDecoder.nativeDrain", (), || {
        // SAFETY: as in native_decode.
        let Some(native) = (unsafe { native_of(handle) }) else { return };
        let mut d = lock(&native.decoding);
        let d = &mut *d;
        d.decoder.drain(&mut d.out);
        lock(&native.frames).ready.extend(d.out.drain(..));
    });
}

/// A flush: the frames decoded and not handed over let go, the decoder from a key frame again.
extern "system" fn native_reset(_: *mut JNIEnv, _: JObject, handle: jlong) {
    guard("KompozVideoDecoder.nativeReset", (), || {
        // SAFETY: a handle of a decoder not released (under KompozVideoDecoder's lock, its thread not decoding).
        let Some(native) = (unsafe { native_of(handle) }) else { return };
        let mut d = lock(&native.decoding);
        d.decoder.reset();
        d.out.clear();
        d.to_key = true;
        lock(&native.frames).ready.clear();
    });
}

/// How many frames wait to be handed over.
extern "system" fn native_pending(_: *mut JNIEnv, _: JObject, handle: jlong) -> jint {
    guard("KompozVideoDecoder.nativePending", 0, || {
        // SAFETY: as in native_reset.
        unsafe { native_of(handle) }.map_or(0, |n| lock(&n.frames).ready.len() as jint)
    })
}

/// The next frame handed over: its id (0: none waits).
extern "system" fn native_next_frame(_: *mut JNIEnv, _: JObject, handle: jlong) -> jlong {
    guard("KompozVideoDecoder.nativeNextFrame", 0, || {
        // SAFETY: as in native_reset.
        let Some(native) = (unsafe { native_of(handle) }) else { return 0 };
        let mut n = lock(&native.frames);
        let Some(frame) = n.ready.pop_front() else { return 0 };
        let id = n.next;
        n.next += 1;
        n.handed.insert(id, frame);
        id
    })
}

/// A handed frame's time (µs).
extern "system" fn native_frame_time(_: *mut JNIEnv, _: JObject, handle: jlong, id: jlong) -> jlong {
    guard("KompozVideoDecoder.nativeFrameTime", 0, || {
        // SAFETY: as in native_reset.
        unsafe { native_of(handle) }.and_then(|n| lock(&n.frames).handed.get(&id).map(|f| f.pts_us)).unwrap_or(0)
    })
}

/// A handed frame's visible size: its width in the high 32 bits, its height in the low ones.
extern "system" fn native_frame_size(_: *mut JNIEnv, _: JObject, handle: jlong, id: jlong) -> jlong {
    guard("KompozVideoDecoder.nativeFrameSize", 0, || {
        // SAFETY: as in native_reset.
        let size = unsafe { native_of(handle) }
            .and_then(|n| lock(&n.frames).handed.get(&id).map(|f| (f.frame.visible.2, f.frame.visible.3)));
        size.map_or(0, |(w, h)| (i64::from(w) << 32) | i64::from(h as u32))
    })
}

/// A handed frame let go (dropped, skipped, or its buffer released unrendered).
extern "system" fn native_drop_frame(_: *mut JNIEnv, _: JObject, handle: jlong, id: jlong) {
    guard("KompozVideoDecoder.nativeDropFrame", (), || {
        // SAFETY: as in native_reset.
        if let Some(n) = unsafe { native_of(handle) } {
            lock(&n.frames).handed.remove(&id);
        }
    });
}

/// A handed frame rendered: to session `session`'s output, at media time `media_us` (the renderer's: the frame's own
/// time is the renderer's, the stream's offset in it — a trillion µs on —, which found the clip's last HDR10+ in the
/// container's index).
extern "system" fn native_publish(
    _: *mut JNIEnv,
    _: JObject,
    session: jlong,
    handle: jlong,
    id: jlong,
    media_us: jlong,
) {
    guard("KompozVideoDecoder.nativePublish", (), || {
        // SAFETY: as in native_reset.
        let Some(native) = (unsafe { native_of(handle) }) else { return };
        let Some(frame) = lock(&native.frames).handed.remove(&id) else { return };
        super::player::publish_frame(session, frame.frame, media_us);
    });
}

/// (stage 18) Session `session`'s KompozVideoRenderer disabled: its frames' layer taken off the native window.
extern "system" fn native_renderer_off(_: *mut JNIEnv, _: JObject, session: jlong) {
    guard("KompozVideoDecoder.nativeRendererOff", (), || super::player::renderer_off(session));
}

/// The decoder let go (its thread joined; no call on the handle follows).
extern "system" fn native_release(_: *mut JNIEnv, _: JObject, handle: jlong) {
    guard("KompozVideoDecoder.nativeRelease", (), || {
        if handle != 0 {
            // SAFETY: the Box nativeOpen made, given back once (KompozVideoDecoder.release).
            drop(unsafe { Box::from_raw(handle as *mut Handle) });
        }
    });
}

/// KompozVideoDecoder's natives registered (`:kompoz-media-exoplayer`'s class, found as KompozMediaPlayer is), whether
/// it is in the app.
pub(super) fn load(env: &super::jni::Env<'_>) -> bool {
    let class: Option<Local<'_>> = env.find_class(c"dev/kompozr/media/exoplayer/KompozVideoDecoder");
    class.is_some_and(|c| env.register_natives(&c, &natives()))
}
