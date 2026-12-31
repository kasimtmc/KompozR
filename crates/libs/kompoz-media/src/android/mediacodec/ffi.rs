//! The NDK's media functions the MediaCodec engine calls (our own declarations, as `ndk`'s: libmediandk's
//! AMediaExtractor, AMediaCodec, AMediaFormat, AImageReader and AImage; libaaudio's AAudio; libandroid's
//! ANativeWindow and assets), all there at API 29 (the app's minSdk), and owning wrappers that free what they hold.
//!
//! An FFI module: its `unsafe` is here, each block saying why it holds.

#![allow(unsafe_code, non_camel_case_types, dead_code)]

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_void};

#[repr(C)]
pub struct AMediaExtractor {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AMediaCodec {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AMediaMuxer {
    _private: [u8; 0],
}
#[repr(C)]
pub struct AMediaFormat {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AImageReader {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AImage {
    _p: [u8; 0],
}
#[repr(C)]
pub struct ANativeWindow {
    _p: [u8; 0],
}
/// (c_void, as media_player.rs declares the same functions)
pub type AHardwareBuffer = c_void;
#[repr(C)]
pub struct AAudioStream {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AAudioStreamBuilder {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AMediaDataSource {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AAssetManager {
    _p: [u8; 0],
}
#[repr(C)]
pub struct AAsset {
    _p: [u8; 0],
}

pub type media_status_t = c_int;
pub const AMEDIA_OK: media_status_t = 0;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AMediaCodecBufferInfo {
    pub offset: i32,
    pub size: i32,
    pub presentation_time_us: i64,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct AImageCropRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub const AMEDIACODEC_INFO_TRY_AGAIN_LATER: isize = -1;
pub const AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED: isize = -2;
/// A dequeue's result from here down is an error (media_status_t's), not a "nothing now".
pub const AMEDIA_ERROR_BASE: isize = -10000;
pub const AMEDIACODEC_INFO_OUTPUT_BUFFERS_CHANGED: isize = -3;
pub const AMEDIACODEC_BUFFER_FLAG_KEY_FRAME: u32 = 1;
pub const AMEDIACODEC_BUFFER_FLAG_CODEC_CONFIG: u32 = 2;
pub const AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM: u32 = 4;

pub const AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC: c_int = 0;
pub const AMEDIAEXTRACTOR_SEEK_CLOSEST_SYNC: c_int = 2;
pub const AMEDIAEXTRACTOR_SAMPLE_FLAG_SYNC: u32 = 1;
pub const AMEDIAEXTRACTOR_SAMPLE_FLAG_ENCRYPTED: u32 = 2;

pub const AIMAGE_FORMAT_PRIVATE: i32 = 0x22;
pub const AIMAGE_FORMAT_YUV_420_888: i32 = 0x23;
pub const AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN: u64 = 3;
pub const AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE: u64 = 1 << 8;

pub const AAUDIO_OK: i32 = 0;
pub const AAUDIO_FORMAT_PCM_FLOAT: i32 = 2;
pub const AAUDIO_PERFORMANCE_MODE_POWER_SAVING: i32 = 11;
pub const AAUDIO_USAGE_MEDIA: i32 = 1;
pub const AAUDIO_CONTENT_TYPE_MOVIE: i32 = 3;
pub const AAUDIO_CALLBACK_RESULT_CONTINUE: i32 = 0;
pub const AAUDIO_SHARING_MODE_SHARED: i32 = 1;
pub const AAUDIO_STREAM_STATE_PAUSING: i32 = 5;
pub const AAUDIO_STREAM_STATE_PAUSED: i32 = 6;

pub const CLOCK_MONOTONIC: c_int = 1;

#[repr(C)]
pub struct AImageReader_ImageListener {
    pub context: *mut c_void,
    pub on_image_available: Option<unsafe extern "C" fn(context: *mut c_void, reader: *mut AImageReader)>,
}

pub type AAudioDataCallback =
    unsafe extern "C" fn(stream: *mut AAudioStream, user: *mut c_void, data: *mut c_void, frames: i32) -> i32;
pub type AAudioErrorCallback = unsafe extern "C" fn(stream: *mut AAudioStream, user: *mut c_void, error: i32);
pub type ReadAtCallback =
    unsafe extern "C" fn(user: *mut c_void, offset: i64, buffer: *mut c_void, size: usize) -> isize;
pub type GetSizeCallback = unsafe extern "C" fn(user: *mut c_void) -> isize;
pub type CloseCallback = unsafe extern "C" fn(user: *mut c_void);

#[link(name = "mediandk")]
unsafe extern "C" {
    pub fn AMediaExtractor_new() -> *mut AMediaExtractor;
    pub fn AMediaExtractor_delete(e: *mut AMediaExtractor) -> media_status_t;
    pub fn AMediaExtractor_setDataSourceFd(
        e: *mut AMediaExtractor,
        fd: c_int,
        offset: i64,
        length: i64,
    ) -> media_status_t;
    pub fn AMediaExtractor_setDataSource(e: *mut AMediaExtractor, location: *const c_char) -> media_status_t;
    pub fn AMediaExtractor_setDataSourceCustom(e: *mut AMediaExtractor, src: *mut AMediaDataSource) -> media_status_t;
    pub fn AMediaExtractor_getTrackCount(e: *mut AMediaExtractor) -> usize;
    pub fn AMediaExtractor_getTrackFormat(e: *mut AMediaExtractor, index: usize) -> *mut AMediaFormat;
    pub fn AMediaExtractor_getFileFormat(e: *mut AMediaExtractor) -> *mut AMediaFormat;
    pub fn AMediaExtractor_selectTrack(e: *mut AMediaExtractor, index: usize) -> media_status_t;
    pub fn AMediaExtractor_unselectTrack(e: *mut AMediaExtractor, index: usize) -> media_status_t;
    pub fn AMediaExtractor_readSampleData(e: *mut AMediaExtractor, buffer: *mut u8, capacity: usize) -> isize;
    pub fn AMediaExtractor_getSampleFlags(e: *mut AMediaExtractor) -> u32;
    pub fn AMediaExtractor_getSampleTrackIndex(e: *mut AMediaExtractor) -> c_int;
    pub fn AMediaExtractor_getSampleTime(e: *mut AMediaExtractor) -> i64;
    pub fn AMediaExtractor_getSampleSize(e: *mut AMediaExtractor) -> isize;
    pub fn AMediaExtractor_advance(e: *mut AMediaExtractor) -> bool;
    pub fn AMediaExtractor_seekTo(e: *mut AMediaExtractor, position_us: i64, mode: c_int) -> media_status_t;
    pub fn AMediaExtractor_getCachedDuration(e: *mut AMediaExtractor) -> i64;

    pub fn AMediaDataSource_new() -> *mut AMediaDataSource;
    pub fn AMediaDataSource_delete(s: *mut AMediaDataSource);
    pub fn AMediaDataSource_setUserdata(s: *mut AMediaDataSource, user: *mut c_void);
    pub fn AMediaDataSource_setReadAt(s: *mut AMediaDataSource, f: ReadAtCallback);
    pub fn AMediaDataSource_setGetSize(s: *mut AMediaDataSource, f: GetSizeCallback);
    pub fn AMediaDataSource_setClose(s: *mut AMediaDataSource, f: CloseCallback);

    pub fn AMediaFormat_new() -> *mut AMediaFormat;
    pub fn AMediaFormat_delete(f: *mut AMediaFormat) -> media_status_t;
    pub fn AMediaFormat_getInt32(f: *mut AMediaFormat, name: *const c_char, out: *mut i32) -> bool;
    pub fn AMediaFormat_getInt64(f: *mut AMediaFormat, name: *const c_char, out: *mut i64) -> bool;
    pub fn AMediaFormat_getFloat(f: *mut AMediaFormat, name: *const c_char, out: *mut f32) -> bool;
    pub fn AMediaFormat_getString(f: *mut AMediaFormat, name: *const c_char, out: *mut *const c_char) -> bool;
    pub fn AMediaFormat_getBuffer(
        f: *mut AMediaFormat,
        name: *const c_char,
        data: *mut *mut c_void,
        size: *mut usize,
    ) -> bool;
    pub fn AMediaFormat_setInt32(f: *mut AMediaFormat, name: *const c_char, value: i32);
    pub fn AMediaFormat_setBuffer(f: *mut AMediaFormat, name: *const c_char, data: *const c_void, size: usize);
    pub fn AMediaFormat_setString(f: *mut AMediaFormat, name: *const c_char, value: *const c_char);
    pub fn AMediaFormat_copy(to: *mut AMediaFormat, from: *mut AMediaFormat) -> media_status_t;

    pub fn AMediaCodec_createDecoderByType(mime: *const c_char) -> *mut AMediaCodec;
    pub fn AMediaCodec_createEncoderByType(mime: *const c_char) -> *mut AMediaCodec;
    pub fn AMediaCodec_getInputFormat(c: *mut AMediaCodec) -> *mut AMediaFormat;
    pub fn AMediaCodec_signalEndOfInputStream(c: *mut AMediaCodec) -> media_status_t;
    pub fn AMediaFormat_setInt64(f: *mut AMediaFormat, name: *const c_char, value: i64);
    pub fn AMediaFormat_setFloat(f: *mut AMediaFormat, name: *const c_char, value: f32);
    pub fn AMediaMuxer_new(fd: c_int, format: c_int) -> *mut AMediaMuxer;
    pub fn AMediaMuxer_delete(m: *mut AMediaMuxer) -> media_status_t;
    pub fn AMediaMuxer_setOrientationHint(m: *mut AMediaMuxer, degrees: c_int) -> media_status_t;
    pub fn AMediaMuxer_addTrack(m: *mut AMediaMuxer, format: *const AMediaFormat) -> isize;
    pub fn AMediaMuxer_start(m: *mut AMediaMuxer) -> media_status_t;
    pub fn AMediaMuxer_stop(m: *mut AMediaMuxer) -> media_status_t;
    pub fn AMediaMuxer_writeSampleData(
        m: *mut AMediaMuxer,
        track: usize,
        data: *const u8,
        info: *const AMediaCodecBufferInfo,
    ) -> media_status_t;
    pub fn AMediaCodec_delete(c: *mut AMediaCodec) -> media_status_t;
    pub fn AMediaCodec_configure(
        c: *mut AMediaCodec,
        format: *const AMediaFormat,
        surface: *mut ANativeWindow,
        crypto: *mut c_void,
        flags: u32,
    ) -> media_status_t;
    pub fn AMediaCodec_start(c: *mut AMediaCodec) -> media_status_t;
    pub fn AMediaCodec_stop(c: *mut AMediaCodec) -> media_status_t;
    pub fn AMediaCodec_flush(c: *mut AMediaCodec) -> media_status_t;
    pub fn AMediaCodec_dequeueInputBuffer(c: *mut AMediaCodec, timeout_us: i64) -> isize;
    pub fn AMediaCodec_getInputBuffer(c: *mut AMediaCodec, index: usize, size: *mut usize) -> *mut u8;
    pub fn AMediaCodec_getOutputBuffer(c: *mut AMediaCodec, index: usize, size: *mut usize) -> *mut u8;
    pub fn AMediaCodec_queueInputBuffer(
        c: *mut AMediaCodec,
        index: usize,
        offset: c_long,
        size: usize,
        time_us: u64,
        flags: u32,
    ) -> media_status_t;
    pub fn AMediaCodec_dequeueOutputBuffer(
        c: *mut AMediaCodec,
        info: *mut AMediaCodecBufferInfo,
        timeout_us: i64,
    ) -> isize;
    pub fn AMediaCodec_getOutputFormat(c: *mut AMediaCodec) -> *mut AMediaFormat;
    pub fn AMediaCodec_getBufferFormat(c: *mut AMediaCodec, index: usize) -> *mut AMediaFormat;
    pub fn AMediaCodec_releaseOutputBuffer(c: *mut AMediaCodec, index: usize, render: bool) -> media_status_t;
    pub fn AMediaCodec_setOutputSurface(c: *mut AMediaCodec, surface: *mut ANativeWindow) -> media_status_t;
    pub fn AMediaCodec_getName(c: *mut AMediaCodec, name: *mut *mut c_char) -> media_status_t;
    pub fn AMediaCodec_releaseName(c: *mut AMediaCodec, name: *mut c_char);

    pub fn AImageReader_newWithUsage(
        width: i32,
        height: i32,
        format: i32,
        usage: u64,
        max_images: i32,
        reader: *mut *mut AImageReader,
    ) -> media_status_t;
    pub fn AImageReader_delete(r: *mut AImageReader);
    pub fn AImageReader_getWindow(r: *mut AImageReader, window: *mut *mut ANativeWindow) -> media_status_t;
    pub fn AImageReader_acquireNextImageAsync(
        r: *mut AImageReader,
        image: *mut *mut AImage,
        fence: *mut c_int,
    ) -> media_status_t;
    pub fn AImageReader_acquireNextImage(r: *mut AImageReader, image: *mut *mut AImage) -> media_status_t;
    pub fn AImage_delete(i: *mut AImage);
    pub fn AImage_getHardwareBuffer(i: *const AImage, buffer: *mut *mut AHardwareBuffer) -> media_status_t;
    pub fn AImage_getWidth(i: *const AImage, out: *mut i32) -> media_status_t;
    pub fn AImage_getHeight(i: *const AImage, out: *mut i32) -> media_status_t;
    pub fn AImage_getFormat(i: *const AImage, out: *mut i32) -> media_status_t;
    pub fn AImage_getTimestamp(i: *const AImage, out: *mut i64) -> media_status_t;
    pub fn AImage_getCropRect(i: *const AImage, out: *mut AImageCropRect) -> media_status_t;
    pub fn AImage_getNumberOfPlanes(i: *const AImage, out: *mut i32) -> media_status_t;
    pub fn AImage_getPlanePixelStride(i: *const AImage, plane: c_int, out: *mut i32) -> media_status_t;
    pub fn AImage_getPlaneRowStride(i: *const AImage, plane: c_int, out: *mut i32) -> media_status_t;
    pub fn AImage_getPlaneData(
        i: *const AImage,
        plane: c_int,
        data: *mut *mut u8,
        length: *mut c_int,
    ) -> media_status_t;
}

#[link(name = "aaudio")]
unsafe extern "C" {
    pub fn AAudio_createStreamBuilder(builder: *mut *mut AAudioStreamBuilder) -> i32;
    pub fn AAudioStreamBuilder_setSampleRate(b: *mut AAudioStreamBuilder, rate: i32);
    pub fn AAudioStreamBuilder_setChannelCount(b: *mut AAudioStreamBuilder, channels: i32);
    pub fn AAudioStreamBuilder_setFormat(b: *mut AAudioStreamBuilder, format: i32);
    pub fn AAudioStreamBuilder_setPerformanceMode(b: *mut AAudioStreamBuilder, mode: i32);
    pub fn AAudioStreamBuilder_setSharingMode(b: *mut AAudioStreamBuilder, mode: i32);
    pub fn AAudioStreamBuilder_setDeviceId(b: *mut AAudioStreamBuilder, id: i32);
    pub fn AAudioStreamBuilder_setUsage(b: *mut AAudioStreamBuilder, usage: i32);
    pub fn AAudioStreamBuilder_setContentType(b: *mut AAudioStreamBuilder, content: i32);
    pub fn AAudioStreamBuilder_setDataCallback(b: *mut AAudioStreamBuilder, f: AAudioDataCallback, user: *mut c_void);
    pub fn AAudioStreamBuilder_setErrorCallback(b: *mut AAudioStreamBuilder, f: AAudioErrorCallback, user: *mut c_void);
    pub fn AAudioStreamBuilder_openStream(b: *mut AAudioStreamBuilder, stream: *mut *mut AAudioStream) -> i32;
    pub fn AAudioStreamBuilder_delete(b: *mut AAudioStreamBuilder) -> i32;
    pub fn AAudioStream_close(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_requestStart(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_requestPause(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_requestFlush(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_requestStop(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_getState(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_waitForStateChange(s: *mut AAudioStream, input: i32, next: *mut i32, timeout_ns: i64) -> i32;
    pub fn AAudioStream_getSampleRate(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_getChannelCount(s: *mut AAudioStream) -> i32;
    pub fn AAudioStream_getFramesWritten(s: *mut AAudioStream) -> i64;
    pub fn AAudioStream_getFramesRead(s: *mut AAudioStream) -> i64;
    pub fn AAudioStream_getTimestamp(s: *mut AAudioStream, clock: c_int, frame: *mut i64, time_ns: *mut i64) -> i32;
}

/// The NDK's `AHardwareBuffer_Desc`.
#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct AHardwareBufferDesc {
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub format: u32,
    pub usage: u64,
    pub stride: u32,
    pub rfu0: u32,
    pub rfu1: u64,
}

/// A hardware buffer's size as allocated (an image's may be smaller: a decoder's buffers are aligned).
pub fn hardware_buffer_size(b: *mut AHardwareBuffer) -> (i32, i32) {
    let mut d = AHardwareBufferDesc::default();
    // SAFETY: a live buffer (the caller holds a reference) and a description to fill.
    unsafe { AHardwareBuffer_describe(b, &mut d) };
    (d.width as i32, d.height as i32)
}

#[link(name = "android")]
unsafe extern "C" {
    pub fn ANativeWindow_fromSurface(
        env: *mut super::super::jni::JNIEnv,
        surface: super::super::jni::jobject,
    ) -> *mut ANativeWindow;
    pub fn ANativeWindow_acquire(w: *mut ANativeWindow);
    pub fn ANativeWindow_release(w: *mut ANativeWindow);
    pub fn AHardwareBuffer_acquire(b: *mut AHardwareBuffer);
    pub fn AHardwareBuffer_release(b: *mut AHardwareBuffer);
    pub fn AHardwareBuffer_describe(b: *const AHardwareBuffer, desc: *mut AHardwareBufferDesc);
    pub fn AAssetManager_fromJava(
        env: *mut super::super::jni::JNIEnv,
        manager: super::super::jni::jobject,
    ) -> *mut AAssetManager;
    pub fn AAssetManager_open(m: *mut AAssetManager, name: *const c_char, mode: c_int) -> *mut AAsset;
    pub fn AAsset_openFileDescriptor64(a: *mut AAsset, start: *mut i64, length: *mut i64) -> c_int;
    pub fn AAsset_getLength64(a: *mut AAsset) -> i64;
    pub fn AAsset_read(a: *mut AAsset, buf: *mut c_void, count: usize) -> c_int;
    pub fn AAsset_close(a: *mut AAsset);
}

unsafe extern "C" {
    fn close(fd: c_int) -> c_int;
    fn poll(fds: *mut PollFd, n: u64, timeout: c_int) -> c_int;
    fn pread64(fd: c_int, buf: *mut c_void, count: usize, offset: i64) -> isize;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn lseek64(fd: c_int, offset: i64, whence: c_int) -> i64;
    fn dup(fd: c_int) -> c_int;
    fn clock_gettime(clock: c_int, ts: *mut [i64; 2]) -> c_int;
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

/// Closes a descriptor.
pub fn close_fd(fd: i32) {
    if fd >= 0 {
        // SAFETY: a descriptor this engine owns, closed once.
        unsafe { close(fd) };
    }
}

/// Waits (up to `timeout_ms`) for a sync file to signal, then closes it.
pub fn wait_fence(fd: i32, timeout_ms: i32) {
    if fd < 0 {
        return;
    }
    let mut p = PollFd { fd, events: 1, revents: 0 };
    // SAFETY: one valid pollfd; the descriptor ours.
    unsafe { poll(&mut p, 1, timeout_ms) };
    close_fd(fd);
}

/// Opens a file for reading (none if it can't be).
pub fn open_read(path: &str) -> Option<i32> {
    let c = CString::new(path).ok()?;
    // SAFETY: a NUL-ended path; O_RDONLY | O_CLOEXEC.
    let fd = unsafe { open(c.as_ptr(), 0o2000000) };
    (fd >= 0).then_some(fd)
}

/// Opens (made, emptied) a file for writing and reading (none if it can't be).
pub fn open_write(path: &str) -> Option<i32> {
    let c = CString::new(path).ok()?;
    // SAFETY: a NUL-ended path; O_RDWR | O_CREAT | O_TRUNC | O_CLOEXEC, mode 0644.
    let fd = unsafe { open(c.as_ptr(), 0o2 | 0o100 | 0o1000 | 0o2000000, 0o644 as c_int) };
    (fd >= 0).then_some(fd)
}

/// A descriptor's file size (0 if unknown; its offset left at the end, which nothing here reads by).
pub fn fd_size(fd: i32) -> i64 {
    // SAFETY: a valid descriptor; SEEK_END.
    unsafe { lseek64(fd, 0, 2) }.max(0)
}

/// `len` bytes of a descriptor at `offset` (fewer at its end).
pub fn read_at(fd: i32, offset: i64, len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    // SAFETY: a buffer of `len` bytes; pread doesn't move the descriptor's offset.
    let n = unsafe { pread64(fd, buf.as_mut_ptr().cast(), len, offset) };
    buf.truncate(n.max(0) as usize);
    buf
}

/// A duplicate of a descriptor.
pub fn dup_fd(fd: i32) -> i32 {
    // SAFETY: dup of a valid descriptor (or -1 back).
    unsafe { dup(fd) }
}

/// CLOCK_MONOTONIC in nanoseconds.
pub fn monotonic_ns() -> i64 {
    let mut ts = [0i64; 2];
    // SAFETY: a timespec (two longs on 64-bit ABIs; on 32-bit ones bionic's timespec is two 32-bit longs, read
    // below as such).
    unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
    if cfg!(target_pointer_width = "64") {
        ts[0] * 1_000_000_000 + ts[1]
    } else {
        let raw = ts[0];
        let (sec, nsec) = (raw as i32 as i64, (raw >> 32) as i32 as i64);
        sec * 1_000_000_000 + nsec
    }
}

/// An owned AMediaFormat.
pub struct Format(pub *mut AMediaFormat);

// SAFETY: an owned AMediaFormat, used by one thread at a time (an encoder's output format kept by the export's sink).
unsafe impl Send for Format {}

impl Format {
    pub fn int(&self, key: &CStr) -> Option<i32> {
        let mut v = 0;
        // SAFETY: a live format; a NUL-ended key.
        unsafe { AMediaFormat_getInt32(self.0, key.as_ptr(), &mut v) }.then_some(v)
    }
    pub fn long(&self, key: &CStr) -> Option<i64> {
        let mut v = 0;
        // SAFETY: as above.
        unsafe { AMediaFormat_getInt64(self.0, key.as_ptr(), &mut v) }.then_some(v)
    }
    pub fn float(&self, key: &CStr) -> Option<f32> {
        let mut v = 0.0;
        // SAFETY: as above.
        if unsafe { AMediaFormat_getFloat(self.0, key.as_ptr(), &mut v) } {
            return Some(v);
        }
        self.int(key).map(|i| i as f32)
    }
    pub fn string(&self, key: &CStr) -> Option<String> {
        let mut p: *const c_char = std::ptr::null();
        // SAFETY: as above; the string the format's own, copied before the format can change.
        unsafe {
            if !AMediaFormat_getString(self.0, key.as_ptr(), &mut p) || p.is_null() {
                return None;
            }
            Some(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }
    pub fn buffer(&self, key: &CStr) -> Option<Vec<u8>> {
        let (mut data, mut size) = (std::ptr::null_mut(), 0usize);
        // SAFETY: as above; the bytes the format's own, copied.
        unsafe {
            if !AMediaFormat_getBuffer(self.0, key.as_ptr(), &mut data, &mut size) || data.is_null() {
                return None;
            }
            Some(std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec())
        }
    }
    pub fn set_int(&self, key: &CStr, value: i32) {
        // SAFETY: a live format.
        unsafe { AMediaFormat_setInt32(self.0, key.as_ptr(), value) };
    }
    pub fn set_long(&self, key: &CStr, value: i64) {
        // SAFETY: a live format.
        unsafe { AMediaFormat_setInt64(self.0, key.as_ptr(), value) };
    }
    pub fn set_float(&self, key: &CStr, value: f32) {
        // SAFETY: a live format.
        unsafe { AMediaFormat_setFloat(self.0, key.as_ptr(), value) };
    }
    pub fn set_string(&self, key: &CStr, value: &str) {
        if let Ok(v) = CString::new(value) {
            // SAFETY: a live format; the format copies the string.
            unsafe { AMediaFormat_setString(self.0, key.as_ptr(), v.as_ptr()) };
        }
    }
    pub fn set_buffer(&self, key: &CStr, value: &[u8]) {
        // SAFETY: a live format; the format copies the bytes.
        unsafe { AMediaFormat_setBuffer(self.0, key.as_ptr(), value.as_ptr().cast(), value.len()) };
    }
    /// An empty one.
    pub fn new() -> Option<Format> {
        // SAFETY: a new format, ours.
        let f = unsafe { AMediaFormat_new() };
        (!f.is_null()).then_some(Format(f))
    }
    /// A copy of it.
    pub fn duplicate(&self) -> Option<Format> {
        // SAFETY: a new format, filled from a live one.
        unsafe {
            let f = AMediaFormat_new();
            if f.is_null() {
                return None;
            }
            AMediaFormat_copy(f, self.0);
            Some(Format(f))
        }
    }
}

impl Drop for Format {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: owned, deleted once.
            unsafe { AMediaFormat_delete(self.0) };
        }
    }
}

/// An owned AMediaExtractor, and the data source of its own it reads, if any (deleted after it).
pub struct Extractor(pub *mut AMediaExtractor, pub *mut AMediaDataSource);

// SAFETY: the extractor is used by one thread at a time (its player's, or a thumbnail's).
unsafe impl Send for Extractor {}

impl Extractor {
    pub fn new() -> Option<Extractor> {
        // SAFETY: a new extractor.
        let e = unsafe { AMediaExtractor_new() };
        (!e.is_null()).then_some(Extractor(e, std::ptr::null_mut()))
    }
    pub fn track_count(&self) -> usize {
        // SAFETY: a live extractor.
        unsafe { AMediaExtractor_getTrackCount(self.0) }
    }
    pub fn track_format(&self, i: usize) -> Option<Format> {
        // SAFETY: as above; the format the caller's.
        let f = unsafe { AMediaExtractor_getTrackFormat(self.0, i) };
        (!f.is_null()).then_some(Format(f))
    }
    pub fn file_format(&self) -> Option<Format> {
        // SAFETY: as above.
        let f = unsafe { AMediaExtractor_getFileFormat(self.0) };
        (!f.is_null()).then_some(Format(f))
    }
    pub fn select(&self, i: usize) -> bool {
        // SAFETY: as above.
        unsafe { AMediaExtractor_selectTrack(self.0, i) == AMEDIA_OK }
    }
    pub fn seek(&self, us: i64, mode: c_int) {
        // SAFETY: as above.
        unsafe { AMediaExtractor_seekTo(self.0, us, mode) };
    }
    /// The current sample's time, flags and size; none at the end.
    pub fn sample(&self) -> Option<(i64, u32, usize)> {
        // SAFETY: as above.
        unsafe {
            if AMediaExtractor_getSampleTrackIndex(self.0) < 0 {
                return None;
            }
            let size = AMediaExtractor_getSampleSize(self.0);
            Some((AMediaExtractor_getSampleTime(self.0), AMediaExtractor_getSampleFlags(self.0), size.max(0) as usize))
        }
    }
    pub fn read(&self, buf: &mut [u8]) -> isize {
        // SAFETY: a buffer of its length.
        unsafe { AMediaExtractor_readSampleData(self.0, buf.as_mut_ptr(), buf.len()) }
    }
    pub fn advance(&self) -> bool {
        // SAFETY: a live extractor.
        unsafe { AMediaExtractor_advance(self.0) }
    }
    pub fn cached_us(&self) -> i64 {
        // SAFETY: as above.
        unsafe { AMediaExtractor_getCachedDuration(self.0) }
    }
}

impl Drop for Extractor {
    fn drop(&mut self) {
        // SAFETY: owned, deleted once; its data source after it (the extractor no longer reads it).
        unsafe {
            AMediaExtractor_delete(self.0);
            if !self.1.is_null() {
                AMediaDataSource_delete(self.1);
            }
        }
    }
}

/// An owned AMediaMuxer writing an MP4 to a descriptor of its own (stopped if started, deleted, the descriptor
/// closed when dropped).
pub struct Muxer {
    pub muxer: *mut AMediaMuxer,
    fd: i32,
    started: bool,
}

// SAFETY: used by one thread at a time.
unsafe impl Send for Muxer {}

impl Muxer {
    /// An MP4 muxer writing `fd` (taken).
    pub fn mp4(fd: i32) -> Option<Muxer> {
        // SAFETY: an open, writable descriptor; AMEDIAMUXER_OUTPUT_FORMAT_MPEG_4 (0).
        let muxer = unsafe { AMediaMuxer_new(fd, 0) };
        if muxer.is_null() {
            close_fd(fd);
            return None;
        }
        Some(Muxer { muxer, fd, started: false })
    }
    pub fn set_orientation(&self, degrees: i32) {
        // SAFETY: a live muxer, not started.
        unsafe { AMediaMuxer_setOrientationHint(self.muxer, degrees) };
    }
    /// A track of `format` (an encoder's output format), its index.
    pub fn add_track(&self, format: &Format) -> Option<usize> {
        // SAFETY: a live muxer, not started; a live format.
        let i = unsafe { AMediaMuxer_addTrack(self.muxer, format.0) };
        (i >= 0).then_some(i as usize)
    }
    pub fn start(&mut self) -> bool {
        // SAFETY: a live muxer with its tracks.
        self.started = unsafe { AMediaMuxer_start(self.muxer) } == AMEDIA_OK;
        self.started
    }
    pub fn write(&self, track: usize, data: &[u8], info: &AMediaCodecBufferInfo) -> bool {
        let mut at = *info;
        at.offset = 0;
        at.size = data.len() as i32;
        // SAFETY: a started muxer; `data` is `at.size` bytes.
        unsafe { AMediaMuxer_writeSampleData(self.muxer, track, data.as_ptr(), &at) == AMEDIA_OK }
    }
    /// Stops it (the file's index written), whether that went well.
    pub fn stop(&mut self) -> bool {
        if !self.started {
            return false;
        }
        self.started = false;
        // SAFETY: a started muxer, stopped once.
        unsafe { AMediaMuxer_stop(self.muxer) == AMEDIA_OK }
    }
}

impl Drop for Muxer {
    fn drop(&mut self) {
        // SAFETY: owned; stopped if started, deleted once; its descriptor closed after.
        unsafe {
            if self.started {
                AMediaMuxer_stop(self.muxer);
            }
            AMediaMuxer_delete(self.muxer);
        }
        close_fd(self.fd);
    }
}

/// An owned AMediaCodec (stopped if it was started, and deleted when dropped).
pub struct Codec(pub *mut AMediaCodec, std::cell::Cell<bool>);

// SAFETY: used by one thread at a time.
unsafe impl Send for Codec {}

impl Codec {
    /// A decoder of `mime`, none where the device has none (asked first: for a type without a decoder Android 14's
    /// AMediaCodec_createDecoderByType may give a codec with nothing behind it, whose every call crashes).
    pub fn decoder(mime: &str) -> Option<Codec> {
        if !super::has_decoder(mime) {
            return None;
        }
        let m = CString::new(mime).ok()?;
        // SAFETY: a NUL-ended MIME type.
        let c = unsafe { AMediaCodec_createDecoderByType(m.as_ptr()) };
        (!c.is_null()).then(|| Codec(c, std::cell::Cell::new(false)))
    }
    /// An encoder of `mime` (the device asked first, as for decoders).
    pub fn encoder(mime: &str, hdr: bool) -> Option<Codec> {
        if !super::has_encoder(mime, hdr) {
            return None;
        }
        let m = CString::new(mime).ok()?;
        // SAFETY: a NUL-ended MIME type.
        let c = unsafe { AMediaCodec_createEncoderByType(m.as_ptr()) };
        (!c.is_null()).then(|| Codec(c, std::cell::Cell::new(false)))
    }
    /// Configured as an encoder of `format` (input in buffers) and started.
    pub fn start_encoder(&self, format: &Format) -> bool {
        // SAFETY: a live codec and format; CONFIGURE_FLAG_ENCODE.
        let started = unsafe {
            AMediaCodec_configure(self.0, format.0, std::ptr::null_mut(), std::ptr::null_mut(), 1) == AMEDIA_OK
                && AMediaCodec_start(self.0) == AMEDIA_OK
        };
        self.1.set(started);
        started
    }
    /// Configured for `format`, its output into `window` (none: buffers), and started.
    pub fn start(&self, format: &Format, window: *mut ANativeWindow) -> bool {
        // SAFETY: a live codec and format; the window outlives the codec's use of it (its owner keeps it).
        let started = unsafe {
            AMediaCodec_configure(self.0, format.0, window, std::ptr::null_mut(), 0) == AMEDIA_OK
                && AMediaCodec_start(self.0) == AMEDIA_OK
        };
        self.1.set(started);
        started
    }
    pub fn flush(&self) {
        // SAFETY: a live, started codec.
        unsafe { AMediaCodec_flush(self.0) };
    }
    pub fn name(&self) -> String {
        let mut p = std::ptr::null_mut();
        // SAFETY: the name is the codec's until released.
        unsafe {
            if AMediaCodec_getName(self.0, &mut p) != AMEDIA_OK || p.is_null() {
                return String::new();
            }
            let n = CStr::from_ptr(p).to_string_lossy().into_owned();
            AMediaCodec_releaseName(self.0, p);
            n
        }
    }
    /// An input buffer's index and its memory; none if none is free now.
    pub fn input(&mut self, timeout_us: i64) -> Option<(usize, &mut [u8])> {
        // SAFETY: a live codec; the buffer is the codec's until queued (one at a time here).
        unsafe {
            let i = AMediaCodec_dequeueInputBuffer(self.0, timeout_us);
            if i < 0 {
                return None;
            }
            let mut size = 0;
            let p = AMediaCodec_getInputBuffer(self.0, i as usize, &mut size);
            if p.is_null() {
                return None;
            }
            Some((i as usize, std::slice::from_raw_parts_mut(p, size)))
        }
    }
    pub fn queue(&self, index: usize, size: usize, time_us: i64, flags: u32) -> bool {
        // SAFETY: an input buffer dequeued from this codec.
        unsafe { AMediaCodec_queueInputBuffer(self.0, index, 0, size, time_us.max(0) as u64, flags) == AMEDIA_OK }
    }
    pub fn output(&self, timeout_us: i64) -> (isize, AMediaCodecBufferInfo) {
        let mut info = AMediaCodecBufferInfo::default();
        // SAFETY: a live codec.
        let i = unsafe { AMediaCodec_dequeueOutputBuffer(self.0, &mut info, timeout_us) };
        (i, info)
    }
    pub fn output_bytes(&self, index: usize, info: &AMediaCodecBufferInfo) -> &[u8] {
        let mut size = 0;
        // SAFETY: an output buffer of this codec, read before it is released.
        unsafe {
            let p = AMediaCodec_getOutputBuffer(self.0, index, &mut size);
            if p.is_null() || info.offset < 0 || info.size <= 0 {
                return &[];
            }
            let end = (info.offset as usize + info.size as usize).min(size);
            std::slice::from_raw_parts(p.add(info.offset as usize), end.saturating_sub(info.offset as usize))
        }
    }
    pub fn output_format(&self) -> Option<Format> {
        // SAFETY: a live codec; the format ours.
        let f = unsafe { AMediaCodec_getOutputFormat(self.0) };
        (!f.is_null()).then_some(Format(f))
    }
    /// What a started encoder takes (its pictures' stride and slice height).
    pub fn input_format(&self) -> Option<Format> {
        // SAFETY: a live, configured codec; the format ours.
        let f = unsafe { AMediaCodec_getInputFormat(self.0) };
        (!f.is_null()).then_some(Format(f))
    }
    pub fn buffer_format(&self, index: usize) -> Option<Format> {
        // SAFETY: as above.
        let f = unsafe { AMediaCodec_getBufferFormat(self.0, index) };
        (!f.is_null()).then_some(Format(f))
    }
    pub fn release(&self, index: usize, render: bool) {
        // SAFETY: an output buffer of this codec, released once.
        unsafe { AMediaCodec_releaseOutputBuffer(self.0, index, render) };
    }
    pub fn set_surface(&self, window: *mut ANativeWindow) -> bool {
        // SAFETY: a live codec configured with a surface; the window alive while used.
        unsafe { AMediaCodec_setOutputSurface(self.0, window) == AMEDIA_OK }
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        // SAFETY: owned, stopped (a started one) and deleted once.
        unsafe {
            if self.1.get() {
                AMediaCodec_stop(self.0);
            }
            AMediaCodec_delete(self.0);
        }
    }
}

/// An owned AImageReader and its window (the window the reader's: valid while it lives).
pub struct ImageReader {
    pub reader: *mut AImageReader,
    pub window: *mut ANativeWindow,
}

// SAFETY: AImageReader is thread-safe for acquiring; used by its player thread.
unsafe impl Send for ImageReader {}
// SAFETY: the NDK's AImageReader takes its own lock in each call (acquiring an image, an image let go of); its window
// is only read. Shared by the frames of an export's decoder, which the export's renderer lets go of.
unsafe impl Sync for ImageReader {}

impl ImageReader {
    pub fn new(width: i32, height: i32, format: i32, usage: u64, max_images: i32) -> Option<ImageReader> {
        let mut reader = std::ptr::null_mut();
        let mut window = std::ptr::null_mut();
        // SAFETY: out-pointers for a new reader and its window.
        unsafe {
            if AImageReader_newWithUsage(width, height, format, usage, max_images, &mut reader) != AMEDIA_OK
                || reader.is_null()
            {
                return None;
            }
            if AImageReader_getWindow(reader, &mut window) != AMEDIA_OK || window.is_null() {
                AImageReader_delete(reader);
                return None;
            }
        }
        Some(ImageReader { reader, window })
    }
    /// The next image and its acquire fence (-1: none), if one came.
    pub fn next(&self) -> Option<(Image, i32)> {
        let (mut image, mut fence) = (std::ptr::null_mut(), -1);
        // SAFETY: a live reader.
        let status = unsafe { AImageReader_acquireNextImageAsync(self.reader, &mut image, &mut fence) };
        (status == AMEDIA_OK && !image.is_null()).then_some((Image(image), fence))
    }
}

impl Drop for ImageReader {
    fn drop(&mut self) {
        // SAFETY: owned; images acquired from it must have been deleted first (their owners hold the reader's Arc).
        unsafe { AImageReader_delete(self.reader) };
    }
}

/// An owned AImage (deleted, given back to its reader, when dropped).
pub struct Image(pub *mut AImage);

// SAFETY: an AImage may be deleted from any thread.
unsafe impl Send for Image {}

impl Image {
    pub fn timestamp_ns(&self) -> i64 {
        let mut t = 0;
        // SAFETY: a live image.
        unsafe { AImage_getTimestamp(self.0, &mut t) };
        t
    }
    pub fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0, 0);
        // SAFETY: as above.
        unsafe {
            AImage_getWidth(self.0, &mut w);
            AImage_getHeight(self.0, &mut h);
        }
        (w, h)
    }
    pub fn crop(&self) -> (i32, i32, i32, i32) {
        let mut r = AImageCropRect::default();
        // SAFETY: as above.
        unsafe { AImage_getCropRect(self.0, &mut r) };
        (r.left, r.top, r.right, r.bottom)
    }
    pub fn hardware_buffer(&self) -> *mut AHardwareBuffer {
        let mut b = std::ptr::null_mut();
        // SAFETY: as above; the buffer the image's (referenced separately by whoever keeps it).
        unsafe { AImage_getHardwareBuffer(self.0, &mut b) };
        b
    }
    /// Plane `i`: its bytes, row stride and pixel stride.
    pub fn plane(&self, i: i32) -> Option<(&[u8], usize, usize)> {
        let (mut data, mut len, mut row, mut pixel) = (std::ptr::null_mut(), 0, 0, 0);
        // SAFETY: as above; the bytes valid while the image lives (borrowed from it).
        unsafe {
            if AImage_getPlaneData(self.0, i, &mut data, &mut len) != AMEDIA_OK || data.is_null() {
                return None;
            }
            AImage_getPlaneRowStride(self.0, i, &mut row);
            AImage_getPlanePixelStride(self.0, i, &mut pixel);
            Some((std::slice::from_raw_parts(data, len.max(0) as usize), row.max(0) as usize, pixel.max(1) as usize))
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: owned, deleted once.
        unsafe { AImage_delete(self.0) };
    }
}

/// An owned reference to an ANativeWindow.
pub struct Window(pub *mut ANativeWindow);

// SAFETY: ANativeWindow references are thread-safe.
unsafe impl Send for Window {}

impl Window {
    pub fn from_surface(env: &super::super::jni::Env<'_>, surface: super::super::jni::JObject) -> Option<Window> {
        // SAFETY: a live Surface; the window referenced (released when dropped).
        let w = unsafe { ANativeWindow_fromSurface(env.raw(), surface.raw()) };
        (!w.is_null()).then_some(Window(w))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our reference, released once.
        unsafe { ANativeWindow_release(self.0) };
    }
}
