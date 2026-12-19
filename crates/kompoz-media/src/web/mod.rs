//! The media engines on the web: an HTML `<video>` per session ([`player`]), KompozR's own player where the browser
//! doesn't decode a media (`software`: WebCodecs, or KompozR's decoders in a worker of their own — `decoder_worker`,
//! the file read by ranges: `ranges`), adaptive streams over Media Source Extensions (`stream`), the downloads in
//! Cache Storage (`downloads`), KompozR's own sound on an AudioContext (`sound_output`).
//!
//! Its JavaScript is `media.js` beside this file — a part of the page's glue, which the page loads as the library is
//! linked (`cargo xtask web`: the crate's `package.metadata.kompoz.web`) — and `decoder-worker.js`, the decoding
//! worker's. What the page tells it comes back as `media` records (kompoz_platform::backend::web's hooks), handed to
//! [`player`] by the platform's loop; a turn at each of the loop's turns hands a playing video's frames to its
//! surface.
//!
//! What is plain Rust (the records, the ranges, the streams' plans, the worker's frames) is built and tested on the
//! host too.

// (Off the web only the host's tests build this module: what the page's calls use of it unused there.)
#![cfg_attr(not(all(target_family = "wasm", target_os = "unknown")), allow(dead_code))]

mod decoder_worker;
mod downloads;
pub mod player;
mod ranges;
mod software;
mod sound_output;
mod stream;
// (What talks to the page: on the web only.)
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod sys;

/// The platform starts on the web: the engine (a <video> element per session), KompozR's own engine's sound (an
/// AudioContext), the downloads (Cache Storage); the page's `media` records and the loop's turns handed to the player.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) fn start() {
    use kompoz_platform::backend::web::{on_record, on_turn};
    player::install();
    kompoz_media_engine::software_video::sound::set_sound_device_opener(Some(sound_output::opener()));
    downloads::install();
    on_record("media", |fields| {
        let Some(handle) = fields.first().and_then(|h| h.parse::<u32>().ok()) else { return };
        let Some(what) = fields.get(1) else { return };
        player::record(handle, what, &fields[2..]);
    });
    on_turn(player::tick);
}
