//! (stage 18) KompozR's own sound decoders (Opus, Vorbis, FLAC, MPEG audio: kompoz-media-engine's
//! [`SoundDecoder`]) in ExoPlayer, the natives of `:kompoz-media-exoplayer`'s KompozAudioDecoder — the decoder of
//! KompozAudioRenderer, a Media3 DecoderAudioRenderer the renderers' factory adds as the extension renderer mode says
//! (OFF: none; ON: after MediaCodec's, chosen where the device has no decoder of the track — MPEG Layer II, Opus or
//! FLAC on a device without them, Vorbis in a container MediaCodec's isn't given —; PREFER: before it).
//!
//! The decoder is Media3's SimpleDecoder: one sample in, its samples out (32-bit float, WAVE channel order: Media3's
//! own), on the decoder's thread. Opus's pre-skip at the stream's start and its pre-roll after a seek are dropped
//! there (as Media3's libopus extension does); a sample the decoder refuses is passed over, logged (the stream given
//! up after many in a row).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::jni::{JNIEnv, JObject, Local, jboolean, jint, jlong, native};
use super::{log_error, log_line};
use kompoz_media_engine::software_video::sound::{SoundCodec, SoundDecoder, decoder_config, decodes_sound_mime};
use kompoz_platform_sys::android::{env, guard};
use std::ffi::c_void;
use std::sync::Mutex;

/// One KompozAudioDecoder's native half: its decoder and the samples of the packet just decoded.
struct Handle {
    state: Mutex<State>,
}

struct State {
    decoder: SoundDecoder,
    out: Vec<f32>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The decoder a handle is.
///
/// # Safety
/// `handle` must be one `nativeOpen` returned and `nativeRelease` hasn't been given yet (KompozAudioDecoder keeps
/// to it: its natives are called from SimpleDecoder's thread, `nativeRelease` after that thread is joined).
unsafe fn native_of<'a>(handle: jlong) -> Option<&'a Handle> {
    // SAFETY: (the caller's) a live Box<Handle>'s pointer.
    (handle != 0).then(|| unsafe { &*(handle as *const Handle) })
}

/// KompozAudioDecoder's natives (KompozAudioDecoder.kt's `external fun`s), by name and JNI signature.
pub(super) fn natives() -> Vec<super::jni::JNINativeMethod> {
    vec![
        native(c"nativeDecodes", c"([B)Z", native_decodes as *mut c_void),
        native(c"nativeOpen", c"([B[B[BII)J", native_open as *mut c_void),
        native(c"nativeRate", c"(J)I", native_rate as *mut c_void),
        native(c"nativeChannels", c"(J)I", native_channels as *mut c_void),
        native(c"nativeDecode", c"(JLjava/nio/ByteBuffer;II)I", native_decode as *mut c_void),
        native(c"nativeTake", c"(JLjava/nio/ByteBuffer;II)V", native_take as *mut c_void),
        native(c"nativeReset", c"(J)V", native_reset as *mut c_void),
        native(c"nativeRelease", c"(J)V", native_release as *mut c_void),
    ]
}

/// Whether KompozR decodes sound of a MIME type (Media3's sample MIME type: `audio/opus`, `audio/mpeg-L2`…; not
/// PCM, which is no decoder's).
extern "system" fn native_decodes(raw: *mut JNIEnv, _: JObject, mime: JObject) -> jboolean {
    guard("KompozAudioDecoder.nativeDecodes", 0, || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let ours = env.utf8(mime).is_some_and(|m| {
            decodes_sound_mime(&m) && !matches!(SoundCodec::of_mime(&m), Some(SoundCodec::Pcm(_)) | None)
        });
        jboolean::from(ours)
    })
}

/// A decoder of `mime`, made with Media3's `Format.initializationData`'s first two (`first`, `second`: null when
/// there are none) and the format's rate and channels (-1: unknown). 0 if it can't be made.
extern "system" fn native_open(
    raw: *mut JNIEnv,
    _: JObject,
    mime: JObject,
    first: JObject,
    second: JObject,
    rate: jint,
    channels: jint,
) -> jlong {
    guard("KompozAudioDecoder.nativeOpen", 0, || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let Some(mime) = env.utf8(mime) else { return 0 };
        let Some(codec) = SoundCodec::of_mime(&mime).filter(|c| c.decodes()) else { return 0 };
        let (first, second) = (env.bytes(first), env.bytes(second));
        let blobs: Vec<&[u8]> = [first.as_deref(), second.as_deref()].into_iter().flatten().collect();
        let (rate, channels) = (rate.max(0) as u32, channels.max(0) as usize);
        let Some(config) = decoder_config(codec, &blobs, rate, channels) else {
            log_error(&format!("kompoz: KompozR's sound decoder for ExoPlayer: no configuration of {mime}"));
            return 0;
        };
        match SoundDecoder::new(codec, &config, rate, channels) {
            Ok(decoder) => {
                log_line(&format!("kompoz: media player: KompozR's {mime} decoder (ExoPlayer)"));
                Box::into_raw(Box::new(Handle { state: Mutex::new(State { decoder, out: Vec::new() }) })) as jlong
            }
            Err(why) => {
                log_error(&format!("kompoz: KompozR's sound decoder for ExoPlayer: {why}"));
                0
            }
        }
    })
}

/// The decoder's samples a second now (MPEG audio: its last frame's; 0 before it).
extern "system" fn native_rate(_: *mut JNIEnv, _: JObject, handle: jlong) -> jint {
    guard("KompozAudioDecoder.nativeRate", 0, || {
        // SAFETY: a handle of a decoder not released.
        unsafe { native_of(handle) }.map_or(0, |n| lock(&n.state).decoder.sample_rate() as jint)
    })
}

/// The decoder's channels now.
extern "system" fn native_channels(_: *mut JNIEnv, _: JObject, handle: jlong) -> jint {
    guard("KompozAudioDecoder.nativeChannels", 0, || {
        // SAFETY: a handle of a decoder not released.
        unsafe { native_of(handle) }.map_or(0, |n| lock(&n.state).decoder.channels() as jint)
    })
}

/// The sample of `size` bytes at `offset` in `data` (a direct buffer) decoded: its sample frames (kept for
/// `nativeTake`), -1 when the decoder refused it.
extern "system" fn native_decode(
    raw: *mut JNIEnv,
    _: JObject,
    handle: jlong,
    data: JObject,
    offset: jint,
    size: jint,
) -> jint {
    guard("KompozAudioDecoder.nativeDecode", -1, || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        // SAFETY: a handle of a decoder not released (SimpleDecoder's thread).
        let Some(native) = (unsafe { native_of(handle) }) else { return -1 };
        let bytes = env.direct_buffer(data).unwrap_or(&[]);
        let start = (offset.max(0) as usize).min(bytes.len());
        let packet = &bytes[start..(start + size.max(0) as usize).min(bytes.len())];
        let mut s = lock(&native.state);
        let s = &mut *s;
        s.out.clear();
        match s.decoder.decode(packet, &mut s.out) {
            Ok(frames) => frames.min(i32::MAX as usize) as jint,
            Err(why) => {
                log_error(&format!("kompoz: KompozR's sound decoder (ExoPlayer): {why}"));
                s.out.clear();
                -1
            }
        }
    })
}

/// The samples of the packet just decoded from sample frame `skip` on, `frames` of them, written into `into` (a
/// direct buffer of at least that many floats).
extern "system" fn native_take(raw: *mut JNIEnv, _: JObject, handle: jlong, into: JObject, skip: jint, frames: jint) {
    guard("KompozAudioDecoder.nativeTake", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        // SAFETY: as in native_decode.
        let Some(native) = (unsafe { native_of(handle) }) else { return };
        let s = lock(&native.state);
        let channels = s.decoder.channels().max(1);
        let from = (skip.max(0) as usize * channels).min(s.out.len());
        let to = (from + frames.max(0) as usize * channels).min(s.out.len());
        let samples = &s.out[from..to];
        // SAFETY: the output buffer's memory, which the Java side doesn't touch during this call (SimpleDecoder's
        // thread waits for it); its size and alignment checked.
        if let Some(target) = unsafe { env.direct_buffer_mut::<f32>(into, samples.len()) } {
            target.copy_from_slice(samples);
        }
    });
}

/// A flush: everything between packets forgotten.
extern "system" fn native_reset(_: *mut JNIEnv, _: JObject, handle: jlong) {
    guard("KompozAudioDecoder.nativeReset", (), || {
        // SAFETY: as in native_decode.
        let Some(native) = (unsafe { native_of(handle) }) else { return };
        let mut s = lock(&native.state);
        s.decoder.reset();
        s.out.clear();
    });
}

/// The decoder let go (SimpleDecoder's thread joined; no call on the handle follows).
extern "system" fn native_release(_: *mut JNIEnv, _: JObject, handle: jlong) {
    guard("KompozAudioDecoder.nativeRelease", (), || {
        if handle != 0 {
            // SAFETY: the Box nativeOpen made, given back once (KompozAudioDecoder.release).
            drop(unsafe { Box::from_raw(handle as *mut Handle) });
        }
    });
}

/// KompozAudioDecoder's natives registered (`:kompoz-media-exoplayer`'s class, found as KompozMediaPlayer is), whether
/// it is in the app.
pub(super) fn load(env: &super::jni::Env<'_>) -> bool {
    let class: Option<Local<'_>> = env.find_class(c"dev/kompozr/media/exoplayer/KompozAudioDecoder");
    class.is_some_and(|c| env.register_natives(&c, &natives()))
}
