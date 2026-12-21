//! KompozR's Vorbis decoder on an Ogg Vorbis file: its three headers (the setup's codebooks, floors, residues,
//! mappings), then its audio packets, any of them damaged; never a panic. The bytes as Matroska's Xiph-laced
//! headers too. (Under cargo-fuzz the Ogg reader lets a page's wrong CRC through.)
#![no_main]

use kompoz_fuzz::MAX_PACKETS;
use kompoz_theora::ogg::OggReader;
use kompoz_vorbis::VorbisDecoder;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = VorbisDecoder::from_xiph_laced(data);
    let mut ogg = OggReader::new();
    ogg.push(data);
    let mut packets = std::iter::from_fn(|| ogg.next_packet()).map(|p| p.data).take(MAX_PACKETS);
    let (Some(ident), Some(comment), Some(setup)) = (packets.next(), packets.next(), packets.next()) else { return };
    let Ok(mut decoder) = VorbisDecoder::new(&ident, &comment, &setup) else { return };
    let mut out = Vec::new();
    for packet in packets {
        let _ = decoder.packet_block_size(&packet);
        let _ = decoder.decode(&packet, &mut out);
        out.clear();
    }
});
