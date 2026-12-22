//! Layer I conformance: no installed encoder makes Layer I, so the tests' own minimal encoder makes streams at
//! every rate, many bitrates and in every channel mode (joint stereo's four bounds), with CRCs, and ours must
//! decode them with full accuracy (ISO/IEC 11172-4) against mpg123's decode.

mod common;

use common::check_crafted;
use common::craft::{Layer1, layer1_stream};

fn conformance(name: &str, s: Layer1) {
    check_crafted(&format!("{name}.mp1"), &layer1_stream(&s, name.len() as u64 * 7919));
}

#[test]
fn mpeg1_every_bitrate() {
    for bitrate_index in 1..15 {
        // 32 kbit/s holds only a mono frame's bit allocation.
        let mode = if bitrate_index == 1 { 3 } else { 0 };
        let s = Layer1 { version: 3, rate_index: 0, bitrate_index, mode, mode_extension: 0, crc: false, frames: 40 };
        conformance(&format!("l1-44100-{bitrate_index}"), s);
    }
}

#[test]
fn rates() {
    for (version, rate_index) in [(3, 1), (3, 2), (2, 0), (2, 1), (2, 2), (0, 0), (0, 2)] {
        let s = Layer1 { version, rate_index, bitrate_index: 9, mode: 0, mode_extension: 0, crc: false, frames: 40 };
        conformance(&format!("l1-rate-{version}-{rate_index}"), s);
    }
}

#[test]
fn channel_modes() {
    for mode in [0, 2, 3] {
        let s = Layer1 { version: 3, rate_index: 0, bitrate_index: 8, mode, mode_extension: 0, crc: false, frames: 40 };
        conformance(&format!("l1-mode-{mode}"), s);
    }
    for mode_extension in 0..4 {
        let s = Layer1 { version: 3, rate_index: 1, bitrate_index: 6, mode: 1, mode_extension, crc: false, frames: 40 };
        conformance(&format!("l1-joint-{mode_extension}"), s);
    }
}

#[test]
fn crc() {
    let s = Layer1 { version: 3, rate_index: 0, bitrate_index: 12, mode: 1, mode_extension: 2, crc: true, frames: 40 };
    conformance("l1-crc", s);
    let s = Layer1 { version: 2, rate_index: 2, bitrate_index: 5, mode: 3, mode_extension: 0, crc: true, frames: 40 };
    conformance("l1-crc-lsf-mono", s);
}
