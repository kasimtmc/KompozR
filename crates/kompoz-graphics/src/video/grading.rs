//! Colour transforms of video beyond what a stream's colour tags say (stage 17 V8): camera log footage (Sony S-Log3,
//! Panasonic V-Log, Canon C-Log3, ARRI LogC3, Apple Log, Fujifilm F-Log) made viewable, and 3D LUTs (`.cube` files)
//! applied — on every platform, by the renderer (shaders/video.slang's LUT stage) or [`cpu`](super::cpu) the same way.
//!
//! Everything a transform does becomes ONE 3D LUT ([`Lut3d`], 33³ by default, red fastest as `.cube` files order
//! it), applied at one of two places ([`LutStage`]): on the decoded R'G'B' code values before anything else
//! (`Input`: a log curve's conversion, a camera LUT; the LUT says what colour its output is — SDR BT.709, or PQ
//! BT.2020 for an HDR view — and the renderer goes on from there), or on what the frame shows at the end (`Display`:
//! a creative LUT on display-referred values). A log conversion and a creative LUT are composed into one table on
//! the CPU. Stage 18's editor (Media3 Transformer's 3D LUT effect) reuses the tables, the `.cube` reader and the
//! curves.
//!
//! Log footage is shown AS LOG unless a transform is asked for (flat, its code values as they are: what a camera's
//! monitor shows without a LUT — never tone mapped as if it were HDR).

use super::cpu::{eetf, nits_to_pq};
use super::{ColorPrimaries, ColorTransfer};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A camera's log encoding (its OETF and the gamut it is paired with).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LogCurve {
    /// Sony S-Log3 (S-Gamut3.Cine).
    SLog3,
    /// Panasonic V-Log (V-Gamut).
    VLog,
    /// Canon Canon Log 3 (Cinema Gamut).
    CLog3,
    /// ARRI LogC3, EI 800 (ARRI Wide Gamut 3).
    LogC3,
    /// Apple Log (iPhone 15 Pro and later; BT.2020 primaries).
    AppleLog,
    /// Fujifilm F-Log (F-Gamut = BT.2020 primaries).
    FLog,
    /// A camera said its footage is log but not which curve this knows (Xiaomi, Samsung, DJI…): shown as it is;
    /// made viewable only by the camera maker's LUT ([`ColorTransform::Lut`]).
    Unknown,
}

impl LogCurve {
    /// Every curve this converts.
    pub const KNOWN: [LogCurve; 6] =
        [LogCurve::SLog3, LogCurve::VLog, LogCurve::CLog3, LogCurve::LogC3, LogCurve::AppleLog, LogCurve::FLog];

    /// A code value (0..1, full range) to scene-linear light, 0.18 being mid grey's reflectance (the makers'
    /// published inverse OETFs).
    pub fn to_linear(self, t: f32) -> f32 {
        match self {
            LogCurve::SLog3 => {
                let c = t * 1023.0;
                if c >= 171.210_3 {
                    10f32.powf((c - 420.0) / 261.5) * (0.18 + 0.01) - 0.01
                } else {
                    (c - 95.0) * 0.01125 / (171.210_3 - 95.0)
                }
            }
            LogCurve::VLog => {
                if t < 0.181 {
                    (t - 0.125) / 5.6
                } else {
                    10f32.powf((t - 0.598_206) / 0.241_514) - 0.008_73
                }
            }
            LogCurve::CLog3 => {
                // (Canon's formula gives light where 1.0 is 90% reflectance's: ×0.9 for reflectance.)
                let v = if t < 0.097_465_47 {
                    -(10f32.powf((0.127_839_01 - t) / 0.367_268_45) - 1.0) / 14.983_25
                } else if t <= 0.152_778_91 {
                    (t - 0.125_122_19) / 1.975_479_8
                } else {
                    (10f32.powf((t - 0.122_405_37) / 0.367_268_45) - 1.0) / 14.983_25
                };
                v * 0.9
            }
            LogCurve::LogC3 => {
                let (cut, a, b, c, d, e, f) =
                    (0.010_591, 5.555_556, 0.052_272, 0.247_190, 0.385_537, 5.367_655, 0.092_809);
                if t > e * cut + f { (10f32.powf((t - d) / c) - b) / a } else { (t - f) / e }
            }
            LogCurve::AppleLog => {
                let (r0, rt, c, b, g, beta) =
                    (-0.056_410_88, 0.01, 47.287_113, 0.009_640_52, 0.085_504_79, 0.693_369_45);
                let pt = c * (rt - r0) * (rt - r0);
                if t >= pt {
                    2f32.powf((t - beta) / g) - b
                } else if t >= 0.0 {
                    (t / c).sqrt() + r0
                } else {
                    r0
                }
            }
            LogCurve::FLog => {
                let (a, b, c, d, e, f) = (0.555_556, 0.009_468, 0.344_676, 0.790_453, 8.735_631, 0.092_864);
                if t >= 0.100_537_77 { (10f32.powf((t - d) / c) - b) / a } else { (t - f) / e }
            }
            LogCurve::Unknown => t,
        }
    }

    /// Its gamut's red, green, blue and white chromaticities (CIE 1931 xy).
    pub fn gamut(self) -> [(f32, f32); 4] {
        const D65: (f32, f32) = (0.3127, 0.3290);
        match self {
            LogCurve::SLog3 => [(0.766, 0.275), (0.225, 0.800), (0.089, -0.087), D65],
            LogCurve::VLog => [(0.730, 0.280), (0.165, 0.840), (0.100, -0.030), D65],
            LogCurve::CLog3 => [(0.740, 0.270), (0.170, 1.140), (0.080, -0.100), D65],
            LogCurve::LogC3 => [(0.684, 0.313), (0.221, 0.848), (0.0861, -0.102), D65],
            LogCurve::AppleLog | LogCurve::FLog => ColorPrimaries::Bt2020.chromaticities(),
            LogCurve::Unknown => ColorPrimaries::Bt709.chromaticities(),
        }
    }

    /// Its name as people know it.
    pub fn name(self) -> &'static str {
        match self {
            LogCurve::SLog3 => "S-Log3",
            LogCurve::VLog => "V-Log",
            LogCurve::CLog3 => "Canon Log 3",
            LogCurve::LogC3 => "LogC3",
            LogCurve::AppleLog => "Apple Log",
            LogCurve::FLog => "F-Log",
            LogCurve::Unknown => "log",
        }
    }

    /// The log encoding a camera's metadata names (MP4 `udta`/`meta`/XML boxes, Matroska tags, QuickTime keys: what
    /// Sony's XAVC `CaptureGammaEquation`, Panasonic's, Canon's, Apple's `com.apple.quicktime.camera.*`/"Apple Log"
    /// and phone makers' strings say), or none. `text` is the metadata's bytes (any encoding with ASCII names).
    pub fn detect(text: &[u8]) -> Option<LogCurve> {
        let lower: Vec<u8> = text.iter().map(u8::to_ascii_lowercase).collect();
        let has = |needle: &str| lower.windows(needle.len()).any(|w| w == needle.as_bytes());
        // (most specific first: "s-log3" before a bare "log")
        const NAMES: [(&str, LogCurve); 16] = [
            ("s-log3", LogCurve::SLog3),
            ("slog3", LogCurve::SLog3),
            ("v-log", LogCurve::VLog),
            ("vlog", LogCurve::VLog),
            ("canon log 3", LogCurve::CLog3),
            ("c-log3", LogCurve::CLog3),
            ("clog3", LogCurve::CLog3),
            ("logc3", LogCurve::LogC3),
            ("log-c", LogCurve::LogC3),
            ("apple log", LogCurve::AppleLog),
            ("applelog", LogCurve::AppleLog),
            ("apple_log", LogCurve::AppleLog),
            ("f-log", LogCurve::FLog),
            ("flog", LogCurve::FLog),
            ("s-log2", LogCurve::Unknown),
            ("c-log2", LogCurve::Unknown),
        ];
        if let Some(&(_, curve)) = NAMES.iter().find(|(n, _)| has(n)) {
            return Some(curve);
        }
        // Log modes whose curves aren't published: DJI D-Log, Nikon N-Log, Xiaomi/Samsung/vivo/OPPO "Log" video.
        ["d-log", "n-log", "xiaomi log", "mi log", "samsung log", "log video", "\"log\"", "gamma=log", "gamma: log"]
            .iter()
            .any(|n| has(n))
            .then_some(LogCurve::Unknown)
    }
}

/// A 3×3 matrix (rows).
pub type Matrix3 = [[f32; 3]; 3];

pub(crate) fn mul(a: &Matrix3, b: &Matrix3) -> Matrix3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

pub(crate) fn apply(m: &Matrix3, c: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2])
}

pub(crate) fn invert(m: &Matrix3) -> Matrix3 {
    let [[a, b, c], [d, e, f], [g, h, i]] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    let k = 1.0 / det;
    [
        [(e * i - f * h) * k, (c * h - b * i) * k, (b * f - c * e) * k],
        [(f * g - d * i) * k, (a * i - c * g) * k, (c * d - a * f) * k],
        [(d * h - e * g) * k, (b * g - a * h) * k, (a * e - b * d) * k],
    ]
}

/// The matrix from linear RGB in the gamut of `primaries` (R, G, B, white xy) to CIE XYZ.
pub fn rgb_to_xyz(primaries: [(f32, f32); 4]) -> Matrix3 {
    // (The primaries' xyz, scaled to the white's XYZ: one of no luminance — XYZ's X and Z — as well.)
    let xyz = |(x, y): (f32, f32)| [x, y, 1.0 - x - y];
    let (r, g, b) = (xyz(primaries[0]), xyz(primaries[1]), xyz(primaries[2]));
    let (wx, wy) = primaries[3];
    let w = [wx / wy, 1.0, (1.0 - wx - wy) / wy];
    let m = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]];
    let s = apply(&invert(&m), w);
    std::array::from_fn(|i| std::array::from_fn(|j| m[i][j] * s[j]))
}

/// The matrix from linear RGB in gamut `from` to gamut `to` (same white point: no adaptation).
pub fn gamut_matrix(from: [(f32, f32); 4], to: [(f32, f32); 4]) -> Matrix3 {
    mul(&invert(&rgb_to_xyz(to)), &rgb_to_xyz(from))
}

/// A 3D lookup table: `size`³ RGB outputs, red's index fastest, then green's, blue's slowest (the `.cube` order),
/// for inputs from `domain.0` to `domain.1` per channel.
#[derive(Clone, PartialEq, Debug)]
pub struct Lut3d {
    pub size: usize,
    pub domain: ([f32; 3], [f32; 3]),
    pub table: Vec<[f32; 3]>,
}

impl Lut3d {
    /// A table of `size`³ entries of `f` at each grid point (inputs 0..1).
    pub fn from_fn(size: usize, mut f: impl FnMut([f32; 3]) -> [f32; 3]) -> Lut3d {
        let size = size.clamp(2, 256);
        let n = (size - 1) as f32;
        let mut table = Vec::with_capacity(size * size * size);
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    table.push(f([r as f32 / n, g as f32 / n, b as f32 / n]));
                }
            }
        }
        Lut3d { size, domain: ([0.0; 3], [1.0; 3]), table }
    }

    /// The identity of `size`³.
    pub fn identity(size: usize) -> Lut3d {
        Lut3d::from_fn(size, |c| c)
    }

    /// An Adobe/Resolve `.cube` file's table: `LUT_3D_SIZE` with `DOMAIN_MIN`/`DOMAIN_MAX` (a 1D table,
    /// `LUT_1D_SIZE`, is made a 3D one of 33³ applying it per channel); an error saying what is wrong otherwise.
    pub fn parse_cube(text: &str) -> Result<Lut3d, String> {
        let (mut size3, mut size1) = (0usize, 0usize);
        let (mut lo, mut hi) = ([0.0f32; 3], [1.0f32; 3]);
        let mut rows: Vec<[f32; 3]> = Vec::new();
        let triple = |rest: &str, line: usize| -> Result<[f32; 3], String> {
            let v: Vec<f32> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if v.len() == 3 { Ok([v[0], v[1], v[2]]) } else { Err(format!("line {line}: three numbers expected")) }
        };
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            match key {
                "TITLE" => {}
                "LUT_3D_SIZE" => size3 = rest.trim().parse().map_err(|_| format!("line {}: bad size", i + 1))?,
                "LUT_1D_SIZE" => size1 = rest.trim().parse().map_err(|_| format!("line {}: bad size", i + 1))?,
                "DOMAIN_MIN" => lo = triple(rest, i + 1)?,
                "DOMAIN_MAX" => hi = triple(rest, i + 1)?,
                "LUT_3D_INPUT_RANGE" | "LUT_1D_INPUT_RANGE" => {
                    let v: Vec<f32> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
                    if v.len() == 2 {
                        (lo, hi) = ([v[0]; 3], [v[1]; 3]);
                    }
                }
                _ if key.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') => {
                    rows.push(triple(line, i + 1)?);
                }
                // (other keywords — LUT_IN_VIDEO_RANGE, Resolve's extensions —: not needed to apply it)
                _ => {}
            }
        }
        if size3 >= 2 {
            if rows.len() != size3 * size3 * size3 {
                return Err(format!("{} entries for a {size3}³ table", rows.len()));
            }
            return Ok(Lut3d { size: size3, domain: (lo, hi), table: rows });
        }
        if size1 >= 2 {
            if rows.len() != size1 {
                return Err(format!("{} entries for a 1D table of {size1}", rows.len()));
            }
            let one = |c: usize, v: f32| {
                let x = ((v - lo[c]) / (hi[c] - lo[c])).clamp(0.0, 1.0) * (size1 - 1) as f32;
                let i = (x.floor() as usize).min(size1 - 2);
                let f = x - i as f32;
                rows[i][c] + (rows[i + 1][c] - rows[i][c]) * f
            };
            let lut = Lut3d::from_fn(33, |c| {
                let v: [f32; 3] = std::array::from_fn(|k| lo[k] + c[k] * (hi[k] - lo[k]));
                std::array::from_fn(|k| one(k, v[k]))
            });
            return Ok(Lut3d { domain: (lo, hi), ..lut });
        }
        Err("no LUT_3D_SIZE or LUT_1D_SIZE".into())
    }

    fn at(&self, r: usize, g: usize, b: usize) -> [f32; 3] {
        self.table[(b * self.size + g) * self.size + r]
    }

    /// The table at `c` (trilinear between grid points, inputs clamped to the domain).
    pub fn sample(&self, c: [f32; 3]) -> [f32; 3] {
        let n = (self.size - 1) as f32;
        let p: [f32; 3] = std::array::from_fn(|k| {
            let (lo, hi) = (self.domain.0[k], self.domain.1[k]);
            ((c[k] - lo) / (hi - lo)).clamp(0.0, 1.0) * n
        });
        let i: [usize; 3] = std::array::from_fn(|k| (p[k].floor() as usize).min(self.size - 2));
        let f: [f32; 3] = std::array::from_fn(|k| p[k] - i[k] as f32);
        let lerp = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t) };
        let plane = |b: usize| {
            let lo = lerp(self.at(i[0], i[1], b), self.at(i[0] + 1, i[1], b), f[0]);
            let hi = lerp(self.at(i[0], i[1] + 1, b), self.at(i[0] + 1, i[1] + 1, b), f[0]);
            lerp(lo, hi, f[1])
        };
        lerp(plane(i[2]), plane(i[2] + 1), f[2])
    }

    /// `self` then `next` as one table of `self`'s size (outputs of `self` looked up in `next`).
    pub fn then(&self, next: &Lut3d) -> Lut3d {
        let lut = Lut3d::from_fn(self.size, |c| {
            let v: [f32; 3] = std::array::from_fn(|k| self.domain.0[k] + c[k] * (self.domain.1[k] - self.domain.0[k]));
            next.sample(self.sample(v))
        });
        Lut3d { domain: self.domain, ..lut }
    }
}

/// Where a LUT applies in the conversion of a frame ([`VideoLut`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LutStage {
    /// On the decoded R'G'B' code values (YCbCr made R'G'B', nothing else yet): a camera LUT, a log conversion. Its
    /// output is in the colour [`VideoLut::output`] says.
    Input,
    /// On what the frame shows, display-referred (SDR: its BT.709 values as shown; HDR targets: the values brought
    /// into 0..1 by the display's headroom first, scaled back after).
    Display,
}

/// What view of log footage [`ColorTransform::ToDisplay`] makes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum LogView {
    /// SDR BT.709: a film-like tone curve (mid grey near 0.44), as a camera's "709" monitoring LUT.
    #[default]
    Sdr,
    /// HDR: BT.2020 PQ, diffuse white at 203 cd/m² (BT.2408), highlights rolled off to 1000 cd/m² (shown as HDR
    /// where the display can, tone mapped where it can't).
    Hdr,
}

/// A colour transform of a player's video (`VideoPlayerState.colorTransform`), the same on every platform.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum ColorTransform {
    /// The video as its colour tags say (log footage shown as log).
    #[default]
    None,
    /// Log footage made viewable: `curve` (none: the one detected from the media's metadata; nothing happens
    /// without one) → linear → its gamut made BT.709's or BT.2020's → `view`.
    ToDisplay { curve: Option<LogCurve>, view: LogView },
    /// A LUT (a `.cube` file's: [`Lut3d::parse_cube`]) at `stage`; an input LUT's output taken as SDR BT.709.
    Lut { lut: Arc<Lut3d>, stage: LutStage },
    /// A log conversion to SDR, then a creative LUT on its display-referred output (one table).
    ToDisplayThenLut { curve: Option<LogCurve>, lut: Arc<Lut3d> },
}

/// A LUT the renderer applies to a frame: the table, where, the colour its output is (input stage), and an identity
/// renderers cache its texture by.
#[derive(Debug)]
pub struct VideoLut {
    pub lut: Lut3d,
    pub stage: LutStage,
    /// The transfer and primaries the input stage's output is in (what the conversion goes on from).
    pub output: (ColorTransfer, ColorPrimaries),
    pub id: u64,
}

static NEXT_LUT: AtomicU64 = AtomicU64::new(1);

/// The size of the tables transforms are made into.
pub const LUT_SIZE: usize = 33;

impl VideoLut {
    pub fn new(lut: Lut3d, stage: LutStage, output: (ColorTransfer, ColorPrimaries)) -> VideoLut {
        VideoLut { lut, stage, output, id: NEXT_LUT.fetch_add(1, Ordering::Relaxed) }
    }
}

/// Narkowicz's fit of ACES' filmic curve (scene-linear to display-linear 0..1), with its usual exposure.
fn filmic(x: f32) -> f32 {
    let x = x.max(0.0) * 0.6;
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
}

/// The table converting `curve`'s code values to `view` (see [`ColorTransform::ToDisplay`]), and its output colour.
pub fn log_to_display(curve: LogCurve, view: LogView) -> (Lut3d, (ColorTransfer, ColorPrimaries)) {
    match view {
        LogView::Sdr => {
            let m = gamut_matrix(curve.gamut(), ColorPrimaries::Bt709.chromaticities());
            let lut = Lut3d::from_fn(LUT_SIZE, |c| {
                let lin = apply(&m, c.map(|v| curve.to_linear(v)));
                lin.map(|v| filmic(v).powf(1.0 / 2.4))
            });
            (lut, (ColorTransfer::Sdr, ColorPrimaries::Bt709))
        }
        LogView::Hdr => {
            let m = gamut_matrix(curve.gamut(), ColorPrimaries::Bt2020.chromaticities());
            // (the brightest the curve codes, in cd/m² at diffuse white 203: what the roll-off starts from)
            let peak = (curve.to_linear(1.0) * 203.0).max(1000.0);
            let lut = Lut3d::from_fn(LUT_SIZE, |c| {
                let lin = apply(&m, c.map(|v| curve.to_linear(v)));
                lin.map(|v| nits_to_pq(eetf((v * 203.0).max(0.0), peak, 1000.0)))
            });
            (lut, (ColorTransfer::Pq, ColorPrimaries::Bt2020))
        }
    }
}

impl ColorTransform {
    /// The LUT this transform applies to frames whose transfer is `transfer` (`Log(curve)` for footage detected as
    /// log), or none (nothing to do).
    pub fn resolve(&self, transfer: ColorTransfer) -> Option<VideoLut> {
        let detected = match transfer {
            ColorTransfer::Log(c) if c != LogCurve::Unknown => Some(c),
            _ => None,
        };
        match self {
            ColorTransform::None => None,
            ColorTransform::ToDisplay { curve, view } => {
                let (lut, output) = log_to_display(curve.or(detected)?, *view);
                Some(VideoLut::new(lut, LutStage::Input, output))
            }
            ColorTransform::Lut { lut, stage } => {
                Some(VideoLut::new((**lut).clone(), *stage, (ColorTransfer::Sdr, ColorPrimaries::Bt709)))
            }
            ColorTransform::ToDisplayThenLut { curve, lut } => match curve.or(detected) {
                Some(curve) => {
                    let (log, output) = log_to_display(curve, LogView::Sdr);
                    Some(VideoLut::new(log.then(lut), LutStage::Input, output))
                }
                // (no log curve: the creative LUT alone)
                None => {
                    Some(VideoLut::new((**lut).clone(), LutStage::Display, (ColorTransfer::Sdr, ColorPrimaries::Bt709)))
                }
            },
        }
    }
}

// ---- Looks (stage 18: the media transformer's colour effects, and a player's video effects) -------------------

/// The luminance SDR white is taken at when HDR video goes into a look's SDR space and back (BT.2408's diffuse
/// white, cd/m²).
pub const LOOK_SDR_WHITE: f32 = 203.0;

/// The peak HLG video is shown at (cd/m²: BT.2100's reference display), its OOTF's.
pub const HLG_PEAK: f32 = 1000.0;

/// What a look does with HDR video (Media3's `Composition.HDR_MODE_*`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum LookHdr {
    /// The video stays HDR: PQ and HLG values are made light, brought into the look's SDR space (BT.709, SDR white
    /// at 1.0, BT.1886's gamma), changed by the look and brought back; what is brighter than SDR white keeps its
    /// brightness (its colour scaled under 1.0 for the look, the look's result scaled back by as much).
    #[default]
    KeepHdr,
    /// HDR video is tone mapped to SDR (BT.2390's EETF from its mastering peak, `HLG_PEAK` for HLG, to SDR white)
    /// before the look: the result is SDR BT.709.
    ToneMapToSdr,
}

/// A colour change of video made in SDR space: one table of what it does to SDR BT.709 values (BT.1886-encoded,
/// 0..1 in and out: a creative `.cube` LUT, colour adjustments composed), and what it does with HDR video. None
/// for the table: no change but the HDR one ([`LookHdr::ToneMapToSdr`]).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct VideoLook {
    pub lut: Option<Arc<Lut3d>>,
    pub hdr: LookHdr,
}

/// The size of the tables a look of HDR video is made into for export (its curves sampled finely; 65³).
pub const HDR_LOOK_EXPORT_SIZE: usize = 65;

/// An HDR code value (`Pq` or `Hlg`, BT.2020) to linear light relative to SDR white, in BT.709's primaries (out of
/// BT.709's gamut: negative parts).
pub fn hdr_code_to_relative(code: [f32; 3], transfer: ColorTransfer) -> [f32; 3] {
    let nits = match transfer {
        ColorTransfer::Hlg => super::cpu::hlg_ootf(code.map(super::cpu::hlg_to_scene), HLG_PEAK),
        _ => code.map(super::cpu::pq_to_nits),
    };
    super::cpu::to_bt709(nits.map(|n| n / LOOK_SDR_WHITE), ColorPrimaries::Bt2020)
}

/// Linear light relative to SDR white in BT.709's primaries to a PQ code value (BT.2020), [`hdr_code_to_relative`]'s
/// inverse for PQ.
pub fn relative_to_pq(light: [f32; 3]) -> [f32; 3] {
    let m = gamut_matrix(ColorPrimaries::Bt709.chromaticities(), ColorPrimaries::Bt2020.chromaticities());
    apply(&m, light).map(|v| nits_to_pq((v * LOOK_SDR_WHITE).max(0.0)))
}

/// Linear light relative to SDR white in BT.709's primaries to an HLG code value (BT.2020, at [`HLG_PEAK`]).
pub fn relative_to_hlg(light: [f32; 3]) -> [f32; 3] {
    let m = gamut_matrix(ColorPrimaries::Bt709.chromaticities(), ColorPrimaries::Bt2020.chromaticities());
    let nits = apply(&m, light).map(|v| (v * LOOK_SDR_WHITE).clamp(0.0, HLG_PEAK));
    super::cpu::hlg_inverse_ootf(nits, HLG_PEAK).map(super::cpu::scene_to_hlg)
}

/// `look` applied to linear light relative to SDR white (BT.709), keeping HDR: brought under 1.0 by its largest
/// component where that is past it, BT.1886-encoded, looked up, decoded and scaled back.
pub fn look_on_light(look: &Lut3d, light: [f32; 3]) -> [f32; 3] {
    let positive = light.map(|v| v.max(0.0));
    let scale = positive[0].max(positive[1]).max(positive[2]).max(1.0);
    let encoded = positive.map(|v| (v / scale).powf(1.0 / 2.4));
    look.sample(encoded).map(|v| v.clamp(0.0, 1.0).powf(2.4) * scale)
}

/// Linear light relative to SDR white (BT.709) tone mapped to SDR: BT.2390's EETF on its largest component from
/// `peak` cd/m² to SDR white, the others scaled with it (as the renderer tone maps), clipped to 0..1.
pub fn tone_map_light(light: [f32; 3], peak: f32) -> [f32; 3] {
    let positive = light.map(|v| v.max(0.0));
    let m = positive[0].max(positive[1]).max(positive[2]) * LOOK_SDR_WHITE;
    if m <= 0.0 {
        return [0.0; 3];
    }
    let k = eetf(m, peak.max(LOOK_SDR_WHITE), LOOK_SDR_WHITE) / m;
    positive.map(|v| (v * k).min(1.0))
}

impl VideoLook {
    /// The table this look applies to the decoded code values of video whose transfer is `transfer` (`size`³ for
    /// HDR video), and the colour its output is in; none where it changes nothing (no table, SDR video), or video
    /// it doesn't apply to (linear: scRGB). SDR and log video: its table as it is (log footage's code values taken as
    /// SDR's, as Media3 does). `peak`: the HDR video's mastering peak (cd/m²), what tone mapping starts from.
    pub fn table_for(
        &self,
        transfer: ColorTransfer,
        size: usize,
        peak: f32,
    ) -> Option<(Lut3d, (ColorTransfer, ColorPrimaries))> {
        match transfer {
            ColorTransfer::Pq | ColorTransfer::Hlg => {
                let peak = if transfer == ColorTransfer::Hlg { HLG_PEAK } else { peak };
                Some(match self.hdr {
                    LookHdr::KeepHdr => {
                        let lut = Lut3d::from_fn(size, |c| {
                            let light = hdr_code_to_relative(c, transfer);
                            let looked = match &self.lut {
                                Some(look) => look_on_light(look, light),
                                None => light,
                            };
                            relative_to_pq(looked)
                        });
                        (lut, (ColorTransfer::Pq, ColorPrimaries::Bt2020))
                    }
                    LookHdr::ToneMapToSdr => {
                        let lut = Lut3d::from_fn(size, |c| {
                            let sdr =
                                tone_map_light(hdr_code_to_relative(c, transfer), peak).map(|v| v.powf(1.0 / 2.4));
                            match &self.lut {
                                Some(look) => look.sample(sdr),
                                None => sdr,
                            }
                        });
                        (lut, (ColorTransfer::Sdr, ColorPrimaries::Bt709))
                    }
                })
            }
            ColorTransfer::Linear => None,
            ColorTransfer::Sdr | ColorTransfer::Curve(_) | ColorTransfer::Log(_) => {
                self.lut.as_ref().map(|l| ((**l).clone(), (ColorTransfer::Sdr, ColorPrimaries::Bt709)))
            }
        }
    }
}

/// `transform` (a player's colour transform: log footage made viewable, a LUT) then `look` (video effects' colours),
/// for frames whose transfer is `transfer`, as one table the renderer applies; `size`³ where a look of HDR video is
/// made (33 for a player's, [`HDR_LOOK_EXPORT_SIZE`] for export), `peak` the video's mastering peak. None: nothing
/// to apply.
pub fn resolve_with_look(
    transform: &ColorTransform,
    look: Option<&VideoLook>,
    transfer: ColorTransfer,
    size: usize,
    peak: f32,
) -> Option<VideoLut> {
    let Some(look) = look.filter(|l| l.lut.is_some() || (l.hdr == LookHdr::ToneMapToSdr && transfer.is_hdr())) else {
        return transform.resolve(transfer);
    };
    let Some(base) = transform.resolve(transfer) else {
        let (lut, output) = look.table_for(transfer, size, peak)?;
        return Some(VideoLut::new(lut, LutStage::Input, output));
    };
    match (base.stage, base.output.0) {
        // (a creative LUT on what the frame shows: the look's after it, on the same values)
        (LutStage::Display, _) => {
            let lut = match &look.lut {
                Some(l) => base.lut.then(l),
                None => base.lut,
            };
            Some(VideoLut::new(lut, LutStage::Display, base.output))
        }
        // (its output HDR: the look as on PQ video, from what it gives)
        (LutStage::Input, ColorTransfer::Pq | ColorTransfer::Hlg) => {
            let (wrap, output) = look.table_for(base.output.0, size, peak)?;
            let n = base.lut.size.max(size);
            let lut = Lut3d::from_fn(n, |c| wrap.sample(base.lut.sample(c)));
            Some(VideoLut::new(lut, LutStage::Input, output))
        }
        (LutStage::Input, _) => {
            let lut = match &look.lut {
                Some(l) => base.lut.then(l),
                None => base.lut,
            };
            Some(VideoLut::new(lut, LutStage::Input, base.output))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_looks_keep_hdr_and_are_identities_without_a_table() {
        // (a PQ value through light and back: the same)
        for code in [0.1f32, 0.3, 0.508, 0.58, 0.75, 0.9] {
            let back = relative_to_pq(hdr_code_to_relative([code; 3], ColorTransfer::Pq));
            assert!(back.iter().all(|v| (v - code).abs() < 2e-3), "{code}: {back:?}");
        }
        // HLG's too.
        for code in [0.2f32, 0.5, 0.75, 0.9] {
            let back = relative_to_hlg(hdr_code_to_relative([code; 3], ColorTransfer::Hlg));
            assert!(back.iter().all(|v| (v - code).abs() < 2e-3), "{code}: {back:?}");
        }
        // An identity look keeps a 1000 cd/m² highlight at 1000 cd/m².
        let look = VideoLook { lut: Some(Arc::new(Lut3d::identity(33))), hdr: LookHdr::KeepHdr };
        let (table, output) = look.table_for(ColorTransfer::Pq, 33, 1000.0).unwrap();
        assert_eq!(output, (ColorTransfer::Pq, ColorPrimaries::Bt2020));
        let bright = nits_to_pq(1000.0);
        let v = table.sample([bright; 3]);
        assert!(v.iter().all(|c| (super::super::cpu::pq_to_nits(*c) - 1000.0).abs() < 25.0), "{v:?}");
        // An inverting look darkens SDR white and keeps a highlight's brightness above it scaled the same way.
        let invert =
            VideoLook { lut: Some(Arc::new(Lut3d::from_fn(17, |c| c.map(|v| 1.0 - v)))), hdr: LookHdr::KeepHdr };
        let white = invert.table_for(ColorTransfer::Pq, 33, 1000.0).unwrap().0.sample([nits_to_pq(203.0); 3]);
        assert!(white.iter().all(|c| super::super::cpu::pq_to_nits(*c) < 1.0), "{white:?}");
    }

    #[test]
    fn tone_mapped_looks_give_sdr_and_compose_with_transforms() {
        let look = VideoLook { lut: None, hdr: LookHdr::ToneMapToSdr };
        let (table, output) = look.table_for(ColorTransfer::Pq, 33, 1000.0).unwrap();
        assert_eq!(output, (ColorTransfer::Sdr, ColorPrimaries::Bt709));
        // The mastering peak is white, black is black.
        let w = table.sample([nits_to_pq(1000.0); 3]);
        assert!(w.iter().all(|v| *v > 0.97), "{w:?}");
        let k = table.sample([0.0; 3]);
        assert!(k.iter().all(|v| *v < 0.01), "{k:?}");
        // Nothing to do for SDR video without a table.
        assert!(look.table_for(ColorTransfer::Sdr, 33, 1000.0).is_none());
        assert!(resolve_with_look(&ColorTransform::None, Some(&look), ColorTransfer::Sdr, 33, 1000.0).is_none());
        // A look after a log conversion: one input table, SDR out.
        let red = VideoLook { lut: Some(Arc::new(Lut3d::from_fn(9, |c| [1.0, c[1], c[2]]))), hdr: LookHdr::KeepHdr };
        let t = ColorTransform::ToDisplay { curve: Some(LogCurve::SLog3), view: LogView::Sdr };
        let lut = resolve_with_look(&t, Some(&red), ColorTransfer::Sdr, 33, 1000.0).unwrap();
        assert_eq!((lut.stage, lut.output.0), (LutStage::Input, ColorTransfer::Sdr));
        assert!((lut.lut.sample([0.4; 3])[0] - 1.0).abs() < 1e-3);
        // HDR view of log: still PQ out.
        let t = ColorTransform::ToDisplay { curve: Some(LogCurve::SLog3), view: LogView::Hdr };
        let lut = resolve_with_look(&t, Some(&red), ColorTransfer::Sdr, 17, 1000.0).unwrap();
        assert_eq!(lut.output.0, ColorTransfer::Pq);
    }

    #[test]
    fn log_curves_put_mid_grey_where_their_makers_say() {
        // (the makers' 18% grey code values)
        let cases = [
            (LogCurve::SLog3, 420.0 / 1023.0),
            (LogCurve::VLog, 0.423),
            (LogCurve::CLog3, 0.343),
            (LogCurve::LogC3, 0.391),
            (LogCurve::FLog, 0.459),
            (LogCurve::AppleLog, 0.488),
        ];
        for (curve, code) in cases {
            let lin = curve.to_linear(code);
            assert!((lin - 0.18).abs() < 0.02, "{curve:?}: {code} -> {lin}");
        }
    }

    #[test]
    fn gamut_matrices_keep_white_and_match_the_known_bt2020_one() {
        let m = gamut_matrix(ColorPrimaries::Bt2020.chromaticities(), ColorPrimaries::Bt709.chromaticities());
        assert!((m[0][0] - 1.6605).abs() < 1e-3 && (m[0][1] + 0.5876).abs() < 1e-3, "{m:?}");
        for curve in LogCurve::KNOWN {
            let m = gamut_matrix(curve.gamut(), ColorPrimaries::Bt709.chromaticities());
            let w = apply(&m, [1.0; 3]);
            assert!(w.iter().all(|v| (v - 1.0).abs() < 1e-3), "{curve:?} {w:?}");
        }
    }

    #[test]
    fn cube_files_are_read_and_sampled_trilinearly() {
        let mut text = String::from("TITLE \"t\"\n# c\nLUT_3D_SIZE 2\n");
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    text += &format!("{} {} {}\n", 1 - r, g, b);
                }
            }
        }
        let lut = Lut3d::parse_cube(&text).unwrap();
        let v = lut.sample([0.25, 0.5, 0.75]);
        assert!((v[0] - 0.75).abs() < 1e-5 && (v[1] - 0.5).abs() < 1e-5 && (v[2] - 0.75).abs() < 1e-5, "{v:?}");
        assert!(Lut3d::parse_cube("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        let one = Lut3d::parse_cube("LUT_1D_SIZE 2\n0 0 0\n0.5 1 1\n").unwrap();
        let v = one.sample([1.0, 0.5, 0.0]);
        assert!((v[0] - 0.5).abs() < 1e-4 && (v[1] - 0.5).abs() < 1e-4 && v[2].abs() < 1e-4, "{v:?}");
        let id = Lut3d::identity(17);
        let v = id.then(&lut).sample([0.25, 0.5, 0.75]);
        assert!((v[0] - 0.75).abs() < 1e-3, "{v:?}");
    }

    #[test]
    fn log_metadata_is_detected_by_its_names() {
        assert_eq!(LogCurve::detect(b"<CaptureGammaEquation value=\"s-log3-cine\"/>"), Some(LogCurve::SLog3));
        assert_eq!(LogCurve::detect(b"com.apple.quicktime.camera...Apple Log"), Some(LogCurve::AppleLog));
        assert_eq!(LogCurve::detect(b"V-Log L"), Some(LogCurve::VLog));
        assert_eq!(LogCurve::detect(b"Gamma: Log"), Some(LogCurve::Unknown));
        assert_eq!(LogCurve::detect(b"rec709 catalog"), None);
    }

    #[test]
    fn log_footage_is_made_viewable_and_transforms_resolve() {
        let (lut, out) = log_to_display(LogCurve::SLog3, LogView::Sdr);
        assert_eq!(out, (ColorTransfer::Sdr, ColorPrimaries::Bt709));
        let grey = lut.sample([420.0 / 1023.0; 3]);
        assert!(grey.iter().all(|v| (v - 0.44).abs() < 0.05), "{grey:?}");
        let (hdr, out) = log_to_display(LogCurve::SLog3, LogView::Hdr);
        assert_eq!(out.0, ColorTransfer::Pq);
        let white = hdr.sample([LogCurve::SLog3.to_linear(1.0).min(0.0) + 0.0; 3]);
        assert!(white.iter().all(|v| *v >= 0.0));
        let t = ColorTransform::ToDisplay { curve: None, view: LogView::Sdr };
        assert!(t.resolve(ColorTransfer::Sdr).is_none());
        assert!(t.resolve(ColorTransfer::Log(LogCurve::VLog)).is_some());
        assert!(t.resolve(ColorTransfer::Log(LogCurve::Unknown)).is_none());
    }
}
