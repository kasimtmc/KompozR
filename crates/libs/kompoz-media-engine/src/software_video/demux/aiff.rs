//! (stage 21) AIFF and AIFF-C files (`FORM` `AIFF` / `AIFC`): the `COMM` chunk's format — AIFF's big-endian
//! integers of 1 to 32 bits (8-bit signed, as AIFF has them; fewer bits than their bytes left-justified), AIFF-C's
//! compression types `NONE`, `twos`, `sowt` (little-endian), `raw ` (8-bit unsigned), `in24`/`in32` and their
//! little-endian `42ni`/`23ni`, `fl32`/`FL32` and `fl64`/`FL64` floats, `ulaw`/`ULAW` and `alaw`/`ALAW` —, then the
//! `SSND` chunk read in pieces of about 20 ms; a seek goes straight to the frame of its time. A compression type
//! this doesn't decode lists its track, not playable.

use super::wav::Wav;
use super::{Container, Demuxed, SoundStream, Source};
use crate::software_video::sound::{PcmFormat, SoundCodec};

pub(super) struct Aiff;

/// An 80-bit IEEE 754 extended float (AIFF's sample rate) as an integer rate; none for one no `u32` holds.
fn extended(b: &[u8]) -> Option<u32> {
    let exponent = i32::from(u16::from_be_bytes([*b.first()?, *b.get(1)?]) & 0x7FFF);
    let mantissa = u64::from_be_bytes(b.get(2..10)?.try_into().ok()?);
    if mantissa == 0 || b[0] & 0x80 != 0 {
        return None;
    }
    let shift = exponent - 16383 - 63;
    let rate = if shift >= 0 {
        if shift > 0 && mantissa.leading_zeros() < shift as u32 {
            return None;
        }
        mantissa << shift
    } else if shift > -64 {
        // (rounded to the nearest: 44100.0 is exact, a rate like 11025.0001 isn't kept as such)
        (mantissa >> (-shift - 1)).div_ceil(2)
    } else {
        0
    };
    u32::try_from(rate).ok().filter(|r| *r > 0)
}

/// The codec of AIFF-C's compression type (AIFF's: `NONE`) for samples of `bits`.
fn codec_of(compression: &[u8], bits: u8) -> Option<SoundCodec> {
    let int = |bits: u8, big_endian: bool, signed: bool| PcmFormat::Int {
        bits,
        bytes: bits.div_ceil(8),
        big_endian,
        signed: signed || bits > 8,
    };
    let format = match compression {
        b"NONE" | b"twos" => int(bits, true, true),
        b"sowt" => int(bits, false, true),
        b"raw " => int(8, true, false),
        b"in24" => int(24, true, true),
        b"42ni" => int(24, false, true),
        b"in32" => int(32, true, true),
        b"23ni" => int(32, false, true),
        b"fl32" | b"FL32" => PcmFormat::Float { bits: 32, big_endian: true },
        b"fl64" | b"FL64" => PcmFormat::Float { bits: 64, big_endian: true },
        b"ulaw" | b"ULAW" => PcmFormat::MuLaw,
        b"alaw" | b"ALAW" => PcmFormat::ALaw,
        _ => return None,
    };
    format.valid().then_some(SoundCodec::Pcm(format))
}

impl Aiff {
    pub(super) fn open(source: &mut Source) -> Option<(Wav, Demuxed)> {
        let aifc = source.read(8, 4) == b"AIFC";
        let end = source.len.min(8 + u64::from(u32::from_be_bytes(source.read(4, 4).try_into().ok()?)));
        let mut at = 12u64;
        let mut comm = None;
        let mut data = None;
        for _ in 0..1024 {
            let h = source.read(at, 8);
            if h.len() < 8 || at >= end {
                break;
            }
            let size = u64::from(u32::from_be_bytes(h[4..8].try_into().ok()?));
            match &h[..4] {
                b"COMM" => comm = Some(source.read(at + 8, size.min(256))),
                b"SSND" => {
                    // (the offset of the first frame past the chunk's 8 bytes of offset and block size)
                    let offset = u64::from(u32::from_be_bytes(source.read(at + 8, 4).try_into().ok()?));
                    let start = at + 16 + offset;
                    data = Some((start, (at + 8).saturating_add(size).min(source.len).max(start)));
                }
                _ => {}
            }
            at = at + 8 + size + (size & 1);
        }
        let comm = comm?;
        if comm.len() < 18 {
            return None;
        }
        let channels = usize::from(u16::from_be_bytes([comm[0], comm[1]]));
        let frames = u64::from(u32::from_be_bytes(comm[2..6].try_into().ok()?));
        let bits = u8::try_from(u16::from_be_bytes([comm[6], comm[7]])).unwrap_or(0);
        let rate = extended(&comm[8..18]).unwrap_or(0);
        let compression = if aifc { comm.get(18..22).unwrap_or(b"????") } else { b"NONE" };
        let codec = codec_of(compression, bits).filter(|_| channels > 0 && rate > 0);
        let (start, stop) = data.unwrap_or((end, end));
        let frame = codec.map_or(1, |c| match c {
            SoundCodec::Pcm(f) => (f.bytes() * channels.max(1)) as u64,
            _ => 1,
        });
        // (the frames COMM says, no more than SSND holds)
        let stop = stop.min(start.saturating_add(frames.saturating_mul(frame)));
        let stream = SoundStream { id: 1, codec, config: Vec::new(), rate, channels, end_us: None };
        let mut demuxed = super::sound_file(Container::Aiff, stream, super::samples_us(frames, u64::from(rate)));
        if codec.is_none() {
            demuxed.tracks[0].mime = None;
        }
        Some((Wav::pieces(start, stop, frame, rate), demuxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_as_aiff_writes_them() {
        // (44100 and 48000 Hz, 8 kHz, 352.8 kHz)
        for (b, rate) in [
            ([0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0], Some(44_100)),
            ([0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0], Some(48_000)),
            ([0x40, 0x0B, 0xFA, 0, 0, 0, 0, 0, 0, 0], Some(8_000)),
            ([0x40, 0x11, 0xAC, 0x44, 0, 0, 0, 0, 0, 0], Some(352_800)),
            ([0xC0, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0], None),
            ([0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], None),
            ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0], None),
        ] {
            assert_eq!(extended(&b), rate, "{b:x?}");
        }
        assert_eq!(
            codec_of(b"NONE", 8),
            Some(SoundCodec::Pcm(PcmFormat::Int { bits: 8, bytes: 1, big_endian: true, signed: true }))
        );
        assert_eq!(codec_of(b"ima4", 16), None);
    }
}
