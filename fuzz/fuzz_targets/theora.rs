//! KompozR's Ogg reader and Theora decoder on an Ogg file (an .ogv): its three headers, then its frames, any of
//! them damaged; never a panic. (Under cargo-fuzz, `cfg(fuzzing)`, the Ogg reader lets a page's wrong CRC through,
//! so the fuzzer's changes reach the decoder.)
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_theora::TheoraDecoder;
use kompoz_theora::ogg::OggReader;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut ogg = OggReader::new();
    ogg.push(data);
    let Some((serial, headers)) = ogg.theora_headers() else { return };
    let Ok(mut decoder) = TheoraDecoder::new(headers.iter().map(Vec::as_slice)) else { return };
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
