//! KompozR's VP8 decoder on an IVF file's frames (WebM's and MP4's are the same frames): any frames decode or fail,
//! never a panic. The IVF header's unused bytes (28..32) pick the threads (one; two, the rows' hand-offs), so the
//! threaded paths are fuzzed too.
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_vpx::Vp8Decoder;
use kompoz_vpx::ivf::IvfReader;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(reader) = IvfReader::new(data) else { return };
    let threads = if data[28] & 1 == 0 { 1 } else { 2 };
    let mut decoder = Vp8Decoder::with_threads(threads);
    for frame in reader.take(MAX_PACKETS) {
        let Ok(frame) = frame else { break };
        let _ = decoder.decode(frame.data);
    }
    let _ = decoder.flush();
});
