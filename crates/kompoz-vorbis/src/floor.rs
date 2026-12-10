//! Floors (specification sections 6 and 7): the spectral envelope each channel's residue is multiplied by.
//! Floor 0 is a line spectral pair curve on a Bark scale, floor 1 a piecewise linear curve in a dB domain. Both
//! are computed as libvorbis computes them (the same integer steps for floor 1; for floor 0 the same mixture of
//! single and double precision), so the output follows libvorbis's to rounding.

use crate::bits::{BitReader, ilog};
use crate::codebook::Codebook;
use crate::{Error, Result};

/// The most posts a floor 1 may have (two ends and 63 more).
pub(crate) const MAX_POSTS: usize = 65;

/// A floor of the setup header.
pub(crate) enum Floor {
    Zero(Floor0),
    One(Box<Floor1>),
}

pub(crate) struct Floor0 {
    order: usize,
    bark_map_size: u32,
    amplitude_bits: u32,
    amplitude_offset: u32,
    books: Vec<u8>,
    /// The linear-to-Bark map of each block size (`n/2` entries each).
    maps: [Vec<i32>; 2],
}

pub(crate) struct Floor1 {
    partition_class: Vec<u8>,
    class_dim: [u8; 16],
    class_subclasses: [u8; 16],
    class_book: [u8; 16],
    class_subbooks: [[i16; 8]; 16],
    multiplier: i32,
    /// The posts' X positions in their coded order.
    xs: Vec<u16>,
    /// Post indices sorted by X.
    sorted: Vec<u8>,
    /// Each post's (from the third) low and high neighbors among the posts before it.
    low: Vec<u8>,
    high: Vec<u8>,
}

/// A floor decoded from a packet for one channel.
pub(crate) struct FloorData {
    pub used: bool,
    /// Floor 1's post values (bit 15: not used).
    pub ys: [i32; MAX_POSTS],
    /// Floor 0's coefficients.
    pub lsp: Vec<f32>,
    pub amplitude: f32,
}

impl FloorData {
    pub fn new(max_order: usize) -> FloorData {
        FloorData { used: false, ys: [0; MAX_POSTS], lsp: Vec::with_capacity(max_order), amplitude: 0.0 }
    }
}

/// libvorbis's `toBARK`, in its mixture of float and double arithmetic.
fn bark(n: f32) -> f64 {
    13.1f32 as f64 * ((0.00074f32 * n) as f64).atan()
        + 2.24f32 as f64 * ((n * n * 1.85e-8f32) as f64).atan()
        + (1e-4f32 * n) as f64
}

impl Floor {
    /// Reads a floor configuration from the setup header.
    pub fn read(r: &mut BitReader, books: &[Codebook], block_sizes: [usize; 2]) -> Result<Floor> {
        let rd = |r: &mut BitReader, n| r.read(n).ok_or(Error::Truncated);
        match rd(r, 16)? {
            0 => {
                let order = rd(r, 8)? as usize;
                let rate = rd(r, 16)?;
                let bark_map_size = rd(r, 16)?;
                let amplitude_bits = rd(r, 6)?;
                let amplitude_offset = rd(r, 8)?;
                let count = rd(r, 4)? + 1;
                let mut floor_books = Vec::new();
                for _ in 0..count {
                    let b = rd(r, 8)? as u8;
                    let book = books.get(b as usize).ok_or(Error::Invalid("floor 0 book"))?;
                    if !book.has_values {
                        return Err(Error::Invalid("floor 0 book without values"));
                    }
                    floor_books.push(b);
                }
                if order < 1 || rate < 1 || bark_map_size < 1 {
                    return Err(Error::Invalid("floor 0 parameters"));
                }
                let map = |n: usize| -> Vec<i32> {
                    let scale = (bark_map_size as f64 / bark(rate as f32 / 2.0)) as f32;
                    (0..n)
                        .map(|j| {
                            let v = (bark(rate as f32 / 2.0 / n as f32 * j as f32) * scale as f64).floor();
                            (v as i32).min(bark_map_size as i32 - 1)
                        })
                        .collect()
                };
                let maps = [map(block_sizes[0] / 2), map(block_sizes[1] / 2)];
                Ok(Floor::Zero(Floor0 {
                    order,
                    bark_map_size,
                    amplitude_bits,
                    amplitude_offset,
                    books: floor_books,
                    maps,
                }))
            }
            1 => {
                let partitions = rd(r, 5)? as usize;
                let mut partition_class = Vec::with_capacity(partitions);
                let mut max_class = -1i32;
                for _ in 0..partitions {
                    let c = rd(r, 4)? as u8;
                    max_class = max_class.max(c as i32);
                    partition_class.push(c);
                }
                let mut class_dim = [0u8; 16];
                let mut class_subclasses = [0u8; 16];
                let mut class_book = [0u8; 16];
                let mut class_subbooks = [[-1i16; 8]; 16];
                for c in 0..(max_class + 1) as usize {
                    class_dim[c] = rd(r, 3)? as u8 + 1;
                    class_subclasses[c] = rd(r, 2)? as u8;
                    if class_subclasses[c] != 0 {
                        class_book[c] = rd(r, 8)? as u8;
                        if class_book[c] as usize >= books.len() {
                            return Err(Error::Invalid("floor 1 class book"));
                        }
                    }
                    for k in 0..1 << class_subclasses[c] {
                        let b = rd(r, 8)? as i16 - 1;
                        if b >= books.len() as i16 {
                            return Err(Error::Invalid("floor 1 subclass book"));
                        }
                        class_subbooks[c][k] = b;
                    }
                }
                let multiplier = rd(r, 2)? as i32 + 1;
                let range_bits = rd(r, 4)?;
                // Four bits: at most 2^15, which fits.
                let mut xs = vec![0u16, (1u32 << range_bits) as u16];
                for &c in &partition_class {
                    for _ in 0..class_dim[c as usize] {
                        if xs.len() >= MAX_POSTS {
                            return Err(Error::Invalid("floor 1 has too many posts"));
                        }
                        xs.push(rd(r, range_bits)? as u16);
                    }
                }
                let mut sorted: Vec<u8> = (0..xs.len() as u8).collect();
                sorted.sort_by_key(|&i| xs[i as usize]);
                if sorted.windows(2).any(|w| xs[w[0] as usize] == xs[w[1] as usize]) {
                    return Err(Error::Invalid("floor 1 posts repeat"));
                }
                let mut low = Vec::with_capacity(xs.len());
                let mut high = Vec::with_capacity(xs.len());
                for i in 2..xs.len() {
                    let x = xs[i];
                    let (mut lo, mut hi) = (0usize, 1usize);
                    for j in 0..i {
                        if xs[j] < x && xs[j] > xs[lo] {
                            lo = j;
                        }
                        if xs[j] > x && xs[j] < xs[hi] {
                            hi = j;
                        }
                    }
                    low.push(lo as u8);
                    high.push(hi as u8);
                }
                Ok(Floor::One(Box::new(Floor1 {
                    partition_class,
                    class_dim,
                    class_subclasses,
                    class_book,
                    class_subbooks,
                    multiplier,
                    xs,
                    sorted,
                    low,
                    high,
                })))
            }
            _ => Err(Error::Invalid("floor type")),
        }
    }

    /// The largest floor 0 order (to size the decoded coefficients' buffers).
    pub fn max_order(&self) -> usize {
        match self {
            Floor::Zero(f) => f.order,
            Floor::One(_) => 0,
        }
    }

    /// Decodes one channel's floor from the packet (the specification's first floor step). At the end of the
    /// packet the floor is unused, as the specification says.
    pub fn decode(&self, r: &mut BitReader, books: &[Codebook], out: &mut FloorData, scratch: &mut Vec<f32>) {
        out.used = match self {
            Floor::Zero(f) => f.decode(r, books, out, scratch).is_some(),
            Floor::One(f) => f.decode(r, books, out).is_some(),
        };
    }

    /// Multiplies the channel's spectrum (`n/2` values) by the floor curve.
    pub fn apply(&self, data: &FloorData, long: bool, spectrum: &mut [f32]) {
        match self {
            Floor::Zero(f) => f.apply(data, long, spectrum),
            Floor::One(f) => f.apply(data, spectrum),
        }
    }
}

impl Floor0 {
    fn decode(&self, r: &mut BitReader, books: &[Codebook], out: &mut FloorData, scratch: &mut Vec<f32>) -> Option<()> {
        // Amplitudes may be up to 63 bits.
        let amplitude = if self.amplitude_bits > 32 {
            let low = r.read(32)? as u64;
            low | (r.read(self.amplitude_bits - 32)? as u64) << 32
        } else {
            r.read(self.amplitude_bits)? as u64
        };
        if amplitude == 0 {
            return None;
        }
        let number = r.read(ilog(self.books.len() as u32))? as usize;
        let book = &books[*self.books.get(number)? as usize];
        out.lsp.clear();
        while out.lsp.len() < self.order {
            let entry = book.decode(r)?;
            let v = book.vector(entry, scratch);
            let take = v.len().min(self.order - out.lsp.len());
            out.lsp.extend_from_slice(&v[..take]);
        }
        // Each vector continues from the last value of the one before.
        let mut last = 0f32;
        let mut j = 0;
        while j < self.order {
            let mut k = 0;
            while j < self.order && k < book.dim {
                out.lsp[j] += last;
                j += 1;
                k += 1;
            }
            last = out.lsp[j - 1];
        }
        let max = ((1u128 << self.amplitude_bits) - 1) as f32;
        out.amplitude = amplitude as f32 / max * self.amplitude_offset as f32;
        Some(())
    }

    /// libvorbis's `vorbis_lsp_to_curve`.
    fn apply(&self, data: &FloorData, long: bool, curve: &mut [f32]) {
        if !data.used {
            curve.fill(0.0);
            return;
        }
        let map = &self.maps[long as usize];
        let n = map.len().min(curve.len());
        let m = self.order;
        let wdel = (std::f64::consts::PI / self.bark_map_size as f64) as f32;
        let mut lsp = [0f32; 256];
        for (l, &v) in lsp.iter_mut().zip(&data.lsp) {
            *l = (2.0 * (v as f64).cos()) as f32;
        }
        let amp = data.amplitude as f64;
        let offset = self.amplitude_offset as f32 as f64;
        let mut i = 0;
        while i < n {
            let k = map[i];
            let mut p = 0.5f32;
            let mut q = 0.5f32;
            let w = (2.0 * ((wdel * k as f32) as f64).cos()) as f32;
            let mut j = 1;
            while j < m {
                q *= w - lsp[j - 1];
                p *= w - lsp[j];
                j += 2;
            }
            if j == m {
                // An odd order. `4 - w^2` (which cancels near the ends of the spectrum) with one rounding, as
                // libvorbis built with fused multiply-adds computes it.
                q *= w - lsp[j - 1];
                let pp = p * (-w).mul_add(w, 4.0);
                p *= pp;
                let qq = q;
                q *= qq;
            } else {
                let pp = p * (2.0 - w);
                let qq = q * (2.0 + w);
                p *= pp;
                q *= qq;
            }
            let v = ((amp / ((p + q) as f64).sqrt() - offset) * 0.11512925f32 as f64).exp() as f32;
            curve[i] *= v;
            i += 1;
            while i < n && map[i] == k {
                curve[i] *= v;
                i += 1;
            }
        }
        curve[n..].fill(0.0);
    }
}

/// libvorbis's `FLOOR1_fromdB_LOOKUP`: 256 steps of 7/256 decades up to 1.
fn from_db_table() -> &'static [f32; 256] {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| 10f64.powf((i as f64 - 255.0) * 7.0 / 256.0) as f32))
}

/// libvorbis's `render_point`: the Y of `x` on the line between two posts.
fn render_point(x0: i32, x1: i32, y0: i32, y1: i32, x: i32) -> i32 {
    let y0 = y0 & 0x7fff;
    let y1 = y1 & 0x7fff;
    let dy = y1 - y0;
    let adx = x1 - x0;
    let err = dy.abs() * (x - x0);
    let off = err / adx;
    if dy < 0 { y0 - off } else { y0 + off }
}

/// libvorbis's `render_line`: multiplies `d[x0..min(x1, n)]` by the line's dB values.
fn render_line(n: usize, x0: i32, x1: i32, y0: i32, y1: i32, d: &mut [f32]) {
    let table = from_db_table();
    let dy = y1 - y0;
    let adx = x1 - x0;
    let base = dy / adx;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let ady = dy.abs() - (base * adx).abs();
    let end = (x1 as usize).min(n);
    let mut x = x0 as usize;
    let mut y = y0;
    let mut err = 0;
    if x < end {
        d[x] *= table[y.clamp(0, 255) as usize];
    }
    x += 1;
    while x < end {
        err += ady;
        if err >= adx {
            err -= adx;
            y += sy;
        } else {
            y += base;
        }
        d[x] *= table[y.clamp(0, 255) as usize];
        x += 1;
    }
}

impl Floor1 {
    fn decode(&self, r: &mut BitReader, books: &[Codebook], out: &mut FloorData) -> Option<()> {
        if !r.flag()? {
            return None;
        }
        let range = [256, 128, 86, 64][self.multiplier as usize - 1];
        let ys = &mut out.ys;
        let bits = ilog(range as u32 - 1);
        ys[0] = r.read(bits)? as i32;
        ys[1] = r.read(bits)? as i32;
        let mut offset = 2;
        for &class in &self.partition_class {
            let class = class as usize;
            let dim = self.class_dim[class] as usize;
            let sub_bits = self.class_subclasses[class] as u32;
            let mask = (1u32 << sub_bits) - 1;
            let mut cval = if sub_bits > 0 { books[self.class_book[class] as usize].decode(r)? } else { 0 };
            for y in &mut ys[offset..offset + dim] {
                let book = self.class_subbooks[class][(cval & mask) as usize];
                cval >>= sub_bits;
                *y = if book >= 0 { books[book as usize].decode(r)? as i32 } else { 0 };
            }
            offset += dim;
        }
        // Amplitude values from the predictions of the neighbors (libvorbis's integer steps, bit 15 marking a
        // post that is not used).
        for i in 2..self.xs.len() {
            let lo = self.low[i - 2] as usize;
            let hi = self.high[i - 2] as usize;
            let predicted = render_point(self.xs[lo] as i32, self.xs[hi] as i32, ys[lo], ys[hi], self.xs[i] as i32);
            let hiroom = range - predicted;
            let loroom = predicted;
            let room = hiroom.min(loroom) << 1;
            let mut val = ys[i];
            if val != 0 {
                if val >= room {
                    val = if hiroom > loroom { val - loroom } else { -1 - (val - hiroom) };
                } else if val & 1 != 0 {
                    val = -((val + 1) >> 1);
                } else {
                    val >>= 1;
                }
                ys[i] = (val + predicted) & 0x7fff;
                ys[lo] &= 0x7fff;
                ys[hi] &= 0x7fff;
            } else {
                ys[i] = predicted | 0x8000;
            }
        }
        Some(())
    }

    fn apply(&self, data: &FloorData, out: &mut [f32]) {
        if !data.used {
            out.fill(0.0);
            return;
        }
        let n = out.len();
        let ys = &data.ys;
        let mut hx = 0;
        let mut lx = 0;
        let mut ly = (ys[0] * self.multiplier).clamp(0, 255);
        for &current in &self.sorted[1..] {
            let current = current as usize;
            let hy = ys[current] & 0x7fff;
            if hy == ys[current] {
                hx = self.xs[current] as i32;
                let hy = (hy * self.multiplier).clamp(0, 255);
                render_line(n, lx, hx, ly, hy, out);
                lx = hx;
                ly = hy;
            }
        }
        let table = from_db_table();
        for v in out.iter_mut().skip(hx as usize) {
            *v *= table[ly as usize];
        }
    }
}
