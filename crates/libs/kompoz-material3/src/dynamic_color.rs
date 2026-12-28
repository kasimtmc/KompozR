//! Color schemes of the system's colors, as Compose's DynamicTonalPalette.android.kt (Android 12's "Material You",
//! `dynamicLightColorScheme(context)`): the system's palettes ([`LocalDynamicTonalPalette`], what the host is told —
//! on a Linux desktop made from its accent color) are read as Android 12–13's resources give them (the tones the
//! system has as they are; the neutral variant tones it lacks its key color's hue and chroma at that tone, Compose
//! 1.6's `Cam.toColor`), in a scheme of Compose's mapping (`dynamicLightColorScheme31`). Where the system gives no
//! palette the scheme is Material's baseline. The wallpaper's own palettes ([`LocalWallpaperTonalPalette`], where
//! the app has the kompoz-wallpaper-color-scheme library — the umbrella's `wallpaper-color-scheme` feature — and it
//! reads the wallpaper) make schemes of their own the same way; without them (no library, no wallpaper read) the
//! wallpaper schemes fall back to the system's colors' schemes, and to the baseline where the system gives none either.
//!
//! On Android the host's palettes are the system's `system_accent1_*` … `system_neutral2_*` colors (Android 12's), so
//! every Android version gets the Android 12 mapping: Android 14's own scheme colors (`system_primary_light`, …:
//! `dynamicLightColorScheme34`) aren't read (docs/limits.md, Android).

use crate::color_scheme::{ColorScheme, dark_color_scheme, light_color_scheme};
use kompoz_graphics::Color;
use kompoz_graphics::material_color::hct::HctSolver;
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_ui::platform::{LocalDynamicTonalPalette, LocalWallpaperTonalPalette};

/// Material's light scheme of the system's colors (Compose's `dynamicLightColorScheme(context)`): from the host's
/// palette ([`LocalDynamicTonalPalette`]), Material's baseline where it has none ([`is_dynamic_color_available`]).
pub fn dynamic_light_color_scheme() -> ColorScheme {
    match LocalDynamicTonalPalette.current() {
        Some(p) => dynamic_light_color_scheme_of(&p),
        None => light_color_scheme(),
    }
}

/// Material's dark scheme of the system's colors (Compose's `dynamicDarkColorScheme(context)`), the baseline's
/// where the host has none.
pub fn dynamic_dark_color_scheme() -> ColorScheme {
    match LocalDynamicTonalPalette.current() {
        Some(p) => dynamic_dark_color_scheme_of(&p),
        None => dark_color_scheme(),
    }
}

/// Whether the host has the system's palette (the dynamic schemes aren't the baseline's).
pub fn is_dynamic_color_available() -> bool {
    LocalDynamicTonalPalette.current().is_some()
}

/// The light scheme of a palette as Android's resources give it (Compose's `dynamicLightColorScheme31`).
///
/// Kotlin: `dynamicLightColorScheme(palette: DynamicTonalPalette)`
pub fn dynamic_light_color_scheme_of(palette: &DynamicTonalPalette) -> ColorScheme {
    dynamic_light_color_scheme31(palette)
}

/// The dark scheme of a palette (Compose's `dynamicDarkColorScheme31`).
///
/// Kotlin: `dynamicDarkColorScheme(palette: DynamicTonalPalette)`
pub fn dynamic_dark_color_scheme_of(palette: &DynamicTonalPalette) -> ColorScheme {
    dynamic_dark_color_scheme31(palette)
}

/// Material's light scheme of the wallpaper's colors: from the host's wallpaper palette
/// ([`LocalWallpaperTonalPalette`]); where it has none ([`is_wallpaper_color_available`]: no library, no wallpaper
/// read, its picture missing or unreadable), the system's colors' scheme ([`dynamic_light_color_scheme`]: the
/// accent's), and Material's baseline where the system has none either.
pub fn wallpaper_light_color_scheme() -> ColorScheme {
    match LocalWallpaperTonalPalette.current() {
        Some(p) => dynamic_light_color_scheme_of(&p),
        None => dynamic_light_color_scheme(),
    }
}

/// Material's dark scheme of the wallpaper's colors; where the host has none, the system's colors'
/// ([`dynamic_dark_color_scheme`]), and the baseline's where it has none either.
pub fn wallpaper_dark_color_scheme() -> ColorScheme {
    match LocalWallpaperTonalPalette.current() {
        Some(p) => dynamic_dark_color_scheme_of(&p),
        None => dynamic_dark_color_scheme(),
    }
}

/// Whether the host has the wallpaper's palette itself (never without the kompoz-wallpaper-color-scheme library): the
/// wallpaper schemes are the wallpaper's, not the system's colors' or the baseline they fall back to.
pub fn is_wallpaper_color_available() -> bool {
    LocalWallpaperTonalPalette.current().is_some()
}

/// The tone of a key color's palette as Android 12–13's color resources give it: `system_<key>_<n>` is tone
/// `100 - n / 10` (`_0` white, `_1000` black), the palettes' 13 tones ([`DynamicTonalPalette::TONES`]).
fn accent(palette: &[Color; 13], tone: i32) -> Color {
    let index = DynamicTonalPalette::TONES.iter().position(|t| *t == tone);
    palette[index.expect("one of the system's 13 tones")]
}

/// The neutral variant key color's CAM hue and chroma (Compose's private `neutralVariantKeyColor(context)`: the
/// `system_neutral2_600` resource, tone 40, as a `Cam`).
fn neutral_variant_key_color(p: &DynamicTonalPalette) -> (f32, f32) {
    cam_hue_chroma(color_to_argb(accent(&p.neutral2, 40)))
}

/// A key color at another tone (Compose's private `Cam.toColor(tone)`: `Cam.getInt(hue, chroma, tone)`, the
/// HctSolver's color of that hue, chroma and L*).
fn cam_to_color((hue, chroma): (f32, f32), tone: f32) -> Color {
    Color::from_argb(HctSolver::solve_to_int(hue as f64, chroma as f64, tone as f64))
}

/// The neutral variant tones a scheme reads: the system's resource where it has that tone, else the key color at
/// it (98, 96, 94, 92, 87, 24, 22, 17, 12, 6, 4: Android's resources lack them).
fn neutral_variant_tones(p: &DynamicTonalPalette) -> impl Fn(i32) -> Color + '_ {
    let key_color = neutral_variant_key_color(p);
    move |tone| match DynamicTonalPalette::TONES.iter().position(|t| *t == tone) {
        Some(index) => p.neutral2[index],
        None => cam_to_color(key_color, tone as f32),
    }
}

/// The light scheme of the system's palettes (Compose's internal `dynamicLightColorScheme31(context)`): the
/// baseline's error colors, the rest the palettes' tones. (1.6 reads the tones a scheme needs straight from the
/// resources, making only the neutral variant tones they lack, of its key color; alpha17 first made a whole
/// internal `TonalPalette` — 1.6 removed it —, neutrals included, which no scheme read.)
pub(crate) fn dynamic_light_color_scheme31(p: &DynamicTonalPalette) -> ColorScheme {
    let neutral_variant = neutral_variant_tones(p);
    ColorScheme {
        primary: accent(&p.accent1, 40),
        on_primary: accent(&p.accent1, 100),
        primary_container: accent(&p.accent1, 90),
        on_primary_container: accent(&p.accent1, 10),
        inverse_primary: accent(&p.accent1, 80),
        secondary: accent(&p.accent2, 40),
        on_secondary: accent(&p.accent2, 100),
        secondary_container: accent(&p.accent2, 90),
        on_secondary_container: accent(&p.accent2, 10),
        tertiary: accent(&p.accent3, 40),
        on_tertiary: accent(&p.accent3, 100),
        tertiary_container: accent(&p.accent3, 90),
        on_tertiary_container: accent(&p.accent3, 10),
        background: neutral_variant(98),
        on_background: neutral_variant(10),
        surface: neutral_variant(98),
        on_surface: neutral_variant(10),
        surface_variant: neutral_variant(90),
        on_surface_variant: neutral_variant(30),
        inverse_surface: neutral_variant(20),
        inverse_on_surface: neutral_variant(95),
        outline: neutral_variant(50),
        outline_variant: neutral_variant(80),
        scrim: neutral_variant(0),
        surface_bright: neutral_variant(98),
        surface_dim: neutral_variant(87),
        surface_container: neutral_variant(94),
        surface_container_high: neutral_variant(92),
        surface_container_highest: neutral_variant(90),
        surface_container_low: neutral_variant(96),
        surface_container_lowest: neutral_variant(100),
        surface_tint: accent(&p.accent1, 40),
        primary_fixed: accent(&p.accent1, 90),
        primary_fixed_dim: accent(&p.accent1, 80),
        on_primary_fixed: accent(&p.accent1, 10),
        on_primary_fixed_variant: accent(&p.accent1, 30),
        secondary_fixed: accent(&p.accent2, 90),
        secondary_fixed_dim: accent(&p.accent2, 80),
        on_secondary_fixed: accent(&p.accent2, 10),
        on_secondary_fixed_variant: accent(&p.accent2, 30),
        tertiary_fixed: accent(&p.accent3, 90),
        tertiary_fixed_dim: accent(&p.accent3, 80),
        on_tertiary_fixed: accent(&p.accent3, 10),
        on_tertiary_fixed_variant: accent(&p.accent3, 30),
        ..light_color_scheme()
    }
}

/// The dark scheme of the system's palettes (Compose's internal `dynamicDarkColorScheme31(context)`): the baseline's
/// error colors, the rest the palettes' tones.
pub(crate) fn dynamic_dark_color_scheme31(p: &DynamicTonalPalette) -> ColorScheme {
    let neutral_variant = neutral_variant_tones(p);
    ColorScheme {
        primary: accent(&p.accent1, 80),
        on_primary: accent(&p.accent1, 20),
        primary_container: accent(&p.accent1, 30),
        on_primary_container: accent(&p.accent1, 90),
        inverse_primary: accent(&p.accent1, 40),
        secondary: accent(&p.accent2, 80),
        on_secondary: accent(&p.accent2, 20),
        secondary_container: accent(&p.accent2, 30),
        on_secondary_container: accent(&p.accent2, 90),
        tertiary: accent(&p.accent3, 80),
        on_tertiary: accent(&p.accent3, 20),
        tertiary_container: accent(&p.accent3, 30),
        on_tertiary_container: accent(&p.accent3, 90),
        background: neutral_variant(6),
        on_background: neutral_variant(90),
        surface: neutral_variant(6),
        on_surface: neutral_variant(90),
        surface_variant: neutral_variant(30),
        on_surface_variant: neutral_variant(80),
        inverse_surface: neutral_variant(90),
        inverse_on_surface: neutral_variant(20),
        outline: neutral_variant(60),
        outline_variant: neutral_variant(30),
        scrim: neutral_variant(0),
        surface_bright: neutral_variant(24),
        surface_dim: neutral_variant(6),
        surface_container: neutral_variant(12),
        surface_container_high: neutral_variant(17),
        surface_container_highest: neutral_variant(22),
        surface_container_low: neutral_variant(10),
        surface_container_lowest: neutral_variant(4),
        surface_tint: accent(&p.accent1, 80),
        primary_fixed: accent(&p.accent1, 90),
        primary_fixed_dim: accent(&p.accent1, 80),
        on_primary_fixed: accent(&p.accent1, 10),
        on_primary_fixed_variant: accent(&p.accent1, 30),
        secondary_fixed: accent(&p.accent2, 90),
        secondary_fixed_dim: accent(&p.accent2, 80),
        on_secondary_fixed: accent(&p.accent2, 10),
        on_secondary_fixed_variant: accent(&p.accent2, 30),
        tertiary_fixed: accent(&p.accent3, 90),
        tertiary_fixed_dim: accent(&p.accent3, 80),
        on_tertiary_fixed: accent(&p.accent3, 10),
        on_tertiary_fixed_variant: accent(&p.accent3, 30),
        ..dark_color_scheme()
    }
}

/// A color's ARGB (Compose's toArgb: its sRGB channels rounded).
fn color_to_argb(color: Color) -> u32 {
    let c = color.in_srgb();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    byte(c.alpha()) << 24 | byte(c.red()) << 16 | byte(c.green()) << 8 | byte(c.blue())
}

// ---- Compose's float CAM16 (internal colorUtil's Cam.fromInt in its default Frame) ------------------------------

const XYZ_TO_CAM16RGB: [[f32; 3]; 3] =
    [[0.401288, 0.650173, -0.051461], [-0.250268, 1.204414, 0.045854], [-0.002079, 0.048952, 0.953127]];
const WHITE_POINT_D65: [f32; 3] = [95.047, 100.0, 108.883];
const SRGB_TO_XYZ: [[f64; 3]; 3] =
    [[0.41233895, 0.35762064, 0.18051042], [0.2126, 0.7152, 0.0722], [0.01932141, 0.11916382, 0.95034478]];

/// The viewing conditions of sRGB's standard (Compose's internal `Frame.Default`).
struct Frame {
    n: f32,
    aw: f32,
    nbb: f32,
    ncb: f32,
    c: f32,
    nc: f32,
    rgb_d: [f32; 3],
    fl: f32,
    z: f32,
}

fn y_from_lstar(lstar: f64) -> f64 {
    if lstar > 8.0 { ((lstar + 16.0) / 116.0).powf(3.0) * 100.0 } else { lstar / (24389.0 / 27.0) * 100.0 }
}

fn lerp(start: f32, stop: f32, amount: f32) -> f32 {
    (1.0 - amount) * start + amount * stop
}

/// Compose's `Frame.make(WHITE_POINT_D65, (200 / π · Y(50) / 100), 50, 2, false)`.
fn default_frame() -> Frame {
    let whitepoint = WHITE_POINT_D65;
    let adapting_luminance = (200.0f64 / std::f64::consts::PI * y_from_lstar(50.0) / 100.0) as f32;
    let background_lstar = 50.0f32;
    let surround = 2.0f32;
    let m = XYZ_TO_CAM16RGB;
    let r_w = whitepoint[0] * m[0][0] + whitepoint[1] * m[0][1] + whitepoint[2] * m[0][2];
    let g_w = whitepoint[0] * m[1][0] + whitepoint[1] * m[1][1] + whitepoint[2] * m[1][2];
    let b_w = whitepoint[0] * m[2][0] + whitepoint[1] * m[2][1] + whitepoint[2] * m[2][2];
    let f = 0.8 + (surround / 10.0);
    let c = if f >= 0.9 { lerp(0.59, 0.69, (f - 0.9) * 10.0) } else { lerp(0.525, 0.59, (f - 0.8) * 10.0) };
    let d = f * (1.0 - ((1.0 / 3.6) * (((-adapting_luminance - 42.0) / 92.0) as f64).exp() as f32));
    let d = d.clamp(0.0, 1.0);
    let nc = f;
    let rgb_d = [d * (100.0 / r_w) + 1.0 - d, d * (100.0 / g_w) + 1.0 - d, d * (100.0 / b_w) + 1.0 - d];
    let k = 1.0 / (5.0 * adapting_luminance + 1.0);
    let k4 = k * k * k * k;
    let k4f = 1.0 - k4;
    let fl = (k4 * adapting_luminance) + (0.1 * k4f * k4f * (5.0 * adapting_luminance as f64).cbrt() as f32);
    let n = y_from_lstar(background_lstar as f64) as f32 / whitepoint[1];
    let z = 1.48 + n.sqrt();
    let nbb = 0.725 / n.powf(0.2);
    let factors = [
        (fl * rgb_d[0] * r_w / 100.0).powf(0.42),
        (fl * rgb_d[1] * g_w / 100.0).powf(0.42),
        (fl * rgb_d[2] * b_w / 100.0).powf(0.42),
    ];
    let rgb_a = factors.map(|f| (400.0 * f) / (f + 27.13));
    let aw = ((2.0 * rgb_a[0]) + rgb_a[1] + (0.05 * rgb_a[2])) * nbb;
    Frame { n, aw, nbb, ncb: nbb, c, nc, rgb_d, fl, z }
}

fn linearized(component: u32) -> f32 {
    let normalized = component as f32 / 255.0;
    if normalized <= 0.04045 { normalized / 12.92 * 100.0 } else { ((normalized + 0.055) / 1.055).powf(2.4) * 100.0 }
}

/// A color's CAM16 hue and chroma in sRGB's frame, in Compose's floats (`Cam.fromInt`).
fn cam_hue_chroma(argb: u32) -> (f32, f32) {
    let frame = default_frame();
    let (r, g, b) = (linearized(argb >> 16 & 0xFF), linearized(argb >> 8 & 0xFF), linearized(argb & 0xFF));
    let s = SRGB_TO_XYZ;
    let xyz = [
        (r as f64 * s[0][0] + g as f64 * s[0][1] + b as f64 * s[0][2]) as f32,
        (r as f64 * s[1][0] + g as f64 * s[1][1] + b as f64 * s[1][2]) as f32,
        (r as f64 * s[2][0] + g as f64 * s[2][1] + b as f64 * s[2][2]) as f32,
    ];
    let m = XYZ_TO_CAM16RGB;
    let r_t = xyz[0] * m[0][0] + xyz[1] * m[0][1] + xyz[2] * m[0][2];
    let g_t = xyz[0] * m[1][0] + xyz[1] * m[1][1] + xyz[2] * m[1][2];
    let b_t = xyz[0] * m[2][0] + xyz[1] * m[2][1] + xyz[2] * m[2][2];
    let (r_d, g_d, b_d) = (frame.rgb_d[0] * r_t, frame.rgb_d[1] * g_t, frame.rgb_d[2] * b_t);
    let adapted = |v: f32| {
        let af = (frame.fl * v.abs() / 100.0).powf(0.42);
        v.signum_or_zero() * 400.0 * af / (af + 27.13)
    };
    let (r_a, g_a, b_a) = (adapted(r_d), adapted(g_d), adapted(b_d));
    let a = (11.0 * r_a + -12.0 * g_a + b_a) / 11.0;
    let b = (r_a + g_a - 2.0 * b_a) / 9.0;
    let u = (20.0 * r_a + 20.0 * g_a + 21.0 * b_a) / 20.0;
    let p2 = (40.0 * r_a + 20.0 * g_a + b_a) / 20.0;
    let atan_degrees = b.atan2(a) * 180.0 / std::f32::consts::PI;
    let hue = if atan_degrees < 0.0 {
        atan_degrees + 360.0
    } else if atan_degrees >= 360.0 {
        atan_degrees - 360.0
    } else {
        atan_degrees
    };
    let ac = p2 * frame.nbb;
    let j = 100.0 * (ac / frame.aw).powf(frame.c * frame.z);
    let hue_prime = if (hue as f64) < 20.14 { hue + 360.0 } else { hue };
    let e_hue = 0.25 * ((hue_prime * std::f32::consts::PI / 180.0 + 2.0).cos() + 3.8);
    let p1 = 50000.0 / 13.0 * e_hue * frame.nc * frame.ncb;
    let t = p1 * (a * a + b * b).sqrt() / (u + 0.305);
    let alpha = t.powf(0.9) * (1.64 - 0.29f32.powf(frame.n)).powf(0.73);
    let chroma = alpha * (j / 100.0).sqrt();
    (hue, chroma)
}

/// Kotlin's `sign` of a float: -1, 0 or 1 (Rust's `signum` gives 1 for +0).
trait SignumOrZero {
    fn signum_or_zero(self) -> f32;
}

impl SignumOrZero for f32 {
    fn signum_or_zero(self) -> f32 {
        if self == 0.0 || self.is_nan() { self } else { self.signum() }
    }
}
