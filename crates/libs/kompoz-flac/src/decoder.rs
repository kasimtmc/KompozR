//! Frame decoding (RFC 9639 section 9): subframes, residuals, prediction, channel decorrelation.

use crate::bits::BitReader;
use crate::crc::{CHECKED, crc16};
use crate::frame::{ChannelMode, FrameHeader};
use crate::{Error, StreamInfo, lpc};

/// A FLAC decoder: one whole frame (header to CRC-16) in, its samples out.
///
/// Frames are independent of each other, so any frame can be decoded after any other (a seek needs nothing but
/// the next frame). The decoder keeps only the buffers it decodes into, so the steady state allocates nothing.
#[derive(Clone, Debug)]
pub struct FlacDecoder {
    info: StreamInfo,
    /// One buffer per channel; 64-bit since a 32-bit stream's side channel has 33 bits.
    chans: [Vec<i64>; 8],
    /// The last frame's sample rate (STREAMINFO's until a frame says otherwise).
    rate: u32,
}

/// What [`FlacDecoder::decode_frame`] decoded.
struct Decoded {
    block: usize,
    channels: usize,
    bits: u32,
    len: usize,
}

impl FlacDecoder {
    /// A decoder for the stream `info` describes (from [`Metadata`](crate::Metadata), or a container's
    /// STREAMINFO). Frame headers that refer to STREAMINFO for their sample rate or bits per sample get them from
    /// `info`; a frame whose channel count differs from `info`'s is invalid.
    pub fn new(info: &StreamInfo) -> FlacDecoder {
        let block = info.max_block as usize;
        let chans = std::array::from_fn(|c| Vec::with_capacity(if c < info.channels as usize { block } else { 0 }));
        FlacDecoder { info: *info, chans, rate: info.sample_rate }
    }

    /// Samples per second (STREAMINFO's, or the last frame's when it said another).
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// The number of channels (STREAMINFO's).
    pub fn channels(&self) -> usize {
        self.info.channels as usize
    }

    /// Bits per sample (STREAMINFO's).
    pub fn bits_per_sample(&self) -> u32 {
        self.info.bits_per_sample as u32
    }

    /// One whole frame (header to CRC-16) in; its samples, interleaved, as `f32` (a sample divided by
    /// 2^(bits − 1): nominal range −1..1) APPENDED to `out`, in FLAC's channel order (which is WAVE's: FL FR FC
    /// LFE BL BR SL SR for 1 to 8 channels, as RFC 9639 section 9.1.3 lays them out). Bytes after the frame are
    /// ignored. Returns the number of sample frames appended. A frame whose CRC-8 or CRC-16 doesn't match is
    /// [`Error::Invalid`].
    pub fn decode(&mut self, frame: &[u8], out: &mut Vec<f32>) -> Result<usize, Error> {
        let d = self.decode_frame(frame, true)?;
        let scale = 1.0 / (1u64 << (d.bits - 1)) as f32;
        out.reserve(d.block * d.channels);
        let chans = &self.chans[..d.channels];
        if let [a, b] = chans {
            out.extend(
                a[..d.block].iter().zip(&b[..d.block]).flat_map(|(&l, &r)| [l as f32 * scale, r as f32 * scale]),
            );
        } else {
            for i in 0..d.block {
                out.extend(chans.iter().map(|c| c[i] as f32 * scale));
            }
        }
        Ok(d.block)
    }

    /// As [`decode`](Self::decode), but the exact integers (in the frame's bits per sample), interleaved.
    pub fn decode_i32(&mut self, frame: &[u8], out: &mut Vec<i32>) -> Result<usize, Error> {
        let d = self.decode_frame(frame, true)?;
        out.reserve(d.block * d.channels);
        let chans = &self.chans[..d.channels];
        if let [a, b] = chans {
            out.extend(a[..d.block].iter().zip(&b[..d.block]).flat_map(|(&l, &r)| [l as i32, r as i32]));
        } else {
            for i in 0..d.block {
                out.extend(chans.iter().map(|c| c[i] as i32));
            }
        }
        Ok(d.block)
    }

    /// The length in bytes of the frame at the start of `bytes` (its residuals read, its CRC-16 checked), for
    /// demuxers whose packets aren't framed (a native .flac file); `Ok(None)` when `bytes` doesn't hold the whole
    /// frame yet (at the end of the data, a frame cut short).
    pub fn frame_len(&mut self, bytes: &[u8]) -> Result<Option<usize>, Error> {
        match self.decode_frame(bytes, false) {
            Ok(d) => Ok(Some(d.len)),
            Err(Error::Truncated) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Forgets everything between frames (after a seek). FLAC's frames are independent: there is nothing to
    /// forget but the last frame's sample rate.
    pub fn reset(&mut self) {
        self.rate = self.info.sample_rate;
    }

    /// Decodes the frame at the start of `frame` into `self.chans` (with `predict` false, only reads it through to
    /// find its length and check its CRC-16).
    fn decode_frame(&mut self, frame: &[u8], predict: bool) -> Result<Decoded, Error> {
        let (h, mode) = FrameHeader::read(frame, Some(&self.info))?;
        let bits = h.bits.unwrap_or(0) as u32;
        if !(4..=32).contains(&bits) {
            return Err(Error::Invalid("bits per sample"));
        }
        let channels = h.channels as usize;
        if self.info.channels != 0 && channels != self.info.channels as usize {
            return Err(Error::Invalid("the frame's channel count differs from STREAMINFO's"));
        }
        let block = h.block_size as usize;
        let mut r = BitReader::new(&frame[h.header_len..]);
        for (c, buf) in self.chans[..channels].iter_mut().enumerate() {
            let side = match mode {
                ChannelMode::Independent => false,
                ChannelMode::LeftSide | ChannelMode::MidSide => c == 1,
                ChannelMode::RightSide => c == 0,
            };
            if buf.len() < block {
                buf.resize(block, 0);
            }
            subframe(&mut r, bits + side as u32, &mut buf[..block], predict)?;
        }
        r.align();
        let end = h.header_len + r.byte_pos();
        let crc = frame.get(end..end + 2).ok_or(Error::Truncated)?;
        if CHECKED && crc16(&frame[..end]) != u16::from_be_bytes([crc[0], crc[1]]) {
            return Err(Error::Invalid("frame CRC-16 mismatch"));
        }
        if predict {
            if mode != ChannelMode::Independent {
                let [a, b, ..] = &mut self.chans;
                let (a, b) = (&mut a[..block], &mut b[..block]);
                match mode {
                    ChannelMode::LeftSide => b.iter_mut().zip(a.iter()).for_each(|(s, &l)| *s = l.wrapping_sub(*s)),
                    ChannelMode::RightSide => a.iter_mut().zip(b.iter()).for_each(|(s, &r)| *s = s.wrapping_add(r)),
                    _ => a.iter_mut().zip(b.iter_mut()).for_each(|(m, s)| {
                        let mid = *m << 1 | (*s & 1);
                        *m = mid.wrapping_add(*s) >> 1;
                        *s = mid.wrapping_sub(*s) >> 1;
                    }),
                }
            }
            if let Some(rate) = h.sample_rate.filter(|&r| r != 0) {
                self.rate = rate;
            }
        }
        Ok(Decoded { block, channels, bits, len: end + 2 })
    }
}

/// Decodes one subframe of `bits` bits per sample into `out` (with `predict` false, its residuals are read and
/// left as they are).
fn subframe(r: &mut BitReader, bits: u32, out: &mut [i64], predict: bool) -> Result<(), Error> {
    if r.read(1)? != 0 {
        return Err(Error::Invalid("subframe padding bit set"));
    }
    let kind = r.read(6)?;
    let wasted = if r.read(1)? == 1 { r.read_unary()? + 1 } else { 0 };
    if wasted >= bits as u64 {
        return Err(Error::Invalid("wasted bits"));
    }
    let wasted = wasted as u32;
    let bits = bits - wasted;
    match kind {
        0 => {
            let v = r.read_signed(bits)?;
            out.fill(v);
        }
        1 => {
            for o in out.iter_mut() {
                *o = r.read_signed(bits)?;
            }
        }
        8..=12 => {
            let order = (kind - 8) as usize;
            warm_up(r, bits, order, out)?;
            residual(r, order, out)?;
            if predict {
                lpc::fixed(order, out);
            }
        }
        32..=63 => {
            let order = (kind - 31) as usize;
            warm_up(r, bits, order, out)?;
            let precision = r.read(4)?;
            if precision == 15 {
                return Err(Error::Invalid("LPC coefficient precision"));
            }
            let shift = r.read_signed(5)?;
            if shift < 0 {
                return Err(Error::Invalid("negative LPC shift"));
            }
            let mut coefs = [0i64; 32];
            for c in &mut coefs[..order] {
                *c = r.read_signed(precision + 1)?;
            }
            residual(r, order, out)?;
            if predict {
                lpc::lpc(&coefs[..order], shift as u32, out);
            }
        }
        _ => return Err(Error::Invalid("reserved subframe type")),
    }
    if wasted > 0 && predict {
        out.iter_mut().for_each(|s| *s <<= wasted);
    }
    Ok(())
}

/// The `order` warm-up samples of a predicted subframe.
fn warm_up(r: &mut BitReader, bits: u32, order: usize, out: &mut [i64]) -> Result<(), Error> {
    if order > out.len() {
        return Err(Error::Invalid("predictor order above the block size"));
    }
    for o in &mut out[..order] {
        *o = r.read_signed(bits)?;
    }
    Ok(())
}

/// The residuals of a predicted subframe (RFC 9639 section 9.2.7) into `out[order..]`.
fn residual(r: &mut BitReader, order: usize, out: &mut [i64]) -> Result<(), Error> {
    let (param_bits, escape) = match r.read(2)? {
        0 => (4, 15),
        1 => (5, 31),
        _ => return Err(Error::Invalid("reserved residual coding method")),
    };
    let porder = r.read(4)?;
    let n = out.len();
    let psize = n >> porder;
    if psize << porder != n || psize < order {
        return Err(Error::Invalid("residual partition order"));
    }
    let mut pos = order;
    for p in 0..1usize << porder {
        let end = (p + 1) * psize;
        let part = &mut out[pos..end];
        let k = r.read(param_bits)?;
        if k == escape {
            let width = r.read(5)?;
            for s in part {
                *s = r.read_signed(width)?;
            }
        } else {
            r.read_rice(k, part)?;
        }
        pos = end;
    }
    Ok(())
}
