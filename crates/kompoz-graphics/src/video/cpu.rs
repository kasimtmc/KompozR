//! A decoder's frame made RGBA on the CPU, as the GPU makes it (shaders/video.slang's `fs`, step for step): the
//! fallback where no renderer draws it (thumbnails of frames in memory, headless tests), and the model the GPU's is
//! checked against. Only frames in memory ([`VideoBuffer::Planes`]): a hardware buffer is the GPU's to read.

use super::grading::LutStage;
use super::{
    ColorPrimaries, ColorTransfer, GpuVideoFrame, MatrixStep, SdrCurve, StepCurve, VideoBuffer, VideoColor,
    VideoPixelFormat,
};

/// What the frame is made for: an SDR target whose white is `sdr_white_nits` (HDR content tone mapped to it).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SdrTarget {
    pub sdr_white_nits: f32,
}

impl Default for SdrTarget {
    fn default() -> SdrTarget {
        SdrTarget { sdr_white_nits: 203.0 }
    }
}

const PQ_M1: f32 = 2610.0 / 16384.0;
const PQ_M2: f32 = 2523.0 / 4096.0 * 128.0;
const PQ_C1: f32 = 3424.0 / 4096.0;
const PQ_C2: f32 = 2413.0 / 4096.0 * 32.0;
const PQ_C3: f32 = 2392.0 / 4096.0 * 32.0;

/// SMPTE ST 2084: a PQ value to cd/m².
pub fn pq_to_nits(e: f32) -> f32 {
    let p = e.clamp(0.0, 1.0).powf(1.0 / PQ_M2);
    10000.0 * ((p - PQ_C1).max(0.0) / (PQ_C2 - PQ_C3 * p)).powf(1.0 / PQ_M1)
}

/// cd/m² to a PQ value.
pub fn nits_to_pq(nits: f32) -> f32 {
    let y = (nits / 10000.0).clamp(0.0, 1.0).powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * y) / (1.0 + PQ_C3 * y)).powf(PQ_M2)
}

/// ARIB STD-B67's inverse OETF: an HLG value to scene light (0..1).
pub fn hlg_to_scene(e: f32) -> f32 {
    let (a, b, c) = (0.178_832_77, 0.284_668_92, 0.559_910_7);
    let e = e.max(0.0);
    if e <= 0.5 { e * e / 3.0 } else { (((e - c) / a).exp() + b) / 12.0 }
}

/// (stage 18) ARIB STD-B67's OETF: scene light (0..1) to an HLG value, [`hlg_to_scene`]'s inverse.
pub fn scene_to_hlg(scene: f32) -> f32 {
    let (a, b, c) = (0.178_832_77, 0.284_668_92, 0.559_910_7);
    let e = scene.max(0.0);
    if e <= 1.0 / 12.0 { (3.0 * e).sqrt() } else { (a * (12.0 * e - b).ln() + c).min(1.0) }
}

/// (stage 18) BT.2100's HLG OOTF at a display of `peak` cd/m² (gamma 1.2 at 1000, its extension elsewhere): scene
/// light (BT.2020, 0..1) to display light in cd/m².
pub fn hlg_ootf(scene: [f32; 3], peak: f32) -> [f32; 3] {
    let gamma = 1.2 + 0.42 * (peak / 1000.0).log10();
    let ys = (0.2627 * scene[0] + 0.6780 * scene[1] + 0.0593 * scene[2]).max(1e-6);
    let k = peak * ys.powf(gamma - 1.0);
    scene.map(|s| s * k)
}

/// (stage 18) [`hlg_ootf`]'s inverse: display light in cd/m² (BT.2020) to scene light.
pub fn hlg_inverse_ootf(nits: [f32; 3], peak: f32) -> [f32; 3] {
    let gamma = 1.2 + 0.42 * (peak / 1000.0).log10();
    let yd = ((0.2627 * nits[0] + 0.6780 * nits[1] + 0.0593 * nits[2]) / peak).max(1e-9);
    let k = yd.powf((1.0 - gamma) / gamma) / peak;
    nits.map(|n| (n * k).max(0.0))
}

/// sRGB's curve, extended past 0..1 with its sign kept.
pub fn srgb_encode(v: f32) -> f32 {
    let a = v.abs();
    let e = if a <= 0.003_130_8 { a * 12.92 } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 };
    if v < 0.0 { -e } else { e }
}

/// (stage 18) [`srgb_encode`]'s inverse, extended the same way.
pub fn srgb_decode(e: f32) -> f32 {
    let a = e.abs();
    let v = if a <= 0.040_45 { a / 12.92 } else { ((a + 0.055) / 1.055).powf(2.4) };
    if e < 0.0 { -v } else { v }
}

/// ITU-R BT.2390's EETF: cd/m² of content peaking at `peak` brought under `target`.
pub fn eetf(nits: f32, peak: f32, target: f32) -> f32 {
    if peak <= target {
        return nits.min(target);
    }
    let pq_peak = nits_to_pq(peak);
    let e1 = nits_to_pq(nits) / pq_peak;
    let max_lum = nits_to_pq(target) / pq_peak;
    let ks = 1.5 * max_lum - 0.5;
    let e2 = if e1 > ks {
        let t = (e1 - ks) / (1.0 - ks);
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * ks + (t3 - 2.0 * t2 + t) * (1.0 - ks) + (-2.0 * t3 + 3.0 * t2) * max_lum
    } else {
        e1
    };
    pq_to_nits(e2.min(1.0) * pq_peak)
}

/// (stage 18) Whether a frame of `transfer` in `primaries` is shown as its R'G'B' are (video.slang's transfer 0):
/// SDR in BT.709's primaries of BT.1886's family (BT.709's curve, SMPTE 240M's and xvYCC's and BT.1361's — the same
/// within 0..1, their values outside it clipped as BT.709's gamut is) or of sRGB's (the window's own), and log
/// footage.
pub fn shown_as_it_is(transfer: ColorTransfer, primaries: ColorPrimaries) -> bool {
    match transfer {
        ColorTransfer::Log(_) => true,
        ColorTransfer::Sdr | ColorTransfer::Curve(SdrCurve::Smpte240 | SdrCurve::Xvycc | SdrCurve::Bt1361) => {
            primaries == ColorPrimaries::Bt709
        }
        ColorTransfer::Curve(SdrCurve::Srgb) => primaries == ColorPrimaries::Bt709,
        _ => false,
    }
}

/// Linear light in `primaries` made BT.709's (the matrices video.slang has).
pub fn to_bt709(c: [f32; 3], primaries: ColorPrimaries) -> [f32; 3] {
    let m: [[f32; 3]; 3] = match primaries {
        ColorPrimaries::Bt709 => return c,
        ColorPrimaries::Bt2020 => [
            [1.660_491, -0.587_641_1, -0.072_849_9],
            [-0.124_550_5, 1.132_899_9, -0.008_349_4],
            [-0.018_150_8, -0.100_578_9, 1.118_729_7],
        ],
        ColorPrimaries::DisplayP3 => {
            [[1.224_940_2, -0.224_940_2, 0.0], [-0.042_057, 1.042_057, 0.0], [-0.019_637_6, -0.078_636, 1.098_273_6]]
        }
        ColorPrimaries::Bt601_525 => [
            [0.939_542_1, 0.050_181_4, 0.010_276_6],
            [0.017_772_2, 0.965_792_9, 0.016_434_9],
            [-0.001_621_6, -0.004_369_7, 1.005_991_3],
        ],
        ColorPrimaries::Bt601_625 => {
            [[1.044_043_2, -0.044_043_2, 0.0], [0.0, 1.0, 0.0], [0.0, 0.011_793_4, 0.988_206_6]]
        }
        // (stage 18) The others, their whites adapted to D65 by Bradford's.
        ColorPrimaries::Bt470M => [
            [1.486_156_8, -0.403_554_9, -0.082_601_94],
            [-0.025_101_109, 0.954_024_7, 0.071_076_42],
            [-0.027_224_002, -0.044_095_233, 1.071_319_2],
        ],
        ColorPrimaries::Film => [
            [1.346_175_9, -0.339_195_07, -0.006_980_844_5],
            [-0.047_351_02, 1.066_051_5, -0.018_700_51],
            [-0.021_664_982, -0.061_313_1, 1.082_978_1],
        ],
        ColorPrimaries::Xyz => [
            [3.146_657_7, -1.666_463_8, -0.480_193_9],
            [-0.995_521_6, 1.955_756_7, 0.039_764_872],
            [0.063_594_8, -0.214_563_22, 1.150_968_4],
        ],
        ColorPrimaries::DciP3 => [
            [1.157_516_4, -0.154_962_38, -0.002_554_028],
            [-0.041_500_072, 1.045_567_9, -0.004_067_851_5],
            [-0.018_050_04, -0.078_578_27, 1.096_628_3],
        ],
        ColorPrimaries::Ebu3213 => [
            [1.025_252_5, -0.026_547_534, 0.001_295_075],
            [0.019_393_507, 0.948_028, 0.032_578_484],
            [-0.001_769_531_6, -0.001_442_322_6, 1.003_211_9],
        ],
    };
    std::array::from_fn(|i| m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2])
}

/// (stage 18) ICtCp's inverse matrices (BT.2100: PQ's, HLG's): I, Ct, Cp to L', M', S'.
const ICTCP_TO_LMS_PQ: [[f32; 3]; 3] =
    [[1.0, 0.008_609_037, 0.111_029_625], [1.0, -0.008_609_037, -0.111_029_625], [1.0, 0.560_031_35, -0.320_627_18]];
const ICTCP_TO_LMS_HLG: [[f32; 3]; 3] =
    [[1.0, 0.015_718_58, 0.209_581_06], [1.0, -0.015_718_58, -0.209_581_06], [1.0, 1.021_271_1, -0.605_274_5]];
/// LMS to BT.2020's RGB (BT.2100's RGB-to-LMS matrix inverted).
const LMS_TO_RGB: [[f32; 3]; 3] = [
    [3.436_606_6, -2.506_452, 0.069_845_42],
    [-0.791_329_56, 1.983_600_5, -0.192_270_89],
    [-0.025_949_9, -0.098_913_715, 1.124_863_6],
];

fn mul3(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// (stage 18) A sample (0..1 of each plane's container, Y Cb Cr) of a frame in `format` of `color` made R'G'B':
/// the affine map, then the matrix's step (video.slang's `fs` up to its rows and `matrixStep`).
pub fn ycbcr_to_rgb(color: &VideoColor, format: VideoPixelFormat, sample: [f32; 3]) -> [f32; 3] {
    let rows = color.ycbcr_to_rgb(format);
    matrix_step(color.matrix_step(format), &rows, sample)
}

/// (stage 18) The affine map `rows` of a sample, then `step` (video.slang's `matrixStep`; see [`MatrixStep`] for
/// the rows of the non-affine steps).
pub fn matrix_step(step: MatrixStep, rows: &[[f32; 4]; 3], sample: [f32; 3]) -> [f32; 3] {
    if step == MatrixStep::Affine {
        return std::array::from_fn(|i| {
            rows[i][0] * sample[0] + rows[i][1] * sample[1] + rows[i][2] * sample[2] + rows[i][3]
        });
    }
    let n: [f32; 3] = std::array::from_fn(|i| rows[i][i] * sample[i] + rows[i][3]);
    match step {
        MatrixStep::ConstantLuminance(curve) => {
            let (kr, kb) = (rows[0][1], rows[0][2]);
            let (nb, pb, nr, pr) = (rows[1][0], rows[1][2], rows[2][0], rows[2][1]);
            let y = n[0];
            let b = y + if n[1] < 0.0 { n[1] * 2.0 * nb } else { n[1] * 2.0 * pb };
            let r = y + if n[2] < 0.0 { n[2] * 2.0 * nr } else { n[2] * 2.0 * pr };
            let (yl, rl, bl) = (curve.to_linear(y), curve.to_linear(r), curve.to_linear(b));
            let g = (yl - kr * rl - kb * bl) / (1.0 - kr - kb);
            [r, curve.from_linear(g), b]
        }
        MatrixStep::ICtCp { hlg } => {
            let (m, curve) = if hlg { (&ICTCP_TO_LMS_HLG, StepCurve::Hlg) } else { (&ICTCP_TO_LMS_PQ, StepCurve::Pq) };
            let lms = mul3(m, n).map(|v| curve.to_linear(v));
            mul3(&LMS_TO_RGB, lms).map(|v| curve.from_linear(v))
        }
        MatrixStep::YCgCoR => {
            let max = rows[0][1];
            let [y, cg, co] = n.map(|v| v.round());
            let t = y - (cg * 0.5).floor();
            let g = t + cg;
            let b = t - (co * 0.5).floor();
            let r = b + co;
            [r, g, b].map(|v| v.clamp(0.0, max) / max)
        }
        MatrixStep::Affine => unreachable!(),
    }
}

/// Where in the upright source (0..1) a point `q` of a destination turned clockwise by `turns` shows, mirrored left
/// to right (before turning) if `mirrored`.
fn unturn(q: (f32, f32), turns: i32, mirrored: bool) -> (f32, f32) {
    let mut s = match turns & 3 {
        1 => (q.1, 1.0 - q.0),
        2 => (1.0 - q.0, 1.0 - q.1),
        3 => (1.0 - q.1, q.0),
        _ => q,
    };
    if mirrored {
        s.0 = 1.0 - s.0;
    }
    s
}

/// A plane read as the GPU samples it: values 0..1 of its container, bilinearly between texels' middles, clamped
/// to its edges.
struct Plane<'a> {
    data: &'a [u8],
    offset: usize,
    stride: usize,
    width: usize,
    height: usize,
    channels: usize,
    /// Bytes a value takes (1, 2) or how it is kept (RGB formats: their own reading).
    format: VideoPixelFormat,
}

impl Plane<'_> {
    fn texel(&self, x: usize, y: usize) -> [f32; 4] {
        let row = &self.data[self.offset + y * self.stride..];
        match self.format {
            VideoPixelFormat::Rgb10a2 => {
                let i = x * 4;
                let v = u32::from_le_bytes([row[i], row[i + 1], row[i + 2], row[i + 3]]);
                let c = |s: u32| ((v >> s) & 0x3ff) as f32 / 1023.0;
                [c(0), c(10), c(20), (v >> 30) as f32 / 3.0]
            }
            VideoPixelFormat::Rgba16f => {
                let i = x * 8;
                std::array::from_fn(|k| half(u16::from_le_bytes([row[i + 2 * k], row[i + 2 * k + 1]])))
            }
            _ => {
                // (YCbCr: a value of 1 or 2 bytes; 8-bit RGB: a byte a channel, four channels a pixel.)
                let bytes = if self.format.is_ycbcr() { self.format.sample_bytes() } else { 1 };
                let n = if self.format.is_ycbcr() { self.channels } else { 4 };
                let mut out = [0.0, 0.0, 0.0, 1.0];
                for (k, o) in out.iter_mut().enumerate().take(n) {
                    let i = (x * n + k) * bytes;
                    *o = if bytes == 2 {
                        u16::from_le_bytes([row[i], row[i + 1]]) as f32 / 65535.0
                    } else {
                        row[i] as f32 / 255.0
                    };
                }
                out
            }
        }
    }

    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b, c, d) = (self.texel(x0, y0), self.texel(x1, y0), self.texel(x0, y1), self.texel(x1, y1));
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bottom = c[k] + (d[k] - c[k]) * fx;
            top + (bottom - top) * fy
        })
    }
}

fn half(h: u16) -> f32 {
    let (e, m) = ((h >> 10) & 0x1f, (h & 0x3ff) as f32);
    let v = match e {
        0 => m / 16_777_216.0,
        31 => f32::INFINITY,
        _ => (m + 1024.0) * f32::from_bits(((e as i32 - 25 + 127) as u32) << 23),
    };
    if h & 0x8000 != 0 { -v } else { v }
}

/// `frame` made straight RGBA (8 bits a channel, the top row first) at its display size for an SDR `target`, as
/// the GPU makes it; none for a frame not in memory (or whose planes don't fit it).
pub fn to_rgba(frame: &GpuVideoFrame, target: SdrTarget) -> Option<(i32, i32, Vec<u8>)> {
    let (dw, dh) = frame.display_size;
    let mut out = vec![0u8; dw.max(0) as usize * dh.max(0) as usize * 4];
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    render(frame, target, false, &mut |i, rgb, alpha| {
        out[i * 4..i * 4 + 4].copy_from_slice(&[byte(rgb[0]), byte(rgb[1]), byte(rgb[2]), byte(alpha)]);
    })?;
    Some((dw, dh, out))
}

/// (stage 18) `frame` made linear BT.709 light of an extended range (scRGB: 1.0 is 80 cd/m², HDR past it; half
/// floats R, G, B, A, the top row first) at its display size, for a compositor that tone maps it to its display
/// itself: HDR content as it is (no tone mapping here), SDR content's white at `target`'s white.
pub fn to_scrgb(frame: &GpuVideoFrame, target: SdrTarget) -> Option<(i32, i32, Vec<u16>)> {
    let (dw, dh) = frame.display_size;
    let mut out = vec![0u16; dw.max(0) as usize * dh.max(0) as usize * 4];
    render(frame, target, true, &mut |i, rgb, alpha| {
        out[i * 4..i * 4 + 4].copy_from_slice(&[to_half(rgb[0]), to_half(rgb[1]), to_half(rgb[2]), to_half(alpha)]);
    })?;
    Some((dw, dh, out))
}

/// An f32 as an IEEE half float (rounded to nearest; past the range: infinity; below: zero).
pub fn to_half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let a = v.abs();
    if a.is_nan() {
        return sign | 0x7e00;
    }
    if a >= 65520.0 {
        return sign | 0x7c00;
    }
    if a < 6.103_515_6e-5 {
        // (subnormal: multiples of 2^-24)
        return sign | (a * 16_777_216.0).round() as u16;
    }
    let e = ((a.to_bits() >> 23) as i32) - 127;
    let m = a.to_bits() & 0x7f_ffff;
    let half = (((e + 15) as u32) << 10) | (m >> 13);
    // (round to nearest, ties up: a carry into the exponent is right)
    sign | (half + ((m >> 12) & 1)) as u16
}

/// `frame` at its display size, each pixel handed to `put` (its index, R'G'B' — or scRGB's linear light when
/// `linear` —, alpha); none for a frame not in memory (or whose planes don't fit it).
fn render(
    frame: &GpuVideoFrame,
    target: SdrTarget,
    linear: bool,
    put: &mut dyn FnMut(usize, [f32; 3], f32),
) -> Option<(i32, i32)> {
    let VideoBuffer::Planes { data, planes } = &frame.buffer else { return None };
    if !frame.planes_fit() {
        return None;
    }
    let data: &[u8] = (**data).as_ref();
    let format = frame.format;
    let planes: Vec<Plane> = planes
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (w, h) = format.plane_size(i, frame.width, frame.height);
            Plane {
                data,
                offset: p.offset,
                stride: p.stride,
                width: w as usize,
                height: h as usize,
                channels: format.plane_channels(i),
                format,
            }
        })
        .collect();
    let (tw, th) = (frame.width as f32, frame.height as f32);
    let (vx, vy, vw, vh) = frame.visible;
    let mut rows = frame.color.ycbcr_to_rgb(format);
    let step = frame.color.matrix_step(format);
    if format == VideoPixelFormat::Bgra8 {
        rows = [rows[2], rows[1], rows[0]]; // (its bytes B, G, R: as the GPU's upload swaps them back)
    }
    let siting = frame.color.chroma_siting;
    // (Chroma subsampled across sited left, or down sited at the top: half a luma texel from where the plain map
    // puts it.)
    let (sx, sy) = format.chroma_shift();
    let cx = if sx > 0 && !siting.horizontal_center { 0.5 / tw } else { 0.0 };
    let cy = if sy > 0 && siting.vertical_top { 0.5 / th } else { 0.0 };
    // (Chroma's coordinates from luma's, as video.slang's: the planes' sizes say the subsampling, a subsampled odd
    // size's last chroma texel half past luma's edge.)
    let chroma_scale = |luma: usize, chroma: usize| {
        let (l, c) = (luma as f32, chroma as f32);
        l / ((l / c + 0.5).floor().max(1.0) * c)
    };
    let (kx, ky) = match planes.get(1) {
        Some(c) => (chroma_scale(planes[0].width, c.width), chroma_scale(planes[0].height, c.height)),
        None => (1.0, 1.0),
    };
    let lut = frame.lut();
    let input_lut = lut.as_ref().filter(|l| l.stage == LutStage::Input);
    // (an input LUT's output is in the colour it declares: the conversion goes on from there)
    let (transfer, primaries) = input_lut.map_or((frame.color.transfer, frame.color.primaries), |l| l.output);
    let white = target.sdr_white_nits.max(1.0);
    let peak = match transfer {
        ColorTransfer::Pq if input_lut.is_some() => 1000.0,
        ColorTransfer::Pq | ColorTransfer::Linear => frame.content_peak(1000.0),
        _ => 1000.0,
    };
    let (dw, dh) = frame.display_size;
    if dw <= 0 || dh <= 0 {
        return None;
    }
    let hdr_transfer = matches!(transfer, ColorTransfer::Pq | ColorTransfer::Hlg | ColorTransfer::Linear);
    for y in 0..dh {
        for x in 0..dw {
            let q = ((x as f32 + 0.5) / dw as f32, (y as f32 + 0.5) / dh as f32);
            let s = unturn(q, frame.quarter_turns, frame.mirrored);
            let (u, v) = ((vx as f32 + s.0 * vw as f32) / tw, (vy as f32 + s.1 * vh as f32) / th);
            let (sample, alpha) = match planes.len() {
                // (luma alone: its chroma columns of the map zero)
                1 if format.is_monochrome() => ([planes[0].sample(u, v)[0], 0.0, 0.0], 1.0),
                1 => {
                    let t = planes[0].sample(u, v);
                    ([t[0], t[1], t[2]], t[3])
                }
                2 => {
                    let cbcr = planes[1].sample((u + cx) * kx, (v + cy) * ky);
                    ([planes[0].sample(u, v)[0], cbcr[0], cbcr[1]], 1.0)
                }
                _ => {
                    let (cu, cv) = ((u + cx) * kx, (v + cy) * ky);
                    let (cb, cr) = (planes[1].sample(cu, cv)[0], planes[2].sample(cu, cv)[0]);
                    ([planes[0].sample(u, v)[0], cb, cr], 1.0)
                }
            };
            let mut rgb = matrix_step(step, &rows, sample);
            if let Some(l) = input_lut {
                rgb = l.lut.sample(rgb.map(|v| v.clamp(0.0, 1.0)));
            }
            let mut pixel: [f32; 3] = match transfer {
                // (SDR in BT.709's primaries, and log footage: its values as they are)
                transfer if shown_as_it_is(transfer, primaries) => rgb,
                ColorTransfer::Sdr | ColorTransfer::Curve(_) => {
                    let light = match transfer {
                        ColorTransfer::Curve(curve) => rgb.map(|v| curve.to_light(v)),
                        _ => rgb.map(|v| v.clamp(0.0, 1.0).powf(2.4)),
                    };
                    let light = to_bt709(light, primaries).map(|v| v.clamp(0.0, 1.0));
                    match transfer {
                        ColorTransfer::Curve(curve) if !curve.bt1886() => light.map(srgb_encode),
                        _ => light.map(|v| v.powf(1.0 / 2.4)),
                    }
                }
                transfer => {
                    let light = match transfer {
                        ColorTransfer::Pq => rgb.map(|v| pq_to_nits(v.clamp(0.0, 1.0)) / white),
                        ColorTransfer::Hlg => {
                            let scene = rgb.map(|v| hlg_to_scene(v.clamp(0.0, 1.0)));
                            let ys = 0.2627 * scene[0] + 0.6780 * scene[1] + 0.0593 * scene[2];
                            let k = 1000.0 * ys.max(1e-6).powf(0.2) / white;
                            scene.map(|v| v * k)
                        }
                        _ => rgb.map(|v| v * 80.0 / white),
                    };
                    let light = to_bt709(light, primaries);
                    if linear {
                        // (scRGB: the light as it is, 80 cd/m² to 1)
                        light.map(|v| v * white / 80.0)
                    } else {
                        let mut positive = light.map(|v| v.max(0.0));
                        let m = positive.iter().cloned().fold(0.0, f32::max) * white;
                        let content_peak = if transfer == ColorTransfer::Hlg { 1000.0 } else { peak };
                        if m > 0.0 && content_peak > white {
                            let k = eetf(m, content_peak, white) / m;
                            positive = positive.map(|v| v * k);
                        } else {
                            positive = positive.map(|v| v.min(1.0));
                        }
                        positive.map(srgb_encode)
                    }
                }
            };
            if !(linear && hdr_transfer) {
                if let Some(l) = lut.as_ref().filter(|l| l.stage == LutStage::Display) {
                    pixel = l.lut.sample(pixel.map(|v| v.clamp(0.0, 1.0)));
                }
                if linear {
                    // (an SDR picture in scRGB: its white the target's)
                    pixel = pixel.map(|v| srgb_decode(v.clamp(0.0, 1.0)) * white / 80.0);
                }
            }
            put(y as usize * dw as usize + x as usize, pixel, alpha);
        }
    }
    Some((dw, dh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::{PlaneLayout, VideoColor};

    #[test]
    fn a_frame_in_memory_comes_out_as_its_colors() {
        // 2 x 2 NV12, BT.709 full range: Y 128, neutral chroma: mid gray.
        let color = VideoColor { range: crate::video::ColorRange::Full, ..VideoColor::BT709 };
        let frame = GpuVideoFrame::from_planes(
            2,
            2,
            VideoPixelFormat::Nv12,
            color,
            vec![128, 128, 128, 128, 128, 128],
            vec![PlaneLayout { offset: 0, stride: 2 }, PlaneLayout { offset: 4, stride: 2 }],
        );
        let (w, h, rgba) = to_rgba(&frame, SdrTarget::default()).expect("in memory");
        assert_eq!((w, h), (2, 2));
        assert!(rgba.chunks(4).all(|p| p == [128, 128, 128, 255]), "{rgba:?}");
    }

    /// (stage 18) scRGB: an HDR frame's light as it is (1.0 = 80 cd/m², no tone mapping), an SDR frame's white at
    /// the target's; half floats as IEEE's.
    #[test]
    fn scrgb_is_the_light_as_it_is() {
        for (v, h) in [(1.0f32, 0x3c00u16), (2.5, 0x4100), (0.0, 0), (-2.0, 0xc000), (65504.0, 0x7bff), (1e6, 0x7c00)] {
            assert_eq!(to_half(v), h, "{v}");
        }
        for v in [0.1f32, 0.333, 12.5, 1000.0, 3.0e-5] {
            assert!((half(to_half(v)) - v).abs() <= v * 1e-3, "{v}");
        }
        // 2 x 2 grey of full range: PQ's code for 1000 cd/m², BT.2020; then BT.709 SDR white.
        let grey = |code: u8, color: VideoColor| {
            GpuVideoFrame::from_planes(
                2,
                2,
                VideoPixelFormat::Nv12,
                VideoColor { range: crate::video::ColorRange::Full, ..color },
                vec![code, code, code, code, 128, 128],
                vec![PlaneLayout { offset: 0, stride: 2 }, PlaneLayout { offset: 4, stride: 2 }],
            )
        };
        let code = (nits_to_pq(1000.0) * 255.0).round() as u8;
        let pq = VideoColor {
            transfer: ColorTransfer::Pq,
            primaries: ColorPrimaries::Bt2020,
            matrix: crate::video::YCbCrMatrix::Bt2020,
            ..VideoColor::BT709
        };
        let want = pq_to_nits(code as f32 / 255.0) / 80.0;
        let (w, h, px) = to_scrgb(&grey(code, pq), SdrTarget::default()).unwrap();
        assert_eq!((w, h, px.len()), (2, 2, 16));
        for c in &px[..3] {
            assert!((half(*c) - want).abs() < want * 0.01, "{} vs {want}", half(*c));
        }
        assert_eq!(half(px[3]), 1.0);
        let (_, _, sdr) = to_scrgb(&grey(255, VideoColor::BT709), SdrTarget::default()).unwrap();
        assert!((half(sdr[0]) - 203.0 / 80.0).abs() < 0.01, "{}", half(sdr[0]));
    }

    #[test]
    fn odd_sizes_and_padded_rows_are_read_within_their_planes() {
        // 3 x 2 RGBA (and BGRA) with rows padded to 16 bytes: each pixel its own, the last column too.
        let mut data = vec![0u8; 16 * 2];
        for y in 0..2 {
            for x in 0..3 {
                data[y * 16 + x * 4..][..4].copy_from_slice(&[10 * x as u8, 100 + y as u8, 200, 255]);
            }
        }
        let full = VideoColor { range: crate::video::ColorRange::Full, ..VideoColor::BT709 };
        let rgba = GpuVideoFrame::from_planes(
            3,
            2,
            VideoPixelFormat::Rgba8,
            full,
            data.clone(),
            vec![PlaneLayout { offset: 0, stride: 16 }],
        );
        let (_, _, out) = to_rgba(&rgba, SdrTarget::default()).expect("in memory");
        assert_eq!(&out[8..12], &[20, 100, 200, 255]);
        assert_eq!(&out[(3 + 2) * 4..(3 + 2) * 4 + 4], &[20, 101, 200, 255]);
        let bgra = GpuVideoFrame::from_planes(
            3,
            2,
            VideoPixelFormat::Bgra8,
            full,
            data,
            vec![PlaneLayout { offset: 0, stride: 16 }],
        );
        let (_, _, out) = to_rgba(&bgra, SdrTarget::default()).expect("in memory");
        assert_eq!(&out[8..12], &[200, 100, 20, 255]);
        // 5 x 3 NV12: chroma 3 x 2 (rounded up), rows padded.
        let (ys, cs) = (8usize, 8usize);
        let mut data = vec![128u8; ys * 3 + cs * 2];
        data[..ys * 3].fill(200);
        let nv12 = GpuVideoFrame::from_planes(
            5,
            3,
            VideoPixelFormat::Nv12,
            full,
            data,
            vec![PlaneLayout { offset: 0, stride: ys }, PlaneLayout { offset: ys * 3, stride: cs }],
        );
        let (w, h, out) = to_rgba(&nv12, SdrTarget::default()).expect("in memory");
        assert_eq!((w, h), (5, 3));
        assert!(out.chunks(4).all(|p| p == [200, 200, 200, 255]), "{out:?}");
    }

    #[test]
    fn pq_gray_is_tone_mapped_under_sdr_white() {
        assert!((pq_to_nits(nits_to_pq(203.0)) - 203.0).abs() < 0.1);
        // 1000 cd/m² content: its peak comes to SDR white, what is under the knee stays.
        assert!((eetf(1000.0, 1000.0, 203.0) - 203.0).abs() < 0.5);
        assert!((eetf(20.0, 1000.0, 203.0) - 20.0).abs() < 0.01);
    }

    #[test]
    fn every_primaries_matrix_is_its_chromaticities_adapted_to_d65() {
        use crate::video::grading::{apply, invert, mul, rgb_to_xyz};
        // (Bradford's, as zimg adapts white points: computed here from the chromaticities in f32, against the
        // constants video.slang has too.)
        const BRADFORD: [[f32; 3]; 3] =
            [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];
        let bt709 = ColorPrimaries::Bt709.chromaticities();
        let white = |(x, y): (f32, f32)| apply(&BRADFORD, [x / y, 1.0, (1.0 - x - y) / y]);
        for p in [
            ColorPrimaries::Bt709,
            ColorPrimaries::Bt601_525,
            ColorPrimaries::Bt601_625,
            ColorPrimaries::Bt2020,
            ColorPrimaries::DisplayP3,
            ColorPrimaries::Bt470M,
            ColorPrimaries::Film,
            ColorPrimaries::Xyz,
            ColorPrimaries::DciP3,
            ColorPrimaries::Ebu3213,
        ] {
            let c = p.chromaticities();
            let (from, to) = (white(c[3]), white(bt709[3]));
            let scale = std::array::from_fn(|i| std::array::from_fn(|j| if i == j { to[i] / from[i] } else { 0.0 }));
            let adapt = mul(&invert(&BRADFORD), &mul(&scale, &BRADFORD));
            let want = mul(&invert(&rgb_to_xyz(bt709)), &mul(&adapt, &rgb_to_xyz(c)));
            for k in 0..3 {
                let unit: [f32; 3] = std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 });
                let got = to_bt709(unit, p);
                for (i, (g, row)) in got.iter().zip(&want).enumerate() {
                    assert!((g - row[k]).abs() < 2e-4, "{p:?}: [{i}][{k}] {g} against {}", row[k]);
                }
            }
            // White stays white.
            assert!(to_bt709([1.0; 3], p).iter().all(|v| (v - 1.0).abs() < 1e-5), "{p:?}");
        }
    }

    #[test]
    fn sdr_curves_are_shown_as_h273_says() {
        for curve in SdrCurve::ALL {
            // Their OETFs' inverses are their inverses.
            for i in 1..=40 {
                let v = i as f32 / 40.0;
                let back = curve.from_linear(curve.to_linear(v));
                assert!((back - v).abs() < 1e-4, "{curve:?}: {v} came back {back}");
            }
        }
        let c = |curve: SdrCurve, v: f32| curve.to_light(v);
        assert!((c(SdrCurve::Gamma22, 0.5) - 0.5f32.powf(2.2)).abs() < 1e-6);
        assert!((c(SdrCurve::Gamma28, 0.5) - 0.5f32.powf(2.8)).abs() < 1e-6);
        // (SMPTE 240M's on a display: BT.1886's, as BT.709's.)
        assert!((c(SdrCurve::Smpte240, 0.5) - 0.5f32.powf(2.4)).abs() < 1e-6);
        assert!((c(SdrCurve::Log100, 0.5) - 0.1).abs() < 1e-6 && (c(SdrCurve::Log100, 1.0) - 1.0).abs() < 1e-6);
        assert!((c(SdrCurve::Log316, 0.5) - 10f32.powf(-1.25)).abs() < 1e-6);
        assert!((c(SdrCurve::Srgb, 0.5) - 0.214_041_1).abs() < 1e-6);
        assert!((c(SdrCurve::St428, 0.5) - 52.37 / 48.0 * 0.5f32.powf(2.6)).abs() < 1e-6);
        // xvYCC and BT.1361: BT.1886's within 0..1, their extended gamut outside it (BT.709's OETF inverted).
        for curve in [SdrCurve::Xvycc, SdrCurve::Bt1361] {
            assert!((c(curve, 0.5) - 0.5f32.powf(2.4)).abs() < 1e-6);
            assert!((c(curve, 1.05) - ((1.05f32 + 0.099) / 1.099).powf(1.0 / 0.45)).abs() < 1e-5);
        }
        assert!((c(SdrCurve::Xvycc, -0.2) + ((0.2f32 + 0.099) / 1.099).powf(1.0 / 0.45)).abs() < 1e-5);
        assert!((c(SdrCurve::Bt1361, -0.01) + 0.04f32 / 4.5 / 4.0).abs() < 1e-6);
        // The others clipped to 0..1.
        assert_eq!(c(SdrCurve::Gamma22, -0.3), 0.0);
        assert_eq!(c(SdrCurve::Srgb, 1.3), 1.0);
    }
}
