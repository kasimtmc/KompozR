//! A frame: its elements one after another (each one channel or a pair), each element's residuals, predictors,
//! unmixing and shifted-out bytes, then the channels interleaved in WAVE's order.

use crate::bits::{Bits, sign_extend};
use crate::config::AlacConfig;
use crate::{Error, predictor, rice};

const SCE: u32 = 0;
const CPE: u32 = 1;
const CCE: u32 = 2;
const LFE: u32 = 3;
const DSE: u32 = 4;
const PCE: u32 = 5;
const FIL: u32 = 6;
const END: u32 = 7;

/// Where each channel of ALAC's layouts (in the order its elements hold them: centre first) goes in WAVE's order,
/// for 1 to 8 channels: mono; stereo; 3.0 C L R; 4.0 C L R Cs; 5.0 C L R Ls Rs; 5.1 C L R Ls Rs LFE; 6.1 C L R Ls
/// Rs Cs LFE; 7.1 C Lc Rc L R Ls Rs LFE.
const WAVE_PLACE: [&[usize]; 8] = [
    &[0],
    &[0, 1],
    &[2, 0, 1],
    &[2, 0, 1, 3],
    &[2, 0, 1, 3, 4],
    &[2, 0, 1, 4, 5, 3],
    &[2, 0, 1, 4, 5, 6, 3],
    &[2, 6, 7, 0, 1, 4, 5, 3],
];

/// One channel's predictor, as an element's header says it.
#[derive(Clone, Copy)]
struct Predictor {
    /// 0: the adaptive one alone; otherwise (15) the first-order pass before it.
    mode: u32,
    shift: u32,
    pb_factor: u32,
    order: usize,
    coefs: [i16; 32],
}

fn read_predictor(bits: &mut Bits) -> Predictor {
    let h = bits.read(8);
    let (mode, shift) = (h >> 4, h & 15);
    let h = bits.read(8);
    let (pb_factor, order) = (h >> 5, (h & 31) as usize);
    let mut coefs = [0i16; 32];
    for c in coefs.iter_mut().take(order) {
        *c = bits.read(16) as u16 as i16;
    }
    Predictor { mode, shift, pb_factor, order, coefs }
}

/// KompozR's ALAC decoder of one stream (one [`AlacConfig`]): a packet (one frame) at a time.
#[derive(Clone, Debug)]
pub struct AlacDecoder {
    config: AlacConfig,
    /// Each channel's samples of the frame being decoded (in the elements' order), at the shifted-down width.
    channels: Vec<Vec<i32>>,
    /// The residuals of the element being decoded.
    residual: Vec<i32>,
    /// The shifted-out low bytes of an element's one or two channels.
    shifted: [Vec<u32>; 2],
}

impl AlacDecoder {
    /// A decoder of a stream of this cookie.
    pub fn new(config: &AlacConfig) -> AlacDecoder {
        AlacDecoder {
            config: *config,
            channels: vec![Vec::new(); usize::from(config.channels.clamp(1, 8))],
            residual: Vec::new(),
            shifted: [Vec::new(), Vec::new()],
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.config.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels.len()
    }

    pub fn bits(&self) -> u8 {
        self.config.bit_depth
    }

    /// Nothing is kept between frames: a seek needs nothing forgotten.
    pub fn reset(&mut self) {}

    /// One packet (one frame): its samples appended to `out` as floats (the integer over 2^(bits - 1)),
    /// interleaved in WAVE's order; the number of sample frames.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<usize, Error> {
        let n = self.decode_frame(packet)?;
        let scale = 1.0 / (1u64 << (self.config.bit_depth - 1)) as f32;
        let place = WAVE_PLACE[self.channels.len() - 1];
        let start = out.len();
        out.resize(start + n * self.channels.len(), 0.0);
        let frame = &mut out[start..];
        for (c, samples) in self.channels.iter().enumerate() {
            for (i, &s) in samples[..n].iter().enumerate() {
                frame[i * place.len() + place[c]] = s as f32 * scale;
            }
        }
        Ok(n)
    }

    /// One packet (one frame): its samples appended to `out` as the exact integers (sign-extended at the stream's
    /// bit depth), interleaved in WAVE's order; the number of sample frames.
    pub fn decode_i32(&mut self, packet: &[u8], out: &mut Vec<i32>) -> Result<usize, Error> {
        let n = self.decode_frame(packet)?;
        let place = WAVE_PLACE[self.channels.len() - 1];
        let start = out.len();
        out.resize(start + n * self.channels.len(), 0);
        let frame = &mut out[start..];
        for (c, samples) in self.channels.iter().enumerate() {
            for (i, &s) in samples[..n].iter().enumerate() {
                frame[i * place.len() + place[c]] = s;
            }
        }
        Ok(n)
    }

    /// The frame's elements decoded into `self.channels`; its samples per channel.
    fn decode_frame(&mut self, packet: &[u8]) -> Result<usize, Error> {
        let mut bits = Bits::new(packet);
        let count = self.channels.len();
        let mut channel = 0;
        let mut samples = None;
        loop {
            if bits.pos + 3 > bits.total() {
                // (a frame whose END the packet's end stands for)
                if channel == count {
                    break;
                }
                return Err(Error::Truncated);
            }
            match bits.read(3) {
                SCE | LFE => {
                    if channel >= count {
                        return Err(Error::Invalid("more channels than the cookie's"));
                    }
                    let n = self.element(&mut bits, channel, false, samples)?;
                    samples = Some(n);
                    channel += 1;
                }
                CPE => {
                    if channel + 2 > count {
                        return Err(Error::Invalid("more channels than the cookie's"));
                    }
                    let n = self.element(&mut bits, channel, true, samples)?;
                    samples = Some(n);
                    channel += 2;
                }
                DSE => {
                    bits.skip(4);
                    let aligned = bits.read(1) == 1;
                    let mut len = bits.read(8) as usize;
                    if len == 255 {
                        len += bits.read(8) as usize;
                    }
                    if aligned {
                        bits.align();
                    }
                    bits.skip(len * 8);
                }
                FIL => {
                    let mut len = bits.read(4) as usize;
                    if len == 15 {
                        len += bits.read(8) as usize;
                        len -= 1;
                    }
                    bits.skip(len * 8);
                }
                END => break,
                CCE | PCE => return Err(Error::Unsupported("a CCE or PCE element")),
                _ => unreachable!("three bits"),
            }
            if bits.overrun() {
                return Err(Error::Truncated);
            }
        }
        if channel < count {
            return Err(Error::Invalid("fewer channels than the cookie's"));
        }
        Ok(samples.unwrap_or(0))
    }

    /// One SCE or LFE (`pair` false: one channel) or CPE (two) element into the channels from `first`; its
    /// samples (those of the elements before it, `samples`, where there were).
    fn element(&mut self, bits: &mut Bits, first: usize, pair: bool, samples: Option<usize>) -> Result<usize, Error> {
        let cfg = self.config;
        let depth = u32::from(cfg.bit_depth);
        bits.skip(4); // (the element's instance tag)
        if bits.read(12) != 0 {
            return Err(Error::Invalid("an element header's unused bits"));
        }
        let h = bits.read(4);
        let partial = h >> 3 != 0;
        let shifted_bytes = (h >> 1) & 3;
        let escaped = h & 1 != 0;
        if shifted_bytes == 3 {
            return Err(Error::Invalid("three bytes shifted out"));
        }
        let n = if partial { bits.read(32) as usize } else { cfg.frame_length as usize };
        if n > cfg.frame_length as usize {
            return Err(Error::Invalid("more samples than the frame length"));
        }
        if samples.is_some_and(|s| s != n) {
            return Err(Error::Invalid("elements of different lengths"));
        }
        let ways = if pair { 2 } else { 1 };
        for c in first..first + ways {
            if self.channels[c].len() < n {
                self.channels[c].resize(n, 0);
            }
        }
        let mut shift = shifted_bytes * 8;
        if !escaped {
            let wide = depth.checked_sub(shift).filter(|&w| w > 0).ok_or(Error::Invalid("bytes shifted out"))?
                + u32::from(pair);
            if wide > 32 {
                return Err(Error::Invalid("a channel wider than 32 bits"));
            }
            let mix_bits = bits.read(8);
            let mix_res = bits.read(8) as u8 as i8 as i32;
            let predictors = [read_predictor(bits), if pair { read_predictor(bits) } else { read_predictor_none() }];
            // (the shifted-out bytes come first; read after the residuals)
            let shifted_at = bits.pos;
            bits.skip(shift as usize * ways * n);
            if bits.overrun() {
                return Err(Error::Truncated);
            }
            if self.residual.len() < n {
                self.residual.resize(n, 0);
            }
            for w in 0..ways {
                let mut p = predictors[w];
                let params =
                    rice::Params { pb: u32::from(cfg.pb) * p.pb_factor / 4, mb: cfg.mb.into(), kb: cfg.kb.into() };
                let residual = &mut self.residual[..n];
                rice::decode(bits, &params, wide, residual)?;
                if p.mode != 0 {
                    predictor::integrate(residual, wide);
                }
                predictor::unpredict(
                    residual,
                    &mut self.channels[first + w][..n],
                    &mut p.coefs[..p.order],
                    wide,
                    p.shift,
                );
            }
            if shift > 0 {
                let end = bits.pos;
                bits.pos = shifted_at;
                for s in self.shifted.iter_mut().take(ways) {
                    if s.len() < n {
                        s.resize(n, 0);
                    }
                }
                for i in 0..n {
                    for w in 0..ways {
                        self.shifted[w][i] = bits.read(shift);
                    }
                }
                bits.pos = end;
            }
            if pair && mix_res != 0 {
                let (a, b) = self.channels.split_at_mut(first + 1);
                let (u, v) = (&mut a[first][..n], &mut b[0][..n]);
                for i in 0..n {
                    let weighted = v[i].wrapping_mul(mix_res) >> mix_bits.min(31);
                    let l = u[i].wrapping_add(v[i]).wrapping_sub(weighted);
                    let r = l.wrapping_sub(v[i]);
                    u[i] = l;
                    v[i] = r;
                }
            }
        } else {
            // (an escape: the samples as they are, interleaved, each the channel's width)
            let wide = if pair { depth } else { depth.saturating_sub(shift).max(1) };
            for i in 0..n {
                for w in 0..ways {
                    self.channels[first + w][i] = bits.read_signed(wide);
                }
                if bits.overrun() {
                    return Err(Error::Truncated);
                }
            }
            shift = 0;
        }
        for w in 0..ways {
            let samples = &mut self.channels[first + w][..n];
            if shift > 0 {
                for (s, &low) in samples.iter_mut().zip(&self.shifted[w][..n]) {
                    *s = (*s << shift) | low as i32;
                }
            }
            // (every sample at the stream's depth, whatever an element made of it)
            if depth < 32 {
                for s in samples.iter_mut() {
                    *s = sign_extend(*s, depth);
                }
            }
        }
        Ok(n)
    }
}

/// The second predictor of a one-channel element: none.
fn read_predictor_none() -> Predictor {
    Predictor { mode: 0, shift: 0, pb_factor: 0, order: 0, coefs: [0; 32] }
}
