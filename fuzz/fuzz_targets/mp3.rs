//! KompozR's MP3 decoder (MPEG-1, 2 and 2.5 Layers I, II and III; the Xing/LAME and VBRI headers) on a stream: frame
//! after frame where a header is found (a byte on where none is), free format included; never a panic.
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_mp3::{FrameHeader, Mp3Decoder, VbrInfo};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut decoder = Mp3Decoder::new();
    let mut out = Vec::new();
    let (mut at, mut frames) = (0, 0);
    while at + 4 <= data.len() && frames < MAX_PACKETS {
        let Some(header) = FrameHeader::parse(&data[at..]) else {
            at += 1;
            continue;
        };
        let len = match header.frame_len {
            0 => FrameHeader::free_format_len(&data[at..]).unwrap_or(data.len() - at),
            n => n,
        };
        let frame = &data[at..(at + len.max(4)).min(data.len())];
        if frames == 0 {
            let _ = VbrInfo::parse(frame);
        }
        let _ = decoder.decode(frame, &mut out);
        out.clear();
        at += len.max(1);
        frames += 1;
    }
});
