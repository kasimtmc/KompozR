//! Coded sound's own frames: what the headers of AC-3 and E-AC-3, DTS (its core and DTS-HD's extension substreams), AAC
//! in ADTS and MPEG audio say, and a stream of them (MPEG-TS's, whose packets cut it anywhere) taken apart into what a
//! decoder is given at once.

use crate::mp4::AAC_FREQUENCIES;
use std::collections::VecDeque;

/// How a track's sound is framed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coding {
    /// AC-3 and E-AC-3.
    Ac3,
    Dts,
    /// AAC: in ADTS where it is a stream of its own.
    Aac,
    /// MPEG-1 and 2 audio, layers 1 to 3.
    Mpeg,
    /// TrueHD, only as a container cuts it.
    TrueHd,
}

/// The most one frame with what goes with it may be (a DTS-HD Master Audio one's is some 30 KiB).
const MAX_UNIT: usize = 256 * 1024;
/// How much of a frame tells what it is.
const HEADER: usize = 32;
/// The most frames that belong to one (E-AC-3 has eight substreams of each kind).
const MAX_JOINED: usize = 16;

/// What a frame's header says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    /// Its bytes, its header's counted.
    pub size: usize,
    /// How long it lasts, in samples of `rate` a second.
    pub samples: u32,
    pub rate: u32,
    /// 0: not told.
    pub channels: u32,
    /// Its first bytes a decoder isn't given (ADTS's header).
    pub skip: usize,
    /// It belongs to the frame before it (an E-AC-3 substream, a DTS-HD extension that says no length).
    pub joins: bool,
    /// E-AC-3 or DTS-HD: not the plain codec.
    pub extended: bool,
    /// MPEG audio's layer.
    pub layer: u8,
}

impl Header {
    /// How long it lasts, in µs.
    pub fn duration_us(&self) -> f64 {
        f64::from(self.samples) * 1e6 / f64::from(self.rate.max(1))
    }
}

/// Bits from the first on, zeros past the end.
struct Bits<'a>(&'a [u8], usize);

impl Bits<'_> {
    fn u(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| {
            let byte = self.0.get(self.1 / 8).copied().unwrap_or(0);
            let bit = (byte >> (7 - self.1 % 8)) & 1;
            self.1 += 1;
            (v << 1) | u32::from(bit)
        })
    }
}

/// The frame `b` starts with (32 bytes of it are enough), none if it starts with none.
pub fn header(coding: Coding, b: &[u8]) -> Option<Header> {
    let found = match coding {
        Coding::Ac3 => ac3(b),
        Coding::Dts => dts(b),
        Coding::Aac => adts(b),
        Coding::Mpeg => mpeg(b),
        Coding::TrueHd => None,
    };
    let lasts = |h: &Header| h.joins || (h.rate > 0 && h.samples > 0);
    found.filter(|h| h.size >= 8 && h.size > h.skip && h.size <= MAX_UNIT && lasts(h))
}

const AC3_CHANNELS: [u32; 8] = [2, 1, 2, 3, 3, 4, 4, 5];
const AC3_RATES: [u32; 3] = [48_000, 44_100, 32_000];
const AC3_KBPS: [usize; 19] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640];

fn ac3(b: &[u8]) -> Option<Header> {
    if b.len() < 8 || b[..2] != [0x0B, 0x77] {
        return None;
    }
    let version = b[5] >> 3;
    if version > 16 {
        return None;
    }
    if version > 10 {
        return eac3(b);
    }
    let rate = *AC3_RATES.get(usize::from(b[4] >> 6))?;
    let code = usize::from(b[4] & 0x3f);
    let kbps = *AC3_KBPS.get(code / 2)?;
    let size = match rate {
        48_000 => kbps * 4,
        44_100 => (320 * kbps / 147 + code % 2) * 2,
        _ => kbps * 6,
    };
    let mut bits = Bits(b, 48);
    let mode = bits.u(3);
    // (the centre's, the surround's and Dolby Surround's levels, where the mode has them)
    let levels = [mode & 1 != 0 && mode != 1, mode & 4 != 0, mode == 2];
    bits.u(2 * levels.iter().filter(|l| **l).count() as u32);
    let channels = AC3_CHANNELS[mode as usize] + bits.u(1);
    // (versions 9 and 10: half and a quarter of the rate)
    Some(Header { size, samples: 1536, rate: rate >> version.saturating_sub(8), channels, ..Header::default() })
}

fn eac3(b: &[u8]) -> Option<Header> {
    let mut bits = Bits(b, 16);
    let (kind, substream) = (bits.u(2), bits.u(3));
    if kind == 3 {
        return None;
    }
    let size = (bits.u(11) as usize + 1) * 2;
    let (rate, blocks) = match bits.u(2) {
        3 => (AC3_RATES.get(bits.u(2) as usize)? / 2, 6),
        n => (AC3_RATES[n as usize], [1, 2, 3, 6][bits.u(2) as usize]),
    };
    let mode = bits.u(3);
    let mut channels = AC3_CHANNELS[mode as usize] + bits.u(1);
    let dependent = kind == 1;
    if dependent {
        // (the channels it adds to the 5.1 it goes with, by its map, which comes after one or two levels)
        bits.u(5);
        for _ in 0..if mode == 0 { 2 } else { 1 } {
            bits.u(5);
            if bits.u(1) == 1 {
                bits.u(8);
            }
        }
        channels = 0;
        if bits.u(1) == 1 {
            bits.u(5);
            for n in [2, 2, 1, 1, 2, 2, 2, 1, 2, 1] {
                channels += n * bits.u(1);
            }
        }
    } else if substream > 0 {
        // (another programme, sent along)
        channels = 0;
    }
    let joins = dependent || substream > 0;
    Some(Header { size, samples: 256 * blocks, rate, channels, joins, extended: true, ..Header::default() })
}

const DTS_CORE: [u8; 4] = [0x7F, 0xFE, 0x80, 0x01];
const DTS_EXTENSION: [u8; 4] = [0x64, 0x58, 0x20, 0x25];
const DTS_CHANNELS: [u32; 16] = [1, 2, 2, 2, 2, 3, 3, 4, 4, 5, 6, 6, 6, 7, 8, 8];
const DTS_RATES: [u32; 16] = [0, 8000, 16000, 32000, 0, 0, 11025, 22050, 44100, 0, 0, 12000, 24000, 48000, 0, 0];

/// A core frame or an extension substream.
fn dts(b: &[u8]) -> Option<Header> {
    if b.len() < 14 {
        return None;
    }
    let mut bits = Bits(b, 32);
    if b[..4] == DTS_CORE {
        bits.u(7);
        let samples = (bits.u(7) + 1) * 32;
        let size = bits.u(14) as usize + 1;
        let mode = bits.u(6) as usize;
        let rate = DTS_RATES[bits.u(4) as usize];
        bits.u(15);
        let low = u32::from(matches!(bits.u(2), 1 | 2));
        // (a mode of the stream's own: its channels not told)
        let channels = DTS_CHANNELS.get(mode).map_or(0, |c| c + low);
        return (size >= 96 && samples >= 192).then_some(Header { size, samples, rate, channels, ..Header::default() });
    }
    if b[..4] != DTS_EXTENSION {
        return None;
    }
    bits.u(8 + 2);
    let wide = bits.u(1) * 4;
    let head = bits.u(8 + wide) as usize + 1;
    let size = bits.u(16 + wide) as usize + 1;
    let (mut samples, mut rate) = (0, 0);
    if bits.u(1) == 1 {
        rate = [32_000, 44_100, 48_000, 0][bits.u(2) as usize];
        samples = 512 * (bits.u(3) + 1);
    }
    let joins = samples == 0 || rate == 0;
    (size > head).then_some(Header { size, samples, rate, joins, extended: true, ..Header::default() })
}

/// How many of a DTS-HD frame's first bytes are its core, which any DTS decoder plays; none where it has none.
pub fn dts_core(frame: &[u8]) -> Option<usize> {
    dts(frame).filter(|h| !h.extended && h.size <= frame.len()).map(|h| h.size)
}

/// Whether a DTS frame starting so has no core.
pub fn dts_without_core(start: &[u8]) -> bool {
    start.starts_with(&DTS_EXTENSION)
}

fn adts(b: &[u8]) -> Option<Header> {
    if b.len() < 7 || b[0] != 0xFF || b[1] & 0xF6 != 0xF0 {
        return None;
    }
    let rate = *AAC_FREQUENCIES.get(usize::from((b[2] >> 2) & 15))?;
    let layout = u32::from(((b[2] & 1) << 2) | (b[3] >> 6));
    let size = (usize::from(b[3] & 3) << 11) | (usize::from(b[4]) << 3) | usize::from(b[5] >> 5);
    let skip = if b[1] & 1 == 1 { 7 } else { 9 };
    let samples = 1024 * (u32::from(b[6] & 3) + 1);
    let channels = if layout == 7 { 8 } else { layout };
    Some(Header { size, samples, rate, channels, skip, ..Header::default() })
}

/// The decoder's configuration (an AudioSpecificConfig) an ADTS header stands for.
pub fn adts_config(b: &[u8]) -> Option<Vec<u8>> {
    adts(b)?;
    let (object, rate) = ((b[2] >> 6) + 1, (b[2] >> 2) & 15);
    let layout = ((b[2] & 1) << 2) | (b[3] >> 6);
    Some(vec![(object << 3) | (rate >> 1), (rate << 7) | (layout << 3)])
}

/// MPEG audio's bitrates in kbit/s: MPEG-1's layers, then MPEG-2's first and its others.
const MPEG_KBPS: [[usize; 14]; 5] = [
    [32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
    [32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
    [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    [32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
    [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];

fn mpeg(b: &[u8]) -> Option<Header> {
    if b.len() < 4 || b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
        return None;
    }
    // (3: MPEG-1, 2: MPEG-2, 0: "2.5")
    let (version, layer) = ((b[1] >> 3) & 3, 4 - ((b[1] >> 1) & 3));
    let halvings = match version {
        3 => 0,
        2 => 1,
        0 => 2,
        _ => return None,
    };
    let (kbps, rate) = (usize::from(b[2] >> 4), usize::from((b[2] >> 2) & 3));
    if layer == 4 || kbps == 0 || kbps == 15 {
        return None;
    }
    let table = match (version, layer) {
        (3, n) => usize::from(n) - 1,
        (_, 1) => 3,
        _ => 4,
    };
    let bits = MPEG_KBPS[table][kbps - 1] * 1000;
    let rate = [44_100u32, 48_000, 32_000].get(rate)? >> halvings;
    let padding = usize::from((b[2] >> 1) & 1);
    let (samples, size) = match (layer, version) {
        (1, _) => (384, (12 * bits / rate as usize + padding) * 4),
        (3, 0 | 2) => (576, 72 * bits / rate as usize + padding),
        _ => (1152, 144 * bits / rate as usize + padding),
    };
    let channels = if b[3] >> 6 == 3 { 1 } else { 2 };
    Some(Header { size, samples, rate, channels, layer, ..Header::default() })
}

/// What a decoder is given at once: a frame with those that belong to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    /// When it is heard, in the stream's ticks (90 kHz); none before the stream said a time.
    pub time: Option<i64>,
    pub data: Vec<u8>,
    /// Its first frame's header, the channels the others add counted.
    pub header: Header,
    /// Its first bytes as the stream has them (ADTS's header, which `data` hasn't).
    pub start: Vec<u8>,
}

/// Whether a unit is at a place of the stream.
enum At {
    Unit(usize, Header),
    /// More of the stream tells.
    Short,
    No,
}

/// A stream of frames, given piece by piece as a container's packets come.
pub struct Framer {
    coding: Coding,
    buffer: Vec<u8>,
    /// The times the stream said, each from a byte of `buffer` on.
    times: VecDeque<(usize, i64)>,
    /// When the next frame is heard, going by those before it.
    next: Option<f64>,
    /// The last frame ended where the buffer starts: what follows needs no proof.
    locked: bool,
}

impl Framer {
    pub fn new(coding: Coding) -> Framer {
        Framer { coding, buffer: Vec::new(), times: VecDeque::new(), next: None, locked: false }
    }

    /// Everything given so far forgotten (a seek, a gap in the stream).
    pub fn clear(&mut self) {
        *self = Framer::new(self.coding);
    }

    /// More of the stream; `time` is when the first frame starting in it is heard.
    pub fn push(&mut self, data: &[u8], time: Option<i64>) {
        if let Some(time) = time {
            self.times.push_back((self.buffer.len(), time));
        }
        self.buffer.extend_from_slice(data);
    }

    fn drop_first(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        self.buffer.drain(..n);
        // (a time said inside what is dropped is the next frame's)
        let mut passed = None;
        while let Some(&(at, time)) = self.times.front()
            && at < n
        {
            passed = Some(time);
            self.times.pop_front();
        }
        self.times.iter_mut().for_each(|t| t.0 -= n);
        if let Some(time) = passed {
            self.times.push_front((0, time));
        }
    }

    /// The unit at `at`, all of it there, what follows known not to belong to it (`end`: nothing more comes).
    fn unit_at(&self, at: usize, end: bool) -> At {
        let b = &self.buffer[at..];
        if b.len() < HEADER && !end {
            return At::Short;
        }
        let Some(mut first) = header(self.coding, b).filter(|h| !h.joins) else { return At::No };
        let mut size = first.size;
        if matches!(self.coding, Coding::Ac3 | Coding::Dts) {
            // (a DTS extension after a core is the core's; without one, each is a frame of its own)
            let core = self.coding == Coding::Dts && !first.extended;
            for _ in 0..MAX_JOINED {
                if b.len() < size + HEADER && !end {
                    return At::Short;
                }
                let next = b.get(size..).and_then(|rest| header(self.coding, rest));
                let Some(h) = next.filter(|h| (h.joins || (core && h.extended)) && size + h.size <= MAX_UNIT) else {
                    break;
                };
                size += h.size;
                first.extended = true;
                first.channels += h.channels;
            }
        }
        match b.len() < size {
            true if end => At::No,
            true => At::Short,
            false => At::Unit(size, first),
        }
    }

    /// The next unit, once all of it is there (`end`: nothing more comes).
    pub fn next(&mut self, end: bool) -> Option<Unit> {
        let mut at = 0;
        let (size, head) = loop {
            if at >= self.buffer.len() {
                self.drop_first(at);
                return None;
            }
            match self.unit_at(at, end) {
                At::Unit(size, h) => {
                    // (a frame's bytes may look like another's start: where the stream was lost, a real one is
                    // followed by the next)
                    let rest = &self.buffer[at + size..];
                    if self.locked || (end && rest.is_empty()) || header(self.coding, rest).is_some() {
                        break (size, h);
                    }
                    if rest.len() < HEADER && !end {
                        self.drop_first(at);
                        return None;
                    }
                }
                At::Short => {
                    self.drop_first(at);
                    return None;
                }
                At::No => {}
            }
            // (what is passed over lasted nobody knows how long)
            (self.locked, self.next) = (false, None);
            at += 1;
        };
        self.drop_first(at);
        self.locked = true;
        let mut said = None;
        while let Some(&(0, time)) = self.times.front() {
            said = Some(time);
            self.times.pop_front();
        }
        let time = said.map(|t| t as f64).or(self.next);
        self.next = time.map(|t| t + head.duration_us() * 0.09);
        let unit = Unit {
            time: time.map(|t| t.round() as i64),
            data: self.buffer[head.skip..size].to_vec(),
            header: head,
            start: self.buffer[..size.min(HEADER)].to_vec(),
        };
        self.drop_first(size);
        Some(unit)
    }
}
