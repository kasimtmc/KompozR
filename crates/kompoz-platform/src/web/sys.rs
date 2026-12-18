//! The page's calls the web platform makes, as imports of the web glue's module `kompoz` (kompoz-web; their
//! JavaScript is web.js beside this file), each wrapped safely: strings and bytes go in as a pointer and a length,
//! come back as the glue's result ([`kompoz_web::take_result`]); the page's objects (a paste's or a drop's data
//! transfer, an image being loaded) are the glue's handles.

#![allow(unsafe_code)]

use kompoz_web::{take_result, take_string};

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_start(canvas_id: *const u8, length: usize) -> u32;
        pub(super) fn web_state() -> i32;
        pub(super) fn web_events() -> i32;
        pub(super) fn web_request_frame();
        pub(super) fn web_wake_in(ms: f64);
        pub(super) fn web_ended(code: u32);
        pub(super) fn web_set_canvas_size(width: f64, height: f64);
        pub(super) fn web_set_title(title: *const u8, length: usize);
        pub(super) fn web_set_cursor(name: *const u8, length: usize);
        pub(super) fn web_fullscreen(on: u32);
        pub(super) fn web_media_pip_supported(media: u32) -> u32;
        pub(super) fn web_media_pip(media: u32, on: u32);
        pub(super) fn web_pip_enter(width: f64, height: f64) -> u32;
        pub(super) fn web_pip_leave();
        pub(super) fn web_pip_auto(width: f64, height: f64);
        pub(super) fn web_pip_supported() -> u32;
        pub(super) fn web_text_input(
            active: u32,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            kind: *const u8,
            length: usize,
        );
        pub(super) fn web_text_set(text: *const u8, length: usize, start: u32, end: u32);
        pub(super) fn web_clip_begin();
        pub(super) fn web_clip_add(mime: *const u8, mime_length: usize, data: *const u8, length: usize);
        pub(super) fn web_clip_commit(in_event: u32);
        pub(super) fn web_transfer_items(transfer: u32) -> i32;
        pub(super) fn web_transfer_data(transfer: u32, item: u32) -> i32;
        pub(super) fn web_drag_out(actions: u32) -> u32;
        pub(super) fn web_drag_image(rgba: *const u8, length: usize, width: u32, height: u32, x: f64, y: f64);
        pub(super) fn web_open_uri(uri: *const u8, length: usize) -> u32;
        pub(super) fn web_vibrate(ms: u32);
        pub(super) fn web_can_vibrate() -> u32;
        pub(super) fn web_vibrate_pattern(numbers: *const u8, length: usize) -> u32;
        pub(super) fn web_keep_awake(on: u32);
        pub(super) fn web_notify(
            id: i32,
            title: *const u8,
            title_length: usize,
            body: *const u8,
            length: usize,
            silent: u32,
        );
        pub(super) fn web_notify_close(id: i32);
        pub(super) fn web_notify_end(id: i32);
        pub(super) fn web_notify_permission() -> u32;
        pub(super) fn web_notify_request(request: u32);
        pub(super) fn web_location_set(path: *const u8, length: usize);
        pub(super) fn web_storage_get(key: *const u8, length: usize) -> i32;
        pub(super) fn web_storage_set(key: *const u8, key_length: usize, data: *const u8, length: usize);
        pub(super) fn web_alert(message: *const u8, length: usize);
        pub(super) fn web_file_save(path: *const u8, path_length: usize, data: *const u8, length: usize);
        pub(super) fn web_file_pick(
            id: u32,
            kind: u32,
            accept: *const u8,
            accept_length: usize,
            multiple: u32,
            name: *const u8,
            name_length: usize,
        );
        pub(super) fn web_file_write(key: *const u8, key_length: usize, data: *const u8, length: usize);
        pub(super) fn web_file_folder(key: *const u8, key_length: usize, remove: u32);
        pub(super) fn web_text_measure(text: *const u8, length: usize, font: *const u8, font_length: usize) -> i32;
        pub(super) fn web_text_draw(
            text: *const u8,
            length: usize,
            font: *const u8,
            font_length: usize,
            width: u32,
            height: u32,
            x: f64,
            y: f64,
        ) -> i32;
        pub(super) fn web_image_load(
            url: *const u8,
            length: usize,
            width: u32,
            height: u32,
            fill: u32,
            exif: u32,
            max_width: u32,
            max_height: u32,
        ) -> u32;
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_image_decode(
            bytes: *const u8,
            length: usize,
            width: u32,
            height: u32,
            fill: u32,
            exif: u32,
            max_width: u32,
            max_height: u32,
        ) -> u32;
        pub(super) fn web_image_result(image: u32) -> i32;
        pub(super) fn web_aria(ops: *const u8, length: usize);
        pub(super) fn web_frame_new(id: u32) -> u32;
        pub(super) fn web_frame_drop(id: u32);
        pub(super) fn web_layer_new(id: u32) -> u32;
        pub(super) fn web_layer_drop(id: u32);
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_layer_set(
            id: u32,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            left: f64,
            top: f64,
            right: f64,
            bottom: f64,
            visible: u32,
        );
        pub(super) fn web_media_layer(handle: u32, layer: u32) -> u32;
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_frame_set(
            id: u32,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            left: f64,
            top: f64,
            right: f64,
            bottom: f64,
            visible: u32,
        );
        pub(super) fn web_frame_load(id: u32, kind: u32, a: *const u8, a_length: usize, b: *const u8, b_length: usize);
        pub(super) fn web_frame_go(id: u32, what: u32);
        pub(super) fn web_frame_eval(id: u32, script: *const u8, length: usize, callback: u32);
        pub(super) fn web_frame_option(id: u32, name: *const u8, name_length: usize, value: *const u8, length: usize);
        pub(super) fn web_frame_state(id: u32) -> i32;
        pub(super) fn web_frame_scroll(id: u32) -> i32;
        pub(super) fn web_cookies() -> i32;
        pub(super) fn web_cookie_set(cookie: *const u8, length: usize);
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
        pub(super) fn web_dynamic_range_high() -> u32;
        pub(super) fn web_color_gamut_p3() -> u32;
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
        #[allow(clippy::too_many_arguments)]
        pub(super) fn web_session_show(
            title: *const u8,
            title_length: usize,
            artist: *const u8,
            artist_length: usize,
            artwork: *const u8,
            artwork_length: usize,
            playing: u32,
            position: f64,
            duration: f64,
        );
        pub(super) fn web_session_listen();
        pub(super) fn web_session_clear();
        pub(super) fn web_session_state() -> i32;
        pub(super) fn web_session_act(action: *const u8, length: usize, value: f64) -> u32;
    }
}

// ---- The media session (navigator.mediaSession) ---------------------------------------------------------------------

/// What the browser's media controls show: the item (its title, artist, artwork URL; empty: none), whether it plays,
/// where it stands of how long (seconds; a duration of 0: unknown).
pub fn session_show(title: &str, artist: &str, artwork: &str, playing: bool, position: f64, duration: f64) {
    // SAFETY: the import reads the strings' bytes at their pointers.
    unsafe {
        imports::web_session_show(
            title.as_ptr(),
            title.len(),
            artist.as_ptr(),
            artist.len(),
            artwork.as_ptr(),
            artwork.len(),
            playing as u32,
            position,
            duration,
        )
    }
}

/// The browser's media controls' actions told from now on (`mediasession` records).
pub fn session_listen() {
    // SAFETY: a plain call.
    unsafe { imports::web_session_listen() }
}

/// What the browser's controls show now: title, artist, artwork, playback state, position and duration (-1: no
/// position state), tab-separated; empty without `navigator.mediaSession`.
pub fn session_state() -> String {
    // SAFETY: the import holds the string as the result and returns its length.
    take_string(unsafe { imports::web_session_state() }).unwrap_or_default()
}

/// The handler of `action` called as the browser calls it (`value`: its seek time or offset, seconds); whether
/// there was one.
pub fn session_act(action: &str, value: f64) -> bool {
    // SAFETY: the import reads the string's bytes at its pointer.
    unsafe { imports::web_session_act(action.as_ptr(), action.len(), value) != 0 }
}

/// The session cleared: nothing shown, no action handled.
pub fn session_clear() {
    // SAFETY: a plain call.
    unsafe { imports::web_session_clear() }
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

/// (stage 17 V7) Whether the display shows HDR (CSS's `(dynamic-range: high)`).
pub fn dynamic_range_high() -> bool {
    // SAFETY: a number.
    unsafe { imports::web_dynamic_range_high() != 0 }
}

/// Whether the display shows Display P3 (CSS's `(color-gamut: p3)`).
pub fn color_gamut_p3() -> bool {
    // SAFETY: a number.
    unsafe { imports::web_color_gamut_p3() != 0 }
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
pub fn codecs_show(decoder: u32, now: i64, seeking: bool) -> super::media_software::Shown {
    // SAFETY: numbers.
    let got = unsafe { imports::web_codecs_show(decoder, now as f64, seeking as u32) };
    super::media_software::Shown::of(got)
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
pub fn remote_show(remote: u32, now: i64, rate: f64, seeking: bool) -> super::media_software::Shown {
    // SAFETY: numbers.
    super::media_software::Shown::of(unsafe { imports::web_remote_show(remote, now as f64, rate, seeking as u32) })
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

// ---- Adaptive streams over Media Source Extensions (web/media_stream.rs), the downloads' Cache Storage ------------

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

// ---- WebViews' iframes ----------------------------------------------------------------------------------------------

/// A WebView's `<iframe>` (id `id`), laid over the canvas, hidden until placed; false if the page has no room for it.
pub fn frame_new(id: u32) -> bool {
    // SAFETY: a number.
    unsafe { imports::web_frame_new(id) != 0 }
}

/// The iframe `id` gone.
pub fn frame_drop(id: u32) {
    // SAFETY: a number.
    unsafe { imports::web_frame_drop(id) }
}

/// (stage 17 V7) A native layer's box (id `id`) under the canvas, hidden until placed; false without a canvas.
pub fn layer_new(id: u32) -> bool {
    // SAFETY: a number.
    unsafe { imports::web_layer_new(id) != 0 }
}

/// Where layer `id` is (px of the canvas's) and the part of it shown (px from its top left; none: hidden).
pub fn layer_set(id: u32, place: (f64, f64, f64, f64), visible: Option<(f64, f64, f64, f64)>) {
    let (x, y, w, h) = place;
    let (l, t, r, b) = visible.unwrap_or_default();
    // SAFETY: numbers.
    unsafe { imports::web_layer_set(id, x, y, w, h, l, t, r, b, visible.is_some() as u32) }
}

/// Layer `id`'s box taken out of the page.
pub fn layer_drop(id: u32) {
    // SAFETY: a number.
    unsafe { imports::web_layer_drop(id) }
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

/// Where the iframe `id` is (its top left and size, px of the canvas's) and the part of it shown (px from its top
/// left; none: hidden).
pub fn frame_set(id: u32, place: (f64, f64, f64, f64), visible: Option<(f64, f64, f64, f64)>) {
    let (x, y, w, h) = place;
    let (l, t, r, b) = visible.unwrap_or_default();
    // SAFETY: numbers.
    unsafe { imports::web_frame_set(id, x, y, w, h, l, t, r, b, visible.is_some() as u32) }
}

/// What the iframe `id` loads: `kind` 0 the URL `a`; 1 the HTML `a`, `b` its base URL, history URL and MIME type (a
/// line each, empty: none); 2 `b` (a form's body) posted to `a`; 3 the page's own navigation number `a`, let go; 4 the
/// saved history `a` ([`frame_state`]'s) restored, scrolled to `b` ("x,y").
pub fn frame_load(id: u32, kind: u32, a: &str, b: &str) {
    // SAFETY: a number, then each string's bytes at its pointer.
    unsafe { imports::web_frame_load(id, kind, a.as_ptr(), a.len(), b.as_ptr(), b.len()) }
}

/// The iframe `id` moved: 0 back, 1 forward, 2 reloaded, 3 stopped, 4 focused, 5 blurred.
pub fn frame_go(id: u32, what: u32) {
    // SAFETY: numbers.
    unsafe { imports::web_frame_go(id, what) }
}

/// `script` run in the iframe `id`'s page, its result recorded for `callback` (0: none).
pub fn frame_eval(id: u32, script: &str, callback: u32) {
    // SAFETY: numbers, and the script's bytes at its pointer.
    unsafe { imports::web_frame_eval(id, script.as_ptr(), script.len(), callback) }
}

/// The iframe `id`'s history as a saved state keeps it (JSON; empty: nothing shown yet).
pub fn frame_state(id: u32) -> String {
    // SAFETY: the import holds the text as the result and returns its length.
    take_string(unsafe { imports::web_frame_state(id) }).unwrap_or_default()
}

/// The iframe `id`'s page's scroll, px (another origin's page: none told, 0).
pub fn frame_scroll(id: u32) -> (i32, i32) {
    // SAFETY: the import holds the text as the result and returns its length.
    let text = take_string(unsafe { imports::web_frame_scroll(id) }).unwrap_or_default();
    let mut parts = text.split(',').map(|p| p.trim().parse().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// One of the iframe `id`'s scripts (`bridge`, `console`; empty: none) or its `settings`.
pub fn frame_option(id: u32, name: &str, value: &str) {
    // SAFETY: a number, then each string's bytes at its pointer.
    unsafe { imports::web_frame_option(id, name.as_ptr(), name.len(), value.as_ptr(), value.len()) }
}

/// The app's origin's cookies (`document.cookie`).
pub fn cookies() -> String {
    // SAFETY: the import holds the text as the result and returns its length.
    take_string(unsafe { imports::web_cookies() }).unwrap_or_default()
}

/// A cookie of the app's origin set (`document.cookie = …`: a Set-Cookie line).
pub fn cookie_set(cookie: &str) {
    // SAFETY: the line's bytes at its pointer.
    unsafe { imports::web_cookie_set(cookie.as_ptr(), cookie.len()) }
}

/// The page made ready for the app (once): its canvas (the element of id `canvas_id`, or one made to fill the page),
/// the hidden text area the keyboard types into, the page's listeners. False if the page has no room for it (no
/// document).
pub fn start(canvas_id: &str) -> bool {
    // SAFETY: the import reads `canvas_id.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_start(canvas_id.as_ptr(), canvas_id.len()) != 0 }
}

/// The page as it is now: `name=value` lines (the canvas's CSS size and the device pixel ratio, its pixels, the
/// media queries' answers, the focus, the visibility, the address's fragment).
pub fn state() -> String {
    // SAFETY: the import holds the lines as the result and returns their length.
    take_string(unsafe { imports::web_state() }).unwrap_or_default()
}

/// What the page's listeners gathered since last asked, a record a line (events.rs reads them), taken.
pub fn events() -> String {
    // SAFETY: the import holds the records as the result and returns their length.
    take_string(unsafe { imports::web_events() }).unwrap_or_default()
}

/// A turn of the loop at the display's next frame (requestAnimationFrame; one at a time).
pub fn request_frame() {
    // SAFETY: no arguments.
    unsafe { imports::web_request_frame() }
}

/// A turn of the loop in `ms` milliseconds (a timeout replacing the one before; negative: none).
pub fn wake_in(ms: f64) {
    // SAFETY: a number.
    unsafe { imports::web_wake_in(ms) }
}

/// The app ended with `code` (0: success): the page stops its loop and says so.
pub fn ended(code: u32) {
    // SAFETY: a number.
    unsafe { imports::web_ended(code) }
}

/// The canvas's size on the page, CSS pixels (0 by 0: the whole page, following it).
pub fn set_canvas_size(width: f64, height: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_set_canvas_size(width, height) }
}

/// The document's title.
pub fn set_title(title: &str) {
    // SAFETY: the import reads `title.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_set_title(title.as_ptr(), title.len()) }
}

/// The canvas's cursor, by its CSS name.
pub fn set_cursor(name: &str) {
    // SAFETY: as above.
    unsafe { imports::web_set_cursor(name.as_ptr(), name.len()) }
}

/// (stage 19) The app into the browser's picture-in-picture window (Document Picture-in-Picture), `width` × `height`
/// CSS pixels (again while in it: that size): false if the browser has none.
pub fn pip_enter(width: f64, height: f64) -> bool {
    // SAFETY: numbers.
    unsafe { imports::web_pip_enter(width, height) != 0 }
}

/// Out of the picture-in-picture window.
pub fn pip_leave() {
    // SAFETY: no arguments.
    unsafe { imports::web_pip_leave() }
}

/// The browser's own entering of picture-in-picture (the media session's) at that size; 0 by 0: none.
pub fn pip_auto(width: f64, height: f64) {
    // SAFETY: numbers.
    unsafe { imports::web_pip_auto(width, height) }
}

/// Whether the browser has Document Picture-in-Picture.
pub fn pip_supported() -> bool {
    // SAFETY: no arguments.
    unsafe { imports::web_pip_supported() != 0 }
}

/// The page full screen (the Fullscreen API), or not.
pub fn fullscreen(on: bool) {
    // SAFETY: a number.
    unsafe { imports::web_fullscreen(on as u32) }
}

/// The hidden text area active (focused, over the field at `x, y, width, height` CSS pixels, its keyboard of kind
/// `kind`: `inputmode enterkeyhint autocapitalize autocorrect` separated by spaces) or not.
pub fn text_input(active: bool, area: (f64, f64, f64, f64), kind: &str) {
    let (x, y, w, h) = area;
    // SAFETY: numbers, and `kind.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_text_input(active as u32, x, y, w, h, kind.as_ptr(), kind.len()) }
}

/// The text area's text and selection (UTF-16 offsets, as the page counts them).
pub fn text_set(text: &str, start: u32, end: u32) {
    // SAFETY: the import reads `text.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_text_set(text.as_ptr(), text.len(), start, end) }
}

/// What goes on the clipboard: begun, each type added, then committed — into the copy or cut event being handled
/// (`in_event`), else through the asynchronous Clipboard API.
pub fn clip_begin() {
    // SAFETY: no arguments.
    unsafe { imports::web_clip_begin() }
}

pub fn clip_add(mime: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_clip_add(mime.as_ptr(), mime.len(), data.as_ptr(), data.len()) }
}

pub fn clip_commit(in_event: bool) {
    // SAFETY: a number.
    unsafe { imports::web_clip_commit(in_event as u32) }
}

/// A transfer's items (a paste's, a drop's: the page read them as they came): a line each, `kind\tmime\tname`
/// (`kind`: `string` or `file`).
pub fn transfer_items(transfer: u32) -> String {
    // SAFETY: the import holds the lines as the result and returns their length.
    take_string(unsafe { imports::web_transfer_items(transfer) }).unwrap_or_default()
}

/// Item `item`'s bytes (a string's as UTF-8, a file's as they are).
pub fn transfer_data(transfer: u32, item: u32) -> Option<Vec<u8>> {
    // SAFETY: the import holds the bytes as the result and returns their length.
    take_result(unsafe { imports::web_transfer_data(transfer, item) })
}

/// The icon the page's drag of the app's drag shows (`rgba`, unpremultiplied, `width` x `height` px; the pointer at
/// `x`, `y` in it), read back as the app's drag began: what its `dragstart` sets, once.
pub fn drag_image(rgba: &[u8], width: u32, height: u32, x: f64, y: f64) {
    // SAFETY: the import reads the slice's range; numbers.
    unsafe { imports::web_drag_image(rgba.as_ptr(), rgba.len(), width, height, x, y) }
}

/// The app's drag handed to the page's own drag and drop (what it carries: what `clip_add` gathered since
/// `clip_begin`; `actions`: a bit each for copy, move, link): whether the page took it — only while it handles the
/// `dragstart` of a press the browser begins a drag with.
pub fn drag_out(actions: u32) -> bool {
    // SAFETY: a number (the data is what clip_add gathered).
    unsafe { imports::web_drag_out(actions) != 0 }
}

/// `uri` opened in a new tab; whether the browser opened it (not: a pop-up blocked).
pub fn open_uri(uri: &str) -> bool {
    // SAFETY: the import reads `uri.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_open_uri(uri.as_ptr(), uri.len()) != 0 }
}

pub fn vibrate(ms: u32) {
    // SAFETY: a number.
    unsafe { imports::web_vibrate(ms) }
}

/// Whether the browser vibrates and the device is one held in the hand (its main pointer a finger: a computer's
/// browser has the function too, and no motor).
pub fn can_vibrate() -> bool {
    // SAFETY: no arguments.
    unsafe { imports::web_can_vibrate() != 0 }
}

/// Vibrates on, off, on, … for these milliseconds, in place of what vibrates (none: that stops); whether the browser
/// took it (it doesn't before the user touched the page).
pub fn vibrate_pattern(numbers: &[i32]) -> bool {
    let text = numbers.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
    // SAFETY: the import reads `text.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_vibrate_pattern(text.as_ptr(), text.len()) != 0 }
}

/// The app's notification `id` shown by the Notification API (where the user allowed it; in place of the one shown
/// under the same id, silently — no sound, no banner of its own — where `silent`; the page shows an id's at most once
/// a second, the last always); clicked, it is a `notification` record.
pub fn notify(id: i32, title: &str, body: &str, silent: bool) {
    // SAFETY: a number, each string's bytes at its pointer, a number.
    unsafe { imports::web_notify(id, title.as_ptr(), title.len(), body.as_ptr(), body.len(), silent as u32) }
}

/// The app's notification `id` closed.
pub fn notify_close(id: i32) {
    // SAFETY: a number.
    unsafe { imports::web_notify_close(id) }
}

/// The app's long job shown under `id` ended: its notification's last state left shown a few seconds, then closed.
pub fn notify_end(id: i32) {
    // SAFETY: a number.
    unsafe { imports::web_notify_end(id) }
}

/// The Notification API's permission: 0 not asked, 1 granted, 2 denied, 3 no API (or none for pages: Chrome on
/// Android shows them only through a service worker).
pub fn notify_permission() -> u32 {
    // SAFETY: no arguments.
    unsafe { imports::web_notify_permission() }
}

/// The user asked for the permission (request `request`'s answer comes as a `notifypermission` record).
pub fn notify_request(request: u32) {
    // SAFETY: a number.
    unsafe { imports::web_notify_request(request) }
}

/// The screen kept on (the Screen Wake Lock API, asked again as the page is shown), or not.
pub fn keep_awake(on: bool) {
    // SAFETY: a number.
    unsafe { imports::web_keep_awake(on as u32) }
}

/// The address's fragment set to `path` (history.replaceState: no new entry).
pub fn location_set(path: &str) {
    // SAFETY: the import reads `path.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_location_set(path.as_ptr(), path.len()) }
}

/// The session's storage's bytes under `key` (sessionStorage: kept across reloads of the tab).
pub fn storage_get(key: &str) -> Option<Vec<u8>> {
    // SAFETY: the import reads the key, holds the bytes as the result and returns their length (-1: none).
    take_result(unsafe { imports::web_storage_get(key.as_ptr(), key.len()) })
}

pub fn storage_set(key: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_storage_set(key.as_ptr(), key.len(), data.as_ptr(), data.len()) }
}

pub fn alert(message: &str) {
    // SAFETY: the import reads `message.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_alert(message.as_ptr(), message.len()) }
}

/// A file the app writes (a script's screenshot): handed to the page (a test runner's, or a download).
pub fn file_save(path: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_file_save(path.as_ptr(), path.len(), data.as_ptr(), data.len()) }
}

/// The browser's file dialog `id` (`kind` 0 files to open, 1 a folder, 2 where to save; `accept` its input's:
/// `.txt,.md`, `image/*`; `name` a save's): its answer comes as a `filepick` record.
pub fn file_pick(id: u32, kind: u32, accept: &str, multiple: bool, name: &str) {
    // SAFETY: numbers, then each string's bytes at its pointer.
    unsafe {
        imports::web_file_pick(id, kind, accept.as_ptr(), accept.len(), multiple as u32, name.as_ptr(), name.len())
    }
}

/// What the app wrote to a picked file (`key`: `<id>/<path>`): the user's file written through its handle, or
/// downloaded under its name.
pub fn file_write(key: &str, data: &[u8]) {
    // SAFETY: the import reads the two ranges, which are the string's and the slice's.
    unsafe { imports::web_file_write(key.as_ptr(), key.len(), data.as_ptr(), data.len()) }
}

/// A folder made in a picked folder (`remove`: an entry of one removed), through its handle where there is one.
pub fn file_folder(key: &str, remove: bool) {
    // SAFETY: the string's bytes at its pointer, then a number.
    unsafe { imports::web_file_folder(key.as_ptr(), key.len(), remove as u32) }
}

/// What the browser measures of `text` in CSS font `font`: its advance; its ink's left, right, ascent and descent
/// from the origin; the font's ascent and descent (seven numbers, a space between).
pub fn text_measure(text: &str, font: &str) -> String {
    // SAFETY: the import reads the two strings and holds its answer as the result.
    take_string(unsafe { imports::web_text_measure(text.as_ptr(), text.len(), font.as_ptr(), font.len()) })
        .unwrap_or_default()
}

/// `text` drawn by the browser in CSS font `font`, its origin at `x, y` of a `width` by `height` image: its pixels,
/// RGBA (straight alpha), the top row first.
pub fn text_draw(text: &str, font: &str, width: u32, height: u32, x: f64, y: f64) -> Option<Vec<u8>> {
    // SAFETY: the import reads the two strings and holds the pixels as the result.
    take_result(unsafe {
        imports::web_text_draw(text.as_ptr(), text.len(), font.as_ptr(), font.len(), width, height, x, y)
    })
}

/// An image fetched and decoded by the browser (createImageBitmap), for `width` by `height` (0: as it is; `fill`:
/// covering the box rather than fitting in it), its EXIF orientation applied as `exif` says (0: none; 1: JPEG's,
/// WebP's, HEIF's and AVIF's; 2: every format's), scaled down further while past `max_width` by `max_height` (0: no
/// limit that way): its load's number.
pub fn image_load(url: &str, width: u32, height: u32, fill: bool, exif: u32, max: (u32, u32)) -> u32 {
    // SAFETY: the import reads `url.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_image_load(url.as_ptr(), url.len(), width, height, fill as u32, exif, max.0, max.1) }
}

/// An image file's bytes decoded by the browser, as [`image_load`] does a URL's: its load's number.
pub fn image_decode(bytes: &[u8], width: u32, height: u32, fill: bool, exif: u32, max: (u32, u32)) -> u32 {
    // SAFETY: the import reads (copies) `bytes.len()` bytes at its pointer, which are the slice's.
    unsafe { imports::web_image_decode(bytes.as_ptr(), bytes.len(), width, height, fill as u32, exif, max.0, max.1) }
}

/// What load `image` gave: none while it is under way; `Some(None)` if it failed; else its width, height, the
/// picture's own (upright: before it was scaled) and RGBA pixels (the load forgotten once taken).
pub fn image_result(image: u32) -> Option<Option<(u32, u32, (u32, u32), Vec<u8>)>> {
    // SAFETY: the import holds a finished load's answer as the result: the width and height, the picture's own (u32,
    // little-endian) then the pixels; -2 while it is under way, -1 for a failure.
    let length = unsafe { imports::web_image_result(image) };
    match length {
        -2 => None,
        n if n < 0 => Some(None),
        n => {
            let bytes = take_result(n)?;
            if bytes.len() < 16 {
                return Some(None);
            }
            let at = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
            Some(Some((at(0), at(4), (at(8), at(12)), bytes[16..].to_vec())))
        }
    }
}

/// The ARIA mirror's operations (aria.rs's lines) done on the page's elements.
pub fn aria(ops: &str) {
    // SAFETY: the import reads `ops.len()` bytes at its pointer, which are the string's.
    unsafe { imports::web_aria(ops.as_ptr(), ops.len()) }
}

// ---- What the page calls (web.js, only between the module's own calls) ----

/// A turn of the loop: at an animation frame (`frame`, at `time` ms on the page's clock), or not.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_turn(frame: u32, time: f64) {
    super::run::turn(frame != 0, time);
}

/// A copy (`cut` 0) or cut (1) event: the app's copy goes into it.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_clipboard(cut: u32) {
    super::run::clipboard_event(cut != 0);
}

/// The page goes away: the app's state kept for the tab's next load.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_save() {
    super::run::save();
}

/// The browser begins a drag of a press at `x`, `y` (CSS pixels in the canvas): 1 if the app hands it its drag.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_web_drag_start(x: f64, y: f64) -> u32 {
    super::run::drag_start(x as f32, y as f32) as u32
}
