//! The media probe (what a player asks of a file before playing it: MP4/QuickTime, Matroska/WebM, MPEG-TS, AVI, MPEG
//! program streams, FLV, ASF — their boxes, elements, packets, codec configurations, colours, HDR metadata) and
//! the video layer's container reader (colours, Dolby Vision, HDR10+): any bytes are a probe or not a media, never a
//! panic.
#![no_main]

use kompoz_media_engine::probe::{Budget, probe_source};
use kompoz_video::container::{Bytes, probe};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = probe_source(&mut Bytes(data), Budget::LOCAL);
    let _ = probe(&mut Bytes(data));
});
