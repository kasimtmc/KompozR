//! KompozR's VP9 decoder on an IVF file's frames: any frames decode or fail, never a panic. The IVF header's unused
//! bytes (28..32) pick how: on the caller's thread, tile threads, or frame-parallel (frames held back, tagged).
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_vpx::Vp9Decoder;
use kompoz_vpx::ivf::IvfReader;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(reader) = IvfReader::new(data) else { return };
    let mut decoder = match data[28] % 3 {
        0 => Vp9Decoder::with_threads(1),
        1 => Vp9Decoder::with_threads(2),
        _ => Vp9Decoder::with_frame_parallel(2),
    };
    for (i, frame) in reader.take(MAX_PACKETS).enumerate() {
        let Ok(frame) = frame else { break };
        let _ = decoder.decode_tagged(frame.data, i as i64);
    }
    while decoder.flush_tagged().is_some() {}
});
