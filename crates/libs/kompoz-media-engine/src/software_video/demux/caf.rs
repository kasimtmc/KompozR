//! (stage 21) Apple's Core Audio Format (`caff`): the `desc` chunk's format — linear PCM (integers of either
//! endianness, floats), µ-law and A-law, read in pieces of about 20 ms as a WAV's; ALAC with its magic cookie
//! (`kuki`), its packets from the packet table (`pakt`: their sizes, the frames that are valid), one a frame —, then
//! the `data` chunk (its size −1: to the file's end). A seek goes to the packet (or PCM frame) of its time. Another
//! format lists its track, not playable.

use super::wav::Wav;
use super::{Container, Demuxed, Reader, SoundStream, Source};
use crate::software_video::CodedFrame;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::{PcmFormat, SoundCodec};

/// The most packets a packet table is read for (a day of ALAC at 384 kHz in frames of 4096).
const MAX_PACKETS: u64 = 1 << 23;

/// A CAF file's reader: PCM in pieces, or packets.
pub(super) enum Caf {
    Pcm(Wav),
    Packets(Packets),
}

/// Packets of a constant number of frames (ALAC's), where each starts and how long it is.
pub(super) struct Packets {
    /// (start, length) of each.
    packets: Vec<(u64, u32)>,
    frames_per_packet: u64,
    rate: u32,
    next: usize,
}

/// The packet table's sizes: variable-length integers (7 bits a byte, the high bit set on all but the last).
fn varints(b: &[u8], count: u64) -> Vec<u64> {
    let mut out = Vec::with_capacity(count.min(MAX_PACKETS) as usize);
    let mut v = 0u64;
    for &x in b {
        if out.len() as u64 >= count {
            break;
        }
        v = (v << 7) | u64::from(x & 0x7F);
        if x & 0x80 == 0 {
            out.push(v);
            v = 0;
        } else if v >> 50 != 0 {
            break;
        }
    }
    out
}

impl Caf {
    pub(super) fn open(source: &mut Source) -> Option<(Caf, Demuxed)> {
        let mut at = 8u64;
        let (mut desc, mut cookie, mut table, mut data) = (None, Vec::new(), None, None);
        for _ in 0..1024 {
            let h = source.read(at, 12);
            if h.len() < 12 {
                break;
            }
            let size = i64::from_be_bytes(h[4..12].try_into().ok()?);
            let body = at + 12;
            // (−1: the data chunk runs to the file's end, the last chunk)
            let size = if size < 0 { source.len.saturating_sub(body) } else { size as u64 };
            match &h[..4] {
                b"desc" => desc = Some(source.read(body, 32)),
                b"kuki" => cookie = source.read(body, size.min(1 << 16)),
                b"pakt" => table = Some(source.read(body, size.min(MAX_PACKETS * 10 + 24))),
                // (its edit count first)
                b"data" => data = Some((body + 4, body.saturating_add(size).min(source.len))),
                _ => {}
            }
            at = body.saturating_add(size);
        }
        let desc = desc.filter(|d| d.len() == 32)?;
        let u32at = |o: usize| u32::from_be_bytes(desc[o..o + 4].try_into().unwrap_or([0; 4]));
        let rate = f64::from_be_bytes(desc[..8].try_into().ok()?);
        let rate = if (1.0..1e7).contains(&rate) { rate.round() as u32 } else { 0 };
        let (format, flags, bytes_per_packet) = (&desc[8..12], u32at(12), u64::from(u32at(16)));
        let (frames_per_packet, channels, bits) = (u64::from(u32at(20)), u32at(24) as usize, u32at(28));
        let (start, end) = data?;
        let bits8 = u8::try_from(bits).unwrap_or(0);
        let pcm = match format {
            b"lpcm" if flags & 1 != 0 => Some(PcmFormat::Float { bits: bits8, big_endian: flags & 2 == 0 }),
            // (CAF's integers are signed, as the format's flag says on Apple's side; their bytes the packet's
            // over its channels, so a 24-bit sample in 4 is kept so)
            b"lpcm" => {
                let bytes = (bytes_per_packet / channels.max(1) as u64).clamp(1, 4) as u8;
                Some(PcmFormat::Int { bits: bits8.min(bytes * 8), bytes, big_endian: flags & 2 == 0, signed: true })
            }
            b"ulaw" => Some(PcmFormat::MuLaw),
            b"alaw" => Some(PcmFormat::ALaw),
            _ => None,
        }
        .filter(|f| f.valid() && channels > 0 && rate > 0);
        if let Some(f) = pcm {
            let frame = (f.bytes() * channels) as u64;
            let frames = (end - start.min(end)) / frame;
            let stream = SoundStream {
                id: 1,
                codec: Some(SoundCodec::Pcm(f)),
                config: Vec::new(),
                rate,
                channels,
                end_us: None,
            };
            let demuxed = super::sound_file(Container::Caf, stream, super::samples_us(frames, u64::from(rate)));
            return Some((Caf::Pcm(Wav::pieces(start, end, frame, rate)), demuxed));
        }
        let alac = format == b"alac" && frames_per_packet > 0 && rate > 0 && !cookie.is_empty();
        // (the packet table: packets, valid frames, priming and remainder frames, then each packet's size)
        let mut packets = Vec::new();
        let mut valid = None;
        if let Some(t) = table.filter(|t| t.len() >= 24 && alac) {
            let count = u64::try_from(i64::from_be_bytes(t[..8].try_into().ok()?)).unwrap_or(0).min(MAX_PACKETS);
            valid = u64::try_from(i64::from_be_bytes(t[8..16].try_into().ok()?)).ok();
            let mut place = start;
            for len in varints(&t[24..], count) {
                let Ok(len) = u32::try_from(len) else { break };
                if place.saturating_add(u64::from(len)) > end {
                    break;
                }
                packets.push((place, len));
                place += u64::from(len);
            }
        }
        let total = valid.unwrap_or(packets.len() as u64 * frames_per_packet);
        let stream = SoundStream {
            id: 1,
            codec: alac.then_some(SoundCodec::Alac),
            config: cookie,
            rate,
            channels,
            end_us: valid.map(|v| super::samples_us(v, u64::from(rate))),
        };
        let mut demuxed = super::sound_file(Container::Caf, stream, super::samples_us(total, u64::from(rate)));
        if !alac {
            demuxed.tracks[0].mime =
                std::str::from_utf8(format).ok().and_then(crate::codec_mime::of_codec).map(str::to_string);
        }
        Some((Caf::Packets(Packets { packets, frames_per_packet: frames_per_packet.max(1), rate, next: 0 }), demuxed))
    }
}

impl Reader for Caf {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        match self {
            Caf::Pcm(w) => w.next(source),
            Caf::Packets(p) => {
                let Some(&(at, len)) = p.packets.get(p.next) else { return SourceNext::End };
                let data = source.read(at, u64::from(len));
                if data.len() < len as usize {
                    return SourceNext::End;
                }
                let pts_us = super::samples_us(p.next as u64 * p.frames_per_packet, u64::from(p.rate));
                p.next += 1;
                SourceNext::Frame(CodedFrame { pts_us, key: true, data, t35: None })
            }
        }
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        match self {
            Caf::Pcm(w) => w.seek(source, us),
            Caf::Packets(p) => {
                let frame = (i128::from(us.max(0)) * i128::from(p.rate) / 1_000_000) as u64;
                p.next = usize::try_from(frame / p.frames_per_packet).unwrap_or(usize::MAX).min(p.packets.len());
                Some(super::samples_us(p.next as u64 * p.frames_per_packet, u64::from(p.rate)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn packet_sizes_are_read_as_caf_writes_them() {
        assert_eq!(super::varints(&[0x05, 0x81, 0x00, 0xFF, 0x7F, 0x80], 10), [5, 128, 16383]);
        assert_eq!(super::varints(&[0x05, 0x06, 0x07], 2), [5, 6]);
        // (an endless one ends)
        assert_eq!(super::varints(&[0xFF; 20], 1), Vec::<u64>::new());
    }
}
