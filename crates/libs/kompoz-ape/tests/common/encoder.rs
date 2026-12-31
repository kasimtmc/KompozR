//! The tests' own Monkey's Audio encoder: each stage the inverse of the decoder's, written from the format (the
//! channels' decorrelation, the predictor, the NN filters run backwards, the range coder, the frames' CRC and flags,
//! the descriptor, header and seek table). What it writes is checked by ffmpeg's decoder (an independent one) before
//! KompozR's decoder is compared with it, so its files are real APE files.

/// What a file is made with.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// 3950 to 3990.
    pub version: u16,
    /// 1000 to 5000.
    pub level: u16,
    pub bits: u16,
    pub channels: u16,
    pub rate: u32,
    /// Sample frames a frame (files before 3980 have 294912, which their header can't say otherwise).
    pub blocks_per_frame: u32,
}

impl Params {
    pub fn new(version: u16, level: u16, bits: u16, channels: u16) -> Params {
        let blocks_per_frame = if version < 3980 { 73728 * 4 } else { 9000 };
        Params { version, level, bits, channels, rate: 44100, blocks_per_frame }
    }
}

const TOP: u32 = 1 << 31;
const BOTTOM: u32 = TOP >> 8;

const COUNTS_3980: [u32; 22] = [
    0, 19578, 36160, 48417, 56323, 60899, 63265, 64435, 64971, 65232, 65351, 65416, 65447, 65466, 65476, 65482, 65485,
    65488, 65490, 65491, 65492, 65493,
];
const COUNTS_3970: [u32; 22] = [
    0, 14824, 28224, 39348, 47855, 53994, 58171, 60926, 62682, 63786, 64463, 64878, 65126, 65276, 65365, 65419, 65450,
    65469, 65480, 65487, 65491, 65493,
];

struct RangeEncoder {
    out: Vec<u8>,
    low: u32,
    range: u32,
    buffer: u32,
    help: u32,
}

impl RangeEncoder {
    fn new() -> RangeEncoder {
        RangeEncoder { out: Vec::new(), low: 0, range: TOP, buffer: 0, help: 0 }
    }

    fn normalize(&mut self) {
        while self.range <= BOTTOM {
            if self.low < (0xFF << 23) {
                self.out.push(self.buffer as u8);
                for _ in 0..self.help {
                    self.out.push(0xFF);
                }
                self.help = 0;
                self.buffer = self.low >> 23;
            } else if self.low & TOP != 0 {
                self.out.push((self.buffer + 1) as u8);
                for _ in 0..self.help {
                    self.out.push(0);
                }
                self.help = 0;
                self.buffer = (self.low >> 23) & 0xFF;
            } else {
                self.help += 1;
            }
            self.range <<= 8;
            self.low = (self.low << 8) & (TOP - 1);
        }
    }

    fn shift(&mut self, shift: u32, cumulative: u32, width: u32) {
        self.normalize();
        let r = self.range >> shift;
        self.low += r * cumulative;
        self.range = r * width;
    }

    fn freq(&mut self, total: u32, cumulative: u32, width: u32) {
        self.normalize();
        let r = self.range / total;
        self.low += r * cumulative;
        self.range = r * width;
    }

    fn bits(&mut self, n: u32, v: u32) {
        assert!(n <= 16 && u64::from(v) < 1u64 << n);
        self.shift(n, v, 1);
    }

    fn symbol(&mut self, counts: &[u32; 22], s: u32) {
        if s <= 20 {
            let s = s as usize;
            self.shift(16, counts[s], counts[s + 1] - counts[s]);
        } else {
            self.shift(16, s + 65472, 1);
        }
    }

    /// The end: the value's last byte, then `zeros` bytes the decoder reads ahead.
    fn finish(&mut self, zeros: usize) {
        self.normalize();
        let tmp = (self.low >> 23) + 1;
        if tmp > 0xFF {
            self.out.push((self.buffer + 1) as u8);
            for _ in 0..self.help {
                self.out.push(0);
            }
        } else {
            self.out.push(self.buffer as u8);
            for _ in 0..self.help {
                self.out.push(0xFF);
            }
        }
        self.help = 0;
        self.out.push(tmp as u8);
        self.out.extend(std::iter::repeat_n(0, zeros));
    }
}

#[derive(Clone, Copy)]
struct Rice {
    k: u32,
    ksum: u32,
}

impl Rice {
    fn new() -> Rice {
        Rice { k: 10, ksum: 16 << 10 }
    }
    fn update(&mut self, x: u32) {
        let lim = if self.k > 0 { 1u32 << (self.k + 4) } else { 0 };
        self.ksum = self.ksum.wrapping_add(x.wrapping_add(1) / 2).wrapping_sub(self.ksum.wrapping_add(16) >> 5);
        if self.ksum < lim {
            self.k -= 1;
        } else if self.ksum >= 1 << (self.k + 5) && self.k < 24 {
            self.k += 1;
        }
    }
}

fn unsigned(v: i32) -> u32 {
    if v > 0 { (v as u32) * 2 - 1 } else { v.unsigned_abs() * 2 }
}

fn value_3990(rc: &mut RangeEncoder, rice: &mut Rice, v: i32) {
    let x = unsigned(v);
    let pivot = (rice.ksum >> 5).max(1);
    let overflow = x / pivot;
    let base = x % pivot;
    if overflow < 63 {
        rc.symbol(&COUNTS_3980, overflow);
    } else {
        rc.symbol(&COUNTS_3980, 63);
        rc.bits(16, overflow >> 16);
        rc.bits(16, overflow & 0xFFFF);
    }
    if pivot < 0x10000 {
        rc.freq(pivot, base, 1);
    } else {
        let (mut hi, mut shift) = (pivot, 0);
        while hi & !0xFFFF != 0 {
            hi >>= 1;
            shift += 1;
        }
        rc.freq(hi + 1, base >> shift, 1);
        rc.freq(1 << shift, base & ((1 << shift) - 1), 1);
    }
    rice.update(x);
}

fn value_3900(rc: &mut RangeEncoder, rice: &mut Rice, v: i32) {
    let x = unsigned(v);
    let k = rice.k.saturating_sub(1);
    let overflow = x >> k;
    let (k, low) = if overflow < 63 {
        rc.symbol(&COUNTS_3970, overflow);
        (k, x & ((1u64 << k) - 1) as u32)
    } else {
        rc.symbol(&COUNTS_3970, 63);
        let n = 32 - x.leading_zeros();
        assert!(n <= 31);
        rc.bits(5, n);
        (n, x)
    };
    if k <= 16 {
        rc.bits(k, low);
    } else {
        rc.bits(16, low & 0xFFFF);
        rc.bits(k - 16, low >> 16);
    }
    rice.update(x);
}

fn sign(x: i32) -> i32 {
    i32::from(x < 0) - i32::from(x > 0)
}

const LEVELS: [&[(usize, u32)]; 5] =
    [&[], &[(16, 11)], &[(64, 11)], &[(32, 10), (256, 13)], &[(16, 11), (256, 13), (1280, 15)]];

/// An NN filter run backwards: the output known, the input it came from.
fn unfilter(data: &mut [i32], order: usize, shift: u32, old: bool) {
    let mut coeffs = vec![0i16; order];
    let mut history = vec![0i16; order + data.len()];
    let mut adapt = vec![0i16; order + data.len()];
    let mut average = 0i32;
    for (n, x) in data.iter_mut().enumerate() {
        let at = order + n;
        let output = *x;
        let mut dot = 0i32;
        for i in 0..order {
            dot = dot.wrapping_add(i32::from(coeffs[i]) * i32::from(history[at - order + i]));
        }
        let input = output.wrapping_sub(((i64::from(dot) + (1i64 << (shift - 1))) >> shift) as i32);
        let step = sign(input) as i16;
        for i in 0..order {
            coeffs[i] = coeffs[i].wrapping_add(step.wrapping_mul(adapt[at - order + i]));
        }
        *x = input;
        history[at] = output.clamp(-32768, 32767) as i16;
        if old {
            adapt[at] = if output == 0 { 0 } else { (((output >> 28) & 8) - 4) as i16 };
            adapt[at - 4] >>= 1;
            adapt[at - 8] >>= 1;
        } else {
            let m = output.unsigned_abs();
            adapt[at] = if m == 0 {
                0
            } else if i64::from(m) > i64::from(average) * 3 {
                (sign(output) * 32) as i16
            } else if i64::from(m) > i64::from(average) * 4 / 3 {
                (sign(output) * 16) as i16
            } else {
                (sign(output) * 8) as i16
            };
            average += (m as i64 - i64::from(average)) as i32 / 16;
            adapt[at - 1] >>= 1;
            adapt[at - 2] >>= 1;
            adapt[at - 8] >>= 1;
        }
    }
}

/// The predictor run backwards over a frame: the outputs known, the values it was given.
struct Unpredictor {
    buf: Vec<i32>,
    at: usize,
    last_a: [i32; 2],
    filter_a: [i32; 2],
    filter_b: [i32; 2],
    ca: [[i32; 4]; 2],
    cb: [[i32; 5]; 2],
}

impl Unpredictor {
    fn new(len: usize) -> Unpredictor {
        Unpredictor {
            buf: vec![0; len + 64],
            at: 0,
            last_a: [0; 2],
            filter_a: [0; 2],
            filter_b: [0; 2],
            ca: [[360, 317, -109, 98]; 2],
            cb: [[0; 5]; 2],
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn one(&mut self, out: i32, f: usize, da: usize, db: usize, aa: usize, ab: usize) -> i32 {
        let b = &mut self.buf[self.at..];
        b[da] = self.last_a[f];
        b[aa] = sign(b[da]);
        b[da - 1] = b[da].wrapping_sub(b[da - 1]);
        b[aa - 1] = sign(b[da - 1]);
        let mut pa = 0i32;
        for i in 0..4 {
            pa = pa.wrapping_add(b[da - i].wrapping_mul(self.ca[f][i]));
        }
        b[db] = self.filter_a[f ^ 1].wrapping_sub(self.filter_b[f].wrapping_mul(31) >> 5);
        b[ab] = sign(b[db]);
        b[db - 1] = b[db].wrapping_sub(b[db - 1]);
        b[ab - 1] = sign(b[db - 1]);
        self.filter_b[f] = self.filter_a[f ^ 1];
        let mut pb = 0i32;
        for i in 0..5 {
            pb = pb.wrapping_add(b[db - i].wrapping_mul(self.cb[f][i]));
        }
        let last = out.wrapping_sub(self.filter_a[f].wrapping_mul(31) >> 5);
        let value = last.wrapping_sub(pa.wrapping_add(pb >> 1) >> 10);
        self.last_a[f] = last;
        self.filter_a[f] = out;
        let s = sign(value);
        for i in 0..4 {
            self.ca[f][i] = self.ca[f][i].wrapping_add(b[aa - i].wrapping_mul(s));
        }
        for i in 0..5 {
            self.cb[f][i] = self.cb[f][i].wrapping_add(b[ab - i].wrapping_mul(s));
        }
        value
    }

    fn stereo(&mut self, y: &mut [i32], x: &mut [i32]) {
        for (y, x) in y.iter_mut().zip(x.iter_mut()) {
            *y = self.one(*y, 0, 50, 42, 18, 10);
            *x = self.one(*x, 1, 34, 26, 14, 5);
            self.at += 1;
        }
    }

    fn mono(&mut self, data: &mut [i32]) {
        let mut current = 0i32;
        for v in data {
            let b = &mut self.buf[self.at..];
            b[50] = current;
            b[49] = b[50].wrapping_sub(b[49]);
            let mut p = 0i32;
            for i in 0..4 {
                p = p.wrapping_add(b[50 - i].wrapping_mul(self.ca[0][i]));
            }
            current = (*v).wrapping_sub(self.filter_a[0].wrapping_mul(31) >> 5);
            let a = current.wrapping_sub(p >> 10);
            b[18] = sign(b[50]);
            b[17] = sign(b[49]);
            let s = sign(a);
            for i in 0..4 {
                self.ca[0][i] = self.ca[0][i].wrapping_add(b[18 - i].wrapping_mul(s));
            }
            self.at += 1;
            self.filter_a[0] = *v;
            *v = a;
        }
    }
}

/// The CRC-32 of a frame's samples as a WAVE file holds them.
fn crc(samples: &[i32], bits: u16) -> u32 {
    let mut crc = u32::MAX;
    let mut byte = |b: u8| {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    };
    for &s in samples {
        match bits {
            8 => byte((s + 128) as u8),
            16 => (s as i16).to_le_bytes().into_iter().for_each(&mut byte),
            _ => s.to_le_bytes()[..3].iter().for_each(|&b| byte(b)),
        }
    }
    !crc
}

/// One frame's bytes in reading order.
fn frame(p: &Params, samples: &[i32]) -> Vec<u8> {
    let ch = usize::from(p.channels);
    let n = samples.len() / ch;
    let l: Vec<i32> = samples.iter().step_by(ch).copied().collect();
    let r: Vec<i32> = if ch == 2 { samples.iter().skip(1).step_by(2).copied().collect() } else { Vec::new() };
    let silent = samples.iter().all(|&s| s == 0);
    let pseudo = ch == 2 && !silent && l == r;
    let flags = if silent {
        if ch == 2 { 3 } else { 1 }
    } else if pseudo {
        4
    } else {
        0
    };
    let mut out = Vec::new();
    let c = crc(samples, p.bits) >> 1;
    if flags != 0 {
        out.extend((c | 0x8000_0000).to_be_bytes());
        out.extend((flags as u32).to_be_bytes());
    } else {
        out.extend(c.to_be_bytes());
    }
    let mut rc = RangeEncoder::new();
    if !silent {
        let old = p.version < 3980;
        let levels = LEVELS[usize::from(p.level / 1000 - 1)];
        let mut pred = Unpredictor::new(n);
        if ch == 1 || pseudo {
            let mut a = l;
            pred.mono(&mut a);
            for &(order, shift) in levels.iter().rev() {
                unfilter(&mut a, order, shift, old);
            }
            let mut rice = Rice::new();
            for &v in &a {
                if p.version >= 3990 { value_3990(&mut rc, &mut rice, v) } else { value_3900(&mut rc, &mut rice, v) }
            }
        } else {
            let mut y: Vec<i32> = (0..n).map(|i| r[i].wrapping_sub(l[i])).collect();
            let mut x: Vec<i32> = (0..n).map(|i| l[i].wrapping_add(y[i] / 2)).collect();
            pred.stereo(&mut y, &mut x);
            for &(order, shift) in levels.iter().rev() {
                unfilter(&mut y, order, shift, old);
                unfilter(&mut x, order, shift, old);
            }
            let (mut ry, mut rx) = (Rice::new(), Rice::new());
            for i in 0..n {
                if p.version >= 3990 {
                    value_3990(&mut rc, &mut ry, y[i]);
                    value_3990(&mut rc, &mut rx, x[i]);
                } else {
                    value_3900(&mut rc, &mut ry, y[i]);
                    value_3900(&mut rc, &mut rx, x[i]);
                }
            }
        }
    }
    rc.finish(3);
    out.extend(rc.out);
    out
}

/// A whole `.ape` file of `samples` (interleaved).
pub fn encode(p: &Params, samples: &[i32]) -> Vec<u8> {
    let ch = usize::from(p.channels);
    let per = p.blocks_per_frame as usize * ch;
    let frames: Vec<Vec<u8>> = samples.chunks(per).map(|f| frame(p, f)).collect();
    let total = frames.len() as u32;
    let final_blocks = (samples.len() / ch - (frames.len() - 1) * p.blocks_per_frame as usize) as u32;
    // (the frames' bytes in reading order, then as the file stores them: each 32-bit word's bytes turned around)
    let mut stream = Vec::new();
    let mut offsets = Vec::new();
    for f in &frames {
        offsets.push(stream.len() as u32);
        stream.extend(f);
    }
    while !stream.len().is_multiple_of(4) {
        stream.push(0);
    }
    let stored: Vec<u8> = stream.chunks(4).flat_map(|w| [w[3], w[2], w[1], w[0]]).collect();
    let flags: u16 = 32
        | if p.bits == 8 {
            1
        } else if p.bits == 24 {
            8
        } else {
            0
        };
    let mut out = b"MAC ".to_vec();
    out.extend(p.version.to_le_bytes());
    let seek_bytes = 4 * total;
    if p.version >= 3980 {
        out.extend(0u16.to_le_bytes());
        for v in [52, 24, seek_bytes, 0, stored.len() as u32, 0, 0] {
            out.extend(u32::to_le_bytes(v));
        }
        out.extend([0; 16]);
        out.extend(p.level.to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend(p.blocks_per_frame.to_le_bytes());
        out.extend(final_blocks.to_le_bytes());
        out.extend(total.to_le_bytes());
        out.extend(p.bits.to_le_bytes());
        out.extend(p.channels.to_le_bytes());
        out.extend(p.rate.to_le_bytes());
    } else {
        assert_eq!(p.blocks_per_frame, 73728 * 4);
        out.extend(p.level.to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend(p.channels.to_le_bytes());
        out.extend(p.rate.to_le_bytes());
        for v in [0, 0, total, final_blocks] {
            out.extend(u32::to_le_bytes(v));
        }
    }
    let first = out.len() as u32 + seek_bytes;
    for o in offsets {
        out.extend((first + o).to_le_bytes());
    }
    out.extend(stored);
    out
}
