//! KompozR's Ogg reader and Theora decoder on an Ogg file (an .ogv): its three headers, then its frames, any of
//! them damaged; never a panic. (Under cargo-fuzz, `cfg(fuzzing)`, the Ogg reader lets a page's wrong CRC through,
//! so the fuzzer's changes reach the decoder.) Small frames (a larger one is an error, as a player's limit makes it:
//! a key frame of 8K's size takes seconds with AddressSanitizer and debug assertions, its packet however small), so a
//! run stays quick.
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_theora::TheoraDecoder;
use kompoz_theora::ogg::OggReader;
use libfuzzer_sys::fuzz_target;

/// The largest frame decoded, in luma samples.
const FRAME_SIZE_LIMIT: u64 = 1024 * 1024;

fuzz_target!(|data: &[u8]| {
    let mut ogg = OggReader::new();
    ogg.push(data);
    let Some((serial, headers)) = ogg.theora_headers() else { return };
    let headers = headers.iter().map(Vec::as_slice);
    let Ok(mut decoder) = TheoraDecoder::with_frame_size_limit(headers, FRAME_SIZE_LIMIT) else { return };
    let mut decoded = 0;
    while let Some(packet) = ogg.next_packet() {
        if packet.serial != serial {
            continue;
        }
        if let Ok(frame) = decoder.decode(&packet.data) {
            let _ = frame.to_packed_visible();
        }
        decoded += 1;
        if decoded == MAX_PACKETS {
            break;
        }
    }
});
