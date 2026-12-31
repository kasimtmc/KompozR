//! One block decoded: its metadata sub-blocks read, its words decoded, the decorrelation passes undone (newest
//! first), joint stereo undone, its checksum compared, then its samples restored to their stored width (shifted
//! bits, WavPack's 32-bit integer extension, its floats).

use crate::Error;
use crate::bits::Bits;
use crate::header::*;
use crate::tables::{exp2s, restore_weight};
use crate::words::Words;

/// Whether a wrong checksum is an error: always, but under cargo-fuzz (`cfg(fuzzing)`, the repository's fuzz/), where
/// it is let through, so the fuzzer's changes reach the decoding the checksums guard.
#[allow(unexpected_cfgs)]
const CHECKED: bool = !cfg!(fuzzing);

/// The most decorrelation passes a block has.
const MAX_TERMS: usize = 16;
/// The most a decorrelation term reaches back.
const MAX_TERM: usize = 8;
/// The most samples a block may hold (WavPack writes at most 131072; a merged block of a long silence a few times
/// that): what is allocated for one is bounded by it.
pub(crate) const MAX_BLOCK_SAMPLES: u32 = 1 << 20;

// The metadata sub-blocks' IDs.
const ID_OPTIONAL_DATA: u8 = 0x20;
const ID_ODD_SIZE: u8 = 0x40;
const ID_LARGE: u8 = 0x80;
const ID_DUMMY: u8 = 0x0;
const ID_ENCODER_INFO: u8 = 0x1;
const ID_DECORR_TERMS: u8 = 0x2;
const ID_DECORR_WEIGHTS: u8 = 0x3;
const ID_DECORR_SAMPLES: u8 = 0x4;
const ID_ENTROPY_VARS: u8 = 0x5;
const ID_HYBRID_PROFILE: u8 = 0x6;
const ID_SHAPING_WEIGHTS: u8 = 0x7;
const ID_FLOAT_INFO: u8 = 0x8;
const ID_INT32_INFO: u8 = 0x9;
const ID_WV_BITSTREAM: u8 = 0xa;
const ID_WVC_BITSTREAM: u8 = 0xb;
const ID_WVX_BITSTREAM: u8 = 0xc;
const ID_CHANNEL_INFO: u8 = 0xd;
const ID_DSD_BLOCK: u8 = 0xe;
const ID_SAMPLE_RATE: u8 = ID_OPTIONAL_DATA | 0x7;
const ID_BLOCK_CHECKSUM: u8 = ID_OPTIONAL_DATA | 0xf;

// The floats' flags (ID_FLOAT_INFO).
const FLOAT_SHIFT_ONES: u8 = 1;
const FLOAT_SHIFT_SAME: u8 = 2;
const FLOAT_SHIFT_SENT: u8 = 4;
const FLOAT_ZEROS_SENT: u8 = 8;
const FLOAT_NEG_ZEROS: u8 = 0x10;

/// One metadata sub-block: its ID (its size flags taken off), where its header starts in the block, its data.
pub(crate) struct Sub<'a> {
    pub(crate) id: u8,
    pub(crate) at: usize,
    pub(crate) data: &'a [u8],
}

/// A block's sub-blocks, in order (the block whole, header included); an error where one runs past the block.
pub(crate) fn subs(block: &[u8]) -> impl Iterator<Item = Result<Sub<'_>, Error>> {
    let mut at = 32;
    let mut failed = false;
    std::iter::from_fn(move || {
        if failed || block.len() - at.min(block.len()) < 2 {
            return None;
        }
        let start = at;
        let mut id = block[at];
        let mut len = usize::from(block[at + 1]) << 1;
        at += 2;
        if id & ID_LARGE != 0 {
            id &= !ID_LARGE;
            if block.len() - at < 2 {
                failed = true;
                return Some(Err(Error::Invalid("a sub-block's size runs past the block")));
            }
            len += (usize::from(block[at]) << 9) + (usize::from(block[at + 1]) << 17);
            at += 2;
        }
        if id & ID_ODD_SIZE != 0 {
            if len == 0 {
                failed = true;
                return Some(Err(Error::Invalid("an odd-sized empty sub-block")));
            }
            id &= !ID_ODD_SIZE;
            len -= 1;
        }
        let stored = len + (len & 1);
        if block.len() - at < stored {
            failed = true;
            return Some(Err(Error::Invalid("a sub-block runs past the block")));
        }
        let data = &block[at..at + len];
        at += stored;
        Some(Ok(Sub { id, at: start, data }))
    })
}

/// Whether a block's checksum sub-block (WavPack 5's) matches the block's bytes before it.
fn checksum_matches(block: &[u8], sub: &Sub<'_>) -> bool {
    if !CHECKED {
        return true;
    }
    let mut sum = u32::MAX;
    for w in block[..sub.at].as_chunks::<2>().0 {
        sum = sum.wrapping_mul(3).wrapping_add(u32::from(u16::from_le_bytes([w[0], w[1]])));
    }
    match sub.data.len() {
        4 => sub.data == sum.to_le_bytes(),
        2 => {
            sum ^= sum >> 16;
            sub.data == (sum as u16).to_le_bytes()
        }
        _ => false,
    }
}

/// One decorrelation pass.
#[derive(Clone, Copy, Debug, Default)]
struct Pass {
    term: i32,
    delta: i32,
    weight_a: i32,
    weight_b: i32,
    samples_a: [i32; MAX_TERM],
    samples_b: [i32; MAX_TERM],
}

/// What a block's metadata says beyond its header.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Info {
    /// `ID_CHANNEL_INFO`'s channels and mask.
    pub(crate) channels: Option<(usize, u32)>,
    /// `ID_SAMPLE_RATE`'s rate.
    pub(crate) sample_rate: Option<u32>,
}

/// The rate and channels a block's metadata says (an initial block's), checking nothing else.
pub(crate) fn info(block: &[u8]) -> Result<Info, Error> {
    let mut info = Info::default();
    for sub in subs(block) {
        let sub = sub?;
        match sub.id {
            ID_CHANNEL_INFO => info.channels = Some(channel_info(sub.data)?),
            ID_SAMPLE_RATE => info.sample_rate = Some(sample_rate(sub.data)?),
            _ => {}
        }
    }
    Ok(info)
}

fn channel_info(d: &[u8]) -> Result<(usize, u32), Error> {
    let (channels, mask) = match d.len() {
        6 | 7 => {
            let channels = (usize::from(d[0]) | (usize::from(d[2] & 0xf) << 8)) + 1;
            let streams = (usize::from(d[1]) | (usize::from(d[2] & 0xf0) << 4)) + 1;
            if channels < streams || channels > streams * 2 {
                return Err(Error::Invalid("channel info: channels and streams disagree"));
            }
            let mut mask = u32::from(d[3]) | (u32::from(d[4]) << 8) | (u32::from(d[5]) << 16);
            if d.len() == 7 {
                mask |= u32::from(d[6]) << 24;
            }
            (channels, mask)
        }
        1..=5 => {
            let mut mask = 0;
            for (i, &b) in d[1..].iter().enumerate() {
                mask |= u32::from(b) << (8 * i);
            }
            (usize::from(d[0]), mask)
        }
        _ => return Err(Error::Invalid("channel info's size")),
    };
    if channels == 0 || mask.count_ones() as usize > channels {
        return Err(Error::Invalid("channel info: more speakers than channels"));
    }
    Ok((channels, mask))
}

fn sample_rate(d: &[u8]) -> Result<u32, Error> {
    match d.len() {
        3 | 4 => {
            let mut rate = u32::from(d[0]) | (u32::from(d[1]) << 8) | (u32::from(d[2]) << 16);
            if d.len() == 4 {
                rate |= u32::from(d[3] & 0x7f) << 24;
            }
            if rate == 0 {
                return Err(Error::Invalid("a sample rate of 0"));
            }
            Ok(rate)
        }
        _ => Err(Error::Invalid("sample rate's size")),
    }
}

/// A block's samples decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Decoded {
    /// The channels decoded (1 or 2; a false stereo block's 2).
    pub(crate) channels: usize,
    /// The samples are the bits of `f32`s, to be scaled by 2^(127 - `norm_exp`).
    pub(crate) float: Option<i32>,
}

fn i16_at(d: &[u8], i: usize) -> i32 {
    i32::from(i16::from_le_bytes([d[i], d[i + 1]]))
}

fn u16_at(d: &[u8], i: usize) -> i32 {
    i32::from(u16::from_le_bytes([d[i], d[i + 1]]))
}

/// `(weight × sample + 512) >> 10` as WavPack computes it: exactly where the sample has 16 bits, else in two
/// halves (wrapping as 32-bit integers do).
#[inline]
fn apply_weight(weight: i32, sample: i32) -> i32 {
    if sample == i32::from(sample as i16) {
        weight.wrapping_mul(sample).wrapping_add(512) >> 10
    } else {
        let low = ((sample & 0xffff).wrapping_mul(weight)) >> 9;
        let high = ((sample & !0xffff) >> 9).wrapping_mul(weight);
        low.wrapping_add(high).wrapping_add(1) >> 1
    }
}

#[inline]
fn update_weight(weight: &mut i32, delta: i32, source: i32, result: i32) {
    if source != 0 && result != 0 {
        let s = (source ^ result) >> 31;
        *weight = (delta ^ s).wrapping_add(weight.wrapping_sub(s));
    }
}

#[inline]
fn update_weight_clip(weight: &mut i32, delta: i32, source: i32, result: i32) {
    if source != 0 && result != 0 {
        let s = (source ^ result) >> 31;
        let mut w = (*weight ^ s).wrapping_add(delta.wrapping_sub(s));
        if w > 1024 {
            w = 1024;
        }
        *weight = (w ^ s).wrapping_sub(s);
    }
}

/// A positive term's pass over one channel's samples (`step` apart).
fn pass_positive(term: i32, delta: i32, weight: &mut i32, samples: &mut [i32; MAX_TERM], buf: &mut [i32], step: usize) {
    match term {
        17 => {
            for x in buf.iter_mut().step_by(step) {
                let sam = (2i32.wrapping_mul(samples[0])).wrapping_sub(samples[1]);
                samples[1] = samples[0];
                samples[0] = apply_weight(*weight, sam).wrapping_add(*x);
                update_weight(weight, delta, sam, *x);
                *x = samples[0];
            }
        }
        18 => {
            for x in buf.iter_mut().step_by(step) {
                let sam = samples[0].wrapping_add(samples[0].wrapping_sub(samples[1]) >> 1);
                samples[1] = samples[0];
                samples[0] = apply_weight(*weight, sam).wrapping_add(*x);
                update_weight(weight, delta, sam, *x);
                *x = samples[0];
            }
        }
        _ => {
            let (mut m, mut k) = (0usize, (term as usize) & (MAX_TERM - 1));
            for x in buf.iter_mut().step_by(step) {
                let sam = samples[m];
                samples[k] = apply_weight(*weight, sam).wrapping_add(*x);
                update_weight(weight, delta, sam, *x);
                *x = samples[k];
                m = (m + 1) & (MAX_TERM - 1);
                k = (k + 1) & (MAX_TERM - 1);
            }
        }
    }
}

fn stereo_pass(p: &mut Pass, buf: &mut [i32]) {
    match p.term {
        -1 => {
            for f in buf.as_chunks_mut::<2>().0.iter_mut() {
                let sam = f[0].wrapping_add(apply_weight(p.weight_a, p.samples_a[0]));
                update_weight_clip(&mut p.weight_a, p.delta, p.samples_a[0], f[0]);
                f[0] = sam;
                p.samples_a[0] = f[1].wrapping_add(apply_weight(p.weight_b, sam));
                update_weight_clip(&mut p.weight_b, p.delta, sam, f[1]);
                f[1] = p.samples_a[0];
            }
        }
        -2 => {
            for f in buf.as_chunks_mut::<2>().0.iter_mut() {
                let sam = f[1].wrapping_add(apply_weight(p.weight_b, p.samples_b[0]));
                update_weight_clip(&mut p.weight_b, p.delta, p.samples_b[0], f[1]);
                f[1] = sam;
                p.samples_b[0] = f[0].wrapping_add(apply_weight(p.weight_a, sam));
                update_weight_clip(&mut p.weight_a, p.delta, sam, f[0]);
                f[0] = p.samples_b[0];
            }
        }
        -3 => {
            for f in buf.as_chunks_mut::<2>().0.iter_mut() {
                let sam_a = f[0].wrapping_add(apply_weight(p.weight_a, p.samples_a[0]));
                update_weight_clip(&mut p.weight_a, p.delta, p.samples_a[0], f[0]);
                let sam_b = f[1].wrapping_add(apply_weight(p.weight_b, p.samples_b[0]));
                update_weight_clip(&mut p.weight_b, p.delta, p.samples_b[0], f[1]);
                p.samples_b[0] = sam_a;
                p.samples_a[0] = sam_b;
                f[0] = sam_a;
                f[1] = sam_b;
            }
        }
        term => {
            pass_positive(term, p.delta, &mut p.weight_a, &mut p.samples_a, buf, 2);
            pass_positive(term, p.delta, &mut p.weight_b, &mut p.samples_b, &mut buf[1..], 2);
        }
    }
}

/// Decodes one block (its header `h`, the whole block `block`) into `out`: its samples, interleaved if two
/// channels.
pub(crate) fn decode(block: &[u8], h: &BlockHeader, out: &mut Vec<i32>) -> Result<Decoded, Error> {
    let flags = h.flags;
    if !(MIN_VERSION..=MAX_VERSION).contains(&h.version) {
        return Err(Error::Unsupported("a stream version other than WavPack 4's and 5's (4.02 to 4.16)"));
    }
    if flags & DSD_FLAG != 0 {
        return Err(Error::Unsupported("DSD audio in WavPack"));
    }
    if flags & MONO_DATA == MONO_DATA {
        return Err(Error::Invalid("a block both mono and false stereo"));
    }
    if h.block_samples > MAX_BLOCK_SAMPLES {
        return Err(Error::Unsupported("a block of more than 2^20 samples"));
    }
    let mono = flags & MONO_DATA != 0;
    let mut passes = [Pass::default(); MAX_TERMS];
    let mut terms = 0usize;
    let mut words = Words::default();
    let mut wv: Option<&[u8]> = None;
    let mut wvx: Option<(u32, &[u8])> = None;
    let mut int32 = [0u8; 4];
    let mut float: Option<[u8; 4]> = None;
    for sub in subs(block) {
        let sub = sub?;
        let d = sub.data;
        match sub.id {
            ID_DUMMY | ID_ENCODER_INFO => {}
            ID_DECORR_TERMS => {
                if d.len() > MAX_TERMS {
                    return Err(Error::Invalid("more than 16 decorrelation terms"));
                }
                terms = d.len();
                passes = [Pass::default(); MAX_TERMS];
                for (p, &b) in passes[..terms].iter_mut().rev().zip(d) {
                    p.term = i32::from(b & 0x1f) - 5;
                    p.delta = i32::from((b >> 5) & 7);
                    let t = p.term;
                    if t == 0 || t < -3 || (t > MAX_TERM as i32 && t < 17) || t > 18 || (mono && t < 0) {
                        return Err(Error::Invalid("a decorrelation term"));
                    }
                }
            }
            ID_DECORR_WEIGHTS => {
                let count = if mono { d.len() } else { d.len() / 2 };
                if count > terms {
                    return Err(Error::Invalid("more decorrelation weights than terms"));
                }
                let mut d = d.iter();
                for p in passes[..terms].iter_mut() {
                    p.weight_a = 0;
                    p.weight_b = 0;
                }
                for p in passes[..terms].iter_mut().rev().take(count) {
                    p.weight_a = restore_weight(*d.next().unwrap_or(&0) as i8);
                    if !mono {
                        p.weight_b = restore_weight(*d.next().unwrap_or(&0) as i8);
                    }
                }
            }
            ID_DECORR_SAMPLES => {
                let mut i = 0;
                let need = |i: usize, n: usize| {
                    if i + n > d.len() { Err(Error::Invalid("decorrelation samples")) } else { Ok(()) }
                };
                for p in passes[..terms].iter_mut() {
                    p.samples_a = [0; MAX_TERM];
                    p.samples_b = [0; MAX_TERM];
                }
                if h.version == 0x402 && flags & HYBRID_FLAG != 0 {
                    // (4.02's hybrid blocks: the shaping errors first, not needed without a correction file)
                    i += if mono { 2 } else { 4 };
                    need(0, i)?;
                }
                for p in passes[..terms].iter_mut().rev() {
                    if i >= d.len() {
                        break;
                    }
                    if p.term > MAX_TERM as i32 {
                        need(i, if mono { 4 } else { 8 })?;
                        p.samples_a[0] = exp2s(i16_at(d, i));
                        p.samples_a[1] = exp2s(i16_at(d, i + 2));
                        i += 4;
                        if !mono {
                            p.samples_b[0] = exp2s(i16_at(d, i));
                            p.samples_b[1] = exp2s(i16_at(d, i + 2));
                            i += 4;
                        }
                    } else if p.term < 0 {
                        need(i, 4)?;
                        p.samples_a[0] = exp2s(i16_at(d, i));
                        p.samples_b[0] = exp2s(i16_at(d, i + 2));
                        i += 4;
                    } else {
                        for m in 0..p.term as usize {
                            need(i, if mono { 2 } else { 4 })?;
                            p.samples_a[m] = exp2s(i16_at(d, i));
                            i += 2;
                            if !mono {
                                p.samples_b[m] = exp2s(i16_at(d, i));
                                i += 2;
                            }
                        }
                    }
                }
                if i != d.len() {
                    return Err(Error::Invalid("decorrelation samples' size"));
                }
            }
            ID_ENTROPY_VARS => {
                if d.len() != if mono { 6 } else { 12 } {
                    return Err(Error::Invalid("entropy variables' size"));
                }
                for (ch, c) in words.c.iter_mut().enumerate().take(if mono { 1 } else { 2 }) {
                    for m in 0..3 {
                        c.median[m] = exp2s(u16_at(d, ch * 6 + m * 2)) as u32;
                    }
                }
            }
            ID_HYBRID_PROFILE => {
                let n = if mono { 1 } else { 2 };
                let mut i = 0;
                let need = |i: usize| if i + 2 * n > d.len() { Err(Error::Invalid("hybrid profile")) } else { Ok(()) };
                if flags & HYBRID_BITRATE != 0 {
                    need(i)?;
                    for c in words.c.iter_mut().take(n) {
                        c.slow_level = exp2s(u16_at(d, i)) as u32;
                        i += 2;
                    }
                }
                need(i)?;
                for c in words.c.iter_mut().take(n) {
                    c.bitrate_acc = (u16_at(d, i) as u32) << 16;
                    i += 2;
                }
                if i < d.len() {
                    need(i)?;
                    for c in words.c.iter_mut().take(n) {
                        c.bitrate_delta = exp2s(i16_at(d, i)) as u32;
                        i += 2;
                    }
                    if i < d.len() {
                        return Err(Error::Invalid("hybrid profile's size"));
                    }
                } else {
                    words.c[0].bitrate_delta = 0;
                    words.c[1].bitrate_delta = 0;
                }
            }
            // (the noise shaping: what a correction file's decode needs, not the lossy one's)
            ID_SHAPING_WEIGHTS => {}
            ID_FLOAT_INFO => {
                float = Some(d.try_into().map_err(|_| Error::Invalid("float info's size"))?);
            }
            ID_INT32_INFO => {
                int32 = d.try_into().map_err(|_| Error::Invalid("32-bit info's size"))?;
            }
            ID_WV_BITSTREAM => wv = Some(d),
            ID_WVX_BITSTREAM => {
                if d.len() <= 4 || d.len() & 1 != 0 {
                    return Err(Error::Invalid("extended bitstream's size"));
                }
                wvx = Some((u32::from_le_bytes([d[0], d[1], d[2], d[3]]), &d[4..]));
            }
            ID_WVC_BITSTREAM => {}
            ID_CHANNEL_INFO => {
                channel_info(d)?;
            }
            ID_DSD_BLOCK => return Err(Error::Unsupported("DSD audio in WavPack")),
            ID_SAMPLE_RATE => {
                sample_rate(d)?;
            }
            ID_BLOCK_CHECKSUM => {
                if !checksum_matches(block, &sub) {
                    return Err(Error::Invalid("the block's checksum doesn't match"));
                }
            }
            id if id & ID_OPTIONAL_DATA != 0 => {}
            _ => return Err(Error::Invalid("an unknown sub-block that isn't optional")),
        }
    }

    let n = h.block_samples as usize;
    let decoded_channels = if mono { 1 } else { 2 };
    let out_channels = if flags & MONO_FLAG != 0 { 1 } else { 2 };
    let start = out.len();
    let float_norm = float.map(|f| i32::from(f[3]));
    if n == 0 {
        return Ok(Decoded { channels: out_channels, float: float_norm });
    }
    if flags & FLOAT_DATA != 0 && float.is_none() {
        return Err(Error::Invalid("floats without their float info"));
    }
    let Some(wv) = wv else { return Err(Error::Invalid("a block of samples without its bitstream")) };
    out.resize(start + n * out_channels, 0);
    let buf = &mut out[start..start + n * decoded_channels];

    // (the words, then the passes newest first)
    let mut bits = Bits::new(wv);
    for (i, x) in buf.iter_mut().enumerate() {
        let chan = if mono { 0 } else { i & 1 };
        *x = words.word(&mut bits, chan, flags).ok_or(Error::Invalid("a word out of the code's range"))?;
    }
    if bits.overrun {
        return Err(Error::Invalid("the bitstream ends early"));
    }
    let mut crc = u32::MAX;
    if mono {
        for p in passes[..terms].iter_mut() {
            pass_positive(p.term, p.delta, &mut p.weight_a, &mut p.samples_a, buf, 1);
        }
        for &x in buf.iter() {
            crc = crc.wrapping_mul(3).wrapping_add(x as u32);
        }
    } else {
        for p in passes[..terms].iter_mut() {
            stereo_pass(p, buf);
        }
        let joint = flags & JOINT_STEREO != 0;
        for f in buf.as_chunks_mut::<2>().0.iter_mut() {
            if joint {
                f[1] = f[1].wrapping_sub(f[0] >> 1);
                f[0] = f[0].wrapping_add(f[1]);
            }
            crc = crc.wrapping_mul(9).wrapping_add((f[0] as u32).wrapping_mul(3)).wrapping_add(f[1] as u32);
        }
    }
    if crc != h.crc && CHECKED {
        return Err(Error::Invalid("the samples' checksum doesn't match"));
    }

    let mut crc_x = u32::MAX;
    let lossy = flags & HYBRID_FLAG != 0;
    let mut shift = (flags & SHIFT_MASK) >> SHIFT_LSB;
    if let Some(f) = float
        && flags & FLOAT_DATA != 0
    {
        match wvx {
            Some((_, x)) => floats(buf, f, &mut Bits::new(x), &mut crc_x)?,
            None => floats_alone(buf, f),
        }
    }
    if flags & FLOAT_DATA == 0 {
        if flags & INT32_DATA != 0 {
            let [sent, mut zeros, mut ones, mut dups] = int32.map(u32::from);
            if sent > 31 || zeros > 31 || ones > 31 || dups > 31 {
                return Err(Error::Invalid("32-bit info's shifts"));
            }
            let fix = |x: &mut i32, zeros: u32, ones: u32, dups: u32| {
                if zeros > 0 {
                    *x = ((*x as u32) << zeros) as i32;
                } else if ones > 0 {
                    *x = (x.wrapping_add(1) << ones).wrapping_sub(1);
                } else if dups > 0 {
                    let odd = *x & 1;
                    *x = (x.wrapping_add(odd) << dups).wrapping_sub(odd);
                }
            };
            if let Some((_, x)) = wvx {
                let mut bits = Bits::new(x);
                let mask = ((1u64 << sent) - 1) as u32;
                for x in buf.iter_mut() {
                    let data = bits.bits(sent);
                    *x = (((*x as u32).wrapping_shl(sent)) | (data & mask)) as i32;
                    fix(x, zeros, ones, dups);
                    crc_x = crc_x
                        .wrapping_mul(9)
                        .wrapping_add(((*x as u32) & 0xffff).wrapping_mul(3))
                        .wrapping_add((*x as u32 >> 16) & 0xffff);
                }
                if bits.overrun {
                    return Err(Error::Invalid("the extended bitstream ends early"));
                }
            } else if sent == 0 && zeros + ones + dups > 0 {
                while lossy && flags & BYTES_STORED == 3 && shift < 8 {
                    if zeros > 0 {
                        zeros -= 1;
                    } else if ones > 0 {
                        ones -= 1;
                    } else if dups > 0 {
                        dups -= 1;
                    } else {
                        break;
                    }
                    shift += 1;
                }
                for x in buf.iter_mut() {
                    fix(x, zeros, ones, dups);
                }
            } else {
                shift += zeros + sent + ones + dups;
            }
        }
        let shift = shift.min(31);
        if lossy {
            let (min, max) = match flags & BYTES_STORED {
                0 => (-128 >> shift, 127 >> shift),
                1 => (-32768 >> shift, 32767 >> shift),
                2 => (-8_388_608 >> shift, 8_388_607 >> shift),
                _ => (i32::MIN >> shift, i32::MAX >> shift),
            };
            for x in buf.iter_mut() {
                *x = if *x < min {
                    min << shift
                } else if *x > max {
                    max << shift
                } else {
                    *x << shift
                };
            }
        } else if shift > 0 {
            for x in buf.iter_mut() {
                *x = ((*x as u32) << shift) as i32;
            }
        }
    }
    if let Some((crc_wvx, _)) = wvx
        && crc_x != crc_wvx
        && CHECKED
    {
        return Err(Error::Invalid("the extended samples' checksum doesn't match"));
    }

    // (false stereo: one channel sent, both given)
    if out_channels == 2 && mono {
        for i in (0..n).rev() {
            let x = out[start + i];
            out[start + 2 * i] = x;
            out[start + 2 * i + 1] = x;
        }
    }
    Ok(Decoded { channels: out_channels, float: if flags & FLOAT_DATA != 0 { float_norm } else { None } })
}

fn set_mantissa(f: &mut u32, v: u32) {
    *f = (*f & !0x7f_ffff) | (v & 0x7f_ffff);
}

fn set_exponent(f: &mut u32, e: u32) {
    *f = (*f & !(0xff << 23)) | ((e & 0xff) << 23);
}

/// Floats made of their integers and the extended bitstream (what a lossless float stream sends beyond them),
/// their checksum kept in `crc`.
fn floats(buf: &mut [i32], info: [u8; 4], bits: &mut Bits<'_>, crc: &mut u32) -> Result<(), Error> {
    let [flags, shift, max_exp, _] = info;
    let shift = u32::from(shift).min(31);
    for x in buf.iter_mut() {
        let mut exp = i32::from(max_exp);
        let mut out = 0u32;
        if *x == 0 {
            if flags & FLOAT_ZEROS_SENT != 0 {
                if bits.bit() != 0 {
                    set_mantissa(&mut out, bits.bits(23));
                    if exp >= 25 {
                        set_exponent(&mut out, bits.bits(8));
                    }
                    out |= bits.bit() << 31;
                } else if flags & FLOAT_NEG_ZEROS != 0 {
                    out |= bits.bit() << 31;
                }
            }
        } else {
            let mut v = x.wrapping_shl(shift);
            if v < 0 {
                v = v.wrapping_neg();
                out |= 1 << 31;
            }
            if v == 0x100_0000 {
                if bits.bit() != 0 {
                    set_mantissa(&mut out, bits.bits(23));
                }
                set_exponent(&mut out, 255);
            } else {
                let mut shifted = 0u32;
                if exp != 0 {
                    while v & 0x80_0000 == 0 {
                        exp -= 1;
                        if exp == 0 {
                            break;
                        }
                        shifted += 1;
                        v = v.wrapping_shl(1);
                    }
                }
                if shifted > 0 {
                    let mask = ((1u64 << shifted.min(32)) - 1) as u32 as i32;
                    if flags & FLOAT_SHIFT_ONES != 0 || (flags & FLOAT_SHIFT_SAME != 0 && bits.bit() != 0) {
                        v |= mask;
                    } else if flags & FLOAT_SHIFT_SENT != 0 {
                        v |= (bits.bits(shifted.min(32)) as i32) & mask;
                    }
                }
                set_mantissa(&mut out, v as u32);
                set_exponent(&mut out, exp as u32);
            }
        }
        *crc = crc
            .wrapping_mul(27)
            .wrapping_add((out & 0x7f_ffff).wrapping_mul(9))
            .wrapping_add(((out >> 23) & 0xff).wrapping_mul(3))
            .wrapping_add(out >> 31);
        *x = out as i32;
    }
    if bits.overrun {
        return Err(Error::Invalid("the extended bitstream ends early"));
    }
    Ok(())
}

/// Floats made of their integers alone (no extended bitstream: what the integers hold is all there is).
fn floats_alone(buf: &mut [i32], info: [u8; 4]) {
    let [flags, shift, max_exp, _] = info;
    let shift = u32::from(shift).min(31);
    for x in buf.iter_mut() {
        let mut exp = i32::from(max_exp);
        let mut out = 0u32;
        if *x != 0 {
            let mut v = x.wrapping_shl(shift);
            if v < 0 {
                v = v.wrapping_neg();
                out |= 1 << 31;
            }
            if v >= 0x100_0000 {
                while v & 0xf00_0000 != 0 {
                    v >>= 1;
                    exp += 1;
                }
            } else if exp != 0 {
                let mut shifted = 0u32;
                while v & 0x80_0000 == 0 {
                    exp -= 1;
                    if exp == 0 {
                        break;
                    }
                    shifted += 1;
                    v = v.wrapping_shl(1);
                }
                if shifted > 0 && flags & FLOAT_SHIFT_ONES != 0 {
                    v |= ((1u64 << shifted.min(32)) - 1) as u32 as i32;
                }
            }
            set_mantissa(&mut out, v as u32);
            set_exponent(&mut out, exp as u32);
        }
        *x = out as i32;
    }
}
