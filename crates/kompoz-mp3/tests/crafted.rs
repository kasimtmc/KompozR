//! Layer III features LAME never uses, in frames the tests build: intensity stereo (MPEG-1's and MPEG-2's, alone
//! and with mid/side, with illegal positions) and mixed blocks, decoded with full accuracy (ISO/IEC 11172-4)
//! against mpg123's decode.

mod common;

use common::check_crafted;
use common::craft::{Layer3, layer3_stream};

/// Every block kind in turn: long, start, short, stop, mixed.
const ALL: &[u8] = &[0, 1, 2, 3, 4, 2, 0, 4, 4, 3];

fn conformance(name: &str, s: Layer3) {
    check_crafted(&format!("{name}.mp3"), &layer3_stream(&s, name.len() as u64 * 104729));
}

fn stream(version: u32, rate_index: u32, bitrate_index: u32, mode: u32, mode_extension: u32) -> Layer3 {
    Layer3 { version, rate_index, bitrate_index, mode, mode_extension, crc: false, frames: 30, blocks: ALL }
}

#[test]
fn mpeg1_intensity_stereo() {
    conformance("is-44100", stream(3, 0, 14, 1, 1));
    conformance("is-48000", stream(3, 1, 14, 1, 1));
    conformance("is-32000", stream(3, 2, 14, 1, 1));
}

#[test]
fn mpeg1_intensity_and_mid_side() {
    conformance("is-ms-44100", stream(3, 0, 14, 1, 3));
    conformance("is-ms-32000", stream(3, 2, 14, 1, 3));
}

#[test]
fn mpeg2_intensity_stereo() {
    conformance("is-lsf-22050", stream(2, 0, 14, 1, 1));
    conformance("is-lsf-24000", stream(2, 1, 14, 1, 1));
    conformance("is-ms-lsf-16000", stream(2, 2, 14, 1, 3));
}

#[test]
fn mixed_blocks() {
    for (name, s) in [
        ("mixed-stereo-44100", stream(3, 0, 14, 0, 0)),
        ("mixed-ms-48000", stream(3, 1, 14, 1, 2)),
        ("mixed-mono-32000", stream(3, 2, 12, 3, 0)),
        ("mixed-lsf-22050", stream(2, 0, 14, 0, 0)),
        ("mixed-lsf-ms-24000", stream(2, 1, 14, 1, 2)),
        ("mixed-mpeg25-11025", stream(0, 0, 14, 0, 0)),
    ] {
        conformance(name, Layer3 { blocks: &[4, 4, 0, 4, 2, 4], ..s });
    }
}

#[test]
fn crc() {
    conformance("crafted-crc", Layer3 { crc: true, ..stream(3, 0, 14, 1, 3) });
}
