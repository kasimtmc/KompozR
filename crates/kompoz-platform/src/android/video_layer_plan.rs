//! (stage 18) How a frame KompozR's own decoders decoded goes into a native SurfaceView's layer (the platform side
//! is `video_layer`'s, Android's): what form its buffer takes, who fills it and what the compositor is told of its
//! colours.
//!
//! A frame whose colours Android's data spaces can name (their standards pair primaries with a matrix: BT.709,
//! BT.601's two with BT.601's matrix or the one their primaries give, BT.2020's constant and non-constant
//! luminance, BT.470 M with the FCC's, film with its derived one; the curves BT.709's, sRGB's, gamma 2.2 and 2.8,
//! linear, PQ and HLG; limited or full range) goes as it is: 8-bit 4:2:0 in a YCbCr 4:2:0 buffer, 10-bit 4:2:0 in a
//! P010 one — the compositor (or the display's hardware) converts it, HDR10's metadata beside it. Any other frame
//! (YCgCo, ICtCp, ST 2085, SMPTE 240M's curve, the other primaries, 4:2:2, 4:4:4, 4:4:0, 12 bits, RGB), a frame
//! with a colour transform's or a look's LUT, and an HDR frame whose scenes the compositor would tone map alike is
//! made RGB by KompozR's renderer (its CPU model without a GPU), as it draws video in the window: see [`plan`].
//! The display's HDR and headroom are the window's, as it last read them ([`set_display`]). Plain computations,
//! tested on every host.

use kompoz_graphics::video::{
    ColorPrimaries, ColorRange, ColorTransfer, GpuVideoFrame, HdrMetadata, PlaneLayout, SdrCurve, VideoBuffer,
    VideoColor, VideoPixelFormat, YCbCrMatrix,
};

// Android's data space bits (<android/data_space.h>): a standard, a transfer and a range.
const STANDARD_BT709: i32 = 1 << 16;
const STANDARD_BT601_625: i32 = 2 << 16;
const STANDARD_BT601_625_UNADJUSTED: i32 = 3 << 16;
const STANDARD_BT601_525: i32 = 4 << 16;
const STANDARD_BT601_525_UNADJUSTED: i32 = 5 << 16;
const STANDARD_BT2020: i32 = 6 << 16;
const STANDARD_BT2020_CONSTANT_LUMINANCE: i32 = 7 << 16;
const STANDARD_BT470M: i32 = 8 << 16;
const STANDARD_FILM: i32 = 9 << 16;
const TRANSFER_LINEAR: i32 = 1 << 22;
const TRANSFER_SRGB: i32 = 2 << 22;
const TRANSFER_SMPTE_170M: i32 = 3 << 22;
const TRANSFER_GAMMA2_2: i32 = 4 << 22;
const TRANSFER_GAMMA2_8: i32 = 6 << 22;
const TRANSFER_ST2084: i32 = 7 << 22;
const TRANSFER_HLG: i32 = 8 << 22;
const RANGE_FULL: i32 = 1 << 27;
const RANGE_LIMITED: i32 = 2 << 27;
const RANGE_EXTENDED: i32 = 3 << 27;

/// `ADATASPACE_SRGB`: what an 8-bit RGB buffer made here is.
pub const DATASPACE_SRGB: i32 = STANDARD_BT709 | TRANSFER_SRGB | RANGE_FULL;
/// `ADATASPACE_SCRGB_LINEAR`: what a half-float buffer made here is.
pub const DATASPACE_SCRGB_LINEAR: i32 = STANDARD_BT709 | TRANSFER_LINEAR | RANGE_EXTENDED;

// `AHardwareBuffer_Format`s.
pub const FORMAT_RGBA8: u32 = 1;
pub const FORMAT_RGBA16F: u32 = 0x16;
pub const FORMAT_YUV420: u32 = 0x23;
pub const FORMAT_P010: u32 = 0x36;

// `ANativeWindowTransform`'s bits: flips first, then the quarter turn clockwise.
const FLIP_H: i32 = 1;
const ROT_90: i32 = 4;
const ROT_180: i32 = 3;
const ROT_270: i32 = 7;

/// The form a frame's buffer takes in the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// 8-bit YCbCr 4:2:0 as decoded (`AHARDWAREBUFFER_FORMAT_Y8Cb8Cr8_420`).
    Yuv420,
    /// 10-bit YCbCr 4:2:0 as decoded (`AHARDWAREBUFFER_FORMAT_YCbCr_P010`).
    P010,
    /// Made 8-bit sRGB here (HDR tone mapped to SDR white).
    Rgba8,
    /// Made scRGB half floats here (HDR as it is: 1.0 is 80 cd/m², the compositor tone maps).
    ScRgb,
    /// (Android 14) Made extended-range half floats here (1.0 SDR white), HDR tone mapped to the display's headroom
    /// now; the compositor told the buffer's HDR/SDR ratio and the one wanted
    /// (`ASurfaceTransaction_setExtendedRangeBrightness`).
    Extended,
}

impl Form {
    pub fn hardware_format(self) -> u32 {
        match self {
            Form::Yuv420 => FORMAT_YUV420,
            Form::P010 => FORMAT_P010,
            Form::Rgba8 => FORMAT_RGBA8,
            Form::ScRgb | Form::Extended => FORMAT_RGBA16F,
        }
    }

    /// Whether it is the frame's samples as decoded (copied), not made RGB.
    pub fn is_yuv(self) -> bool {
        matches!(self, Form::Yuv420 | Form::P010)
    }
}

/// Who fills a frame's buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// The samples copied (the YCbCr forms).
    Copy,
    /// KompozR's renderer on the GPU, into the buffer (imported by its Vulkan device).
    Gpu,
    /// The CPU's model of it (`video::cpu`), where there is no GPU to draw with.
    Cpu,
}

/// What the device, its display and the layer offer a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caps {
    /// P010 buffers the CPU writes can be had.
    pub p010: bool,
    /// KompozR's renderer draws into the layer's buffers (a Vulkan device importing hardware buffers).
    pub gpu: bool,
    /// Android's API level.
    pub api: i32,
    /// The display shows HDR (its `HdrCapabilities` name a type).
    pub display_hdr: bool,
    /// How many times SDR white the display shows now (`Display.getHdrSdrRatio`, Android 14; 1 where none is said).
    pub headroom: f32,
}

impl Default for Caps {
    fn default() -> Caps {
        Caps { p010: false, gpu: false, api: 29, display_hdr: false, headroom: 1.0 }
    }
}

/// SDR white, cd/m² (BT.2408's: what KompozR takes it as everywhere).
pub const SDR_WHITE: f32 = 203.0;

/// What a frame becomes in the layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub form: Form,
    pub fill: Fill,
    /// The buffer's `ADataSpace`.
    pub dataspace: i32,
    /// The buffer's size (the coded frame's, even, for the YCbCr forms; the display size for the RGB ones).
    pub size: (u32, u32),
    /// The part of the buffer shown: x, y, width, height.
    pub source: (i32, i32, i32, i32),
    /// The `ANativeWindowTransform` it is shown with (the RGB forms are made turned).
    pub transform: i32,
    /// HDR10's metadata told to the compositor with it (per frame: a scene's HDR10+ or Dolby Vision peak as its
    /// MaxCLL, its average as MaxFALL, where the compositor maps the frame itself).
    pub hdr: Option<HdrMetadata>,
    /// The brightest an RGB form keeps, cd/m² (what HDR is tone mapped to: SDR white for `Rgba8`).
    pub peak_nits: f32,
    /// (`Extended`) The buffer's HDR/SDR ratio and the one wanted (the content's peak over SDR white).
    pub extended: Option<(f32, f32)>,
    /// (Android 15, HDR as decoded) The headroom the content wants (`ASurfaceTransaction_setDesiredHdrHeadroom`).
    pub desired_headroom: Option<f32>,
}

/// (The display's HDR as the window last read it: whether it shows HDR, and its HDR/SDR ratio's bits.)
static DISPLAY_HDR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DISPLAY_HEADROOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

/// What the window's display shows, as it was read last (`Display.getHdrCapabilities`, `getHdrSdrRatio` — read again
/// as the ratio changes): the layers' frames follow it.
pub fn set_display(hdr: bool, headroom: f32) {
    use std::sync::atomic::Ordering;
    DISPLAY_HDR.store(hdr, Ordering::Relaxed);
    DISPLAY_HEADROOM.store(headroom.max(1.0).to_bits(), Ordering::Relaxed);
}

/// The display's HDR and headroom as [`set_display`] said last (SDR, 1, before).
pub fn display() -> (bool, f32) {
    use std::sync::atomic::Ordering;
    (DISPLAY_HDR.load(Ordering::Relaxed), f32::from_bits(DISPLAY_HEADROOM.load(Ordering::Relaxed)))
}

/// The data space naming `color` (a YCbCr frame's: its matrix too), if Android has one.
pub fn dataspace(color: &VideoColor) -> Option<i32> {
    use ColorPrimaries as P;
    use YCbCrMatrix as M;
    let standard = match (color.primaries, color.matrix) {
        (P::Bt709, M::Bt709) => STANDARD_BT709,
        (P::Bt601_625, M::Bt601) => STANDARD_BT601_625,
        // (the UNADJUSTED standards: their matrix the one their primaries give — SMPTE 240M's for SMPTE C's)
        (P::Bt601_625, M::ChromaticityDerived) => STANDARD_BT601_625_UNADJUSTED,
        (P::Bt601_525, M::Bt601) => STANDARD_BT601_525,
        (P::Bt601_525, M::ChromaticityDerived | M::Smpte240) => STANDARD_BT601_525_UNADJUSTED,
        (P::Bt2020, M::Bt2020) => STANDARD_BT2020,
        (P::Bt2020, M::Bt2020Constant) => STANDARD_BT2020_CONSTANT_LUMINANCE,
        (P::Bt470M, M::Fcc) => STANDARD_BT470M,
        (P::Film, M::ChromaticityDerived) => STANDARD_FILM,
        _ => return None,
    };
    let transfer = match color.transfer {
        // (BT.709's curve is SMPTE 170M's; BT.1361's and xvYCC's are BT.709's within 0..1, all a YCbCr buffer has)
        ColorTransfer::Sdr | ColorTransfer::Curve(SdrCurve::Bt1361 | SdrCurve::Xvycc) => TRANSFER_SMPTE_170M,
        ColorTransfer::Curve(SdrCurve::Srgb) => TRANSFER_SRGB,
        ColorTransfer::Curve(SdrCurve::Gamma22) => TRANSFER_GAMMA2_2,
        ColorTransfer::Curve(SdrCurve::Gamma28) => TRANSFER_GAMMA2_8,
        ColorTransfer::Linear => TRANSFER_LINEAR,
        ColorTransfer::Pq => TRANSFER_ST2084,
        ColorTransfer::Hlg => TRANSFER_HLG,
        _ => return None,
    };
    let range = if color.range == ColorRange::Full { RANGE_FULL } else { RANGE_LIMITED };
    Some(standard | transfer | range)
}

/// The transform showing a frame turned by `quarter_turns` (clockwise), mirrored first if `mirrored`.
pub fn transform(quarter_turns: i32, mirrored: bool) -> i32 {
    let turn = match quarter_turns.rem_euclid(4) {
        1 => ROT_90,
        2 => ROT_180,
        3 => ROT_270,
        _ => 0,
    };
    if mirrored { (turn & ROT_90) | ((turn & ROT_180) ^ FLIP_H) } else { turn }
}

/// What `frame` becomes given `caps`; none for a frame not in memory (a hardware buffer: not a frame of KompozR's
/// decoders).
///
/// A frame whose colours a data space names, 8-bit 4:2:0 (or 10-bit with P010 buffers) and without a colour
/// transform's LUT, goes as decoded unless the compositor would lose something of it: an HDR frame's per-scene
/// peak (HDR10+, Dolby Vision's level 1). Then, and for every other frame, KompozR makes it RGB — on the GPU when
/// it can, as its renderer draws video in the window:
/// - SDR display: HDR tone mapped to SDR white, each scene to its own peak (`Rgba8`); HDR without dynamic
///   metadata goes as decoded (the compositor's tone mapping with its static metadata).
/// - HDR display, Android 14 and the GPU: tone mapped to the display's headroom now, each scene from its own peak,
///   extended range (`Extended`), the compositor asked for the content's headroom (the next frames follow what it
///   gives).
/// - HDR display, before Android 14: as decoded where it can be, each frame's scene peak told as its MaxCLL
///   (the only per-frame way to the compositor there); otherwise scRGB, the light as it is (`ScRgb`).
pub fn plan(frame: &GpuVideoFrame, caps: &Caps) -> Option<Plan> {
    if !matches!(frame.buffer, VideoBuffer::Planes { .. }) || !frame.planes_fit() {
        return None;
    }
    use VideoPixelFormat as F;
    let direct = if frame.lut().is_some() { None } else { dataspace(&frame.color) };
    let yuv = match (frame.format, direct) {
        (F::I420 | F::Nv12 | F::Gray8, Some(_)) => Some(Form::Yuv420),
        (F::I010 | F::P010 | F::Gray10, Some(_)) if caps.p010 => Some(Form::P010),
        _ => None,
    };
    let hdr = matches!(frame.color.transfer, ColorTransfer::Pq | ColorTransfer::Hlg | ColorTransfer::Linear);
    let dynamic = frame.dynamic_hdr.filter(|d| d.scene_peak_nits > 0.0);
    let content = frame.content_peak(1000.0).max(SDR_WHITE);
    let rgb = if caps.gpu { Fill::Gpu } else { Fill::Cpu };
    let (form, fill) = match yuv {
        _ if !hdr => yuv.map_or((Form::Rgba8, rgb), |f| (f, Fill::Copy)),
        Some(f) if !caps.display_hdr && dynamic.is_none() => (f, Fill::Copy),
        _ if !caps.display_hdr => (Form::Rgba8, rgb),
        _ if caps.api >= 34 && caps.gpu && (dynamic.is_some() || yuv.is_none()) => (Form::Extended, Fill::Gpu),
        Some(f) => (f, Fill::Copy),
        None => (Form::ScRgb, rgb),
    };
    // (the static metadata, a scene's peak and average in it where the frame has them)
    let told = frame.color.hdr.map(|h| match dynamic {
        Some(d) => HdrMetadata {
            max_content_light_level: d.scene_peak_nits,
            max_frame_average_light_level: if d.scene_average_nits > 0.0 {
                d.scene_average_nits
            } else {
                h.max_frame_average_light_level
            },
            ..h
        },
        None => h,
    });
    let (w, h) = frame.display_size;
    let rgb_plan = |dataspace, peak_nits| Plan {
        form,
        fill,
        dataspace,
        size: (w.max(1) as u32, h.max(1) as u32),
        source: (0, 0, w.max(1), h.max(1)),
        transform: 0,
        hdr: None,
        peak_nits,
        extended: None,
        desired_headroom: None,
    };
    Some(match form {
        Form::Yuv420 | Form::P010 => {
            let (x, y, w, h) = frame.visible;
            Plan {
                form,
                fill,
                dataspace: direct.expect("a data space"),
                size: ((frame.width.max(2) as u32 + 1) & !1, (frame.height.max(2) as u32 + 1) & !1),
                source: (x, y, w, h),
                transform: transform(frame.quarter_turns, frame.mirrored),
                hdr: if hdr { told } else { None },
                peak_nits: content,
                extended: None,
                desired_headroom: (hdr && caps.api >= 35).then_some(content / SDR_WHITE),
            }
        }
        Form::Rgba8 => rgb_plan(DATASPACE_SRGB, SDR_WHITE),
        Form::ScRgb => Plan { hdr: told, ..rgb_plan(DATASPACE_SCRGB_LINEAR, content) },
        Form::Extended => {
            let peak = SDR_WHITE * caps.headroom.max(1.0);
            let current = content.min(peak) / SDR_WHITE;
            Plan { extended: Some((current, content / SDR_WHITE)), ..rgb_plan(DATASPACE_SCRGB_LINEAR, peak) }
        }
    })
}

/// Where a plane of a locked YCbCr buffer is (`AHardwareBuffer_Planes`), as an offset into the bytes it spans.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub offset: usize,
    pub pixel_stride: usize,
    pub row_stride: usize,
}

/// `frame`'s samples written into a locked 4:2:0 buffer `out` (Y, Cb, Cr at `targets`; 8-bit samples, or P010's —
/// 10 bits at the top of 16 — when `p010`); a grey frame's chroma neutral. Nothing written past a plane's rows.
pub fn write_420(frame: &GpuVideoFrame, out: &mut [u8], targets: [Target; 3], p010: bool, size: (u32, u32)) {
    let VideoBuffer::Planes { data, planes } = &frame.buffer else { return };
    let data: &[u8] = (**data).as_ref();
    let format = frame.format;
    let (w, h) = (frame.width.max(0) as usize, frame.height.max(0) as usize);
    let (bw, bh) = (size.0 as usize, size.1 as usize);
    // A sample of plane `p` at (x, y) (its own coordinates): 10 bits for the 10-bit formats, 8 for the others.
    let layout = |p: usize| planes.get(p).copied().unwrap_or(PlaneLayout { offset: 0, stride: 0 });
    let read = |p: usize, x: usize, y: usize, k: usize| -> u16 {
        let l = layout(p);
        // (the semi-planar formats' chroma: Cb and Cr side by side)
        let (n, k) =
            if p == 1 && matches!(format, VideoPixelFormat::Nv12 | VideoPixelFormat::P010) { (2, k) } else { (1, 0) };
        match format {
            VideoPixelFormat::I420 | VideoPixelFormat::Gray8 | VideoPixelFormat::Nv12 => {
                data[l.offset + y * l.stride + n * x + k] as u16
            }
            VideoPixelFormat::I010 | VideoPixelFormat::Gray10 => {
                let i = l.offset + y * l.stride + 2 * x;
                u16::from_le_bytes([data[i], data[i + 1]]) & 0x3ff
            }
            VideoPixelFormat::P010 => {
                let i = l.offset + y * l.stride + 2 * (n * x + k);
                u16::from_le_bytes([data[i], data[i + 1]]) >> 6
            }
            _ => 0,
        }
    };
    let ten = matches!(format, VideoPixelFormat::I010 | VideoPixelFormat::Gray10 | VideoPixelFormat::P010);
    // (an 8-bit sample into P010's 10 bits, a 10-bit one into 8: P010 needs no narrowing, never asked)
    let write = |out: &mut [u8], t: Target, x: usize, y: usize, v: u16| {
        let i = t.offset + y * t.row_stride + x * t.pixel_stride;
        if p010 {
            let v = if ten { v } else { v << 2 };
            if let Some(b) = out.get_mut(i..i + 2) {
                b.copy_from_slice(&(v << 6).to_le_bytes());
            }
        } else if let Some(b) = out.get_mut(i) {
            *b = if ten { (v >> 2) as u8 } else { v as u8 };
        }
    };
    let grey = format.is_monochrome();
    let neutral = if ten { 512 } else { 128 };
    for y in 0..bh {
        for x in 0..bw {
            write(out, targets[0], x, y, read(0, x.min(w - 1), y.min(h - 1), 0));
        }
    }
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    for y in 0..bh / 2 {
        for x in 0..bw / 2 {
            let (sx, sy) = (x.min(cw - 1), y.min(ch - 1));
            let (cb, cr) = match format {
                _ if grey => (neutral, neutral),
                VideoPixelFormat::Nv12 | VideoPixelFormat::P010 => (read(1, sx, sy, 0), read(1, sx, sy, 1)),
                _ => (read(1, sx, sy, 0), read(2, sx, sy, 0)),
            };
            write(out, targets[1], x, y, cb);
            write(out, targets[2], x, y, cr);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(format: VideoPixelFormat, color: VideoColor, data: Vec<u8>, planes: Vec<PlaneLayout>) -> GpuVideoFrame {
        GpuVideoFrame::from_planes(4, 2, format, color, data, planes)
    }

    #[test]
    fn colours_android_names_go_as_they_are() {
        let bt709 = VideoColor::BT709;
        assert_eq!(dataspace(&bt709), Some(STANDARD_BT709 | TRANSFER_SMPTE_170M | RANGE_LIMITED));
        let hdr10 = VideoColor {
            primaries: ColorPrimaries::Bt2020,
            matrix: YCbCrMatrix::Bt2020,
            transfer: ColorTransfer::Pq,
            ..bt709
        };
        // (ADATASPACE_BT2020_ITU_PQ)
        assert_eq!(dataspace(&hdr10), Some(298188800));
        let hlg_full = VideoColor { transfer: ColorTransfer::Hlg, range: ColorRange::Full, ..hdr10 };
        // (ADATASPACE_BT2020_HLG)
        assert_eq!(dataspace(&hlg_full), Some(168165376));
        let srgb_full = VideoColor { transfer: ColorTransfer::Curve(SdrCurve::Srgb), range: ColorRange::Full, ..bt709 };
        assert_eq!(dataspace(&srgb_full), Some(DATASPACE_SRGB));
        // (BT.601 625's: ADATASPACE_BT601_625)
        let pal = VideoColor { primaries: ColorPrimaries::Bt601_625, matrix: YCbCrMatrix::Bt601, ..bt709 };
        assert_eq!(dataspace(&pal), Some(281149440));
        let film = VideoColor { primaries: ColorPrimaries::Film, matrix: YCbCrMatrix::ChromaticityDerived, ..bt709 };
        assert_eq!(dataspace(&film), Some(STANDARD_FILM | TRANSFER_SMPTE_170M | RANGE_LIMITED));
        // Colours Android has no name for.
        for c in [
            VideoColor { matrix: YCbCrMatrix::YCgCo, ..bt709 },
            VideoColor { matrix: YCbCrMatrix::ICtCp, ..hdr10 },
            VideoColor { matrix: YCbCrMatrix::St2085, ..hdr10 },
            VideoColor { matrix: YCbCrMatrix::Bt601, ..bt709 },
            VideoColor { transfer: ColorTransfer::Curve(SdrCurve::Smpte240), ..bt709 },
            VideoColor { primaries: ColorPrimaries::Film, ..bt709 },
        ] {
            assert_eq!(dataspace(&c), None, "{c:?}");
        }
    }

    #[test]
    fn turns_and_mirrors_are_the_window_s_transforms() {
        assert_eq!([0, 1, 2, 3].map(|t| transform(t, false)), [0, 4, 3, 7]);
        // (mirrored left to right, then turned)
        assert_eq!([0, 1, 2, 3].map(|t| transform(t, true)), [1, 5, 2, 6]);
    }

    #[test]
    fn each_frame_gets_its_form() {
        let color = VideoColor::BT709;
        let i420 = frame(
            VideoPixelFormat::I420,
            color,
            vec![0; 12],
            vec![
                PlaneLayout { offset: 0, stride: 4 },
                PlaneLayout { offset: 8, stride: 2 },
                PlaneLayout { offset: 10, stride: 2 },
            ],
        );
        let p010 = Caps { p010: true, ..Caps::default() };
        let p = plan(&i420, &p010).unwrap();
        assert_eq!((p.form, p.size, p.source, p.transform), (Form::Yuv420, (4, 2), (0, 0, 4, 2), 0));
        let hdr10 = VideoColor {
            primaries: ColorPrimaries::Bt2020,
            matrix: YCbCrMatrix::Bt2020,
            transfer: ColorTransfer::Pq,
            hdr: Some(HdrMetadata { max_content_light_level: 1000.0, ..HdrMetadata::default() }),
            ..color
        };
        let i010 = frame(
            VideoPixelFormat::I010,
            hdr10,
            vec![0; 24],
            vec![
                PlaneLayout { offset: 0, stride: 8 },
                PlaneLayout { offset: 16, stride: 4 },
                PlaneLayout { offset: 20, stride: 4 },
            ],
        );
        let p = plan(&i010, &p010).unwrap();
        assert_eq!((p.form, p.dataspace), (Form::P010, 298188800));
        assert_eq!(p.hdr.map(|h| h.max_content_light_level), Some(1000.0));
        // (no P010 buffers: made RGB, HDR as it is)
        assert_eq!(plan(&i010, &Caps::default()).unwrap().form, Form::Rgba8);
        assert_eq!(plan(&i010, &Caps { display_hdr: true, ..Caps::default() }).unwrap().form, Form::ScRgb);
        // ICtCp and YCgCo: made RGB here.
        let ictcp = frame(
            VideoPixelFormat::I010,
            VideoColor { matrix: YCbCrMatrix::ICtCp, ..hdr10 },
            vec![0; 24],
            vec![
                PlaneLayout { offset: 0, stride: 8 },
                PlaneLayout { offset: 16, stride: 4 },
                PlaneLayout { offset: 20, stride: 4 },
            ],
        );
        let p = plan(&ictcp, &Caps { display_hdr: true, ..p010 }).unwrap();
        assert_eq!((p.form, p.dataspace, p.size), (Form::ScRgb, DATASPACE_SCRGB_LINEAR, (4, 2)));
        assert_eq!(plan(&ictcp, &p010).unwrap().form, Form::Rgba8, "tone mapped for an SDR display");
        let ycgco = frame(
            VideoPixelFormat::I420,
            VideoColor { matrix: YCbCrMatrix::YCgCo, ..color },
            vec![0; 12],
            vec![
                PlaneLayout { offset: 0, stride: 4 },
                PlaneLayout { offset: 8, stride: 2 },
                PlaneLayout { offset: 10, stride: 2 },
            ],
        );
        let p = plan(&ycgco, &p010).unwrap();
        assert_eq!((p.form, p.dataspace, p.hdr), (Form::Rgba8, DATASPACE_SRGB, None));
    }

    /// Dynamic HDR and colour transforms choose who makes the frame: the compositor (as decoded, the scene's peak
    /// told as MaxCLL before Android 14) or KompozR's renderer (each scene tone mapped to its own peak: for SDR, or
    /// to the display's headroom in extended range on Android 14).
    #[test]
    fn dynamic_hdr_and_transforms_choose_who_makes_the_frame() {
        use kompoz_graphics::video::{ColorTransform, DynamicHdr, Lut3d, LutStage};
        let hdr10 = VideoColor {
            primaries: ColorPrimaries::Bt2020,
            matrix: YCbCrMatrix::Bt2020,
            transfer: ColorTransfer::Pq,
            hdr: Some(HdrMetadata { max_content_light_level: 1000.0, ..HdrMetadata::default() }),
            ..VideoColor::BT709
        };
        let planes = vec![
            PlaneLayout { offset: 0, stride: 8 },
            PlaneLayout { offset: 16, stride: 4 },
            PlaneLayout { offset: 20, stride: 4 },
        ];
        let mut scene = frame(VideoPixelFormat::I010, hdr10, vec![0; 24], planes.clone());
        scene.dynamic_hdr =
            Some(DynamicHdr { scene_peak_nits: 400.0, scene_average_nits: 80.0, ..DynamicHdr::default() });
        let film = frame(VideoPixelFormat::I010, hdr10, vec![0; 24], planes);
        let sdr = Caps { p010: true, gpu: true, api: 33, ..Caps::default() };
        let p = plan(&scene, &sdr).unwrap();
        assert_eq!((p.form, p.fill, p.peak_nits), (Form::Rgba8, Fill::Gpu, SDR_WHITE), "scene tone mapped here");
        assert_eq!(plan(&film, &sdr).unwrap().form, Form::P010, "static HDR10: the compositor's");
        let hdr13 = Caps { display_hdr: true, headroom: 2.0, ..sdr };
        let p = plan(&scene, &hdr13).unwrap();
        assert_eq!(p.form, Form::P010);
        let told = p.hdr.unwrap();
        assert_eq!((told.max_content_light_level, told.max_frame_average_light_level), (400.0, 80.0));
        let hdr14 = Caps { api: 34, ..hdr13 };
        let p = plan(&scene, &hdr14).unwrap();
        assert_eq!((p.form, p.fill, p.dataspace), (Form::Extended, Fill::Gpu, DATASPACE_SCRGB_LINEAR));
        assert_eq!((p.peak_nits, p.extended), (406.0, Some((400.0 / 203.0, 400.0 / 203.0))));
        assert_eq!(plan(&scene, &Caps { gpu: false, ..hdr14 }).unwrap().form, Form::P010, "no GPU: as decoded");
        let p = plan(&film, &Caps { api: 35, ..hdr14 }).unwrap();
        assert_eq!((p.form, p.desired_headroom), (Form::P010, Some(1000.0 / 203.0)));
        // A colour transform's LUT: the renderer's, whatever the colours.
        let i420 = frame(
            VideoPixelFormat::I420,
            VideoColor::BT709,
            vec![0; 12],
            vec![
                PlaneLayout { offset: 0, stride: 4 },
                PlaneLayout { offset: 8, stride: 2 },
                PlaneLayout { offset: 10, stride: 2 },
            ],
        );
        assert_eq!(plan(&i420, &sdr).unwrap().form, Form::Yuv420);
        let lut = ColorTransform::Lut { lut: std::sync::Arc::new(Lut3d::from_fn(2, |c| c)), stage: LutStage::Display };
        i420.set_lut(lut.resolve(ColorTransfer::Sdr).map(std::sync::Arc::new));
        let p = plan(&i420, &sdr).unwrap();
        assert_eq!((p.form, p.fill), (Form::Rgba8, Fill::Gpu));
        assert_eq!(plan(&i420, &Caps { gpu: false, ..sdr }).unwrap().fill, Fill::Cpu);
    }

    /// The samples land where the locked buffer's planes are: an NV12-like layout (Cb and Cr interleaved) and a
    /// P010 one, from I420, NV12, I010 and grey frames.
    #[test]
    fn samples_go_into_the_buffer_s_planes() {
        let color = VideoColor::BT709;
        // 4 x 2: Y 10..17, Cb 50 51, Cr 60 61.
        let i420 = frame(
            VideoPixelFormat::I420,
            color,
            vec![10, 11, 12, 13, 14, 15, 16, 17, 50, 51, 60, 61],
            vec![
                PlaneLayout { offset: 0, stride: 4 },
                PlaneLayout { offset: 8, stride: 2 },
                PlaneLayout { offset: 10, stride: 2 },
            ],
        );
        // (a semi-planar buffer, rows 6 bytes apart: Y at 0, Cb at 12, Cr at 13, chroma two bytes apart)
        let nv = [
            Target { offset: 0, pixel_stride: 1, row_stride: 6 },
            Target { offset: 12, pixel_stride: 2, row_stride: 6 },
            Target { offset: 13, pixel_stride: 2, row_stride: 6 },
        ];
        let mut out = vec![0u8; 18];
        write_420(&i420, &mut out, nv, false, (4, 2));
        assert_eq!(&out[..4], &[10, 11, 12, 13]);
        assert_eq!(&out[6..10], &[14, 15, 16, 17]);
        assert_eq!(&out[12..16], &[50, 60, 51, 61]);
        let nv12 = frame(
            VideoPixelFormat::Nv12,
            color,
            vec![10, 11, 12, 13, 14, 15, 16, 17, 50, 60, 51, 61],
            vec![PlaneLayout { offset: 0, stride: 4 }, PlaneLayout { offset: 8, stride: 4 }],
        );
        let mut again = vec![0u8; 18];
        write_420(&nv12, &mut again, nv, false, (4, 2));
        assert_eq!(again, out);
        // I010 into P010: Y 100, 1000; Cb 512, Cr 64.
        let mut data = Vec::new();
        for v in [100u16, 1000, 100, 1000, 100, 1000, 100, 1000, 512, 512, 64, 64] {
            data.extend(v.to_le_bytes());
        }
        let i010 = frame(
            VideoPixelFormat::I010,
            color,
            data,
            vec![
                PlaneLayout { offset: 0, stride: 8 },
                PlaneLayout { offset: 16, stride: 4 },
                PlaneLayout { offset: 20, stride: 4 },
            ],
        );
        let p010 = [
            Target { offset: 0, pixel_stride: 2, row_stride: 8 },
            Target { offset: 16, pixel_stride: 4, row_stride: 8 },
            Target { offset: 18, pixel_stride: 4, row_stride: 8 },
        ];
        let mut out = vec![0u8; 24];
        write_420(&i010, &mut out, p010, true, (4, 2));
        let word = |i: usize| u16::from_le_bytes([out[i], out[i + 1]]);
        assert_eq!([word(0), word(2), word(8)], [100 << 6, 1000 << 6, 100 << 6]);
        assert_eq!([word(16), word(18), word(20), word(22)], [512 << 6, 64 << 6, 512 << 6, 64 << 6]);
        // Grey: neutral chroma.
        let grey = frame(VideoPixelFormat::Gray8, color, vec![7; 8], vec![PlaneLayout { offset: 0, stride: 4 }]);
        let mut out = vec![0u8; 18];
        write_420(&grey, &mut out, nv, false, (4, 2));
        assert_eq!(&out[12..16], &[128, 128, 128, 128]);
        assert_eq!(out[5], 0, "nothing past a row");
    }
}
