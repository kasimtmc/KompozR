//! SVG filters (SVG 1.1's and Filter Effects 1's `filter` element, as Skia's SkSVGFilter and its SkSVGFe… nodes
//! build image filters): a filter's primitives read, and run over the pixels of what they filter. The element's
//! content is drawn into a bitmap of the filter region's pixels (where the region lands in what is drawn, or, under a
//! transform that turns or skews, in a space only scaled), its pixels read, and each primitive done in turn on
//! premultiplied pixels — in linearRGB or sRGB as its `color-interpolation-filters` says — its result named or
//! passed to the next, the last drawn back in place of the content.

use super::values::{Length, parse_number, parse_numbers};
use kompoz_graphics::Rect;

/// A `filter` element: its region's units (the object's bounding box, the default, or user space), its primitives'
/// units, its region (x, y, width, height; unset: -10%, -10%, 120%, 120%).
#[derive(Clone, Debug)]
pub(crate) struct FilterDef {
    pub units_obb: bool,
    pub primitive_obb: bool,
    pub rect: [Option<Length>; 4],
}

/// What a primitive takes in (its `in` or `in2`).
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Input {
    SourceGraphic,
    SourceAlpha,
    /// BackgroundImage and BackgroundAlpha: what is behind isn't kept (as in Skia and the browsers): nothing.
    Background,
    FillPaint,
    StrokePaint,
    Named(String),
}

/// An `in` attribute: none where it isn't given (the result before, or the source for the first).
pub(super) fn parse_input(v: &str) -> Option<Input> {
    Some(match v.trim() {
        "" => return None,
        "SourceGraphic" => Input::SourceGraphic,
        "SourceAlpha" => Input::SourceAlpha,
        "BackgroundImage" | "BackgroundAlpha" => Input::Background,
        "FillPaint" => Input::FillPaint,
        "StrokePaint" => Input::StrokePaint,
        name => Input::Named(name.to_string()),
    })
}

/// A primitive (or a part of one): what it is, its subregion as given, its result's name, its inputs.
#[derive(Clone, Debug)]
pub(crate) struct FeNode {
    pub kind: FeKind,
    pub rect: [Option<Length>; 4],
    pub result: Option<String>,
    pub input: Option<Input>,
    pub input2: Option<Input>,
}

/// feComposite's operators.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum CompositeOp {
    Over,
    In,
    Out,
    Atop,
    Xor,
    Lighter,
    Arithmetic([f32; 4]),
}

/// feBlend's modes (Compositing and Blending's).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum BlendOp {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

/// A feComponentTransfer function (feFuncR, G, B, A).
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum TransferFn {
    Identity,
    Table(Vec<f32>),
    Discrete(Vec<f32>),
    Linear { slope: f32, intercept: f32 },
    Gamma { amplitude: f32, exponent: f32, offset: f32 },
}

/// What a primitive does.
#[derive(Clone, Debug)]
pub(crate) enum FeKind {
    /// Its flood-color and flood-opacity, over its subregion.
    Flood,
    /// Standard deviations across and down (in primitive units); its edges `edgeMode` (none: transparent past them,
    /// `duplicate`: the edge's pixels, `wrap`).
    GaussianBlur {
        sx: f32,
        sy: f32,
        edge: Edge,
    },
    Offset {
        dx: f32,
        dy: f32,
    },
    /// A 4 x 5 matrix over unpremultiplied colors (saturate, hueRotate and luminanceToAlpha made into one).
    ColorMatrix([f32; 20]),
    Composite(CompositeOp),
    Blend(BlendOp),
    /// Its feMergeNode children's inputs, each over the ones before.
    Merge,
    MergeNode,
    /// A shadow of its input (its alpha blurred, moved, in flood-color) under it.
    DropShadow {
        dx: f32,
        dy: f32,
        sx: f32,
        sy: f32,
    },
    /// Its feFunc… children.
    ComponentTransfer,
    /// 0 R, 1 G, 2 B, 3 A.
    Func(usize, TransferFn),
    /// Radii across and down; dilate (true) or erode.
    Morphology {
        rx: f32,
        ry: f32,
        dilate: bool,
    },
    /// Its input's subregion repeated over its own.
    Tile,
    /// Perlin turbulence (SVG's reference code): base frequencies, octaves, seed, fractal noise (or turbulence),
    /// stitched tiles.
    Turbulence {
        fx: f32,
        fy: f32,
        octaves: i32,
        seed: f32,
        fractal: bool,
        stitch: bool,
    },
}

/// What a blur takes past its input's edges.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Edge {
    None,
    Duplicate,
    Wrap,
}

impl FeKind {
    /// The primitive named `name` with its attributes from `attr` (empty where not given); none for one that isn't
    /// read (left out with what is in it: feImage, the lighting ones, feConvolveMatrix, feDisplacementMap).
    pub(super) fn parse<'e>(name: &str, attr: &dyn Fn(&str) -> &'e str) -> Option<FeKind> {
        let num = |n: &str, d: f32| parse_number(attr(n)).unwrap_or(d);
        let pair = |n: &str| match parse_numbers(attr(n)).as_deref() {
            Some([a]) => Some((*a, *a)),
            Some([a, b]) => Some((*a, *b)),
            _ => None,
        };
        Some(match name {
            "feFlood" => FeKind::Flood,
            "feGaussianBlur" => {
                let (sx, sy) = pair("stdDeviation").unwrap_or((0.0, 0.0));
                let edge = match attr("edgeMode").trim() {
                    "duplicate" => Edge::Duplicate,
                    "wrap" => Edge::Wrap,
                    _ => Edge::None,
                };
                FeKind::GaussianBlur { sx, sy, edge }
            }
            "feOffset" => FeKind::Offset { dx: num("dx", 0.0), dy: num("dy", 0.0) },
            "feDropShadow" => {
                let (sx, sy) = pair("stdDeviation").unwrap_or((2.0, 2.0));
                FeKind::DropShadow { dx: num("dx", 2.0), dy: num("dy", 2.0), sx, sy }
            }
            "feColorMatrix" => FeKind::ColorMatrix(color_matrix(attr("type").trim(), attr("values"))?),
            "feComposite" => FeKind::Composite(match attr("operator").trim() {
                "in" => CompositeOp::In,
                "out" => CompositeOp::Out,
                "atop" => CompositeOp::Atop,
                "xor" => CompositeOp::Xor,
                "lighter" => CompositeOp::Lighter,
                "arithmetic" => {
                    CompositeOp::Arithmetic([num("k1", 0.0), num("k2", 0.0), num("k3", 0.0), num("k4", 0.0)])
                }
                _ => CompositeOp::Over,
            }),
            "feBlend" => FeKind::Blend(match attr("mode").trim() {
                "multiply" => BlendOp::Multiply,
                "screen" => BlendOp::Screen,
                "overlay" => BlendOp::Overlay,
                "darken" => BlendOp::Darken,
                "lighten" => BlendOp::Lighten,
                "color-dodge" => BlendOp::ColorDodge,
                "color-burn" => BlendOp::ColorBurn,
                "hard-light" => BlendOp::HardLight,
                "soft-light" => BlendOp::SoftLight,
                "difference" => BlendOp::Difference,
                "exclusion" => BlendOp::Exclusion,
                "hue" => BlendOp::Hue,
                "saturation" => BlendOp::Saturation,
                "color" => BlendOp::Color,
                "luminosity" => BlendOp::Luminosity,
                _ => BlendOp::Normal,
            }),
            "feMerge" => FeKind::Merge,
            "feMergeNode" => FeKind::MergeNode,
            "feComponentTransfer" => FeKind::ComponentTransfer,
            f @ ("feFuncR" | "feFuncG" | "feFuncB" | "feFuncA") => {
                let channel = match f {
                    "feFuncR" => 0,
                    "feFuncG" => 1,
                    "feFuncB" => 2,
                    _ => 3,
                };
                let values = parse_numbers(attr("tableValues")).unwrap_or_default();
                let func = match attr("type").trim() {
                    "table" if !values.is_empty() => TransferFn::Table(values),
                    "discrete" if !values.is_empty() => TransferFn::Discrete(values),
                    "linear" => TransferFn::Linear { slope: num("slope", 1.0), intercept: num("intercept", 0.0) },
                    "gamma" => TransferFn::Gamma {
                        amplitude: num("amplitude", 1.0),
                        exponent: num("exponent", 1.0),
                        offset: num("offset", 0.0),
                    },
                    _ => TransferFn::Identity,
                };
                FeKind::Func(channel, func)
            }
            "feMorphology" => {
                let (rx, ry) = pair("radius").unwrap_or((0.0, 0.0));
                FeKind::Morphology { rx, ry, dilate: attr("operator").trim() == "dilate" }
            }
            "feTile" => FeKind::Tile,
            "feTurbulence" => {
                let (fx, fy) = pair("baseFrequency").unwrap_or((0.0, 0.0));
                FeKind::Turbulence {
                    fx,
                    fy,
                    octaves: num("numOctaves", 1.0) as i32,
                    seed: num("seed", 0.0),
                    fractal: attr("type").trim() == "fractalNoise",
                    stitch: attr("stitchTiles").trim() == "stitch",
                }
            }
            _ => return None,
        })
    }
}

/// feColorMatrix's matrix: `matrix` (20 values; another count: the identity), `saturate` (one, 0..1; none: 1),
/// `hueRotate` (degrees; none: 0), `luminanceToAlpha`.
fn color_matrix(kind: &str, values: &str) -> Option<[f32; 20]> {
    const IDENTITY: [f32; 20] = [1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0., 1., 0.];
    let v = parse_numbers(values);
    Some(match kind {
        "saturate" => {
            let s = match v.as_deref() {
                Some([s]) => *s,
                _ => 1.0,
            };
            [
                0.213 + 0.787 * s,
                0.715 - 0.715 * s,
                0.072 - 0.072 * s,
                0.,
                0.,
                0.213 - 0.213 * s,
                0.715 + 0.285 * s,
                0.072 - 0.072 * s,
                0.,
                0.,
                0.213 - 0.213 * s,
                0.715 - 0.715 * s,
                0.072 + 0.928 * s,
                0.,
                0.,
                0.,
                0.,
                0.,
                1.,
                0.,
            ]
        }
        "hueRotate" => {
            let deg = match v.as_deref() {
                Some([d]) => *d,
                _ => 0.0,
            };
            let (s, c) = deg.to_radians().sin_cos();
            [
                0.213 + c * 0.787 - s * 0.213,
                0.715 - c * 0.715 - s * 0.715,
                0.072 - c * 0.072 + s * 0.928,
                0.,
                0.,
                0.213 - c * 0.213 + s * 0.143,
                0.715 + c * 0.285 + s * 0.140,
                0.072 - c * 0.072 - s * 0.283,
                0.,
                0.,
                0.213 - c * 0.213 - s * 0.787,
                0.715 - c * 0.715 + s * 0.715,
                0.072 + c * 0.928 + s * 0.072,
                0.,
                0.,
                0.,
                0.,
                0.,
                1.,
                0.,
            ]
        }
        "luminanceToAlpha" => {
            [0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.2125, 0.7154, 0.0721, 0., 0.]
        }
        _ => match v {
            Some(v) if v.len() == 20 => v.try_into().ok()?,
            _ => IDENTITY,
        },
    })
}

// ---- Pixels -----------------------------------------------------------------------------------------------------

/// Premultiplied RGBA pixels (0..1) of the filter region, in linearRGB or sRGB.
#[derive(Clone)]
pub(super) struct Pixels {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
    pub linear: bool,
}

/// sRGB's curve undone.
fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// sRGB's curve.
fn to_srgb(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

impl Pixels {
    pub(super) fn transparent(w: usize, h: usize, linear: bool) -> Pixels {
        Pixels { w, h, px: vec![[0.0; 4]; w * h], linear }
    }

    /// Straight sRGB RGBA bytes as premultiplied pixels.
    pub(super) fn from_straight(w: usize, h: usize, rgba: &[u8]) -> Pixels {
        let px = (0..w * h)
            .map(|i| {
                let p = rgba.get(i * 4..i * 4 + 4).unwrap_or(&[0, 0, 0, 0]);
                let a = p[3] as f32 / 255.0;
                [p[0] as f32 / 255.0 * a, p[1] as f32 / 255.0 * a, p[2] as f32 / 255.0 * a, a]
            })
            .collect();
        Pixels { w, h, px, linear: false }
    }

    /// As straight sRGB RGBA bytes.
    pub(super) fn to_straight(&self) -> Vec<u8> {
        let p = self.in_space(false);
        let mut out = Vec::with_capacity(p.px.len() * 4);
        for c in &p.px {
            let a = c[3].clamp(0.0, 1.0);
            let un = |v: f32| if a > 0.0 { (v / a).clamp(0.0, 1.0) } else { 0.0 };
            for v in [un(c[0]), un(c[1]), un(c[2]), a] {
                out.push((v * 255.0).round() as u8);
            }
        }
        out
    }

    /// The same in linearRGB (`linear`) or sRGB.
    pub(super) fn in_space(&self, linear: bool) -> Pixels {
        if self.linear == linear {
            return self.clone();
        }
        let f = if linear { to_linear } else { to_srgb };
        let px = self
            .px
            .iter()
            .map(|c| {
                let a = c[3];
                if a <= 0.0 {
                    return [0.0; 4];
                }
                [f(c[0] / a) * a, f(c[1] / a) * a, f(c[2] / a) * a, a]
            })
            .collect();
        Pixels { w: self.w, h: self.h, px, linear }
    }

    /// Everything outside `area` (pixels: left, top, right, bottom) made transparent.
    pub(super) fn cut_to(&mut self, area: [i64; 4]) {
        let [l, t, r, b] = area;
        for y in 0..self.h {
            for x in 0..self.w {
                let (xi, yi) = (x as i64, y as i64);
                if xi < l || xi >= r || yi < t || yi >= b {
                    self.px[y * self.w + x] = [0.0; 4];
                }
            }
        }
    }

    fn at(&self, x: i64, y: i64) -> [f32; 4] {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return [0.0; 4];
        }
        self.px[y as usize * self.w + x as usize]
    }
}

/// Its alpha alone (SourceAlpha's: black of the same alpha).
pub(super) fn alpha_only(p: &Pixels) -> Pixels {
    Pixels { px: p.px.iter().map(|c| [0.0, 0.0, 0.0, c[3]]).collect(), ..p.clone() }
}

/// A color (straight sRGB, 0..1) over `area`, in the space asked.
pub(super) fn flood(w: usize, h: usize, rgba: [f32; 4], area: [i64; 4], linear: bool) -> Pixels {
    let a = rgba[3];
    let ch = |v: f32| if linear { to_linear(v) } else { v } * a;
    let c = [ch(rgba[0]), ch(rgba[1]), ch(rgba[2]), a];
    let mut p = Pixels { w, h, px: vec![c; w * h], linear };
    p.cut_to(area);
    p
}

/// A Gaussian blur of standard deviations `sx` and `sy` px (Filter Effects' feGaussianBlur: three box blurs where
/// a deviation is 2 or more, a true Gaussian below), within `area`, past its edges as `edge` says.
pub(super) fn blur(p: &Pixels, sx: f32, sy: f32, edge: Edge, area: [i64; 4]) -> Pixels {
    let mut out = p.clone();
    if sx > 0.0 {
        blur_pass(&mut out, sx, edge, area, true);
    }
    if sy > 0.0 {
        blur_pass(&mut out, sy, edge, area, false);
    }
    out
}

fn blur_pass(p: &mut Pixels, sigma: f32, edge: Edge, area: [i64; 4], across: bool) {
    let (l, t, r, b) = (area[0].max(0), area[1].max(0), area[2].min(p.w as i64), area[3].min(p.h as i64));
    if l >= r || t >= b {
        return;
    }
    let (lines, len, start) = if across { (t..b, (r - l) as usize, l) } else { (l..r, (b - t) as usize, t) };
    let mut line = vec![[0.0f32; 4]; len];
    for k in lines {
        for (i, c) in line.iter_mut().enumerate() {
            let at = start + i as i64;
            *c = if across { p.at(at, k) } else { p.at(k, at) };
        }
        let blurred = if sigma >= 2.0 {
            // (d = floor(s * 3 * sqrt(2 * PI) / 4 + 0.5); odd: three boxes of d centered; even: two of d offset
            // half a pixel each way and one of d + 1 centered)
            let d = (sigma * 3.0 * (2.0 * std::f32::consts::PI).sqrt() / 4.0 + 0.5).floor() as i64;
            if d % 2 == 1 {
                let h = d / 2;
                let a = box_blur(&line, h, h, edge);
                let a = box_blur(&a, h, h, edge);
                box_blur(&a, h, h, edge)
            } else {
                let h = d / 2;
                let a = box_blur(&line, h, h - 1, edge);
                let a = box_blur(&a, h - 1, h, edge);
                box_blur(&a, h, h, edge)
            }
        } else {
            gaussian(&line, sigma, edge)
        };
        for (i, c) in blurred.into_iter().enumerate() {
            let at = start + i as i64;
            let (x, y) = if across { (at, k) } else { (k, at) };
            p.px[y as usize * p.w + x as usize] = c;
        }
    }
}

fn sample(line: &[[f32; 4]], i: i64, edge: Edge) -> [f32; 4] {
    let n = line.len() as i64;
    match edge {
        _ if (0..n).contains(&i) => line[i as usize],
        Edge::None => [0.0; 4],
        Edge::Duplicate => line[i.clamp(0, n - 1) as usize],
        Edge::Wrap => line[i.rem_euclid(n) as usize],
    }
}

/// Each pixel the mean of those from `before` before it to `after` after it.
fn box_blur(line: &[[f32; 4]], before: i64, after: i64, edge: Edge) -> Vec<[f32; 4]> {
    let n = line.len() as i64;
    let size = (before + after + 1) as f32;
    let mut sum = [0.0f32; 4];
    for i in -before..=after {
        let s = sample(line, i, edge);
        (0..4).for_each(|c| sum[c] += s[c]);
    }
    let mut out = Vec::with_capacity(line.len());
    for i in 0..n {
        out.push(sum.map(|v| v / size));
        let (add, sub) = (sample(line, i + after + 1, edge), sample(line, i - before, edge));
        (0..4).for_each(|c| sum[c] += add[c] - sub[c]);
    }
    out
}

/// A true Gaussian of `sigma` (its kernel three deviations each way, normalized).
fn gaussian(line: &[[f32; 4]], sigma: f32, edge: Edge) -> Vec<[f32; 4]> {
    let reach = (sigma * 3.0).ceil() as i64;
    let weights: Vec<f32> = (-reach..=reach).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let total: f32 = weights.iter().sum();
    (0..line.len() as i64)
        .map(|i| {
            let mut acc = [0.0f32; 4];
            for (k, w) in weights.iter().enumerate() {
                let s = sample(line, i + k as i64 - reach, edge);
                (0..4).for_each(|c| acc[c] += s[c] * w / total);
            }
            acc
        })
        .collect()
}

/// Moved by `dx`, `dy` px (between pixels: the four around blended).
pub(super) fn offset(p: &Pixels, dx: f32, dy: f32) -> Pixels {
    let mut out = Pixels::transparent(p.w, p.h, p.linear);
    let (fx, fy) = (dx.floor(), dy.floor());
    let (tx, ty) = (dx - fx, dy - fy);
    let (ix, iy) = (fx as i64, fy as i64);
    for y in 0..p.h as i64 {
        for x in 0..p.w as i64 {
            let (sx, sy) = (x - ix, y - iy);
            let s00 = p.at(sx, sy);
            let s10 = p.at(sx - 1, sy);
            let s01 = p.at(sx, sy - 1);
            let s11 = p.at(sx - 1, sy - 1);
            let mut c = [0.0; 4];
            for k in 0..4 {
                c[k] = s00[k] * (1.0 - tx) * (1.0 - ty)
                    + s10[k] * tx * (1.0 - ty)
                    + s01[k] * (1.0 - tx) * ty
                    + s11[k] * tx * ty;
            }
            out.px[y as usize * p.w + x as usize] = c;
        }
    }
    out
}

/// Through a color matrix over unpremultiplied colors, clamped.
pub(super) fn apply_matrix(p: &Pixels, m: &[f32; 20]) -> Pixels {
    let px = p
        .px
        .iter()
        .map(|c| {
            let a = c[3];
            let un = if a > 0.0 { [c[0] / a, c[1] / a, c[2] / a, a] } else { [0.0; 4] };
            let row = |r: usize| {
                (m[r * 5] * un[0] + m[r * 5 + 1] * un[1] + m[r * 5 + 2] * un[2] + m[r * 5 + 3] * un[3] + m[r * 5 + 4])
                    .clamp(0.0, 1.0)
            };
            let na = row(3);
            [row(0) * na, row(1) * na, row(2) * na, na]
        })
        .collect();
    Pixels { px, ..p.clone() }
}

/// Through transfer functions, a channel each, over unpremultiplied colors.
pub(super) fn transfer(p: &Pixels, funcs: &[TransferFn; 4]) -> Pixels {
    let f = |func: &TransferFn, v: f32| -> f32 {
        let out = match func {
            TransferFn::Identity => v,
            TransferFn::Table(t) => {
                let n = t.len() - 1;
                if n == 0 {
                    t[0]
                } else {
                    let k = ((v * n as f32).floor() as usize).min(n - 1);
                    let local = v * n as f32 - k as f32;
                    t[k] + local * (t[k + 1] - t[k])
                }
            }
            TransferFn::Discrete(t) => {
                let n = t.len();
                t[((v * n as f32).floor() as usize).min(n - 1)]
            }
            TransferFn::Linear { slope, intercept } => slope * v + intercept,
            TransferFn::Gamma { amplitude, exponent, offset } => amplitude * v.powf(*exponent) + offset,
        };
        out.clamp(0.0, 1.0)
    };
    let px =
        p.px.iter()
            .map(|c| {
                let a = c[3];
                let un = if a > 0.0 { [c[0] / a, c[1] / a, c[2] / a, a] } else { [0.0; 4] };
                let na = f(&funcs[3], un[3]);
                [f(&funcs[0], un[0]) * na, f(&funcs[1], un[1]) * na, f(&funcs[2], un[2]) * na, na]
            })
            .collect();
    Pixels { px, ..p.clone() }
}

/// `a` (in) composited with `b` (in2) by `op`, premultiplied.
pub(super) fn composite(a: &Pixels, b: &Pixels, op: CompositeOp) -> Pixels {
    let px =
        a.px.iter()
            .zip(&b.px)
            .map(|(s, d)| {
                let (sa, da) = (s[3], d[3]);
                let mix = |fa: f32, fb: f32| [0, 1, 2, 3].map(|k| s[k] * fa + d[k] * fb);
                match op {
                    CompositeOp::Over => mix(1.0, 1.0 - sa),
                    CompositeOp::In => mix(da, 0.0),
                    CompositeOp::Out => mix(1.0 - da, 0.0),
                    CompositeOp::Atop => mix(da, 1.0 - sa),
                    CompositeOp::Xor => mix(1.0 - da, 1.0 - sa),
                    CompositeOp::Lighter => [0, 1, 2, 3].map(|k| (s[k] + d[k]).min(1.0)),
                    CompositeOp::Arithmetic([k1, k2, k3, k4]) => {
                        let na = (k1 * sa * da + k2 * sa + k3 * da + k4).clamp(0.0, 1.0);
                        let ch = |k: usize| (k1 * s[k] * d[k] + k2 * s[k] + k3 * d[k] + k4).clamp(0.0, na);
                        [ch(0), ch(1), ch(2), na]
                    }
                }
            })
            .collect();
    Pixels { px, ..a.clone() }
}

/// `a` (in, the source) blended over `b` (in2, the backdrop) by `op` (Compositing and Blending's formulas).
pub(super) fn blend(a: &Pixels, b: &Pixels, op: BlendOp) -> Pixels {
    let px =
        a.px.iter()
            .zip(&b.px)
            .map(|(s, d)| {
                let (sa, da) = (s[3], d[3]);
                let un = |c: &[f32; 4]| if c[3] > 0.0 { [c[0] / c[3], c[1] / c[3], c[2] / c[3]] } else { [0.0; 3] };
                let (cs, cb) = (un(s), un(d));
                let mixed = blend_colors(op, cb, cs);
                let ra = sa + da - sa * da;
                let ch = |k: usize| (1.0 - da) * s[k] + (1.0 - sa) * d[k] + sa * da * mixed[k];
                [ch(0), ch(1), ch(2), ra]
            })
            .collect();
    Pixels { px, ..a.clone() }
}

/// B(cb, cs): the backdrop's and the source's unpremultiplied colors blended.
fn blend_colors(op: BlendOp, cb: [f32; 3], cs: [f32; 3]) -> [f32; 3] {
    let sep = |f: &dyn Fn(f32, f32) -> f32| [f(cb[0], cs[0]), f(cb[1], cs[1]), f(cb[2], cs[2])];
    let hard = |b: f32, s: f32| {
        if s <= 0.5 {
            b * 2.0 * s
        } else {
            let s2 = 2.0 * s - 1.0;
            b + s2 - b * s2
        }
    };
    match op {
        BlendOp::Normal => cs,
        BlendOp::Multiply => sep(&|b, s| b * s),
        BlendOp::Screen => sep(&|b, s| b + s - b * s),
        BlendOp::Overlay => sep(&|b, s| hard(s, b)),
        BlendOp::Darken => sep(&|b, s| b.min(s)),
        BlendOp::Lighten => sep(&|b, s| b.max(s)),
        BlendOp::ColorDodge => sep(&|b, s| {
            if b == 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (b / (1.0 - s)).min(1.0)
            }
        }),
        BlendOp::ColorBurn => sep(&|b, s| {
            if b >= 1.0 {
                1.0
            } else if s <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / s).min(1.0)
            }
        }),
        BlendOp::HardLight => sep(&hard),
        BlendOp::SoftLight => sep(&|b, s| {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }),
        BlendOp::Difference => sep(&|b, s| (b - s).abs()),
        BlendOp::Exclusion => sep(&|b, s| b + s - 2.0 * b * s),
        BlendOp::Hue => set_lum(set_sat(cs, sat(cb)), lum(cb)),
        BlendOp::Saturation => set_lum(set_sat(cb, sat(cs)), lum(cb)),
        BlendOp::Color => set_lum(cs, lum(cb)),
        BlendOp::Luminosity => set_lum(cb, lum(cs)),
    }
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn clip_color(c: [f32; 3]) -> [f32; 3] {
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    let mut c = c;
    if n < 0.0 {
        c = c.map(|v| l + (v - l) * l / (l - n));
    }
    if x > 1.0 {
        c = c.map(|v| l + (v - l) * (1.0 - l) / (x - l));
    }
    c
}

fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    clip_color(c.map(|v| v + d))
}

fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    if mx <= mn {
        return [0.0; 3];
    }
    c.map(|v| (v - mn) * s / (mx - mn))
}

/// Dilated (each pixel the greatest of those within the radii, channel by channel) or eroded (the least); a
/// radius that isn't positive (both 0: transparent) as Filter Effects says.
pub(super) fn morphology(p: &Pixels, rx: i64, ry: i64, dilate: bool) -> Pixels {
    if rx < 0 || ry < 0 || (rx == 0 && ry == 0) {
        return Pixels::transparent(p.w, p.h, p.linear);
    }
    let pick = |a: f32, b: f32| if dilate { a.max(b) } else { a.min(b) };
    let init = if dilate { 0.0 } else { 1.0 };
    let pass = |src: &Pixels, r: i64, across: bool| {
        let mut out = src.clone();
        for y in 0..src.h as i64 {
            for x in 0..src.w as i64 {
                let mut acc = [init; 4];
                for k in -r..=r {
                    let s = if across { src.at(x + k, y) } else { src.at(x, y + k) };
                    (0..4).for_each(|c| acc[c] = pick(acc[c], s[c]));
                }
                out.px[y as usize * src.w + x as usize] = acc;
            }
        }
        out
    };
    pass(&pass(p, rx, true), ry, false)
}

/// The input's `from` area repeated over all.
pub(super) fn tile(p: &Pixels, from: [i64; 4]) -> Pixels {
    let [l, t, r, b] = from;
    let (tw, th) = (r - l, b - t);
    if tw <= 0 || th <= 0 {
        return Pixels::transparent(p.w, p.h, p.linear);
    }
    let mut out = Pixels::transparent(p.w, p.h, p.linear);
    for y in 0..p.h as i64 {
        for x in 0..p.w as i64 {
            out.px[y as usize * p.w + x as usize] = p.at(l + (x - l).rem_euclid(tw), t + (y - t).rem_euclid(th));
        }
    }
    out
}

/// Perlin turbulence (SVG 1.1's feTurbulence reference code), each pixel's middle taken back to user space by
/// `to_user`; the channels straight, made premultiplied, in the primitive's space as given.
#[allow(clippy::too_many_arguments)]
pub(super) fn turbulence(
    w: usize,
    h: usize,
    linear: bool,
    to_user: &dyn Fn(f32, f32) -> (f32, f32),
    tile: Rect,
    (fx, fy): (f32, f32),
    octaves: i32,
    seed: f32,
    fractal: bool,
    stitch: bool,
) -> Pixels {
    let t = Turbulence::new(seed);
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (ux, uy) = to_user(x as f32 + 0.5, y as f32 + 0.5);
            let mut c = [0.0f32; 4];
            for (ch, v) in c.iter_mut().enumerate() {
                let n = t.turbulence(ch, [ux, uy], fx, fy, octaves, fractal, stitch, tile);
                *v = if fractal { (n + 1.0) / 2.0 } else { n }.clamp(0.0, 1.0);
            }
            px.push([c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]);
        }
    }
    Pixels { w, h, px, linear }
}

const BSIZE: usize = 0x100;
const BM: i32 = 0xff;
const PERLIN_N: f32 = 4096.0;

struct Turbulence {
    lattice: Vec<usize>,
    gradient: Vec<Vec<[f32; 2]>>,
}

impl Turbulence {
    fn new(seed: f32) -> Turbulence {
        // (the reference code's random numbers)
        let mut s = seed.round() as i64;
        if s <= 0 {
            s = -(s % (2147483647 - 1)) + 1;
        }
        if s > 2147483647 - 1 {
            s = 2147483647 - 1;
        }
        let mut random = || {
            s = 16807 * (s % 127773) - 2836 * (s / 127773);
            if s <= 0 {
                s += 2147483647;
            }
            s
        };
        let mut lattice = vec![0usize; BSIZE + BSIZE + 2];
        let mut gradient = vec![vec![[0.0f32; 2]; BSIZE + BSIZE + 2]; 4];
        for g in gradient.iter_mut() {
            for item in g.iter_mut().take(BSIZE) {
                let a = ((random() % (BSIZE as i64 + BSIZE as i64)) - BSIZE as i64) as f32 / BSIZE as f32;
                let b = ((random() % (BSIZE as i64 + BSIZE as i64)) - BSIZE as i64) as f32 / BSIZE as f32;
                let len = (a * a + b * b).sqrt();
                *item = if len > 0.0 { [a / len, b / len] } else { [0.0, 0.0] };
            }
        }
        for (i, l) in lattice.iter_mut().enumerate().take(BSIZE) {
            *l = i;
        }
        for i in (1..BSIZE).rev() {
            let j = (random() % BSIZE as i64) as usize;
            lattice.swap(i, j);
        }
        for i in 0..BSIZE + 2 {
            lattice[BSIZE + i] = lattice[i];
            for g in gradient.iter_mut() {
                g[BSIZE + i] = g[i];
            }
        }
        Turbulence { lattice, gradient }
    }

    fn noise2(&self, ch: usize, v: [f32; 2], wrap: Option<(i32, i32, i32, i32)>) -> f32 {
        let s_curve = |t: f32| t * t * (3.0 - 2.0 * t);
        let lerp = |t: f32, a: f32, b: f32| a + t * (b - a);
        let t = v[0] + PERLIN_N;
        let (mut bx0, rx0) = (t as i32, t - (t as i32) as f32);
        let mut bx1 = bx0 + 1;
        let rx1 = rx0 - 1.0;
        let t = v[1] + PERLIN_N;
        let (mut by0, ry0) = (t as i32, t - (t as i32) as f32);
        let mut by1 = by0 + 1;
        let ry1 = ry0 - 1.0;
        if let Some((wrap_x, wrap_y, width, height)) = wrap {
            if bx0 >= wrap_x {
                bx0 -= width;
            }
            if bx1 >= wrap_x {
                bx1 -= width;
            }
            if by0 >= wrap_y {
                by0 -= height;
            }
            if by1 >= wrap_y {
                by1 -= height;
            }
        }
        let (bx0, bx1, by0, by1) = ((bx0 & BM) as usize, (bx1 & BM) as usize, (by0 & BM) as usize, (by1 & BM) as usize);
        let i = self.lattice[bx0];
        let j = self.lattice[bx1];
        let b00 = self.lattice[i + by0];
        let b10 = self.lattice[j + by0];
        let b01 = self.lattice[i + by1];
        let b11 = self.lattice[j + by1];
        let sx = s_curve(rx0);
        let sy = s_curve(ry0);
        let g = &self.gradient[ch];
        let dot = |q: [f32; 2], x: f32, y: f32| q[0] * x + q[1] * y;
        let a = lerp(sx, dot(g[b00], rx0, ry0), dot(g[b10], rx1, ry0));
        let b = lerp(sx, dot(g[b01], rx0, ry1), dot(g[b11], rx1, ry1));
        lerp(sy, a, b)
    }

    #[allow(clippy::too_many_arguments)]
    fn turbulence(
        &self,
        ch: usize,
        point: [f32; 2],
        mut fx: f32,
        mut fy: f32,
        octaves: i32,
        fractal: bool,
        stitch: bool,
        tile: Rect,
    ) -> f32 {
        let mut wrap = None;
        if stitch {
            let (tw, th) = (tile.right - tile.left, tile.bottom - tile.top);
            if fx != 0.0 {
                let lo = (tw * fx).floor() / tw;
                let hi = (tw * fx).ceil() / tw;
                fx = if fx / lo < hi / fx { lo } else { hi };
            }
            if fy != 0.0 {
                let lo = (th * fy).floor() / th;
                let hi = (th * fy).ceil() / th;
                fy = if fy / lo < hi / fy { lo } else { hi };
            }
            let width = (tw * fx + 0.5) as i32;
            let height = (th * fy + 0.5) as i32;
            let wrap_x = (tile.left * fx + PERLIN_N + width as f32) as i32;
            let wrap_y = (tile.top * fy + PERLIN_N + height as f32) as i32;
            wrap = Some((wrap_x, wrap_y, width, height));
        }
        let mut sum = 0.0;
        let mut v = [point[0] * fx, point[1] * fy];
        let mut ratio = 1.0;
        for _ in 0..octaves.max(0) {
            let n = self.noise2(ch, v, wrap);
            sum += if fractal { n / ratio } else { n.abs() / ratio };
            v = [v[0] * 2.0, v[1] * 2.0];
            ratio *= 2.0;
            if let Some((wx, wy, w, h)) = wrap.as_mut() {
                *w *= 2;
                *wx = 2 * *wx - PERLIN_N as i32;
                *h *= 2;
                *wy = 2 * *wy - PERLIN_N as i32;
            }
        }
        sum
    }
}
