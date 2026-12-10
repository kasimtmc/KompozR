//! Decoded video frames as a decoder hands them over, for a renderer to draw on the GPU (stage 17 V7): the decoder's
//! own buffer (a dmabuf, an `AHardwareBuffer`, a shared D3D11 texture, an `IOSurface`, a page's `<video>`) or, from a
//! software decoder, its planes in memory, in the decoder's pixel format (YCbCr 4:2:0 at 8, 10, 12 or 16 bits, or
//! RGB) with what says how its values are colors ([`VideoColor`]: matrix, range, transfer, primaries, chroma siting,
//! HDR metadata). The renderer converts it to RGB on the GPU (shaders/video.slang): no frame is turned into RGBA in
//! the app's memory, and HDR frames keep their range (shown as HDR where the display can, tone mapped where it
//! can't).
//!
//! A frame's buffer goes back to its decoder when the frame is dropped ([`GpuVideoFrame::new`]'s `release`): a
//! renderer keeps the frame (an `Arc`) until the GPU is done with what it sampled of it.

pub mod container;
pub mod cpu;
pub mod dynamic;
pub mod grading;
pub mod software;

pub use container::{ContainerColor, Hdr10PlusIndex};
pub use dynamic::{DolbyVisionConfig, DolbyVisionPlayback, DynamicHdr, Hdr10Plus};
pub use grading::{
    ColorTransform, LogCurve, LogView, LookHdr, Lut3d, LutStage, VideoLook, VideoLut, resolve_with_look,
};

use std::fmt;
use std::sync::{Arc, Mutex};

/// How a frame's pixels are laid out ([`GpuVideoFrame::format`]).
///
/// YCbCr 4:2:0 in two planes (luma, then interleaved Cb Cr at half the width and height): `Nv12` 8 bits; `P010`,
/// `P012`, `P016` 10, 12 and 16 bits in 16-bit containers, the value in their high bits (Microsoft's P010; VA-API's,
/// MediaCodec's, AVFoundation's x420/xf20 are this layout).
///
/// YCbCr in three planes (luma, Cb, Cr), as software decoders give them (KompozR's own AV1, VP8/VP9 and Theora
/// decoders: see `video::software`; FFmpeg's yuv4xxp formats, GStreamer's I420/Y42B/Y444): 8 bits a sample, or 10 and 12
/// bits in the low bits of 16-bit little-endian containers (FFmpeg's `…p10le`/`…p12le`, GStreamer's `…_10LE`/`…_12LE`),
/// chroma
/// - at half the width and height (4:2:0): `I420`, `I010`, `I012`;
/// - at half the width (4:2:2): `I422`, `I210`, `I212`;
/// - at the full size (4:4:4): `I444`, `I410`, `I412`;
/// - at half the height (4:4:0, VP9's): `I440`, `I440_10`, `I440_12`.
///
/// RGB coded in planes (VP9's sRGB, AV1's and H.273's identity matrix: G, B and R in the luma, Cb and Cr planes; FFmpeg's
/// gbrp) is a 4:4:4 format whose colour says [`YCbCrMatrix::Identity`]. Luma alone (AV1's monochrome; FFmpeg's gray):
/// `Gray8`, `Gray10`, `Gray12` in one plane, its chroma neutral (grey); (stage 18) `Gray16`: 16 bits (GStreamer's
/// GRAY16_LE, a 16-bit greyscale picture's).
///
/// RGB in one plane: `Bgra8`, `Rgba8`, `Rgb10a2` (10 bits a color, Vulkan's A2B10G10R10, Metal's RGB10A2), `Rgba16f`
/// (half floats, linear: what an HDR decoder may give, Windows' scRGB).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum VideoPixelFormat {
    Nv12,
    P010,
    P012,
    P016,
    I420,
    I010,
    I012,
    I422,
    I210,
    I212,
    I444,
    I410,
    I412,
    I440,
    I440_10,
    I440_12,
    Gray8,
    Gray10,
    Gray12,
    Gray16,
    Bgra8,
    Rgba8,
    Rgb10a2,
    Rgba16f,
}

impl VideoPixelFormat {
    /// Every format.
    pub const ALL: [VideoPixelFormat; 24] = {
        use VideoPixelFormat::*;
        [
            Nv12, P010, P012, P016, I420, I010, I012, I422, I210, I212, I444, I410, I412, I440, I440_10, I440_12,
            Gray8, Gray10, Gray12, Gray16, Bgra8, Rgba8, Rgb10a2, Rgba16f,
        ]
    };

    /// How many planes it has.
    pub const fn planes(self) -> usize {
        use VideoPixelFormat::*;
        match self {
            Nv12 | P010 | P012 | P016 => 2,
            Gray8 | Gray10 | Gray12 | Gray16 | Bgra8 | Rgba8 | Rgb10a2 | Rgba16f => 1,
            I420 | I010 | I012 | I422 | I210 | I212 | I444 | I410 | I412 | I440 | I440_10 | I440_12 => 3,
        }
    }

    /// Whether its values are YCbCr (luma alone included; else RGB).
    pub const fn is_ycbcr(self) -> bool {
        !matches!(
            self,
            VideoPixelFormat::Bgra8 | VideoPixelFormat::Rgba8 | VideoPixelFormat::Rgb10a2 | VideoPixelFormat::Rgba16f
        )
    }

    /// Whether it is luma alone (its chroma neutral: grey).
    pub const fn is_monochrome(self) -> bool {
        matches!(
            self,
            VideoPixelFormat::Gray8 | VideoPixelFormat::Gray10 | VideoPixelFormat::Gray12 | VideoPixelFormat::Gray16
        )
    }

    /// How its chroma is subsampled: log2 of the factor across and down ((1, 1) 4:2:0, (1, 0) 4:2:2, (0, 0) 4:4:4,
    /// (0, 1) 4:4:0; luma alone and RGB (0, 0)).
    pub const fn chroma_shift(self) -> (u32, u32) {
        use VideoPixelFormat::*;
        match self {
            Nv12 | P010 | P012 | P016 | I420 | I010 | I012 => (1, 1),
            I422 | I210 | I212 => (1, 0),
            I440 | I440_10 | I440_12 => (0, 1),
            I444 | I410 | I412 | Gray8 | Gray10 | Gray12 | Gray16 | Bgra8 | Rgba8 | Rgb10a2 | Rgba16f => (0, 0),
        }
    }

    /// The bytes of one sample of a plane (a luma's or a chroma's; RGB: a pixel's).
    pub const fn sample_bytes(self) -> usize {
        use VideoPixelFormat::*;
        match self {
            Nv12 | I420 | I422 | I444 | I440 | Gray8 => 1,
            P010 | P012 | P016 | I010 | I012 | I210 | I212 | I410 | I412 | I440_10 | I440_12 | Gray10 | Gray12
            | Gray16 => 2,
            Rgba16f => 8,
            Bgra8 | Rgba8 | Rgb10a2 => 4,
        }
    }

    /// The bits of a sample's value (YCbCr), what a 16-bit container's value is divided by to give it: a value `v`
    /// read from the texture (0..1 of the container's range) is the code `v * scale`. `(bits, scale)`.
    pub fn code_scale(self) -> (u32, f32) {
        use VideoPixelFormat::*;
        match self {
            Nv12 | I420 | I422 | I444 | I440 | Gray8 => (8, 255.0),
            // (High bits: a 10-bit code c is stored as c << 6, read as c * 64 / 65535.)
            P010 => (10, 65535.0 / 64.0),
            P012 => (12, 65535.0 / 16.0),
            P016 | Gray16 => (16, 65535.0),
            // (Low bits: read as c / 65535; a 12-bit code's 4095 as 4095 / 65535.)
            I010 | I210 | I410 | I440_10 | Gray10 => (10, 65535.0),
            I012 | I212 | I412 | I440_12 | Gray12 => (12, 65535.0),
            Bgra8 | Rgba8 => (8, 255.0),
            Rgb10a2 => (10, 1023.0),
            Rgba16f => (16, 1.0),
        }
    }

    /// The size of plane `plane` of a `width` × `height` frame, in samples (subsampled chroma: rounded up).
    pub fn plane_size(self, plane: usize, width: i32, height: i32) -> (i32, i32) {
        if plane == 0 {
            return (width, height);
        }
        let (sx, sy) = self.chroma_shift();
        ((width + (1 << sx) - 1) >> sx, (height + (1 << sy) - 1) >> sy)
    }

    /// The bytes a sample of plane `plane` takes (NV12's chroma: Cb and Cr together; RGB: a pixel).
    pub fn pixel_bytes(self, plane: usize) -> usize {
        if self.is_ycbcr() { self.sample_bytes() * self.plane_channels(plane) } else { self.sample_bytes() }
    }

    /// How many values a sample of plane `plane` has (NV12's chroma: Cb and Cr together; RGB: 4).
    pub fn plane_channels(self, plane: usize) -> usize {
        if !self.is_ycbcr() {
            4
        } else if self.planes() == 2 && plane == 1 {
            2
        } else {
            1
        }
    }

    /// The format of a software decoder's planar frame: three planes (luma, Cb, Cr) whose chroma is subsampled by
    /// `shift` (log2 across and down, as [`chroma_shift`](VideoPixelFormat::chroma_shift)), or luma alone
    /// (`monochrome`), its samples of `bits` (8; 10 or 12 in the low bits of 16-bit containers). None for a layout
    /// no format is (another depth, a subsampling by 4).
    pub const fn planar(bits: u32, shift: (u32, u32), monochrome: bool) -> Option<VideoPixelFormat> {
        use VideoPixelFormat::*;
        Some(match (monochrome, bits, shift) {
            (true, 8, _) => Gray8,
            (true, 10, _) => Gray10,
            (true, 12, _) => Gray12,
            (true, 16, _) => Gray16,
            (false, 8, (1, 1)) => I420,
            (false, 10, (1, 1)) => I010,
            (false, 12, (1, 1)) => I012,
            (false, 8, (1, 0)) => I422,
            (false, 10, (1, 0)) => I210,
            (false, 12, (1, 0)) => I212,
            (false, 8, (0, 0)) => I444,
            (false, 10, (0, 0)) => I410,
            (false, 12, (0, 0)) => I412,
            (false, 8, (0, 1)) => I440,
            (false, 10, (0, 1)) => I440_10,
            (false, 12, (0, 1)) => I440_12,
            _ => return None,
        })
    }
}

/// How YCbCr values are R'G'B' (ITU-T H.273's MatrixCoefficients, its code point in brackets): a luma and two
/// colour differences weighted by Kr and Kb — BT.601's (SD, 5 and 6), BT.709's (HD, 1), BT.2020's non-constant
/// luminance (UHD, HDR, 9), the FCC's (4), SMPTE 240M's (7), or derived from the frame's primaries (12) —; YCgCo
/// (8); SMPTE ST 2085's Y'D'zD'x (11); none (the values are G'B'R' already: RGB coded as YCbCr's planes, 0). The
/// ones not a matrix of the R'G'B' values: BT.2020's constant luminance (10; and derived from the primaries, 13),
/// BT.2100's ICtCp (14, for PQ or HLG), and YCgCo-R (16 "even" and 17 "odd": lossless, integer lifting of RGB two
/// or one bit shallower than the coded samples, full range). See [`VideoColor::matrix_step`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum YCbCrMatrix {
    Bt601,
    #[default]
    Bt709,
    Bt2020,
    Identity,
    /// (stage 18) The FCC's (H.273 4): Kr 0.30, Kb 0.11.
    Fcc,
    /// (stage 18) SMPTE 240M's (H.273 7): Kr 0.212, Kb 0.087.
    Smpte240,
    /// (stage 18) YCgCo (H.273 8): Cg in the Cb plane, Co in the Cr plane.
    YCgCo,
    /// (stage 18) YCgCo-R, "even" (H.273 16): RGB of the coded depth less 2, lifted losslessly.
    YCgCoRe,
    /// (stage 18) YCgCo-R, "odd" (H.273 17): RGB of the coded depth less 1.
    YCgCoRo,
    /// (stage 18) BT.2020's constant luminance (H.273 10): Y' the transfer of the linear light's luminance.
    Bt2020Constant,
    /// (stage 18) SMPTE ST 2085's Y'D'zD'x (H.273 11).
    St2085,
    /// (stage 18) Kr and Kb derived from the frame's primaries, non-constant luminance (H.273 12).
    ChromaticityDerived,
    /// (stage 18) Kr and Kb derived from the frame's primaries, constant luminance (H.273 13).
    ChromaticityDerivedConstant,
    /// (stage 18) BT.2100's ICtCp (H.273 14), its PQ or HLG form as the transfer says.
    ICtCp,
}

impl YCbCrMatrix {
    /// Its luma weights of red and blue (Kr, Kb) where they are fixed; (0, 0) for the matrices without (identity,
    /// YCgCo's, ST 2085's, ICtCp) or derived from the primaries ([`VideoColor::kr_kb`] has those).
    pub const fn kr_kb(self) -> (f32, f32) {
        match self {
            YCbCrMatrix::Bt601 => (0.299, 0.114),
            YCbCrMatrix::Bt709 => (0.2126, 0.0722),
            YCbCrMatrix::Bt2020 | YCbCrMatrix::Bt2020Constant => (0.2627, 0.0593),
            YCbCrMatrix::Fcc => (0.30, 0.11),
            YCbCrMatrix::Smpte240 => (0.212, 0.087),
            YCbCrMatrix::Identity
            | YCbCrMatrix::YCgCo
            | YCbCrMatrix::YCgCoRe
            | YCbCrMatrix::YCgCoRo
            | YCbCrMatrix::St2085
            | YCbCrMatrix::ChromaticityDerived
            | YCbCrMatrix::ChromaticityDerivedConstant
            | YCbCrMatrix::ICtCp => (0.0, 0.0),
        }
    }
}

/// (stage 18) The transfer function a non-linear [`MatrixStep`] goes through linear light with (scene light: the
/// inverse OETF and the OETF; PQ's display light, normalised to 10000 cd/m²).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StepCurve {
    /// BT.709's and BT.2020's OETF (the SDR transfers).
    Bt709,
    Pq,
    Hlg,
    /// None (linear values).
    Linear,
    /// (A frame's other SDR curve: its OETF.)
    Sdr(SdrCurve),
}

/// (stage 18) What follows the affine map of [`VideoColor::ycbcr_to_rgb`] to give R'G'B' (shaders/video.slang's
/// `matrixStep`, `cpu::matrix_step`).
///
/// For all but [`Affine`](MatrixStep::Affine) the map's rows are diagonal — `rows[i][i]` scales component `i`,
/// `rows[i][3]` offsets it — and their other entries carry the step's constants:
/// - constant luminance: the normalised Y', Pb, Pr in, and `rows[0][1]`, `rows[0][2]` Kr and Kb, `rows[1][0]`,
///   `rows[1][2]` Nb and Pb, `rows[2][0]`, `rows[2][1]` Nr and Pr (the colour differences' scales below and above
///   zero: Nb = TF(1 − Kb), Pb = 1 − TF(Kb), H.273's equations 59 to 68);
/// - ICtCp: the normalised I, Ct, Cp in (no constants);
/// - YCgCo-R: the integer codes Y, Cg, Co in (Cg and Co centred on zero), and `rows[0][1]` RGB's largest code.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MatrixStep {
    /// The map gives R'G'B' itself.
    Affine,
    /// Y' and the colour differences to linear R, B and luminance, G from them, encoded again.
    ConstantLuminance(StepCurve),
    /// I, Ct, Cp to L'M'S', linear LMS, linear BT.2020 RGB, encoded again (PQ's matrix, or HLG's).
    ICtCp { hlg: bool },
    /// The lossless lifting of H.273's equations 62 to 65 on the rounded codes.
    YCgCoR,
}

impl MatrixStep {
    /// Its number in video.slang (in the uniforms' `chroma.z`, times 16): constant luminance 1 + its curve's
    /// number, ICtCp's PQ and HLG forms 14 and 15, YCgCo-R 16.
    pub const fn code(self) -> u32 {
        match self {
            MatrixStep::Affine => 0,
            MatrixStep::ConstantLuminance(curve) => 1 + curve.code(),
            MatrixStep::ICtCp { hlg: false } => 14,
            MatrixStep::ICtCp { hlg: true } => 15,
            MatrixStep::YCgCoR => 16,
        }
    }
}

impl StepCurve {
    /// Its number in video.slang: BT.709's 0, PQ 1, HLG 2, linear 3, the other SDR curves 4 and on.
    pub const fn code(self) -> u32 {
        match self {
            StepCurve::Bt709 => 0,
            StepCurve::Pq => 1,
            StepCurve::Hlg => 2,
            StepCurve::Linear => 3,
            StepCurve::Sdr(curve) => 4 + curve.code(),
        }
    }

    /// Linear light from a value.
    pub fn to_linear(self, v: f32) -> f32 {
        match self {
            StepCurve::Bt709 => {
                let v = v.max(0.0);
                if v < 0.081 { v / 4.5 } else { ((v + 0.099) / 1.099).powf(1.0 / 0.45) }
            }
            StepCurve::Pq => cpu::pq_to_nits(v) / 10000.0,
            StepCurve::Hlg => cpu::hlg_to_scene(v),
            StepCurve::Linear => v,
            StepCurve::Sdr(curve) => curve.to_linear(v),
        }
    }

    /// A value from linear light ([`to_linear`](StepCurve::to_linear)'s inverse; BT.709's, PQ and HLG from zero —
    /// constant luminance's R and B below it, out of the gamut, clipped there, as zimg has them).
    pub fn from_linear(self, l: f32) -> f32 {
        match self {
            StepCurve::Bt709 => {
                let l = l.max(0.0);
                if l < 0.018 { l * 4.5 } else { 1.099 * l.powf(0.45) - 0.099 }
            }
            StepCurve::Pq => cpu::nits_to_pq(l * 10000.0),
            StepCurve::Hlg => cpu::scene_to_hlg(l),
            StepCurve::Linear => l,
            StepCurve::Sdr(curve) => curve.from_linear(l),
        }
    }
}

/// The range a frame's codes use: limited ("TV": luma 16..235, chroma 16..240 at 8 bits, scaled to the bit depth)
/// or full (0..2ⁿ−1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ColorRange {
    #[default]
    Limited,
    Full,
}

/// How a frame's R'G'B' values are light (H.273's TransferCharacteristics): SDR (BT.709/BT.601/BT.2020: shown as
/// they are on an SDR display — BT.1886), PQ (SMPTE ST 2084: absolute, up to 10000 cd/m²: HDR10, HDR10+, Dolby
/// Vision's base), HLG (ARIB STD-B67: relative, scene light), linear (scRGB: 1.0 is 80 cd/m², SDR white), or (stage
/// 18) another SDR curve.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ColorTransfer {
    #[default]
    Sdr,
    Pq,
    Hlg,
    Linear,
    /// (stage 18) An SDR curve that isn't BT.709's: shown with the light it means ([`SdrCurve`]).
    Curve(SdrCurve),
    /// (stage 17 V8) A camera's log encoding (detected from its metadata: the stream's own tags say SDR or nothing):
    /// shown as its code values are (flat, as a camera's monitor without a LUT), made viewable by a
    /// [`ColorTransform`].
    Log(LogCurve),
}

impl ColorTransfer {
    /// Whether it is HDR (PQ, HLG, or linear: scRGB's values past SDR white).
    pub const fn is_hdr(self) -> bool {
        matches!(self, ColorTransfer::Pq | ColorTransfer::Hlg | ColorTransfer::Linear)
    }
}

/// (stage 18) H.273's SDR transfers other than BT.709's (1, 6, 14, 15: BT.1886 on a display), each shown with the
/// light it means on an SDR display as zimg has them: the display's light (relative, 1.0 SDR white) where H.273 has
/// an EOTF or a display gamma, the scene's where it has only an OETF (the log curves). That light is shown in sRGB's
/// curve, the window's — sRGB's own then as it is —, but for BT.1886's family (SMPTE 240M's, xvYCC's, BT.1361's:
/// [`bt1886`](SdrCurve::bt1886)), shown as BT.709's R'G'B' are: as they are, as every player shows them. Constant
/// luminance ([`StepCurve`]) goes through its OETF.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SdrCurve {
    /// 4: BT.470 System M's assumed display gamma, 2.2.
    Gamma22,
    /// 5: BT.470 System B, G's, 2.8.
    Gamma28,
    /// 7: SMPTE 240M's (shown as BT.1886's: its camera curve is BT.709's but for its constants).
    Smpte240,
    /// 9: logarithmic, 100:1.
    Log100,
    /// 10: logarithmic, 100·√10:1.
    Log316,
    /// 11: IEC 61966-2-4 (xvYCC): BT.709's, extended below 0 and past 1 (sign-symmetric) for colours outside
    /// BT.709's gamut.
    Xvycc,
    /// 12: BT.1361's extended colour gamut system: BT.709's, extended below 0 (a quarter of the curve at four times
    /// the value) and past 1.
    Bt1361,
    /// 13: IEC 61966-2-1, sRGB's (and sYCC's).
    Srgb,
    /// 17: SMPTE ST 428-1's (D-Cinema's X'Y'Z': gamma 2.6, 52.37 cd/m² at code 1 against 48 for white).
    St428,
}

impl SdrCurve {
    /// Every one.
    pub const ALL: [SdrCurve; 9] = [
        SdrCurve::Gamma22,
        SdrCurve::Gamma28,
        SdrCurve::Smpte240,
        SdrCurve::Log100,
        SdrCurve::Log316,
        SdrCurve::Xvycc,
        SdrCurve::Bt1361,
        SdrCurve::Srgb,
        SdrCurve::St428,
    ];

    /// Its number among [`ALL`](SdrCurve::ALL) (video.slang's curves 4 and on, its transfers 5 and on).
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// Whether a display shows it as BT.1886's (SMPTE 240M's, xvYCC's and BT.1361's: BT.709's on a display).
    pub const fn bt1886(self) -> bool {
        matches!(self, SdrCurve::Smpte240 | SdrCurve::Xvycc | SdrCurve::Bt1361)
    }

    /// Whether values past 0..1 are colours (xvYCC's and BT.1361's extended gamut) rather than clipped.
    pub const fn extended(self) -> bool {
        matches!(self, SdrCurve::Xvycc | SdrCurve::Bt1361)
    }

    /// The light a value is shown as (relative: 1.0 is SDR white): BT.1886's display for SMPTE 240M's, and for
    /// xvYCC's and BT.1361's within 0..1; outside it theirs is the OETF's inverse.
    pub fn to_light(self, v: f32) -> f32 {
        match self {
            SdrCurve::Smpte240 => v.clamp(0.0, 1.0).powf(2.4),
            SdrCurve::Xvycc | SdrCurve::Bt1361 if (0.0..=1.0).contains(&v) => v.powf(2.4),
            SdrCurve::Xvycc | SdrCurve::Bt1361 => self.to_linear(v),
            _ => self.to_linear(v.clamp(0.0, 1.0)),
        }
    }

    /// Linear light from a value by the inverse of its OETF (for its display gamma: that gamma).
    pub fn to_linear(self, v: f32) -> f32 {
        let bt709 = |v: f32| StepCurve::Bt709.to_linear(v);
        match self {
            SdrCurve::Gamma22 => v.max(0.0).powf(2.2),
            SdrCurve::Gamma28 => v.max(0.0).powf(2.8),
            SdrCurve::Smpte240 => {
                if v < 0.0913 {
                    v / 4.0
                } else {
                    ((v + 0.1115) / 1.1115).powf(1.0 / 0.45)
                }
            }
            SdrCurve::Log100 => 10f32.powf(2.0 * (v.max(0.0) - 1.0)),
            SdrCurve::Log316 => 10f32.powf(2.5 * (v.max(0.0) - 1.0)),
            SdrCurve::Xvycc => bt709(v.abs()).copysign(v),
            SdrCurve::Bt1361 if v < 0.0 => -bt709(-4.0 * v) / 4.0,
            SdrCurve::Bt1361 => bt709(v),
            SdrCurve::Srgb => cpu::srgb_decode(v),
            SdrCurve::St428 => 52.37 / 48.0 * v.max(0.0).powf(2.6),
        }
    }

    /// A value from linear light ([`to_linear`](SdrCurve::to_linear)'s inverse; the log curves' 0 below their
    /// range).
    pub fn from_linear(self, l: f32) -> f32 {
        let bt709 = |l: f32| StepCurve::Bt709.from_linear(l);
        match self {
            SdrCurve::Gamma22 => l.max(0.0).powf(1.0 / 2.2),
            SdrCurve::Gamma28 => l.max(0.0).powf(1.0 / 2.8),
            SdrCurve::Smpte240 => {
                if l < 0.0228 {
                    l * 4.0
                } else {
                    1.1115 * l.powf(0.45) - 0.1115
                }
            }
            SdrCurve::Log100 => (1.0 + l.max(0.01).log10() / 2.0).max(0.0),
            SdrCurve::Log316 => (1.0 + l.max(0.003_162_277_7).log10() / 2.5).max(0.0),
            SdrCurve::Xvycc => bt709(l.abs()).copysign(l),
            SdrCurve::Bt1361 if l < 0.0 => -bt709(-4.0 * l) / 4.0,
            SdrCurve::Bt1361 => bt709(l),
            SdrCurve::Srgb => cpu::srgb_encode(l),
            SdrCurve::St428 => (l.max(0.0) * 48.0 / 52.37).powf(1.0 / 2.6),
        }
    }
}

/// A frame's color primaries (H.273's ColourPrimaries): BT.709's (sRGB's), BT.601's 525 and 625 line ones (SMPTE
/// 170M, BT.470BG), BT.2020's (UHD, HDR), Display P3's (Apple's cameras); (stage 18) and the rest of H.273's, their
/// white points brought to D65 as they are shown (Bradford's adaptation, as zimg's).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ColorPrimaries {
    #[default]
    Bt709,
    Bt601_525,
    Bt601_625,
    Bt2020,
    DisplayP3,
    /// (stage 18) H.273's 4: BT.470 System M's (NTSC's of 1953), illuminant C's white.
    Bt470M,
    /// (stage 18) 8: generic film's (colour filters of illuminant C).
    Film,
    /// (stage 18) 10: CIE 1931 XYZ itself (SMPTE ST 428-1, D-Cinema's X'Y'Z'; ST 2085's): X, Y, Z as R, G, B,
    /// equal energy's white.
    Xyz,
    /// (stage 18) 11: SMPTE RP 431-2's (DCI-P3: Display P3's primaries, D-Cinema's greenish white).
    DciP3,
    /// (stage 18) 22: EBU Tech. 3213-E's (JEDEC P22's phosphors).
    Ebu3213,
}

impl ColorPrimaries {
    /// (stage 18) H.273's ColourPrimaries code point's; none for 2 (unspecified) and the reserved ones.
    pub const fn from_h273(code: u8) -> Option<ColorPrimaries> {
        Some(match code {
            1 => ColorPrimaries::Bt709,
            4 => ColorPrimaries::Bt470M,
            5 => ColorPrimaries::Bt601_625,
            // (SMPTE 240M's are SMPTE 170M's)
            6 | 7 => ColorPrimaries::Bt601_525,
            8 => ColorPrimaries::Film,
            9 => ColorPrimaries::Bt2020,
            10 => ColorPrimaries::Xyz,
            11 => ColorPrimaries::DciP3,
            12 => ColorPrimaries::DisplayP3,
            22 => ColorPrimaries::Ebu3213,
            _ => return None,
        })
    }

    /// Red, green and blue's chromaticities and the white point's (CIE 1931 xy).
    pub const fn chromaticities(self) -> [(f32, f32); 4] {
        const D65: (f32, f32) = (0.3127, 0.3290);
        // (illuminant C)
        const C: (f32, f32) = (0.310, 0.316);
        match self {
            ColorPrimaries::Bt709 => [(0.640, 0.330), (0.300, 0.600), (0.150, 0.060), D65],
            ColorPrimaries::Bt601_525 => [(0.630, 0.340), (0.310, 0.595), (0.155, 0.070), D65],
            ColorPrimaries::Bt601_625 => [(0.640, 0.330), (0.290, 0.600), (0.150, 0.060), D65],
            ColorPrimaries::Bt2020 => [(0.708, 0.292), (0.170, 0.797), (0.131, 0.046), D65],
            ColorPrimaries::DisplayP3 => [(0.680, 0.320), (0.265, 0.690), (0.150, 0.060), D65],
            ColorPrimaries::Bt470M => [(0.670, 0.330), (0.210, 0.710), (0.140, 0.080), C],
            ColorPrimaries::Film => [(0.681, 0.319), (0.243, 0.692), (0.145, 0.049), C],
            ColorPrimaries::Xyz => [(1.0, 0.0), (0.0, 1.0), (0.0, 0.0), (1.0 / 3.0, 1.0 / 3.0)],
            ColorPrimaries::DciP3 => [(0.680, 0.320), (0.265, 0.690), (0.150, 0.060), (0.314, 0.351)],
            ColorPrimaries::Ebu3213 => [(0.630, 0.340), (0.295, 0.605), (0.155, 0.077), D65],
        }
    }
}

/// Where 4:2:0 chroma samples sit relative to luma's: horizontally with the left luma sample of each pair (MPEG-2,
/// H.264, HEVC's default: "left") or between them ("center": MPEG-1, JPEG); vertically between rows (MPEG-2's) or
/// with the top one (BT.2020's "top-left", HEVC type 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ChromaSiting {
    pub horizontal_center: bool,
    pub vertical_top: bool,
}

impl ChromaSiting {
    /// MPEG-2, H.264 and HEVC's default (H.273's chroma_sample_loc_type 0): left, between rows.
    pub const LEFT: ChromaSiting = ChromaSiting { horizontal_center: false, vertical_top: false };
    /// MPEG-1 and JPEG's (type 1): centred both ways.
    pub const CENTER: ChromaSiting = ChromaSiting { horizontal_center: true, vertical_top: false };
    /// BT.2020's (type 2): with the top-left luma sample.
    pub const TOP_LEFT: ChromaSiting = ChromaSiting { horizontal_center: false, vertical_top: true };
}

/// HDR static metadata (SMPTE ST 2086 mastering display + CTA-861.3 content light levels): what a tone mapper aims
/// at and what an HDR display is told (Vulkan's VkHdrMetadataEXT, Android's HdrStaticInfo). Chromaticities in CIE
/// 1931 xy, luminances in cd/m²; 0 where unknown.
#[derive(Clone, Copy, PartialEq, Debug, Default, kompoz_runtime::KotlinProperties)]
pub struct HdrMetadata {
    pub red: (f32, f32),
    pub green: (f32, f32),
    pub blue: (f32, f32),
    pub white: (f32, f32),
    pub max_mastering_luminance: f32,
    pub min_mastering_luminance: f32,
    /// MaxCLL: the brightest pixel of the content.
    pub max_content_light_level: f32,
    /// MaxFALL: the brightest frame's average.
    pub max_frame_average_light_level: f32,
}

impl HdrMetadata {
    /// The brightest light the content has, as well as it is known: MaxCLL, else the mastering display's peak, else
    /// `fallback`.
    pub fn content_peak(&self, fallback: f32) -> f32 {
        if self.max_content_light_level > 0.0 {
            self.max_content_light_level
        } else if self.max_mastering_luminance > 0.0 {
            self.max_mastering_luminance
        } else {
            fallback
        }
    }
}

/// What says how a frame's values are colors (media3's `ColorInfo`, H.273's code points).
#[derive(Clone, Copy, PartialEq, Debug, Default, kompoz_runtime::KotlinProperties)]
pub struct VideoColor {
    pub matrix: YCbCrMatrix,
    pub range: ColorRange,
    pub transfer: ColorTransfer,
    pub primaries: ColorPrimaries,
    pub chroma_siting: ChromaSiting,
    pub hdr: Option<HdrMetadata>,
}

impl VideoColor {
    /// SDR HD video's: BT.709 limited range, left-sited chroma.
    pub const BT709: VideoColor = VideoColor {
        matrix: YCbCrMatrix::Bt709,
        range: ColorRange::Limited,
        transfer: ColorTransfer::Sdr,
        primaries: ColorPrimaries::Bt709,
        chroma_siting: ChromaSiting::LEFT,
        hdr: None,
    };

    /// From H.273's code points (what MP4/Matroska colour boxes, HEVC/AV1 VUI, GStreamer's colorimetry, MF's and
    /// AVFoundation's attributes and media3's ColorInfo all come down to), `full_range` its video_full_range_flag;
    /// what it doesn't know (2: unspecified) guessed from the picture's height as players do (SD: BT.601, else
    /// BT.709), BT.2020's matrix for BT.2020's primaries.
    pub fn from_h273(primaries: u8, transfer: u8, matrix: u8, full_range: bool, height: i32) -> VideoColor {
        let sd = height > 0 && height < 720;
        let primaries = match ColorPrimaries::from_h273(primaries) {
            Some(p) => p,
            None if sd => ColorPrimaries::Bt601_525,
            None => ColorPrimaries::Bt709,
        };
        let transfer = match transfer {
            4 => ColorTransfer::Curve(SdrCurve::Gamma22),
            5 => ColorTransfer::Curve(SdrCurve::Gamma28),
            7 => ColorTransfer::Curve(SdrCurve::Smpte240),
            8 => ColorTransfer::Linear,
            9 => ColorTransfer::Curve(SdrCurve::Log100),
            10 => ColorTransfer::Curve(SdrCurve::Log316),
            11 => ColorTransfer::Curve(SdrCurve::Xvycc),
            12 => ColorTransfer::Curve(SdrCurve::Bt1361),
            13 => ColorTransfer::Curve(SdrCurve::Srgb),
            16 => ColorTransfer::Pq,
            17 => ColorTransfer::Curve(SdrCurve::St428),
            18 => ColorTransfer::Hlg,
            // (1, 6, 14, 15: BT.709's; 2 unspecified and the reserved: SDR's)
            _ => ColorTransfer::Sdr,
        };
        let matrix = match matrix {
            0 => YCbCrMatrix::Identity,
            1 => YCbCrMatrix::Bt709,
            4 => YCbCrMatrix::Fcc,
            5 | 6 => YCbCrMatrix::Bt601,
            7 => YCbCrMatrix::Smpte240,
            8 => YCbCrMatrix::YCgCo,
            9 => YCbCrMatrix::Bt2020,
            10 => YCbCrMatrix::Bt2020Constant,
            11 => YCbCrMatrix::St2085,
            12 => YCbCrMatrix::ChromaticityDerived,
            13 => YCbCrMatrix::ChromaticityDerivedConstant,
            14 => YCbCrMatrix::ICtCp,
            16 => YCbCrMatrix::YCgCoRe,
            17 => YCbCrMatrix::YCgCoRo,
            _ if primaries == ColorPrimaries::Bt2020 => YCbCrMatrix::Bt2020,
            _ if sd => YCbCrMatrix::Bt601,
            _ => YCbCrMatrix::Bt709,
        };
        let range = if full_range { ColorRange::Full } else { ColorRange::Limited };
        // (H.273's chroma_sample_loc_type when the stream doesn't say: 0, left.)
        VideoColor { matrix, range, transfer, primaries, chroma_siting: ChromaSiting::LEFT, hdr: None }
    }

    /// Whether it is HDR (PQ or HLG).
    pub fn is_hdr(&self) -> bool {
        self.transfer.is_hdr()
    }

    /// The affine map from the samples a GPU reads of a frame in `format` (0..1 of each plane's container, Y Cb Cr)
    /// to R'G'B' (0..1 in range), as three rows `[a, b, c, d]`: `R' = a·Y + b·Cb + c·Cr + d` (and G', B'). Its
    /// bit depth, the container's alignment, the range and the matrix all folded in. RGB formats: the identity.
    /// Luma alone ([`VideoPixelFormat::is_monochrome`]): its chroma neutral (grey: R' = G' = B' = Y'), the Cb and Cr
    /// columns zero (what is sampled there unread). (stage 18) Where the matrix isn't a matrix of R'G'B'
    /// ([`matrix_step`](VideoColor::matrix_step) not affine): what that step starts from, its rows diagonal and
    /// carrying its constants.
    pub fn ycbcr_to_rgb(&self, format: VideoPixelFormat) -> [[f32; 4]; 3] {
        if !format.is_ycbcr() {
            return [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        }
        let (bits, scale) = format.code_scale();
        if format.is_monochrome() {
            if matches!(self.matrix, YCbCrMatrix::YCgCoRe | YCbCrMatrix::YCgCoRo) {
                // (Grey of YCgCo-R: Y's code is RGB's, of the shallower depth.)
                let g = [scale / self.ycgco_r_max(bits), 0.0, 0.0, 0.0];
                return [g; 3];
            }
            // (Y' in luma's range, whatever the matrix: the Identity's G' row is that map alone — every matrix's
            // grey, constant luminance's and ICtCp's too.)
            let g = VideoColor { matrix: YCbCrMatrix::Identity, ..*self }.ycbcr_to_rgb_scaled(bits, scale)[1];
            return [g; 3];
        }
        self.ycbcr_to_rgb_scaled(bits, scale)
    }

    /// (stage 18) What turns the map's output into R'G'B' for a frame in `format`: nothing for the matrices of
    /// R'G'B' (and for RGB formats and luma alone); constant luminance through the frame's transfer function (an
    /// SDR one's BT.709 OETF); ICtCp's PQ form, or its HLG one for an HLG frame; YCgCo-R's lifting.
    pub fn matrix_step(&self, format: VideoPixelFormat) -> MatrixStep {
        if !format.is_ycbcr() || format.is_monochrome() {
            return MatrixStep::Affine;
        }
        match self.matrix {
            YCbCrMatrix::Bt2020Constant | YCbCrMatrix::ChromaticityDerivedConstant => {
                MatrixStep::ConstantLuminance(match self.transfer {
                    ColorTransfer::Pq => StepCurve::Pq,
                    ColorTransfer::Hlg => StepCurve::Hlg,
                    ColorTransfer::Linear => StepCurve::Linear,
                    ColorTransfer::Curve(curve) => StepCurve::Sdr(curve),
                    ColorTransfer::Sdr | ColorTransfer::Log(_) => StepCurve::Bt709,
                })
            }
            // (ICtCp is PQ's or HLG's alone: PQ's for any other transfer.)
            YCbCrMatrix::ICtCp => MatrixStep::ICtCp { hlg: self.transfer == ColorTransfer::Hlg },
            YCbCrMatrix::YCgCoRe | YCbCrMatrix::YCgCoRo => MatrixStep::YCgCoR,
            _ => MatrixStep::Affine,
        }
    }

    /// (stage 18) Its luma weights of red and blue (Kr, Kb): the matrix's, or derived from the primaries (H.273's
    /// equations 32 to 37: the primaries' luminances in the white's XYZ) for the chromaticity-derived ones; (0, 0)
    /// for the matrices without.
    pub fn kr_kb(&self) -> (f32, f32) {
        if !matches!(self.matrix, YCbCrMatrix::ChromaticityDerived | YCbCrMatrix::ChromaticityDerivedConstant) {
            return self.matrix.kr_kb();
        }
        let [r, g, b, w] = self.primaries.chromaticities().map(|(x, y)| (x as f64, y as f64));
        // (Each primary's xyz, scaled so they add up to the white's XYZ (luminance 1): their luminances then are
        // the scales times their y — none for one of no luminance, as XYZ's X and Z.)
        let m = [r, g, b].map(|(x, y)| [x, y, 1.0 - x - y]);
        let white = [w.0 / w.1, 1.0, (1.0 - w.0 - w.1) / w.1];
        let det = |a: [[f64; 3]; 3]| {
            a[0][0] * (a[1][1] * a[2][2] - a[2][1] * a[1][2]) - a[1][0] * (a[0][1] * a[2][2] - a[2][1] * a[0][2])
                + a[2][0] * (a[0][1] * a[1][2] - a[1][1] * a[0][2])
        };
        // (Solve m^T·s = white by Cramer's rule: column k of the system is primary k's XYZ.)
        let d = det(m);
        let solve = |k: usize| {
            let mut a = m;
            a[k] = white;
            det(a) / d
        };
        ((solve(0) * r.1) as f32, (solve(2) * b.1) as f32)
    }

    /// YCgCo-R's RGB largest code at a coded depth of `bits`.
    fn ycgco_r_max(&self, bits: u32) -> f32 {
        let shallower = if self.matrix == YCbCrMatrix::YCgCoRe { 2 } else { 1 };
        ((1u64 << bits.saturating_sub(shallower).max(1)) - 1) as f32
    }

    /// The same map for what a Vulkan sampler YCbCr conversion in the YCBCR_IDENTITY model and the ITU_FULL range
    /// gives: (Cr, Y, Cb), each code c of `format`'s own n bits read as c / (2ⁿ − 1), and chroma already centred on
    /// zero (that model expands the range: 2ⁿ⁻¹ / (2ⁿ − 1) taken off Cb and Cr; only RGB_IDENTITY leaves them).
    /// (stage 18) A non-affine [`matrix_step`](VideoColor::matrix_step)'s diagonal rows stay in (Y, Cb, Cr)'s
    /// order (video.slang takes the converted sample's (Cr, Y, Cb) in that order for them), only their offsets
    /// moved.
    pub fn ycbcr_to_rgb_converted(&self, format: VideoPixelFormat) -> [[f32; 4]; 3] {
        let bits = format.code_scale().0;
        let max = ((1u64 << bits) - 1) as f32;
        let center = (1u64 << (bits - 1)) as f32 / max;
        let m = self.ycbcr_to_rgb_scaled(bits, max);
        if self.matrix_step(format) != MatrixStep::Affine {
            let mut m = m;
            m[1][3] += m[1][1] * center;
            m[2][3] += m[2][2] * center;
            return m;
        }
        m.map(|r| [r[2], r[0], r[1], r[3] + (r[1] + r[2]) * center])
    }

    /// The map for samples `v` whose codes are `v · scale` at `bits` bits.
    fn ycbcr_to_rgb_scaled(&self, bits: u32, scale: f32) -> [[f32; 4]; 3] {
        let max = ((1u64 << bits) - 1) as f32;
        let k = (1u64 << (bits - 8)) as f32; // (8-bit codes scaled to the depth)
        if matches!(self.matrix, YCbCrMatrix::YCgCoRe | YCbCrMatrix::YCgCoRo) {
            // (The codes themselves, chroma centred on zero; full range whatever the frame says: YCgCo-R has no
            // limited range.)
            let half = (1u64 << (bits - 1)) as f32;
            return [[scale, self.ycgco_r_max(bits), 0.0, 0.0], [0.0, scale, 0.0, -half], [0.0, 0.0, scale, -half]];
        }
        // A code c of luma is (c - y0) / ys, of chroma (c - c0) / cs (−0.5..0.5); c = v · scale.
        let (y0, ys, c0, cs) = match self.range {
            // (YCgCo's limited range is R'G'B''s, made YCgCo after (H.273's equations 44 to 58): Cg and Co as wide
            // as luma, 219 codes at 8 bits.)
            ColorRange::Limited if self.matrix == YCbCrMatrix::YCgCo => (16.0 * k, 219.0 * k, 128.0 * k, 219.0 * k),
            ColorRange::Limited => (16.0 * k, 219.0 * k, 128.0 * k, 224.0 * k),
            ColorRange::Full => (0.0, max, 128.0 * k, max),
        };
        // Y', Pb, Pr from the samples: y = v·(scale/ys) − y0/ys, pb = v·(scale/cs) − c0/cs.
        let (ya, yb) = (scale / ys, -y0 / ys);
        let (ca, cb) = (scale / cs, -c0 / cs);
        if self.matrix == YCbCrMatrix::Identity {
            // (G', B', R' coded as Y, Cb, Cr, each in luma's range.)
            return [[0.0, 0.0, ya, yb], [ya, 0.0, 0.0, yb], [0.0, ya, 0.0, yb]];
        }
        let (kr, kb) = self.kr_kb();
        match self.matrix_step(VideoPixelFormat::I444) {
            MatrixStep::ConstantLuminance(curve) => {
                // (Y', Pb, Pr normalised; Kr, Kb and the differences' scales below and above zero.)
                let nb = curve.from_linear(1.0 - kb);
                let pb = 1.0 - curve.from_linear(kb);
                let nr = curve.from_linear(1.0 - kr);
                let pr = 1.0 - curve.from_linear(kr);
                return [[ya, kr, kb, yb], [nb, ca, pb, cb], [nr, pr, ca, cb]];
            }
            MatrixStep::ICtCp { .. } => return [[ya, 0.0, 0.0, yb], [0.0, ca, 0.0, cb], [0.0, 0.0, ca, cb]],
            _ => {}
        }
        // R'G'B' = m · (Y', Pb, Pr).
        let m: [[f32; 3]; 3] = match self.matrix {
            // (H.273's equations 44 to 58: Cg in Cb, Co in Cr.)
            YCbCrMatrix::YCgCo => [[1.0, -1.0, 1.0], [1.0, 1.0, 0.0], [1.0, -1.0, -1.0]],
            // (SMPTE ST 2085: Y' = G', D'z = (c1·B' − Y') / 2, D'x = (R' − c2·Y') / 2.)
            YCbCrMatrix::St2085 => {
                let (c1, c2) = (0.986_566, 0.991_902);
                [[c2, 0.0, 2.0], [1.0, 0.0, 0.0], [1.0 / c1, 2.0 / c1, 0.0]]
            }
            _ => {
                // R' = Y' + 2(1−Kr)·Pr; B' = Y' + 2(1−Kb)·Pb; G' = (Y' − Kr·R' − Kb·B') / Kg.
                let kg = 1.0 - kr - kb;
                let r_pr = 2.0 * (1.0 - kr);
                let b_pb = 2.0 * (1.0 - kb);
                [[1.0, 0.0, r_pr], [1.0, -kb * b_pb / kg, -kr * r_pr / kg], [1.0, b_pb, 0.0]]
            }
        };
        m.map(|r| [r[0] * ya, r[1] * ca, r[2] * ca, r[0] * yb + (r[1] + r[2]) * cb])
    }
}

/// One plane of a frame in memory ([`VideoBuffer::Planes`]): where it starts in the data and how far apart its rows
/// are, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlaneLayout {
    pub offset: usize,
    pub stride: usize,
}

/// One plane of a dmabuf ([`VideoBuffer::DmaBuf`]): its file descriptor (the frame's while it lives: whoever
/// imports it duplicates it), where the plane starts in it and its rows' pitch, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DmaBufPlane {
    pub fd: i32,
    pub offset: u64,
    pub stride: u64,
}

/// DRM's fourcc codes (drm_fourcc.h) and modifiers a dmabuf's format is said in ([`VideoBuffer::DmaBuf`]).
pub mod drm {
    use super::VideoPixelFormat;

    const fn code(s: &[u8; 4]) -> u32 {
        (s[0] as u32) | (s[1] as u32) << 8 | (s[2] as u32) << 16 | (s[3] as u32) << 24
    }
    pub const NV12: u32 = code(b"NV12");
    pub const P010: u32 = code(b"P010");
    pub const P012: u32 = code(b"P012");
    pub const P016: u32 = code(b"P016");
    pub const YUV420: u32 = code(b"YU12");
    pub const ARGB8888: u32 = code(b"AR24");
    pub const XRGB8888: u32 = code(b"XR24");
    pub const ABGR8888: u32 = code(b"AB24");
    pub const XBGR8888: u32 = code(b"XB24");
    pub const ABGR2101010: u32 = code(b"AB30");
    /// The linear (untiled) modifier.
    pub const MOD_LINEAR: u64 = 0;
    /// No modifier said (the driver's own layout: not one an importer can be told).
    pub const MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

    /// The fourcc of a pixel format, if a dmabuf can be in it.
    pub fn of(format: VideoPixelFormat) -> Option<u32> {
        Some(match format {
            VideoPixelFormat::Nv12 => NV12,
            VideoPixelFormat::P010 => P010,
            VideoPixelFormat::P012 => P012,
            VideoPixelFormat::P016 => P016,
            VideoPixelFormat::I420 => YUV420,
            VideoPixelFormat::Bgra8 => ARGB8888,
            VideoPixelFormat::Rgba8 => ABGR8888,
            VideoPixelFormat::Rgb10a2 => ABGR2101010,
            // (software decoders' layouts: never dmabufs here)
            _ => return None,
        })
    }

    /// Whether a dmabuf of fourcc `code` holds pixels of `format`.
    pub fn fits(code: u32, format: VideoPixelFormat) -> bool {
        matches!(
            (code, format),
            (NV12, VideoPixelFormat::Nv12)
                | (P010, VideoPixelFormat::P010)
                | (P012, VideoPixelFormat::P012)
                | (P016, VideoPixelFormat::P016)
                | (YUV420, VideoPixelFormat::I420)
                | (ARGB8888 | XRGB8888, VideoPixelFormat::Bgra8)
                | (ABGR8888 | XBGR8888, VideoPixelFormat::Rgba8)
                | (ABGR2101010, VideoPixelFormat::Rgb10a2)
        )
    }
}

/// A platform object a frame's buffer is (an `AHardwareBuffer *`, an `IOSurfaceRef`, a `CVPixelBufferRef`, a
/// shared D3D11 texture's NT `HANDLE`), referenced by the frame for as long as it lives (its `release` lets go of
/// it).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NativeHandle(pub usize);

/// Bytes a frame's planes are in, in the app's memory: owned (a `Vec<u8>`), or the decoder's own buffer mapped (let
/// go of — unmapped, given back — when dropped), read where they are.
pub type PlaneBytes = Box<dyn AsRef<[u8]> + Send + Sync>;

/// The memory a frame's pixels are in.
pub enum VideoBuffer {
    /// In the app's memory (a software decoder's): `data`, its planes as `planes` say. Uploaded plane by plane and
    /// converted on the GPU (the upload the one copy: no conversion, nor a copy of its own, on the CPU).
    Planes { data: PlaneBytes, planes: Vec<PlaneLayout> },
    /// Linux's: a dmabuf (VA-API's, NVDEC's, V4L2's through GStreamer's `memory:DMABuf`), its DRM format (fourcc)
    /// and modifier, a plane each (one descriptor for all of them, or one each).
    DmaBuf { planes: Vec<DmaBufPlane>, fourcc: u32, modifier: u64 },
    /// Android's `AHardwareBuffer *` (an `AImage`'s), and the fence (a sync file) the decoder signals when it is
    /// written, if it gave one.
    AndroidHardwareBuffer { buffer: NativeHandle, fence: Option<i32> },
    /// Windows': a shared D3D11 texture's NT handle (`D3D11_RESOURCE_MISC_SHARED_NTHANDLE`), the frame written and
    /// flushed before it is handed over.
    D3D11Texture { handle: NativeHandle },
    /// Apple's: an `IOSurfaceRef` (a `CVPixelBuffer`'s, Metal-compatible).
    IoSurface { surface: NativeHandle },
    /// The web's: a page's element (a `<video>`) by its handle in the web glue's table (kompoz-web), copied on the
    /// GPU (WebGPU's `copyExternalImageToTexture`).
    Web { source: u32 },
}

impl fmt::Debug for VideoBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VideoBuffer::Planes { data, planes } => {
                write!(f, "Planes({} bytes, {planes:?})", (**data).as_ref().len())
            }
            VideoBuffer::DmaBuf { planes, fourcc, modifier } => {
                write!(f, "DmaBuf({planes:?}, {fourcc:#x}, {modifier:#x})")
            }
            VideoBuffer::AndroidHardwareBuffer { buffer, fence } => write!(f, "AHardwareBuffer({buffer:?}, {fence:?})"),
            VideoBuffer::D3D11Texture { handle } => write!(f, "D3D11Texture({handle:?})"),
            VideoBuffer::IoSurface { surface } => write!(f, "IoSurface({surface:?})"),
            VideoBuffer::Web { source } => write!(f, "Web({source})"),
        }
    }
}

/// A decoded frame (see the module's documentation): `width` × `height` coded (plane 0's samples), shown as
/// `visible` of it says, turned by `quarter_turns` (clockwise) and mirrored (left to right, before turning) if
/// `mirrored` (the stream's orientation), at `display_size` (pixel aspect ratio applied, turned).
pub struct GpuVideoFrame {
    pub width: i32,
    pub height: i32,
    /// The part shown: x, y, width, height of the coded picture (its crop).
    pub visible: (i32, i32, i32, i32),
    pub quarter_turns: i32,
    pub mirrored: bool,
    /// The size it is shown at, px: the visible part's, its pixel aspect ratio applied and turned.
    pub display_size: (i32, i32),
    pub format: VideoPixelFormat,
    pub color: VideoColor,
    pub buffer: VideoBuffer,
    /// The decoder's buffer this is, when the decoder reuses a pool of them (a renderer imports each of those once
    /// and keeps the import while the buffer is handed over again); none when every frame has its own.
    pub buffer_id: Option<u64>,
    /// (stage 17 V8) The frame's dynamic HDR metadata (HDR10+'s scene, Dolby Vision's base layer has none here):
    /// what the tone mapper aims at instead of the content's static MaxCLL.
    pub dynamic_hdr: Option<DynamicHdr>,
    /// (stage 17 V8) The colour transform's LUT the renderer applies to it (a player's [`ColorTransform`]), set as
    /// the frame is handed to a surface.
    lut: Mutex<Option<Arc<VideoLut>>>,
    release: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

// SAFETY: a frame's buffer is a platform object (or memory) referenced for as long as the frame lives (its release
// lets go of it), shared read-only: the platforms' objects (AHardwareBuffer, IOSurface, NT handles, dmabufs) are
// usable from any thread; the raw values are only ever handed to the GPU API by whoever imports them.
unsafe impl Send for GpuVideoFrame {}
// SAFETY: as above: nothing of it is changed after it is made but `release`, behind its mutex.
unsafe impl Sync for GpuVideoFrame {}

impl GpuVideoFrame {
    /// A frame of `buffer`, shown whole and upright at its coded size until its fields say otherwise; `release`
    /// (if any) runs when the frame is dropped — when the last renderer that sampled it is done with it — and gives
    /// the buffer back to the decoder.
    pub fn new(
        width: i32,
        height: i32,
        format: VideoPixelFormat,
        color: VideoColor,
        buffer: VideoBuffer,
        release: Option<Box<dyn FnOnce() + Send>>,
    ) -> GpuVideoFrame {
        GpuVideoFrame {
            width,
            height,
            visible: (0, 0, width, height),
            quarter_turns: 0,
            mirrored: false,
            display_size: (width, height),
            format,
            color,
            buffer,
            buffer_id: None,
            dynamic_hdr: None,
            lut: Mutex::new(None),
            release: Mutex::new(release),
        }
    }

    /// A frame of a software decoder's planes (copied here): `data` holds them as `planes` say.
    pub fn from_planes(
        width: i32,
        height: i32,
        format: VideoPixelFormat,
        color: VideoColor,
        data: Vec<u8>,
        planes: Vec<PlaneLayout>,
    ) -> GpuVideoFrame {
        GpuVideoFrame::new(width, height, format, color, VideoBuffer::Planes { data: Box::new(data), planes }, None)
    }

    /// Whether its planes' layout fits its size and format (enough bytes for each plane's rows; as many planes as
    /// the format has): a renderer draws nothing of one that doesn't.
    pub fn planes_fit(&self) -> bool {
        let VideoBuffer::Planes { data, planes } = &self.buffer else { return true };
        let data: &[u8] = (**data).as_ref();
        if planes.len() != self.format.planes() || self.width <= 0 || self.height <= 0 {
            return false;
        }
        planes.iter().enumerate().all(|(i, p)| {
            let (w, h) = self.format.plane_size(i, self.width, self.height);
            let row = w as usize * self.format.pixel_bytes(i);
            p.stride >= row && p.offset + p.stride * (h as usize - 1) + row <= data.len()
        })
    }

    /// Whether it is HDR (PQ or HLG).
    pub fn is_hdr(&self) -> bool {
        self.color.is_hdr()
    }

    /// The LUT a colour transform applies to it (none: as its colours say).
    pub fn lut(&self) -> Option<Arc<VideoLut>> {
        self.lut.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Sets the LUT applied to it (a surface, from its player's transform).
    pub fn set_lut(&self, lut: Option<Arc<VideoLut>>) {
        *self.lut.lock().unwrap_or_else(|e| e.into_inner()) = lut;
    }

    /// The tone mapper's content peak for it, cd/m²: the scene's (HDR10+) where it has one, else the content's
    /// static metadata's, else `fallback`.
    pub fn content_peak(&self, fallback: f32) -> f32 {
        match self.dynamic_hdr {
            Some(d) if d.scene_peak_nits > 0.0 => d.scene_peak_nits,
            _ => self.color.hdr.map_or(fallback, |h| h.content_peak(fallback)),
        }
    }
}

impl Drop for GpuVideoFrame {
    fn drop(&mut self) {
        let release = self.release.get_mut().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(release) = release {
            release();
        }
    }
}

impl fmt::Debug for GpuVideoFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "GpuVideoFrame({}x{} {:?} {:?}/{:?}, {})",
            self.width,
            self.height,
            self.format,
            self.color.transfer,
            self.color.primaries,
            match self.buffer {
                VideoBuffer::Planes { .. } => "planes",
                VideoBuffer::DmaBuf { .. } => "dmabuf",
                VideoBuffer::AndroidHardwareBuffer { .. } => "AHardwareBuffer",
                VideoBuffer::D3D11Texture { .. } => "D3D11",
                VideoBuffer::IoSurface { .. } => "IOSurface",
                VideoBuffer::Web { .. } => "web",
            }
        )
    }
}

/// Frames compare by identity (the same frame), as a bitmap's content does.
impl PartialEq for GpuVideoFrame {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// A shared frame.
pub type SharedVideoFrame = Arc<GpuVideoFrame>;

/// What the GPU that draws video can take of decoders' buffers where they are, said by the renderer once its device
/// is made: what the platform's engines ask their decoders for (Linux: dmabufs of these DRM formats and modifiers,
/// from decoders on that DRM render node). Empty until a renderer says (headless, or before the first window): the
/// engines then ask for frames in memory.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct VideoImports {
    /// (DRM fourcc, modifier) pairs.
    pub dmabuf_formats: Vec<(u32, u64)>,
    /// The GPU's DRM render node (major, minor).
    pub drm_render_node: Option<(i64, i64)>,
    /// The GPU's adapter LUID (Windows: a decoder's Direct3D 11 device on that adapter shares its textures with
    /// it), where the renderer imports shared Direct3D 11 textures.
    pub d3d11_adapter_luid: Option<[u8; 8]>,
    /// The renderer imports Android's hardware buffers (a decoder's, through an ImageReader).
    pub android_hardware_buffers: bool,
}

static IMPORT_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says that a renderer couldn't import a decoder's buffer it was handed (its format, or the driver): the engines
/// then give frames another way (Android's: drawn into memory), for good.
pub fn report_import_failure() {
    IMPORT_FAILED.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether a renderer couldn't import a decoder's buffer (see [`report_import_failure`]).
pub fn import_failed() -> bool {
    IMPORT_FAILED.load(std::sync::atomic::Ordering::Acquire)
}

static HDR_OUTPUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says whether the window's last frame was shown in HDR (the render thread's, as it presents).
pub fn report_hdr_output(on: bool) {
    HDR_OUTPUT.store(on, std::sync::atomic::Ordering::Release);
}

/// Whether the window's last frame was shown in HDR: an HDR video showing on an HDR display, the swapchain or canvas
/// in an HDR color space (see [`report_hdr_output`]).
pub fn hdr_output_shown() -> bool {
    HDR_OUTPUT.load(std::sync::atomic::Ordering::Acquire)
}

static IMPORTS: std::sync::RwLock<Option<VideoImports>> = std::sync::RwLock::new(None);

/// Says what the GPU drawing video imports (the renderer's, when its device is made).
pub fn set_video_imports(imports: VideoImports) {
    *IMPORTS.write().unwrap_or_else(|e| e.into_inner()) = Some(imports);
}

/// What the GPU drawing video imports, as its renderer said (empty before).
pub fn video_imports() -> VideoImports {
    IMPORTS.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &[[f32; 4]; 3], v: [f32; 3]) -> [f32; 3] {
        let row = |r: &[f32; 4]| r[0] * v[0] + r[1] * v[1] + r[2] * v[2] + r[3];
        [row(&m[0]), row(&m[1]), row(&m[2])]
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn limited_range_black_and_white_are_zero_and_one_at_every_depth() {
        let c = VideoColor::BT709;
        // 8 bits: 16 and 235, chroma 128.
        let m = c.ycbcr_to_rgb(VideoPixelFormat::Nv12);
        assert!(close(apply(&m, [16.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0]), [0.0; 3]));
        assert!(close(apply(&m, [235.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0]), [1.0; 3]));
        // P010: 64 and 940 in the high bits of 16.
        let m = c.ycbcr_to_rgb(VideoPixelFormat::P010);
        let v = |code: f32| code * 64.0 / 65535.0;
        assert!(close(apply(&m, [v(64.0), v(512.0), v(512.0)]), [0.0; 3]));
        assert!(close(apply(&m, [v(940.0), v(512.0), v(512.0)]), [1.0; 3]));
        // I010: in the low bits.
        let m = c.ycbcr_to_rgb(VideoPixelFormat::I010);
        let v = |code: f32| code / 65535.0;
        assert!(close(apply(&m, [v(940.0), v(512.0), v(512.0)]), [1.0; 3]));
    }

    #[test]
    fn primaries_come_out_of_their_matrix() {
        // BT.709 full range red: Y = Kr, Pb = -Kr/(2(1-Kb)), Pr = 0.5.
        let c = VideoColor { range: ColorRange::Full, ..VideoColor::BT709 };
        let m = c.ycbcr_to_rgb(VideoPixelFormat::Nv12);
        let (kr, kb) = YCbCrMatrix::Bt709.kr_kb();
        let pb = -kr / (2.0 * (1.0 - kb));
        let s = |p: f32| (p * 255.0 + 128.0) / 255.0;
        assert!(close(apply(&m, [kr, s(pb), s(0.5)]), [1.0, 0.0, 0.0]));
        // BT.2020's green.
        let c = VideoColor { range: ColorRange::Full, matrix: YCbCrMatrix::Bt2020, ..VideoColor::BT709 };
        let m = c.ycbcr_to_rgb(VideoPixelFormat::P016);
        let (kr, kb) = YCbCrMatrix::Bt2020.kr_kb();
        let kg = 1.0 - kr - kb;
        let (pb, pr) = (-kg / (2.0 * (1.0 - kb)), -kg / (2.0 * (1.0 - kr)));
        let s = |p: f32| (p * 65535.0 + 32768.0) / 65535.0;
        assert!(close(apply(&m, [kg, s(pb), s(pr)]), [0.0, 1.0, 0.0]));
    }

    #[test]
    fn a_sampler_conversion_s_centred_chroma_gives_the_same_colors() {
        // (Vulkan's range expansion for ITU_FULL: Y as it is, 2ⁿ⁻¹ / (2ⁿ − 1) taken off Cb and Cr)
        let colors = [
            VideoColor::BT709,
            VideoColor { range: ColorRange::Full, ..VideoColor::BT709 },
            VideoColor::from_h273(9, 18, 9, false, 2160),
            VideoColor { matrix: YCbCrMatrix::Identity, ..VideoColor::BT709 },
        ];
        for color in colors {
            for (format, bits) in [(VideoPixelFormat::Nv12, 8), (VideoPixelFormat::P010, 10)] {
                let max = ((1u32 << bits) - 1) as f32;
                let center = (1u32 << (bits - 1)) as f32 / max;
                let stored = |code: f32| if bits == 8 { code / 255.0 } else { code * 64.0 / 65535.0 };
                for [y, cb, cr] in [[0.22, 0.5, 0.5], [0.5, 0.3, 0.7], [0.9, 0.55, 0.2]] {
                    let [y, cb, cr] = [y, cb, cr].map(|v: f32| (v * max).round());
                    let want = apply(&color.ycbcr_to_rgb(format), [stored(y), stored(cb), stored(cr)]);
                    let sampled = [cr / max - center, y / max, cb / max - center];
                    let got = apply(&color.ycbcr_to_rgb_converted(format), sampled);
                    assert!(close(got, want), "{format:?} {color:?}: {got:?}, want {want:?}");
                }
            }
        }
    }

    #[test]
    fn h273_code_points_and_guesses() {
        let hdr10 = VideoColor::from_h273(9, 16, 9, false, 2160);
        assert_eq!(
            (hdr10.primaries, hdr10.transfer, hdr10.matrix, hdr10.range),
            (ColorPrimaries::Bt2020, ColorTransfer::Pq, YCbCrMatrix::Bt2020, ColorRange::Limited)
        );
        assert!(hdr10.is_hdr() && hdr10.chroma_siting == ChromaSiting::LEFT);
        assert_eq!(VideoColor::from_h273(9, 18, 2, true, 1080).matrix, YCbCrMatrix::Bt2020);
        // (stage 18) Every matrix H.273 has but ST 2085's neighbours: none guessed.
        for (code, matrix) in [
            (4, YCbCrMatrix::Fcc),
            (7, YCbCrMatrix::Smpte240),
            (8, YCbCrMatrix::YCgCo),
            (10, YCbCrMatrix::Bt2020Constant),
            (11, YCbCrMatrix::St2085),
            (12, YCbCrMatrix::ChromaticityDerived),
            (13, YCbCrMatrix::ChromaticityDerivedConstant),
            (14, YCbCrMatrix::ICtCp),
            (16, YCbCrMatrix::YCgCoRe),
            (17, YCbCrMatrix::YCgCoRo),
        ] {
            assert_eq!(VideoColor::from_h273(9, 16, code, false, 2160).matrix, matrix);
        }
        // (stage 18) And every primaries and transfer: none a stand-in.
        for (code, primaries) in [
            (1, ColorPrimaries::Bt709),
            (4, ColorPrimaries::Bt470M),
            (5, ColorPrimaries::Bt601_625),
            (6, ColorPrimaries::Bt601_525),
            (7, ColorPrimaries::Bt601_525),
            (8, ColorPrimaries::Film),
            (9, ColorPrimaries::Bt2020),
            (10, ColorPrimaries::Xyz),
            (11, ColorPrimaries::DciP3),
            (12, ColorPrimaries::DisplayP3),
            (22, ColorPrimaries::Ebu3213),
        ] {
            assert_eq!(VideoColor::from_h273(code, 1, 1, false, 480).primaries, primaries);
        }
        for (code, transfer) in [
            (1, ColorTransfer::Sdr),
            (4, ColorTransfer::Curve(SdrCurve::Gamma22)),
            (5, ColorTransfer::Curve(SdrCurve::Gamma28)),
            (6, ColorTransfer::Sdr),
            (7, ColorTransfer::Curve(SdrCurve::Smpte240)),
            (8, ColorTransfer::Linear),
            (9, ColorTransfer::Curve(SdrCurve::Log100)),
            (10, ColorTransfer::Curve(SdrCurve::Log316)),
            (11, ColorTransfer::Curve(SdrCurve::Xvycc)),
            (12, ColorTransfer::Curve(SdrCurve::Bt1361)),
            (13, ColorTransfer::Curve(SdrCurve::Srgb)),
            (14, ColorTransfer::Sdr),
            (15, ColorTransfer::Sdr),
            (16, ColorTransfer::Pq),
            (17, ColorTransfer::Curve(SdrCurve::St428)),
            (18, ColorTransfer::Hlg),
        ] {
            assert_eq!(VideoColor::from_h273(1, code, 1, false, 1080).transfer, transfer);
        }
        // Unspecified: SD is BT.601, HD BT.709.
        assert_eq!(VideoColor::from_h273(2, 2, 2, false, 480).matrix, YCbCrMatrix::Bt601);
        assert_eq!(VideoColor::from_h273(2, 2, 2, false, 1080), VideoColor::BT709);
    }

    /// (stage 18) R'G'B' coded in `color`'s matrix by H.273's and BT.2100's equations, written independently of
    /// the decoding (f64): the codes at `bits` bits.
    fn encode(color: &VideoColor, rgb: [f64; 3], bits: u32) -> [f64; 3] {
        let k = (1u32 << (bits - 8)) as f64;
        let max = ((1u32 << bits) - 1) as f64;
        let full = color.range == ColorRange::Full;
        let (y0, ys, c0, cs) =
            if full { (0.0, max, 128.0 * k, max) } else { (16.0 * k, 219.0 * k, 128.0 * k, 224.0 * k) };
        let quantize = |[y, pb, pr]: [f64; 3], cs: f64| [y * ys + y0, pb * cs + c0, pr * cs + c0];
        let [r, g, b] = rgb;
        let bt709 = |l: f64| if l < 0.018 { 4.5 * l } else { 1.099 * l.powf(0.45) - 0.099 };
        let bt709_inverse = |v: f64| if v < 0.081 { v / 4.5 } else { ((v + 0.099) / 1.099).powf(1.0 / 0.45) };
        match color.matrix {
            YCbCrMatrix::YCgCo => {
                let y = 0.25 * r + 0.5 * g + 0.25 * b;
                quantize([y, g - y, 0.5 * (r - b)], if full { max } else { 219.0 * k })
            }
            YCbCrMatrix::YCgCoRe | YCbCrMatrix::YCgCoRo => {
                let shallower = if color.matrix == YCbCrMatrix::YCgCoRe { 2 } else { 1 };
                let rgb_max = ((1i64 << (bits - shallower)) - 1) as f64;
                let [r, g, b] = [r, g, b].map(|v| (v * rgb_max).round() as i64);
                let co = r - b;
                let t = b + (co >> 1);
                let cg = g - t;
                let half = 1i64 << (bits - 1);
                [(t + (cg >> 1)) as f64, (cg + half) as f64, (co + half) as f64]
            }
            YCbCrMatrix::St2085 => {
                let (c1, c2) = (0.986_566, 0.991_902);
                quantize([g, (c1 * b - g) / 2.0, (r - c2 * g) / 2.0], cs)
            }
            YCbCrMatrix::Bt2020Constant => {
                let (kr, kb) = (0.2627, 0.0593);
                let [rl, gl, bl] = [r, g, b].map(bt709_inverse);
                let y = bt709(kr * rl + (1.0 - kr - kb) * gl + kb * bl);
                let diff =
                    |d: f64, k: f64| if d < 0.0 { d / (2.0 * bt709(1.0 - k)) } else { d / (2.0 * (1.0 - bt709(k))) };
                quantize([y, diff(b - y, kb), diff(r - y, kr)], cs)
            }
            YCbCrMatrix::ICtCp => {
                let hlg = color.transfer == ColorTransfer::Hlg;
                let mul = |m: [[f64; 3]; 3], v: [f64; 3]| -> [f64; 3] {
                    std::array::from_fn(|i| (m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]) / 4096.0)
                };
                let (a, bb): (f64, f64) = (0.178_832_77, 0.284_668_92);
                let c = 0.5 - a * (4.0 * a).ln();
                let hlg_oetf = |l: f64| if l <= 1.0 / 12.0 { (3.0 * l).sqrt() } else { a * (12.0 * l - bb).ln() + c };
                let hlg_inverse = |e: f64| if e <= 0.5 { e * e / 3.0 } else { (((e - c) / a).exp() + bb) / 12.0 };
                let (m1, m2) = (2610.0 / 16384.0, 2523.0 / 4096.0 * 128.0);
                let (c1, c2, c3) = (3424.0 / 4096.0, 2413.0 / 4096.0 * 32.0, 2392.0 / 4096.0 * 32.0);
                let pq = |l: f64| {
                    let y = l.max(0.0).powf(m1);
                    ((c1 + c2 * y) / (1.0 + c3 * y)).powf(m2)
                };
                let pq_inverse = |e: f64| {
                    let p = e.powf(1.0 / m2);
                    ((p - c1).max(0.0) / (c2 - c3 * p)).powf(1.0 / m1)
                };
                let linear = [r, g, b].map(|v| if hlg { hlg_inverse(v) } else { pq_inverse(v) });
                let lms = mul([[1688.0, 2146.0, 262.0], [683.0, 2951.0, 462.0], [99.0, 309.0, 3688.0]], linear)
                    .map(|v| if hlg { hlg_oetf(v) } else { pq(v) });
                let to_itp = if hlg {
                    [[2048.0, 2048.0, 0.0], [3625.0, -7465.0, 3840.0], [9500.0, -9212.0, -288.0]]
                } else {
                    [[2048.0, 2048.0, 0.0], [6610.0, -13613.0, 7003.0], [17933.0, -17390.0, -543.0]]
                };
                quantize(mul(to_itp, lms), cs)
            }
            _ => {
                let (kr, kb) = color.kr_kb();
                let (kr, kb) = (kr as f64, kb as f64);
                let y = kr * r + (1.0 - kr - kb) * g + kb * b;
                quantize([y, (b - y) / (2.0 * (1.0 - kb)), (r - y) / (2.0 * (1.0 - kr))], cs)
            }
        }
    }

    #[test]
    fn every_matrix_gives_back_what_it_coded() {
        use YCbCrMatrix as M;
        let colours =
            [[0.8, 0.1, 0.1], [0.1, 0.7, 0.2], [0.15, 0.2, 0.9], [0.5, 0.5, 0.5], [0.95, 0.9, 0.05], [0.02, 0.4, 0.6]];
        let matrices = [
            (M::Fcc, ColorTransfer::Sdr),
            (M::Smpte240, ColorTransfer::Sdr),
            (M::YCgCo, ColorTransfer::Sdr),
            (M::St2085, ColorTransfer::Sdr),
            (M::ChromaticityDerived, ColorTransfer::Sdr),
            (M::Bt2020Constant, ColorTransfer::Sdr),
            (M::ICtCp, ColorTransfer::Pq),
            (M::ICtCp, ColorTransfer::Hlg),
            (M::YCgCoRe, ColorTransfer::Sdr),
            (M::YCgCoRo, ColorTransfer::Sdr),
        ];
        for (matrix, transfer) in matrices {
            for range in [ColorRange::Limited, ColorRange::Full] {
                for (format, bits) in
                    [(VideoPixelFormat::I444, 8), (VideoPixelFormat::I410, 10), (VideoPixelFormat::I412, 12)]
                {
                    let color =
                        VideoColor { matrix, range, transfer, primaries: ColorPrimaries::Bt2020, ..VideoColor::BT709 };
                    if matrix == M::ICtCp && bits == 8 {
                        continue; // (ICtCp is HDR's: 10 and 12 bits; 8 lose PQ's darks)
                    }
                    let scale = if bits == 8 { 255.0 } else { 65535.0 };
                    // (ICtCp's saturated colours: small linear values out of large ones' differences, steep under
                    // PQ — the codes' rounding spread over a hundredth there. Milder ones.)
                    let mild = [[0.6, 0.4, 0.4], [0.4, 0.6, 0.45], [0.45, 0.5, 0.7], [0.5, 0.5, 0.5]];
                    for rgb in if matrix == M::ICtCp { &mild[..] } else { &colours[..] } {
                        let rgb = *rgb;
                        let codes = encode(&color, rgb, bits).map(|c| c.round());
                        let got = cpu::ycbcr_to_rgb(&color, format, codes.map(|c| (c / scale) as f32));
                        // (YCgCo-R: lossless at RGB's own depth; the others within their codes' rounding, a little
                        // more through PQ's and HLG's curves and at 8 bits.)
                        let tolerance = match matrix {
                            M::YCgCoRe | M::YCgCoRo => 1e-6,
                            _ if bits == 8 => 0.02,
                            M::ICtCp => 0.006,
                            _ => 0.003,
                        };
                        let want = match matrix {
                            M::YCgCoRe | M::YCgCoRo => {
                                let max = ((1u32 << (bits - if matrix == M::YCgCoRe { 2 } else { 1 })) - 1) as f64;
                                rgb.map(|v| ((v * max).round() / max) as f32)
                            }
                            _ => rgb.map(|v| v as f32),
                        };
                        assert!(
                            got.iter().zip(want).all(|(a, b)| (a - b).abs() <= tolerance),
                            "{matrix:?} {transfer:?} {range:?} {bits} bits: {rgb:?} coded {codes:?} came back {got:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn chromaticity_derived_weights_are_the_primaries_luminances() {
        let derived =
            |primaries| VideoColor { matrix: YCbCrMatrix::ChromaticityDerived, primaries, ..VideoColor::BT709 };
        for (primaries, matrix) in
            [(ColorPrimaries::Bt709, YCbCrMatrix::Bt709), (ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020)]
        {
            let (kr, kb) = derived(primaries).kr_kb();
            let (wr, wb) = matrix.kr_kb();
            assert!((kr - wr).abs() < 2e-4 && (kb - wb).abs() < 2e-4, "{primaries:?}: {kr}, {kb}");
        }
        // (stage 18) XYZ's: Y alone is luminance (X's and Z's chromaticities have none).
        let (kr, kb) = derived(ColorPrimaries::Xyz).kr_kb();
        assert!(kr.abs() < 1e-6 && kb.abs() < 1e-6, "{kr}, {kb}");
    }

    #[test]
    fn non_affine_steps_take_a_sampler_conversion_s_samples_too() {
        let colors = [
            VideoColor { matrix: YCbCrMatrix::Bt2020Constant, ..VideoColor::BT709 },
            VideoColor { matrix: YCbCrMatrix::ICtCp, ..VideoColor::from_h273(9, 16, 9, false, 2160) },
            VideoColor { matrix: YCbCrMatrix::ICtCp, ..VideoColor::from_h273(9, 18, 9, true, 2160) },
            VideoColor { matrix: YCbCrMatrix::YCgCoRo, range: ColorRange::Full, ..VideoColor::BT709 },
        ];
        for color in colors {
            for (format, bits) in [(VideoPixelFormat::Nv12, 8), (VideoPixelFormat::P010, 10)] {
                let max = ((1u32 << bits) - 1) as f32;
                let center = (1u32 << (bits - 1)) as f32 / max;
                let stored = |code: f32| if bits == 8 { code / 255.0 } else { code * 64.0 / 65535.0 };
                let step = color.matrix_step(format);
                assert_ne!(step, MatrixStep::Affine);
                for [y, cb, cr] in [[0.22, 0.5, 0.5], [0.5, 0.3, 0.7], [0.6, 0.55, 0.45]] {
                    let [y, cb, cr] = [y, cb, cr].map(|v: f32| (v * max).round());
                    let want = cpu::matrix_step(step, &color.ycbcr_to_rgb(format), [stored(y), stored(cb), stored(cr)]);
                    // (video.slang takes the converted (Cr, Y, Cb) in Y, Cb, Cr's order for these steps)
                    let sampled = [y / max, cb / max - center, cr / max - center];
                    let got = cpu::matrix_step(step, &color.ycbcr_to_rgb_converted(format), sampled);
                    assert!(close(got, want), "{format:?} {color:?}: {got:?}, want {want:?}");
                }
            }
        }
    }

    #[test]
    fn luma_alone_is_grey_in_every_matrix() {
        for matrix in [YCbCrMatrix::ICtCp, YCbCrMatrix::Bt2020Constant, YCbCrMatrix::YCgCo, YCbCrMatrix::YCgCoRe] {
            let color = VideoColor { matrix, range: ColorRange::Full, ..VideoColor::BT709 };
            assert_eq!(color.matrix_step(VideoPixelFormat::Gray10), MatrixStep::Affine);
            let got = cpu::ycbcr_to_rgb(&color, VideoPixelFormat::Gray10, [255.0 / 65535.0, 0.0, 0.0]);
            // (YCgCo-R's luma: RGB's code at 8 bits; the others' 255 of 1023)
            let want = if matrix == YCbCrMatrix::YCgCoRe { 1.0 } else { 255.0 / 1023.0 };
            assert!(close(got, [want; 3]), "{matrix:?}: {got:?}");
        }
    }

    #[test]
    fn a_frame_gives_its_buffer_back_when_dropped() {
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = released.clone();
        let frame = Arc::new(GpuVideoFrame::new(
            2,
            2,
            VideoPixelFormat::Rgba8,
            VideoColor::BT709,
            VideoBuffer::Web { source: 1 },
            Some(Box::new(move || r.store(true, std::sync::atomic::Ordering::SeqCst))),
        ));
        let held = frame.clone();
        drop(frame);
        assert!(!released.load(std::sync::atomic::Ordering::SeqCst));
        drop(held);
        assert!(released.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn planes_must_hold_their_rows() {
        let f = |len: usize| {
            GpuVideoFrame::from_planes(
                4,
                2,
                VideoPixelFormat::Nv12,
                VideoColor::BT709,
                vec![0; len],
                vec![PlaneLayout { offset: 0, stride: 4 }, PlaneLayout { offset: 8, stride: 4 }],
            )
        };
        assert!(f(12).planes_fit());
        assert!(!f(11).planes_fit());
    }
}
