//! qrose's `QrCodePainter` and `rememberQrCodePainter`: a QR code of a text drawn as its options say, into whatever
//! size it is given (square: the smaller side), its intrinsic size ten px a pixel. It draws through a picture it keeps
//! for the size it was last drawn at (qrose's CachedPainter): the code's paths are made once a size, and a logo's
//! accurate padding clears only the code.

use crate::QrCode;
use crate::encode::QrEncodeError;
use crate::options::*;
use kompoz_graphics::{
    BlendMode, Brush, Color, ColorFilter, Fill, FilterQuality, ImageBitmap, ImageBitmapConfig, IntOffset, IntSize,
    MAX_IMAGE_DIMENSION, Offset, Path, PathFillType, PathOperation, Shape, Size,
};
use kompoz_runtime::{kompozable, named, remember_keyed};
use kompoz_ui::draw::{AppliedPaint, Canvas, DrawScope, Painter};
use kompoz_ui::graphics_context::ClipOp;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// A QR code of `data` drawn as `options` say (qrose's `QrCodePainter`): equal to another of the same text and
/// options. Text too long for a code draws nothing ([`error`](Self::error) says so; qrose throws).
#[derive(Clone)]
pub struct QrCodePainter {
    inner: Rc<Inner>,
    paint: AppliedPaint,
}

struct Inner {
    data: String,
    options: QrOptions,
    /// The code's cells in its shape, the quiet zone around (none: it didn't fit).
    matrix: Option<QrCodeMatrix>,
    /// The code's own side, and where it starts in `matrix`.
    code_size: usize,
    code_at: usize,
    error: Option<QrEncodeError>,
    /// The picture last drawn, and its size.
    kept: RefCell<Option<(i32, i32, ImageBitmap)>>,
}

/// qrose's `QrCodePainter(data, options)`.
///
/// Kotlin: `QrCodePainter(data: String, options: QrOptions = QrOptions())`
#[named(type)]
pub fn QrCodePainter(data: String, #[default(QrOptions::default())] options: QrOptions) -> QrCodePainter {
    QrCodePainter::new(data, options)
}

impl QrCodePainter {
    fn new(data: String, options: QrOptions) -> QrCodePainter {
        let level = options.error_correction_level.fit(&options);
        let (matrix, code_size, code_at, error) = match QrCode::encode_text(&data, level.error_correction()) {
            Ok(code) => {
                let m = QrCodeMatrix::of_code(&code);
                let shaped = options.shapes.code.transform(&m);
                let quiet = options.quiet_zone.max(0) as usize;
                let at = (shaped.size().saturating_sub(m.size())) / 2 + quiet;
                let padded = if quiet > 0 { shaped.padded(quiet, PixelType::LightPixel) } else { shaped };
                (Some(padded), m.size(), at, None)
            }
            Err(e) => (None, 0, 0, Some(e)),
        };
        QrCodePainter {
            inner: Rc::new(Inner { data, options, matrix, code_size, code_at, error, kept: RefCell::new(None) }),
            paint: AppliedPaint::default(),
        }
    }

    /// Its text (qrose's `data`).
    pub fn data(&self) -> &str {
        &self.inner.data
    }

    /// Its options (qrose's `options`).
    pub fn options(&self) -> &QrOptions {
        &self.inner.options
    }

    /// Why nothing is drawn: the text doesn't fit a code at the level asked for.
    pub fn error(&self) -> Option<&QrEncodeError> {
        self.inner.error.as_ref()
    }

    /// The cells drawn (the code in its shape and quiet zone).
    pub fn matrix(&self) -> Option<&QrCodeMatrix> {
        self.inner.matrix.as_ref()
    }
}

impl fmt::Debug for QrCodePainter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "QrCodePainter(data = {})", self.inner.data)
    }
}

impl PartialEq for QrCodePainter {
    fn eq(&self, o: &QrCodePainter) -> bool {
        Rc::ptr_eq(&self.inner, &o.inner) || self.inner.data == o.inner.data && self.inner.options == o.inner.options
    }
}

impl Painter for QrCodePainter {
    fn intrinsic_size(&self) -> Size {
        match &self.inner.matrix {
            Some(m) => Size::new(m.size() as f32 * 10.0, m.size() as f32 * 10.0),
            None => Size::Unspecified,
        }
    }

    fn on_draw(&self, scope: &mut DrawScope<'_>) {
        let size = scope.size();
        if self.inner.matrix.is_none() || !(size.width > 0.0 && size.height > 0.0) {
            return;
        }
        // (past the largest picture: drawn smaller and scaled up)
        let fit = (MAX_IMAGE_DIMENSION as f32 / size.width.max(size.height)).min(1.0);
        let (w, h) = ((size.width * fit).ceil() as i32, (size.height * fit).ceil() as i32);
        if !ImageBitmap::size_ok(w, h) {
            return;
        }
        let kept = self.inner.kept.borrow().as_ref().filter(|k| k.0 == w && k.1 == h).map(|k| k.2.clone());
        let image = match kept {
            Some(image) => image,
            None => {
                let image = ImageBitmap::new(
                    w,
                    h,
                    ImageBitmapConfig::Argb8888,
                    true,
                    &kompoz_graphics::colorspace::ColorSpaces::Srgb,
                );
                {
                    let mut canvas = Canvas::from_image(&image);
                    let density = scope.density();
                    let direction = scope.layout_direction();
                    let mut s = DrawScope::over_canvas(&mut canvas, Size::new(w as f32, h as f32), direction, density);
                    self.render(&mut s, fit);
                }
                *self.inner.kept.borrow_mut() = Some((w, h, image.clone()));
                image
            }
        };
        let dst = IntSize::new(size.width.ceil() as i32, size.height.ceil() as i32);
        scope.draw_image_rect_with(
            &image,
            IntOffset::Zero,
            IntSize::new(w, h),
            IntOffset::Zero,
            dst,
            self.paint.alpha(),
            Fill,
            self.paint.color_filter(),
            BlendMode::SrcOver,
            FilterQuality::Low,
        );
    }

    fn apply_alpha(&self, alpha: f32) -> bool {
        self.paint.apply_alpha(alpha)
    }

    fn apply_color_filter(&self, color_filter: Option<ColorFilter>) -> bool {
        self.paint.apply_color_filter(color_filter)
    }

    fn painter_eq(&self, other: &dyn Painter) -> bool {
        other.as_any().downcast_ref::<QrCodePainter>().is_some_and(|o| o == self)
    }
}

const BALL: f32 = 3.0;
const FRAME: f32 = 7.0;

/// Where the eyes are, by their parts' starts, in the order qrose numbers them (top left, bottom left, top right,
/// bottom right).
struct Eyes {
    at: usize,
    n: usize,
    four: bool,
}

impl Eyes {
    fn rel(&self, x: usize, y: usize) -> (isize, isize) {
        (x as isize - self.at as isize, y as isize - self.at as isize)
    }

    fn starts(&self, k: usize) -> Vec<(isize, isize)> {
        let far = self.n as isize - k as isize - if k == 0 { 7 } else { 3 };
        let near = k as isize;
        let mut v = vec![(near, near), (near, far), (far, near)];
        if self.four {
            v.push((far, far));
        }
        v
    }

    fn is_frame_start(&self, x: usize, y: usize) -> bool {
        self.starts(0).contains(&self.rel(x, y))
    }

    fn is_ball_start(&self, x: usize, y: usize) -> bool {
        self.starts(2).contains(&self.rel(x, y))
    }

    fn inside(&self, x: usize, y: usize) -> bool {
        let (x, y) = self.rel(x, y);
        let n = self.n as isize;
        let near = |v: isize| (-1..=7).contains(&v);
        let far = |v: isize| (n - 8..=n).contains(&v);
        near(x) && near(y) || near(x) && far(y) || far(x) && near(y) || self.four && far(x) && far(y)
    }
}

/// An eye part's path, turned to its corner (`number`: 0 top left, 1 bottom left, 2 top right, 3 bottom right).
fn eye_path(shape: &ShapeKind, side: f32, number: usize, four: bool, symmetric: bool) -> Path {
    let mut p = shape.path(side, Neighbors::for_eye(number, four));
    p.fill_type = PathFillType::EvenOdd;
    if !symmetric {
        return p;
    }
    let angle = match number {
        0 => 0.0,
        1 => -90.0,
        2 => 90.0,
        _ => 180.0,
    };
    rotated(p, angle, Offset::new(side / 2.0, side / 2.0))
}

fn draw(s: &mut DrawScope<'_>, path: &Path, brush: Brush) {
    s.draw_path_with(path, brush, 1.0, Fill, None, BlendMode::SrcOver);
}

impl QrCodePainter {
    /// The code into `s`, `fit` of the size it was asked for.
    fn render(&self, s: &mut DrawScope<'_>, fit: f32) {
        let o = &self.inner.options;
        let Some(matrix) = &self.inner.matrix else { return };
        o.colors.dark.restart();
        o.colors.light.restart();
        o.colors.ball.restart();
        o.colors.frame.restart();
        s.scale_with(fit, fit, Offset::Zero, |s| {
            let size = Size::new(s.size().width / fit, s.size().height / fit);
            self.background(s, size);
            let center = Offset::new(size.width / 2.0, size.height / 2.0);
            s.scale_with(o.scale, o.scale, center, |s| self.code(s, size, matrix));
        });
    }

    fn background(&self, s: &mut DrawScope<'_>, size: Size) {
        let b = &self.inner.options.background;
        if b.painter.is_none() && b.fill.is_none() {
            return;
        }
        let draw_all = |s: &mut DrawScope<'_>| {
            if let Some(fill) = &b.fill {
                s.draw_rect_with(fill.clone(), Offset::Zero, size, 1.0, Fill, None, BlendMode::SrcOver);
            }
            if let Some(p) = &b.painter {
                p.draw(s, size, 1.0, None);
            }
        };
        let outline = b.shape.create_outline(size, s.layout_direction(), &s.density());
        let mut path = Path::new();
        path.add_outline(&outline);
        s.clip_path_with(&path, ClipOp::Intersect, draw_all);
    }

    fn code(&self, s: &mut DrawScope<'_>, size: Size, matrix: &QrCodeMatrix) {
        let o = &self.inner.options;
        let n = matrix.size();
        let px = size.width.min(size.height) / n as f32;
        let mut m = matrix.clone();
        let eyes = Eyes { at: self.inner.code_at, n: self.inner.code_size, four: o.four_eyed };
        let colors = &o.colors;
        let sep_dark = colors.dark.mode() == QrBrushMode::Separate;
        let sep_light = colors.light.mode() == QrBrushMode::Separate;
        let sep_frames = colors.frame.is_specified() || sep_dark;
        let sep_balls = colors.ball.is_specified() || sep_dark;
        let shapes = &o.shapes;
        let (dark_shape, light_shape) = (&shapes.dark_pixel.kind, &shapes.light_pixel.kind);
        let symmetric = shapes.central_symmetry;

        // The logo's natural padding: the pixels its shape touches are the logo's.
        let (logo, padded) = self.logo_sizes(size);
        if o.logo.painter.is_some() && o.logo.padding.is_natural() && padded.max_dimension().is_finite() {
            let mut logo_path = o.logo.shape.path(padded.max_dimension(), Neighbors::Empty);
            logo_path.translate(Offset::new((size.width - padded.width) / 2.0, (size.height - padded.height) / 2.0));
            let pixels = (n as f32 * o.logo.size.clamp(0.0, 1.0) * (1.0 + o.logo.padding.size().clamp(0.0, 1.0)))
                .round() as usize
                + 1;
            let aspect =
                Some(logo.width / logo.height).filter(|a| a.is_finite() && a.abs() > f32::MIN_POSITIVE).unwrap_or(1.0);
            let (lx, ly) = if aspect > 1.0 {
                ((pixels as f32 * aspect).round() as usize, pixels)
            } else {
                (pixels, (pixels as f32 / aspect).round() as usize)
            };
            for x in n.saturating_sub(lx) / 2..((n + lx) / 2).min(n) {
                for y in n.saturating_sub(ly) / 2..((n + ly) / 2).min(n) {
                    let kind = m.get(x, y);
                    let shape = match kind {
                        PixelType::DarkPixel => dark_shape,
                        PixelType::LightPixel => light_shape,
                        _ => continue,
                    };
                    let mut pixel = shape.path(px, m.neighbors(x, y));
                    pixel.translate(Offset::new(x as f32 * px, y as f32 * px));
                    if !Path::combine(PathOperation::Intersect, &logo_path, &pixel).is_empty() {
                        m.set(x, y, PixelType::Logo);
                    }
                }
            }
        }

        // The pixels and eyes joined in two paths.
        let mut dark = Path::new();
        dark.fill_type = PathFillType::EvenOdd;
        let mut light = Path::new();
        light.fill_type = PathFillType::EvenOdd;
        let (mut frame_number, mut ball_number) = (0, 0);
        let eyes_count = if o.four_eyed { 4 } else { 3 };
        for x in 0..n {
            for y in 0..n {
                let at = Offset::new(x as f32 * px, y as f32 * px);
                if !sep_frames && eyes.is_frame_start(x, y) {
                    let p = eye_path(&shapes.frame.kind, px * FRAME, frame_number, o.four_eyed, symmetric);
                    frame_number = (frame_number + 1) % eyes_count;
                    dark.add_path(&p, at);
                } else if !sep_balls && eyes.is_ball_start(x, y) {
                    let p = eye_path(&shapes.ball.kind, px * BALL, ball_number, o.four_eyed, symmetric);
                    ball_number = (ball_number + 1) % eyes_count;
                    dark.add_path(&p, at);
                } else if eyes.inside(x, y) {
                } else if !sep_dark && m.get(x, y) == PixelType::DarkPixel {
                    dark.add_path(&dark_shape.path(px, m.neighbors(x, y)), at);
                } else if !sep_light && m.get(x, y) == PixelType::LightPixel {
                    light.add_path(&light_shape.path(px, m.neighbors(x, y)), at);
                }
            }
        }
        let whole = px * n as f32;

        // Pixels each of their own brush.
        if sep_dark || sep_light {
            for x in 0..n {
                for y in 0..n {
                    if eyes.inside(x, y) {
                        continue;
                    }
                    let kind = m.get(x, y);
                    let (shape, brush) = match kind {
                        PixelType::DarkPixel if sep_dark => (dark_shape, &colors.dark),
                        PixelType::LightPixel if sep_light => (light_shape, &colors.light),
                        _ => continue,
                    };
                    let nb = m.neighbors(x, y);
                    let path = shape.path(px, nb);
                    let b = brush.brush_of(px, nb);
                    s.translate_with(x as f32 * px, y as f32 * px, |s| draw(s, &path, b));
                }
            }
        }
        if !sep_light && colors.light.is_specified() {
            draw(s, &light, colors.light.brush_of(whole, Neighbors::Empty));
        }
        if !sep_dark && colors.dark.is_specified() {
            draw(s, &dark, colors.dark.brush_of(whole, Neighbors::Empty));
        }

        // The eyes' parts of their own brushes (the dark pixels' where theirs is none).
        let parts = [
            (sep_frames, &shapes.frame.kind, &colors.frame, FRAME, 0usize),
            (sep_balls, &shapes.ball.kind, &colors.ball, BALL, 2),
        ];
        for (separate, shape, brush, side, k) in parts {
            if !separate {
                continue;
            }
            let brush = if brush.is_specified() { brush } else { &colors.dark };
            for (number, (x, y)) in eyes.starts(k).into_iter().enumerate() {
                let at = |v: isize| (v + eyes.at as isize) as f32 * px;
                let path = eye_path(shape, px * side, number, o.four_eyed, symmetric);
                let b = brush.brush_of(px * side, Neighbors::for_eye(number, o.four_eyed));
                s.translate_with(at(x), at(y), |s| draw(s, &path, b));
            }
        }

        // The logo.
        let Some(painter) = &o.logo.painter else { return };
        let center = Offset::new(size.width / 2.0, size.height / 2.0);
        if o.logo.padding.is_accurate() {
            let path = o.logo.shape.path(padded.max_dimension(), Neighbors::Empty);
            s.translate_with(center.x - padded.width / 2.0, center.y - padded.height / 2.0, |s| {
                s.draw_path_with(&path, Color::Black, 1.0, Fill, None, BlendMode::Clear);
            });
        }
        s.translate_with(center.x - logo.width / 2.0, center.y - logo.height / 2.0, |s| {
            painter.draw(s, logo, 1.0, None);
        });
    }

    /// The logo's size in `size`, and with its padding.
    fn logo_sizes(&self, size: Size) -> (Size, Size) {
        let logo = &self.inner.options.logo;
        let Some(painter) = &logo.painter else { return (Size::Zero, Size::Zero) };
        let s = painter.intrinsic_size();
        let aspect =
            Some(s).filter(|s| s.is_specified()).map(|s| s.width / s.height).filter(|a| a.is_finite()).unwrap_or(1.0);
        let l = if aspect > 1.0 {
            Size::new(size.width * logo.size * aspect, size.height * logo.size)
        } else {
            Size::new(size.width * logo.size, size.height * logo.size / aspect)
        };
        let k = 1.0 + logo.padding.size();
        (l, Size::new(l.width * k, l.height * k))
    }
}

// ---- Remembered ----------------------------------------------------------------------------------------------------

/// A QR code of `data` with the options `options` sets (qrose's `rememberQrCodePainter(data) { … }`): the options
/// are made again as the composition is, the painter kept while they and the text are equal.
///
/// Kotlin: `rememberQrCodePainter(data: String, options: QrOptionsBuilderScope.() -> Unit): QrCodePainter`
#[kompozable]
pub fn remember_qr_code_painter(
    data: impl Into<String>,
    options: impl Fn(&mut QrOptionsBuilderScope) + 'static,
) -> QrCodePainter {
    let options = qr_options(options);
    let data = data.into();
    remember_keyed((data.clone(), options.clone()), move || QrCodePainter::new(data, options))
}

/// A QR code of `data` drawn as `options` say (qrose's `rememberQrCodePainter(data, options)`).
///
/// Kotlin: `rememberQrCodePainter(data: String, options: QrOptions): QrCodePainter`
#[kompozable]
pub fn remember_qr_code_painter_options(data: impl Into<String>, options: QrOptions) -> QrCodePainter {
    let data = data.into();
    remember_keyed((data.clone(), options.clone()), move || QrCodePainter::new(data, options))
}

/// A QR code of `data` from its options' parts (qrose's `rememberQrCodePainter(data, shapes, colors, …)`), with
/// KompozR's quiet zone.
///
/// Kotlin: `rememberQrCodePainter(data: String, shapes: QrShapes = QrShapes(), colors: QrColors = QrColors(), logo: QrLogo = QrLogo(), background: QrBackground = QrBackground(), errorCorrectionLevel: QrErrorCorrectionLevel = QrErrorCorrectionLevel.Auto, fourEyed: Boolean = false, scale: Float = 1f, quietZone: Int = 0): QrCodePainter`
#[kompozable]
pub fn remember_qr_code_painter_parts(
    data: impl Into<String>,
    #[default(QrShapes::default())] shapes: QrShapes,
    #[default(QrColors::default())] colors: QrColors,
    #[default(QrLogo::default())] logo: QrLogo,
    #[default(QrBackground::default())] background: QrBackground,
    #[default(QrErrorCorrectionLevel::Auto)] error_correction_level: QrErrorCorrectionLevel,
    #[default(false)] four_eyed: bool,
    #[default(1.0)] scale: f32,
    #[default(0)] quiet_zone: i32,
) -> QrCodePainter {
    let options = QrOptions { shapes, colors, logo, background, error_correction_level, four_eyed, scale, quiet_zone };
    let data = data.into();
    remember_keyed((data.clone(), options.clone()), move || QrCodePainter::new(data, options))
}

/// A QR code of `data`, each option a parameter (qrose's `rememberQrCodePainter(data, codeShape, darkPixelShape, …)`),
/// with KompozR's quiet zone.
///
/// Kotlin: `rememberQrCodePainter(data: String, codeShape: QrCodeShape = QrCodeShape.Default, darkPixelShape: QrPixelShape = QrPixelShape.Default, lightPixelShape: QrPixelShape = QrPixelShape.Default, ballShape: QrBallShape = QrBallShape.Default, frameShape: QrFrameShape = QrFrameShape.Default, centralSymmetry: Boolean = true, darkBrush: QrBrush = QrBrush.Default, lightBrush: QrBrush = QrBrush.Unspecified, ballBrush: QrBrush = QrBrush.Unspecified, frameBrush: QrBrush = QrBrush.Unspecified, logoPainter: Painter? = null, logoSize: Float = 0.25f, logoPadding: QrLogoPadding = QrLogoPadding.Empty, logoShape: QrLogoShape = QrLogoShape.Default, backgroundPainter: Painter? = null, backgroundFill: Brush? = null, backgroundShape: Shape = RectangleShape, errorCorrectionLevel: QrErrorCorrectionLevel = QrErrorCorrectionLevel.Auto, fourEyed: Boolean = false, scale: Float = 1f, quietZone: Int = 0): QrCodePainter`
#[kompozable]
pub fn remember_qr_code_painter_flat(
    data: impl Into<String>,
    #[default(QrCodeShape::Default)] code_shape: QrCodeShape,
    #[default(QrPixelShape::Default)] dark_pixel_shape: QrPixelShape,
    #[default(QrPixelShape::Default)] light_pixel_shape: QrPixelShape,
    #[default(QrBallShape::Default)] ball_shape: QrBallShape,
    #[default(QrFrameShape::Default)] frame_shape: QrFrameShape,
    #[default(true)] central_symmetry: bool,
    #[default(QrBrush::Default)] dark_brush: QrBrush,
    #[default(QrBrush::Unspecified)] light_brush: QrBrush,
    #[default(QrBrush::Unspecified)] ball_brush: QrBrush,
    #[default(QrBrush::Unspecified)] frame_brush: QrBrush,
    #[default(None)] logo_painter: Option<Rc<dyn Painter>>,
    #[default(0.25)] logo_size: f32,
    #[default(QrLogoPadding::Empty)] logo_padding: QrLogoPadding,
    #[default(QrLogoShape::Default)] logo_shape: QrLogoShape,
    #[default(None)] background_painter: Option<Rc<dyn Painter>>,
    #[default(None)] background_fill: Option<Brush>,
    #[default(Arc::new(kompoz_graphics::RectangleShape))] background_shape: Arc<dyn Shape>,
    #[default(QrErrorCorrectionLevel::Auto)] error_correction_level: QrErrorCorrectionLevel,
    #[default(false)] four_eyed: bool,
    #[default(1.0)] scale: f32,
    #[default(0)] quiet_zone: i32,
) -> QrCodePainter {
    let options = QrOptions {
        shapes: QrShapes {
            code: code_shape,
            dark_pixel: dark_pixel_shape,
            light_pixel: light_pixel_shape,
            ball: ball_shape,
            frame: frame_shape,
            central_symmetry,
        },
        colors: QrColors { dark: dark_brush, light: light_brush, ball: ball_brush, frame: frame_brush },
        logo: QrLogo { painter: logo_painter, size: logo_size, padding: logo_padding, shape: logo_shape },
        background: QrBackground { painter: background_painter, fill: background_fill, shape: background_shape },
        error_correction_level,
        four_eyed,
        scale,
        quiet_zone,
    };
    let data = data.into();
    remember_keyed((data.clone(), options.clone()), move || QrCodePainter::new(data, options))
}
