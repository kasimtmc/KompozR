//! MPEG audio files (`.mp3`, `.mp2`, `.mp1`): an ID3v2 tag passed over, then frames one after another, each found
//! by its header (a sync word and fields no other frame of the stream differs in) and its length from the header
//! (a free-format stream's from the distance to the next header). The first frame may be a Xing/Info or VBRI frame
//! (no sound): its frame count gives the duration, its table of contents the seeks, LAME's extension the encoder's
//! delay and padding (taken off the start and end, with the decoder's own 529 samples: gapless playback, as
//! mpg123 plays). Without one, a seek goes to the byte its time would be at the stream's bitrate.

use super::{Container, Demuxed, DemuxedTrack, Reader, SoundStream, Source, UNKNOWN_US};
use crate::software_video::CodedFrame;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::SoundCodec;
use crate::types::TrackType;

/// The decoder's own delay (the synthesis filterbank's and the IMDCT's overlap), in samples.
const DECODER_DELAY: i64 = 529;
/// How far into the file the first frame is looked for.
const SEARCH: u64 = 256 << 10;

/// A frame header's fields this reader needs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Header {
    /// 1 (MPEG-1), 2 (MPEG-2), 25 (MPEG-2.5).
    version: u8,
    layer: u8,
    kbps: u32,
    rate: u32,
    channels: usize,
    /// Its length in bytes (0: free format).
    len: usize,
    samples: usize,
}

fn parse(b: &[u8]) -> Option<Header> {
    let b: [u8; 4] = b.get(..4)?.try_into().ok()?;
    if b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = match (b[1] >> 3) & 3 {
        0 => 25,
        2 => 2,
        3 => 1,
        _ => return None,
    };
    let layer = match (b[1] >> 1) & 3 {
        1 => 3,
        2 => 2,
        3 => 1,
        _ => return None,
    };
    let bitrate = usize::from(b[2] >> 4);
    let rate_index = usize::from((b[2] >> 2) & 3);
    if bitrate == 15 || rate_index == 3 {
        return None;
    }
    let table: [u16; 15] = match (version, layer) {
        (1, 1) => [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
        (1, 2) => [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
        (1, _) => [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
        (_, 1) => [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
        _ => [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    };
    let kbps = u32::from(table[bitrate]);
    let rate = [44100, 48000, 32000][rate_index]
        / match version {
            1 => 1,
            2 => 2,
            _ => 4,
        };
    let padding = usize::from((b[2] >> 1) & 1);
    let channels = if b[3] >> 6 == 3 { 1 } else { 2 };
    let samples = match (layer, version) {
        (1, _) => 384,
        (3, 2 | 25) => 576,
        _ => 1152,
    };
    let len = if kbps == 0 {
        0
    } else if layer == 1 {
        (12 * kbps as usize * 1000 / rate as usize + padding) * 4
    } else {
        samples / 8 * kbps as usize * 1000 / rate as usize + padding
    };
    Some(Header { version, layer, kbps, rate, channels, len, samples })
}

/// Whether two headers are of the same stream.
fn same(a: &Header, b: &Header) -> bool {
    a.version == b.version && a.layer == b.layer && a.rate == b.rate
}

/// A free-format frame's length: the distance to the next header of the stream.
fn free_len(b: &[u8], h: &Header) -> Option<usize> {
    (16..b.len().saturating_sub(4)).find(|&i| parse(&b[i..]).is_some_and(|n| same(&n, h) && n.kbps == 0))
}

/// The Xing/Info or VBRI frame's frame count, table of contents and the LAME encoder's delay and padding.
#[derive(Clone, Debug, Default)]
struct Vbr {
    frames: Option<u32>,
    bytes: Option<u32>,
    /// Xing's: 100 bytes, the place (1/256 of the stream) of each percent of its time.
    toc: Option<Vec<u8>>,
    delay: i64,
    padding: i64,
}

fn vbr(frame: &[u8], h: &Header) -> Option<Vbr> {
    let side = match (h.version, h.channels) {
        (1, 1) => 17,
        (1, _) => 32,
        (_, 1) => 9,
        _ => 17,
    };
    let be32 = |o: usize| frame.get(o..o + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap_or([0; 4])));
    let at = 4 + side;
    if frame.get(at..at + 4).is_some_and(|t| t == b"Xing" || t == b"Info") {
        let flags = be32(at + 4)?;
        let mut v = Vbr::default();
        let mut o = at + 8;
        if flags & 1 != 0 {
            v.frames = be32(o);
            o += 4;
        }
        if flags & 2 != 0 {
            v.bytes = be32(o);
            o += 4;
        }
        if flags & 4 != 0 {
            v.toc = frame.get(o..o + 100).map(<[u8]>::to_vec);
            o += 100;
        }
        if flags & 8 != 0 {
            o += 4;
        }
        // (LAME's tag: the encoder's version at +0, delay and padding 12 bits each at +21)
        if let Some(d) = frame.get(o + 21..o + 24)
            && frame.get(o..o + 4).is_some_and(|t| t.iter().all(|c| c.is_ascii_graphic()))
        {
            v.delay = (i64::from(d[0]) << 4) | (i64::from(d[1]) >> 4);
            v.padding = ((i64::from(d[1]) & 15) << 8) | i64::from(d[2]);
        }
        return Some(v);
    }
    // (VBRI: 32 bytes after the header)
    if frame.get(36..40) == Some(b"VBRI") {
        return Some(Vbr { frames: be32(36 + 14), bytes: be32(36 + 10), ..Vbr::default() });
    }
    None
}

pub(super) struct Mpa {
    first: Header,
    /// Where the first frame of sound is, and where the stream ends (an ID3v1 tag left out).
    start: u64,
    end: u64,
    vbr: Option<Vbr>,
    duration_us: i64,
    at: u64,
    /// The next frame's time, in samples from the stream's start (none: unknown after an estimated seek).
    sample: Option<i64>,
    /// After an estimated seek: the time given to the first frame.
    next_us: Option<i64>,
}

impl Mpa {
    pub(super) fn open(source: &mut Source) -> Option<(Mpa, Demuxed)> {
        let mut at = 0u64;
        let id3 = source.read(0, 10);
        if id3.starts_with(b"ID3") && id3.len() == 10 {
            let size = id3[6..10].iter().fold(0u64, |v, &b| (v << 7) | u64::from(b & 0x7F));
            at = 10 + size + if id3[5] & 0x10 != 0 { 10 } else { 0 };
        }
        // (the stream ends where an ID3v1 tag starts: its 128 bytes are no frame's)
        let mut end = source.len;
        if end >= 128 && source.read(end - 128, 3) == b"TAG" {
            end -= 128;
        }
        // (the first header before the end followed by another of the same stream where its length says)
        let head = source.read(at, SEARCH.min(end.checked_sub(at)?));
        let mut found = None;
        for i in 0..head.len().saturating_sub(4) {
            let Some(h) = parse(&head[i..]) else { continue };
            let len = if h.len == 0 { free_len(&head[i..], &h) } else { Some(h.len) };
            let Some(len) = len else { continue };
            let next = source.read(at + (i + len) as u64, 4);
            if parse(&next).is_some_and(|n| same(&n, &h)) || (at + (i + len) as u64) >= end {
                found = Some((at + i as u64, h, len));
                break;
            }
        }
        let (first_at, first, first_len) = found?;
        let frame = source.read(first_at, first_len as u64);
        let vbr = vbr(&frame, &first);
        let start = if vbr.is_some() { first_at + first_len as u64 } else { first_at };
        let rate = i64::from(first.rate);
        let duration_us = match &vbr {
            Some(Vbr { frames: Some(n), delay, padding, .. }) => {
                let samples = i64::from(*n) * first.samples as i64 - delay - padding;
                samples.max(0) * 1_000_000 / rate
            }
            // (`start` is the first frame's, before `end`; a length a server says may be any u64: at most the
            // furthest time there is)
            _ if first.kbps > 0 => {
                i64::try_from(u128::from(end - start) * 8_000 / u128::from(first.kbps)).unwrap_or(i64::MAX)
            }
            _ => 0,
        };
        let skip = vbr.as_ref().map_or(0, |v| v.delay + DECODER_DELAY);
        let end_us = vbr.as_ref().filter(|v| v.frames.is_some()).map(|_| duration_us);
        let mime = match first.layer {
            1 => "audio/mpeg-L1",
            2 => "audio/mpeg-L2",
            _ => "audio/mpeg",
        };
        let track = DemuxedTrack {
            id: 1,
            kind: TrackType::AUDIO,
            mime: Some(mime.into()),
            language: None,
            label: None,
            width: 0,
            height: 0,
            default: true,
        };
        let stream = SoundStream {
            id: 1,
            codec: Some(SoundCodec::Mpeg { layer: first.layer }),
            config: Vec::new(),
            rate: first.rate,
            channels: first.channels,
            end_us,
        };
        let demuxed = Demuxed {
            container: Container::Mpa,
            webm: false,
            tracks: vec![track],
            video: None,
            sound: vec![stream],
            duration_us,
        };
        let reader = Mpa { first, start, end, vbr, duration_us, at: start, sample: Some(-skip), next_us: None };
        Some((reader, demuxed))
    }

    /// The next frame's place and length from `at` on (a damaged stream's next one found).
    fn frame_at(&self, source: &mut Source, mut at: u64) -> Option<(u64, Header, usize)> {
        for _ in 0..64 {
            if at + 4 > self.end {
                return None;
            }
            let b = source.read(at, 4096.min(self.end - at));
            for i in 0..b.len().saturating_sub(4) {
                let Some(h) = parse(&b[i..]).filter(|h| same(h, &self.first)) else { continue };
                let len = if h.len == 0 {
                    free_len(&source.read(at + i as u64, 16 << 10), &h)
                        .or_else(|| Some((self.end - at - i as u64) as usize))?
                } else {
                    h.len
                };
                let place = at + i as u64;
                // (a header found by resync must be followed by another, or the end)
                if i > 0 {
                    let next = place + len as u64;
                    if next + 4 <= self.end && !parse(&source.read(next, 4)).is_some_and(|n| same(&n, &h)) {
                        continue;
                    }
                }
                return Some((place, h, len));
            }
            at += (b.len().saturating_sub(4)).max(1) as u64;
        }
        None
    }
}

impl Reader for Mpa {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        let Some((place, h, len)) = self.frame_at(source, self.at) else { return SourceNext::End };
        let data = source.read(place, len as u64);
        self.at = place + len as u64;
        let rate = i64::from(h.rate.max(1));
        let pts_us = match (self.next_us.take(), self.sample) {
            (Some(us), _) => us,
            (None, Some(s)) => s * 1_000_000 / rate,
            _ => UNKNOWN_US,
        };
        if let Some(s) = &mut self.sample {
            *s += h.samples as i64;
        }
        SourceNext::Frame(CodedFrame { pts_us, key: true, data, t35: None })
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        let us = us.max(0);
        if us == 0 {
            self.at = self.start;
            self.sample = Some(-self.vbr.as_ref().map_or(0, |v| v.delay + DECODER_DELAY));
            self.next_us = None;
            return Some(0);
        }
        let length = self.end.saturating_sub(self.start);
        let fraction = if self.duration_us > 0 { (us as f64 / self.duration_us as f64).clamp(0.0, 1.0) } else { 0.0 };
        let offset = match self.vbr.as_ref().and_then(|v| v.toc.as_ref()) {
            Some(toc) if toc.len() == 100 => {
                // (Xing's table: linear between its percent points)
                let p = fraction * 100.0;
                let i = (p as usize).min(99);
                let a = f64::from(toc[i]);
                let b = if i < 99 { f64::from(toc[i + 1]) } else { 256.0 };
                let bytes = self.vbr.as_ref().and_then(|v| v.bytes).map_or(length as f64, f64::from);
                ((a + (b - a) * (p - i as f64)) / 256.0 * bytes) as u64
            }
            _ => (fraction * length as f64) as u64,
        };
        let Some((place, _, _)) = self.frame_at(source, self.start + offset.min(length)) else {
            self.at = self.end;
            return Some(us);
        };
        self.at = place;
        // (a constant bitrate: the frame's number, so its time exactly; else the time estimated)
        if self.vbr.as_ref().is_none_or(|v| v.toc.is_none()) && self.first.len > 0 && self.first.kbps > 0 {
            let frames = (place - self.start) / self.first.len as u64;
            let skip = self.vbr.as_ref().map_or(0, |v| v.delay + DECODER_DELAY);
            self.sample = Some(frames as i64 * self.first.samples as i64 - skip);
            self.next_us = None;
            return Some(self.sample.unwrap_or(0) * 1_000_000 / i64::from(self.first.rate));
        }
        self.sample = None;
        self.next_us = Some(us);
        Some(us)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_say_their_length() {
        // (MPEG-1 Layer III, 128 kbps, 44.1 kHz, joint stereo, no padding: 417 bytes)
        let h = parse(&[0xFF, 0xFB, 0x90, 0x64]).unwrap();
        assert_eq!((h.version, h.layer, h.kbps, h.rate, h.len, h.samples), (1, 3, 128, 44100, 417, 1152));
        // (MPEG-2 Layer III 24 kHz 64 kbps, mono: 576 samples)
        let h = parse(&[0xFF, 0xF3, 0x84, 0xC0]).unwrap();
        assert_eq!((h.version, h.rate, h.samples, h.channels, h.len), (2, 24000, 576, 1, 192));
        assert!(parse(&[0xFF, 0xFB, 0xF0, 0x64]).is_none());
    }
}
