//! (stage 18) The matrices that aren't BT.601's, BT.709's or BT.2020's non-constant luminance, drawn: SMPTE 240M's,
//! the FCC's, YCgCo, BT.2020's constant luminance, the chromaticity-derived ones (non-constant and constant
//! luminance), ICtCp (PQ and HLG) and YCgCo-R (even and odd), at 8, 10 and 12 bits, limited and full range, 4:4:4,
//! 4:2:2 and 4:2:0 (chroma sited left, brought up bilinearly). Each frame is compared with zimg's own conversion of it
//! back to R'G'B' (FFmpeg's zscale; ICtCp's HLG form and YCgCo-R, which zimg hasn't as H.273 and BT.2100 have them:
//! by their equations in Python) — tests/video/make-matrices.sh made both —, shown as it is (SDR, BT.709's
//! primaries), as SDR in BT.2020's primaries or through the tone mapping's model (PQ, HLG); with the CPU's model of
//! the renderer (`video::cpu::to_rgba`); and the CPU model's R'G'B' (`cpu::ycbcr_to_rgb`) with zimg's at 16 bits.
//! And the primaries and transfers that aren't BT.709's, BT.601's, BT.2020's or HDR's (H.273's every other one:
//! BT.470 M's, film's, XYZ's, DCI-P3's, EBU 3213's; gamma 2.2 and 2.8, SMPTE 240M's, the log curves, xvYCC's and
//! BT.1361's extended gamut, sRGB's, SMPTE ST 428's; ST 2085's matrix of PQ X'Y'Z'), against zimg's linear light in
//! BT.709's primaries (or Python's, for what zimg hasn't).

use crate::harness::Gpu;
use crate::software_video::{Light, compare, shown, shown_light};
use crate::video::{SDR, byte, draw, srgb_encode};
use kompoz_graphics::video::{
    ColorPrimaries, ColorRange, ColorTransfer, GpuVideoFrame, PlaneLayout, VideoColor, VideoPixelFormat as P,
    YCbCrMatrix as M, cpu,
};

const W: i32 = 16;
const H: i32 = 8;

/// How the frame is tagged and shown.
#[derive(Clone, Copy)]
enum Shown {
    /// SDR in BT.709's primaries: R'G'B' as it is.
    Sdr709,
    /// SDR in BT.2020's primaries: made BT.709's.
    Sdr2020,
    Pq,
    Hlg,
}

struct Case {
    name: &'static str,
    format: P,
    matrix: M,
    full: bool,
    shown: Shown,
    yuv: &'static [u8],
    reference: &'static [u8],
}

macro_rules! case {
    ($name:literal, $format:ident, $matrix:ident, $full:literal, $shown:ident) => {
        Case {
            name: $name,
            format: P::$format,
            matrix: M::$matrix,
            full: $full,
            shown: Shown::$shown,
            yuv: include_bytes!(concat!("../video/matrices/", $name, ".yuv")),
            reference: include_bytes!(concat!("../video/matrices/", $name, ".gbr16")),
        }
    };
}

const CASES: &[Case] = &[
    case!("240m-8", I444, Smpte240, false, Sdr709),
    case!("240m-10-full", I410, Smpte240, true, Sdr709),
    case!("fcc-8", I444, Fcc, false, Sdr709),
    case!("ycgco-8-full", I444, YCgCo, true, Sdr709),
    case!("ycgco-10", I410, YCgCo, false, Sdr709),
    case!("ycgco-12", I412, YCgCo, false, Sdr709),
    case!("cl-8", I444, Bt2020Constant, false, Sdr2020),
    case!("cl-10", I410, Bt2020Constant, false, Sdr2020),
    case!("cl-12-full", I412, Bt2020Constant, true, Sdr2020),
    case!("derived-10", I410, ChromaticityDerived, false, Sdr709),
    case!("derived-cl-10", I410, ChromaticityDerivedConstant, false, Sdr2020),
    case!("ictcp-pq-10", I410, ICtCp, false, Pq),
    case!("ictcp-pq-12-full", I412, ICtCp, true, Pq),
    case!("ictcp-hlg-10", I410, ICtCp, false, Hlg),
    case!("ictcp-hlg-12-full", I412, ICtCp, true, Hlg),
    case!("ycgco-re-8", I444, YCgCoRe, true, Sdr709),
    case!("ycgco-re-10", I410, YCgCoRe, true, Sdr709),
    case!("ycgco-ro-10", I410, YCgCoRo, true, Sdr709),
    case!("ycgco-re-12", I412, YCgCoRe, true, Sdr709),
    case!("ycgco-ro-12", I412, YCgCoRo, true, Sdr709),
    // Subsampled.
    case!("240m-420-8", I420, Smpte240, false, Sdr709),
    case!("fcc-420-10", I010, Fcc, false, Sdr709),
    case!("ycgco-420-10", I010, YCgCo, false, Sdr709),
    case!("cl-420-10", I010, Bt2020Constant, false, Sdr2020),
    case!("derived-420-12", I012, ChromaticityDerived, false, Sdr709),
    case!("derived-cl-420-10", I010, ChromaticityDerivedConstant, false, Sdr2020),
    case!("ictcp-pq-420-10", I010, ICtCp, false, Pq),
    case!("ictcp-hlg-420-10", I010, ICtCp, false, Hlg),
    case!("ycgco-re-420-10", I010, YCgCoRe, true, Sdr709),
    case!("240m-422-10", I210, Smpte240, false, Sdr709),
    case!("ycgco-422-12-full", I212, YCgCo, true, Sdr709),
    case!("cl-422-10", I210, Bt2020Constant, false, Sdr2020),
    case!("ictcp-pq-422-12", I212, ICtCp, false, Pq),
    case!("ictcp-hlg-422-12-full", I212, ICtCp, true, Hlg),
    case!("ycgco-ro-422-12", I212, YCgCoRo, true, Sdr709),
];

/// A 16 x 8 frame of `yuv`'s planes, one after another, in `format`.
fn frame_of(format: P, color: VideoColor, yuv: &[u8]) -> GpuVideoFrame {
    let mut offset = 0;
    let planes = (0..3)
        .map(|k| {
            let (w, h) = format.plane_size(k, W, H);
            let stride = w as usize * format.sample_bytes();
            let plane = PlaneLayout { offset, stride };
            offset += stride * h as usize;
            plane
        })
        .collect();
    GpuVideoFrame::from_planes(W, H, format, color, yuv.to_vec(), planes)
}

/// `yuv`'s sample at `x`, `y` as the GPU reads it (0..1 of its container; subsampled chroma brought up bilinearly
/// from where it is sited — left: with luma's even columns, between its rows —, the edge's samples past the edge).
fn sample_of(format: P, yuv: &[u8], x: i32, y: i32) -> [f32; 3] {
    let mut offset = 0;
    std::array::from_fn(|k| {
        let (w, h) = format.plane_size(k, W, H);
        let base = offset;
        offset += (w * h) as usize * format.sample_bytes();
        let texel = |cx: i32, cy: i32| {
            let i = base + (cy * w + cx) as usize * format.sample_bytes();
            if format.sample_bytes() == 1 {
                yuv[i] as f32 / 255.0
            } else {
                u16::from_le_bytes([yuv[i], yuv[i + 1]]) as f32 / 65535.0
            }
        };
        let fx = if w < W { x as f32 / 2.0 } else { x as f32 };
        let fy = if h < H { (y as f32 - 0.5) / 2.0 } else { y as f32 };
        let (fx, fy) = (fx.clamp(0.0, (w - 1) as f32), fy.clamp(0.0, (h - 1) as f32));
        let (x0, y0) = (fx as i32, fy as i32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
        let row = |cy| texel(x0, cy) * (1.0 - ax) + texel(x1, cy) * ax;
        row(y0) * (1.0 - ay) + row(y1) * ay
    })
}

impl Case {
    fn color(&self) -> VideoColor {
        let (transfer, primaries) = match self.shown {
            Shown::Sdr709 => (ColorTransfer::Sdr, ColorPrimaries::Bt709),
            Shown::Sdr2020 => (ColorTransfer::Sdr, ColorPrimaries::Bt2020),
            Shown::Pq => (ColorTransfer::Pq, ColorPrimaries::Bt2020),
            Shown::Hlg => (ColorTransfer::Hlg, ColorPrimaries::Bt2020),
        };
        let range = if self.full { ColorRange::Full } else { ColorRange::Limited };
        VideoColor { matrix: self.matrix, range, transfer, primaries, ..VideoColor::BT709 }
    }

    fn frame(&self) -> GpuVideoFrame {
        frame_of(self.format, self.color(), self.yuv)
    }

    /// The frame's sample at `x`, `y` as the GPU reads it (0..1 of its container; subsampled chroma brought up
    /// bilinearly from where it is sited, left).
    fn sample(&self, x: i32, y: i32) -> [f32; 3] {
        sample_of(self.format, self.yuv, x, y)
    }

    /// zimg's R'G'B' at `x`, `y` (0..1).
    fn reference(&self, x: i32, y: i32) -> [f64; 3] {
        let at = |plane: i32| {
            let i = ((plane * H + y) * W + x) as usize * 2;
            u16::from_le_bytes([self.reference[i], self.reference[i + 1]]) as f64 / 65535.0
        };
        [at(2), at(0), at(1)]
    }
}

/// What the reference's R'G'B' is shown as on an SDR target.
fn shown_as(rgb: [f64; 3], how: Shown) -> [u8; 3] {
    match how {
        Shown::Sdr709 => shown(rgb, Light::Sdr),
        Shown::Pq => shown(rgb, Light::Pq),
        Shown::Hlg => shown(rgb, Light::Hlg),
        Shown::Sdr2020 => {
            // (BT.1886's 2.4 gamma, BT.709's primaries, clipped, back: video.slang's SDR of other primaries.)
            let to709 = [
                [1.660491, -0.5876411, -0.0728499],
                [-0.1245505, 1.1328999, -0.0083494],
                [-0.0181508, -0.1005789, 1.1187297],
            ];
            let light = rgb.map(|v| v.clamp(0.0, 1.0).powf(2.4));
            std::array::from_fn(|i| {
                let l: f64 = (0..3).map(|j| to709[i][j] * light[j]).sum();
                byte(l.clamp(0.0, 1.0).powf(1.0 / 2.4))
            })
        }
    }
}

/// Every matrix's frames: the GPU's with zimg's and with the CPU's model; the model's R'G'B' with zimg's.
/// How many codes the GPU's HDR (PQ, HLG) may be off the CPU's model: natively 1; on the web 2 (its WGSL's `pow` and
/// `exp2`, SwiftShader's in Chrome and wgpu's in Firefox, a little less exact on PQ's steepest part).
const HDR_MODEL_WORST: i32 = if cfg!(target_family = "wasm") { 2 } else { 1 };
/// The mean of that (natively 0.05; the web's code more on PQ's steepest part raises it: Chrome's 0.062, Firefox's
/// 0.057 on st2085-xyz-pq-12).
const HDR_MODEL_MEAN: f64 = if cfg!(target_family = "wasm") { 0.08 } else { 0.05 };

pub fn every_h273_matrix_matches_zimg(g: &mut Gpu) {
    for case in CASES {
        // The model's R'G'B' (before the transfer) against zimg's: within a 16-bit reference's rounding and f32's
        // arithmetic (PQ's and HLG's curves steep: a little more there).
        let color = case.color();
        let (mut worst, mut at) = (0.0f64, (0, 0));
        for (x, y) in (0..H).flat_map(|y| (0..W).map(move |x| (x, y))) {
            let rgb = cpu::ycbcr_to_rgb(&color, case.format, case.sample(x, y));
            let want = case.reference(x, y);
            for c in 0..3 {
                // (Past 0..1 the reference is clipped: so is what is shown.)
                let d = (rgb[c].clamp(0.0, 1.0) as f64 - want[c]).abs();
                if d > worst {
                    (worst, at) = (d, (x, y));
                }
            }
        }
        // (Subsampled YCgCo-R: chroma brought up halfway between two codes is a tie its rounding may take either
        // way, f32's or f64's — a code of Cg or Co, R'G'B' up to two codes of its depth apart.)
        let subsampled = case.format.chroma_shift() != (0, 0);
        let ycgco_r = subsampled && matches!(case.matrix, M::YCgCoRe | M::YCgCoRo);
        let tolerance = match case.shown {
            _ if ycgco_r => 2.0 / 255.0 + 1e-4,
            Shown::Pq | Shown::Hlg => 2e-3,
            // (constant luminance's G from linear light: zimg's f32 arithmetic a little apart)
            Shown::Sdr2020 => 1e-3,
            Shown::Sdr709 => 5e-4,
        };
        check!(
            worst <= tolerance,
            "  {}: the model's R'G'B' off zimg's by {worst:.5} at {at:?} ({:?}, want {:?})",
            case.name,
            cpu::ycbcr_to_rgb(&color, case.format, case.sample(at.0, at.1)),
            case.reference(at.0, at.1)
        );

        let frame = case.frame();
        let Some((_, _, model)) = cpu::to_rgba(&frame, cpu::SdrTarget { sdr_white_nits: SDR.sdr_white_nits }) else {
            check!(false, "  {}: the CPU's model made nothing of it", case.name);
            continue;
        };
        let got = draw(g, frame, W, H, SDR);
        let pixels = || (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
        let zimg = compare(&got, pixels(), |x, y| shown_as(case.reference(x, y), case.shown));
        let modelled = compare(&got, pixels(), |x, y| {
            let i = ((y * W + x) * 4) as usize;
            [model[i], model[i + 1], model[i + 2]]
        });
        println!(
            "  {}: {:?} {:?}: the model's R'G'B' off zimg's by {worst:.5}; the GPU's off zimg's by {} at most, {:.3} \
             on average; off the model's by {}, {:.3}",
            case.name, case.format, case.matrix, zimg.worst, zimg.mean, modelled.worst, modelled.mean
        );
        // (4:4:4 sampled at texels' middles, deeper planes filtered exactly: what is left is float arithmetic, and
        // HDR's steep curves. 8-bit chroma interpolated between texels comes out of the GPU's filtering at 8 bits —
        // lavapipe's, and most GPUs': the matrix spreads its half a code over a few, as tests/gpu/software_video.rs
        // finds.)
        let filtered8 = subsampled && case.format.sample_bytes() == 1;
        let (zimg_worst, model_worst, model_mean) = match case.shown {
            _ if filtered8 => (4, 3, 0.5),
            _ if ycgco_r => (2, 2, 0.15),
            // (the web's WebGPU — WGSL's pow and exp2 on SwiftShader and wgpu — a code more on PQ's steepest part)
            Shown::Pq | Shown::Hlg => (3, HDR_MODEL_WORST, HDR_MODEL_MEAN),
            // (BT.2020's primaries made BT.709's near black, then BT.1886's 1/2.4 — steep there: R'G'B' within zimg's
            // 4e-4 a few codes apart where a component comes out barely above zero)
            Shown::Sdr2020 => (4, 1, 0.05),
            Shown::Sdr709 => (1, 1, 0.05),
        };
        check!(
            zimg.worst <= zimg_worst,
            "  {}: zimg's off by {} at {:?} ({:?}, want {:?})",
            case.name,
            zimg.worst,
            zimg.at,
            got.at(zimg.at.0, zimg.at.1),
            shown_as(case.reference(zimg.at.0, zimg.at.1), case.shown)
        );
        check!(
            modelled.worst <= model_worst && modelled.mean <= model_mean,
            "  {}: the model's off by {} at {:?}, {:.3} on average",
            case.name,
            modelled.worst,
            modelled.at,
            modelled.mean
        );
    }
}

/// (stage 18) A frame in primaries and a transfer that aren't BT.709's, BT.601's, BT.2020's or HDR's.
struct ColorCase {
    name: &'static str,
    format: P,
    /// H.273's code points: primaries, transfer, matrix.
    h273: (u8, u8, u8),
    full: bool,
    yuv: &'static [u8],
    /// Its linear light in BT.709's primaries (planar G, B, R floats; 1.0 SDR white, 100 cd/m² for PQ).
    light: &'static [u8],
}

macro_rules! color_case {
    ($name:literal, $format:ident, $h273:expr, $full:literal) => {
        ColorCase {
            name: $name,
            format: P::$format,
            h273: $h273,
            full: $full,
            yuv: include_bytes!(concat!("../video/matrices/", $name, ".yuv")),
            light: include_bytes!(concat!("../video/matrices/", $name, ".lin")),
        }
    };
}

const COLOR_CASES: &[ColorCase] = &[
    color_case!("bt470m-gamma22-10", I410, (4, 4, 1), false),
    color_case!("film-gamma28-10", I410, (8, 5, 1), false),
    color_case!("240m-transfer-10", I410, (7, 7, 7), false),
    color_case!("log100-10", I410, (1, 9, 1), false),
    color_case!("log316-2020-10", I410, (9, 10, 9), false),
    color_case!("xvycc-wide-10", I410, (6, 11, 1), false),
    color_case!("bt1361-wide-10", I410, (5, 12, 1), false),
    color_case!("srgb-10", I410, (1, 13, 1), false),
    color_case!("srgb-p3-10", I410, (12, 13, 1), false),
    color_case!("dci-p3-10", I410, (11, 1, 1), false),
    color_case!("ebu3213-10", I410, (22, 1, 1), false),
    color_case!("xyz-st428-12-full", I412, (10, 17, 0), true),
    color_case!("st2085-xyz-pq-12", I412, (10, 16, 11), false),
];

impl ColorCase {
    fn color(&self) -> VideoColor {
        let (p, t, m) = self.h273;
        VideoColor::from_h273(p, t, m, self.full, 1080)
    }

    /// What the reference's light at `x`, `y` is shown as on an SDR target: SDR's clipped to BT.709's gamut, in
    /// sRGB's curve (the window's) — BT.1886's family's back in BT.1886's, its R'G'B' shown as they are —; PQ's tone
    /// mapped.
    fn shown(&self, x: i32, y: i32) -> [u8; 3] {
        let at = |plane: i32| {
            let i = ((plane * H + y) * W + x) as usize * 4;
            f32::from_le_bytes(self.light[i..i + 4].try_into().unwrap()) as f64
        };
        let light = [at(2), at(0), at(1)];
        match self.color().transfer {
            t if t.is_hdr() => shown_light(light.map(|v| v * 100.0 / SDR.sdr_white_nits as f64)),
            ColorTransfer::Curve(curve) if !curve.bt1886() => light.map(|v| byte(srgb_encode(v.clamp(0.0, 1.0)))),
            _ => light.map(|v| byte(v.clamp(0.0, 1.0).powf(1.0 / 2.4))),
        }
    }
}

/// Every H.273 primaries and transfer the renderer has (and ST 2085's matrix of X'Y'Z'): the GPU's frames with zimg's
/// light and with the CPU's model.
pub fn every_h273_primaries_and_transfer_matches_zimg(g: &mut Gpu) {
    for case in COLOR_CASES {
        let color = case.color();
        let frame = frame_of(case.format, color, case.yuv);
        let Some((_, _, model)) = cpu::to_rgba(&frame, cpu::SdrTarget { sdr_white_nits: SDR.sdr_white_nits }) else {
            check!(false, "  {}: the CPU's model made nothing of it", case.name);
            continue;
        };
        let got = draw(g, frame, W, H, SDR);
        let pixels = || (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
        let zimg = compare(&got, pixels(), |x, y| case.shown(x, y));
        let modelled = compare(&got, pixels(), |x, y| {
            let i = ((y * W + x) * 4) as usize;
            [model[i], model[i + 1], model[i + 2]]
        });
        println!(
            "  {}: {:?} {:?}: the GPU's off zimg's by {} at most, {:.3} on average; off the model's by {}, {:.3}",
            case.name, color.primaries, color.transfer, zimg.worst, zimg.mean, modelled.worst, modelled.mean
        );
        let zimg_worst = if color.is_hdr() { 3 } else { 1 };
        check!(
            zimg.worst <= zimg_worst,
            "  {}: zimg's off by {} at {:?} ({:?}, want {:?})",
            case.name,
            zimg.worst,
            zimg.at,
            got.at(zimg.at.0, zimg.at.1),
            case.shown(zimg.at.0, zimg.at.1)
        );
        check!(
            modelled.worst <= if color.is_hdr() { HDR_MODEL_WORST } else { 1 }
                && modelled.mean <= if color.is_hdr() { HDR_MODEL_MEAN } else { 0.05 },
            "  {}: the model's off by {} at {:?}, {:.3} on average",
            case.name,
            modelled.worst,
            modelled.at,
            modelled.mean
        );
    }
}
