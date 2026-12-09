//! Effects that move a frame's pixels (Media3's `MatrixTransformation`s): [`ScaleAndRotateTransformation`],
//! [`Presentation`], [`Crop`], and a [`MatrixTransformation`] of an app's own. Each says the size of the frame it
//! gives for the size it is given (`configure`) and where each pixel goes ([`Affine`], in pixels, y down); a chain of
//! them is worked out into a [`FramePlan`] that draws the input once, through each step's transform and inside each
//! step's frame (what one cut off stays off after a later one turns the frame).

/// A 2D affine transform of points: `x' = a·x + c·y + e`, `y' = b·x + d·y + f` (Android's and Compose's order of
/// the six values: `[a, b, c, d, e, f]`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Affine(pub [f32; 6]);

impl Default for Affine {
    fn default() -> Affine {
        Affine::IDENTITY
    }
}

impl Affine {
    pub const IDENTITY: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn translate(x: f32, y: f32) -> Affine {
        Affine([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub fn scale(x: f32, y: f32) -> Affine {
        Affine([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    /// A turn by `degrees` counter-clockwise as seen (y down: the y axis points down the screen).
    pub fn rotate(degrees: f32) -> Affine {
        let r = (degrees as f64).to_radians();
        let (s, c) = (r.sin() as f32, r.cos() as f32);
        // (counter-clockwise on a y-down screen: (1, 0) goes to (cos, -sin))
        Affine([c, -s, s, c, 0.0, 0.0])
    }

    /// `self`, then `next`.
    pub fn then(self, next: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [na, nb, nc, nd, ne, nf] = next.0;
        Affine([
            na * a + nc * b,
            nb * a + nd * b,
            na * c + nc * d,
            nb * c + nd * d,
            na * e + nc * f + ne,
            nb * e + nd * f + nf,
        ])
    }

    pub fn map(self, (x, y): (f32, f32)) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    /// Its inverse (the identity for a transform that has none).
    pub fn invert(self) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        if det.abs() < 1e-12 {
            return Affine::IDENTITY;
        }
        let k = 1.0 / det;
        let (ia, ib, ic, id) = (d * k, -b * k, -c * k, a * k);
        Affine([ia, ib, ic, id, -(ia * e + ic * f), -(ib * e + id * f)])
    }

    /// As Compose's 4×4 [`Matrix`](kompoz_graphics::Matrix) (a point a row times it).
    pub fn to_matrix(self) -> kompoz_graphics::Matrix {
        let [a, b, c, d, e, f] = self.0;
        let mut m = kompoz_graphics::Matrix::IDENTITY;
        m.values[0] = a;
        m.values[1] = b;
        m.values[4] = c;
        m.values[5] = d;
        m.values[12] = e;
        m.values[13] = f;
        m
    }

    /// The bounds of a `w` × `h` rectangle from 0, 0 mapped: left, top, right, bottom.
    pub fn bounds(self, w: f32, h: f32) -> (f32, f32, f32, f32) {
        let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|p| self.map(p));
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in corners {
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
        b
    }
}

/// The transform from a `w` × `h` frame's pixels (y down) to its normalized device coordinates (−1..1, y up), what
/// Media3's matrices act on.
pub fn pixels_to_ndc(w: f32, h: f32) -> Affine {
    Affine([2.0 / w, 0.0, 0.0, -2.0 / h, -1.0, 1.0])
}

/// One step of a frame's geometry: the size it gives (px) and where it puts the pixels of the frame it is given.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GeometryStep {
    pub size: (f32, f32),
    pub transform: Affine,
}

/// Rounds a size as Media3 does (to the nearest pixel, at least one).
fn rounded((w, h): (f32, f32)) -> (f32, f32) {
    (w.round().max(1.0), h.round().max(1.0))
}

/// Media3's `ScaleAndRotateTransformation`: the frame scaled (`scale_x`, `scale_y`) then turned `rotation_degrees`
/// counter-clockwise about its centre; the frame it gives is as big as what that covers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScaleAndRotateTransformation {
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_degrees: f32,
}

/// Media3's `ScaleAndRotateTransformation.Builder`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScaleAndRotateTransformationBuilder(ScaleAndRotateTransformation);

impl ScaleAndRotateTransformation {
    /// Kotlin: `ScaleAndRotateTransformation.Builder()`
    #[allow(non_snake_case)]
    pub fn Builder() -> ScaleAndRotateTransformationBuilder {
        ScaleAndRotateTransformationBuilder(ScaleAndRotateTransformation {
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_degrees: 0.0,
        })
    }

    pub fn configure(&self, w: f32, h: f32) -> GeometryStep {
        let to_centre = Affine::translate(-w / 2.0, -h / 2.0);
        let turned =
            to_centre.then(Affine::scale(self.scale_x, self.scale_y)).then(Affine::rotate(self.rotation_degrees));
        let (l, t, r, b) = turned.bounds(w, h);
        let size = rounded((r - l, b - t));
        GeometryStep { size, transform: turned.then(Affine::translate(size.0 / 2.0, size.1 / 2.0)) }
    }
}

impl ScaleAndRotateTransformationBuilder {
    /// Kotlin: `setScale(scaleX: Float, scaleY: Float)`
    pub fn set_scale(mut self, scale_x: f32, scale_y: f32) -> Self {
        self.0.scale_x = scale_x;
        self.0.scale_y = scale_y;
        self
    }
    /// Kotlin: `setRotationDegrees(rotationDegrees: Float)`
    pub fn set_rotation_degrees(mut self, rotation_degrees: f32) -> Self {
        self.0.rotation_degrees = rotation_degrees;
        self
    }
    pub fn build(self) -> ScaleAndRotateTransformation {
        self.0
    }
}

/// How [`Presentation`] fits the frame into the size it asks for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PresentationLayout {
    /// All of the frame shown, black bars where it doesn't fill (Media3's `LAYOUT_SCALE_TO_FIT`).
    #[default]
    ScaleToFit,
    /// Filling the size, what goes past it cut (`LAYOUT_SCALE_TO_FIT_WITH_CROP`).
    ScaleToFitWithCrop,
    /// Stretched to the size (`LAYOUT_STRETCH_TO_FIT`).
    StretchToFit,
}

/// Media3's `Presentation`: the frame given a size (a height, a width and height, an aspect ratio, a short side),
/// fitted as its layout says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Presentation {
    /// None: the frame's own (kept in proportion with the other side where one is given).
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub aspect_ratio: Option<f32>,
    pub short_side: Option<i32>,
    pub layout: PresentationLayout,
}

impl Presentation {
    /// Media3's `Presentation.LAYOUT_SCALE_TO_FIT`.
    pub const LAYOUT_SCALE_TO_FIT: PresentationLayout = PresentationLayout::ScaleToFit;
    /// Media3's `Presentation.LAYOUT_SCALE_TO_FIT_WITH_CROP`.
    pub const LAYOUT_SCALE_TO_FIT_WITH_CROP: PresentationLayout = PresentationLayout::ScaleToFitWithCrop;
    /// Media3's `Presentation.LAYOUT_STRETCH_TO_FIT`.
    pub const LAYOUT_STRETCH_TO_FIT: PresentationLayout = PresentationLayout::StretchToFit;

    const NONE: Presentation = Presentation {
        width: None,
        height: None,
        aspect_ratio: None,
        short_side: None,
        layout: PresentationLayout::ScaleToFit,
    };

    /// The frame `height` px high, its width in proportion.
    ///
    /// Kotlin: `Presentation.createForHeight(height: Int)`
    pub fn create_for_height(height: i32) -> Presentation {
        Presentation { height: Some(height.max(1)), ..Presentation::NONE }
    }

    /// The frame `width` × `height` px, fitted by `layout`.
    ///
    /// Kotlin: `Presentation.createForWidthAndHeight(width: Int, height: Int, layout: Int)`
    pub fn create_for_width_and_height(width: i32, height: i32, layout: PresentationLayout) -> Presentation {
        Presentation {
            width: Some(width.max(1)),
            height: Some(height.max(1)),
            aspect_ratio: Some(width.max(1) as f32 / height.max(1) as f32),
            layout,
            ..Presentation::NONE
        }
    }

    /// The frame made `aspect_ratio` (width / height) wide, fitted by `layout`, as big as it was otherwise.
    ///
    /// Kotlin: `Presentation.createForAspectRatio(aspectRatio: Float, layout: Int)`
    pub fn create_for_aspect_ratio(aspect_ratio: f32, layout: PresentationLayout) -> Presentation {
        Presentation { aspect_ratio: Some(aspect_ratio.max(1e-3)), layout, ..Presentation::NONE }
    }

    /// The frame's shorter side `short_side` px, the other in proportion.
    ///
    /// Kotlin: `Presentation.createForShortSide(shortSide: Int)`
    pub fn create_for_short_side(short_side: i32) -> Presentation {
        Presentation { short_side: Some(short_side.max(1)), ..Presentation::NONE }
    }

    pub fn configure(&self, w: f32, h: f32) -> GeometryStep {
        let (w, h) = (w.max(1.0), h.max(1.0));
        // The frame made the aspect ratio asked for (Media3's applyAspectRatio): a side grown, or cut.
        let (mut ow, mut oh) = (w, h);
        if let Some(ar) = self.aspect_ratio {
            let input = w / h;
            let grow = match self.layout {
                PresentationLayout::ScaleToFit | PresentationLayout::StretchToFit => true,
                PresentationLayout::ScaleToFitWithCrop => false,
            };
            match (grow, ar > input) {
                (true, true) | (false, false) => ow = h * ar,
                (true, false) | (false, true) => oh = w / ar,
            }
        }
        // Then sized.
        let ratio = ow / oh;
        match (self.width, self.height, self.short_side) {
            (Some(tw), Some(th), _) => (ow, oh) = (tw as f32, th as f32),
            (None, Some(th), _) => (ow, oh) = ((th as f32 * ratio).round(), th as f32),
            (Some(tw), None, _) => (ow, oh) = (tw as f32, (tw as f32 / ratio).round()),
            (None, None, Some(s)) => {
                (ow, oh) = if ow <= oh {
                    (s as f32, (s as f32 / ratio).round())
                } else {
                    ((s as f32 * ratio).round(), s as f32)
                };
            }
            _ => {}
        }
        let size = rounded((ow, oh));
        let (sx, sy) = (size.0 / w, size.1 / h);
        let (sx, sy) = match self.layout {
            PresentationLayout::StretchToFit => (sx, sy),
            PresentationLayout::ScaleToFit => (sx.min(sy), sx.min(sy)),
            PresentationLayout::ScaleToFitWithCrop => (sx.max(sy), sx.max(sy)),
        };
        let transform = Affine::translate(-w / 2.0, -h / 2.0)
            .then(Affine::scale(sx, sy))
            .then(Affine::translate(size.0 / 2.0, size.1 / 2.0));
        GeometryStep { size, transform }
    }
}

/// Media3's `Crop`: the part of the frame between `left` and `right`, `bottom` and `top` in normalized device
/// coordinates (−1..1, y up), as big as it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Crop {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
}

impl Crop {
    /// Kotlin: `Crop(left: Float, right: Float, bottom: Float, top: Float)`
    pub fn new(left: f32, right: f32, bottom: f32, top: f32) -> Crop {
        Crop { left, right, bottom, top }
    }

    pub fn configure(&self, w: f32, h: f32) -> GeometryStep {
        let clamp = |v: f32| v.clamp(-1.0, 1.0);
        let (l, r) = (clamp(self.left.min(self.right)), clamp(self.left.max(self.right)));
        let (b, t) = (clamp(self.bottom.min(self.top)), clamp(self.bottom.max(self.top)));
        let x0 = (l + 1.0) / 2.0 * w;
        let y0 = (1.0 - t) / 2.0 * h;
        let size = rounded(((r - l) / 2.0 * w, (t - b) / 2.0 * h));
        let (sx, sy) = (size.0 / ((r - l) / 2.0 * w).max(1e-6), size.1 / ((t - b) / 2.0 * h).max(1e-6));
        GeometryStep { size, transform: Affine::translate(-x0, -y0).then(Affine::scale(sx, sy)) }
    }
}

/// A transformation of an app's own (Media3's `MatrixTransformation`): the size of the frame it gives for the
/// size it is given (none: the same), and the matrix at each presentation time (µs) from the input's normalized
/// device coordinates (−1..1, y up) to the output's.
#[derive(Clone)]
pub struct MatrixTransformation {
    pub configure: Option<std::sync::Arc<dyn Fn(i32, i32) -> (i32, i32) + Send + Sync>>,
    pub matrix: std::sync::Arc<dyn Fn(i64) -> Affine + Send + Sync>,
}

impl std::fmt::Debug for MatrixTransformation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MatrixTransformation")
    }
}

impl MatrixTransformation {
    /// The frame's size kept, `matrix` at each time.
    pub fn new(matrix: impl Fn(i64) -> Affine + Send + Sync + 'static) -> MatrixTransformation {
        MatrixTransformation { configure: None, matrix: std::sync::Arc::new(matrix) }
    }

    /// The frame `configure` says (from the size it is given), `matrix` at each time.
    pub fn with_size(
        configure: impl Fn(i32, i32) -> (i32, i32) + Send + Sync + 'static,
        matrix: impl Fn(i64) -> Affine + Send + Sync + 'static,
    ) -> MatrixTransformation {
        MatrixTransformation { configure: Some(std::sync::Arc::new(configure)), matrix: std::sync::Arc::new(matrix) }
    }

    pub fn configure(&self, w: f32, h: f32, presentation_time_us: i64) -> GeometryStep {
        let size = match &self.configure {
            Some(c) => {
                let (ow, oh) = c(w.round() as i32, h.round() as i32);
                (ow.max(1) as f32, oh.max(1) as f32)
            }
            None => (w, h),
        };
        let ndc = (self.matrix)(presentation_time_us);
        let transform = pixels_to_ndc(w, h).then(ndc).then(pixels_to_ndc(size.0, size.1).invert());
        GeometryStep { size, transform }
    }
}

/// A frame's geometry through a chain of effects: the input's size, each step, and the output's size.
#[derive(Clone, PartialEq, Debug)]
pub struct FramePlan {
    pub input: (f32, f32),
    pub steps: Vec<GeometryStep>,
}

impl FramePlan {
    /// No step: the frame as it is.
    pub fn identity(w: f32, h: f32) -> FramePlan {
        FramePlan { input: (w, h), steps: Vec::new() }
    }

    /// The output's size (px).
    pub fn output_size(&self) -> (f32, f32) {
        self.steps.last().map_or(self.input, |s| s.size)
    }

    /// The whole transform from the input's pixels to the output's.
    pub fn transform(&self) -> Affine {
        self.steps.iter().fold(Affine::IDENTITY, |t, s| t.then(s.transform))
    }

    /// Whether every step only scales and moves (no turn, no cut past a later frame): the input drawn once into
    /// the output's frame, no clip but the output's.
    pub fn is_axis_aligned(&self) -> bool {
        self.steps.iter().all(|s| s.transform.0[1].abs() < 1e-6 && s.transform.0[2].abs() < 1e-6)
    }
}
