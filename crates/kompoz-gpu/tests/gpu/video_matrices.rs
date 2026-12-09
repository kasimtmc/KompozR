//! (stage 18) The matrices that aren't BT.601's, BT.709's or BT.2020's non-constant luminance, drawn: SMPTE 240M's,
//! the FCC's, YCgCo, BT.2020's constant luminance, the chromaticity-derived ones (non-constant and constant
//! luminance), ICtCp (PQ and HLG) and YCgCo-R (even and odd), at 8, 10 and 12 bits, limited and full range. Each
//! frame is compared with zimg's own conversion of it back to R'G'B' (FFmpeg's zscale; YCgCo-R, which zimg hasn't:
//! the RGB it was losslessly coded from) — tests/video/make-matrices.sh made both —, shown as it is (SDR, BT.709's
//! primaries), as SDR in BT.2020's primaries or through the tone mapping's model (PQ, HLG); with the CPU's model of
//! the renderer (`video::cpu::to_rgba`); and the CPU model's R'G'B' (`cpu::ycbcr_to_rgb`) with zimg's at 16 bits.

use crate::harness::Gpu;
use crate::software_video::{Light, compare, shown};
use crate::video::{SDR, byte, draw};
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
];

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
        let plane = (W * H) as usize * self.format.sample_bytes();
        let stride = W as usize * self.format.sample_bytes();
        let planes = (0..3).map(|k| PlaneLayout { offset: k * plane, stride }).collect();
        GpuVideoFrame::from_planes(W, H, self.format, self.color(), self.yuv.to_vec(), planes)
    }

    /// The frame's sample at `x`, `y` as the GPU reads it (0..1 of its container).
    fn sample(&self, x: i32, y: i32) -> [f32; 3] {
        let i = (y * W + x) as usize;
        let n = (W * H) as usize;
        std::array::from_fn(|k| {
            if self.format.sample_bytes() == 1 {
                self.yuv[k * n + i] as f32 / 255.0
            } else {
                let at = (k * n + i) * 2;
                u16::from_le_bytes([self.yuv[at], self.yuv[at + 1]]) as f32 / 65535.0
            }
        })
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
        let tolerance = match case.shown {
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
        // (No filtering: 4:4:4 sampled at texels' middles. What is left: float arithmetic, and HDR's steep curves.)
        let zimg_worst = match case.shown {
            Shown::Pq | Shown::Hlg => 3,
            _ => 1,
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
            modelled.worst <= 1 && modelled.mean <= 0.05,
            "  {}: the model's off by {} at {:?}, {:.3} on average",
            case.name,
            modelled.worst,
            modelled.at,
            modelled.mean
        );
    }
}
