//! Android's output: an AAudio stream (the NDK's; Android 8 and later, KompozR's Android 10), float samples at the
//! output's rate (AAudio converts to the device's), one or two channels, shared, its data callback pulling from the
//! render on AAudio's thread (which never waits: it gives silence when it has nothing). Its usage and content type are
//! the attributes' (AAudio's values are Android's); its performance mode the output's. A device that goes
//! (headphones unplugged, a route changed) is told as the output lost: its user opens another.
//!
//! (stage 21) A chosen device ([`OutputConfig::device`]: its id) is the stream's (`setDeviceId`); the samples are
//! the stream's encoding where AAudio takes it ([`OutputConfig::encoding`]: 16 bits; 24 packed and 32 from Android
//! 12; else floats), the render's floats written as them; an exclusive output asks for AAudio's exclusive sharing
//! (MMAP, where the device has it: else shared). The device's mixer at the stream's rate, bit-perfect to a USB
//! device, is Android 14's preferred mixer attributes (set as the output opens where the preference left the rate to
//! the stream: [`super::android`]).
//!
//! Why AAudio rather than `android.media.AudioTrack` through JNI: the same output (AAudio's legacy path is an
//! AudioTrack inside), reached from Rust with no Kotlin class, no Gradle module and no JNI thread attached to a
//! real-time callback; its low-latency path (MMAP) where the device has one.
//!
//! An FFI module: what AAudio passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::{OutputConfig, OutputDevice, OutputFormat, Render};
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
struct AAudioStream {
    _private: [u8; 0],
}
#[repr(C)]
struct AAudioStreamBuilder {
    _private: [u8; 0],
}

type DataCallback = unsafe extern "C" fn(*mut AAudioStream, *mut c_void, *mut c_void, i32) -> i32;
type ErrorCallback = unsafe extern "C" fn(*mut AAudioStream, *mut c_void, i32);

#[link(name = "aaudio")]
unsafe extern "C" {
    fn AAudio_createStreamBuilder(builder: *mut *mut AAudioStreamBuilder) -> i32;
    fn AAudioStreamBuilder_setSampleRate(b: *mut AAudioStreamBuilder, rate: i32);
    fn AAudioStreamBuilder_setChannelCount(b: *mut AAudioStreamBuilder, channels: i32);
    fn AAudioStreamBuilder_setFormat(b: *mut AAudioStreamBuilder, format: i32);
    fn AAudioStreamBuilder_setPerformanceMode(b: *mut AAudioStreamBuilder, mode: i32);
    fn AAudioStreamBuilder_setSharingMode(b: *mut AAudioStreamBuilder, mode: i32);
    fn AAudioStreamBuilder_setDeviceId(b: *mut AAudioStreamBuilder, id: i32);
    fn AAudioStreamBuilder_setUsage(b: *mut AAudioStreamBuilder, usage: i32);
    fn AAudioStreamBuilder_setContentType(b: *mut AAudioStreamBuilder, content: i32);
    fn AAudioStreamBuilder_setDataCallback(b: *mut AAudioStreamBuilder, f: DataCallback, user: *mut c_void);
    fn AAudioStreamBuilder_setErrorCallback(b: *mut AAudioStreamBuilder, f: ErrorCallback, user: *mut c_void);
    fn AAudioStreamBuilder_openStream(b: *mut AAudioStreamBuilder, stream: *mut *mut AAudioStream) -> i32;
    fn AAudioStreamBuilder_delete(b: *mut AAudioStreamBuilder) -> i32;
    fn AAudioStream_close(s: *mut AAudioStream) -> i32;
    fn AAudioStream_requestStart(s: *mut AAudioStream) -> i32;
    fn AAudioStream_requestPause(s: *mut AAudioStream) -> i32;
    fn AAudioStream_requestFlush(s: *mut AAudioStream) -> i32;
    fn AAudioStream_requestStop(s: *mut AAudioStream) -> i32;
    fn AAudioStream_getSampleRate(s: *mut AAudioStream) -> i32;
    fn AAudioStream_getChannelCount(s: *mut AAudioStream) -> i32;
    fn AAudioStream_getBufferSizeInFrames(s: *mut AAudioStream) -> i32;
    fn AAudioStream_getFormat(s: *mut AAudioStream) -> i32;
    fn AAudioStream_getSharingMode(s: *mut AAudioStream) -> i32;
    fn AAudioStream_getDeviceId(s: *mut AAudioStream) -> i32;
    fn AAudio_convertResultToText(result: i32) -> *const std::ffi::c_char;
}

const AAUDIO_OK: i32 = 0;
const AAUDIO_FORMAT_PCM_I16: i32 = 1;
const AAUDIO_FORMAT_PCM_FLOAT: i32 = 2;
const AAUDIO_FORMAT_PCM_I24_PACKED: i32 = 3;
const AAUDIO_FORMAT_PCM_I32: i32 = 4;
const AAUDIO_SHARING_MODE_EXCLUSIVE: i32 = 0;
const AAUDIO_SHARING_MODE_SHARED: i32 = 1;
const AAUDIO_PERFORMANCE_MODE_NONE: i32 = 10;
const AAUDIO_PERFORMANCE_MODE_POWER_SAVING: i32 = 11;
const AAUDIO_PERFORMANCE_MODE_LOW_LATENCY: i32 = 12;
const AAUDIO_CALLBACK_RESULT_CONTINUE: i32 = 0;

/// What the stream's callbacks reach.
struct Callback {
    /// Reached by the data callback alone (one at a time, AAudio's thread).
    render: UnsafeCell<Render>,
    channels: usize,
    /// The stream's samples (`AudioFormat.ENCODING_*`), and the floats rendered before they are written as them
    /// (reached by the data callback alone).
    encoding: std::sync::atomic::AtomicI32,
    scratch: UnsafeCell<Vec<f32>>,
    /// The stream's buffer, in µs: how long a frame given takes to be heard.
    latency_us: std::sync::atomic::AtomicI64,
    lost: AtomicBool,
}

unsafe extern "C" fn data(_: *mut AAudioStream, user: *mut c_void, audio: *mut c_void, frames: i32) -> i32 {
    // SAFETY: `user` is the output's `Callback`, alive until the stream is closed; its render reached here alone;
    // `audio` holds `frames` frames of the stream's channels of floats for this call.
    unsafe {
        let callback = &*(user as *const Callback);
        let samples = frames.max(0) as usize * callback.channels;
        let latency = callback.latency_us.load(Ordering::Relaxed);
        let encoding = callback.encoding.load(Ordering::Relaxed);
        if encoding == crate::AudioFormat::ENCODING_PCM_FLOAT {
            let out = std::slice::from_raw_parts_mut(audio as *mut f32, samples);
            let _ = (*callback.render.get())(out, latency);
        } else {
            // (integers: rendered as floats, written as the stream's samples; the scratch grows once)
            let scratch = &mut *callback.scratch.get();
            scratch.resize(samples, 0.0);
            let _ = (*callback.render.get())(scratch, latency);
            let bytes = crate::AudioFormat::bytes_per_sample(encoding).unwrap_or(4) as usize;
            let out = std::slice::from_raw_parts_mut(audio as *mut u8, samples * bytes);
            crate::format::encode_samples(scratch, encoding, out);
        }
    }
    AAUDIO_CALLBACK_RESULT_CONTINUE
}

unsafe extern "C" fn error(_: *mut AAudioStream, user: *mut c_void, _error: i32) {
    // SAFETY: as `data`'s; only the atomic flag is touched.
    let callback = unsafe { &*(user as *const Callback) };
    callback.lost.store(true, Ordering::Relaxed);
}

/// AAudio's text for a result.
fn text(result: i32) -> String {
    // SAFETY: AAudio returns a static string (or null).
    let p = unsafe { AAudio_convertResultToText(result) };
    if p.is_null() {
        return format!("AAudio error {result}");
    }
    // SAFETY: not null: a valid C string.
    unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

struct AAudioDevice {
    stream: *mut AAudioStream,
    callback: *mut Callback,
    format: OutputFormat,
    running: bool,
}

// SAFETY: AAudio's stream calls are safe from any thread (the output's user serializes them); the callback is
// reached by AAudio's threads as its comments say.
unsafe impl Send for AAudioDevice {}

pub(super) fn open(config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
    let channels = config.channels.clamp(1, 2);
    let callback = Box::into_raw(Box::new(Callback {
        render: UnsafeCell::new(render),
        channels,
        encoding: std::sync::atomic::AtomicI32::new(crate::AudioFormat::ENCODING_PCM_FLOAT),
        scratch: UnsafeCell::new(Vec::new()),
        latency_us: std::sync::atomic::AtomicI64::new(0),
        lost: AtomicBool::new(false),
    }));
    let mode = match config.performance_mode {
        crate::AudioTrack::PERFORMANCE_MODE_LOW_LATENCY => AAUDIO_PERFORMANCE_MODE_LOW_LATENCY,
        crate::AudioTrack::PERFORMANCE_MODE_POWER_SAVING => AAUDIO_PERFORMANCE_MODE_POWER_SAVING,
        _ => AAUDIO_PERFORMANCE_MODE_NONE,
    };
    let device_id = config.device.as_deref().and_then(|d| d.parse::<i32>().ok()).unwrap_or(0);
    // (stage 21) the device's mixer at the stream's rate (Android 14), where its preference leaves it to the stream
    let mixer = (config.device_rate.is_some() || config.bit_perfect)
        && super::android::apply_mixer(device_id, config.sample_rate, config.encoding, channels, config.bit_perfect);
    // (the stream's samples as AAudio has them, floats where it hasn't)
    let wanted = match config.encoding {
        crate::AudioFormat::ENCODING_PCM_16BIT => AAUDIO_FORMAT_PCM_I16,
        crate::AudioFormat::ENCODING_PCM_24BIT_PACKED => AAUDIO_FORMAT_PCM_I24_PACKED,
        crate::AudioFormat::ENCODING_PCM_32BIT => AAUDIO_FORMAT_PCM_I32,
        _ => AAUDIO_FORMAT_PCM_FLOAT,
    };
    let sharing = if config.exclusive { AAUDIO_SHARING_MODE_EXCLUSIVE } else { AAUDIO_SHARING_MODE_SHARED };
    let mut stream = std::ptr::null_mut();
    let mut result = AAUDIO_OK;
    for format in [wanted, AAUDIO_FORMAT_PCM_FLOAT] {
        // SAFETY: the builder's calls, as below.
        result = unsafe { open_stream(config, channels, mode, format, sharing, device_id, callback, &mut stream) };
        if result == AAUDIO_OK || format == AAUDIO_FORMAT_PCM_FLOAT {
            break;
        }
    }
    // SAFETY: the stream opened (or none, the callbacks' user freed); its getters on the open stream.
    unsafe {
        if result != AAUDIO_OK || stream.is_null() {
            drop(Box::from_raw(callback));
            return Err(format!("AAudio: {}", text(result)));
        }
        let encoding = match AAudioStream_getFormat(stream) {
            AAUDIO_FORMAT_PCM_I16 => crate::AudioFormat::ENCODING_PCM_16BIT,
            AAUDIO_FORMAT_PCM_I24_PACKED => crate::AudioFormat::ENCODING_PCM_24BIT_PACKED,
            AAUDIO_FORMAT_PCM_I32 => crate::AudioFormat::ENCODING_PCM_32BIT,
            _ => crate::AudioFormat::ENCODING_PCM_FLOAT,
        };
        (*callback).encoding.store(encoding, Ordering::Relaxed);
        let rate = AAudioStream_getSampleRate(stream).max(1);
        let opened = AAudioStream_getChannelCount(stream).clamp(1, 2) as usize;
        let buffer = i64::from(AAudioStream_getBufferSizeInFrames(stream).max(0));
        (*callback).latency_us.store(buffer * 1_000_000 / i64::from(rate), Ordering::Relaxed);
        if opened != channels {
            AAudioStream_close(stream);
            drop(Box::from_raw(callback));
            return Err(format!("AAudio opened {opened} channels for {channels}"));
        }
        let mut format = OutputFormat::new(config.sample_rate, channels);
        format.encoding = encoding;
        format.exclusive = AAudioStream_getSharingMode(stream) == AAUDIO_SHARING_MODE_EXCLUSIVE;
        format.device = config.device.as_ref().map(|_| AAudioStream_getDeviceId(stream).to_string());
        // (Android's mixer at the stream's rate where the preference was taken; else its own, unknown here)
        format.device_rate = if mixer { config.sample_rate } else { 0 };
        format.bit_perfect = mixer && config.bit_perfect;
        Ok(Box::new(AAudioDevice { stream, callback, format, running: false }))
    }
}

/// An AAudio stream opened for `config` in `format` and `sharing` on the device `device_id` (0: AAudio's choice).
///
/// # Safety
///
/// `callback` is the output's callbacks' user, alive until the stream is closed.
#[allow(clippy::too_many_arguments)]
unsafe fn open_stream(
    config: &OutputConfig,
    channels: usize,
    mode: i32,
    format: i32,
    sharing: i32,
    device_id: i32,
    callback: *mut Callback,
    stream: &mut *mut AAudioStream,
) -> i32 {
    // SAFETY: a builder made, set, used and deleted here; the callbacks' user pointer outlives the stream (the
    // caller's).
    unsafe {
        let mut builder = std::ptr::null_mut();
        let result = AAudio_createStreamBuilder(&mut builder);
        if result != AAUDIO_OK {
            return result;
        }
        AAudioStreamBuilder_setSampleRate(builder, config.sample_rate as i32);
        AAudioStreamBuilder_setChannelCount(builder, channels as i32);
        AAudioStreamBuilder_setFormat(builder, format);
        AAudioStreamBuilder_setSharingMode(builder, sharing);
        if device_id > 0 {
            AAudioStreamBuilder_setDeviceId(builder, device_id);
        }
        AAudioStreamBuilder_setPerformanceMode(builder, mode);
        if config.usage > 0 {
            AAudioStreamBuilder_setUsage(builder, config.usage);
        }
        if config.content_type > 0 {
            AAudioStreamBuilder_setContentType(builder, config.content_type);
        }
        AAudioStreamBuilder_setDataCallback(builder, data, callback.cast());
        AAudioStreamBuilder_setErrorCallback(builder, error, callback.cast());
        let result = AAudioStreamBuilder_openStream(builder, stream);
        AAudioStreamBuilder_delete(builder);
        result
    }
}

impl OutputDevice for AAudioDevice {
    fn set_running(&mut self, running: bool) {
        if running == self.running {
            return;
        }
        self.running = running;
        // SAFETY: the open stream.
        unsafe {
            if running {
                AAudioStream_requestStart(self.stream);
            } else {
                AAudioStream_requestPause(self.stream);
            }
        }
    }

    fn latency_us(&self) -> i64 {
        // SAFETY: the callback lives while the output does; an atomic.
        unsafe { &*self.callback }.latency_us.load(Ordering::Relaxed)
    }

    fn format(&self) -> OutputFormat {
        self.format.clone()
    }

    fn flush(&mut self) {
        // (a paused stream's: what it holds and hasn't played)
        if !self.running {
            // SAFETY: the open stream.
            unsafe { AAudioStream_requestFlush(self.stream) };
        }
    }

    fn lost(&self) -> bool {
        // SAFETY: as `latency_us`'s.
        unsafe { &*self.callback }.lost.load(Ordering::Relaxed)
    }
}

impl Drop for AAudioDevice {
    fn drop(&mut self) {
        // SAFETY: the stream stopped and closed (closing waits for a callback in progress) before the callbacks' user
        // is freed.
        unsafe {
            AAudioStream_requestStop(self.stream);
            AAudioStream_close(self.stream);
            drop(Box::from_raw(self.callback));
        }
    }
}
