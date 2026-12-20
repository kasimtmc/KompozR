//! Layer III (ISO/IEC 11172-3 2.4.1.7 and 2.4.3.4, with ISO/IEC 13818-3's lower sampling frequencies and
//! MPEG-2.5's): side information, the bit reservoir, scalefactors, Huffman decoding, requantization, short block
//! reordering, mid/side and intensity stereo, alias reduction, the IMDCT with its four windows, overlap-add and
//! frequency inversion, into subband samples for the synthesis filterbank.

use std::f64::consts::{PI, SQRT_2};
use std::sync::OnceLock;

use crate::bits::BitReader;
use crate::header::{FrameHeader, Mode, Version};
use crate::huffman::Tables as Huffman;
use crate::simd::multiversion;
use crate::synth::Synth;
use crate::{Error, crc};

/// One granule's side information for one channel.
#[derive(Clone, Copy, Default)]
struct Granule {
    part2_3_length: usize,
    big_values: usize,
    global_gain: i32,
    scalefac_compress: u32,
    /// 0 normal, 1 start, 2 short, 3 stop.
    block_type: u8,
    mixed: bool,
    table_select: [u8; 3],
    subblock_gain: [i32; 3],
    /// Where the second and third big-values regions start (lines).
    region1_start: usize,
    region2_start: usize,
    preflag: bool,
    scalefac_scale: bool,
    count1_table_b: bool,
}

/// A frame's side information.
#[derive(Clone, Copy, Default)]
struct SideInfo {
    main_data_begin: usize,
    scfsi: [[bool; 4]; 2],
    granules: [[Granule; 2]; 2],
}

/// A channel's scalefactors, and for intensity stereo the illegal position of each band.
#[derive(Clone, Copy)]
struct Scalefactors {
    l: [u8; 22],
    s: [[u8; 3]; 13],
    /// The intensity position meaning "not intensity coded" per band: 7 in MPEG-1, `2^slen - 1` in MPEG-2.
    l_illegal: [u8; 22],
    s_illegal: [[u8; 3]; 13],
}

impl Default for Scalefactors {
    fn default() -> Scalefactors {
        Scalefactors { l: [0; 22], s: [[0; 3]; 13], l_illegal: [7; 22], s_illegal: [[7; 3]; 13] }
    }
}

/// Scalefactor band boundaries (lines) of one sampling rate: long blocks (22 bands) and short blocks (13 bands of
/// each window).
struct Bands {
    long: [u16; 23],
    short: [u16; 14],
}

/// The bands by sampling rate: 44.1, 48, 32, 22.05, 24, 16, 11.025, 12 and 8 kHz (ISO/IEC 11172-3 Table 3-B.8,
/// ISO/IEC 13818-3 Table B.2, and MPEG-2.5's). MPEG-2.5 is Fraunhofer's extension, in no ISO standard: its 11.025
/// and 12 kHz use 16 kHz's bands, and 8 kHz's are 16 kHz's at twice the width up to line 476 (long) and 160
/// (short), the rest filled out to the 576 lines as the encoders that write MPEG-2.5 lay them.
#[rustfmt::skip]
const BANDS: [Bands; 9] = [
    Bands {
        long: [0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 52, 62, 74, 90, 110, 134, 162, 196, 238, 288, 342, 418, 576],
        short: [0, 4, 8, 12, 16, 22, 30, 40, 52, 66, 84, 106, 136, 192],
    },
    Bands {
        long: [0, 4, 8, 12, 16, 20, 24, 30, 36, 42, 50, 60, 72, 88, 106, 128, 156, 190, 230, 276, 330, 384, 576],
        short: [0, 4, 8, 12, 16, 22, 28, 38, 50, 64, 80, 100, 126, 192],
    },
    Bands {
        long: [0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 54, 66, 82, 102, 126, 156, 194, 240, 296, 364, 448, 550, 576],
        short: [0, 4, 8, 12, 16, 22, 30, 42, 58, 78, 104, 138, 180, 192],
    },
    Bands {
        long: [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576],
        short: [0, 4, 8, 12, 18, 24, 32, 42, 56, 74, 100, 132, 174, 192],
    },
    Bands {
        long: [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 114, 136, 162, 194, 232, 278, 332, 394, 464, 540, 576],
        short: [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 136, 180, 192],
    },
    Bands {
        long: [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576],
        short: [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192],
    },
    Bands {
        long: [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576],
        short: [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192],
    },
    Bands {
        long: [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576],
        short: [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192],
    },
    Bands {
        long: [0, 12, 24, 36, 48, 60, 72, 88, 108, 132, 160, 192, 232, 280, 336, 400, 476, 566, 568, 570, 572, 574, 576],
        short: [0, 8, 16, 24, 36, 52, 72, 96, 124, 160, 162, 164, 166, 192],
    },
];

fn bands(h: &FrameHeader) -> &'static Bands {
    let base = match h.version {
        Version::Mpeg1 => 0,
        Version::Mpeg2 => 3,
        Version::Mpeg25 => 6,
    };
    let rate = match h.sample_rate {
        44100 | 22050 | 11025 => 0,
        48000 | 24000 | 12000 => 1,
        _ => 2,
    };
    &BANDS[base + rate]
}

/// MPEG-1's scalefactor lengths by scalefac_compress (ISO/IEC 11172-3 2.4.2.7).
const SLEN: [(u32, u32); 16] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (3, 0),
    (1, 1),
    (1, 2),
    (1, 3),
    (2, 1),
    (2, 2),
    (2, 3),
    (3, 1),
    (3, 2),
    (3, 3),
    (4, 2),
    (4, 3),
];

/// The preemphasis added to long blocks' scalefactors when preflag is set (ISO/IEC 11172-3 Table 3-B.6).
const PRETAB: [u8; 22] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 3, 2, 0];

/// MPEG-2's numbers of scalefactors in each of the four parts, by the scalefactor table (ISO/IEC 13818-3
/// 2.4.3.2) and block kind (long, short, mixed).
const NR_OF_SFB: [[[u8; 4]; 3]; 6] = [
    [[6, 5, 5, 5], [9, 9, 9, 9], [6, 9, 9, 9]],
    [[6, 5, 7, 3], [9, 9, 12, 6], [6, 9, 12, 6]],
    [[11, 10, 0, 0], [18, 18, 0, 0], [15, 18, 0, 0]],
    [[7, 7, 7, 0], [12, 12, 12, 0], [6, 15, 12, 0]],
    [[6, 6, 6, 3], [12, 9, 9, 6], [6, 12, 9, 6]],
    [[8, 8, 5, 0], [15, 12, 9, 0], [6, 18, 9, 0]],
];

/// The constant tables.
struct Tables {
    /// `i^(4/3)`.
    pow43: Vec<f32>,
    /// `2^(q/4)` for `q` from `-GAIN_OFFSET`.
    gain: Vec<f32>,
    /// The long IMDCT with each block type's window folded in: `[block type][k][i]`.
    imdct36: [[[f32; 36]; 18]; 4],
    /// The short IMDCT with its window folded in: `[k][i]`.
    imdct12: [[f32; 12]; 6],
    /// The alias reduction butterflies' `cs` and `ca`.
    alias: [(f32, f32); 8],
}

const GAIN_OFFSET: i32 = 480;
const GAIN_LEN: usize = 560;

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let pow43 = (0..8207).map(|i| (i as f64).powf(4.0 / 3.0) as f32).collect();
        let gain = (0..GAIN_LEN as i32).map(|i| 2f64.powf((i - GAIN_OFFSET) as f64 / 4.0) as f32).collect();
        let window = |bt: usize, i: usize| -> f64 {
            let long = (PI / 36.0 * (i as f64 + 0.5)).sin();
            match bt {
                1 => match i {
                    0..18 => long,
                    18..24 => 1.0,
                    24..30 => (PI / 12.0 * (i as f64 - 18.0 + 0.5)).sin(),
                    _ => 0.0,
                },
                3 => match i {
                    0..6 => 0.0,
                    6..12 => (PI / 12.0 * (i as f64 - 6.0 + 0.5)).sin(),
                    12..18 => 1.0,
                    _ => long,
                },
                _ => long,
            }
        };
        let mut imdct36 = [[[0f32; 36]; 18]; 4];
        for (bt, m) in imdct36.iter_mut().enumerate() {
            for (k, row) in m.iter_mut().enumerate() {
                for (i, v) in row.iter_mut().enumerate() {
                    let c = (PI / 72.0 * (2 * i + 1 + 18) as f64 * (2 * k + 1) as f64).cos();
                    *v = (c * window(bt, i)) as f32;
                }
            }
        }
        let mut imdct12 = [[0f32; 12]; 6];
        for (k, row) in imdct12.iter_mut().enumerate() {
            for (i, v) in row.iter_mut().enumerate() {
                let c = (PI / 24.0 * (2 * i + 1 + 6) as f64 * (2 * k + 1) as f64).cos();
                *v = (c * (PI / 12.0 * (i as f64 + 0.5)).sin()) as f32;
            }
        }
        const C: [f64; 8] = [-0.6, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037];
        let alias = C.map(|c| {
            let d = (1.0 + c * c).sqrt();
            ((1.0 / d) as f32, (c / d) as f32)
        });
        Tables { pow43, gain, imdct36, imdct12, alias }
    })
}

/// The longest main data a frame can carry beyond what `main_data_begin` reaches back to.
const RESERVOIR: usize = 511;

/// Layer III's state between frames and its working buffers.
pub(crate) struct Layer3 {
    /// The main data of the frames before (at most [`RESERVOIR`] bytes are kept) and of the frame being decoded.
    reservoir: Vec<u8>,
    /// Each channel's second half of the last IMDCT outputs, by subband (18 each).
    overlap: [[f32; 576]; 2],
    scalefactors: [Scalefactors; 2],
    /// The dequantized spectrum of each channel.
    xr: [[f32; 576]; 2],
    /// The Huffman-decoded values.
    values: [i32; 576],
    /// Subband samples for the filterbank, per slot.
    slots: [[f32; 32]; 18],
}

impl Layer3 {
    pub(crate) fn new() -> Layer3 {
        Layer3 {
            reservoir: Vec::with_capacity(RESERVOIR + 4096),
            overlap: [[0.0; 576]; 2],
            scalefactors: [Scalefactors::default(); 2],
            xr: [[0.0; 576]; 2],
            values: [0; 576],
            slots: [[0.0; 32]; 18],
        }
    }

    pub(crate) fn reset(&mut self) {
        self.reservoir.clear();
        self.overlap = [[0.0; 576]; 2];
        self.scalefactors = [Scalefactors::default(); 2];
    }

    /// Decodes a frame (whole, header first) into `out`: `h.samples` interleaved samples of each channel.
    pub(crate) fn decode(
        &mut self,
        h: &FrameHeader,
        frame: &[u8],
        synth: &mut [Synth; 2],
        out: &mut [f32],
    ) -> Result<(), Error> {
        let nch = h.channels as usize;
        let side_start = 4 + 2 * h.crc as usize;
        let side_len = h.side_info_len();
        let side = frame.get(side_start..side_start + side_len).ok_or(Error::Truncated)?;
        let main = &frame[side_start + side_len..];
        let crc_ok = !h.crc || crc::check(frame, side_len * 8);
        let side_info = parse_side_info(h, side);

        // The main data: what the reservoir holds of earlier frames, then this frame's.
        let held = self.reservoir.len();
        if held > RESERVOIR {
            self.reservoir.drain(..held - RESERVOIR);
        }
        let held = self.reservoir.len();
        self.reservoir.extend_from_slice(main);
        let mut si = side_info?;
        // Granules whose main data starts before what is held (the first frames after a seek) are silent, as are
        // those of a frame whose CRC doesn't match.
        let usable = crc_ok && si.main_data_begin <= held;
        let begin = held.saturating_sub(si.main_data_begin);

        let bands = bands(h);
        let granules = if h.is_lsf() { 1 } else { 2 };
        let reservoir = std::mem::take(&mut self.reservoir);
        let data = &reservoir[begin..];
        let mut br = BitReader::new(data);
        let mut bit = 0usize;
        let mut result = Ok(());
        for gr in 0..granules {
            let mut nonzero = [0usize; 2];
            for ch in 0..nch {
                let g = &mut si.granules[gr][ch];
                let end = bit + g.part2_3_length;
                br.set_pos(bit);
                let ok = usable && end <= br.len() && {
                    let intensity_right = ch == 1 && h.mode == Mode::JointStereo && h.mode_extension & 1 != 0;
                    let r = self.read_channel(h, g, &si.scfsi[ch], gr, ch, intensity_right, &mut br, end);
                    match r {
                        Ok(n) => {
                            nonzero[ch] = n;
                            true
                        }
                        Err(e) => {
                            result = Err(e);
                            false
                        }
                    }
                };
                if ok {
                    nonzero[ch] = requantize(
                        &mut self.xr[ch],
                        &self.values,
                        &self.scalefactors[ch],
                        g,
                        bands,
                        h.is_lsf(),
                        nonzero[ch],
                    );
                } else {
                    self.xr[ch] = [0.0; 576];
                    nonzero[ch] = 0;
                }
                bit = end;
            }
            if nch == 2 && h.mode == Mode::JointStereo && h.mode_extension != 0 {
                self.stereo(h, &si.granules[gr], bands, &mut nonzero);
            }
            for ch in 0..nch {
                self.hybrid(&si.granules[gr][ch], bands, h.is_lsf(), ch, nonzero[ch]);
                synth[ch].run(&self.slots, &mut out[gr * 576 * nch + ch..], nch);
            }
        }
        self.reservoir = reservoir;
        result
    }

    /// Reads a channel's scalefactors and Huffman-coded values of one granule (the reader at its start, its data
    /// ending at bit `end`); the number of lines that may be nonzero.
    #[allow(clippy::too_many_arguments)]
    fn read_channel(
        &mut self,
        h: &FrameHeader,
        g: &mut Granule,
        scfsi: &[bool; 4],
        gr: usize,
        ch: usize,
        intensity_right: bool,
        br: &mut BitReader,
        end: usize,
    ) -> Result<usize, Error> {
        if h.is_lsf() {
            read_scalefactors_lsf(&mut self.scalefactors[ch], g, intensity_right, br);
        } else {
            read_scalefactors(&mut self.scalefactors[ch], g, scfsi, gr, br);
        }
        if br.pos() > end {
            return Err(Error::Invalid("scalefactors longer than part2_3_length"));
        }
        huffman(g, br, end, &mut self.values)
    }

    /// Joint stereo: mid/side and intensity stereo of one granule.
    fn stereo(&mut self, h: &FrameHeader, g: &[Granule; 2], bands: &Bands, nonzero: &mut [usize; 2]) {
        let ms = h.mode_extension & 2 != 0;
        let intensity = h.mode_extension & 1 != 0;
        let lsf = h.is_lsf();
        let right = &g[1];
        let [xr0, xr1] = &mut self.xr;
        // Where intensity stereo starts: above the coded right channel's last nonzero value (before mid/side
        // fills it): a long band, or a short band per window (for a mixed block, its long bands too when the
        // short part is all zero).
        let band_after = |i: usize| bands.long.iter().rposition(|&b| b as usize <= i).unwrap_or(0) + 1;
        let long_bands = match (right.block_type, right.mixed) {
            (2, false) => 0,
            (2, true) => {
                if lsf {
                    6
                } else {
                    8
                }
            }
            _ => 22,
        };
        let first_short = if right.mixed { 3 } else { 0 };
        let short_lines = |sfb: usize, w: usize| {
            let s = bands.short[sfb] as usize;
            (s..bands.short[sfb + 1] as usize).map(move |f| 3 * f + w)
        };
        let mut long_first = long_bands;
        let mut short_first = [13; 3];
        if intensity {
            if right.block_type == 2 {
                for (w, first) in short_first.iter_mut().enumerate() {
                    *first = (first_short..13)
                        .rev()
                        .find(|&sfb| short_lines(sfb, w).any(|i| xr1[i] != 0.0))
                        .map_or(first_short, |sfb| sfb + 1);
                }
            }
            // A mixed block's long bands only when no window has anything above them.
            if right.block_type != 2 || (right.mixed && short_first.iter().all(|&f| f <= 3)) {
                let end = bands.long[long_bands] as usize;
                long_first = xr1[..end].iter().rposition(|&v| v != 0.0).map_or(0, band_after);
            }
        }
        if ms {
            let r = std::f32::consts::FRAC_1_SQRT_2;
            for i in 0..nonzero[0].max(nonzero[1]) {
                let (m, s) = (xr0[i], xr1[i]);
                xr0[i] = (m + s) * r;
                xr1[i] = (m - s) * r;
            }
        }
        if intensity {
            let sf = &self.scalefactors[1];
            // After mid/side, the left channel holds the intensity values over sqrt(2).
            let scale = if ms { SQRT_2 } else { 1.0 };
            let ratio = |pos: u8| -> (f32, f32) {
                let (l, r) = if lsf {
                    let io = if right.scalefac_compress & 1 != 0 { 0.5f64.sqrt() } else { 0.5f64.powf(0.25) };
                    match pos {
                        0 => (1.0, 1.0),
                        p if p & 1 != 0 => (io.powi((p as i32 + 1) / 2), 1.0),
                        p => (1.0, io.powi(p as i32 / 2)),
                    }
                } else {
                    let t = (pos as f64 * PI / 12.0).tan();
                    if pos == 6 { (1.0, 0.0) } else { (t / (1.0 + t), 1.0 / (1.0 + t)) }
                };
                let (l, r) = (l * scale, r * scale);
                if l.is_finite() && r.is_finite() { (l as f32, r as f32) } else { (0.0, 0.0) }
            };
            let mut apply = |lines: &mut dyn Iterator<Item = usize>, pos: u8| {
                let (kl, kr) = ratio(pos);
                for i in lines {
                    let v = xr0[i];
                    xr0[i] = v * kl;
                    xr1[i] = v * kr;
                }
            };
            // Long bands (the last, without a scalefactor, takes the one before it).
            for sfb in long_first..long_bands {
                let b = sfb.min(20);
                if sf.l[b] != sf.l_illegal[b] {
                    apply(&mut (bands.long[sfb] as usize..bands.long[sfb + 1] as usize), sf.l[b]);
                }
            }
            for (w, &first) in short_first.iter().enumerate() {
                for sfb in first..13 {
                    let b = sfb.min(11);
                    if sf.s[b][w] != sf.s_illegal[b][w] {
                        apply(&mut short_lines(sfb, w), sf.s[b][w]);
                    }
                }
            }
        }
        let n = nonzero[0].max(nonzero[1]);
        *nonzero = [n, n];
    }

    /// Alias reduction, the IMDCT, overlap-add and frequency inversion of a channel's spectrum into
    /// [`Layer3::slots`].
    fn hybrid(&mut self, g: &Granule, bands: &Bands, lsf: bool, ch: usize, nonzero: usize) {
        let t = tables();
        let xr = &mut self.xr[ch];
        // The subbands transformed as long blocks.
        let long_sb = match (g.block_type, g.mixed) {
            (2, false) => 0,
            (2, true) => bands.long[if lsf { 6 } else { 8 }] as usize / 18,
            _ => 32,
        };
        for sb in 1..long_sb.min(32) {
            if 18 * sb >= nonzero + 8 {
                break;
            }
            for (i, &(cs, ca)) in t.alias.iter().enumerate() {
                let (lo, hi) = (18 * sb - 1 - i, 18 * sb + i);
                let (a, b) = (xr[lo], xr[hi]);
                xr[lo] = a * cs - b * ca;
                xr[hi] = b * cs + a * ca;
            }
        }
        let active = (nonzero + 8).div_ceil(18).min(32);
        let long_type = if g.block_type == 2 { 0 } else { g.block_type as usize };
        imdct(xr, &mut self.overlap[ch], &mut self.slots, long_sb, active, &t.imdct36[long_type], &t.imdct12);
    }
}

/// Dequantizes the values into the channel's spectrum (short blocks reordered: line `3f + w` holds window
/// `w`'s frequency `f`); the number of lines that may be nonzero.
fn requantize(
    xr: &mut [f32; 576],
    values: &[i32; 576],
    sf: &Scalefactors,
    g: &Granule,
    bands: &Bands,
    lsf: bool,
    nonzero: usize,
) -> usize {
    let t = tables();
    *xr = [0.0; 576];
    let shift = 1 + g.scalefac_scale as u32;
    let base = g.global_gain - 210;
    let gain = |q: i32| t.gain[(q + GAIN_OFFSET).clamp(0, GAIN_LEN as i32 - 1) as usize];
    let dequant = |v: i32, gain: f32| -> f32 {
        let m = t.pow43[(v.unsigned_abs() as usize).min(8206)] * gain;
        if v < 0 { -m } else { m }
    };
    // The long bands (all of a long block, the low part of a mixed one).
    let long_bands = match (g.block_type, g.mixed) {
        (2, false) => 0,
        (2, true) => {
            if lsf {
                6
            } else {
                8
            }
        }
        _ => 22,
    };
    for sfb in 0..long_bands {
        let (lo, hi) = (bands.long[sfb] as usize, (bands.long[sfb + 1] as usize).min(nonzero));
        if lo >= hi {
            break;
        }
        let pre = if g.preflag { PRETAB[sfb] as i32 } else { 0 };
        let q = base - ((sf.l[sfb] as i32 + pre) << shift);
        let gq = gain(q);
        for i in lo..hi {
            xr[i] = dequant(values[i], gq);
        }
    }
    if g.block_type != 2 {
        return nonzero;
    }
    let mut reach = nonzero.min(bands.long[long_bands] as usize);
    let first = if g.mixed { 3 } else { 0 };
    for sfb in first..13 {
        let start = bands.short[sfb] as usize;
        let width = bands.short[sfb + 1] as usize - start;
        if 3 * start >= nonzero {
            break;
        }
        for w in 0..3 {
            let q = base - 8 * g.subblock_gain[w] - ((sf.s[sfb][w] as i32) << shift);
            let gq = gain(q);
            let src = 3 * start + w * width;
            for j in 0..width {
                xr[3 * (start + j) + w] = dequant(values[src + j], gq);
            }
        }
        reach = 3 * (start + width);
    }
    reach
}

multiversion! {
    /// The IMDCT of every subband (the first `long_sb` long, the others short; those from `active` on are zero),
    /// overlap-added, frequency inverted, into time slots.
    fn imdct(xr: &[f32; 576], overlap: &mut [f32; 576], slots: &mut [[f32; 32]; 18], long_sb: usize, active: usize, long: &[[f32; 36]; 18], short: &[[f32; 12]; 6]) => imdct_impl
}

#[inline(always)]
fn imdct_impl(
    xr: &[f32; 576],
    overlap: &mut [f32; 576],
    slots: &mut [[f32; 32]; 18],
    long_sb: usize,
    active: usize,
    long: &[[f32; 36]; 18],
    short: &[[f32; 12]; 6],
) {
    for sb in 0..32 {
        let x: &[f32; 18] = xr[sb * 18..sb * 18 + 18].try_into().unwrap();
        let ov: &mut [f32; 18] = (&mut overlap[sb * 18..sb * 18 + 18]).try_into().unwrap();
        let mut z = [0f32; 36];
        if sb >= active {
            // Nothing but the last granule's tail.
        } else if sb < long_sb {
            for k in 0..18 {
                let xk = x[k];
                let row = &long[k];
                for i in 0..36 {
                    z[i] += xk * row[i];
                }
            }
        } else {
            for w in 0..3 {
                let mut y = [0f32; 12];
                for k in 0..6 {
                    let xk = x[3 * k + w];
                    let row = &short[k];
                    for i in 0..12 {
                        y[i] += xk * row[i];
                    }
                }
                for i in 0..12 {
                    z[6 + 6 * w + i] += y[i];
                }
            }
        }
        let invert = sb & 1 == 1;
        for t in 0..18 {
            let v = z[t] + ov[t];
            slots[t][sb] = if invert && t & 1 == 1 { -v } else { v };
            ov[t] = z[18 + t];
        }
    }
}

/// Parses the side information (after the header and CRC).
fn parse_side_info(h: &FrameHeader, data: &[u8]) -> Result<SideInfo, Error> {
    let nch = h.channels as usize;
    let lsf = h.is_lsf();
    let bands = bands(h);
    let mut br = BitReader::new(data);
    let mut si = SideInfo::default();
    if lsf {
        si.main_data_begin = br.read(8) as usize;
        br.skip(if nch == 1 { 1 } else { 2 });
    } else {
        si.main_data_begin = br.read(9) as usize;
        br.skip(if nch == 1 { 5 } else { 3 });
        for ch in 0..nch {
            for band in 0..4 {
                si.scfsi[ch][band] = br.flag();
            }
        }
    }
    for gr in 0..if lsf { 1 } else { 2 } {
        for ch in 0..nch {
            let g = &mut si.granules[gr][ch];
            g.part2_3_length = br.read(12) as usize;
            g.big_values = br.read(9) as usize;
            if g.big_values > 288 {
                return Err(Error::Invalid("big_values above 288"));
            }
            g.global_gain = br.read(8) as i32;
            g.scalefac_compress = br.read(if lsf { 9 } else { 4 });
            if br.flag() {
                g.block_type = br.read(2) as u8;
                if g.block_type == 0 {
                    return Err(Error::Invalid("window switching with block type 0"));
                }
                g.mixed = br.flag();
                for i in 0..2 {
                    g.table_select[i] = br.read(5) as u8;
                }
                for i in 0..3 {
                    g.subblock_gain[i] = br.read(3) as i32;
                }
                g.region1_start =
                    if g.block_type == 2 && !g.mixed { 3 * bands.short[3] as usize } else { bands.long[8] as usize };
                g.region2_start = 576;
            } else {
                for i in 0..3 {
                    g.table_select[i] = br.read(5) as u8;
                }
                let r0 = br.read(4) as usize;
                let r1 = br.read(3) as usize;
                g.region1_start = bands.long[(r0 + 1).min(22)] as usize;
                g.region2_start = bands.long[(r0 + r1 + 2).min(22)] as usize;
            }
            if !lsf {
                g.preflag = br.flag();
            }
            g.scalefac_scale = br.flag();
            g.count1_table_b = br.flag();
        }
    }
    Ok(si)
}

/// Reads MPEG-1's scalefactors (ISO/IEC 11172-3 2.4.1.7), keeping granule 0's where scfsi says so.
fn read_scalefactors(sf: &mut Scalefactors, g: &Granule, scfsi: &[bool; 4], gr: usize, br: &mut BitReader) {
    let (slen1, slen2) = SLEN[g.scalefac_compress as usize & 15];
    sf.l_illegal = [7; 22];
    sf.s_illegal = [[7; 3]; 13];
    if g.block_type == 2 {
        let first = if g.mixed {
            for sfb in 0..8 {
                sf.l[sfb] = br.read(slen1) as u8;
            }
            3
        } else {
            0
        };
        for sfb in first..12 {
            let slen = if sfb < 6 { slen1 } else { slen2 };
            for w in 0..3 {
                sf.s[sfb][w] = br.read(slen) as u8;
            }
        }
        sf.s[12] = [0; 3];
    } else {
        const GROUPS: [(usize, usize); 4] = [(0, 6), (6, 11), (11, 16), (16, 21)];
        for (i, &(lo, hi)) in GROUPS.iter().enumerate() {
            if gr == 1 && scfsi[i] {
                continue;
            }
            let slen = if i < 2 { slen1 } else { slen2 };
            for sfb in lo..hi {
                sf.l[sfb] = br.read(slen) as u8;
            }
        }
        sf.l[21] = 0;
    }
}

/// Reads MPEG-2's scalefactors (ISO/IEC 13818-3 2.4.3.2), the right channel's of intensity stereo with their own
/// scheme and illegal positions.
fn read_scalefactors_lsf(sf: &mut Scalefactors, g: &mut Granule, intensity_right: bool, br: &mut BitReader) {
    let c = g.scalefac_compress;
    let (slen, table, preflag) = if intensity_right {
        let c = c >> 1;
        if c < 180 {
            ([c / 36, (c % 36) / 6, c % 6, 0], 3, false)
        } else if c < 244 {
            let c = c - 180;
            ([(c % 64) >> 4, (c % 16) >> 2, c % 4, 0], 4, false)
        } else {
            let c = c - 244;
            ([c / 3, c % 3, 0, 0], 5, false)
        }
    } else if c < 400 {
        ([(c >> 4) / 5, (c >> 4) % 5, (c & 15) >> 2, c & 3], 0, false)
    } else if c < 500 {
        let c = c - 400;
        ([(c >> 2) / 5, (c >> 2) % 5, c & 3, 0], 1, false)
    } else {
        let c = c - 500;
        ([c / 3, c % 3, 0, 0], 2, true)
    };
    // MPEG-2 has no preflag bit: scalefac_compress implies it.
    g.preflag = preflag;
    let kind = match (g.block_type, g.mixed) {
        (2, false) => 1,
        (2, true) => 2,
        _ => 0,
    };
    let mut values = [0u8; 39];
    let mut illegal = [0u8; 39];
    let mut n = 0;
    for (part, &count) in NR_OF_SFB[table][kind].iter().enumerate() {
        let bits = slen[part].min(8);
        for _ in 0..count {
            if n < 39 {
                values[n] = br.read(bits) as u8;
                illegal[n] = ((1u32 << bits) - 1) as u8;
                n += 1;
            }
        }
    }
    *sf = Scalefactors::default();
    match kind {
        0 => {
            sf.l[..21].copy_from_slice(&values[..21]);
            sf.l_illegal[..21].copy_from_slice(&illegal[..21]);
        }
        1 => {
            for sfb in 0..12 {
                for w in 0..3 {
                    sf.s[sfb][w] = values[sfb * 3 + w];
                    sf.s_illegal[sfb][w] = illegal[sfb * 3 + w];
                }
            }
        }
        _ => {
            sf.l[..6].copy_from_slice(&values[..6]);
            sf.l_illegal[..6].copy_from_slice(&illegal[..6]);
            for sfb in 3..12 {
                for w in 0..3 {
                    sf.s[sfb][w] = values[6 + (sfb - 3) * 3 + w];
                    sf.s_illegal[sfb][w] = illegal[6 + (sfb - 3) * 3 + w];
                }
            }
        }
    }
}

/// Reads the Huffman-coded values of a granule up to bit `end`: the big values in their three regions, then
/// count1's quadruples; the number of lines decoded (the rest are zero).
fn huffman(g: &Granule, br: &mut BitReader, end: usize, values: &mut [i32; 576]) -> Result<usize, Error> {
    let tables = Huffman::get();
    let big = 2 * g.big_values;
    let regions = [
        (g.region1_start.min(big), g.table_select[0]),
        (g.region2_start.min(big), g.table_select[1]),
        (big, g.table_select[2]),
    ];
    let mut i = 0;
    for (region_end, select) in regions {
        if i >= region_end {
            continue;
        }
        if select == 0 {
            values[i..region_end].fill(0);
            i = region_end;
            continue;
        }
        let (lookup, linbits) = tables.pair(select).ok_or(Error::Invalid("Huffman table 4 or 14"))?;
        while i < region_end {
            let (mut x, mut y) = Huffman::read_pair(lookup, br);
            if linbits != 0 && x == 15 {
                x += br.read(linbits);
            }
            let x = if x != 0 && br.flag() { -(x as i32) } else { x as i32 };
            if linbits != 0 && y == 15 {
                y += br.read(linbits);
            }
            let y = if y != 0 && br.flag() { -(y as i32) } else { y as i32 };
            values[i] = x;
            values[i + 1] = y;
            i += 2;
        }
    }
    while i < 576 && br.pos() < end {
        let q = tables.read_quad(g.count1_table_b, br);
        let mut quad = [0i32; 4];
        for (j, v) in quad.iter_mut().enumerate() {
            if q & (8 >> j) != 0 {
                *v = if br.flag() { -1 } else { 1 };
            }
        }
        // A quadruple running past the granule's data is not part of it.
        if br.pos() > end {
            break;
        }
        for (j, &v) in quad.iter().enumerate() {
            if i + j < 576 {
                values[i + j] = v;
            }
        }
        i += 4;
    }
    let i = i.min(576);
    values[i..].fill(0);
    Ok(i)
}
