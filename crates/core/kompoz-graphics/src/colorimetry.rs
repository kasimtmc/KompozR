//! Colorimetry the images and the display share with video (H.273's code points as KompozR reads them): colour
//! primaries and their matrices, transfer functions (SDR curves, PQ, HLG, camera log encodings), HDR static metadata
//! (what a tone mapper aims at and what an HDR display is told), BT.2390's tone mapping curve, and whether the
//! window's last frame was shown in HDR. Decoded video frames themselves are the kompoz-video library's (stage 20:
//! out of the core), which re-exports these at its own paths.

/// BT.709's OETF's inverse (scene light from a value).
fn bt709_to_linear(v: f32) -> f32 {
    let v = v.max(0.0);
    if v < 0.081 { v / 4.5 } else { ((v + 0.099) / 1.099).powf(1.0 / 0.45) }
}

/// BT.709's OETF (a value from scene light).
fn bt709_from_linear(l: f32) -> f32 {
    let l = l.max(0.0);
    if l < 0.018 { l * 4.5 } else { 1.099 * l.powf(0.45) - 0.099 }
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
    /// colour transform (kompoz-video's `ColorTransform`).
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
/// luminance (kompoz-video's `StepCurve`) goes through its OETF.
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
        let bt709 = bt709_to_linear;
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
            SdrCurve::Srgb => srgb_decode(v),
            SdrCurve::St428 => 52.37 / 48.0 * v.max(0.0).powf(2.6),
        }
    }

    /// A value from linear light ([`to_linear`](SdrCurve::to_linear)'s inverse; the log curves' 0 below their
    /// range).
    pub fn from_linear(self, l: f32) -> f32 {
        let bt709 = bt709_from_linear;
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
            SdrCurve::Srgb => srgb_encode(l),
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
    /// made viewable only by the camera maker's LUT (kompoz-video's `ColorTransform::Lut`).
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

/// The product of two matrices (`a` after `b`).
pub fn mul(a: &Matrix3, b: &Matrix3) -> Matrix3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// `m` applied to the colour `c`.
pub fn apply(m: &Matrix3, c: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2])
}

/// The inverse of `m` (an invertible one).
pub fn invert(m: &Matrix3) -> Matrix3 {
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
