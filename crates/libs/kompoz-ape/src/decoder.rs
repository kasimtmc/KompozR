//! A frame decoded: its CRC and flags, the values out of the range coder, the NN filters, the predictor, the
//! channels' decorrelation, the CRC checked.

use crate::entropy::{RangeDecoder, Rice};
use crate::filter::{LEVELS, NnFilter};
use crate::header::ApeHeader;
use crate::predictor::Predictor;
use crate::{Error, crc};

/// The oldest version decoded (3.95), and the newest (3.99, what every encoder since writes).
const OLDEST: u16 = 3950;
const NEWEST: u16 = 3990;
/// The sample frames decoded at a time.
const CHUNK: usize = 4608;
/// The most sample frames a frame may have (insane's frames are 73728 × 16).
const MAX_BLOCKS: u32 = 1 << 22;

/// A frame's flags: silence (1: a silent channel, 3: both; a mono frame's either), and a frame of one channel coded
/// for both.
const SILENCE_STEREO: u32 = 3;
const PSEUDO_STEREO: u32 = 4;

/// Whether a wrong CRC is an error: always, but under cargo-fuzz (`cfg(fuzzing)`, the repository's fuzz/), where
/// the fuzzer's changes must reach past it.
#[allow(unexpected_cfgs)]
const CHECKED: bool = !cfg!(fuzzing);

/// A decoder of a Monkey's Audio stream's frames.
pub struct ApeDecoder {
    header: ApeHeader,
    filters: Vec<[NnFilter; 2]>,
    predictor: Predictor,
    /// The frame's bytes in reading order (each 32-bit word's bytes turned around).
    data: Vec<u8>,
    channels: [Vec<i32>; 2],
    scratch: Vec<i32>,
}

impl std::fmt::Debug for ApeDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ApeDecoder({:?})", self.header)
    }
}

impl ApeDecoder {
    /// A decoder of the file whose header is `config` (its bytes from `MAC ` through its header:
    /// [`ApeHeader::parse`]'s).
    pub fn new(config: &[u8]) -> Result<ApeDecoder, Error> {
        ApeDecoder::with_header(ApeHeader::parse(config)?)
    }

    /// A decoder of a file of `header`.
    pub fn with_header(header: ApeHeader) -> Result<ApeDecoder, Error> {
        if header.version < OLDEST {
            return Err(Error::Unsupported("a version before 3.95 (3950)"));
        }
        if header.version > NEWEST {
            return Err(Error::Unsupported("a version after 3.99 (3990)"));
        }
        if !header.compression.is_multiple_of(1000) || !(1000..=5000).contains(&header.compression) {
            return Err(Error::Invalid("a compression level that isn't one"));
        }
        match header.channels {
            1 | 2 => {}
            0 => return Err(Error::Invalid("no channels")),
            _ => return Err(Error::Unsupported("more than two channels")),
        }
        match header.bits {
            8 | 16 | 24 => {}
            32 => return Err(Error::Unsupported("32-bit samples")),
            _ => return Err(Error::Invalid("bits per sample that aren't 8, 16 or 24")),
        }
        if header.sample_rate == 0 {
            return Err(Error::Invalid("a sample rate of 0"));
        }
        if header.blocks_per_frame > MAX_BLOCKS {
            return Err(Error::Unsupported("frames of more than 4194304 samples"));
        }
        let levels = LEVELS[usize::from(header.compression / 1000 - 1)];
        let filters = levels.iter().map(|&(order, shift)| [NnFilter::new(order, shift), NnFilter::new(order, shift)]);
        Ok(ApeDecoder {
            header,
            filters: filters.collect(),
            predictor: Predictor::new(),
            data: Vec::new(),
            channels: [Vec::with_capacity(CHUNK), Vec::with_capacity(CHUNK)],
            scratch: Vec::new(),
        })
    }

    pub fn header(&self) -> &ApeHeader {
        &self.header
    }

    pub fn sample_rate(&self) -> u32 {
        self.header.sample_rate
    }

    pub fn channels(&self) -> usize {
        usize::from(self.header.channels)
    }

    pub fn bits(&self) -> u32 {
        u32::from(self.header.bits)
    }

    /// Nothing is kept from frame to frame: a seek needs nothing forgotten.
    pub fn reset(&mut self) {}

    /// One frame (its sample frames as a u32 LE, the bytes to skip in its first word as a u32 LE, then the file's
    /// bytes from that word on): its samples appended to `out` as floats (-1 to 1), interleaved; the number of sample
    /// frames.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, Error> {
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        let result = self.decode_i32(packet, &mut scratch);
        if result.is_ok() {
            let scale = 1.0 / (1u32 << (self.header.bits - 1)) as f32;
            out.extend(scratch.iter().map(|&s| s as f32 * scale));
        }
        self.scratch = scratch;
        result
    }

    /// [`decode`](Self::decode)'s samples as the exact integers (of the stream's bits, sign-extended).
    pub fn decode_i32(&mut self, packet: &[u8], out: &mut Vec<i32>) -> Result<usize, Error> {
        let start = out.len();
        let result = self.frame(packet, out);
        if result.is_err() {
            out.truncate(start);
        }
        result
    }

    fn frame(&mut self, packet: &[u8], out: &mut Vec<i32>) -> Result<usize, Error> {
        if packet.len() < 8 {
            return Err(Error::Truncated);
        }
        let blocks = u32::from_le_bytes([packet[0], packet[1], packet[2], packet[3]]);
        let skip = u32::from_le_bytes([packet[4], packet[5], packet[6], packet[7]]) as usize;
        if skip > 3 {
            return Err(Error::Invalid("more than 3 bytes to skip"));
        }
        if blocks == 0 {
            return Err(Error::Invalid("a frame of no samples"));
        }
        if blocks > self.header.blocks_per_frame.max(1) || blocks > MAX_BLOCKS {
            return Err(Error::Invalid("a frame longer than the file's frames"));
        }
        // (the words' bytes in reading order; a last word cut short is completed with zeros)
        let body = &packet[8..];
        self.data.clear();
        self.data.reserve(body.len() + 4);
        for word in body.chunks(4) {
            let mut w = [0u8; 4];
            w[..word.len()].copy_from_slice(word);
            self.data.extend([w[3], w[2], w[1], w[0]]);
        }
        let data = std::mem::take(&mut self.data);
        let result = self.frame_of(&data, skip, blocks as usize, out);
        self.data = data;
        result
    }

    fn frame_of(&mut self, data: &[u8], skip: usize, blocks: usize, out: &mut Vec<i32>) -> Result<usize, Error> {
        let word = |at: usize| -> Result<u32, Error> {
            let b = data.get(at..at + 4).ok_or(Error::Truncated)?;
            Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };
        let mut at = skip;
        let mut stored_crc = word(at)?;
        at += 4;
        let mut flags = 0;
        if stored_crc & 0x8000_0000 != 0 {
            stored_crc &= 0x7FFF_FFFF;
            flags = word(at)?;
            at += 4;
        }
        // (the range coder's first byte is no part of the code)
        let mut rc = RangeDecoder::new(data, at + 1);
        rc.start();

        for f in &mut self.filters {
            f[0].reset();
            f[1].reset();
        }
        self.predictor.reset();
        let (mut rice_y, mut rice_x) = (Rice::new(), Rice::new());
        let version = self.header.version;
        let stereo = self.header.channels == 2;
        let mono_coded = !stereo || flags & PSEUDO_STEREO != 0;
        let silent = if mono_coded { flags & SILENCE_STEREO != 0 } else { flags & SILENCE_STEREO == SILENCE_STEREO };
        let bits = self.header.bits;
        let (min, max) = (-(1i32 << (bits - 1)), (1i32 << (bits - 1)) - 1);
        let mut crc = u32::MAX;
        let mut bytes = Vec::with_capacity(CHUNK * 6);

        let mut left = blocks;
        while left > 0 {
            let n = left.min(CHUNK);
            left -= n;
            let [c0, c1] = &mut self.channels;
            c0.clear();
            c0.resize(n, 0);
            c1.clear();
            c1.resize(n, 0);
            if !silent {
                if mono_coded {
                    for v in c0.iter_mut() {
                        *v = if version >= 3990 { rc.value_3990(&mut rice_y) } else { rc.value_3900(&mut rice_y) };
                    }
                    for f in &mut self.filters {
                        f[0].apply(c0, version < 3980);
                    }
                    self.predictor.mono(c0);
                    if stereo {
                        c1.copy_from_slice(c0);
                    }
                } else {
                    for (y, x) in c0.iter_mut().zip(c1.iter_mut()) {
                        if version >= 3990 {
                            *y = rc.value_3990(&mut rice_y);
                            *x = rc.value_3990(&mut rice_x);
                        } else {
                            *y = rc.value_3900(&mut rice_y);
                            *x = rc.value_3900(&mut rice_x);
                        }
                    }
                    for f in &mut self.filters {
                        f[0].apply(c0, version < 3980);
                        f[1].apply(c1, version < 3980);
                    }
                    self.predictor.stereo(c0, c1);
                    for (y, x) in c0.iter_mut().zip(c1.iter_mut()) {
                        let l = x.wrapping_sub(*y / 2);
                        let r = l.wrapping_add(*y);
                        *y = l;
                        *x = r;
                    }
                }
            }
            if rc.overrun {
                return Err(Error::Truncated);
            }
            if rc.invalid {
                return Err(Error::Invalid("a value no encoder codes"));
            }
            bytes.clear();
            out.reserve(n * usize::from(self.header.channels));
            for i in 0..n {
                for c in 0..usize::from(self.header.channels) {
                    let s = self.channels[c][i];
                    if s < min || s > max {
                        return Err(Error::Invalid("a sample beyond the stream's bits"));
                    }
                    out.push(s);
                    match bits {
                        8 => bytes.push((s + 128) as u8),
                        16 => bytes.extend_from_slice(&(s as i16).to_le_bytes()),
                        _ => bytes.extend_from_slice(&s.to_le_bytes()[..3]),
                    }
                }
            }
            crc = crc::update(crc, &bytes);
        }
        let crc = !crc >> 1;
        if crc != stored_crc && CHECKED {
            return Err(Error::Invalid("the frame's CRC doesn't match"));
        }
        Ok(blocks)
    }
}
