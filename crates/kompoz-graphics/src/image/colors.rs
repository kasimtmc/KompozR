//! The colors a decoded picture is in. A picture whose file says other than sRGB (an ICC profile, a PNG's cICP, cHRM
//! and gAMA) keeps its 8 bits in its own primaries, with sRGB's curve: what the renderer converts as it draws
//! ([`ImageColors`]) — nothing lost where a window shows more than sRGB, a Display P3 photo's bytes left as they were
//! decoded — and what is converted on the CPU where its pixels are read. Only a curve that isn't sRGB's is changed as
//! the picture is decoded (a table's lookup a byte); an sRGB picture is left alone.

use crate::colorspace::{ColorSpace, ColorSpaces, Rgb, same_space};
use crate::video::cpu::{eetf, hlg_to_scene, pq_to_nits, srgb_encode};
use crate::video::grading::{Matrix3, apply, invert, mul, rgb_to_xyz};
use crate::video::{ColorPrimaries, ColorTransfer, SdrCurve};
use std::sync::{Mutex, OnceLock};

/// Cones' response to XYZ (Bradford's), which white points are adapted by.
const BRADFORD: Matrix3 = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];
/// The white SDR pictures are shown at, in cd/m² (BT.2408's reference white): what an HDR one is tone mapped to.
const SDR_WHITE: f32 = 203.0;
/// How far a matrix may be from the identity and still be sRGB's primaries (profiles round theirs differently).
const SAME_PRIMARIES: f32 = 0.008;

const IDENTITY: Matrix3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The colors of a bitmap's 8-bit pixels that aren't sRGB's: their primaries, as the matrix from their linear light to
/// sRGB's (white to white; what is outside sRGB comes out past 0..1). Their curve is sRGB's.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ImageColors {
    pub to_srgb: Matrix3,
}

impl ImageColors {
    /// Display P3's.
    pub fn display_p3() -> ImageColors {
        ImageColors::of(ColorPrimaries::DisplayP3.chromaticities()).unwrap_or(ImageColors { to_srgb: IDENTITY })
    }

    /// Those of red, green, blue and white at these chromaticities; none where they are sRGB's, or no colors at all.
    pub(super) fn of(chromaticities: [(f32, f32); 4]) -> Option<ImageColors> {
        // (white adapted to sRGB's, by what both do to the cones)
        let white = |(x, y): (f32, f32)| apply(&BRADFORD, [x / y, 1.0, (1.0 - x - y) / y]);
        let srgb = ColorPrimaries::Bt709.chromaticities();
        let (from, to) = (white(chromaticities[3]), white(srgb[3]));
        let scale: Matrix3 =
            std::array::from_fn(|i| std::array::from_fn(|j| if i == j { to[i] / from[i] } else { 0.0 }));
        let adapt = mul(&invert(&BRADFORD), &mul(&scale, &BRADFORD));
        let matrix = mul(&invert(&rgb_to_xyz(srgb)), &mul(&adapt, &rgb_to_xyz(chromaticities)));
        ImageColors::of_matrix(matrix).flatten()
    }

    /// The colors `to_srgb` makes sRGB (its white brought to white exactly): none inside where they are sRGB's; none
    /// where they are no colors (not a matrix of three primaries around a white).
    pub(super) fn of_matrix(to_srgb: Matrix3) -> Option<Option<ImageColors>> {
        let white = apply(&to_srgb, [1.0; 3]);
        if !white.iter().all(|w| (0.8..1.25).contains(w)) {
            return None;
        }
        let m: Matrix3 = std::array::from_fn(|i| to_srgb[i].map(|v| v / white[i]));
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        let sound = m.iter().flatten().all(|v| v.is_finite() && v.abs() < 16.0) && det.abs() > 1e-3;
        sound.then(|| Some(ImageColors { to_srgb: m }).filter(|c| !c.near(&IDENTITY)))
    }

    /// Those of `space`'s primaries and white (whatever its curve); none where they are sRGB's.
    pub(super) fn of_primaries(space: &Rgb) -> Option<ImageColors> {
        let (p, w) = (space.primaries(), space.white_point());
        ImageColors::of([(p[0], p[1]), (p[2], p[3]), (p[4], p[5]), (w.x, w.y)])
    }

    /// Whether these are the same primaries (none: sRGB's), as near as profiles round them.
    pub(super) fn same(a: Option<ImageColors>, b: Option<ImageColors>) -> bool {
        ImageColors::or_srgb(a).near(&ImageColors::or_srgb(b).to_srgb)
    }

    fn or_srgb(colors: Option<ImageColors>) -> ImageColors {
        colors.unwrap_or(ImageColors { to_srgb: IDENTITY })
    }

    fn near(&self, m: &Matrix3) -> bool {
        self.to_srgb.iter().flatten().zip(m.iter().flatten()).all(|(a, b)| (a - b).abs() < SAME_PRIMARIES)
    }

    /// The color space a bitmap in them says it is in: the built-in one of these primaries, else (an error's side)
    /// one made of them.
    pub(super) fn color_space(&self) -> Result<&'static Rgb, Box<Rgb>> {
        let known: [&'static Rgb; 4] =
            [&ColorSpaces::DisplayP3, &ColorSpaces::AdobeRgb, &ColorSpaces::Bt2020, &ColorSpaces::ProPhotoRgb];
        for space in known {
            if ImageColors::of_primaries(space).is_some_and(|c| c.near(&self.to_srgb)) {
                return Ok(space);
            }
        }
        let xyz = mul(&rgb_to_xyz(ColorPrimaries::Bt709.chromaticities()), &self.to_srgb);
        let Some(curve) = ColorSpaces::Srgb.transfer_parameters() else { return Ok(&ColorSpaces::Srgb) };
        // (by columns, as Compose's matrices are)
        let columns: [f32; 9] = std::array::from_fn(|i| xyz[i % 3][i / 3]);
        Err(Box::new(Rgb::with_parameters("Image", &columns, curve)))
    }

    /// Straight RGBA pixels in these colors made sRGB, what is outside it clipped.
    pub fn convert(&self, rgba: &mut [u8]) {
        let m = &self.to_srgb;
        let t = tables();
        each_band(rgba, &|band| {
            for p in band.as_chunks_mut::<4>().0 {
                let light = [t.decode[p[0] as usize], t.decode[p[1] as usize], t.decode[p[2] as usize]];
                for (out, row) in p[..3].iter_mut().zip(m) {
                    *out = t.encode(row[0] * light[0] + row[1] * light[1] + row[2] * light[2]);
                }
            }
        });
    }
}

/// `work` on bands of `rgba` (whole pixels), on a few threads where there is much of it.
fn each_band(rgba: &mut [u8], work: &(dyn Fn(&mut [u8]) + Sync)) {
    const BAND: usize = 1 << 20;
    if rgba.len() < 4 * BAND || cfg!(target_family = "wasm") {
        return work(rgba);
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let bands = Mutex::new(rgba.chunks_mut(BAND));
    let run = || {
        loop {
            // (the lock let go before the work)
            let band = bands.lock().unwrap_or_else(|e| e.into_inner()).next();
            let Some(band) = band else { return };
            work(band);
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            // (Where no more threads can be had, the others do it.)
            let _ = std::thread::Builder::new().spawn_scoped(scope, run);
        }
        run();
    });
}

/// sRGB's curve in tables.
struct Tables {
    decode: [f32; 256],
    /// 0..255 at every 1/4096 of linear light (read in between: off by less than a hundredth).
    encode: Vec<f32>,
}

const ENCODE_STEPS: f32 = 4096.0;

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| Tables {
        decode: std::array::from_fn(|i| srgb_decode(i as f32 / 255.0)),
        encode: (0..=ENCODE_STEPS as usize + 1).map(|i| 255.0 * srgb_encode(i as f32 / ENCODE_STEPS)).collect(),
    })
}

impl Tables {
    /// Linear light as sRGB's 8 bits.
    fn encode(&self, v: f32) -> u8 {
        let at = v.clamp(0.0, 1.0) * ENCODE_STEPS;
        let i = at as usize;
        let (a, b) = (self.encode[i], self.encode[i + 1]);
        (a + (b - a) * (at - i as f32) + 0.5).min(255.0) as u8
    }
}

fn srgb_decode(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// A channel's curve: its values (0..1) to linear light.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Curve {
    Srgb,
    /// ICC's parametric curve of type 4 (the others are it with some of its numbers 0 or 1):
    /// (a x + b)^g + e from d up, c x + f below.
    Parametric {
        g: f32,
        a: f32,
        b: f32,
        c: f32,
        d: f32,
        e: f32,
        f: f32,
    },
    /// Its values at even steps, of 65535.
    Table(Vec<u16>),
}

impl Curve {
    pub(super) fn gamma(g: f32) -> Curve {
        Curve::Parametric { g, a: 1.0, b: 0.0, c: 0.0, d: 0.0, e: 0.0, f: 0.0 }
    }

    /// (NaN where a hostile one's numbers have none: see [`valid`](Curve::valid).)
    pub(super) fn light(&self, x: f32) -> f32 {
        let v = match self {
            Curve::Srgb => srgb_decode(x),
            Curve::Parametric { g, a, b, c, d, e, f } => {
                if x >= *d {
                    (a * x + b).max(0.0).powf(*g) + e
                } else {
                    c * x + f
                }
            }
            Curve::Table(t) => {
                let last = t.len().saturating_sub(1);
                let at = x * last as f32;
                let i = (at as usize).min(last);
                let (p, q) = (t[i] as f32, t[(i + 1).min(last)] as f32);
                (p + (q - p) * (at - i as f32)) / 65535.0
            }
        };
        v.clamp(0.0, 1.0)
    }

    /// Whether it is a curve: numbers all along it, and white brighter than black.
    pub(super) fn valid(&self) -> bool {
        !matches!(self, Curve::Table(t) if t.is_empty())
            && (0..=64).all(|i| self.light(i as f32 / 64.0).is_finite())
            && self.light(1.0) > self.light(0.0) + 0.1
    }
}

/// What a file says its samples are, other than sRGB's.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum FileColors {
    Sdr {
        curves: [Curve; 3],
        colors: Option<ImageColors>,
        limited: bool,
    },
    /// PQ or HLG: tone mapped to sRGB (as a video's frame on an SDR window), content up to `peak` cd/m².
    Hdr {
        transfer: ColorTransfer,
        colors: Option<ImageColors>,
        peak: f32,
        limited: bool,
    },
}

impl FileColors {
    /// H.273's code points (PNG's cICP, ICC 4.4's `cicp` tag; RGB, so no matrix); none for ones that aren't known
    /// (2: unspecified) or are not for pictures.
    pub(super) fn of_h273(primaries: u8, transfer: u8, full_range: bool, peak: f32) -> Option<FileColors> {
        let colors = match primaries {
            1 => None,
            // (stage 18: every one H.273 has, as a video's)
            p => ImageColors::of(ColorPrimaries::from_h273(p)?.chromaticities()),
        };
        let curve = match transfer {
            // (The television curves are a camera's; what is shown of them is taken as sRGB's, as a video's frame is
            // — SMPTE 240M's, xvYCC's and BT.1361's too, BT.709's within 0..1.)
            1 | 6 | 7 | 11 | 12 | 13 | 14 | 15 => Curve::Srgb,
            4 => Curve::gamma(2.2),
            5 => Curve::gamma(2.8),
            8 => Curve::gamma(1.0),
            // (stage 18) The log curves, by their values at each of 8 bits; SMPTE ST 428's gamma 2.6 (its 52.37
            // cd/m² at code 1 against 48 for white: clipped there).
            9 | 10 => {
                let curve = if transfer == 9 { SdrCurve::Log100 } else { SdrCurve::Log316 };
                Curve::Table(
                    (0..256)
                        .map(|i| (curve.to_linear(i as f32 / 255.0).clamp(0.0, 1.0) * 65535.0).round() as u16)
                        .collect(),
                )
            }
            17 => Curve::Parametric {
                g: 2.6,
                a: (52.37f32 / 48.0).powf(1.0 / 2.6),
                b: 0.0,
                c: 0.0,
                d: 0.0,
                e: 0.0,
                f: 0.0,
            },
            16 | 18 => {
                let transfer = if transfer == 16 { ColorTransfer::Pq } else { ColorTransfer::Hlg };
                return Some(FileColors::Hdr { transfer, colors, peak, limited: !full_range });
            }
            _ => return None,
        };
        Some(FileColors::Sdr { curves: [curve.clone(), curve.clone(), curve], colors, limited: !full_range })
    }

    /// Samples of 8 bits in `space`; none: sRGB.
    pub(super) fn of_space(space: &Rgb) -> Option<FileColors> {
        if space.is_srgb() {
            return None;
        }
        // (Compose's curves of these are scaled to a white of their own: tone mapped by what they are instead.)
        for (hdr, transfer) in [(&ColorSpaces::Bt2020Pq, 16), (&ColorSpaces::Bt2020Hlg, 18)] {
            if same_space(space, hdr) {
                return FileColors::of_h273(9, transfer, true, super::icc::HDR_PEAK);
            }
        }
        let (p, w) = (space.primaries(), space.white_point());
        let colors = ImageColors::of([(p[0], p[1]), (p[2], p[3]), (p[4], p[5]), (w.x, w.y)]);
        let light = |i: usize| (space.eotf(i as f64 / 255.0).clamp(0.0, 1.0) * 65535.0).round() as u16;
        let curve = Curve::Table((0..256).map(light).collect());
        Some(FileColors::Sdr { curves: [curve.clone(), curve.clone(), curve], colors, limited: false })
    }

    /// Samples with sRGB's curve in `colors`.
    pub(super) fn of_colors(colors: ImageColors) -> FileColors {
        FileColors::Sdr { curves: [Curve::Srgb, Curve::Srgb, Curve::Srgb], colors: Some(colors), limited: false }
    }

    /// The same for a gray picture: gray through a color profile is gray still, where its curves are one, so there
    /// are no primaries to keep.
    pub(super) fn of_gray(mut self) -> FileColors {
        if let FileColors::Sdr { curves, colors, .. } = &mut self
            && curves[0] == curves[1]
            && curves[1] == curves[2]
        {
            *colors = None;
        }
        self
    }

    /// Straight RGBA pixels in `from` (none: sRGB; sRGB's curve) made the samples these colors are, what they can't
    /// show clipped; false (nothing done) for HDR ones and ones of limited range. Pixels that are in them already are
    /// left as they are.
    pub(super) fn make_samples(&self, from: Option<ImageColors>, rgba: &mut [u8]) -> bool {
        let FileColors::Sdr { curves, colors, limited: false } = self else { return false };
        let same = ImageColors::same(from, *colors);
        if same && matches!(self.conversion(256).0, Conversion::None) {
            return true;
        }
        let m = if same {
            IDENTITY
        } else {
            mul(&invert(&ImageColors::or_srgb(*colors).to_srgb), &ImageColors::or_srgb(from).to_srgb)
        };
        // The light each value starts at: halfway from the one before (never less than that one's, whatever the curve).
        let starts = curves.each_ref().map(|curve| {
            let mut most = 0.0f32;
            let start = |i: usize| {
                most = most.max(curve.light((i as f32 + 0.5) / 255.0));
                most
            };
            (0..255).map(start).collect::<Vec<f32>>()
        });
        let decode = &tables().decode;
        each_band(rgba, &|band| {
            for p in band.as_chunks_mut::<4>().0 {
                let light = [decode[p[0] as usize], decode[p[1] as usize], decode[p[2] as usize]];
                let light = apply(&m, light);
                for c in 0..3 {
                    p[c] = starts[c].partition_point(|start| *start <= light[c]) as u8;
                }
            }
        });
        true
    }

    /// What turns samples of `levels` values (256 or 65536) into the 8 bits kept, and the colors those are in.
    pub(super) fn conversion(&self, levels: usize) -> (Conversion, Option<ImageColors>) {
        let max = (levels - 1) as f32;
        // (H.273's limited range: black at 16 and white at 235 of 256.)
        let value = |i: usize, limited: bool| {
            if limited {
                let step = levels as f32 / 256.0;
                ((i as f32 - 16.0 * step) / (219.0 * step)).clamp(0.0, 1.0)
            } else {
                i as f32 / max
            }
        };
        match self {
            FileColors::Sdr { curves, colors, limited } => {
                let table = |curve: &Curve| -> Vec<u8> {
                    let byte = |v: f32| (255.0 * v + 0.5) as u8;
                    (0..levels)
                        .map(|i| match curve {
                            Curve::Srgb => byte(value(i, *limited)),
                            curve => byte(srgb_encode(curve.light(value(i, *limited)))),
                        })
                        .collect()
                };
                let first = table(&curves[0]);
                let mut tables = [first.clone(), first.clone(), first];
                for c in 1..3 {
                    if curves[c] != curves[0] {
                        tables[c] = table(&curves[c]);
                    }
                }
                // sRGB's own curve, as near as profiles come to it: the samples left as they are.
                let same = tables
                    .iter()
                    .all(|t| t.iter().enumerate().all(|(i, &v)| (v as f32 - i as f32 * 255.0 / max).abs() <= 1.01));
                (if same { Conversion::None } else { Conversion::Curves(tables) }, *colors)
            }
            FileColors::Hdr { transfer, colors, peak, limited } => {
                let hlg = *transfer == ColorTransfer::Hlg;
                let light = (0..levels)
                    .map(|i| {
                        let v = value(i, *limited);
                        if hlg { hlg_to_scene(v) } else { pq_to_nits(v) / SDR_WHITE }
                    })
                    .collect();
                let peak = if hlg { 1000.0 } else { *peak };
                let gain = (0..=GAIN_STEPS as usize + 1)
                    .map(|i| {
                        let nits = 10000.0 * (i as f32 / GAIN_STEPS).powi(4);
                        if nits <= 1e-3 { 1.0 } else { eetf(nits, peak, SDR_WHITE) / nits }
                    })
                    .collect();
                let to_srgb = colors.map_or(IDENTITY, |c| c.to_srgb);
                (Conversion::ToneMap(ToneMap { light, hlg, to_srgb, gain }), None)
            }
        }
    }
}

const GAIN_STEPS: f32 = 4096.0;

/// An HDR picture's samples made sRGB, in tables (a picture's millions of pixels).
pub(super) struct ToneMap {
    /// Each sample's light: of SDR white (PQ), of the scene (HLG).
    light: Vec<f32>,
    hlg: bool,
    to_srgb: Matrix3,
    /// What brings light of 10000 (i / 4096)^4 cd/m² under SDR white.
    gain: Vec<f32>,
}

impl ToneMap {
    fn pixel(&self, samples: [usize; 3]) -> [u8; 3] {
        let mut light = samples.map(|s| self.light[s]);
        if self.hlg {
            // (BT.2100's OOTF at 1000 cd/m², as the video module's)
            let y = 0.2627 * light[0] + 0.6780 * light[1] + 0.0593 * light[2];
            let k = 1000.0 * y.max(1e-6).powf(0.2) / SDR_WHITE;
            light = light.map(|v| v * k);
        }
        let light = apply(&self.to_srgb, light).map(|v| v.max(0.0));
        let most = light[0].max(light[1]).max(light[2]) * SDR_WHITE;
        let at = (most / 10000.0).min(1.0).sqrt().sqrt() * GAIN_STEPS;
        let i = at as usize;
        let k = self.gain[i] + (self.gain[i + 1] - self.gain[i]) * (at - i as f32);
        let t = tables();
        light.map(|v| t.encode(v * k))
    }
}

/// What is done to a picture's samples as it is decoded.
pub(super) enum Conversion {
    None,
    /// A table a channel: its sample as 8 bits with sRGB's curve.
    Curves([Vec<u8>; 3]),
    ToneMap(ToneMap),
}

impl Conversion {
    pub(super) fn pixel(&self, samples: [usize; 3]) -> Option<[u8; 3]> {
        match self {
            Conversion::None => None,
            Conversion::Curves(t) => Some([t[0][samples[0]], t[1][samples[1]], t[2][samples[2]]]),
            Conversion::ToneMap(map) => Some(map.pixel(samples)),
        }
    }

    /// Straight RGBA of 8-bit samples converted in place (made for 256 levels).
    pub(super) fn convert(&self, rgba: &mut [u8]) {
        if matches!(self, Conversion::None) {
            return;
        }
        each_band(rgba, &|band| {
            for p in band.as_chunks_mut::<4>().0 {
                if let Some(out) = self.pixel([p[0] as usize, p[1] as usize, p[2] as usize]) {
                    p[..3].copy_from_slice(&out);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(m: &Matrix3, want: &Matrix3, by: f32) -> bool {
        m.iter().flatten().zip(want.iter().flatten()).all(|(a, b)| (a - b).abs() < by)
    }

    #[test]
    fn primaries_come_to_srgbs_as_published() {
        // CSS Color 4's Display P3, and Lindbloom's Adobe RGB (1998), both D65.
        let p3 = [[1.22494, -0.22494, 0.0], [-0.04206, 1.04206, 0.0], [-0.01964, -0.07864, 1.09827]];
        assert!(near(&ImageColors::display_p3().to_srgb, &p3, 1e-3));
        let adobe = ImageColors::of([(0.64, 0.33), (0.21, 0.71), (0.15, 0.06), (0.3127, 0.3290)]).unwrap();
        assert!(near(&adobe.to_srgb, &[[1.3983, -0.3983, 0.0], [0.0, 1.0, 0.0], [0.0, -0.0429, 1.0429]], 1e-3));
        assert!(std::ptr::eq(adobe.color_space().unwrap(), &ColorSpaces::AdobeRgb));
        // ProPhoto's white is D50: adapted (CSS Color 4: through Bradford's matrices).
        let pro = ImageColors::of([(0.7347, 0.2653), (0.1596, 0.8404), (0.0366, 0.0001), (0.34567, 0.35850)]).unwrap();
        let want = [[2.0343, -0.7275, -0.3068], [-0.2288, 1.2317, -0.0029], [-0.0086, -0.1533, 1.1618]];
        assert!(near(&pro.to_srgb, &want, 3e-3), "{pro:?}");
        assert!(ImageColors::of(ColorPrimaries::Bt709.chromaticities()).is_none());
        for broken in [[(0.0, 0.0); 4], [(0.3, 0.3); 4], [(0.64, 0.33), (0.64, 0.33), (0.15, 0.06), (0.31, 0.33)]] {
            assert!(ImageColors::of(broken).is_none(), "{broken:?}");
        }
        // A space of its own for primaries no built-in one has.
        let own = ImageColors::of([(0.67, 0.33), (0.25, 0.68), (0.14, 0.07), (0.3127, 0.3290)]).unwrap();
        let space = own.color_space().unwrap_err();
        assert!((space.primaries()[0] - 0.67).abs() < 1e-3 && (space.white_point().x - 0.3127).abs() < 1e-3);
    }

    #[test]
    fn the_tables_are_the_curves() {
        let t = tables();
        for i in 0..=255u8 {
            assert_eq!(t.encode(t.decode[i as usize]), i);
        }
        for i in 0..20000 {
            let v = i as f32 / 20000.0;
            assert!((t.encode(v) as f32 - 255.0 * srgb_encode(v)).abs() < 0.52);
        }
    }

    #[test]
    fn an_hdr_picture_is_tone_mapped_as_a_videos_frame() {
        for transfer in [ColorTransfer::Pq, ColorTransfer::Hlg] {
            let colors = ImageColors::of(ColorPrimaries::Bt2020.chromaticities());
            let (conversion, kept) = FileColors::Hdr { transfer, colors, peak: 1000.0, limited: false }.conversion(256);
            assert!(kept.is_none());
            let pixels = [[0, 0, 0], [100, 100, 100], [148, 148, 148], [190, 60, 30], [40, 200, 90], [255, 255, 255]];
            for p in pixels {
                let color = crate::video::VideoColor {
                    transfer,
                    primaries: ColorPrimaries::Bt2020,
                    range: crate::video::ColorRange::Full,
                    ..crate::video::VideoColor::BT709
                };
                let frame = crate::video::GpuVideoFrame::from_planes(
                    1,
                    1,
                    crate::video::VideoPixelFormat::Rgba8,
                    color,
                    vec![p[0] as u8, p[1] as u8, p[2] as u8, 255],
                    vec![crate::video::PlaneLayout { offset: 0, stride: 4 }],
                );
                let (_, _, want) = crate::video::cpu::to_rgba(&frame, Default::default()).unwrap();
                let got = conversion.pixel(p).unwrap();
                assert!(
                    got.iter().zip(&want).all(|(a, b)| a.abs_diff(*b) <= 1),
                    "{transfer:?} {p:?}: {got:?} {want:?}"
                );
            }
        }
    }

    #[test]
    fn big_pictures_are_converted_in_bands_as_small_ones() {
        let picture: Vec<u8> = (0..6u32 << 20).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
        let mut whole = picture.clone();
        ImageColors::display_p3().convert(&mut whole);
        for at in [0, (1 << 20) - 4, 1 << 20, (6 << 20) - 64] {
            let mut part = picture[at..at + 4].to_vec();
            ImageColors::display_p3().convert(&mut part);
            assert_eq!(&whole[at..at + 4], &part[..]);
        }
    }
}
