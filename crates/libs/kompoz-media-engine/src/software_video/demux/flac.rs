//! FLAC files (RFC 9639): the metadata blocks (STREAMINFO, the seek table; pictures and the rest passed over), then
//! frames one after another, each found by its sync code and checked header (the next frame's start ends it). A seek
//! goes to the seek table's point before its target, else is found by bisection over the frames' sample numbers.

use super::{Container, Demuxed, DemuxedTrack, Reader, SoundStream, Source};
use crate::software_video::CodedFrame;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::SoundCodec;
use crate::types::TrackType;

/// How much is read at a time when looking for frames.
const CHUNK: u64 = 256 << 10;
/// The largest frame read (RFC 9639: a frame of 65535 samples of 8 channels of 32 bits is ~2 MiB).
const MAX_FRAME: usize = 4 << 20;

/// STREAMINFO's fields this reader needs.
#[derive(Clone, Copy, Debug, Default)]
struct Info {
    rate: u32,
    channels: usize,
    total: u64,
    /// The fixed block size (min == max), for frame numbers.
    block: u32,
}

fn info_of(b: &[u8]) -> Option<Info> {
    if b.len() < 18 {
        return None;
    }
    let rate = (u32::from(b[10]) << 12) | (u32::from(b[11]) << 4) | (u32::from(b[12]) >> 4);
    let channels = usize::from((b[12] >> 1) & 7) + 1;
    let total = ((u64::from(b[13]) & 15) << 32) | u64::from(u32::from_be_bytes(b[14..18].try_into().ok()?));
    let (min, max) = (u16::from_be_bytes([b[0], b[1]]), u16::from_be_bytes([b[2], b[3]]));
    Some(Info { rate, channels, total, block: if min == max { u32::from(min) } else { 0 } })
}

/// A frame header at the start of `b`: (its first sample, its block size), the header's CRC-8 checked.
fn frame_header(b: &[u8], info: &Info) -> Option<(u64, u32)> {
    if b.len() < 6 || b[0] != 0xFF || b[1] & 0xFE != 0xF8 {
        return None;
    }
    let variable = b[1] & 1 != 0;
    let block_code = b[2] >> 4;
    let rate_code = b[2] & 15;
    if rate_code == 15 || b[3] >> 4 >= 11 || b[3] & 1 != 0 || (b[3] >> 1) & 7 == 3 || (b[3] >> 1) & 7 == 7 {
        return None;
    }
    // (the coded number: UTF-8-like, up to 7 bytes)
    let lead = b[4];
    let n = lead.leading_ones() as usize;
    if n == 1 || n > 7 {
        return None;
    }
    let mut number = if n == 0 { u64::from(lead) } else { u64::from(lead) & (0x7F >> n) };
    let mut at = 5;
    for _ in 1..n.max(1) {
        let c = *b.get(at)?;
        if c & 0xC0 != 0x80 {
            return None;
        }
        number = (number << 6) | u64::from(c & 0x3F);
        at += 1;
    }
    let block = match block_code {
        0 => return None,
        1 => 192,
        2..=5 => 576 << (block_code - 2),
        6 => {
            at += 1;
            u32::from(*b.get(at - 1)?) + 1
        }
        7 => {
            at += 2;
            u32::from(u16::from_be_bytes([*b.get(at - 2)?, *b.get(at - 1)?])) + 1
        }
        _ => 256 << (block_code - 8),
    };
    at += match rate_code {
        12 => 1,
        13 | 14 => 2,
        _ => 0,
    };
    let crc = *b.get(at)?;
    if crc8(&b[..at]) != crc {
        return None;
    }
    let first = if variable { number } else { number * u64::from(if info.block > 0 { info.block } else { block }) };
    Some((first, block))
}

fn crc8(b: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &x in b {
        crc ^= x;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x07 } else { crc << 1 };
        }
    }
    crc
}

pub(super) struct Flac {
    info: Info,
    /// Where the first frame starts.
    first: u64,
    /// The seek table: (sample, offset from the first frame).
    seek_table: Vec<(u64, u64)>,
    at: u64,
}

impl Flac {
    pub(super) fn open(source: &mut Source) -> Option<(Flac, Demuxed)> {
        let mut at = 4u64;
        let mut config = b"fLaC".to_vec();
        let mut info = None;
        let mut seek_table = Vec::new();
        for _ in 0..1024 {
            let h = source.read(at, 4);
            if h.len() < 4 {
                return None;
            }
            let kind = h[0] & 0x7F;
            let len = u64::from(u32::from_be_bytes([0, h[1], h[2], h[3]]));
            match kind {
                0 => {
                    let body = source.read(at + 4, len);
                    info = Some(info_of(&body)?);
                    // (the decoder's configuration: STREAMINFO alone, marked the last block)
                    config.extend([0x80, h[1], h[2], h[3]]);
                    config.extend(&body);
                }
                3 => {
                    let body = source.read(at + 4, len.min(1 << 20));
                    for p in body.as_chunks::<18>().0 {
                        let sample = u64::from_be_bytes(p[..8].try_into().ok()?);
                        if sample != u64::MAX {
                            seek_table.push((sample, u64::from_be_bytes(p[8..16].try_into().ok()?)));
                        }
                    }
                }
                _ => {}
            }
            at += 4 + len;
            if h[0] & 0x80 != 0 {
                break;
            }
        }
        let info = info?;
        seek_table.sort_unstable();
        let duration_us =
            if info.rate > 0 { (u128::from(info.total) * 1_000_000 / u128::from(info.rate)) as i64 } else { 0 };
        let track = DemuxedTrack {
            id: 1,
            kind: TrackType::AUDIO,
            mime: Some("audio/flac".into()),
            language: None,
            label: None,
            width: 0,
            height: 0,
            default: true,
        };
        let stream = SoundStream {
            id: 1,
            codec: Some(SoundCodec::Flac),
            config,
            rate: info.rate,
            channels: info.channels,
            end_us: (info.total > 0).then_some(duration_us),
        };
        let demuxed = Demuxed {
            container: Container::Flac,
            webm: false,
            tracks: vec![track],
            video: None,
            sound: vec![stream],
            duration_us,
        };
        Some((Flac { info, first: at, seek_table, at }, demuxed))
    }

    fn us(&self, sample: u64) -> i64 {
        (u128::from(sample) * 1_000_000 / u128::from(self.info.rate.max(1))) as i64
    }

    /// The next frame's start at or after `at` (its place, first sample).
    fn find(&self, source: &mut Source, mut at: u64) -> Option<(u64, u64)> {
        while at < source.len {
            let chunk = source.read(at, CHUNK);
            // (16 bytes or fewer hold no header to look at, and would move `at` on by nothing)
            if chunk.len() <= 16 {
                return None;
            }
            for i in 0..chunk.len() - 16 {
                if chunk[i] == 0xFF
                    && chunk[i + 1] & 0xFE == 0xF8
                    && let Some((first, _)) = frame_header(&chunk[i..], &self.info)
                {
                    return Some((at + i as u64, first));
                }
            }
            at += chunk.len() as u64 - 16;
        }
        None
    }
}

impl Reader for Flac {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        let Some((start, first)) = self.find(source, self.at) else { return SourceNext::End };
        // (the frame ends where the next one starts: a header after it whose first sample follows on)
        let mut data = Vec::new();
        let mut at = start;
        loop {
            let chunk = source.read(at, CHUNK);
            let had = data.len();
            data.extend_from_slice(&chunk);
            let from = had.saturating_sub(16).max(2);
            let mut end = None;
            if data.len() > 16 {
                for i in from..data.len() - 16 {
                    if data[i] == 0xFF
                        && data[i + 1] & 0xFE == 0xF8
                        && let Some((next, _)) = frame_header(&data[i..], &self.info)
                        && next > first
                    {
                        end = Some(i);
                        break;
                    }
                }
            }
            if let Some(end) = end {
                data.truncate(end);
                break;
            }
            if chunk.len() < CHUNK as usize || data.len() > MAX_FRAME {
                break;
            }
            at += chunk.len() as u64;
        }
        self.at = start + data.len() as u64;
        SourceNext::Frame(CodedFrame { pts_us: self.us(first), key: true, data, t35: None })
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        let target = (i128::from(us.max(0)) * i128::from(self.info.rate) / 1_000_000) as u64;
        // (the seek table's point before the target, else bisection over the frames' first samples)
        let (mut lo, mut hi) = (self.first, source.len);
        if let Some(&(_, offset)) = self.seek_table.iter().rev().find(|p| p.0 <= target) {
            lo = self.first.saturating_add(offset);
        }
        for _ in 0..40 {
            if hi <= lo.saturating_add(CHUNK) {
                break;
            }
            let mid = lo + (hi - lo) / 2;
            match self.find(source, mid) {
                Some((at, first)) if first <= target && at < hi => lo = at,
                _ => hi = mid,
            }
        }
        // (frames from `lo` on until the one holding the target)
        let mut at = lo;
        let mut time = 0;
        for _ in 0..100_000 {
            let Some((place, first)) = self.find(source, at) else { break };
            let Some((_, block)) = frame_header(&source.read(place, 16), &self.info) else { break };
            if first.saturating_add(u64::from(block)) > target {
                at = place;
                time = first;
                break;
            }
            at = place + 1;
        }
        self.at = at;
        Some(self.us(time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_headers_are_checked() {
        // (fixed block size, 4096 samples (code 12), rate from STREAMINFO, stereo, 16 bits, frame 2)
        let mut h = vec![0xFF, 0xF8, 0xC0, 0x18, 0x02];
        h.push(crc8(&h));
        let info = Info { rate: 44100, channels: 2, total: 0, block: 4096 };
        assert_eq!(frame_header(&h, &info), Some((8192, 4096)));
        h[5] ^= 1;
        assert_eq!(frame_header(&h, &info), None);
    }

    /// (Found by fuzzing, `media_demux`) The last 16 bytes of a file, or a file of 16 bytes after its metadata, end
    /// the search for a frame: it used to read them again and again for ever.
    #[test]
    fn the_last_16_bytes_end_the_search() {
        let info = Info { rate: 44100, channels: 2, total: 0, block: 4096 };
        let flac = Flac { info, first: 0, seek_table: vec![(0, u64::MAX)], at: 0 };
        for len in [0, 15, 16, 17, 40] {
            let mut source = Source::new(Box::new(super::super::OwnedBytes(vec![0; len])));
            assert_eq!(flac.find(&mut source, 0), None);
            assert_eq!(flac.find(&mut source, len.saturating_sub(16) as u64), None);
        }
        // (a seek table's offset as far as a u64 goes)
        let mut flac = flac;
        let mut source = Source::new(Box::new(super::super::OwnedBytes(vec![0; 64])));
        assert_eq!(flac.seek(&mut source, 1_000_000), Some(0));
    }
}
