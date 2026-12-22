//! KompozR's AV1 decoder (rav1d's Rust, without dav1d's assembly) on an IVF file's temporal units, or on a raw OBU
//! stream given whole: any data decodes or fails, never a panic or undefined behaviour (ASan watches its unsafe
//! code). One thread, small frames (a larger one is an error, as a player's limit makes it) and a few temporal units
//! (a key frame and the frames after it: decoded with AddressSanitizer and debug assertions, a conformance stream's
//! 64 took 20 s), so a run stays quick.
#![no_main]

use kompoz_av1::{Av1Decoder, Av1DecoderSettings};
use kompoz_vpx::ivf::IvfReader;
use libfuzzer_sys::fuzz_target;

/// The most temporal units one input gives the decoder.
const MAX_UNITS: usize = 6;

fuzz_target!(|data: &[u8]| {
    let settings = Av1DecoderSettings {
        threads: 1,
        max_frame_delay: 1,
        frame_size_limit: 512 * 512,
        output_invisible_frames: data.len() % 2 == 1,
        ..Av1DecoderSettings::default()
    };
    let Ok(mut decoder) = Av1Decoder::new(settings) else { return };
    let units: Vec<&[u8]> = match IvfReader::new(data) {
        Ok(reader) => reader.take(MAX_UNITS).map_while(Result::ok).map(|f| f.data).collect(),
        Err(_) => vec![data],
    };
    for (i, unit) in units.into_iter().enumerate() {
        if decoder.send_data(unit, i as i64).is_err() {
            continue;
        }
        while let Ok(Some(_)) = decoder.get_picture() {}
    }
    decoder.drain();
    while let Ok(Some(_)) = decoder.get_picture() {}
});
