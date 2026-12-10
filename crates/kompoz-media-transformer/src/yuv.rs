//! The rendered frame made what an encoder takes: an SDR frame's RGBA (BT.709, BT.1886-encoded, 8 bits) as NV12
//! (BT.709 limited range); an HDR frame's half floats (sRGB-encoded past 1.0, 1.0 = SDR white, BT.709's primaries:
//! the renderer's HDR target) as P010 (BT.2020 limited range, PQ or HLG). 4:2:0 chroma from each 2 × 2 block's
//! mean; rows split between a few threads. The curves go through tables indexed by half floats' bits (as precise
//! as the frame is).

use kompoz_graphics::video::ColorTransfer;
use kompoz_graphics::video::cpu::{nits_to_pq, scene_to_hlg, srgb_decode};
use kompoz_graphics::video::grading::{HLG_PEAK, LOOK_SDR_WHITE};
use kompoz_media_engine::export::YuvLayout;
use std::sync::OnceLock;

/// A half float's bits as an `f32`.
pub fn half_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = ((h >> 10) & 0x1f) as i32;
    let mant = (h & 0x3ff) as f32;
    sign * match exp {
        0 => mant * (2f32).powi(-24),
        31 => {
            if mant == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + mant / 1024.0) * (2f32).powi(exp - 15),
    }
}

/// An `f32` (≥ 0) as a half float's bits (truncated; past its range: its largest).
pub fn f32_to_half(v: f32) -> u16 {
    if v.is_nan() || v <= 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    if exp >= 31 {
        return 0x7bff;
    }
    if exp <= 0 {
        // (subnormal)
        let mant = (bits & 0x7f_ffff) | 0x80_0000;
        let shift = 14 - exp;
        return if shift > 24 { 0 } else { (mant >> shift) as u16 };
    }
    ((exp as u16) << 10) | ((bits >> 13) & 0x3ff) as u16
}

struct Tables {
    /// A half float (extended sRGB-encoded) to linear light.
    decode: Vec<f32>,
    /// A half float (linear light relative to SDR white) to PQ.
    pq: Vec<f32>,
    /// A half float (scene light 0..1) to HLG.
    hlg: Vec<f32>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let all = || (0..=u16::MAX).map(half_to_f32);
        Tables {
            decode: all().map(|v| if v.is_finite() { srgb_decode(v) } else { 0.0 }).collect(),
            pq: all().map(|v| if v.is_finite() && v > 0.0 { nits_to_pq(v * LOOK_SDR_WHITE) } else { 0.0 }).collect(),
            hlg: all().map(|v| if v.is_finite() && v > 0.0 { scene_to_hlg(v) } else { 0.0 }).collect(),
        }
    })
}

/// BT.709's primaries to BT.2020's (linear light).
const BT709_TO_2020: [[f32; 3]; 3] =
    [[0.627_404, 0.329_283, 0.043_313], [0.069_097, 0.919_540, 0.011_362], [0.016_391, 0.088_013, 0.895_595]];

/// Rows `y0..y1` (even) of the output, by `rows` (a pair of rows of R'G'B' codes 0..1 at a time) into `out`.
#[allow(clippy::too_many_arguments)]
fn convert_rows(
    layout: &YuvLayout,
    y0: usize,
    y1: usize,
    luma: &mut [u8],
    chroma: &mut [u8],
    ten_bit: bool,
    weights: [f32; 3],
    (cb_div, cr_div): (f32, f32),
    pixel: &(dyn Fn(usize, usize) -> [f32; 3] + Sync),
) {
    let (w, h) = (layout.width as usize, layout.height as usize);
    let (y_off, y_scale, c_off, c_scale, max) =
        if ten_bit { (64.0, 876.0, 512.0, 896.0, 1023.0) } else { (16.0, 219.0, 128.0, 224.0, 255.0) };
    let put = |buf: &mut [u8], at: usize, v: f32| {
        let q = (v.round()).clamp(0.0, max) as u16;
        if ten_bit {
            let b = (q << 6).to_le_bytes();
            buf[at] = b[0];
            buf[at + 1] = b[1];
        } else {
            buf[at] = q as u8;
        }
    };
    let bytes = if ten_bit { 2 } else { 1 };
    let mut row = vec![[0.0f32; 3]; w];
    let mut sums = vec![[0.0f32; 3]; w.div_ceil(2)];
    for y in (y0..y1).step_by(2) {
        sums.iter_mut().for_each(|s| *s = [0.0; 3]);
        for dy in 0..2 {
            let yy = (y + dy).min(h - 1);
            for (x, p) in row.iter_mut().enumerate() {
                *p = pixel(x, yy);
            }
            if y + dy < h {
                let line = (y + dy - y0) * layout.stride;
                for (x, p) in row.iter().enumerate() {
                    let l = weights[0] * p[0] + weights[1] * p[1] + weights[2] * p[2];
                    put(luma, line + x * bytes, y_off + y_scale * l);
                }
            }
            for (x, p) in row.iter().enumerate() {
                let s = &mut sums[x / 2];
                s[0] += p[0];
                s[1] += p[1];
                s[2] += p[2];
            }
        }
        let line = (y - y0) / 2 * layout.stride;
        for (cx, s) in sums.iter().enumerate() {
            let n = if 2 * cx + 1 < w { 4.0 } else { 2.0 };
            let p = [s[0] / n, s[1] / n, s[2] / n];
            let l = weights[0] * p[0] + weights[1] * p[1] + weights[2] * p[2];
            put(chroma, line + cx * 2 * bytes, c_off + c_scale * (p[2] - l) / cb_div);
            put(chroma, line + cx * 2 * bytes + bytes, c_off + c_scale * (p[0] - l) / cr_div);
        }
    }
}

/// Converts with `pixel` (R'G'B' codes of the frame's pixel) into `out` (`layout.len()` bytes), rows in bands
/// across threads.
fn convert(
    layout: &YuvLayout,
    out: &mut [u8],
    ten_bit: bool,
    weights: [f32; 3],
    divs: (f32, f32),
    pixel: &(dyn Fn(usize, usize) -> [f32; 3] + Sync),
) {
    let h = layout.height as usize;
    let (luma, chroma) = out.split_at_mut(layout.stride * layout.slice_height);
    // (one band a thread, so the conversion ends with the slowest one: fast cores only)
    let threads = kompoz_cpus::fast_cores().clamp(1, 4);
    // (bands of even rows)
    let band = (h.div_ceil(threads) + 1) & !1;
    std::thread::scope(|scope| {
        let mut luma = &mut luma[..];
        let mut chroma = &mut chroma[..];
        let mut y0 = 0;
        while y0 < h {
            let y1 = (y0 + band).min(h);
            let rows = y1 - y0;
            let (l_band, l_rest) = luma.split_at_mut((rows * layout.stride).min(luma.len()));
            let (c_band, c_rest) = chroma.split_at_mut((rows.div_ceil(2) * layout.stride).min(chroma.len()));
            luma = l_rest;
            chroma = c_rest;
            scope.spawn(move || convert_rows(layout, y0, y1, l_band, c_band, ten_bit, weights, divs, pixel));
            y0 = y1;
        }
    });
}

/// An SDR frame's RGBA (opaque, 8 bits, BT.709 BT.1886-encoded) as NV12 in `layout`.
pub fn rgba8_to_nv12(rgba: &[u8], layout: &YuvLayout) -> Vec<u8> {
    let mut out = vec![0u8; layout.len()];
    let w = layout.width as usize;
    let pixel = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        [rgba[i] as f32 / 255.0, rgba[i + 1] as f32 / 255.0, rgba[i + 2] as f32 / 255.0]
    };
    convert(layout, &mut out, false, [0.2126, 0.7152, 0.0722], (1.8556, 1.5748), &pixel);
    out
}

/// An HDR frame's half floats (RGBA, 8 bytes a pixel) as P010 in `layout`, PQ or HLG (BT.2020).
pub fn half_floats_to_p010(halves: &[u8], layout: &YuvLayout, transfer: ColorTransfer) -> Vec<u8> {
    let t = tables();
    let mut out = vec![0u8; layout.len()];
    let w = layout.width as usize;
    let hlg = transfer == ColorTransfer::Hlg;
    let gamma = 1.2f32;
    let pixel = |x: usize, y: usize| {
        let i = (y * w + x) * 8;
        let h = |k: usize| u16::from_le_bytes([halves[i + k], halves[i + k + 1]]);
        let lin = [t.decode[h(0) as usize], t.decode[h(2) as usize], t.decode[h(4) as usize]];
        let m = &BT709_TO_2020;
        let c: [f32; 3] = std::array::from_fn(|r| (m[r][0] * lin[0] + m[r][1] * lin[1] + m[r][2] * lin[2]).max(0.0));
        if hlg {
            // Display light (cd/m² at HLG's peak) to scene light through the OOTF's inverse, then HLG.
            let nits = c.map(|v| (v * LOOK_SDR_WHITE).min(HLG_PEAK));
            let yd = ((0.2627 * nits[0] + 0.6780 * nits[1] + 0.0593 * nits[2]) / HLG_PEAK).max(1e-9);
            let k = yd.powf((1.0 - gamma) / gamma) / HLG_PEAK;
            nits.map(|n| t.hlg[f32_to_half(n * k) as usize])
        } else {
            c.map(|v| t.pq[f32_to_half(v) as usize])
        }
    };
    convert(layout, &mut out, true, [0.2627, 0.6780, 0.0593], (1.8814, 1.4746), &pixel);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::video::cpu::srgb_encode;

    #[test]
    fn halves_round_trip() {
        for v in [0.0f32, 1.0, 0.5, 0.123, 4.5, 49.0, 1e-5] {
            let back = half_to_f32(f32_to_half(v));
            assert!((back - v).abs() <= v * 1e-3 + 1e-7, "{v} -> {back}");
        }
        assert_eq!(half_to_f32(0x3c00), 1.0);
        assert_eq!(f32_to_half(1.0), 0x3c00);
    }

    #[test]
    fn sdr_white_black_and_red_become_bt709_codes() {
        let layout = YuvLayout::packed(4, 2, false);
        let mut rgba = Vec::new();
        for i in 0..8 {
            rgba.extend_from_slice(match i % 4 {
                0 | 1 => &[255, 255, 255, 255],
                _ => &[0, 0, 0, 255],
            });
        }
        let yuv = rgba8_to_nv12(&rgba, &layout);
        assert_eq!(&yuv[..4], &[235, 235, 16, 16]);
        // (chroma of white and of black: neutral)
        assert_eq!(&yuv[8..12], &[128, 128, 128, 128]);
        let red = rgba8_to_nv12(&[255, 0, 0, 255].repeat(4), &YuvLayout::packed(2, 2, false));
        // BT.709 red: Y 63, Cb 102, Cr 240.
        assert_eq!((red[0], red[4], red[5]), (63, 102, 240));
    }

    #[test]
    fn hdr_halves_become_pq_and_hlg_codes() {
        let halves = |v: f32| -> Vec<u8> {
            let e = f32_to_half(srgb_encode(v)).to_le_bytes();
            let one = f32_to_half(1.0).to_le_bytes();
            [e, e, e, one].concat().repeat(4)
        };
        let layout = YuvLayout::packed(2, 2, true);
        let code = |yuv: &[u8]| u16::from_le_bytes([yuv[0], yuv[1]]) >> 6;
        // SDR white (203 cd/m²) is PQ 0.58: 10-bit limited 64 + 876 × 0.58 ≈ 572.
        let white = half_floats_to_p010(&halves(1.0), &layout, ColorTransfer::Pq);
        assert!((code(&white) as i32 - 572).abs() <= 2, "{}", code(&white));
        // 1000 cd/m² (≈ 4.93 × SDR white) is PQ 0.7518: ≈ 723.
        let bright = half_floats_to_p010(&halves(1000.0 / 203.0), &layout, ColorTransfer::Pq);
        assert!((code(&bright) as i32 - 723).abs() <= 2, "{}", code(&bright));
        // HLG: 1000 cd/m² is its peak, 1.0: 940; SDR white near 0.75 (BT.2408): ≈ 721.
        let peak = half_floats_to_p010(&halves(1000.0 / 203.0), &layout, ColorTransfer::Hlg);
        assert!((code(&peak) as i32 - 940).abs() <= 2, "{}", code(&peak));
        let hlg_white = half_floats_to_p010(&halves(1.0), &layout, ColorTransfer::Hlg);
        assert!((code(&hlg_white) as i32 - 721).abs() <= 6, "{}", code(&hlg_white));
        // Neutral chroma: 512.
        let cb = u16::from_le_bytes([white[8], white[9]]) >> 6;
        assert!((cb as i32 - 512).abs() <= 1, "{cb}");
    }
}
