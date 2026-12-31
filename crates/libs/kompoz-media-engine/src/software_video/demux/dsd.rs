//! (stage 21) DSD files: DSF (`DSD ` `fmt ` `data`: each channel's bits in blocks of its own, 4096 bytes each,
//! the earliest bit the least significant — or the most, as its `fmt ` says) and DSDIFF (`FRM8` `DSD `: `PROP`'s
//! rate, channels and compression, then the `DSD ` chunk's bits, a byte of each channel after another, the earliest
//! bit the most significant). Their packets are the bits as the DSD decoder takes them, interleaved byte by byte and
//! the most significant bit first (a DSF's blocks turned so), timed by their place; a seek goes straight to the
//! block (or piece) of its time. A DSDIFF of DST-compressed bits lists its track, not playable.

use super::wav::Wav;
use super::{Container, Demuxed, Reader, SoundStream, Source};
use crate::software_video::CodedFrame;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::SoundCodec;

pub(super) enum Dsd {
    Dsf(Dsf),
    /// DSDIFF's bits are as the decoder takes them: read in pieces, a frame a byte of each channel.
    Dff(Wav),
}

/// A DSF's blocks.
pub(super) struct Dsf {
    data: u64,
    /// A channel's block, in bytes.
    block: u64,
    channels: usize,
    /// Each channel's bytes of bits (its last block's rest is padding).
    bytes: u64,
    lsb_first: bool,
    rate: u32,
    next: u64,
}

impl Dsd {
    pub(super) fn open(source: &mut Source) -> Option<(Dsd, Demuxed)> {
        if source.read(0, 4) == b"DSD " { Dsd::dsf(source) } else { Dsd::dff(source) }
    }

    fn dsf(source: &mut Source) -> Option<(Dsd, Demuxed)> {
        let header = source.read(0, 28);
        let fmt_at = u64::from_le_bytes(header.get(4..12)?.try_into().ok()?);
        let fmt = source.read(fmt_at, 52);
        if fmt.len() < 52 || &fmt[..4] != b"fmt " {
            return None;
        }
        let u32at = |o: usize| u32::from_le_bytes(fmt[o..o + 4].try_into().unwrap_or([0; 4]));
        let fmt_len = u64::from_le_bytes(fmt[4..12].try_into().ok()?);
        let (format, channels, rate, bits) = (u32at(16), u32at(24) as usize, u32at(28), u32at(32));
        let samples = u64::from_le_bytes(fmt[36..44].try_into().ok()?);
        let block = u64::from(u32at(44));
        let data_at = fmt_at.checked_add(fmt_len)?;
        let d = source.read(data_at, 12);
        if d.len() < 12 || &d[..4] != b"data" || block == 0 || block > 1 << 20 {
            return None;
        }
        let data = data_at + 12;
        let size = u64::from_le_bytes(d[4..12].try_into().ok()?).saturating_sub(12);
        // (the bits there are: as `fmt ` counts them, no more than the data chunk and the file hold)
        let groups = size.min(source.len.saturating_sub(data)) / (block * channels.max(1) as u64);
        let bytes = (samples / 8).min(groups * block);
        let playable = format == 0 && (1..=8).contains(&channels) && matches!(bits, 1 | 8) && rate > 0;
        let stream = SoundStream {
            id: 1,
            codec: playable.then_some(SoundCodec::Dsd),
            config: Vec::new(),
            rate,
            channels,
            end_us: None,
        };
        let mut demuxed = super::sound_file(Container::Dsf, stream, super::samples_us(bytes * 8, u64::from(rate)));
        demuxed.tracks[0].mime = Some(SoundCodec::Dsd.mime().into());
        let dsf = Dsf { data, block, channels: channels.max(1), bytes, lsb_first: bits == 1, rate, next: 0 };
        Some((Dsd::Dsf(dsf), demuxed))
    }

    fn dff(source: &mut Source) -> Option<(Dsd, Demuxed)> {
        let end = source.len.min(12u64.saturating_add(u64::from_be_bytes(source.read(4, 8).try_into().ok()?)));
        let (mut rate, mut channels, mut dst) = (0u32, 0usize, false);
        let mut data = None;
        let mut at = 16u64;
        for _ in 0..1024 {
            let h = source.read(at, 12);
            if h.len() < 12 || at >= end {
                break;
            }
            let size = u64::from_be_bytes(h[4..12].try_into().ok()?);
            let body = at + 12;
            match &h[..4] {
                b"PROP" => {
                    let prop = source.read(body, size.min(1 << 16));
                    let mut p = 4;
                    while p + 12 <= prop.len() {
                        let len = u64::from_be_bytes(prop[p + 4..p + 12].try_into().ok()?);
                        let b = prop.get(p + 12..).unwrap_or(&[]);
                        match &prop[p..p + 4] {
                            b"FS  " if b.len() >= 4 => rate = u32::from_be_bytes(b[..4].try_into().ok()?),
                            b"CHNL" if b.len() >= 2 => channels = usize::from(u16::from_be_bytes([b[0], b[1]])),
                            b"CMPR" => dst = b.get(..4) != Some(b"DSD "),
                            _ => {}
                        }
                        let Some(next) = usize::try_from(len).ok().and_then(|l| (p + 12).checked_add(l + (l & 1)))
                        else {
                            break;
                        };
                        p = next;
                    }
                }
                b"DSD " | b"DST " => {
                    data = Some((body, body.saturating_add(size).min(source.len)));
                    break;
                }
                _ => {}
            }
            at = body.saturating_add(size).saturating_add(size & 1);
        }
        let (start, stop) = data?;
        let playable = !dst && (1..=8).contains(&channels) && rate >= 8;
        let frames = (stop - start) / channels.max(1) as u64;
        let stream = SoundStream {
            id: 1,
            codec: playable.then_some(SoundCodec::Dsd),
            config: Vec::new(),
            rate,
            channels,
            end_us: None,
        };
        let mut demuxed = super::sound_file(Container::Dff, stream, super::samples_us(frames * 8, u64::from(rate)));
        demuxed.tracks[0].mime = Some(if dst { "audio/x-dst" } else { SoundCodec::Dsd.mime() }.into());
        // (a frame a byte of each channel, at an eighth of the bits' rate)
        Some((Dsd::Dff(Wav::pieces(start, stop, channels.max(1) as u64, rate / 8)), demuxed))
    }
}

impl Reader for Dsd {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        let d = match self {
            Dsd::Dff(w) => return w.next(source),
            Dsd::Dsf(d) => d,
        };
        let from = d.next * d.block;
        if from >= d.bytes {
            return SourceNext::End;
        }
        let group = d.block * d.channels as u64;
        let raw = source.read(d.data + d.next * group, group);
        if raw.len() < group as usize {
            return SourceNext::End;
        }
        let valid = (d.bytes - from).min(d.block) as usize;
        let block = d.block as usize;
        let mut data = Vec::with_capacity(valid * d.channels);
        for i in 0..valid {
            for c in 0..d.channels {
                let b = raw[c * block + i];
                data.push(if d.lsb_first { b.reverse_bits() } else { b });
            }
        }
        let pts_us = super::samples_us(from * 8, u64::from(d.rate));
        d.next += 1;
        SourceNext::Frame(CodedFrame { pts_us, key: true, data, t35: None })
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        let d = match self {
            Dsd::Dff(w) => return w.seek(source, us),
            Dsd::Dsf(d) => d,
        };
        let byte = (i128::from(us.max(0)) * i128::from(d.rate) / 8 / 1_000_000) as u64;
        d.next = (byte / d.block).min(d.bytes / d.block);
        Some(super::samples_us(d.next * d.block * 8, u64::from(d.rate)))
    }
}
