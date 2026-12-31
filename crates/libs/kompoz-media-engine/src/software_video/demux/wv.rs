//! (stage 21) WavPack's own files (`.wv`, WavPack 4 and 5): blocks one after another, each with its 32-byte
//! `wvpk` header; a packet is the blocks of one sample range, from the one marked initial to the one marked final
//! (a stereo pair or a mono channel each: a multichannel file's several), timed by the header's sample index. The
//! rate is the header's (or its `ID_SAMPLE_RATE` sub-block's), the channels its `ID_CHANNEL_INFO`'s (or the blocks'
//! count), the length its total samples. A seek is found by bisection over the blocks' sample indices. A hybrid
//! file plays as its lossy part (its `.wvc` correction file isn't read); a DSD one (WavPack 5's) lists its track,
//! not playable.

use super::{Container, Demuxed, Reader, SoundStream, Source};
use crate::software_video::CodedFrame;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::SoundCodec;

/// The largest block read (WavPack's blocks are at most 1 MiB; a packet of 8 channels several of them).
const MAX_BLOCK: u32 = 1 << 20;
/// How far ahead the next block is looked for past damage.
const SEARCH: u64 = 1 << 20;
const INITIAL: u32 = 0x800;
const FINAL: u32 = 0x1000;
const DSD: u32 = 0x8000_0000;
const RATES: [u32; 15] =
    [6000, 8000, 9600, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000, 192000];

/// A block header's fields this reader needs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Header {
    /// The whole block's bytes (`ckSize` + 8).
    len: u32,
    index: u64,
    total: Option<u64>,
    samples: u32,
    flags: u32,
}

fn header(b: &[u8]) -> Option<Header> {
    if b.len() < 32 || &b[..4] != b"wvpk" {
        return None;
    }
    let u32at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let size = u32at(4);
    let version = u16::from_le_bytes([b[8], b[9]]);
    if !(24..=MAX_BLOCK).contains(&size) || size & 1 != 0 || !(0x402..=0x410).contains(&version) {
        return None;
    }
    let total = (u32at(12) != u32::MAX).then(|| (u64::from(b[11]) << 32) + u64::from(u32at(12)) - u64::from(b[11]));
    Some(Header {
        len: size + 8,
        index: (u64::from(b[10]) << 32) | u64::from(u32at(16)),
        total,
        samples: u32at(20),
        flags: u32at(24),
    })
}

/// The sub-blocks of a block (its bytes after the header): (function id, bytes).
fn sub_blocks(mut b: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    std::iter::from_fn(move || {
        let (&id, rest) = b.split_first()?;
        let (words, head) = if id & 0x80 != 0 {
            (usize::from(*rest.first()?) | usize::from(*rest.get(1)?) << 8 | usize::from(*rest.get(2)?) << 16, 4)
        } else {
            (usize::from(*rest.first()?), 2)
        };
        let len = (words * 2).saturating_sub(usize::from(id & 0x40 != 0));
        let body = b.get(head..head + len)?;
        b = b.get(head + words * 2..).unwrap_or(&[]);
        Some((id & 0x3F, body))
    })
}

pub(super) struct WavPack {
    rate: u32,
    /// Where the first block is, where the next packet is read from.
    first: u64,
    at: u64,
}

impl WavPack {
    pub(super) fn open(source: &mut Source) -> Option<(WavPack, Demuxed)> {
        let first = header(&source.read(0, 32))?;
        // (the first packet's blocks: the rate and channels, from the first one with sound)
        let (mut rate, mut channels, mut mask_channels) = (0, 0usize, None::<usize>);
        let mut at = 0u64;
        let mut flags = first.flags;
        for _ in 0..64 {
            let Some(h) = header(&source.read(at, 32)) else { break };
            let body = source.read(at + 32, u64::from(h.len - 32));
            if h.flags & INITIAL != 0 {
                (channels, flags) = (0, h.flags);
            }
            channels += if h.flags & 4 != 0 { 1 } else { 2 };
            let index = ((h.flags >> 23) & 15) as usize;
            rate = RATES.get(index).copied().unwrap_or(0);
            for (id, b) in sub_blocks(&body) {
                match id {
                    // (ID_SAMPLE_RATE: 3 or 4 bytes)
                    0x27 if b.len() >= 3 => {
                        rate = u32::from_le_bytes([b[0], b[1], b[2], *b.get(3).unwrap_or(&0)]);
                    }
                    // (ID_CHANNEL_INFO: the count first; WavPack 5's of more than 255 another way, kept as counted)
                    0x0D if !b.is_empty() => mask_channels = Some(usize::from(b[0])).filter(|c| *c > 0),
                    _ => {}
                }
            }
            at += u64::from(h.len);
            if h.flags & FINAL != 0 && h.samples > 0 {
                break;
            }
        }
        let channels = mask_channels.unwrap_or(channels);
        let playable = flags & DSD == 0 && rate > 0 && channels > 0;
        let total = first.total.unwrap_or(0);
        let stream = SoundStream {
            id: 1,
            codec: playable.then_some(SoundCodec::WavPack),
            config: Vec::new(),
            rate,
            channels,
            end_us: first.total.map(|t| super::samples_us(t, u64::from(rate))),
        };
        let mut demuxed = super::sound_file(Container::WavPack, stream, super::samples_us(total, u64::from(rate)));
        demuxed.tracks[0].mime = Some(SoundCodec::WavPack.mime().into());
        Some((WavPack { rate, first: 0, at: 0 }, demuxed))
    }

    /// The next initial block at or after `at`: its place and header.
    fn find(&self, source: &mut Source, at: u64) -> Option<(u64, Header)> {
        let mut from = at;
        while from < source.len && from < at.saturating_add(SEARCH) {
            let chunk = source.read(from, 64 << 10);
            if chunk.len() < 32 {
                return None;
            }
            for i in 0..chunk.len() - 31 {
                if chunk[i] == b'w'
                    && let Some(h) = header(&chunk[i..])
                    && h.flags & INITIAL != 0
                {
                    return Some((from + i as u64, h));
                }
            }
            from += chunk.len() as u64 - 31;
        }
        None
    }
}

impl Reader for WavPack {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        let Some((start, first)) = self.find(source, self.at) else { return SourceNext::End };
        // (the blocks to the final one, each the length its header says; a packet past 8 MiB is a damaged one's)
        let mut data = Vec::new();
        let mut at = start;
        let mut h = first;
        loop {
            let block = source.read(at, u64::from(h.len));
            if block.len() < h.len as usize {
                return SourceNext::End;
            }
            data.extend_from_slice(&block);
            at += u64::from(h.len);
            if h.flags & FINAL != 0 || data.len() > 8 << 20 {
                break;
            }
            match header(&source.read(at, 32)) {
                Some(next) if next.flags & INITIAL == 0 && next.index == first.index => h = next,
                _ => break,
            }
        }
        self.at = at;
        let pts_us = super::samples_us(first.index, u64::from(self.rate));
        SourceNext::Frame(CodedFrame { pts_us, key: true, data, t35: None })
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        let target = (i128::from(us.max(0)) * i128::from(self.rate) / 1_000_000) as u64;
        // (bisection over the blocks' places: the last packet starting at or before the target)
        let (mut lo, mut hi) = (self.first, source.len);
        let mut best = self.find(source, self.first);
        for _ in 0..48 {
            if hi <= lo + 64 {
                break;
            }
            let mid = lo + (hi - lo) / 2;
            match self.find(source, mid) {
                Some((place, h)) if place < hi && h.index <= target => {
                    best = Some((place, h));
                    lo = place + 1;
                }
                _ => hi = mid,
            }
        }
        // (then on from there to the packet holding the target)
        let (mut place, mut h) = best?;
        for _ in 0..4096 {
            if h.index + u64::from(h.samples) > target {
                break;
            }
            match self.find(source, place + u64::from(h.len)) {
                Some((p, n)) if n.index > h.index && n.index <= target => (place, h) = (p, n),
                _ => break,
            }
        }
        self.at = place;
        Some(super::samples_us(h.index, u64::from(self.rate)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_blocks_are_walked() {
        // (a small one of 2 words, an odd-sized one, a large one; then a truncated one ends it)
        let mut b = vec![0x27, 2, 0x44, 0xAC, 0, 0];
        b.extend([0x4D, 1, 7, 0]);
        b.extend([0x8A, 1, 0, 0, 1, 2]);
        b.extend([0x05, 9, 1]);
        let subs: Vec<(u8, &[u8])> = sub_blocks(&b).collect();
        assert_eq!(subs, [(0x27, &[0x44, 0xAC, 0, 0][..]), (0x0D, &[7][..]), (0x0A, &[1, 2][..])]);
        let mut h = b"wvpk".to_vec();
        h.extend(24u32.to_le_bytes());
        h.extend(0x410u16.to_le_bytes());
        h.extend([0, 0]);
        h.extend(u32::MAX.to_le_bytes());
        h.extend(4096u32.to_le_bytes());
        h.extend(1024u32.to_le_bytes());
        h.extend((INITIAL | FINAL).to_le_bytes());
        h.extend(0u32.to_le_bytes());
        assert_eq!(
            header(&h),
            Some(Header { len: 32, index: 4096, total: None, samples: 1024, flags: INITIAL | FINAL })
        );
        h[8] = 0x30;
        assert_eq!(header(&h), None);
    }
}
