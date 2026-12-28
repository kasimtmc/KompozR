//! Android's output: an AAudio stream (the NDK's; Android 8 and later, KompozR's Android 10), float samples at the
//! output's rate (AAudio converts to the device's), one or two channels, shared, its data callback pulling from the
//! render on AAudio's thread (which never waits: it gives silence when it has nothing). Its usage and content type are
//! the attributes' (AAudio's values are Android's); its performance mode the output's. A device that goes
//! (headphones unplugged, a route changed) is told as the output lost: its user opens another.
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
    fn AAudio_convertResultToText(result: i32) -> *const std::ffi::c_char;
}

const AAUDIO_OK: i32 = 0;
const AAUDIO_FORMAT_PCM_FLOAT: i32 = 2;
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
    /// The stream's buffer, in µs: how long a frame given takes to be heard.
    latency_us: std::sync::atomic::AtomicI64,
    lost: AtomicBool,
}

unsafe extern "C" fn data(_: *mut AAudioStream, user: *mut c_void, audio: *mut c_void, frames: i32) -> i32 {
    // SAFETY: `user` is the output's `Callback`, alive until the stream is closed; its render reached here alone;
    // `audio` holds `frames` frames of the stream's channels of floats for this call.
    unsafe {
        let callback = &*(user as *const Callback);
        let out = std::slice::from_raw_parts_mut(audio as *mut f32, frames.max(0) as usize * callback.channels);
        let _ = (*callback.render.get())(out, callback.latency_us.load(Ordering::Relaxed));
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
        latency_us: std::sync::atomic::AtomicI64::new(0),
        lost: AtomicBool::new(false),
    }));
    let mode = match config.performance_mode {
        crate::AudioTrack::PERFORMANCE_MODE_LOW_LATENCY => AAUDIO_PERFORMANCE_MODE_LOW_LATENCY,
        crate::AudioTrack::PERFORMANCE_MODE_POWER_SAVING => AAUDIO_PERFORMANCE_MODE_POWER_SAVING,
        _ => AAUDIO_PERFORMANCE_MODE_NONE,
    };
    // SAFETY: a builder made, set, used and deleted here; the callbacks' user pointer outlives the stream (freed in
    // `Drop` after it is closed, or below where none opened).
    unsafe {
        let mut builder = std::ptr::null_mut();
        let result = AAudio_createStreamBuilder(&mut builder);
        if result != AAUDIO_OK {
            drop(Box::from_raw(callback));
            return Err(text(result));
        }
        AAudioStreamBuilder_setSampleRate(builder, config.sample_rate as i32);
        AAudioStreamBuilder_setChannelCount(builder, channels as i32);
        AAudioStreamBuilder_setFormat(builder, AAUDIO_FORMAT_PCM_FLOAT);
        AAudioStreamBuilder_setSharingMode(builder, AAUDIO_SHARING_MODE_SHARED);
        AAudioStreamBuilder_setPerformanceMode(builder, mode);
        if config.usage > 0 {
            AAudioStreamBuilder_setUsage(builder, config.usage);
        }
        if config.content_type > 0 {
            AAudioStreamBuilder_setContentType(builder, config.content_type);
        }
        AAudioStreamBuilder_setDataCallback(builder, data, callback.cast());
        AAudioStreamBuilder_setErrorCallback(builder, error, callback.cast());
        let mut stream = std::ptr::null_mut();
        let result = AAudioStreamBuilder_openStream(builder, &mut stream);
        AAudioStreamBuilder_delete(builder);
        if result != AAUDIO_OK || stream.is_null() {
            drop(Box::from_raw(callback));
            return Err(format!("AAudio: {}", text(result)));
        }
        let rate = AAudioStream_getSampleRate(stream).max(1);
        let opened = AAudioStream_getChannelCount(stream).clamp(1, 2) as usize;
        let buffer = i64::from(AAudioStream_getBufferSizeInFrames(stream).max(0));
        (*callback).latency_us.store(buffer * 1_000_000 / i64::from(rate), Ordering::Relaxed);
        if opened != channels {
            AAudioStream_close(stream);
            drop(Box::from_raw(callback));
            return Err(format!("AAudio opened {opened} channels for {channels}"));
        }
        Ok(Box::new(AAudioDevice {
            stream,
            callback,
            format: OutputFormat { sample_rate: config.sample_rate, channels },
            running: false,
        }))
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
        self.format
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
