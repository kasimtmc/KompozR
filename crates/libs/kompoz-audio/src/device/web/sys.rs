//! The page's calls of the web's sound outputs, as imports of the web glue's module `kompoz` (their JavaScript is
//! audio.js beside this file, a part of the page's glue as the library is linked), each wrapped safely.

#![allow(unsafe_code)]

/// The imports (the wrappers below have their names).
mod imports {
    #[link(wasm_import_module = "kompoz")]
    unsafe extern "C" {
        pub(super) fn web_sound_open(rate: u32, channels: u32, interactive: u32, sink: *const u8, length: u32) -> u32;
        pub(super) fn web_sound_queue(sound: u32, samples: *const f32, frames: u32);
        pub(super) fn web_sound_ahead(sound: u32) -> f64;
        pub(super) fn web_sound_time(sound: u32) -> f64;
        pub(super) fn web_sound_run(sound: u32, running: u32);
        pub(super) fn web_sound_flush(sound: u32);
        pub(super) fn web_sound_latency(sound: u32) -> f64;
        pub(super) fn web_sound_close(sound: u32);
        pub(super) fn web_sound_target() -> f64;
        pub(super) fn web_sound_devices() -> i32;
        pub(super) fn web_sound_devices_generation() -> u32;
        pub(super) fn web_sound_features() -> u32;
        pub(super) fn web_sound_select_output() -> u32;
    }
}

/// An `AudioContext` of `rate` Hz for `channels` channels' frames (`interactive`: the least latency), on the output
/// device `sink` (its deviceId; empty: the default): its handle (0: none could be made).
pub(super) fn sound_open(rate: u32, channels: u32, interactive: bool, sink: &str) -> u32 {
    // SAFETY: numbers, and the sink's bytes read before the import returns.
    unsafe { imports::web_sound_open(rate, channels, interactive as u32, sink.as_ptr(), sink.len() as u32) }
}

/// (stage 21) The page's audio outputs as last read (per device its deviceId, label and default flag, each ended by
/// a NUL).
pub(super) fn sound_devices() -> String {
    // SAFETY: an import of no arguments; what it held taken at once.
    kompoz_web::take_string(unsafe { imports::web_sound_devices() }).unwrap_or_default()
}

/// How many times the outputs' list changed.
pub(super) fn sound_devices_generation() -> u32 {
    // SAFETY: an import of no arguments.
    unsafe { imports::web_sound_devices_generation() }
}

/// What the browser has (audio.js's `soundFeatures` bits).
pub(super) fn sound_features() -> u32 {
    // SAFETY: an import of no arguments.
    unsafe { imports::web_sound_features() }
}

/// The browser's output picker shown; whether it has one.
pub(super) fn sound_select_output() -> bool {
    // SAFETY: an import of no arguments.
    unsafe { imports::web_sound_select_output() != 0 }
}

/// `samples` (interleaved, the context's channels) played after what is scheduled.
pub(super) fn sound_queue(sound: u32, samples: &[f32], channels: usize) {
    let frames = (samples.len() / channels.max(1)) as u32;
    // SAFETY: the import reads `frames × channels` floats at the pointer, before it returns.
    unsafe { imports::web_sound_queue(sound, samples.as_ptr(), frames) }
}

/// The seconds scheduled and not yet played; none while the context doesn't run.
pub(super) fn sound_ahead(sound: u32) -> Option<f64> {
    // SAFETY: a number.
    let ahead = unsafe { imports::web_sound_ahead(sound) };
    (ahead >= 0.0).then_some(ahead)
}

/// The context's time (seconds); none while it doesn't run.
pub(super) fn sound_time(sound: u32) -> Option<f64> {
    // SAFETY: a number.
    let time = unsafe { imports::web_sound_time(sound) };
    (time >= 0.0).then_some(time)
}

/// Resumes or suspends the context.
pub(super) fn sound_run(sound: u32, running: bool) {
    // SAFETY: numbers.
    unsafe { imports::web_sound_run(sound, running as u32) }
}

/// Stops what is scheduled.
pub(super) fn sound_flush(sound: u32) {
    // SAFETY: a number.
    unsafe { imports::web_sound_flush(sound) }
}

/// The context's latency and its output's, in seconds.
pub(super) fn sound_latency(sound: u32) -> f64 {
    // SAFETY: a number.
    unsafe { imports::web_sound_latency(sound) }
}

/// Closes the context.
pub(super) fn sound_close(sound: u32) {
    // SAFETY: a number.
    unsafe { imports::web_sound_close(sound) }
}

/// How far ahead the sound is to be scheduled (seconds): further while the page is hidden.
pub(super) fn sound_target() -> f64 {
    // SAFETY: an import of no arguments.
    unsafe { imports::web_sound_target() }
}
