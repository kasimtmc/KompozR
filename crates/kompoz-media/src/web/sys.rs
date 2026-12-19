//! The page's calls of KompozR's media on the web, as imports of the web glue's module `kompoz` (their JavaScript is
//! media.js beside this file, a part of the page's glue as the library is linked), each wrapped safely as the core's
//! are (kompoz-platform's web/sys.rs): strings and bytes go in as a pointer and a length, come back as the glue's
//! result.

#![allow(unsafe_code)]

use kompoz_web::{take_result, take_string};

// (the core's: an animation frame asked for, the page's storage — kompoz_platform::backend::web's)
pub use kompoz_platform::backend::web::{request_frame, storage_get, storage_set};

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_media_pip_supported(media: u32) -> u32;
        pub(super) fn web_media_pip(media: u32, on: u32);
        pub(super) fn web_media_layer(handle: u32, layer: u32) -> u32;
        pub(super) fn web_media_new(audio_only: u32) -> u32;
        pub(super) fn web_media_source(
            media: u32,
            uri: *const u8,
            uri_length: usize,
            headers: *const u8,
            headers_length: usize,
        );
        pub(super) fn web_media_bytes(media: u32, data: *const u8, length: usize, mime: *const u8, mime_length: usize);
        pub(super) fn web_media_play(media: u32);
        pub(super) fn web_media_pause(media: u32);
        pub(super) fn web_media_seek(media: u32, ms: f64, fast: u32);
        pub(super) fn web_media_set(media: u32, what: u32, value: f64);
        pub(super) fn web_media_select(media: u32, id: *const u8, length: usize);
        pub(super) fn web_media_clear(media: u32, kind: u32);
        pub(super) fn web_media_time(media: u32) -> f64;
        pub(super) fn web_media_displayed(media: u32) -> f64;
        pub(super) fn web_media_frame(media: u32) -> u32;
        pub(super) fn web_media_color(media: u32) -> u32;
        pub(super) fn web_media_info(media: u32, what: u32) -> i32;
        pub(super) fn web_media_fast_seek(media: u32) -> u32;
        pub(super) fn web_media_drop(media: u32);
        pub(super) fn web_media_effects(media: u32, gain_db: f64, bands: *const u8, length: usize);
        pub(super) fn web_media_level(media: u32) -> f64;
        pub(super) fn web_sound_open(rate: u32, channels: u32) -> u32;
        pub(super) fn web_sound_queue(sound: u32, samples: *const f32, frames: u32);
        pub(super) fn web_sound_ahead(sound: u32) -> f64;
        pub(super) fn web_sound_time(sound: u32) -> f64;
        pub(super) fn web_sound_run(sound: u32, running: u32);
        pub(super) fn web_sound_flush(sound: u32);
        pub(super) fn web_sound_latency(sound: u32) -> f64;
        pub(super) fn web_sound_close(sound: u32);
        pub(super) fn web_sound_target() -> f64;
        pub(super) fn web_media_thumbnail(
            id: u32,
            uri: *const u8,
            uri_length: usize,
            ms: f64,
            max_size: u32,
            headers: *const u8,
            headers_length: usize,
        );
        pub(super) fn web_media_thumbnail_bytes(
            id: u32,
            data: *const u8,
            length: usize,
            mime: *const u8,
            mime_length: usize,
            ms: f64,
            max_size: u32,
        );
        pub(super) fn web_media_fetch(id: u32, url: *const u8, length: usize);
        pub(super) fn web_media_job_take(id: u32) -> i32;
        pub(super) fn web_media_probe(
            id: u32,
            url: *const u8,
            length: usize,
            headers: *const u8,
            headers_length: usize,
        );
        pub(super) fn web_media_can_play(mime: *const u8, length: usize) -> u32;
        pub(super) fn web_media_fetch_with(
            id: u32,
            url: *const u8,
            length: usize,
            headers: *const u8,
            headers_length: usize,
        );
        pub(super) fn web_media_detach(media: u32);
        pub(super) fn web_media_audio_only(media: u32);
        pub(super) fn web_media_preload(media: u32, all: u32);
        pub(super) fn web_media_retry(media: u32);
        pub(super) fn web_codecs_supported(id: u32, codec: *const u8, length: usize, width: u32, height: u32);
        pub(super) fn web_codecs_new(codec: *const u8, length: usize, width: u32, height: u32) -> u32;
        pub(super) fn web_codecs_decode(decoder: u32, key: u32, us: f64, data: *const u8, length: usize);
        pub(super) fn web_codecs_flush(decoder: u32);
        pub(super) fn web_codecs_reset(decoder: u32, target: f64);
        pub(super) fn web_codecs_queued(decoder: u32) -> u32;
        pub(super) fn web_codecs_show(decoder: u32, now: f64, seeking: u32) -> f64;
        pub(super) fn web_codecs_info(decoder: u32) -> i32;
        pub(super) fn web_codecs_drop(decoder: u32);
        pub(super) fn web_remote_new(
            kind: u32,
            a: *const u8,
            a_length: usize,
            b: *const u8,
            b_length: usize,
            length: f64,
            force: u32,
            threads: u32,
        ) -> u32;
        pub(super) fn web_remote_state(remote: u32) -> i32;
        pub(super) fn web_remote_seek(remote: u32, us: f64, exact: u32) -> u32;
        pub(super) fn web_remote_key(remote: u32, seek: u32) -> f64;
        pub(super) fn web_remote_show(remote: u32, now: f64, rate: f64, seeking: u32) -> f64;
        pub(super) fn web_remote_info(remote: u32) -> i32;
        pub(super) fn web_remote_planes(remote: u32, what: u32) -> i32;
        pub(super) fn web_remote_feed(remote: u32, data: *const u8, length: usize, end: u32);
        pub(super) fn web_remote_drop(remote: u32);
        pub(super) fn web_remote_sound_new(
            kind: u32,
            a: *const u8,
            a_length: usize,
            b: *const u8,
            b_length: usize,
            length: f64,
            track: f64,
        ) -> u32;
        pub(super) fn web_remote_sound_state(remote: u32) -> i32;
        pub(super) fn web_remote_sound_seek(remote: u32, us: f64);
        pub(super) fn web_remote_sound_next(remote: u32) -> i32;
        pub(super) fn web_remote_thumbnail(
            id: u32,
            kind: u32,
            a: *const u8,
            a_length: usize,
            b: *const u8,
            b_length: usize,
            length: f64,
            us: f64,
            max: u32,
        );
        pub(super) fn web_mse_supported(mime: *const u8, length: usize) -> u32;
        pub(super) fn web_mse_available() -> u32;
        pub(super) fn web_mse_open(id: u32, media: u32);
        pub(super) fn web_mse_add(media: u32, mime: *const u8, length: usize) -> i32;
        pub(super) fn web_mse_change(media: u32, buffer: u32, mime: *const u8, length: usize);
        pub(super) fn web_mse_append(id: u32, media: u32, buffer: u32, data: *const u8, length: usize);
        pub(super) fn web_mse_remove(id: u32, media: u32, buffer: u32, start: f64, end: f64);
        pub(super) fn web_mse_buffered(media: u32, buffer: u32) -> i32;
        pub(super) fn web_mse_duration(media: u32, ms: f64);
        pub(super) fn web_mse_live(media: u32, start: f64, end: f64);
        pub(super) fn web_mse_end(media: u32);
        pub(super) fn web_stream_fetch(
            id: u32,
            url: *const u8,
            url_length: usize,
            headers: *const u8,
            headers_length: usize,
            from: f64,
            to: f64,
            cached: u32,
        );
        pub(super) fn web_media_cached(media: u32, key: *const u8, key_length: usize, mime: *const u8, length: usize);
        pub(super) fn web_media_cached_read(id: u32, key: *const u8, length: usize, whole: u32);
        pub(super) fn web_store_put(id: u32, key: *const u8, key_length: usize, data: *const u8, length: usize);
        pub(super) fn web_store_has(id: u32, key: *const u8, key_length: usize);
        pub(super) fn web_store_delete(id: u32, prefix: *const u8, length: usize);
    }
}

// ---- The media player's elements -------------------------------------------------------------------------------------

/// A `<video>` (an `<audio>` if `audio_only`) of the page's, never in it, for a session: its handle in the glue's
/// table (what the WebGPU device copies its frames from, and its `media` records name); 0 if none could be made.
pub fn media_new(audio_only: bool) -> u32 {
    // SAFETY: a number.
    unsafe { imports::web_media_new(audio_only as u32) }
}

/// The element plays `uri` (fetched first with `headers`, `name\tvalue` lines, when there are any).
pub fn media_source(media: u32, uri: &str, headers: &str) {
    // SAFETY: the import reads each string's bytes at its pointer.
    unsafe { imports::web_media_source(media, uri.as_ptr(), uri.len(), headers.as_ptr(), headers.len()) }
}

/// The element plays these bytes (a blob of `mime`: a file the app holds).
pub fn media_bytes(media: u32, data: &[u8], mime: &str) {
    // SAFETY: the import copies the slice's range and reads the string's bytes.
    unsafe { imports::web_media_bytes(media, data.as_ptr(), data.len(), mime.as_ptr(), mime.len()) }
}

pub fn media_play(media: u32) {
    // SAFETY: a number.
    unsafe { imports::web_media_play(media) }
}

pub fn media_pause(media: u32) {
    // SAFETY: a number.
    unsafe { imports::web_media_pause(media) }
}

/// Seeks to `ms` (`fast`: to the key frame nearest, where the browser has `fastSeek`).
pub fn media_seek(media: u32, ms: f64, fast: bool) {
    // SAFETY: numbers.
    unsafe { imports::web_media_seek(media, ms, fast as u32) }
}

/// The element's audio effects: a gain of `gain_db` and a peaking filter per band (`"hz,dB"`, `;` between), in its
/// WebAudio graph (made when first needed, once the media is ready, unless it may not be: see web.js).
pub fn media_effects(media: u32, gain_db: f64, bands: &str) {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_media_effects(media, gain_db, bands.as_ptr(), bands.len()) }
}

/// The RMS level of the element's sound after its effects, in dBFS; none without a graph.
pub fn media_level(media: u32) -> Option<f32> {
    // SAFETY: a number.
    let level = unsafe { imports::web_media_level(media) };
    (!level.is_nan()).then_some(level as f32)
}

// ---- (stage 18) KompozR's own sound ---------------------------------------------------------------------------------

/// An `AudioContext` of `rate` Hz for `channels` channels' frames: its handle (0: none could be made).
pub fn sound_open(rate: u32, channels: u32) -> u32 {
    // SAFETY: numbers.
    unsafe { imports::web_sound_open(rate, channels) }
}

/// `samples` (interleaved, the context's channels) played after what is scheduled.
pub fn sound_queue(sound: u32, samples: &[f32], channels: usize) {
    let frames = (samples.len() / channels.max(1)) as u32;
    // SAFETY: the import reads `frames × channels` floats at the pointer, before it returns.
    unsafe { imports::web_sound_queue(sound, samples.as_ptr(), frames) }
}

/// The seconds scheduled and not yet played; none while the context doesn't run.
pub fn sound_ahead(sound: u32) -> Option<f64> {
    // SAFETY: a number.
    let ahead = unsafe { imports::web_sound_ahead(sound) };
    (ahead >= 0.0).then_some(ahead)
}

/// The context's time (seconds); none while it doesn't run.
pub fn sound_time(sound: u32) -> Option<f64> {
    // SAFETY: a number.
    let time = unsafe { imports::web_sound_time(sound) };
    (time >= 0.0).then_some(time)
}

/// Resumes or suspends the context.
pub fn sound_run(sound: u32, running: bool) {
    // SAFETY: numbers.
    unsafe { imports::web_sound_run(sound, running as u32) }
}

/// Stops what is scheduled.
pub fn sound_flush(sound: u32) {
    // SAFETY: a number.
    unsafe { imports::web_sound_flush(sound) }
}

/// The context's latency and its output's, in seconds.
pub fn sound_latency(sound: u32) -> f64 {
    // SAFETY: a number.
    unsafe { imports::web_sound_latency(sound) }
}

/// Closes the context.
pub fn sound_close(sound: u32) {
    // SAFETY: a number.
    unsafe { imports::web_sound_close(sound) }
}

/// (stage 18) How far ahead KompozR's sound is to be scheduled (seconds): further while the page is hidden.
pub fn sound_target() -> f64 {
    // SAFETY: an import of no arguments.
    unsafe { imports::web_sound_target() }
}

/// One of the element's settings: 0 the volume, 1 the rate, 2 the loop (0 or 1), 3 the pitch kept (0 or 1), 4 the
/// silences skipped (0 or 1).
pub fn media_set(media: u32, what: u32, value: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_media_set(media, what, value) }
}

/// Plays the track `id` (`t:<i>`, `a:<i>`, `v:<i>` of the element's lists).
pub fn media_select(media: u32, id: &str) {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_media_select(media, id.as_ptr(), id.len()) }
}

/// Back to the element's own choice of a kind's tracks (0 video, 1 audio, 2 text: none shown).
pub fn media_clear(media: u32, kind: u32) {
    // SAFETY: numbers.
    unsafe { imports::web_media_clear(media, kind) }
}

/// The position, in milliseconds.
pub fn media_time(media: u32) -> f64 {
    // SAFETY: a number.
    unsafe { imports::web_media_time(media) }
}

/// The media time of the frame shown last (requestVideoFrameCallback's) since the last seek, in milliseconds;
/// negative when the browser hasn't told one.
pub fn media_displayed(media: u32) -> f64 {
    // SAFETY: a number.
    unsafe { imports::web_media_displayed(media) }
}

/// Whether the element may show another frame since it was last asked (played on, sought, loaded, resized): its
/// picture's size then (width × height, each under 65536); none otherwise, or while it has no frame.
pub fn media_frame(media: u32) -> Option<(i32, i32)> {
    // SAFETY: a number.
    let packed = unsafe { imports::web_media_frame(media) };
    (packed != 0).then_some(((packed >> 16) as i32, (packed & 0xffff) as i32))
}

/// (stage 17 V7) The element's video transfer (WebCodecs' VideoFrame of it: 0 SDR, 2 PQ, 3 HLG).
pub fn media_color(media: u32) -> u32 {
    // SAFETY: a number.
    unsafe { imports::web_media_color(media) }
}

/// Something the element knows, as text: 0 its frames shown and dropped and what is buffered ahead (`total dropped
/// ms`), 1 the range it can seek in (`start end`, ms; empty: none).
pub fn media_info(media: u32, what: u32) -> String {
    // SAFETY: the import holds the text as the result and returns its length.
    take_string(unsafe { imports::web_media_info(media, what) }).unwrap_or_default()
}

/// Whether the browser seeks to key frames (HTMLMediaElement.fastSeek: Firefox's, Safari's).
pub fn media_fast_seek(media: u32) -> bool {
    // SAFETY: a number.
    unsafe { imports::web_media_fast_seek(media) != 0 }
}

/// The element gone: stopped, its source detached (the browser drops the connection and the decoder), its blob URLs
/// revoked, its handle let go of.
pub fn media_drop(media: u32) {
    // SAFETY: a number.
    unsafe { imports::web_media_drop(media) }
}

/// The frame of `uri` at `ms` decoded in an element of its own, drawn into a canvas fitted to `max_size`; a
/// `media` record `done` with `id` once it is (taken with [`media_job_take`]).
pub fn media_thumbnail(id: u32, uri: &str, ms: f64, max_size: u32, headers: &str) {
    // SAFETY: the import reads each string's bytes at its pointer; numbers.
    unsafe { imports::web_media_thumbnail(id, uri.as_ptr(), uri.len(), ms, max_size, headers.as_ptr(), headers.len()) }
}

/// The same of these bytes (a blob of `mime`: a file the app holds).
pub fn media_thumbnail_bytes(id: u32, data: &[u8], mime: &str, ms: f64, max_size: u32) {
    // SAFETY: the import copies the slice's range and reads the string's bytes; numbers.
    unsafe {
        imports::web_media_thumbnail_bytes(id, data.as_ptr(), data.len(), mime.as_ptr(), mime.len(), ms, max_size)
    }
}

/// `url` fetched by the page (a subtitle file): its body, a `media` record `done` with `id` once it is there (taken
/// with [`media_job_take`]).
pub fn media_fetch(id: u32, url: &str) {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_media_fetch(id, url.as_ptr(), url.len()) }
}

/// (stage 17 V9) `url`'s first and last MiB fetched by the page (range requests, with `headers` as `name\tvalue`
/// lines), for what its container says of its colours: a `media` record `done` with `id` once they are there, the
/// job's bytes as [`parse_probe`](super::media_player::parse_probe) reads them.
pub fn media_probe(id: u32, url: &str, headers: &str) {
    // SAFETY: the import reads the strings' bytes at their pointers.
    unsafe { imports::web_media_probe(id, url.as_ptr(), url.len(), headers.as_ptr(), headers.len()) }
}

/// (stage 18) A stored download's file read from Cache Storage: its first and last MiB as [`media_probe`] gives a
/// URL's (`whole` false), or all of it: a `media` record `done` with `id` once read.
pub fn media_cached_read(id: u32, key: &str, whole: bool) {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_media_cached_read(id, key.as_ptr(), key.len(), whole as u32) }
}

/// (stage 17 V9) Whether the page's media elements play `mime` (`canPlayType`, codecs named).
pub fn media_can_play(mime: &str) -> bool {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_media_can_play(mime.as_ptr(), mime.len()) != 0 }
}

/// (stage 18) `url`'s body fetched whole by the page with `headers` (`name\tvalue` lines): a `media` record `done`
/// with `id` once it is there (taken with [`media_job_take`]).
pub fn media_fetch_with(id: u32, url: &str, headers: &str) {
    // SAFETY: the import reads the strings' bytes at their pointers.
    unsafe { imports::web_media_fetch_with(id, url.as_ptr(), url.len(), headers.as_ptr(), headers.len()) }
}

/// (stage 18) The element stops reading its source (KompozR's decoders show the picture of a media without sound):
/// it stays the session's, and tells nothing more.
pub fn media_detach(media: u32) {
    // SAFETY: a number.
    unsafe { imports::web_media_detach(media) }
}

/// (stage 18) The element plays its source again (it failed a codec the browser takes now), from where it was.
pub fn media_retry(media: u32) {
    // SAFETY: a number.
    unsafe { imports::web_media_retry(media) }
}

/// (stage 18) How much the element reads ahead: all it buffers (`all`), or its metadata alone.
pub fn media_preload(media: u32, all: bool) {
    // SAFETY: numbers.
    unsafe { imports::web_media_preload(media, all as u32) }
}

/// (stage 18) The element's video given up: an `<audio>` of the same source plays the sound from where it was (the
/// browser decodes no picture KompozR shows instead).
pub fn media_audio_only(media: u32) {
    // SAFETY: a number.
    unsafe { imports::web_media_audio_only(media) }
}

/// (stage 18) Whether WebCodecs' `VideoDecoder` decodes `codec` at `width` × `height` (`isConfigSupported`): a
/// `media` record `done` with `id` once told, the job's bytes `[1]` if it does (none otherwise).
pub fn codecs_supported(id: u32, codec: &str, width: u32, height: u32) {
    // SAFETY: the import reads the string's bytes at its pointer; numbers.
    unsafe { imports::web_codecs_supported(id, codec.as_ptr(), codec.len(), width, height) }
}

/// (stage 18) A WebCodecs `VideoDecoder` of `codec` configured: its handle, 0 if none could be made.
pub fn codecs_new(codec: &str, width: u32, height: u32) -> u32 {
    // SAFETY: the import reads the string's bytes at its pointer; numbers.
    unsafe { imports::web_codecs_new(codec.as_ptr(), codec.len(), width, height) }
}

/// A coded frame (a key frame or not) of time `us` decoded (its output kept until shown).
pub fn codecs_decode(decoder: u32, key: bool, us: i64, data: &[u8]) {
    // SAFETY: the import copies the slice's range; numbers.
    unsafe { imports::web_codecs_decode(decoder, key as u32, us as f64, data.as_ptr(), data.len()) }
}

/// The stream's end: what the decoder holds handed out.
pub fn codecs_flush(decoder: u32) {
    // SAFETY: a number.
    unsafe { imports::web_codecs_flush(decoder) }
}

/// A seek: the decoder and the frames waiting forgotten; frames before `target` µs kept back (none: to the key
/// frame).
pub fn codecs_reset(decoder: u32, target: Option<i64>) {
    // SAFETY: numbers.
    unsafe { imports::web_codecs_reset(decoder, target.map_or(f64::NAN, |t| t as f64)) }
}

/// The frames on their way (the decoder's queue) and waiting to be shown.
pub fn codecs_queued(decoder: u32) -> u32 {
    // SAFETY: a number.
    unsafe { imports::web_codecs_queued(decoder) }
}

/// What the decoder shows at `now` µs (`seeking`: the first frame after a seek, at once).
pub fn codecs_show(decoder: u32, now: i64, seeking: bool) -> super::software::Shown {
    // SAFETY: numbers.
    let got = unsafe { imports::web_codecs_show(decoder, now as f64, seeking as u32) };
    super::software::Shown::of(got)
}

/// What a decoder knows: its picture's handle (the frame shown), the frame's width and height as shown, frames
/// decoded and dropped.
pub fn codecs_info(decoder: u32) -> [i64; 5] {
    // SAFETY: the import holds the text as the result and returns its length.
    let text = take_string(unsafe { imports::web_codecs_info(decoder) }).unwrap_or_default();
    let mut out = [0; 5];
    for (o, v) in out.iter_mut().zip(text.split(' ')) {
        *o = v.parse().unwrap_or(0);
    }
    out
}

/// The decoder closed, its frames and handles let go of.
pub fn codecs_drop(decoder: u32) {
    // SAFETY: a number.
    unsafe { imports::web_codecs_drop(decoder) }
}

/// (stage 18) Where the decoding worker reads a file from (web.js's `remoteSource`).
pub enum RemoteSource<'a> {
    /// A URL with its headers' lines, `length` bytes long (as its probe told; 0: not known).
    Url { url: &'a str, headers: &'a str, length: u64 },
    /// Bytes the app holds (a blob made of them).
    Bytes(&'a [u8]),
    /// A stored download, by its key in Cache Storage.
    Cached(&'a str),
    /// An adaptive stream's segments, fed ([`remote_feed`]).
    Fed,
}

impl RemoteSource<'_> {
    fn parts(&self) -> (u32, &[u8], &[u8], f64) {
        match self {
            RemoteSource::Url { url, headers, length } => (0, url.as_bytes(), headers.as_bytes(), *length as f64),
            RemoteSource::Bytes(b) => (1, b, &[], b.len() as f64),
            RemoteSource::Cached(key) => (2, key.as_bytes(), &[], 0.0),
            RemoteSource::Fed => (3, &[], &[], 0.0),
        }
    }
}

/// (stage 18) A picture decoded by the decoding worker from `source` (`force` 1: KompozR's decoders, 2: WebCodecs';
/// 0: WebCodecs where it decodes the codec; `threads` KompozR's decoders'): its handle, 0 where the page has no
/// worker.
pub fn remote_new(source: RemoteSource<'_>, force: u32, threads: u32) -> u32 {
    let (kind, a, b, length) = source.parts();
    // SAFETY: the import reads (or copies) both slices' bytes at their pointers; numbers.
    unsafe { imports::web_remote_new(kind, a.as_ptr(), a.len(), b.as_ptr(), b.len(), length, force, threads) }
}

/// Where a worker's picture stands: none while it opens, `Some(0)` it can't decode it, 1 KompozR's decoders do, 2
/// WebCodecs'.
pub fn remote_state(remote: u32) -> Option<u32> {
    // SAFETY: a number.
    u32::try_from(unsafe { imports::web_remote_state(remote) }).ok()
}

/// A seek of a worker's picture (exactly, or to the key frame before): its number.
pub fn remote_seek(remote: u32, us: i64, exact: bool) -> u32 {
    // SAFETY: numbers.
    unsafe { imports::web_remote_seek(remote, us as f64, exact as u32) }
}

/// The key frame a seek of that number went to, once the worker said.
pub fn remote_key(remote: u32, seek: u32) -> Option<i64> {
    // SAFETY: numbers.
    let k = unsafe { imports::web_remote_key(remote, seek) };
    k.is_finite().then_some(k as i64)
}

/// What a worker's picture shows at `now` µs (the clock at `rate`; `seeking`: the seek's first frame at once).
pub fn remote_show(remote: u32, now: i64, rate: f64, seeking: bool) -> super::software::Shown {
    // SAFETY: numbers.
    super::software::Shown::of(unsafe { imports::web_remote_show(remote, now as f64, rate, seeking as u32) })
}

/// What a worker's picture shows: its picture's handle, width and height as shown (a page's frame), frames decoded
/// and dropped, and whether it is planes (1).
pub fn remote_info(remote: u32) -> [i64; 6] {
    // SAFETY: the import holds the text as the result and returns its length.
    let text = take_string(unsafe { imports::web_remote_info(remote) }).unwrap_or_default();
    let mut out = [0; 6];
    for (o, v) in out.iter_mut().zip(text.split(' ')) {
        *o = v.parse().unwrap_or(0);
    }
    out
}

/// The planes a worker's picture shows: their description and their bytes.
pub fn remote_planes(remote: u32) -> Option<(Vec<u8>, Vec<u8>)> {
    // SAFETY: the import holds the bytes as the result and returns their length.
    let header = take_result(unsafe { imports::web_remote_planes(remote, 0) })?;
    // SAFETY: as above.
    let data = take_result(unsafe { imports::web_remote_planes(remote, 1) })?;
    Some((header, data))
}

/// A segment (its initialization segment ahead) of a fed picture's stream; `end`: the stream's last.
pub fn remote_feed(remote: u32, data: &[u8], end: bool) {
    // SAFETY: the import copies the slice's bytes; numbers.
    unsafe { imports::web_remote_feed(remote, data.as_ptr(), data.len(), end as u32) }
}

pub fn remote_drop(remote: u32) {
    // SAFETY: a number.
    unsafe { imports::web_remote_drop(remote) }
}

/// (stage 18) A sound decoded by the decoding worker: the track `track` of `source`, read there by ranges: its
/// handle, 0 where the page has no worker.
pub fn remote_sound_new(source: RemoteSource<'_>, track: u64) -> u32 {
    let (kind, a, b, length) = source.parts();
    // SAFETY: the import reads (or copies) both slices' bytes at their pointers; numbers.
    unsafe { imports::web_remote_sound_new(kind, a.as_ptr(), a.len(), b.as_ptr(), b.len(), length, track as f64) }
}

/// Where a worker's sound stands: none while it opens, `Some(0)` it can't decode it (or failed), 1 it decodes, 2
/// every sample of it has been taken.
pub fn remote_sound_state(remote: u32) -> Option<u32> {
    // SAFETY: a number.
    u32::try_from(unsafe { imports::web_remote_sound_state(remote) }).ok()
}

/// A worker's sound to the packet at or before `us` (what it sent before let go of).
pub fn remote_sound_seek(remote: u32, us: i64) {
    // SAFETY: numbers.
    unsafe { imports::web_remote_sound_seek(remote, us as f64) }
}

/// A worker's sound's next decoded packet: its time (µs), then the rate and channels (u32 each, little-endian) and
/// the samples (f32) — what kompoz-media-engine's `SoundDecoder::decoded` takes; none for now.
pub fn remote_sound_next(remote: u32) -> Option<(i64, Vec<u8>)> {
    // SAFETY: the import holds the bytes as the result and returns their length.
    let mut bytes = take_result(unsafe { imports::web_remote_sound_next(remote) })?;
    let pts = f64::from_le_bytes(bytes.get(..8)?.try_into().ok()?);
    bytes.drain(..8);
    Some((pts as i64, bytes))
}

/// A thumbnail of `source` at `us` fitted to `max`, by KompozR's decoders in the worker: a `media` record `done` with
/// `id` (its bytes: width, height, RGBA; none where it couldn't).
pub fn remote_thumbnail(id: u32, source: RemoteSource<'_>, us: i64, max: u32) {
    let (kind, a, b, length) = source.parts();
    // SAFETY: the import reads (or copies) both slices' bytes; numbers.
    unsafe { imports::web_remote_thumbnail(id, kind, a.as_ptr(), a.len(), b.as_ptr(), b.len(), length, us as f64, max) }
}

/// What the work `id` brought (a thumbnail's: its width and height, 4 bytes each, little-endian, then RGBA; a
/// fetch's body), none if it failed.
pub fn media_job_take(id: u32) -> Option<Vec<u8>> {
    // SAFETY: the import holds the bytes as the result and returns their length.
    take_result(unsafe { imports::web_media_job_take(id) })
}

// ---- Adaptive streams over Media Source Extensions (web/stream.rs), the downloads' Cache Storage ------------

/// Whether the browser's Media Source Extensions take `mime` (`video/mp4; codecs="avc1.42c00d"`).
pub fn mse_supported(mime: &str) -> bool {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_mse_supported(mime.as_ptr(), mime.len()) != 0 }
}

/// Whether the browser has Media Source Extensions at all (which codecs its buffers take is each lane's own
/// question: [`mse_supported`]).
pub fn mse_available() -> bool {
    // SAFETY: no arguments.
    unsafe { imports::web_mse_available() != 0 }
}

/// A `MediaSource` made the element's source; a `done` record of the job `id` once it is open.
pub fn mse_open(id: u32, media: u32) {
    // SAFETY: numbers.
    unsafe { imports::web_mse_open(id, media) }
}

/// A `SourceBuffer` of `mime` added to the element's open `MediaSource`: its index, none if the browser refused.
pub fn mse_add(media: u32, mime: &str) -> Option<u32> {
    // SAFETY: the import reads the string's bytes at its pointer.
    let index = unsafe { imports::web_mse_add(media, mime.as_ptr(), mime.len()) };
    u32::try_from(index).ok()
}

/// The buffer `buffer` takes `mime` from now on (`changeType`: another codec of the same kind).
pub fn mse_change(media: u32, buffer: u32, mime: &str) {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_mse_change(media, buffer, mime.as_ptr(), mime.len()) }
}

/// `data` appended to the buffer; the job `id` done with one byte: 0 appended, 1 the buffer is full (quota), 2 failed.
pub fn mse_append(id: u32, media: u32, buffer: u32, data: &[u8]) {
    // SAFETY: the import copies the slice's range.
    unsafe { imports::web_mse_append(id, media, buffer, data.as_ptr(), data.len()) }
}

/// The buffer's media from `start` to `end` ms (negative: to its end) removed; the job `id` done once it is.
pub fn mse_remove(id: u32, media: u32, buffer: u32, start: f64, end: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_mse_remove(id, media, buffer, start, end) }
}

/// The buffer's buffered ranges, ms: `start end` pairs.
pub fn mse_buffered(media: u32, buffer: u32) -> Vec<(f64, f64)> {
    // SAFETY: the import holds the text as the result and returns its length.
    let text = take_string(unsafe { imports::web_mse_buffered(media, buffer) }).unwrap_or_default();
    text.split(';')
        .filter_map(|r| {
            let (a, b) = r.split_once(' ')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .collect()
}

/// The `MediaSource`'s duration, ms; negative: unbounded (live).
pub fn mse_duration(media: u32, ms: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_mse_duration(media, ms) }
}

/// A live stream's seekable range, ms.
pub fn mse_live(media: u32, start: f64, end: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_mse_live(media, start, end) }
}

/// The stream has no more to append (`endOfStream`).
pub fn mse_end(media: u32) {
    // SAFETY: a number.
    unsafe { imports::web_mse_end(media) }
}

/// `url` fetched with `headers` (lines `name<TAB>value`), bytes `from..=to` of it when `from` isn't negative (`to`
/// negative: to the end), from Cache Storage when `cached` (a stored download: `url` its key); the job `id` done
/// with its status (2 bytes), the milliseconds it took (4), the URL answered (its length, 2 bytes, and it), then the
/// body — none when nothing answered (all little-endian).
pub fn stream_fetch(id: u32, url: &str, headers: &str, from: f64, to: f64, cached: bool) {
    // SAFETY: the import reads each string's bytes at its pointer; numbers.
    unsafe {
        imports::web_stream_fetch(id, url.as_ptr(), url.len(), headers.as_ptr(), headers.len(), from, to, cached as u32)
    }
}

/// The element plays the file stored in Cache Storage under `key` (a stored download), typed `mime`.
pub fn media_cached(media: u32, key: &str, mime: &str) {
    // SAFETY: the import reads each string's bytes at its pointer.
    unsafe { imports::web_media_cached(media, key.as_ptr(), key.len(), mime.as_ptr(), mime.len()) }
}

/// `data` stored in the downloads' Cache Storage under `key`; the job `id` done (one byte: 1 stored, 0 failed).
pub fn store_put(id: u32, key: &str, data: &[u8]) {
    // SAFETY: the import reads the string's bytes and copies the slice's range.
    unsafe { imports::web_store_put(id, key.as_ptr(), key.len(), data.as_ptr(), data.len()) }
}

/// Whether the downloads' Cache Storage holds `key`: the job `id` done with one byte (1 yes).
pub fn store_has(id: u32, key: &str) {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_store_has(id, key.as_ptr(), key.len()) }
}

/// Every key of the downloads' Cache Storage starting with `prefix` deleted; the job `id` done.
pub fn store_delete(id: u32, prefix: &str) {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_store_delete(id, prefix.as_ptr(), prefix.len()) }
}

/// A media session's element shown in layer `layer` (0: taken out, its frames copied again).
/// (stage 19) Whether the session's `<video>` can go into the browser's picture-in-picture window.
pub fn media_pip_supported(handle: u32) -> bool {
    // SAFETY: a number.
    unsafe { imports::web_media_pip_supported(handle) != 0 }
}

/// The session's `<video>` into the browser's picture-in-picture window, or out of it (told back as `pip` records).
pub fn media_pip(handle: u32, on: bool) {
    // SAFETY: numbers.
    unsafe { imports::web_media_pip(handle, on as u32) }
}

pub fn media_layer(handle: u32, layer: u32) -> bool {
    // SAFETY: numbers.
    unsafe { imports::web_media_layer(handle, layer) != 0 }
}
