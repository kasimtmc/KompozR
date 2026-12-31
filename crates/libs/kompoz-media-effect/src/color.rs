//! Effects that change a frame's colours (Media3's `RgbMatrix`, `HslAdjustment` and `ColorLut`s): each a function of
//! a pixel's SDR BT.709 values (BT.1886-encoded, 0..1, Media3's default SDR working colour space), composed in their
//! order into one 3D table — a [`VideoLook`] the renderer applies to the decoded frame as it converts it. HDR video
//! is brought into that SDR space and back ([`LookHdr::KeepHdr`]: it stays HDR) or tone mapped to SDR first.

use kompoz_video::{LookHdr, Lut3d, VideoLook};
use std::sync::Arc;

/// Media3's `RgbMatrix`: a 4×4 matrix (column-major, OpenGL's order) applied to each pixel's `(r, g, b, 1)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RgbMatrix {
    pub matrix: [f32; 16],
}

impl RgbMatrix {
    pub const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

    /// A matrix of an app's own (column-major).
    pub fn new(matrix: [f32; 16]) -> RgbMatrix {
        RgbMatrix { matrix }
    }

    /// Kotlin: `getMatrix(presentationTimeUs: Long, useHdr: Boolean): FloatArray`
    pub fn get_matrix(&self, _presentation_time_us: i64, _use_hdr: bool) -> [f32; 16] {
        self.matrix
    }

    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        let m = &self.matrix;
        let v = [c[0], c[1], c[2], 1.0];
        std::array::from_fn(|i| (0..4).map(|j| m[j * 4 + i] * v[j]).sum::<f32>())
    }
}

/// Media3's `RgbAdjustment` (its `Builder`): red, green and blue scaled.
pub struct RgbAdjustment;

/// Media3's `RgbAdjustment.Builder`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RgbAdjustmentBuilder {
    scales: [f32; 3],
}

impl RgbAdjustment {
    /// Kotlin: `RgbAdjustment.Builder()`
    #[allow(non_snake_case)]
    pub fn Builder() -> RgbAdjustmentBuilder {
        RgbAdjustmentBuilder { scales: [1.0; 3] }
    }
}

impl RgbAdjustmentBuilder {
    /// Kotlin: `setRedScale(redScale: Float)`
    pub fn set_red_scale(mut self, red_scale: f32) -> Self {
        self.scales[0] = red_scale.max(0.0);
        self
    }
    /// Kotlin: `setGreenScale(greenScale: Float)`
    pub fn set_green_scale(mut self, green_scale: f32) -> Self {
        self.scales[1] = green_scale.max(0.0);
        self
    }
    /// Kotlin: `setBlueScale(blueScale: Float)`
    pub fn set_blue_scale(mut self, blue_scale: f32) -> Self {
        self.scales[2] = blue_scale.max(0.0);
        self
    }
    pub fn build(self) -> RgbMatrix {
        let mut m = RgbMatrix::IDENTITY;
        for i in 0..3 {
            m[i * 5] = self.scales[i];
        }
        RgbMatrix { matrix: m }
    }
}

/// Media3's `RgbFilter`: grey scale, inverted.
pub struct RgbFilter;

impl RgbFilter {
    /// Each pixel its BT.709 luma.
    ///
    /// Kotlin: `RgbFilter.createGrayscaleFilter()`
    pub fn create_grayscale_filter() -> RgbMatrix {
        let (r, g, b) = (0.2126, 0.7152, 0.0722);
        RgbMatrix { matrix: [r, r, r, 0.0, g, g, g, 0.0, b, b, b, 0.0, 0.0, 0.0, 0.0, 1.0] }
    }

    /// Each value 1 − itself.
    ///
    /// Kotlin: `RgbFilter.createInvertedFilter()`
    pub fn create_inverted_filter() -> RgbMatrix {
        RgbMatrix { matrix: [-1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 1.0, 1.0, 1.0] }
    }
}

/// Media3's `Contrast`: −1 (flat grey) to 1 (as much as there is), 0 as it is.
///
/// Kotlin: `Contrast(contrast: Float)`
#[allow(non_snake_case)]
pub fn Contrast(contrast: f32) -> RgbMatrix {
    let c = contrast.clamp(-1.0, 1.0);
    let k = (1.0 + c) / (1.0001 - c);
    let o = 0.5 * (1.0 - k);
    RgbMatrix { matrix: [k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, k, 0.0, o, o, o, 1.0] }
}

/// Media3's `Brightness`: −1 (black) to 1 (white), 0 as it is: added to each value.
///
/// Kotlin: `Brightness(brightness: Float)`
#[allow(non_snake_case)]
pub fn Brightness(brightness: f32) -> RgbMatrix {
    let b = brightness.clamp(-1.0, 1.0);
    RgbMatrix { matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, b, b, b, 1.0] }
}

/// Media3's `HslAdjustment`: the hue turned by degrees, the saturation and lightness moved by −100..100 (added to
/// their 0..1 values as hundredths, clamped).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct HslAdjustment {
    pub hue_adjustment_degrees: f32,
    pub saturation_adjustment: f32,
    pub lightness_adjustment: f32,
}

/// Media3's `HslAdjustment.Builder`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct HslAdjustmentBuilder(HslAdjustment);

impl HslAdjustment {
    /// Kotlin: `HslAdjustment.Builder()`
    #[allow(non_snake_case)]
    pub fn Builder() -> HslAdjustmentBuilder {
        HslAdjustmentBuilder::default()
    }

    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        let (h, s, l) = rgb_to_hsl(c);
        let h = (h + self.hue_adjustment_degrees / 360.0).rem_euclid(1.0);
        let s = (s + self.saturation_adjustment / 100.0).clamp(0.0, 1.0);
        let l = (l + self.lightness_adjustment / 100.0).clamp(0.0, 1.0);
        hsl_to_rgb(h, s, l)
    }
}

impl HslAdjustmentBuilder {
    /// Kotlin: `adjustHue(hueAdjustmentDegrees: Float)`
    pub fn adjust_hue(mut self, hue_adjustment_degrees: f32) -> Self {
        self.0.hue_adjustment_degrees = hue_adjustment_degrees;
        self
    }
    /// Kotlin: `adjustSaturation(saturationAdjustment: Float)`
    pub fn adjust_saturation(mut self, saturation_adjustment: f32) -> Self {
        self.0.saturation_adjustment = saturation_adjustment.clamp(-100.0, 100.0);
        self
    }
    /// Kotlin: `adjustLightness(lightnessAdjustment: Float)`
    pub fn adjust_lightness(mut self, lightness_adjustment: f32) -> Self {
        self.0.lightness_adjustment = lightness_adjustment.clamp(-100.0, 100.0);
        self
    }
    pub fn build(self) -> HslAdjustment {
        self.0
    }
}

/// RGB (0..1) to hue (0..1), saturation and lightness.
pub fn rgb_to_hsl(c: [f32; 3]) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| v.clamp(0.0, 1.0));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-7 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

/// Hue (0..1), saturation and lightness to RGB.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s <= 0.0 {
        return [l; 3];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0)]
}

/// Media3's `SingleColorLut`: a 3D LUT (a `.cube` file's, or a cube of colours).
#[derive(Clone, PartialEq, Debug)]
pub struct SingleColorLut {
    pub lut: Arc<Lut3d>,
}

impl SingleColorLut {
    /// From a cube of ARGB colours indexed `[red][green][blue]` (as Media3 takes it), each side as long.
    ///
    /// Kotlin: `SingleColorLut.createFromCube(lutCube: Array<Array<IntArray>>)`
    pub fn create_from_cube(lut_cube: &[Vec<Vec<i32>>]) -> Result<SingleColorLut, String> {
        let n = lut_cube.len();
        if n < 2 || lut_cube.iter().any(|g| g.len() != n || g.iter().any(|b| b.len() != n)) {
            return Err(format!("a LUT cube must be N × N × N, N ≥ 2 (its red side is {n})"));
        }
        let channel = |argb: i32, shift: u32| ((argb as u32 >> shift) & 0xff) as f32 / 255.0;
        // (red fastest, as the renderer's tables)
        let table = (0..n * n * n)
            .map(|i| {
                let c = lut_cube[i % n][(i / n) % n][i / (n * n)];
                [channel(c, 16), channel(c, 8), channel(c, 0)]
            })
            .collect();
        Ok(SingleColorLut { lut: Arc::new(Lut3d { size: n, domain: ([0.0; 3], [1.0; 3]), table }) })
    }

    /// From a `.cube` file's text (Adobe/Resolve: `LUT_3D_SIZE`, red fastest; a 1D table made a 3D one).
    pub fn create_from_cube_text(text: &str) -> Result<SingleColorLut, String> {
        Ok(SingleColorLut { lut: Arc::new(Lut3d::parse_cube(text)?) })
    }

    /// From a `.cube` file.
    pub fn create_from_cube_file(path: impl AsRef<std::path::Path>) -> Result<SingleColorLut, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        SingleColorLut::create_from_cube_text(&text)
    }

    /// A table already read.
    pub fn from_lut(lut: Arc<Lut3d>) -> SingleColorLut {
        SingleColorLut { lut }
    }

    /// (stage 20) A table of `size`³ R'G'B' colours (0..1) given as values, three a colour (`r, g, b, r, g, b…`), red
    /// fastest, then green, then blue (a `.cube` file's order): an app's own look (a filter's strength blended in as a
    /// slider moves) made without writing `.cube` text to read again. KompozR's; Kotlin: `fromValues(size: Int,
    /// values: FloatArray)`. An error where there aren't `size`³ × 3 values, or `size` is under 2 or over 256.
    ///
    /// A `SingleColorLut` is shared, not copied: its clones hold the same table, and the items whose only colour
    /// effect is one of them are drawn through one table on the GPU (one texture).
    pub fn from_values(size: i32, values: Vec<f32>) -> Result<SingleColorLut, String> {
        let n = (size.clamp(0, 256) as usize).pow(3);
        if !(2..=256).contains(&size) || values.len() != n * 3 {
            return Err(format!("a LUT of side {size} has {n} colours (3 values each), not {} values", values.len()));
        }
        let table = values.chunks_exact(3).map(|c| [c[0], c[1], c[2]].map(|v| v.clamp(0.0, 1.0))).collect();
        let size = size as usize;
        Ok(SingleColorLut { lut: Arc::new(Lut3d { size, domain: ([0.0; 3], [1.0; 3]), table }) })
    }

    /// Kotlin: `getLength(presentationTimeUs: Long): Int`
    pub fn get_length(&self, _presentation_time_us: i64) -> i32 {
        self.lut.size as i32
    }
}

/// One colour effect, as a chain bakes it.
#[derive(Clone, Copy, Debug)]
pub enum ColorStep<'a> {
    Matrix(&'a RgbMatrix),
    Hsl(&'a HslAdjustment),
    Lut(&'a SingleColorLut),
}

impl ColorStep<'_> {
    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        match self {
            ColorStep::Matrix(m) => m.apply(c).map(|v| v.clamp(0.0, 1.0)),
            ColorStep::Hsl(h) => h.apply(c),
            ColorStep::Lut(l) => l.lut.sample(c).map(|v| v.clamp(0.0, 1.0)),
        }
    }
}

/// The size of a look's table: 33³, or a LUT's own where it is finer (at most 65).
pub fn look_size(steps: &[ColorStep<'_>]) -> usize {
    steps
        .iter()
        .filter_map(|s| match s {
            ColorStep::Lut(l) => Some(l.lut.size),
            _ => None,
        })
        .fold(33, usize::max)
        .min(65)
}

/// `steps` composed into one look (none: no step, and `hdr` keeps HDR — nothing to do), with what it does with HDR.
pub fn bake_look(steps: &[ColorStep<'_>], hdr: LookHdr) -> Option<VideoLook> {
    if steps.is_empty() {
        return (hdr == LookHdr::ToneMapToSdr).then_some(VideoLook { lut: None, hdr });
    }
    // (one LUT alone: its own table, not sampled again)
    if let [ColorStep::Lut(l)] = steps {
        return Some(VideoLook { lut: Some(l.lut.clone()), hdr });
    }
    let lut = Lut3d::from_fn(look_size(steps), |c| steps.iter().fold(c, |c, s| s.apply(c)));
    Some(VideoLook { lut: Some(Arc::new(lut)), hdr })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tolerance)
    }

    #[test]
    fn matrices_do_what_media3_s_do() {
        let grey = RgbFilter::create_grayscale_filter().apply([1.0, 0.0, 0.0]);
        assert!(near(grey, [0.2126; 3], 1e-5), "{grey:?}");
        assert!(near(RgbFilter::create_inverted_filter().apply([0.2, 0.5, 1.0]), [0.8, 0.5, 0.0], 1e-6));
        let red = RgbAdjustment::Builder().set_red_scale(2.0).set_blue_scale(0.5).build();
        assert!(near(red.apply([0.25, 0.5, 0.5]), [0.5, 0.5, 0.25], 1e-6));
        assert!(near(Contrast(0.0).apply([0.3, 0.6, 0.9]), [0.3, 0.6, 0.9], 1e-3));
        let flat = Contrast(-1.0).apply([0.1, 0.6, 0.9]);
        assert!(near(flat, [0.5; 3], 1e-3), "{flat:?}");
        assert!(near(Brightness(0.25).apply([0.1, 0.2, 0.3]), [0.35, 0.45, 0.55], 1e-6));
    }

    #[test]
    fn hsl_round_trips_and_adjusts() {
        for c in [[0.2, 0.4, 0.8], [1.0, 0.0, 0.0], [0.5, 0.5, 0.5], [0.9, 0.7, 0.1]] {
            let (h, s, l) = rgb_to_hsl(c);
            assert!(near(hsl_to_rgb(h, s, l), c, 1e-5), "{c:?}");
        }
        let turned = HslAdjustment::Builder().adjust_hue(120.0).build().apply([1.0, 0.0, 0.0]);
        assert!(near(turned, [0.0, 1.0, 0.0], 1e-5), "{turned:?}");
        let grey = HslAdjustment::Builder().adjust_saturation(-100.0).build().apply([1.0, 0.0, 0.0]);
        assert!(near(grey, [0.5; 3], 1e-5), "{grey:?}");
        let white = HslAdjustment::Builder().adjust_lightness(100.0).build().apply([0.2, 0.3, 0.4]);
        assert!(near(white, [1.0; 3], 1e-5));
    }

    #[test]
    fn cubes_are_red_fastest_and_chains_bake_in_order() {
        // A 2³ cube whose red output is 1 − red: indexed [r][g][b].
        let cube: Vec<Vec<Vec<i32>>> = (0..2)
            .map(|r| {
                (0..2)
                    .map(|g| (0..2).map(|b| (((1 - r) * 255) << 16) | ((g * 255) << 8) | (b * 255)).collect())
                    .collect()
            })
            .collect();
        let lut = SingleColorLut::create_from_cube(&cube).unwrap();
        assert!(near(lut.lut.sample([0.0, 1.0, 0.0]), [1.0, 1.0, 0.0], 1e-6));
        assert!(near(lut.lut.sample([1.0, 0.0, 1.0]), [0.0, 0.0, 1.0], 1e-6));
        assert!(SingleColorLut::create_from_cube(&cube[..1]).is_err());
        // The same from a .cube file's text (red fastest).
        let mut text = String::from("LUT_3D_SIZE 2\n");
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    text += &format!("{} {g} {b}\n", 1 - r);
                }
            }
        }
        let read = SingleColorLut::create_from_cube_text(&text).unwrap();
        assert_eq!(read.lut.table, lut.lut.table);
        // (stage 20) The same from its values, no text; a clone the same table (one look, one texture).
        let values = (0..8).flat_map(|i| [1.0 - (i & 1) as f32, ((i >> 1) & 1) as f32, (i >> 2) as f32]).collect();
        let made = SingleColorLut::from_values(2, values).unwrap();
        assert_eq!(made.lut.table, lut.lut.table);
        assert!(SingleColorLut::from_values(2, vec![0.0; 23]).is_err());
        assert!(SingleColorLut::from_values(1, vec![0.0; 3]).is_err());
        let shared = made.clone();
        assert!(Arc::ptr_eq(&shared.lut, &made.lut));
        let looks = [made, shared].map(|l| bake_look(&[ColorStep::Lut(&l)], LookHdr::KeepHdr).unwrap().lut.unwrap());
        assert!(Arc::ptr_eq(&looks[0], &looks[1]));
        // Order matters: brightness then invert (0.25 → 0.75 → 0.25), invert then brightness (0.75 → 1.25 → 1).
        let (b, i) = (Brightness(0.5), RgbFilter::create_inverted_filter());
        let one = bake_look(&[ColorStep::Matrix(&b), ColorStep::Matrix(&i)], LookHdr::KeepHdr).unwrap();
        let two = bake_look(&[ColorStep::Matrix(&i), ColorStep::Matrix(&b)], LookHdr::KeepHdr).unwrap();
        assert!(near(one.lut.unwrap().sample([0.25; 3]), [0.25; 3], 1e-3));
        assert!(near(two.lut.unwrap().sample([0.25; 3]), [1.0; 3], 1e-3));
        assert!(bake_look(&[], LookHdr::KeepHdr).is_none());
        assert!(bake_look(&[], LookHdr::ToneMapToSdr).is_some_and(|l| l.lut.is_none()));
    }
}
