//! Video (stage 17 V7): decoders' frames made RGB on the GPU (shaders/video.slang), each against a model worked out
//! on the CPU from the specifications: YCbCr 4:2:0 in two and three planes at 8 and 10 bits (BT.601, BT.709,
//! BT.2020; limited and full range), chroma at its siting, RGB frames in their channels' order, frames turned and
//! mirrored, PQ and HLG tone mapped to SDR (BT.2390's EETF) or kept for an HDR target, wide gamut made BT.709's, an
//! HDR frame encoded for an HDR display (scRGB, HDR10's PQ), and a frame's buffer given back only once the GPU is done
//! with it.

use crate::harness::{Gpu, Pixels};
use kompoz_gpu::device::{ClearColor, Format, IRect, TextureUsage};
use kompoz_gpu::{HdrEncoding, Renderer, VideoTarget};
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{FilterQuality, ImageBitmap, ImageBitmapConfig, Rect};
use kompoz_ui::graphics_context::GraphicsContext;
use kompoz_video::VideoBitmap;
use kompoz_video::{
    ChromaSiting, ColorPrimaries, ColorRange, GpuVideoFrame, HdrMetadata, PlaneLayout, VideoColor, VideoPixelFormat,
    YCbCrMatrix,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A rectangle by its corner and size.
fn xywh(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, x + w, y + h)
}

// ---- The model ------------------------------------------------------------------------------------------------------

pub fn pq_to_nits(e: f64) -> f64 {
    let (m1, m2) = (2610.0 / 16384.0, 2523.0 / 4096.0 * 128.0);
    let (c1, c2, c3) = (3424.0 / 4096.0, 2413.0 / 4096.0 * 32.0, 2392.0 / 4096.0 * 32.0);
    let p = e.clamp(0.0, 1.0).powf(1.0 / m2);
    10000.0 * ((p - c1).max(0.0) / (c2 - c3 * p)).powf(1.0 / m1)
}

fn nits_to_pq(nits: f64) -> f64 {
    let (m1, m2) = (2610.0 / 16384.0, 2523.0 / 4096.0 * 128.0);
    let (c1, c2, c3) = (3424.0 / 4096.0, 2413.0 / 4096.0 * 32.0, 2392.0 / 4096.0 * 32.0);
    let y = (nits / 10000.0).clamp(0.0, 1.0).powf(m1);
    ((c1 + c2 * y) / (1.0 + c3 * y)).powf(m2)
}

/// BT.2390's EETF (no black level): content peaking at `peak` under `target`, cd/m².
pub fn eetf(nits: f64, peak: f64, target: f64) -> f64 {
    if peak <= target {
        return nits.min(target);
    }
    let pq_peak = nits_to_pq(peak);
    let e1 = nits_to_pq(nits) / pq_peak;
    let max_lum = nits_to_pq(target) / pq_peak;
    let ks = 1.5 * max_lum - 0.5;
    let e2 = if e1 > ks {
        let t = (e1 - ks) / (1.0 - ks);
        (2.0 * t.powi(3) - 3.0 * t * t + 1.0) * ks
            + (t.powi(3) - 2.0 * t * t + t) * (1.0 - ks)
            + (-2.0 * t.powi(3) + 3.0 * t * t) * max_lum
    } else {
        e1
    };
    pq_to_nits(e2.min(1.0) * pq_peak)
}

pub fn hlg_to_scene(e: f64) -> f64 {
    let (a, b, c) = (0.17883277, 0.28466892, 0.55991073);
    if e <= 0.5 { e * e / 3.0 } else { (((e - c) / a).exp() + b) / 12.0 }
}

pub fn srgb_encode(v: f64) -> f64 {
    let a = v.abs();
    let e = if a <= 0.0031308 { a * 12.92 } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 };
    if v < 0.0 { -e } else { e }
}

pub fn byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A 10-bit code of R'G'B' (0..1) as Y'CbCr, limited range, in `matrix`.
fn ycbcr10(rgb: [f64; 3], matrix: YCbCrMatrix) -> [u16; 3] {
    let (kr, kb) = matrix.kr_kb();
    let (kr, kb) = (kr as f64, kb as f64);
    let y = kr * rgb[0] + (1.0 - kr - kb) * rgb[1] + kb * rgb[2];
    let pb = (rgb[2] - y) / (2.0 * (1.0 - kb));
    let pr = (rgb[0] - y) / (2.0 * (1.0 - kr));
    [(64.0 + 876.0 * y).round() as u16, (512.0 + 896.0 * pb).round() as u16, (512.0 + 896.0 * pr).round() as u16]
}

/// The same at 8 bits, limited or full range.
fn ycbcr8(rgb: [f64; 3], matrix: YCbCrMatrix, full: bool) -> [u8; 3] {
    let (kr, kb) = matrix.kr_kb();
    let (kr, kb) = (kr as f64, kb as f64);
    let y = kr * rgb[0] + (1.0 - kr - kb) * rgb[1] + kb * rgb[2];
    let pb = (rgb[2] - y) / (2.0 * (1.0 - kb));
    let pr = (rgb[0] - y) / (2.0 * (1.0 - kr));
    let (ys, y0, cs) = if full { (255.0, 0.0, 255.0) } else { (219.0, 16.0, 224.0) };
    [(y0 + ys * y).round() as u8, (128.0 + cs * pb).round() as u8, (128.0 + cs * pr).round() as u8]
}

/// What R'G'B' codes come back as through `color`'s map at 8 bits (the frame's own rounding included).
fn decoded8(code: [u8; 3], color: &VideoColor, format: VideoPixelFormat) -> [u8; 3] {
    let m = color.ycbcr_to_rgb(format);
    let v = [code[0] as f32 / 255.0, code[1] as f32 / 255.0, code[2] as f32 / 255.0];
    std::array::from_fn(|i| byte((m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2] + m[i][3]) as f64))
}

// ---- Frames ---------------------------------------------------------------------------------------------------------

/// An NV12 (or P010, `ten`) frame `w` × `h` of four quadrants, each its own Y'CbCr code (as 16-bit samples for P010,
/// the code in the high bits).
fn quadrant_frame(w: i32, h: i32, codes: [[u16; 3]; 4], ten: bool, color: VideoColor) -> GpuVideoFrame {
    let sample = if ten { 2 } else { 1 };
    let (cw, ch) = ((w + 1) / 2, (h + 1) / 2);
    let y_stride = w as usize * sample;
    let c_stride = cw as usize * 2 * sample;
    let mut data = vec![0u8; y_stride * h as usize + c_stride * ch as usize];
    let quadrant = |x: i32, y: i32, sx: i32, sy: i32| (if x >= sx { 1 } else { 0 }) + (if y >= sy { 2 } else { 0 });
    let put = |data: &mut Vec<u8>, at: usize, v: u16| {
        if ten {
            data[at..at + 2].copy_from_slice(&(v << 6).to_le_bytes());
        } else {
            data[at] = v as u8;
        }
    };
    for y in 0..h {
        for x in 0..w {
            let q = quadrant(x, y, w / 2, h / 2);
            put(&mut data, y as usize * y_stride + x as usize * sample, codes[q][0]);
        }
    }
    let c0 = y_stride * h as usize;
    for y in 0..ch {
        for x in 0..cw {
            let q = quadrant(x, y, cw / 2, ch / 2);
            let at = c0 + y as usize * c_stride + x as usize * 2 * sample;
            put(&mut data, at, codes[q][1]);
            put(&mut data, at + sample, codes[q][2]);
        }
    }
    let format = if ten { VideoPixelFormat::P010 } else { VideoPixelFormat::Nv12 };
    let planes = vec![PlaneLayout { offset: 0, stride: y_stride }, PlaneLayout { offset: c0, stride: c_stride }];
    GpuVideoFrame::from_planes(w, h, format, color, data, planes)
}

/// The frame drawn at `w` × `h` (it shown at that size) for `target`, on an RGBA8 target cleared black, read back.
pub fn draw(g: &mut Gpu, frame: GpuVideoFrame, w: i32, h: i32, target: VideoTarget) -> Pixels {
    let bitmap = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
    bitmap.show_video_frame(Arc::new(frame));
    g.renderer.set_video_target(target);
    let src = Rect::new(0.0, 0.0, w as f32, h as f32);
    let got = g.render_cleared(w, h, ClearColor::new(0.0, 0.0, 0.0, 1.0), |c| {
        c.draw_image(&bitmap, src, xywh(0.0, 0.0, w as f32, h as f32), 1.0, FilterQuality::None)
    });
    g.renderer.set_video_target(VideoTarget::default());
    got
}

/// The frame drawn for an HDR target onto a half-float target, read back as floats.
fn draw_hdr(g: &mut Gpu, frame: GpuVideoFrame, w: i32, h: i32, target: VideoTarget) -> Vec<f32> {
    let bitmap = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
    bitmap.show_video_frame(Arc::new(frame));
    let r: &mut Renderer = &mut g.renderer;
    r.set_video_target(target);
    r.device_mut().begin_frame();
    let out = r
        .device_mut()
        .create_texture(w, h, Format::Rgba16f, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)
        .expect("a target");
    r.begin_target(out.id(), Some(ClearColor::new(0.0, 0.0, 0.0, 1.0)));
    let src = Rect::new(0.0, 0.0, w as f32, h as f32);
    r.draw_image(&bitmap, src, xywh(0.0, 0.0, w as f32, h as f32), 1.0, FilterQuality::None);
    r.end_target();
    r.flush();
    let halves = r.device_mut().read_pixels(out.id(), IRect::new(0, 0, w, h));
    r.device_mut().end_frame(false);
    r.end_frame();
    r.set_video_target(VideoTarget::default());
    halves.as_chunks::<2>().0.iter().map(|b| half(u16::from_ne_bytes(*b))).collect()
}

pub fn half(h: u16) -> f32 {
    let (e, m) = ((h >> 10) & 0x1f, (h & 0x3ff) as f32);
    let v = match e {
        0 => m * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (m + 1024.0) * 2f32.powi(e as i32 - 25),
    };
    if h & 0x8000 != 0 { -v } else { v }
}

fn off(p: [u8; 4], want: [u8; 3]) -> i32 {
    (0..3).map(|i| (p[i] as i32 - want[i] as i32).abs()).max().unwrap_or(0)
}

pub const SDR: VideoTarget =
    VideoTarget { hdr: false, sdr_white_nits: 203.0, peak_nits: 203.0, headroom: 1.0, wide_gamut: false };
const HDR: VideoTarget =
    VideoTarget { hdr: true, sdr_white_nits: 203.0, peak_nits: 1000.0, headroom: 1000.0 / 203.0, wide_gamut: false };

// ---- Tests ----------------------------------------------------------------------------------------------------------

/// YCbCr frames come out as their matrix, range and bit depth say: NV12 BT.709 limited (red, green, blue, gray),
/// BT.601 full range, I420 in three planes, P010 SDR in BT.2020's matrix (its primaries made BT.709's).
pub fn ycbcr_frames_are_made_rgb(g: &mut Gpu) {
    let colors: [[f64; 3]; 4] = [[0.8, 0.1, 0.1], [0.1, 0.7, 0.2], [0.15, 0.2, 0.9], [0.5, 0.5, 0.5]];
    let probes = [(1, 1), (6, 1), (1, 6), (6, 6)];
    for (matrix, full) in [(YCbCrMatrix::Bt709, false), (YCbCrMatrix::Bt601, true)] {
        let color = VideoColor {
            matrix,
            range: if full { ColorRange::Full } else { ColorRange::Limited },
            primaries: ColorPrimaries::Bt709,
            ..VideoColor::BT709
        };
        let codes8: Vec<[u8; 3]> = colors.iter().map(|&c| ycbcr8(c, matrix, full)).collect();
        let codes: [[u16; 3]; 4] = std::array::from_fn(|i| codes8[i].map(u16::from));
        let got = draw(g, quadrant_frame(8, 8, codes, false, color), 8, 8, SDR);
        for (q, &(x, y)) in probes.iter().enumerate() {
            let want = decoded8(codes8[q], &color, VideoPixelFormat::Nv12);
            let worst = off(got.at(x, y), want);
            check!(worst <= 1, "  NV12 {matrix:?} full {full}: quadrant {q} {:?}, want {want:?}", got.at(x, y));
        }
    }
    // I420: the same picture in three planes.
    let color = VideoColor::BT709;
    let codes8: Vec<[u8; 3]> = colors.iter().map(|&c| ycbcr8(c, YCbCrMatrix::Bt709, false)).collect();
    let (w, h) = (8usize, 8usize);
    let mut data = vec![0u8; w * h + 2 * (w / 2) * (h / 2)];
    for y in 0..h {
        for x in 0..w {
            let q = (x >= 4) as usize + 2 * (y >= 4) as usize;
            data[y * w + x] = codes8[q][0];
            if x % 2 == 0 && y % 2 == 0 {
                let c = (y / 2) * (w / 2) + x / 2;
                data[w * h + c] = codes8[q][1];
                data[w * h + (w / 2) * (h / 2) + c] = codes8[q][2];
            }
        }
    }
    let planes = vec![
        PlaneLayout { offset: 0, stride: w },
        PlaneLayout { offset: w * h, stride: w / 2 },
        PlaneLayout { offset: w * h + (w / 2) * (h / 2), stride: w / 2 },
    ];
    let frame = GpuVideoFrame::from_planes(8, 8, VideoPixelFormat::I420, color, data, planes);
    let got = draw(g, frame, 8, 8, SDR);
    for (q, &(x, y)) in probes.iter().enumerate() {
        let want = decoded8(codes8[q], &color, VideoPixelFormat::I420);
        check!(off(got.at(x, y), want) <= 1, "  I420: quadrant {q} {:?}, want {want:?}", got.at(x, y));
    }
    // P010, SDR in BT.2020: made light with BT.1886's gamma, BT.709's primaries, back with the gamma.
    let color = VideoColor {
        matrix: YCbCrMatrix::Bt2020,
        primaries: ColorPrimaries::Bt2020,
        chroma_siting: ChromaSiting::TOP_LEFT,
        ..VideoColor::BT709
    };
    // Colors inside BT.709's gamut, written in BT.2020's: they come back as they were.
    let in709: [[f64; 3]; 4] = [[0.6, 0.3, 0.2], [0.3, 0.6, 0.3], [0.25, 0.3, 0.7], [0.4, 0.4, 0.4]];
    let to2020 =
        [[0.6274039, 0.329283, 0.0433131], [0.0690973, 0.9195404, 0.0113623], [0.0163914, 0.0880133, 0.8955953]];
    let codes: [[u16; 3]; 4] = std::array::from_fn(|q| {
        let lin = in709[q].map(|v| v.powf(2.4));
        let wide: [f64; 3] =
            std::array::from_fn(|i| (0..3).map(|j| to2020[i][j] * lin[j]).sum::<f64>().powf(1.0 / 2.4));
        ycbcr10(wide, YCbCrMatrix::Bt2020)
    });
    let got = draw(g, quadrant_frame(8, 8, codes, true, color), 8, 8, SDR);
    for (q, &(x, y)) in probes.iter().enumerate() {
        let want = in709[q].map(byte);
        check!(off(got.at(x, y), want) <= 2, "  P010 BT.2020 SDR: quadrant {q} {:?}, want {want:?}", got.at(x, y));
    }
}

/// (stage 18) Luma alone at every depth is the same grey: 8-bit codes, the same values at 10 and 12 bits (in the low
/// bits of 16) and at 16 bits (GStreamer's GRAY16_LE) draw alike, limited range.
pub fn grey_frames_of_every_depth_are_alike(g: &mut Gpu) {
    let codes8 = [16u32, 60, 100, 140, 180, 220, 235, 128];
    let (w, h) = (8usize, 2usize);
    let frame = |format: VideoPixelFormat| {
        let bits = format.code_scale().0;
        let wide = format.sample_bytes() == 2;
        let mut data = Vec::new();
        for _ in 0..h {
            for &c in &codes8 {
                // (a code of `bits` as the 8-bit one scaled: H.273's limited range at that depth)
                let v = c << (bits - 8);
                if wide {
                    data.extend((v as u16).to_le_bytes());
                } else {
                    data.push(v as u8);
                }
            }
        }
        let stride = w * format.sample_bytes();
        GpuVideoFrame::from_planes(
            w as i32,
            h as i32,
            format,
            VideoColor::BT709,
            data,
            vec![PlaneLayout { offset: 0, stride }],
        )
    };
    let reference = draw(g, frame(VideoPixelFormat::Gray8), w as i32, h as i32, SDR);
    for format in [VideoPixelFormat::Gray10, VideoPixelFormat::Gray12, VideoPixelFormat::Gray16] {
        let got = draw(g, frame(format), w as i32, h as i32, SDR);
        for x in 0..w as i32 {
            let (a, b) = (got.at(x, 1), reference.at(x, 1));
            check!(
                off(a, [b[0], b[1], b[2]]) <= 1 && a[0] == a[1] && a[1] == a[2],
                "  {format:?} column {x}: {a:?}, Gray8 {b:?}"
            );
        }
    }
}

/// Chroma is sampled where its siting puts it: a frame whose chroma changes from one column of chroma samples to the
/// next shows, at luma column 1, the two samples' mean when they are sited left (sample k at luma 2k), three
/// quarters of the first when centred (at luma 2k + ½).
pub fn chroma_is_sampled_at_its_siting(g: &mut Gpu) {
    // 4 x 2 NV12: luma gray, chroma columns: neutral, then strong red.
    let (a, b) = ([128u8, 128u8], [90u8, 240u8]);
    let make = |siting: ChromaSiting| {
        let mut data = vec![128u8; 8 + 4];
        data[8..10].copy_from_slice(&a);
        data[10..12].copy_from_slice(&b);
        let color = VideoColor { range: ColorRange::Full, chroma_siting: siting, ..VideoColor::BT709 };
        let planes = vec![PlaneLayout { offset: 0, stride: 4 }, PlaneLayout { offset: 8, stride: 4 }];
        (GpuVideoFrame::from_planes(4, 2, VideoPixelFormat::Nv12, color, data, planes), color)
    };
    for (siting, weight_b) in [(ChromaSiting::LEFT, 0.5), (ChromaSiting::CENTER, 0.25)] {
        let (frame, color) = make(siting);
        let got = draw(g, frame, 4, 2, SDR);
        let mix = |i: usize| ((a[i] as f64) * (1.0 - weight_b) + (b[i] as f64) * weight_b) / 255.0;
        let m = color.ycbcr_to_rgb(VideoPixelFormat::Nv12);
        let v = [128.0 / 255.0, mix(0), mix(1)];
        let want: [u8; 3] = std::array::from_fn(|i| {
            byte(m[i][0] as f64 * v[0] + m[i][1] as f64 * v[1] + m[i][2] as f64 * v[2] + m[i][3] as f64)
        });
        check!(off(got.at(1, 0), want) <= 1, "  {siting:?}: column 1 {:?}, want {want:?}", got.at(1, 0));
    }
}

/// RGB frames come in their channels' order (BGRA's swapped back), turned and mirrored as the stream says.
pub fn frames_are_turned_and_in_their_channels_order(g: &mut Gpu) {
    // 2 x 1: left red, right blue (as BGRA bytes).
    let bgra = vec![0u8, 0, 255, 255, 255, 0, 0, 255];
    let rgb = |turns: i32, mirrored: bool| {
        let mut f = GpuVideoFrame::from_planes(
            2,
            1,
            VideoPixelFormat::Bgra8,
            VideoColor { range: ColorRange::Full, ..VideoColor::BT709 },
            bgra.clone(),
            vec![PlaneLayout { offset: 0, stride: 8 }],
        );
        f.quarter_turns = turns;
        f.mirrored = mirrored;
        f
    };
    let (red, blue) = ([255u8, 0, 0], [0u8, 0, 255]);
    let got = draw(g, rgb(0, false), 2, 1, SDR);
    check!(
        off(got.at(0, 0), red) <= 1 && off(got.at(1, 0), blue) <= 1,
        "  upright: {:?} {:?}",
        got.at(0, 0),
        got.at(1, 0)
    );
    let got = draw(g, rgb(0, true), 2, 1, SDR);
    check!(
        off(got.at(0, 0), blue) <= 1 && off(got.at(1, 0), red) <= 1,
        "  mirrored: {:?} {:?}",
        got.at(0, 0),
        got.at(1, 0)
    );
    // A quarter turn clockwise: the left end goes to the top.
    let got = draw(g, rgb(1, false), 1, 2, SDR);
    check!(
        off(got.at(0, 0), red) <= 1 && off(got.at(0, 1), blue) <= 1,
        "  turned: {:?} {:?}",
        got.at(0, 0),
        got.at(0, 1)
    );
    let got = draw(g, rgb(3, false), 1, 2, SDR);
    check!(
        off(got.at(0, 0), blue) <= 1 && off(got.at(0, 1), red) <= 1,
        "  turned back: {:?} {:?}",
        got.at(0, 0),
        got.at(0, 1)
    );
    let got = draw(g, rgb(2, false), 2, 1, SDR);
    check!(
        off(got.at(0, 0), blue) <= 1 && off(got.at(1, 0), red) <= 1,
        "  half turn: {:?} {:?}",
        got.at(0, 0),
        got.at(1, 0)
    );
}

/// HDR frames on an SDR target: PQ (HDR10) tone mapped from its content's peak (MaxCLL, else 1000 cd/m²) to SDR
/// white by BT.2390's EETF; HLG through its OOTF at 1000 cd/m² and the same.
pub fn hdr_frames_are_tone_mapped_for_sdr(g: &mut Gpu) {
    let nits = [50.0f64, 203.0, 600.0, 1000.0];
    for max_cll in [0.0f32, 4000.0] {
        let color = VideoColor {
            hdr: Some(HdrMetadata { max_content_light_level: max_cll, ..HdrMetadata::default() }),
            ..VideoColor::from_h273(9, 16, 9, false, 2160)
        };
        let codes: [[u16; 3]; 4] = std::array::from_fn(|q| ycbcr10([nits_to_pq(nits[q]); 3], YCbCrMatrix::Bt2020));
        let got = draw(g, quadrant_frame(8, 8, codes, true, color), 8, 8, SDR);
        let peak = if max_cll > 0.0 { max_cll as f64 } else { 1000.0 };
        for (q, &(x, y)) in [(1, 1), (6, 1), (1, 6), (6, 6)].iter().enumerate() {
            // (What the 10-bit code is: its light.)
            let e = (codes[q][0] as f64 - 64.0) / 876.0;
            let v = byte(srgb_encode(eetf(pq_to_nits(e), peak, 203.0) / 203.0));
            check!(
                off(got.at(x, y), [v; 3]) <= 2,
                "  PQ {} cd/m² (peak {peak}): {:?}, want {v}",
                nits[q],
                got.at(x, y)
            );
        }
    }
    // HLG gray: Lw · E^1.2 cd/m² (BT.2100's OOTF of a gray), tone mapped from 1000.
    let color = VideoColor::from_h273(9, 18, 9, false, 1080);
    let levels = [0.25f64, 0.5, 0.75, 1.0];
    let codes: [[u16; 3]; 4] = std::array::from_fn(|q| ycbcr10([levels[q]; 3], YCbCrMatrix::Bt2020));
    let got = draw(g, quadrant_frame(8, 8, codes, true, color), 8, 8, SDR);
    for (q, &(x, y)) in [(1, 1), (6, 1), (1, 6), (6, 6)].iter().enumerate() {
        let e = (codes[q][0] as f64 - 64.0) / 876.0;
        let light = 1000.0 * hlg_to_scene(e).powf(1.2);
        let v = byte(srgb_encode(eetf(light, 1000.0, 203.0) / 203.0));
        check!(off(got.at(x, y), [v; 3]) <= 2, "  HLG {}: {:?}, want {v}", levels[q], got.at(x, y));
    }
}

/// HDR frames on an HDR target keep what is above SDR white (up to the display's peak, past it tone mapped), SDR
/// white at 1.0, in extended sRGB values; wide gamut colors inside BT.709's come back as they were.
pub fn hdr_frames_keep_their_range_for_hdr(g: &mut Gpu) {
    let nits = [100.0f64, 203.0, 800.0, 4000.0];
    let color = VideoColor {
        hdr: Some(HdrMetadata { max_content_light_level: 4000.0, ..HdrMetadata::default() }),
        ..VideoColor::from_h273(9, 16, 9, false, 2160)
    };
    let codes: [[u16; 3]; 4] = std::array::from_fn(|q| ycbcr10([nits_to_pq(nits[q]); 3], YCbCrMatrix::Bt2020));
    let got = draw_hdr(g, quadrant_frame(8, 8, codes, true, color), 8, 8, HDR);
    for (q, &(x, y)) in [(1, 1), (6, 1), (1, 6), (6, 6)].iter().enumerate() {
        let e = (codes[q][0] as f64 - 64.0) / 876.0;
        let want = srgb_encode(eetf(pq_to_nits(e), 4000.0, 1000.0) / 203.0) as f32;
        let i = ((y * 8 + x) * 4) as usize;
        let v = got[i];
        check!((v - want).abs() <= want.abs() * 0.01 + 0.004, "  PQ {} cd/m² for HDR: {v}, want {want}", nits[q]);
        check!(
            (got[i + 1] - v).abs() < 0.01 && (got[i + 2] - v).abs() < 0.01,
            "  gray stays gray: {:?}",
            &got[i..i + 3]
        );
    }
    // A BT.709 color at 400 cd/m² white, written in BT.2020 and PQ: back as it was, above SDR white.
    let rel = [0.9f64, 0.4, 0.2];
    let lin: [f64; 3] = rel.map(|v| v * 400.0);
    let to2020 =
        [[0.6274039, 0.329283, 0.0433131], [0.0690973, 0.9195404, 0.0113623], [0.0163914, 0.0880133, 0.8955953]];
    let wide: [f64; 3] = std::array::from_fn(|i| nits_to_pq((0..3).map(|j| to2020[i][j] * lin[j]).sum()));
    let code = ycbcr10(wide, YCbCrMatrix::Bt2020);
    let got = draw_hdr(g, quadrant_frame(8, 8, [code; 4], true, color), 8, 8, HDR);
    for c in 0..3 {
        let want = srgb_encode(rel[c] * 400.0 / 203.0) as f32;
        check!((got[c] - want).abs() <= 0.03, "  BT.2020 color channel {c}: {}, want {want}", got[c]);
    }
}

/// A frame drawn for an HDR display is encoded for its swapchain: scRGB (1.0 = 80 cd/m²) and HDR10 (BT.2020, PQ):
/// SDR white at the SDR white luminance, an HDR highlight at its own; extended sRGB (an HDR canvas's, EDR's) as it
/// is, SDR white at 1.
pub fn hdr_frames_are_encoded_for_the_display(g: &mut Gpu) {
    let r = &mut g.renderer;
    r.set_video_target(HDR);
    r.device_mut().begin_frame();
    // A frame: SDR white, and 1000 cd/m² white (extended sRGB of 1000 / 203).
    let frame = r.device_mut().create_texture(2, 1, Format::Rgba16f, TextureUsage::SAMPLED).expect("a frame");
    let bright = srgb_encode(1000.0 / 203.0) as f32;
    let texels: Vec<u8> =
        [1.0f32, 1.0, 1.0, 1.0, bright, bright, bright, 1.0].iter().flat_map(|&v| to_half(v).to_ne_bytes()).collect();
    r.device_mut().upload(frame.id(), IRect::new(0, 0, 2, 1), &texels, 16);
    let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
    let scrgb = r.device_mut().create_texture(2, 1, Format::Rgba16f, usage).expect("scRGB");
    let pq = r.device_mut().create_texture(2, 1, Format::Rgb10a2, usage).expect("HDR10");
    r.present_hdr(frame.id(), scrgb.id(), 0, HdrEncoding::ScRgb);
    r.present_hdr(frame.id(), pq.id(), 0, HdrEncoding::Pq);
    let extended = r.device_mut().create_texture(2, 1, Format::Rgba16f, usage).expect("extended sRGB");
    r.present_hdr(frame.id(), extended.id(), 0, HdrEncoding::ExtendedSrgb);
    r.flush();
    let s: Vec<f32> = r
        .device_mut()
        .read_pixels(scrgb.id(), IRect::new(0, 0, 2, 1))
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| half(u16::from_ne_bytes(*b)))
        .collect();
    let p = r.device_mut().read_pixels(pq.id(), IRect::new(0, 0, 2, 1));
    let e: Vec<f32> = r
        .device_mut()
        .read_pixels(extended.id(), IRect::new(0, 0, 2, 1))
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| half(u16::from_ne_bytes(*b)))
        .collect();
    r.device_mut().end_frame(false);
    r.end_frame();
    r.set_video_target(VideoTarget::default());
    check!((s[0] - 203.0 / 80.0).abs() < 0.01, "  scRGB SDR white: {}", s[0]);
    check!((s[4] - 1000.0 / 80.0).abs() < 0.06, "  scRGB 1000 cd/m²: {}", s[4]);
    check!((e[0] - 1.0).abs() < 0.005, "  extended sRGB SDR white: {}", e[0]);
    check!((e[4] - bright).abs() < 0.01, "  extended sRGB 1000 cd/m²: {}, want {bright}", e[4]);
    let red10 = |px: &[u8]| (u32::from_ne_bytes([px[0], px[1], px[2], px[3]]) & 0x3ff) as f64 / 1023.0;
    let (white, high) = (red10(&p[0..4]), red10(&p[4..8]));
    check!((white - nits_to_pq(203.0)).abs() < 1.5 / 1023.0, "  HDR10 SDR white: {white}, want {}", nits_to_pq(203.0));
    check!((high - nits_to_pq(1000.0)).abs() < 2.0 / 1023.0, "  HDR10 1000 cd/m²: {high}, want {}", nits_to_pq(1000.0));
}

/// (stage 17 V8) Colour transforms and dynamic metadata, each against the CPU model (kompoz-graphics'
/// `video::cpu`, itself checked against the curves' published values): log footage shown as log by default (its code
/// values as they are), made viewable by an input-stage LUT (S-Log3 to SDR BT.709), a creative LUT at the display
/// stage, and HDR10+'s scene peak replacing MaxCLL in the tone mapping.
pub fn colour_transforms_and_dynamic_metadata_match_the_model(g: &mut Gpu) {
    use kompoz_video::cpu::{SdrTarget, to_rgba};
    use kompoz_video::{ColorTransfer, ColorTransform, DynamicHdr, LogCurve, LogView, Lut3d, LutStage};
    let probes = [(1, 1), (6, 1), (1, 6), (6, 6)];
    let log =
        VideoColor { transfer: ColorTransfer::Log(LogCurve::SLog3), range: ColorRange::Full, ..VideoColor::BT709 };
    let codes: [[u16; 3]; 4] = [[100, 128, 128], [105, 128, 128], [150, 100, 160], [240, 140, 110]];
    let frame = || quadrant_frame(8, 8, codes, false, log);
    let invert = Arc::new(Lut3d::from_fn(17, |c| [1.0 - c[0], 1.0 - c[1], c[2] * 0.5]));
    let transforms = [
        ("as log", ColorTransform::None),
        ("S-Log3 to SDR", ColorTransform::ToDisplay { curve: None, view: LogView::Sdr }),
        ("display LUT", ColorTransform::Lut { lut: invert.clone(), stage: LutStage::Display }),
        ("S-Log3 then LUT", ColorTransform::ToDisplayThenLut { curve: None, lut: invert }),
    ];
    for (name, transform) in transforms {
        let lut = transform.resolve(log.transfer).map(Arc::new);
        let model = frame();
        model.set_lut(lut.clone());
        let (_, _, want) = to_rgba(&model, SdrTarget::default()).expect("in memory");
        let drawn = frame();
        drawn.set_lut(lut);
        let got = draw(g, drawn, 8, 8, SDR);
        for &(x, y) in &probes {
            let i = (y * 8 + x) as usize * 4;
            let w = [want[i], want[i + 1], want[i + 2]];
            check!(off(got.at(x, y), w) <= 3, "  {name} at ({x}, {y}): {:?}, want {w:?}", got.at(x, y));
        }
    }
    // HDR10+: a dark scene (peak 400 cd/m²) of a 4000 cd/m² film keeps its 300 cd/m² gray (tone mapped from 400, not
    // from 4000).
    let color = VideoColor {
        hdr: Some(HdrMetadata { max_content_light_level: 4000.0, ..HdrMetadata::default() }),
        ..VideoColor::from_h273(9, 16, 9, false, 2160)
    };
    let codes: [[u16; 3]; 4] = [ycbcr10([nits_to_pq(300.0); 3], YCbCrMatrix::Bt2020); 4];
    let mut model = quadrant_frame(8, 8, codes, true, color);
    model.dynamic_hdr = Some(DynamicHdr { scene_peak_nits: 400.0, ..DynamicHdr::default() });
    let (_, _, want) = to_rgba(&model, SdrTarget::default()).expect("in memory");
    let mut drawn = quadrant_frame(8, 8, codes, true, color);
    drawn.dynamic_hdr = model.dynamic_hdr;
    let got = draw(g, drawn, 8, 8, SDR);
    let e = (codes[0][0] as f64 - 64.0) / 876.0;
    let scene = byte(srgb_encode(eetf(pq_to_nits(e), 400.0, 203.0) / 203.0));
    let film = byte(srgb_encode(eetf(pq_to_nits(e), 4000.0, 203.0) / 203.0));
    check!(scene != film, "  the scene's and the film's peaks tone map alike ({scene})");
    check!(off(got.at(1, 1), [scene; 3]) <= 2, "  HDR10+ scene peak: {:?}, want {scene} (not {film})", got.at(1, 1));
    check!(off(got.at(1, 1), [want[36], want[37], want[38]]) <= 2, "  HDR10+ vs the CPU model: {:?}", &want[36..39]);
}

/// (stage 18) A native video layer's buffer gets the frame as the window's renderer draws it (`video_layer`): fitted
/// into the buffer with black around, through its colour transform's LUT; an HDR10+ frame tone mapped to its scene's
/// peak for an SDR layer, kept as light for an scRGB one, and tone mapped to the display's headroom for an extended
/// one (Android 14's extended range).
pub fn layer_buffers_get_the_frame_as_the_window_draws_it(g: &mut Gpu) {
    use kompoz_video::cpu::{SdrTarget, to_rgba};
    use kompoz_video::layer::{LayerDraw, LayerScratch, fitted};
    use kompoz_video::{ColorTransform, DynamicHdr, Lut3d, LutStage};
    let mut scratch = LayerScratch::default();
    let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
    // SDR through a display LUT, 8 × 8 fitted into 16 × 8.
    let codes: [[u16; 3]; 4] = [[100, 128, 128], [105, 128, 128], [150, 100, 160], [200, 140, 110]];
    let lut = ColorTransform::Lut {
        lut: Arc::new(Lut3d::from_fn(17, |c| [1.0 - c[0], c[1], c[2] * 0.5])),
        stage: LutStage::Display,
    }
    .resolve(VideoColor::BT709.transfer)
    .map(Arc::new);
    let model = quadrant_frame(8, 8, codes, false, VideoColor::BT709);
    model.set_lut(lut.clone());
    let (_, _, want) = to_rgba(&model, SdrTarget::default()).expect("in memory");
    let frame = Arc::new(quadrant_frame(8, 8, codes, false, VideoColor::BT709));
    frame.set_lut(lut);
    let rect = fitted(frame.display_size, (16, 8));
    check!(rect == [4.0, 0.0, 8.0, 8.0], "  fitted: {rect:?}");
    let target = g.renderer.device_mut().create_texture(16, 8, Format::Rgba8, usage).expect("a buffer");
    let how = LayerDraw { rect, video: VideoTarget::default(), encoding: None };
    check!(scratch.draw(&mut g.renderer, &frame, target.id(), &how), "  drawn");
    g.renderer.device_mut().begin_frame();
    let got = g.renderer.device_mut().read_pixels(target.id(), IRect::new(0, 0, 16, 8));
    g.renderer.device_mut().end_frame(false);
    let at = |x: usize, y: usize| [got[(y * 16 + x) * 4], got[(y * 16 + x) * 4 + 1], got[(y * 16 + x) * 4 + 2]];
    for (x, y) in [(1, 1), (6, 1), (1, 6), (6, 6)] {
        let i = (y * 8 + x) * 4;
        let w = [want[i], want[i + 1], want[i + 2]];
        let p = at(x + 4, y);
        check!(off([p[0], p[1], p[2], 255], w) <= 3, "  layer at ({x}, {y}): {p:?}, want {w:?}");
    }
    check!(at(1, 4) == [0, 0, 0] && at(14, 4) == [0, 0, 0], "  black around: {:?} {:?}", at(1, 4), at(14, 4));
    // HDR10+: a 300 cd/m² grey in a 400 cd/m² scene of a 4000 cd/m² film.
    let color = VideoColor {
        hdr: Some(HdrMetadata { max_content_light_level: 4000.0, ..HdrMetadata::default() }),
        ..VideoColor::from_h273(9, 16, 9, false, 2160)
    };
    let grey: [[u16; 3]; 4] = [ycbcr10([nits_to_pq(300.0); 3], YCbCrMatrix::Bt2020); 4];
    let nits = pq_to_nits((grey[0][0] as f64 - 64.0) / 876.0);
    let hdr_frame = |dynamic: bool| {
        let mut f = quadrant_frame(8, 8, grey, true, color);
        f.dynamic_hdr = dynamic.then_some(DynamicHdr { scene_peak_nits: 400.0, ..DynamicHdr::default() });
        Arc::new(f)
    };
    let full = [0.0, 0.0, 8.0, 8.0];
    let sdr = g.renderer.device_mut().create_texture(8, 8, Format::Rgba8, usage).expect("an SDR buffer");
    let how = LayerDraw { rect: full, video: VideoTarget::default(), encoding: None };
    check!(scratch.draw(&mut g.renderer, &hdr_frame(true), sdr.id(), &how), "  HDR drawn for SDR");
    let half_floats = |g: &mut Gpu, id| -> Vec<f32> {
        g.renderer.device_mut().begin_frame();
        let b = g.renderer.device_mut().read_pixels(id, IRect::new(0, 0, 8, 8));
        g.renderer.device_mut().end_frame(false);
        b.as_chunks::<2>().0.iter().map(|b| half(u16::from_ne_bytes(*b))).collect()
    };
    g.renderer.device_mut().begin_frame();
    let px = g.renderer.device_mut().read_pixels(sdr.id(), IRect::new(0, 0, 8, 8));
    g.renderer.device_mut().end_frame(false);
    let scene = byte(srgb_encode(eetf(nits, 400.0, 203.0) / 203.0));
    check!(off([px[36], px[37], px[38], 255], [scene; 3]) <= 2, "  SDR layer, HDR10+: {:?}, want {scene}", &px[36..39]);
    let scrgb = g.renderer.device_mut().create_texture(8, 8, Format::Rgba16f, usage).expect("an scRGB buffer");
    let hdr = VideoTarget {
        hdr: true,
        sdr_white_nits: 203.0,
        peak_nits: 1000.0,
        headroom: 1000.0 / 203.0,
        wide_gamut: false,
    };
    let how = LayerDraw { rect: full, video: hdr, encoding: Some(HdrEncoding::ScRgb) };
    check!(scratch.draw(&mut g.renderer, &hdr_frame(true), scrgb.id(), &how), "  HDR drawn for scRGB");
    let v = half_floats(g, scrgb.id());
    check!(((v[36] as f64) - nits / 80.0).abs() < 0.04 * nits / 80.0, "  scRGB layer: {}, want {}", v[36], nits / 80.0);
    // Extended range, the display 2× SDR white now: the film's 4000 cd/m² tone mapped to 406, the scene's 400 not.
    let extended = g.renderer.device_mut().create_texture(8, 8, Format::Rgba16f, usage).expect("an extended buffer");
    let two = VideoTarget { peak_nits: 406.0, headroom: 2.0, ..hdr };
    let how = LayerDraw { rect: full, video: two, encoding: Some(HdrEncoding::ExtendedLinear) };
    for (dynamic, peak) in [(true, 400.0), (false, 4000.0)] {
        check!(scratch.draw(&mut g.renderer, &hdr_frame(dynamic), extended.id(), &how), "  HDR drawn extended");
        let v = half_floats(g, extended.id());
        let want = eetf(nits, peak, 406.0) / 203.0;
        check!(
            ((v[36] as f64) - want).abs() < 0.03 * want,
            "  extended layer (scene peak {peak}): {}, want {want}",
            v[36]
        );
    }
}

/// A frame's buffer goes back to its decoder only once the GPU is done with the pass that read it: not when the
/// bitmap lets go of it, but when the device's frame that drew it has finished.
pub fn frames_go_back_once_the_gpu_is_done(g: &mut Gpu) {
    let released = Arc::new(AtomicBool::new(false));
    let flag = released.clone();
    let frame = GpuVideoFrame::new(
        2,
        2,
        VideoPixelFormat::Rgba8,
        VideoColor::BT709,
        kompoz_video::VideoBuffer::Planes {
            data: Box::new(vec![255u8; 16]),
            planes: vec![PlaneLayout { offset: 0, stride: 8 }],
        },
        Some(Box::new(move || flag.store(true, Ordering::SeqCst))),
    );
    {
        let bitmap = ImageBitmap::new(2, 2, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
        bitmap.show_video_frame(Arc::new(frame));
        let src = Rect::new(0.0, 0.0, 2.0, 2.0);
        g.render(2, 2, |c| c.draw_image(&bitmap, src, src, 1.0, FilterQuality::None));
    }
    check!(!released.load(Ordering::SeqCst), "  given back while the device's frame may still read it");
    // The device's frames in flight come round: its frame waited for, what it kept let go of.
    for _ in 0..4 {
        g.render(1, 1, |_| {});
    }
    check!(released.load(Ordering::SeqCst), "  not given back after the GPU was done");
}

fn to_half(v: f32) -> u16 {
    // (Exact for the values used here: 1.0 and a value rounded to a half's precision is fine.)
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = ((bits & 0x7f_ffff) + 0x1000) >> 13;
    sign | (((exp as u16) << 10) + mantissa as u16)
}

/// A dmabuf holding `bytes` (from the kernel's udmabuf: a memfd's pages as a dmabuf), its descriptor; none where the
/// system has no udmabuf (or the user may not open it).
#[cfg(all(target_os = "linux", not(target_os = "android")))]
fn udmabuf(bytes: &[u8]) -> Option<i32> {
    use std::os::raw::{c_char, c_int, c_long, c_uint, c_ulong};
    unsafe extern "C" {
        fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
        fn ftruncate(fd: c_int, length: c_long) -> c_int;
        fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
        fn open(path: *const c_char, flags: c_int, ...) -> c_int;
        fn close(fd: c_int) -> c_int;
        fn pwrite(fd: c_int, buf: *const u8, count: usize, offset: c_long) -> isize;
    }
    #[repr(C)]
    struct Create {
        memfd: u32,
        flags: u32,
        offset: u64,
        size: u64,
    }
    const MFD_ALLOW_SEALING: c_uint = 2;
    const F_ADD_SEALS: c_int = 1033;
    const F_SEAL_SHRINK: c_int = 2;
    const O_RDWR: c_int = 2;
    const UDMABUF_CREATE: c_ulong = 0x4018_7542;
    let size = bytes.len().div_ceil(4096) * 4096;
    // SAFETY: plain system calls on descriptors this function opens and closes; the buffers outlive the calls.
    unsafe {
        let memfd = memfd_create(c"kompoz-video-test".as_ptr(), MFD_ALLOW_SEALING);
        if memfd < 0 {
            return None;
        }
        let ok = ftruncate(memfd, size as c_long) == 0
            && pwrite(memfd, bytes.as_ptr(), bytes.len(), 0) == bytes.len() as isize
            && fcntl(memfd, F_ADD_SEALS, F_SEAL_SHRINK) == 0;
        let dev = open(c"/dev/udmabuf".as_ptr(), O_RDWR);
        let mut create = Create { memfd: memfd as u32, flags: 0, offset: 0, size: size as u64 };
        let buf = if ok && dev >= 0 { ioctl(dev, UDMABUF_CREATE, &mut create as *mut Create) } else { -1 };
        if dev >= 0 {
            close(dev);
        }
        close(memfd);
        (buf >= 0).then_some(buf)
    }
}

#[cfg(all(target_os = "linux", not(target_os = "android")))]
fn close_fd(fd: i32) {
    unsafe extern "C" {
        fn close(fd: i32) -> i32;
    }
    // SAFETY: the test's own descriptor (an importer duplicates what it imports).
    unsafe { close(fd) };
}

/// A decoder's dmabuf (NV12 and P010 in one buffer, linear, rows aligned as decoders align them) is imported where
/// it is — no copy — and drawn as the same frame in memory is; each buffer imported once while its frames keep
/// coming, given back once the GPU is done.
#[cfg(all(target_os = "linux", not(target_os = "android")))]
pub fn dmabuf_frames_are_imported(g: &mut Gpu) {
    use kompoz_gpu::device::Device;
    use kompoz_video::{DmaBufPlane, VideoBuffer, drm};
    // What it says it takes: linear NV12 and P010 at least (every Mesa driver, lavapipe).
    let formats = g.device.dmabuf_formats();
    let name = g.device.device_name();
    println!(
        "  dmabufs taken: {} (fourcc, modifier) pairs; render node {:?}",
        formats.len(),
        g.device.drm_render_node()
    );
    if name.contains("NVIDIA") {
        // (NVIDIA's driver takes the import but its GPU can't read udmabuf's pages: the frame's pass never ends. Its
        // own decoders' buffers are what it imports — the engines ask only the renderer's DRM device for them.)
        println!("  (NVIDIA: dmabufs of udmabuf not tried)");
        return;
    }
    if formats.is_empty() {
        // (A driver without VK_EXT_external_memory_dma_buf and VK_EXT_image_drm_format_modifier: CI's older
        // lavapipe. The engines then ask for frames in memory.)
        println!("  (this device imports no dmabufs)");
        return;
    }
    for format in [VideoPixelFormat::Nv12, VideoPixelFormat::P010] {
        let code = drm::of(format).expect("a fourcc");
        check!(formats.contains(&(code, drm::MOD_LINEAR)), "  {format:?} linear isn't taken: {formats:x?}");
    }
    let colors: [[f64; 3]; 4] = [[0.8, 0.1, 0.1], [0.1, 0.7, 0.2], [0.15, 0.2, 0.9], [0.5, 0.5, 0.5]];
    for ten in [false, true] {
        let codes: [[u16; 3]; 4] = std::array::from_fn(|q| {
            if ten {
                ycbcr10(colors[q], YCbCrMatrix::Bt709)
            } else {
                ycbcr8(colors[q], YCbCrMatrix::Bt709, false).map(u16::from)
            }
        });
        let reference = draw(g, quadrant_frame(16, 16, codes, ten, VideoColor::BT709), 16, 16, SDR);
        // The same planes in a dmabuf, rows 256 bytes apart.
        let in_memory = quadrant_frame(16, 16, codes, ten, VideoColor::BT709);
        let VideoBuffer::Planes { data, planes } = &in_memory.buffer else { unreachable!() };
        let data: &[u8] = (**data).as_ref();
        let sample = if ten { 2 } else { 1 };
        let stride = 256usize;
        let mut bytes = vec![0u8; stride * 16 + stride * 8];
        for y in 0..16 {
            let row = &data[planes[0].offset + y * planes[0].stride..][..16 * sample];
            bytes[y * stride..y * stride + row.len()].copy_from_slice(row);
        }
        for y in 0..8 {
            let row = &data[planes[1].offset + y * planes[1].stride..][..16 * sample];
            bytes[stride * 16 + y * stride..stride * 16 + y * stride + row.len()].copy_from_slice(row);
        }
        let Some(fd) = udmabuf(&bytes) else {
            println!("  (no udmabuf here: dmabuf imports not tried)");
            return;
        };
        let released = Arc::new(AtomicBool::new(false));
        let flag = released.clone();
        let format = if ten { VideoPixelFormat::P010 } else { VideoPixelFormat::Nv12 };
        let make = |release: Option<Box<dyn FnOnce() + Send>>| {
            let mut f = GpuVideoFrame::new(
                16,
                16,
                format,
                VideoColor::BT709,
                VideoBuffer::DmaBuf {
                    planes: vec![
                        DmaBufPlane { fd, offset: 0, stride: stride as u64 },
                        DmaBufPlane { fd, offset: (stride * 16) as u64, stride: stride as u64 },
                    ],
                    fourcc: drm::of(format).expect("a fourcc"),
                    modifier: drm::MOD_LINEAR,
                },
                release,
            );
            f.buffer_id = Some(fd as u64 + if ten { 1000 } else { 0 });
            f
        };
        let got = draw(g, make(Some(Box::new(move || flag.store(true, Ordering::SeqCst)))), 16, 16, SDR);
        let imported = got.rgba.chunks(4).any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0);
        check!(imported, "  {format:?}: the dmabuf wasn't imported (nothing drawn)");
        if imported {
            let worst = (0..16)
                .flat_map(|y| (0..16).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let r = reference.at(x, y);
                    off(got.at(x, y), [r[0], r[1], r[2]])
                })
                .max()
                .unwrap_or(0);
            check!(worst <= 1, "  {format:?}: the dmabuf's frame is off the same frame in memory by {worst}");
        }
        // Again (the decoder's pool coming round): the import kept, the frame drawn alike.
        let again = draw(g, make(None), 16, 16, SDR);
        check!(again.rgba == got.rgba, "  {format:?}: the buffer's second frame differs");
        for _ in 0..4 {
            g.render(1, 1, |_| {});
        }
        check!(released.load(Ordering::SeqCst), "  {format:?}: the dmabuf frame wasn't given back");
        close_fd(fd);
    }
}
