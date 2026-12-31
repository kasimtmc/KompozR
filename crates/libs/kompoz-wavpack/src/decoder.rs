//! A packet — the blocks of one sample range, from its initial block to its final one, each block one or two of
//! the stream's channels — decoded into interleaved samples, and what a packet says of its stream.

use crate::Error;
use crate::block::{self, MAX_BLOCK_SAMPLES};
use crate::header::{BlockHeader, FLOAT_DATA, SHIFT_LSB, SHIFT_MASK};

/// A stream as one of its packets says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct StreamInfo {
    pub sample_rate: u32,
    /// Its channels (`ID_CHANNEL_INFO`'s, else the packet's blocks').
    pub channels: usize,
    /// The bits of a sample (its stored bytes' less the bits always zero; 32 for floats).
    pub bits: u8,
    /// 32-bit floats.
    pub float: bool,
    /// Hybrid (lossy without its correction file).
    pub hybrid: bool,
    /// DSD audio (not decoded).
    pub dsd: bool,
    /// The stream's length in samples, where its blocks say it.
    pub total_samples: Option<u64>,
    /// Its speakers (WAVE's mask: the channels' order); a mono stream's front centre and a stereo one's front left
    /// and right where the stream says none.
    pub channel_mask: u32,
}

/// The blocks of a packet: their headers and bytes, from its initial block to its final one.
fn blocks(packet: &[u8]) -> Result<Vec<(BlockHeader, &[u8])>, Error> {
    let mut out: Vec<(BlockHeader, &[u8])> = Vec::new();
    let mut at = 0usize;
    loop {
        let rest = &packet[at..];
        if rest.len() < 32 {
            return Err(Error::Truncated);
        }
        let h = BlockHeader::parse(rest).ok_or(Error::Invalid("not a WavPack block"))?;
        let len = h.block_size as usize;
        if rest.len() < len {
            return Err(Error::Truncated);
        }
        if out.is_empty() != h.initial() {
            return Err(Error::Invalid("a packet's blocks don't start at an initial block"));
        }
        if let Some((first, _)) = out.first()
            && first.block_samples != h.block_samples
        {
            return Err(Error::Invalid("a packet's blocks of different lengths"));
        }
        out.push((h, &rest[..len]));
        at += len;
        if h.is_final() {
            return Ok(out);
        }
        if out.len() >= 256 {
            return Err(Error::Invalid("a packet of more than 256 blocks"));
        }
    }
}

/// What one packet (its initial to its final block) says of its stream: its rate (the flags', or its
/// `ID_SAMPLE_RATE`), channels and their mask, bits, kind, length.
pub fn stream_info(packet: &[u8]) -> Result<StreamInfo, Error> {
    let blocks = blocks(packet)?;
    let (first, bytes) = blocks[0];
    let info = block::info(bytes)?;
    let sample_rate = match info.sample_rate.or(first.sample_rate()) {
        Some(rate) => rate,
        None => return Err(Error::Invalid("a sample rate the stream doesn't say")),
    };
    let summed: usize = blocks.iter().map(|(h, _)| h.channels()).sum();
    let (channels, channel_mask) = info.channels.unwrap_or((summed, if summed == 1 { 4 } else { 3 }));
    let float = first.flags & FLOAT_DATA != 0;
    let bytes_bits = first.bytes_per_sample() * 8;
    let shift = (first.flags & SHIFT_MASK) >> SHIFT_LSB;
    let bits = if float { 32 } else { bytes_bits.saturating_sub(shift).max(1) as u8 };
    Ok(StreamInfo {
        sample_rate,
        channels,
        bits,
        float,
        hybrid: first.is_hybrid(),
        dsd: first.is_dsd(),
        total_samples: first.total_samples,
        channel_mask,
    })
}

/// KompozR's WavPack decoder: packets (every block of one sample range, each with its header) in, their samples
/// out, interleaved in the channel mask's order (WAVE's). Each block stands alone: nothing is kept between packets.
#[derive(Debug, Default)]
pub struct WavPackDecoder {
    sample_rate: u32,
    channels: usize,
    bits: u8,
    /// One block's samples, before they are interleaved with the others'.
    scratch: Vec<i32>,
}

/// One block's decoded samples' place in the packet's frames.
struct Placed {
    float: Option<i32>,
    bytes: u32,
}

impl WavPackDecoder {
    pub fn new() -> WavPackDecoder {
        WavPackDecoder::default()
    }

    /// Nothing is held between packets: nothing to forget (a seek needs nothing done).
    pub fn reset(&mut self) {
        self.scratch.clear();
    }

    /// The rate of the last packet decoded (0 before one).
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The channels of the last packet decoded (0 before one).
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The bits of a sample of the last packet decoded (32 for floats; 0 before one).
    pub fn bits(&self) -> u8 {
        self.bits
    }

    /// Decodes a packet, each sample as `place` gives it to `out` (the block's placement, its channel within the
    /// packet's, the frame, the sample); the packet's frames.
    fn run(&mut self, packet: &[u8], mut place: impl FnMut(&Placed, usize, usize, i32)) -> Result<usize, Error> {
        let blocks = blocks(packet)?;
        let info = stream_info(packet)?;
        let frames = blocks[0].0.block_samples;
        if frames > MAX_BLOCK_SAMPLES {
            return Err(Error::Unsupported("a block of more than 2^20 samples"));
        }
        let mut channel = 0;
        for (h, bytes) in &blocks {
            self.scratch.clear();
            let d = block::decode(bytes, h, &mut self.scratch)?;
            let p = Placed { float: d.float, bytes: h.bytes_per_sample() };
            for (i, &x) in self.scratch.iter().enumerate() {
                place(&p, channel + i % d.channels, i / d.channels, x);
            }
            channel += d.channels;
        }
        self.sample_rate = info.sample_rate;
        self.channels = channel;
        self.bits = info.bits;
        Ok(frames as usize)
    }

    /// The channels a packet decodes to (its blocks').
    fn channels_of(packet: &[u8]) -> Result<usize, Error> {
        Ok(blocks(packet)?.iter().map(|(h, _)| h.channels()).sum())
    }

    /// One packet's samples appended to `out` as `f32` (integers scaled to -1..1 by their stored width, floats as
    /// they are); the number of sample frames.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, Error> {
        let channels = Self::channels_of(packet)?;
        let start = out.len();
        let frames = blocks(packet)?[0].0.block_samples as usize;
        out.resize(start + frames.min(MAX_BLOCK_SAMPLES as usize) * channels, 0.0);
        let result = self.run(packet, |p, ch, frame, x| {
            let v = match p.float {
                Some(norm) => {
                    let f = f32::from_bits(x as u32);
                    if norm == 127 { f } else { (f64::from(f) * 2f64.powi(127 - norm)) as f32 }
                }
                None => x as f32 / (1u64 << (p.bytes * 8 - 1)) as f32,
            };
            out[start + frame * channels + ch] = v;
        });
        if result.is_err() {
            out.truncate(start);
        }
        result
    }

    /// One packet's samples appended to `out` as the exact integers (a sample of `n` stored bytes in the low `8n`
    /// bits, sign-extended; 8-bit samples signed, as WavPack keeps them); the number of sample frames. Floats are
    /// [`Error::Unsupported`] here ([`decode`](Self::decode) gives them).
    pub fn decode_i32(&mut self, packet: &[u8], out: &mut Vec<i32>) -> Result<usize, Error> {
        let blocks = blocks(packet)?;
        if blocks.iter().any(|(h, _)| h.flags & FLOAT_DATA != 0) {
            return Err(Error::Unsupported("floats as integers"));
        }
        let channels = Self::channels_of(packet)?;
        let start = out.len();
        let frames = blocks[0].0.block_samples as usize;
        out.resize(start + frames.min(MAX_BLOCK_SAMPLES as usize) * channels, 0);
        let result = self.run(packet, |_, ch, frame, x| out[start + frame * channels + ch] = x);
        if result.is_err() {
            out.truncate(start);
        }
        result
    }
}
