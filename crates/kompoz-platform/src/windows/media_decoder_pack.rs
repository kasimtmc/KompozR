//! (stage 18) What KompozR's own video decoder transform ([`super::media_decoder`]) hands Media Foundation, worked out
//! without Media Foundation (plain Rust, so that it is tested on every host): which uncompressed format a decoded
//! frame goes out as, its frames' planes packed into that format, its colours as Media Foundation's attributes name
//! them, and which codecs the transform is registered for.
//!
//! A decoded frame is planar Y'CbCr (or G, B, R planes) at 8, 10 or 12 bits; Media Foundation's video processor (the
//! media engine's frame server converts with it) takes semi-planar and packed formats. Each layout goes out as the
//! format that keeps all of it, with a 4:2:0 one offered after it for a pipeline that takes nothing else:
//!
//! | decoded | first | second (chroma averaged to 4:2:0) |
//! |---|---|---|
//! | 4:2:0 8 / 10 / 12 bit | NV12 / P010 / P016 | — |
//! | 4:2:2 8 / 10 / 12 bit | YUY2 / Y210 / Y216 | NV12 / P010 / P016 |
//! | 4:4:4 8 / 10 / 12 bit | AYUV / Y416 / Y416 | NV12 / P010 / P016 |
//! | 4:4:0 (any depth) | AYUV / Y416 (chroma rows repeated) | NV12 / P010 / P016 |
//! | luma alone | NV12 / P010 / P016 (neutral chroma) | — |
//! | G, B, R planes 8 / 10 / 12 bit | RGB32 / A2R10G10B10 / A2R10G10B10 | — |
//!
//! Losses: 12-bit RGB keeps 10 bits; the 4:2:0 fallback halves the chroma's resolution. 10-bit samples go out in
//! the high bits of 16 (P010, Y210: exact), 12-bit ones as 16-bit values (P016, Y216, Y416: exact, the low bits zero).
//! Limited-range RGB (rare: AV1's identity matrix is nearly always full range) is expanded to full range, the only
//! range Media Foundation's RGB formats have.
//!
//! Sizes: a 4:2:0 format's width and height are even, a 4:2:2's width is: an odd visible size is padded by its last
//! column and row, the visible size given as the type's minimum display aperture.

use kompoz_media_engine::software_video::{StreamLayout, VideoCodec};
use kompoz_media_engine::{
    ColorPrimaries, ColorRange, ColorTransfer, ExtensionRendererMode, SdrCurve, VideoColor, VideoPixelFormat,
    YCbCrMatrix,
};

/// An uncompressed format the transform gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OutFormat {
    Nv12,
    P010,
    P016,
    Yuy2,
    Y210,
    Y216,
    Ayuv,
    Y416,
    Rgb32,
    A2r10g10b10,
}

impl OutFormat {
    /// Whether its height must be even (its chroma covers rows two by two).
    fn even_height(self) -> bool {
        matches!(self, OutFormat::Nv12 | OutFormat::P010 | OutFormat::P016)
    }

    /// Whether its width must be even.
    fn even_width(self) -> bool {
        matches!(
            self,
            OutFormat::Nv12 | OutFormat::P010 | OutFormat::P016 | OutFormat::Yuy2 | OutFormat::Y210 | OutFormat::Y216
        )
    }

    /// The size of a frame of it that holds a `w` × `h` picture.
    pub(crate) fn frame_size(self, w: u32, h: u32) -> (u32, u32) {
        let up = |v: u32, even: bool| if even { (v + 1) & !1 } else { v };
        (up(w.max(1), self.even_width()), up(h.max(1), self.even_height()))
    }

    /// Bytes from one row to the next (of luma for the semi-planar ones), for a frame `w` wide (its frame size's).
    pub(crate) fn stride(self, w: u32) -> u32 {
        match self {
            OutFormat::Nv12 => w,
            OutFormat::P010 | OutFormat::P016 | OutFormat::Yuy2 => w * 2,
            OutFormat::Y210 | OutFormat::Y216 | OutFormat::Ayuv | OutFormat::Rgb32 | OutFormat::A2r10g10b10 => w * 4,
            OutFormat::Y416 => w * 8,
        }
    }

    /// The bytes of a `w` × `h` frame of it (its frame size's).
    pub(crate) fn image_bytes(self, w: u32, h: u32) -> usize {
        let plane = self.stride(w) as usize * h as usize;
        match self {
            OutFormat::Nv12 | OutFormat::P010 | OutFormat::P016 => plane + plane / 2,
            _ => plane,
        }
    }

    /// Whether its values are RGB.
    pub(crate) fn is_rgb(self) -> bool {
        matches!(self, OutFormat::Rgb32 | OutFormat::A2r10g10b10)
    }
}

/// The 4:2:0 format of a bit depth.
fn semi_planar(bits: u32) -> OutFormat {
    match bits {
        8 => OutFormat::Nv12,
        10 => OutFormat::P010,
        _ => OutFormat::P016,
    }
}

/// The formats a decoded frame of `format` (its matrix the identity: `rgb`) goes out as, the first preferred.
pub(crate) fn out_formats(format: VideoPixelFormat, rgb: bool) -> Vec<OutFormat> {
    let bits = format.code_scale().0;
    if rgb && !format.is_monochrome() {
        return vec![if bits == 8 { OutFormat::Rgb32 } else { OutFormat::A2r10g10b10 }];
    }
    let fallback = semi_planar(bits);
    let first = match format.chroma_shift() {
        _ if format.is_monochrome() => fallback,
        (1, 1) => fallback,
        (1, 0) => match bits {
            8 => OutFormat::Yuy2,
            10 => OutFormat::Y210,
            _ => OutFormat::Y216,
        },
        _ => {
            if bits == 8 {
                OutFormat::Ayuv
            } else {
                OutFormat::Y416
            }
        }
    };
    if first == fallback { vec![first] } else { vec![first, fallback] }
}

/// A decoded frame's planes as the packer reads them.
pub(crate) struct Planes<'a> {
    pub data: &'a [u8],
    /// Each plane's offset and stride in bytes (luma, Cb, Cr; G, B, R).
    pub planes: [(usize, usize); 3],
    pub format: VideoPixelFormat,
    /// The part shown: x, y, width, height of the coded picture.
    pub visible: (u32, u32, u32, u32),
    /// Limited-range codes (only RGB is expanded).
    pub limited: bool,
}

impl Planes<'_> {
    /// Sample `(x, y)` of plane `p` (in that plane's samples), as a 16-bit value (its bits in the high ones);
    /// neutral for a plane a monochrome frame hasn't, 0 past the data.
    fn sample(&self, p: usize, x: u32, y: u32) -> u32 {
        if self.format.is_monochrome() && p > 0 {
            return 0x8000;
        }
        let (bits, _) = self.format.code_scale();
        let (offset, stride) = self.planes[p];
        let bytes = self.format.sample_bytes();
        let at = offset + y as usize * stride + x as usize * bytes;
        match bytes {
            1 => self.data.get(at).map_or(0, |v| u32::from(*v) << 8),
            _ => self.data.get(at..at + 2).map_or(0, |v| u32::from(u16::from_le_bytes([v[0], v[1]])) << (16 - bits)),
        }
    }

    /// The chroma plane `p`'s sample over luma `(x, y)` of the visible part (clamped to it).
    fn chroma_at(&self, p: usize, x: u32, y: u32) -> u32 {
        let (vx, vy, vw, vh) = self.visible;
        let (lx, ly) = (vx + x.min(vw.saturating_sub(1)), vy + y.min(vh.saturating_sub(1)));
        let (sx, sy) = self.format.chroma_shift();
        self.sample(p, lx >> sx, ly >> sy)
    }

    /// Luma (or plane 0) at `(x, y)` of the visible part, clamped to it.
    fn luma_at(&self, x: u32, y: u32) -> u32 {
        let (vx, vy, vw, vh) = self.visible;
        self.sample(0, vx + x.min(vw.saturating_sub(1)), vy + y.min(vh.saturating_sub(1)))
    }

    /// Chroma plane `p` averaged over the 2 × 2 luma block at `(2cx, 2cy)` (what a 4:2:0 sample covers).
    fn chroma_420(&self, p: usize, cx: u32, cy: u32) -> u32 {
        let (sx, sy) = self.format.chroma_shift();
        if (sx, sy) == (1, 1) || self.format.is_monochrome() {
            return self.chroma_at(p, cx * 2, cy * 2);
        }
        let mut sum = 0;
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            sum += self.chroma_at(p, cx * 2 + dx, cy * 2 + dy);
        }
        (sum + 2) / 4
    }
}

/// `v` (16-bit, high-aligned) as a limited-range code expanded to full range, for RGB.
fn full(v: u32, limited: bool) -> u32 {
    if !limited {
        return v;
    }
    // (16..235 of 255, scaled to 16 bits)
    let (black, white) = (16.0 * 256.0, 235.0 * 256.0);
    (((v as f64 - black) / (white - black) * 65535.0).round().clamp(0.0, 65535.0)) as u32
}

fn put16(out: &mut [u8], at: usize, v: u32) {
    if let Some(b) = out.get_mut(at..at + 2) {
        b.copy_from_slice(&(v.min(0xFFFF) as u16).to_le_bytes());
    }
}

fn put32(out: &mut [u8], at: usize, v: u32) {
    if let Some(b) = out.get_mut(at..at + 4) {
        b.copy_from_slice(&v.to_le_bytes());
    }
}

/// The visible part of `src` packed into `out` as `format` (a frame of `format.frame_size(visible)`, contiguous at
/// `format.stride`); `out` is `format.image_bytes` long.
pub(crate) fn pack(src: &Planes, format: OutFormat, out: &mut [u8]) {
    let (_, _, vw, vh) = src.visible;
    let (w, h) = format.frame_size(vw, vh);
    let stride = format.stride(w) as usize;
    // (high-aligned 16 bits to what each format keeps: 8 bits, 10 in the high bits, 16)
    let keep = |v: u32| -> u32 {
        match format {
            OutFormat::P010 | OutFormat::Y210 => v & 0xFFC0,
            _ => v,
        }
    };
    match format {
        OutFormat::Nv12 | OutFormat::P010 | OutFormat::P016 => {
            let wide = format != OutFormat::Nv12;
            for y in 0..h {
                for x in 0..w {
                    let v = src.luma_at(x, y);
                    let at = y as usize * stride + x as usize * if wide { 2 } else { 1 };
                    if wide {
                        put16(out, at, keep(v))
                    } else if let Some(b) = out.get_mut(at) {
                        *b = (v >> 8) as u8
                    }
                }
            }
            let base = stride * h as usize;
            for cy in 0..h / 2 {
                for cx in 0..w / 2 {
                    let (u, v) = (src.chroma_420(1, cx, cy), src.chroma_420(2, cx, cy));
                    let at = base + cy as usize * stride + cx as usize * if wide { 4 } else { 2 };
                    if wide {
                        put16(out, at, keep(u));
                        put16(out, at + 2, keep(v));
                    } else if let Some(b) = out.get_mut(at..at + 2) {
                        b.copy_from_slice(&[(u >> 8) as u8, (v >> 8) as u8]);
                    }
                }
            }
        }
        OutFormat::Yuy2 | OutFormat::Y210 | OutFormat::Y216 => {
            let wide = format != OutFormat::Yuy2;
            for y in 0..h {
                for pair in 0..w / 2 {
                    let x = pair * 2;
                    // (a 4:2:2 source's chroma sample at x; another's averaged across the pair)
                    let chroma = |p: usize| {
                        if src.format.chroma_shift().0 == 1 {
                            src.chroma_at(p, x, y)
                        } else {
                            (src.chroma_at(p, x, y) + src.chroma_at(p, x + 1, y)).div_ceil(2)
                        }
                    };
                    let values = [src.luma_at(x, y), chroma(1), src.luma_at(x + 1, y), chroma(2)];
                    let at = y as usize * stride + pair as usize * if wide { 8 } else { 4 };
                    for (i, v) in values.into_iter().enumerate() {
                        if wide {
                            put16(out, at + i * 2, keep(v));
                        } else if let Some(b) = out.get_mut(at + i) {
                            *b = (v >> 8) as u8;
                        }
                    }
                }
            }
        }
        OutFormat::Ayuv | OutFormat::Y416 => {
            for y in 0..h {
                for x in 0..w {
                    let (l, u, v) = (src.luma_at(x, y), src.chroma_at(1, x, y), src.chroma_at(2, x, y));
                    let at = y as usize * stride + x as usize * if format == OutFormat::Ayuv { 4 } else { 8 };
                    if format == OutFormat::Ayuv {
                        // (memory order V, U, Y, A)
                        if let Some(b) = out.get_mut(at..at + 4) {
                            b.copy_from_slice(&[(v >> 8) as u8, (u >> 8) as u8, (l >> 8) as u8, 255]);
                        }
                    } else {
                        // (16-bit U, Y, V, A)
                        for (i, value) in [u, l, v, 0xFFFF].into_iter().enumerate() {
                            put16(out, at + i * 2, value);
                        }
                    }
                }
            }
        }
        OutFormat::Rgb32 | OutFormat::A2r10g10b10 => {
            for y in 0..h {
                for x in 0..w {
                    // (planes G, B, R)
                    let (g, b, r) = (src.luma_at(x, y), src.chroma_at(1, x, y), src.chroma_at(2, x, y));
                    let [g, b, r] = [g, b, r].map(|c| full(c, src.limited));
                    let at = y as usize * stride + x as usize * 4;
                    if format == OutFormat::Rgb32 {
                        if let Some(o) = out.get_mut(at..at + 4) {
                            o.copy_from_slice(&[(b >> 8) as u8, (g >> 8) as u8, (r >> 8) as u8, 255]);
                        }
                    } else {
                        // (Media Foundation's A2R10G10B10 is Direct3D's A2B10G10R10: red in the low bits)
                        put32(out, at, (r >> 6) | ((g >> 6) << 10) | ((b >> 6) << 20) | (3 << 30));
                    }
                }
            }
        }
    }
}

/// A frame's colours as Media Foundation's media type attributes say them (the enums' values).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MfColor {
    /// MF_MT_VIDEO_PRIMARIES (MFVideoPrimaries).
    pub primaries: u32,
    /// MF_MT_TRANSFER_FUNCTION (MFVideoTransferFunction).
    pub transfer: u32,
    /// MF_MT_YUV_MATRIX (MFVideoTransferMatrix): none for RGB.
    pub matrix: Option<u32>,
    /// MF_MT_VIDEO_NOMINAL_RANGE (MFNominalRange).
    pub range: u32,
    /// MF_MT_VIDEO_CHROMA_SITING (MFVideoChromaSubsampling flags).
    pub siting: u32,
    /// The primaries' and white point's chromaticities (MF_MT_CUSTOM_VIDEO_PRIMARIES), for those the enum hasn't.
    pub custom_primaries: Option<[f32; 8]>,
    /// MaxCLL, MaxFALL (MF_MT_MAX_LUMINANCE_LEVEL, MF_MT_MAX_FRAME_AVERAGE_LUMINANCE_LEVEL), cd/m².
    pub content_light: Option<(u32, u32)>,
    /// The mastering display's peak (cd/m²) and black (in 0.0001 cd/m²: MF_MT_MAX/MIN_MASTERING_LUMINANCE).
    pub mastering: Option<(u32, u32)>,
}

/// `color` as Media Foundation's attributes; `format` the type's (RGB: no matrix, full range).
pub(crate) fn mf_color(color: &VideoColor, format: OutFormat, bits: u32) -> MfColor {
    let primaries = match color.primaries {
        ColorPrimaries::Bt709 => 2,
        ColorPrimaries::Bt601_625 => 4,
        ColorPrimaries::Bt601_525 => 5,
        ColorPrimaries::Bt2020 => 9,
        // (no Display P3 in the enum: DCI-P3's primaries are the same, its white point told by the custom primaries)
        ColorPrimaries::DisplayP3 => 11,
        // (MFVideoPrimaries' BT470_2_SysM, XYZ, DCI_P3 and EBU3213)
        ColorPrimaries::Bt470M => 3,
        ColorPrimaries::Xyz => 10,
        ColorPrimaries::DciP3 => 11,
        ColorPrimaries::Ebu3213 => 7,
        // (no generic film in the enum: unknown, its chromaticities told by the custom primaries)
        ColorPrimaries::Film => 0,
    };
    let custom_primaries = matches!(color.primaries, ColorPrimaries::DisplayP3 | ColorPrimaries::Film).then(|| {
        let c = color.primaries.chromaticities();
        [c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1, c[3].0, c[3].1]
    });
    let transfer = match color.transfer {
        ColorTransfer::Pq => 15,
        ColorTransfer::Hlg => 16,
        ColorTransfer::Linear => 1,
        ColorTransfer::Sdr | ColorTransfer::Log(_) => {
            if format.is_rgb() {
                7
            } else {
                5
            }
        }
        // (MFVideoTransferFunction's names of the other SDR curves)
        ColorTransfer::Curve(curve) => match curve {
            SdrCurve::Gamma22 => 4,
            SdrCurve::Gamma28 => 8,
            SdrCurve::Smpte240 => 6,
            SdrCurve::Log100 => 9,
            SdrCurve::Log316 => 10,
            // (BT.709's, sign-symmetric past 0 and 1)
            SdrCurve::Xvycc => 11,
            // (BT.709's within 0..1, its extension below 0 not named)
            SdrCurve::Bt1361 => 5,
            SdrCurve::Srgb => 7,
            // (a 2.6 gamma, ST 428-1's own scale not named)
            SdrCurve::St428 => 14,
        },
    };
    let matrix = (!format.is_rgb()).then_some(match color.matrix {
        YCbCrMatrix::Bt601 => 2,
        YCbCrMatrix::Bt709 | YCbCrMatrix::Identity => 1,
        YCbCrMatrix::Bt2020 | YCbCrMatrix::Bt2020Constant => {
            if bits > 10 {
                5
            } else {
                4
            }
        }
        YCbCrMatrix::Smpte240 => 3,
        // (FCC's is BT.601's within a thousandth)
        YCbCrMatrix::Fcc => 2,
        // (Media Foundation has no name for the others (YCgCo, ICtCp, ST 2085, derived): unknown)
        _ => 0,
    });
    let range = if format.is_rgb() || color.range == ColorRange::Full { 1 } else { 2 };
    let s = color.chroma_siting;
    // (Horizontally_Cosited 4: left; Vertically_Cosited 2: top; Vertically_AlignedChromaPlanes 1)
    let siting = if s.horizontal_center { 0 } else { 4 } | if s.vertical_top { 2 } else { 0 } | 1;
    let hdr = color.hdr.as_ref();
    let content_light = hdr
        .filter(|h| h.max_content_light_level > 0.0 || h.max_frame_average_light_level > 0.0)
        .map(|h| (h.max_content_light_level.round() as u32, h.max_frame_average_light_level.round() as u32));
    let mastering = hdr
        .filter(|h| h.max_mastering_luminance > 0.0)
        .map(|h| (h.max_mastering_luminance.round() as u32, (h.min_mastering_luminance * 10_000.0).round() as u32));
    MfColor { primaries, transfer, matrix, range, siting, custom_primaries, content_light, mastering }
}

/// H.273's code points (colour_primaries, transfer_characteristics, matrix_coefficients) of a compressed stream's
/// Media Foundation attributes (MF_MT_VIDEO_PRIMARIES, MF_MT_TRANSFER_FUNCTION, MF_MT_YUV_MATRIX: their enums'
/// values, 0 unknown): what the container says of the picture, used where the bitstream doesn't say; none when none
/// is known.
pub(crate) fn h273_of_mf(primaries: u32, transfer: u32, matrix: u32) -> Option<(u8, u8, u8)> {
    let p = match primaries {
        2 => 1,
        3 => 4,
        4 => 5,
        5 | 8 => 6,
        6 => 7,
        7 => 22,
        9 => 9,
        10 => 10,
        11 => 11,
        _ => 2,
    };
    let t = match transfer {
        1 => 8,
        // (MFVideoTransFunc_22: what Windows' Matroska source makes of BT.709's and BT.601's curves — and of
        // BT.470 System M's 2.2, rare in video —: BT.709's, as the stream most likely is)
        4 | 5 => 1,
        6 => 7,
        7 => 13,
        8 => 5,
        9 => 9,
        10 => 10,
        12 | 13 => 14,
        15 => 16,
        16 => 18,
        _ => 2,
    };
    let m = match matrix {
        1 => 1,
        2 => 6,
        3 => 7,
        4 | 5 => 9,
        _ => 2,
    };
    (p, t, m).ne(&(2, 2, 2)).then_some((p, t, m))
}

/// The codecs the transform is registered for under `mode`: none when off, all three when on (the streams Windows'
/// decoders don't take, or all where Windows has none: [`takes_every`]) or preferred.
pub(crate) fn registered_codecs(mode: ExtensionRendererMode) -> Vec<VideoCodec> {
    [VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::Vp8]
        .into_iter()
        .filter(|c| c.decodes() && mode != ExtensionRendererMode::OFF)
        .collect()
}

/// Whether `mode` has ours decode every stream of `codec` (`system`: whether Windows has a decoder of its own for
/// it), not only those Windows' decoders don't take: preferred, or on where Windows has none.
pub(crate) fn takes_every(mode: ExtensionRendererMode, codec: VideoCodec, system: bool) -> bool {
    mode.uses_ours(system, codec.decodes())
}

/// (stage 18) Whether Windows' own decoders of `codec` (the Store's VP9 and AV1 extensions, the GPU's) decode a
/// stream of `layout` right: 4:2:0 Y'CbCr at 8 or 10 bits (AV1's Main profile; VP9's profiles 0 and 2 at 10 bits),
/// and AV1's 8-bit luma alone; VP8 all. Others — 4:2:2, 4:4:0, 4:4:4, G, B, R planes, 12 bits, 10-bit luma alone —
/// they take all the same and give wrong pictures (seen on Windows 11 with the extensions on an AMD GPU: garbage, or
/// colours tens of codes off), so `ON` has ours decode them. An unknown layout: Windows'.
pub(crate) fn windows_decodes(codec: VideoCodec, layout: Option<StreamLayout>) -> bool {
    let Some(l) = layout else { return true };
    match codec {
        VideoCodec::Vp9 => !l.rgb && l.chroma_shift == (1, 1) && l.bit_depth <= 10,
        VideoCodec::Av1 => {
            !l.rgb && l.chroma_shift == (1, 1) && (if l.monochrome { l.bit_depth == 8 } else { l.bit_depth <= 10 })
        }
        _ => true,
    }
}

/// Whether a file's first bytes are a container Media Foundation reads no stream of KompozR's codecs from: Ogg
/// (Theora) and IVF. Those play on KompozR's own engine.
pub(crate) fn own_container(head: &[u8]) -> bool {
    head.starts_with(b"OggS") || head.starts_with(b"DKIF")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_media_engine::{ChromaSiting, HdrMetadata};

    fn planes(data: &[u8], format: VideoPixelFormat, w: u32, h: u32, strides: [usize; 3]) -> Planes<'_> {
        let (cw, ch) = format.plane_size(1, w as i32, h as i32);
        let p1 = strides[0] * h as usize;
        let p2 = p1 + strides[1] * ch as usize;
        let _ = cw;
        Planes {
            data,
            planes: [(0, strides[0]), (p1, strides[1]), (p2, strides[2])],
            format,
            visible: (0, 0, w, h),
            limited: true,
        }
    }

    #[test]
    fn each_layout_has_its_formats() {
        use VideoPixelFormat::*;
        assert_eq!(out_formats(I420, false), [OutFormat::Nv12]);
        assert_eq!(out_formats(I010, false), [OutFormat::P010]);
        assert_eq!(out_formats(I012, false), [OutFormat::P016]);
        assert_eq!(out_formats(I422, false), [OutFormat::Yuy2, OutFormat::Nv12]);
        assert_eq!(out_formats(I210, false), [OutFormat::Y210, OutFormat::P010]);
        assert_eq!(out_formats(I212, false), [OutFormat::Y216, OutFormat::P016]);
        assert_eq!(out_formats(I444, false), [OutFormat::Ayuv, OutFormat::Nv12]);
        assert_eq!(out_formats(I410, false), [OutFormat::Y416, OutFormat::P010]);
        assert_eq!(out_formats(I440_12, false), [OutFormat::Y416, OutFormat::P016]);
        assert_eq!(out_formats(Gray10, false), [OutFormat::P010]);
        assert_eq!(out_formats(I444, true), [OutFormat::Rgb32]);
        assert_eq!(out_formats(I412, true), [OutFormat::A2r10g10b10]);
    }

    #[test]
    fn sizes_are_rounded_as_formats_need() {
        assert_eq!(OutFormat::Nv12.frame_size(33, 17), (34, 18));
        assert_eq!(OutFormat::Yuy2.frame_size(33, 17), (34, 17));
        assert_eq!(OutFormat::Ayuv.frame_size(33, 17), (33, 17));
        assert_eq!(OutFormat::Nv12.image_bytes(34, 18), 34 * 18 * 3 / 2);
        assert_eq!(OutFormat::P010.image_bytes(34, 18), 34 * 2 * 18 * 3 / 2);
        assert_eq!(OutFormat::Y416.stride(5), 40);
    }

    #[test]
    fn i420_becomes_nv12_and_odd_sizes_are_padded() {
        // 3 × 3 luma 10..18, chroma 2 × 2 (Cb 100.., Cr 200..), strides with padding.
        let mut data = vec![0u8; 4 * 3 + 3 * 2 * 2];
        for y in 0..3 {
            for x in 0..3 {
                data[y * 4 + x] = (10 + y * 3 + x) as u8;
            }
        }
        for i in 0..4 {
            data[12 + (i / 2) * 3 + i % 2] = 100 + i as u8;
            data[18 + (i / 2) * 3 + i % 2] = 200 + i as u8;
        }
        let src = planes(&data, VideoPixelFormat::I420, 3, 3, [4, 3, 3]);
        let mut out = vec![0; OutFormat::Nv12.image_bytes(4, 4)];
        pack(&src, OutFormat::Nv12, &mut out);
        assert_eq!(&out[0..4], &[10, 11, 12, 12]);
        assert_eq!(&out[12..16], &[16, 17, 18, 18], "the last row repeated");
        assert_eq!(&out[16..20], &[100, 200, 101, 201]);
        assert_eq!(&out[20..24], &[102, 202, 103, 203]);
    }

    #[test]
    fn ten_and_twelve_bits_keep_their_values() {
        // 2 × 2 luma of 10-bit 1023 and 12-bit 4095 (low bits of u16), chroma 512 / 2048.
        let mut ten = Vec::new();
        for v in [1023u16, 0, 1, 2] {
            ten.extend_from_slice(&v.to_le_bytes());
        }
        ten.extend_from_slice(&512u16.to_le_bytes());
        ten.extend_from_slice(&300u16.to_le_bytes());
        let src = planes(&ten, VideoPixelFormat::I010, 2, 2, [4, 2, 2]);
        let mut out = vec![0; OutFormat::P010.image_bytes(2, 2)];
        pack(&src, OutFormat::P010, &mut out);
        let word = |i: usize| u16::from_le_bytes([out[i * 2], out[i * 2 + 1]]);
        assert_eq!([word(0), word(1), word(2), word(3)], [1023 << 6, 0, 1 << 6, 2 << 6]);
        assert_eq!([word(4), word(5)], [512 << 6, 300 << 6]);
        let mut twelve = Vec::new();
        for v in [4095u16, 4095, 4095, 4095, 2048, 1] {
            twelve.extend_from_slice(&v.to_le_bytes());
        }
        let src = planes(&twelve, VideoPixelFormat::I012, 2, 2, [4, 2, 2]);
        let mut out = vec![0; OutFormat::P016.image_bytes(2, 2)];
        pack(&src, OutFormat::P016, &mut out);
        assert_eq!(u16::from_le_bytes([out[0], out[1]]), 4095 << 4);
        assert_eq!(u16::from_le_bytes([out[10], out[11]]), 1 << 4);
    }

    #[test]
    fn four_four_four_goes_out_whole_or_averaged() {
        // 2 × 2 4:4:4: luma 1..4, Cb 10, 20, 30, 40, Cr 50, 60, 70, 80.
        let data = [1, 2, 3, 4, 10, 20, 30, 40, 50, 60, 70, 80];
        let src = planes(&data, VideoPixelFormat::I444, 2, 2, [2, 2, 2]);
        let mut ayuv = vec![0; OutFormat::Ayuv.image_bytes(2, 2)];
        pack(&src, OutFormat::Ayuv, &mut ayuv);
        assert_eq!(&ayuv[0..8], &[50, 10, 1, 255, 60, 20, 2, 255]);
        let mut nv12 = vec![0; OutFormat::Nv12.image_bytes(2, 2)];
        pack(&src, OutFormat::Nv12, &mut nv12);
        assert_eq!(&nv12[4..6], &[25, 65], "chroma averaged over the 2 × 2 block");
        // 4:2:2 2 × 2: Cb 10 / 30 per row, Cr 50 / 70.
        let data = [1, 2, 3, 4, 10, 30, 50, 70];
        let src = planes(&data, VideoPixelFormat::I422, 2, 2, [2, 1, 1]);
        let mut yuy2 = vec![0; OutFormat::Yuy2.image_bytes(2, 2)];
        pack(&src, OutFormat::Yuy2, &mut yuy2);
        assert_eq!(&yuy2, &[1, 10, 2, 50, 3, 30, 4, 70]);
        // 4:4:0 2 × 2: one chroma row for both luma rows.
        let data = [1, 2, 3, 4, 10, 20, 50, 60];
        let src = planes(&data, VideoPixelFormat::I440, 2, 2, [2, 2, 2]);
        let mut ayuv = vec![0; OutFormat::Ayuv.image_bytes(2, 2)];
        pack(&src, OutFormat::Ayuv, &mut ayuv);
        assert_eq!(&ayuv[8..16], &[50, 10, 3, 255, 60, 20, 4, 255], "chroma rows repeated");
    }

    #[test]
    fn grey_gets_neutral_chroma_and_rgb_planes_become_rgb() {
        let src = planes(&[7, 8, 9, 10], VideoPixelFormat::Gray8, 2, 2, [2, 0, 0]);
        let mut nv12 = vec![0; OutFormat::Nv12.image_bytes(2, 2)];
        pack(&src, OutFormat::Nv12, &mut nv12);
        assert_eq!(nv12, [7, 8, 9, 10, 128, 128]);
        // G, B, R planes of one pixel, full range.
        let mut src = planes(&[200, 100, 50], VideoPixelFormat::I444, 1, 1, [1, 1, 1]);
        src.limited = false;
        let mut rgb = vec![0; 4];
        pack(&src, OutFormat::Rgb32, &mut rgb);
        assert_eq!(rgb, [100, 200, 50, 255]);
        // 10-bit, limited: 940 (white) → 1023.
        let data: Vec<u8> = [940u16, 64, 502].iter().flat_map(|v| v.to_le_bytes()).collect();
        let src = planes(&data, VideoPixelFormat::I410, 1, 1, [2, 2, 2]);
        let mut a2 = vec![0; 4];
        pack(&src, OutFormat::A2r10g10b10, &mut a2);
        let v = u32::from_le_bytes([a2[0], a2[1], a2[2], a2[3]]);
        assert_eq!((v >> 10) & 1023, 1023, "green, white");
        assert_eq!((v >> 20) & 1023, 0, "blue, black");
        assert_eq!(v >> 30, 3);
    }

    #[test]
    fn colours_take_media_foundation_s_names() {
        let mut c = VideoColor::BT709;
        let m = mf_color(&c, OutFormat::Nv12, 8);
        assert_eq!((m.primaries, m.transfer, m.matrix, m.range, m.siting), (2, 5, Some(1), 2, 5));
        c.primaries = ColorPrimaries::Bt2020;
        c.matrix = YCbCrMatrix::Bt2020;
        c.transfer = ColorTransfer::Pq;
        c.range = ColorRange::Full;
        c.chroma_siting = ChromaSiting::TOP_LEFT;
        c.hdr = Some(HdrMetadata {
            max_mastering_luminance: 1000.0,
            min_mastering_luminance: 0.005,
            max_content_light_level: 800.0,
            max_frame_average_light_level: 400.0,
            ..HdrMetadata::default()
        });
        let m = mf_color(&c, OutFormat::P010, 10);
        assert_eq!((m.primaries, m.transfer, m.matrix, m.range, m.siting), (9, 15, Some(4), 1, 7));
        assert_eq!((m.content_light, m.mastering), (Some((800, 400)), Some((1000, 50))));
        c.chroma_siting = ChromaSiting::CENTER;
        c.transfer = ColorTransfer::Hlg;
        let m = mf_color(&c, OutFormat::P016, 12);
        assert_eq!((m.transfer, m.matrix, m.siting), (16, Some(5), 1));
        let rgb = mf_color(&VideoColor::BT709, OutFormat::Rgb32, 8);
        assert_eq!((rgb.matrix, rgb.range, rgb.transfer), (None, 1, 7));
        c.primaries = ColorPrimaries::DisplayP3;
        assert!(mf_color(&c, OutFormat::Nv12, 8).custom_primaries.is_some());
    }

    #[test]
    fn registration_follows_the_mode() {
        use ExtensionRendererMode::*;
        assert!(registered_codecs(OFF).is_empty());
        assert_eq!(registered_codecs(ON), [VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::Vp8]);
        assert_eq!(registered_codecs(PREFER), [VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::Vp8]);
        assert!(takes_every(ON, VideoCodec::Vp9, false) && !takes_every(ON, VideoCodec::Vp9, true));
        assert!(takes_every(PREFER, VideoCodec::Vp9, true) && !takes_every(OFF, VideoCodec::Vp9, false));
        // (what Windows' VP9 and AV1 decoders take: 4:2:0 at 8 or 10 bits, AV1's 8-bit luma alone)
        let layout =
            |bit_depth, chroma_shift, monochrome, rgb| Some(StreamLayout { bit_depth, chroma_shift, monochrome, rgb });
        for codec in [VideoCodec::Vp9, VideoCodec::Av1] {
            assert!(windows_decodes(codec, layout(8, (1, 1), false, false)));
            assert!(windows_decodes(codec, layout(10, (1, 1), false, false)));
            assert!(!windows_decodes(codec, layout(12, (1, 1), false, false)), "{codec:?} 12 bits");
            assert!(!windows_decodes(codec, layout(8, (1, 0), false, false)), "{codec:?} 4:2:2");
            assert!(!windows_decodes(codec, layout(8, (0, 0), false, false)), "{codec:?} 4:4:4");
            assert!(!windows_decodes(codec, layout(8, (0, 0), false, true)), "{codec:?} G, B, R");
            assert!(windows_decodes(codec, None), "{codec:?} unknown: Windows'");
        }
        assert!(windows_decodes(VideoCodec::Av1, layout(8, (1, 1), true, false)));
        assert!(!windows_decodes(VideoCodec::Av1, layout(10, (1, 1), true, false)));
        assert_eq!(h273_of_mf(2, 4, 1), Some((1, 1, 1)), "Windows' Matroska source's BT.709 (its \"2.2\")");
        assert_eq!(h273_of_mf(0, 0, 0), None);
        assert_eq!(h273_of_mf(9, 15, 4), Some((9, 16, 9)), "HDR10");
        assert_eq!(h273_of_mf(2, 5, 1), Some((1, 1, 1)));
        assert_eq!(h273_of_mf(0, 16, 0), Some((2, 18, 2)), "HLG alone");
        assert!(own_container(b"OggS\0\x02") && own_container(b"DKIF\0\0") && !own_container(b"\x1aE\xdf\xa3"));
    }
}
